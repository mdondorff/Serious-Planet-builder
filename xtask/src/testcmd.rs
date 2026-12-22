use crate::layering::CHAIN;
use crate::testlog;
use crate::util::{capture, files_with_ext, run, Res};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Test binaries named `gpu_*` are tier C, `oracle_*` tier B; everything else is tier A.
const TIER_A: &str = "not binary(/^gpu_/) and not binary(/^oracle_/)";
const TIER_AB: &str = "not binary(/^gpu_/)";
const TIER_C: &str = "binary(/^gpu_/)";
const TIER_BC_REAL: &str = "binary(/^gpu_/) or binary(/^oracle_/)";
/// The `test fast` budget: 20 s (owner's decision, 2026-10-16; it was 10 s, then 15 s; BUILD-003).
pub const FAST_BUDGET_SECS: f64 = 20.0;
/// Where nextest writes the run's JUnit report (`.config/nextest.toml`, `[profile.default.junit]`).
const JUNIT: &str = "target/nextest/default/junit.xml";
/// The JUnit report of a `--real` run: it has a profile of its own (BUILD-003).
const JUNIT_REAL: &str = "target/nextest/real-gpu/junit.xml";
/// The nextest profile of `test gpu --real` (`.config/nextest.toml`): the heavy binaries share a test group of two.
const REAL_GPU_PROFILE: &str = "real-gpu";
/// The nextest profile of CI runs (`.config/nextest.toml`): keeps the CI WARP/runner concurrency caps (`warp-heavy = 1`, `heavy-window = 2`, `gpu-tier = 8`, BUILD-049).
const CI_PROFILE: &str = "ci";
/// Most test processes alive at once on the discrete GPU (BUILD-003): about 20 parallel processes lost the device.
const REAL_GPU_THREADS: usize = 4;
/// Most local software-adapter (WARP) tier-C test processes alive at once when xtask supplies the concurrency budget
/// (BUILD-049, BUILD-096): WARP is multi-threaded internally; 8-12 processes hit `0xc0000005` / `gpu_skeleton` timeouts,
/// while 4 processes with `local-warp-heavy = 2` passed 3/3 falsification runs (`532-540 s` vs `762 s` baseline).
const SOFTWARE_GPU_THREADS: usize = 4;
/// How many of the slowest tests `test fast` names after a run.
const SLOWEST: usize = 5;

/// The `n` slowest tests of a nextest JUnit report, slowest first, as `(seconds, "binary test")`.
pub fn slowest_tests(junit: &str, n: usize) -> Vec<(f64, String)> {
    fn attr<'a>(line: &'a str, key: &str) -> Option<&'a str> {
        let at = line.find(&format!(" {key}=\""))? + key.len() + 3;
        Some(&line[at..at + line[at..].find('"')?])
    }
    let mut all: Vec<(f64, String)> = junit
        .lines()
        .filter(|l| l.trim_start().starts_with("<testcase "))
        .filter_map(|l| {
            let secs: f64 = attr(l, "time")?.parse().ok()?;
            let name =
                format!("{} {}", attr(l, "classname")?, attr(l, "name")?).replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">");
            Some((secs, name))
        })
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    all.truncate(n);
    all
}

/// The tests a nextest log reports as aborted with an access violation (`ABORT ... test` followed by `with code 0xc0000005`), each once, in order: on the software adapter
/// that is the WARP crash in `d3d10warp.dll` (docs/learnings.md, "WARP crashes in its own code").
pub fn access_violation_aborts(log: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut lines = log.lines();
    while let Some(l) = lines.next() {
        let Some(at) = l.find("ABORT [") else { continue };
        if !lines.clone().next().is_some_and(|n| n.contains("0xc0000005")) {
            continue;
        }
        // `ABORT [  99.507s] ( 26/176) binary test`: the name follows the progress counter.
        let rest = &l[at..];
        let Some(close) = rest.find(')') else { continue };
        let name = rest[close + 1..].trim().to_string();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

fn package(dir: &str) -> String {
    match dir {
        "app" => "planet".into(),
        "xtask" => "xtask".into(),
        d => format!("planet-{d}"),
    }
}

/// Every crate of the workspace, the selection of a run with nothing to narrow it (BUILD-003).
pub fn all_packages() -> Vec<String> {
    let mut v: Vec<String> = CHAIN.iter().map(|d| package(d)).collect();
    v.extend(["planet-testkit", "planet-perf", "xtask"].map(String::from));
    v
}

/// Crates whose tests `test fast` runs: the changed crates and every crate above them in the chain (BUILD-003, BUILD-021).
/// With nothing changed at all, or a change to the workspace (a manifest, the lock file, `.cargo/`, `.config/`) or to `testkit`,
/// `perf` or a directory under `crates/` that is not in the chain, everything runs. The files that a tier-A test reads select that test's crate: `xtask/`, `.github/`, `deny.toml`,
/// `openspec/changes/` (the unarchived-change check), `tests/goldens/` (the driver and pending lists) and any script file (`.sh`, `.ps1`, `.bat`, `.cmd`, in any letter case) select `xtask`;
/// `clippy.toml` selects `core`; `spikes/mouse-look/` (replayed traces) selects `frame`. Any other change (`docs/`, the rest of
/// `openspec/`, `.claude/`, other `spikes/`, root `*.md`, other tool configuration) selects no crate: no tier-A test reads it.
pub fn packages_for_changes(changed_paths: &[String]) -> Vec<String> {
    let all = all_packages;
    let mut lowest: Option<usize> = None;
    let mut extra: BTreeSet<String> = BTreeSet::new();
    for p in changed_paths {
        let p = p.replace('\\', "/");
        if let Some(rest) = p.strip_prefix("crates/") {
            let dir = rest.split('/').next().unwrap_or("");
            if let Some(i) = CHAIN.iter().position(|c| *c == dir) {
                lowest = Some(lowest.map_or(i, |l| l.min(i)));
            } else {
                // `testkit` and `perf` are used by tests of every crate that depends on them, and a directory this list does not know
                // (a crate added without being put in the chain) has no known place above it: run everything.
                return all();
            }
        } else if p.starts_with("xtask/")
            || p.starts_with(".github/")
            || p == "deny.toml"
            || p.starts_with("openspec/changes/")
            || p.starts_with("tests/goldens/")
            || {
                let lower = p.to_ascii_lowercase();
                [".sh", ".ps1", ".bat", ".cmd"].iter().any(|e| lower.ends_with(e))
            }
        {
            // Read by the repository check tests (no scripts, deny.toml, the CI workflow, unarchived changes, the golden driver lists).
            extra.insert("xtask".into());
        } else if p == "clippy.toml" || p.starts_with("spikes/mouse-look/") {
            // Read by a test of `core` (no platform math) and by the replay of the mouse-look traces in `frame`.
            let dir = if p == "clippy.toml" { "core" } else { "frame" };
            if let Some(i) = CHAIN.iter().position(|c| *c == dir) {
                lowest = Some(lowest.map_or(i, |l| l.min(i)));
            }
        } else if p == "Cargo.toml" || p == "Cargo.lock" || p.starts_with(".cargo/") || p.starts_with(".config/") {
            return all();
        }
    }
    if changed_paths.is_empty() {
        return all();
    }
    let mut v: Vec<String> = lowest.map(|i| CHAIN[i..].iter().map(|d| package(d)).collect()).unwrap_or_default();
    v.extend(extra);
    v
}

/// The crates `test fast` runs: every crate with `--all`, else the selection of the changed paths (empty when none is a crate path).
fn fast_packages(all: bool, changed: &[String]) -> Vec<String> {
    if all {
        all_packages()
    } else {
        packages_for_changes(changed)
    }
}

pub(crate) fn changed_paths(root: &Path) -> Vec<String> {
    let mut paths = Vec::new();
    if let Ok(s) = capture(root, "git", &["status", "--porcelain", "--untracked-files=all"]) {
        paths.extend(s.lines().filter(|l| l.len() > 3).map(|l| l[3..].trim().trim_matches('"').to_string()));
    }
    let base = diff_base(&|r| capture(root, "git", &["rev-parse", "--verify", "--quiet", r]).is_ok());
    if let Ok(s) = capture(root, "git", &["diff", "--name-only", &format!("{base}...HEAD")]) {
        paths.extend(s.lines().map(String::from));
    }
    paths
}

/// What `test fast` says about its test time (BUILD-003).
#[derive(Debug, PartialEq, Eq)]
enum Budget {
    Within,
    /// Over the budget on a run of every crate: reported, not gated.
    Note,
    /// Over the budget on a selection of changed crates: a warning that names the slowest tests.
    Over,
}

fn budget_verdict(test_secs: f64, whole_workspace: bool) -> Budget {
    match (test_secs > FAST_BUDGET_SECS, whole_workspace) {
        (false, _) => Budget::Within,
        (true, true) => Budget::Note,
        (true, false) => Budget::Over,
    }
}

/// The process budget of the owner (2026-10-18; BUILD-014): the build and the tests of a `test fast` run together, from an edit to the
/// first test result, take at most this many seconds.
pub const EDIT_TO_TEST_BUDGET_SECS: f64 = 30.0;

/// The line `test fast` prints for its edit-to-first-test time (build plus test wall time), and whether the budget is exceeded.
/// A warning, never a failure (BUILD-014).
fn edit_to_first_test_line(build_secs: f64, test_secs: f64) -> (String, bool) {
    let total = build_secs + test_secs;
    if total > EDIT_TO_TEST_BUDGET_SECS {
        (
            format!(
                "BUDGET EXCEEDED: edit-to-first-test {total:.0} s > {EDIT_TO_TEST_BUDGET_SECS:.0} s (build {build_secs:.1} s + tests {test_secs:.1} s); make it a Tracked item in docs/status.md (BUILD-014)"
            ),
            true,
        )
    } else {
        (format!("edit-to-first-test {total:.1} s (build {build_secs:.1} s + tests {test_secs:.1} s; budget {EDIT_TO_TEST_BUDGET_SECS:.0} s)"), false)
    }
}

/// The ref a branch is compared with to find its changed files: the remote `origin/main` when there is one, else `main`. A
/// worktree's local `main` is whatever the primary checkout last pulled, often hundreds of commits behind, and against it every
/// change looks like "everything changed" (BUILD-003).
fn diff_base(exists: &dyn Fn(&str) -> bool) -> &'static str {
    if exists("origin/main") {
        "origin/main"
    } else {
        "main"
    }
}

/// The nextest filter of a `test` subcommand. On the real GPU (`test gpu --real`) the tier-B oracles run with tier C:
/// they compare its shaders with the CPU twins (BUILD-003).
fn tier_filter(sub: Option<&str>, real: bool) -> &'static str {
    match sub {
        Some("fast") => TIER_A,
        Some("gpu") if real => TIER_BC_REAL,
        Some("gpu") => TIER_C,
        _ => TIER_AB,
    }
}

/// The packages whose tier-C binaries (`gpu_all`) a CI archive holds (BUILD-018).
const GPU_ARCHIVE_PACKAGES: [&str; 2] = ["planet", "planet-render"];

/// The `cargo` arguments that build the workspace test binaries into the nextest archive `file` (BUILD-018, BUILD-036):
/// built once per OS so every A+B and tier-C shard runs from the archive without compiling.
fn workspace_archive_args(file: &str) -> Vec<String> {
    vec!["nextest".into(), "archive".into(), "--workspace".into(), "--archive-file".into(), file.into()]
}

/// The `cargo` arguments that build the tier-C binaries into the nextest archive `file` (BUILD-018): only the `gpu_all` test binaries of
/// [`GPU_ARCHIVE_PACKAGES`], with the binaries they start (`NEXTEST_BIN_EXE_*`).
fn gpu_archive_args(file: &str) -> Vec<String> {
    let mut v: Vec<String> = vec!["nextest".into(), "archive".into()];
    for p in GPU_ARCHIVE_PACKAGES {
        v.extend(["-p".into(), p.into()]);
    }
    v.extend(["--test".into(), "gpu_all".into(), "--archive-file".into(), file.into()]);
    v
}

/// The package directory relative to the repo root for a workspace package name.
fn package_dir(pkg: &str) -> PathBuf {
    match pkg {
        "planet" => PathBuf::from("crates").join("app"),
        "xtask" => PathBuf::from("xtask"),
        other => PathBuf::from("crates").join(other.strip_prefix("planet-").unwrap_or(other)),
    }
}

/// Integration test target names declared by `dir/Cargo.toml` (explicit `[[test]]` when `autotests = false`, plus `tests/*.rs` stems otherwise).
fn package_test_targets(dir: &Path) -> Vec<String> {
    let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
    let autotests_off = manifest.lines().any(|l| l.trim().replace(' ', "") == "autotests=false");
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut in_test = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_test = line == "[[test]]";
        } else if in_test {
            if let Some(rest) = line.strip_prefix("name") {
                if let Some(val) = rest.split_once('=').and_then(|(_, v)| v.trim().strip_prefix('"')).and_then(|v| v.split('"').next()) {
                    names.insert(val.to_string());
                }
            }
        }
    }
    if !autotests_off {
        if let Ok(rd) = std::fs::read_dir(dir.join("tests")) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "rs") {
                    if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                        names.insert(stem.to_string());
                    }
                }
            }
        }
    }
    names.into_iter().collect()
}

/// Cargo target-selection flags matching `tier_filter(sub, real)` so `test fast` compiles neither `oracle_*` nor `gpu_*`,
/// `test` (A+B) never compiles `gpu_*`, and `test gpu` compiles only the tier's test targets plus required binaries (BUILD-018, BUILD-036).
fn tier_target_args(root: &Path, sub: Option<&str>, real: bool, pkgs: &[String]) -> Vec<String> {
    let mut has_lib = false;
    let mut has_bin = false;
    let mut tests: BTreeSet<String> = BTreeSet::new();
    for p in pkgs {
        let dir = root.join(package_dir(p));
        if dir.join("src").join("lib.rs").is_file() {
            has_lib = true;
        }
        if dir.join("src").join("main.rs").is_file() || dir.join("src").join("bin").is_dir() {
            has_bin = true;
        }
        for t in package_test_targets(&dir) {
            let keep = match sub {
                Some("fast") => !t.starts_with("gpu_") && !t.starts_with("oracle_"),
                Some("gpu") if real => t.starts_with("gpu_") || t.starts_with("oracle_"),
                Some("gpu") => t.starts_with("gpu_"),
                _ => !t.starts_with("gpu_"),
            };
            if keep {
                tests.insert(t);
            }
        }
    }
    let mut out = Vec::new();
    if sub != Some("gpu") && has_lib {
        out.push("--lib".into());
    }
    if has_bin {
        out.push("--bins".into());
    }
    for t in tests {
        out.extend(["--test".into(), t]);
    }
    out
}

/// The heavy Windows WARP tier-C tests (`.config/nextest.toml` `warp-heavy` and 450 s limit entries) partitioned into four balanced
/// buckets so no shard piles up multiple serialised multi-minute tests (BUILD-018). Every other `binary(/^gpu_/)` test runs via the
/// complement filter with `--partition hash:N/4`, so every existing and future tier-C test runs in exactly one shard.
const WARP_SHARDS: [&[&str]; 4] = [
    &[
        "gpu_stills::a_still_runs_the_clipmap_shadow_by_default_and_not_with_the_flag",
        "gpu_bench::the_bench_draws_the_ground_sets_with_the_ci_pack_bound_with_no_hole_and_moves_the_lit_picture",
        "gpu_window::the_gate_passes_on_a_small_world_without_the_chunk_stage_which_is_the_default",
        "gpu_stills::the_stills_scene_draws_each_pose_with_its_horizon_maps_baked",
        "gpu_indirect::the_indirect_path_draws_the_image_of_the_per_draw_loop",
        "gpu_window::the_item_sweep_visits_ten_large_plateaus_and_craters_at_2000_m_without_a_refused_plan",
        "gpu_window::a_look_edit_is_reloaded_by_the_running_window_and_a_bad_one_is_refused_and_the_look_stays",
    ],
    &[
        "gpu_window::the_window_path_opens_runs_the_flight_lit_with_the_atmosphere_and_closes",
        "gpu_material_lit::the_lit_ground_with_the_material_and_the_ci_pack_matches_the_adapters_goldens",
        "gpu_ground_look::the_hills_cast_the_march_shadow_onto_the_ground_at_eye_level_and_from_above_at_ten_and_two_degrees_of_sun_and_match_the_adapters_goldens",
        "gpu_stream_perf::the_lit_scene_runs_every_view_and_both_flights_with_a_pass_row_each_and_logs_the_metrics_in_smoke_mode",
        "gpu_skeleton::the_draw_flag_selects_the_path_and_every_loop_draws_the_same_frame_on_either",
        "gpu_stills::the_stills_scene_draws_one_pose_by_name_and_refuses_a_bad_call",
        "gpu_steep_terrain::ten_scripted_views_on_steep_terrain_have_no_holes",
        "gpu_window::the_item_sweep_visits_ten_large_plateaus_and_craters_at_200_m_without_a_refused_plan",
        "gpu_window::a_look_whose_atmosphere_does_not_fit_the_world_gives_the_lit_path_without_the_atmosphere_and_says_why",
    ],
    &[
        "gpu_lit_stream_flicker::the_lit_coast_view_over_streamed_tiles_draws_the_same_pixels_still_and_after_a_small_turn_and_back",
        "gpu_stream_perf::a_streaming_scene_on_the_lit_path_logs_beside_the_debug_path_under_its_own_name",
        "gpu_edit_perf::the_edit_latency_scene_runs_end_to_end_in_smoke_mode_and_prints_its_table",
        "gpu_still_flicker::a_still_camera_after_streaming_settles_draws_the_same_pixels_frame_after_frame",
        "gpu_overlay::the_overlay_inspection_images_are_written_for_a_look",
        "gpu_window::the_item_sweep_visits_ten_large_plateaus_and_craters_at_30_m_without_a_refused_plan",
        "gpu_window::a_world_with_a_bake_has_an_ocean_and_the_window_draws_its_water_through_the_water_pass",
    ],
    &[
        "gpu_water::a_coastal_flight_at_low_altitude_flickers_within_the_budget_while_the_lod_changes_under_it",
        "gpu_water_coverage::the_water_class_covers_every_ocean_connected_sea_pixel_of_a_real_world_out_to_the_horizon",
        "gpu_stream_perf::the_flight_capture_writes_a_png_sequence_per_flight_and_shore_filter_and_is_no_measurement",
        "gpu_stream_perf::a_lit_view_a_lit_flight_and_a_stream_scene_log_their_cpu_calibration_when_asked_even_in_a_smoke_run",
        "gpu_window::the_editor_mode_places_drags_types_undoes_and_deletes_in_the_real_window_and_writes_the_item_file",
        "gpu_stream_perf::an_in_memory_run_is_labelled_not_the_production_source_and_real_runs_refuse_without_a_store_and_on_software",
        "gpu_window::the_item_sweep_over_a_dense_brush_cluster_a_ridge_a_hill_and_a_crater_has_no_refused_plan",
        "gpu_window::the_clipmap_shadow_pass_runs_with_the_lit_frames_by_default_and_the_flag_turns_it_off",
    ],
];

/// The 45 s and longer tier-A+B tests of the Windows run of 2026-12-21 (main at 76e2b2181) in four buckets, one per `--ab-shard N/4` part, assigned so
/// that the four parts' summed test times are equal within 2 % beside the hash classes of every other test (BUILD-098). Every other A+B test runs via the complement filter with `--partition hash:N/4`.
/// A name is the test's own name as nextest prints it after the binary id (`module::function`).
const AB_SHARDS: [&[&str]; 4] = [
    &[
        "oracle_water_cut::the_cut_water_nodes_cover_the_same_sea_pixels_as_the_full_selection_in_the_four_coast_views_and_drop_between_a_twentieth_and_two_thirds_of_the_nodes",
        "oracle_stream_smoke::the_streamer_and_the_pool_of_a_short_dive_show_no_configuration_cap",
        "relief_drivers::synthetic_isotropic_layer_phase_modulation_crop_0",
        "local_relief::the_surface_material_table_is_no_input",
        "local_relief::cube_edge_cross_fade_band_keeps_rms_within_ten_percent_for_noise_and_stamps",
        "global_class::the_class_sample_keeps_the_continent_and_the_shore_and_takes_the_class_elevation_and_its_climate",
        "local_relief::centres_in_a_world_with_recipes_match_base_plus_change_on_water_and_add_f_r_on_land",
    ],
    &[
        "oracle_test252::work_counts_on_the_recorded_path_do_not_exceed_main",
        "oracle_world_preview::seeds_1_to_5_pass_the_relief_bands_of_spike_93_in_the_gate_form",
        "tests::a_region_of_a_regions_file_bakes_over_the_worlds_definition_and_items_and_opens_as_a_commit",
        "default_world_relief::default_earth_world_enables_local_relief_on_land_and_keeps_sea_floor_unchanged",
        "oracle_atmosphere::a_camera_walking_at_one_metre_in_millimetre_steps_makes_no_step_the_reference_does_not",
        "ice::the_field_over_a_climate_is_polar_and_alpine_the_same_bits_on_any_thread_count",
        "runtime_layer::the_certificate_never_changes_a_weight_over_plains_from_the_sea_to_far_above_it",
        "local_relief::under_the_sea_the_crease_share_is_todays",
        "local_relief::two_tables_read_interleaved_on_threads_give_what_each_gives_alone",
    ],
    &[
        "default_world_relief::cutover_misses_pre_cutover_store_keys_cleanly_without_modifying_the_store",
        "runtime_layer::on_the_sea_and_its_shore_the_height_is_the_plain_reads_at_the_production_geometry",
    ],
    &[
        "tests::the_base_under_a_commit_is_the_bakes_base_bit_for_bit_and_carries_the_commits_base_id",
        "local_relief::a_read_gives_the_same_bits_cold_warm_batched_threaded_and_after_other_faces",
        "default_world_relief::shared_field_after_edit_matches_fresh_world_bit_for_bit_inside_and_outside_reach",
        "relief_drivers::synthetic_isotropic_layer_phase_modulation_crop_1",
        "relief_shore::noise_shore_fade_and_continuity",
        "local_relief::across_cube_edges_and_corners_the_height_has_no_step",
        "oracle_frustum_cut::no_tile_with_a_visible_triangle_is_cut_in_the_standard_views",
    ],
];

