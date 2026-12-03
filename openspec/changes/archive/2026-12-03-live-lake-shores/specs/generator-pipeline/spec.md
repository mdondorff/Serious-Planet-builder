## MODIFIED Requirements

### Requirement: GEN-167 The lake water mask of a tile
The bake SHALL decide for each cell of a tile of L which lake's water it is, on `B + L`, as a pure function of the tile's window, and store the runs and the lake's bowl in the record's water section. A cell is in one lake only; labels index the tile's lake list (255 at most, the bowl's lakes counted).

Verify: A
Status: planned
Source: Architect 2026-11-10, design section 13; lead 2026-12-02 (S-Erosion-6 E5), REND-065
Detail:
- core wet: the cell's H1 parent is a water cell of a lake and its height is under the lake's level
- ring wet: under the level, within 8 steps of a core wet cell, entering only cells whose H1 parent drains into the lake
- bowl: every cell whose H1 parent is a water cell, a ring cell or a basin cell of the lake (the basin above the level, up to the spill rim), whatever the surface does there, and the dry shore beyond them: a cell within 8 cells (one H1 cell) of those whose height is at or above the lake's level, so a bay dug across the label edge into a bank floods; a cell under the level beyond the label (a rim notch) is no bowl; a cell whose H1 parent is a water, ring or basin cell keeps its own lake's label; the margin goes to the lowest id among the lakes within reach and is judged against that lake's level alone; the bowl holds the wet cells with their label
- the window reaches 8 cells beyond the core, so tiles agree at their edges in any order (CON-14); the bowl reads only the cell's H1 parent
- the section holds the lake list, the rows of the wet cells and, when the bowl is more than the water, the rows of the bowl; a tile with no lake cell has an empty section

#### Scenario: Bowl, valley and hollow
- **WHEN** a lake with a sill, a valley below the sill and another hollow under the level are masked
- **THEN** only the lake's own water and its ring are wet; the valley, its sides and the hollow are dry

#### Scenario: The bowl
- **WHEN** a lake's water block, ring and basin cells above the level are masked
- **THEN** the bowl holds all three with the lake's label, the wet cells lie in it, a cell of another lake or of none is not in it, and the tiles of a partition give the whole grid's bowl

### Requirement: GEN-163 The lake producer
The bake SHALL turn each kept basin of H1 into one lake record and SHALL produce the river segments without the channel cells under water, as a pure function of the hydrology and the surface in a fixed order (CON-14). A lake's bowl SHALL be the cells of its basin that are not water, listed by cell with the lake's index.

Verify: A
Status: planned
Source: Architect 2026-11-10, item 13 finding 2, briefing item 15; lead 2026-12-02 (S-Erosion-6 E5)
Detail:
- the record holds the level of the steady balance (A3 section 5.5), class, overflow flag, `q_in`, `q_out` and area at the level; a dry basin has its floor as level and no water surface
- the water of a lake is its basin's cells and the cells draining into them with `z` under the level; the bowl is the basin above the level, up to the spill rim
- a basin nothing drains into (`q_in = 0`, a playa) has no water surface and no bowl; a ring cell is listed as ring only, so no cell is in two lists
- a segment under water ends before it and resumes at the first cell out, `Q_w` carrying `q_out` at an overflowing lake's spill

#### Scenario: Bowl with a river
- **WHEN** a bowl with a known sill and a channel through it is produced
- **THEN** the lake is full to the sill, no channel cell of any piece lies in the bowl, and a piece or a whole segment starts at the spill cell

#### Scenario: Gentle shore and endorheic lake
- **WHEN** a lake has a shelf 0.2 m under its level that H1 did not label, or an endorheic lake stands far below its sill
- **THEN** the river is not drawn over the shelf, and in the endorheic basin it is drawn down to the water's edge

#### Scenario: The bowl list
- **WHEN** a lake stands below its sill
- **THEN** every cell of its basin is water, ring or bowl, the bowl holds nothing outside the basin, and no water or ring cell is in it
