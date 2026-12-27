//! LOD-017, STRM-005, STRM-016, TEST-256, tier A: what a frame draws and what the streamer does while the camera turns and flies. Fakes only, and
//! counts only (CON-20): the benchmark gates work and never a time, so it holds on any CI runner.

#[path = "support/sched.rs"]
mod sched;

use planet_core::cube::TangentWarp;
use planet_core::{PlanetFixed, TileId, Vec3};
use planet_frame::managed::ManagedFrame;
use planet_frame::pipeline::{draw_plan_with, DrawKind, ResidentRecords};
use planet_frame::terrain::TileState;
use planet_frame::upload::UploadBudget;
use planet_frame::{plan_terrain_field, residency_set_field, LodParams, SelectionCache, TerrainPlan, TerrainRequest, TileBounds};
use planet_generators::height::{layer_noise_bounds_turned, layer_noise_turned, HeightField, Reference};
use sched::{here, loop_rig_for, request_with, track, LoopRig, FRAME_MS};
use std::collections::{BTreeMap, HashMap};

/// Tiles of 16 cells down to level 16 at the viewer's tolerance (viewport / tau 240): R is about 22,000 tiles.
fn lod() -> LodParams {
    LodParams {
        cells: 16,
        viewport_h_px: 1440.0,
        tau_px: 6.0,
        max_level: 16,
        min_level: 0,
        max_height_m: 9_000.0,
        ..LodParams::earth_1080p()
    }
}

/// The exact nodes above the render floor that carry no morph interval (their geometry is not the plan's), and all exact nodes above the floor.
fn unmorphed(plan: &TerrainPlan, floor: u8) -> (usize, usize) {
    let exact = plan.nodes.iter().filter(|n| n.state == TileState::Exact && n.tile.level() > floor);
    exact.fold((0, 0), |(bad, all), n| (bad + usize::from(n.morph_end_m >= 1.0e29), all + 1))
}

fn step(rig: &mut LoopRig, req: &TerrainRequest, tile_jobs: usize) -> ManagedFrame {
    rig.clock.advance(FRAME_MS);
    let f = rig.lp.begin_frame(req, &mut rig.sink).expect("the frame");
    rig.plan_spawner.run(2);
    rig.tile_spawner.run(tile_jobs);
    f
}

/// Frames at `req` until the drawn frame is the exact plan: (frames, tiles dispatched, tiles evicted).
fn until_exact(rig: &mut LoopRig, req: &TerrainRequest) -> (u64, u64, u64) {
    let (mut dispatched, mut evicted) = (0, 0);
    for frames in 1..=4_000 {
        let f = step(rig, req, 64);
        dispatched += f.counts.dispatched;
        evicted += f.counts.evicted;
        if f.pipeline.draw.kind == DrawKind::Exact {
            return (frames, dispatched, evicted);
        }
    }
    panic!("the view did not become exact in 4,000 frames");
}

/// Steep ground with wide bounds: ten octaves from 100 km to 200 m, 3 km high.
struct Mountains;
const OCTAVES: u32 = 10;
/// 0.5 to the power `o`, exact.
fn half_pow(o: u32) -> f64 {
    1.0 / f64::from(1u32 << o)
}
impl Mountains {
    fn weight() -> f64 {
        (0..OCTAVES).map(half_pow).sum()
    }
}
impl HeightField for Mountains {
    fn height(&self, d: Vec3) -> f64 {
        let octave = |o: u32| half_pow(o) * layer_noise_turned(7, 0x4c41, o, d * (400.0 / half_pow(o)));
        3_000.0 * (0..OCTAVES).map(octave).sum::<f64>() / Mountains::weight()
    }
    fn height_bounds(&self, centre: Vec3, angular_radius: f64) -> (f64, f64) {
        let (mut lo, mut hi) = (0.0, 0.0);
        for o in 0..OCTAVES {
            let (l, h) = layer_noise_bounds_turned(7, 0x4c41, o, centre, angular_radius, 400.0 / half_pow(o));
            lo += half_pow(o) * l;
            hi += half_pow(o) * h;
        }
        (3_000.0 * lo / Mountains::weight(), 3_000.0 * hi / Mountains::weight())
    }
    fn seed(&self) -> u64 {
        1
    }
    fn implementation_id(&self) -> &'static str {
        "test-mountains"
    }
    fn version(&self) -> u32 {
        1
    }
    fn max_abs_height_m(&self) -> f64 {
        3_000.0
    }
}