/// Which sharding a run applies: the tier-C WARP buckets (`--warp-shard N/4`) or the tier-A+B buckets (`--ab-shard N/4`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShardKind {
    Warp,
    Ab,
}

impl ShardKind {
    fn flag(self) -> &'static str {
        match self {
            ShardKind::Warp => "--warp-shard",
            ShardKind::Ab => "--ab-shard",
        }
    }
    fn buckets(self) -> &'static [&'static [&'static str]] {
        match self {
            ShardKind::Warp => &WARP_SHARDS,
            ShardKind::Ab => &AB_SHARDS,
        }
    }
    fn tier(self) -> &'static str {
        match self {
            ShardKind::Warp => TIER_C,
            ShardKind::Ab => TIER_AB,
        }
    }
}

fn parse_shard(kind: ShardKind, spec: &str) -> Result<(usize, usize), String> {
    let n = kind.buckets().len();
    let bad = || format!("{} expects `1/{n}` to `{n}/{n}`, got `{spec}`", kind.flag());
    let Some((p, t)) = spec.split_once('/') else {
        return Err(bad());
    };
    let part: usize = p.parse().map_err(|_| bad())?;
    let total: usize = t.parse().map_err(|_| bad())?;
    if total != n || part == 0 || part > total {
        return Err(bad());
    }
    Ok((part, total))
}

fn parse_warp_shard(spec: &str) -> Result<(usize, usize), String> {
    parse_shard(ShardKind::Warp, spec)
}

fn parse_ab_shard(spec: &str) -> Result<(usize, usize), String> {
    parse_shard(ShardKind::Ab, spec)
}

/// The two nextest filters of part `part` of a sharding: the part's own heavy bucket, and every other test of the tier (run with
/// `--partition hash:part/total`), so a test of the tier runs in exactly one part (BUILD-018, BUILD-098).
fn shard_filters(kind: ShardKind, part: usize) -> (String, String) {
    let join_exact = |names: &[&str]| names.iter().map(|n| format!("test(={n})")).collect::<Vec<_>>().join(" or ");
    let tier = kind.tier();
    let heavy = format!("{tier} and ({})", join_exact(kind.buckets()[part - 1]));
    let all_heavy: Vec<&str> = kind.buckets().iter().flat_map(|s| s.iter().copied()).collect();
    let rest = format!("{tier} and not ({})", join_exact(&all_heavy));
    (heavy, rest)
}

/// The number of hash parts of tier C on Linux (`-- --partition hash:N/K` of the `gpu-linux` jobs, BUILD-098).
pub const LINUX_C_PARTS: usize = 2;

/// The test names (binary id and name) `cargo nextest list` prints for `filter` over `archive`, optionally one `--partition` part.
fn listed_tests(root: &Path, archive: &str, filter: &str, partition: Option<&str>) -> Result<Vec<String>, String> {
    let mut cmd = std::process::Command::new("cargo");
    cmd.current_dir(root).args(["nextest", "list", "--profile", CI_PROFILE, "--archive-file", archive, "--workspace-remap"]).arg(root);
    cmd.args(["-E", filter, "--message-format", "oneline"]);
    if let Some(p) = partition {
        cmd.args(["--partition", p]);
    }
    let out = cmd.output().map_err(|e| format!("cargo nextest list: {e}"))?;
    if !out.status.success() {
        return Err(format!("cargo nextest list -E '{filter}' failed: {}", String::from_utf8_lossy(&out.stderr)));
    }
    Ok(String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect())
}

/// The union of `parts` against the unsharded `whole`: every test in exactly one part, none missing, none twice.
fn shard_difference(label: &str, whole: &[String], parts: &[Vec<String>]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut seen: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for (i, part) in parts.iter().enumerate() {
        for t in part {
            if let Some(first) = seen.insert(t, i + 1) {
                problems.push(format!("{label}: `{t}` runs in part {first} and part {}", i + 1));
            }
        }
    }
    let all: BTreeSet<&str> = whole.iter().map(String::as_str).collect();
    for t in &all {
        if !seen.contains_key(t) {
            problems.push(format!("{label}: `{t}` runs in no part"));
        }
    }
    for t in seen.keys() {
        if !all.contains(t) {
            problems.push(format!("{label}: `{t}` runs in a part but is not in the unsharded list"));
        }
    }
    problems
}

/// `cargo xtask shard-proof --archive-file FILE` (BUILD-098): the union of the A+B parts (`--ab-shard`), the tier-C WARP parts
/// (`--warp-shard`) and the Linux tier-C parts equals the unsharded `nextest list` of the same archive, each test once.
pub fn shard_proof(root: &Path, args: &[String]) -> Res {
    let archive = match args {
        [flag, file] if flag == "--archive-file" => file.clone(),
        _ => return Err("usage: cargo xtask shard-proof --archive-file FILE".to_string()),
    };
    let mut problems = Vec::new();
    for kind in [ShardKind::Ab, ShardKind::Warp] {
        let whole = listed_tests(root, &archive, kind.tier(), None)?;
        let mut parts = Vec::new();
        for part in 1..=kind.buckets().len() {
            let (heavy, rest) = shard_filters(kind, part);
            let mut one = listed_tests(root, &archive, &heavy, None)?;
            if one.len() < kind.buckets()[part - 1].len() {
                problems.push(format!(
                    "{} part {part}: its bucket names {} tests but the filter lists {} (a renamed or removed test)",
                    kind.flag(),
                    kind.buckets()[part - 1].len(),
                    one.len()
                ));
            }
            one.extend(listed_tests(root, &archive, &rest, Some(&format!("hash:{part}/{}", kind.buckets().len())))?);
            parts.push(one);
        }
        let sizes: Vec<usize> = parts.iter().map(Vec::len).collect();
        eprintln!("shard-proof {}: {} tests unsharded, parts {sizes:?}", kind.flag(), whole.len());
        if whole.is_empty() {
            problems.push(format!("{}: the unsharded list is empty", kind.flag()));
        }
        problems.extend(shard_difference(kind.flag(), &whole, &parts));
    }
    // Tier C on Linux: hash parts of the whole tier.
    let whole = listed_tests(root, &archive, TIER_C, None)?;
    let parts = (1..=LINUX_C_PARTS)
        .map(|n| listed_tests(root, &archive, TIER_C, Some(&format!("hash:{n}/{LINUX_C_PARTS}"))))
        .collect::<Result<Vec<_>, _>>()?;
    eprintln!(
        "shard-proof linux C hash parts: {} tests unsharded, parts {:?}",
        whole.len(),
        parts.iter().map(Vec::len).collect::<Vec<_>>()
    );
    problems.extend(shard_difference("linux C", &whole, &parts));
    if problems.is_empty() {
        eprintln!("shard-proof: every test of tiers A+B and C runs in exactly one part of every sharding");
        Ok(())
    } else {
        Err(format!("shard-proof found {} problem(s):\n{}", problems.len(), problems.join("\n")))
    }
}

/// True when the caller already passed a `-j` or `--test-threads` flag to nextest.
fn caller_sets_threads(passthrough: &[&str]) -> bool {
    passthrough.iter().any(|a| *a == "-j" || a.starts_with("-j") || *a == "--test-threads" || a.starts_with("--test-threads="))
}

/// The nextest arguments that cap a run on the discrete GPU (BUILD-003): the `real-gpu` profile and at most [`REAL_GPU_THREADS`]
/// processes at once, unless the caller passed its own `-j` / `--test-threads`. Nothing for a run on a software adapter.
fn real_gpu_args(real: bool, passthrough: &[&str]) -> Vec<String> {
    if !real {
        return Vec::new();
    }
    let mut v: Vec<String> = vec!["--profile".into(), REAL_GPU_PROFILE.into()];
    if !caller_sets_threads(passthrough) {
        v.extend(["--test-threads".into(), REAL_GPU_THREADS.to_string()]);
    }
    v
}

/// Adjusts xtask's injected heavy-lock concurrency budget for the test subcommand (BUILD-049, BUILD-096):
/// - `--real` or an explicit CLI `-j`/`--test-threads` drops `NEXTEST_TEST_THREADS` so `--real`'s cap or the caller wins.
/// - Local software `test gpu` caps any xtask-injected `NEXTEST_TEST_THREADS` at [`SOFTWARE_GPU_THREADS`] while keeping
///   `CARGO_BUILD_JOBS` at the full exclusive budget (explicit env values were already omitted by `heavy::concurrency_env`).
fn apply_test_thread_cap(
    sub: Option<&str>,
    real: bool,
    is_ci: bool,
    caller_threads: bool,
    budget_env: Vec<(&'static str, String)>,
) -> Vec<(&'static str, String)> {
    budget_env
        .into_iter()
        .filter_map(|(k, v)| {
            if k != "NEXTEST_TEST_THREADS" {
                return Some((k, v));
            }
            if real || caller_threads {
                return None;
            }
            if sub == Some("gpu") && !is_ci {
                let capped = v.parse::<usize>().map_or(SOFTWARE_GPU_THREADS, |n| n.min(SOFTWARE_GPU_THREADS));
                return Some((k, capped.to_string()));
            }
            Some((k, v))
        })
        .collect()
}

/// Selects `--profile ci` automatically when running in CI on a software adapter unless the caller already passed `--profile` / `-P` (BUILD-049).
fn ci_profile_args(is_ci: bool, real: bool, passthrough: &[&str]) -> Vec<String> {
    if !is_ci || real {
        return Vec::new();
    }
    let own = passthrough.iter().any(|a| *a == "--profile" || a.starts_with("--profile=") || *a == "-P" || a.starts_with("-P"));
    if own {
        Vec::new()
    } else {
        vec!["--profile".into(), CI_PROFILE.into()]
    }
}

/// `--no-fail-fast` for the GPU tier (BUILD-003): every golden test runs to the end and writes its candidates, so one failing test
/// no longer cancels the rest and hides their candidates from `golden-review` (CI's WARP run delivered only the sky goldens of the
/// first failing test). Left out when the caller passed its own `--fail-fast` / `--no-fail-fast`.
fn fail_fast_args(sub: Option<&str>, passthrough: &[&str]) -> Vec<String> {
    let own = passthrough.iter().any(|a| *a == "--fail-fast" || *a == "--no-fail-fast");
    if sub == Some("gpu") && !own {
        vec!["--no-fail-fast".into()]
    } else {
        Vec::new()
    }
}

/// What a run of `test` measured: the test time (nextest's run, not the compile) and whether the run selected every crate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TestTiming {
    pub test_secs: f64,
    pub whole: bool,
}

/// Scoped tier-C GPU selection passed by `prepush` (BUILD-095): builds and runs only the selected packages and nextest filter.
pub(crate) struct GpuSelection<'a> {
    pub packages: &'a [String],
    pub filter: &'a str,
}

pub fn test(root: &Path, args: &[String]) -> Res {
    test_timed(root, args).map(|_| ())
}

/// Scoped software tier-C run for `prepush` (BUILD-095): keeps the same adapter, logging, JUnit, `--no-fail-fast`,
/// candidate-golden reporting and WARP diagnostics as `test gpu`, but builds and runs only `selection`.
pub(crate) fn test_gpu_scoped(root: &Path, selection: GpuSelection<'_>) -> Res {
    test_timed_with(root, &["gpu".to_string()], Some(selection)).map(|_| ())
}

/// [`test`] that also says how long the tests took and what they covered (BUILD-003), for `cargo xtask accept`.
pub fn test_timed(root: &Path, args: &[String]) -> Result<TestTiming, String> {
    test_timed_with(root, args, None)
}

fn test_timed_with(root: &Path, args: &[String], gpu_selection: Option<GpuSelection<'_>>) -> Result<TestTiming, String> {
    let mut sub = None;
    let (mut strict, mut real, mut all) = (false, false, false);
    let (mut archive_out, mut archive_in): (Option<String>, Option<String>) = (None, None);
    let mut shard: Option<(ShardKind, usize, usize)> = None;
    let mut passthrough: Vec<&str> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "fast" | "gpu" if sub.is_none() => sub = Some(a.as_str()),
            "--strict" => strict = true,
            "--real" => real = true,
            "--all" => all = true,
            "--archive-out" => archive_out = Some(it.next().ok_or("--archive-out needs a file")?.clone()),
            "--archive-file" => archive_in = Some(it.next().ok_or("--archive-file needs a file")?.clone()),
            "--warp-shard" => {
                let spec = it.next().ok_or("--warp-shard needs N/4")?;
                let (part, total) = parse_warp_shard(spec)?;
                shard = Some((ShardKind::Warp, part, total));
            }
            "--ab-shard" => {
                let spec = it.next().ok_or("--ab-shard needs N/4")?;
                let (part, total) = parse_ab_shard(spec)?;
                shard = Some((ShardKind::Ab, part, total));
            }
            "--" => {
                passthrough.extend(it.by_ref().map(String::as_str));
            }
            other => {
                return Err(format!(
                    "unknown test argument '{other}'\n(test fast [--all] | test [--archive-out FILE | --archive-file FILE] [--ab-shard N/4] | test gpu [--strict] [--real] [--archive-out FILE | --archive-file FILE] [--warp-shard N/4] [-- nextest args])"
                ))
            }
        }
    }
    if (archive_out.is_some() || archive_in.is_some()) && sub == Some("fast") {
        return Err("--archive-out and --archive-file belong to `test` or `test gpu` (BUILD-018)".to_string());
    }
    if archive_out.is_some() && archive_in.is_some() {
        return Err("--archive-out builds an archive and --archive-file runs one: give one of them".to_string());
    }
    match shard {
        Some((ShardKind::Warp, ..)) if sub != Some("gpu") || real || archive_out.is_some() => {
            return Err("--warp-shard belongs to software `test gpu` runs (BUILD-018)".to_string());
        }
        Some((ShardKind::Ab, ..)) if sub.is_some() || archive_out.is_some() => {
            return Err(
                "--ab-shard belongs to `test` (tiers A and B) runs, not to `test fast`, `test gpu` or an archive build (BUILD-098)"
                    .to_string(),
            );
        }
        _ => {}
    }
    // `test --archive-out FILE` / `test gpu --archive-out FILE`: one build into a nextest archive and nothing else (BUILD-018, BUILD-036).
    if let Some(out) = &archive_out {
        let args = if sub == Some("gpu") { gpu_archive_args(out) } else { workspace_archive_args(out) };
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let built = Instant::now();
        run(root, "cargo", &args, &[])?;
        let label = if sub == Some("gpu") { "test gpu" } else { "test" };
        eprintln!("{label}: archive {out} built in {:.1}s", built.elapsed().as_secs_f64());
        return Ok(TestTiming { test_secs: 0.0, whole: true });
    }
    let adapter = if real { "hardware" } else { "software" };
    let env_strict = std::env::var("PLANET_GOLDEN_STRICT").unwrap_or_default() == "1";
    // The marker directory of checks that are NOT RUN on a locked desktop (TEST-073): cleared before the run, counted after it.
    let not_run_dir = root.join(crate::util::NOT_RUN_DIR);
    planet_perf::desktop::clear(&not_run_dir);
    let not_run_dir = not_run_dir.to_string_lossy().into_owned();
    let archive_env = archive_in
        .as_ref()
        .map(|f| {
            let p = Path::new(f);
            let abs = if p.is_absolute() { p.to_path_buf() } else { root.join(p) };
            abs.to_string_lossy().into_owned()
        })
        .unwrap_or_default();
    let is_ci = std::env::var_os("CI").is_some_and(|v| !v.is_empty());
    let budget_env = apply_test_thread_cap(sub, real, is_ci, caller_sets_threads(&passthrough), crate::heavy::concurrency_env());
    if !budget_env.is_empty() {
        let mode = match crate::heavy::lock_budget_mode() {
            crate::heavy::BudgetMode::Exclusive => "exclusive",
            crate::heavy::BudgetMode::Shared => "shared",
            crate::heavy::BudgetMode::Unlocked => "unlocked",
        };
        let pairs: Vec<String> = budget_env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        eprintln!("heavy-run budget ({mode}): {}", pairs.join(" "));
    }
    let mut env = vec![
        ("PLANET_ADAPTER", adapter),
        ("PLANET_GOLDEN_STRICT", if strict || env_strict { "1" } else { "0" }),
        (planet_perf::desktop::MARKER_ENV, not_run_dir.as_str()),
    ];
    if !archive_env.is_empty() {
        env.push(("PLANET_ARCHIVE_FILE", archive_env.as_str()));
    }
    for (k, v) in &budget_env {
        env.push((*k, v.as_str()));
    }
    // A report left by an earlier run must not be taken for this one's.
    let _ = std::fs::remove_file(root.join(if real { JUNIT_REAL } else { JUNIT }));
    // Compiled test binaries using `env!("CARGO_TARGET_TMPDIR")` expect `target/tmp` to exist even on clean archive-runner checkouts.
    let _ = std::fs::create_dir_all(root.join("target").join("tmp"));

    let mut base_cmd: Vec<String> = vec!["nextest".into(), "run".into(), "--no-tests=pass".into()];
    let mut whole = sub != Some("fast");
    let mut selection: Vec<String> = Vec::new();
    let mut fast_crates: Vec<String> = Vec::new();
    let mut target_args: Vec<String> = Vec::new();
    if let Some(gpu) = gpu_selection.as_ref() {
        whole = false;
        target_args = tier_target_args(root, Some("gpu"), real, gpu.packages);
        for p in gpu.packages {
            selection.extend(["-p".into(), p.clone()]);
        }
    } else if sub == Some("fast") {
        let pkgs = fast_packages(all, &changed_paths(root));
        if pkgs.is_empty() {
            eprintln!("test fast: no crate changed (the change touches no crate path), so there is nothing to run (BUILD-021)");
            return Ok(TestTiming { test_secs: 0.0, whole: false });
        }
        whole = pkgs == all_packages();
        eprintln!("test fast: {}", if whole { "every crate".to_string() } else { pkgs.join(", ") });
        target_args = tier_target_args(root, sub, real, &pkgs);
        for p in pkgs {
            fast_crates.push(p.clone());
            selection.extend(["-p".into(), p]);
        }
    } else if let Some(file) = &archive_in {
        // A run from an archive builds nothing and selects no packages: the archive holds the binaries, the workspace is this checkout.
        selection.extend(["--archive-file".into(), file.clone(), "--workspace-remap".into(), root.display().to_string()]);
    } else {
        selection.push("--workspace".into());
        target_args = tier_target_args(root, sub, real, &all_packages());
    }
    base_cmd.extend(selection.iter().cloned());
    base_cmd.extend(target_args.iter().cloned());
    let extra_args: Vec<String> = real_gpu_args(real, &passthrough)
        .into_iter()
        .chain(ci_profile_args(is_ci, real, &passthrough))
        .chain(fail_fast_args(sub, &passthrough))
        .chain(passthrough.iter().map(|s| s.to_string()))
        .collect();
    // The compile is timed apart from the tests: the budget is for the tests (BUILD-003), and an incremental compile of the
    // changed crate is the compiler's time.
    // The whole output goes to a log file too (BUILD-012), whose path is printed at the end, pass or fail.
    let secs_now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    // A log that cannot be created is a warning: the tests still run, on the console only.
    let log = match testlog::new_log(&root.join(testlog::DIR), &testlog::command_key(sub, real), secs_now) {
        Ok(p) => Some(p),
        Err(e) => {
            eprintln!("warning: no test log this run ({e})");
            None
        }
    };
    let log_path = log.as_ref().map(|l| l.strip_prefix(root).unwrap_or(l).display().to_string().replace('\\', "/"));
    let say_log = || {
        if let Some(p) = &log_path {
            eprintln!("full output: {p}");
        }
    };
    let go = |args: &[&str]| match &log {
        Some(l) => testlog::run_logged(root, "cargo", args, &env, l),
        None => run(root, "cargo", args, &env),
    };
    let built = Instant::now();
    if archive_in.is_none() {
        let mut build: Vec<&str> = vec!["nextest", "run", "--no-run"];
        build.extend(selection.iter().map(String::as_str));
        build.extend(target_args.iter().map(String::as_str));
        if let Err(e) = go(&build) {
            say_log();
            return Err(e);
        }
    }
    let build_secs = built.elapsed().as_secs_f64();
    let started = Instant::now();
    let result = if let Some((kind, part, total)) = shard {
        let (heavy_filter, rest_filter) = shard_filters(kind, part);
        let mut heavy_cmd = base_cmd.clone();
        heavy_cmd.extend(["-E".into(), heavy_filter]);
        heavy_cmd.extend(extra_args.iter().cloned());
        let heavy_refs: Vec<&str> = heavy_cmd.iter().map(String::as_str).collect();
        let heavy_res = go(&heavy_refs);

        let mut rest_cmd = base_cmd;
        rest_cmd.extend(["-E".into(), rest_filter, "--partition".into(), format!("hash:{part}/{total}")]);
        rest_cmd.extend(extra_args);
        let rest_refs: Vec<&str> = rest_cmd.iter().map(String::as_str).collect();
        let rest_res = go(&rest_refs);

        match (heavy_res, rest_res) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(e), Ok(())) | (Ok(()), Err(e)) => Err(e),
            (Err(e1), Err(e2)) => Err(format!("{e1}; {e2}")),
        }
    } else {
        let mut cmd = base_cmd;
        let filter = gpu_selection.as_ref().map_or_else(|| tier_filter(sub, real).to_string(), |g| g.filter.to_string());
        cmd.extend(["-E".into(), filter]);
        cmd.extend(extra_args);
        let args: Vec<&str> = cmd.iter().map(String::as_str).collect();
        go(&args)
    };

    let secs = started.elapsed().as_secs_f64();
    eprintln!("elapsed {secs:.1}s (tests; build {build_secs:.1}s)");
    let not_run = crate::util::say_not_run(root, if real { "test gpu --real" } else { "test" });
    if sub == Some("fast") {
        eprintln!("{}", edit_to_first_test_line(build_secs, secs).0);
        // The series of these times (BUILD-019): a warning when it cannot be written, never a failure.
        let line = testlog::series_line(secs_now, &fast_crates, whole, build_secs, secs, result.is_ok());
        if let Err(e) = testlog::append_series(&root.join(testlog::DIR), &line) {
            eprintln!("warning: the test fast series was not written ({e})");
        }
    }
    if sub == Some("fast") {
        match budget_verdict(secs, whole) {
            Budget::Within => {}
            Budget::Note => eprintln!(
                "note: a run of every crate took {secs:.1}s; the {FAST_BUDGET_SECS}s budget gates a selection of changed crates, not the whole workspace (BUILD-003)"
            ),
            Budget::Over => eprintln!("warning: test fast took {secs:.1}s, over the {FAST_BUDGET_SECS}s budget (BUILD-003); see docs/status.md"),
        }
    }
    if sub == Some("fast") {
        // The budget is a warning, not a failure: a loaded machine makes any hard limit flaky. The names make a regression
        // easy to find.
        if let Ok(junit) = std::fs::read_to_string(root.join(JUNIT)) {
            eprintln!("slowest {SLOWEST} tests (a machine running other work inflates them all):");
            for (t, name) in slowest_tests(&junit, SLOWEST) {
                eprintln!("  {t:6.2}s  {name}");
            }
        }
    }
    if sub == Some("gpu") {
        let pending = candidates(root);
        if !pending.is_empty() {
            eprintln!("{} candidate golden(s) wait for the owner's /bless (`cargo xtask bless` lists them)", pending.len());
        }
    }
    // An access violation of a test process on the software adapter is the WARP crash (d3d10warp.dll): named, so that a reader sees it at once and CI judges. The run
    // still counts as failed: no retry, no skip, the exit code is unchanged (BUILD-003).
    if !real && result.is_err() {
        let aborts = log.as_ref().and_then(|l| std::fs::read_to_string(l).ok()).map(|t| access_violation_aborts(&t)).unwrap_or_default();
        for name in &aborts {
            eprintln!(
                "WARP crash (d3d10warp), CI judges: {name} aborted with 0xc0000005; the step still counts as failed (docs/learnings.md)"
            );
        }
    }
    say_log();
    // Checks NOT RUN on a locked desktop leave the run incomplete, not a pass (TEST-073): exit code 3 after the summary and the candidates above; a failure keeps its own.
    if real && not_run > 0 && result.is_ok() {
        return Err(format!(
            "{} {not_run} real-GPU check(s) were NOT RUN (desktop locked); the run is incomplete, not a pass",
            crate::util::INCOMPLETE
        ));
    }
    result.map(|()| TestTiming { test_secs: secs, whole })
}

