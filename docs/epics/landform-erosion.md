# Epic: Landform erosion and live-shore lakes
Created: 2026-11-28
Status: active (owner, 2026-11-28)
Vision: planet-scalable eroded landforms without grid artifacts (ranges, valleys, feathery slopes, alluvial floors), with the ocean and live-editable lakes, ready for materials and scatter.
Unlocks: ground detail, cliffs, instancing, world authoring, rivers after erosion.
Directions:
- valleys, ocean and lakes on; river ribbons and the H1 burn off by default (`--rivers on` and ADR 0129 point 3's code kept);
- the two-grid river limits (814 m H1, 102 m K7) in ADR 0132;
- the grid rule first: no grid stage (814 m K5, 102 m K7) carves 1-cell features or locks to D8 angles; detail under 200 m is runtime detail (GEN-109);
- inland lakes follow shoreline edits live, like the ocean;
- one R&D lane; looks judged on look-compare sheets and 4-region flights.
Non-goals (in docs/parking.md): river ribbons and their tuning; tectonics, isostasy, glacial or coastal erosion, DEM-spectrum matching; post-erosion spline rivers and dam re-flooding.
Exit signal: the seed 14 planet store bakes in 12 GB RAM (bit-exact) and passes a 20-minute flight with no grid pyramids, pixelated gullies or false held-back tiles.

## Target outcomes
| ID | Outcome | Why it matters | Acceptance signal | State |
|---|---|---|---|---|
| O1 | Rivers-off bakes and the kept base | H1 burns scar valley floors | `--rivers off` default (lakes on, ADR 0132); base A kept (owner's look, 2026-11-29) | done (S-Erosion-1) |
| O2 | 814 m de-faceting: no pyramids or 45-degree valleys | the C1 upsampling and K5's diffusion-free D8 stamp 814 m pyramids and ribs | bake-side: C2 upsampling, K5 isotropic diffusion, 2-receiver D-infinity; calibrated facet and angle metrics (TEST-155) pass; 10 km relief within 10 % in the mountains, 0.85-1.15 of main in the lowlands; the owner's look | open |
| O3 | 102 m gullies without pixel steps | K7's D8 cuts 1-cell staircases with levees (frame 24270) | a runtime decode of main's `L` (no re-bake): no 102 m square steps at 400 m-1 km in the owner's flight | in S-Erosion-6 |
| O4 | 300 km belt variance keeping the base's detail | belt height repeats at 300 km | an additive range spine breaks the repetition, close-up features kept | open |
| O5 | Live-editable lake shores | REND-065's frozen wet mask leaves dug bays dry | a bowl mask to the rim and shore wake-up: islands and bays update live | in S-Erosion-6 |
| O6 | Flat dry bowls, rim notches, fake `z <= 0` seas | K5's fill and breach | no inland sub-sea outlet, flat dry lake or sharp rim cut | open |
| O7 | Tight LOD bounds | the 408 m `L` and pin intervals and the `B + L` sum cap gentle ground | no unedited held-back tile on the 4-region flight | in S-Erosion-6 |
| O8 | Store schema, edit model, planet sign-off | disk stores are stale | schema final, edit ADR updated, 12 GB bake, 20-minute flight signed | open |

## Open tensions and guardrails
- O2 paused on main's base (owner, 2026-12-02); O6 is polish before the O8 bake.
- O3 judged at 400 m-1 km slant range; viewer frame time unchanged.

## Sprint steering log
- 2026-11-28 | draft | from the M-Erosion plan: rivers off, ocean and lakes on; O4 added (owner)
- 2026-11-28 | S-Erosion-1 | opened on O1 (owner); 11-29: the base (A) kept, E2 parked, ADR 0132 accepted
- 2026-11-29 | S-Erosion-1 | outcomes re-cut to O1-O8; O1 done: rivers off (#1743) (owner)
- 2026-11-29 | S-Erosion-2 | opened on O2; 11-30: E4 parked after 3 rounds; r3b leads (owner)
- 2026-11-30 | S-Erosion-3 | opened on O2 from r3b; 12-01: E3 parked, the ribs K7's (O3), r4e leads (owner)
- 2026-12-01 | S-Erosion-4 | opened on O2 from r4e; E3 parked after 2 rounds, r4e leads; O2's 3 rounds spent (7 run); next K5 and K7 coupled (owner)
- 2026-12-01 | S-Erosion-5 | opened on O2 and O3 coupled on B + L from r4e, flown before any port (owner)
- 2026-12-02 | S-Erosion-5 | E3 parked, nothing ported; O2 paused on main's base; O3 next as a runtime decode (owner)
- 2026-12-02 | S-Erosion-6 | opened on O3 (runtime upscalers on main's bakes), O7 and O5; O3 stays open on a loss (owner)
