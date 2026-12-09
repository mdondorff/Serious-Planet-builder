## ADDED Requirements

### Requirement: BUILD-089 The docs workflow runs the repository check
The light `docs` workflow (BUILD-005) SHALL run, after `spec-lint` in the same job on the same runner, the repository check: `cargo test -p xtask repocheck::` (every test of `xtask/src/repocheck.rs`). The module that filter names SHALL exist and hold at least 15 tests, because a filter that matches no test passes in cargo without running anything.

Verify: A
Status: active
Source: S-GroundTex-1 report (what the lead would change), lead 2026-12-09 (S-GroundTex-2 S2), BUILD-005, BUILD-008, TEST-223
Detail:
- a change confined to the docs paths that leaves a finished change unarchived (BUILD-008) turns the `docs` check red on the PR, not the next full run on `main`;
- cost: at most 3 minutes added with a warm cache, the `docs` job under 10 minutes on a cold one (read from the workflow's run; not asserted by a test);
- the other tests of the repository check read files outside the docs paths: a change that touches them runs the full workflow, which runs them.

#### Scenario: A finished change left behind
- **WHEN** a pull request that touches only docs paths has a change directory whose `tasks.md` has every task checked off
- **THEN** the `docs` workflow fails in the repository check step, naming the change

#### Scenario: The step is still wired
- **WHEN** the repository check reads `docs.yml`
- **THEN** it names the step after `spec-lint` in the same job, and the module its filter names holds at least 15 tests

## MODIFIED Requirements

### Requirement: BUILD-005 CI on both operating systems
Continuous integration SHALL run check, spec-lint, licence check, tiers A to C and the run-mode smoke starts on Windows (software adapter WARP) and on Linux (software Vulkan lavapipe) for every pull request and every push to `main`. A change that touches only `docs/`, `openspec/`, `.claude/`, root `*.md` files, `spikes/**/results/**` or `spikes/README.md` (owner, 2026-10-16; the spike catalogue, 2026-11-04) SHALL run the light `docs` workflow (spec-lint and the repository check of BUILD-089, on Linux) instead; both workflows SHALL name the same list of those paths, and any other file in a change runs the full workflow.

Verify: A
Status: active
Source: CON-26, report §9

#### Scenario: Workflow content
- **WHEN** the workflow file is parsed by the repository check test
- **THEN** it names both a Windows and a Linux runner and invokes `cargo xtask check`, `spec-lint`, `test` and `test gpu`

#### Scenario: Docs-only paths agree
- **WHEN** the repository check test reads both workflows
- **THEN** the paths the full workflow ignores equal the paths the docs workflow runs on, and include `spikes/**/results/**` and `spikes/README.md`
