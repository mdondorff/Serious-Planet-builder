// spec: TEST-243
//! Tier B, GEN-231 & STRM-034 (S-Erosion-10 E1): builds tiles of a world with recipes, applies a layer edit at
//! 1, 4, 6, 7, r, and r + 1 cells outside a tile (both inland and on a coast flipping a sea wet flag), refreshes
//! incrementally using `layer_edit_reaches_tile`, and asserts bit-exact equality with a fresh build on 1 and 8 threads
//! and two tile build orders. Measures and prints the empirical read reach.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, TileId, Vec3};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::erosion::{ErosionField, ErosionGenerator};
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::global::{bake, GridSource, LatticeSource};
use planet_generators::height::HeightField;
use planet_generators::local_relief::stamps::{self, Exemplar, StampPack};
use planet_generators::water_halo::WaterHalo;
use planet_world_def::relief::ReliefTable;
use planet_world_def::{BodyId, GenContext, WorldDefinition};

const R: f64 = 6_371_000.0;
const SEED: u64 = 7;
const KEY: [u8; 16] = [9; 16];
const LAYER_CELLS: usize = 256;
const TILE: usize = 64;
const NOISE_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_noise.toml");
const STAMPS_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_stamps.toml");

struct FlatBake(f64);
impl LatticeSource for FlatBake {
    fn res(&self) -> u32 {
        64
    }
    fn at(&self, _face: Face, _i: u32, _j: u32) -> Result<planet_generators::global::GlobalSample, planet_generators::global::ReadError> {
        Ok(planet_generators::global::GlobalSample {
            elevation_m: self.0 as f32,
            temperature_c: 15.0,
            precipitation_mm: 800.0,
            continent: 1.0,
        })
    }
}

struct EditableLayer {
    grid: TileGrid,
    id: u64,
    edits: HashMap<(u8, usize, usize), f32>,
    base_val: f32,
    range: (f64, f64),
    held: Mutex<HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl EditableLayer {
    fn new(id: u64, base_val: f32, edits: HashMap<(u8, usize, usize), f32>) -> Arc<EditableLayer> {
        let mut lo = f64::from(base_val) - 6.0;
        let mut hi = f64::from(base_val) + 6.0;
        for &v in edits.values() {
            lo = lo.min(f64::from(v));
            hi = hi.max(f64::from(v));
        }
        Arc::new(EditableLayer {
            grid: TileGrid { cells: LAYER_CELLS, tile: TILE, halo: 8, radius_m: R },
            id,
            edits,
            base_val,
            range: (lo, hi),
            held: Mutex::new(HashMap::new()),
        })
    }
}

impl LayerSource for EditableLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if let Some(t) = self.held.lock().unwrap().get(&(face.0, ti, tj)) {
            return Ok(Some(Arc::clone(t)));
        }
        let n = self.grid.tile;
        let mut core = Vec::with_capacity(n * n);
        for ly in 0..n {
            for lx in 0..n {
                let gx = ti as usize * n + lx;
                let gy = tj as usize * n + ly;
                let base = self.base_val + 5.0 * libm::sin(0.15 * gx as f64) as f32 * libm::cos(0.13 * gy as f64) as f32;
                let v = self.edits.get(&(face.0, gx, gy)).copied().unwrap_or(base);
                core.push(v);
            }
        }
        let result = Arc::new(TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: TileStats {
                land_cells: 0,
                thermal_passes: 0,
                thermal_moving_at_cap: 0,
                eroded_m3: 0.0,
                deposited_m3: 0.0,
                exported_m3: 0.0,
                clamped_cells: 0,
            },
        });
        let made = Arc::new(LayerTile::new(result, n)?);
        self.held.lock().unwrap().insert((face.0, ti, tj), Arc::clone(&made));
        Ok(Some(made))
    }
    fn global_range(&self) -> (f64, f64) {
        self.range
    }
    fn id(&self) -> u64 {
        self.id
    }
}

fn tile_sample_dirs(tile: TileId, grid_n: usize) -> Vec<Vec3> {
    let tiles = f64::from(1u32 << tile.level());
    let s0 = -1.0 + 2.0 * f64::from(tile.x()) / tiles;
    let s1 = -1.0 + 2.0 * f64::from(tile.x() + 1) / tiles;
    let t0 = -1.0 + 2.0 * f64::from(tile.y()) / tiles;
    let t1 = -1.0 + 2.0 * f64::from(tile.y() + 1) / tiles;
    let mut dirs = Vec::with_capacity(grid_n * grid_n);
    for iy in 0..grid_n {
        let ty = t0 + (t1 - t0) * (iy as f64 / (grid_n - 1) as f64);
        for ix in 0..grid_n {
            let sx = s0 + (s1 - s0) * (ix as f64 / (grid_n - 1) as f64);
            dirs.push(face_to_direction(&TangentWarp, tile.face(), sx, ty));
        }
    }
    dirs
}

