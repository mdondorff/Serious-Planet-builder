//! `cargo xtask prepush`: what to run before pushing a PR branch while waiting is cheap (BUILD-016).
//!
//! The steps, in order, stopping at the first failure: `check` (fmt, clippy, layering), `test fast`, and `test gpu` (tier C on the
//! software adapter) when the branch's diff against `origin/main` touches a crate or file that produces goldens. It prints each
//! step's time and one verdict line. Lavapipe-only golden differences stay CI's job.

use crate::testcmd;
use crate::util::capture;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

type Res = Result<(), String>;

/// Directories under `crates/` whose changes can move a golden image or a debug view: the renderer and what it draws from.
/// The editor, perf and xtask crates cannot.
const GOLDEN_CRATES: [&str; 9] = ["render", "frame", "generators", "core", "streaming", "world-def", "cache", "app", "testkit"];

/// True when a changed path can move a golden: a file of a golden-producing crate, a shader, a golden itself, or a dependency or
/// toolchain change that reaches every crate.
pub fn touches_goldens(path: &str) -> bool {
    let p = path.replace('\\', "/");
    if p.ends_with(".wgsl") || p.starts_with("tests/goldens/") || p == "Cargo.toml" || p == "Cargo.lock" || p.starts_with(".cargo/") {
        return true;
    }
    // Not the files that no golden test runs (BUILD-016): an example or a bench of a crate, and a test file other than the GPU tier's (`tests/gpu_*.rs`, the tier-C binaries).
    let Some(rest) = p.strip_prefix("crates/") else { return false };
    let mut parts = rest.split('/');
    if !parts.next().is_some_and(|dir| GOLDEN_CRATES.contains(&dir)) {
        return false;
    }
    match parts.next() {
        Some("examples" | "benches") => false,
        Some("tests") => parts.next().is_some_and(|f| parts.next().is_none() && f.starts_with("gpu_") && f.ends_with(".rs")),
        _ => true,
    }
}

/// Directories under `crates/` whose changes can degrade what the owner saw on 2026-10-27 (TEST-063): generation, streaming, rendering, the editor
/// and the window that joins them (the shaders live under `render`).
const GATE_CRATES: [&str; 7] = ["generators", "streaming", "render", "editor", "frame", "app", "cache"];

/// True when a changed path makes `gate --small` part of the pre-push run: a file of one of those crates that the running program is made of (not an example, a bench or a test file:
/// no run of the gate reaches them, BUILD-016).
pub fn touches_gate(path: &str) -> bool {
    let p = path.replace('\\', "/");
    let Some(rest) = p.strip_prefix("crates/") else { return false };
    let mut parts = rest.split('/');
    parts.next().is_some_and(|dir| GATE_CRATES.contains(&dir)) && !matches!(parts.next(), Some("examples" | "benches" | "tests"))
}

/// The paths among `changed` that make `test gpu` part of the run, in the order given.
pub fn golden_triggers(changed: &[String]) -> Vec<&str> {
    changed.iter().map(String::as_str).filter(|p| touches_goldens(p)).collect()
}

/// One step's outcome.
pub struct Step {
    pub name: String,
    pub secs: f64,
    pub ok: bool,
}

/// The one-line verdict: every step with its time, and the total.
pub fn verdict_line(steps: &[Step], skipped_gpu: bool) -> String {
    let total: f64 = steps.iter().map(|s| s.secs).sum();
    let failed = steps.iter().find(|s| !s.ok);
    let parts: Vec<String> = steps.iter().map(|s| format!("{} {} {:.0} s", s.name, if s.ok { "ok" } else { "FAILED" }, s.secs)).collect();
    let gpu = if skipped_gpu { "; test gpu skipped (no golden-producing path changed)" } else { "" };
    match failed {
        None => format!("prepush OK in {total:.0} s: {}{gpu}", parts.join(", ")),
        Some(f) => format!("prepush FAILED at {} after {total:.0} s: {}", f.name, parts.join(", ")),
    }
}

/// True when the changed paths hold no crate path: `test fast` would select no crate (BUILD-021), so the code checks have nothing to
/// look at and the run is `spec-lint` (and `test gpu` when a golden changed). An empty list is the whole workspace, not this case.
pub fn no_crate_changed(changed: &[String]) -> bool {
    !changed.is_empty() && testcmd::packages_for_changes(changed).is_empty()
}

/// The object id `git merge-tree --write-tree` prints first: 40 (SHA-1) or 64 (SHA-256) hex digits on the first line.
pub fn tree_id(output: &str) -> Option<String> {
    let first = output.lines().next()?.trim();
    ((first.len() == 40 || first.len() == 64) && first.bytes().all(|b| b.is_ascii_hexdigit())).then(|| first.to_string())
}

/// `spec-lint` on the branch merged onto the current `origin/main` (BUILD-022): what main will hold once the PR lands, so a requirement
/// ID or a spec that another change added meanwhile collides here and not on main. The merge is made by `git merge-tree` in the object
/// database and checked out in a temporary worktree; the branch, the index and the working tree are not touched. A fetch that fails
/// (offline) or a branch that already holds `origin/main` has nothing to add and passes; a branch that does not merge cleanly fails.
pub fn merged_spec_lint(root: &Path) -> Res {
    if let Err(e) = capture(root, "git", &["fetch", "--quiet", "origin", "main"]) {
        eprintln!("prepush: cannot fetch origin/main ({}), so the merged-tree spec-lint is skipped", e.lines().next().unwrap_or(""));
        return Ok(());
    }
    if capture(root, "git", &["merge-base", "--is-ancestor", "origin/main", "HEAD"]).is_ok() {
        eprintln!("prepush: the branch holds origin/main, so the merged tree is the branch (its spec-lint is the next step)");
        return Ok(());
    }
    // `merge-tree` names the conflicting files on stdout (exit 1), which `capture` would drop.
    let out = std::process::Command::new("git")
        .args(["merge-tree", "--write-tree", "HEAD", "origin/main"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("cannot start `git merge-tree`: {e}"))?;
    let merged = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        let shown: Vec<&str> = merged.lines().skip(1).filter(|l| !l.trim().is_empty()).take(8).collect();
        return Err(format!(
            "the branch does not merge cleanly onto origin/main: merge origin/main into it first\n  {}",
            if shown.is_empty() { String::from_utf8_lossy(&out.stderr).trim().to_string() } else { shown.join("\n  ") }
        ));
    }
    let tree = tree_id(&merged).ok_or_else(|| format!("git merge-tree printed no tree id: {merged}"))?;
    sweep_stale_worktrees(root);
    let tmp = std::env::temp_dir().join(format!("planet-prepush-merged-{}", std::process::id()));
    let tmp_s = tmp.to_string_lossy().into_owned();
    capture(root, "git", &["worktree", "add", "--detach", "--no-checkout", "--quiet", &tmp_s, "HEAD"])?;
    let result = capture(&tmp, "git", &["read-tree", "-u", "--reset", &tree]).and_then(|_| crate::speclint::run(&tmp));
    if let Err(e) = capture(root, "git", &["worktree", "remove", "--force", &tmp_s]) {
        eprintln!(
            "prepush: the temporary worktree {tmp_s} was not removed ({}); delete it and run `git worktree prune`",
            e.lines().next().unwrap_or("")
        );
    }
    result.map_err(|e| format!("spec-lint of the branch merged onto origin/main: {e}"))
}

/// Removes the temporary worktrees of merged-tree runs that were killed: `planet-prepush-merged-*` directories in the temp directory not
/// touched for an hour (a live run, even of another session, is younger).
fn sweep_stale_worktrees(root: &Path) {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let stale = name.starts_with("planet-prepush-merged-")
            && e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() > 3600);
        if stale {
            let path = e.path().to_string_lossy().into_owned();
            let _ = capture(root, "git", &["worktree", "remove", "--force", &path]);
            let _ = std::fs::remove_dir_all(e.path());
            let _ = capture(root, "git", &["worktree", "prune"]);
        }
    }
}

