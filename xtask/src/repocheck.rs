//! Tests over repository files themselves (no code under test beyond the files).

#[cfg(test)]
mod tests {
    use crate::util::{files_with_ext, repo_root};

    // spec: BUILD-002
    #[test]
    fn repository_has_no_shell_or_powershell_scripts() {
        let root = repo_root();
        let mut found = Vec::new();
        for ext in ["sh", "ps1", "bat", "cmd"] {
            files_with_ext(&root, ext, &mut found);
        }
        let found: Vec<_> = found.iter().map(|p| p.strip_prefix(&root).unwrap().display().to_string()).collect();
        assert!(found.is_empty(), "CON-25: no scripts in the repo, add an xtask command instead: {found:?}");
    }

    // spec: TEST-002
    #[test]
    fn every_golden_directory_records_its_driver() {
        let dir = repo_root().join("tests/goldens");
        for e in std::fs::read_dir(&dir).expect("tests/goldens").flatten() {
            if e.path().is_dir() {
                let sidecar = e.path().join("driver.txt");
                let text = std::fs::read_to_string(&sidecar).unwrap_or_default();
                assert!(
                    !text.trim().is_empty(),
                    "{} must record the driver string the goldens were blessed on (ADR 0009)",
                    sidecar.display()
                );
            }
        }
    }

    fn workflow() -> String {
        std::fs::read_to_string(repo_root().join(".github/workflows/ci.yml")).expect("CI workflow .github/workflows/ci.yml")
    }

    // spec: BUILD-005
    #[test]
    fn ci_runs_both_operating_systems_and_the_xtask_commands() {
        let w = workflow();
        for needle in [
            "windows-latest",
            "ubuntu-24.04",
            "PLANET_REQUIRE_ADAPTER_GOLDENS",
            "mesa-vulkan-drivers",
            "cargo xtask check",
            "xtask spec-lint",
            // Single workspace archive per OS (BUILD-018, BUILD-036).
            "cargo xtask test --archive-out target/ci-archive-${{ runner.os }}.tar.zst",
            "test --archive-file target/ci-archive-${{ runner.os }}.tar.zst --ab-shard ${{ matrix.part }}/4",
            "test gpu --archive-file target/ci-archive-Windows.tar.zst --warp-shard",
            "test gpu --archive-file target/ci-archive-Linux.tar.zst -- --partition hash:${{ matrix.part }}/2",
            "--smoke",
            "pull_request",
        ] {
            assert!(w.contains(needle), "ci.yml is missing `{needle}`");
        }
        // The runner image is pinned: a moving `-latest` Linux image changes Mesa and LLVM under the goldens.
        assert!(!w.contains("ubuntu-latest"), "ci.yml must pin the Linux runner image (ubuntu-24.04), not ubuntu-latest");
    }

    /// The text of the job `name` of ci.yml: from its header to the next job's header (a line of two spaces and a key).
    fn job(w: &str, name: &str) -> String {
        let header = format!("  {name}:");
        let mut out = Vec::new();
        let mut inside = false;
        for l in w.lines() {
            let is_key = l.starts_with("  ") && !l.starts_with("   ") && l.trim_end().ends_with(':') && !l.trim_start().starts_with('#');
            if inside && is_key {
                break;
            }
            if l == header {
                inside = true;
            }
            if inside {
                out.push(l);
            }
        }
        assert!(inside, "ci.yml has no `{name}` job");
        out.join(
            "
",
        )
    }

