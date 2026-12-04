## ADDED Requirements

### Requirement: TEST-193 Per-cell and quadtree bound aggregates on mixed stamps and a 5,000-item cluster
Tier-A tests in `crates/world-def/tests/cell_bounds.rs` SHALL cover WDEF-020: bit-identical `CellBound` values across insertion orders, remove/re-put, and radius `reindex`; exact non-summing ridge/channel and additive/seek containment over all stamp kinds and cross-face caps; `<= 64` visited quadtree nodes on a 5,000-item dense cluster; and error refusal for invalid angles, halos, or missing body radii plus conservative fallback on a zero centre.

Verify: A
Status: active
Source: owner 2026-12-04 (1D / SPIKE-29), WDEF-020

#### Scenario: Fixtures
- **WHEN** `crates/world-def/tests/cell_bounds.rs` runs
- **THEN** every clause of WDEF-020 has an assertion citing WDEF-020 and TEST-193
