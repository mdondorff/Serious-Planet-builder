//! Tier B: production-path work counts along a recorded camera path (TEST-252, S-Erosion-10 E2). The viewer's own pipelined loop
//! (`pathcount::run_path_counts` over `pipelined::run_script` in lockstep) drives one F9 path over a 256-cell in-memory world on the
//! software adapter; the counts it makes the world do are compared with those of `main`, per counter, with `<=`.
//!
//! The baseline `tests/data/test252-main.txt` is written by this test on `main` with `TEST252_WRITE_BASELINE=1`; a PR never rewrites it
//! to make a count pass (CON-31): a count that rose is a finding, a count that fell is recorded by the PR that lowered it.

use planet::pathcount::{run_path_counts, PathCounts};
use planet::worldfield::WorldTerrain;
use planet_core::cube::{FaceMapping, TangentWarp};
use planet_core::{Face, PlanetFixed, Vec3};
use planet_frame::pathlog::PathLog;
use planet_frame::pipeline::DrawKind;
use planet_frame::{Camera, LodParams, TerrainRequest, TerrainView};
use planet_generators::bake::tile::TileGrid;
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::height_fields::ErosionSwitch;
use planet_generators::water_halo::WaterHalo;
use planet_render::{AdapterPolicy, GpuContext};
use planet_world_def::WorldDefinition;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The recorded path: the 2026-12-17 F9 capture `frame-12418-path.txt` (S-GroundTex-8 flight), the moving part of it (from its 231st
/// sample, every 6th). Its poses lie over the real world's ground (lat -37.37, lon -162.40); over this synthetic world that place is
/// sea floor (-4500 m), where the local relief (land only) never acts, so the test flies the path rotated by [`LON_SHIFT_DEG`].
const PATH_TEXT: &str = include_str!("data/test252-path.txt");
/// FNV-1a 64 of the path file with carriage returns removed, and its pose count: the input is the recording.
const PATH_HASH: u64 = 0x92f9_f156_bf2e_4286;
const PATH_POSES: usize = 39;
/// The one transform of the recording: every pose (position, forward, up) rotated about the planet's polar axis (+z) by this angle, so
/// latitude, radius, altitude over the sphere and the path's shape stay those of the recording and the longitude moves from -162.40 to
/// 45.60, over the synthetic world's land (ground about 100 to 150 m at seed 7, res 256; the camera 443 to 684 m over the sphere).
const LON_SHIFT_DEG: f64 = 208.0;
/// The poses the test flies: 9 of the file's 39, spread evenly (`k * 38 / 8`, the first and the last included, so the path keeps its
/// shape): the owner's cut to stay inside the tier-B time limit (owner, 2026-12-21).
const FLOWN: [usize; 9] = [0, 4, 9, 14, 19, 23, 28, 33, 38];
const FLOWN_POSES: usize = FLOWN.len();
/// The main sha the frozen baseline was recorded at (with the TEST-252 counters on top).
const BASELINE_MAIN: &str = "9a7de332f";
const BASELINE_TEXT: &str = include_str!("data/test252-main.txt");
const SEED: u64 = 7;
/// The world variants: no relief table (the crease band) and the default Earth world's shipped recipe table (`worldfield::default_world`,
/// GEN-238), what the viewer draws on main since the cutover.
const VARIANTS: [&str; 2] = ["plain", "earth"];

/// Field builds the production path may make over this path with one shared field per revision (#2104): the one build of the world's
/// revision, the edits of the path (none: it is unedited) and the callers that legitimately build their own (none in `run_script`).
const EDITS: u64 = 0;
const LEGIT_CALLERS: u64 = 0;

/// The `.field()` callers of `crates/app/src` by file (the window's own loop is not run by this test; a field built only there would
/// escape the counts, so a new caller fails here until the table, and the spec detail of TEST-252, name it). Counts of the substring
/// `.field()` in the file, tests of the file included.
const FIELD_CALLERS: &[(&str, usize)] = &[
    ("coupledworld.rs", 3),
    ("editperf.rs", 11),
    ("editscale.rs", 3),
    ("envelopeperf.rs", 2),
    ("globalperf.rs", 3),
    ("framestep.rs", 1),
    ("horizonstep.rs", 1),
    ("horizonworld.rs", 1),
    ("lib.rs", 2), // 1 test-only caller moved to oracle_region_bake.rs (F6)
    ("pathreplay.rs", 1),
    ("pipelined.rs", 9),
    ("prefill.rs", 1),
    ("skeleton.rs", 9),
    ("stills.rs", 3),
    ("streamperf.rs", 8),
    ("window.rs", 4),
    ("worldfield.rs", 5),
];

fn fnv1a(text: &str) -> u64 {
    text.bytes().filter(|&b| b != b'\r').fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

fn world(variant: &str) -> Arc<WorldTerrain> {
    let def = match variant {
        "earth" => planet::worldfield::default_world(SEED, planet_core::EARTH_RADIUS_M),
        _ => WorldDefinition::single_planet(planet_core::EARTH_RADIUS_M, SEED),
    };
    // The local relief is a stage of the erosion field (GEN-230): without an erosion layer a relief table never reaches the planner.
    // An empty layer (as `examples/relief_timing.rs` uses) runs that field and its relief stage over the in-memory class base.
    let layer =
        ErosionLayer::new(Arc::new(ZeroLayer(TileGrid { cells: 98_304, tile: 768, halo: 64, radius_m: planet_core::EARTH_RADIUS_M })))
            .expect("the empty layer");
    let switch = ErosionSwitch {
        relief: None,
        layer: Arc::new(layer),
        sea_level_m: 0.0,
        channels: None,
        halo: Arc::new(WaterHalo::new(None)),
        plain_read: false,
    };
    Arc::new(WorldTerrain::open_class(def, 256).expect("the 256-cell world opens").with_erosion_switch(switch))
}

/// An erosion layer with no tiles: the field reads the base and applies the relief stage, nothing else.
struct ZeroLayer(TileGrid);

impl LayerSource for ZeroLayer {
    fn grid(&self) -> &TileGrid {
        &self.0
    }
    fn tile(&self, _face: Face, _ti: u32, _tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        Ok(None)
    }
    fn global_range(&self) -> (f64, f64) {
        (0.0, 0.0)
    }
    fn id(&self) -> u64 {
        1
    }
}

/// One request per pose of the path: the smoke's tile size (16 cells), tau 3, the production render floor and finest level.
fn requests(world: &WorldTerrain) -> Vec<TerrainRequest> {
    let field = world.field().expect("the field");
    let size = (256u32, 192u32);
    let lod = LodParams {
        cells: 16,
        viewport_h_px: f64::from(size.1),
        tau_px: 3.0,
        max_level: planet_frame::production_finest_level(16),
        radius_m: world.radius_m(),
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m()),
        ..LodParams::earth_1080p()
    };
    let lens = Camera {
        position: PlanetFixed(Vec3::new(0.0, 0.0, 0.0)),
        forward: Vec3::new(0.0, 0.0, 1.0),
        up: Vec3::new(0.0, 1.0, 0.0),
        fov_y_rad: lod.fov_y_rad,
        aspect: f64::from(size.0) / f64::from(size.1),
        near_m: 0.5,
    };
    let path = PathLog::from_text(PATH_TEXT).expect("the path parses");
    let samples: Vec<_> = path.samples().collect();
    FLOWN
        .iter()
        .map(|&k| samples[k])
        .map(|s| TerrainRequest {
            camera: rotate_camera(s.camera(&lens), LON_SHIFT_DEG.to_radians()),
            size,
            view: TerrainView::Level,
            lod: lod.clone(),
            face_mapping: TangentWarp.id().to_string(),
            seed: field.seed(),
        })
        .collect()
}

/// `v` rotated about +z by `a` radians.
fn rotate_z(v: Vec3, a: f64) -> Vec3 {
    let (s, c) = (libm::sin(a), libm::cos(a));
    Vec3::new(v.x * c - v.y * s, v.x * s + v.y * c, v.z)
}

/// The camera rotated about the polar axis by `a` radians (position, forward and up; the lens unchanged).
fn rotate_camera(cam: Camera, a: f64) -> Camera {
    Camera { position: PlanetFixed(rotate_z(cam.position.0, a)), forward: rotate_z(cam.forward, a), up: rotate_z(cam.up, a), ..cam }
}

/// The counts of one variant, with the path-proof assertions of TEST-252 checked on the way.
fn counts(variant: &str) -> (PathCounts, Vec<f64>) {
    let world = world(variant);
    let reqs = requests(&world);
    assert_eq!(reqs.len(), FLOWN_POSES);
    // Path proof: each pose is the recorded one rotated by LON_SHIFT_DEG, nothing else (rotated back, it is the recording).
    let path = PathLog::from_text(PATH_TEXT).expect("the path parses");
    let samples: Vec<_> = path.samples().collect();
    for (i, (req, s)) in reqs.iter().zip(FLOWN.iter().map(|&k| samples[k])).enumerate() {
        let back = rotate_camera(req.camera, -LON_SHIFT_DEG.to_radians());
        let d = |a: Vec3, b: [f64; 3]| (a - Vec3::new(b[0], b[1], b[2])).length();
        assert!(
            d(back.position.0, s.position) < 1e-6 && d(back.forward, s.forward) < 1e-12 && d(back.up, s.up) < 1e-12,
            "pose {i} is not the recorded pose rotated by {LON_SHIFT_DEG} deg"
        );
    }
    let ctx = GpuContext::new(AdapterPolicy::Software).expect("the software adapter");
    let c = run_path_counts(&ctx, &world, &reqs, planet_streaming::GenWorkers::new(4)).expect("the path runs");

    // The real PlanWorker ran for every pose and the plans completed.
    assert!(c.submitted >= c.poses as u64, "{variant}: the worker was asked for {} plans for {} poses", c.submitted, c.poses);
    assert!(c.plans_completed >= c.poses as u64, "{variant}: the worker finished {} plans for {} poses", c.plans_completed, c.poses);
    // Tiles went through MeshSource.
    assert!(c.requests_made > 0 && c.completed > 0, "{variant}: no tile requested or generated: {c:?}");
    assert!(c.completed <= c.requests_made, "{variant}: {} tiles generated of {} requested", c.completed, c.requests_made);
    // Every pose ended on the synchronous frame with nothing blank.
    assert_eq!(c.settled.len(), c.poses, "{variant}: one settled frame per pose");
    for (i, p) in c.settled.iter().enumerate() {
        assert_eq!(p.kind, DrawKind::Exact, "{variant}: pose {i} settled on {:?}", p.kind);
        assert_eq!(p.blank, 0, "{variant}: pose {i} has {} blank nodes", p.blank);
    }
    assert!(
        c.exact_frames > 0 && c.exact_frames <= c.frames,
        "{variant}: {} synchronous frames of {} drawn (a pose whose plan equals the last drawn draws nothing new)",
        c.exact_frames,
        c.frames
    );
    // The rig's plan is the reference planner's plan over the same field.
    let field = world.field().expect("the field");
    let heights: Vec<f64> = reqs.iter().map(|r| field.height(r.camera.position.0.normalized())).collect();
    if std::env::var_os("TEST252_DEBUG").is_some() {
        let h: Vec<String> = heights.iter().map(|h| format!("{h:.0}")).collect();
        eprintln!("test252 {variant} ground heights per pose: {}", h.join(" "));
        let hashes: Vec<String> = c.settled.iter().map(|p| format!("{:x}", p.plan_hash & 0xffff)).collect();
        eprintln!("test252 {variant} plan hashes: {}", hashes.join(" "));
    }
    for (i, (req, p)) in reqs.iter().zip(&c.settled).enumerate() {
        let reference = planet_frame::plan_terrain_field(req, field.as_ref()).expect("the reference plan");
        assert_eq!(p.plan_hash, reference.plan_hash(), "{variant}: pose {i}: the rig drew another plan than plan_terrain_field");
    }
    (c, heights)
}

fn baseline() -> BTreeMap<String, String> {
    BASELINE_TEXT
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let (k, v) = l.split_once(' ').unwrap_or_else(|| panic!("a baseline line is 'key value': '{l}'"));
            (k.to_string(), v.to_string())
        })
        .collect()
}

