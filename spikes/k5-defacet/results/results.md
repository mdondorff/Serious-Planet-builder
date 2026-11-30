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

## Status (2026-11-29)
- Opened. Until S-Erosion-2 E3 lands (the calibrated X8 and angle-bias metrics, TEST-177) only the switches and their tier-A tests are written; no measured row runs.
- Background and claims to check, not to trust: Carbon's brief `review/epic-update-grid-artifacts-2026-11-29.md` Part A.

## Visuals
None yet (no row has run).