/// Fixed tier-C smoke modules always included in every scoped prepush GPU run (BUILD-095): fast `planet-render::gpu_all`
/// modules covering adapter/device bring-up, core renderer, debug views, diagnostics and UI blit.
pub const FIXED_GPU_SMOKE: [&str; 5] = ["gpu_debug_views", "gpu_diagnostics", "gpu_hello_triangle", "gpu_renderer", "gpu_ui"];

/// Parsed CLI options of `cargo xtask prepush [--full] [--declared <proposal.md>]` (BUILD-068, BUILD-095).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrepushArgs {
    pub full: bool,
    pub declared: Option<PathBuf>,
}

/// Parses `cargo xtask prepush` arguments in any order; refuses unknown or repeated flags (BUILD-068, BUILD-095).
pub fn parse_args(root: &Path, args: &[String]) -> Result<PrepushArgs, String> {
    let mut full = false;
    let mut declared: Option<PathBuf> = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--full" => {
                if full {
                    return Err("prepush: `--full` was given more than once".into());
                }
                full = true;
            }
            "--declared" => {
                if declared.is_some() {
                    return Err("prepush: `--declared` was given more than once".into());
                }
                let Some(path) = it.next() else {
                    return Err("prepush: `--declared` needs a `<proposal.md>` path".into());
                };
                let resolved = root.join(path);
                if !resolved.is_file() {
                    return Err(format!("--declared {}: no such proposal", resolved.display()));
                }
                declared = Some(resolved);
            }
            other => {
                return Err(format!("prepush takes only `--full` and `--declared <proposal.md>`, not `{other}` (args: {args:?})"));
            }
        }
    }
    Ok(PrepushArgs { full, declared })
}

/// Selected `gpu_*` modules for one tier-C package (`planet-render` or `planet`, BUILD-095).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageModules {
    None,
    Some(Vec<String>),
    All,
}

impl PackageModules {
    fn filter_clause(&self, pkg: &str) -> Option<String> {
        match self {
            PackageModules::None => None,
            PackageModules::All => Some(format!("package(={pkg}) and binary(/^gpu_/)")),
            PackageModules::Some(mods) if mods.is_empty() => None,
            PackageModules::Some(mods) => {
                let alts = mods.join("|");
                Some(format!("package(={pkg}) and binary(/^gpu_/) and test(/^({alts})::/)"))
            }
        }
    }

    fn describe(&self, pkg: &str) -> Option<String> {
        match self {
            PackageModules::None => None,
            PackageModules::All => Some(format!("{pkg}: all")),
            PackageModules::Some(mods) if mods.is_empty() => None,
            PackageModules::Some(mods) => Some(format!("{pkg} ({}): {}", mods.len(), mods.join(", "))),
        }
    }
}

/// What tier C runs inside `cargo xtask prepush` (BUILD-095).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GpuScope {
    /// Full workspace tier C (`planet-render::gpu_all` + `planet::gpu_all`).
    Full { reason: String },
    /// Affected packages and `gpu_*` modules plus [`FIXED_GPU_SMOKE`].
    Scoped { render: PackageModules, app: PackageModules },
}

impl GpuScope {
    /// For a scoped run, returns `(packages, nextest -E filter)`; `None` means full workspace tier C.
    pub fn nextest_selection(&self) -> Option<(Vec<String>, String)> {
        let GpuScope::Scoped { render, app } = self else { return None };
        let mut packages = Vec::new();
        let mut clauses = Vec::new();
        if let Some(c) = render.filter_clause("planet-render") {
            packages.push("planet-render".to_string());
            clauses.push(c);
        }
        if let Some(c) = app.filter_clause("planet") {
            packages.push("planet".to_string());
            clauses.push(c);
        }
        if clauses.is_empty() {
            return None;
        }
        let filter = if clauses.len() == 1 {
            clauses.pop().unwrap()
        } else {
            clauses.into_iter().map(|c| format!("({c})")).collect::<Vec<_>>().join(" or ")
        };
        Some((packages, filter))
    }

    /// True when this scope selects `planet::gpu_all` `gpu_window`, which runs `GATE_SMALL_TEST` on `PLANET_ADAPTER=software` (BUILD-016, BUILD-095).
    pub fn includes_gate_small(&self) -> bool {
        match self {
            GpuScope::Full { .. } => true,
            GpuScope::Scoped { app: PackageModules::All, .. } => true,
            GpuScope::Scoped { app: PackageModules::Some(mods), .. } => mods.iter().any(|m| m == "gpu_window"),
            GpuScope::Scoped { app: PackageModules::None, .. } => false,
        }
    }

    /// One-line human summary printed before `test gpu` starts.
    pub fn summary(&self) -> String {
        match self {
            GpuScope::Full { reason } => format!("full tier C ({reason})"),
            GpuScope::Scoped { render, app } => {
                let parts: Vec<String> = [render.describe("planet-render"), app.describe("planet")].into_iter().flatten().collect();
                format!("scoped tier C (BUILD-095; --full for all): {}", parts.join("; "))
            }
        }
    }
}

enum PathGpuEffect {
    Full(String),
    Scoped {
        render: &'static [&'static str],
        app: &'static [&'static str],
        all_render: bool,
        all_app: bool,
        dyn_render: Option<String>,
        dyn_app: Option<String>,
    },
}

fn scoped_static(render: &'static [&'static str], app: &'static [&'static str]) -> PathGpuEffect {
    PathGpuEffect::Scoped { render, app, all_render: false, all_app: false, dyn_render: None, dyn_app: None }
}

/// Maps one golden-producing path to its affected tier-C GPU modules (BUILD-095).
/// Conservative by design: global, core, toolchain, golden or unmapped low-level paths fall back to full tier C.
fn map_golden_path(raw: &str) -> PathGpuEffect {
    let p = raw.replace('\\', "/");
    if p == "Cargo.toml" || p == "Cargo.lock" || p.starts_with(".cargo/") || p.starts_with("tests/goldens/") {
        return PathGpuEffect::Full(format!("global/golden path `{p}`"));
    }
    if p == "crates/render/tests/relief_twin.wgsl" {
        return scoped_static(&["gpu_relief_twin"], &[]);
    }
    if p == "crates/render/src/m2.wgsl" {
        return scoped_static(
            &[
                "gpu_lit",
                "gpu_shading",
                "gpu_material_lit",
                "gpu_ground_look",
                "gpu_ground_pack",
                "gpu_one_material_and_nopop",
                "gpu_debug_views",
                "gpu_overlay",
                "gpu_resize",
            ],
            &[],
        );
    }
    if p.ends_with(".wgsl") {
        return PathGpuEffect::Full(format!("unmapped shader `{p}`"));
    }
    let Some(rest) = p.strip_prefix("crates/") else {
        return PathGpuEffect::Full(format!("unmapped golden path `{p}`"));
    };
    let Some((krate, rel)) = rest.split_once('/') else {
        return PathGpuEffect::Full(format!("crate root path `{p}`"));
    };
    match krate {
        "core" | "world-def" | "testkit" => PathGpuEffect::Full(format!("shared crate `{krate}` (`{p}`)")),
        "render" => map_render_path(rel, &p),
        "app" => map_app_path(rel, &p),
        "frame" => map_frame_path(rel, &p),
        "generators" => map_generators_path(rel, &p),
        "streaming" => map_streaming_path(rel),
        "cache" => map_cache_path(rel, &p),
        _ => PathGpuEffect::Full(format!("unmapped crate `{krate}` (`{p}`)")),
    }
}

