# S-Erosion-1 E2: record (3 rounds, hard stop, 2026-11-29)
Mode P at its hard stop (3 rounds). No candidate is named the winner: the owner picks at E3, and the pick may be main with rivers off. Research: `spikes/erosion-input-sanity/results/results.md`, branch `spike/erosion-input-sanity` (tip 6a173f81f; round 3's code, identity switches and measures).
Candidates, strike stretch off: C1 `amp` [0.5, 1.5], `e0` [0.9, 1.1]; C2 `amp` [0.5, 1.5], `e0` [0.75, 1.2] (the 25-100 km field scales the ridged band's amplitude and e0's belt term separately).

| Criterion | Class | Value and date set | main | C1 | C2 | Verdict |
|---|---|---|---|---|---|---|
| M1 5 km CV | num | >= 0.30 (2026-11-28) | 0.136 | 0.307 | 0.351 | pass / pass |
| M1 S0 closed basins | num | <= 25.2 % (2026-11-29) | 25.2 % | 27.9 % | 19.6 % | fail / pass |
| M1 S0 basin depth p95 | num | <= 600 m (2026-11-29) | 584 m | 1193 m | 534 m | fail / pass |
| 10 km relief R3a, R3b, F1 | num | within 10 % of main (2026-11-29) | - | identical | identical | pass / pass |
| 10 km relief p95, M1 | num | >= 0.9 x main (2026-11-29) | 3046 m | 3714 m | 3738 m | pass / pass |
| 10 km relief p95, R1h | num | >= 0.9 x main (2026-11-29) | 1277 m | 1233 m (0.97) | 1218 m (0.95) | pass / pass |
| 10 km relief p50, R1h | num | >= 0.85 x main (2026-11-29) | 432 m | 428 m (0.99) | 423 m (0.98) | pass / pass |
| look: sheets and flight | look | the owner's sheets and flight (2026-12-02) | - | lost the base's local detail | lost the base's local detail | owner: base kept (2026-11-29) |

- M1 10 km relief p50, reported only: main 2399 m, C1 2212 m (-8 %), C2 2110 m (-12 %).
- Rounds 1 and 2 (b1, b2, strike stretch on) under the earlier bars: CV passed; closed basins (17.7 % and 36.2 %) and R1h relief (-16 to -37 %) missed; b1's p95 basin depth was 1283 m. Under the re-set gates they also fail p95 basin depth and R1h relief.
- Look attribution: the crops (`images/round3-*`, hillshade of S0, 128 cells) carry no ground colour, so none of their differences traces to the parked coarse ground-colour blocks; the 300 km colour look is not in them. In M1's C1 and C2 crops faint horizontal banding shows that main's lacks; not measured.
- Windows: only R1h is seed 14; M1, R3a, R3b and F1 are seed 15, so the seed 14 flight sees R1h only.
- Measures are S0 on the five windows (the final surface after K7 is not measured).

- Owner look (2026-11-29): the base is better; it has more small features and places that look better at lower altitudes. The global-scale variance of b1, C1 and C2 is promising but lost the base's interesting places. Next: a global variance that keeps the base's local detail (the range spine, the epic's O1 alternative).

## What stays on the spike branch
- The spike switches (`PLANET_SPIKE_AMP_LO/HI`, `_E0_LO/HI`, `_STRIKE_S`, in the region identity), `window_dump`, `width_stats`, `commit_ground`; nothing is ported to main.
- Benches baked rivers off: `digest/sprints/S-Erosion-1-c1/` and `-c2/` from the pinned build in the worktree `.claude/worktrees/e2-round3`; do not prune it before the owner's look.
