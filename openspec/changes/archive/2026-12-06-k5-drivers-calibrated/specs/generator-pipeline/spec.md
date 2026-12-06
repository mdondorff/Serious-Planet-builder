## ADDED Requirements

### Requirement: GEN-211 K5's regional solve reads the climate and rock drivers
The region bake's regional solve (K5) SHALL read per regional cell the erodibility of the lithology and the vegetation raised to the preset exponent `K5_K_EXPONENT`, the uplift `U / K` at K 1 and the discharge weight of the climate, as the carve reads them (GEN-123, GEN-127, GEN-129). A spec says so (`k5_drivers`) and its identity carries it, so a commit with the drivers never reads as one without; the production bake always has them.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E1), owner 2026-12-05 (D1: hard bars on M1 and rims) and 2026-12-06 (q = 0.25, the basin bar at most 25.0 %; one global or preset constant, no per-region normalisation, CON-30; looks come from authoring drivers), SPIKE-153, GEN-123, GEN-129, WDEF-019
Detail:
- the exponent is one global preset constant (the Earth preset, in `runoff::constants_identity`, `RUNOFF_VERSION` 2); 0 is the uniform K of 1 bit for bit, 1 the full K of the legacy chain; no per-region value and no floor on the weight; the preset is 0.25 (the owner, 2026-12-06, option C: D1's M1 closed-basin bar relaxed from 23.97 % to at most 25.0 % with the p95 depth bar of 600 m kept, so the rock's hardness reads a contrast of about 1.8: K 0.19 to 2.04 reads 0.66 to 1.19)
- the weight enters as the discharge: `route_weighted` starts every cell with the area `w dx^2`, so the routed area is `Q = sum(w dA)` and the stream power reads `Q^m`: an arid cell erodes less by `w^m`, which is what the runoff of the climate says (SPIKE-153: the hills' 10 km relief p50 108.1 -> 60.4 m comes from the weight alone, K alone gave 135.1 m and the uplift alone 113.3 m)
- the uplift is not scaled by K when given (`Drivers::uplift`), so a wide K spread leaves the soft rock low and the hard rock high; K5 has no deposition to fill soft-rock lows (ADR 0112), and the M1 window's closed basins rise with the exponent (S0, seed 15: q 0 23.35 %, 0.05 23.57 %, 0.1 23.77 %, 0.15 23.91 %, 0.25 24.48 %, 0.5 25.97 %, 1 29.66 %; main 23.97 %): the bar of D1 (23.97 % at the sprint's start, 25.0 % since the owner's decision) reads a missing process, not a wrong K; the preset 0.25 reads 24.48 % and 533 m
- the uniform solve stays for a spec without the flag (the fixtures); a bake refuses a spec whose flag and rock disagree; stores baked before are `stale` (the identity word)

#### Scenario: Arid against humid
- **WHEN** the regional solve of one base runs with a discharge weight of 0.07 and with 2.0
- **THEN** the arid solve lowers the surface by under 0.7 of what the humid one does

#### Scenario: The exponent 0
- **WHEN** the solve runs at the exponent 0 with a varying K and at any exponent with K 1
- **THEN** the surfaces are equal bit for bit, at 1 and at 8 threads
