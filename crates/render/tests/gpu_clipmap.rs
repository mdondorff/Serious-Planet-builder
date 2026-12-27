//! REND-047, tier C: the clipmap gather. Sample texels read the tile height minus the drop; the max mips are the maxima of their
//! dilated footprints; an incremental update writes the bytes of a full rebuild; a preview stamp moves only the flagged tiles' texels.

use planet_core::cube::TangentWarp;
use planet_core::{PlanetFixed, TileId, Vec3};
use planet_frame::clipmap::{BlockMap, ClipmapParams, ClipmapPlan, ClipmapPlanner, TexelRect};
use planet_frame::pool::compact_format_pool_with;
use planet_frame::{residency_set, LodParams, SelectionCache};
use planet_generators::compact::{compact_tile_field, CompactTile};
use planet_generators::height::Reference;
use planet_render::shadow::{ClipmapGpu, ClipmapPreview, ClipmapStamp};
use planet_render::{AdapterPolicy, GpuContext, TerrainRenderer};
use std::collections::BTreeMap;

const R: f64 = 6_371_000.0;
const CELLS: u32 = 16;
const TEXELS: u32 = 256;
const LEVELS: usize = 11;

fn lod() -> LodParams {
    LodParams { cells: CELLS, viewport_h_px: 360.0, tau_px: 4.0, max_level: 12, ..LodParams::earth_1080p() }
}

fn dir() -> Vec3 {
    Vec3::new(0.3, 0.5, 0.8).normalized()
}

struct World {
    ctx: GpuContext,
    terrain: TerrainRenderer,
    tiles: BTreeMap<TileId, CompactTile>,
    resident: Vec<TileId>,
}

fn world() -> World {
    world_without(&[])
}

/// The world with some tiles of R left out of the renderer (planned, not uploaded yet).
fn world_without(skip: &[TileId]) -> World {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let r = residency_set(&TangentWarp, PlanetFixed(dir() * (R + 300.0)), &lod(), &mut SelectionCache::new());
    let resident: Vec<TileId> = r.tiles.iter().map(|e| e.tile).collect();
    let block_slots = 64;
    let pool = compact_format_pool_with(
        (128 << 20) + 80 * u64::from(block_slots) * planet_generators::compact::slot_bytes(CELLS),
        CELLS,
        block_slots,
        1,
    )
    .unwrap();
    let mut terrain = TerrainRenderer::with_pools(&ctx, (64, 48), CELLS, pool);
    let field = Reference(1);
    let mut tiles = BTreeMap::new();
    for &t in resident.iter().filter(|t| !skip.contains(t)) {
        let data = compact_tile_field(&field, &TangentWarp, t, CELLS, R);
        terrain.upload_tile(&ctx, &data).unwrap();
        tiles.insert(t, data);
    }
    World { ctx, terrain, tiles, resident }
}

fn params() -> ClipmapParams {
    ClipmapParams { texels: TEXELS, ..ClipmapParams::new(R, CELLS) }
}

fn camera() -> PlanetFixed {
    PlanetFixed(dir() * (R + 300.0))
}

/// The finest block covering texel `(i, j)` of a level: the one the gather leaves in it.
fn owner(plan: &ClipmapPlan, level: usize, i: i64, j: i64) -> Option<&BlockMap> {
    plan.levels[level].blocks.iter().rev().find(|b| b.rect.contains(i, j) && b.covers(i, j))
}

fn expected(w: &World, plan: &ClipmapPlan, level: usize, i: i64, j: i64) -> Option<f64> {
    let b = owner(plan, level, i, j)?;
    let tile = &w.tiles[&b.tile];
    let (u, v) = b.uv_at(i, j);
    let (fu, fv) = (u.clamp(0.0, 1.0) * f64::from(CELLS), v.clamp(0.0, 1.0) * f64::from(CELLS));
    let (i0, j0) = ((fu.floor() as usize).min(CELLS as usize - 1), (fv.floor() as usize).min(CELLS as usize - 1));
    let (tu, tv) = (fu - i0 as f64, fv - j0 as f64);
    let h = |a: usize, b: usize| f64::from(tile.rel_height(a, b));
    let rel = (h(i0, j0) * (1.0 - tu) + h(i0 + 1, j0) * tu) * (1.0 - tv) + (h(i0, j0 + 1) * (1.0 - tu) + h(i0 + 1, j0 + 1) * tu) * tv;
    Some(f64::from(tile.h_origin) + rel - b.drop_at(i, j, plan.levels[level].texel_m))
}