/// How `cargo xtask accept` reads the timing of `test fast` (BUILD-003): within the budget, or over it on a selection of changed
/// crates, is judged; a run of every crate is reported with its number and never fails the step. `Ok` carries the note for the
/// step's row.
pub fn judge_fast_timing(t: TestTiming) -> Result<String, String> {
    match budget_verdict(t.test_secs, t.whole) {
        Budget::Within => Ok(format!(" ({:.1} s of tests, budget {FAST_BUDGET_SECS} s)", t.test_secs)),
        Budget::Note => Ok(format!(" (whole workspace: reported (BUILD-003), {:.1} s of tests, budget {FAST_BUDGET_SECS} s)", t.test_secs)),
        Budget::Over => {
            Err(format!("test fast took {:.1}s of tests, budget is {FAST_BUDGET_SECS} s (owner, 2026-10-16; BUILD-003)", t.test_secs))
        }
    }
}

pub fn check(root: &Path) -> Res {
    run(root, "cargo", &["fmt", "--all", "--", "--check"], &[])?;
    let build_budget: Vec<(&str, String)> = crate::heavy::concurrency_env().into_iter().filter(|(k, _)| *k == "CARGO_BUILD_JOBS").collect();
    let clippy_env: Vec<(&str, &str)> = build_budget.iter().map(|(k, v)| (*k, v.as_str())).collect();
    run(root, "cargo", &["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"], &clippy_env)?;
    crate::layering::run(root)?;
    stale_pending(root)
}

/// Names in `tests/goldens/pending.txt` that already have a golden for some adapter: `/bless` must remove them.
pub fn stale_pending_names(root: &Path) -> Vec<String> {
    let list = std::fs::read_to_string(root.join("tests").join("goldens").join("pending.txt")).unwrap_or_default();
    let mut files = Vec::new();
    files_with_ext(&root.join("tests").join("goldens"), "png", &mut files);
    list.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter(|name| files.iter().any(|f| f.file_stem().is_some_and(|s| s == *name)))
        .map(String::from)
        .collect()
}

fn stale_pending(root: &Path) -> Res {
    let stale = stale_pending_names(root);
    if stale.is_empty() {
        Ok(())
    } else {
        Err(format!("tests/goldens/pending.txt lists goldens that are already blessed (remove the lines): {}", stale.join(", ")))
    }
}

/// Candidate goldens under `target/review/candidates/<adapter>/<name>.png` that have no golden yet or differ from it.
pub fn candidates(root: &Path) -> Vec<(String, String)> {
    let base = root.join("target").join("review").join("candidates");
    let mut files = Vec::new();
    files_with_ext(&base, "png", &mut files);
    let mut out = Vec::new();
    for f in files {
        let Ok(rel) = f.strip_prefix(&base) else { continue };
        let parts: Vec<String> = rel.iter().map(|s| s.to_string_lossy().into_owned()).collect();
        if let [adapter, name] = parts.as_slice() {
            // Stale candidates identical to the committed golden are not waiting for anyone.
            let golden = root.join("tests").join("goldens").join(adapter).join(name);
            if std::fs::read(&golden).ok().as_deref() == std::fs::read(&f).ok().as_deref() && golden.is_file() {
                continue;
            }
            out.push((adapter.clone(), name.clone()));
        }
    }
    out
}

/// What `cargo xtask repro <file>` was given (VIEW-026): a terrain bundle, or the camera path file F9 wrote beside one
/// (`frame-<n>-path.txt` next to `frame-<n>.bundle`). Returns the bundle's name and the path file's, when the file names one.
fn repro_pair(file: &str) -> (String, Option<String>) {
    match file.strip_suffix("-path.txt") {
        Some(stem) => (format!("{stem}.bundle"), Some(file.to_string())),
        None => (file.to_string(), file.strip_suffix(".bundle").map(|stem| format!("{stem}-path.txt"))),
    }
}

/// The combinations of `repro` options that `--window` refuses (BUILD-054), and the options after `--` without it.
fn window_args_refusal(window: bool, at_commit: bool, every: bool, store: bool, passthrough: bool) -> Res {
    if window && (at_commit || every || store) {
        return Err("--window does not combine with --at-commit, --every or --store (it opens the world the bundle records)".into());
    }
    if !window && passthrough {
        return Err("options after `--` apply to --window only".into());
    }
    Ok(())
}

pub fn repro(root: &Path, args: &[String]) -> Res {
    let mut it = args.iter();
    let mut file = None;
    let (mut every, mut real, mut store, mut at_commit) = (None, false, None, false);
    // `--window` (BUILD-054): the path replays in a window; what follows `--` goes to `planet editor`.
    let (mut window, mut passthrough) = (false, Vec::new());
    while let Some(a) = it.next() {
        match a.as_str() {
            "--window" => window = true,
            "--" => {
                passthrough = it.by_ref().cloned().collect();
                break;
            }
            "--real" => real = true,
            "--at-commit" => at_commit = true,
            "--every" => every = Some(it.next().ok_or("--every needs a count")?.clone()),
            "--store" => store = Some(it.next().ok_or("--store needs a directory")?.clone()),
            other if other.starts_with("--") => {
                return Err(format!("unknown repro option '{other}' (known: --real, --every N, --store DIR, --at-commit, --window)"))
            }
            other => file = Some(other.to_string()),
        }
    }
    let Some(file) = file else {
        return Err("usage: cargo xtask repro <bundle | frame-N-path.txt> [--real] [--every N] [--store DIR] [--at-commit]".into());
    };
    let resolve = |name: &str| {
        std::fs::canonicalize(name)
            .or_else(|_| std::fs::canonicalize(root.join(name)))
            .map(|p| p.to_string_lossy().trim_start_matches("\\?\\").to_string())
    };
    window_args_refusal(window, at_commit, every.is_some(), store.is_some(), !passthrough.is_empty())?;
    let (bundle_name, path_name) = repro_pair(&file);
    let mut bundle = resolve(&bundle_name).map_err(|e| format!("repro bundle '{bundle_name}' not found: {e}"))?;
    if window {
        let path_file = if file.ends_with("-path.txt") { Some(file.clone()) } else { path_name.clone() };
        let path = path_file
            .and_then(|p| resolve(&p).ok())
            .ok_or_else(|| format!("--window needs the camera path (frame-<n>-path.txt) of '{file}', and none was found beside it"))?;
        return crate::windowrepro::run(root, &bundle, &path, real, &passthrough);
    }
    let adapter = if real { "hardware" } else { "software" };
    // `--at-commit` (TEST-071): the replay runs in a worktree of the commit the bundle was recorded at, building into its own target
    // folder; the images still land in this tree's `target/review`.
    let (run_root, env_target, review) = if at_commit {
        let text = std::fs::read_to_string(&bundle).map_err(|e| format!("reading {bundle}: {e}"))?;
        let commit = bundle_commit(&text, &bundle)?;
        if commit.ends_with("+dirty") {
            return Err(format!(
                "{bundle} was recorded at commit {} with uncommitted changes in the tree, so that commit does not reproduce its build and --at-commit cannot replay it; check out that commit, re-apply the changes you made at the time, and replay there",
                commit.trim_end_matches("+dirty")
            ));
        }
        let tree = repro_worktree(root, &commit)?;
        bundle = strip_commit_line(&text, &tree)?;
        let target = root.join("target").join("repro-target").to_string_lossy().into_owned();
        (tree, Some(target), root.join("target").join("review"))
    } else {
        (root.to_path_buf(), None, Path::new("target").join("review"))
    };
    let env: Vec<(&str, &str)> = env_target.iter().map(|t| ("CARGO_TARGET_DIR", t.as_str())).collect();
    let replay_dir = review.join("replay").to_string_lossy().into_owned();
    if file.ends_with("-path.txt") {
        let path = resolve(&file).map_err(|e| format!("camera path '{file}' not found: {e}"))?;
        let mut cargo: Vec<String> = [
            "run",
            "-q",
            "-p",
            "planet",
            "--",
            "test-render",
            "--adapter",
            adapter,
            "--repro",
            &bundle,
            "--replay-path",
            &path,
            "--out-dir",
            &replay_dir,
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        if let Some(n) = every {
            cargo.extend(["--replay-every".to_string(), n]);
        }
        if let Some(dir) = &store {
            cargo.extend(["--store".to_string(), dir.clone()]);
        }
        let refs: Vec<&str> = cargo.iter().map(String::as_str).collect();
        return run(&run_root, "cargo", &refs, &env);
    }
    if every.is_some() {
        return Err("--every applies to a camera path file (frame-N-path.txt)".into());
    }
    if let Some(p) = path_name.filter(|p| resolve(p).is_ok()) {
        println!("a camera path lies beside this bundle: cargo xtask repro {p} replays it pose by pose");
    }
    let out = review.join("repro.png").to_string_lossy().into_owned();
    let mut cargo = vec!["run", "-q", "-p", "planet", "--", "test-render", "--adapter", adapter, "--repro", &bundle, "--out", &out];
    if let Some(dir) = &store {
        cargo.extend(["--store", dir]);
    }
    run(&run_root, "cargo", &cargo, &env)
}

/// The commit a bundle records (`commit <sha>` in its head), or a refusal that says what to do about a bundle without one (TEST-071).
fn bundle_commit(text: &str, bundle: &str) -> Res<String> {
    let head = text.split("\n---\n").next().unwrap_or("");
    head.lines()
        .find_map(|l| l.strip_prefix("commit "))
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty() && c.trim_end_matches("+dirty").chars().all(|ch| ch.is_ascii_hexdigit()))
        .ok_or_else(|| {
            format!(
                concat!(
                    "{} records no commit (bundles made before 2026-11-01 do not), so --at-commit cannot find its build; read the ",
                    "generator and mesh versions in its head (`generator_version`, `mesh_version`), find the commit that had them ",
                    "(`git log -S\"MESH_VERSION: u32 = N\" -- crates/generators`), check it out and replay there; bundles made from now on record theirs",
                ),
                bundle
            )
        })
}

/// The bundle without its `commit` line, written beside the worktree: the old build that replays it need not know the line (TEST-071).
fn strip_commit_line(text: &str, tree: &Path) -> Res<String> {
    let (head, rest) = text
        .split_once(
            "
---
",
        )
        .unwrap_or((text, ""));
    let head: Vec<&str> = head.lines().filter(|l| !l.starts_with("commit ")).collect();
    let path = tree.with_extension("bundle");
    std::fs::write(
        &path,
        format!(
            "{}
---
{rest}",
            head.join(
                "
"
            )
        ),
    )
    .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(path.to_string_lossy().into_owned())
}

/// The worktree of `commit` under `target/repro-worktree/`, made on first use and kept for the next replay of the same commit.
fn repro_worktree(root: &Path, commit: &str) -> Res<PathBuf> {
    let dir = root.join("target").join("repro-worktree").join(&commit[..commit.len().min(12)]);
    if dir.join(".git").exists() {
        return Ok(dir);
    }
    let path = dir.to_string_lossy().into_owned();
    capture(root, "git", &["worktree", "add", "--detach", &path, commit])
        .map_err(|e| format!("cannot check out commit {commit} for the replay ({e}); is it fetched? `git fetch origin` and retry"))?;
    Ok(dir)
}

/// The `cargo` arguments of a perf run. The harness decides readiness itself (ADR 0020: AC power, performance scheme,
/// reference adapter, quiet machine, load and temperature, measured and refused, not asserted); `--machine-ready` is
/// only the owner's override of a failed gate and is passed through when given.
fn perf_cargo_args(args: &[String]) -> Result<Vec<&'static str>, String> {
    let mut v = vec!["run", "--release", "-p", "planet", "--", "test-render", "--perf", "--scene", "terrain", "--adapter", "hardware"];
    for a in args {
        match a.as_str() {
            "--machine-ready" => v.push("--machine-ready"),
            "--loaded" => v.push("--loaded"),
            other => {
                return Err(format!(
                    "unknown perf option '{other}' (known: --machine-ready, the owner's override of a failed readiness gate; --loaded, loaded mode, BUILD-030)"
                ))
            }
        }
    }
    Ok(v)
}

/// The `cargo` arguments of a `cache-verify` run: `planet generate --verify-cache <dir>` plus the options that select the
/// definition and the sample size. Unknown options are refused rather than ignored.
fn cache_verify_args(args: &[String]) -> Result<Vec<String>, String> {
    let mut it = args.iter();
    let dir = it
        .next()
        .filter(|a| !a.starts_with("--"))
        .ok_or("usage: cargo xtask cache-verify <dir> [--world <file> | --seed N] [--sample N]")?;
    let mut v: Vec<String> =
        ["run", "-q", "--release", "-p", "planet", "--", "generate", "--verify-cache"].iter().map(|s| s.to_string()).collect();
    v.push(dir.clone());
    while let Some(a) = it.next() {
        match a.as_str() {
            "--allow-stale" => v.push(a.clone()),
            "--world" | "--seed" | "--sample" => {
                let value = it.next().ok_or_else(|| format!("{a} needs a value"))?;
                v.push(a.clone());
                v.push(value.clone());
            }
            other => return Err(format!("unknown cache-verify option '{other}' (known: --world, --seed, --sample, --allow-stale)")),
        }
    }
    Ok(v)
}

/// `cargo xtask cache-verify`: regenerate a sample of a tile store from the definition and compare it with the store.
pub fn cache_verify(root: &Path, args: &[String]) -> Res {
    let cargo_args = cache_verify_args(args)?;
    let refs: Vec<&str> = cargo_args.iter().map(String::as_str).collect();
    run(root, "cargo", &refs, &[])
}

/// The lit perf scenes (TEST-025): per-pass GPU time of the lit path over the viewer's views and the coastal flights. (`lit-formats`, the
/// same views in both tile formats, went with the vertex format, ADR 0062.)
const LIT_SCENES: [&str; 1] = ["lit"];

/// The `cargo` arguments of `perf lit [--store DIR | --allow-memory-bake] [--global-res N] [--out PATH] [--frames N]
/// [--flight-frames N] [--machine-ready] [--smoke]`: the scenes under the readiness gate; `--smoke` is the
/// software-adapter proof (never a measurement).
fn perf_lit_args(scene: &str, args: &[String]) -> Result<Vec<String>, String> {
    if !LIT_SCENES.contains(&scene) {
        return Err(format!("unknown lit scene '{scene}' (known: {})", LIT_SCENES.join(", ")));
    }
    let mut smoke = false;
    let mut tail: Vec<String> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--smoke" => smoke = true,
            "--machine-ready" | "--loaded" | "--allow-memory-bake" => tail.push(a.clone()),
            "--store" | "--global-res" | "--out" | "--frames" | "--flight-frames" | "--views" | "--prefill-levels" | "--look" | "--ground-pack" | "--world" => {
                let value = it.next().ok_or_else(|| format!("{a} needs a value"))?;
                tail.push(a.clone());
                tail.push(value.clone());
            }
            other => {
                return Err(format!(
                    "unknown perf {scene} option '{other}' (known: --store DIR, --allow-memory-bake, --global-res, --out PATH, --frames N, --flight-frames N, --views a,b,c, --prefill-levels N, --look F, --world F, --smoke, --machine-ready, the owner's override of a failed readiness gate)"
                ))
            }
        }
    }
    let mut v: Vec<String> = if smoke {
        ["run", "-q", "-p", "planet", "--", "test-render", "--perf-smoke", "--scene", scene, "--adapter", "software"]
    } else {
        ["run", "--release", "-p", "planet", "--", "test-render", "--perf", "--scene", scene, "--adapter", "hardware"]
    }
    .iter()
    .map(|s| s.to_string())
    .collect();
    v.extend(tail);
    Ok(v)
}