    // spec: BUILD-018, BUILD-098
    #[test]
    fn tier_c_runs_from_the_os_archive_in_four_balanced_windows_parts_and_two_linux_parts_with_their_own_artifact_names() {
        let w = workflow();
        for (name, os_file) in [("build-windows", "xtask.exe"), ("build-linux", "xtask")] {
            let build = job(&w, name);
            assert!(
                build.contains("cargo xtask test --archive-out target/ci-archive-${{ runner.os }}.tar.zst")
                    && build.contains("name: ci-archive-${{ runner.os }}")
                    && build.contains("name: ci-xtask-${{ runner.os }}")
                    && build.contains(&format!("path: target/debug/{os_file}")),
                "{build}"
            );
        }
        let gpu = job(&w, "gpu");
        for needle in [
            "needs: build-windows",
            "test gpu --archive-file target/ci-archive-Windows.tar.zst --warp-shard ${{ matrix.part }}/4",
            "part: [1, 2, 3, 4]",
            "test-logs-${{ runner.os }}-gpu-${{ matrix.part }}",
            "review-${{ runner.os }}-${{ matrix.part }}",
        ] {
            assert!(gpu.contains(needle), "the Windows gpu job is missing `{needle}`");
        }
        let linux = job(&w, "gpu-linux");
        for needle in [
            "needs: build-linux",
            "test gpu --archive-file target/ci-archive-Linux.tar.zst -- --partition hash:${{ matrix.part }}/2",
            "part: [1, 2]",
            "test-logs-${{ runner.os }}-gpu-${{ matrix.part }}",
            "review-${{ runner.os }}-${{ matrix.part }}",
        ] {
            assert!(linux.contains(needle), "the Linux gpu job is missing `{needle}`");
        }
        for j in [&gpu, &linux] {
            assert!(!j.contains("Swatinem/rust-cache"), "archive-runner gpu jobs must not restore rust-cache");
        }
    }

    // spec: BUILD-036, BUILD-098
    #[test]
    fn each_os_builds_alone_and_tiers_a_and_b_run_in_four_archived_parts_per_os_while_the_checks_run_beside_them() {
        let w = workflow();
        assert!(!w.contains("\n  build:\n"), "one `build` job for both OSes made the Linux shards wait for the Windows build (BUILD-098)");
        for (name, os) in [("build-windows", "windows-latest"), ("build-linux", "ubuntu-24.04")] {
            let build = job(&w, name);
            assert!(build.contains(&format!("runs-on: {os}")), "{name} runs on {os}");
            assert!(build.contains("name: workspace test archive") && build.contains("name: upload planet binary"), "{name}");
            // The build uploads and ends: the checks are jobs of their own.
            for step in ["determinism manifest", "check (fmt, clippy, layering)", "name: spec-lint", "licences (CON-27)", "run modes start"]
            {
                assert!(!build.contains(step), "{name} still runs `{step}` on the critical path (BUILD-098)");
            }
        }
        // The checks of the source and of the binaries each have a job, none needing a shard.
        for (name, step) in [
            ("check", "name: check (fmt, clippy, layering)"),
            ("spec-lint", "run: ./target/debug/xtask spec-lint"),
            ("licences", "run: cargo deny check licenses bans sources"),
            ("smoke-windows", "name: run modes start (CON-01)"),
            ("smoke-linux", "name: run modes start (CON-01)"),
            ("smoke-windows", "name: determinism manifest (GEN-003)"),
            ("smoke-linux", "name: determinism manifest (GEN-003)"),
        ] {
            let j = job(&w, name);
            assert!(j.contains(step), "job `{name}` is missing `{step}`");
            assert!(!j.contains("needs: test") && !j.contains("needs: gpu"), "`{name}` must not wait for a shard");
        }
        for (name, os, needs, bin) in [
            ("test-windows", "windows-latest", "build-windows", "./target/debug/xtask.exe"),
            ("test-linux", "ubuntu-24.04", "build-linux", "./target/debug/xtask"),
        ] {
            let j = job(&w, name);
            assert!(j.contains(&format!("needs: {needs}")), "{name} needs only its own OS's build");
            assert!(j.contains(&format!("runs-on: {os}")));
            assert!(j.contains("part: [1, 2, 3, 4]"), "{name} runs four parts");
            assert!(j.contains("A+B ${{ matrix.part }}/4"), "{j}");
            assert!(!j.contains("Swatinem/rust-cache"), "archive-runner test shards must not restore rust-cache");
            // A test's part depends on its name alone (hash) and on the heavy buckets, so a new test does not move the others between parts.
            assert!(
                j.contains(&format!(
                    "run: {bin} test --archive-file target/ci-archive-${{{{ runner.os }}}}.tar.zst --ab-shard ${{{{ matrix.part }}}}/4"
                )),
                "{j}"
            );
            assert!(
                j.contains("name: test-logs-${{ runner.os }}-ab-${{ matrix.part }}")
                    && j.contains("name: review-${{ runner.os }}-ab-${{ matrix.part }}")
            );
        }
        let det = job(&w, "determinism");
        assert!(
            det.contains("needs: [smoke-windows, smoke-linux, build-linux]"),
            "determinism starts right after both manifests, not after test shards"
        );
        assert!(!det.contains("Swatinem/rust-cache"), "determinism uses the uploaded xtask binary without compiling");
    }

