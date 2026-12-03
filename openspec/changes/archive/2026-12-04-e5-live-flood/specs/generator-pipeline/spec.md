## ADDED Requirements

### Requirement: GEN-204 The live flood of a lake over edited ground
`flood_edited` SHALL add to a lake the local cells of the mask grid that are under the lake's level on the live surface `B + L`, were touched by an edit (the live and the baked surface differ by more than 0.01 m), and are 4-connected to the lake's baked water through added cells, within the box of each edit's reach. Ground no edit touched SHALL never be added, so sub-level rim notches stay dry. The flood SHALL be a pure function of its inputs in a fixed order (CON-14), and stop at 2^20 cells or 2^22 surface reads saying so.

Verify: A
Status: active
Source: Lead 2026-12-03 (E5 follow-up, option A2), REND-065, GEN-167, CON-14
Detail:
- the surface below the stamp stages is `field_below_items` (the walk of `upstream` while `item_revision` is not 0); the live surface is the field with the items
- seeds are the baked wet cells with a dry 4-neighbour inside a box; a cell reached by two lakes keeps the first in (face, row, column) order
- `LiveLakes` serves the baked water and the flood as one `LakeMaskSource`; replacing the flood drops it, so an undone edit dries the bay

#### Scenario: A bay and a notch
- **WHEN** a bay is dug beside a lake and an unedited sub-level notch lies next to it
- **THEN** the bay is flooded from the lake's edge, the notch stays dry, and a pit the lake does not reach through edited cells stays dry
