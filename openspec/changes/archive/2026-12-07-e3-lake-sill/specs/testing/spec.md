## ADDED Requirements

### Requirement: TEST-209 The effective level of a lake follows the fine sill
The effective level (GEN-219) SHALL be tested on grids of local cells.

Verify: A
Status: active
Source: Lead 2026-12-07 (S-Erosion-9 E3), GEN-219
Detail:
- tier A (`bake_lake_level`): a closed basin keeps its H1 level; a lake on a plain that slopes to the sea is dropped; a pit whose sill to the sea is under its level is lowered to the sill; two lakes joined under both levels stand at the lower level; a lake above a sill over the lower lake is capped at the sill; a sill above both levels changes nothing; an inland depression under the sea level is a wall and not the sea
- the levels do not depend on the order of the seeds or of the lake list (CON-14)
- the ground of the lower lake's zone above its level is a sill the upper lake cannot pass (the drain counts at its own surface); a lake with a closed part and a draining part keeps its level and the draining seeds are not water (`Levels::excluded`)
- tier A (`bake_lake_bed`): a zone cell the level stage left dry is not wet by the zone rule (`lake_mask_beds`'s `dry`)

#### Scenario: The grids
- **WHEN** the lake-level function runs on each scene
- **THEN** the levels, the dropped lakes and the count of lowered lakes are the stated ones

### Requirement: TEST-210 A baked lake on a plain open to the sea is dropped and a closed lake keeps its water
The writer SHALL apply the effective level (GEN-219) to a baked commit.

Verify: A
Status: active
Source: Lead 2026-12-07 (S-Erosion-9 E3), GEN-219
Detail:
- tier A (`lake_bed_baked`, a fixture face baked in four tiles): a plain that runs down to the sea under the fixture lake's H1 level of 450 m: no cell is water, the stored lake is dry, and no land cell of the plain stands at or under the sea (the sea floor); the test fails with the level stage off
- the closed fixture (the ridge): the stored level is the H1 level, the lake is wet and the bed covers the plain
- a dropped lake that spills through an H1 cell beside its zone: that cell is ordinary ground, no land cell of it ends at or under the sea (the sea floor)
- the bench record: the coast at taper 40 (GEN-219's Detail); `lake_rims` prints the census

#### Scenario: A coastal plain
- **WHEN** the fixture face is baked over a plain that runs down to the sea
- **THEN** the lake is dropped and its plain is dry land

### Requirement: TEST-211 The spill cell of a lake is read the same from the plane and the compact grid
The H1 cell of a lake's spill SHALL be read from `spill_id` as the low half for the column and the high half modulo the H1 cells of a face for the row.

Verify: A
Status: active
Source: Numerics review 2026-12-06 (S-Erosion-8 E4 B: the compact cube grid files `face * n + row` in the high half), lead 2026-12-07 (S-Erosion-9 E3), GEN-206, GEN-210, GEN-214
Detail:
- tier A (`sea_floor`, `lake_rims`): `spill_cell` gives (3, 4) for the plane id and for the compact id of every face; the sea floor and the rim floor exempt the spill H1 cell of a compact id; the rim lakes of the census read it the same
- the decode is shared by the writer's floors and the censuses (`lake_rims`, `lake_holes`)

#### Scenario: A compact id
- **WHEN** a lake of face 5 has the spill id `(5 * n + 4) << 32 | 3`
- **THEN** its spill H1 cell is (3, 4) and both floors leave it alone

## MODIFIED Requirements

### Requirement: TEST-183 The lake rim read finds a lake whose rim lies under its level
`planet_cache::lake_rims` SHALL read, over a grid of `B + L` and a lake label per cell, the rim of each lake (the dry cells with a wet cell of the lake among their 8 neighbours) and report each lake whose lowest rim cell is more than `RIM_EPSILON_M` under its `level_m`, with the lake id, the cell and the depth below the level. The rim cells in the H1 cell of `spill_id` of a lake that overflows are excepted. `commit_rims` reads a commit's box. The report counts apart the cells under the level that lie on a K7 channel; the bar stays on all cells.

Verify: A
Status: active
Source: Lead 2026-12-01 (S-Erosion-5 E2: lake rims against their levels; K5 and K7 see one surface) and 2026-12-02 (the river-mouth split), REND-069, GEN-167, REND-059
Detail:
- the epsilon is 0.25 m, one step of the stored L's grid; the mask is decided on the stored surface and the read sees it rounded to that grid
- the rim is the neighbourhood of the water mask's ring (8 neighbours); a cell between two lakes is a rim cell of both and is judged against each level; a cell outside the grid is not read; a height that is not finite is counted, not judged
- a label the lake table does not list fails the read, naming the lake; the spill cell is read from `spill_id` as the column in the low half and the row in the high half modulo the H1 cells of a face (TEST-211): the plane grid of a region commit and the compact grid alike
- one report entry per lake (its lowest judged rim cell), in the order of the lake ids; the report also counts the judged rim cells under the level, the excepted cells and the tightest rim less its level
- `commit_rims(lakes, base, face, tiles, ratio)` builds the grid from the tiles' stored change plus `base` at the cell centre, the tiles' lake masks and the six basin tables; a tile the commit lacks reads as no height and no water
- a cell is on a K7 channel when it lies within one cell and half the trench's width of a segment of a channel of the commit's graph (`ChannelReach`; the trench width as the drawing takes it (REND-059): `trench_width_cells` at the larger discharge of the segment's ends, at least one cell); `lake_rims_with` takes the predicate and gives each violation `under_on_channel`; a commit with no graph (bake `--rivers off`, the default) has none and the count is 0; `lake_rims` is `lake_rims_with` without one
- after GEN-206 (S-Erosion-7 E4, 2026-12-04; the bench re-baked with it, rivers off, seed 14): rim cells under the level alpine 0, hills 0, piedmont 0, coast 0 (from 117, 168, 90, 602), the tightest rim +0.00 m; `lake_rims` also counts the flat-dry cells of TEST-190
- sanity read on the 4-region bench (`cargo xtask bake-region --seed 14 --regions FILE [--rivers on]`, then `cargo run --release -p planet-cache --example lake_rims -- --seed 14 --regions FILE [--rivers on]`; main 77231386a for rivers off, 91f2da558 for rivers on, baked 2026-12-02). Lakes under their level of lakes with a rim, rim cells under (of them on a K7 channel), worst depth. Rivers off: alpine 3 of 4, 117, 14.54 m; hills 1 of 1, 168, 46.74 m; piedmont 2 of 2, 90, 18.93 m; coast 25 of 28, 602, 3.53 m. Rivers on: alpine 3 of 4, 122 (34), 14.54 m; hills 1 of 1, 201 (66), 148.38 m; piedmont 2 of 2, 40 (17), 7.39 m; coast 25 of 28, 370 (135), 3.10 m. Main does not pass in either mode: its lakes are cut at a block edge (hills, rivers off: the water ends at a straight line with ground 105 to 150 m beyond a level of 150.77 m) or float above the sea; about a third of the cells under with rivers on lie on a channel. These numbers are the baseline a candidate is read against; they are a measurement, not a test.

#### Scenario: A lake whose rim stands at its level
- **WHEN** a lake of 10 x 10 cells lies in a plain at its level
- **THEN** its rim is the 44 cells round it and the read reports nothing

#### Scenario: A lowered rim
- **WHEN** one rim cell is lowered 3.5 m under the level, or several by different depths
- **THEN** the read reports the lake once, with its id, the lowest cell and the depth below the level; at 0.25 m under the level it passes and 0.0625 m more fails

#### Scenario: A spill cell
- **WHEN** the lowered rim cell lies in the H1 cell of the spill of a lake that overflows
- **THEN** it is excepted and counted; a lowered cell elsewhere, or in the spill cell of a lake that does not overflow, fails

#### Scenario: A baked commit
- **WHEN** the writer's fixture is baked without K7's rim floors, whose lake of 450 m lies over land of 300 m or less
- **THEN** `commit_rims` reports that lake by its id with a depth of 100 m or more, and every judged rim cell is under the level

#### Scenario: A baked commit with floors
- **WHEN** the same fixture is baked with the floors (GEN-206)
- **THEN** `commit_rims` reports no lake under its level and the tightest rim stands at least 0.25 m above it

### Requirement: TEST-199 No hole under a lake's level joins its water outside its bowl
Tier-A tests SHALL cover GEN-209 and GEN-214: the bake's bed and pockets and a census of holes that floods on its own; on the bench baked rivers off the census SHALL read 0 holes (within and beyond the fill's reach) and 0 pockets closed in by one lake's bowl in every region.

Verify: A
Status: active
Source: Lead 2026-12-05 (S-Erosion-8 E4: bowls without holes; the owner's frames 23074 and 34611) and 2026-12-06 (the gate is not true by construction), GEN-209, GEN-167, TEST-183; owner 2026-12-06 (option B), GEN-214
Detail:
- the census (`lake_holes`, `commit_holes`) is a flood of its own, from the wet cells of each lake over cells under the lake's level that no other lake's mask holds (8 neighbours, to any distance in the box), with GEN-214's sea guard on a cell no mask holds: it does not enter a cell whose `B` is at or under the sea level, and keeps its own guard on the H1 cell of the spill of the lake it walks for (GEN-214 no longer has one); a hole is a reached cell in no bowl; heights are f64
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

### Requirement: TEST-203 A lake's water covers its bed and no floor lifts it
Tier-A and tier-B tests SHALL cover GEN-214: the bed flood on grids, K7's pre-floor report, the writer on a fixture commit, and a census on the bench baked rivers off.

Verify: A
Status: active
Source: Owner 2026-12-06 (S-Erosion-8 E4, option B), GEN-214, GEN-206, GEN-209, GEN-210, TEST-199, TEST-200
Detail:
- tier A (`bake_lake_bed`, grids of `B + L`): a bed beyond the zone, a plain of 252 cells (the reach past 64 steps), a ridge across the plain, another lake's zone stopping it, the spill H1 cell of an overflowing lake (the function's optional guard, which the writer no longer passes: GEN-219 bounds the flood), a cell with `B` at the sea, a cell of no baked tile, the lowest id on two beds, corner joins (8 neighbours), and the mask and bowl of a window with a bed (a bed cell is wet and bowl with its lake's label)
- tier A (`bake_k7`): `K7Result::raised` holds the pre-floor change of every core cell a floor raised, by the sea floor and by a rim floor, and no other; with no floor it is empty; the unreported cells and the deposit are as without the report; `K7Result::channel` (GEN-219) is ascending, holds none of the raised cells and has the same count with and without the floors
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
