# S-Erosion-4 E3: record (2 rounds, parked 2026-12-01)
Mode P at its round limit. Parked on the owner's word (2026-12-01, after Carbon's contrast review): close S-Erosion-4 with E3 parked, r4e leads (not r5c); the next sprint tests K5 and K7 coupled on B + L. Nothing is promoted; today's base stays. Research: `spikes/k5-trunks/results/results.md` (SPIKE-147), branch `spike/k5-defacet`. Reviews: lanes digest `review/s4-e3-review-2026-12-01.md`, `review/fable-s4-e3-review-2026-12-01.md`, `review/s4-e3-carbon-check-2026-12-01.md`, `review/s5-promote-proposal-merged-2026-12-01.md`, `review/fable-s5-proposal-review-2026-12-01.md`; Carbon `C:/dev/ag_serious-planet-builder/review/s5-promote-proposal-contrast-2026-12-01.md`.

| Criterion | Class | Value and date set | main | r4e | r5c | Verdict |
|---|---|---|---|---|---|---|
| X8 convex / concave, M1 | dom | <= 0.30 / 0.19 (TEST-179, TEST-181, 2026-12-01) | 0.53 / 0.68 | 0.022 / 0.105 | 0.014 / 0.035 | pass / pass |
| X8 convex / concave, R1h | dom | as above | 0.67 / 0.79 | 0.060 / 0.208 | 0.029 / 0.086 | fail / pass |
| X8 convex / concave, R3b | dom | as above | 1.14 / 1.07 | 0.584 / 0.635 | 0.508 / 0.599 | fail / fail |
| 10 km relief p50 and p95, five windows | num | within 10 % of main (2026-12-01) | - | p50 0.92-0.97 | p50 0.92-0.96; p95 0.95-0.98 (Fable's read, not in the package) | pass / pass on p50; p95 not in the package |
| M1 closed basins | num | <= 25.2 % (2026-12-01) | 25.2 % | 16.3 % | 16.3 % | pass / pass |
| mean fill depth over land, basins > 500 m, worst deepening | num | <= 64.5 m, <= 152, <= 500 m (2026-12-01) | 64.5 m, 152, - | 25.1 m, 4, 327 m | 19.8 m, 2, 336 m | pass / pass |
| bench lakes per region | num | <= 2 x main (2026-12-01) | 48 / 33 / 62 / 57 | 53 / 32 / 59 / 53 | 53 / 32 / 58 / 54 | pass / pass |
| look | look | sheets and flight (2026-12-05) | - | the package: the lowland flatter with a fine ripple, alike in both | the lead's and Fable's reviews (2026-12-01): the trunk trench stronger, s143 softer | park (owner, 2026-12-01) |

- Before round 1: `local.labels`' wall at catchment divides is not R3b's cause (r4e 0.6192 with the labels, 0.6189 without); the labels stay.
- Round 1 (r5a-r5c): the tail alone does nothing (the change diffusion's fill part is damped as `kappa / (1 + area / a_hill)`, `defacet.rs:206` on the spike branch); the slope bevel on trunks fixes M1 and R1h at 3-5 % of M1's relief.
- Round 2 (r6a-r6c): the change bevel does nothing (a lowland cell is over the channel threshold almost everywhere: no banks).
- R3b's lattice is in K5's regional change itself (its base reads X8 0.002), not in trunks or divides.
- Emulated on the dumps, not a row (Fable): a 3 x 3 binomial on K5's change before the C2 read (b121) passes every X8 gate on all five windows (r5c + b121 R3b 0.049 / 0.107; r4e + b121 0.058 / 0.118) and fails the relief gate as set (r5c + b121 F1 p50 0.872, R3b 0.893; r4e + b121 R3b 0.891).
- The lowland relief gate keeps part of the artifact: the one-cell lattice carries 6-8 m of main's 44-79 m lowland 10 km relief.
- The dumps solve 1,020-cell windows, below S0's converged 1,401 (E2): rows compare on one window, absolutes do not.
- Why park (owner, 2026-12-01): R3b fails every row (CON-31); r5c's bevel strengthens the straight trunk trench (close pose, flank7) and softens s143; an O2-only promote leaves O3 untouched.
- Next round (owner, 2026-12-01): K5 and K7 tested coupled on B + L on a spike branch, flown before any port: r4e + b121 on `zs` before H1 and `lakes_from_hydro` (`region_bake.rs:310`), so lakes and K7 see one surface; K7 with D-infinity, a 2.5-3 cell V stencil and a larger `local_area_cells` (96 today, `tile.rs:135`).

## What stays on the spike branch
- `spike/k5-defacet`: the r5 and r6 switches (`_TAIL`, `_BEVEL`, `_BEVELA`, `_CBEVEL`, `_CBEVELA`, `_NOLABELS`), their tier-A tests, the round tables; nothing is ported to main.
- Dumps: `tmp/explorer-e2/` (main, r4e, r5c); keep until the next round's first read, then delete per the lane rule.