/// `perf m5 --store DIR [--out DIR] [--machine-ready]`: the first M5 window in the order the architect authorizes it: the lit views and
/// flights, then the seven streaming scenes on the lit path (one child process each). Every
/// part runs under the readiness gate; a failing part does not stop the next; the exit is non-zero if any failed.
fn perf_m5(root: &Path, args: &[String]) -> Res {
    let mut out_dir: Option<String> = None;
    let mut rest: Vec<String> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--out" {
            out_dir = Some(it.next().ok_or("--out needs a directory")?.clone());
        } else if a == "--smoke" {
            return Err(
                "perf m5 is the measured window; smoke the parts with `perf lit --smoke` and `perf stream all --lit --smoke`".into()
            );
        } else {
            rest.push(a.clone());
        }
    }
    let dir = out_dir.unwrap_or_else(|| "perf/logs".to_string());
    let mut failed: Vec<String> = Vec::new();
    for scene in LIT_SCENES {
        let mut a = rest.clone();
        a.push("--out".into());
        a.push(Path::new(&dir).join(format!("{scene}.json")).to_string_lossy().into_owned());
        let cargo_args = perf_lit_args(scene, &a)?;
        let refs: Vec<&str> = cargo_args.iter().map(String::as_str).collect();
        eprintln!("$ cargo {}", refs.join(" "));
        if let Err(e) = run(root, "cargo", &refs, &[]) {
            failed.push(format!("{scene}: {e}"));
        }
        // The next gate must not measure this child's tail (window 6: three refusals after the heavy children).
        settle_cpu_after(scene);
    }
    let mut stream = rest.clone();
    stream.extend(["--lit".to_string(), "--out".to_string(), dir.clone()]);
    if let Err(e) = perf_stream_all(root, &stream, true) {
        failed.push(format!("stream --lit: {e}"));
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("perf m5: {} part(s) failed: {}", failed.len(), failed.join("; ")))
    }
}

/// The `cargo` arguments of `capture flights` (TEST-027) and `capture stills` (TEST-048) and the directory the images go to: the
/// captures of `test-render` (tools beside the harness, never a measurement). `--smoke` runs it on the software adapter.
fn capture_args(args: &[String]) -> Result<(Vec<String>, String), String> {
    let mut it = args.iter();
    let (scene, mut out_dir) = match it.next().map(String::as_str) {
        Some("flights") => ("capture-flights", "target/review/m5-flights".to_string()),
        Some("stills") => ("capture-stills", "target/review/m8-stills".to_string()),
        other => return Err(format!("usage: cargo xtask capture flights [--store DIR | --allow-memory-bake --global-res N] [--out-dir DIR] [--size WxH] [--flight-frames N] [--views A,B] [--smoke], or capture stills --poses FILE [the same options but --flight-frames] (got {other:?})")),
    };
    let mut smoke = false;
    let mut tail: Vec<String> = Vec::new();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--smoke" => smoke = true,
            "--allow-memory-bake" => tail.push(a.clone()),
            "--out-dir" => out_dir = it.next().ok_or("--out-dir needs a directory")?.clone(),
            "--store" | "--global-res" | "--size" | "--flight-frames" | "--poses" | "--views" | "--look" | "--ground-pack" | "--world" | "--prefill-levels" => {
                let value = it.next().ok_or_else(|| format!("{a} needs a value"))?;
                tail.push(a.clone());
                tail.push(value.clone());
            }
            other => {
                return Err(format!(
                    "unknown capture option '{other}' (known: --store DIR, --allow-memory-bake, --global-res, --out-dir DIR, --size WxH, --flight-frames N, --poses FILE, --views A,B, --look F, --world F, --smoke)"
                ))
            }
        }
    }
    let mut v: Vec<String> = if smoke {
        ["run", "-q", "-p", "planet", "--", "test-render", "--scene", scene, "--adapter", "software"]
    } else {
        ["run", "--release", "-p", "planet", "--", "test-render", "--scene", scene, "--adapter", "hardware"]
    }
    .iter()
    .map(|s| s.to_string())
    .collect();
    v.extend(tail);
    v.extend(["--out-dir".to_string(), out_dir.clone()]);
    Ok((v, out_dir))
}

/// The `ffmpeg` arguments that encode one frame sequence (`<dir>/frame_NNNN.png`) at 60 frames per second (the flights' frame step)
/// into `<out>/<name>.mp4`: H.264, yuv420p (plays everywhere), visually lossless.
fn ffmpeg_args(dir: &Path, out: &Path) -> Vec<String> {
    [
        "-y",
        "-loglevel",
        "error",
        "-framerate",
        "60",
        "-i",
        &dir.join("frame_%04d.png").to_string_lossy(),
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-crf",
        "14",
        &out.to_string_lossy(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// `cargo xtask capture flights`: the frames, then a video per flight and shore filter when `ffmpeg` is installed (else the PNG
/// sequences stand and the command says so). Writes only below `--out-dir`.
pub fn capture_cmd(root: &Path, args: &[String]) -> Res {
    let (cargo_args, out_dir) = capture_args(args)?;
    let refs: Vec<&str> = cargo_args.iter().map(String::as_str).collect();
    run(root, "cargo", &refs, &[])?;
    // Stills are PNGs as they are: no video.
    if cargo_args.iter().any(|a| a == "capture-stills") {
        return Ok(());
    }
    let dir = if Path::new(&out_dir).is_absolute() { Path::new(&out_dir).to_path_buf() } else { root.join(&out_dir) };
    let index = std::fs::read_to_string(dir.join("capture.txt")).map_err(|e| format!("{}: {e}", dir.join("capture.txt").display()))?;
    let have_ffmpeg = std::process::Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success());
    if !have_ffmpeg {
        eprintln!("ffmpeg is not on the PATH: the frames are PNG sequences in {} (no video was made)", dir.display());
        return Ok(());
    }
    for line in index.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let mut cols = line.split_whitespace();
        let name = cols.next().unwrap_or("");
        // A one-frame entry is a still (a PNG), not a video.
        if cols.next().and_then(|n| n.parse::<usize>().ok()).is_some_and(|n| n < 2) {
            eprintln!("{name}: a still, {}", dir.join(name).join("frame_0000.png").display());
            continue;
        }
        let mp4 = dir.join(format!("{name}.mp4"));
        let a = ffmpeg_args(&dir.join(name), &mp4);
        let refs: Vec<&str> = a.iter().map(String::as_str).collect();
        eprintln!("$ ffmpeg {}", refs.join(" "));
        run(root, "ffmpeg", &refs, &[])?;
        eprintln!("wrote {}", mp4.display());
    }
    Ok(())
}

/// The `cargo` arguments of `perf preview` (TEST-099): the `preview_latency` example in release with the user's options (`N`, `--threads N`, `--seed N`, `--smoke`; the example refuses the rest).
pub fn perf_preview_args(rest: &[String]) -> Vec<String> {
    let mut v: Vec<String> =
        ["run", "--release", "-q", "-p", "planet-generators", "--example", "preview_latency", "--"].iter().map(|s| s.to_string()).collect();
    v.extend(rest.iter().cloned());
    v
}

/// The `cargo` arguments of `perf global-bake` (GEN-014): the global-bake scene under the same readiness gate, with the grid
/// size and thread count as options. The default grid is the 1 km one of GEN-014 (16384 cells per face edge).
fn perf_global_bake_args(args: &[String]) -> Result<Vec<String>, String> {
    let mut v: Vec<String> =
        ["run", "--release", "-p", "planet", "--", "test-render", "--perf", "--scene", "global-bake", "--adapter", "hardware"]
            .iter()
            .map(|s| s.to_string())
            .collect();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--machine-ready" => v.push(a.clone()),
            "--global-res" | "--threads" => {
                let value = it.next().ok_or_else(|| format!("{a} needs a value"))?;
                v.push(a.clone());
                v.push(value.clone());
            }
            other => {
                return Err(format!(
                    "unknown perf global-bake option '{other}' (known: --global-res, --threads, --machine-ready, the owner's override of a failed readiness gate)"
                ))
            }
        }
    }
    Ok(v)
}

/// The `cargo` arguments of `perf coupled` (GEN-042): the coupled-run scene under the readiness gate; the grid defaults to 2048 cells per face edge.
fn perf_coupled_args(args: &[String]) -> Result<Vec<String>, String> {
    perf_bake_scene_args("coupled", args)
}

/// The `cargo` arguments of a perf scene that takes `--global-res`, `--machine-ready` and, for `coupled`, `--store DIR` (`coupled`).
fn perf_bake_scene_args(scene: &str, args: &[String]) -> Result<Vec<String>, String> {
    let mut v: Vec<String> = ["run", "--release", "-p", "planet", "--", "test-render", "--perf", "--scene", scene, "--adapter", "hardware"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--machine-ready" => v.push(a.clone()),
            "--global-res" => {
                v.push(a.clone());
                v.push(it.next().ok_or_else(|| format!("{a} needs a value"))?.clone());
            }
            "--store" if scene == "coupled" => {
                v.push(a.clone());
                v.push(it.next().ok_or_else(|| format!("{a} needs the directory of a stored bake"))?.clone());
            }
            "--remake-into" if scene == "coupled" => {
                v.push(a.clone());
                v.push(it.next().ok_or_else(|| format!("{a} needs an output directory under target/"))?.clone());
            }
            other => {
                return Err(format!(
                    "unknown perf {scene} option '{other}' (known: --global-res, --machine-ready{}, the owner's override of a failed readiness gate)",
                    match scene {
                        "coupled" => ", --store DIR --remake-into OUT (a fresh make from a stored bake)",
                        _ => "",
                    }
                ))
            }
        }
    }
    Ok(v)
}

/// The streaming scenes of `perf stream` (ADR 0032 point 8 and `dive-cold`, ADR 0045 point 3); `all` runs the seven, one child process each.
/// The edit-to-visible scene (SPIKE-13, M6 exit): run by name under the same gate and options, never part of `all`.
const EDIT_SCENE: &str = "edit-latency";
/// The speed-envelope scene (TEST-047): run by name (`perf envelope`), not part of `perf stream all`.
const ENVELOPE_SCENE: &str = "envelope";
/// The shadow and material cost scene (REND-044, M8 criterion 5): run by name (`perf stream shadow-cost`), not part of `all`.
const COST_SCENE: &str = "shadow-cost";
/// The layer-1 frame scene (REND-052): run by name (`perf stream shadow-layer1`), not part of `all`.
const LAYER1_SCENE: &str = "shadow-layer1";
/// The ground baseline scene (REND-077): run by name (`perf stream ground-baseline`), not part of `all`.
const BASELINE_SCENE: &str = "ground-baseline";
/// The material bench run as a baseline (REND-077): the store-free second run, by name (`perf stream material-bench`), not part of `all`.
const BENCH_SCENE: &str = "material-bench";
/// The flight replay (BUILD-094): run by name (`perf stream flight-replay --repro B --replay-path P --out-dir D`), not part of `all`.
const REPLAY_SCENE: &str = "flight-replay";
/// The procedural instancing bench (REND-095): run by name (`perf stream instancing-bench`), not part of `all`.
const INSTANCING_BENCH_SCENE: &str = "instancing-bench";

const STREAM_SCENES: [&str; 7] = ["dive", "dive-fast", "teleport-1m", "teleport-2km", "look-1m", "look-2km", "dive-cold"];

/// The `cargo` arguments of `perf stream [SCENE|all] [--store DIR | --allow-memory-bake] [--global-res N] [--out PATH]
/// [--machine-ready] [--smoke]` (TEST-019): the streaming scenes under the readiness gate. `--smoke` is the software-adapter
/// proof that the scenes run (a few frames, labelled, never a measurement); without it the scenes need the discrete GPU.
fn perf_stream_args(args: &[String]) -> Result<Vec<String>, String> {
    let mut scene = "streaming".to_string();
    let mut rest = args;
    if let Some(first) = args.first().filter(|a| !a.starts_with("--")) {
        if first == "all" {
            scene = "streaming".into();
        } else if STREAM_SCENES.contains(&first.as_str())
            || first == EDIT_SCENE
            || first == ENVELOPE_SCENE
            || first == COST_SCENE
            || first == LAYER1_SCENE
            || first == BASELINE_SCENE
            || first == BENCH_SCENE
            || first == REPLAY_SCENE
            || first == INSTANCING_BENCH_SCENE
        {
            scene = first.clone();
        } else {
            return Err(format!(
                "unknown streaming scene '{first}' (known: {}, {EDIT_SCENE}, {ENVELOPE_SCENE}, {COST_SCENE}, {LAYER1_SCENE}, {BASELINE_SCENE}, {BENCH_SCENE}, {REPLAY_SCENE}, {INSTANCING_BENCH_SCENE}, all)",
                STREAM_SCENES.join(", ")
            ));
        }
        rest = &args[1..];
    }
    let mut smoke = false;
    let mut tail: Vec<String> = Vec::new();
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--smoke" => smoke = true,
            "--machine-ready" | "--loaded" | "--reserve" | "--allow-memory-bake" | "--lit" | "--no-horizon-jobs" | "--only-steady" => tail.push(a.clone()),
            "--store" | "--global-res" | "--out" | "--upload" | "--prefill-levels" | "--gen-workers" | "--horizon-threads" | "--repeats" | "--gen-ahead" | "--gen-reserve" | "--gen-priority" | "--settle-ms" | "--share-bound" | "--steady-window-s" | "--altitudes-m" | "--places" | "--poses" | "--out-dir" | "--regions" | "--rivers" | "--channels" | "--views" | "--size" | "--seed" | "--look" | "--ground-pack" | "--repro" | "--replay-path" | "--gpu-every" => {
                let value = it.next().ok_or_else(|| format!("{a} needs a value"))?;
                tail.push(a.clone());
                tail.push(value.clone());
            }
            other => {
                return Err(format!(
                    "unknown perf stream option '{other}' (known: --regions FILE, --rivers, --channels, --views, --size, --seed, --look FILE (the ground-baseline and material-bench scenes; the look file's surface material switch measures REND-080 on against off), --store DIR, --allow-memory-bake, --global-res, --out, --upload per-slot|batched, --prefill-levels N, --lit (the lit path with the atmosphere and water, TEST-025), --gen-workers N, --gen-ahead N, --gen-reserve N, --gen-priority below-normal|normal, --settle-ms N (the refresh settle window of the edit-latency scene, default 25), --smoke, --machine-ready, the owner's override of a failed readiness gate)"
                ))
            }
        }
    }
    let mut v: Vec<String> = if smoke {
        ["run", "-q", "-p", "planet", "--", "test-render", "--perf-smoke", "--scene", &scene, "--adapter", "software"]
    } else {
        ["run", "--release", "-p", "planet", "--", "test-render", "--perf", "--scene", &scene, "--adapter", "hardware"]
    }
    .iter()
    .map(|s| s.to_string())
    .collect();
    v.extend(tail);
    Ok(v)
}

/// The `cargo` arguments of `perf preflight [--out DIR] [--smoke] [--machine-ready]` (TEST-040): the check before a perf window.
fn perf_preflight_args(args: &[String]) -> Result<Vec<String>, String> {
    let mut smoke = false;
    let mut tail: Vec<String> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--smoke" => smoke = true,
            "--machine-ready" => tail.push(a.clone()),
            "--out" => {
                let value = it.next().ok_or_else(|| format!("{a} needs a value"))?;
                tail.push(a.clone());
                tail.push(value.clone());
            }
            other => {
                return Err(format!(
                    "unknown perf preflight option '{other}' (known: --out DIR, --smoke, --machine-ready, the owner's override of a failed preflight)"
                ))
            }
        }
    }
    let mut v: Vec<String> = if smoke {
        ["run", "-q", "-p", "planet", "--", "test-render", "--perf-smoke", "--scene", "preflight", "--adapter", "software"]
    } else {
        ["run", "--release", "-p", "planet", "--", "test-render", "--perf", "--scene", "preflight", "--adapter", "hardware"]
    }
    .iter()
    .map(|s| s.to_string())
    .collect();
    v.extend(tail);
    Ok(v)
}

/// The `cargo` arguments of a `cache-compact` run: `planet generate --compact-cache <dir>` plus the definition and the cap.
fn cache_compact_args(args: &[String]) -> Result<Vec<String>, String> {
    let mut it = args.iter();
    let dir = it
        .next()
        .filter(|a| !a.starts_with("--"))
        .ok_or("usage: cargo xtask cache-compact <dir> [--world <file> | --seed N] [--cap-bytes N]")?;
    let mut v: Vec<String> =
        ["run", "-q", "--release", "-p", "planet", "--", "generate", "--compact-cache"].iter().map(|s| s.to_string()).collect();
    v.push(dir.clone());
    while let Some(a) = it.next() {
        match a.as_str() {
            "--world" | "--seed" | "--cap-bytes" => {
                let value = it.next().ok_or_else(|| format!("{a} needs a value"))?;
                v.push(a.clone());
                v.push(value.clone());
            }
            other => return Err(format!("unknown cache-compact option '{other}' (known: --world, --seed, --cap-bytes)")),
        }
    }
    Ok(v)
}

/// `cargo xtask cache-compact`: compact a tile store (STRM-013). The output is byte-deterministic; the report prints its hash.
pub fn cache_compact(root: &Path, args: &[String]) -> Res {
    let cargo_args = cache_compact_args(args)?;
    let refs: Vec<&str> = cargo_args.iter().map(String::as_str).collect();
    run(root, "cargo", &refs, &[])
}

/// Whether `perf stream ARGS` names every scene: `all`, or no scene at all.
fn stream_runs_all(args: &[String]) -> bool {
    args.first().is_none_or(|a| a.starts_with("--") || a == "all")
}

/// The arguments of the child that runs `scene` in a `perf stream all` session: the session's options passed through, with
/// `--out DIR` becoming `--out DIR/<scene>.json` so each scene keeps its own log and baseline in the directory (TEST-019).
fn perf_stream_child_args(scene: &str, rest: &[String]) -> Result<Vec<String>, String> {
    let mut a = vec![scene.to_string()];
    let mut it = rest.iter();
    // The lit variant keeps its own logs beside the debug path's: `<scene>-lit.json`.
    let suffix = if rest.iter().any(|x| x == "--lit") { "-lit" } else { "" };
    while let Some(x) = it.next() {
        if x == "--out" {
            let dir = it.next().ok_or("--out needs a value")?;
            a.push(x.clone());
            a.push(Path::new(dir).join(format!("{scene}{suffix}.json")).to_string_lossy().into_owned());
        } else {
            a.push(x.clone());
        }
    }
    perf_stream_args(&a)
}

/// The real [`ChildRunner`]: `cargo` with the child's arguments, stdout teed to the console and kept for the summary.
struct CargoChildren<'a> {
    root: &'a Path,
    /// Wait for the system CPU load to settle between children (the measured window, `perf m5`); otherwise keep the duty idle (ADR 0094).
    settle: bool,
    /// The wall time of the last child, for the duty idle before the next one.
    last_run_s: Option<f64>,
}

/// Wait until the system CPU load is below the readiness gate's limit (polling one gate window at a time, capped) and say so.
fn settle_cpu_after(scene: &str) {
    let mut read = || planet_perf::gate::query_cpu_load(planet_perf::gate::LOAD_WINDOW_S);
    let s = planet_perf::session::settle_cpu(&mut read, planet_perf::gate::MAX_CPU_LOAD_PCT, planet_perf::session::SETTLE_MAX_POLLS);
    eprintln!("{}", planet_perf::session::settle_line(scene, &s, planet_perf::gate::MAX_CPU_LOAD_PCT));
}

impl planet_perf::session::ChildRunner for CargoChildren<'_> {
    fn settle_after(&mut self, scene: &str) {
        if self.settle {
            settle_cpu_after(scene);
            return;
        }
        // Scene after scene without a cool start (ADR 0094, TEST-037): the duty idle keeps the machine from heating run after run.
        let idle = planet_perf::clock::duty_idle_s(self.last_run_s);
        if idle > 0.0 {
            eprintln!("duty idle {idle:.0} s after {scene} (ADR 0094)");
            std::thread::sleep(std::time::Duration::from_secs_f64(idle));
        }
    }

    fn run(&mut self, args: &[String]) -> Result<planet_perf::session::ChildResult, String> {
        use std::io::BufRead;
        eprintln!("$ cargo {}", args.join(" "));
        let started = std::time::Instant::now();
        let mut child = std::process::Command::new("cargo")
            .args(args)
            .current_dir(self.root)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start `cargo`: {e}"))?;
        let mut output = String::new();
        if let Some(stdout) = child.stdout.take() {
            for line in std::io::BufReader::new(stdout).lines().map_while(Result::ok) {
                println!("{line}");
                output.push_str(&line);
                output.push('\n');
            }
        }
        let status = child.wait().map_err(|e| format!("cannot wait for `cargo`: {e}"))?;
        self.last_run_s = Some(started.elapsed().as_secs_f64());
        Ok(planet_perf::session::ChildResult { code: status.code(), output })
    }
}

