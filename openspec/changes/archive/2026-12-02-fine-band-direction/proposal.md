## Why
S-Erosion-5's D1 (owner, 2026-12-02) gates E3's fine band on its direction (bar 8): the share of the band's energy along the grid's lattice directions. S-Erosion-3 E1 measured it in the owner's frame (36.6 %); E3 needs a read it can repeat on a dump, with its calibration (routing rule 12).

## What Changes
- `planet_cache::window_reads`: `direction_shares` (the share of a band within a tolerance of given rib angles, in the grid frame), `axis_share` and `lattice_share`; the band RMS shares its spectrum code (readings unchanged: the pinned CRC holds).
- `planet_cache::metric_calibration`: `Floor::Comb`, `LatticeShare` (reported, `unregistered()`); `window_read` prints the direction shares at the spot and over the box's land crops.
- TEST-182 modified: the direction share, the comb, two scenarios; the package `spikes/b-plus-l-reads/results/` gains main's values, the GLO-30 distribution (`raw/glo30-direction.txt`).

## Impact
- Specs: TEST-182 modified.
- Code: `crates/cache/src/window_reads.rs`, `crates/cache/src/metric_calibration.rs`, `crates/cache/examples/window_read.rs`, `crates/cache/tests/`.
