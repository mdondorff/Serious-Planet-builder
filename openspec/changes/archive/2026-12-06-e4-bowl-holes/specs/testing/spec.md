## ADDED Requirements

### Requirement: TEST-199 No hole under a lake's level joins its water outside its bowl
Tier-A tests SHALL cover GEN-209: the bake's flood into the bowl and a census of holes that floods on its own; on the bench baked rivers off the census SHALL read 0 holes within the fill's reach and 0 pockets closed in by one lake's bowl in every region.

Verify: A
Status: active
Source: Lead 2026-12-05 (S-Erosion-8 E4: bowls without holes; the owner's frames 23074 and 34611) and 2026-12-06 (the gate is not true by construction), GEN-209, GEN-167, TEST-183
Detail:
- the census (`lake_holes`, `commit_holes`) is a flood of its own, from the wet cells of each lake over cells under the lake's level that no other lake's mask holds (8 neighbours, to any distance in the box); a hole is a reached cell in no bowl; heights are f64
- the census counts the cells joined through corners only apart, and the holes farther than the fill's reach apart
- a pocket is a cell under the level of a lake whose bowl is within 16 cells, in no mask and joined by no path: inside when a ring of one lake's bowl closes round its piece of unmasked ground and the piece is at most 55 cells across, outside otherwise
- the `lake_rims` example prints `lake holes: N cells in K lakes (W within the fill's reach, B beyond it; D joined through corners only); pockets under a level: I closed in by one lake's bowl, O in open ground` and fails on any hole within the reach or any pocket inside
- tier A (`bake_lake_bowl`): the corridor, the corner chain, the reach of 64 steps, the pockets (24, 48 and 56 cells across, across tile edges, one closed by one lake and one between two lakes), another lake's mask stopping a flood, the lower id, a halo under 64 refused, the shore alone at halos 8 and 16, every tile of a partition and a longer halo equal
- tier A (`lake_holes`): the census on grids of `B + L`: a bay, the reach and the cells beyond it, a pocket, a corner join, another lake's mask, two lakes
- tier B in a tier-A file (`lake_holes_baked`): the fixture on a 512-cell face baked with and without the rim floors, in one tile and in four (the hole at the edge between two), and the writer's refusal; the H1 cell the zone surrounds is bowl in both, its inside a pocket the bowl closes round with the floors
- bench before the fix (the S-Erosion-7 bench baked rivers off, seed 14, cells under the level in no bowl with the lake's bowl on all four sides within 16 cells, the first census): alpine 378 cells in 4 lakes, hills 21 in 1, piedmont 243 in 2, coast 1,671 in 27
- bench after the fix (GEN-209, rivers off, seed 14): holes within the reach 0 in every region; beyond the reach coast 4,284 cells in 5 lakes (3,756 joined through corners only), none elsewhere; pockets closed in by one lake's bowl 0; pockets in open ground alpine 1,726, piedmont 669, coast 5,210 (dry by the connected rule)

#### Scenario: The bench (a recorded read, not a test: it needs the baked bench under `SeriousPlanetData`)
- **WHEN** the bench is re-baked with GEN-209 and read with `lake_rims`
- **THEN** the census reads 0 hole cells within the fill's reach and 0 closed-in pockets in every region; the cells beyond the reach, the corner joins and the open pockets are reported

### Requirement: TEST-200 The sea floor leaves no dry inland cell under the sea
Tier-A and tier-B tests SHALL cover GEN-210: K7's floor on land outside every zone, and a baked commit whose land K7 leaves under the sea; on the bench baked rivers off the dry inland cells with `B` above the sea level at or under it are read and recorded (their number is a record, not a gate).

Verify: A
Status: active
Source: Lead 2026-12-05 (S-Erosion-8 E4: the sea floor), GEN-210, GEN-206, TEST-190
Detail:
- tier A (`bake_k7`): no sea floor is `k7_tile`'s bits; a land cell under the floor is its floor, a cell of `B` at or under the sea and a cell above the floor are K7's bits; the greater of a rim floor and the sea floor binds; a channel cell keeps its cut; a second tiling reads the same rule
- tier B (`sea_floor`): a plain of land sunk under the sea is above it by more than 0.25 m outside the lake's zone and, baked without the floors, under it; the zone keeps K7's surface; the floor's height and its absence in a zone
- bench (rivers off, seed 14, `frame_map` windows of 3,072 cells): dry inland cells of `z` at or under 0 with `B` above 0: alpine 56,154 to 0, coast 333,680 to 0, hills 3,254 to 0, piedmont 1,455 to 0 (the cells with `B` at or under 0 remain: alpine 7,677, coast 78,038: the base under the sea behind a sill); alpine raised 87,392 cells (p50 0.5 m, p99 27.5 m, max 80.5 m); family 3 (raised cells with `B` above 100 m): 17,542 cells in 365 pits whose rims stand at 0.3 m, hollows at most 4.0 m deep

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-210 that fixes a result has an assertion that cites GEN-210 and TEST-200

## MODIFIED Requirements

### Requirement: TEST-185 The bowl is stored with the lake mask and the CPU field answers it under the live surface
Tier-A tests SHALL cover the bowl from the bake to the commit's reader (GEN-163, GEN-167, STRM-081): the producer's list, the tile's footprint, the section's round trip and refusals, and the reader's `bowl_at`. The viewer's `LiveLakes` serves the bowl whole to the water pass (REND-065, TEST-194); the bowl lives in the codec-4 store.

Verify: A
Status: active
Source: Lead 2026-12-02 (S-Erosion-6 E5), lead 2026-12-03 (E5 follow-up: the render reads the live flood, TEST-187), lead 2026-12-05 (the regression of #1818: the bowl is served again, TEST-194), GEN-163, GEN-167, STRM-081, TEST-183
Detail:
- tier A: the CPU water field answers a source's cells under the live surface: a dug bay is wet, a raised island dry, ground under the level outside the source is not the lake's, and with no surface the baked water; the bowl of a tile is the footprint of the lake's water, ring and basin H1 cells, the tiles of a partition agree, the wet cells lie in it; the section with a bowl round-trips and is refused when a wet cell is outside it or it is not canonical; the producer lists the basin cells that are not water with the lake's index; a commit answers `bowl_at` with the water and the dry basin cells and `lake_at` as before, and a commit without a bowl answers the water for the bowl
- the shore margin (owner, 2026-12-02; its rim-notch clause superseded by the lead, 2026-12-05 and 2026-12-06, owner's frames 23074 and 34611, GEN-209): the bowl reaches 8 cells (one H1 cell) past the label over dry cells at or above the level; a rim notch under the level beyond the label stays out of the bowl and dry unless it joins the water or the lake's bowl closes round it; the margin is the same in every tile of a partition
- rivers off only (the raster burn is deprecated, owner 2026-12-02): the bench and the tests bake and read without rivers; the existing rivers-on tests stay green, none is added
- the L codec is 4 and the reader also reads codec 3 (a commit baked before the bowl opens and reads its bowl as its water); the lakes' version stays 1; `PINNED_VERSIONS` of the region-bake fixture and its two hashes were measured again with the codec
- the rim read (TEST-183) reads the wet mask and the basin tables only: on the 4-region bench baked rivers off its numbers equalled the baseline before GEN-206 (alpine 3 of 4 lakes, 117 cells, 14.54 m; hills 1 of 1, 168, 46.74 m; piedmont 2 of 2, 90, 18.93 m; coast 25 of 28, 602, 3.53 m) and are 0 cells under the level with it (TEST-190)

#### Scenario: The bowl bake
- **WHEN** a region is baked with the bowl
- **THEN** every wet cell lies in its lake's bowl with its label, `lake_at` answers what it answered before, and `bowl_at` answers the lake over the dry cells of its basin

### Requirement: TEST-190 Lake rims are sound on the bench and no floored cell is below its floor
On the four-region bench baked rivers off, TEST-183's read SHALL report no rim cell under its level (spill cells excepted), every cell K7 floored (GEN-206) SHALL stand at least 0.25 m above its lake's level, and the 10 km relief SHALL stay within 5 % of main's.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E4: no sub-level rim notch; no bar on the flat-dry count, 08:26), GEN-206, TEST-183; lead 2026-12-04 22:55 (the lift of the floor is read: the owner's frame-1675)
Detail:
- the bench is the S-Erosion-6 one (`regions.toml`, `cargo xtask bake-region --seed 14 --regions FILE --rivers off`); main is its bake before GEN-206 (`lake_rims` and `relief_read` read both)
- the 10 km relief is the p50 of the height range of the 98 x 98 cell blocks of the region's box whose cells are all land (`relief_read`; 805, 890, 935 and 181 blocks): main alpine 941.0 m, hills 108.1, piedmont 543.4, coast 48.9; with GEN-206 (floors that bind, version 2) 941.0, 108.1, 543.4, 48.9 (equal to main's)
- with GEN-209 and GEN-210 (version 3) the 10 km relief p50 is 931.0 m over 918 alpine land blocks, 108.1 over 890, 543.4 over 935, 27.2 over 512 coast blocks: alpine and coast gain land blocks (the sea floor lifts blocks that held cells under the sea) and over the blocks that are land in both bakes the p50 equals main's (941.0 and 48.9 m); the rim counts below are unchanged
- the rim read with GEN-206 (`lake_rims`): rim cells alpine 1,975, hills 78,154, piedmont 15,687, coast 16,532, none under its level, the tightest rim +0.00 m (the spill cells excepted, alpine 20 and coast 95). The lift of the floor (a diagnostic read of the frame-1675 window of the alpine bench, against the same bake with the floors off, which is the pre-GEN-206 bench bit for bit in L): 59 of the window's 2.36 M cells change by more than 0.25 m, all upward, median lift 3.25 m, max 15.00 m (6 cells over 5 m, each of them under its level before: the largest stood at -9.53 m under a level of 5.00 m); version 1 of the rules changed 2,463 cells (1,997 up, 466 down), median 1.50 m, max 53.0 m. A lifted cell is the depth of K7's result under its floor and no more; version 1 of the rules froze floored cells at their start surface and lifted cells by up to 53 m where the floor did not bind (the owner's flight, frame-1675)
- the flat-dry cells are reported, not barred (`flat_rim_cells`: a judged rim cell within the epsilon of its lake's level; `flat_bowl_cells`: a cell of the bowl mask that is not wet, within the epsilon of its bowl's lake level): main rim / bowl alpine 176 / 224, hills 1,331 / 1,538, piedmont 262 / 274, coast 2,928 / 3,571; with GEN-206 178 / 221, 1,407 / 1,422, 261 / 269, 2,828 / 3,422; with GEN-209 and GEN-210 178 / 298, 1,407 / 1,427, 261 / 271, 2,828 / 4,462 (the bowl cells GEN-209 adds are dry under the level: the flat bowl count rises). All the flat rim cells lie in a lake's zone, 0.000 to 0.250 m above the level: the shore of gentle ground, which the longer wet shore (the bowl cells under the level are water) lengthens
- tier A: `tests/bake_k7.rs` (a floor binds only where K7's result is under it: no floor, and a floor under K7's result, are K7's bits; a bound cell is its floor; a river through the floor keeps its cut; two tilings), `tests/bake_water_mask.rs` (the wet rule of the cell alone, any partition), `tests/lake_rims.rs` (the fixture baked with floors: no rim under the level, the tightest rim 0.25 m or more above it; baked without, the lake is reported) and `tests/l_writer.rs` (the floor of `rim_floor`: the margin, a zone cell, the spill cell, the greater of two lakes; a floors-off bake is under other keys)

#### Scenario: The bench (a recorded read, not a test: it needs the baked bench under `SeriousPlanetData`)
- **WHEN** the bench is re-baked with GEN-206 and read with `lake_rims` and `relief_read`
- **THEN** the rim cells under the level are 0 in every region, every floored cell is at least 0.25 m above its level and the 10 km relief p50 is within 5 % of main's