fn map_render_path(rel: &str, full_path: &str) -> PathGpuEffect {
    if let Some(test_file) = rel.strip_prefix("tests/") {
        if test_file == "gpu_all.rs" {
            return PathGpuEffect::Scoped { render: &[], app: &[], all_render: true, all_app: false, dyn_render: None, dyn_app: None };
        }
        if let Some(stem) = test_file.strip_suffix(".rs").filter(|s| s.starts_with("gpu_") && !s.contains('/')) {
            return PathGpuEffect::Scoped {
                render: &[],
                app: &[],
                all_render: false,
                all_app: false,
                dyn_render: Some(stem.to_string()),
                dyn_app: None,
            };
        }
        return PathGpuEffect::Full(format!("unmapped render test `{full_path}`"));
    }
    let Some(src) = rel.strip_prefix("src/") else {
        return PathGpuEffect::Full(format!("render crate file `{full_path}`"));
    };
    match src {
        "lib.rs" | "exec.rs" | "graph.rs" | "gate.rs" => PathGpuEffect::Full(format!("core renderer file `{full_path}`")),
        "terrain.rs" => scoped_static(
            &[
                "gpu_terrain",
                "gpu_compact",
                "gpu_compact_blocks",
                "gpu_indirect",
                "gpu_upload_batch",
                "gpu_stitch",
                "gpu_quadrants",
                "gpu_quad_split",
                "gpu_pools",
                "gpu_warmup",
                "gpu_overdraw",
                "gpu_steep_terrain",
                "gpu_shading",
                "gpu_lit",
                "gpu_material_lit",
                "gpu_ground_look",
                "gpu_one_material_and_nopop",
                "gpu_debug_views",
                "gpu_overlay",
                "gpu_preview",
                "gpu_reference",
                "gpu_renderer",
                "gpu_pipelined",
                "gpu_resize",
            ],
            &[],
        ),
        "compact.rs" => scoped_static(
            &[
                "gpu_compact",
                "gpu_compact_blocks",
                "gpu_terrain",
                "gpu_shading",
                "gpu_channel_atlas",
                "gpu_stamps",
                "gpu_stitch",
                "gpu_indirect",
                "gpu_upload_batch",
                "gpu_pools",
                "gpu_warmup",
            ],
            &[],
        ),
        "water.rs" | "water_gpu.rs" => {
            scoped_static(&["gpu_water", "gpu_liquid", "gpu_rivers", "gpu_resize", "gpu_lit", "gpu_shading"], &["gpu_water_coverage"])
        }
        "atmosphere.rs" => scoped_static(&["gpu_atmosphere", "gpu_lit", "gpu_shading", "gpu_resize"], &[]),
        "lit.rs" | "material.rs" | "groundpack.rs" | "ground_probe.rs" => scoped_static(
            &[
                "gpu_lit",
                "gpu_shading",
                "gpu_material_lit",
                "gpu_ground_look",
                "gpu_ground_pack",
                "gpu_one_material_and_nopop",
                "gpu_debug_views",
                "gpu_overlay",
                "gpu_resize",
            ],
            &[],
        ),
        "shadow.rs" | "shadow_path.rs" | "march.rs" | "resolve.rs" | "burn.rs" => scoped_static(
            &["gpu_clipmap", "gpu_march", "gpu_resolve", "gpu_shadow_frame", "gpu_burn", "gpu_ground_look", "gpu_lit", "gpu_instancing"],
            &[],
        ),
        "ui.rs" | "annotate.rs" | "window.rs" => {
            scoped_static(&["gpu_ui", "gpu_window_blit", "gpu_overlay", "gpu_preview", "gpu_resize"], &["gpu_preview_overlay"])
        }
        "overdraw.rs" => scoped_static(&["gpu_overdraw", "gpu_terrain"], &[]),
        "instancing.rs" => scoped_static(&["gpu_instancing"], &["gpu_instancing_bench"]),
        "reference.rs" | "refs.rs" => scoped_static(&["gpu_reference", "gpu_shading", "gpu_terrain"], &[]),
        "gpu_timing.rs" | "shaderdump.rs" => scoped_static(&["gpu_diagnostics", "gpu_renderer", "gpu_lit", "gpu_terrain"], &[]),
        _ => PathGpuEffect::Full(format!("unmapped render source `{full_path}`")),
    }
}

fn map_app_path(rel: &str, full_path: &str) -> PathGpuEffect {
    if let Some(test_file) = rel.strip_prefix("tests/") {
        if test_file == "gpu_all.rs" {
            return PathGpuEffect::Scoped { render: &[], app: &[], all_render: false, all_app: true, dyn_render: None, dyn_app: None };
        }
        if let Some(stem) = test_file.strip_suffix(".rs").filter(|s| s.starts_with("gpu_") && !s.contains('/')) {
            return PathGpuEffect::Scoped {
                render: &[],
                app: &[],
                all_render: false,
                all_app: false,
                dyn_render: None,
                dyn_app: Some(stem.to_string()),
            };
        }
        return PathGpuEffect::Scoped { render: &[], app: &[], all_render: false, all_app: true, dyn_render: None, dyn_app: None };
    }
    let Some(src) = rel.strip_prefix("src/") else {
        // Cargo.toml or other app-only file: CON-02 guarantees `planet-render` never depends on `planet`.
        return PathGpuEffect::Scoped { render: &[], app: &[], all_render: false, all_app: true, dyn_render: None, dyn_app: None };
    };
    let _ = full_path;
    match src {
        "window.rs" | "panels.rs" | "ui.rs" | "editwin.rs" | "regionedit.rs" | "hoverpick.rs" | "worldpreview.rs" | "previewjob.rs"
        | "gate.rs" | "stall.rs" => {
            scoped_static(&[], &["gpu_window", "gpu_preview_overlay", "gpu_edit_pair", "gpu_edit_perf", "gpu_modes"])
        }
        "editperf.rs" | "editscale.rs" | "sweep.rs" => scoped_static(&[], &["gpu_edit_pair", "gpu_edit_perf", "gpu_window"]),
        "flightreplay.rs" | "pathreplay.rs" | "streamperf.rs" | "litperf.rs" | "reserveload.rs" => {
            scoped_static(&[], &["gpu_flight", "gpu_stream_perf", "gpu_lit_stream_flicker", "gpu_still_flicker", "gpu_lit_still_flicker"])
        }
        "envelopeperf.rs" => scoped_static(&[], &["gpu_envelope_perf", "gpu_stream_perf"]),
        "preflightperf.rs" => scoped_static(&[], &["gpu_preflight"]),
        "stills.rs" | "sheet.rs" | "shadowrig.rs" | "lookload.rs" => {
            scoped_static(&[], &["gpu_stills", "gpu_still_flicker", "gpu_lit_still_flicker", "gpu_bench"])
        }
        "materialbench.rs" | "matplan.rs" => scoped_static(&[], &["gpu_bench", "gpu_stills"]),
        "instancingbench.rs" => scoped_static(&[], &["gpu_instancing_bench"]),
        "skeleton.rs" | "pipelined.rs" | "plancheck.rs" | "gpumem.rs" | "prefill.rs" | "atlasplan.rs" => {
            scoped_static(&[], &["gpu_skeleton", "gpu_still_flicker", "gpu_lit_still_flicker", "gpu_lit_stream_flicker", "gpu_modes"])
        }
        "worldfield.rs" | "worldload.rs" | "coupledworld.rs" | "horizonworld.rs" | "horizonstep.rs" | "multiregion.rs"
        | "reproworld.rs" | "fixturebase.rs" | "cameraground.rs" => {
            scoped_static(&[], &["gpu_world_field", "gpu_water_coverage", "gpu_skeleton", "gpu_window"])
        }
        "rivers.rs" | "riverperf.rs" => scoped_static(&[], &["gpu_water_coverage", "gpu_window", "gpu_stills"]),
        _ => PathGpuEffect::Scoped { render: &[], app: &[], all_render: false, all_app: true, dyn_render: None, dyn_app: None },
    }
}

