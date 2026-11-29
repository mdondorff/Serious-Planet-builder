Opened: 2026-11-28
Exit: S-Erosion-1 E2 (mode P)
Question: does a belt amplitude modulation at 25-100 km plus a strike stretch of the ridged band give M1's mountain base ranges and valleys without losing 10 km relief elsewhere?
Hypothesis: modulating the belt and band amplitude at 25-100 km and stretching the ridged band along the margin raises M1's 5 km relief CV to at least 0.30, lowers its S0 closed basins to at most 10 % (p95 depth at most 200 m), and leaves R1h, R3b, R3a and F1's 10 km relief within 10 % of main
Constraints: spike branch only (`spike/erosion-input-sanity`); no change on main; two rounds; windows M1, R1h, R3b, R3a, F1; S0 level (no final surface)
Out of scope: rivers on against off (needs E1's `--rivers`), tectonics, C2 upsampling, the K5 drainage fix
Evaluation (quantitative): M1 5 km relief CV, M1 S0 closed-basin share and p95 depth, 10 km relief p50 and p95 on R1h, R3b, R3a, F1 (`raw/measure.py`, SPIKE-140's rules)
Evaluation (visual): `look-sheet --against` and `--steps` on the crop stores (peak, mid, low), `images/`
Falsifier: M1 closed basins above 10 % or p95 depth above 200 m in every round, or R1h's 10 km relief more than 10 % under main
Code location: `spike/erosion-input-sanity` (round 3 tip 6a173f81f; rounds 1 and 2 at 534f84ab9): `crates/cache/examples/window_dump.rs` (base and S0 on the L grid, crop stores), `crates/cache/examples/width_stats.rs`, the switches `PLANET_SPIKE_BELT_LO`, `PLANET_SPIKE_BELT_HI`, `PLANET_SPIKE_STRIKE_S` in `crates/generators/src/classes.rs`; measures in `raw/measure.py`
Time box: 2 rounds or 2.5 lane-days

# E2: mountain input sanity, rounds 1 to 3 (round 3 is the hard stop, 2026-11-29)
Status: round 3 done (hard stop, owner 2026-11-29); rounds 1 and 2 parked at the two-round cap (DEC explorer-1: A). No candidate is named the winner: the owner picks at E3, and the pick may be main with rivers off.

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

## Rounds, side by side with main (S0)
| Bar (E2 row) | Window | main | b1 | b2 | b1 result | b2 result |
|---|---|---|---|---|---|---|
| 5 km relief CV >= 0.30 | M1 | 0.136 | 0.383 | 0.427 | pass | pass |
| closed basins <= 10 % of land | M1 | 25.2 % | 17.7 % | 36.2 % | miss | miss |
| p95 basin depth <= 200 m | M1 | 584 m | 1283 m | 1533 m | miss | miss |
| 10 km relief within 10 % of main | R1h p50 | 432 m | 329 m (-24 %) | 361 m (-16 %) | miss | miss |
| 10 km relief within 10 % of main | R1h p95 | 1277 m | 810 m (-37 %) | 1012 m (-21 %) | miss | miss |
| 10 km relief within 10 % of main | R3a, R3b, F1 | 44 / 79 / 64 m p50 | = main | = main | pass | pass |

- Main misses the first two bars by itself (0.136, 25.2 %, 584 m); that is what E2 was opened on.
- b1's p95 basin depth is 1283 m against main's 584 m, and b2's 1533 m: the variants deepen the worst basins on M1.
- R1h loses 10 km relief in both variants, 16 to 37 %.
- The missed bars: closed basins and p95 depth in both variants; R1h relief in both.
- b1: factor 0.35 to 1 (mean about 0.67), stretch 2.5. b2: factor 0.55 to 1.45, stretch 4.
- R3a, R3b and F1 have no belt, so every number is identical to main.

## Upstream finding
- 62-64 % of M1's base land is in closed basins in every variant (main 61.7 %, b1 64.0 %, b2 62.4 %), so the basin bars depend on the base's drainage, not on the two levers.
- The basin share in S0 is what K5 and the drains leave of the base's pits: they remove 59 % of the basin area on main, 72 % in b1 and 42 % in b2 (SPIKE-140: 64 %).
- A fix belongs at the stage that makes the pits (the base's noise, or K5's carve and uplift in belt cores), not in the amplitude or the planform of the ridges.
- Not isolated (no run with the modulation or the stretch alone): which of the two raises the basin share and the depth in b2.

## Sheets
`cargo xtask look-sheet RUN --against DEFAULTS` and `--steps` on the crop stores (`peak`, `mid`, `low` of 128 L cells, chosen on main's S0): `target/review/look/b1-*` and `b2-*` of the lane's worktree; the base and S0 stages only (the chain's later stages do not exist on main). `images/` holds the M1 and R1h peak crops of both rounds against main.

## Open
- Rivers on against off on R1h: done, `docs/milestones/S-Erosion-1/e2-r1h-valley-rivers-on-off.png` and `raw/rivers-r1h-alpine.txt` (merged 0a4f6fd68).
- Not measured: the final surface after K7 (the 10 km relief bar reads S0 here).
- Channel widths (ADR 0132's claim 3): `raw/width-r1h.txt`.

## Round 3 (owner, 2026-11-29): C1 and C2, the ranges split, no stretch
- The 25-100 km field scales the ridged band's amplitude by `[amp_lo, amp_hi]` and e0's belt term by `[e0_lo, e0_hi]`; the strike stretch is off. C1: amp [0.5, 1.5], e0 [0.9, 1.1]. C2: amp [0.5, 1.5], e0 [0.75, 1.2].
- The spike switches are part of the region identity (`classes::spike_identity` mixed into `region_inputs_id_for`): a commit baked with other values reads `stale`.
- Gates re-set by the owner for round 3 (2026-11-29), S0 on the five windows (`raw/round-c1.txt`, `raw/round-c2.txt`):

| Gate | main | C1 | C2 |
|---|---|---|---|
| M1 5 km CV >= 0.30 | 0.136 | 0.307 pass | 0.351 pass |
| M1 closed basins <= 25.2 % | 25.2 % | 27.9 % fail | 19.6 % pass |
| M1 basin depth p95 <= 600 m | 584 m | 1193 m fail | 534 m pass |
| R3a, R3b, F1 10 km relief within 10 % | - | identical, pass | identical, pass |
| M1 10 km relief p95 >= 0.9 x main | 3046 m | 3714 m pass | 3738 m pass |
| R1h 10 km relief p95 >= 0.9 x main | 1277 m | 1233 m (0.97) pass | 1218 m (0.95) pass |
| R1h 10 km relief p50 >= 0.85 x main | 432 m | 428 m (0.99) pass | 423 m (0.98) pass |
| M1 10 km relief p50 (reported only) | 2399 m | 2212 m (-8 %) | 2110 m (-12 %) |

- Closed basins: the base has 65.6 % (C1) and the S0 27.9 %; C2's S0 19.6 %. The gates pass or fail as listed; no candidate is named the winner.
- Sheets: `images/round3-m1-peak-main-c1-c2.png`, `images/round3-r1h-peak-main-c1-c2.png` (peak crop, hillshade of S0, main / C1 / C2). The crops carry no ground colour, so no difference in them traces to the parked coarse ground-colour blocks. M1's C1 and C2 crops show faint horizontal banding that main's lacks; not measured, not isolated.
- Benches baked rivers off: `digest/sprints/S-Erosion-1-c1/` and `-c2/` (commits: alpine 8377deceb9bdbf17 and 93efc4bd4a4a40e9, hills 48806b0fa9709270 and 24ce984096b32836, piedmont 20628f45df2033f1 and febb4837eb7399ad, coast 0924880f9217c96a and 901653e809f38e83), from the pinned build of tip 6a173f81f.
