## Decision
- The step is `cargo test -p xtask repocheck::` in `docs.yml`, after `spec-lint`: the xtask crate is built by the `spec-lint` step already (same cache), so the extra build is the test profile of one small crate.
- No new xtask command: the repository check is a test module (BUILD-005, BUILD-008 and the others cite it as "the repository check test"); a command that wraps `cargo test` would add a name without adding a check.
- Alternatives left out: nextest in the `docs` workflow (a tool install for 17 tests); moving `no_finished_change_stays_unarchived` into `spec-lint` (it would run twice in the full workflow and the check would no longer be one of the repository's file tests).

## Risks
- A filter matching no test passes: the tier-A test of TEST-223 pins the module and a floor of 15 tests.
- A repocheck test that needs a non-docs file passes on a docs-only checkout too: the checkout is the whole repository.
- The runner is Linux only; the repository check already runs there in the full workflow.
