## ADDED Requirements

### Requirement: GEN-214 A lake's water covers its bed
The bake SHALL make wet, for lake l, every cell of l's bed: a cell joined to a wet cell of l's zone (GEN-167) through cells whose pre-floor stored surface `B + L` is under l's level (8 neighbours), to any distance in the commit's cell set, with these guards: no cell of another lake's zone; not the H1 cell of l's spill when l overflows; only cells whose `B` is above the sea level; a cell of no baked tile (the edge of the commit, of the cube face) stops the flood. A cell that two beds reach goes to the lowest id. A bed cell is wet with its lake's label and is in the bowl. The floors of GEN-206 and GEN-210 SHALL NOT raise a bed cell: its stored value is K7's own. The bed is a function of the stored pre-floor surface of the cell set, the lakes and the sea level alone, so for one K7 layout and one cell set it is the same at any thread count and schedule (CON-14); a different tile layout or halo is a different K7 world (ADR 0119, GEN-182) and gives a different surface and so a different bed.

Verify: A
Status: planned
Source: Owner 2026-12-06 (S-Erosion-8 E4, frame 34611: option B, the lake extent follows the fine surface), lead 2026-12-06 (the brief `e4-34611-brief-2026-12-06`), GEN-167, GEN-206, GEN-209, GEN-210, ADR 0119 (K7's tile layout; its reading of CON-30 is for K7 only), ADR 0136 (proposed; to be rewritten on this stage, and accepted before this change is archived)
Detail:
- cause: GEN-167's H1 zone squares clip a lake at the zone edge, GEN-210's sea floor lifts the clipped bed outside the zone to a pad at the sea plus 0.376 m, and GEN-206's rim floor stands a wall on the zone edge (frame 34611, the coast's walled ponds, 35 straight runs of the coast on H1 lines)
- the flood starts from the zone's wet cells of l (zone cell and surface under l's level); a zone cell at or above the level is dry ground inside the zone and does not pass the flood
- the surface is the pre-floor stored surface: `B` plus the change K7 gives a cell before the floors bind, rounded to the 0.25 m of the record. A floor only raises a cell and a bed cell is not raised, so the flood over the floored surface (the stored one) gives the same bed: there is no fixed point
- the sea guard reads `B`, not the surface: an inland bed lies under the sea level (alpine lakes 47 and 8: 209 and 452 cells at or under 0 m on the bench), and no bed cell has `B` at or under the sea on the bench; the guard keeps a lake whose level is above a coast's land from flooding the sea
- the spill guard: the outlet of an overflowing lake stays K7's (GEN-206's exemption), so the flood does not walk down it
- the flood is set-wide: its reach beyond the 64 steps of GEN-209 is needed (piedmont lake 24: 838 of 1,542 bed cells beyond 64 steps from the zone's water; coast lake 26 3,604 of 5,328, lake 33 2,509 of 3,503, lake 8 1,197 of 3,079), and a capped flood would end on a square of the grid
- the cell set is part of the result: a bed stops at a cell of no baked tile (the writer bakes the commit's whole tile set together, ADR 0136); a lake whose bed crosses the commit's edge is cut there, a known limit like the cube face's edge. This is the bench rule, not the final one: O8's bake must stitch the flood across regions (ADR 0136); on the bench 20 bed cells of one coast lake lie next to a cell of no baked tile
- the writer holds K7's pre-floor value of every cell a floor raised (`K7Result::raised`, sparse) beside the stored cores; the base is read at the visited cells only
- GEN-182 is about K7's result and holds: K7's change of a tile is the same bits in any region. What the writer stores is not K7's result alone: the floors' lifts and, with this rule, the bed's restored cells (a tile's core and change) and the water section depend on the commit's cell set; two commits of different cell sets can store different bytes under one tile key (the key carries no cell set: every commit has a store directory of its own). ADR 0136 (proposed, to be rewritten and accepted before archive) carries this reading of CON-30 for the writer and the region-edge seam (the stitch across regions is O8's)
- the bed runs with the pocket switch of the writer (`LBake::holes`, a halo of 64 or more): a layout with it off (fixtures with a halo under 64) has no bed, and its floors bind as before
- the stage order of the bake is K7 on every tile, the bed, the masks, the fill plane (GEN-213 reads the writer's lake cells with the bed's cells in them and fills none of them)
- K7's tile stats (`LTileStats`) describe the pass's floored surface, as before; a bed cell's restored value is not in them
- two lakes' beds that meet: a cell both reach goes to the lowest id, so where a corridor under both levels joins lakes of different levels the water surface steps at the meeting (bench: coast, 10 pairs of lakes, 1,699 cell pairs, level differences 0.3 to 1.5 m; none elsewhere); the census reports the count (`lake_step_cells`, a record). That the fine surface joins two lakes under both their levels says their H1 levels are above the fine sill, the family of the spill cell (a lake standing at its sill, a later decision of the owner)
- a bed cell is in the lake's bowl (GEN-167) and in the cells the fill plane leaves unfilled (GEN-213)
- the L tile's key carries the rules (`RIM_FLOORS_VERSION`, 4)

