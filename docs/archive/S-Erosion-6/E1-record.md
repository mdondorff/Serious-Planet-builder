# S-Erosion-6 E1: record (2 rounds, parked)
Mode P at its round limit. Parked after round 2: its best bar-7 row has hard straight ledges on slopes; E1 was not flown (the lead's pick, 2026-12-03 13:10). Nothing is promoted; today's read (GEN-188's monotone cubic, no warp) stays. Research: `spikes/o3-upscale/results/results.md` on `spike/o3-upscale` (SPIKE-149, head 09f0281a4). Sheets: lanes digest `look-S-Erosion-6-E3/` (`index.md`, `round2/index.md`); bars `bars-s6.txt`, `bars-s6-round2.txt`.

Rows: **e1** = edge-directed read (monotone cubic plus its average along the isophote, exact at cell centres) + curl warp of 1500 m, 35-70 m; **e1r2** = edge-directed read on a 6 x 6 stencil (not exact at the centres) + warp of 300 m, 26 m (fold-free by test); **e1r2b** = e1r2 at half the correction.

| Criterion | Class | Value and date set | e1 | e1r2 | Verdict |
|---|---|---|---|---|---|
| 1 determinism, 1 and 8 threads, batch = single | func | bit-identical (2026-12-02) | pass | pass | pass |
| 2 seams: L tile edge point, +-0.5 mm pairs | num | gap <= main's + 1 mm (+ 2 mm probe) (2026-12-02) | gap 0; alpine 0.642 mm (main 0.626) | gap 0; piedmont 0.71 mm (main 0.57) | pass |
| 3 LOD-008, LOD-012 | func | every candidate (2026-12-02) | pass | pass | pass |
| 4 water: delta_h on wet cells and 1-cell ring | num | 0 (2026-12-02) | 0 of 14,532 | 0 | pass |
| 6 relief 10 km / 2 km p50 | num | +-10 % / -20 to +15 % of main (2026-12-02) | 0.994-1.011 / 1.002-1.005 | 0.998-1.001 / 0.999-1.002 | pass |
| 7 102 m step read, alpine / hills / piedmont / coast | reported | lattice peak, 1 = none; main 39 / 14 / 80 / 19 | 27 / 13 / 70 / 13 | 13 / 9 / 15 / 14 | reported |
| 8 decode, dense tiles, 8 threads | reported | ms vs main 11-14 (no perf window) | 28-32 | similar | reported |
| 9 look | look | the lead's sheets, 400 m to 1 km (2026-12-03) | close to main (40 % of slant-alpine pixels differ) | **hard straight ledges and bright lips on slopes, scratches on piedmont; e1r2b keeps them** | fail; not flown |

- The ledges contradict bar 7's best number (reading, not tested: the contour averaging makes the monotone cubic limiter's kinks visible as lines).
- Terrace rows of frame 24270's lowland stay (multi-cell features of `L`).
- Numerics reviews: round 1 one blocker (failed read memoised as dry; fixed, tested), round 2 none.

## What stays on the tag
- `spike/o3-upscale` head 09f0281a4: `PLANET_SPIKE_O3_ICBI`, `_ICBI2`, `_ICBI2_MIX`, `_WARP`, `_WARP_WL`, `_WARP_AMP`, `o3.rs`, tier-A tests in `crates/generators/tests/runtime_layer.rs`; nothing is ported.
- Pinned build `sprints/S-Erosion-6-spike/bin/planet_spike_o3_685a6d5fb.exe` until the owner releases it. Dumps `tmp/explorer-e2/` deleted by the explorer after the close.