    // spec: BUILD-098
    #[test]
    fn the_shard_proof_runs_on_the_linux_archive_in_every_ci_run() {
        let w = workflow();
        let j = job(&w, "shard-proof");
        assert!(j.contains("needs: build-linux"), "{j}");
        assert!(j.contains("run: ./target/debug/xtask shard-proof --archive-file target/ci-archive-Linux.tar.zst"), "{j}");
        // The parts the proof compares are the parts the workflow runs: A+B in 4 (`--ab-shard`), tier C on Windows in 4, on Linux in 2.
        assert!(job(&w, "gpu-linux").contains(&format!("hash:${{{{ matrix.part }}}}/{}", crate::testcmd::LINUX_C_PARTS)));
    }

    // spec: BUILD-017
    #[test]
    fn every_tool_install_in_ci_gets_one_automatic_second_attempt() {
        let w = workflow();
        let lines: Vec<&str> = w.lines().collect();
        let installs: Vec<usize> =
            lines.iter().enumerate().filter(|(_, l)| l.trim() == "- uses: taiki-e/install-action@v2").map(|(i, _)| i).collect();
        assert!(!installs.is_empty(), "ci.yml installs its tools with taiki-e/install-action");
        // Each job's installs come in pairs: the first one (id `install`, allowed to fail) and the retry (only after that failure),
        // with the same `tool:` list.
        assert_eq!(installs.len() % 2, 0, "install steps come in pairs (first attempt, retry)");
        let block = |start: usize| -> String { lines[start..(start + 6).min(lines.len())].join("\n") };
        for pair in installs.chunks(2) {
            let (first, retry) = (block(pair[0]), block(pair[1]));
            assert!(first.contains("id: install") && first.contains("continue-on-error: true"), "first attempt may fail:\n{first}");
            assert!(retry.contains("if: steps.install.outcome == 'failure'"), "the retry runs only after a failure:\n{retry}");
            let tool = |b: &str| b.lines().find(|l| l.trim_start().starts_with("tool:")).map(str::trim).map(String::from);
            assert_eq!(tool(&first), tool(&retry), "the retry installs the same tools");
            assert!(tool(&retry).is_some());
        }
    }

    // spec: BUILD-006
    #[test]
    fn licence_policy_is_present_and_enforced_in_ci() {
        let deny = std::fs::read_to_string(repo_root().join("deny.toml")).expect("deny.toml");
        assert!(deny.contains("[licenses]") && deny.contains("allow = ["), "deny.toml needs a licence allow-list");
        assert!(workflow().contains("cargo deny check"), "CI must run cargo deny");
    }

    /// The quoted entries of the `key: [..]` line that follows the given trigger (`push:` or `pull_request:`) in a workflow.
    fn trigger_paths(workflow: &str, trigger: &str, key: &str) -> Vec<String> {
        let mut lines = workflow.lines().skip_while(|l| l.trim() != trigger);
        let line = lines.find(|l| l.trim_start().starts_with(key)).unwrap_or_else(|| panic!("no `{key}` after `{trigger}`"));
        let list = line.split_once('[').and_then(|(_, r)| r.split_once(']')).map(|(l, _)| l).unwrap_or("");
        list.split(',').map(|p| p.trim().trim_matches('"').to_string()).filter(|p| !p.is_empty()).collect()
    }

    // spec: BUILD-005
    #[test]
    fn both_workflows_share_the_docs_only_paths() {
        let ci = workflow();
        let docs =
            std::fs::read_to_string(repo_root().join(".github/workflows/docs.yml")).expect("docs workflow .github/workflows/docs.yml");
        let mut expected: Vec<String> =
            ["docs/**", "openspec/**", ".claude/**", ".agents/**", "*.md", "spikes/**/results/**", "spikes/README.md"]
                .iter()
                .map(|s| s.to_string())
                .collect();
        expected.sort();
        for (name, text, key) in [("ci.yml", &ci, "paths-ignore"), ("docs.yml", &docs, "paths")] {
            for trigger in ["push:", "pull_request:"] {
                let mut got = trigger_paths(text, trigger, key);
                got.sort();
                assert_eq!(
                    got, expected,
                    "{name} `{trigger}` {key}: the docs-only paths must match across both workflows (owner, 2026-10-16)"
                );
            }
        }
    }