fn slot(c: i64) -> usize {
    c.rem_euclid(i64::from(TEXELS)) as usize
}

// spec: REND-047
#[test]
fn sample_texels_read_the_tile_height_minus_the_drop_and_the_mips_are_dilated_maxima() {
    let w = world();
    let mut planner = ClipmapPlanner::new(params());
    let plan = planner.plan(camera(), &w.resident, &[], &[], &TangentWarp);
    let mut gpu = ClipmapGpu::new(&w.ctx, TEXELS, LEVELS, CELLS);
    gpu.gather(&w.ctx, &w.terrain, &plan, &ClipmapPreview::default());
    let mut checked = 0;
    for level in [0usize, 2, 4, 6] {
        let data = gpu.read_level(&w.ctx, level, 0);
        let win = plan.levels[level].window;
        for j in (win.y0..win.y1).step_by(7) {
            for i in (win.x0..win.x1).step_by(7) {
                let Some(want) = expected(&w, &plan, level, i, j) else { continue };
                let got = f64::from(data[slot(j) * TEXELS as usize + slot(i)]);
                // 1 mm, and the f32 rounding of values of a few kilometres (the heights and the drop of a coarse level).
                let tol = 1.0e-3 + 2.0e-7 * want.abs().max(plan.levels[level].texel_m);
                assert!((got - want).abs() <= tol, "level {level} texel ({i},{j}): gpu {got} vs {want} (tol {tol})");
                checked += 1;
            }
        }
    }
    assert!(checked > 1000, "only {checked} texels had a covering block");

    // Each mip texel is the maximum of the 2 x 2 footprint dilated by one texel, toroidally.
    for level in [0usize, 5] {
        let mut below = gpu.read_level(&w.ctx, level, 0);
        let mut edge = TEXELS as i64;
        for mip in 1..=8u32 {
            let here = gpu.read_level(&w.ctx, level, mip);
            let child = edge / 2;
            for cy in 0..child {
                for cx in 0..child {
                    let mut best = f32::MIN;
                    for dy in -1..=2 {
                        for dx in -1..=2 {
                            let (px, py) = ((2 * cx + dx).rem_euclid(edge), (2 * cy + dy).rem_euclid(edge));
                            best = best.max(below[(py * edge + px) as usize]);
                        }
                    }
                    assert_eq!(here[(cy * child + cx) as usize], best, "level {level} mip {mip} texel ({cx},{cy})");
                }
            }
            below = here;
            edge = child;
        }
    }
}

// spec: REND-047, TEST-259
#[test]
fn a_gather_over_the_covers_writes_the_bytes_of_one_over_whole_blocks() {
    let w = world();
    let plan = ClipmapPlanner::new(params()).plan(camera(), &w.resident, &[], &[], &TangentWarp);
    let mut whole_plan = plan.clone();
    let mut wider = 0;
    for l in &mut whole_plan.levels {
        let blocks: Vec<BlockMap> = l.blocks.iter().map(|b| BlockMap { cover: b.rect, ..*b }).collect();
        wider += blocks.iter().zip(l.blocks.iter()).filter(|(a, b)| a.cover != b.cover).count();
        l.blocks = blocks.into();
    }
    assert!(wider > 100, "only {wider} blocks reach beyond their tile: the check does not exercise its case");
    let gathered = |plan: &ClipmapPlan| {
        let mut gpu = ClipmapGpu::new(&w.ctx, TEXELS, LEVELS, CELLS);
        gpu.gather(&w.ctx, &w.terrain, plan, &ClipmapPreview::default());
        gpu
    };
    let (cut, whole) = (gathered(&plan), gathered(&whole_plan));
    // The gather itself runs over the covers: the plan's own count, well under the one of whole blocks.
    let groups = |plan: &ClipmapPlan| -> u64 {
        let of = |r: TexelRect| if r.is_empty() { 0 } else { (r.width() as u64).div_ceil(8) * (r.height() as u64).div_ceil(8) };
        plan.levels.iter().flat_map(|l| l.blocks.iter().flat_map(|b| l.dirty.iter().map(|d| of(b.cover.intersect(d))))).sum()
    };
    assert_eq!((cut.gathered_workgroups(), whole.gathered_workgroups()), (groups(&plan), groups(&whole_plan)));
    assert!(
        2 * cut.gathered_workgroups() < whole.gathered_workgroups(),
        "{} of {}",
        cut.gathered_workgroups(),
        whole.gathered_workgroups()
    );
    for level in 0..LEVELS {
        for mip in [0u32, 8] {
            let (a, b) = (cut.read_level(&w.ctx, level, mip), whole.read_level(&w.ctx, level, mip));
            let off = a.iter().zip(&b).filter(|(x, y)| x.to_bits() != y.to_bits()).count();
            assert_eq!(off, 0, "level {level} mip {mip}: {off} texels differ from the gather over whole blocks");
        }
    }
}

