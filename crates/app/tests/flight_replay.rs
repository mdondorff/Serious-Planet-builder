//! Tier A: the flight replay's clock, lines and totals (BUILD-094, TEST-237).

use planet::flightreplay::{header, percentile, pose_at, summary, totals, FrameLine, COLUMNS, GPU_NAMES};
use planet_frame::pathlog::PathSample;

fn sample(t_ms: u64, x: f64, forward: [f64; 3], altitude_m: f64) -> PathSample {
    PathSample { t_ms, position: [x, 0.0, 0.0], forward, up: [0.0, 0.0, 1.0], altitude_m, frame_ms: 16.0 }
}

// spec: BUILD-094, TEST-237
#[test]
fn the_pose_follows_the_paths_own_clock_between_its_samples_and_ends_at_the_last() {
    let s =
        [sample(1000, 0.0, [1.0, 0.0, 0.0], 100.0), sample(1100, 10.0, [0.0, 1.0, 0.0], 200.0), sample(1300, 30.0, [0.0, 1.0, 0.0], 300.0)];
    // Before the first sample (elapsed 0): the first pose, not ended.
    let (p, i, end) = pose_at(&s, 0.0);
    assert_eq!((p.position, i, end, p.t_ms), (s[0].position, 0, false, 1000));
    // Halfway between the first two: position and altitude linear, forward a normalised blend.
    let (p, i, end) = pose_at(&s, 50.0);
    assert_eq!((i, end, p.t_ms), (0, false, 1050));
    assert_eq!(p.position, [5.0, 0.0, 0.0]);
    assert_eq!(p.altitude_m, 150.0);
    let h = std::f64::consts::FRAC_1_SQRT_2;
    assert!((p.forward[0] - h).abs() < 1e-12 && (p.forward[1] - h).abs() < 1e-12, "{:?}", p.forward);
    // On a sample's time: that sample's index.
    let (p, i, _) = pose_at(&s, 100.0);
    assert_eq!((i, p.position), (1, s[1].position));
    // A quarter into a longer interval.
    let (p, i, _) = pose_at(&s, 150.0);
    assert_eq!((i, p.position), (1, [15.0, 0.0, 0.0]));
    // At and past the last sample: the last pose, ended.
    for e in [300.0, 1e6] {
        let (p, i, end) = pose_at(&s, e);
        assert_eq!((p, i, end), (s[2], 2, true));
    }
}

fn frame(frame: u64, wall_ms: f64, substituted: usize, age: Option<u64>, plan_ms: f64, record_ms: f64) -> FrameLine {
    FrameLine {
        frame,
        wall_ms,
        kind: "stale",
        substituted,
        plan_age_frames: age,
        plan_ms,
        record_ms,
        resident: 10 + frame as usize,
        ..Default::default()
    }
}

// spec: BUILD-094, TEST-237
#[test]
fn a_frames_line_has_the_columns_and_the_gpu_times_only_on_a_waited_frame() {
    let h = header();
    assert_eq!(h.split(' ').count(), COLUMNS.len() + GPU_NAMES.len());
    assert!(h.starts_with("frame wall_ms t_ms pose kind") && h.ends_with("layer1 span"), "{h}");
    let mut f = frame(7, 116.5, 3, Some(2), 4.25, 1.5);
    f.evicted = 4;
    let l = f.line();
    let w: Vec<&str> = l.split(' ').collect();
    assert_eq!(w.len(), COLUMNS.len() + GPU_NAMES.len(), "{l}");
    assert_eq!((w[0], w[1], w[4], w[8], w[12], w[14], w[15]), ("7", "116.500", "stale", "4", "3", "2", "4.250"));
    assert_eq!(w[19], "-", "an unwaited frame");
    assert!(w[20..].iter().all(|v| *v == "-"));
    // A cover has no plan age; a waited frame carries its GPU times.
    let mut c = frame(8, 133.0, 0, None, 0.0, 1.0);
    c.kind = "cover";
    let mut g = [None; 10];
    g[0] = Some(2.5);
    g[9] = Some(6.0);
    c.gpu = Some(g);
    let w: Vec<String> = c.line().split(' ').map(str::to_string).collect();
    assert_eq!((w[14].as_str(), w[19].as_str(), w[20].as_str(), w[29].as_str(), w[21].as_str()), ("-", "gpu", "2.500", "6.000", "-"));
}

