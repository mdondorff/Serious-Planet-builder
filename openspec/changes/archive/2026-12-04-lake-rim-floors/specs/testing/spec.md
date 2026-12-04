## ADDED Requirements

### Requirement: TEST-190 Lake rims are sound on the bench and no floored cell is below its floor
On the four-region bench baked rivers off, TEST-183's read SHALL report no rim cell under its level (spill cells excepted), every cell K7 floored (GEN-206) SHALL stand at least 0.25 m above its lake's level, and the 10 km relief SHALL stay within 5 % of main's.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E4: no sub-level rim notch; no bar on the flat-dry count, 08:26), GEN-206, TEST-183
Detail:
- the bench is the S-Erosion-6 one (`regions.toml`, `cargo xtask bake-region --seed 14 --regions FILE --rivers off`); main is its bake before GEN-206 (`lake_rims` and `relief_read` read both)
- the 10 km relief is the p50 of the height range of the 98 x 98 cell blocks of the region's box whose cells are all land (`relief_read`; 805, 890, 935 and 181 blocks): main alpine 941.0 m, hills 108.1, piedmont 543.4, coast 48.9; with GEN-206 941.0, 106.4, 543.4, 49.0 (hills -1.6 %)
- the floored cells (a diagnostic read, not a test: the cells in no lake's zone beside a zone cell, the spill cell excepted): alpine 1,488, hills 66,290, piedmont 11,350, coast 11,423; the lowest stands 0.252 m above its level, none under level + 0.25 m. The levee read (cells lifted by more than 0.25 m above K7's start surface `B` + regional change): alpine 94 cells (6.3 %), median lift 3.49 m, max 14.96 m (40 cells over 5 m); hills 0; piedmont 11 (0.1 %), median 3.01 m, max 4.44 m; coast 287 (2.5 %), median 0.99 m, max 3.49 m; none over 20 m. A lifted cell is a levee only where the ground beside it is lower: the owner's flight judges it
- the flat-dry cells are reported, not barred (`flat_rim_cells`: a judged rim cell within the epsilon of its lake's level; `flat_bowl_cells`: a cell of the bowl mask that is not wet, within the epsilon of its bowl's lake level): main rim / bowl alpine 176 / 224, hills 1,331 / 1,538, piedmont 262 / 274, coast 2,928 / 3,571; with GEN-206 170 / 205, 1,387 / 1,400, 286 / 293, 2,853 / 3,383. All the flat rim cells lie in a lake's zone, 0.000 to 0.250 m above the level: the shore of gentle ground, which the longer wet shore (the bowl cells under the level are water) lengthens
- tier A: `tests/bake_k7.rs` (floors through every stage, none is K7's bits, two tilings), `tests/bake_water_mask.rs` (the wet rule of the cell alone, any partition), `tests/lake_rims.rs` (the fixture baked with floors: no rim under the level, the tightest rim 0.25 m or more above it; baked without, the lake is reported) and `tests/l_writer.rs` (the floor of `rim_floor`: the margin, a zone cell, the spill cell, the greater of two lakes; a floors-off bake is under other keys)

#### Scenario: The bench (a recorded read, not a test: it needs the baked bench under `SeriousPlanetData`)
- **WHEN** the bench is re-baked with GEN-206 and read with `lake_rims` and `relief_read`
- **THEN** the rim cells under the level are 0 in every region, every floored cell is at least 0.25 m above its level and the 10 km relief p50 is within 5 % of main's

## MODIFIED Requirements

### Requirement: TEST-183 The lake rim read finds a lake whose rim lies under its level
`planet_cache::lake_rims` SHALL read, over a grid of `B + L` and a lake label per cell, the rim of each lake (the dry cells with a wet cell of the lake among their 8 neighbours) and report each lake whose lowest rim cell is more than `RIM_EPSILON_M` under its `level_m`, with the lake id, the cell and the depth below the level. The rim cells in the H1 cell of `spill_id` of a lake that overflows are excepted. `commit_rims` reads a commit's box. The report counts apart the cells under the level that lie on a K7 channel; the bar stays on all cells.

Verify: A
Status: active
Source: Lead 2026-12-01 (S-Erosion-5 E2: lake rims against their levels; K5 and K7 see one surface) and 2026-12-02 (the river-mouth split), REND-069, GEN-167, REND-059
Detail:
- the epsilon is 0.25 m, one step of the stored L's grid; the mask is decided on the stored surface and the read sees it rounded to that grid
- the rim is the neighbourhood of the water mask's ring (8 neighbours); a cell between two lakes is a rim cell of both and is judged against each level; a cell outside the grid is not read; a height that is not finite is counted, not judged
- a label the lake table does not list fails the read, naming the lake; the spill cell is read from the global cell id of a region commit's plane grid (row in the high half, column in the low half)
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

### Requirement: TEST-185 The bowl is stored with the lake mask and the CPU field answers it under the live surface
Tier-A tests SHALL cover the bowl from the bake to the commit's reader (GEN-163, GEN-167, STRM-081): the producer's list, the tile's footprint, the section's round trip and refusals, and the reader's `bowl_at`. The water pass no longer reads the bowl (REND-065, TEST-187); the bowl stays in the codec-4 store.

Verify: A
Status: active
Source: Lead 2026-12-02 (S-Erosion-6 E5), lead 2026-12-03 (E5 follow-up: the render reads the live flood, TEST-187), GEN-163, GEN-167, STRM-081, TEST-183
Detail:
- tier A: the CPU water field answers a source's cells under the live surface: a dug bay is wet, a raised island dry, ground under the level outside the source is not the lake's, and with no surface the baked water; the bowl of a tile is the footprint of the lake's water, ring and basin H1 cells, the tiles of a partition agree, the wet cells lie in it; the section with a bowl round-trips and is refused when a wet cell is outside it or it is not canonical; the producer lists the basin cells that are not water with the lake's index; a commit answers `bowl_at` with the water and the dry basin cells and `lake_at` as before, and a commit without a bowl answers the water for the bowl
- the shore margin (owner, 2026-12-02): the bowl reaches 8 cells (one H1 cell) past the label over dry cells at or above the level; a rim notch under the level beyond the label stays out of the bowl and dry; the margin is the same in every tile of a partition
- rivers off only (the raster burn is deprecated, owner 2026-12-02): the bench and the tests bake and read without rivers; the existing rivers-on tests stay green, none is added
- the L codec is 4 and the reader also reads codec 3 (a commit baked before the bowl opens and reads its bowl as its water); the lakes' version stays 1; `PINNED_VERSIONS` of the region-bake fixture and its two hashes were measured again with the codec
- the rim read (TEST-183) reads the wet mask and the basin tables only: on the 4-region bench baked rivers off its numbers equalled the baseline before GEN-206 (alpine 3 of 4 lakes, 117 cells, 14.54 m; hills 1 of 1, 168, 46.74 m; piedmont 2 of 2, 90, 18.93 m; coast 25 of 28, 602, 3.53 m) and are 0 cells under the level with it (TEST-190)

#### Scenario: The bowl bake
- **WHEN** a region is baked with the bowl
- **THEN** every wet cell lies in its lake's bowl with its label, `lake_at` answers what it answered before, and `bowl_at` answers the lake over the dry cells of its basin
