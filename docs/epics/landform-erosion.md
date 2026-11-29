# Epic: Landform erosion and live-shore lakes
Created: 2026-11-28
Status: active (owner, 2026-11-28)
Vision: planet-scalable eroded landforms (ranges with valleys, ridges, dendritic slopes, alluvial floors) with the ocean and live-editable inland lakes, ready for materials and scatter.
Unlocks: ground detail, cliffs, instancing, world authoring, rivers after erosion.
Directions:
- valleys, ocean and inland lakes on; procedural river ribbons and the H1 trench burn off by default; `--rivers on` and ADR 0129 point 3's river code stay compiled and tested (no river code deleted);
- the two-grid river limits (814 m H1, 102 m K7) recorded in ADR 0132, next to ADR 0129;
- input sanity before downstream tuning: mountain belts get ranges and valleys, then the base is frozen; stop at good enough;
- inland lakes follow shoreline edits live, as the ocean does;
- one R&D lane at a time; looks judged on step sheets and multi-region flights (`regions.toml`).
Non-goals (parked in docs/parking.md):
- procedural river ribbons, river width tuning, trunk bed smoothing, river stitching across cube faces;
- tectonic simulation, volcanic arcs, isostasy, glacial or coastal erosion, DEM-spectrum matching on raw noise;
- post-erosion spline rivers (`docs/design/rivers-after-erosion.md`) and water-level re-flooding on dam edits (world authoring).
Exit signal: the full seed 14 planet store bakes within 12 GB RAM (bit-exact) and passes a 20-minute owner flight over mountains, hills, lowlands, lakes and coasts.

## Target outcomes
| ID | Outcome | Why it matters | Acceptance signal | State |
|---|---|---|---|---|
| O1 | A sane pre-erosion base and a rivers-off bake | uniform 3.3 km mountain noise traps land in closed bowls; H1 channel burns scar valley floors | region bakes run rivers off, lakes on; mountain belts show ranges and corridors (5 km CV >= 0.30, closed basins <= 10 %); the owner freezes the base on a 4-region flight | in S-Erosion-1 |
| O2 | Smooth regional upsampling and ocean outlets | the clamped C1 read imprints 800 m facets on 100 m slopes; `z <= 0` treats inland hollows as sea | C2 or spline upsampling removes the 800 m facets without unacceptable 1-10 km relief loss; no inland sub-sea outlets | open |
| O3 | Ridges kept against inland lakes | uncapped breaching saws 50-300 m notches through crests and saddles | the owner picks a breach cap on sheets and a flight (intact crests and alpine lakes against drained passes) | open |
| O4 | Live-editable lake shores | REND-065's frozen 102 m wet mask leaves dug bays dry behind an invisible wall | a catchment-bowl mask up to the rim plus shore wake-up (`band_at`): raised islands and dug bays update lake water live | open |
| O5 | Store schema, the edit model and the planet sign-off | stores on disk are stale; older ADRs promise live multi-hour re-solves | the store schema is final, the edit ADR is updated (local re-grade live, erosion offline), the planet bakes in 12 GB, the 20-minute flight is signed | open |

## Open tensions and guardrails
- O1's base: at most 3 rounds (owner, 2026-11-29); freeze as soon as ranges and valleys read in 3D.
- Regional washboard (K5 parity coupling): optional, at most 3 lane-days if still visible after O2 and O3; never blocks O5.
- Between sprints the next sprint is picked from the open outcomes; rows are adjusted or dropped in the log below.

## Sprint steering log
- 2026-11-28 | draft | from the M-Erosion plan draft: rivers off, ocean and lakes on; O1 first; O4 added (owner, Carbon's draft)
- 2026-11-28 | S-Erosion-1 | opened on O1 (owner)
- 2026-11-29 | S-Erosion-1 | E3 flight: A keeps feathery flanks, B (b1) the better 300 km structure; E2 round 3 (C1, C2: no stretch, split amp and e0 ranges); ADR 0132 accepted. Next sprint's alternative for O1: an additive range-spine field (Fable's review) (owner)
- 2026-11-29 | S-Erosion-1 | look: E3 keeps the base (A): C1 and C2 add global variance but lose the base's local detail; E2 parked. Next sprint's O1: global variance that keeps local detail (range spine) (owner)
