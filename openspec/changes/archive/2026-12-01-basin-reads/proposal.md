## Why
S-Erosion-3's E3 review found two gate statistics that read the wrong thing: the p95 of the depth over the closed-basin cells moves up when shallow basins go (r4e read 722 m against main's 584 m with 4 deep basins to main's 152), and X8 was never calibrated on a smooth valley field registered to the 814 m lattice. S-Erosion-4 E1 (lead's order 2026-12-01) corrects both before any E3 row (routing rule 12).

## What Changes
- `planet_cache::basin_reads` (new): the priority-flood fill depth, the basins, the reads over all land of a box (share in basins, mean fill depth, basins deeper than 500 m, deepest) and the deepened-basin check against a reference; tier-A tests with a synthetic surface where removing a basin never worsens a read.
- `planet_cache::metric_calibration`: `Floor::LatticeValleys` (a smooth valley field registered to the lattice, a defect at 0 degrees), `lattice_excess_concave_at`, `X8Concave` registered with the band -1 to 0.19 (twice the lattice-free noise).
- `crates/cache/examples/basin_read.rs`, and `x8_read.rs` extended with the concave read: sanity reads of gate windows.
- TEST-181 with its readings and scenarios.

## Impact
- Specs: TEST-181 added.
- Code: `crates/cache/src/basin_reads.rs`, `crates/cache/src/metric_calibration.rs`, `crates/cache/src/lib.rs`, `crates/cache/examples/`, `crates/cache/tests/`.