#### Scenario: A bed beyond the zone and beyond 64 steps
- **WHEN** a lake's zone holds water, the ground past the zone's edge stays under the level for 100 cells (a plain), a ridge above the level closes it on the far side, and the tile layout has the plain across three tiles
- **THEN** every plain cell is wet with the lake's label, the cells above the level are not, the result is the same on one thread and on four, and no cell of the plain stands at a floor

#### Scenario: The guards
- **WHEN** a bed would join another lake's zone, the H1 cell of the spill of an overflowing lake, a cell with `B` at or under the sea, and a cell of no baked tile
- **THEN** the flood stops at each, the cells beyond are dry, and a cell two beds reach goes to the lower id

### Requirement: GEN-218 Two commits whose edge cuts a lake's bed give the bed one commit gives
A world made of several commits SHALL give a lake whose bed or pocket crosses a commit's edge the bed and the pocket that one commit holding both sides gives: the bed flood and the pocket search read the stored cores of the neighbouring commit across the edge (or the commit's cell set holds every tile the lake's zone touches and the halo of GEN-209).

Verify: A
Status: planned
Source: Owner 2026-12-06 (S-Erosion-8 E4, guardrail 2: the region-edge seam measured under B), lead 2026-12-06 (S-Erosion-9 E5), ADR 0136 point 7, GEN-209, GEN-214
Detail:
- written before any planet bake: a planet bake SHALL NOT proceed with beds cut at commit edges; until then GEN-214 and GEN-209 describe the cut as a known limit and `docs/status.md` tracks it
- today a bed or pocket stops at the commit's edge; the bench loses at most 21 cells within 8 cells of a cut, and a bed whose only zone lies across the edge is lost whole (TEST-208; `lanes/digest/sprints/S-Erosion-9/e5-bed-seam.md`)
- the test is TEST-208's fixture baked as two commits and as one: the stitched result equals the one commit's labels and cores

#### Scenario: Two commits across a bed
- **WHEN** a lake's bed crosses the edge between two commits and the zone lies in only one of them
- **THEN** the other commit holds the bed's cells on its side that one commit holding both holds, with the same labels and the same stored cores

## MODIFIED Requirements

### Requirement: GEN-167 The lake water mask of a tile
The bake SHALL decide for each cell of a tile of L which lake's water it is, on `B + L`, as a pure function of the cell and its H1 parent (the zone rule) or of the cell set's stored surface (the bed, GEN-214), and store the runs and the lake's bowl in the record's water section. A cell is in one lake only; labels index the tile's lake list (255 at most, the bowl's lakes counted).

Verify: A
Status: planned
Source: Architect 2026-11-10, design section 13; lead 2026-12-02 (S-Erosion-6 E5), REND-065; lead 2026-12-04 (S-Erosion-7 E4), GEN-206; owner 2026-12-06 (S-Erosion-8 E4, option B), GEN-214
Detail:
- wet: the cell's H1 parent is a water cell, a ring cell (it drains into the lake) or a basin cell of the bowl of a lake, and its height is under the lake's level (GEN-206; a rule of the cell alone: before it a ring cell was wet only within 8 steps of the water and a bowl cell never); a bowl cell under the level is wet whether or not it connects to the water through cells under the level; or the cell is a cell of the lake's bed (GEN-214), which needs no zone: the water of a lake follows the surface where the zone ends
- bowl: every cell whose H1 parent is a water cell, a ring cell or a basin cell of the lake (the basin above the level, up to the spill rim), whatever the surface does there, and the lake's wet cells
- the dry shore: a cell within 8 cells (one H1 cell) of those whose height is at or above the lake's level (stored data: the water pass does not read the bowl since E5's follow-up, REND-065, GEN-204)
- a cell under the level beyond the label (a rim notch) is no bowl unless it is a cell of the lake's bed (GEN-214, wet) or lies in a pocket that the lake's bowl closes round (GEN-209)
- a cell whose H1 parent is a water, ring or basin cell keeps its own lake's label; the margin goes to the lowest id among the lakes within reach and is judged against that lake's level alone
- the bowl holds the wet cells with their label
- the window reaches 8 cells beyond the core for the bowl's shore, so tiles agree at their edges in any order on one stored surface (CON-14); the zone rule reads only the cell's H1 parent and its own height, the bowl's shore its H1 parent and its own height, the bed the stored surface of the cell set (GEN-214), and the bowl's pockets the stored surface of the tiles round the core (GEN-209)
- the section holds the lake list, the rows of the wet cells and, when the bowl is more than the water, the rows of the bowl; a tile with no lake cell has an empty section

