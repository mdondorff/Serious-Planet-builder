## ADDED Requirements

### Requirement: TEST-203 A lake's water covers its bed and no floor lifts it
Tier-A and tier-B tests SHALL cover GEN-214: the bed flood on grids, K7's pre-floor report, the writer on a fixture commit, and a census on the bench baked rivers off.

Verify: A
Status: planned
Source: Owner 2026-12-06 (S-Erosion-8 E4, option B), GEN-214, GEN-206, GEN-209, GEN-210, TEST-199, TEST-200
Detail:
- tier A (`bake_lake_bed`, grids of `B + L`): a bed beyond the zone, a plain of 252 cells (the reach past 64 steps), a ridge across the plain, another lake's zone stopping it, the spill H1 cell of an overflowing lake, a cell with `B` at the sea, a cell of no baked tile, the lowest id on two beds, corner joins (8 neighbours), and the mask and bowl of a window with a bed (a bed cell is wet and bowl with its lake's label)
- tier A (`bake_k7`): `K7Result::raised` holds the pre-floor change of every core cell a floor raised, by the sea floor and by a rim floor, and no other; with no floor it is empty; the unreported cells and the deposit are as without the report
- tier B in a tier-A file (`lake_bed_baked`): the fixture of `lake_holes_baked` with a plain past the zone, baked in one tile with the floors on and off (the same water bit for bit and no bed cell at a floor: the bed is read on the pre-floor surface, so there is no fixed point and a bed cell's stored value is `B` plus K7's own change rounded to 0.25 m), on one thread and on four (the same bake), and in four tiles (the bed covers the far low ground across the tile edges; the surface at the ridge differs by K7's layout, ADR 0119)
- tier B (`lake_bed_baked`): a layout with the pocket switch off (halo 32) has no bed: only the zone's cells are wet
- tier A (`lake_holes`): a closed pocket is judged against the lake that closes it, not a higher lake nearby
- not covered by a test, read on the bench: that a bed cell is in the cells the fill plane leaves unfilled (GEN-213 reads the writer's lake cells; no fill test moved), a tile no lake's window touches that holds bed cells (the `touches` branch of the mask stage), and a bake of a cut tile set (the seam measurement of ADR 0136: with one tile missing the bowl label differs in 10 to 12 cells within 4 cells of the gap, the core in none)
- the census (`lake_rims`, `lake_holes`): holes within the fill's reach 0 and beyond it 0 in every region of the bench except where a guard cuts (the commit's edge), pockets closed in by one lake's bowl 0; water cells added, straight runs of 8 or more on H1 boundaries and the dry cells under a level are printed before and after
- the census also prints the bed cells 8-adjacent to sea water at a different level (a step in the water surface) and the bed cells next to a cell of no baked tile (the region-edge limit of GEN-214); expect 0 steps; the region edge count is a record
- the fill plane (GEN-213, TEST-202): guard 1 (a lake's cells are never filled) holds with the bed's cells, since the fill reads the writer's lake cells; a fill test whose expectation moves is named in the PR and told to the fill's author
- the bench before B (the E4 bench's no-floor commits, before E1's drivers, so not main's rules on today's surfaces; the census of the PR is on today's surfaces): the added cells of B alpine 2,548, hills 78, piedmont 2,374, coast 23,933 (31,330 with the pad and the pits), straight runs on H1 lines of the clip 35 on the coast, 5 on alpine, 4 on piedmont, 1 on hills (recorded, not gated; the after-numbers go in the PR)

#### Scenario: The bench (a recorded read, not a test: it needs the baked bench under `SeriousPlanetData`)
- **WHEN** the bench is baked again with GEN-214 and read with `lake_rims`
- **THEN** the census prints the added cells, the straight runs on H1 boundaries and the holes before and after for the four regions

### Requirement: TEST-204 The dilated lake mask cuts shores and islands by the surface and leaves the halo alone
Tier-A and tier-C tests SHALL cover REND-072: the dilation of the mask source, the halo's flags and weights unchanged, and the shore and the island of a lake node in a still.

Verify: A, C
Status: planned
Source: Owner 2026-12-06 (S-Erosion-8 E4, option B with the render-mask dilation), REND-072, REND-065, REND-069, GEN-205, TEST-189
Detail:
- tier A (`water_lake`): a node's mask over a lake with an island 3 cells across holds every sample over the island (the dilation of 2 cells), and over an island 9 cells across the middle samples stay out; a node whose samples are half a cell apart reaches every sample whose nearest cell is within 2 of the lake, and one whose samples are four cells apart reads every cell of its 8-cell footprint; two lakes side by side: a sample belongs to the lake of its nearest source cell (the lower face and index on a tie) and never to both; at a coarse node (step 16) two lakes at mirror probes of a sample tie exactly (the exact integer squared offset in probe steps) and the lower id owns the sample whichever side it lies (the mirror test); the changed tests of REND-065 and REND-069 (the masks of fine and coarse nodes) assert the dilated sets exactly
- the halo: the source the halo and the CPU water field read is not changed by the dilation (`water_lake`: `window_flags` of the island source has the island dry); the halo's own tests (TEST-189) read that source. No test builds a world with a bed and compares the halo with and without the dilation: the dilation is in `node_lake_mask` only, which the halo does not call
- tier C: the goldens whose lake mask the dilation widens are those the tier C run names in `proposal.md`'s "Expected golden changes", reviewed by `golden-review`; the stills of 34611, 1675, 23074, piedmont lake 24 and coast lake 26 are a recorded read (`look-review`), not a golden test
- the size is the peninsula test's: one cell with no height limit leaves piedmont's angular peninsula unchanged (its outline is in the ground surface), two cells turn the dry rectangles into round islands; the sheets are in `lanes/digest/sprints/S-Erosion-8-e4e/lc-sheets/b-preview/`

#### Scenario: The still (recorded)
- **WHEN** piedmont lake 24 and 34611 are rendered with and without the dilation
- **THEN** the dry rectangles inside the water are round islands and the shores follow the surface's contour; the stills go to the sheets of the lane

### Requirement: TEST-208 A commit's cell set changes only the bed cells that joined a zone through the cut
The bed seam of a commit's cell set (ADR 0136 point 7) SHALL be measured on a fixture and on the bench: a commit baked whole and again with tiles left out, the common tiles compared.

Verify: B
Status: planned
Source: Owner 2026-12-06 (S-Erosion-8 E4, guardrail 2), lead 2026-12-06 (S-Erosion-9 E5: the seam measured through a bed, a results file, a fixture test), ADR 0136, GEN-182, GEN-209, GEN-214, GEN-218
Detail:
- tier B in a tier-A file (`lake_bed_baked`): the fixture face baked as four 256-cell tiles and as three, each tile left out in turn: no cell of the common tiles gains water, 0, 0, 5 and 0 bed cells are lost (the farthest 3 cells from the absent tile), and no stored core differs
- the bench record (`lanes/digest/sprints/S-Erosion-9/e5-bed-seam.md`): the coast and alpine commits cut eight ways; the stored core differs in no cell, the wet and bowl labels in at most 21 cells within 8 cells of the cut; GEN-218 turns the record into a gate once the stitch exists

#### Scenario: A tile left out of the cell set
- **WHEN** the fixture is baked with and without one tile
- **THEN** the common tiles gain no water, lose the counted bed cells beside the absent tile, and keep every stored core bit for bit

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
- the `lake_rims` example prints `lake holes: N cells in K lakes (W within the fill's reach, B beyond it; D joined through corners only); pockets under a level: I closed in by one lake's bowl, O in open ground`, then the dry cells in another lake's bowl beside a lake's water (a record: the dam cells the rim census skips, and how many of them lie under that lake's level), then the wet cells beside the sea's water at another level (a step in the water surface; expect 0) and the wet cells next to a cell of no baked tile (the region-edge limit of GEN-214, a record); it fails on any hole, any pocket inside or any rim under its level
- tier A (`bake_lake_bowl`): the pockets (24, 48 and 56 cells across, across tile edges, one closed by one lake and one between two lakes), another lake's mask stopping a flood, the lower id, a halo under 64 refused, the shore alone at halos 8 and 16, every tile of a partition and a longer halo equal; these run on `lake_bowl`, the bowl of version 3 with its 64-step flood, which the writer no longer calls (`lake_bowl_beds` replaces it): it stays as the test oracle of the pockets and the shore until those tests are ported
- tier A (`lake_holes`): the census on grids of `B + L`: a bay, a pocket, a corner join, another lake's mask, two lakes, the guards (the sea, the spill H1 cell), the sea-step, lake-step and region-edge counters
- tier A (`lake_rims`): a dry cell in another lake's bowl is no rim of the lake beside it, a dry cell in its own bowl or in none is judged
- tier B in a tier-A file (`lake_holes_baked`): the fixture on a 512-cell face baked with and without the rim floors, in one tile and in four (the hole at the edge between two), and the writer's refusal; the H1 cell the zone surrounds is bowl in both
- bench after B (GEN-214, rivers off, seed 14): holes 0 in every region (before B, with the same census: alpine 949 and coast 11,604 cells beyond the reach, hills and piedmont 0); pockets closed in by one lake's bowl 0; open pockets alpine 1,691, hills 26, piedmont 46, coast 2,173; wet cells beside the sea at another level 0; dry cells in another lake's bowl beside a lake's water (`other_bowl_cells`, one count per lake and cell: the dam cells the rim census skips) coast 837, of them more than 0.25 m under that lake's level (`other_bowl_under`) 7, none elsewhere; wet cells beside another lake's water at a level more than 0.25 m apart coast 1,324, none elsewhere (a record: GEN-214's lowest-id rule); wet cells next to a cell of no baked tile alpine 98, hills 617, piedmont 87, coast 21

#### Scenario: The bench (a recorded read, not a test: it needs the baked bench under `SeriousPlanetData`)
- **WHEN** the bench is re-baked with GEN-214 and read with `lake_rims`
- **THEN** the census reads 0 hole cells and 0 closed-in pockets in every region; the sea-step line reads 0; the open pockets, the lake-step cells and the region-edge cells are reported

### Requirement: TEST-170 A coarse node draws the lake it covers
Tier-A tests of the water plan's lake masks SHALL cover a lake narrower than a coarse node's sample spacing (the samples whose footprints, widened by the dilation of REND-072, hold it are wet, none farther than half a spacing plus the dilation is), a node whose samples are one cell apart (each read at its nearest cell and the 2 cells round it), the face's outer edge, another lake's body and a dry node.

Verify: A
Status: active
Source: lead 2026-11-29 (S-Erosion-1 side track), REND-065, REND-069; owner 2026-12-06 (S-Erosion-8 E4, option B), REND-072

#### Scenario: The narrow lake
- **WHEN** a 10-column lake lies between the samples of a 32-cells-apart node
- **THEN** the coarse node's mask is wet at the two samples whose footprints hold it, where the nearest-cell read made it dry