fn baseline_text(all: &[(&str, PathCounts)]) -> String {
    let mut s = String::from(
        "# TEST-252 frozen baseline: recorded 2026-12-21 at main 9a7de332f plus the TEST-252 counters, on tests/data/test252-path.txt (9 poses, rotated 208 deg about +z), by oracle_test252 with TEST252_WRITE_BASELINE=1.\n# Re-recording needs an owner decision line. key value; the gate per counter is in oracle_test252.rs (TEST-252).\n",
    );
    s += &format!("baseline_main {BASELINE_MAIN}\npath_hash {PATH_HASH:016x}\npath_poses {PATH_POSES}\nflown_poses {FLOWN_POSES}\n");
    for (variant, c) in all {
        for (name, v) in c.gated() {
            s += &format!("{variant}.{name} {v}\n");
        }
        let per: Vec<String> = c.capped_per_pose().iter().map(usize::to_string).collect();
        s += &format!("{variant}.capped_per_pose {}\n", per.join(","));
    }
    s
}

// spec: TEST-252
#[test]
fn the_path_input_is_the_recording() {
    let hash = fnv1a(PATH_TEXT);
    assert_eq!(hash, PATH_HASH, "tests/data/test252-path.txt changed (hash now {hash:#018x}): the baseline belongs to the old file");
    assert_eq!(PathLog::from_text(PATH_TEXT).expect("the path parses").len(), PATH_POSES);
    let b = baseline();
    assert_eq!(b.get("path_hash").map(String::as_str), Some(format!("{PATH_HASH:016x}").as_str()), "the baseline is of another path");
    assert_eq!(b.get("path_poses").map(String::as_str), Some(PATH_POSES.to_string().as_str()));
}

