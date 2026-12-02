# Log, S-Erosion-5 (2026-12-02 to 2026-12-02; the fragments of docs/log.d/ merged by `cargo xtask archive-milestone`, newest first)

- 2026-12-02 E2 lake rims (TEST-183): planet_cache::lake_rims reads each lake's lowest rim cell of B + L against its level, the spill H1 cell of an overflowing lake excepted; main fails the 4-region bench (25 of 28 coast lakes, hills 46.7 m), numbers in the spec.
- 2026-12-02 E2 follow-up (TEST-183): the lake rim read reports the cells under the level that lie on a K7 channel apart (river mouths); the bar stays on all cells; bench numbers rivers off and rivers on.
- 2026-12-02 fine-band-direction: the fine band's direction share in window_reads and window_read (lattice share, 0.324 on main at spot 3555; the axis share 0.186 passes untouched); the comb calibration fails, so it is reported with the target 0.30 (TEST-182 extension; S-Erosion-5 bar 8)
- 2026-12-02 b-plus-l-reads: B + L window dump (bl_dump), relief and rib-band reads (planet_cache::window_reads), X8 by sign on real terrain and B + L calibrated (it does not hold there), the one-cell trench floor sharpness reported (TEST-182; S-Erosion-5 E1)
