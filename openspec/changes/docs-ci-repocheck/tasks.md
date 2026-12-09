## 1. Tests first
- [x] 1.1 TEST-223: the `docs.yml` step test and the module-floor test in `xtask/src/repocheck.rs`; both red on `main`
- [x] 1.2 Reproduce the defect: a finished change passes spec-lint and fails `cargo test -p xtask repocheck::` (recorded in the PR)

## 2. Code
- [x] 2.1 The step in `.github/workflows/docs.yml`; tests green

## 3. Close
- [ ] 3.1 Verifier, spec-guardian, prepush, PR (`Sprint: S-GroundTex-2`, `Sprint item: S2`), read the `docs` run's duration into the PR
- [ ] 3.2 Archive: BUILD-089, BUILD-005 and TEST-223 into the main specs, the log line
