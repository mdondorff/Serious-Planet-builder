# SPIKE-153 round 2: attribution of the hills' relief drop, the exponent on K, and E1's landing (spikes lane, 2026-12-06)

Orders: the lead for S-Erosion-8 E1 (attribute hills' -41 % before choosing a calibration; one global constant, no per-region normalisation; D1's bars). Result: E1 landed in #1865 (squash b38ca44b3) with `K5_K_EXPONENT = 0.25`; the owner relaxed D1's M1 closed-basin bar from 23.97 % to at most 25.0 % (2026-12-06, option C). Code of the measures: branch `spike/k5-drivers` (the switch letters `PLANET_SPIKE_K5_DRIVERS=k|u|r|1`, `PLANET_SPIKE_K5_KEXP`, `driver_stats`, `frame_map --cell`); the landed code is the production path in main.

## How the drivers enter the solve (code)
- The runoff weight is the discharge: `route_weighted` (`crates/generators/src/bake/route.rs`) starts every cell with the area `w dx^2`, so the routed area is `Q = sum(w dA)` and the stream power reads `Q^m`: an arid cell erodes less by `w^m`. No further exponent on it (the weight does not multiply K linearly).
- The uplift array is `k_dt * U * taper` and is not scaled by K or by the class factor when it is given (`Rock::uplift`, `carve.rs`); without it the default uplift is scaled by the class factor. So a wide K spread leaves the soft rock low and the hard rock high.
- K5 has no deposition to fill soft-rock lows (ADR 0112).

## Hills' 10 km relief p50: the weight alone (the hills bake with one driver on; main 108.1 m)
| Drivers on | 10 km relief p50 | 2 km p50 | lakes |
|---|---|---|---|
| none (main) | 108.1 m | 27.9 m | 33 |
| all three (K^1) | 63.4 | 17.4 | 26 |
| runoff weight only | 60.7 | 17.4 | 28 |
| K only | 135.1 | 32.8 | 35 |
| uplift only | 113.3 | 27.7 | 27 |
| K and weight | 65.4 | 17.9 | 45 |
| uplift and weight (K off) | 60.4 | 17.0 | 26 |
- Driver statistics (land samples, stride 16; `raw/stats-*.log`): the runoff weight mean / p50 hills 0.116 / 0.071 (precipitation 513 mm, 18.5 C), alpine 1.20, piedmont 3.98, coast 2.90; K = carve x climate_k mean 1.18 / 1.21 / 0.78 / 0.34 (alpine / hills / piedmont / coast); uplift U/K 23 to 27 everywhere but M1 (48). The M1 window (`raw/stats-m1.txt`): K p10 0.19, p90 2.04, mean 1.07; the weight 1.13, flat.
- Verdict: hills' drop is the arid contrast, not a mis-scaling (the weight is 14 x under the default 1 that main uses; the other three regions sit at or above 1 and moved by 5 % or less).

## M1 and R1h S0 reads (`bl_dump --no-k7`, `measure_e5.py`; M1 seed 15, main 23.97 % / 499 m)
| Variant | M1 closed basins | M1 p95 depth | R1h basins |
|---|---|---|---|
| main | 23.97 % | 499 m | 6.51 % |
| runoff weight only | 23.29 % | 479 m | 7.41 % |
| uplift only | 24.05 % | 497 m | 7.51 % |
| K only (K^1) | 29.33 % | 757 m | 7.58 % |
| all three (K^1) | 29.66 % | 750 m | 8.29 % |
| all, K^0.5 | 25.97 % | 615 m | 7.55 % |
| all, K^0.25 | 24.48 % | 533 m | 7.64 % |
| all, K^0.15 | 23.91 % | 505 m | not read |
| all, K^0.1 | 23.77 % | 495 m | 7.87 % |
| all, K^0.05 | 23.57 % | 486 m | not read |
| uplift and weight (K^0) | 23.35 % | 476 m | 8.04 % |
- K is what raises the basins; the slope is about 0.04 points of basin share per 0.01 of q between 0.05 and 0.25 and steeper above. The bar of 23.97 % was crossed at about q 0.16; the owner chose 0.25 with the bar at 25.0 % so that the rock's hardness reads a contrast of about 1.8 (K 0.19 to 2.04 reads 0.66 to 1.19).

## The bench at q = 0.25
| | alpine | hills | piedmont | coast |
|---|---|---|---|---|
| 10 km relief p50 main (S7 bench) | 941.0 m | 108.1 | 543.4 | 48.9 |
| baked by this change before the merge of E2 / E4 (`raw/bench-q0.25-*`) | 936.0 | 61.3 | 529.5 | 53.8 |
| re-baked with the merged build (`raw/bench-q0.25b-*`) | 929.1 | 61.3 | 529.5 | 29.4 |
- Rims under the level: 0 on all four, before and after the merge; lake holes (E4) alpine 949 cells in 1 lake, coast 11,604 cells in 7; the coast's land blocks went from 216 to 525 with E4's sea floor.
- Cost: unchanged from round 1 (about 0 to 1 s and 0 to 10 MiB a region).

## Look
`lanes/digest/look-S-Erosion-8-E1/` (main | E1 | diff, hills and piedmont at 300 km, 30 km and 2 km; `look-review.md` with 4 suspects: more straight parallel east-west water slits on the flatter hills, main's angular peninsula gone in E1, a thin white shore line and a faint grid over E1's deep water, a straight thin line on the hills plateau in both).

## Raw
`raw/`: `measure-per-driver-and-q.txt` (M1 and R1h reads of every variant), `stats-m1.txt`, `stats-r1h.txt`, `stats-<region>.log` (driver statistics), `bench-q0.25-{lake_rims,relief,measure}.txt` (before the merge), `bench-q0.25b-{lake_rims,relief}.txt` (merged build), `hills-variants-relief-<variant>.txt`.
