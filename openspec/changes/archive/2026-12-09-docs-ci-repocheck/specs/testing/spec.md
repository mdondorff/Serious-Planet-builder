## ADDED Requirements

### Requirement: TEST-223 The docs workflow's repository check is tested at tier A
Tier-A tests in `xtask/src/repocheck.rs` SHALL read `.github/workflows/docs.yml` and `xtask/src/main.rs` and fail when the `docs` workflow lacks the repository check step of BUILD-089 or the step cannot run a test.

Verify: A
Status: active
Source: Lead 2026-12-09 (S-GroundTex-2 S2), BUILD-089, BUILD-005
Detail:
- `docs.yml` has, in the `spec-lint` job and after the `cargo xtask spec-lint` step, a step that runs `cargo test -p xtask repocheck::`; the message names the file and the missing command;
- the filter's module exists (`mod repocheck;` in `xtask/src/main.rs`) and `xtask/src/repocheck.rs` holds at least 15 `#[test]` functions (a filter that matches nothing passes silently in cargo);
- reproduced first at the cheapest tier: the step assertion fails on `main` before the step is added; the module assertion guards a property that holds today (17 tests) and is shown to fail by a floor above the count;
- the step is found as a `run:` line (a commented-out copy does not count) whose value is quoted: a plain YAML scalar that ends in `::` is a mapping key, and GitHub refuses the file (a run with no jobs), which the first push of this change showed;
- not tested: the `docs` workflow's run itself and the step's duration (both read once from the PR's `docs` check; the reproduction of a finished change that passes spec-lint and fails the repository check is the evidence).

#### Scenario: The step is missing
- **WHEN** `cargo xtask test fast` runs on a tree whose `docs.yml` has no repository check step after `spec-lint`
- **THEN** the test fails naming `docs.yml` and the command

#### Scenario: The module is gone
- **WHEN** the module `repocheck` is renamed or holds fewer than 15 tests
- **THEN** the test fails, because the step would pass without running a test