    /// The `docs` workflow's text.
    fn docs_workflow() -> String {
        std::fs::read_to_string(repo_root().join(".github/workflows/docs.yml")).expect("docs workflow .github/workflows/docs.yml")
    }

    /// The command the `docs` workflow runs for the repository check, and the module its filter names.
    const REPOCHECK_COMMAND: &str = "cargo test -p xtask repocheck::";

    // spec: BUILD-089, TEST-223
    #[test]
    fn the_docs_workflow_runs_the_repository_check_after_spec_lint() {
        let w = docs_workflow();
        let at = |needle: &str| {
            w.find(needle)
                .unwrap_or_else(|| panic!("docs.yml is missing `{needle}` (BUILD-089: the docs workflow runs the repository check)"))
        };
        // a `run:` line, so a commented-out copy of the command does not count; the value is quoted because a plain YAML scalar that ends
        // in `::` is a mapping key, which GitHub refuses as a workflow file issue (the run fails at once with no jobs)
        let (lint, check) = (at("run: cargo xtask spec-lint"), at(&format!("run: \"{REPOCHECK_COMMAND}\"")));
        assert!(lint < check, "docs.yml runs `{REPOCHECK_COMMAND}` after `cargo xtask spec-lint` (BUILD-089)");
        // the job of spec-lint: no other job key (two spaces of indent, a name and a colon) lies between the two steps
        let other_job = w[lint..check].lines().any(|l| l.starts_with("  ") && !l.starts_with("   ") && l.trim_end().ends_with(':'));
        assert!(!other_job, "the repository check runs in the job of spec-lint, not a job of its own (BUILD-089)");
    }

    // spec: BUILD-089, TEST-223
    #[test]
    fn the_module_the_docs_workflow_filters_on_exists_and_holds_enough_tests() {
        // cargo passes a test filter that matches nothing: the module must exist and the floor must hold, or the step runs no test
        let module = REPOCHECK_COMMAND.rsplit(' ').next().unwrap().trim_end_matches("::");
        let main = std::fs::read_to_string(repo_root().join("xtask/src/main.rs")).expect("xtask/src/main.rs");
        assert!(main.lines().any(|l| l.trim() == format!("mod {module};")), "xtask/src/main.rs has no `mod {module};` (BUILD-089)");
        let source = std::fs::read_to_string(repo_root().join(format!("xtask/src/{module}.rs"))).expect("the module's file");
        let tests = source.lines().filter(|l| l.trim() == "#[test]").count();
        let floor = 15;
        assert!(
            tests >= floor,
            "{module}.rs holds {tests} tests, the floor is {floor}: a filter that matches no test passes silently (BUILD-089)"
        );
    }

    // spec: BUILD-011
    #[test]
    fn dev_builds_link_with_rust_lld_and_carry_line_tables_only() {
        let root = repo_root();
        let cargo = std::fs::read_to_string(root.join(".cargo/config.toml")).expect(".cargo/config.toml");
        assert!(
            cargo.contains("[target.x86_64-pc-windows-msvc]") && cargo.contains("linker = \"rust-lld\""),
            ".cargo/config.toml must link x86_64-pc-windows-msvc with rust-lld (BUILD-011)"
        );
        let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
        // The lines of one table: from its header to the next header.
        let table = |header: &str| -> Vec<String> {
            let lines = manifest.lines().skip_while(|l| l.trim() != header).skip(1);
            lines.take_while(|l| !l.trim_start().starts_with('[')).map(|l| l.trim().to_string()).collect()
        };
        assert!(
            table("[profile.dev]").iter().any(|l| l.starts_with("debug = \"line-tables-only\"")),
            "[profile.dev] needs debug = \"line-tables-only\""
        );
        assert!(
            table("[profile.dev.package.\"*\"]").iter().any(|l| l.starts_with("debug = false")),
            "dependencies need debug = false in the dev profile"
        );
    }