fn map_frame_path(rel: &str, full_path: &str) -> PathGpuEffect {
    let Some(src) = rel.strip_prefix("src/") else {
        return PathGpuEffect::Full(format!("frame crate file `{full_path}`"));
    };
    if src.starts_with("look/atmosphere") {
        return scoped_static(&["gpu_atmosphere", "gpu_lit", "gpu_shading", "gpu_resize"], &[]);
    }
    if src.starts_with("look/water") || src == "water.rs" {
        return scoped_static(&["gpu_water", "gpu_liquid", "gpu_resize", "gpu_lit"], &["gpu_water_coverage"]);
    }
    if src == "look.rs" || src.starts_with("look/") {
        return scoped_static(
            &["gpu_ground_look", "gpu_material_lit", "gpu_lit", "gpu_shading", "gpu_atmosphere", "gpu_water", "gpu_overlay", "gpu_resize"],
            &["gpu_stills", "gpu_bench"],
        );
    }
    match src {
        "river.rs" => scoped_static(&["gpu_rivers", "gpu_water"], &[]),
        "instances.rs" => scoped_static(&["gpu_instancing"], &["gpu_instancing_bench"]),
        "clipmap.rs" | "shadowview.rs" | "sunrecord.rs" => {
            scoped_static(&["gpu_clipmap", "gpu_march", "gpu_resolve", "gpu_shadow_frame", "gpu_ground_look", "gpu_lit"], &[])
        }
        "surface_material.rs" | "material_sets.rs" | "one_material.rs" => scoped_static(
            &["gpu_material_lit", "gpu_one_material_and_nopop", "gpu_ground_look", "gpu_ground_pack", "gpu_lit", "gpu_shading"],
            &["gpu_bench"],
        ),
        "overlay.rs" | "preview.rs" | "scalerefs.rs" | "terrain_text.rs" | "pick.rs" => {
            scoped_static(&["gpu_overlay", "gpu_preview", "gpu_debug_views", "gpu_ui"], &["gpu_preview_overlay", "gpu_edit_pair"])
        }
        "channel_atlas.rs" => scoped_static(&["gpu_channel_atlas", "gpu_compact", "gpu_stamps", "gpu_rivers"], &[]),
        "managed.rs" | "residency.rs" | "prefetch.rs" | "upload.rs" | "pool.rs" | "keytable.rs" | "pipeline.rs" | "reserve.rs"
        | "popcheck.rs" => scoped_static(
            &["gpu_pipelined", "gpu_pools", "gpu_upload_batch", "gpu_warmup", "gpu_compact", "gpu_indirect"],
            &["gpu_skeleton", "gpu_still_flicker", "gpu_lit_still_flicker", "gpu_lit_stream_flicker"],
        ),
        "litscenes.rs" | "scenes.rs" | "viewer.rs" | "repro.rs" | "pathlog.rs" | "regions.rs" => {
            scoped_static(&[], &["gpu_stills", "gpu_stream_perf", "gpu_flight", "gpu_window", "gpu_edit_perf", "gpu_envelope_perf"])
        }
        _ => PathGpuEffect::Full(format!("core frame source `{full_path}`")),
    }
}

fn map_generators_path(rel: &str, full_path: &str) -> PathGpuEffect {
    let Some(src) = rel.strip_prefix("src/") else {
        return PathGpuEffect::Full(format!("generators crate file `{full_path}`"));
    };
    if src.starts_with("local_relief/") || matches!(src, "erosion_relief.rs" | "stamp.rs" | "relief_channels.rs" | "relief_lattice.rs") {
        return scoped_static(
            &[
                "gpu_relief_twin",
                "gpu_terrain",
                "gpu_shading",
                "gpu_lit",
                "gpu_steep_terrain",
                "gpu_stamps",
                "gpu_compact",
                "gpu_compact_blocks",
            ],
            &[],
        );
    }
    if src.ends_with("_preview.rs") || matches!(src, "preview.rs" | "descriptors.rs" | "pipeline_catalog.rs" | "manifest.rs" | "dump.rs") {
        return scoped_static(&["gpu_terrain", "gpu_shading"], &[]);
    }
    match src {
        "water.rs" | "water_halo.rs" | "water_summary.rs" | "ocean.rs" | "lake_flood.rs" | "lake_water.rs" | "wet_floor.rs"
        | "coast.rs" | "shelf.rs" => {
            scoped_static(&["gpu_water", "gpu_liquid", "gpu_rivers", "gpu_terrain", "gpu_shading"], &["gpu_water_coverage"])
        }
        "surface_material.rs" => {
            scoped_static(&["gpu_material_lit", "gpu_one_material_and_nopop", "gpu_ground_look", "gpu_shading", "gpu_lit"], &["gpu_bench"])
        }
        "horizon.rs" | "horizon_lookup.rs" | "coarsehorizon.rs" => {
            scoped_static(&["gpu_clipmap", "gpu_march", "gpu_resolve", "gpu_shadow_frame", "gpu_ground_look", "gpu_lit"], &["gpu_stills"])
        }
        "channel_atlas.rs" | "channels.rs" => scoped_static(&["gpu_channel_atlas", "gpu_rivers", "gpu_stamps", "gpu_compact"], &[]),
        _ => PathGpuEffect::Full(format!("core generator source `{full_path}`")),
    }
}

fn map_streaming_path(rel: &str) -> PathGpuEffect {
    let Some(src) = rel.strip_prefix("src/") else {
        return PathGpuEffect::Full(format!("streaming crate file `crates/streaming/{rel}`"));
    };
    match src {
        "horizonjobs.rs" => scoped_static(&["gpu_clipmap", "gpu_shadow_frame", "gpu_lit"], &["gpu_stills", "gpu_window", "gpu_edit_perf"]),
        "budget.rs" | "jobs.rs" | "layer.rs" | "manager.rs" | "priority.rs" | "queue.rs" | "shares.rs" | "slots.rs" | "topology.rs"
        | "lib.rs" => scoped_static(
            &["gpu_pipelined", "gpu_pools", "gpu_upload_batch", "gpu_warmup", "gpu_compact"],
            &[
                "gpu_skeleton",
                "gpu_still_flicker",
                "gpu_lit_still_flicker",
                "gpu_lit_stream_flicker",
                "gpu_stream_perf",
                "gpu_envelope_perf",
                "gpu_edit_perf",
                "gpu_window",
            ],
        ),
        _ => PathGpuEffect::Full(format!("unmapped streaming source `crates/streaming/{rel}`")),
    }
}

fn map_cache_path(rel: &str, full_path: &str) -> PathGpuEffect {
    let Some(src) = rel.strip_prefix("src/") else {
        return PathGpuEffect::Full(format!("cache crate file `{full_path}`"));
    };
    match src {
        "river_gate.rs"
        | "river_gate_graph.rs"
        | "river_read.rs"
        | "river_suite.rs"
        | "graph_feed.rs"
        | "graph_store.rs"
        | "stage_sheet.rs"
        | "look_sheet.rs"
        | "look_compare.rs"
        | "transect_sheet.rs"
        | "window_draw.rs"
        | "metric_calibration.rs"
        | "window_reads.rs" => scoped_static(&["gpu_rivers", "gpu_terrain", "gpu_shading"], &[]),
        "horizon_store.rs" => scoped_static(&["gpu_clipmap", "gpu_shadow_frame", "gpu_lit"], &["gpu_stills", "gpu_window"]),
        "channel_atlas.rs" | "commit_channels.rs" | "tile_channels.rs" => {
            scoped_static(&["gpu_channel_atlas", "gpu_compact", "gpu_rivers", "gpu_stamps"], &[])
        }
        "relief_store.rs" => scoped_static(&["gpu_relief_twin", "gpu_terrain", "gpu_shading", "gpu_lit"], &[]),
        "lake_holes.rs" | "lake_read.rs" | "lake_rims.rs" | "basin_reads.rs" | "basin_table.rs" => {
            scoped_static(&["gpu_water", "gpu_liquid", "gpu_rivers"], &["gpu_water_coverage"])
        }
        _ => PathGpuEffect::Full(format!("core cache source `{full_path}`")),
    }
}

