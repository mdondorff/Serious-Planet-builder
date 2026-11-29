## Why
S-Erosion-2's E4 gate needs X8 (SPIKE-143's lattice excess on the 814 m lattice) and a valley-angle metric, and routing rule 12 and BUILD-069 register a geometric metric only after it passes TEST-155's calibration (E3, lead's order 2026-11-29; owner: X8 <= 0.10 on M1 and R1h).

## What Changes
- `planet_cache::metric_calibration`: `lattice_excess_at` (any grid; phase-free; NaN when no cell is counted or a height is not finite), X8 (read outside the valley's zone, band -1 to 0.10) registered; a facet floor (a 4 m pyramid on the 8-cell lattice); a metric may declare its floors and defect backgrounds (`floors()`, `defect_background()`; S0 is a defect background for X8); `Reading` carries its `defect` flag.
- The lattice pull (curvature-tensor orientation at 3 x 3 against 17 x 17 cells, over the channel path) and SPIKE-108's chord share are calibrated and tabled, unregistered: the pull passes on flat and fBm and fails on S0, the absolute share cannot be angle-invariant (a smooth valley along a lattice direction reads 1).
- TEST-177: the cases, bands, readings and the reasons, in the requirement's Detail; tier-A tests in `crates/cache/tests/defacet_metrics.rs`.
- A test guard is restated (routing rule 7): `registered_metrics_pass_and_reported_ones_write_their_tables` counts a metric's readings by the floors the metric declares instead of TEST-155's four; every property assertion is unchanged.

## Impact
- Specs: TEST-177 added.
- Code: `crates/cache/src/metric_calibration.rs`, `crates/cache/tests/{defacet_metrics,metric_calibration,it}.rs`.
