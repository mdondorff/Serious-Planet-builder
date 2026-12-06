## ADDED Requirements

### Requirement: GEN-218 Two commits whose edge cuts a lake's bed give the bed one commit gives
A world made of several commits SHALL give a lake whose bed or pocket crosses a commit's edge the bed and the pocket that one commit holding both sides gives: the bed flood and the pocket search read the stored cores of the neighbouring commit across the edge, or the commit's cell set holds every tile the lake's zone touches and the halo of GEN-209. A planet bake SHALL NOT proceed while a bed or pocket is cut at a commit's edge.

Verify: A
Status: planned
Source: Owner 2026-12-06 (S-Erosion-8 E4, guardrail 2: the region-edge seam measured under B), lead 2026-12-06 (S-Erosion-9 E5), ADR 0136 point 7, GEN-209, GEN-214
Detail:
- written before any planet bake; until the stitch exists GEN-214 and GEN-209 describe the cut as a known limit and `docs/status.md` tracks it
- today a bed or pocket stops at the commit's edge; the bench loses at most 21 cells within 8 cells of a cut, and a bed whose only zone lies across the edge is lost whole (TEST-208)
- its test is TEST-208's fixture (a tier-A test, like GEN-209's and GEN-214's): today the lost cells are measured, after the stitch the fixture baked as two commits equals the one commit
- a cut at a cube-face edge stays GEN-209's known limit and is settled with the face-seam work (REND-063) before any planet bake

#### Scenario: Two commits across a bed
- **WHEN** a lake's bed crosses the edge between two commits and the zone lies in only one of them
- **THEN** the other commit holds the bed's cells on its side that one commit holding both holds, with the same labels and the same stored cores

## MODIFIED Requirements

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
- a flood or a pocket stops at the edge of the commit's cell set as well: a region edge cuts a bed and a pocket (ADR 0136 point 7); on the bench the cuts lose at most 21 cells, within 8 cells of the cut (TEST-208), and a bed whose only zone lies across the edge is lost whole; the stitch across commits is GEN-218
- the bowl cells the pocket rule adds are dry in the mask (only a cell of the zone or the bed under the level is wet, GEN-167); the water pass draws water on them where the ground is under the level
- E1's halo (GEN-205) reads the bowl as wet: the bed's cells and the cells the pockets add, and a ring of one cell round them, are read plain, not smoothed (cells under the level only)
- GEN-207's connected bowl (parked on `spike/e5-bowl-connected`, a runtime rule over cells of the baked bowl) is not in the specs; the bed is its bake-side form
- the L tile's key carries the rules (`RIM_FLOORS_VERSION`, 4)

#### Scenario: A hole in a bowl
- **WHEN** a corridor under the level runs from a lake's water through the bowl and out past its edge for 100 cells, a chain joined to it through corners, a small and a tall pocket the bowl closes round, and a pocket outside the margin lie under the level
- **THEN** the corridor's cells and the chain are wet bed cells to their end; the small pocket is bowl and dry in the mask; the tall pocket (wider than 55 cells) and the pocket outside the margin are not bowl; and every mask-window halo of 64 or more on one stored surface gives the same bowl
