## ADDED Requirements

### Requirement: TEST-203 A lake's water covers its bed and no floor lifts it
Tier-A and tier-B tests SHALL cover GEN-214: the bed flood on grids, K7's pre-floor report, the writer on a fixture commit, and a census on the bench baked rivers off.

Verify: A
Status: planned
Source: Owner 2026-12-06 (S-Erosion-8 E4, option B), GEN-214, GEN-206, GEN-209, GEN-210, TEST-199, TEST-200
Detail:
- tier A (`lake_bed`, grids of `B + L`): a bed beyond the zone, a plain of 100 cells, the reach past 64 steps, another lake's zone stopping it, the spill H1 cell of an overflowing lake, a cell with `B` at the sea, a cell of no baked tile, the lowest id on two beds, a zone cell at the level, corner joins, 8 neighbours
- tier A (`bake_k7`): `K7Result::raised` holds the pre-floor change of every core cell a floor raised and no other; with no floor it is empty; the core, the stats and the deposit are as without the report
- tier B in a tier-A file (`lake_bed_baked`): the fixture of `lake_holes_baked` with a plain past the zone baked in one tile, four and nine, and with the tile set cut: the same bed in every layout of the same cell set, no bed cell stands at a floor, the tile with no lake in its window holds the bed cells that lie in it, the cut set differs only within the bed's reach of the missing tile
- tier A: the stored surface of a bed cell is `B` plus K7's own change rounded to 0.25 m; the flood on the floored surface gives the same bed (no fixed point)
- the census (`lake_rims`, `lake_holes`): holes within the fill's reach 0 and beyond it 0 in every region of the bench except where a guard cuts (the commit's edge), pockets closed in by one lake's bowl 0; water cells added, straight runs of 8 or more on H1 boundaries and the dry cells under a level are printed before and after
- the census also prints the bed cells 8-adjacent to sea water at a different level (a step in the water surface) and the bed cells next to a cell of no baked tile (the region-edge limit of GEN-214); expect 0 steps; the region edge count is a record
- the fill plane (GEN-213, TEST-202): guard 1 (a lake's cells are never filled) holds with the bed's cells, since the fill reads the writer's lake cells; a fill test whose expectation moves is named in the PR and told to the fill's author
- the bench before B (rivers off, seed 14): the added cells of B on the no-floor commits alpine 2,548, hills 78, piedmont 2,374, coast 23,933 (31,330 with the pad and the pits), straight runs on H1 lines of the clip 35 on the coast, 5 on alpine, 4 on piedmont, 1 on hills (recorded, not gated; the after-numbers go in the PR)

#### Scenario: The bench (a recorded read, not a test: it needs the baked bench under `SeriousPlanetData`)
- **WHEN** the bench is baked again with GEN-214 and read with `lake_rims`
- **THEN** the census prints the added cells, the straight runs on H1 boundaries and the holes before and after for the four regions

### Requirement: TEST-204 The dilated lake mask cuts shores and islands by the surface and leaves the halo alone
Tier-A and tier-C tests SHALL cover REND-072: the dilation of the mask source, the halo's flags and weights unchanged, and the shore and the island of a lake node in a still.

Verify: A, C
Status: planned
Source: Owner 2026-12-06 (S-Erosion-8 E4, option B with the render-mask dilation), REND-072, REND-065, REND-069, GEN-205, TEST-189
Detail:
- tier A (`water_lake`): a source with a lake and an island of 3 cells, read dilated by 1 and by 2 cells: the cells within the dilation of a source cell are in the mask, the cells beyond are not, a cell above the level is in the mask and draws nothing (the plan's test is the pass's), and the nearest lake wins
- tier A (`smoothed_shore`): the halo's wet flags, weights and the smoothed read of a lake world with a bed are bit for bit the same with and without the dilation in the plan's source, and the flags hold the bed's cells as wet (against main the halo's set grows by the bed: bed cells are water)
- tier C (`gpu_water`): a still of a lake with an island, the island's shore is the contour of the terrain at the level and the dry rectangle of the undilated mask is gone; the water goldens that read a lake mask move, declared in the change's `proposal.md` and reviewed by `golden-review`
- the size is the peninsula test's: one cell with no height limit leaves piedmont's angular peninsula unchanged (its outline is in the ground surface), two cells turn the dry rectangles into round islands; the constant is recorded with the stills

