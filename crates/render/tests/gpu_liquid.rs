//! Tier C: the surface material's per-pixel liquid depth on the GPU (REND-092, TEST-233). The dominant-material view (REND-080) of one plan
//! is drawn with the nodes' words built as the material plan builds them (`sea_levels`, then `build_part`), with the function on:
//! - every node a lake node of the water plan at a level above all its ground, on tiles with no bake (fill 0): the frame equals the frame without water
//!   byte for byte (a lake is the fragment's fill depth, never its node's level: REND-080 drew the whole node as under the lake, a node-shaped block);
//! - every node a sea node at that level: the frame differs (the sea term reaches the material), so the comparison above sees the liquid at all.

use planet_core::cube::TangentWarp;
use planet_core::{PlanetFixed, Vec3};
use planet_frame::camera::Camera;
use planet_frame::look::materials::MaterialParams;
use planet_frame::look::shading::ShadeView;
use planet_frame::look::water::WaterLook;
use planet_frame::look::LitPlan;
use planet_frame::pool::compact_format_pool_with;
use planet_frame::surface_material::{build_part, pack_table, sea_levels};
use planet_frame::water::{empty_water_plan, WaterNode};
use planet_frame::{plan_terrain_cached, LodParams, SelectionCache, TerrainPlan, TerrainRequest, TerrainView};
use planet_generators::compact::{compact_tile_field, slot_bytes};
use planet_generators::height::{HeightField, Reference};
use planet_render::{AdapterPolicy, GpuContext, TerrainRenderer};
use planet_world_def::surface_material::SurfaceMaterialTable;

const R: f64 = 6_371_000.0;
const SIZE: (u32, u32) = (160, 90);
const CELLS: u32 = 16;
const EV: f32 = 14.5;
/// A level above every height of the reference field near the view: the whole frame is under it.
const HIGH_LEVEL_M: f32 = 9_000.0;

/// A renderer with the lit path and the plan's tiles (no bake: fill 0), drawn once per plan below (the pipelines are made once).
fn renderer(ctx: &GpuContext, plan: &TerrainPlan, field: &Reference) -> TerrainRenderer {
    let block_slots = (plan.nodes.len() as u32 + 64).max(256);
    let pool = compact_format_pool_with((256 << 20) + 4 * u64::from(block_slots) * slot_bytes(CELLS), CELLS, block_slots, 1).expect("pool");
    let mut r = TerrainRenderer::with_pools(ctx, SIZE, CELLS, pool);
    r.enable_lit(ctx);
    for n in &plan.nodes {
        if r.slot_of(n.tile).is_none() {
            r.upload_tile(ctx, &compact_tile_field(field, &TangentWarp, n.tile, CELLS, R)).expect("upload");
        }
    }
    r
}

// spec: REND-092, TEST-233
#[test]
fn a_lake_node_adds_no_liquid_beyond_the_fill_and_a_sea_node_does() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = Reference(1);
    let up = Vec3::new(0.3, 0.2, 0.93).normalized();
    let ground = field.height(up);
    let camera = Camera::looking_at_centre(PlanetFixed(up * (R + ground + 3_000.0)), Vec3::new(0.0, 0.0, 1.0), 1.0, 16.0 / 9.0, 1.0);
    let lod = LodParams { cells: CELLS, viewport_h_px: f64::from(SIZE.1), tau_px: 2.5, max_level: 20, ..LodParams::earth_1080p() };
    let mut plan = plan_terrain_cached(
        &TerrainRequest { camera, size: SIZE, view: TerrainView::Level, lod, face_mapping: "tangent-v1".into(), seed: 1 },
        &field,
        &mut SelectionCache::new(),
    )
    .expect("plan");
    assert!(plan.nodes.len() > 4, "{} nodes", plan.nodes.len());
    let mut lit = LitPlan::fixed(EV);
    lit.materials = MaterialParams::EARTH;
    lit.view = ShadeView::SurfaceMaterial;
    plan.lit = Some(lit);
    // The Earth table without its overlays: the fixture's tiles carry no climate, so the snow overlay would hold every pixel; the substrates decide
    // between dry ground and the seabed by the liquid depth.
    let mut table = SurfaceMaterialTable::earth();
    table.overlays.clear();
    // A distinct albedo per material, so the view tells them apart.
    let appearance: Vec<[f32; 4]> = (0..table.materials.len()).map(|k| [0.08 + 0.1 * k as f32, 0.5 - 0.05 * k as f32, 0.3, 0.5]).collect();
    let n = plan.nodes.len();
    // A surface type with a rule (rule word 0 draws the fallback, which reads no driver).
    let (_, slots) = pack_table(&table, &appearance, true).expect("table");
    let rule = slots[0];
    let with_water = |lake: bool| {
        let mut w = empty_water_plan(&WaterLook::EARTH);
        w.nodes = (0..n as u32)
            .map(|k| WaterNode { node: k, level_m: HIGH_LEVEL_M, liquid: 0, phases: [0.0; 4], spacing_m: 1.0, mask: None, lake })
            .collect();
        w
    };
    let mut r = renderer(&ctx, &plan, &field);
    let mut draw = |levels: Vec<Option<f32>>| {
        let (part, dropped) = build_part(&table, &appearance, true, R, &vec![Some(rule); n], &levels).expect("part");
        assert_eq!(dropped, 0);
        let mut p = plan.clone();
        p.surface_material = Some(part);
        // Two renders: the second sees the settled exposure.
        for _ in 0..2 {
            r.render(&ctx, &p, false).expect("render");
        }
        r.read_color(&ctx).rgba
    };
    let dry = draw(sea_levels(None, n));
    let lake = draw(sea_levels(Some(&with_water(true)), n));
    let sea = draw(sea_levels(Some(&with_water(false)), n));
    let differing = |a: &[u8], b: &[u8]| a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0).filter(|(x, y)| x != y).count();
    let (lake_px, sea_px) = (differing(&dry, &lake), differing(&dry, &sea));
    eprintln!("{n} nodes: lake nodes change {lake_px} pixels, sea nodes {sea_px} of {}", SIZE.0 * SIZE.1);
    assert_eq!(lake_px, 0, "a lake node drew liquid from its level ({lake_px} pixels): a node-shaped block (REND-092)");
    assert!(sea_px > (SIZE.0 * SIZE.1 / 2) as usize, "the sea term reached only {sea_px} pixels: the view does not show the liquid");
}
