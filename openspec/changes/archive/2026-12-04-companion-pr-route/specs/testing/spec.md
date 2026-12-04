## ADDED Requirements

### Requirement: TEST-192 The companion route (`ag2/*`) on fixtures
Tier-A tests SHALL cover the companion route (BUILD-087): cold-zone `ag2/*` PRs admitted during an active sprint with or without a side-track section; hot engine crates, `*.wgsl`, `docs/status.md`, `docs/milestones/`, `docs/tools/stages/manifest.txt`, `tests/goldens/`, and `Stage versions:` constants refused; `Sprint: companion` accepted on `ag2/*` only while `change/*` rejects it; review stamps (`Verifier:`, `Spec-Guardian:`, `Numerics:`), R/P exits, open/closed side-track routing, `.agents/` docs parity, and the overdue rule preserved.

Verify: A
Status: active
Source: owner 2026-12-04 (Option A; routing rule 20), BUILD-087, BUILD-074, BUILD-075

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of BUILD-087 has an assertion in `xtask/src/sprintfile.rs` or `xtask/src/prbody.rs` that cites BUILD-087 and TEST-192
