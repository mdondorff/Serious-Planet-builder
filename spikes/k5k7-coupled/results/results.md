Opened: 2026-12-02
Exit: S-Erosion-5 E3 (mode P)
Question: on a spike branch from r4e, do K5 band-limited to what 814 m resolves (a 3 x 3 binomial on the regional surface before H1 and the lakes, r4e's guard after it, a solve window of 1,401 cells or more) and K7 owning 250 m to 2.5 km (2-receiver D-infinity and a 2.5-3 cell V stencil on its 1-cell D8 stages: the incision, the deposition, the 500 m pre-breach; a local catchment cap of 96, 600 or 1,000 cells inside the tile halo, with a `k_dt` switch against double-cutting K5's valleys) leave B + L without the 814 m lattice, the 102 m one-cell trench and the comb ribs, with relief, basins, lakes and the tile seams kept?
Hypothesis: the lowland lattice that r5c could not reach (R3b X8 0.51-0.62) is K5's regional change at its 814 m cell centres, so a band limit of K5's own surface (b121) removes it where a bevel cannot; the one-cell trench and the comb are K7's D8 stages, which a second receiver and a V stencil widen; the two together beat either alone (rule 10: each row by stage).
Constraints: branch `spike/k5k7-coupled` from r4e on `spike/k5-defacet` (`PLANET_SPIKE_C2 _DINF _DIFF _DIFF_CHANGE _R3 _R4`, kappa 0.12; r5c's tail and bevel off; K5's flood and breach unchanged); every new part on its own env switch, default off and then main's bits, part of the region identity; libm only, bit-exact on any thread count (CON-14); catchment-local or its non-locality named (CON-30); no measured row before D1 (2026-12-03: E3's bars from E1's reads); bake side only (no runtime B read, CreaseBand, renderer); one heavy job at a time with spikes; 2 rounds (park: keep today's).
Out of scope: r5c's tail and bevel; any production port (next sprint, on D2); the runtime B read, CreaseBand (GEN-109), the renderer; belt variance (O4), live lake shores (O5), bowls and rims (O6); the global store bake.
Evaluation (quantitative): D1's bars on E1's reads (X8 by sign calibrated on a B + L background, the 102 m one-cell trench read, the fine band, 10 km and 1-2 km relief, a GLO-30 plains relief read; main's values reported), set by a dated line under this header when D1 is decided (2026-12-03); until then the reference rows are main and r4e (S-Erosion-4: r4e X8 convex / concave M1 0.022 / 0.105, R1h 0.060 / 0.208, R3b 0.584 / 0.635; relief p50 0.92-0.97 of main; M1 basins 16.3 %, mean fill depth 25.1 m, 4 basins over 500 m; bench lakes 53 / 32 / 59 / 53); relief and basin bars as in S-Erosion-4 D1 (relief p50 and p95 within 10 % of main on five windows; M1 basins <= 25.2 %; mean fill depth <= 64.5 m; basins over 500 m <= 152; no basin deepened beyond main's by more than 500 m); E2's rim read (`min(B + L)` on each lake's rim at or above its `level_m`, spill cells excepted); bench lakes <= 2 x main (alpine 96, hills 66, piedmont 124, coast 114); BUILD-052's tile seams in band.
Evaluation (visual): look-compare sheets per round on B + L: frame 24270 (flank7), the 1.8 km close pose, a lowland pose (piedmont or coast bench box, or over R3b), spot 3555 under its recovered sun (local 13:00, declination 38.44), an M1 view; images `lanes/digest/review/images/e7-*`; the owner's look and flight 2026-12-05 (E4).
Falsifier: after two rounds no row meets D1's bars together with the relief, basin, rim, lake and seam gates, or a row that meets them runs only on a form that cannot be made catchment-local (or ported with a halo).
Code location: branch `spike/k5k7-coupled` (throwaway): `crates/generators/src/bake/defacet.rs`, `carve.rs`, `k7.rs`, `deposit.rs`; `crates/cache/src/region_bake.rs`; tier-A tests `crates/generators/tests/defacet.rs`.
Time box: 2 rounds.

# SPIKE-148: K5 and K7 coupled, from r4e

## Status (2026-12-02)
- Opened with S-Erosion-5 (PR #1788). The switches are built and tested first (tier A); no measured row before D1.
- Background to check, not to trust: SPIKE-147's results (`spikes/k5-trunks/results/results.md`: R3b's lattice survives the slope and change bevels and the tail), `docs/archive/S-Erosion-4/`.

## Design
Not yet written.

## Rounds
None run.

## Visuals
None yet.