    /// Names of the changes in `changes` (name and `tasks.md` text, `None` when there is none) whose tasks are all
    /// done: at least one `- [x]` task and no `- [ ]` task.
    fn finished_changes(changes: &[(String, Option<String>)]) -> Vec<String> {
        changes
            .iter()
            .filter(|(_, tasks)| {
                tasks.as_deref().is_some_and(|t| {
                    let done = t.lines().filter(|l| l.trim_start().starts_with("- [x]")).count();
                    let open = t.lines().filter(|l| l.trim_start().starts_with("- [ ]")).count();
                    done > 0 && open == 0
                })
            })
            .map(|(n, _)| n.clone())
            .collect()
    }

    // spec: BUILD-008
    #[test]
    fn finished_changes_are_recognised() {
        let c = |n: &str, t: Option<&str>| (n.to_string(), t.map(str::to_string));
        let changes = [
            c(
                "done",
                Some(
                    "## 1.
- [x] 1.1 a
- [x] 1.2 b
",
                ),
            ),
            c(
                "open",
                Some(
                    "- [x] 1.1 a
- [ ] 1.2 b
",
                ),
            ),
            c(
                "fresh",
                Some(
                    "- [ ] 1.1 a
",
                ),
            ),
            c("no-tasks", None),
            c(
                "empty",
                Some(
                    "no checklist here
",
                ),
            ),
        ];
        assert_eq!(finished_changes(&changes), ["done"]);
    }

    // spec: BUILD-008
    #[test]
    fn no_finished_change_stays_unarchived() {
        let dir = repo_root().join("openspec/changes");
        let mut changes = Vec::new();
        for e in std::fs::read_dir(&dir).expect("openspec/changes").flatten() {
            if e.path().is_dir() && e.file_name() != "archive" {
                let tasks = std::fs::read_to_string(e.path().join("tasks.md")).ok();
                changes.push((e.file_name().to_string_lossy().into_owned(), tasks));
            }
        }
        let finished = finished_changes(&changes);
        assert!(finished.is_empty(), "finished but not archived (run the archive step, then add the log line): {finished:?}");
    }

    // spec: BUILD-045
    #[test]
    fn the_class_source_store_tests_take_four_slots_and_keep_the_default_limit() {
        let toml = std::fs::read_to_string(repo_root().join(".config/nextest.toml")).expect(".config/nextest.toml");
        let filter = "package(=planet-cache) and binary(it) and test(/^class_source_store::/)";
        let at = toml.find(filter).expect("an override for the class_source_store tests");
        let block = &toml[at..];
        let block = &block[..block
            .find(
                "

",
            )
            .unwrap_or(block.len())];
        assert!(block.contains("threads-required = 4"), "the override takes 4 slots: {block}");
        assert!(!block.contains("slow-timeout"), "the limit stays the default's: {block}");
    }

