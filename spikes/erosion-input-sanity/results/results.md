Opened: 2026-11-28
Question: does a belt amplitude modulation at 25-100 km plus a strike stretch of the ridged band give M1's mountain base ranges and valleys (5 km relief CV >= 0.30, closed basins <= 10 %, p95 depth <= 200 m) without losing 10 km relief on R1h, R3b, R3a and F1 (within 10 %)?
Why it matters: S-Erosion-1 E2, landform-erosion outcome O1; rivers-off bakes make the base the only source of mountain structure.
Time box: 2 rounds or 2.5 lane-days.
Success criteria: the three num bars of the E2 row, on the five windows, S0 level.
Fallback if it fails: report the bars missed and the stage that causes them.
Code location: `spike/erosion-input-sanity`: `crates/cache/examples/window_dump.rs` (base and S0 on the L grid, crop stores), `crates/cache/examples/width_stats.rs`, the switches `PLANET_SPIKE_BELT_LO`, `PLANET_SPIKE_BELT_HI`, `PLANET_SPIKE_STRIKE_S` in `crates/generators/src/classes.rs`; measures `raw/measure.py` (SPIKE-140's rules).

# E2: mountain input sanity, rounds 1 and 2 (status 2026-11-29)

## Method
- Windows: R1h (face 1, seed 14), M1, R3a, R3b, F1 (seed 15; `xtask/src/rivergate.rs`), margin 200, 8,160 x 8,160 L cells of 101.8 m, counted over the inner 4,960 cells.
- S0 is the base's C1 read plus the regional solve's change read at L (`river_gate`'s start surface). Today's main (variant main) reads the base through the C1 read of the lattice (GEN-107), so the order's variant (a) is main.
- Measures as SPIKE-140: CV of the 5 km relief over 25 km blocks; closed basins (fill raising a cell by more than 0.5 m, sets of 16 cells, outlets the sea and the dump border); 10 km relief p50 and p95 (max - min in a 10 km square, land cells, every 7th cell).
- Variants, both on the ridged band and the belt term of e0 (GEN-094, GEN-096, GEN-098):

| Variant | Belt modulation factor | Strike stretch |
|---|---|---|
| b1 | 0.35 to 1 | 2.5 |
| b2 | 0.55 to 1.45 | 4 |

  The factor is a smoothstep of a three-octave fBm at 100, 50 and 25 km on the belt amplitude and the mountain band's amplitude. The stretch divides the warped direction's component off the bisector plane's normal of the two nearest plates by S, so the ridges grow S times along the margin.
- Rivers are off in the sense that no variant touches H1's channels; the rivers on/off rounds wait for `--rivers` (E1).

## Baselines on today's main (S0)
| Window | 5 km CV | Closed basins | Depth p95 | 10 km relief p50 / p95 |
|---|---|---|---|---|
| M1 | 0.136 | 25.2 % | 584 m | 2399 / 3046 m |
| R1h | 0.880 | 6.6 % | 156 m | 432 / 1277 m |
| R3a | 1.217 | 3.0 % | 12 m | 44 / 420 m |
| R3b | 0.820 | 5.3 % | 56 m | 79 / 298 m |
| F1 | 0.564 | 8.6 % | 29 m | 64 / 204 m |
- The gate cell states 0.11, 22.3 %, 536 m for M1 (SPIKE-140: three 100 km squares, GEN-140 off, an older chain run); this run is the whole 505 km box on today's main. The gate stays as written (D1).
- The CV is only meaningful for windows without sea (M1, F1): in R1h, R3a and R3b the sea cells have zero relief.

## Rounds
| Window | Variant | CV (S0) | Closed basins | Depth p95 | 10 km relief p50 / p95 | against main |
|---|---|---|---|---|---|---|
| M1 | b1 | 0.383 | 17.7 % | 1283 m | 1416 / 2581 m | p50 -41 % |
| M1 | b2 | 0.427 | 36.2 % | 1533 m | 1812 / 3513 m | p50 -24 % |
| R1h | b1 | 0.758 | 6.3 % | 126 m | 329 / 810 m | p50 -24 %, p95 -37 % |
| R1h | b2 | 0.807 | 5.9 % | 111 m | 361 / 1012 m | p50 -16 %, p95 -21 % |
| R3a, R3b, F1 | b1, b2 | = main | = main | = main | = main | 0 (no belt in these windows) |

Bars (E2 row): CV >= 0.30 passes in b1 and b2. Closed basins <= 10 % and p95 <= 200 m fail in both (b1 17.7 % and 1283 m, b2 36.2 % and 1533 m; main 25.2 % and 584 m). R1h's relief within 10 % of main fails in both (p50 -24 and -16 %).

## Reading
- The modulation gives the hierarchy (CV 0.13 to 0.38-0.43) and the stretch aligns the ridges (the sheets' B rows, `images/`).
- Closed basins get worse with the amplitude and the stretch: b2 (higher peaks, stronger stretch) 36 % against main's 25 %. A likely cause (not isolated: no run with the modulation or the stretch alone): ridges lengthened along the strike close their valleys at the ends, and M1 has no sea in its window, so every enclosed low is a basin.
- Neither lever drains the base: 62-64 % of M1's base is closed land in every variant (main 61.7 %). K5 and the drains remove 59 % of that area on main, 72 % in b1 and 42 % in b2 (SPIKE-140: 64 %).
- R1h's relief falls in both variants although b2's factor is meant to average 1 (b1's averages 0.67): the factor reaches R1h's belt through the amplitude, and the cause of the remaining 16 % loss is not isolated.
- The stage that makes the pits is the base (routing rule 10): a variant that changes only the amplitude and the planform cannot reach <= 10 % basins; that needs the base to drain (carve time or uplift in belt cores, or a conditioned base) and is not in E2's two levers.

## Sheets
`cargo xtask look-sheet RUN --against DEFAULTS` and `--steps` on the crop stores (`peak`, `mid`, `low` of 128 L cells, chosen on main's S0): `target/review/look/b1-*`, `b2-*`; the base and S0 stages only (the chain's later stages do not exist on main). `images/` holds the M1 and R1h peak crops of both rounds against main.

## Open
- Rivers on against off on R1h and the valley crop: after E1's `--rivers`.
- Not measured: the final surface after K7 (the 10 km relief bar reads S0 here).