// spec: REND-047
#[test]
fn an_incremental_gather_writes_the_bytes_of_a_full_rebuild() {
    let mut w = world();
    let mut planner = ClipmapPlanner::new(params());
    let first = planner.plan(camera(), &w.resident, &[], &[], &TangentWarp);
    let mut incremental = ClipmapGpu::new(&w.ctx, TEXELS, LEVELS, CELLS);
    incremental.gather(&w.ctx, &w.terrain, &first, &ClipmapPreview::default());

    // Refresh the leaf under the camera with other heights, at its slot.
    let leaf =
        (0..=28u8).rev().map(|l| TileId::from_direction(&TangentWarp, dir(), l)).find(|t| w.resident.binary_search(t).is_ok()).unwrap();
    let slot_ref = w.terrain.slot_of(leaf).unwrap();
    let data = compact_tile_field(&Reference(2), &TangentWarp, leaf, CELLS, R);
    w.terrain.upload_tile_at(&w.ctx, &data, slot_ref).unwrap();
    let plan = planner.plan(camera(), &w.resident, &[leaf], &[], &TangentWarp);
    assert!(!plan.reanchored && plan.levels.iter().any(|l| !l.dirty.is_empty()));
    incremental.gather(&w.ctx, &w.terrain, &plan, &ClipmapPreview::default());

    let mut fresh_planner = ClipmapPlanner::new(params());
    let full_plan = fresh_planner.plan(camera(), &w.resident, &[], &[], &TangentWarp);
    let mut full = ClipmapGpu::new(&w.ctx, TEXELS, LEVELS, CELLS);
    full.gather(&w.ctx, &w.terrain, &full_plan, &ClipmapPreview::default());
    for level in 0..LEVELS {
        for mip in 0..=8u32 {
            let (a, b) = (incremental.read_level(&w.ctx, level, mip), full.read_level(&w.ctx, level, mip));
            assert!(
                a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()),
                "level {level} mip {mip}: incremental differs from a full rebuild"
            );
        }
    }
}