#### Scenario: The still (recorded)
- **WHEN** piedmont lake 24 and 34611 are rendered with and without the dilation
- **THEN** the dry rectangles inside the water are round islands and the shores follow the surface's contour; the stills go to the sheets of the lane

## MODIFIED Requirements

### Requirement: TEST-199 No hole under a lake's level joins its water outside its bowl
Tier-A tests SHALL cover GEN-209 and GEN-214: the bake's bed and pockets and a census of holes that floods on its own; on the bench baked rivers off the census SHALL read 0 holes (within and beyond the fill's reach) and 0 pockets closed in by one lake's bowl in every region.

Verify: A
Status: active
Source: Lead 2026-12-05 (S-Erosion-8 E4: bowls without holes; the owner's frames 23074 and 34611) and 2026-12-06 (the gate is not true by construction), GEN-209, GEN-167, TEST-183; owner 2026-12-06 (option B), GEN-214
Detail:
- the census (`lake_holes`, `commit_holes`) is a flood of its own, from the wet cells of each lake over cells under the lake's level that no other lake's mask holds (8 neighbours, to any distance in the box), with GEN-214's guards on a cell no mask holds: it does not enter a cell whose `B` is at or under the sea level and not the H1 cell of the spill of the lake it walks for; a hole is a reached cell in no bowl; heights are f64
- the census counts the cells joined through corners only apart, and the holes farther than the bake's reach of 64 steps apart (after GEN-214 none is left)
- a pocket is a cell under the level of the lake that closes its piece: a piece of unmasked ground that one lake's bowl closes round and that is at most 55 cells across is inside; a cell under the highest level of a bowl within 16 cells in any other piece is outside. A cascade's higher neighbour does not count for a closed piece
- the rim census (`lake_rims`) judges a rim cell against the lake beside it only when the cell is in no other lake's bowl: GEN-206 floors the cells in no zone, and two lakes of a cascade meet at a dam cell of one zone (coast: 7 cells in 2 lakes stood 0.31 and 1.33 m under the other lake's level)
- the `lake_rims` example prints `lake holes: N cells in K lakes (W within the fill's reach, B beyond it; D joined through corners only); pockets under a level: I closed in by one lake's bowl, O in open ground`, then the wet cells beside the sea's water at another level (a step in the water surface; expect 0) and the wet cells next to a cell of no baked tile (the region-edge limit of GEN-214, a record); it fails on any hole, any pocket inside or any rim under its level
- tier A (`bake_lake_bowl`): the pockets (24, 48 and 56 cells across, across tile edges, one closed by one lake and one between two lakes), another lake's mask stopping a flood, the lower id, a halo under 64 refused, the shore alone at halos 8 and 16, every tile of a partition and a longer halo equal
- tier A (`lake_holes`): the census on grids of `B + L`: a bay, a pocket, a corner join, another lake's mask, two lakes
- tier B in a tier-A file (`lake_holes_baked`): the fixture on a 512-cell face baked with and without the rim floors, in one tile and in four (the hole at the edge between two), and the writer's refusal; the H1 cell the zone surrounds is bowl in both
- bench after B (GEN-214, rivers off, seed 14): holes 0 in every region (before B, with the same census: alpine 949 and coast 11,604 cells beyond the reach, hills and piedmont 0); pockets closed in by one lake's bowl 0; open pockets alpine 1,691, hills 26, piedmont 46, coast 2,173; wet cells beside the sea at another level 0; wet cells next to a cell of no baked tile alpine 98, hills 617, piedmont 87, coast 21

#### Scenario: The bench (a recorded read, not a test: it needs the baked bench under `SeriousPlanetData`)
- **WHEN** the bench is re-baked with GEN-214 and read with `lake_rims`
- **THEN** the census reads 0 hole cells and 0 closed-in pockets in every region; the sea-step line reads 0; the open pockets and the region-edge cells are reported
