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
Non-goals (docs/parking.md): underwater erosion, planets without a sea (see O11); river ribbons; tectonics, isostasy, glacial or coastal erosion, DEM-spectrum matching; spline rivers, dam re-flooding.
Exit signal: the seed 14 planet store bakes in 12 GB RAM (bit-exact) and passes a 20-minute flight with no grid pyramids, pixelated gullies or false held-back tiles.

## Target outcomes
| ID | Outcome | Why it matters | Acceptance signal | State |
|---|---|---|---|---|
| O1 | Rivers-off bakes and the kept base | H1 burns scar valley floors | `--rivers off` default (ADR 0132); base A kept | done (S-Erosion-1) |
| O2 | 814 m de-faceting: no pyramids or 45-degree valleys | K5's D8 stamps 814 m pyramids and ribs | calibrated facet and angle metrics (TEST-155), relief kept; look | dropped (infeasible here) |
| O3 | 102 m gullies without pixel steps | K7's D8 cuts 1-cell staircases with levees (frame 24270) | a runtime decode of main's `L` (no re-bake): no 102 m square steps at 400 m-1 km in the owner's flight | done (S-Erosion-7) |
| O4 | 300 km belt variance keeping the base's detail | repetitive, uniform mountains seen from 300 km up | an additive range spine breaks the uniformity | dropped (no clear win) |
| O5 | Live-editable lake shores | REND-065's frozen wet mask leaves dug bays dry | islands and bays update live | done (S-Erosion-6) |
| O6 | Flat dry bowls, rim notches, fake `z <= 0` seas | K5's fill and breach | no inland sub-sea outlet, flat dry lake or sharp rim cut | done (S-Erosion-8) |
| O7 | Tight LOD bounds | the 408 m `L` and pin intervals cap gentle ground | no unedited held-back tile in flight | done (S-Erosion-6) |
| O9 | K2 drivers in the production bake; one bake path | K5 runs with `Drivers::default()` in `solve_region` (uniform K, U, runoff); legacy paths hid it | a K1-K8 audit finds no silent default; arid erodes less than humid; legacy paths removed | done (S-Erosion-8) |
| O10 | Bake-side grid and valley causes | faults the O8 bake would store | no base pit or flat land shelf, graded valleys, no spill square or lake step, a seam rule | done (S-Erosion-9) |
| O8 | Store schema, edit model, planet sign-off | disk stores are stale | schema final, edit ADR updated, 12 GB bake, 20-minute flight signed | open |
| O11 | Hand over erosion under the sea and planets without a sea | erosion stops at the sea level; neither is built here | each is done or has its own epic or sprint row; this epic MUST NOT close before (owner, 2026-12-31) | open |

## Open tensions and guardrails
- O3 judged at 400 m-1 km slant range; viewer frame time unchanged.
- O8 waits for ground-textures O1-O4 and returns as the gate before its O5 (owner, 2026-12-07); pre-bake list: docs/status.md.

## Sprint steering log
- 2026-11-28..12-04 | S-Erosion-1 to 7 | O1, O5, O7 done; O2 dropped; O3 as a runtime decode (owner)
- 2026-12-05 | S-Erosion-7, 8 | O3 done; O4 dropped; O9 added (owner)
- 2026-12-06 | S-Erosion-8, 9 | O6, O9 done; O10 added (owner)
- 2026-12-07 | S-Erosion-9 | O10 done; O8 deferred, see guardrails (owner)
- 2026-12-16 | S-GroundTex-8 | opened on O8: E3 local relief; lake extent and sill on the final surface is O8's target (owner)
- 2026-12-17 | S-GroundTex-8 | E3 parked: port by ADR 0144; O8 open
- 2026-12-17 | S-Erosion-10 | opened on O8: relief port, ADR 0144
- 2026-12-21 | S-Erosion-10 | closed, O8 open
- 2026-12-31 | none | O11 added (owner)