// spec: REND-047
#[test]
fn a_preview_stamp_moves_only_the_flagged_tiles_texels() {
    let w = world();
    let mut planner = ClipmapPlanner::new(params());
    let plan = planner.plan(camera(), &w.resident, &[], &[], &TangentWarp);
    let mut gpu = ClipmapGpu::new(&w.ctx, TEXELS, LEVELS, CELLS);
    gpu.gather(&w.ctx, &w.terrain, &plan, &ClipmapPreview::default());
    let before = gpu.read_level(&w.ctx, 0, 0);

    let texel = plan.levels[0].texel_m;
    let reach = 4.0 * texel;
    let stamp = ClipmapStamp { plane_m: [0.0, 0.0], reach_m: reach as f32, amount_m: 10.0, kind: 1.0, sign: 1.0, max_delta_m: 10.0 };
    let flagged_tile = owner(&plan, 0, 0, 0).expect("a block over the anchor").tile;
    let preview = ClipmapPreview { stamps: vec![stamp], delta_count: 1, flagged: BTreeMap::from([(flagged_tile, 1u8)]) };
    // The stamp's footprint is dirty (the planner is told of the stamp), the texels are rewritten with the delta.
    let stamp_dir = dir();
    let with = planner.plan(
        camera(),
        &w.resident,
        &[],
        &[planet_frame::preview::PreviewStamp {
            sign: 1,
            kind: planet_world_def::stamp::StampKind::Hill,
            amount_m: 10.0,
            dir: stamp_dir,
            reach_m: reach,
            max_delta_m: 10.0,
        }],
        &TangentWarp,
    );
    gpu.gather(&w.ctx, &w.terrain, &with, &preview);
    let after = gpu.read_level(&w.ctx, 0, 0);

    let (mut moved, mut flagged_texels, mut other_texels) = (0, 0, 0);
    for j in -8i64..8 {
        for i in -8i64..8 {
            let k = slot(j) * TEXELS as usize + slot(i);
            let delta = f64::from(after[k]) - f64::from(before[k]);
            let (px, py) = ((i as f64 + 0.5) * texel, (j as f64 + 0.5) * texel);
            let x = libm::hypot(px, py) / reach;
            let Some(b) = owner(&with, 0, i, j) else { continue };
            if b.tile == flagged_tile {
                let want = if x < 1.0 { 10.0 * (1.0 - x * x) * (1.0 - x * x) } else { 0.0 };
                assert!((delta - want).abs() <= 2.0e-3 + 2.0e-4 * want, "flagged texel ({i},{j}): delta {delta} vs {want}");
                flagged_texels += 1;
                moved += usize::from(delta.abs() > 1.0e-3);
            } else {
                assert_eq!(delta, 0.0, "unflagged tile {:?} texel ({i},{j}) moved by {delta}", b.tile);
                other_texels += 1;
            }
        }
    }
    assert!(moved > 4 && flagged_texels > 0, "the flagged tile must carry the delta (moved {moved}, flagged {flagged_texels})");
    println!("preview: {flagged_texels} flagged texels ({moved} moved), {other_texels} on other tiles");

    // The same stamp with no flagged tile moves nothing: the vertex stage draws only previewed nodes.
    let mut unflagged = ClipmapGpu::new(&w.ctx, TEXELS, LEVELS, CELLS);
    let no_flags = ClipmapPreview { flagged: BTreeMap::new(), ..preview };
    let mut fresh = ClipmapPlanner::new(params());
    let full = fresh.plan(camera(), &w.resident, &[], &[], &TangentWarp);
    unflagged.gather(&w.ctx, &w.terrain, &full, &no_flags);
    let plain = unflagged.read_level(&w.ctx, 0, 0);
    assert!(plain.iter().zip(&before).all(|(a, b)| a.to_bits() == b.to_bits()), "an unflagged stamp changed the clipmap");
}

fn moved(dir: Vec3, meters: f64) -> Vec3 {
    let (e1, _) = dir.tangent_basis();
    let th = meters / R;
    (dir * libm::cos(th) + e1 * libm::sin(th)).normalized()
}

// spec: REND-047
#[test]
fn a_gather_after_a_window_move_writes_the_bytes_of_a_full_rebuild() {
    let w = world();
    let mut planner = ClipmapPlanner::new(params());
    let first = planner.plan(camera(), &w.resident, &[], &[], &TangentWarp);
    let mut moved_gpu = ClipmapGpu::new(&w.ctx, TEXELS, LEVELS, CELLS);
    moved_gpu.gather(&w.ctx, &w.terrain, &first, &ClipmapPreview::default());
    let to = PlanetFixed(moved(dir(), 3.0 * first.levels[0].texel_m) * (R + 300.0));
    let second = planner.plan(to, &w.resident, &[], &[], &TangentWarp);
    assert!(!second.reanchored && second.levels.iter().any(|l| l.window != first.levels[0].window));
    moved_gpu.gather(&w.ctx, &w.terrain, &second, &ClipmapPreview::default());

    // The same plan from scratch around the same anchor: every level rebuilt and every window dirty.
    let mut fresh = ClipmapPlanner::new(params());
    fresh.plan(camera(), &w.resident, &[], &[], &TangentWarp);
    fresh.force_full_rebuild();
    let full_plan = fresh.plan(to, &w.resident, &[], &[], &TangentWarp);
    assert!(full_plan.levels.iter().all(|l| l.dirty == vec![l.window]));
    let mut full = ClipmapGpu::new(&w.ctx, TEXELS, LEVELS, CELLS);
    full.gather(&w.ctx, &w.terrain, &full_plan, &ClipmapPreview::default());
    for level in 0..LEVELS {
        for mip in 0..=8u32 {
            let (a, b) = (moved_gpu.read_level(&w.ctx, level, mip), full.read_level(&w.ctx, level, mip));
            if let Some(k) = a.iter().zip(&b).position(|(x, y)| x.to_bits() != y.to_bits()) {
                panic!("level {level} mip {mip}: after a move the texture differs from a full rebuild at index {k}: {} vs {}", a[k], b[k]);
            }
        }
    }
}