// spec: TEST-252
#[test]
fn work_counts_on_the_recorded_path_do_not_exceed_main() {
    let runs: Vec<(&str, (PathCounts, Vec<f64>))> = VARIANTS.iter().map(|v| (*v, counts(v))).collect();
    let all: Vec<(&str, PathCounts)> = runs.iter().map(|(v, (c, _))| (*v, c.clone())).collect();
    for (v, c) in &all {
        eprintln!("test252 {v}: {:?} frames {} exact {}", c.gated(), c.frames, c.exact_frames);
    }
    // Sensitivity (path proof): the relief reaches the planner on this path, else a count that holds proves nothing for the relief.
    let (plain, relief) = (&all[0].1, &all[1].1);
    let differs = plain.settled.iter().zip(&relief.settled).any(|(a, b)| a.plan_hash != b.plan_hash)
        || plain.gated() != relief.gated()
        || plain.capped_per_pose() != relief.capped_per_pose();
    let heights: Vec<String> = runs[1].1 .1.iter().map(|h| format!("{h:.1}")).collect();
    assert!(
        differs,
        "relief not exercised: the plain and the relief world draw the same plans and count the same on the path; ground heights per pose (m): {}",
        heights.join(" ")
    );
    if std::env::var_os("TEST252_WRITE_BASELINE").is_some() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/test252-main.txt");
        std::fs::write(&path, baseline_text(&all)).expect("the baseline is written");
        eprintln!("test252: baseline written to {}", path.display());
        return;
    }
    let b = baseline();
    assert!(
        b.get("baseline_main").map(String::as_str) == Some(BASELINE_MAIN),
        "the frozen baseline is not the one recorded at main {BASELINE_MAIN}: re-recording needs an owner decision line (TEST-252)"
    );
    // Frozen: each variant against its own recording.
    let mut failed = false;
    let mut frozen = Vec::new();
    for (variant, c) in &all {
        failed |= !gate_table(&b, variant, c, &mut frozen);
    }
    // E2: the relief world against the no-relief world's recording, by the same rules (owner, 2026-12-21).
    let mut e2 = Vec::new();
    failed |= !gate_table(&b, "plain", &all[1].1, &mut e2);
    let report = format!(
        "frozen: each variant against its own baseline\n{}\nE2: earth against plain (no relief) baseline\n{}",
        frozen.join("\n"),
        e2.join("\n")
    );
    eprintln!("test252 gate:\n{report}");
    assert!(!failed, "work on the recorded path broke the TEST-252 gate against the frozen baseline:\n{report}");
}