#### Scenario: Bowl, valley and hollow
- **WHEN** a lake with a sill, a valley below the sill and another hollow under the level are masked
- **THEN** only the lake's own water, its ring, its bowl under the level and the bed that joins its water under the level are wet; a valley or a hollow under the level that does not join the water through cells under the level is dry

#### Scenario: The bowl under the level
- **WHEN** a lake's bowl has cells under its level and cells above it
- **THEN** the cells under it are wet and the cells above are dry ground in the bowl, in any tile partition of one stored surface

#### Scenario: The bowl
- **WHEN** a lake's water block, ring and basin cells above the level are masked
- **THEN** the bowl holds all three with the lake's label, the wet cells lie in it, a cell of another lake or of none is not in it, and the tiles of a partition of one stored surface give the whole grid's bowl

### Requirement: GEN-206 K7 keeps the rim of a lake above its level
K7 SHALL keep the rim of each lake above its level: a cell in no lake's zone (an H1 cell that is a lake's water, ring or bowl) with a cell of lake l's zone among its 8 neighbours has the floor l's level plus 0.376 m, except in the H1 cell of the spill of an overflowing l and except a cell of a lake's bed (GEN-214). At the end of the pass a rim cell under its floor is raised to it; every other cell is K7's result bit for bit. The floor is a function of the cell and the lakes alone; whether it binds on a cell is the bed's (GEN-214), a function of the cell set, so for one cell set and one K7 layout tiles agree (CON-30). After the 0.25 m rounding of the stored change no rim cell stands under its lake's level unless it is a cell of a bed.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E4: bowls and rims; the day-1 attribution put 66 % of the rim cells under their level in K7's carve), owner 2026-12-02 (deep cuts are a fault), GEN-167, GEN-176, TEST-183, TEST-190; lead 2026-12-04 22:55 (the freeze of version 1 left ledges up to 53 m high, the owner's flight, frame-1675: the floor binds after the pass); owner 2026-12-06 (S-Erosion-8 E4, option B), GEN-214
Detail:
- the floor is the level + 0.25 m (the epsilon of TEST-183) + 0.125 m (half the 0.25 m rounding of the stored change) + 1 mm (the f32 error and the tie of the rounding), so the stored surface is more than 0.25 m above the level; a cell beside two lakes takes the greater floor
- no floor on a cell of a zone: water, ring and bowl cells keep their surface, so a bowl is not lifted to its level (the flat-dry guard of TEST-190)
- a cell in another lake's bowl (its zone, or its dry shore margin) is no rim of the lake whose water lies beside it: the rim census (TEST-183, TEST-199) does not judge it against that lake, since GEN-206 floors the cells in no zone only (a cell of another lake's zone is no rim by the first sentence) and the two lakes of a cascade meet at a dam cell of one zone; the census reads the bowl label, which is broader than the zone: it also skips another lake's dry shore margin cells (coast, after GEN-214: 7 such cells in 2 lakes stand 0.31 and 1.33 m under the neighbour's level; before it the lakes did not touch)
- no floor on a cell of a lake's bed (GEN-214): the bed beside the zone is under the level and joined to the water, and a wall on it would hold the water at the zone edge (frame 34611); the writer restores such a cell to K7's value before the floors bind, and the floor stays on every cell the bed does not hold (a cell under the level that the guards of GEN-214 cut off)
- K7 carves the rim as it carves any cell; the floor binds after the pass (`max(K7's result, floor)` on a floored cell) and no stage reads it: a floor changes no cell but the cells it raises, and fixes none; the lift of a cell is the depth of K7's result under its floor and no more (version 1 of these rules froze a floored cell at its start surface and left a band of cells standing up to 53 m above their carved neighbours, frame-1675); `k7_tile_floored` takes the floor as a function of the face's local cell, `k7_tile` has none and gives the bits of before; a dry gully K7 carved through the rim under the floor becomes a closed pit just outside it (the stage's pit count reads the raised surface) and the lift is not booked in the sediment ledger
- K7 reports the pre-floor value of every core cell a floor raised (`K7Result::raised`), so the writer can restore a bed cell
- the zones and levels are the producer's (`lakes_from_hydro`); a tile whose window and the cells round it touch no zone has no floor; the L tile's key carries the version of these rules (`RIM_FLOORS_VERSION`, 4: version 3 added the holes of GEN-209 and the sea floor of GEN-210, version 4 the bed of GEN-214), so a store made before them is refused
- rivers off; with rivers on a channel cell (a cell the burn lowered or a cell of a line) is not raised: it keeps the burn's cut (the river mouth of TEST-183's split)

