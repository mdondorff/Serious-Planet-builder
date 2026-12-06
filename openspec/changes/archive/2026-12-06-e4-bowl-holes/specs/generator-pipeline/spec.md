## ADDED Requirements

### Requirement: GEN-209 A cell under the level that joins the lake's water or is closed in by its bowl is bowl
The bake SHALL make a cell bowl of lake l when it is under l's level, in no bowl, and either joins l's wet cells through cells under l's level (8 neighbours, none of another lake's mask) within `HOLE_REACH_CELLS` (64) steps, or lies in a piece of ground that no mask holds, that l's bowl alone closes round and that is at most `POCKET_MAX_CELLS` (55) cells across. The lowest id takes a cell two lakes reach. A cell this rule adds is not wet (GEN-167). Open pieces, cells farther than the reach and cells above the level keep their status. Every read lies within a halo of 64 cells, which the writer requires, so tile layouts agree (CON-30).

Verify: A
Status: active
Source: Lead 2026-12-05 (S-Erosion-8 E4: bowls without holes; the owner's frames 23074, a hole in a bowl at -37.2424, -162.442, and 34611) and 2026-12-06 (a flood from the bowl at the level, bounded by the halo; no third rule), GEN-167, GEN-163, TEST-199
Detail:
- cause: a cell under the level in no zone, past the 1-cell rim floor of GEN-206, was bowl nowhere, so the water pass drew no water there
- the flood is `lake_bowl`'s: from each lake's wet cells over the window, the lakes by id, the cells in a queue; the reach is the constant 64 steps
- the flood crosses cells that no other lake's mask holds (its zone or its dry shore), so another lake's cells stop it
- a corner join counts (seen from above it is the same hole); the census reports the cells joined through corners only apart
- the pockets (`close_pockets`): the pieces of the window's unmasked ground (8 neighbours) are labelled; a piece is closed when it touches no edge of the window and every cell beside it is the bowl of one lake
- a closed piece is filled whole, for its cells under the level, when it is at most 55 cells across either way; a pocket under the level that the 1-cell rim floor alone holds off the water is such a piece
- a piece between the bowls of two lakes, a piece touching the edge of the window and a piece wider than 55 cells stay dry (the connected rule); cells at or above the level never change status, so the tint (REND-070) and the mask above the level are as before
- the writer needs a halo of 64 cells (`HOLE_HALO_CELLS`: the reach holds the pocket, its ring and their shore margin) and refuses a tile whose halo and `LBake::holes` disagree (on below 64, off at 64 or more); the halo is in the tile keys, so a holes-off bake never shares a key with a holes-on one
- `holes` is named, never derived: the production layout (`RegionLayout::holes`, halo 64) has it on; only a test layout or a fixture with a halo under 64 sets it off explicitly, and the writer refuses a halo under 64 with it on, so no layout loses the holes silently
- the mask reads the stored surface: K7 runs on every tile first, then each tile's mask is made on the stored (0.25 m) `B + L` of all the tiles
- a cell of no baked tile has no height and the flood and the pockets stop there
- so the bowl is a function of the stored data, as the census reads it
- the water section of a tile depends on the stored cores of the tiles of the bake within 64 cells; a bake writes the commit's tiles together (`bake_l` takes the commit's whole tile set; a partial list masks against missing cores), and the bowl is the same in every tile layout that bakes the same cell set (a cell of a tile a layout leaves unbaked has no height)
- the flood may cross a lake's spill and follow ground under the level for its 64 steps; on the bench every cell it added lies under the level, none at the sea (`B` above 5 m), and the added cells are mostly shallow (p50 0.9 m, p90 0.3 m under the level on the coast, 3.6 m and 0.6 m on alpine)
- a flood or a pocket stops at the edge of a cube face (the cells beyond hold no height): a hole on a face's edge is not filled (a known limit; the bench regions lie inside a face)
- the bowl cells this rule adds are dry in the mask (only a cell of the zone under the level is wet, GEN-167); the water pass draws water on them where the ground is under the level
- E1's halo (GEN-205) reads the bowl as wet: the cells this rule adds, and a ring of one cell round them, are read plain, not smoothed
- GEN-207's connected bowl (parked on `spike/e5-bowl-connected`, a runtime rule over cells of the baked bowl) is not in the specs; this rule is its bake-side form for the cells the bake left out
- the L tile's key carries the rules (`RIM_FLOORS_VERSION`, 3)

