## Why
S-Erosion-5 E3 (the coupled K5-K7 round) is judged on B + L, which the gates did not read: X8, relief and the basin reads are of S0. D1 sets E3's bars from main's values on B + L, so the reads, their calibration and an outside reference come first (E1, lead's order 2026-12-01 23:40).

## What Changes
- `crates/cache/examples/bl_dump.rs` (new): B + L of a region window with a chosen margin (solve windows of 1,401 cells or more).
- `planet_cache::window_reads` (new): relief p50 and p95 in floats over a box, the rib band RMS of a crop (Hann, Parseval, the 2D window energy (3/8)^2).
- `planet_cache::metric_calibration`: `Floor::Trench1`, `floor_sharpness_at` and `FloorSharpness` (reported, not registered); `crates/cache/examples/window_read.rs`.
- Fixtures: the GLO-30 N40 W078 and main R1h B + L crops (256 x 256); tier-A tests: the reads, X8 by sign on real terrain and on B + L (it does not calibrate there), the floor sharpness.
- TEST-182 with its readings and scenarios; the research package `spikes/b-plus-l-reads/results/`: main's table on nine dumps, the GLO-30 references, the proposed bars.

## Impact
- Specs: TEST-182 added.
- Code: `crates/cache/src/window_reads.rs`, `crates/cache/src/metric_calibration.rs`, `crates/cache/src/lib.rs`, `crates/cache/examples/`, `crates/cache/tests/`.
