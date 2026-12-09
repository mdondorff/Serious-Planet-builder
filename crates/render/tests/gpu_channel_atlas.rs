//! Tier C, STRM-090 (TEST-221): the fine-channel atlas through the lit terrain pass. A plan whose nodes name atlas slots of a constant value draws the soil, fill and erosion depth views from the atlas where it drew the blocks' neutral
//! zeros before (the pixels change), a frame after a frame with the atlas is the frame of a plan without one (the word is in the tile reference every frame: no stale slot), a slot written by one frame is read by the next without
//! its texels (one atlas for the ring), and a malformed atlas part is a plan error, not a panic.

use planet_core::cube::TangentWarp;
use planet_core::{PlanetFixed, Vec3};
use planet_frame::channel_atlas::{AtlasNode, ChannelAtlasPlan};
use planet_frame::look::shading::ShadeView;
use planet_frame::look::LitPlan;
use planet_frame::pool::compact_format_pool_with;
use planet_frame::{plan_terrain_field, Camera, LodParams, TerrainPlan, TerrainRequest, TerrainView};
use planet_generators::channel_atlas::{slot_word, SLOT_BYTES, SLOT_W};
use planet_generators::compact::compact_tile_field;
use planet_generators::height::{HeightField, Reference};
use planet_render::exec::ExecError;
use planet_render::{AdapterPolicy, GpuContext, TerrainRenderer, ATLAS_SLOTS};
use planet_streaming::PoolConfig;

const R: f64 = 6_371_000.0;
const CELLS: u32 = 16;
const SIZE: (u32, u32) = (256, 160);
const EV: f32 = 14.0;

fn lod() -> LodParams {
    LodParams {
        cells: CELLS,
        viewport_h_px: 2.0 * f64::from(SIZE.1).max(128.0),
        tau_px: 4.0,
        max_level: 26,
        max_height_m: 40_000.0,
        ..LodParams::earth_1080p()
    }
}

fn pool() -> PoolConfig {
    let block_slots = 40 * 40;
    compact_format_pool_with(
        (128 << 20) + 4 * u64::from(block_slots) * planet_generators::compact::slot_bytes(CELLS),
        CELLS,
        block_slots,
        1,
    )
    .unwrap()
}

fn scene() -> (TerrainPlan, Reference) {
    let field = Reference(1);
    let d = Vec3::new(1.0, 0.2, 0.1).normalized();
    let heading = Vec3::new(0.0, 0.0, 1.0).cross(d).normalized();
    let camera =
        Camera::at_surface_point(PlanetFixed(d * (R + field.height(d) + 40.0)), heading, 25f64.to_radians(), 60f64.to_radians(), 1.6, 0.1);
    let plan = plan_terrain_field(
        &TerrainRequest { camera, size: SIZE, view: TerrainView::Level, lod: lod(), face_mapping: "tangent-v1".into(), seed: 1 },
        &field,
    )
    .unwrap();
    (plan, field)
}

fn renderer(ctx: &GpuContext, plan: &TerrainPlan, field: &Reference) -> TerrainRenderer {
    let mut r = TerrainRenderer::with_pools(ctx, SIZE, CELLS, pool());
    r.enable_lit(ctx);
    for n in &plan.nodes {
        if r.slot_of(n.tile).is_none() {
            r.upload_tile(ctx, &compact_tile_field(field, &TangentWarp, n.tile, CELLS, R)).unwrap();
        }
    }
    r
}