#### Scenario: A rim cut by the carve
- **WHEN** a tile is baked whose surface has a valley cut past a lake's rim
- **THEN** the cells round the lake's zone stand at or above the level plus 0.25 m, except the cells of the lake's bed, which keep K7's value, and no cell of the zone is raised

#### Scenario: K7 with floors
- **WHEN** K7 runs on a tile with floors, with none, and in two tilings
- **THEN** a floored cell is its floor where K7's result is under it and K7's result otherwise, bit for bit; no floor, and a floor under K7's result everywhere, give `k7_tile`'s bits; and a smaller tile whose window holds the rim reads the same rule

### Requirement: GEN-209 A cell under the level that joins the lake's water or is closed in by its bowl is bowl
The bake SHALL make a cell wet of lake l when it is a cell of l's bed (GEN-214), and bowl of l when it lies in a piece of ground that no mask holds, that l's bowl alone closes round and that is at most `POCKET_MAX_CELLS` (55) cells across, for its cells under l's level. The lowest id takes a cell two lakes reach. A cell the pocket rule adds is not wet (GEN-167). Open pieces and cells above the level keep their status. Every read of a pocket lies within a halo of 64 cells, which the writer requires, so on one stored surface the mask windows and the threads agree (CON-30).

Verify: A
Status: active
Source: Lead 2026-12-05 (S-Erosion-8 E4: bowls without holes; the owner's frames 23074, a hole in a bowl at -37.2424, -162.442, and 34611) and 2026-12-06 (a flood from the bowl at the level, bounded by the halo; no third rule), GEN-167, GEN-163, TEST-199; owner 2026-12-06 (option B: the flood is the bed of GEN-214, set-wide and wet), GEN-214
Detail:
- cause: a cell under the level in no zone, past the 1-cell rim floor of GEN-206, was bowl nowhere, so the water pass drew no water there; the cells that joined the water under the level are now the bed of GEN-214 (wet, no reach limit beyond the cell set), which also covers the cells the 64-step flood added (every one of them joins the water)
- the pockets (`close_pockets`): the pieces of the window's unmasked ground (8 neighbours; the masks are the zone, the dry shore and the bed) are labelled; a piece is closed when it touches no edge of the window and every cell beside it is the bowl of one lake
- a closed piece is filled whole, for its cells under the level, when it is at most 55 cells across either way; a pocket under the level that no path under the level joins to the water (a depression behind a ridge that the bowl closes round) is such a piece
- a piece between the bowls of two lakes, a piece touching the edge of the window and a piece wider than 55 cells stay dry; cells at or above the level never change status, so the tint (REND-070) and the mask above the level are as before
- the writer needs a halo of 64 cells (`HOLE_HALO_CELLS`: the reach holds the pocket, its ring and their shore margin) and refuses a tile whose halo and `LBake::holes` disagree (on below 64, off at 64 or more); the halo is in the tile keys, so a holes-off bake never shares a key with a holes-on one
- `holes` is named, never derived: the production layout (`RegionLayout::holes`, halo 64) has it on; only a test layout or a fixture with a halo under 64 sets it off explicitly, and the writer refuses a halo under 64 with it on, so no layout loses the pockets silently
- the mask reads the stored surface: K7 runs on every tile first, then the bed is flooded over the stored pre-floor surface of the cell set, then each tile's mask is made on the stored (0.25 m) `B + L` of all the tiles
- a cell of no baked tile has no height and the pockets and the bed stop there
- so the bowl is a function of the stored data, as the census reads it
- the water section of a tile depends on the stored cores of the cell set (the bed) and of the tiles within 64 cells (the pockets); a bake writes the commit's tiles together (`bake_l` takes the commit's whole tile set; a partial list masks against missing cores), and for one K7 layout the bowl is the same at any thread count and schedule (a cell of a tile a bake leaves out has no height); a different K7 tile layout or halo is a different K7 world (ADR 0119) and gives a different surface and bowl
- a flood or a pocket stops at the edge of a cube face (the cells beyond hold no height): a bed or a pocket on a face's edge is not filled (a known limit; the bench regions lie inside a face)
- a flood or a pocket stops at the edge of the commit's cell set as well: a region edge cuts a bed and a pocket (ADR 0136 point 7); the bench cuts lose at most 21 cells, within 8 cells of the cut, and none of the alpine's (`lanes/digest/sprints/S-Erosion-9/e5-bed-seam.md`), and a bed whose only zone lies across the edge is lost whole; the stitch across commits is GEN-218
- the bowl cells the pocket rule adds are dry in the mask (only a cell of the zone or the bed under the level is wet, GEN-167); the water pass draws water on them where the ground is under the level
- E1's halo (GEN-205) reads the bowl as wet: the bed's cells and the cells the pockets add, and a ring of one cell round them, are read plain, not smoothed (cells under the level only)
- GEN-207's connected bowl (parked on `spike/e5-bowl-connected`, a runtime rule over cells of the baked bowl) is not in the specs; the bed is its bake-side form
- the L tile's key carries the rules (`RIM_FLOORS_VERSION`, 4)