// spec: BUILD-094, TEST-237
#[test]
fn the_totals_count_p1_and_p2_runs_and_the_cpus_percentiles() {
    // Frames 16.7 ms apart: 0-1 clean, 2-4 with substituted nodes (P1), 5 clean, 6 blank; the plan stale over frames 3-6.
    let mut v: Vec<FrameLine> = (0..8).map(|k| frame(k, k as f64 * 16.7, 0, Some(0), 0.0, 1.0 + k as f64)).collect();
    for f in &mut v[2..=4] {
        f.substituted = 5;
    }
    v[6].blank = 1;
    for (k, f) in v.iter_mut().enumerate().take(7).skip(3) {
        f.plan_age_frames = Some(k as u64 - 2);
    }
    v[7].plan_age_frames = None; // a cover
    v[1].plan_ms = 12.0;
    v[5].plan_ms = 20.0;
    v[2].evicted = 3;
    v[6].evicted = 2;
    let mut g = [None; 10];
    g[9] = Some(9.0);
    v[4].gpu = Some(g);
    let t = totals(&v);
    assert_eq!((t.frames, t.max_resident, t.evicted), (8, 17, 5));
    assert_eq!(t.p1_frames, 4);
    assert_eq!(t.p1_run.0, 3, "frames 2 to 4");
    assert!((t.p1_run.1 - 3.0 * 16.7 / 1000.0).abs() < 1e-9, "{}", t.p1_run.1);
    assert_eq!((t.p2_max_age, t.p2_run.0), (4, 4));
    assert_eq!(t.plan_ms, (Some(12.0), Some(20.0)), "the frames that delivered a plan");
    assert_eq!(t.record_ms, (Some(4.0), Some(8.0)));
    assert_eq!(t.first_gpu, Some(g));
    let s = summary(&t);
    assert!(s.contains("P1") && s.contains("P2") && s.contains("CPU") && s.contains("span 9.000"), "{s}");
    // A run that ends the replay counts to its last frame.
    let tail: Vec<FrameLine> = (0..3).map(|k| frame(k, k as f64 * 10.0, 1, Some(1), 0.0, 1.0)).collect();
    assert_eq!(totals(&tail).p1_run, (3, 0.02));
    assert_eq!(percentile(&[], 0.5), None);
    assert_eq!(percentile(&[3.0, 1.0, 2.0], 0.5), Some(2.0));
}

// spec: BUILD-094, TEST-237
#[test]
fn the_gpu_period_is_the_flight_replays_alone_and_the_scene_needs_its_bundle() {
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut out = Vec::new();
    let e = planet::run(&args(&["test-render", "--scene", "material-bench", "--gpu-every", "5"]), &mut out).unwrap_err();
    assert!(e.contains("--gpu-every only applies to the scene flight-replay"), "{e}");
    let o = planet::parse_args(&args(&["test-render", "--perf-smoke", "--scene", "flight-replay", "--gpu-every", "7"])).unwrap();
    assert_eq!(o.gpu_every, Some(7));
    assert!(planet::flightreplay::is_scene(&o.scene));
}

// spec: BUILD-094, TEST-237
#[test]
fn a_zero_period_and_the_scene_without_a_perf_flag_are_refused() {
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut out = Vec::new();
    let e = planet::run(&args(&["test-render", "--perf-smoke", "--scene", "flight-replay", "--gpu-every", "0"]), &mut out).unwrap_err();
    assert!(e.contains("--gpu-every needs a period of 1 or more frames, got 0"), "{e}");
    let e =
        planet::run(&args(&["test-render", "--scene", "flight-replay", "--repro", "b", "--replay-path", "p", "--out-dir", "d"]), &mut out)
            .unwrap_err();
    assert!(e.contains("the scene flight-replay runs with --perf or --perf-smoke"), "{e}");
}