// spec: LOD-017, STRM-016
#[test]
fn with_r_resident_the_cover_morphs_as_the_plan_of_its_camera_does() {
    let fields: [(&str, &(dyn HeightField + Sync)); 2] = [("reference", &Reference(1)), ("mountains", &Mountains)];
    for (name, field) in fields {
        let p = lod();
        let mut cache = SelectionCache::new();
        let r = residency_set_field(&TangentWarp, here(), field, &p, &mut cache);
        let records = ResidentRecords::new(field, &TangentWarp, &p);
        let held: HashMap<TileId, _> = r.tiles.iter().map(|e| (e.tile, records.record(e.tile))).collect();
        for k in 0..8 {
            let req = request_with(p.clone(), here(), f64::from(k) * std::f64::consts::FRAC_PI_4, 0.15);
            let plan = plan_terrain_field(&req, field).expect("the plan");
            // No base plan: the frame is drawn from the cover.
            let cover = draw_plan_with(&req, None, &held, &r.bounds).expect("the cover");
            assert_eq!(cover.kind, DrawKind::Cover, "{name} view {k}");
            let intervals = |p: &TerrainPlan| -> BTreeMap<TileId, (f32, f32)> {
                p.nodes.iter().map(|n| (n.tile, (n.morph_start_m, n.morph_end_m))).collect()
            };
            let (got, want) = (intervals(&cover.plan), intervals(&plan));
            assert_eq!(got.keys().collect::<Vec<_>>(), want.keys().collect::<Vec<_>>(), "{name} view {k}: other nodes");
            for (tile, (start, end)) in &want {
                let (s, e) = got[tile];
                assert_eq!(e, *end, "{name} view {k}: {tile:?} ends its morph at {e} m, the plan at {end} m");
                // R's start is the largest over the leaves of every direction, the plan's over those in view: never earlier, and at most 6 % of the end later.
                assert!(
                    s >= *start && s - start <= 0.06 * end.min(1.0e9),
                    "{name} view {k}: {tile:?} starts at {s} m, the plan at {start} m, end {end} m"
                );
            }
        }
    }
}

// spec: LOD-017
#[test]
fn a_stand_in_a_root_and_a_level_without_a_leaf_do_not_morph() {
    let p = lod();
    let field = Mountains;
    let r = residency_set_field(&TangentWarp, here(), &field, &p, &mut SelectionCache::new());
    let records = ResidentRecords::new(&field, &TangentWarp, &p);
    let req = request_with(p.clone(), here(), 0.0, 0.15);
    // Every third of the finest tiles is missing: their parents stand in.
    let finest = r.tiles.iter().map(|e| e.tile.level()).max().expect("tiles");
    let present = |i: usize, t: TileId| t.level() < finest || !i.is_multiple_of(3);
    let held: HashMap<TileId, _> =
        r.tiles.iter().enumerate().filter(|(i, e)| present(*i, e.tile)).map(|(_, e)| (e.tile, records.record(e.tile))).collect();
    let cover = draw_plan_with(&req, None, &held, &r.bounds).expect("the cover");
    assert_eq!(cover.kind, DrawKind::Cover);
    let (mut stand_ins, mut exact) = (0, 0);
    for n in cover.plan.nodes.iter().filter(|n| n.tile.level() > p.floor_level()) {
        let interval = (n.morph_start_m, n.morph_end_m);
        if n.state == TileState::Exact {
            exact += 1;
            assert!(n.morph_end_m < 1.0e29, "{:?} is exact and has {interval:?}", n.tile);
        } else {
            stand_ins += 1;
            assert_eq!(interval, (1.0e30, 1.0e30), "{:?} stands in", n.tile);
        }
    }
    assert!(stand_ins > 10 && exact > 1_000, "{stand_ins} stand-ins, {exact} exact nodes: the check does not exercise its case");
    // Bounds without a selection have a leaf of no level.
    let bare = draw_plan_with(&req, None, &held, &TileBounds::default()).expect("the cover without a selection");
    assert!(bare.plan.nodes.iter().all(|n| (n.morph_start_m, n.morph_end_m) == (1.0e30, 1.0e30)));
    // From 30,000 km the view is the roots of a floor of 3 and nothing finer.
    let high = LodParams { min_level: 3, ..lod() };
    let far = PlanetFixed(here().0 * ((high.radius_m + 3.0e7) / high.radius_m));
    let r = residency_set_field(&TangentWarp, far, &field, &high, &mut SelectionCache::new());
    let records = ResidentRecords::new(&field, &TangentWarp, &high);
    let held: HashMap<TileId, _> = r.tiles.iter().map(|e| (e.tile, records.record(e.tile))).collect();
    let roots = draw_plan_with(&request_with(high.clone(), far, 0.0, 1.4), None, &held, &r.bounds).expect("the cover of roots");
    let count = roots.plan.nodes.iter().filter(|n| n.tile.level() == high.floor_level()).count();
    assert!(count > 10, "{count} roots drawn: the check does not exercise its case");
    for n in roots.plan.nodes.iter().filter(|n| n.tile.level() == high.floor_level()) {
        assert_eq!((n.morph_start_m, n.morph_end_m), (1.0e30, 1.0e30), "{:?} is a root", n.tile);
    }
}