#### Scenario: A hole in a bowl
- **WHEN** a corridor under the level runs from a lake's water through the bowl and out past its edge for 100 cells, a chain joined to it through corners, a small and a tall pocket the bowl closes round, and a pocket outside the margin lie under the level
- **THEN** the corridor's cells and the chain are wet bed cells to their end; the small pocket is bowl and dry in the mask; the tall pocket (wider than 55 cells) and the pocket outside the margin are not bowl; and every mask-window halo of 64 or more on one stored surface gives the same bowl

### Requirement: GEN-210 K7 keeps land above the sea outside a lake's zone
K7 SHALL keep the land above the sea: a cell in no lake's zone whose base `B` is above the sea level has the floor sea level plus 0.376 m, except a cell of a lake's bed (GEN-214). At the end of the pass such a cell under its floor is raised to it (the greater of this floor and a rim floor binds); a channel cell keeps the burn's cut; every other cell is K7's result bit for bit. The floor is a function of the cell, its `B` and the sea level alone; whether it binds on a cell is the bed's (GEN-214), a function of the cell set, so for one cell set and one K7 layout tiles agree (CON-30). With rivers off, after the 0.25 m rounding no stored such cell stands at or under the sea level unless it is a cell of a bed.

Verify: A
Status: active
Source: Lead 2026-12-05 (S-Erosion-8 E4: dry inland cells with `z` at or under 0 on the bench; the attribution put families 1 and 2 on K7's rounding and carve of low land), GEN-206, TEST-200; owner 2026-12-06 (S-Erosion-8 E4, option B: the sea floor never lifts a lake's bed), GEN-214
Detail:
- the floor is the sea level + 0.25 m + 0.125 m + 1 mm, GEN-206's margin over the sea level, so the stored surface is more than 0.25 m above the sea
- land is `B` above the sea level; a cell with `B` at or under it keeps K7's result; water, ring and bowl cells of a zone keep their surface (a lake under the sea level is none); a cell of a lake's bed keeps K7's value (the pad the floor made at 34611 lifted a bed of -6.3 to -1 m to 0.38 m)
- K7 carves as before and no stage reads the floor; the floor changes no cell but the cells it raises and fixes none; `k7_tile_floored_sea` takes it as a function of the face's local cell, `k7_tile_floored` has none and gives the bits of before; the writer restores a bed cell to K7's pre-floor value (`K7Result::raised`, GEN-206)
- a pit of K7 inland that the floor fills leaves a flat hollow: the cells stand at the floor and the hollow's depth is its rim's height above the sea minus 0.376 m (deep alpine pits above the sea are GEN-120's keep-pits, not this rule's)
- the floor is not booked in the sediment ledger (as GEN-206's is not); it guarantees the stored surface `B + L`, the plain read: the runtime's smoothed read away from water (GEN-205) is not bounded by it
- the H1 cell of the spill of an overflowing lake is exempt as under GEN-206: the outlet stays as K7 makes it
- a tile no lake touches has the floor on every cell; a bake without the floors has none, and its key is marked as GEN-206's is

#### Scenario: Land under the sea
- **WHEN** K7 leaves land cells outside every zone at or under the sea level
- **THEN** each stands at the floor unless it is a cell of a lake's bed, a cell of `B` at or under the sea and a cell above the floor are K7's bits, a river's cell keeps its cut, and a smaller tile reads the same rule

### Requirement: GEN-182 K7's tile layout is part of its definition
K7 SHALL be defined over a fixed tile grid of each cube face (ADR 0119): the face's `n x n` cell lattice cut into square tiles of `tile` cells an edge, tile `(ti, tj)` covering the cells `[ti x tile, (ti + 1) x tile) x [tj x tile, (tj + 1) x tile)` (the grid origin is the face's cell `(0, 0)`), each solved in a window of its core plus a halo of `halo` cells on every side. The layout SHALL be a pure function of the face lattice `n`, of `k` and of the profile, never of the request order, the region asked for, the thread count or the schedule:

