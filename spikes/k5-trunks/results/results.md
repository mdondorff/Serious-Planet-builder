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
- Opened with S-Erosion-4. Until spikes' E1 lands only the read of r4e on R3b with and without `local.labels`, the design below, the operators and their tier-A tests exist; no measured row of a new lever has run.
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

## Rounds
None run.

## Visuals
None yet.