/// The texels of a slot of `n` cells with every cell holding the codes `rgb` (A 255), the rest zero.
fn slot_texels(n: usize, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = vec![0u8; SLOT_BYTES];
    for y in 0..n + 2 {
        for x in 0..n + 2 {
            let at = (y * SLOT_W + x) * 4;
            out[at..at + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    out
}

/// An atlas part with a slot for every node of the plan, each holding `rgb`; `with_texels` says whether the slots are written this frame.
fn atlas_of(plan: &TerrainPlan, rgb: [u8; 3], with_texels: bool) -> ChannelAtlasPlan {
    let texels = slot_texels(CELLS as usize, rgb);
    ChannelAtlasPlan {
        nodes: (0..plan.nodes.len() as u32)
            .map(|k| AtlasNode { node: k, slot: k, word: slot_word(k, CELLS as usize, false), texels: with_texels.then(|| texels.clone()) })
            .collect(),
        dropped: 0,
    }
}

fn frame(
    ctx: &GpuContext,
    r: &mut TerrainRenderer,
    plan: &TerrainPlan,
    view: ShadeView,
    atlas: Option<&ChannelAtlasPlan>,
) -> Vec<[f32; 4]> {
    let mut p = plan.clone();
    let mut lit = LitPlan::fixed(EV);
    lit.view = view;
    p.lit = Some(lit);
    p.channel_atlas = atlas.cloned();
    r.render(ctx, &p, false).unwrap();
    r.lit_path().unwrap().read_hdr(ctx)
}

fn changed(a: &[[f32; 4]], b: &[[f32; 4]]) -> usize {
    a.iter().zip(b).filter(|(x, y)| x.iter().zip(y.iter()).any(|(p, q)| (p - q).abs() > 1e-6)).count()
}

// spec: STRM-090, TEST-221
#[test]
fn a_plan_with_an_atlas_draws_the_soil_fill_and_erosion_views_from_it_and_the_next_frame_without_one_is_clean() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let (plan, field) = scene();
    let mut r = renderer(&ctx, &plan, &field);
    for (view, rgb) in [(ShadeView::SoilDepth, [90u8, 0, 0]), (ShadeView::FillDepth, [0, 200, 0]), (ShadeView::ErosionDepth, [0, 0, 160])] {
        let base = frame(&ctx, &mut r, &plan, view, None);
        let atlas = atlas_of(&plan, rgb, true);
        let with = frame(&ctx, &mut r, &plan, view, Some(&atlas));
        let n = changed(&base, &with);
        assert!(n > 1000, "{view:?}: the atlas changes the pixels of the terrain ({n} of {})", base.len());
        // A frame whose atlas part names the same slots without their texels reads the slots the last frame wrote (one atlas for the ring).
        let again = frame(&ctx, &mut r, &plan, view, Some(&atlas_of(&plan, rgb, false)));
        assert_eq!(changed(&with, &again), 0, "{view:?}: a slot written by one frame is read by the next without its texels");
        // Without the atlas part the word is 0 again: the frame is the first frame's.
        let clean = frame(&ctx, &mut r, &plan, view, None);
        assert_eq!(changed(&base, &clean), 0, "{view:?}: the frame after the atlas is the frame without it");
    }
}

// spec: STRM-090, TEST-221
#[test]
fn a_malformed_atlas_part_is_a_plan_error_naming_the_fault() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let (plan, field) = scene();
    let mut r = renderer(&ctx, &plan, &field);
    let good = atlas_of(&plan, [10, 10, 10], true);
    let mut run = |atlas: ChannelAtlasPlan, what: &str, names: &str| {
        let mut p = plan.clone();
        p.lit = Some(LitPlan::fixed(EV));
        p.channel_atlas = Some(atlas);
        match r.render(&ctx, &p, false) {
            Err(ExecError::BadAtlasPlan(m)) => assert!(m.contains(names), "{what}: the error names the fault: {m}"),
            other => panic!("{what}: a plan error, not {other:?}"),
        }
    };
    let mut bad = good.clone();
    bad.nodes[0].node = plan.nodes.len() as u32;
    run(bad, "a node past the plan", "is not a node of the plan");
    let mut bad = good.clone();
    bad.nodes[0].slot = ATLAS_SLOTS;
    run(bad, "a slot past the atlas", "do not name a slot");
    let mut bad = good.clone();
    bad.nodes[0].word = slot_word(5, CELLS as usize, false);
    bad.nodes[0].slot = 6;
    run(bad, "a word that names another slot", "do not name a slot");
    let mut bad = good.clone();
    bad.nodes[0].texels = Some(vec![0u8; 12]);
    run(bad, "texels of the wrong size", "wrong size");
    let mut bad = good.clone();
    bad.nodes[1].slot = bad.nodes[0].slot;
    bad.nodes[1].word = bad.nodes[0].word;
    run(bad, "two nodes in one slot", "twice");
}
