## ADDED Requirements

### Requirement: GEN-207 The bowl of a lake is its water where it joins the water under the live surface
`LiveLakes::bowl_under` SHALL answer a lake for its baked or flooded water (GEN-204), for a cell of its baked bowl (GEN-167) under the lake's level on the live surface `B + L` and 4-connected to the water through such cells (across a cube face's edge), and for a bowl cell beside such a cell or the water (8 neighbours, the ring). A part of the bowl holding no water SHALL be wet at `BOWL_SEARCH_CAP` cells or more, dry below. The answer SHALL depend on the cell, the bowl, the flood and the surface alone, in a fixed order (CON-14), so no tiling or order of asking changes it (CON-30); an undone edit gives the cells back (CON-29).

Verify: A
Status: active
Source: Lead 2026-12-04 (the regression of #1818: option 1, the connected bowl), REND-065, GEN-167, GEN-204, CON-29, CON-30
Detail:
- without a surface the bowl is the water (`bowl_at`: the baked cells and the flood); `bowl_under` takes the surface and its token (the definition's revision), so an answer kept under one token is never read under another; the answers are dropped when the flood's revision moves
- the search is a breadth-first walk from the asked cell through cells of the same lake's bowl (or its water) whose surface is under the level, in the order (-1, 0), (1, 0), (0, -1), (0, 1); it stops at the lake's water (baked or flooded), at `BOWL_SEARCH_CAP` visited cells (wet) or when the part is exhausted (dry); every cell it visits shares the answer and is kept
- the ring (GEN-207) is one cell wide and reads the joined cells only: a bowl cell above the level beside the water or a joined cell is wet (frame-19035's shore teeth: a cell whose centre stands above the level but whose area is partly under it is read as wet, the GPU decides the water per fragment inside the mask), the cell two away from them is dry; a ring step over a face's edge goes to the neighbouring face's cell
- an isolated depression of the bowl, a pocket under the level that no cell under the level joins to the water, is dry: the foam-edged pockets of frame-27391 stay away; a part of the bowl an edit cut off (a ridge raised across it) is dry and the undone edit gives it back
- `BOWL_SEARCH_CAP` is 65,536 cells (2^16); the answers are kept for the four latest surfaces (`BOWL_MEMO_TOKENS`)
- the revision of `LiveLakes` also moves for an edit whose reach holds a cell of a bowl that is not baked water (`FloodOverlay::bowl_stamp`: the touching discs sorted, mixed with the definition's revision so an item changed in place counts), whether or not a cell floods, and when the last such edit is taken away, so the water plan forgets its answers when an edit may cut or join a bowl
- the producer, the plan's bowl tiles and the nodes' lake masks read the bowl through `bowl_under` under the frame's field; E1's halo reads the baked source only

#### Scenario: Joined and cut off
- **WHEN** dry bowl cells under the level lie in a row from the water and a pocket under the level lies apart from it
- **THEN** the row is wet, the pocket is dry, a cell above the level beside a joined cell is wet (the ring), one two away is dry, and a ridge raised across the row dries the cells behind it

#### Scenario: The cap
- **WHEN** a part of thirty bowl cells holds no water and the cap is 100, 31, 30, 10 and 1, each asked from every cell of the part
- **THEN** it is dry for 100 and 31 and wet for 30, 10 and 1, from every cell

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
- `LiveLakes` serves the baked water, the flood and, under a live surface, the cells of the bowl that join the water (GEN-207) as one `LakeMaskSource`; replacing the flood drops it, so an undone edit dries the bay

#### Scenario: A bay and a notch
- **WHEN** a bay is dug beside a lake and an unedited sub-level notch lies next to it
- **THEN** the bay is flooded from the lake's edge, the notch stays dry, and a pit the lake does not reach through edited cells stays dry