// spec: REND-047
#[test]
fn ground_that_left_is_cleared_also_where_no_block_writes() {
    let w = world();
    let plan = ClipmapPlanner::new(params()).plan(camera(), &w.resident, &[], &[], &TangentWarp);
    let mut gpu = ClipmapGpu::new(&w.ctx, TEXELS, LEVELS, CELLS);
    gpu.gather(&w.ctx, &w.terrain, &plan, &ClipmapPreview::default());
    let ground = |gpu: &ClipmapGpu, level: usize| gpu.read_level(&w.ctx, level, 0).iter().filter(|h| **h > -1.0e29).count();
    let before: Vec<Vec<f32>> = (0..LEVELS).map(|k| gpu.read_level(&w.ctx, k, 0)).collect();
    let win = plan.levels[0].window;
    assert!(ground(&gpu, 0) == (TEXELS * TEXELS) as usize && ground(&gpu, 1) > 0);
    // Every tile leaves, and one strip of level 0 is dirty: no block has a job.
    let mut gone = plan.clone();
    for l in &mut gone.levels {
        l.blocks = Vec::new().into();
        l.dirty.clear();
    }
    gone.levels[0].dirty = vec![TexelRect { x1: win.x0 + 10, ..win }];
    gpu.gather(&w.ctx, &w.terrain, &gone, &ClipmapPreview::default());
    assert_eq!(ground(&gpu, 0), ((TEXELS - 10) * TEXELS) as usize, "the strip holds no ground");
    for (k, old) in before.iter().enumerate() {
        let now = gpu.read_level(&w.ctx, k, 0);
        let moved = now.iter().zip(old).filter(|(a, b)| a.to_bits() != b.to_bits() && !(k == 0 && **a < -1.0e29)).count();
        assert_eq!(moved, 0, "level {k}: {moved} texels outside the strip changed");
    }
}

// spec: REND-047
#[test]
fn a_planned_tile_that_is_not_uploaded_is_returned_and_leaves_no_data_not_stale_heights() {
    let probe = world();
    let leaf =
        (0..=28u8).rev().map(|l| TileId::from_direction(&TangentWarp, dir(), l)).find(|t| probe.resident.binary_search(t).is_ok()).unwrap();
    drop(probe);
    // The tile and its ancestors: nothing coarser stands in for it.
    let mut missing = vec![leaf];
    while let Some(p) = missing.last().unwrap().parent() {
        missing.push(p);
    }
    let w = world_without(&missing);
    let mut planner = ClipmapPlanner::new(params());
    let plan = planner.plan(camera(), &w.resident, &[], &[], &TangentWarp);
    let mut gpu = ClipmapGpu::new(&w.ctx, TEXELS, LEVELS, CELLS);
    let skipped = gpu.gather(&w.ctx, &w.terrain, &plan, &ClipmapPreview::default());
    assert!(skipped.contains(&leaf), "the tile that is not resident must be returned: {skipped:?}");
    // A texel only the missing tile covers (away from its seams).
    let win = plan.levels[0].window;
    let (i, j) = (win.y0..win.y1)
        .flat_map(|j| (win.x0..win.x1).map(move |i| (i, j)))
        .find(|&(i, j)| {
            let covering: Vec<_> = plan.levels[0].blocks.iter().filter(|b| b.rect.contains(i, j) && b.covers(i, j)).collect();
            !covering.is_empty() && covering.iter().all(|b| missing.contains(&b.tile))
        })
        .expect("a texel only missing tiles cover");
    let level0 = gpu.read_level(&w.ctx, 0, 0);
    assert_eq!(level0[slot(j) * TEXELS as usize + slot(i)], planet_render::shadow::NO_DATA_M, "texel ({i},{j})");
}