/// Check `c` against the frozen baseline of `variant` by [`gate_holds`] and the held-back leaves per pose; one line per counter into
/// `table` (baseline, measured, delta, delta %). Whether every counter held.
fn gate_table(b: &BTreeMap<String, String>, variant: &str, c: &PathCounts, table: &mut Vec<String>) -> bool {
    let mut held = true;
    for (name, now) in c.gated() {
        let key = format!("{variant}.{name}");
        let base: u64 = b.get(&key).unwrap_or_else(|| panic!("no baseline for {key} in the frozen test252-main.txt")).parse().unwrap();
        let ok = gate_holds(name, now, base);
        held &= ok;
        let delta = now as i64 - base as i64;
        let pct = if base > 0 { 100.0 * delta as f64 / base as f64 } else { 0.0 };
        table.push(format!("{key}: baseline {base} measured {now} delta {delta:+} ({pct:+.2} %) {}", if ok { "ok" } else { "FAIL" }));
    }
    let key = format!("{variant}.capped_per_pose");
    let base: Vec<usize> = b[&key].split(',').filter(|s| !s.is_empty()).map(|s| s.parse().unwrap()).collect();
    let ok = c.capped_per_pose() == base;
    held &= ok;
    table.push(format!("{key}: baseline {base:?} measured {:?} {}", c.capped_per_pose(), if ok { "ok" } else { "FAIL" }));
    held
}

