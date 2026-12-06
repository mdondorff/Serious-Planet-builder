//! `cargo xtask prepush`: what to run before pushing a PR branch while waiting is cheap (BUILD-016).
//!
//! The steps, in order, stopping at the first failure: `check` (fmt, clippy, layering), `test fast`, and `test gpu` (tier C on the
//! software adapter) when the branch's diff against `origin/main` touches a crate or file that produces goldens. It prints each
//! step's time and one verdict line. Lavapipe-only golden differences stay CI's job.

use crate::testcmd;
use crate::util::capture;
use std::path::Path;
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

/// The steps `prepush` runs for a diff, in order (BUILD-016, BUILD-021): `spec-lint` alone when no changed path is a crate path, else
/// `check` and `test fast`; `test gpu` after them when a golden-producing path changed.
/// Whether a pre-push run of `changed` needs a heavy slot (BUILD-080): a plan of spec-lint alone (a docs-only diff, no K7 file) runs in seconds and takes none.
pub fn needs_slot(changed: &[String]) -> bool {
    plan_steps(changed).iter().any(|s| !s.ends_with("spec-lint")) || changed.iter().any(|p| crate::k7layout::touches_k7(p))
}

pub fn plan_steps(changed: &[String]) -> Vec<&'static str> {
    let mut steps = vec!["merged spec-lint"];
    steps.extend(if no_crate_changed(changed) { vec!["spec-lint"] } else { vec!["check", "test fast"] });
    if !golden_triggers(changed).is_empty() {
        steps.push("test gpu");
    }
    if changed.iter().any(|p| touches_gate(p)) {
        steps.push("gate --small");
    }
    steps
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

/// The pre-push run; `declared` is the proposal of `--declared` (BUILD-068): tier C then passes on its declared golden changes too.
pub fn run(root: &Path, declared: Option<&Path>) -> Res {
    require_committed(root)?;
    crate::worktrees::warn_if_crowded(root);
    let changed = testcmd::changed_paths(root);
    let triggers = golden_triggers(&changed);
    let with_gpu = !triggers.is_empty();
    if with_gpu {
        let shown: Vec<&str> = triggers.iter().copied().take(3).collect();
        eprintln!("prepush: test gpu is part of the run ({} golden-producing path(s), e.g. {})", triggers.len(), shown.join(", "));
    } else {
        eprintln!("prepush: no golden-producing path changed, so test gpu is skipped");
    }
    let mut steps: Vec<Step> = Vec::new();
    type Action<'a> = Box<dyn Fn() -> Res + 'a>;
    let mut plan: Vec<(&str, Action)> = Vec::new();
    for name in plan_steps(&changed) {
        let action: Action = match name {
            "merged spec-lint" => Box::new(|| merged_spec_lint(root)),
            "spec-lint" => {
                eprintln!("prepush: no crate path changed, so check and test fast are skipped; spec-lint runs");
                Box::new(|| crate::speclint::run(root))
            }
            "check" => Box::new(|| testcmd::check(root)),
            "test fast" => Box::new(|| testcmd::test(root, &["fast".to_string()])),
            "gate --small" => Box::new(|| crate::gate::run_small(root)),
            _ => Box::new(move || crate::knowntierc::gpu_step(root, declared)),
        };
        plan.push((name, action));
    }
    for (name, step) in plan {
        eprintln!("prepush: {name} ...");
        let started = Instant::now();
        let result = step();
        steps.push(Step { name: name.to_string(), secs: started.elapsed().as_secs_f64(), ok: result.is_ok() });
        if let Err(e) = result {
            eprintln!("{}", verdict_line(&steps, false));
            return Err(e);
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

    // spec: BUILD-080
    #[test]
    fn a_docs_only_prepush_needs_no_heavy_slot_and_any_crate_or_k7_path_does() {
        assert!(!needs_slot(&paths(&["docs/status.md", "openspec/specs/build-tooling/spec.md", "spikes/x/results/results.md"])));
        assert!(needs_slot(&paths(&["docs/status.md", "xtask/src/heavy.rs"])));
        assert!(needs_slot(&paths(&["crates/generators/src/bake/k7.rs"])));
    }
}
