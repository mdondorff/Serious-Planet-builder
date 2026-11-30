Opened: 2026-11-29
Exit: S-Erosion-2 E4 (mode P)
Question: do C2 upsampling of K5's change in `RegionField`, isotropic 8-neighbour hillslope diffusion in K5 and a 2-receiver D-infinity stream-power pull in K5, each alone and then combined, remove the 814 m pyramids and the 0/45/90-degree valleys of the region bake's S0 without losing 10 km relief?
Hypothesis: C2 upsampling brings the second-derivative jump on the 814 m lines (X8) from 0.74-1.07 to at most 0.10; diffusion rounds the isolated one-cell divide spikes; D-infinity gives valley angles other than 0, 45 and 90 degrees; together they keep 10 km relief within 10 % of main
Constraints: spike branch `spike/k5-defacet` only; each lever on its own switch (default off, bit-identical to main when off); libm only, bit-exact on any thread count (CON-14); bake side only (no change to the runtime B read, the renderer or K7); no measured row before S-Erosion-2 E3 (X8 and the angle-bias metric calibrated, TEST-177); two rounds, then park; the 4-region bench baked per variant
Out of scope: any K7 change (O3), belt variance (O4), lakes, LOD bounds, rivers (rivers off, ADR 0132), the global store bake
Evaluation (quantitative): X8 on M1 and R1h at most 0.10 (TEST-177; the DEM reference below 0.02, SPIKE-143); the valley-angle bias in its band (TEST-177); 10 km relief p50 and p95 of S0 within 10 % of main on M1, R1h, R3a, R3b and F1 (`spikes/erosion-input-sanity/results/raw/measure.py`'s rule; main from today's S0 dumps); values set 2026-11-29 (owner, S-Erosion-2 D1)
Evaluation (visual): look-compare sheets of the variants against main on the fixed poses (top300, oblique30, flank7) and the step sheets with peak, mid and low crops, sun azimuth 315 at 10 degrees; the owner's flight on the 4-region bench, 2026-12-02
Falsifier: X8 above 0.10 on M1 or R1h with C2 upsampling on, or 10 km relief p50 or p95 more than 10 % under main on any of the five windows in the best combination after two rounds, or the valley-angle bias not leaving its band with D-infinity on
Code location: branch `spike/k5-defacet` (throwaway): `RegionField` C2 upsampling (`crates/generators/src/bake/k7.rs`), K5 diffusion and D-infinity in `crates/generators/src/bake/carve.rs`; spike-only switches PLANET_SPIKE_C2, PLANET_SPIKE_DIFF, PLANET_SPIKE_DINF, part of the region identity
Time box: 2 rounds (S-Erosion-2 E4 park cell)

# SPIKE-145: the K5 de-faceting levers

## Status (2026-11-30)
- Rounds 1 and 2 are run (the time box is two rounds). Measured on S0 of the five windows (M1, R1h, R3a, R3b, F1; 8,160 L cells a side, counted box 1600..6560; E2's dumps and `measure.py`), X8 as the registered `lattice_excess_at` period 8 over land (`crates/cache/examples/x8_check.rs`, equal to `raw/x8.py`). Main's S0: X8 0.61 / 0.74 / 1.02 / 1.11 / 1.05; the 1.03-1.05 of TEST-177's calibration is the 256 x 256 fixture, not these windows.
- No look-compare sheets, bench or owner sheet yet: they wait for the lead's call on the relief result below.

## Round 1: each lever alone, then combined (K5 levers on the serial carve; main in the first row)
| Variant | X8 M1 / R1h / R3a / R3b / F1 | 10 km relief p50 (m) M1 / R1h / R3a / R3b / F1 | p95 (m) M1 / R1h / R3a / R3b / F1 |
|---|---|---|---|
| main | 0.61 / 0.74 / 1.02 / 1.11 / 1.05 | 2399 / 432 / 44 / 79 / 64 | 3046 / 1277 / 420 / 298 / 204 |
| c2 (B-spline read) | 0.42 / 0.52 / 0.70 / 0.83 / 0.76 | 2418 / 438 / 45 / 80 / 65 | 3088 / 1289 / 422 / 311 / 214 |
| diffusion 0.05 on the surface | 0.12 / 0.15 / 0.51 / 0.90 / 0.45 | 1979 / 354 / 37 / 57 / 45 | 2593 / 1076 / 396 / 250 / 173 |
| D-infinity | 0.56 / 0.71 / 0.97 / 1.09 / 1.02 | 2377 / 420 / 44 / 77 / 63 | 2999 / 1279 / 418 / 294 / 203 |
| all three | 0.20 / 0.14 / 0.16 / 0.48 / 0.13 | 1969 / 343 / 37 / 56 / 45 | 2579 / 1075 / 394 / 245 / 173 |
- C2 and D-infinity cost no relief (within +5 % and -3 %) and cut X8 by 30 % and 4-8 %. Diffusion on the surface is the only lever that moves X8 far, and takes 15-30 % of relief (the surface's own ridges are rounded). M1 combined X8 (0.20) is above diffusion alone (0.12): the B-spline's overshoot beside steps adds second difference there (no min/max clamp).

## Round 2: the diffusion acts on the change since the start of the carve (C2 and D-infinity on)
| Variant | X8 M1 / R1h / R3a / R3b / F1 | p50 relief against main M1 / R1h / R3a / R3b / F1 | p95 relief against main M1 / R1h / R3a / R3b / F1 | M1 closed basins, depth p95 |
|---|---|---|---|---|
| r2a kappa 0.10 | 0.006 / 0.014 / 0.060 / 0.233 / 0.063 | 0.98 / 0.84 / 0.89 / 0.67 / 0.73 | 0.98 / 0.99 / 0.96 / 0.77 / 0.81 | 31.5 %, 773 m |
| r2b kappa 0.30 | 0.007 / 0.006 / 0.010 / 0.023 / 0.010 | 1.02 / 0.80 / 0.84 / 0.58 / 0.66 | 1.03 / 1.02 / 0.94 / 0.66 / 0.71 | 40.3 %, 1067 m |
(main: 25.2 % and 584 m; E2's S0 criteria were 25.2 % and 600 m.)

## Reading (numbers, not a verdict on the look)
- The X8 gate is met with room: 0.006-0.014 on M1 and R1h in both rows (gate 0.10), 0.01-0.06 on R3a and F1; only r2a on R3b stays above (0.23).
- The relief gate (10 km p50 and p95 within 10 % of main on all five windows) fails in both rows on the lowland windows: p50 R1h 0.84 / 0.80, R3a 0.89 / 0.84, R3b 0.67 / 0.58, F1 0.73 / 0.66; M1 passes (0.98-1.03). The diffused change is mostly valley incision, so the diffusion shallows the valleys: relief that sits in the incision (R3b, F1) is lost most.
- X8 is far below its gate at kappa 0.10 and 0.30, so the trade is not at its edge: a smaller kappa (0.02-0.04 on the change) should keep X8 near 0.1 and lose a fraction of the relief; it is not measured (the time box was two rounds).
- Closed basins in M1 S0 rise with the diffusion (31.5 %, 40.3 % against 25.2 %) and the basin depth p95 (773, 1067 m against 584 m): a side effect on a number E2 gated; D-infinity alone leaves it near main (27.3 %, 559 m).
- Under the Falsifier as written (relief more than 10 % under main on any window in the best combination after two rounds) the hypothesis is rejected for these two rows; whether a third, weaker row is allowed is the lead's call.

## Visuals
None yet (no sheet has run).
