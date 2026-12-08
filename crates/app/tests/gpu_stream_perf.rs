//! Tier C: the streaming perf scenes end to end on the software adapter (smoke), and their refusals (TEST-019, TEST-012).

/// A writer into a buffer that the test can read while the run is still going.
#[derive(Clone, Default)]
struct Shared(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Shared {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The longest a run may take: under nextest's 300 s, so that a run that stalls fails with what it printed so far (CI showed a bare timeout).
const RUN_LIMIT: std::time::Duration = std::time::Duration::from_secs(240);

/// The flight capture's own limit (lead, 2026-12-08, BUILD-003; #1937): its first flight took 174 s on the Windows CI runner when the partition put it beside
/// the window tests (the second flight 10 s), over [`RUN_LIMIT`]; under its 450 s nextest override (`.config/nextest.toml`) so that a stall still fails with what it printed.
const CAPTURE_RUN_LIMIT: std::time::Duration = std::time::Duration::from_secs(420);

/// A run of the scene `args` names with the pool pinned to two workers unless the args size it: a run that must be reproducible pins the
/// pool (STRM-020), and the scenes' wall-clock limits (this file's [`RUN_LIMIT`] among them) were set with two workers on a 4-thread CI
/// runner, where the default terrain share leaves one since #1117.
fn run(args: &[&str]) -> Result<String, String> {
    run_within(args, RUN_LIMIT)
}

/// [`run`] with a limit of its own.
fn run_within(args: &[&str], limit: std::time::Duration) -> Result<String, String> {
    let sized = args.iter().any(|a| *a == "--gen-workers" || *a == "--gen-reserve");
    let mut pinned: Vec<&str> = args.to_vec();
    if args.first() == Some(&"test-render") && !sized {
        pinned.extend(["--gen-workers", "2"]);
    }
    run_as_given_within(&pinned, limit)
}

/// [`run`] with the pool the args give, the machine's terrain share by default: for the test that judges the share itself (BUDG-003).
fn run_as_given(args: &[&str]) -> Result<String, String> {
    run_as_given_within(args, RUN_LIMIT)
}

fn run_as_given_within(args: &[&str], limit: std::time::Duration) -> Result<String, String> {
    let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let out = Shared::default();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut writer = out.clone();
    // The run is in-process; it goes on a thread of its own so that the test can give up on it. A stalled thread is left behind: the test fails.
    std::thread::Builder::new()
        .name("planet-run".into())
        .spawn(move || {
            let _ = tx.send(planet::run(&owned, &mut writer));
        })
        .expect("start the run");
    match rx.recv_timeout(limit) {
        Ok(result) => result.map(|_| String::from_utf8(out.0.lock().unwrap().clone()).unwrap()),
        Err(_) => panic!(
            "`planet {}` did not finish in {limit:?}; phases: {}; output so far:
{}",
            args.join(" "),
            planet::stall::phase_report(),
            String::from_utf8_lossy(&out.0.lock().unwrap())
        ),
    }
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("planet-stream-perf-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// Every file of a directory tree with its size and modification time: what a read-only run must leave unchanged.
fn listing(dir: &std::path::Path) -> Vec<(String, u64, std::time::SystemTime)> {
    let mut v = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let m = e.metadata().unwrap();
            if m.is_dir() {
                stack.push(e.path());
            } else {
                v.push((e.path().to_string_lossy().into_owned(), m.len(), m.modified().unwrap()));
            }
        }
    }
    v.sort();
    v
}

// spec: TEST-019, TEST-020, STRM-022, TEST-023, TEST-024, STRM-030
#[test]
fn the_six_scenes_run_end_to_end_on_a_stored_bake_in_smoke_mode_and_log_their_source() {
    let store = tmp("store");
    // Level 3 pre-filled (the 384 tiles of render floor 3): the scenes check the same levels at their start (the gated run needs
    // levels 3-4, the smoke run less).
    let built =
        run(&["generate", "--global-dir", store.to_str().unwrap(), "--global-res", "256", "--threads", "4", "--prefill-levels", "3"])
            .unwrap();
    assert!(built.contains("levels 3..=3") && built.contains("384 tiles, 384 written"), "{built}");
    let logs = tmp("logs");
    let before = listing(&store);
    let out = run(&[
        "test-render",
        "--perf-smoke",
        "--scene",
        "streaming",
        "--adapter",
        "software",
        "--store",
        store.to_str().unwrap(),
        "--global-res",
        "256",
        "--prefill-levels",
        "3",
        "--out",
        logs.to_str().unwrap(),
    ])
    .unwrap();
    assert!(out.contains("SMOKE RUN") && out.contains("not a measurement"), "{out}");
    // The store check (TEST-024): the ocean channel and the compact pack were read, and nothing was written.
    assert!(
        out.contains("store check (smoke, read-only, NOT a measurement)") && out.contains("ocean channel: present, 288 directions read"),
        "{out}"
    );
    assert!(out.contains("tile pack, levels 3-3: compact form 384 of 384 present") && out.contains("store check ok"), "{out}");
    assert_eq!(before, listing(&store), "the smoke run wrote into the store");
    assert!(out.contains("host load: not measured"), "a smoke run takes no host load: {out}");
    assert!(out.contains(&format!("source: store {}, 256 cells", store.display())), "the source is printed: {out}");
    for scene in ["dive", "dive-fast", "teleport-1m", "teleport-2km", "look-1m", "look-2km", "dive-cold"] {
        assert!(out.contains(&format!("{scene}: blank tiles: none in any of the frames ok")), "{scene}: {out}");
        assert!(out.contains(&format!("{scene}: columns (median / p99 / max ms): plan ")), "{scene}: {out}");
        let json = std::fs::read_to_string(logs.join(format!("{scene}.json"))).unwrap();
        assert!(json.contains("\"valid_for_budgets\":false") && json.contains("smoke run"), "{json}");
        assert!(json.contains(&format!("\"path\":\"stream/{scene}\"")), "{json}");
        // The source names where the bake was read from and what the tile pack held at the start (STRM-021, TEST-021).
        let marker = if scene == "dive-cold" {
            "cold: the pack's coarse tiles are ignored"
        } else {
            "prefilled coarse pack (levels 3-3 present at start)"
        };
        assert!(json.contains("\"source\":\"store ") && json.contains(&format!("256 cells; {marker}")), "{scene}: {json}");
        assert!(out.contains(&format!("{scene}: tile pack at the start: {marker}")), "{scene}: {out}");
        let used =
            json.split("\"prefill_tiles_used\":").nth(1).and_then(|t| t.split([',', '}']).next()).and_then(|n| n.parse::<u64>().ok());
        assert!(
            if scene == "dive-cold" { used == Some(0) } else { used.is_some_and(|n| n >= 6) },
            "{scene}: the pack is read except by the cold reader: {used:?}"
        );
        // The tile loads of the measured part are recorded (STRM-022), under the `load_` prefix; a smoke run takes no calibration.
        let count = |name: &str| {
            json.split(&format!("\"{name}\":")).nth(1).and_then(|t| t.split([',', '}']).next()).and_then(|n| n.parse::<u64>().ok())
        };
        for name in [
            "load_jobs",
            "load_run_us_median",
            "load_wait_us_p99",
            "load_block_decodes",
            "load_block_evictions",
            "load_pack_gets",
            "load_prefill_lookups",
            "load_field_builds",
        ] {
            assert!(count(name).is_some(), "{scene}: no count {name}: {json}");
        }
        assert!(count("load_pack_gets") >= count("load_block_decodes"), "{scene}: every block decode asked the pack: {json}");
        assert!(!json.contains("load_calib_"), "{scene}: a smoke run measures no calibration: {json}");
        assert!(json.contains("\"field\":\"height field cpu-erosion-v1 over a 256-cell bake\""), "{json}");
        for column in ["plan_ms", "scheduler_ms", "upload_ms", "record_ms"] {
            assert!(json.contains(&format!("\"{column}\"")), "{scene} {column}: {json}");
        }
        assert!(!json.contains("\"gpu_ms\""), "{scene}: no GPU time is claimed: {json}");
        let frames = std::fs::read_to_string(logs.join(format!("{scene}.frames.txt"))).unwrap();
        assert!(frames.starts_with("# frame plan_ms scheduler_ms upload_ms record_ms gpu_ms wall_ms lag uncovered blank"), "{frames}");
        assert!(frames.lines().count() > 20, "{scene}: {frames}");
        // The roots were written to the GPU before frame 0 (STRM-030, ADR 0064): no measured frame carries the start-up load, so frame 0
        // writes no more than the per-frame cap (the upload_bytes column, index 10).
        let first = frames.lines().nth(1).unwrap_or_else(|| panic!("{scene}: no frame 0: {frames}"));
        let bytes: u64 = first.split_whitespace().nth(10).and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("{scene}: {first}"));
        assert!(bytes <= 1024 * 1024, "{scene}: frame 0 wrote {bytes} bytes, the roots belong before it: {first}");
        // Every frame has a lag from the post-pass (TEST-020): the lag column (index 7) is a number, never `-`.
        for line in frames.lines().skip(1) {
            let lag = line.split_whitespace().nth(7).unwrap_or("");
            assert!(lag.parse::<f64>().is_ok(), "{scene}: a frame without a lag: {line}");
        }
        assert!(out.contains(&format!("{scene}: detail lag post-pass over 24 frames")), "{scene}: {out}");
        // A gated lag rule is judged, never "not measured": the look scenes' rotation rule and the dive's descent rule have a verdict.
        let gated = if scene.starts_with("look") { "rotation" } else { "detail lag: descent" };
        if scene.starts_with("look") || scene.starts_with("dive") {
            let line = out
                .lines()
                .find(|l| l.starts_with(&format!("  {scene}: {gated}")))
                .unwrap_or_else(|| panic!("{scene}: no {gated} line: {out}"));
            assert!(!line.ends_with("not measured"), "{line}");
        }
    }
    assert!(out.contains("GPU time: not measured"), "{out}");
    // A store whose pack lacks the levels asked for fails the smoke before any scene runs, naming the count and the command.
    let e = run(&[
        "test-render",
        "--perf-smoke",
        "--scene",
        "look-1m",
        "--adapter",
        "software",
        "--store",
        store.to_str().unwrap(),
        "--global-res",
        "256",
        "--prefill-levels",
        "4",
    ])
    .unwrap_err();
    assert!(
        e.contains("store check FAILED") && e.contains("of 1920 compact tiles of levels 3-4") && e.contains("generate --prefill-dir"),
        "{e}"
    );
    assert_eq!(before, listing(&store), "the failed check wrote nothing either");
    let _ = std::fs::remove_dir_all(&store);
    let _ = std::fs::remove_dir_all(&logs);
}

// spec: TEST-019
#[test]
fn an_in_memory_run_is_labelled_not_the_production_source_and_real_runs_refuse_without_a_store_and_on_software() {
    let log = tmp("mem.json");
    let out = run(&[
        "test-render",
        "--perf-smoke",
        "--scene",
        "look-2km",
        "--adapter",
        "software",
        "--global-res",
        "8",
        "--out",
        log.to_str().unwrap(),
    ])
    .unwrap();
    assert!(out.contains("source: in-memory 8 cells (NOT the production source)"), "{out}");
    // The smoke run's progress lines carry the seconds since the run started, and its phases are marked (the CI run of 2026-11-10 hung in the frame loop of this scene with 'script built' as its last line): a timeout names the phase and the frame.
    for what in ["world opened in ", "look-2km: script built in ", "look-2km: rig built in ", "look-2km: case ran in "] {
        let line = out.lines().find(|l| l.contains(what)).unwrap_or_else(|| panic!("no '{what}' line in {out}"));
        assert!(line.contains(" [run +") && line.ends_with(" s]"), "{line}");
    }
    let phases = planet::stall::phase_report();
    assert!(
        phases.contains("look-2km frame loop start")
            && phases.contains("look-2km frame 0 of ")
            && phases.contains("look-2km post-pass start"),
        "{phases}"
    );
    let json = std::fs::read_to_string(&log).unwrap();
    assert!(json.contains("\"source\":\"in-memory 8 cells (NOT the production source)\""), "{json}");
    let _ = std::fs::remove_file(&log);
    // A real run without a store is refused with the remedy; with the memory bake allowed it still refuses the software adapter.
    let e = run(&["test-render", "--perf", "--scene", "dive", "--adapter", "software"]).unwrap_err();
    assert!(e.contains("--store DIR") && e.contains("--allow-memory-bake"), "{e}");
    let e = run(&["test-render", "--perf", "--scene", "dive", "--adapter", "software", "--allow-memory-bake", "--global-res", "8"])
        .unwrap_err();
    assert!(e.contains("not a discrete GPU"), "{e}");
    let e = run(&["test-render", "--perf", "--scene", "dive", "--adapter", "software", "--store", "no-such-dir-here"]).unwrap_err();
    assert!(e.contains("no such store directory"), "{e}");
}

// spec: TEST-019, STRM-021
#[test]
fn the_gated_dives_refuse_a_store_without_the_pre_filled_levels_before_anything_runs_and_the_cold_dive_does_not_care() {
    let store = tmp("refuse-store");
    let s = store.to_str().unwrap();
    run(&["generate", "--global-dir", s, "--global-res", "8", "--threads", "2", "--prefill-levels", "0"]).unwrap();
    for scene in ["dive", "dive-fast"] {
        let e = run(&["test-render", "--perf", "--scene", scene, "--adapter", "software", "--store", s, "--global-res", "8"]).unwrap_err();
        assert!(
            e.contains(&format!("{scene} starts with levels 3-4 pre-filled"))
                && e.contains("holds 0 of the 1920 tiles")
                && e.contains("generate --prefill-dir"),
            "{scene}: {e}"
        );
    }
    // The levels required are a parameter (the smoke tests use fewer; `accept M4` needs the 4 of the owner's decision).
    let e = run(&[
        "test-render",
        "--perf",
        "--scene",
        "dive",
        "--adapter",
        "software",
        "--store",
        s,
        "--global-res",
        "8",
        "--prefill-levels",
        "3",
    ])
    .unwrap_err();
    assert!(e.contains("levels 3-3 pre-filled") && e.contains("holds 0 of the 384 tiles"), "{e}");
    // A depth below the render floor would check no tile at all: refused, not passed.
    let e = run(&[
        "test-render",
        "--perf",
        "--scene",
        "dive",
        "--adapter",
        "software",
        "--store",
        s,
        "--global-res",
        "8",
        "--prefill-levels",
        "1",
    ])
    .unwrap_err();
    assert!(e.contains("--prefill-levels 1") && e.contains("below the render floor 3"), "{e}");
    // The scenes that only use the pack, and the cold dive, are not refused for lacking it: they go on to the next check (the adapter).
    for scene in ["dive-cold", "teleport-1m", "look-2km"] {
        let e = run(&["test-render", "--perf", "--scene", scene, "--adapter", "software", "--store", s, "--global-res", "8"]).unwrap_err();
        assert!(e.contains("not a discrete GPU"), "{scene}: {e}");
    }
    // After the pre-fill (idempotent, into the existing bake) the gated dive passes the check and meets the adapter check.
    let done = run(&["generate", "--prefill-dir", s, "--global-res", "8", "--prefill-levels", "3", "--threads", "4"]).unwrap();
    assert!(done.contains("384 tiles, 384 written"), "{done}");
    let e = run(&[
        "test-render",
        "--perf",
        "--scene",
        "dive",
        "--adapter",
        "software",
        "--store",
        s,
        "--global-res",
        "8",
        "--prefill-levels",
        "3",
    ])
    .unwrap_err();
    assert!(e.contains("not a discrete GPU"), "{e}");
    let _ = std::fs::remove_dir_all(&store);
}

// spec: TEST-025, TEST-012, TEST-023, ATMO-020
#[test]
fn the_lit_scene_runs_every_view_and_both_flights_with_a_pass_row_each_and_logs_the_metrics_in_smoke_mode() {
    let log = tmp("lit.json");
    let out = run(&[
        "test-render",
        "--perf-smoke",
        "--scene",
        "lit",
        "--adapter",
        "software",
        "--global-res",
        "128",
        "--out",
        log.to_str().unwrap(),
    ])
    .unwrap();
    assert!(out.contains("SMOKE RUN") && out.contains("not a measurement"), "{out}");
    for view in [
        "ground-1m",
        "aerial-20km",
        "coast-2km",
        "coast-3m",
        "orbit",
        "coast-glide",
        "coast-glide@filter1",
        "coast-descent",
        "coast-descent@filter1",
    ] {
        assert!(out.contains(&format!("lit/{view}: frame (waited) median")), "{view}: {out}");
        assert!(out.contains(&format!("  lit/{view}: GPU ms per pass (median / p99 / max): terrain ")), "{view}: {out}");
    }
    assert!(
        out.contains("lit path (atmosphere, water)") && out.contains("tile format compact"),
        "the lit smoke runs the compact format: {out}"
    );
    // The held views plan water with the exact dry-tile minimum of every tile (ATMO-020): the cut counts are on the view lines.
    for view in ["coast-2km", "coast-3m", "coast-glide", "coast-glide@filter1", "coast-descent", "coast-descent@filter1"] {
        let line = out
            .lines()
            .find(|l| l.starts_with(&format!("lit/{view}: ")) && l.contains("with water (cut "))
            .unwrap_or_else(|| panic!("{view}: no cut line in {out}"));
        let exact: u64 = line
            .split("height (")
            .nth(1)
            .and_then(|t| t.split(' ').next())
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("{line}"));
        assert!(exact > 0, "{view}: the exact minimum cut no node: {line}");
        assert!(line.contains(", 0 kept with no minimum)"), "{view}: tiles without a minimum: {line}");
    }
    // The progress lines of a smoke run carry the seconds since the run started, and the run marks its views and flights (the CI stall diagnosis of 2026-11-10: a timeout names the view it was in).
    let stamped =
        out.lines().filter(|l| l.starts_with("lit/") && (l.contains(" nodes (") || l.contains(" timed frames in "))).collect::<Vec<_>>();
    assert!(
        stamped.len() >= 9 && stamped.iter().all(|l| l.contains(" [run +") && l.ends_with(" s]")),
        "every view and flight line has its run time: {stamped:?}"
    );
    let phases = planet::stall::phase_report();
    assert!(
        phases.contains("lit/ground-1m start") && phases.contains("lit/coast-descent@filter1 flight end"),
        "the phase report names the views and flights: {phases}"
    );
    assert!(!out.contains("terrain pass median") && !out.contains("budget 1 ms"), "a smoke run prints no budget rows: {out}");
    let json = std::fs::read_to_string(&log).unwrap();
    assert!(json.contains("\"valid_for_budgets\":false") && json.contains("smoke run"), "{json}");
    for path in ["lit/ground-1m", "lit/coast-glide", "lit/coast-glide@filter1", "lit/coast-descent@filter1"] {
        assert!(json.contains(&format!("\"path\":\"{path}\"")), "{path}: {json}");
    }
    assert!(json.contains("\"load\":{\"measured\":false}"), "{json}");
    if out.contains("timestamps true") {
        // The adapter times its passes: the per-pass metrics are in the log, the atmosphere and the water sums with them.
        for m in [
            "gpu_ms",
            "gpu_water_ms",
            "gpu_sky_view_ms",
            "gpu_aerial_perspective_ms",
            "gpu_sky_composite_ms",
            "gpu_exposure_histogram_ms",
            "gpu_exposure_adapt_ms",
            "gpu_tonemap_ms",
            "gpu_scene_copy_ms",
            "gpu_atmosphere_ms",
            "gpu_water_total_ms",
            "gpu_span_ms",
        ] {
            assert!(json.contains(&format!("\"{m}\":{{")), "{m}: {json}");
        }
    }
    for c in ["tile_format_compact", "water_nodes", "atmosphere"] {
        assert!(json.contains(&format!("\"{c}\":")), "{c}: {json}");
    }
    // A view that does not exist is refused with the list; the options belong to the lit scenes.
    let e = run(&["test-render", "--perf-smoke", "--scene", "lit", "--adapter", "software", "--global-res", "128", "--views", "moon"])
        .unwrap_err();
    assert!(e.contains("no view 'moon'") && e.contains("coast-glide"), "{e}");
    let e = run(&["test-render", "--perf-smoke", "--scene", "dive", "--adapter", "software", "--global-res", "8", "--views", "orbit"])
        .unwrap_err();
    assert!(e.contains("--views applies to the scenes"), "{e}");
    let e = run(&["test-render", "--perf-smoke", "--scene", "terrain", "--adapter", "software", "--global-res", "8", "--lit"]).unwrap_err();
    assert!(e.contains("--lit applies to the streaming perf scenes"), "{e}");
    let _ = std::fs::remove_file(&log);
}

