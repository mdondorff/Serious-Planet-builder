# S-Erosion-2 E4: record (3 rounds, hard stop, parked 2026-11-30)
Mode P at its hard stop. Parked on the owner's word (2026-11-30): `decision: E4 park; r3b leads the next O2 round`. Nothing is promoted; today's base stays. Research: `spikes/k5-defacet/results/results.md`, branch `spike/k5-defacet` (SPIKE-145). Review: lanes digest `review/e4-round2-review-2026-11-30.md`, `review/e4-round3-review-2026-11-30.md`.

| Criterion | Class | Value and date set | main | r3a | r3b | Verdict |
|---|---|---|---|---|---|---|
| X8, M1 | dom | <= 0.10 (TEST-177, 2026-11-29) | 0.61 | 0.108 | 0.088 | fail / pass |
| X8, R1h | dom | <= 0.10 (TEST-177, 2026-11-29) | 0.74 | 0.206 | 0.159 | fail / fail |
| 10 km relief p50 and p95, five windows | num | within 10 % of main (2026-11-29) | - | 0.97-1.01 | 0.95-1.02 | pass / pass |
| M1 S0 closed basins | num | <= 25.2 % (2026-11-30) | 25.2 % | 15.2 % | 14.0 % | pass / pass |
| M1 S0 basin depth p95 | num | <= 600 m (2026-11-30) | 584 m | 786 m | 859 m | fail / fail |
| valley-angle bias | look | the owner's look (2026-11-30; no registrable metric, #1749) | - | judged | judged | park |
| look: sheets and flight | look | the owner's look (2026-12-02) | - | terraces gone close up | the same, smoother | park (owner, 2026-11-30) |

- Rounds: 1 each lever alone (C2 and D-infinity cost no relief, X8 0.42-0.97; surface diffusion 0.05 removes facets, loses 15-30 % relief); 2 all three with diffusion after the sweep (X8 0.006-0.23, relief -10 to -40 %, lakes 6-90 x main); 3 diffusion before the sweep, channel-damped (the table).
- Bench lakes (alpine / hills / piedmont / coast): main 48 / 33 / 62 / 57; r3a 630 / 37 / 450 / 66; r3b 906 / 37 / 611 / 67.
- The owner's look (2026-11-30): r3 removes main's lowland terrace rows at close range (1.8 km pose) and keeps the large-scale layout; the alpine pass lakes (630-906) and the deeper M1 basins speak against promoting today.
- Why park (owner, 2026-11-30): CON-31 stays intact (no exception on numeric gates); no 906 alpine pass lakes on main; no port of an interim serial operator into `solve_rounds_memo` while r3b is one pass from clean.
- Attribution for the next round (owner, 2026-11-30): at the owner's spot (frame 3555) the fine east-west comb ribs along the central valley wall survive in r2b (S0 X8 0.006) and in surface diffusion alone, so that component is K7's (O3, 102 m D8 tributary spacing), not K5's; the next O2 round shows an S0 against B + L stage crop there before smoothing K5 further.

## What stays on the spike branch
- `spike/k5-defacet`: the levers (`defacet.rs`, `carve.rs`; switches `PLANET_SPIKE_C2`, `_DINF`, `_DIFF`, `_DIFF_CHANGE`, `_R3`), 8 tier-A tests, the round tables; nothing is ported to main.
- Benches baked rivers off: lanes digest `sprints/S-Erosion-2-{main,r2a,r2b,r3a,r3b}/`; the pinned build `C:/DEV/SeriousPlanetData/tmp/explorer-e2/r3-planet.exe`; keep until the next O2 round opens.