/// Computes which tier-C GPU tests `prepush` runs for `changed` (BUILD-095).
pub fn gpu_scope(changed: &[String], full: bool, declared: bool) -> GpuScope {
    if full {
        return GpuScope::Full { reason: "--full".into() };
    }
    if declared {
        return GpuScope::Full { reason: "--declared (every declared golden candidate must run)".into() };
    }
    if let Some(cfg) = changed.iter().find(|p| p.replace('\\', "/").starts_with(".config/")) {
        return GpuScope::Full { reason: format!("global/nextest config `{cfg}`") };
    }
    let triggers = golden_triggers(changed);
    if triggers.is_empty() {
        return GpuScope::Full { reason: "no golden trigger".into() };
    }
    let mut render_set: BTreeSet<String> = FIXED_GPU_SMOKE.iter().map(|s| (*s).to_string()).collect();
    let mut app_set: BTreeSet<String> = BTreeSet::new();
    let mut all_render = false;
    let mut all_app = false;
    for path in triggers {
        match map_golden_path(path) {
            PathGpuEffect::Full(reason) => return GpuScope::Full { reason },
            PathGpuEffect::Scoped { render, app, all_render: ar, all_app: aa, dyn_render, dyn_app } => {
                all_render |= ar;
                all_app |= aa;
                render_set.extend(render.iter().map(|s| (*s).to_string()));
                app_set.extend(app.iter().map(|s| (*s).to_string()));
                if let Some(m) = dyn_render {
                    render_set.insert(m);
                }
                if let Some(m) = dyn_app {
                    app_set.insert(m);
                }
            }
        }
        if all_render && all_app {
            return GpuScope::Full { reason: "both GPU packages selected in full".into() };
        }
    }
    let render = if all_render { PackageModules::All } else { PackageModules::Some(render_set.into_iter().collect()) };
    let app = if all_app {
        PackageModules::All
    } else if app_set.is_empty() {
        PackageModules::None
    } else {
        PackageModules::Some(app_set.into_iter().collect())
    };
    GpuScope::Scoped { render, app }
}

/// The steps `prepush` runs for a diff, in order (BUILD-016, BUILD-021): `spec-lint` alone when no changed path is a crate path, else
/// `check` and `test fast`; `test gpu` after them when a golden-producing path changed (or `--full`, BUILD-095).
/// Whether a pre-push run of `changed` needs a heavy slot (BUILD-080, BUILD-096): a plan of spec-lint alone (a docs-only diff, no K7 file, no `--full`) runs in seconds and takes none.
#[cfg(test)]
pub fn needs_slot(changed: &[String]) -> bool {
    needs_slot_for(changed, false)
}

/// Whether a pre-push run of `changed` (with `--full`) needs the exclusive heavy lock (BUILD-080, BUILD-095, BUILD-096).
pub fn needs_slot_for(changed: &[String], full: bool) -> bool {
    full || plan_steps_for(changed, full).iter().any(|s| !s.ends_with("spec-lint"))
        || changed.iter().any(|p| crate::k7layout::touches_k7(p))
}

#[cfg(test)]
pub fn plan_steps(changed: &[String]) -> Vec<&'static str> {
    plan_steps_for(changed, false)
}

pub fn plan_steps_for(changed: &[String], full: bool) -> Vec<&'static str> {
    plan_steps_for_with_declared(changed, full, false)
}

/// Planned `prepush` steps accounting for `--full`, `--declared`, and `gate --small` deduplication when `test gpu`
/// already selects `gpu_window` on `PLANET_ADAPTER=software` (BUILD-016, BUILD-095).
pub fn plan_steps_for_with_declared(changed: &[String], full: bool, declared: bool) -> Vec<&'static str> {
    let mut steps = vec!["merged spec-lint"];
    steps.extend(if no_crate_changed(changed) { vec!["spec-lint"] } else { vec!["check", "test fast"] });
    let with_gpu = full || !golden_triggers(changed).is_empty();
    if with_gpu {
        steps.push("test gpu");
    }
    let touches_g = changed.iter().any(|p| touches_gate(p));
    let gpu_covers_gate = with_gpu && gpu_scope(changed, full, declared).includes_gate_small();
    if touches_g && !gpu_covers_gate {
        steps.push("gate --small");
    }
    steps
}

/// True when `prepush` omitted `gate --small` from the static plan expecting `test gpu` to pass `GATE_SMALL_TEST`,
/// but `test gpu` did not confirm that test passed (for example it passed via `BUILD-056` after that test aborted,
/// or no log was readable), so `gate --small` must still run (BUILD-016).
pub fn needs_gate_small_fallback(touches_gate: bool, gpu_covered_in_plan: bool, gate_small_passed_in_gpu: bool) -> bool {
    touches_gate && gpu_covered_in_plan && !gate_small_passed_in_gpu
}

/// The paths a pre-push run would not check what the push sends (BUILD-037): from `git status --porcelain --untracked-files=all`, every tracked file that differs from HEAD (staged
/// or not) and every untracked file under `crates/` or `xtask/`. The checks read the working tree and the push sends the commit, so these would be checked and not pushed (or pushed
/// without having been checked).
pub fn uncommitted(porcelain: &str) -> Vec<String> {
    porcelain
        .lines()
        .filter(|l| l.len() > 3)
        .filter_map(|l| {
            let (status, rest) = l.split_at(2);
            let path = rest.trim_start();
            // A rename is `old -> new`: the new path is the one in the tree.
            let path = path.rsplit(" -> ").next().unwrap_or(path).trim_matches('"').replace('\\', "/");
            let untracked = status == "??";
            let in_code = path.starts_with("crates/") || path.starts_with("xtask/");
            (!untracked || in_code).then_some(path)
        })
        .collect()
}

/// Refuses a working tree that differs from HEAD (BUILD-037), naming the paths.
pub fn require_committed(root: &Path) -> Res {
    let out = capture(root, "git", &["status", "--porcelain", "--untracked-files=all"])?;
    let dirty = uncommitted(&out);
    if dirty.is_empty() {
        return Ok(());
    }
    let shown: Vec<&str> = dirty.iter().map(String::as_str).take(8).collect();
    Err(format!(
        "prepush checks the working tree but the push sends the commit, and {} path(s) differ from HEAD (e.g. {}{}): commit or stash them, then run prepush again",
        dirty.len(),
        shown.join(", "),
        if dirty.len() > shown.len() { ", ..." } else { "" }
    ))
}

