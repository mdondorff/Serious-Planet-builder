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

## Round 3 (2026-11-30; the operator fixed at the source, Carbon's review; owner's authorization, the hard stop)
- Operator: the change-diffusion moved to the top of each step (before the routing and the stream-power sweep), the channel-filling part (positive Laplacian of the change) divided by `1 + area / (4 dx^2)`, the D-infinity second receiver read at its new height when the sweep has reached it (the ascending-height sweep was dropped after the numerics review: a cell of a capped-breach depression would be visited before its receiver). Rows r3a kappa 0.05, r3b kappa 0.08, unclamped C2 and D-infinity on. Labels: a net sink of the change; one diffusion fewer than round 2; area up to 5 steps old; serial carve.
| Row | X8 M1 / R1h / R3a / R3b / F1 | p50 relief against main M1 / R1h / R3a / R3b / F1 | p95 relief against main | M1 basins, depth p95 | lakes alpine / hills / piedmont / coast |
|---|---|---|---|---|---|
| main | 0.61 / 0.74 / 1.02 / 1.11 / 1.05 | 2399 / 432 / 44 / 79 / 64 m | 3046 / 1277 / 420 / 298 / 204 m | 25.2 %, 584 m | 48 / 33 / 62 / 57 |
| r3a | 0.108 / 0.206 / 0.44 / 0.68 / 0.47 | 1.01 / 0.99 / 0.98 / 0.97 / 0.97 | 1.00 / 1.01 / 0.99 / 1.00 / 0.99 | 15.2 %, 786 m | 630 / 37 / 450 / 66 |
| r3b | 0.088 / 0.159 / 0.40 / 0.65 / 0.41 | 1.02 / 0.99 / 0.95 / 0.97 / 0.95 | 1.02 / 1.01 / 0.98 / 0.98 / 0.97 | 14.0 %, 859 m | 906 / 37 / 611 / 67 |
- Gates: relief within 10 % on all five windows passes (round 2: lowland p50 0.58-0.89); M1 closed basins <= 25.2 % passes; X8 <= 0.10 on M1 and R1h fails in both (r3b passes M1 at 0.088, R1h 0.159); M1 basin depth p95 <= 600 m fails in both (786, 859 m); lakes are main's ballpark in the hills and the coast and 7 to 19 times main's in the alpine and piedmont boxes (round 2: 63 to 90 times).
- Reading: the operator fix repairs relief and basin share; it does not remove the 814 m lattice at S0 on the lowland windows (X8 0.16-0.21 on R1h, 0.40-0.68 at R3a, R3b, F1) and leaves deeper basins. On the final surface (B + L + CreaseBand) at 1.8 km over a terrace slope in the alpine box, main's regular terrace rows are gone in both rows and the lowland reads smooth with fine wrinkles; one stepped edge of about 1 km is left in r3a (look item for the owner; `look-S-Erosion-2-E4-r3/`).
- The Falsifier as written (X8 above 0.10 on M1 or R1h, or relief more than 10 % under main) holds on X8 for both rows after the last round; the lead's park follows unless the owner reads the look differently.

## Visuals
The sheets and stage sheets of rounds 2 and 3 are in `lanes/digest/look-S-Erosion-2-E4-r2/` and `look-S-Erosion-2-E4-r3/` (outside the repository; the owner's images are in `lanes/digest/review/images/`, `e4-r2-*` and `e4-r3-*`).