/// `perf stream all`: one child process per scene, in order, so each scene's RAM is its own peak working set and each starts cold.
/// The readiness gate (ADR 0020) runs in every child, before its measured case: each scene is gated on the machine as it is then.
/// A failing scene does not stop the others; the exit is non-zero if any failed.
fn perf_stream_all(root: &Path, rest: &[String], settle: bool) -> Res {
    // The streaming scenes judge BUDG-002 on the lit path (`--lit`): they draw the owner's pack.
    let rest = &judged_pack_args(rest, rest.iter().any(|a| a == "--lit"), || discover_ground_pack(root))?;
    let mut runner = CargoChildren { root, settle, last_run_s: None };
    let outcomes = planet_perf::session::run_scenes(&mut runner, &STREAM_SCENES, &|scene| perf_stream_child_args(scene, rest))?;
    let (text, ok) = planet_perf::session::summary(&outcomes);
    println!("{text}");
    if ok {
        Ok(())
    } else {
        Err(text.lines().last().unwrap_or("a scene failed").to_string())
    }
}

/// The perf scenes that judge REND-044 (the ground shading's share) by their timings: the cost, layer-1, baseline and bench scenes; and every scene on
/// the lit path (`--lit`, BUDG-002's frame). `lit` names the `perf lit` command.
fn judges_ground(rest: &[String], lit: bool) -> bool {
    lit || rest.first().is_some_and(|s| [COST_SCENE, LAYER1_SCENE, BASELINE_SCENE, BENCH_SCENE].contains(&s.as_str()))
        || rest.iter().any(|a| a == "--lit")
}

/// A perf run that judges REND-044 or BUDG-002 draws the owner's ground pack (REND-091; the lead, 2026-12-12): without `--ground-pack` it gets the
/// discovered one, passed explicitly and logged; with none found it is refused, naming the remedy. A smoke run, a run that names its pack and a run that
/// judges neither pass through unchanged.
fn judged_pack_args(
    rest: &[String],
    judged: bool,
    discover: impl FnOnce() -> Result<Option<PathBuf>, String>,
) -> Result<Vec<String>, String> {
    let mut out = rest.to_vec();
    if !judged || rest.iter().any(|a| a == "--smoke" || a == "--ground-pack") {
        return Ok(out);
    }
    match discover()? {
        Some(dir) => {
            println!("perf: --ground-pack {} (the largest ground-<N> under the data root's library/packs/; REND-091)", dir.display());
            out.push("--ground-pack".into());
            out.push(dir.to_string_lossy().into_owned());
            Ok(out)
        }
        None => Err(
            "perf: this run judges REND-044 or BUDG-002 and draws the owner's ground pack, but no `ground-<N>` folder was found under a `SeriousPlanetData/library/packs/` above the repository: pass --ground-pack DIR"
                .into(),
        ),
    }
}

/// The ground pack a perf run draws by the viewer's rule (REND-091): the folder `ground-<N>` of the largest `N` under the first
/// `SeriousPlanetData/library/packs/` above the repository (ADR 0121); none when there is no such folder.
fn discover_ground_pack(root: &Path) -> Result<Option<PathBuf>, String> {
    let Some(packs) = root.ancestors().map(|a| a.join("SeriousPlanetData").join("library").join("packs")).find(|p| p.is_dir()) else {
        return Ok(None);
    };
    let entries = std::fs::read_dir(&packs).map_err(|e| format!("perf: {}: {e}", packs.display()))?;
    Ok(entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .filter_map(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_prefix("ground-"))
                .and_then(|n| n.parse::<u64>().ok())
                .map(|n| (n, p))
        })
        .max()
        .map(|(_, p)| p))
}

/// The `#[ignore]` reason of a wall-clock check: a test that times real work, which tier A does not (BUILD-003; it flaked on shared runners).
pub const WALLCLOCK_IGNORE: &str = "wall clock: cargo xtask perf wallclock";

/// The wall-clock checks `cargo xtask perf wallclock` runs, in release, under the readiness gate (ADR 0020): the package, the cargo target
/// and the test's path in it. Each is an ignored test with [`WALLCLOCK_IGNORE`] (a tier-A test checks that every one exists).
pub const WALLCLOCK: [(&str, &str, &str); 4] = [
    ("planet-perf", "--lib", "reserve::tests::the_real_spin_takes_its_milliseconds_within_five_percent"),
    (
        "planet-world-def",
        "--test=cell_index",
        "the_margin_of_a_cell_on_a_face_edge_or_a_cube_corner_costs_a_small_multiple_of_one_inside_a_face",
    ),
    ("planet", "--lib", "stall::tests::a_lock_another_thread_holds_for_40_ms_is_recorded_with_a_wait_of_at_least_20_ms"),
    ("planet-frame", "--test=oracle_all", "oracle_draw_order::ordering_a_large_plan_costs_at_most_its_bound"),
];

/// The cargo arguments of one wall-clock check: only that test, the ignored one, in release.
fn wallclock_args(package: &str, target: &str, test: &str) -> Vec<String> {
    ["test", "-p", package, "--release", target, test, "--", "--ignored", "--exact", "--nocapture"].map(String::from).to_vec()
}

/// The readiness gate's refusals for the wall-clock checks: every condition of ADR 0020 except the reference adapter, which CPU-only checks
/// do not use (xtask has no GPU adapter to name). Empty means the machine is ready.
fn wallclock_refusals(facts: &planet_perf::gate::MachineFacts) -> Vec<String> {
    planet_perf::gate::readiness(facts).into_iter().filter(|f| f.condition != "reference adapter").map(|f| f.to_string()).collect()
}

/// `perf wallclock [--machine-ready]`: the checks of [`WALLCLOCK`] under the readiness gate. They are built first (a build beside the gate
/// is a busy machine), then the gate measures the machine; a refusal is no verdict (`INCOMPLETE:`, exit code 3), never a failure, unless
/// `--machine-ready` (the owner's override) runs them anyway. Each runs in its own `cargo test`; a failing one does not stop the others.
fn perf_wallclock(root: &Path, args: &[String]) -> Res {
    let machine_ready = match args {
        [] => false,
        [a] if a == "--machine-ready" => true,
        _ => {
            return Err(format!(
                "unknown perf wallclock option(s) {args:?} (known: --machine-ready, the owner's override of a failed gate)"
            ))
        }
    };
    println!("wallclock: {} checks, the ignored tests marked `{WALLCLOCK_IGNORE}`", WALLCLOCK.len());
    for (package, target, _) in WALLCLOCK {
        run(root, "cargo", &["test", "-p", package, "--release", target, "--no-run"], &[])?;
    }
    let adapter =
        planet_perf::AdapterFacts { name: "none (CPU checks)".into(), backend: "none".into(), kind: planet_perf::DeviceKind::Cpu };
    let refusals = wallclock_refusals(&planet_perf::gate::measure_machine(adapter));
    if !refusals.is_empty() {
        let text = format!("the readiness gate refused (ADR 0020): {}", refusals.join("; "));
        if !machine_ready {
            return Err(format!("{} perf wallclock NOT RUN: {text}", crate::util::INCOMPLETE));
        }
        println!("wallclock: --machine-ready, the owner's override: {text}");
    }
    let mut failed = Vec::new();
    for (package, target, test) in WALLCLOCK {
        let args = wallclock_args(package, target, test);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let ok = run(root, "cargo", &refs, &[]).is_ok();
        println!("wallclock: {} {package} {test}", if ok { "PASS" } else { "FAIL" });
        if !ok {
            failed.push(test);
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("{} of {} wall-clock checks failed: {}", failed.len(), WALLCLOCK.len(), failed.join(", ")))
    }
}

