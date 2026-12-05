## MODIFIED Requirements

### Requirement: GEN-204 The live flood of a lake over edited ground
`flood_edited` SHALL add to a lake the local cells of the mask grid that are under the lake's level on the live surface `B + L`, were touched by an edit (the live and the baked surface differ by more than 0.01 m), and are 4-connected to the lake's baked water through added cells, within the box of each edit's reach, across the edge of a cube face too. Ground no edit touched SHALL never be added, so sub-level rim notches stay dry. The flood SHALL be a pure function of its inputs in a fixed order (CON-14), and stop at 2^20 cells or 2^23 reads saying so (`FloodOverlay::truncated`, a warning of `refresh_flood`).

Verify: A
Status: active
Source: Lead 2026-12-03 (E5 follow-up, option A2), REND-065, GEN-167, CON-14
Detail:
- the surface below the stamp stages is `field_below_items` (the walk of `upstream` while `item_revision` is not 0); the live surface is the field with the items
- seeds are the baked wet cells with a dry 4-neighbour inside a box, walked in (face, row, column, lake) order; a cell takes the first lake that reaches it in that walk, and a lake that rejects a cell (above its level) does not keep another lake from taking it (a cell is visited once per lake)
- a step over the edge of a face goes to the neighbouring face's cell (the cell centre's direction, mapped back); a box is made on every face the disc reaches; the reads of the scan of the boxes and of the surfaces count against the cap
- `LiveLakes` serves the baked water, the flood and the commit's bowl whole (`bowl_at`, GEN-167) as one `LakeMaskSource`; replacing the flood drops it, so an undone edit dries the bay; the bowl cells above the level are no flooded cells: the water producer keeps a bowl cell wet only where the live surface is under the lake's level (REND-065)

#### Scenario: A bay and a notch
- **WHEN** a bay is dug beside a lake and an unedited sub-level notch lies next to it
- **THEN** the bay is flooded from the lake's edge, the notch stays dry, and a pit the lake does not reach through edited cells stays dry
