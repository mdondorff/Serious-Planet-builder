//! Tier C: the rain map through the renderer (REND-097): the texture follows the key a plan names, a stale node reads its own climate block, and a map the renderer does not hold is refused.

use planet_core::cube::TangentWarp;
use planet_frame::look::shading::ShadeView;
use planet_frame::look::LitPlan;
use planet_frame::pool::compact_format_pool_with;
use planet_frame::rain_map::RainMapPart;
use planet_frame::{plan_terrain, scripted_views, LodParams, TerrainPlan, TerrainRequest, TerrainView};
use planet_generators::climate::f16_from_f32;
use planet_generators::compact::{compact_tile_field, slot_bytes};
use planet_generators::height::Reference;
use planet_generators::rain_map::{RainMap, RAIN_MAP_MAX_LEVEL};
use planet_render::{AdapterPolicy, ExecError, GpuContext, TerrainRenderer};
use std::sync::Arc;

const R: f64 = 6_371_000.0;
const SIZE: (u32, u32) = (128, 96);
const CELLS: u32 = 16;

/// A map of `cells` cells that reads `mm` everywhere.
fn even(cells: u32, mm: f32) -> Arc<RainMap> {
    Arc::new(RainMap::from_codes(cells, vec![f16_from_f32(mm); (6 * (cells + 1) * (cells + 1)) as usize]).unwrap())
}

// spec: REND-097
#[test]
fn the_renderer_draws_the_map_a_plan_names_and_a_stale_nodes_own_rain() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let (_, camera) = scripted_views(R, 4.0 / 3.0, 1)[0];
    let lod = LodParams { cells: CELLS, viewport_h_px: 96.0, tau_px: 2.5, ..LodParams::earth_1080p() };
    let mut plan =
        plan_terrain(&TerrainRequest { camera, size: SIZE, view: TerrainView::Level, lod, face_mapping: "tangent-v1".into(), seed: 1 })
            .unwrap();
    assert!(plan.nodes.iter().any(|n| n.tile.level() <= RAIN_MAP_MAX_LEVEL), "the orbit view draws far tiles");
    let mut lit = LitPlan::fixed(15.0);
    lit.view = ShadeView::Precipitation;
    plan.lit = Some(lit);
    let block_slots = 24 * 24;
    let pool = compact_format_pool_with((128 << 20) + 4 * u64::from(block_slots) * slot_bytes(CELLS), CELLS, block_slots, 1).unwrap();
    let mut r = TerrainRenderer::with_pools(&ctx, SIZE, CELLS, pool);
    r.enable_lit(&ctx);
    for n in &plan.nodes {
        if r.slot_of(n.tile).is_none() {
            r.upload_tile(&ctx, &compact_tile_field(&Reference(1), &TangentWarp, n.tile, CELLS, R)).unwrap();
        }
    }
    let with = |rain: Option<RainMapPart>| TerrainPlan { rain, ..plan.clone() };
    let mut draw = |p: &TerrainPlan| {
        r.render(&ctx, p, false)?;
        Ok::<Vec<[u32; 4]>, ExecError>(r.lit_path().unwrap().read_hdr(&ctx).iter().map(|px| px.map(f32::to_bits)).collect())
    };
    let changed = |a: &[[u32; 4]], b: &[[u32; 4]]| a.iter().zip(b).filter(|(x, y)| x != y).count();

    let own = draw(&with(None)).unwrap();
    // Two maps of different size and rain: each is on the texture in the frame that names it.
    let (dry, wet) = (even(64, 100.0), even(512, 3_000.0));
    let on_dry = draw(&with(Some(RainMapPart::new(&dry)))).unwrap();
    let on_wet = draw(&with(Some(RainMapPart::new(&wet)))).unwrap();
    let ground = changed(&own, &on_dry);
    assert!(ground > 1_000, "the map colours the globe: {ground} pixels");
    assert!(changed(&on_dry, &on_wet) > 1_000, "another map is drawn at once");
    assert_eq!(draw(&with(Some(RainMapPart::new(&dry)))).unwrap(), on_dry, "and the first again");

    // Every node stale: the tiles' own rain, bit for bit.
    let all = RainMapPart { stale: (0..plan.nodes.len() as u32).collect(), ..RainMapPart::new(&dry) };
    assert_eq!(draw(&with(Some(all))).unwrap(), own);

    // A plan read from text carries no map: it draws the resident one and is refused with any other key.
    let named = |key| RainMapPart { key, stale: Vec::new(), map: None };
    assert_eq!(draw(&with(Some(named(dry.key())))).unwrap(), on_dry);
    assert_eq!(draw(&with(Some(named(wet.key())))).unwrap_err(), ExecError::MissingRainMap(wet.key()));
}