#### Scenario: A hole in a bowl
- **WHEN** a corridor under the level runs from a lake's water through the bowl and out past its edge, a chain joined to it through corners, a small and a tall pocket the bowl closes round, and a pocket outside the margin lie under the level, and the corridor is longer than the reach
- **THEN** the corridor's cells and the chain within the reach and the small pocket are bowl and dry in the mask; the tall pocket (wider than 55 cells), the pocket outside the margin and the cells beyond the reach are not; and every tile layout and every halo of 64 or more gives the same bowl

### Requirement: GEN-210 K7 keeps land above the sea outside a lake's zone
K7 SHALL keep the land above the sea: a cell in no lake's zone whose base `B` is above the sea level has the floor sea level plus 0.376 m. At the end of the pass such a cell under its floor is raised to it (the greater of this floor and a rim floor binds); a channel cell keeps the burn's cut; every other cell is K7's result bit for bit. The floor is a function of the cell, its `B` and the sea level alone, so tiles agree (CON-30). With rivers off, after the 0.25 m rounding no stored such cell stands at or under the sea level.

Verify: A
Status: active
Source: Lead 2026-12-05 (S-Erosion-8 E4: dry inland cells with `z` at or under 0 on the bench; the attribution put families 1 and 2 on K7's rounding and carve of low land), GEN-206, TEST-200
Detail:
- the floor is the sea level + 0.25 m + 0.125 m + 1 mm, GEN-206's margin over the sea level, so the stored surface is more than 0.25 m above the sea
- land is `B` above the sea level; a cell with `B` at or under it keeps K7's result; water, ring and bowl cells of a zone keep their surface (a lake under the sea level is none)
- K7 carves as before and no stage reads the floor; the floor changes no cell but the cells it raises and fixes none; `k7_tile_floored_sea` takes it as a function of the face's local cell, `k7_tile_floored` has none and gives the bits of before
- a pit of K7 inland that the floor fills leaves a flat hollow: the cells stand at the floor and the hollow's depth is its rim's height above the sea minus 0.376 m (deep alpine pits above the sea are GEN-120's keep-pits, not this rule's)
- the floor is not booked in the sediment ledger (as GEN-206's is not); it guarantees the stored surface `B + L`, the plain read: the runtime's smoothed read away from water (GEN-205) is not bounded by it
- the H1 cell of the spill of an overflowing lake is exempt as under GEN-206: the outlet stays as K7 makes it
- a tile no lake touches has the floor on every cell; a bake without the floors has none, and its key is marked as GEN-206's is

#### Scenario: Land under the sea
- **WHEN** K7 leaves land cells outside every zone at or under the sea level
- **THEN** each stands at the floor, a cell of `B` at or under the sea and a cell above the floor are K7's bits, a river's cell keeps its cut, and a smaller tile reads the same rule

## MODIFIED Requirements

### Requirement: GEN-206 K7 keeps the rim of a lake above its level
K7 SHALL keep the rim of each lake above its level: a cell in no lake's zone (an H1 cell that is a lake's water, ring or bowl) with a cell of lake l's zone among its 8 neighbours has the floor l's level plus 0.376 m, except in the H1 cell of the spill of an overflowing l. At the end of the pass a rim cell under its floor is raised to it; every other cell is K7's result bit for bit. The floor is a function of the cell and the lakes alone, so tiles agree (CON-30). After the 0.25 m rounding of the stored change no rim cell stands under its lake's level.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E4: bowls and rims; the day-1 attribution put 66 % of the rim cells under their level in K7's carve), owner 2026-12-02 (deep cuts are a fault), GEN-167, GEN-176, TEST-183, TEST-190; lead 2026-12-04 22:55 (the freeze of version 1 left ledges up to 53 m high, the owner's flight, frame-1675: the floor binds after the pass)
Detail:
- the floor is the level + 0.25 m (the epsilon of TEST-183) + 0.125 m (half the 0.25 m rounding of the stored change) + 1 mm (the f32 error and the tie of the rounding), so the stored surface is more than 0.25 m above the level; a cell beside two lakes takes the greater floor
- no floor on a cell of a zone: water, ring and bowl cells keep their surface, so a bowl is not lifted to its level (the flat-dry guard of TEST-190)
- K7 carves the rim as it carves any cell; the floor binds after the pass (`max(K7's result, floor)` on a floored cell) and no stage reads it: a floor changes no cell but the cells it raises, and fixes none; the lift of a cell is the depth of K7's result under its floor and no more (version 1 of these rules froze a floored cell at its start surface and left a band of cells standing up to 53 m above their carved neighbours, frame-1675); `k7_tile_floored` takes the floor as a function of the face's local cell, `k7_tile` has none and gives the bits of before; a dry gully K7 carved through the rim under the floor becomes a closed pit just outside it (the stage's pit count reads the raised surface) and the lift is not booked in the sediment ledger
- the zones and levels are the producer's (`lakes_from_hydro`); a tile whose window and the cells round it touch no zone has no floor; the L tile's key carries the version of these rules (`RIM_FLOORS_VERSION`, 3: version 3 adds the holes of GEN-209 and the sea floor of GEN-210), so a store made before them is refused
- rivers off; with rivers on a channel cell (a cell the burn lowered or a cell of a line) is not raised: it keeps the burn's cut (the river mouth of TEST-183's split)

