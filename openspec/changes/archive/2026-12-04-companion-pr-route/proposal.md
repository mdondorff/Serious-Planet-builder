## Why
While a sprint (`docs/milestones/<M>.md`) is active (`ADR 0130`), `cargo xtask plan --pr` (`BUILD-074`) refuses `change/*` PRs that name neither an active `X`/`M` exit nor an open `S<n>` side-track item (`BUILD-086`). That blocks the companion lane `ag2-antigravity` (`ADR 0128`) from shipping small isolated cold-zone UI, tooling, and OpenSpec cleanup PRs without taking a sprint exit or side-track slot. The owner selected Option A (2026-12-04): an explicit `ag2/*` companion route with hard mechanical boundaries (routing rule 18 & rule 20).

## What Changes
- `xtask/src/sprintfile.rs`: admit off-sprint `ag2/*` branches during an active sprint only when every changed path stays out of hot engine crates (`crates/core/`, `crates/generators/`, `crates/cache/`, `crates/render/`, `crates/frame/`, `*.wgsl`), protected lead files (`docs/status.md`, `docs/milestones/`), `docs/tools/stages/manifest.txt`, `tests/goldens/`, and any active `Stage versions:` constant; align `sprintfile::is_docs_path` with `prbody::is_docs_path` for `.agents/`.
- `xtask/src/prbody.rs`: accept `Sprint: companion` (alongside `Sprint: <M>`) on `ag2/*` branches only, while keeping all `BUILD-044` and `BUILD-075` review stamps, `change/*` rules, the R/P firewall, and the overdue rule unchanged.
- `docs/routing.md`: add rule 20 with its mechanical `Check` cell (`BUILD-076`), and mark `ADR 0128` accepted on line 17.
- `GEMINI.md`: document `ag2/<id>` branches, `Sprint: companion`, `BUILD-087` path boundaries, and the 4-candidates-per-scope backlog replenishment invariant (`ag2-backlog.md` / `ag2-done.md`).
- Specs: add `BUILD-087` and `TEST-192`, sync `BUILD-074` and `BUILD-075`.

## Impact
- Specs: `openspec/specs/build-tooling/spec.md`, `openspec/specs/testing/spec.md`.
- Code: `xtask/src/{sprintfile,prbody,agentguard}.rs` + unit tests (`TEST-192`).
- Zero changes in engine crates, generators, cache, renderer, frame, shaders, stage versions, or goldens.
