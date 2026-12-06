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