// spec: TEST-256, LOD-017, STRM-015
#[test]
fn work_of_a_turn_and_back_and_of_a_flight() {
    let mut rows: Vec<(&str, u64, u64)> = Vec::new();
    // Twice the viewer's tolerance: R is about 7,000 tiles, so the script fits the time limit of a tier-A test on a slow runner.
    let p = LodParams { tau_px: 12.0, ..lod() };
    let floor = p.floor_level();

    // 1. A loaded place: turn 10 degrees in ten frames, load, turn back.
    let r = residency_set_field(&TangentWarp, here(), &Reference(1), &p, &mut SelectionCache::new()).len();
    let mut rig = loop_rig_for(p.clone(), r + 1_000, false, 9_168, UploadBudget::default());
    let view = |deg: f64| request_with(p.clone(), here(), deg.to_radians(), 0.15);
    for _ in 0..3_000 {
        let f = step(&mut rig, &view(0.0), 64);
        if f.counts.resident >= r && f.counts.queued == 0 && f.counts.in_flight == 0 && f.pipeline.draw.kind == DrawKind::Exact {
            break;
        }
    }
    let (mut bad, mut nodes, mut moved) = (0, 0, 0);
    for k in 0..20 {
        let f = step(&mut rig, &view(if k < 10 { f64::from(k + 1) } else { f64::from(19 - k) }), 64);
        let (b, n) = unmorphed(&f.pipeline.draw.plan, floor);
        (bad, nodes, moved) = (bad + b as u64, nodes + n as u64, moved + f.counts.dispatched + f.counts.evicted);
    }
    let (settle, dispatched, evicted) = until_exact(&mut rig, &view(0.0));
    assert!(nodes > 10_000, "the turn draws {nodes} exact nodes: the check does not exercise its case");
    rows.push(("turn: exact nodes drawn without the plan's morph", bad, 0));
    rows.push(("turn: tiles loaded or evicted, there and back", moved + dispatched + evicted, 0));
    rows.push(("turn: frames until the first view is exact again", settle, 2));

    // 2. From the loaded place (the pool is all but full) a flight of 240 km, then stop; turn once the view (not R) is loaded.
    let (mut bad, mut nodes, mut covers, mut out) = (0, 0, 0, 0);
    for k in 0..120 {
        let f = step(&mut rig, &request_with(p.clone(), track(f64::from(k) * 2_000.0, 800.0), 0.0, 0.15), 64);
        let (b, n) = unmorphed(&f.pipeline.draw.plan, floor);
        (bad, nodes, out) = (bad + b as u64, nodes + n as u64, out + f.counts.evicted);
        covers += u64::from(f.pipeline.draw.kind == DrawKind::Cover);
        assert_eq!(f.pipeline.draw.blank, 0, "frame {k} of the flight is blank somewhere");
    }
    assert!(
        covers > 50 && out > 1_000 && nodes > 2_000,
        "the flight draws {covers} covers, {nodes} exact nodes and evicts {out} tiles: the check does not exercise its case"
    );
    rows.push(("flight: exact nodes drawn without the plan's morph", bad, 0));
    let stop = |deg: f64| request_with(p.clone(), track(119.0 * 2_000.0, 800.0), deg.to_radians(), 0.15);
    until_exact(&mut rig, &stop(0.0));
    let first: Vec<TileId> = step(&mut rig, &stop(0.0), 64).pipeline.draw.plan.nodes.iter().map(|n| n.tile).collect();
    until_exact(&mut rig, &stop(10.0));
    let resident = rig.lp.resident();
    rows.push((
        "after the flight, turned 10 degrees: tiles of the first view no longer resident",
        first.iter().filter(|t| !resident.contains_key(t)).count() as u64,
        0,
    ));

    let table: Vec<String> =
        rows.iter().map(|(what, n, most)| format!("{what}: {n} (at most {most}) {}", if n <= most { "ok" } else { "FAIL" })).collect();
    println!("test256: R {r} tiles\n{}", table.join("\n"));
    assert!(rows.iter().all(|(_, n, most)| n <= most), "the work of a turn or a flight rose:\n{}", table.join("\n"));
}