pub fn perf(root: &Path, args: &[String]) -> Res {
    if args.first().map(String::as_str) == Some("wallclock") {
        return perf_wallclock(root, &args[1..]);
    }
    if args.first().map(String::as_str) == Some("--ab") {
        return crate::perfab::run(root, args);
    }
    if args.first().map(String::as_str) == Some("window") {
        return crate::perfwindow::run(root, &args[1..]);
    }
    if args.first().map(String::as_str) == Some("reserve") {
        return crate::perfab::reserve(root, &args[1..]);
    }
    if args.first().map(String::as_str) == Some("stream") {
        if stream_runs_all(&args[1..]) {
            let rest = if args.get(1).is_some_and(|a| a == "all") { &args[2..] } else { &args[1..] };
            return perf_stream_all(root, rest, false);
        }
        let rest = judged_pack_args(&args[1..], judges_ground(&args[1..], false), || discover_ground_pack(root))?;
        let cargo_args = perf_stream_args(&rest)?;
        let refs: Vec<&str> = cargo_args.iter().map(String::as_str).collect();
        return run(root, "cargo", &refs, &[]);
    }
    if let Some(scene) = args.first().filter(|a| LIT_SCENES.contains(&a.as_str())) {
        let rest = judged_pack_args(&args[1..], true, || discover_ground_pack(root))?;
        let cargo_args = perf_lit_args(scene, &rest)?;
        let refs: Vec<&str> = cargo_args.iter().map(String::as_str).collect();
        return run(root, "cargo", &refs, &[]);
    }
    if args.first().map(String::as_str) == Some("m5") {
        return perf_m5(root, &args[1..]);
    }
    if args.first().map(String::as_str) == Some("preflight") {
        let cargo_args = perf_preflight_args(&args[1..])?;
        let refs: Vec<&str> = cargo_args.iter().map(String::as_str).collect();
        return run(root, "cargo", &refs, &[]);
    }
    if args.first().map(String::as_str) == Some("preview") {
        let cargo_args = perf_preview_args(&args[1..]);
        let refs: Vec<&str> = cargo_args.iter().map(String::as_str).collect();
        return run(root, "cargo", &refs, &[]);
    }
    if args.first().map(String::as_str) == Some("global-bake") {
        let cargo_args = perf_global_bake_args(&args[1..])?;
        let refs: Vec<&str> = cargo_args.iter().map(String::as_str).collect();
        return run(root, "cargo", &refs, &[]);
    }
    if args.first().map(String::as_str) == Some(ENVELOPE_SCENE) {
        let cargo_args = perf_stream_args(args)?;
        let refs: Vec<&str> = cargo_args.iter().map(String::as_str).collect();
        return run(root, "cargo", &refs, &[]);
    }
    if args.first().map(String::as_str) == Some("coupled") {
        let cargo_args = perf_coupled_args(&args[1..])?;
        let refs: Vec<&str> = cargo_args.iter().map(String::as_str).collect();
        return run(root, "cargo", &refs, &[]);
    }
    let cargo_args = perf_cargo_args(args)?;
    run(root, "cargo", &cargo_args, &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    // spec: BUILD-014
    #[test]
    fn the_edit_to_first_test_time_is_reported_and_flagged_over_30_s_build_plus_tests() {
        let (line, over) = edit_to_first_test_line(12.0, 9.5);
        assert!(!over && line == "edit-to-first-test 21.5 s (build 12.0 s + tests 9.5 s; budget 30 s)", "{line}");
        let (_, at) = edit_to_first_test_line(20.0, 10.0);
        assert!(!at, "exactly 30 s is within the budget");
        let (line, over) = edit_to_first_test_line(49.0, 13.2);
        assert!(over && line.starts_with("BUDGET EXCEEDED: edit-to-first-test 62 s > 30 s (build 49.0 s + tests 13.2 s)"), "{line}");
        assert!(line.contains("Tracked item in docs/status.md"), "{line}");
    }

    // spec: REND-091, REND-044, BUDG-002
    #[test]
    fn a_perf_run_that_judges_the_ground_share_or_the_frame_draws_the_owners_pack_explicitly() {
        let found = || Ok(Some(PathBuf::from("D:/data/library/packs/ground-1024")));
        let pack = |v: &[String]| v.windows(2).find(|w| w[0] == "--ground-pack").map(|w| w[1].clone());
        // The judging scenes and the lit path get the discovered pack, passed explicitly.
        for (rest, lit) in
            [(&["ground-baseline"][..], false), (&["shadow-cost"][..], false), (&["dive", "--lit"][..], false), (&[][..], true)]
        {
            let r = s(rest);
            assert!(judges_ground(&r, lit), "{rest:?}");
            assert_eq!(pack(&judged_pack_args(&r, true, found).unwrap()).as_deref(), Some("D:/data/library/packs/ground-1024"), "{rest:?}");
        }
        // A run that names its pack, a smoke run and a scene that judges neither pass through unchanged (no discovery).
        let never = || -> Result<Option<PathBuf>, String> { panic!("no discovery") };
        let named = s(&["ground-baseline", "--ground-pack", "my/pack"]);
        assert_eq!(judged_pack_args(&named, true, never).unwrap(), named);
        let smoke = s(&["shadow-cost", "--smoke"]);
        assert_eq!(judged_pack_args(&smoke, true, never).unwrap(), smoke);
        assert!(!judges_ground(&s(&["dive"]), false) && !judges_ground(&s(&["edit-latency"]), false));
        // No pack found: refused, naming the remedy.
        let e = judged_pack_args(&s(&["ground-baseline"]), true, || Ok(None)).unwrap_err();
        assert!(e.contains("--ground-pack") && e.contains("REND-044"), "{e}");
    }

    // spec: REND-091
    #[test]
    fn perf_discovers_the_largest_ground_pack_above_the_repository_by_the_viewers_rule() {
        let base = std::env::temp_dir().join(format!("xtask-pack-discovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("repo").join(".claude").join("worktrees").join("w");
        std::fs::create_dir_all(&root).unwrap();
        // The nearest data root's packs folder, empty: none (a data root further up does not count).
        let packs = base.join("SeriousPlanetData").join("library").join("packs");
        std::fs::create_dir_all(&packs).unwrap();
        assert_eq!(discover_ground_pack(&root).unwrap(), None);
        // The largest ground-<N> numerically; another folder and a file named like a pack are no pack.
        for d in ["ground-512", "ground-2048", "ground-1024", "experiments"] {
            std::fs::create_dir_all(packs.join(d)).unwrap();
        }
        std::fs::write(packs.join("ground-4096"), "a file").unwrap();
        assert_eq!(discover_ground_pack(&root).unwrap(), Some(packs.join("ground-2048")));
        let _ = std::fs::remove_dir_all(&base);
    }

    // spec: BUILD-094
    #[test]
    fn the_flight_replay_runs_by_name_with_its_bundle_path_and_period_and_is_not_part_of_all() {
        let a = perf_stream_args(&s(&[
            "flight-replay",
            "--repro",
            "f.bundle",
            "--replay-path",
            "f-path.txt",
            "--out-dir",
            "target/fr",
            "--gpu-every",
            "10",
        ]))
        .unwrap();
        let at = a.iter().position(|x| x == "--scene").unwrap();
        assert_eq!(a[at + 1], "flight-replay");
        assert!(a.contains(&"--perf".to_string()) && a.contains(&"hardware".to_string()));
        for (k, v) in [("--repro", "f.bundle"), ("--replay-path", "f-path.txt"), ("--out-dir", "target/fr"), ("--gpu-every", "10")] {
            assert!(a.windows(2).any(|w| w[0] == k && w[1] == v), "{k} {v}: {a:?}");
        }
        assert!(!STREAM_SCENES.contains(&REPLAY_SCENE), "`perf stream all` does not run it");
    }

    // spec: REND-044
    #[test]
    fn the_shadow_cost_scene_runs_by_name_with_the_poses_and_the_stream_options_and_is_not_part_of_all() {
        let a = perf_stream_args(&s(&[
            "shadow-cost",
            "--store",
            "D:/bake",
            "--global-res",
            "16384",
            "--poses",
            "p.toml",
            "--out-dir",
            "target/sc",
        ]))
        .unwrap();
        let at = a.iter().position(|x| x == "--scene").unwrap();
        assert_eq!(a[at + 1], "shadow-cost");
        assert!(a.contains(&"--perf".to_string()) && a.contains(&"hardware".to_string()));
        assert!(
            a.windows(2).any(|w| w[0] == "--poses" && w[1] == "p.toml") && a.windows(2).any(|w| w[0] == "--out-dir" && w[1] == "target/sc")
        );
        assert!(!STREAM_SCENES.contains(&COST_SCENE), "`perf stream all` does not run it");
    }

    // spec: REND-077, TEST-218, REND-080, REND-091, REND-095, TEST-253
    #[test]
    fn the_ground_baseline_scene_runs_by_name_with_the_regions_and_the_poses_and_is_not_part_of_all() {
        let a = perf_stream_args(&s(&[
            "ground-baseline",
            "--regions",
            "w/regions.toml",
            "--poses",
            "p.toml",
            "--out-dir",
            "target/gb",
            "--rivers",
            "off",
            "--channels",
            "on",
            "--look",
            "target/on.look.toml",
            "--ground-pack",
            "packs/ground-1024",
        ]))
        .unwrap();
        let at = a.iter().position(|x| x == "--scene").unwrap();
        assert_eq!(a[at + 1], "ground-baseline");
        assert!(a.contains(&"--perf".to_string()) && a.contains(&"hardware".to_string()));
        for (k, v) in [
            ("--regions", "w/regions.toml"),
            ("--poses", "p.toml"),
            ("--out-dir", "target/gb"),
            ("--rivers", "off"),
            ("--channels", "on"),
            ("--look", "target/on.look.toml"),
            // REND-091: the ground pack reaches the scene (ground-pack-source)
            ("--ground-pack", "packs/ground-1024"),
        ] {
            assert!(a.windows(2).any(|w| w[0] == k && w[1] == v), "{k} {v} reaches the scene: {a:?}");
        }
        assert!(!STREAM_SCENES.contains(&BASELINE_SCENE), "`perf stream all` does not run it");
        // The store-free second run: the material bench as a baseline, by name.
        let b =
            perf_stream_args(&s(&["material-bench", "--poses", "docs/tools/poses/material-bench.toml", "--size", "2560x1440"])).unwrap();
        let at = b.iter().position(|x| x == "--scene").unwrap();
        assert_eq!(b[at + 1], "material-bench");
        assert!(b.windows(2).any(|w| w[0] == "--size" && w[1] == "2560x1440") && b.contains(&"--perf".to_string()), "{b:?}");
        assert!(!STREAM_SCENES.contains(&BENCH_SCENE));
        // REND-095 / TEST-253: instancing-bench runs by name and is not part of `all`.
        let inst = perf_stream_args(&s(&["instancing-bench", "--size", "2560x1440", "--out", "target/inst.txt"])).unwrap();
        let iat = inst.iter().position(|x| x == "--scene").unwrap();
        assert_eq!(inst[iat + 1], "instancing-bench");
        assert!(inst.contains(&"--perf".to_string()) && inst.windows(2).any(|w| w[0] == "--size" && w[1] == "2560x1440"));
        let inst_smoke = perf_stream_args(&s(&["instancing-bench", "--smoke"])).unwrap();
        assert!(inst_smoke.contains(&"--perf-smoke".to_string()) && inst_smoke.contains(&"software".to_string()));
        assert!(!STREAM_SCENES.contains(&INSTANCING_BENCH_SCENE));
        assert!(!judges_ground(&s(&["instancing-bench"]), false));
    }

    // spec: REND-052
    #[test]
    fn the_layer1_scene_runs_by_name_with_the_poses_file_and_is_not_part_of_all() {
        let a = perf_stream_args(&s(&["shadow-layer1", "--poses", "p.toml", "--out-dir", "target/l1"])).unwrap();
        let at = a.iter().position(|x| x == "--scene").unwrap();
        assert_eq!(a[at + 1], "shadow-layer1");
        assert!(a.windows(2).any(|w| w[0] == "--poses" && w[1] == "p.toml"));
        assert!(!STREAM_SCENES.contains(&LAYER1_SCENE));
    }

    // spec: TEST-019
    #[test]
    fn the_edit_latency_scene_runs_by_name_with_the_stream_options_and_is_not_part_of_all() {
        let a = perf_stream_args(&s(&["edit-latency", "--store", "D:/bake", "--out", "target/perf-w13"])).unwrap();
        let at = a.iter().position(|x| x == "--scene").unwrap();
        assert_eq!(a[at + 1], "edit-latency");
        assert!(a.contains(&"--perf".to_string()) && a.contains(&"hardware".to_string()) && a.contains(&"D:/bake".to_string()));
        let settled = perf_stream_args(&s(&["edit-latency", "--store", "D:/bake", "--settle-ms", "0"])).unwrap();
        let at = settled.iter().position(|x| x == "--settle-ms").unwrap();
        assert_eq!(settled[at + 1], "0", "the settle window of the edit-latency scene is passed on (ADR 0072)");
        let smoke = perf_stream_args(&s(&["edit-latency", "--smoke"])).unwrap();
        assert!(smoke.contains(&"--perf-smoke".to_string()) && smoke.contains(&"software".to_string()));
        assert!(!STREAM_SCENES.contains(&EDIT_SCENE), "`perf stream all` does not run it");
    }

    // spec: TEST-047
    #[test]
    fn the_envelope_scene_runs_by_name_with_the_stream_options_and_its_bound_and_is_not_part_of_all() {
        let a =
            perf_stream_args(&s(&["envelope", "--store", "D:/bake", "--share-bound", "0.02", "--out", "perf/logs/envelope.json"])).unwrap();
        let at = a.iter().position(|x| x == "--scene").unwrap();
        assert_eq!(a[at + 1], "envelope");
        let at = a.iter().position(|x| x == "--share-bound").unwrap();
        assert_eq!(a[at + 1], "0.02");
        assert!(a.contains(&"--perf".to_string()) && a.contains(&"hardware".to_string()) && a.contains(&"D:/bake".to_string()));
        let smoke = perf_stream_args(&s(&["envelope", "--smoke"])).unwrap();
        assert!(smoke.contains(&"--perf-smoke".to_string()) && smoke.contains(&"software".to_string()));
        assert!(!STREAM_SCENES.contains(&ENVELOPE_SCENE), "`perf stream all` does not run it");
        assert!(perf_stream_args(&s(&["envelope", "--share-bound"])).unwrap_err().contains("needs a value"));
        // The steady curve alone, over chosen altitudes and window (TEST-057).
        let b = perf_stream_args(&s(&["envelope", "--only-steady", "--altitudes-m", "300", "--steady-window-s", "60"])).unwrap();
        let at = b.iter().position(|x| x == "--altitudes-m").unwrap();
        assert_eq!(b[at + 1], "300");
        assert!(b.contains(&"--only-steady".to_string()) && b.contains(&"--steady-window-s".to_string()));
    }

    // spec: TEST-040
    #[test]
    fn the_preflight_runs_on_the_hardware_adapter_or_as_a_smoke_on_the_software_one_and_passes_its_options() {
        let a = perf_preflight_args(&s(&["--out", "target/perf-w13", "--machine-ready"])).unwrap();
        assert!(a.contains(&"--perf".to_string()) && a.contains(&"hardware".to_string()) && a.contains(&"preflight".to_string()));
        assert!(a.contains(&"--out".to_string()) && a.contains(&"--machine-ready".to_string()));
        let smoke = perf_preflight_args(&s(&["--smoke"])).unwrap();
        assert!(smoke.contains(&"--perf-smoke".to_string()) && smoke.contains(&"software".to_string()));
        assert!(perf_preflight_args(&s(&["--store", "D"])).is_err(), "no stream options");
    }

    // spec: TEST-019
    #[test]
    fn perf_stream_all_runs_a_child_per_scene_with_the_options_passed_through_and_a_log_per_scene() {
        assert!(stream_runs_all(&s(&[])) && stream_runs_all(&s(&["all"])) && stream_runs_all(&s(&["--store", "D"])));
        assert!(!stream_runs_all(&s(&["dive"])));
        for name in STREAM_SCENES {
            let rest = s(&[
                "--store",
                "D:/bake",
                "--global-res",
                "256",
                "--out",
                "target/perf",
                "--machine-ready",
                "--allow-memory-bake",
                "--gen-workers",
                "12",
                "--gen-ahead",
                "0",
                "--gen-reserve",
                "3",
                "--gen-priority",
                "normal",
            ]);
            let a = perf_stream_child_args(name, &rest).unwrap();
            let at = a.iter().position(|x| x == "--scene").unwrap();
            assert_eq!(a[at + 1], name, "one named scene, never `streaming`");
            assert!(!a.contains(&"streaming".to_string()));
            let out = a.iter().position(|x| x == "--out").unwrap();
            assert!(a[out + 1].ends_with(&format!("{name}.json")) && a[out + 1].starts_with("target/perf"), "{a:?}");
            for keep in [
                "--store",
                "D:/bake",
                "--global-res",
                "256",
                "--machine-ready",
                "--allow-memory-bake",
                "--gen-workers",
                "12",
                "--gen-ahead",
                "0",
                "--gen-reserve",
                "3",
                "--gen-priority",
                "normal",
            ] {
                assert!(a.contains(&keep.to_string()), "{keep} in {a:?}");
            }
        }
        let smoke = perf_stream_child_args("dive", &s(&["--smoke", "--allow-memory-bake"])).unwrap();
        assert!(smoke.contains(&"--perf-smoke".to_string()) && !smoke.contains(&"--out".to_string()));
        assert!(perf_stream_child_args("dive", &s(&["--out"])).unwrap_err().contains("needs a value"));
    }

    // spec: BUILD-003
    #[test]
    fn an_access_violation_abort_in_a_nextest_log_is_named_once_and_other_failures_are_not() {
        let log = "        PASS [   1.0s] ( 1/3) planet::gpu_all a::ok\n\
                   \x20      ABORT [  99.507s] ( 26/176) planet::gpu_all gpu_skeleton::the_draw_flag\n\
                   \x20          - with code 0xc0000005: Unzulaessiger Zugriff (os error 998)\n\
                   \x20       FAIL [   2.0s] ( 27/176) planet::gpu_all b::fails\n\
                   \x20      ABORT [  50.0s] ( 28/176) planet::gpu_all c::other_abort\n\
                   \x20          - with code 1: something else\n\
                   ------------\n\
                   \x20      ABORT [  99.507s] ( 26/176) planet::gpu_all gpu_skeleton::the_draw_flag\n\
                   \x20          - with code 0xc0000005: Unzulaessiger Zugriff (os error 998)\n";
        assert_eq!(access_violation_aborts(log), ["planet::gpu_all gpu_skeleton::the_draw_flag".to_string()]);
        assert!(access_violation_aborts("all passed").is_empty());
    }

    // spec: BUILD-003
    #[test]
    fn the_slowest_tests_of_a_junit_report_are_named_slowest_first() {
        let xml = r#"<testsuites name="nextest-run" tests="3" time="9.5">
    <testsuite name="planet-frame" tests="3">
        <testcase name="a::quick" classname="planet-frame" timestamp="t" time="0.010"/>
        <testcase name="b::slow" classname="planet-frame::frustum_cut" timestamp="t" time="4.250"/>
        <testcase name="c::slower &amp; odd" classname="planet" timestamp="t" time="7.125"/>
    </testsuite>
</testsuites>"#;
        let top = slowest_tests(xml, 2);
        assert_eq!(top, [(7.125, "planet c::slower & odd".to_string()), (4.25, "planet-frame::frustum_cut b::slow".to_string())]);
        assert!(slowest_tests("not a report", 5).is_empty());
    }

    // spec: BUILD-003
    #[test]
    fn fast_runs_changed_crates_and_everything_above() {
        let p = packages_for_changes(&s(&["crates/streaming/src/lib.rs"]));
        assert_eq!(p, ["planet-streaming", "planet-frame", "planet-render", "planet-editor", "planet"]);
        let p = packages_for_changes(&s(&["crates/frame/src/a.rs", "crates/cache/src/b.rs"]));
        assert_eq!(p[0], "planet-cache");
        assert_eq!(p.len(), 6);
    }

    // spec: BUILD-003
    #[test]
    fn fast_runs_everything_for_shared_changes_or_when_nothing_changed() {
        for paths in [
            &["crates/testkit/src/lib.rs"][..],
            &["crates/perf/src/load.rs"],
            &["Cargo.toml"],
            &["Cargo.lock"],
            &[".cargo/config.toml"],
            &[".config/nextest.toml"],
            &["docs/status.md", "Cargo.lock"],
            &[],
        ] {
            assert!(packages_for_changes(&s(paths)).len() >= 12, "{paths:?}");
        }
        assert_eq!(packages_for_changes(&s(&["xtask/src/main.rs"])), ["xtask"]);
    }

    // spec: BUILD-021
    #[test]
    fn an_unknown_crate_directory_and_an_upper_case_script_run_what_they_may_affect_and_fast_has_nothing_to_run_for_docs() {
        // A crate nobody put in the chain has no known crate above it: everything runs.
        assert_eq!(packages_for_changes(&s(&["crates/newcrate/src/lib.rs"])), all_packages());
        assert_eq!(packages_for_changes(&s(&["docs/a.md", "crates/newcrate/Cargo.toml"])), all_packages());
        assert_eq!(packages_for_changes(&s(&["tools/Build.PS1"])), ["xtask"], "script extensions match in any case");
        // `test fast` on a docs change selects nothing (it then says so and succeeds without building); `--all` is every crate.
        assert!(fast_packages(false, &s(&["docs/status.md"])).is_empty());
        assert_eq!(fast_packages(true, &s(&["docs/status.md"])), all_packages());
        assert_eq!(fast_packages(false, &[]), all_packages(), "nothing changed is the whole workspace");
    }

    // spec: BUILD-021
    #[test]
    fn a_change_with_no_crate_path_selects_no_crate_and_a_crate_path_selects_that_crate() {
        for paths in [
            &["docs/status.md"][..],
            &["openspec/specs/viewer/spec.md", "docs/log.d/2026-10-19-x.md"],
            &["spikes/spike-15/results/summary.md"],
            &[".claude/skills/golden-review/SKILL.md", ".agents/hooks.json", "CLAUDE.md", "GEMINI.md", "README.md"],
            &["rustfmt.toml", ".gitignore", "openspec/specs/viewer/spec.md"],
        ] {
            assert!(packages_for_changes(&s(paths)).is_empty(), "{paths:?}");
        }
        assert_eq!(
            packages_for_changes(&s(&["docs/status.md", "crates/streaming/src/lib.rs"]))[0],
            "planet-streaming",
            "docs beside a crate path"
        );
        assert_eq!(
            packages_for_changes(&s(&[".github/workflows/ci.yml", "docs/a.md"])),
            ["xtask"],
            "the workflow is read by the repository check test"
        );
        assert_eq!(packages_for_changes(&s(&[r"crates\frame\src\a.rs"]))[0], "planet-frame", "backslashes");
        // The files a tier-A test reads select that test's crate, so a change to them is not skipped.
        for (path, first) in [
            ("deny.toml", "xtask"),
            ("openspec/changes/x/tasks.md", "xtask"),
            ("tests/goldens/software/lit_orbit.png", "xtask"),
            ("tests/goldens/pending.txt", "xtask"),
            ("spikes/foo/run.ps1", "xtask"),
            ("docs/tools/make.sh", "xtask"),
            ("clippy.toml", "planet-core"),
            ("spikes/mouse-look/results/traces/a.txt", "planet-frame"),
        ] {
            assert_eq!(packages_for_changes(&s(&[path]))[0], first, "{path}");
        }
    }

    // spec: BUILD-003
    #[test]
    fn changed_files_are_found_against_the_remote_main_when_there_is_one() {
        assert_eq!(diff_base(&|r| r == "origin/main" || r == "main"), "origin/main");
        assert_eq!(diff_base(&|r| r == "main"), "main");
        assert_eq!(diff_base(&|_| false), "main");
    }

    // spec: BUILD-003
    #[test]
    fn the_budget_gates_a_selection_of_changed_crates_and_only_reports_the_whole_workspace() {
        assert_eq!(budget_verdict(19.9, false), Budget::Within);
        assert_eq!(budget_verdict(25.0, false), Budget::Over);
        assert_eq!(budget_verdict(25.0, true), Budget::Note);
        assert_eq!(budget_verdict(5.0, true), Budget::Within);
        assert_eq!(packages_for_changes(&[]), all_packages());
        assert_ne!(packages_for_changes(&s(&["crates/app/src/lib.rs"])), all_packages());
        assert!(packages_for_changes(&s(&["docs/status.md"])).is_empty(), "a docs-only change is not a whole-workspace run (BUILD-021)");
    }

    // spec: BUILD-003
    #[test]
    fn acceptance_judges_a_selection_by_test_time_and_only_reports_a_whole_workspace_run() {
        let t = |test_secs: f64, whole: bool| judge_fast_timing(TestTiming { test_secs, whole });
        // A selection of changed crates: within the budget passes with its number, over it fails naming the test time.
        assert!(t(19.9, false).unwrap().contains("19.9 s of tests"));
        let e = t(32.3, false).unwrap_err();
        assert!(e.contains("32.3s of tests") && e.contains("BUILD-003"), "{e}");
        // A run of every crate is reported with its number and never fails the step (32.3 s was the first M5 acceptance).
        let note = t(32.3, true).unwrap();
        assert!(note.contains("whole workspace: reported (BUILD-003)") && note.contains("32.3 s of tests"), "{note}");
        assert!(t(5.0, true).unwrap().contains("5.0 s of tests"));
    }

    // spec: BUILD-003
    #[test]
    fn the_gpu_binaries_terminate_after_300_s_and_every_other_test_after_180_s() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let toml = std::fs::read_to_string(root.join(".config/nextest.toml")).unwrap();
        assert!(toml.contains(r#"slow-timeout = { period = "60s", terminate-after = 3 }"#), "the default limit is 180 s");
        let (_, gpu) = toml.split_once("filter = 'binary(/^gpu_/)'").expect("an override for the gpu_ binaries");
        assert!(gpu.trim_start().starts_with(r#"slow-timeout = { period = "60s", terminate-after = 5 }"#), "300 s for them");
    }

    // spec: BUILD-003
    #[test]
    fn the_gpu_tier_runs_every_test_so_that_every_candidate_golden_is_written() {
        assert_eq!(fail_fast_args(Some("gpu"), &[]), ["--no-fail-fast"]);
        assert!(fail_fast_args(Some("gpu"), &["--fail-fast"]).is_empty() && fail_fast_args(Some("gpu"), &["--no-fail-fast"]).is_empty());
        assert!(fail_fast_args(Some("fast"), &[]).is_empty() && fail_fast_args(None, &[]).is_empty());
    }

    // spec: BUILD-003
    #[test]
    fn each_subcommand_selects_its_tiers_and_the_real_gpu_adds_the_oracles() {
        assert_eq!(tier_filter(Some("fast"), false), TIER_A);
        assert_eq!(tier_filter(None, false), TIER_AB);
        assert_eq!(tier_filter(Some("gpu"), false), TIER_C);
        assert_eq!(tier_filter(Some("gpu"), true), "binary(/^gpu_/) or binary(/^oracle_/)");
    }

    // spec: BUILD-018, BUILD-036
    #[test]
    fn the_ci_archive_holds_the_requested_binaries_and_a_run_from_it_builds_nothing() {
        assert_eq!(
            workspace_archive_args("target/ci.tar.zst"),
            ["nextest", "archive", "--workspace", "--archive-file", "target/ci.tar.zst"]
        );
        assert_eq!(
            gpu_archive_args("target/gpu.tar.zst"),
            ["nextest", "archive", "-p", "planet", "-p", "planet-render", "--test", "gpu_all", "--archive-file", "target/gpu.tar.zst"]
        );
        // Archive flags belong to `test` and `test gpu`, never `test fast`, and never both directions at once.
        let root = std::path::Path::new(".");
        let e = test_timed(root, &["fast".into(), "--archive-file".into(), "x".into()]).unwrap_err();
        assert!(e.contains("belong to `test` or `test gpu`"), "{e}");
        let e = test_timed(root, &["gpu".into(), "--archive-out".into(), "a".into(), "--archive-file".into(), "b".into()]).unwrap_err();
        assert!(e.contains("give one of them"), "{e}");
        let e = test_timed(root, &["--archive-out".into(), "a".into(), "--archive-file".into(), "b".into()]).unwrap_err();
        assert!(e.contains("give one of them"), "{e}");
        assert!(test_timed(root, &["gpu".into(), "--archive-out".into()]).unwrap_err().contains("needs a file"));
        assert!(test_timed(root, &["--archive-out".into()]).unwrap_err().contains("needs a file"));
        assert!(test_timed(root, &["--warp-shard".into(), "1/4".into()]).unwrap_err().contains("belong"));
        assert!(test_timed(root, &["gpu".into(), "--real".into(), "--warp-shard".into(), "1/4".into()]).unwrap_err().contains("belong"));
        assert!(parse_warp_shard("0/4").is_err() && parse_warp_shard("5/4").is_err() && parse_warp_shard("1/3").is_err());
        assert_eq!(parse_warp_shard("2/4").unwrap(), (2, 4));
    }

    // spec: BUILD-018, BUILD-036
    #[test]
    fn non_archive_builds_compile_only_their_tiers_targets_and_warp_shards_are_disjoint_and_real() {
        let root = crate::util::repo_root();
        let all = all_packages();
        let ab = tier_target_args(&root, None, false, &all);
        assert!(ab.contains(&"--lib".to_string()) && ab.contains(&"--bins".to_string()));
        assert!(ab.contains(&"it".to_string()) && ab.contains(&"oracle_all".to_string()));
        assert!(!ab.contains(&"gpu_all".to_string()), "A+B build must not compile gpu_all: {ab:?}");

        let fast = tier_target_args(&root, Some("fast"), false, &["planet-editor".into(), "planet".into()]);
        assert!(fast.contains(&"--lib".to_string()) && fast.contains(&"--bins".to_string()));
        assert!(fast.contains(&"it".to_string()) && fast.contains(&"model".to_string()));
        assert!(
            !fast.contains(&"gpu_all".to_string()) && !fast.contains(&"oracle_all".to_string()),
            "test fast compiles neither: {fast:?}"
        );

        let xtask_only = tier_target_args(&root, Some("fast"), false, &["xtask".into()]);
        assert!(!xtask_only.contains(&"--lib".to_string()) && xtask_only.contains(&"--bins".to_string()), "{xtask_only:?}");

        // Every WARP shard test is unique across all 4 shards and resolves to a real `fn <name>` in its module file.
        let mut seen = BTreeSet::new();
        for (idx, shard) in WARP_SHARDS.iter().enumerate() {
            assert!(!shard.is_empty(), "shard {} is empty", idx + 1);
            for &entry in *shard {
                assert!(seen.insert(entry), "duplicate test `{entry}` in WARP_SHARDS");
                let (module, func) = entry.split_once("::").expect("module::fn");
                let app_path = root.join("crates/app/tests").join(format!("{module}.rs"));
                let render_path = root.join("crates/render/tests").join(format!("{module}.rs"));
                let text = std::fs::read_to_string(&app_path)
                    .or_else(|_| std::fs::read_to_string(&render_path))
                    .unwrap_or_else(|_| panic!("WARP_SHARDS entry `{entry}` has no module file"));
                assert!(
                    text.contains(&format!("fn {func}(")) || text.contains(&format!("fn {func} (")),
                    "WARP_SHARDS entry `{entry}` has no `fn {func}` in {module}.rs"
                );
            }
            let (heavy, rest) = shard_filters(ShardKind::Warp, idx + 1);
            assert!(heavy.starts_with("binary(/^gpu_/) and (") && rest.starts_with("binary(/^gpu_/) and not ("));
        }
    }

    /// Every `fn <name>(` of the workspace's Rust sources outside `target/`.
    fn all_fn_names(root: &Path) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut stack = vec![root.join("crates"), root.join("xtask")];
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if p.file_name().is_some_and(|n| n != "target") {
                        stack.push(p);
                    }
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let text = std::fs::read_to_string(&p).unwrap_or_default();
                    for line in text.lines() {
                        let l = line.trim_start();
                        if let Some(rest) = l.strip_prefix("fn ").or_else(|| l.strip_prefix("async fn ")) {
                            if let Some(name) = rest.split(['(', '<', ' ']).next() {
                                out.insert(name.to_string());
                            }
                        }
                    }
                }
            }
        }
        out
    }

    // spec: BUILD-098
    #[test]
    fn ab_shards_are_disjoint_nonempty_real_and_every_part_has_its_complement() {
        let root = crate::util::repo_root();
        let fns = all_fn_names(&root);
        let mut seen = BTreeSet::new();
        for (idx, bucket) in AB_SHARDS.iter().enumerate() {
            assert!(!bucket.is_empty(), "A+B bucket {} is empty", idx + 1);
            for &entry in *bucket {
                assert!(seen.insert(entry), "duplicate test `{entry}` in AB_SHARDS");
                let func = entry.rsplit("::").next().unwrap();
                assert!(fns.contains(func), "AB_SHARDS entry `{entry}` names no `fn {func}` in the workspace");
            }
            let (heavy, rest) = shard_filters(ShardKind::Ab, idx + 1);
            assert!(
                heavy.starts_with("not binary(/^gpu_/) and (") && rest.starts_with("not binary(/^gpu_/) and not ("),
                "{heavy} | {rest}"
            );
        }
        // The A+B buckets and the WARP buckets name different tests (one is tier A+B, the other tier C).
        for e in WARP_SHARDS.iter().flat_map(|s| s.iter()) {
            assert!(!seen.contains(e), "`{e}` is in both AB_SHARDS and WARP_SHARDS");
        }
        assert_eq!(parse_ab_shard("2/4").unwrap(), (2, 4));
        assert!(parse_ab_shard("0/4").is_err() && parse_ab_shard("5/4").is_err() && parse_ab_shard("1/3").is_err());
        assert!(test_timed(&root, &["gpu".into(), "--ab-shard".into(), "1/4".into()]).unwrap_err().contains("belongs to `test`"));
        assert!(test_timed(&root, &["--ab-shard".into(), "1/4".into(), "--archive-out".into(), "x".into()])
            .unwrap_err()
            .contains("belongs to `test`"));
    }

    // spec: BUILD-098
    #[test]
    fn a_shard_difference_names_every_test_missing_twice_or_unknown() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let whole = t(&["a", "b", "c"]);
        assert!(shard_difference("x", &whole, &[t(&["a", "b"]), t(&["c"])]).is_empty());
        let missing = shard_difference("x", &whole, &[t(&["a"]), t(&["c"])]);
        assert_eq!(missing, ["x: `b` runs in no part"]);
        let twice = shard_difference("x", &whole, &[t(&["a", "b"]), t(&["b", "c"])]);
        assert_eq!(twice, ["x: `b` runs in part 1 and part 2"]);
        let unknown = shard_difference("x", &whole, &[t(&["a", "b", "c", "d"])]);
        assert_eq!(unknown, ["x: `d` runs in a part but is not in the unsharded list"]);
    }

    // spec: BUILD-003
    #[test]
    fn a_real_gpu_run_uses_the_capped_profile_and_a_software_run_is_untouched() {
        assert!(real_gpu_args(false, &[]).is_empty() && real_gpu_args(false, &["-j", "2"]).is_empty());
        assert_eq!(real_gpu_args(true, &[]), ["--profile", "real-gpu", "--test-threads", "4"]);
        // The caller's own thread count wins, in every spelling nextest takes; the profile stays.
        for own in [vec!["-j", "2"], vec!["-j2"], vec!["--test-threads", "1"], vec!["--test-threads=3"]] {
            assert_eq!(real_gpu_args(true, &own), ["--profile", "real-gpu"], "{own:?}");
        }
        assert_eq!(JUNIT_REAL, "target/nextest/real-gpu/junit.xml");
    }

    /// The files an aggregator declares: each `#[path = "<file>.rs"]` line must be followed by `mod <file>;`; anything else that is
    /// code (a comment line is not) is an error, so a commented-out or renamed module cannot pass for a declared one.
    fn aggregator_modules(text: &str) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//"));
        while let Some(line) = lines.next() {
            let file =
                line.strip_prefix("#[path = \"").and_then(|r| r.strip_suffix(".rs\"]")).ok_or(format!("unexpected line `{line}`"))?;
            let next = lines.next().unwrap_or_default();
            if next != format!("mod {file};") {
                return Err(format!("`#[path = \"{file}.rs\"]` must be followed by `mod {file};`, not `{next}`"));
            }
            out.push(file.to_string());
        }
        Ok(out)
    }

    // spec: BUILD-015
    #[test]
    fn an_aggregator_declares_each_file_as_a_module_and_a_comment_or_a_mismatch_is_not_a_declaration() {
        let ok = "#[path = \"a.rs\"]\nmod a;\n// #[path = \"gone.rs\"]\n// mod gone;\n#[path = \"b.rs\"]\nmod b;\n";
        assert_eq!(aggregator_modules(ok).unwrap(), ["a", "b"]);
        assert!(aggregator_modules("#[path = \"a.rs\"]\nmod b;\n").unwrap_err().contains("must be followed by `mod a;`"));
        assert!(aggregator_modules("#[path = \"a.rs\"]\n").is_err(), "a path without its module");
        assert!(aggregator_modules("mod a;\n").unwrap_err().contains("unexpected line"));
        assert_eq!(aggregator_modules("").unwrap(), Vec::<String>::new());
        assert_eq!(
            aggregator_modules("#[path = \"a.rs\"]\nmod a;\r\n#[path = \"a.rs\"]\r\nmod a;\r\n").unwrap(),
            ["a", "a"],
            "CRLF is read, a duplicate is kept so the comparison with the files fails"
        );
    }

    // spec: BUILD-015
    #[test]
    fn every_test_file_of_a_per_tier_crate_is_a_module_of_the_aggregator_of_its_tier_and_of_no_other() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut converted = Vec::new();
        for krate in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
            let manifest = std::fs::read_to_string(krate.path().join("Cargo.toml")).unwrap_or_default();
            if !manifest.contains("autotests = false") {
                continue;
            }
            converted.push(krate.file_name().to_string_lossy().to_string());
            let aggregators = ["it", "oracle_all", "gpu_all"];
            let text = |n: &str| std::fs::read_to_string(krate.path().join("tests").join(format!("{n}.rs"))).unwrap_or_default();
            // The test files of each tier (by the tier-prefix rule of BUILD-003), and the modules each aggregator declares: the two
            // lists must be equal, so a file is declared once, in its own tier's aggregator, and every declared file exists.
            let mut files: std::collections::BTreeMap<&str, Vec<String>> = std::collections::BTreeMap::new();
            for entry in std::fs::read_dir(krate.path().join("tests")).unwrap().flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let Some(stem) = name.strip_suffix(".rs").filter(|s| !aggregators.contains(s)) else { continue };
                let tier = if stem.starts_with("gpu_") {
                    "gpu_all"
                } else if stem.starts_with("oracle_") {
                    "oracle_all"
                } else {
                    "it"
                };
                files.entry(tier).or_default().push(stem.to_string());
            }
            for agg in aggregators {
                let mut expected = files.remove(agg).unwrap_or_default();
                expected.sort();
                let mut declared = aggregator_modules(&text(agg))
                    .unwrap_or_else(|e| panic!("{}: tests/{agg}.rs: {e}", krate.file_name().to_string_lossy()));
                declared.sort();
                assert_eq!(
                    declared,
                    expected,
                    "{}: tests/{agg}.rs must declare each test file of its tier once, as `#[path = \"<file>.rs\"] mod <file>;`",
                    krate.file_name().to_string_lossy()
                );
            }
            // Each aggregator that exists is declared as a [[test]], and the crate's tests are the declared ones.
            for agg in aggregators.iter().filter(|a| krate.path().join("tests").join(format!("{a}.rs")).is_file()) {
                assert!(
                    manifest.contains(&format!("name = \"{agg}\"\npath = \"tests/{agg}.rs\"")),
                    "{} lacks [[test]] {agg}",
                    krate.file_name().to_string_lossy()
                );
            }
            // ... and it declares no other [[test]] (a stray one would be a binary outside the three tiers).
            let declared = manifest.split("[[test]]").skip(1).filter_map(|p| p.lines().find_map(|l| l.trim().strip_prefix("name = \"")));
            for name in declared.map(|n| n.split('"').next().unwrap_or("")) {
                assert!(
                    aggregators.contains(&name),
                    "{}: [[test]] `{name}` is not one of it, oracle_all, gpu_all",
                    krate.file_name().to_string_lossy()
                );
            }
        }
        for c in ["generators", "cache", "streaming", "app", "frame", "render"] {
            assert!(converted.iter().any(|k| k == c), "{c} builds one test binary per tier (BUILD-015)");
        }
    }

    // spec: BUILD-003
    #[test]
    fn the_real_gpu_profile_groups_existing_binaries_only_and_its_heavy_group_stays_in_that_profile() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let toml = std::fs::read_to_string(root.join(".config/nextest.toml")).unwrap();
        let (_, real_part) = toml.split_once("[profile.real-gpu]").expect("the real-gpu profile exists");
        assert!(toml.contains("real-gpu-heavy = { max-threads ="));
        // The real-GPU heavy group is the `--real` run's own: the software, WARP and CI runs never use it.
        for o in nextest_overrides(&toml).iter().filter(|o| o.body.contains(r#"test-group = "real-gpu-heavy""#)) {
            assert_eq!(o.profile, "real-gpu", "{}", o.filter);
        }
        // Every binary the group names is a test binary somewhere in the workspace (a test file, or a `[[test]]` of a crate with one
        // binary per tier, BUILD-015), and every module of a `test(/^(a|b)::/)` pattern is a test file (a typo would silently leave a
        // heavy test uncapped).
        let named: Vec<&str> = real_part.match_indices("binary(").map(|(i, _)| real_part[i + 7..].split(')').next().unwrap()).collect();
        assert!(named.len() >= 4, "{named:?}");
        let modules: Vec<&str> = real_part
            .match_indices("test(/^")
            .flat_map(|(i, _)| real_part[i + 7..].split("::/)").next().unwrap().trim_matches(['(', ')']).split('|'))
            .collect();
        assert!(modules.len() >= 5, "{modules:?}");
        let (mut binaries, mut files) = (Vec::new(), Vec::new());
        for krate in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
            if let Ok(rd) = std::fs::read_dir(krate.path().join("tests")) {
                let stems = rd.flatten().map(|e| e.file_name().to_string_lossy().trim_end_matches(".rs").to_string());
                files.extend(stems);
            }
            if let Ok(manifest) = std::fs::read_to_string(krate.path().join("Cargo.toml")) {
                for part in manifest.split("[[test]]").skip(1) {
                    let name = part.lines().find_map(|l| l.trim().strip_prefix("name = \""));
                    binaries.extend(name.and_then(|n| n.split('"').next()).map(String::from));
                }
            }
        }
        binaries.extend(files.iter().cloned());
        for n in named {
            assert!(binaries.iter().any(|f| f == n), "{n} is not a test binary");
        }
        for m in modules {
            assert!(files.iter().any(|f| f == m), "{m} is not a test file (a module of a per-tier binary)");
        }
    }

    // spec: BUILD-003
    #[test]
    fn the_wall_clock_checks_run_on_a_ready_machine_without_a_gpu_adapter_and_a_busy_one_is_refused() {
        use planet_perf::gate::{MachineFacts, ProcInfo};
        let ready = MachineFacts {
            adapter: planet_perf::AdapterFacts {
                name: "none (CPU checks)".into(),
                backend: "none".into(),
                kind: planet_perf::DeviceKind::Cpu,
            },
            ac_power: Some(true),
            power_scheme: Some("Power Scheme GUID: 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c  (High performance)".into()),
            processes: Some(vec![ProcInfo { pid: 10, ppid: 1, created: 10, name: "explorer.exe".into() }]),
            own_pid: 20,
            cpu_load_pct: Some(3.0),
            gpu_util_pct: Some(1.0),
            gpu_temp_c: Some(45.0),
            cpu_perf_pct: Some(90.0),
        };
        // The CPU checks use no adapter: its condition is the only one that does not apply.
        assert!(!planet_perf::gate::readiness(&ready).is_empty(), "the full gate refuses a machine without the discrete GPU");
        assert_eq!(wallclock_refusals(&ready), Vec::<String>::new());
        let busy = MachineFacts {
            processes: Some(vec![ProcInfo { pid: 30, ppid: 1, created: 30, name: "cargo.exe".into() }]),
            cpu_load_pct: Some(40.0),
            ..ready.clone()
        };
        let r = wallclock_refusals(&busy);
        assert!(r.len() == 2 && r[0].contains("cargo.exe") && r[1].starts_with("CPU load"), "{r:?}");
        assert!(wallclock_refusals(&MachineFacts { ac_power: Some(false), ..ready }).iter().any(|f| f.contains("battery")));
        // Options are checked before anything runs.
        let e = perf_wallclock(std::path::Path::new("."), &["--fast".to_string()]).unwrap_err();
        assert!(e.contains("--machine-ready"), "{e}");
    }

    // spec: BUILD-003
    #[test]
    fn every_wall_clock_check_exists_as_an_ignored_test_of_its_package_and_runs_alone_in_release() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for (package, target, test) in WALLCLOCK {
            let krate = std::fs::read_dir(root.join("crates"))
                .unwrap()
                .flatten()
                .find(|k| {
                    std::fs::read_to_string(k.path().join("Cargo.toml"))
                        .is_ok_and(|m| m.lines().any(|l| l.trim() == format!("name = \"{package}\"")))
                })
                .unwrap_or_else(|| panic!("no crate named {package}"));
            let dir = if target == "--lib" { krate.path().join("src") } else { krate.path().join("tests") };
            let name = test.rsplit("::").next().unwrap();
            let ignored = format!("#[ignore = \"{WALLCLOCK_IGNORE}\"]");
            // The ignore attribute sits directly above the function (a moved or renamed test would silently drop out of the run).
            let found = std::fs::read_dir(&dir).unwrap().flatten().filter_map(|e| std::fs::read_to_string(e.path()).ok()).any(|text| {
                let lines: Vec<&str> = text.lines().map(str::trim).collect();
                lines.windows(2).any(|w| w[0] == ignored && w[1].starts_with(&format!("fn {name}(")))
            });
            assert!(found, "{package} {target}: no `{ignored}` directly above `fn {name}(` in {}", dir.display());
            if let Some(file) = target.strip_prefix("--test=") {
                assert!(dir.join(format!("{file}.rs")).is_file(), "{package}: no test binary {file}");
            }
        }
        assert_eq!(
            wallclock_args("planet-perf", "--lib", "a::b"),
            ["test", "-p", "planet-perf", "--release", "--lib", "a::b", "--", "--ignored", "--exact", "--nocapture"]
        );
    }

    /// One `[[profile.<p>.overrides]]` table of `.config/nextest.toml`: its profile, its filter (one line or `'''` block) and its text.
    struct NextestOverride {
        profile: String,
        filter: String,
        body: String,
    }

    /// The override tables of a nextest config, in file order (the first matching one sets a value, so the order matters).
    fn nextest_overrides(toml: &str) -> Vec<NextestOverride> {
        toml.split("[[profile.")
            .skip(1)
            .filter_map(|part| {
                let (profile, rest) = part.split_once(".overrides]]")?;
                let body = rest.split("\n[").next().unwrap_or(rest);
                let filter = match body.split_once("filter = '''") {
                    Some((_, f)) => f.split("'''").next()?,
                    None => body.split_once("filter = '")?.1.split('\'').next()?,
                };
                Some(NextestOverride { profile: profile.into(), filter: filter.trim().into(), body: body.into() })
            })
            .collect()
    }

    // spec: BUILD-003
    #[test]
    fn the_default_profile_declares_its_450_s_limits_before_the_gpu_tier_and_caps_only_gpu_tests() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let toml = std::fs::read_to_string(root.join(".config/nextest.toml")).unwrap();
        assert!(toml.contains("gpu-tier = { max-threads = 8 }"), "the software GPU tier runs at most 8 at once");
        assert!(toml.contains("heavy-window = { max-threads = 2 }"));
        let all = nextest_overrides(&toml);
        let defaults: Vec<&NextestOverride> = all.iter().filter(|o| o.profile == "default").collect();
        let position = |pred: &dyn Fn(&NextestOverride) -> bool, what: &str| defaults.iter().position(|o| pred(o)).expect(what);
        let gpu = position(&|o| o.filter == "binary(/^gpu_/)", "the gpu_ tier override");
        // Every test a filter names by its full name is a test function of some crate (a renamed test would silently lose its limit).
        let sources: String = std::fs::read_dir(root.join("crates"))
            .unwrap()
            .flatten()
            .filter_map(|k| std::fs::read_dir(k.path().join("tests")).ok())
            .flat_map(|rd| rd.flatten().filter_map(|e| std::fs::read_to_string(e.path()).ok()))
            .collect();
        let exists = |name: &str| sources.contains(&format!("fn {name}("));
        // The declared 450 s limits: each its own override, before the 300 s of the `gpu_` tier (the first match sets the value).
        for name in [
            "the_window_path_opens_runs_the_flight_lit_with_the_atmosphere_and_closes",
            "a_coastal_flight_at_low_altitude_flickers_within_the_budget_while_the_lod_changes_under_it",
            "the_lit_coast_view_over_streamed_tiles_draws_the_same_pixels_still_and_after_a_small_turn_and_back",
            "the_edit_latency_scene_runs_end_to_end_in_smoke_mode_and_prints_its_table",
            "the_stills_scene_draws_each_pose_with_its_horizon_maps_baked",
            "a_still_runs_the_clipmap_shadow_by_default_and_not_with_the_flag",
            "the_gate_passes_on_a_small_world_without_the_chunk_stage_which_is_the_default",
            "the_draw_flag_selects_the_path_and_every_loop_draws_the_same_frame_on_either",
            // TEST-232's tier-C bench with the CI pack (the lead, 2026-12-11)
            "the_bench_draws_the_ground_sets_with_the_ci_pack_bound_with_no_hole_and_moves_the_lit_picture",
        ] {
            let at = position(&|o| o.filter.contains(&format!("test({name})")), name);
            assert!(at < gpu, "{name}: its limit comes after the gpu_ override and would never apply");
            assert!(defaults[at].body.contains(r#"slow-timeout = { period = "90s", terminate-after = 5 }"#), "{name}: 450 s");
            assert!(exists(name), "{name} is not a test function");
        }
        // The coastal flight and the real-window tests sit in the heavy group before `heavy-window`, which comes before `gpu-tier`:
        // `profile.ci` keeps the CI caps (`warp-heavy = 1`, `heavy-window = 2`, `gpu-tier = 8`, BUILD-049), while `profile.default` uses
        // the falsified local software-adapter caps (`local-warp-heavy`, `local-heavy-window`, `local-gpu-tier`).
        let ci_overrides: Vec<&NextestOverride> = all.iter().filter(|o| o.profile == "ci").collect();
        for (label, overrides, warp_grp, heavy_grp, tier_grp) in [
            ("default", &defaults, "local-warp-heavy", "local-heavy-window", "local-gpu-tier"),
            ("ci", &ci_overrides, "warp-heavy", "heavy-window", "gpu-tier"),
        ] {
            let pos = |pred: &dyn Fn(&NextestOverride) -> bool, what: &str| {
                overrides.iter().position(|o| pred(o)).unwrap_or_else(|| panic!("{label}: missing {what}"))
            };
            let warp = pos(&|o| o.body.contains(&format!(r#"test-group = "{warp_grp}""#)), warp_grp);
            let heavy_at = pos(&|o| o.body.contains(&format!(r#"test-group = "{heavy_grp}""#)), heavy_grp);
            assert!(warp < heavy_at, "{label}: a window test would land in {heavy_grp} (the first matching override sets the group)");
            for member in [
                "a_coastal_flight_at_low_altitude_flickers_within_the_budget_while_the_lod_changes_under_it",
                "/^gpu_window::/",
                // Process tests that run a lit flight or lit streaming scene on the software adapter (planner, 2026-11-03).
                "a_lit_view_a_lit_flight_and_a_stream_scene_log_their_cpu_calibration_when_asked_even_in_a_smoke_run",
                "a_streaming_scene_on_the_lit_path_logs_beside_the_debug_path_under_its_own_name",
                "the_lit_coast_view_over_streamed_tiles_draws_the_same_pixels_still_and_after_a_small_turn_and_back",
                // The draw-flag loop test of `gpu_skeleton`: five relief runs, cut off at 300 s beside two of the above (planner, 2026-11-03).
                "the_draw_flag_selects_the_path_and_every_loop_draws_the_same_frame_on_either",
                // TEST-232's tier-C bench with the CI pack: eight bench stills, cut off at 300 s under a full tier C (the lead, 2026-12-11).
                "the_bench_draws_the_ground_sets_with_the_ci_pack_bound_with_no_hole_and_moves_the_lit_picture",
            ] {
                assert!(overrides[warp].filter.contains(&format!("test({member})")), "{label}: {member} is not in {warp_grp}");
            }
            let tier = pos(&|o| o.body.contains(&format!(r#"test-group = "{tier_grp}""#)), tier_grp);
            assert!(heavy_at < tier, "{label}: a heavy test would land in {tier_grp} (the first matching override sets the group)");
            assert_eq!(overrides[tier].filter, "binary(gpu_all)");
            let hf = &overrides[heavy_at].filter;
            for module in ["gpu_window", "gpu_water_coverage", "gpu_stream_perf", "gpu_envelope_perf", "gpu_edit_perf", "gpu_stills"] {
                assert!(hf.contains(&format!("test(/^{module}::/)")), "{label}: {module} is not in {heavy_grp}");
            }
            let named: Vec<&str> =
                hf.match_indices("test(").map(|(i, _)| hf[i + 5..].split(')').next().unwrap()).filter(|n| !n.starts_with('/')).collect();
            // The draw-flag loop test sits in `warp-heavy`; a name in both filters would be dead text here (the first match sets the group).
            assert_eq!(named.len(), 2, "{label}: two of the gpu_skeleton loop tests: {named:?}");
            assert!(!hf.contains("the_draw_flag_selects_the_path"), "{label}: the draw-flag test is in {warp_grp}, not {heavy_grp}");
            for name in named {
                assert!(exists(name), "{name} is not a test function");
            }
            // Tier A and B are not capped: every group holds `gpu_all` tests only.
            for o in overrides.iter().filter(|o| o.body.contains("test-group =")) {
                assert!(o.filter.starts_with("binary(gpu_all)"), "{label}: a group outside tier C: {}", o.filter);
            }
        }
    }

    // spec: BUILD-049, BUILD-096
    #[test]
    fn ci_profile_is_selected_automatically_on_ci_software_runs_unless_overridden() {
        assert_eq!(ci_profile_args(true, false, &[]), ["--profile", "ci"]);
        assert!(ci_profile_args(false, false, &[]).is_empty(), "local runs use the default profile");
        assert!(ci_profile_args(true, true, &[]).is_empty(), "--real uses real-gpu, not ci");
        for own in [vec!["--profile", "default"], vec!["--profile=ci"], vec!["-P", "ci"], vec!["-Pci"]] {
            assert!(ci_profile_args(true, false, &own).is_empty(), "explicit profile wins: {own:?}");
        }
        assert!(
            caller_sets_threads(&["-j", "4"]) && caller_sets_threads(&["--test-threads=8"]) && !caller_sets_threads(&["--profile", "ci"])
        );
        // Exclusive Tier-A/B keeps 12/12; local software `test gpu` keeps 12 build jobs and caps injected test threads at 4.
        let excl = vec![("CARGO_BUILD_JOBS", "12".to_string()), ("NEXTEST_TEST_THREADS", "12".to_string())];
        assert_eq!(apply_test_thread_cap(Some("fast"), false, false, false, excl.clone()), excl);
        assert_eq!(apply_test_thread_cap(None, false, false, false, excl.clone()), excl);
        assert_eq!(
            apply_test_thread_cap(Some("gpu"), false, false, false, excl.clone()),
            vec![("CARGO_BUILD_JOBS", "12".to_string()), ("NEXTEST_TEST_THREADS", "4".to_string())]
        );
        assert_eq!(apply_test_thread_cap(Some("gpu"), true, false, false, excl.clone()), vec![("CARGO_BUILD_JOBS", "12".to_string())]);
        assert_eq!(apply_test_thread_cap(Some("fast"), false, false, true, excl), vec![("CARGO_BUILD_JOBS", "12".to_string())]);
    }

    // spec: STRM-004
    #[test]
    fn cache_verify_passes_the_directory_and_known_options_to_the_generate_mode_and_refuses_the_rest() {
        let a = cache_verify_args(&s(&["target/cache", "--seed", "7", "--sample", "50"])).unwrap();
        assert!(a.windows(2).any(|w| w == ["--verify-cache", "target/cache"]), "{a:?}");
        assert_eq!(&a[a.len() - 4..], ["--seed", "7", "--sample", "50"]);
        assert!(cache_verify_args(&s(&[])).unwrap_err().contains("usage"));
        assert!(cache_verify_args(&s(&["--seed", "7"])).unwrap_err().contains("usage"));
        assert!(cache_verify_args(&s(&["d", "--sample"])).unwrap_err().contains("needs a value"));
        let e = cache_verify_args(&s(&["d", "--fix"])).unwrap_err();
        assert!(e.contains("--fix") && e.contains("known"), "{e}");
    }

    // spec: BUILD-002
    #[test]
    fn perf_no_longer_needs_the_owner_flag_and_passes_it_through_only_as_an_override() {
        let plain = perf_cargo_args(&[]).unwrap();
        assert!(plain.contains(&"--perf") && plain.contains(&"hardware") && !plain.contains(&"--machine-ready"), "{plain:?}");
        let over = perf_cargo_args(&s(&["--machine-ready"])).unwrap();
        assert_eq!(over.last(), Some(&"--machine-ready"));
        let e = perf_cargo_args(&s(&["--force"])).unwrap_err();
        assert!(e.contains("--force") && e.contains("override"), "{e}");
    }

    // spec: BUILD-030
    #[test]
    fn perf_passes_the_loaded_mode_through_and_the_streaming_scenes_do_too() {
        assert_eq!(perf_cargo_args(&s(&["--loaded"])).unwrap().last(), Some(&"--loaded"));
        let stream = perf_stream_args(&s(&["dive", "--loaded", "--store", "D:/bake"]));
        assert!(stream.is_ok_and(|a| a.iter().any(|x| x == "--loaded")), "the stream scenes forward --loaded");
    }

    // spec: TEST-048
    #[test]
    fn the_stills_capture_forwards_the_poses_and_writes_to_its_own_directory() {
        let (a, dir) = capture_args(&s(&["stills", "--poses", "p.toml", "--store", "C:/bake", "--views", "300m-sunset"])).unwrap();
        assert_eq!(dir, "target/review/m8-stills");
        assert!(a.contains(&"capture-stills".to_string()) && a.contains(&"hardware".to_string()), "{a:?}");
        assert_eq!(a[a.iter().position(|x| x == "--poses").unwrap() + 1], "p.toml");
        assert!(!a.contains(&"--perf".to_string()), "a tool, not a measurement: {a:?}");
    }

    // spec: TEST-027
    #[test]
    fn the_capture_builds_its_command_line_encodes_at_60_fps_and_refuses_what_it_does_not_know() {
        let (a, dir) = capture_args(&s(&["flights", "--store", "C:/bake", "--flight-frames", "240"])).unwrap();
        assert_eq!(dir, "target/review/m5-flights");
        assert!(
            a.contains(&"capture-flights".to_string()) && a.contains(&"hardware".to_string()) && a.contains(&"--release".to_string()),
            "{a:?}"
        );
        assert_eq!(a[a.iter().position(|x| x == "--store").unwrap() + 1], "C:/bake");
        assert_eq!(a[a.iter().position(|x| x == "--out-dir").unwrap() + 1], "target/review/m5-flights");
        assert!(!a.contains(&"--perf".to_string()) && !a.contains(&"--machine-ready".to_string()), "a tool, not a measurement: {a:?}");
        let (a, dir) = capture_args(&s(&["flights", "--smoke", "--allow-memory-bake", "--global-res", "128", "--out-dir", "X"])).unwrap();
        assert_eq!(dir, "X");
        assert!(a.contains(&"software".to_string()) && !a.contains(&"--release".to_string()), "{a:?}");
        assert!(capture_args(&s(&["videos"])).unwrap_err().contains("usage"));
        assert!(capture_args(&s(&["flights", "--machine-ready"])).unwrap_err().contains("unknown capture option"));
        let f = ffmpeg_args(Path::new("d/coast-glide-filter1"), Path::new("d/coast-glide-filter1.mp4"));
        assert_eq!(f[f.iter().position(|x| x == "-framerate").unwrap() + 1], "60");
        assert!(
            f.iter().any(|x| x.replace('\\', "/") == "d/coast-glide-filter1/frame_%04d.png")
                && f.contains(&"libx264".to_string())
                && f.contains(&"yuv420p".to_string()),
            "{f:?}"
        );
        assert!(f.last().unwrap().ends_with("coast-glide-filter1.mp4"));
    }

    // spec: TEST-019, TEST-025
    #[test]
    fn the_lit_scenes_and_the_lit_stream_variant_build_their_command_lines_and_keep_their_logs_apart() {
        let a = perf_lit_args("lit", &s(&["--store", "C:/bake", "--out", "perf/logs/lit.json", "--machine-ready"])).unwrap();
        assert!(a.contains(&"--perf".to_string()) && a.contains(&"hardware".to_string()) && a.contains(&"--release".to_string()), "{a:?}");
        assert_eq!(a[a.iter().position(|x| x == "--scene").unwrap() + 1], "lit");
        assert_eq!(a[a.iter().position(|x| x == "--store").unwrap() + 1], "C:/bake");
        let smoke = perf_lit_args("lit", &s(&["--smoke", "--global-res", "128"])).unwrap();
        assert!(
            smoke.contains(&"--perf-smoke".to_string())
                && smoke.contains(&"software".to_string())
                && !smoke.contains(&"--perf".to_string()),
            "{smoke:?}"
        );
        assert!(perf_lit_args("dive", &[]).unwrap_err().contains("known: lit"));
        assert!(perf_lit_args("lit", &s(&["--force"])).unwrap_err().contains("override"));
        // The lit variant of the streaming scenes: --lit goes through, and a log directory gets `<scene>-lit.json`.
        let d = perf_stream_child_args("dive", &s(&["--lit", "--store", "S", "--out", "D"])).unwrap();
        assert!(d.contains(&"--lit".to_string()), "{d:?}");
        assert!(d[d.iter().position(|x| x == "--out").unwrap() + 1].replace('\\', "/").ends_with("D/dive-lit.json"), "{d:?}");
        let plain = perf_stream_child_args("dive", &s(&["--out", "D"])).unwrap();
        assert!(plain[plain.iter().position(|x| x == "--out").unwrap() + 1].replace('\\', "/").ends_with("D/dive.json"), "{plain:?}");
    }

    // spec: TEST-019
    #[test]
    fn perf_stream_runs_the_scenes_under_the_gate_over_a_store_and_has_a_software_smoke() {
        let a = perf_stream_args(&s(&["dive", "--store", "C:/bake", "--machine-ready"])).unwrap();
        assert!(a.contains(&"--perf".to_string()) && a.contains(&"hardware".to_string()) && a.contains(&"--release".to_string()), "{a:?}");
        assert_eq!(a[a.iter().position(|x| x == "--scene").unwrap() + 1], "dive");
        assert_eq!(a[a.iter().position(|x| x == "--store").unwrap() + 1], "C:/bake");
        assert!(a.contains(&"--machine-ready".to_string()));
        let all = perf_stream_args(&s(&["--allow-memory-bake"])).unwrap();
        assert_eq!(all[all.iter().position(|x| x == "--scene").unwrap() + 1], "streaming");
        assert!(perf_stream_args(&s(&["all"])).unwrap().contains(&"streaming".to_string()));
        let smoke = perf_stream_args(&s(&["look-1m", "--smoke"])).unwrap();
        assert!(
            smoke.contains(&"--perf-smoke".to_string())
                && smoke.contains(&"software".to_string())
                && !smoke.contains(&"--perf".to_string()),
            "{smoke:?}"
        );
        // The store check of the smoke run (TEST-024) takes the pre-fill depth through.
        let check = perf_stream_args(&s(&["dive", "--smoke", "--store", "C:/bake", "--prefill-levels", "4"])).unwrap();
        assert_eq!(check[check.iter().position(|x| x == "--prefill-levels").unwrap() + 1], "4", "{check:?}");
        for name in STREAM_SCENES {
            assert!(perf_stream_args(&s(&[name])).is_ok(), "{name}");
        }
        assert!(perf_stream_args(&s(&["terrain"])).unwrap_err().contains("known: dive"));
        assert!(perf_stream_args(&s(&["--store"])).unwrap_err().contains("needs a value"));
        assert!(perf_stream_args(&s(&["--force"])).unwrap_err().contains("override"));
    }

    // spec: STRM-013
    #[test]
    fn cache_compact_forwards_the_definition_and_the_cap_and_refuses_the_rest() {
        let a = cache_compact_args(&s(&["d", "--seed", "3", "--cap-bytes", "1000"])).unwrap();
        assert!(a.contains(&"--compact-cache".to_string()) && a.contains(&"d".to_string()), "{a:?}");
        assert_eq!(a[a.iter().position(|x| x == "--cap-bytes").unwrap() + 1], "1000");
        assert!(cache_compact_args(&[]).unwrap_err().contains("usage"));
        assert!(cache_compact_args(&s(&["d", "--cap-bytes"])).unwrap_err().contains("needs a value"));
        let e = cache_compact_args(&s(&["d", "--force"])).unwrap_err();
        assert!(e.contains("--force") && e.contains("known"), "{e}");
    }

    // spec: GEN-042
    #[test]
    fn perf_coupled_runs_the_scene_under_the_gate_and_takes_the_grid_size() {
        let a = perf_coupled_args(&s(&["--global-res", "64", "--machine-ready"])).unwrap();
        assert!(a.contains(&"coupled".to_string()) && a.contains(&"hardware".to_string()) && a.contains(&"--machine-ready".to_string()));
        assert!(perf_coupled_args(&s(&["--global-res"])).unwrap_err().contains("needs a value"));
        assert!(perf_coupled_args(&s(&["--force"])).unwrap_err().contains("unknown perf coupled option"));
        let plain = perf_bake_scene_args("coupled", &s(&["--global-res", "64"])).unwrap();
        assert!(!plain.contains(&"--machine-ready".to_string()), "the owner's override is never added by default");
        // The coupled scene re-makes its run from a stored bake into a directory of its own; the other scenes do not take that option.
        let make = perf_bake_scene_args("coupled", &s(&["--store", "x", "--remake-into", "target/m", "--global-res", "16384"])).unwrap();
        assert!(make.windows(2).any(|w| w[0] == "--remake-into" && w[1] == "target/m") && make.contains(&"--store".to_string()));
        assert!(perf_bake_scene_args("global-bake", &s(&["--remake-into", "x"])).unwrap_err().contains("unknown perf global-bake option"));
    }

    // spec: GEN-014, BUILD-002
    #[test]
    fn perf_global_bake_runs_the_scene_under_the_gate_and_takes_the_grid_size() {
        let a = perf_global_bake_args(&s(&["--global-res", "1024", "--machine-ready"])).unwrap();
        assert!(
            a.contains(&"global-bake".to_string()) && a.contains(&"--perf".to_string()) && a.contains(&"hardware".to_string()),
            "{a:?}"
        );
        assert_eq!(a[a.iter().position(|x| x == "--global-res").unwrap() + 1], "1024");
        assert!(a.contains(&"--machine-ready".to_string()));
        assert!(perf_global_bake_args(&s(&["--global-res"])).unwrap_err().contains("needs a value"));
        let e = perf_global_bake_args(&s(&["--force"])).unwrap_err();
        assert!(e.contains("--force") && e.contains("override"), "{e}");
    }
}

#[cfg(test)]
mod repro_tests {
    use super::*;

    // spec: TEST-008
    #[test]
    fn repro_needs_an_existing_bundle() {
        assert!(repro(Path::new("."), &[]).unwrap_err().contains("usage"));
        assert!(repro(Path::new("."), &["no-such-bundle.repro".to_string()]).unwrap_err().contains("not found"));
    }

    // spec: TEST-071
    #[test]
    fn at_commit_reads_the_recorded_commit_and_refuses_an_old_bundle_with_the_way_forward() {
        let text = "planet-terrain-repro 2
adapter x
commit 0123abcdef
seed 1
---
commit not-a-line-of-the-head
";
        assert_eq!(bundle_commit(text, "b").unwrap(), "0123abcdef");
        let old = "planet-terrain-repro 2
adapter x
seed 1
---
commit 0123abcdef
";
        let e = bundle_commit(old, "old.bundle").unwrap_err();
        assert!(e.contains("old.bundle records no commit") && e.contains("mesh_version") && e.contains("git log -S"), "{e}");
        assert_eq!(
            bundle_commit(
                "planet-terrain-repro 2
commit 0123ab+dirty
---
",
                "b"
            )
            .unwrap(),
            "0123ab+dirty"
        );
        let stripped = std::env::temp_dir().join("strip-commit-test");
        std::fs::create_dir_all(&stripped).unwrap();
        let p = strip_commit_line(
            "planet-terrain-repro 2
adapter x
commit 0123ab
seed 1
---
plan commit
",
            &stripped.join("w"),
        )
        .unwrap();
        let got = std::fs::read_to_string(&p).unwrap();
        assert_eq!(
            got,
            "planet-terrain-repro 2
adapter x
seed 1
---
plan commit
"
        );
        let dirty = std::env::temp_dir().join("dirty-bundle-test.bundle");
        std::fs::write(
            &dirty,
            "planet-terrain-repro 2
commit 0123ab+dirty
---
",
        )
        .unwrap();
        let e = repro(Path::new("."), &[dirty.to_string_lossy().into_owned(), "--at-commit".into()]).unwrap_err();
        assert!(e.contains("uncommitted changes") && e.contains("0123ab"), "{e}");
        let bad = bundle_commit(
            "planet-terrain-repro 2
commit zz
---
",
            "b",
        )
        .unwrap_err();
        assert!(bad.contains("records no commit"), "{bad}");
    }

    // spec: VIEW-026
    #[test]
    fn a_camera_path_file_names_its_bundle_and_a_bundle_names_its_path_file() {
        let (bundle, path) = repro_pair("target/review/frame-120-path.txt");
        assert_eq!((bundle.as_str(), path.as_deref()), ("target/review/frame-120.bundle", Some("target/review/frame-120-path.txt")));
        let (bundle, path) = repro_pair("target/review/frame-120.bundle");
        assert_eq!((bundle.as_str(), path.as_deref()), ("target/review/frame-120.bundle", Some("target/review/frame-120-path.txt")));
        assert_eq!(repro_pair("old.repro"), ("old.repro".to_string(), None), "an older bundle has no path file");
        assert!(repro(Path::new("."), &["x-path.txt".to_string(), "--every".to_string()]).unwrap_err().contains("--every needs"));
        assert!(repro(Path::new("."), &["x.bundle".to_string(), "--bogus".to_string()]).unwrap_err().contains("unknown repro option"));
        assert!(repro(Path::new("."), &["x.bundle".to_string(), "--store".to_string()]).unwrap_err().contains("--store needs"));
        assert!(repro(Path::new("."), &["no-such-path.txt".to_string()]).unwrap_err().contains("not found"));
    }

    // spec: BUILD-054
    #[test]
    fn the_window_replay_refuses_the_options_that_do_not_fit_it_and_the_passthrough_without_it() {
        let a = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(window_args_refusal(true, false, false, false, true).is_ok(), "options after -- go to the window");
        for (at_commit, every, store) in [(true, false, false), (false, true, false), (false, false, true)] {
            let e = window_args_refusal(true, at_commit, every, store, false).unwrap_err();
            assert!(e.contains("--window does not combine"), "{e}");
        }
        assert!(window_args_refusal(false, false, false, false, true).unwrap_err().contains("apply to --window only"));
        assert!(window_args_refusal(false, true, true, true, false).is_ok(), "without --window nothing changes");
        // Through the command: the refusal comes before any file is read; a path file that is not there is named.
        let e = repro(Path::new("."), &a(&["x-path.txt", "--window", "--store", "s"])).unwrap_err();
        assert!(e.contains("--window does not combine"), "{e}");
        let e = repro(Path::new("."), &a(&["x-path.txt", "--", "--resident-cap", "9"])).unwrap_err();
        assert!(e.contains("apply to --window only"), "{e}");
        assert!(repro(Path::new("."), &a(&["x-path.txt", "--window"])).unwrap_err().contains("not found"));
    }
}

#[cfg(test)]
mod candidate_tests {
    use super::*;

    // spec: TEST-002
    #[test]
    fn candidates_list_only_new_or_changed_images() {
        let root = std::env::temp_dir().join(format!("xtask-candidates-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (cand, gold) = (root.join("target/review/candidates/a"), root.join("tests/goldens/a"));
        std::fs::create_dir_all(&cand).unwrap();
        std::fs::create_dir_all(&gold).unwrap();
        std::fs::write(cand.join("same.png"), b"1").unwrap();
        std::fs::write(gold.join("same.png"), b"1").unwrap();
        std::fs::write(cand.join("changed.png"), b"2").unwrap();
        std::fs::write(gold.join("changed.png"), b"1").unwrap();
        std::fs::write(cand.join("new.png"), b"3").unwrap();
        let mut got = candidates(&root);
        got.sort();
        assert_eq!(got, [("a".to_string(), "changed.png".to_string()), ("a".to_string(), "new.png".to_string())]);
    }
}

#[cfg(test)]
mod pending_tests {
    use super::*;

    // spec: TEST-002
    #[test]
    fn blessed_names_must_leave_the_pending_list() {
        let root = std::env::temp_dir().join(format!("xtask-pending-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let g = root.join("tests/goldens");
        std::fs::create_dir_all(g.join("a")).unwrap();
        std::fs::write(g.join("pending.txt"), "# comment\nwaiting\nblessed\n").unwrap();
        std::fs::write(g.join("a/blessed.png"), b"x").unwrap();
        assert_eq!(stale_pending_names(&root), ["blessed"]);
        assert!(stale_pending(&root).unwrap_err().contains("blessed"));
        std::fs::remove_file(g.join("a/blessed.png")).unwrap();
        assert!(stale_pending(&root).is_ok());
    }

    // spec: TEST-002
    #[test]
    fn the_repository_pending_list_is_clean() {
        assert!(stale_pending(&crate::util::repo_root()).is_ok());
    }

    // spec: TEST-099
    #[test]
    fn perf_preview_runs_the_latency_example_in_release_with_the_options() {
        let s = |v: &[&str]| -> Vec<String> { v.iter().map(|x| x.to_string()).collect() };
        let c = perf_preview_args(&s(&["--smoke", "--threads", "4"]));
        assert!(c.windows(2).any(|w| w == ["--example", "preview_latency"]) && c.contains(&"--release".to_string()), "{c:?}");
        assert!(c.ends_with(&s(&["--smoke", "--threads", "4"])), "{c:?}");
        assert!(
            c.iter().position(|a| a == "--").unwrap() < c.iter().position(|a| a == "--smoke").unwrap(),
            "the options follow `--`: {c:?}"
        );
    }
}
