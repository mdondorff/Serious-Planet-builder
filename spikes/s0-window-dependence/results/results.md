# S0's window dependence at p3 (S-Erosion-4 E2, mode R, 30-minute box)
Status: closed 2026-12-01 (spikes lane, `sonnet-spikes`). Question (lead, 2026-12-01): is GEN-172's window cut (`region_bake.rs` `window_cut: true`) the sole cause of S0 differing between solve windows at p3 (516 m) and p1 (96 m)?

Decision: continue. No: the window cut is not the cause. With it off the differences stay (p3's place: 501.6 m at the tile-box window with the cut on and 501.6 m with it off; 20.5 m and 17.6 m at the M1 window). S0 at p3 depends on the extent of the solve window and converges exactly: solve rectangles of 1,401 and 1,801 cells a side around p3 agree with a 2,401-cell one to 0.002 m, rectangles of 1,101 cells and fewer do not (58.5 m at 1,101; 289 m at 901; 461 m at 701). E3's rows stay comparable on one window; the absolute S0 reads do not hold across windows. Tracked item in `docs/status.md`.

## What was measured
- Place: p3, face 4, seed 15, regional cell (6640, 10800) (L crop (53120, 86400), 128 L cells = 16 regional cells; the spot of `stage-attribution-3555` p3).
- Tool: `code/s0_window.rs` calls `solve_region` (K5's regional solve, GEN-143 partitioned rounds, `zs`) for a list of regions with margin 200, as production, and compares `zs` over the 16 x 16 place crop and a 161 x 161 crop against the first region (the reference). `code/nocut-switch.patch.txt`: the one-line switch `PLANET_SPIKE_NOCUT` that turns `window_cut` off (working tree only; main is unchanged). Commands and logs: `raw/`.
- Main variant (no spike switches); r3b not run here.

## Table 1: the window cut on and off (`raw/run1-cut-on-off.log.txt`)
Reference: region 6040..7239 x 10200..11399 (solve rectangle 1,600 x 1,600), of the same cut setting as the row.

| window | solve rectangle (cells) | place max, cut on | place max, cut off | 161 x 161 crop max, on / off |
|---|---|---|---|---|
| the M1 window (the explorer's) | 1,020 x 1,020 | 20.479 m (rms 4.084) | 17.558 m (rms 3.519) | 241.8 / 241.8 m |
| the tile box (the production bake box) | 592 x 592 | 501.594 m (rms 142.126) | 501.579 m (rms 142.184) | 902.0 / 902.2 m |

The cut changes the M1 window's place reading by 2.9 m (of 20.5) and the tile box's by 0.015 m (of 501.6). The reference itself is not converged against anything in this table (1,600 cells); Table 2 does that.

## Table 2: nested windows around p3 (`raw/run2-nested.log.txt`, the cut on)
Reference: region 5640..7640 x 9800..11800 (solve rectangle 2,401 x 2,401). Windows centred on p3.

| solve rectangle (cells) | place max | place rms | 161 x 161 crop max |
|---|---|---|---|
| 701 | 461.485 m | 104.037 m | 709.4 m |
| 901 | 289.267 m | 64.380 m | 827.0 m |
| 1,101 | 58.463 m | 11.402 m | 547.8 m |
| 1,401 | 0.002 m | 0.000 m | 0.017 m |
| 1,801 | 0.002 m | 0.000 m | 0.866 m (outside the place, 0.024 m rms) |

The sizes of Table 2 were chosen after Table 1 (2026-12-01, spikes lane), to find where the difference ends.

## Reading (not measured)
- The cut cannot be the sole cause: it is almost no cause (Table 1).
- The place's S0 stops changing when the window is large enough (Table 2), and then agrees to float noise: a truncated catchment is the reading that fits (a catchment cut by the window border gets another outlet, so the carve through it differs). The catchment's extent and outlet were not looked at; the learning of 2026-11-26 (window-edge rules inside a stage) is the same family.
- The M1 window (1,020 cells, p3 240 cells from its west solve edge and 219 from the north) and the tile box (592 cells) are both below the converged size, so M1 numbers read from S0 carry this placement variance; a comparison of rows on one window stays valid.

## Not measured
- p1 (96 m): not run (the 30-minute box ended); the earlier package measured it at two windows only.
- r3b, r4e: one variant, main only; the earlier E1 package (`spikes/stage-attribution-3555/results/raw/window-dependence.txt`) found r3b alike at the same windows.
- A bake commit from two layouts, K7 and the final surface: S0 only.
- A fix: none tried (a window holding the catchment's outlet, or a coarse global solve underneath).

## Falsifier
If the window cut were the sole cause, the cut-off rows of Table 1 would read near 0 m at the place; they read 17.6 m and 501.6 m.