#### Scenario: A rim cut by the carve
- **WHEN** a tile is baked whose surface has a valley cut past a lake's rim
- **THEN** the cells round the lake's zone stand at or above the level plus 0.25 m, and no cell of the zone is raised

#### Scenario: K7 with floors
- **WHEN** K7 runs on a tile with floors, with none, and in two tilings
- **THEN** a floored cell is its floor where K7's result is under it and K7's result otherwise, bit for bit; no floor, and a floor under K7's result everywhere, give `k7_tile`'s bits; and a smaller tile whose window holds the rim reads the same rule

### Requirement: GEN-167 The lake water mask of a tile
The bake SHALL decide for each cell of a tile of L which lake's water it is, on `B + L`, as a pure function of the cell and its H1 parent, and store the runs and the lake's bowl in the record's water section. A cell is in one lake only; labels index the tile's lake list (255 at most, the bowl's lakes counted).

Verify: A
Status: planned
Source: Architect 2026-11-10, design section 13; lead 2026-12-02 (S-Erosion-6 E5), REND-065; lead 2026-12-04 (S-Erosion-7 E4), GEN-206
Detail:
- wet: the cell's H1 parent is a water cell, a ring cell (it drains into the lake) or a basin cell of the bowl of a lake, and its height is under the lake's level (GEN-206; a rule of the cell alone: before it a ring cell was wet only within 8 steps of the water and a bowl cell never). A bowl cell under the level is wet whether or not it connects to the water through cells under the level: a flood has no bounded reach, so tiles would disagree (CON-30); a hollow in the bowl cut off by a ridge above the level is wet at the level
- bowl: every cell whose H1 parent is a water cell, a ring cell or a basin cell of the lake (the basin above the level, up to the spill rim), whatever the surface does there
- the dry shore: a cell within 8 cells (one H1 cell) of those whose height is at or above the lake's level (stored data: the water pass does not read the bowl since E5's follow-up, REND-065, GEN-204)
- a cell under the level beyond the label (a rim notch) is no bowl unless it joins the lake's water through cells under the level or lies in a pocket that the lake's bowl closes round (GEN-209)
- a cell whose H1 parent is a water, ring or basin cell keeps its own lake's label; the margin goes to the lowest id among the lakes within reach and is judged against that lake's level alone
- the bowl holds the wet cells with their label
- the window reaches 8 cells beyond the core for the bowl's shore, so tiles agree at their edges in any order (CON-14); the wet rule reads only the cell's H1 parent and its own height, the bowl's shore its H1 parent and its own height, and the bowl's holes the stored surface of the tiles round the core (GEN-209)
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
