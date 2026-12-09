## Why
S-GroundTex-2 side track S2 (BUILD-089; S-GroundTex-1 report, "what the lead would change"; lead order #217 and the lead's "S-GroundTex-2 open" line, 2026-12-09). A change confined to `docs/`, `openspec/`, `.claude/`, `.agents/`, root `*.md` or the spike catalogue runs the light `docs` workflow, which runs `spec-lint` only (BUILD-005). The repository check (`xtask/src/repocheck.rs`, run inside `cargo xtask test` by the full workflow) is never run for such a change, yet one of its tests reads a docs-path file: `no_finished_change_stays_unarchived` (BUILD-008) reads `openspec/changes/*/tasks.md`. A docs-only PR that leaves a finished change unarchived is green on the PR and turns the next full run red on `main`.
- Reproduction at the cheapest tier: a directory `openspec/changes/<id>/tasks.md` with every task `- [x]` passes `cargo xtask spec-lint` and fails `cargo test -p xtask repocheck::` (the failure is the test's own message naming the change). Recorded in the PR.

## What Changes
- BUILD-089 (added): the `docs` workflow runs the repository check after `spec-lint`, on the same Linux runner: `cargo test -p xtask repocheck::`. A filter that matches no test passes silently in cargo, so the module must still exist and hold at least 15 tests.
- BUILD-005 (modified): its second sentence names the repository check beside `spec-lint` in the `docs` workflow.
- TEST-223 (added): tier A, in `xtask/src/repocheck.rs`: the `docs` workflow names the step after `spec-lint` in the same job; the module the step filters on exists and holds at least 15 tests.
- `.github/workflows/docs.yml`: the step.

## Impact
- Specs: build-tooling (BUILD-089, BUILD-005), testing (TEST-223). Code: `.github/workflows/docs.yml`, `xtask/src/repocheck.rs` (two tests). No renderer, generator, stage, golden or manifest change; no stage version moves.
- Cost: the added step builds the xtask test binary on the Linux runner. Bound: at most 3 minutes added with a warm cache; the `docs` job stays under 10 minutes on a cold cache. Read from this PR's own `docs` run (a duration is not asserted by a test).
- Not in this change: the `docs` workflow's toolchain line (`dtolnay/rust-toolchain@stable`, while `rust-toolchain.toml` pins an exact release and BUILD-050's test reads `ci.yml` only); the repository check's other tests read files outside the docs paths (they run in the full workflow of any change that touches those files).
