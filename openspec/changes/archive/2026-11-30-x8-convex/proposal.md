## Why
S-Erosion-3 E3 (K5 round from r3b) gates on `X8_convex` in its band; routing rule 12 and BUILD-069 register a geometric metric only after it passes TEST-155's calibration, before any E3 row (E2, lead's order 2026-11-30). X8 convex judges the ridges and terrace edges of the pyramid look apart from valley floors.

## What Changes
- `planet_cache::metric_calibration`: `lattice_excess_convex_at` (the convex second differences only, apart from the banks of a one-cell valley floor; a NaN height poisons the reading), `X8Convex` registered with the band -1 to 0.30 (about twice the lattice-free noise of the 256 x 256 grid) over X8's cells, floors and defect background.
- `crates/cache/examples/x8_read.rs`: X8 and X8 convex of a window dump, the sanity read of gate windows.
- TEST-179: the definition, the readings, the sanity reads (main outside the band on R1H and M1, r3b inside) and the scenarios; tier-A tests in `crates/cache/tests/defacet_metrics.rs`.

## Impact
- Specs: TEST-179 added.
- Code: `crates/cache/src/metric_calibration.rs`, `crates/cache/examples/x8_read.rs`, `crates/cache/tests/defacet_metrics.rs`.