/// A bundle of a small seed-only request; `world` records a world in it.
fn bundle_text(world: bool) -> String {
    use planet_frame::{plan_terrain, scripted_views, BundleWorld, LodParams, TerrainBundle, TerrainRequest, TerrainView};
    let (_, camera) = scripted_views(6_371_000.0, 4.0 / 3.0, 1)[4];
    let lod = LodParams { cells: 16, viewport_h_px: 96.0, tau_px: 2.5, max_level: 26, ..LodParams::earth_1080p() };
    let request = TerrainRequest { camera, size: (64, 48), view: TerrainView::Morph, lod, face_mapping: "tangent-v1".into(), seed: 7 };
    let plan = plan_terrain(&request).unwrap();
    TerrainBundle {
        generator_version: 2,
        implementation_id: "cpu-ref-height-v2".into(),
        mesh_version: planet_generators::mesh::MESH_VERSION,
        definition_hash: 0,
        material_hash: None,
        cover_hash: None,
        build_hash: None,
        adapter: "test-adapter".into(),
        commit: None,
        build: None,
        world: world.then(|| BundleWorld {
            height_field: "cpu-ref".into(),
            global_res: 64,
            definition_toml: "schema_version = 3\n".into(),
            items: Vec::new(),
            ..Default::default()
        }),
        sun: None,
        request,
        plan,
    }
    .to_text()
}