/// The pre-push run with `--declared` (BUILD-068) and `--full` (BUILD-095).
pub fn run_with(root: &Path, declared: Option<&Path>, full: bool) -> Res {
    require_committed(root)?;
    crate::worktrees::warn_if_crowded(root);
    let changed = testcmd::changed_paths(root);
    let triggers = golden_triggers(&changed);
    let with_gpu = full || !triggers.is_empty();
    let scope = gpu_scope(&changed, full, declared.is_some());
    if with_gpu {
        if triggers.is_empty() {
            eprintln!("prepush: test gpu is part of the run ({})", scope.summary());
        } else {
            let shown: Vec<&str> = triggers.iter().copied().take(3).collect();
            eprintln!(
                "prepush: test gpu is part of the run ({} golden-producing path(s), e.g. {}); {}",
                triggers.len(),
                shown.join(", "),
                scope.summary()
            );
        }
    } else {
        eprintln!("prepush: no golden-producing path changed, so test gpu is skipped");
    }
    let mut steps: Vec<Step> = Vec::new();
    let touches_g = changed.iter().any(|p| touches_gate(p));
    let gpu_covers_gate = with_gpu && scope.includes_gate_small();
    let mut gate_small_passed_in_gpu = false;
    for name in plan_steps_for_with_declared(&changed, full, declared.is_some()) {
        eprintln!("prepush: {name} ...");
        let started = Instant::now();
        let result = match name {
            "merged spec-lint" => merged_spec_lint(root),
            "spec-lint" => {
                eprintln!("prepush: no crate path changed, so check and test fast are skipped; spec-lint runs");
                crate::speclint::run(root)
            }
            "check" => testcmd::check(root),
            "test fast" => testcmd::test(root, &["fast".to_string()]),
            "gate --small" => crate::gate::run_small(root),
            _ => match crate::knowntierc::gpu_step(root, declared, &scope) {
                Ok(outcome) => {
                    gate_small_passed_in_gpu = outcome.gate_small_passed;
                    Ok(())
                }
                Err(e) => Err(e),
            },
        };
        steps.push(Step { name: name.to_string(), secs: started.elapsed().as_secs_f64(), ok: result.is_ok() });
        if let Err(e) = result {
            eprintln!("{}", verdict_line(&steps, false));
            return Err(e);
        }
    }
    if touches_g && gpu_covers_gate {
        if needs_gate_small_fallback(touches_g, gpu_covers_gate, gate_small_passed_in_gpu) {
            eprintln!("prepush: gate --small ... (not confirmed passed in test gpu)");
            let started = Instant::now();
            let result = crate::gate::run_small(root);
            steps.push(Step { name: "gate --small".to_string(), secs: started.elapsed().as_secs_f64(), ok: result.is_ok() });
            if let Err(e) = result {
                eprintln!("{}", verdict_line(&steps, false));
                return Err(e);
            }
        } else {
            eprintln!(
                "prepush: gate --small skipped ({} already passed on software adapter in test gpu)",
                crate::knowntierc::GATE_SMALL_TEST
            );
        }
    }
    if changed.iter().any(|p| crate::k7layout::touches_k7(p)) {
        eprintln!("prepush: a K7 file changed, so the layout report runs (BUILD-052; the PR body carries its lines)");
        crate::k7layout::run(root, &[])?;
    }
    eprintln!("{}", verdict_line(&steps, !with_gpu));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    // spec: BUILD-016
    // spec: BUILD-021
    // spec: BUILD-022
    // spec: TEST-063
    #[test]
    fn the_plan_of_a_diff_is_spec_lint_alone_for_docs_and_the_gpu_tier_follows_a_golden_path() {
        assert_eq!(plan_steps(&paths(&["docs/status.md"])), ["merged spec-lint", "spec-lint"]);
        assert_eq!(
            plan_steps(&paths(&["docs/status.md", "crates/editor/src/lib.rs"])),
            ["merged spec-lint", "check", "test fast", "gate --small"]
        );
        assert_eq!(
            plan_steps(&paths(&["crates/render/src/terrain.rs"])),
            ["merged spec-lint", "check", "test fast", "test gpu", "gate --small"]
        );
        assert_eq!(
            plan_steps(&paths(&["spikes/x/shader.wgsl", "docs/a.md"])),
            ["merged spec-lint", "spec-lint", "test gpu"],
            "a golden path outside the crates"
        );
        assert!(
            touches_gate("crates/streaming/src/chunks.rs")
                && touches_gate("crates/render/src/x.wgsl")
                && !touches_gate("docs/status.md")
                && !touches_gate("crates/core/src/lib.rs")
        );
        assert_eq!(plan_steps(&[]), ["merged spec-lint", "check", "test fast"], "nothing changed is the whole workspace");

        // The tree id git prints first (BUILD-022); anything else is not one.
        let id = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(tree_id(&format!("{id}\n\nAuto-merging x\n")).as_deref(), Some(id));
        assert_eq!(tree_id(&format!("{id}{id}\n")).as_deref(), None, "80 digits");
        assert_eq!(tree_id("CONFLICT (content): Merge conflict in x\n"), None);
        assert_eq!(tree_id(""), None);
    }

    // spec: BUILD-037
    #[test]
    fn a_tree_that_differs_from_head_is_named_and_a_clean_one_and_untracked_notes_are_not() {
        assert!(uncommitted("").is_empty(), "a clean tree");
        // Tracked changes count anywhere, staged or not; renames name the new path.
        assert_eq!(
            uncommitted(
                " M crates/app/src/lib.rs
M  docs/status.md
A  xtask/src/new.rs
 D CLAUDE.md
R  a.md -> docs/b.md
"
            ),
            ["crates/app/src/lib.rs", "docs/status.md", "xtask/src/new.rs", "CLAUDE.md", "docs/b.md"]
        );
        // Untracked files count only under crates/ and xtask/ (a scratch note elsewhere is not checked or pushed by prepush).
        assert_eq!(
            uncommitted(
                "?? crates/app/examples/x.rs
?? xtask/src/y.rs
?? notes.md
?? target/review/a.png
?? docs/tmp.md
"
            ),
            ["crates/app/examples/x.rs", "xtask/src/y.rs"]
        );
        // The message names the count and the first paths; a real repository is read through git.
        let dir = std::env::temp_dir().join(format!("planet-prepush-clean-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("crates")).unwrap();
        let git = |args: &[&str]| capture(&dir, "git", args).unwrap();
        git(&["init", "--quiet"]);
        git(&["config", "user.email", "t@example.com"]);
        git(&["config", "user.name", "t"]);
        std::fs::write(dir.join("a.txt"), "1").unwrap();
        git(&["add", "."]);
        git(&["commit", "--quiet", "-m", "x"]);
        assert!(require_committed(&dir).is_ok(), "a committed tree passes");
        std::fs::write(dir.join("a.txt"), "2").unwrap();
        std::fs::write(dir.join("crates/new.rs"), "x").unwrap();
        let e = require_committed(&dir).unwrap_err();
        assert!(e.contains("2 path(s)") && e.contains("a.txt") && e.contains("crates/new.rs") && e.contains("commit or stash"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // spec: BUILD-016
    #[test]
    fn a_change_to_the_renderer_or_what_it_draws_from_needs_the_gpu_tier() {
        for p in [
            "crates/render/src/terrain.rs",
            "crates/render/tests/gpu_water.rs",
            "crates/frame/src/look/water.rs",
            "crates/generators/src/height.rs",
            "crates/core/src/vec3.rs",
            "crates/app/src/window.rs",
            "crates/render\\src\\ui.rs",
            "crates/render/src/terrain.wgsl",
            "tests/goldens/software/lit_orbit.png",
            "Cargo.lock",
            ".cargo/config.toml",
        ] {
            assert!(touches_goldens(p), "{p}");
        }
    }

    // spec: BUILD-016
    #[test]
    fn an_example_a_bench_and_a_test_other_than_the_gpu_tiers_do_not_need_the_gpu_tier() {
        for p in [
            "crates/app/examples/long_flight_path.rs",
            "crates/cache/examples/bake_regions.rs",
            "crates/render/benches/draw.rs",
            "crates/generators/tests/runtime_layer.rs",
            "crates/frame/tests/lookfile.rs",
            "crates/frame/tests/data/look_v6_patch.toml",
            r"crates\app\examples\terrain_score.rs",
        ] {
            assert!(!touches_goldens(p), "{p}");
        }
        // The GPU tier's own test files, the library code beside the examples, and a file named like a directory still count.
        for p in [
            "crates/render/tests/gpu_shading.rs",
            "crates/app/tests/gpu_stills.rs",
            "crates/app/src/window.rs",
            "crates/app/src/examples.rs",
            "crates/frame/src/look.rs",
        ] {
            assert!(touches_goldens(p), "{p}");
        }
        // The one-option change of an app example (explorer's #1165) selects no GPU step.
        assert_eq!(plan_steps(&paths(&["crates/cache/examples/bake_regions.rs"])), ["merged spec-lint", "check", "test fast"]);
    }

    // spec: BUILD-016, BUILD-095
    #[test]
    fn gate_small_is_deduped_only_when_test_gpu_covers_gpu_window_and_confirms_it_passed() {
        // App window/panels diff runs `gpu_window` in scoped `test gpu`: `gate --small` is covered in the step plan.
        assert_eq!(plan_steps(&paths(&["crates/app/src/window.rs"])), ["merged spec-lint", "check", "test fast", "test gpu"]);
        assert_eq!(plan_steps(&paths(&["crates/app/src/panels.rs"])), ["merged spec-lint", "check", "test fast", "test gpu"]);
        // Full-fallback diff (`crates/render/src/lib.rs`) and `--full` / `--declared` also run `gpu_window` in `test gpu`.
        assert_eq!(plan_steps(&paths(&["crates/render/src/lib.rs"])), ["merged spec-lint", "check", "test fast", "test gpu"]);
        assert_eq!(plan_steps_for(&paths(&["crates/render/src/terrain.rs"]), true), ["merged spec-lint", "check", "test fast", "test gpu"]);
        assert_eq!(
            plan_steps_for_with_declared(&paths(&["crates/render/src/terrain.rs"]), false, true),
            ["merged spec-lint", "check", "test fast", "test gpu"]
        );
        // Render terrain-only diff does NOT run `gpu_window` in scoped `test gpu`: `gate --small` stays in the plan.
        assert_eq!(
            plan_steps(&paths(&["crates/render/src/terrain.rs"])),
            ["merged spec-lint", "check", "test fast", "test gpu", "gate --small"]
        );
        // Editor-only diff skips `test gpu`: `gate --small` stays in the plan.
        assert_eq!(plan_steps(&paths(&["crates/editor/src/lib.rs"])), ["merged spec-lint", "check", "test fast", "gate --small"]);
        // Runtime fallback: if `test gpu` did not confirm `GATE_SMALL_TEST` passed (e.g. aborted under known-tier-c), run `gate --small`.
        assert!(!needs_gate_small_fallback(true, true, true));
        assert!(needs_gate_small_fallback(true, true, false));
        assert!(!needs_gate_small_fallback(false, true, false));
        assert!(!needs_gate_small_fallback(true, false, false));
    }

    // spec: BUILD-016
    #[test]
    fn docs_specs_the_editor_perf_and_xtask_do_not() {
        for p in [
            "docs/log.d/2026-10-19-x.md",
            "openspec/specs/viewer/spec.md",
            "CLAUDE.md",
            ".github/workflows/ci.yml",
            "crates/editor/src/lib.rs",
            "crates/perf/src/calibration.rs",
            "xtask/src/prepush.rs",
            "crates/renderer-notes/readme.md",
        ] {
            assert!(!touches_goldens(p), "{p}");
        }
    }

    // spec: BUILD-016
    #[test]
    fn the_triggers_are_the_golden_paths_among_the_changed_ones_in_order() {
        let changed = paths(&["docs/status.md", "crates/frame/src/pick.rs", "xtask/src/main.rs", "crates/render/src/ui.rs"]);
        assert_eq!(golden_triggers(&changed), ["crates/frame/src/pick.rs", "crates/render/src/ui.rs"]);
        assert!(golden_triggers(&paths(&["docs/status.md", "xtask/src/main.rs"])).is_empty());
        assert!(golden_triggers(&[]).is_empty());
    }

    // spec: BUILD-021
    #[test]
    fn a_diff_with_no_crate_path_runs_only_spec_lint_and_nothing_at_all_is_the_whole_workspace() {
        assert!(no_crate_changed(&paths(&["docs/status.md", "openspec/specs/viewer/spec.md", "spikes/x/results/a.md"])));
        assert!(
            !no_crate_changed(&paths(&["tests/goldens/software/a.png"])),
            "goldens are read by the xtask checks, and test gpu runs too"
        );
        assert!(!no_crate_changed(&paths(&["openspec/changes/x/tasks.md"])), "the unarchived-change check reads it");
        assert!(!no_crate_changed(&paths(&["docs/status.md", "crates/frame/src/a.rs"])));
        assert!(!no_crate_changed(&paths(&["Cargo.lock"])));
        assert!(!no_crate_changed(&paths(&["xtask/src/main.rs"])));
        assert!(!no_crate_changed(&paths(&[".github/workflows/ci.yml"])));
        assert!(!no_crate_changed(&[]), "nothing changed is the whole workspace (BUILD-003)");
    }

    // spec: BUILD-016
    #[test]
    fn the_verdict_is_one_line_with_each_steps_time_and_names_the_failed_step() {
        let ok = |n: &str, s: f64| Step { name: n.into(), secs: s, ok: true };
        let line = verdict_line(&[ok("check", 20.0), ok("test fast", 31.0)], true);
        assert_eq!(line, "prepush OK in 51 s: check ok 20 s, test fast ok 31 s; test gpu skipped (no golden-producing path changed)");
        assert!(!line.contains('\n'));
        let bad = verdict_line(&[ok("check", 20.0), Step { name: "test fast".into(), secs: 9.0, ok: false }], false);
        assert_eq!(bad, "prepush FAILED at test fast after 29 s: check ok 20 s, test fast FAILED 9 s");
    }

    // spec: BUILD-080, BUILD-096, TEST-250
    #[test]
    fn a_docs_only_prepush_needs_no_heavy_slot_and_any_crate_or_k7_path_does() {
        assert!(!needs_slot(&paths(&["docs/status.md", "openspec/specs/build-tooling/spec.md", "spikes/x/results/results.md"])));
        assert!(needs_slot(&paths(&["docs/status.md", "xtask/src/heavy.rs"])));
        assert!(needs_slot(&paths(&["crates/generators/src/bake/k7.rs"])));
        // `--full` adds `test gpu`, so even a docs-only diff takes the exclusive heavy lock (BUILD-095, BUILD-096).
        assert!(needs_slot_for(&paths(&["docs/status.md"]), true));
        assert_eq!(plan_steps_for(&paths(&["docs/status.md"]), true), ["merged spec-lint", "spec-lint", "test gpu"]);
    }

    // spec: BUILD-095, BUILD-068, TEST-250
    #[test]
    fn prepush_flags_accept_full_and_declared_in_any_order_and_refuse_unknown_or_duplicates() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        assert_eq!(parse_args(root, &[]).unwrap(), PrepushArgs { full: false, declared: None });
        assert_eq!(parse_args(root, &paths(&["--full"])).unwrap(), PrepushArgs { full: true, declared: None });
        let parsed = parse_args(root, &paths(&["--declared", "Cargo.toml"])).unwrap();
        assert!(!parsed.full && parsed.declared == Some(root.join("Cargo.toml")));
        let both_a = parse_args(root, &paths(&["--full", "--declared", "Cargo.toml"])).unwrap();
        let both_b = parse_args(root, &paths(&["--declared", "Cargo.toml", "--full"])).unwrap();
        assert_eq!(both_a, both_b);
        assert!(both_a.full && both_a.declared.is_some());
        assert!(parse_args(root, &paths(&["--full", "--full"])).unwrap_err().contains("more than once"));
        assert!(parse_args(root, &paths(&["--declared"])).unwrap_err().contains("needs a `<proposal.md>`"));
        assert!(parse_args(root, &paths(&["--declared", "does/not/exist.md"])).unwrap_err().contains("no such proposal"));
        assert!(parse_args(root, &paths(&["--declared", "Cargo.toml", "--declared", "Cargo.toml"]))
            .unwrap_err()
            .contains("more than once"));
        assert!(parse_args(root, &paths(&["--bogus"])).unwrap_err().contains("--bogus"));
    }

    // spec: BUILD-095, TEST-250
    #[test]
    fn gpu_scope_maps_affected_modules_with_fixed_smoke_and_falls_back_conservatively() {
        // Render terrain diff: planet-render only (no planet::gpu_all!), includes terrain/shading/lit + fixed smoke, excludes unrelated water/atmosphere/rivers.
        let terrain = gpu_scope(&paths(&["crates/render/src/terrain.rs"]), false, false);
        let (pkgs, filter) = terrain.nextest_selection().expect("render terrain diff is scoped");
        assert_eq!(pkgs, ["planet-render"], "planet::gpu_all is not compiled or run for render terrain.rs");
        for smoke in FIXED_GPU_SMOKE {
            assert!(filter.contains(smoke), "missing fixed smoke {smoke}: {filter}");
        }
        for want in ["gpu_terrain", "gpu_shading", "gpu_lit", "gpu_compact", "gpu_indirect", "gpu_resize"] {
            assert!(filter.contains(want), "missing affected module {want}: {filter}");
        }
        for skip in ["gpu_water", "gpu_atmosphere", "gpu_rivers", "gpu_relief_twin", "gpu_window"] {
            assert!(!filter.contains(skip), "unrelated module {skip} should be skipped: {filter}");
        }

        // App window/panels diff: planet::gpu_all window/edit subset + render fixed smoke only.
        let app_ui = gpu_scope(&paths(&["crates/app/src/panels.rs"]), false, false);
        let (pkgs, filter) = app_ui.nextest_selection().expect("app panels diff is scoped");
        assert_eq!(pkgs, ["planet-render", "planet"]);
        assert!(filter.contains("package(=planet) and binary(/^gpu_/) and test(/^(") && filter.contains("gpu_window"));
        assert!(!filter.contains("gpu_stills") && !filter.contains("gpu_stream_perf"));

        // Direct GPU test and shader edits select just that module + fixed smoke.
        let twin = gpu_scope(&paths(&["crates/render/tests/relief_twin.wgsl"]), false, false);
        let (pkgs, filter) = twin.nextest_selection().expect("relief_twin.wgsl is scoped");
        assert_eq!(pkgs, ["planet-render"]);
        assert!(filter.contains("gpu_relief_twin") && filter.contains("gpu_hello_triangle"));

        let direct_app = gpu_scope(&paths(&["crates/app/tests/gpu_preflight.rs"]), false, false);
        let (pkgs, filter) = direct_app.nextest_selection().expect("gpu_preflight.rs is scoped");
        assert_eq!(pkgs, ["planet-render", "planet"]);
        assert!(filter.contains("package(=planet) and binary(/^gpu_/) and test(/^(gpu_preflight)::/)"));

        // Generator local_relief, frame water, streaming horizonjobs and cache river_gate are all scoped.
        assert!(gpu_scope(&paths(&["crates/generators/src/local_relief/mod.rs"]), false, false).nextest_selection().is_some());
        let fw = gpu_scope(&paths(&["crates/frame/src/look/water.rs"]), false, false).nextest_selection().unwrap();
        assert_eq!(fw.0, ["planet-render", "planet"]);
        assert!(fw.1.contains("gpu_water") && fw.1.contains("gpu_water_coverage"));
        assert!(gpu_scope(&paths(&["crates/streaming/src/horizonjobs.rs"]), false, false).nextest_selection().is_some());
        assert!(gpu_scope(&paths(&["crates/cache/src/river_gate.rs"]), false, false).nextest_selection().is_some());

        // `.config/` paired with a scoped golden path (or alone) falls back to full tier C (BUILD-095) without altering BUILD-016.
        assert!(gpu_scope(&paths(&[".config/nextest.toml"]), false, false).nextest_selection().is_none());
        assert!(gpu_scope(&paths(&[".config/nextest.toml", "crates/render/src/terrain.rs"]), false, false).nextest_selection().is_none());
        assert!(gpu_scope(&paths(&[r".config\nextest.toml", "crates/render/src/terrain.rs"]), false, false).nextest_selection().is_none());

        // Full fallback: `--full`, `--declared`, global/toolchain/golden/core/world-def/testkit/orchestrator/unmapped files.
        assert!(gpu_scope(&paths(&["crates/render/src/terrain.rs"]), true, false).nextest_selection().is_none());
        assert!(gpu_scope(&paths(&["crates/render/src/terrain.rs"]), false, true).nextest_selection().is_none());
        for p in [
            "Cargo.toml",
            "Cargo.lock",
            ".cargo/config.toml",
            "tests/goldens/software/lit_orbit.png",
            "crates/core/src/vec3.rs",
            "crates/world-def/src/lib.rs",
            "crates/testkit/src/lib.rs",
            "crates/render/src/lib.rs",
            "crates/render/src/exec.rs",
            "crates/render/src/unknown_new_pass.rs",
            "crates/generators/src/height.rs",
            "spikes/x/custom.wgsl",
        ] {
            assert!(gpu_scope(&paths(&[p]), false, false).nextest_selection().is_none(), "{p} must fall back to full tier C");
        }
    }

    // spec: BUILD-095, TEST-250
    #[test]
    fn every_mapped_gpu_module_exists_in_its_gpu_all_aggregator() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let parse_mods = |rel: &str| -> BTreeSet<String> {
            let text = std::fs::read_to_string(root.join(rel)).expect(rel);
            text.lines().filter_map(|l| l.trim().strip_prefix("mod ")?.strip_suffix(';').map(str::to_string)).collect()
        };
        let render_mods = parse_mods("crates/render/tests/gpu_all.rs");
        let app_mods = parse_mods("crates/app/tests/gpu_all.rs");

        for smoke in FIXED_GPU_SMOKE {
            assert!(render_mods.contains(smoke), "FIXED_GPU_SMOKE `{smoke}` missing from crates/render/tests/gpu_all.rs");
        }

        // Probe every mapped representative path across all crates and verify every returned module exists in its aggregator.
        let sample_paths = [
            "crates/render/tests/relief_twin.wgsl",
            "crates/render/src/m2.wgsl",
            "crates/render/src/terrain.rs",
            "crates/render/src/compact.rs",
            "crates/render/src/water.rs",
            "crates/render/src/atmosphere.rs",
            "crates/render/src/lit.rs",
            "crates/render/src/shadow.rs",
            "crates/render/src/ui.rs",
            "crates/render/src/overdraw.rs",
            "crates/render/src/instancing.rs",
            "crates/render/src/reference.rs",
            "crates/render/src/gpu_timing.rs",
            "crates/app/src/window.rs",
            "crates/app/src/editperf.rs",
            "crates/app/src/flightreplay.rs",
            "crates/app/src/envelopeperf.rs",
            "crates/app/src/preflightperf.rs",
            "crates/app/src/stills.rs",
            "crates/app/src/materialbench.rs",
            "crates/app/src/instancingbench.rs",
            "crates/app/src/skeleton.rs",
            "crates/app/src/worldfield.rs",
            "crates/app/src/rivers.rs",
            "crates/frame/src/look/atmosphere.rs",
            "crates/frame/src/look/water.rs",
            "crates/frame/src/look.rs",
            "crates/frame/src/river.rs",
            "crates/frame/src/instances.rs",
            "crates/frame/src/clipmap.rs",
            "crates/frame/src/surface_material.rs",
            "crates/frame/src/overlay.rs",
            "crates/frame/src/channel_atlas.rs",
            "crates/frame/src/managed.rs",
            "crates/frame/src/litscenes.rs",
            "crates/generators/src/local_relief/mod.rs",
            "crates/generators/src/preview.rs",
            "crates/generators/src/water.rs",
            "crates/generators/src/surface_material.rs",
            "crates/generators/src/horizon.rs",
            "crates/generators/src/channel_atlas.rs",
            "crates/streaming/src/horizonjobs.rs",
            "crates/streaming/src/manager.rs",
            "crates/cache/src/river_gate.rs",
            "crates/cache/src/horizon_store.rs",
            "crates/cache/src/channel_atlas.rs",
            "crates/cache/src/relief_store.rs",
            "crates/cache/src/lake_holes.rs",
        ];
        for p in sample_paths {
            match gpu_scope(&paths(&[p]), false, false) {
                GpuScope::Scoped { render, app } => {
                    if let PackageModules::Some(ms) = render {
                        for m in ms {
                            assert!(render_mods.contains(&m), "{p}: unknown planet-render GPU module `{m}`");
                        }
                    }
                    if let PackageModules::Some(ms) = app {
                        for m in ms {
                            assert!(app_mods.contains(&m), "{p}: unknown planet GPU module `{m}`");
                        }
                    }
                }
                GpuScope::Full { reason } => panic!("{p} should have a scoped mapping, got Full({reason})"),
            }
        }
    }
}