// spec: TEST-025, TEST-019
#[test]
fn a_streaming_scene_on_the_lit_path_logs_beside_the_debug_path_under_its_own_name() {
    let log = tmp("look-1m-lit.json");
    let out = run(&[
        "test-render",
        "--perf-smoke",
        "--scene",
        "look-1m",
        "--lit",
        "--adapter",
        "software",
        "--global-res",
        "128",
        "--out",
        log.to_str().unwrap(),
    ])
    .unwrap();
    assert!(out.contains("lit path (atmosphere, water)") && out.contains("look-1m: blank tiles: none in any of the frames ok"), "{out}");
    let json = std::fs::read_to_string(&log).unwrap();
    assert!(json.contains("\"path\":\"stream-lit/look-1m\"") && json.contains("lit path (atmosphere, water)"), "{json}");
    assert!(json.contains("\"load\":{\"measured\":false}"), "{json}");
    let _ = std::fs::remove_file(&log);
}

// spec: TEST-027
#[test]
fn the_capture_adds_the_shore_flights_and_the_close_stills_and_says_the_stills_bypass_the_ground_clamp() {
    let dir = tmp("capture-shore");
    let views =
        "shore-run-30m,shore-approach-3m,still-sand-0p5m-along,still-water-0p5m-20m-beach,still-sand-0p2m-seaward,still-water-0p1m-along";
    let out = run(&[
        "test-render",
        "--scene",
        "capture-flights",
        // The subject is the flights and stills (their files, the clamp note), not the shadow: the march is off (it more than doubles a software run).
        "--no-shadow-march",
        "--adapter",
        "software",
        "--allow-memory-bake",
        "--global-res",
        "128",
        "--size",
        "320x180",
        "--flight-frames",
        "2",
        "--views",
        views,
        "--out-dir",
        dir.to_str().unwrap(),
    ])
    .unwrap();
    assert!(out.contains("1 m ground clamp (VIEW-004)"), "{out}");
    let index = std::fs::read_to_string(dir.join("capture.txt")).unwrap();
    assert!(index.contains("VIEW-004"), "{index}");
    let rows: Vec<(&str, usize)> = index
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let mut c = l.split_whitespace();
            (c.next().unwrap(), c.next().unwrap().parse().unwrap())
        })
        .collect();
    // Four stills (one frame each) and two flights (the given frame count), every one at shore_filter 1 and 0.
    assert_eq!(rows.len(), 12, "{index}");
    for (name, frames) in rows {
        assert_eq!(frames, if name.starts_with("still-") { 1 } else { 2 }, "{name}");
        for k in 0..frames {
            assert!(dir.join(name).join(format!("frame_{k:04}.png")).exists(), "{name} frame {k}");
        }
    }
    let e = run(&[
        "test-render",
        "--scene",
        "capture-flights",
        // The subject is the flights and stills (their files, the clamp note), not the shadow: the march is off (it more than doubles a software run).
        "--no-shadow-march",
        "--adapter",
        "software",
        "--allow-memory-bake",
        "--global-res",
        "128",
        "--views",
        "nope",
        "--out-dir",
        dir.to_str().unwrap(),
    ])
    .unwrap_err();
    assert!(e.contains("no flight 'nope'"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

// spec: TEST-027
#[test]
fn the_flight_capture_writes_a_png_sequence_per_flight_and_shore_filter_and_is_no_measurement() {
    let dir = tmp("capture");
    let out = run_within(
        &[
            "test-render",
            "--scene",
            "capture-flights",
            // The subject is the flights and stills (their files, the clamp note), not the shadow: the march is off (it more than doubles a software run).
            "--no-shadow-march",
            "--adapter",
            "software",
            "--allow-memory-bake",
            "--global-res",
            "128",
            "--size",
            "320x180",
            "--flight-frames",
            "2",
            "--views",
            "coast-glide,coast-descent",
            "--out-dir",
            dir.to_str().unwrap(),
        ],
        CAPTURE_RUN_LIMIT,
    )
    .unwrap();
    assert!(out.contains("capture-flights: NOT a measurement (no gate, no timestamps, no log)"), "{out}");
    let index = std::fs::read_to_string(dir.join("capture.txt")).unwrap();
    let names: Vec<&str> = index.lines().filter(|l| !l.starts_with('#')).map(|l| l.split_whitespace().next().unwrap()).collect();
    assert_eq!(names, ["coast-glide-filter0", "coast-glide-filter1", "coast-descent-filter0", "coast-descent-filter1"], "{index}");
    for n in names {
        for k in 0..2 {
            let p = dir.join(n).join(format!("frame_{k:04}.png"));
            let bytes = std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "{}", p.display());
            // IHDR: width and height, big endian, at bytes 16..24.
            assert_eq!(
                (u32::from_be_bytes(bytes[16..20].try_into().unwrap()), u32::from_be_bytes(bytes[20..24].try_into().unwrap())),
                (320, 180)
            );
        }
    }
    assert!(!dir.join("lit.json").exists() && !out.contains("budget"), "a tool: no perf log, no budget row: {out}");
    // It needs an output directory and a world source, and a perf option is refused.
    let e = run(&["test-render", "--scene", "capture-flights", "--adapter", "software", "--allow-memory-bake", "--global-res", "128"])
        .unwrap_err();
    assert!(e.contains("--out-dir"), "{e}");
    let e = run(&["test-render", "--scene", "capture-flights", "--adapter", "software", "--out-dir", dir.to_str().unwrap()]).unwrap_err();
    assert!(e.contains("--store DIR") && e.contains("--allow-memory-bake"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The numbers after every `"key":` in a log.
fn numbers_of(json: &str, key: &str) -> Vec<u64> {
    json.split(&format!("\"{key}\":")).skip(1).filter_map(|t| t.split([',', '}']).next().and_then(|n| n.parse().ok())).collect()
}

// spec: TEST-039
#[test]
fn a_lit_view_a_lit_flight_and_a_stream_scene_log_their_cpu_calibration_when_asked_even_in_a_smoke_run() {
    let keys = [
        "load_calib_before_single_us",
        "load_calib_before_parallel_median_us",
        "load_calib_after_single_us",
        "load_calib_after_parallel_median_us",
    ];
    // One lit view and one lit flight: a run each in a smoke run, each with the four readings and the thread counts, and the log judges them.
    let log = tmp("calib-lit.json");
    run(&[
        "test-render",
        "--perf-smoke",
        "--scene",
        "lit",
        "--views",
        "ground-1m,coast-glide",
        "--adapter",
        "software",
        "--global-res",
        "128",
        "--calibrate",
        "--out",
        log.to_str().unwrap(),
    ])
    .unwrap();
    let json = std::fs::read_to_string(&log).unwrap();
    assert!(json.contains("\"path\":\"lit/ground-1m\"") && json.contains("\"path\":\"lit/coast-glide\""), "{json}");
    for key in keys.iter().chain(&["load_calib_before_threads", "load_calib_after_threads"]) {
        let n = numbers_of(&json, key);
        assert_eq!(n.len(), 3, "{key}: one reading in the view's run and in each of the flight's two shore-filter runs: {json}");
        assert!(n.iter().all(|v| *v > 0), "{key}: {n:?}");
    }
    // The software adapter is not the reference machine: the readings are logged and give no verdict (ADR 0092 point 5).
    assert!(
        json.contains("\"cpu_calibration_valid\":null,\"cpu_calibration_reasons\":[\"no verdict (not the reference machine)\"]"),
        "logged, no verdict off the reference machine: {json}"
    );
    let _ = std::fs::remove_file(&log);
    // Without the option a smoke run measures none and the log says it was not judged.
    let none = tmp("calib-none.json");
    run(&[
        "test-render",
        "--perf-smoke",
        "--scene",
        "lit",
        "--views",
        "ground-1m",
        "--adapter",
        "software",
        "--global-res",
        "128",
        "--out",
        none.to_str().unwrap(),
    ])
    .unwrap();
    let json = std::fs::read_to_string(&none).unwrap();
    assert!(!json.contains("load_calib_") && json.contains("\"cpu_calibration_valid\":null"), "{json}");
    let _ = std::fs::remove_file(&none);
    // A streaming scene: one run, the same four readings.
    let stream = tmp("calib-stream.json");
    run(&[
        "test-render",
        "--perf-smoke",
        "--scene",
        "look-2km",
        "--adapter",
        "software",
        "--global-res",
        "8",
        "--calibrate",
        "--out",
        stream.to_str().unwrap(),
    ])
    .unwrap();
    let json = std::fs::read_to_string(&stream).unwrap();
    for key in keys {
        assert_eq!(numbers_of(&json, key).len(), 1, "{key}: {json}");
    }
    assert!(json.contains("\"cpu_calibration_reasons\":[\"no verdict (not the reference machine)\"]"), "{json}");
    let _ = std::fs::remove_file(&stream);
}

// spec: BUDG-011, BUDG-012, BUDG-003
#[test]
fn a_smoke_run_with_the_reserve_loads_calibrates_them_and_prints_the_reserve_report() {
    let dir = tmp("reserve");
    // At the machine's terrain share: the report judges the share itself (BUDG-003), so the pool is not pinned.
    let out = run_as_given(&[
        "test-render",
        "--perf-smoke",
        "--scene",
        "dive",
        "--adapter",
        "software",
        "--allow-memory-bake",
        "--global-res",
        "256",
        "--floor-level",
        "3",
        "--cells",
        "16",
        "--frames",
        "12",
        "--reserve",
        "--out",
        dir.to_str().unwrap(),
    ])
    .unwrap();
    assert!(out.contains("reserve: spin calibrated beside the loads"), "{out}");
    assert!(out.contains("dive: reserve report (loads on: spin"), "{out}");
    assert!(out.contains("terrain main-thread ms:") && out.contains("terrain cores:") && out.contains("frame median ms:"), "{out}");
    assert!(out.contains("physics cores:") && out.contains("[load, not decisive]"), "the loads' cores are listed: {out}");
    assert!(out.contains("reserve verdict:"), "{out}");
    // BUDG-003: terrain's busy threads are judged against the machine's terrain share, and the flight stays inside it.
    let share = planet_streaming::shares::Shares::machine().terrain as f64;
    let line = out.lines().find(|l| l.contains("terrain cores:")).expect("the terrain cores row");
    let num = |after: &str| -> f64 {
        line.split(after)
            .nth(1)
            .and_then(|r| r.split(|c: char| c != '.' && !c.is_ascii_digit()).find(|t| !t.is_empty()))
            .unwrap()
            .parse()
            .unwrap()
    };
    let (busy, limit) = (num("terrain cores:"), num("(limit"));
    assert!(limit == share && busy <= limit, "terrain busy {busy} against limit {limit}, share {share}: {line}");
    let json = std::fs::read_to_string(dir.join("dive.json")).unwrap();
    assert!(
        json.contains("\"reserve_on\":1") && json.contains("reserve_terrain_peak_threads"),
        "the log carries the reserve counts: {json}"
    );
}