    /// Every name is `module::...::function` of a `#[test]` function inside `dir` (a renamed or moved test would silently lose its slots); no name twice.
    fn assert_names_are_tests_in(names: Vec<&str>, dir: &std::path::Path, file_prefix: Option<&str>, label: &str) {
        let mut seen = std::collections::BTreeSet::new();
        let mut sources = String::new();
        let mut dirs = vec![dir.to_path_buf()];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).expect(label).flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "rs")
                    && file_prefix.is_none_or(|pref| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(pref)))
                {
                    sources.push_str(&std::fs::read_to_string(&p).unwrap_or_default());
                    sources.push('\n');
                }
            }
        }
        for name in names {
            assert!(seen.insert(name), "{name} is named twice");
            let function = name.rsplit("::").next().unwrap();
            // the function, with `#[test]` among the attribute and comment lines right above it
            let is_test = sources.match_indices(&format!("fn {function}(")).any(|(i, _)| {
                let line_start = sources[..i].rfind('\n').map_or(0, |n| n + 1);
                sources[..line_start]
                    .lines()
                    .rev()
                    .take_while(|l| {
                        let t = l.trim();
                        t.starts_with("#[") || t.starts_with("//")
                    })
                    .any(|l| l.trim() == "#[test]")
            });
            assert!(is_test, "{name} is not a #[test] function of {label}");
        }
    }

    // spec: BUILD-070, TEST-156
    #[test]
    fn the_planet_bake_tests_take_four_slots_keep_the_default_limit_and_each_names_a_test_of_the_app() {
        let toml = std::fs::read_to_string(repo_root().join(".config/nextest.toml")).expect(".config/nextest.toml");
        let at = toml.find("package(=planet) and kind(lib) and (").expect("an override for the planet library's bake tests");
        let block = &toml[at..];
        let block = &block[..block
            .find(
                "

",
            )
            .unwrap_or(block.len())];
        assert!(block.contains("threads-required = 4"), "the override takes 4 slots: {block}");
        assert!(!block.contains("slow-timeout"), "the limit stays the default's: {block}");
        assert!(!block.contains("test-group"), "tier A takes no test group (BUILD-003): {block}");
        let names: Vec<&str> = block.match_indices("test(=").map(|(i, _)| block[i + 6..].split(')').next().unwrap()).collect();
        assert!(names.len() >= 20, "the bake tests of 10 s or more: {names:?}");
        assert_names_are_tests_in(names, &repo_root().join("crates/app/src"), None, "crates/app/src");
    }

    // spec: BUILD-070, TEST-156
    #[test]
    fn the_slowest_region_bake_tests_run_alone_before_the_four_slot_override_and_keep_the_default_limit() {
        let toml = std::fs::read_to_string(repo_root().join(".config/nextest.toml")).expect(".config/nextest.toml");
        let at = toml
            .find("binary(oracle_all) and package(=planet) and (")
            .expect("an override for the slowest region-bake tests in oracle_all");
        let block = &toml[at..];
        let block = &block[..block
            .find(
                "

",
            )
            .unwrap_or(block.len())];
        assert!(block.contains("threads-required = \"num-test-threads\""), "each runs alone: {block}");
        assert!(!block.contains("slow-timeout") && !block.contains("retries"), "the limit stays the default's: {block}");
        assert!(!block.contains("test-group"), "tier B takes no test group (BUILD-003): {block}");
        let names: Vec<&str> = block.match_indices("test(=").map(|(i, _)| block[i + 6..].split(')').next().unwrap()).collect();
        assert!(names.len() >= 3, "the region-bake tests that hit the 180 s kill: {names:?}");
        // Keep the run-alone override before the 4-slot library override for clear precedence.
        let four = toml.find("package(=planet) and kind(lib) and (").expect("the 4-slot override");
        assert!(at < four, "the run-alone override comes first");
        assert_names_are_tests_in(names, &repo_root().join("crates/app/tests"), Some("oracle_"), "crates/app/tests/oracle_*.rs");
    }

    // spec: BUILD-049
    #[test]
    fn the_tests_over_sixty_seconds_on_the_windows_runner_share_the_one_at_a_time_group_and_keep_their_limits() {
        let toml = std::fs::read_to_string(repo_root().join(".config/nextest.toml")).expect(".config/nextest.toml");
        let (_, ci_part) = toml.split_once("[profile.ci]").expect("the ci profile exists");
        let at = ci_part.find("platform = 'cfg(windows)'").expect("an override for the Windows runner in profile.ci");
        let block = &ci_part[at..];
        let block = &block[..block.find("\n\n").unwrap_or(block.len())];
        for name in [
            "an_in_memory_run_is_labelled_not_the_production_source_and_real_runs_refuse_without_a_store_and_on_software",
            "the_lit_scene_runs_every_view_and_both_flights_with_a_pass_row_each_and_logs_the_metrics_in_smoke_mode",
            "the_stills_scene_draws_one_pose_by_name_and_refuses_a_bad_call",
            "a_still_camera_after_streaming_settles_draws_the_same_pixels_frame_after_frame",
            "the_hills_cast_the_march_shadow_onto_the_ground_at_eye_level_and_from_above_at_ten_and_two_degrees_of_sun_and_match_the_adapters_goldens",
            "the_indirect_path_draws_the_image_of_the_per_draw_loop",
            "the_overlay_inspection_images_are_written_for_a_look",
            "ten_scripted_views_on_steep_terrain_have_no_holes",
        ] {
            assert!(block.contains(&format!("test({name})")), "the override names {name}: {block}");
        }
        assert!(block.contains("test-group = \"warp-heavy\""), "one at a time: {block}");
        assert!(!block.contains("slow-timeout") && !block.contains("retries"), "no limit and no retry changes: {block}");
        assert!(toml.contains("warp-heavy = { max-threads = 1 }"), "the group runs one test at a time");
        let w = workflow();
        for name in ["test-windows", "test-linux", "gpu", "gpu-linux"] {
            assert!(job(&w, name).contains("--profile ci"), "CI job `{name}` must pass `--profile ci`");
        }
    }

    fn pinned_channel() -> String {
        let toml = std::fs::read_to_string(repo_root().join("rust-toolchain.toml")).expect("rust-toolchain.toml");
        let line = toml.lines().find(|l| l.trim_start().starts_with("channel")).expect("a `channel` line in rust-toolchain.toml");
        line.split('"').nth(1).expect("a quoted channel").to_string()
    }

    // spec: BUILD-050
    #[test]
    fn the_rust_toolchain_is_one_exact_release_and_every_ci_job_installs_that_release() {
        let channel = pinned_channel();
        let parts: Vec<&str> = channel.split('.').collect();
        assert!(
            parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())),
            "rust-toolchain.toml pins an exact release (X.Y.Z), not `{channel}` (ADR 0114 point 6)"
        );
        let w = workflow();
        assert!(!w.contains("rust-toolchain@stable"), "ci.yml installs a moving `stable`: pin it to {channel}");
        let jobs = w.matches("dtolnay/rust-toolchain@").count();
        let pinned = w.matches(&format!("toolchain: {channel}")).count();
        assert!(jobs > 0 && jobs == pinned, "every toolchain step of ci.yml names `toolchain: {channel}` ({pinned} of {jobs} do)");
        assert!(!w.contains("toolchain: stable") && !w.contains("toolchain: nightly"), "ci.yml names a moving toolchain");
    }

    // spec: BUILD-050
    #[test]
    fn cargo_lock_is_committed_and_no_compiler_flag_or_cpu_feature_changes_the_float_results() {
        let root = repo_root();
        assert!(root.join("Cargo.lock").is_file(), "Cargo.lock is committed (ADR 0114 point 6)");
        let ignore = std::fs::read_to_string(root.join(".gitignore")).unwrap_or_default();
        assert!(!ignore.lines().any(|l| l.trim() == "Cargo.lock"), "Cargo.lock must not be ignored");
        // No target CPU, no fast-math style flag, no RUSTFLAGS in any file that sets the build.
        let mut files = vec![root.join(".cargo/config.toml"), root.join("Cargo.toml"), root.join(".github/workflows/ci.yml")];
        if let Ok(rd) = std::fs::read_dir(root.join("crates")) {
            for e in rd.flatten() {
                files.push(e.path().join("Cargo.toml"));
            }
        }
        files.push(root.join("xtask/Cargo.toml"));
        for f in files {
            let Ok(text) = std::fs::read_to_string(&f) else { continue };
            for needle in ["target-cpu", "target-feature", "fast-math", "ffast-math", "RUSTFLAGS", "opt-level = \"z\""] {
                let hits: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with('#') && l.contains(needle)).collect();
                assert!(
                    hits.is_empty(),
                    "{} sets `{needle}`: the build settings stay the profile's defaults (ADR 0114 point 6): {hits:?}",
                    f.display()
                );
            }
        }
    }

    /// 1-based line numbers of `static ...: ... OnceLock` declarations in `source` (ignoring `//` comments,
    /// handling both single-line and two-line declarations; BUILD-015). Under `cargo-nextest`, every `#[test]`
    /// runs in its own process, so a `static OnceLock` in `crates/*/tests/` provides 0 % cross-test sharing.
    fn static_oncelock_lines(source: &str) -> Vec<usize> {
        let code: Vec<&str> = source.lines().map(|l| l.split("//").next().unwrap_or("")).collect();
        let mut hits = Vec::new();
        for (i, line) in code.iter().enumerate() {
            let trimmed = line.trim_start();
            let starts_static = trimmed.starts_with("static ")
                || trimmed.starts_with("pub static ")
                || trimmed.starts_with("pub(crate) static ")
                || trimmed.starts_with("pub(super) static ");
            if !starts_static {
                continue;
            }
            let joined = if line.contains(';') {
                (*line).to_string()
            } else {
                let next = code.get(i + 1).copied().unwrap_or("");
                format!("{line} {next}")
            };
            if joined.contains(':') && joined.contains("OnceLock") {
                hits.push(i + 1);
            }
        }
        hits
    }

    /// Shrink-only check for `static ...: OnceLock` inside `crates/*/tests/` (BUILD-015):
    /// fails on any unlisted file, any listed file with zero remaining hits (remove its line), or a list above `cap`.
    fn check_oncelock_in_tests(files: &[(String, String)], allowlist: &[String], cap: usize) -> Vec<String> {
        let mut errors = Vec::new();
        if allowlist.len() > cap {
            errors.push(format!("xtask/src/oncelock_tests.txt holds {} entries, cap is {cap} (the list only shrinks)", allowlist.len()));
        }
        let allowed: std::collections::BTreeSet<&str> = allowlist.iter().map(String::as_str).collect();
        let mut found_files: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for (rel, text) in files {
            let lines = static_oncelock_lines(text);
            if lines.is_empty() {
                continue;
            }
            found_files.insert(rel.clone());
            if !allowed.contains(rel.as_str()) {
                errors.push(format!(
                    "{rel}: lines {lines:?}: `static ...: OnceLock` in crates/*/tests/ has 0% cross-test sharing under cargo-nextest (collapse tests onto one fixture instead; BUILD-015)"
                ));
            }
        }
        for listed in allowlist {
            if !found_files.contains(listed) {
                errors.push(format!(
                    "xtask/src/oncelock_tests.txt lists `{listed}` which has no `static ...: OnceLock` left (delete its line)"
                ));
            }
        }
        errors
    }

    // spec: BUILD-015
    #[test]
    fn static_oncelock_lint_detects_single_and_multiline_and_enforces_shrink_only_list() {
        let sample = "\
use std::sync::OnceLock;
// static COMMENTED: OnceLock<u32> = OnceLock::new();
static ONE: OnceLock<u32> = OnceLock::new();
pub static TWO: std::sync::OnceLock<String> = std::sync::OnceLock::new();
static MULTI:
    OnceLock<Vec<u8>> = OnceLock::new();
static NOT_LOCK: u32 = 42;
";
        assert_eq!(static_oncelock_lines(sample), vec![3, 4, 5]);
        let files = vec![
            ("crates/app/tests/clean.rs".to_string(), "use std::sync::OnceLock;\n#[test] fn ok() {}\n".to_string()),
            ("crates/app/tests/bad.rs".to_string(), "static W: OnceLock<u32> = OnceLock::new();\n".to_string()),
        ];
        // Unlisted hit fails naming file and line.
        let errs = check_oncelock_in_tests(&files, &[], 4);
        assert_eq!(errs.len(), 1);
        assert!(errs[0].contains("crates/app/tests/bad.rs") && errs[0].contains("[1]"), "{errs:?}");
        // Listed hit passes.
        assert!(check_oncelock_in_tests(&files, &["crates/app/tests/bad.rs".to_string()], 4).is_empty());
        // Stale listed entry fails so the list only shrinks.
        let stale = check_oncelock_in_tests(&files, &["crates/app/tests/bad.rs".to_string(), "crates/app/tests/clean.rs".to_string()], 4);
        assert_eq!(stale.len(), 1);
        assert!(stale[0].contains("crates/app/tests/clean.rs") && stale[0].contains("delete its line"), "{stale:?}");
        // List above cap fails.
        let over = check_oncelock_in_tests(&files, &["crates/app/tests/bad.rs".to_string()], 0);
        assert!(over.iter().any(|e| e.contains("cap is 0")), "{over:?}");
    }

    // spec: BUILD-015
    #[test]
    fn no_new_static_oncelock_in_crate_integration_tests() {
        let root = repo_root();
        let allowlist: Vec<String> = include_str!("oncelock_tests.txt")
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(String::from)
            .collect();
        let mut files = Vec::new();
        for krate in std::fs::read_dir(root.join("crates")).expect("crates/").flatten() {
            let tests_dir = krate.path().join("tests");
            if !tests_dir.is_dir() {
                continue;
            }
            let mut rs_files = Vec::new();
            files_with_ext(&tests_dir, "rs", &mut rs_files);
            rs_files.sort();
            for p in rs_files {
                let rel = p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                let text = std::fs::read_to_string(&p).unwrap_or_default();
                files.push((rel, text));
            }
        }
        let errs = check_oncelock_in_tests(&files, &allowlist, 4);
        assert!(errs.is_empty(), "{}", errs.join("\n"));
    }
}
