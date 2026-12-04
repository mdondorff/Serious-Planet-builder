## ADDED Requirements

### Requirement: GEN-206 K7 keeps the rim of a lake above its level
K7 SHALL keep the rim of each lake above its level: a cell in no lake's zone (an H1 cell that is a lake's water, ring or bowl) with a cell of lake l's zone among its 8 neighbours starts at the greater of its surface and l's level plus 0.376 m and is fixed for every stage (GEN-176), except in the H1 cell of the spill of an overflowing l. The floor is a function of the cell and the lakes alone, so tiles agree (CON-30). After the 0.25 m rounding of the stored change no rim cell stands under its lake's level.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E4: bowls and rims; the day-1 attribution put 66 % of the rim cells under their level in K7's carve), owner 2026-12-02 (deep cuts are a fault), GEN-167, GEN-176, TEST-183, TEST-190
Detail:
- the floor is the level + 0.25 m (the epsilon of TEST-183) + 0.125 m (half the 0.25 m rounding of the stored change) + 1 mm (the f32 error and the tie of the rounding), so the stored surface is more than 0.25 m above the level; a cell beside two lakes takes the greater floor
- no floor on a cell of a zone: water, ring and bowl cells keep their surface, so a bowl is not lifted to its level (the flat-dry guard of TEST-190)
- a floored cell is fixed as a channel cell is: the carve's breach, the sweeps, thermal, the deposition sweep and the pit spreading leave it, and the cells upstream carve down to just above it; `k7_tile_floored` takes the floor as a function of the face's local cell, `k7_tile` has none and gives the bits of before
- the zones and levels are the producer's (`lakes_from_hydro`); a tile whose window and the cells round it touch no zone has no floor; the L tile's key carries the version of these rules (`RIM_FLOORS_VERSION`), so a store made before them is refused
- rivers off; with rivers on a channel cell beside a lake keeps the burn's cut (the river mouth of TEST-183's split)

#### Scenario: A rim cut by the carve
- **WHEN** a tile is baked whose surface has a valley cut past a lake's rim
- **THEN** the cells round the lake's zone stand at or above the level plus 0.25 m, and no cell of the zone is raised

#### Scenario: K7 with floors
- **WHEN** K7 runs on a tile with floors, with none, and in two tilings
- **THEN** a floored cell is its floor (or its start surface where that is higher) after every stage, no floor gives `k7_tile`'s bits, and a smaller tile whose window holds the rim reads the same floor

## MODIFIED Requirements

### Requirement: GEN-167 The lake water mask of a tile
The bake SHALL decide for each cell of a tile of L which lake's water it is, on `B + L`, as a pure function of the cell and its H1 parent, and store the runs and the lake's bowl in the record's water section. A cell is in one lake only; labels index the tile's lake list (255 at most, the bowl's lakes counted).

Verify: A
Status: planned
Source: Architect 2026-11-10, design section 13; lead 2026-12-02 (S-Erosion-6 E5), REND-065; lead 2026-12-04 (S-Erosion-7 E4), GEN-206
Detail:
- wet: the cell's H1 parent is a water cell, a ring cell (it drains into the lake) or a basin cell of the bowl of a lake, and its height is under the lake's level (GEN-206; a rule of the cell alone: before it a ring cell was wet only within 8 steps of the water and a bowl cell never). A bowl cell under the level is wet whether or not it connects to the water through cells under the level: a flood has no bounded reach, so tiles would disagree (CON-30); a hollow in the bowl cut off by a ridge above the level is wet at the level
- bowl: every cell whose H1 parent is a water cell, a ring cell or a basin cell of the lake (the basin above the level, up to the spill rim), whatever the surface does there, and the dry shore beyond them: a cell within 8 cells (one H1 cell) of those whose height is at or above the lake's level (stored data: the water pass does not read the bowl since E5's follow-up, REND-065, GEN-204); a cell under the level beyond the label (a rim notch) is no bowl; a cell whose H1 parent is a water, ring or basin cell keeps its own lake's label; the margin goes to the lowest id among the lakes within reach and is judged against that lake's level alone; the bowl holds the wet cells with their label
- the window reaches 8 cells beyond the core for the bowl's shore, so tiles agree at their edges in any order (CON-14); the wet rule and the bowl read only the cell's H1 parent
- the section holds the lake list, the rows of the wet cells and, when the bowl is more than the water, the rows of the bowl; a tile with no lake cell has an empty section

#### Scenario: Bowl, valley and hollow
- **WHEN** a lake with a sill, a valley below the sill and another hollow under the level are masked
- **THEN** only the lake's own water, its ring and its bowl under the level are wet; the valley, its sides and the hollow, outside the lake's zone, are dry

#### Scenario: The bowl under the level
- **WHEN** a lake's bowl has cells under its level and cells above it
- **THEN** the cells under it are wet and the cells above are dry ground in the bowl, in any tile partition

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
- the water of a lake is its basin's cells and the cells draining into them with `z` under the level; the bowl is the basin above the level, up to the spill rim (a bowl cell whose surface is under the level is wet, GEN-167)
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
