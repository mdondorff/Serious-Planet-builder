//! Tier B: production-path work counts along a recorded camera path (TEST-252, S-Erosion-10 E2). The viewer's own pipelined loop
//! (`pathcount::run_path_counts` over `pipelined::run_script` in lockstep) drives one F9 path over a 256-cell in-memory world on the
//! software adapter; the counts it makes the world do are compared with those of `main`, per counter, with `<=`.
//!
//! The baseline `tests/data/test252-main.txt` is written by this test on `main` with `TEST252_WRITE_BASELINE=1`; a PR never rewrites it
//! to make a count pass (CON-31): a count that rose is a finding, a count that fell is recorded by the PR that lowered it.

use planet::pathcount::{run_path_counts, PathCounts};
use planet::worldfield::WorldTerrain;
use planet_core::cube::{FaceMapping, TangentWarp};
use planet_core::{PlanetFixed, Vec3};
use planet_frame::pathlog::PathLog;
use planet_frame::pipeline::DrawKind;
use planet_frame::{Camera, LodParams, TerrainRequest, TerrainView};
use planet_render::{AdapterPolicy, GpuContext};
use planet_world_def::{BodyId, WorldDefinition};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The recorded path: the 2026-12-17 F9 capture `frame-12418-path.txt` (S-GroundTex-8 flight), the moving part of it (from its 231st
/// sample, every 6th). Its poses lie over the real world's ground; over this synthetic world many fall over ocean or coarse ground,
/// which the counts do not mind (a plan is defined for any camera).
const PATH_TEXT: &str = include_str!("data/test252-path.txt");
/// FNV-1a 64 of the path file with carriage returns removed, and its pose count: the input is the recording.
const PATH_HASH: u64 = 0x92f9_f156_bf2e_4286;
const PATH_POSES: usize = 39;
const BASELINE_TEXT: &str = include_str!("data/test252-main.txt");
const SEED: u64 = 7;
const NOISE_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_noise.toml");
/// The world variants: no relief table (what the default world holds on main) and the recipe table of the relief fixture.
const VARIANTS: [&str; 2] = ["plain", "noise"];

/// Field builds the production path may make over this path once PR #2104 shares one field per revision: the one build of the world's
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
    ("horizonstep.rs", 1),
    ("horizonworld.rs", 1),
    ("lib.rs", 3),
    ("litperf.rs", 5),
    ("pathreplay.rs", 1),
    ("pipelined.rs", 2),
    ("prefill.rs", 1),
    ("skeleton.rs", 9),
    ("stills.rs", 3),
    ("streamperf.rs", 8),
    ("window.rs", 6),
    ("worldfield.rs", 5),
];

fn fnv1a(text: &str) -> u64 {
    text.bytes().filter(|&b| b != b'\r').fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

fn world(variant: &str) -> Arc<WorldTerrain> {
    let mut def = WorldDefinition::single_planet(planet_core::EARTH_RADIUS_M, SEED);
    if variant == "noise" {
        let fixture = planet_world_def::toml_io::parse_definition(NOISE_TOML).expect("the relief fixture parses");
        def.set_relief(BodyId::PLANET, fixture.relief(BodyId(0)).expect("the fixture holds a relief table").clone());
    }
    Arc::new(WorldTerrain::open_class(def, 256).expect("the 256-cell world opens"))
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
    path.samples()
        .map(|s| TerrainRequest {
            camera: s.camera(&lens),
            size,
            view: TerrainView::Level,
            lod: lod.clone(),
            face_mapping: TangentWarp.id().to_string(),
            seed: field.seed(),
        })
        .collect()
}

/// The counts of one variant, with the path-proof assertions of TEST-252 checked on the way.
fn counts(variant: &str) -> PathCounts {
    let world = world(variant);
    let reqs = requests(&world);
    assert_eq!(reqs.len(), PATH_POSES);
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
    for (i, (req, p)) in reqs.iter().zip(&c.settled).enumerate() {
        let reference = planet_frame::plan_terrain_field(req, field.as_ref()).expect("the reference plan");
        assert_eq!(p.plan_hash, reference.plan_hash(), "{variant}: pose {i}: the rig drew another plan than plan_terrain_field");
    }
    c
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
        "# TEST-252 baseline: counts of main (base 996a11816) plus the TEST-252 counters on tests/data/test252-path.txt, written by oracle_test252 with TEST252_WRITE_BASELINE=1.\n# key value; the gate is counts(HEAD) <= these.\n",
    );
    s += &format!("path_hash {PATH_HASH:016x}\npath_poses {PATH_POSES}\n");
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
    let all: Vec<(&str, PathCounts)> = VARIANTS.iter().map(|v| (*v, counts(v))).collect();
    for (v, c) in &all {
        eprintln!("test252 {v}: {:?} frames {} exact {}", c.gated(), c.frames, c.exact_frames);
    }
    if std::env::var_os("TEST252_WRITE_BASELINE").is_some() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/test252-main.txt");
        std::fs::write(&path, baseline_text(&all)).expect("the baseline is written");
        eprintln!("test252: baseline written to {}", path.display());
        return;
    }
    let b = baseline();
    let mut failures = Vec::new();
    for (variant, c) in &all {
        for (name, now) in c.gated() {
            let key = format!("{variant}.{name}");
            let main: u64 = b
                .get(&key)
                .unwrap_or_else(|| panic!("no baseline for {key}: generate it on main with TEST252_WRITE_BASELINE=1"))
                .parse()
                .unwrap();
            if now > main {
                failures.push(format!("{key}: {now} > {main} (main), +{}", now - main));
            }
        }
        let key = format!("{variant}.capped_per_pose");
        let main: Vec<usize> = b[&key].split(',').filter(|s| !s.is_empty()).map(|s| s.parse().unwrap()).collect();
        for (i, (now, main)) in c.capped_per_pose().iter().zip(&main).enumerate() {
            if now > main {
                failures.push(format!("{key}[{i}]: {now} held-back leaves > {main} (main)"));
            }
        }
    }
    assert!(failures.is_empty(), "work on the recorded path rose over main (TEST-252):\n{}", failures.join("\n"));
}

// spec: TEST-252
#[test]
#[ignore = "un-ignore with PR #2104 (shared field per revision); tracked in docs/status.md"]
fn the_path_builds_one_field_per_revision() {
    for v in VARIANTS {
        let c = counts(v);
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
