//! VIEW-006, VIEW-070, TEST-257, tier A: a window opened small and then grown asks for the tiles of a window opened at that size, so R stays under
//! the viewer's cap of resident tiles and a turn and back drops nothing. Fakes and counts only (CON-20).

#[path = "support/sched.rs"]
mod sched;

use planet_core::cube::TangentWarp;
use planet_core::TileId;
use planet_frame::pipeline::DrawKind;
use planet_frame::upload::UploadBudget;
use planet_frame::{residency_set_field, LodParams, SelectionCache};
use planet_generators::height::Reference;
use sched::{here, loop_rig_for, request_with, LoopRig, FRAME_MS};

/// The viewer's cap of resident tiles (VIEW-070).
const CAP: usize = 24_000;

/// The viewer's start: a window 720 high at `--tau 6`, which is 6 px of 1440 (3 px of 720). Tiles of 16 cells down to level 16.
fn start() -> LodParams {
    LodParams {
        cells: 16,
        viewport_h_px: 720.0,
        tau_px: 3.0,
        max_level: 16,
        min_level: 0,
        max_height_m: 9_000.0,
        ..LodParams::earth_1080p()
    }
}

// spec: VIEW-006
#[test]
fn the_tolerance_keeps_its_share_of_the_height() {
    let base = start();
    for height in [1u32, 480, 720, 1080, 1440, 1600, 2160] {
        let lod = base.for_target_height(height);
        assert_eq!(lod.viewport_h_px, f64::from(height));
        assert!((lod.viewport_h_px / lod.tau_px - 240.0).abs() < 1e-9, "{height}: {}", lod.viewport_h_px / lod.tau_px);
        assert_eq!(
            LodParams { viewport_h_px: base.viewport_h_px, tau_px: base.tau_px, ..lod.clone() },
            base,
            "{height}: nothing else changes"
        );
        lod.validate().expect("the ratio of the start is valid at every height");
    }
    assert_eq!(base.for_target_height(1440).tau_px, 6.0, "the parameters of a window opened 1440 high");
    assert_eq!(base.for_target_height(720), base);
}

/// Frames at `deg` until the view is exact and no work is left: (tiles of the view, tiles dispatched, tiles evicted).
fn settle(rig: &mut LoopRig, lod: &LodParams, deg: f64) -> (Vec<TileId>, u64, u64) {
    let req = request_with(lod.clone(), here(), deg.to_radians(), 0.15);
    let (mut dispatched, mut evicted) = (0, 0);
    for frame in 0..4_000 {
        rig.clock.advance(FRAME_MS);
        let f = rig.lp.begin_frame(&req, &mut rig.sink).expect("the frame");
        rig.plan_spawner.run(2);
        rig.tile_spawner.run(64);
        dispatched += f.counts.dispatched;
        evicted += f.counts.evicted;
        if frame > 3 && f.counts.queued == 0 && f.counts.in_flight == 0 && f.pipeline.draw.kind == DrawKind::Exact {
            return (f.pipeline.draw.plan.nodes.iter().map(|n| n.tile).collect(), dispatched, evicted);
        }
    }
    panic!("the view did not settle in 4,000 frames");
}

// spec: TEST-257, VIEW-006, VIEW-070
#[test]
fn a_grown_window_keeps_the_first_view_over_a_turn_and_back() {
    let lod = start().for_target_height(1440);
    let r = residency_set_field(&TangentWarp, here(), &Reference(1), &lod, &mut SelectionCache::new()).len();
    let mut rig = loop_rig_for(lod.clone(), CAP, false, 9_168, UploadBudget::default());
    let (first, _, _) = settle(&mut rig, &lod, 0.0);
    let (_, out_loaded, out_evicted) = settle(&mut rig, &lod, 10.0);
    let resident = rig.lp.resident();
    let dropped = first.iter().filter(|t| !resident.contains_key(t)).count();
    let (_, back_loaded, back_evicted) = settle(&mut rig, &lod, 0.0);
    let table = format!(
        "R {r} tiles (cap {CAP}), view {} tiles; dropped of the first view {dropped}; turned: loaded {out_loaded}, evicted {out_evicted}; \
         back: loaded {back_loaded}, evicted {back_evicted}",
        first.len()
    );
    println!("test257: {table}");
    assert!(r > CAP / 2 && r <= CAP, "{table}");
    assert_eq!((dropped, out_loaded, out_evicted, back_loaded, back_evicted), (0, 0, 0, 0, 0), "{table}");
}
