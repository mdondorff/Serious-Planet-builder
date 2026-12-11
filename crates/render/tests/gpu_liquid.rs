//! Tier C: the surface material's per-pixel liquid depth on the GPU (REND-092, TEST-233). The dominant-material view (REND-080) of one plan is drawn with
//! the function on, the nodes' words built as the material plan builds them (`sea_levels`, then `build_part`), over the plan's tiles with a channel block
//! set to a uniform bake (`pack_channel_word`):
//! - the fill reaches the material through the production call (`material_drivers` passes the channel block's fill, never its erosion): tiles baked with
//!   only an erosion depth draw the frame of tiles with no bake, tiles baked with a fill depth of 4 m do not;
//! - every node a lake node of the water plan at a level above all its ground, over tiles with no fill: the frame of no water (a lake is the fragment's fill
//!   depth, never its node's level: REND-080 drew the whole node as under the lake, a node-shaped block);
//! - every node a sea node at that level: the frame differs (the sea term reaches the material).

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
use planet_generators::drivers::{encode_depth, pack_channel_word};
use planet_generators::height::{HeightField, Reference};
use planet_render::{AdapterPolicy, GpuContext, TerrainRenderer};
use planet_world_def::surface_material::SurfaceMaterialTable;

const R: f64 = 6_371_000.0;
const SIZE: (u32, u32) = (160, 90);
const CELLS: u32 = 16;
const EV: f32 = 14.5;
/// A level above every height of the reference field near the view: the whole frame is under it.
const HIGH_LEVEL_M: f32 = 9_000.0;
/// A bake's depth past the seabed's response (the Earth table's seabed is full from 1 m of liquid).
const BAKED_M: f64 = 4.0;

/// Upload (or replace) the plan's tiles with every channel texel the word of `fill_m` and `erosion_m`.
fn upload(ctx: &GpuContext, r: &mut TerrainRenderer, plan: &TerrainPlan, field: &Reference, fill_m: f64, erosion_m: f64) {
    let word = pack_channel_word(encode_depth(fill_m), encode_depth(erosion_m));
    for n in &plan.nodes {
        r.evict(n.tile);
        let mut t = compact_tile_field(field, &TangentWarp, n.tile, CELLS, R);
        t.channel_words.fill(word);
        r.upload_tile(ctx, &t).expect("upload");
    }
}

// spec: REND-092, TEST-233
#[test]
fn the_material_reads_the_fill_and_a_lake_node_adds_no_liquid_beyond_it_while_a_sea_node_does() {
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
    let block_slots = (n as u32 + 64).max(256);
    let pool = compact_format_pool_with((256 << 20) + 4 * u64::from(block_slots) * slot_bytes(CELLS), CELLS, block_slots, 1).expect("pool");
    let mut r = TerrainRenderer::with_pools(&ctx, SIZE, CELLS, pool);
    r.enable_lit(&ctx);
    let draw = |r: &mut TerrainRenderer, levels: Vec<Option<f32>>| {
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
    let differing = |a: &[u8], b: &[u8]| a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0).filter(|(x, y)| x != y).count();
    let all = (SIZE.0 * SIZE.1) as usize;
    // No bake: the dry frame, a lake over it, the sea over it.
    upload(&ctx, &mut r, &plan, &field, 0.0, 0.0);
    let dry = draw(&mut r, sea_levels(None, n));
    let lake = draw(&mut r, sea_levels(Some(&with_water(true)), n));
    let sea = draw(&mut r, sea_levels(Some(&with_water(false)), n));
    // An erosion depth alone, then a fill depth alone, no water.
    upload(&ctx, &mut r, &plan, &field, 0.0, BAKED_M);
    let eroded = draw(&mut r, sea_levels(None, n));
    upload(&ctx, &mut r, &plan, &field, BAKED_M, 0.0);
    let filled = draw(&mut r, sea_levels(None, n));
    let (lake_px, sea_px, eroded_px, filled_px) =
        (differing(&dry, &lake), differing(&dry, &sea), differing(&dry, &eroded), differing(&dry, &filled));
    eprintln!("{n} nodes, {all} pixels changed against the dry frame: lake {lake_px}, sea {sea_px}, erosion only {eroded_px}, fill only {filled_px}");
    assert_eq!(eroded_px, 0, "the erosion depth moved {eroded_px} pixels: the material reads it as the liquid (REND-092 reads the fill)");
    assert!(filled_px > all / 2, "a fill of {BAKED_M} m moved only {filled_px} pixels: the material does not read the fill");
    assert_eq!(lake_px, 0, "a lake node drew liquid from its level ({lake_px} pixels): a node-shaped block (REND-092)");
    assert!(sea_px > all / 2, "the sea term reached only {sea_px} pixels: the view does not show the liquid");
}