/// The reference terrain with one narrow peak (2 km tall) at a direction.
struct Peaked {
    base: Reference,
    at: Vec3,
}

impl planet_generators::height::HeightField for Peaked {
    fn height(&self, dir: Vec3) -> f64 {
        let a = dir.angle_to(self.at);
        self.base.height(dir) + 2000.0 * libm::exp(-(a / 0.004) * (a / 0.004))
    }
    fn seed(&self) -> u64 {
        self.base.seed()
    }
    fn implementation_id(&self) -> &'static str {
        self.base.implementation_id()
    }
    fn version(&self) -> u32 {
        self.base.version()
    }
    fn max_abs_height_m(&self) -> f64 {
        self.base.max_abs_height_m() + 2000.0
    }
}

const CUBE_TEXELS: u32 = 64;

struct FloorWorld {
    ctx: GpuContext,
    terrain: TerrainRenderer,
    tiles: BTreeMap<TileId, CompactTile>,
}

/// Every tile of the render floor (level 3) of a peaked terrain, uploaded.
fn floor_world(peak: Vec3) -> FloorWorld {
    floor_world_without(peak, None)
}

/// The same with one tile planned but not uploaded.
fn floor_world_without(peak: Vec3, skip: Option<TileId>) -> FloorWorld {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let floor = planet_frame::lod::DEFAULT_RENDER_FLOOR;
    let ids: Vec<TileId> = planet_core::cube::Face::ALL
        .iter()
        .flat_map(|f| (0..1u32 << floor).flat_map(move |y| (0..1u32 << floor).map(move |x| TileId::new(*f, floor, x, y).unwrap())))
        .collect();
    let block_slots = 64;
    let pool = compact_format_pool_with(
        (128 << 20) + 20 * u64::from(block_slots) * planet_generators::compact::slot_bytes(CELLS),
        CELLS,
        block_slots,
        1,
    )
    .unwrap();
    let mut terrain = TerrainRenderer::with_pools(&ctx, (64, 48), CELLS, pool);
    let field = Peaked { base: Reference(1), at: peak };
    let mut tiles = BTreeMap::new();
    for &t in &ids {
        let data = compact_tile_field(&field, &TangentWarp, t, CELLS, R);
        if Some(t) != skip {
            terrain.upload_tile(&ctx, &data).unwrap();
        }
        tiles.insert(t, data);
    }
    FloorWorld { ctx, terrain, tiles }
}