fn build_tiles(field: &ErosionField, tiles: &[TileId], threads: usize) -> HashMap<TileId, Vec<u64>> {
    if threads <= 1 {
        let mut out = HashMap::new();
        for &t in tiles {
            let dirs = tile_sample_dirs(t, 5);
            let hs: Vec<u64> = field.heights(&dirs).into_iter().map(f64::to_bits).collect();
            out.insert(t, hs);
        }
        return out;
    }
    let chunks = tiles.len().div_ceil(threads);
    std::thread::scope(|sc| {
        let hs: Vec<_> = tiles
            .chunks(chunks.max(1))
            .map(|ch| {
                sc.spawn(move || {
                    let mut part = Vec::with_capacity(ch.len());
                    for &t in ch {
                        let dirs = tile_sample_dirs(t, 5);
                        let vals: Vec<u64> = field.heights(&dirs).into_iter().map(f64::to_bits).collect();
                        part.push((t, vals));
                    }
                    part
                })
            })
            .collect();
        let mut out = HashMap::new();
        for h in hs {
            for (t, v) in h.join().unwrap() {
                out.insert(t, v);
            }
        }
        out
    })
}

fn parse_table(text: &str) -> ReliefTable {
    planet_world_def::toml_io::parse_definition(text).expect("fixture parses").relief(BodyId(0)).expect("relief table").clone()
}

fn small_pack() -> Arc<StampPack> {
    let n = 64usize;
    let make = |salt: u64, scale: f32| -> Exemplar {
        let mut h = Vec::with_capacity(n * n);
        let mut rng = planet_core::hash::SplitMix64(salt);
        for _ in 0..n * n {
            h.push(stamps::soft_clip((rng.next_f64() * 2.0 - 1.0) * f64::from(scale)) as f32);
        }
        Exemplar { n, h }
    };
    let fams = vec![
        ("rock".to_string(), 2.0, vec![make(1, 3.0), make(2, 3.0), make(3, 3.0)]),
        ("meadow".to_string(), 2.0, vec![make(4, 2.0), make(5, 2.0), make(6, 2.0)]),
    ];
    Arc::new(StampPack::new(fams).unwrap())
}

fn run_edit_reach_scenario(
    scenario: &str,
    base_elev: f64,
    sea: f64,
    edit_val: f32,
    table: &ReliefTable,
    pack: Option<&Arc<StampPack>>,
    use_halo: bool,
) {
    let def = WorldDefinition::single_planet(R, SEED);
    // Level 4 tile on face 0: each tile spans 256 / 16 = 16 layer cells.
    // Tile (face 0, level 4, x = 8, y = 8) covers layer cells [128, 144) x [128, 144).
    let target = TileId::new(Face(0), 4, 8, 8).unwrap();
    let neighbours: Vec<TileId> = (7..=9).flat_map(|ty| (7..=9).map(move |tx| TileId::new(Face(0), 4, tx, ty).unwrap())).collect();
    let mut rev_neighbours = neighbours.clone();
    rev_neighbours.reverse();

    let src = FlatBake(base_elev);
    let make_field = |edits: HashMap<(u8, usize, usize), f32>, id: u64| -> ErosionField {
        let l = Arc::new(ErosionLayer::new(EditableLayer::new(id, 0.0, edits)).unwrap());
        let mut base = ErosionGenerator.field_c1(&GenContext::new(&def), BodyId::PLANET, &src, KEY).unwrap().with_layer(l, sea).unwrap();
        base = if use_halo { base.with_water_halo(Arc::new(WaterHalo::new(None))).unwrap() } else { base.with_plain_read() };
        if let Some(p) = pack {
            base.with_relief_table(table, &[Arc::clone(p)]).unwrap()
        } else {
            base.with_relief_table(table, &[]).unwrap()
        }
    };

    let f0 = make_field(HashMap::new(), 100);
    let r = f0.relief_read_reach_cells();
    assert!(f0.read_reach_rad() > 0.0);

    let base_cache_1 = build_tiles(&f0, &neighbours, 1);
    let base_cache_8 = build_tiles(&f0, &rev_neighbours, 8);
    assert_eq!(base_cache_1, base_cache_8, "[{scenario}] initial cache differs across thread counts/orders");
    let base_target = &base_cache_1[&target];

    // Measure empirical reach across 1..=(r + 3) and assert bit-exact incremental refresh at 1, 4, 6, 7, r, r + 1.
    let offsets = [1, 4, 6, 7, r, r + 1];
    let mut measured_max = 0u32;
    for dist in 1..=(r + 3) {
        let edit_i = 144 + dist as usize - 1;
        let edit_j = 136usize;
        let mut edits = HashMap::new();
        edits.insert((0u8, edit_i, edit_j), edit_val);
        let f_edit = make_field(edits, 200 + u64::from(dist));

        if offsets.contains(&dist) {
            let reaches_target = f_edit.layer_edit_reaches_tile(target, Face(0), edit_i as i64, edit_j as i64);
            if dist <= r {
                assert!(reaches_target, "[{scenario}] dist {dist} <= r ({r}) must invalidate target tile");
            } else {
                assert!(!reaches_target, "[{scenario}] dist {dist} == r + 1 ({}) must spare target tile", r + 1);
            }

            let mut inc_1 = base_cache_1.clone();
            let to_rebuild: Vec<TileId> =
                neighbours.iter().copied().filter(|&t| f_edit.layer_edit_reaches_tile(t, Face(0), edit_i as i64, edit_j as i64)).collect();
            for (t, hs) in build_tiles(&f_edit, &to_rebuild, 1) {
                inc_1.insert(t, hs);
            }

            let mut inc_8 = base_cache_8.clone();
            let to_rebuild_rev: Vec<TileId> = rev_neighbours
                .iter()
                .copied()
                .filter(|&t| f_edit.layer_edit_reaches_tile(t, Face(0), edit_i as i64, edit_j as i64))
                .collect();
            for (t, hs) in build_tiles(&f_edit, &to_rebuild_rev, 8) {
                inc_8.insert(t, hs);
            }

            let fresh = build_tiles(&f_edit, &neighbours, 4);
            if &fresh[&target] != base_target {
                measured_max = dist;
            }
            assert_eq!(inc_1, fresh, "[{scenario}] dist {dist}: 1-thread incremental refresh != fresh build");
            assert_eq!(inc_8, fresh, "[{scenario}] dist {dist}: 8-thread reverse-order incremental refresh != fresh build");
        } else {
            let fresh_target = build_tiles(&f_edit, &[target], 1).remove(&target).unwrap();
            if &fresh_target != base_target {
                measured_max = dist;
            }
        }
    }
    println!("TEST-243 [{scenario}]: declared r = {r} cells, measured max affected distance = {measured_max} cells");
    assert!(measured_max > 0, "[{scenario}] edit at dist = 1 must measurably affect target tile");
    assert!(measured_max <= r, "[{scenario}] measured edit reach {measured_max} exceeds declared relief_read_reach_cells() = {r}");
}