Verify: B
Status: planned
Source: ADR 0119 (owner, 2026-11-12); architect D119 item 1

Detail: - `tile` divides `n`, is a multiple of the base stride (4) and is more than twice `halo`; `halo` is at most `n / 8` and, for a tile with channels, at least `DISC_RADIUS_MAX` plus the smallest profile carry (GEN-169), so that the halo holds the trench disc and the profile's carry; K7 SHALL refuse a layout that breaks any of these, naming the parameter;
- the layout's values (current value: `TileGrid` and `K7Params` as built; 128 halo cells at the decision) SHALL be inputs of K7's key, with the width law and the flood rules; a different layout is a different generator definition, a new key and no reuse of results; a change of tile size or halo is a generator change with a re-bake, never a free setting;
- for one layout, input set and version, K7's result SHALL be bit-identical under any thread count, schedule, order and worker assignment (CON-14, CON-30), and no tile's result SHALL depend on which other tiles were asked for. This is K7's result: a tile's change after pass one, floors included. What the region writer stores is not K7's result alone: the bed's restored cells (GEN-214) in a tile's change and core and the water section of its record are functions of the stored data and of the commit's cell set (ADR 0136 point 4); a commit is a store directory of its own and the tile key carries no cell set.

At a region edge: a region SHALL be the union of whole tiles of the canonical grid, and K7's result for a tile SHALL be the result the same tile has in any other region or in the planet; a region edge adds no tile border, no halo of its own and no outlet. At a coast: cells at or below the sea level (a key input) are the outlets of a window, are neither lowered nor carry (GEN-169, GEN-176), and a window that holds sea runs the same rules as one that does not. At the window's border: the border is an outlet of the window's flood and the cells within `halo` of it are not part of the tile's result. At a cube-face edge: the halo past the face edge is the extended plane of the face (as built); how the tiles of two faces agree there is NOT yet defined and SHALL be settled with the face-seam work (REND-063) before any planet bake; the architect decides whether K7 results at face edges are canonical before then.

K7 is not validated against an unpartitioned reference (ADR 0119 point 4): CON-08's partition-invariance and border-agreement checks are replaced, for K7, by the tier B execution test (TEST-130) and the seam gate G-SEAM.

#### Scenario: One layout, many schedules
- **WHEN** K7 runs on one layout with 1, 3 and 8 threads and two schedules
- **THEN** every tile's result is the same bits

#### Scenario: A region
- **WHEN** a region is baked for a set of whole tiles and the same tiles are baked as part of a larger region
- **THEN** K7's results of the shared tiles are the same bits (the record's restored bed cells and its water section may differ where a bed or a pocket crosses the region's edge: GEN-209, GEN-218)

#### Scenario: A different layout
- **WHEN** the halo or the tile size changes
- **THEN** the key changes and no stored result of the other layout is reused
