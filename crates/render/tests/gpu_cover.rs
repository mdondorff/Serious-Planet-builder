//! Tier C: the cover part of the lit frame (REND-096, ADR 0145 point 11, S-Instancing-2 X2): resident placement cells drawn through the bench's GPU cull and
//! indirect path into the lit scene target against the terrain's depth; a plan without the part draws what it drew before; an unresident cell is counted and not drawn.

use std::sync::Arc;

use planet_core::cube::TangentWarp;
use planet_core::{PlanetFixed, Vec3};
use planet_frame::cover::{CoverDraw, CoverPlan};
use planet_frame::instances::{tangent_frame, CellInstance, GrassRenderMode, InstanceCell, InstanceKind};
use planet_frame::look::LitPlan;
use planet_frame::pool::compact_format_pool_with;
use planet_frame::{plan_terrain, scripted_views, LodParams, TerrainPlan, TerrainRequest, TerrainView};
use planet_generators::compact::compact_tile_field;
use planet_generators::height::Reference;
use planet_render::{AdapterPolicy, GpuContext, TerrainRenderer};
use planet_streaming::PoolConfig;

const R: f64 = 6_371_000.0;
const SIZE: (u32, u32) = (128, 96);
const CELLS: u32 = 16;
const EV: f32 = 15.0;
const KEY: u64 = 0xC0FF_EE00_0000_0001;

fn plan() -> TerrainPlan {
    let (_, camera) = scripted_views(R, 4.0 / 3.0, 1)[3];
    let lod = LodParams { cells: CELLS, viewport_h_px: 96.0, tau_px: 2.5, max_level: 26, ..LodParams::earth_1080p() };
    let mut p =
        plan_terrain(&TerrainRequest { camera, size: SIZE, view: TerrainView::Level, lod, face_mapping: "tangent-v1".into(), seed: 1 })
            .unwrap();
    p.lit = Some(LitPlan::fixed(EV));
    p
}

fn pool() -> PoolConfig {
    let block_slots = 24 * 24;
    compact_format_pool_with(
        (128 << 20) + 4 * u64::from(block_slots) * planet_generators::compact::slot_bytes(CELLS),
        CELLS,
        block_slots,
        1,
    )
    .unwrap()
}

fn renderer(ctx: &GpuContext, p: &TerrainPlan) -> TerrainRenderer {
    let mut r = TerrainRenderer::with_pools(ctx, SIZE, CELLS, pool());
    r.enable_lit(ctx);
    let field = Reference(1);
    for n in &p.nodes {
        if r.slot_of(n.tile).is_none() {
            r.upload_tile(ctx, &compact_tile_field(&field, &TangentWarp, n.tile, CELLS, R)).unwrap();
        }
    }
    r
}

/// One cell 40 m in front of the camera holding one big rock and one big grass tuft, nearer than any terrain.
fn cell_in_front(p: &TerrainPlan) -> (InstanceCell, CoverDraw) {
    let cam = &p.camera;
    let origin = PlanetFixed(cam.position.0 + cam.forward.normalized() * 40.0);
    let (east, north, up) = tangent_frame(origin.0.normalized());
    let at = |x: f32, kind: InstanceKind| CellInstance {
        local_pos: [x, 0.0, 0.0],
        scale: 6.0,
        yaw_rad: 0.3,
        bound_r_m: 12.0,
        rank_q: 0.0,
        kind,
        base_color: [0.5, 0.45, 0.4],
        ground_normal: [up.x as f32, up.y as f32, up.z as f32],
    };
    let cell = InstanceCell {
        origin,
        east,
        north,
        up,
        instances: vec![at(-5.0, InstanceKind::RockAngular), at(5.0, InstanceKind::GrassTuftShort)],
    };
    let draw = CoverDraw { key: KEY, origin, count: 2 };
    (cell, draw)
}

fn with_cover(mut p: TerrainPlan, draws: Vec<CoverDraw>) -> TerrainPlan {
    p.cover = Some(CoverPlan {
        draws,
        grass_mode: GrassRenderMode::Geometry,
        sun_rgb: [0.3183, 0.3183, 0.3183],
        sky_rgb: [0.04, 0.055, 0.085],
        fade_start_m: [250.0, 150.0, 80.0, 80.0],
        fade_end_m: [400.0, 250.0, 120.0, 120.0],
    });
    p
}