// spec: GEN-231, STRM-034, TEST-243
#[test]
fn cross_face_and_diagonal_corner_edits_are_covered_by_read_reach() {
    let def = WorldDefinition::single_planet(R, SEED);
    let noise_tbl = parse_table(NOISE_TOML);
    let stamps_tbl = parse_table(STAMPS_TOML);
    let pack = small_pack();
    let src = FlatBake(500.0);
    let layer = Arc::new(ErosionLayer::new(EditableLayer::new(700, 0.0, HashMap::new())).unwrap());
    let f_noise = ErosionGenerator
        .field_c1(&GenContext::new(&def), BodyId::PLANET, &src, KEY)
        .unwrap()
        .with_layer(Arc::clone(&layer), 0.0)
        .unwrap()
        .with_water_halo(Arc::new(WaterHalo::new(None)))
        .unwrap()
        .with_relief_table(&noise_tbl, &[])
        .unwrap();
    let f_stamps = ErosionGenerator
        .field_c1(&GenContext::new(&def), BodyId::PLANET, &src, KEY)
        .unwrap()
        .with_layer(Arc::clone(&layer), 0.0)
        .unwrap()
        .with_water_halo(Arc::new(WaterHalo::new(None)))
        .unwrap()
        .with_relief_table(&stamps_tbl, &[Arc::clone(&pack)])
        .unwrap();

    // 1. Diagonal & cube-corner spherical reach check: every cell within dx <= r && dy <= r lies inside tile_cap + field.read_reach_rad().
    for field in [&f_noise, &f_stamps] {
        let r = field.relief_read_reach_cells() as i64;
        let reach_rad = field.read_reach_rad();
        for tile in [TileId::new(Face(0), 4, 8, 8).unwrap(), TileId::new(Face(0), 4, 15, 15).unwrap()] {
            let cap = tile.center_direction(&TangentWarp);
            let x0 = tile.x() as i64 * 16;
            let y0 = tile.y() as i64 * 16;
            let tile_rad = [(x0, y0), (x0 + 16, y0), (x0, y0 + 16), (x0 + 16, y0 + 16)]
                .into_iter()
                .map(|(cx, cy)| {
                    let d = face_to_direction(
                        &TangentWarp,
                        tile.face(),
                        2.0 * cx as f64 / LAYER_CELLS as f64 - 1.0,
                        2.0 * cy as f64 / LAYER_CELLS as f64 - 1.0,
                    );
                    cap.angle_to(d)
                })
                .fold(0.0f64, f64::max);
            for (di, dj) in [(-r, -r), (16 + r - 1, -r), (-r, 16 + r - 1), (16 + r - 1, 16 + r - 1)] {
                let (ci, cj) = (x0 + di, y0 + dj);
                if !(0..LAYER_CELLS as i64).contains(&ci) || !(0..LAYER_CELLS as i64).contains(&cj) {
                    continue;
                }
                let d_cell = face_to_direction(
                    &TangentWarp,
                    tile.face(),
                    2.0 * (ci as f64 + 0.5) / LAYER_CELLS as f64 - 1.0,
                    2.0 * (cj as f64 + 0.5) / LAYER_CELLS as f64 - 1.0,
                );
                assert!(
                    cap.angle_to(d_cell) <= tile_rad + reach_rad,
                    "diagonal cell ({ci},{cj}) outside tile_rad ({tile_rad:.6}) + read_reach_rad ({reach_rad:.6})"
                );
                assert!(field.layer_edit_reaches_tile(tile, tile.face(), ci, cj), "diagonal cell ({ci},{cj}) must reach {tile:?}");
            }
        }
    }

    // 2. Cross-face gnomonic-shear regression: cube-edge tile (Face(0), L4, 15, 11) with edit on adjacent face just across the shared edge.
    let edge_tile = TileId::new(Face(0), 4, 15, 11).unwrap();
    let beyond = face_to_direction(&TangentWarp, Face(0), 1.0 + 2.0 * 4.5 / LAYER_CELLS as f64, 2.0 * 195.5 / LAYER_CELLS as f64 - 1.0);
    let (adj_face, as_c, at_c) = planet_core::cube::direction_to_face(&TangentWarp, beyond);
    assert_ne!(adj_face, Face(0));
    let adj_i = libm::floor((as_c + 1.0) * 0.5 * LAYER_CELLS as f64) as i64;
    let adj_j = libm::floor((at_c + 1.0) * 0.5 * LAYER_CELLS as f64) as i64;
    assert!(
        f_noise.layer_edit_reaches_tile(edge_tile, adj_face, adj_i, adj_j),
        "cross-face edit ({adj_face:?}, {adj_i}, {adj_j}) near shared edge must reach {edge_tile:?}"
    );
    assert!(
        f_stamps.layer_edit_reaches_tile(edge_tile, adj_face, adj_i, adj_j),
        "cross-face edit ({adj_face:?}, {adj_i}, {adj_j}) near shared edge must reach {edge_tile:?} with stamps"
    );
}