/// The owner's gate per counter against the frozen baseline (owner, 2026-12-21).
fn gate_holds(name: &str, now: u64, base: u64) -> bool {
    match name {
        // One shared field per revision, built before the run: the path builds none.
        "field_builds" => now == 0,
        "residencies" | "capped" => now == base,
        // Requests made: at most +0.5 % (owner, 2026-12-21); submitted plans: at most one more.
        "requests_made" => now as f64 <= base as f64 * 1.005,
        "submitted" => now <= base + 1,
        // E2 allowance (owner, 2026-12-21); later sprints must not widen it.
        "completed" => now as f64 <= base as f64 * 1.02,
        other => panic!("no TEST-252 rule for the counter {other}"),
    }
}

// spec: TEST-252
#[test]
#[ignore = "STATUS_ACCESS_VIOLATION when run in one process beside the gate test (two run_script rigs at once on the software adapter, 2026-12-21); tracked in docs/status.md"]
fn the_path_builds_one_field_per_revision() {
    for v in VARIANTS {
        let (c, _) = counts(v);
        let bound = 1 + EDITS + LEGIT_CALLERS;
        assert!(
            c.field_builds <= bound,
            "{v}: {} field builds over {} poses, at most {bound} (1 + {EDITS} edits + {LEGIT_CALLERS} callers)",
            c.field_builds,
            c.poses
        );
    }
}

// spec: TEST-252
#[test]
fn the_field_callers_of_the_app_are_the_listed_ones() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found: BTreeMap<String, usize> = BTreeMap::new();
    let mut stack = vec![dir.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).expect("src is readable") {
            let p = e.expect("entry").path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let n = std::fs::read_to_string(&p).expect("a source file").matches(".field()").count();
                if n > 0 {
                    found.insert(p.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/"), n);
                }
            }
        }
    }
    let listed: BTreeMap<String, usize> = FIELD_CALLERS.iter().filter(|(_, n)| *n > 0).map(|(f, n)| (f.to_string(), *n)).collect();
    assert_eq!(found, listed, "a `.field()` caller was added or removed in crates/app/src: the window's loop is not run by TEST-252, so name it in FIELD_CALLERS and the spec detail");
}
