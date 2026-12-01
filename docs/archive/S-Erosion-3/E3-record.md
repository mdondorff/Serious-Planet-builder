# S-Erosion-3 E3: record (2 rounds, parked 2026-12-01)
Mode P at its round limit. Parked on the owner's word (2026-12-01): `decision: E3 park; r4e leads the next O2 round`. Nothing is promoted; today's base stays. Research: `spikes/k5-sills/results/results.md` (SPIKE-146), branch `spike/k5-defacet`. Reviews: lanes digest `review/s3-e3-review-2026-12-01.md`, `review/fable-s3-e3-review-2026-12-01.md`, `review/s3-e3-compare-reviews-2026-12-01.md`.

| Criterion | Class | Value and date set | main | r4d | r4e | Verdict |
|---|---|---|---|---|---|---|
| X8, M1 | dom | <= 0.10 (TEST-177, 2026-11-29) | 0.61 | 0.070 | 0.057 | pass / pass |
| X8, R1h | dom | <= 0.10 (TEST-177, 2026-11-29) | 0.74 | 0.158 | 0.126 | fail / fail |
| X8 convex, M1 and R1h | dom | in -1..0.30 (TEST-179, 2026-11-30) | 0.53 / 0.67 | 0.029 / 0.082 | 0.022 / 0.060 | pass / pass |
| 10 km relief p50 and p95, five windows | num | within 10 % of main (2026-11-30) | - | 0.95-0.98 | 0.92-0.98 | pass / pass |
| M1 S0 closed basins | num | <= 25.2 % (2026-11-30) | 25.2 % | 16.2 % | 16.3 % | pass / pass |
| M1 S0 basin depth p95 | num | <= 600 m (2026-11-30) | 584 m | 711 m | 722 m | fail / fail |
| bench lakes per region | num | <= 2 x main (D1, 2026-11-30) | 48 / 33 / 62 / 57 | - | 53 / 32 / 59 / 53 | - / pass |
| look | look | sheets, spot 3555, flight (2026-12-04) | - | - | terraces gone close up | park (owner, 2026-12-01) |

- Round 1 (r4a-r4c): the sill guard, the catchment-local stencil and the pit fill took the M1 basin depth from 859 to 700 m; the diffusion cutoff cost X8; the headwater ramp took the depth under 600 m but raised X8 and relief by 10-15 %: dropped.
- Round 2 (r4d, r4e): no cutoff, no ramp; r4e passes all but X8 on R1h and the basin depth.
- The basin-depth p95 is mis-specified (taken over basin cells only, so removing shallow basins raises it): over all land r4e reads p98.74 541 m (main 584), mean fill depth 25.1 m (main 64.5), basins deeper than 500 m 4 (main 152). 4.5 % of land is deeper than in main (up to 1,185 m), all of it over 500 m inside main's own 7 deep basins: no new deep basin.
- X8 on R1h: the residue is concave at K5 cell-centre phases (concave 0.207, convex 0.059; the base 0.006): the floors of K5's one-cell valleys registered to the 814 m grid, part of O2's target. The lattice is strongest on the ungated lowland windows: X8 R3a / R3b / F1 0.36 / 0.62 / 0.36.
- The look (owner, 2026-12-01): the terrace fields are gone at close range, main's lakes are back; straight 814 m knob lines remain (the close pose's lower left, the flank7 lowland).
- Why park (owner, 2026-12-01): two numeric gates miss (CON-31); a round 3 at kappa 0.16 would push F1's p50 relief to about 0.89; the port into the round solver exists on paper only.
- Next O2 round (owner, 2026-12-01): basin bars from main (mean fill depth over land <= 64.5 m, basins deeper than 500 m <= 152, no basin deepened beyond main's by more than 500 m); X8 <= 0.10 kept pending a TEST-155 case of a smooth valley field registered to the lattice; R3b gated; a lowland pose and an M1 view on the sheets; S0's window dependence traced (time box 30 min, likely GEN-172's window cut); the trunk groove and `local.labels` tested as culprits.

## What stays on the spike branch
- `spike/k5-defacet`: the round-4 operator (`_R4`: guard, local stencil, pit fill; ramp and cutoff switches), its tier-A tests, the round tables; nothing is ported to main.
- Benches and dumps: lanes digest `sprints/S-Erosion-3-*`, `tmp/explorer-e2/`; keep until the next O2 round opens.
