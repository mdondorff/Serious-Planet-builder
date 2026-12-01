Opened: 2026-12-01
Exit: S-Erosion-4 E3 (mode P)
Question: starting from r4e, which two culprits leave K5's 814 m lattice on the lowland and mountain windows (X8 on R1h 0.126, R3b 0.62), and does removing each leave relief, basins and lakes inside their bars: (a) high-drainage trunks that still cut a one-cell (814 m) groove, the undiffused last step 19 included, against a valley of 2-2.5 cells with a bank bevel; (b) the zero-flux wall that `local.labels` puts along catchment divides, against a halo exchange on the round solver's tiles?
Hypothesis: (a) is the main culprit on the concave side of X8 (R1h concave 0.207, convex 0.059): a trunk's incision of the last sweeps stays one cell wide; a tail diffusion after step 19 with the guard and a bank-slope limiter next to the trunks widen it without lowering relief by more than 10 %. (b) matters on R3b (X8 0.23 without the labels in r2a, 0.62 with them in r4e): the wall leaves the divide cells undiffused, which the read of r4e without `local.labels` shows first.
Constraints: branch `spike/k5-defacet` from r4e (`PLANET_SPIKE_C2 _DINF _DIFF _DIFF_CHANGE _R3 _R4`, kappa 0.12; the cutoff and the ramp are off); every new part on its own env switch, default off and then main's bits; libm only, bit-exact on any thread count (CON-14); catchment-local or its non-locality named (CON-30); bake side only, no K7 change; no measured row of a new lever before spikes' E1 (TEST-181: the corrected basin reads and the X8 valley-floor case) lands; the read of r4e on R3b with and without `local.labels` (a read of r4e) may run now; 2 rounds (S-Erosion-4 E3 park cell).
Out of scope: any K7 change (O3, the comb ribs included), the runtime B read, the renderer, belt variance (O4), lakes beyond K5's own sills (O5, O6), deleting river code, the global store bake.
Evaluation (quantitative): X8 <= 0.10 on M1, R1h and R3b (TEST-177; by sign if E1 says so; r4e 0.057, 0.126, 0.62; main 0.61, 0.74, 1.11); X8 convex in its band -1 to 0.30 (TEST-179; r4e 0.022 on M1, 0.060 on R1h); 10 km relief p50 and p95 within 10 % of main on M1, R1h, R3a, R3b, F1 (r4e 0.92-0.98); M1 closed basins <= 25.2 % (r4e 16.3 %); mean fill depth over land <= 64.5 m (r4e 25.1 m); basins deeper than 500 m <= 152 (r4e 4); no basin deepened beyond main's by more than 500 m; bench lakes at most 2 x main per region (alpine 96, hills 66, piedmont 124, coast 114; r4e 53, 32, 59, 53) (D1 of S-Erosion-4, 2026-12-01).
Evaluation (visual): look-compare sheets per round, round 1 included: main | r4e | the round's rows on a lowland pose (the piedmont or coast bench box, or over R3b) and an M1 view, the 1.8 km close pose inside the alpine box (-36.288, -161.820, heading 124.4, pitch 25) and spot 3555 under its recovered sun (local 13:00 at the anchor, declination 38.44); the owner's look 2026-12-05.
Falsifier: after two rounds no row meets every gate above (X8 on M1, R1h and R3b, X8 convex, relief, M1 basins, mean fill depth, deep basins, deepening, bench lakes), or a row that meets them cannot be made catchment-local or ported with a halo.
Code location: branch `spike/k5-defacet` (throwaway): `crates/generators/src/bake/defacet.rs` and `carve.rs`; tier-A tests `crates/generators/tests/defacet.rs`.
Time box: 2 rounds.

# SPIKE-147: the K5 round from r4e