// spec: BUILD-094, TEST-237
#[test]
fn the_scenes_inputs_are_refused_before_any_gpu_work_naming_what_is_wrong() {
    use planet::flightreplay::read_inputs;
    let dir = std::env::temp_dir().join(format!("planet-flight-inputs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |name: &str, text: &str| {
        let p = dir.join(name);
        std::fs::write(&p, text).unwrap();
        p
    };
    let world = file("world.bundle", &bundle_text(true));
    let seed_only = file("seed.bundle", &bundle_text(false));
    let not_terrain = file("other.bundle", "planet-repro 1\n");
    let mut log = planet_frame::pathlog::PathLog::new();
    let (_, camera) = planet_frame::scripted_views(6_371_000.0, 4.0 / 3.0, 1)[4];
    assert!(log.record(0, &camera, 100.0, 16.0));
    let path = file("p.txt", &log.to_text());
    let empty = file("empty.txt", &planet_frame::pathlog::PathLog::new().to_text());
    let broken = file("broken.txt", "planet-path 1\nsamples x\n");
    let out = Some(dir.as_path());
    let refused = |r: Result<(String, planet_frame::TerrainBundle, Vec<planet_frame::pathlog::PathSample>), String>| r.unwrap_err();
    assert!(refused(read_inputs(None, Some(&path), out)).contains("needs --repro"));
    assert!(refused(read_inputs(Some(&world), None, out)).contains("needs --replay-path"));
    assert!(refused(read_inputs(Some(&world), Some(&path), None)).contains("needs --out-dir"));
    assert!(refused(read_inputs(Some(&not_terrain), Some(&path), out)).contains("is not a terrain repro bundle"));
    let e = refused(read_inputs(Some(&seed_only), Some(&path), out));
    assert!(e.contains("records no world (a seed-only bundle)") && e.contains("seed.bundle"), "{e}");
    assert!(refused(read_inputs(Some(&world), Some(&broken), out)).contains("broken.txt"));
    assert!(refused(read_inputs(Some(&world), Some(&empty), out)).contains("holds no pose"));
    let (_, b, samples) = read_inputs(Some(&world), Some(&path), out).unwrap();
    assert!(b.world.is_some());
    assert_eq!(samples.len(), 1);
    std::fs::remove_dir_all(&dir).ok();
}

// spec: BUILD-094, VIEW-071, TEST-237
#[test]
fn the_replay_takes_the_windows_regions_rivers_look_and_pack_from_the_bundle_unless_given() {
    let dir = std::env::temp_dir().join(format!("planet-flight-launch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let text = bundle_text(true);
    let mut b = planet_frame::TerrainBundle::from_text(&text).unwrap();
    let w = b.world.as_mut().unwrap();
    w.open_regions = Some("C:/data/worlds/s9/regions.toml".into());
    w.open_rivers = Some(false);
    w.open_look = Some("C:/data/flight/on.look.toml".into());
    w.open_ground_pack = Some("C:/data/packs/ground-1024".into());
    let path = dir.join("launch.bundle");
    std::fs::write(&path, b.to_text()).unwrap();
    let args = |extra: &[&str]| {
        let mut a: Vec<String> =
            ["test-render", "--perf-smoke", "--scene", "flight-replay", "--repro"].iter().map(|s| s.to_string()).collect();
        a.push(path.to_string_lossy().into_owned());
        a.extend(extra.iter().map(|s| s.to_string()));
        a
    };
    // Nothing given: each recorded option is taken and named.
    let mut o = planet::parse_args(&args(&[])).unwrap();
    let taken = planet::flightreplay::fill_from_bundle(&mut o);
    assert_eq!(o.regions.as_deref(), Some(std::path::Path::new("C:/data/worlds/s9/regions.toml")));
    assert!(!o.rivers, "the window flew with --rivers off");
    assert_eq!(o.look.as_deref(), Some(std::path::Path::new("C:/data/flight/on.look.toml")));
    assert_eq!(o.ground_pack.as_deref(), Some(std::path::Path::new("C:/data/packs/ground-1024")));
    assert_eq!(taken.len(), 4, "{taken:?}");
    // An option on the command line wins over the bundle's.
    let mut o = planet::parse_args(&args(&["--regions", "mine.toml", "--rivers", "on", "--look", "my.look.toml"])).unwrap();
    let taken = planet::flightreplay::fill_from_bundle(&mut o);
    assert_eq!(o.regions.as_deref(), Some(std::path::Path::new("mine.toml")));
    assert!(o.rivers);
    assert_eq!(o.look.as_deref(), Some(std::path::Path::new("my.look.toml")));
    assert_eq!(taken, vec!["--ground-pack C:/data/packs/ground-1024".to_string()]);
    // A bundle without the lines takes nothing.
    let plain = dir.join("plain.bundle");
    std::fs::write(&plain, bundle_text(true)).unwrap();
    let mut a = args(&[]);
    a[5] = plain.to_string_lossy().into_owned();
    let mut o = planet::parse_args(&a).unwrap();
    assert!(planet::flightreplay::fill_from_bundle(&mut o).is_empty() && o.regions.is_none());
    std::fs::remove_dir_all(&dir).ok();
}

// spec: BUILD-094, TEST-237
#[test]
fn the_flight_replay_accepts_regions_and_refuses_a_stored_world_beside_them() {
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut out = Vec::new();
    // --regions passes the option checks for the scene (the run then fails on the missing bundle file, not on the option).
    let e = planet::run(
        &args(&[
            "test-render",
            "--perf-smoke",
            "--scene",
            "flight-replay",
            "--repro",
            "nowhere.bundle",
            "--replay-path",
            "p",
            "--out-dir",
            "d",
            "--regions",
            "r.toml",
        ]),
        &mut out,
    )
    .unwrap_err();
    assert!(!e.contains("--regions only applies"), "{e}");
    let e =
        planet::run(&args(&["test-render", "--perf-smoke", "--scene", "flight-replay", "--regions", "r.toml", "--store", "s"]), &mut out)
            .unwrap_err();
    assert!(e.contains("--regions opens the ready regions over the base computed in memory"), "{e}");
}

// spec: BUILD-094, TEST-237
#[test]
fn the_regions_worlds_height_field_must_be_the_bundles() {
    let file = std::path::Path::new("C:/data/s9/regions.toml");
    assert!(
        planet::flightreplay::check_height_field("f.bundle", "cpu-erosion-v2+band+layer", "cpu-erosion-v2+band+layer", file, false).is_ok()
    );
    let e =
        planet::flightreplay::check_height_field("f.bundle", "cpu-erosion-v2+band+layer", "cpu-erosion-v2+relief+band+layer", file, true)
            .unwrap_err();
    assert!(
        e.contains("f.bundle records height field cpu-erosion-v2+band+layer")
            && e.contains("C:/data/s9/regions.toml (rivers on)")
            && e.contains("resolve to cpu-erosion-v2+relief+band+layer"),
        "{e}"
    );
}

// spec: VIEW-071, TEST-237
#[test]
fn a_window_records_its_regions_rivers_look_and_bound_pack_as_absolute_paths() {
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let o = planet::parse_args(&args(&["editor", "--regions", "r.toml", "--rivers", "off", "--look", "on.look.toml"])).unwrap();
    let r = planet::window::launch_record(&o, Some(std::path::Path::new("packs/ground-1024")));
    let abs = |s: &Option<String>| s.as_deref().is_some_and(|p| std::path::Path::new(p).is_absolute());
    assert!(abs(&r.open_regions) && r.open_regions.as_deref().unwrap().ends_with("r.toml"), "{r:?}");
    assert_eq!(r.open_rivers, Some(false));
    assert!(abs(&r.open_look) && abs(&r.open_ground_pack), "{r:?}");
    // Without regions no rivers mode, without a pack no pack line.
    let o = planet::parse_args(&args(&["editor", "--rivers", "off"])).unwrap();
    let r = planet::window::launch_record(&o, None);
    assert_eq!((r.open_regions, r.open_rivers, r.open_look, r.open_ground_pack), (None, None, None, None));
}

// spec: BUILD-094, TEST-237
#[test]
fn a_world_named_on_the_command_line_leaves_the_recorded_regions_out() {
    let dir = std::env::temp_dir().join(format!("planet-flight-world-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut b = planet_frame::TerrainBundle::from_text(&bundle_text(true)).unwrap();
    let w = b.world.as_mut().unwrap();
    w.open_regions = Some("C:/data/s9/regions.toml".into());
    w.open_rivers = Some(false);
    let path = dir.join("w.bundle");
    std::fs::write(&path, b.to_text()).unwrap();
    let a: Vec<String> = ["test-render", "--perf-smoke", "--scene", "flight-replay", "--store", "s", "--repro"]
        .iter()
        .map(|s| s.to_string())
        .chain([path.to_string_lossy().into_owned()])
        .collect();
    let mut o = planet::parse_args(&a).unwrap();
    let rivers = o.rivers;
    let taken = planet::flightreplay::fill_from_bundle(&mut o);
    assert!(o.regions.is_none() && o.rivers == rivers, "neither the regions nor their rivers mode are taken");
    assert_eq!(taken, vec!["not --regions C:/data/s9/regions.toml: --store given".to_string()]);
    std::fs::remove_dir_all(&dir).ok();
}

// spec: BUILD-094, TEST-237
#[test]
fn stationary_pose_at_matches_the_last_sample_bit_for_bit_without_unit_drift() {
    let s = PathSample {
        t_ms: 1_145_455,
        position: [-4_753_488.789_280_455, -1_601_773.303_041_781_8, -3_929_220.466_284_281_6],
        forward: [0.217_464_282_628_513_78, -0.570_211_609_140_500_7, 0.792_191_900_098_875_6],
        up: [-0.746_017_277_489_978_9, -0.251_383_901_732_572_13, -0.616_655_783_753_098_4],
        altitude_m: 6.459_331_342_950_463,
        frame_ms: 20.0,
    };
    let samples = [s, PathSample { t_ms: s.t_ms + 1000, ..s }];
    let (end_pose, _, ended) = pose_at(&samples, 1000.0);
    assert!(ended);
    for elapsed in [0.0, 250.0, 500.0, 999.0] {
        let (p, _, end) = pose_at(&samples, elapsed);
        assert!(!end);
        assert_eq!(p.position, end_pose.position, "position bit-exact at {elapsed} ms");
        assert_eq!(p.forward, end_pose.forward, "forward bit-exact at {elapsed} ms");
        assert_eq!(p.up, end_pose.up, "up bit-exact at {elapsed} ms");
    }
}