// spec: GEN-231, STRM-034, TEST-243
#[test]
fn inland_layer_edit_within_read_reach_invalidates_and_equals_fresh_build_beyond_keeps_key() {
    let def = WorldDefinition::single_planet(R, SEED);
    let noise_tbl = parse_table(NOISE_TOML);
    let mut node_noise_tbl = noise_tbl.clone();
    node_noise_tbl.recipes[0].when = vec![("height_over_sea_m", [480.0, 520.0, 9000.0, 10000.0])];
    let stamps_tbl = parse_table(STAMPS_TOML);
    let pack = small_pack();

    // Check read_reach_rad() wiring for STRM-034 (non-zero with recipes, 0 without).
    let bake_grid = bake(GenContext::new(&def).body_seed(BodyId::PLANET).unwrap(), &TangentWarp, 64, 4).unwrap();
    let bake_src = GridSource(&bake_grid);
    let base_layer = Arc::new(ErosionLayer::new(EditableLayer::new(1, 0.0, HashMap::new())).unwrap());
    let without = ErosionGenerator
        .field_c1(&GenContext::new(&def), BodyId::PLANET, &bake_src, KEY)
        .unwrap()
        .with_layer(Arc::clone(&base_layer), 0.0)
        .unwrap();
    assert_eq!(without.read_reach_rad(), 0.0);

    run_edit_reach_scenario("inland-noise", 500.0, 0.0, 220.0, &noise_tbl, None, true);
    run_edit_reach_scenario("inland-node-driver-noise", 500.0, 0.0, -40.0, &node_noise_tbl, None, false);
    run_edit_reach_scenario("inland-stamps", 500.0, 0.0, 220.0, &stamps_tbl, Some(&pack), false);
}

// spec: GEN-231, STRM-034, TEST-243
#[test]
fn coast_wet_flip_layer_edit_within_read_reach_invalidates_and_equals_fresh_build_beyond_keeps_key() {
    let noise_tbl = parse_table(NOISE_TOML);
    run_edit_reach_scenario("coast-wet-flip-noise", 90.0, 0.0, -120.0, &noise_tbl, None, true);
}