// spec: REND-048
#[test]
fn the_coarse_cube_holds_the_maximum_height_of_the_floor_tiles_over_each_texel() {
    // A peak 2 km above its surroundings, at a lattice vertex of a floor tile.
    let tile = TileId::new(planet_core::cube::Face(4), 3, 2, 5).unwrap();
    let peak = tile.sample_direction(&TangentWarp, CELLS, CELLS / 2, CELLS / 2);
    let w = floor_world(peak);
    let mut cube = planet_render::shadow::CoarseCubeGpu::new(&w.ctx, CUBE_TEXELS, CELLS);
    let tiles: Vec<TileId> = w.tiles.keys().copied().collect();
    assert!(cube.rebuild(&w.ctx, &w.terrain, &tiles).is_empty());

    let size = (CUBE_TEXELS >> 3) as i32;
    let mut peak_texel = f32::MIN;
    for face in 0..6usize {
        let data = cube.read_face(&w.ctx, face, 0);
        for cy in 0..CUBE_TEXELS as i32 {
            for cx in 0..CUBE_TEXELS as i32 {
                let t = TileId::new(planet_core::cube::Face(face as u8), 3, (cx / size) as u32, (cy / size) as u32).unwrap();
                let tile = &w.tiles[&t];
                let (lx, ly) = (cx % size, cy % size);
                let cells = CELLS as i32;
                let (i0, i1) = ((lx * cells) / size, (((lx + 1) * cells + size - 1) / size).min(cells));
                let (j0, j1) = ((ly * cells) / size, (((ly + 1) * cells + size - 1) / size).min(cells));
                let mut best = f32::MIN;
                for j in j0..=j1 {
                    for i in i0..=i1 {
                        best = best.max(tile.rel_height(i as usize, j as usize));
                    }
                }
                let want = tile.h_origin + best;
                let got = data[(cy * CUBE_TEXELS as i32 + cx) as usize];
                assert!((got - want).abs() <= 1.0e-3, "face {face} texel ({cx},{cy}): {got} vs {want}");
                if face == 4 && t.x() == 2 && t.y() == 5 {
                    peak_texel = peak_texel.max(got);
                }
            }
        }
    }
    // Every lattice vertex is bounded by every texel whose closed footprint (in lattice units) contains it, whatever the index formula.
    let cells = CELLS as i32;
    for (id, tile) in &w.tiles {
        let data = cube.read_face(&w.ctx, usize::from(id.face().0), 0);
        for j in 0..=cells {
            for i in 0..=cells {
                let h = tile.h_origin + tile.rel_height(i as usize, j as usize);
                for ly in ((j * size + cells - 1) / cells - 1).max(0)..=((j * size) / cells).min(size - 1) {
                    for lx in ((i * size + cells - 1) / cells - 1).max(0)..=((i * size) / cells).min(size - 1) {
                        let (cx, cy) = (id.x() as i32 * size + lx, id.y() as i32 * size + ly);
                        let got = data[(cy * CUBE_TEXELS as i32 + cx) as usize];
                        assert!(got >= h - 1.0e-3, "tile {id:?} vertex ({i},{j}): texel ({cx},{cy}) reads {got} below {h}");
                    }
                }
            }
        }
    }
    // The texel over the peak reads (at least) the peak's height: 2 km above the tile's own terrain.
    let t = &w.tiles[&tile];
    let around = (0..=CELLS as usize)
        .flat_map(|j| (0..=CELLS as usize).map(move |i| (i, j)))
        .map(|(i, j)| t.h_origin + t.rel_height(i, j))
        .fold(f32::MAX, f32::min);
    assert!(peak_texel > around + 1500.0, "the peak ({peak_texel}) must stand well above the tile's low ground ({around})");

    // Each mip texel is the maximum of its 2 x 2 footprint dilated by one texel, clamped to the face.
    let mut below = cube.read_face(&w.ctx, 4, 0);
    let mut edge = CUBE_TEXELS as i32;
    for mip in 1..=3u32 {
        let here = cube.read_face(&w.ctx, 4, mip);
        let child = edge / 2;
        for cy in 0..child {
            for cx in 0..child {
                let mut best = f32::MIN;
                for dy in -1..=2 {
                    for dx in -1..=2 {
                        let (px, py) = ((2 * cx + dx).clamp(0, edge - 1), (2 * cy + dy).clamp(0, edge - 1));
                        best = best.max(below[(py * edge + px) as usize]);
                    }
                }
                assert_eq!(here[(cy * child + cx) as usize], best, "mip {mip} texel ({cx},{cy})");
            }
        }
        below = here;
        edge = child;
    }
}

// spec: REND-048
#[test]
fn a_floor_tile_that_is_not_uploaded_is_returned_and_its_texels_read_no_data() {
    let tile = TileId::new(planet_core::cube::Face(1), 3, 4, 4).unwrap();
    let w = floor_world_without(Vec3::new(1.0, 0.0, 0.0), Some(tile));
    let mut cube = planet_render::shadow::CoarseCubeGpu::new(&w.ctx, CUBE_TEXELS, CELLS);
    let tiles: Vec<TileId> = w.tiles.keys().copied().collect();
    assert_eq!(cube.rebuild(&w.ctx, &w.terrain, &tiles), vec![tile]);
    let data = cube.read_face(&w.ctx, 1, 0);
    let size = (CUBE_TEXELS >> 3) as usize;
    let (cx, cy) = (4 * size + 1, 4 * size + 1);
    assert_eq!(data[cy * CUBE_TEXELS as usize + cx], planet_render::shadow::NO_DATA_M);
    // The tile next to it is written.
    assert!(data[cy * CUBE_TEXELS as usize + cx + size] > -1.0e6);
}
