# S-Erosion-1 E2: park record (2 rounds, 2026-11-29)
Mode P, parked at the two-round cap (lead, DEC explorer-1: A). No variant is named the winner: the owner picks at E3, and the pick may be main with rivers off. Research: `spikes/erosion-input-sanity/results/results.md`, branch `spike/erosion-input-sanity` (tip 534f84ab9).

| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| M1 5 km CV | num | >= 0.30 (owner, 2026-11-28) | main 0.136; b1 0.383; b2 0.427 | b1 pass; b2 pass |
| M1 S0 closed basins | num | <= 10 % (owner, 2026-11-28) | main 25.2 %; b1 17.7 %; b2 36.2 % | b1 fail; b2 fail |
| M1 S0 basin depth p95 | num | <= 200 m (owner, 2026-11-28) | main 584 m; b1 1283 m; b2 1533 m | b1 fail; b2 fail |
| R1h 10 km relief p50 / p95 | num | within 10 % of main (owner, 2026-11-28) | main 432 / 1277 m; b1 329 / 810 m (-24 / -37 %); b2 361 / 1012 m (-16 / -21 %) | b1 fail; b2 fail |
| R3a, R3b, F1 10 km relief | num | within 10 % of main (owner, 2026-11-28) | identical to main (no belt) | pass |
| look: sheets and flight | look | the owner's sheets and flight (2026-12-02) | not judged | open |

## Reading
- Main misses the closed-basin bars by itself (25.2 %, 584 m).
- b1's p95 basin depth is 1283 m against main's 584 m; b2's is 1533 m. Both variants lose R1h relief (16 to 37 %).
- The base has 62-64 % closed land in every variant, so the basin bars depend on the base's drainage, not on the two levers.
- Windows: only R1h is seed 14; M1, R3a, R3b and F1 are seed 15, so the seed 14 flight sees R1h only.

## What stays on the tag
- The switches `PLANET_SPIKE_BELT_LO`, `PLANET_SPIKE_BELT_HI`, `PLANET_SPIKE_STRIKE_S`, `window_dump` and `width_stats` stay on `spike/erosion-input-sanity`; nothing is ported to main.
- Not measured: rivers on against off (waits for `--rivers`), the final surface after K7, the modulation or the stretch alone.
- A third round is the owner's order (the modulation alone, or a drained base).
