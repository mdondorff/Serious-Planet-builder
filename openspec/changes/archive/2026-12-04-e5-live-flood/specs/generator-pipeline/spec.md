## MODIFIED Requirements

### Requirement: GEN-167 The lake water mask of a tile
The bake SHALL decide for each cell of a tile of L which lake's water it is, on `B + L`, as a pure function of the tile's window, and store the runs and the lake's bowl in the record's water section. A cell is in one lake only; labels index the tile's lake list (255 at most, the bowl's lakes counted).

Verify: A
Status: planned
Source: Architect 2026-11-10, design section 13; lead 2026-12-02 (S-Erosion-6 E5), REND-065
Detail:
- core wet: the cell's H1 parent is a water cell of a lake and its height is under the lake's level
- ring wet: under the level, within 8 steps of a core wet cell, entering only cells whose H1 parent drains into the lake
- bowl: every cell whose H1 parent is a water cell, a ring cell or a basin cell of the lake (the basin above the level, up to the spill rim), whatever the surface does there, and the dry shore beyond them: a cell within 8 cells (one H1 cell) of those whose height is at or above the lake's level (stored data: the water pass does not read the bowl since E5's follow-up, REND-065, GEN-204); a cell under the level beyond the label (a rim notch) is no bowl; a cell whose H1 parent is a water, ring or basin cell keeps its own lake's label; the margin goes to the lowest id among the lakes within reach and is judged against that lake's level alone; the bowl holds the wet cells with their label
- the window reaches 8 cells beyond the core, so tiles agree at their edges in any order (CON-14); the bowl reads only the cell's H1 parent
- the section holds the lake list, the rows of the wet cells and, when the bowl is more than the water, the rows of the bowl; a tile with no lake cell has an empty section

#### Scenario: Bowl, valley and hollow
- **WHEN** a lake with a sill, a valley below the sill and another hollow under the level are masked
- **THEN** only the lake's own water and its ring are wet; the valley, its sides and the hollow are dry

#### Scenario: The bowl
- **WHEN** a lake's water block, ring and basin cells above the level are masked
- **THEN** the bowl holds all three with the lake's label, the wet cells lie in it, a cell of another lake or of none is not in it, and the tiles of a partition give the whole grid's bowl

## ADDED Requirements

### Requirement: GEN-204 The live flood of a lake over edited ground
`flood_edited` SHALL add to a lake the local cells of the mask grid that are under the lake's level on the live surface `B + L`, were touched by an edit (the live and the baked surface differ by more than 0.01 m), and are 4-connected to the lake's baked water through added cells, within the box of each edit's reach, across the edge of a cube face too. Ground no edit touched SHALL never be added, so sub-level rim notches stay dry. The flood SHALL be a pure function of its inputs in a fixed order (CON-14), and stop at 2^20 cells or 2^23 reads saying so (`FloodOverlay::truncated`, a warning of `refresh_flood`).

Verify: A
Status: active
Source: Lead 2026-12-03 (E5 follow-up, option A2), REND-065, GEN-167, CON-14
Detail:
- the surface below the stamp stages is `field_below_items` (the walk of `upstream` while `item_revision` is not 0); the live surface is the field with the items
- seeds are the baked wet cells with a dry 4-neighbour inside a box, walked in (face, row, column, lake) order; a cell takes the first lake that reaches it in that walk, and a lake that rejects a cell (above its level) does not keep another lake from taking it (a cell is visited once per lake)
- a step over the edge of a face goes to the neighbouring face's cell (the cell centre's direction, mapped back); a box is made on every face the disc reaches; the reads of the scan of the boxes and of the surfaces count against the cap
- `LiveLakes` serves the baked water and the flood as one `LakeMaskSource`; replacing the flood drops it, so an undone edit dries the bay

#### Scenario: A bay and a notch
- **WHEN** a bay is dug beside a lake and an unedited sub-level notch lies next to it
- **THEN** the bay is flooded from the lake's edge, the notch stays dry, and a pit the lake does not reach through edited cells stays dry
