## ADDED Requirements

### Requirement: TEST-208 A commit's cell set changes only the bed cells that joined a zone through the cut
The bed seam of a commit's cell set (ADR 0136 point 7) SHALL be measured on a fixture and on the bench: a commit baked whole and again with tiles left out, the common tiles compared.

Verify: A
Status: active
Source: Owner 2026-12-06 (S-Erosion-8 E4, guardrail 2), lead 2026-12-06 (S-Erosion-9 E5: the seam measured through a bed, a results file, a fixture test), ADR 0136, GEN-182, GEN-209, GEN-214, GEN-218
Detail:
- tier A (`lake_bed_baked`, a fixture face baked in tiles): the fixture face baked as four 256-cell tiles and as three, each tile left out in turn: no cell of the common tiles gains water, 0, 0, 5 and 0 bed cells are lost (the farthest 3 cells from the absent tile), and no stored core differs; the farthest distance is printed, not asserted
- not covered: a floored cell that a bed restores across the cut (the stored change of a common tile then depends on the set, GEN-182, GEN-214); no cut of the fixture contains one, so the claim stands by construction there; on the E3 bench the stored core differs in 23 and 7 cells in two coast cuts (`e5-bed-seam-gen219.md`) and the cause is not attributed (the floors re-applied for a shifted effective level are a candidate)
- the bench records (`lanes/digest/sprints/S-Erosion-9/e5-bed-seam.md`, the E4 bed build: the stored core differs in no cell, the labels in at most 21 cells within 8 cells of the cut; `e5-bed-seam-gen219.md`, the E3 build): the coast and alpine commits cut eight ways; on the E3 build the five coast cuts shift the wet label in up to 1,912 cells and the bowl label in up to 742, as far as 137 cells from a cut, the stored core in up to 23 cells, and the effective levels of one or two lakes a cut by at most 0.027 m, with no change of a drop to a playa
- when GEN-218 is implemented the counts flip to 0 and the test also bakes the fixture as two commits and compares them with the one commit
- the two-commit test includes a bed whose zone lies in one commit (GEN-218): the fixture's zone spans all four tiles, so that case needs a second lake or a shifted zone

#### Scenario: A tile left out of the cell set
- **WHEN** the fixture is baked with and without one tile
- **THEN** the common tiles gain no water, lose the counted bed cells beside the absent tile, and keep every stored core bit for bit

## MODIFIED Requirements

### Requirement: TEST-203 A lake's water covers its bed and no floor lifts it
Tier-A and tier-B tests SHALL cover GEN-214: the bed flood on grids, K7's pre-floor report, the writer on a fixture commit, and a census on the bench baked rivers off.

Verify: A
Status: active
Source: Owner 2026-12-06 (S-Erosion-8 E4, option B), GEN-214, GEN-206, GEN-209, GEN-210, TEST-199, TEST-200
Detail:
- tier A (`bake_lake_bed`, grids of `B + L`): a bed beyond the zone, a plain of 252 cells (the reach past 64 steps), a ridge across the plain, another lake's zone stopping it, the spill H1 cell of an overflowing lake (the function's optional guard, which the writer no longer passes: GEN-219 bounds the flood), a cell with `B` at the sea, a cell of no baked tile, the lowest id on two beds, corner joins (8 neighbours), and the mask and bowl of a window with a bed (a bed cell is wet and bowl with its lake's label)
- tier A (`bake_k7`): `K7Result::raised` holds the pre-floor change of every core cell a floor raised, by the sea floor and by a rim floor, and no other; with no floor it is empty; the unreported cells and the deposit are as without the report; `K7Result::channel` (GEN-219) is ascending, holds none of the raised cells and has the same count with and without the floors
- tier A (`lake_bed_baked`, a fixture face baked in tiles): the fixture of `lake_holes_baked` with a plain past the zone, baked in one tile with the floors on and off (the same water bit for bit and no bed cell at a floor: the bed is read on the pre-floor surface, so there is no fixed point and a bed cell's stored value is `B` plus K7's own change rounded to 0.25 m), on one thread and on four (the same bake), and in four tiles (the bed covers the far low ground across the tile edges; the surface at the ridge differs by K7's layout, ADR 0119)
- tier A (`lake_bed_baked`): a layout with the pocket switch off (halo 32) has no bed: only the zone's cells are wet
- tier A (`lake_holes`): a closed pocket is judged against the lake that closes it, not a higher lake nearby
- not covered by a test, read on the bench: that a bed cell is in the cells the fill plane leaves unfilled (GEN-213 reads the writer's lake cells; no fill test moved), a tile no lake's window touches that holds bed cells (the `touches` branch of the mask stage), and a bake of a cut tile set (the seam measurement of ADR 0136, TEST-208: with tiles left out the wet label differs in up to 1,912 cells within 137 cells of the cut and the core in up to 23 cells, `e5-bed-seam-gen219.md`)
- the census (`lake_rims`, `lake_holes`): holes within the fill's reach 0 and beyond it 0 in every region of the bench except where a guard cuts (the commit's edge), pockets closed in by one lake's bowl 0; water cells added, straight runs of 8 or more on H1 boundaries and the dry cells under a level are printed before and after
- the census also prints the bed cells 8-adjacent to sea water at a different level (a step in the water surface) and the bed cells next to a cell of no baked tile (the region-edge limit of GEN-214); expect 0 steps; the region edge count is a record
- the fill plane (GEN-213, TEST-202): guard 1 (a lake's cells are never filled) holds with the bed's cells, since the fill reads the writer's lake cells; a fill test whose expectation moves is named in the PR and told to the fill's author
- the bench before B (the E4 bench's no-floor commits, before E1's drivers, so not main's rules on today's surfaces; the census of the PR is on today's surfaces): the added cells of B alpine 2,548, hills 78, piedmont 2,374, coast 23,933 (31,330 with the pad and the pits), straight runs on H1 lines of the clip 35 on the coast, 5 on alpine, 4 on piedmont, 1 on hills (recorded, not gated; the after-numbers go in the PR)

#### Scenario: The bench (a recorded read, not a test: it needs the baked bench under `SeriousPlanetData`)
- **WHEN** the bench is baked again with GEN-214 and read with `lake_rims`
- **THEN** the census prints the added cells, the straight runs on H1 boundaries and the holes before and after for the four regions