## Status (2026-12-01)
- Opened with S-Erosion-4. E1 landed (#1785, #1786); rounds 1 and 2 are run (below).
- Background to check, not to trust: `docs/archive/S-Erosion-3/E3-record.md`, SPIKE-146's results (`spikes/k5-sills/results/results.md`), the lanes digest reviews of 2026-12-01.

## The read of r4e on R3b with and without `local.labels` (before any new lever)
Run 2026-12-01 on the saved row `r4e` (kappa 0.12, with the labels) against `r4enl` (the same row with `PLANET_SPIKE_NOLABELS=1`: the diffusion's stencil crosses the catchment divides; the pit fill, the guard and D-infinity's catchment rule stay). S0 of the five windows (X8 and X8 convex the registered functions):
| Row | X8 M1 / R1h / R3a / R3b | X8 convex M1 / R1h / R3a / R3b | M1 basins, depth p95 | relief p50 M1 / R1h / R3a / R3b (m) |
|---|---|---|---|---|
| r4e (labels) | 0.0565 / 0.1257 / 0.3644 / 0.6192 | 0.0219 / 0.0598 / 0.2625 / 0.5839 | 16.3 %, 722 m | 2328 / 416 / 41 / 76 |
| r4enl (no labels) | 0.0555 / 0.1209 / 0.3560 / 0.6189 | 0.0208 / 0.0540 / 0.2466 / 0.5831 | 16.1 %, 726 m | 2326 / 416 / 41 / 76 |
- The wall along the divides is not what holds R3b: X8 0.6192 with the labels and 0.6189 without; M1, R1h and R3a move by 0.001-0.008. So culprit (b) does not explain R3b's 0.62 against r2a's 0.23. What differs in r2a is that its diffusion ran after each step's sweep, so the last step's groove was diffused too (and it cost 33 % of R3b's relief): that points at culprit (a), the undiffused step 19, to be tested when E1 lands.
- Consequence for E4: the zero-flux wall costs about 0.005 of X8 at most; a halo exchange would buy that and no more; the labels stay in the design.

## Design
Not yet written.

## Rounds (2026-12-01; windows: the E2 dumps, 8,160 x 8,160 L cells of 101.8 m, margin 200, counted box L 1600-6560; X8 by sign `x8_read`, basin reads `basin_read`, relief `measure.py`)
| Row | X8 convex / concave M1 | R1h | R3b | M1 mean fill depth, basins > 500 m, deepening | relief p50 share M1 / R1h / R3a / R3b / F1 |
|---|---|---|---|---|---|
| main | 0.53 / 0.68 | 0.67 / 0.79 | 1.14 / 1.07 | 64.5 m, 152 | - |
| r4e | 0.022 / 0.105 | 0.060 / 0.208 | 0.584 / 0.635 | 25.1 m, 4, 327 m | 0.97 / 0.96 / 0.93 / 0.96 / 0.92 |
| r5a: r4e + tail 1 | 0.022 / 0.099 | 0.051 / 0.189 | 0.533 / 0.610 | 25.8 m, 4, 339 m | same |
| r5b: + slope bevel 0.10 (trunk 64 cells) | 0.020 / 0.076 | 0.037 / 0.115 | 0.571 / 0.628 | 18.9 m, 2, 329 m | 0.94 / 0.96 / 0.93 / 0.96 / 0.92 |
| r5c: tail + slope bevel | 0.014 / 0.035 | 0.029 / 0.086 | 0.508 / 0.599 | 19.8 m, 2, 336 m | 0.94 / 0.96 / 0.93 / 0.96 / 0.92 |
| r6a: r5b + change bevel 0.2 | 0.020 / 0.076 | 0.037 / 0.114 | 0.575 / 0.631 | 18.9 m, 2, 328 m | 0.94 / 0.96 / 0.91 / 0.95 / 0.91 |
| r6b: r5b + change bevel 0.4 | 0.020 / 0.075 | 0.036 / 0.111 | 0.582 / 0.634 | 18.9 m, 2, 328 m | 0.94 / 0.96 / 0.91 / 0.95 / 0.89 |
| r6c: change bevel 0.3, channels of 16 cells | 0.022 / 0.103 | 0.058 / 0.204 | 0.587 / 0.636 | 25.0 m, 4, - | 0.97 / 0.96 / 0.93 / 0.95 / 0.91 |
- Round 1 = r5a, r5b, r5c; round 2 = r6a, r6b, r6c (the time box). Bench lakes of r5c (alpine / hills / piedmont / coast): 53 / 32 / 58 / 54 (bars 96 / 66 / 124 / 114; main 48 / 33 / 62 / 57).
- Culprit (b), the zero-flux wall at the divides: not a cause (R3b 0.6192 with the labels, 0.6189 without).
- Culprit (a), the trunk groove: right for M1 and R1h (the slope bevel; r5c M1 0.035, R1h 0.086 concave, inside the sign gates), not for R3b (0.51-0.62 convex, 0.60-0.64 concave in every row, gates 0.30 and 0.19): R3b has no trunk to bevel, its base has no lattice (X8 0.002), so the lattice is in K5's regional change at the 814 m cell centres. The tail alone does nothing (the damping); the change bevel does nothing (a lowland cell has a drainage area over the channel threshold everywhere, so there is no bank).
- Gates after two rounds: X8 by sign on M1 and R1h passes in the slope-bevel rows; **R3b fails every row**; relief within 10 % passes (F1 0.89-0.92 is the closest); the basin reads and the bench lakes pass.
- Next candidates, not run (rounds used): a pre-smoothing of K5's regional change before the C2 read (a 3 x 3 binomial pass in `RegionField`), or a diffusion confined to low-relief cells; both trade relief.
- Look (the owner's, 2026-12-05): `lanes/digest/look-S-Erosion-4-E3/` (main | r4e | r5c on the lowland pose over the piedmont box, the close pose, spot 3555, the alpine bench poses and the stage sheets of M1's p3 and the R1h places). In the lowland pose the hills read flatter than main's with a fine ripple on the slopes in r4e and r5c alike.

## Visuals
The sheets and stage sheets are in `lanes/digest/look-S-Erosion-4-E3/` (outside the repository; the owner's images are in `lanes/digest/review/images/e6-r2-*`).