fn pixels(r: &TerrainRenderer, ctx: &GpuContext) -> Vec<u8> {
    r.read_color(ctx).rgba
}

fn differing(a: &[u8], b: &[u8]) -> usize {
    a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count()
}

// spec: REND-096, TEST-255
#[test]
fn a_cover_part_draws_resident_cells_and_a_plan_without_one_draws_what_it_drew_before() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let base = plan();
    let mut r = renderer(&ctx, &base);
    let (_, stats) = r.render(&ctx, &base, false).unwrap();
    assert_eq!(stats.cover, Default::default(), "a plan without the part draws no cover");
    let before = pixels(&r, &ctx);

    // Resident cell, no part in the plan: nothing changes (the switch is the plan's part, not the residency).
    let (cell, draw) = cell_in_front(&base);
    r.cover_inbox().upload(KEY, Arc::new(cell));
    r.render(&ctx, &base, false).unwrap();
    assert!(r.cover_enabled(), "the first queued cell enabled the pass");
    assert_eq!(r.cover_resident().cells, 1);
    assert_eq!(differing(&before, &pixels(&r, &ctx)), 0, "a resident cell the plan does not name changed the picture");

    // The plan names it: it is drawn, through the indirect path, once per kind.
    let with = with_cover(base.clone(), vec![draw]);
    let (_, stats) = r.render(&ctx, &with, false).unwrap();
    assert_eq!((stats.cover.cells_drawn, stats.cover.cells_missing, stats.cover.instances_in, stats.cover.indirect_draws), (1, 0, 2, 4));
    let drawn = pixels(&r, &ctx);
    assert!(differing(&before, &drawn) > 150, "the cover changed {} pixels", differing(&before, &drawn));
    // A repeat frame is the same pixels (the cull and the draw are deterministic).
    r.render(&ctx, &with, false).unwrap();
    assert_eq!(drawn, pixels(&r, &ctx), "a repeat frame differs");

    // A named cell with another count is stale, and a key that is not resident is missing: neither is drawn, both are counted.
    let stale = with_cover(base.clone(), vec![CoverDraw { count: 3, ..draw }, CoverDraw { key: KEY + 1, ..draw }]);
    let (_, stats) = r.render(&ctx, &stale, false).unwrap();
    assert_eq!((stats.cover.cells_drawn, stats.cover.cells_missing), (0, 2));
    assert_eq!(differing(&before, &pixels(&r, &ctx)), 0);

    // Evicting the cell takes it away; the plan that names it counts it missing.
    r.cover_inbox().evict(KEY);
    let (_, stats) = r.render(&ctx, &with, false).unwrap();
    assert_eq!((stats.cover.cells_drawn, stats.cover.cells_missing), (0, 1));
    assert_eq!(r.cover_resident().cells, 0);
    assert_eq!(r.cover_resident().evictions, 1);
    assert_eq!(differing(&before, &pixels(&r, &ctx)), 0);
}

// spec: REND-096
#[test]
fn the_cover_is_tested_against_the_terrain_depth() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let base = plan();
    let mut r = renderer(&ctx, &base);
    r.render(&ctx, &base, false).unwrap();
    let before = pixels(&r, &ctx);
    // The same cell, but 40 m *behind* the camera's terrain: moved far past the planet's surface along the view, deep inside the terrain's depth range.
    let (mut cell, mut draw) = cell_in_front(&base);
    let deep = PlanetFixed(Vec3::new(0.0, 0.0, 0.0) + base.camera.position.0 + base.camera.forward.normalized() * 1.0e7);
    cell.origin = deep;
    draw.origin = deep;
    r.cover_inbox().upload(KEY, Arc::new(cell));
    let (_, stats) = r.render(&ctx, &with_cover(base.clone(), vec![draw]), false).unwrap();
    assert_eq!(stats.cover.cells_drawn, 1, "the cell is drawn (recorded) ...");
    assert_eq!(differing(&before, &pixels(&r, &ctx)), 0, "... and every fragment of it is behind the terrain: the depth test hides it");
}
