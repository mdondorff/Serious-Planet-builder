## ADDED Requirements

### Requirement: GEN-219 A lake's level is capped by the fine sill through which it drains
The bake SHALL give each lake an effective level: its H1 level capped by the minimax sill, over the pre-floor stored surface of the commit's cell set, from the lake's water to the sea or to the water of a lake with a lower level. A lake none of whose water holds against that drain SHALL be dropped. The effective level is the level of the lake's water, bed, masks and basin table, and a dropped lake is stored dry (a playa) with its zone ordinary ground.

Verify: A
Status: active
Source: Owner 2026-12-06 (S-Erosion-8 E4 Q6: lake levels against fine sills; fix at the source stage), lead 2026-12-07 (S-Erosion-9 E3), GEN-214, GEN-206, GEN-210, GEN-167
Detail:
- cause: a lake's H1 level is the spill of its basin on the coarse cells (816 m); on the fine surface its water cannot stand above the lowest sill through which it drains. With the bed (GEN-214) a level above the fine sill floods the whole plain to the sea: at taper 40 the coast lake 8688821553475663783 (H1 level 3.39 m, fine sill to the sea -0.03 m) held 2,038,081 wet cells (22 % of the region box) and left 8,721 wet cells beside the sea at another level and 8,777 dry rim cells 3.42 m under its level (`lanes/digest/sprints/S-Erosion-9/e3-coast-attribution.md`)
- the region of a lake: the cells under its H1 level joined to its zone water (8 neighbours); a lake whose region touches no drain keeps its H1 level and costs no search
- a drain: the sea, a cell with `B` at or under the sea level in a connected set of such cells that reaches the edge of the cell set or of the face (an inland depression under the sea level is a wall, as for the bed), or the water of an earlier lake at its effective level; D(c), the lowest level at which water at a cell reaches a drain, is the minimax of the cells' surface over the paths to it
- the level: if some seed of the lake lies in a closed part of its region the lake keeps its H1 level and the seeds of the parts that drain are not water; otherwise it is the highest min(H1 level, D(seed)) over the seeds with D above their own surface, and a lake with none is dropped, as is one whose level would be at or under the sea floor's height (GEN-210)
- order: the lakes are taken by ascending H1 level, then id, so a lower lake's effective level is the drain of a higher one: two lakes joined under both levels stand at the lower one, a sill between them above the lower lake caps the upper lake at the sill; a lake dropped or not yet taken is a wall
- the floors of pass one are made with the H1 level and a lower level only lowers them: the writer gives the cells a floor raised (K7's `raised`) their pre-floor value back or the lower floor, and the sea floor to the cells of a dropped lake's zone; the H1 cell of the spill keeps its exemption from the rim floor and the sea floor
- the levels are a function of the stored pre-floor surface of the cell set, the zones and the H1 levels, in a fixed order of the lakes: the same at any thread count (CON-14, CON-30), and a cell of no baked tile is a wall as for the bed
- the stored level of a lake in the basin table is the effective one, so the water pass, the masks, the censuses and the editor read the level the water stands at; `PLANET_LAKE_LEVELS_LOG` prints the counts of a bake
- bench (taper 40, rivers off, seed 14): coast 22 of 44 lakes lowered and none dropped, rim cells under their level 8,777 -> 0, wet cells beside the sea at another level 8,721 -> 0, wet cells beside another lake's water more than 0.25 m apart in level 1,864 -> 146, dry cells in another lake's bowl 1,040 -> 724; alpine, hills and piedmont: no lake lowered or dropped, their censuses unchanged
- the L tile's key carries the rules (`RIM_FLOORS_VERSION`, 5)

#### Scenario: A lake on a plain that runs down to the sea
- **WHEN** a lake's zone lies on a plain that slopes to the sea with no pit and no ridge under its H1 level
- **THEN** the lake is dropped: no cell of it is water, it is stored dry, and no land cell of the plain ends at or under the sea

#### Scenario: A pit behind a sill
- **WHEN** a pit lies behind a sill under the lake's H1 level on the way to the sea or to a lower lake
- **THEN** the lake's level is the sill, and a lake joined to a lower lake under both levels stands at the lower level
## MODIFIED Requirements

### Requirement: GEN-214 A lake's water covers its bed
The bake SHALL make wet, for lake l, every cell of l's bed: a cell joined to a wet cell of l's zone (GEN-167) through cells whose pre-floor stored surface `B + L` is under l's effective level (GEN-219; 8 neighbours), to any distance in the commit's cell set, with these guards: no cell of another lake's zone; only cells whose `B` is above the sea level; a cell of no baked tile (the edge of the commit, of the cube face) stops the flood. A cell that two beds reach goes to the lowest id.

Verify: A
Status: active
Source: Owner 2026-12-06 (S-Erosion-8 E4, frame 34611: option B, the lake extent follows the fine surface), lead 2026-12-06 (the brief `e4-34611-brief-2026-12-06`), GEN-167, GEN-206, GEN-209, GEN-210, ADR 0119 (K7's tile layout; its reading of CON-30 is for K7 only), ADR 0136 (proposed)
Detail:
- A bed cell is wet with its lake's label and is in the bowl.
- The floors of GEN-206 and GEN-210 SHALL NOT raise a bed cell: its stored value is K7's own.
- The bed is a function of the stored pre-floor surface of the cell set, the lakes and the sea level alone, so for one K7 layout and one cell set it is the same at any thread count and schedule (CON-14); a different tile layout or halo is a different K7 world (ADR 0119, GEN-182) and gives a different surface and so a different bed.
- cause: GEN-167's H1 zone squares clip a lake at the zone edge, GEN-210's sea floor lifts the clipped bed outside the zone to a pad at the sea plus 0.376 m, and GEN-206's rim floor stands a wall on the zone edge (frame 34611, the coast's walled ponds, 35 straight runs of the coast on H1 lines)
- the flood starts from the zone's wet cells of l (zone cell and surface under l's level); a zone cell at or above the level is dry ground inside the zone and does not pass the flood
- the surface is the pre-floor stored surface: `B` plus the change K7 gives a cell before the floors bind, rounded to the 0.25 m of the record. A floor only raises a cell and a bed cell is not raised, so the flood over the floored surface (the stored one) gives the same bed: there is no fixed point
- the sea guard reads `B`, not the surface: an inland bed lies under the sea level (alpine lakes 47 and 8: 209 and 452 cells at or under 0 m on the bench), and no bed cell has `B` at or under the sea on the bench; the guard keeps a lake whose level is above a coast's land from flooding the sea
- no spill guard: the effective level (GEN-219) bounds the flood at the fine sill, so the flood does not walk down an outlet; the H1 cell of the spill keeps its exemption from the floors (GEN-206, GEN-210), read from `spill_id` as `(low half, high half modulo the H1 cells of a face)` for the plane grid and the compact grid alike (TEST-211)
- the flood is set-wide: its reach beyond the 64 steps of GEN-209 is needed (piedmont lake 24: 838 of 1,542 bed cells beyond 64 steps from the zone's water; coast lake 26 3,604 of 5,328, lake 33 2,509 of 3,503, lake 8 1,197 of 3,079), and a capped flood would end on a square of the grid
- the cell set is part of the result: a bed stops at a cell of no baked tile (the writer bakes the commit's whole tile set together, ADR 0136); a lake whose bed crosses the commit's edge is cut there, a known limit like the cube face's edge. This is the bench rule, not the final one: the stitch across commit edges is a requirement of the planet bake, before any planet bake (ADR 0136 point 7, `docs/status.md`); on the bench 20 bed cells of one coast lake lie next to a cell of no baked tile
- the writer holds K7's pre-floor value of every cell a floor raised (`K7Result::raised`, sparse) beside the stored cores; the base is read at the visited cells only
- GEN-182 is about K7's result and holds: K7's change of a tile is the same bits in any region. What the writer stores is not K7's result alone: the floors' lifts and, with this rule, the bed's restored cells (a tile's core and change) and the water section depend on the commit's cell set; two commits of different cell sets can store different bytes under one tile key (the key carries no cell set: every commit has a store directory of its own). ADR 0136 (proposed) carries this reading of CON-30 for the writer and the region-edge seam (the stitch across commit edges is tracked in `docs/status.md`, before any planet bake)
- the bed runs with the pocket switch of the writer (`LBake::holes`, a halo of 64 or more): a layout with it off (fixtures with a halo under 64) has no bed, and its floors bind as before
- the stage order of the bake is K7 on every tile, the bed, the masks, the fill plane (GEN-213 reads the writer's lake cells with the bed's cells in them and fills none of them)
- K7's tile stats (`LTileStats`) describe the pass's floored surface, as before; a bed cell's restored value is not in them
- two lakes' beds that meet: a cell both reach goes to the lowest id; a fine corridor under both levels sets both lakes at the lower of their levels (GEN-219), so the water surface does not step at the meeting; the census reports the lake pairs still more than 0.25 m apart in level (`lake_step_cells`, a record: coast at taper 40 146 cells after GEN-219, 1,864 before)
- a bed cell is in the lake's bowl (GEN-167) and in the cells the fill plane leaves unfilled (GEN-213)
- the L tile's key carries the rules (`RIM_FLOORS_VERSION`, 4)

#### Scenario: A bed beyond the zone and beyond 64 steps
- **WHEN** a lake's zone holds water, the ground past the zone's edge stays under the level for 100 cells (a plain), a ridge above the level closes it on the far side, and the tile layout has the plain across three tiles
- **THEN** every plain cell is wet with the lake's label, the cells above the level are not, the result is the same on one thread and on four, and no cell of the plain stands at a floor

#### Scenario: The guards
- **WHEN** a bed would join another lake's zone, a cell with `B` at or under the sea, and a cell of no baked tile
- **THEN** the flood stops at each, the cells beyond are dry, and a cell two beds reach goes to the lower id
