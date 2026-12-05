## ADDED Requirements

### Requirement: TEST-194 The bowl and the tint leave no straight cut at a mask or a record
Tier-A tests SHALL cover the bowl served whole by `LiveLakes` and the node mask over it, and the terrain shader's sea-level tint (REND-065, REND-070); a tier-C test SHALL show that the water pass's mask leaves no cut in the tint.

Verify: A, C
Status: active
Source: Lead 2026-12-05 (the regression of #1818; the owner's frames 55698, 7317, 19035, 27391, 11912), REND-065, REND-070, GEN-204, CON-28
Detail:
- tier A (`lake_flood`): `LiveLakes::bowl_at` answers the water and the flood first and the commit's bowl whole otherwise, none past its rim or on another face; `lake_at` stays the water
- tier A (`water_lake`): a node over the bowl carries the lake and every sample over the bowl is in its mask, up to the rim and not beyond it
- tier A (`lake_water`): the lake producer over `LiveLakes` with the live surface answers wet in a bowl cell the bake left dry where the surface is under the level, dry where it is above and past the rim (CON-28)
- tier A (`terrain`): the lit fragments tint by `in.height - g.extra.x` and the terrain shader reads no water record
- tier C (`gpu_water`): with the mask wet on stripes over ground under the level, no pixel the water pass draws no water on differs from the frame without the water plan
- replays: `capture-stills` over the S6 bench (`items_from` is not read by builds before #1818, so the reference ignores the edits) shows 55698, 7317, 19035, 27391 and 11912 as the build before #1818 (3c70983f1) draws them, plus the water over the dug ground

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each clause of REND-065's bowl and REND-070 has an assertion that cites TEST-194

## MODIFIED Requirements

### Requirement: TEST-185 The bowl is stored with the lake mask and the CPU field answers it under the live surface
Tier-A tests SHALL cover the bowl from the bake to the commit's reader (GEN-163, GEN-167, STRM-081): the producer's list, the tile's footprint, the section's round trip and refusals, and the reader's `bowl_at`. The viewer's `LiveLakes` serves the bowl whole to the water pass (REND-065, TEST-194); the bowl lives in the codec-4 store.

Verify: A
Status: active
Source: Lead 2026-12-02 (S-Erosion-6 E5), lead 2026-12-03 (E5 follow-up: the render reads the live flood, TEST-187), lead 2026-12-05 (the regression of #1818: the bowl is served again, TEST-194), GEN-163, GEN-167, STRM-081, TEST-183
Detail:
- tier A: the CPU water field answers a source's cells under the live surface: a dug bay is wet, a raised island dry, ground under the level outside the source is not the lake's, and with no surface the baked water; the bowl of a tile is the footprint of the lake's water, ring and basin H1 cells, the tiles of a partition agree, the wet cells lie in it; the section with a bowl round-trips and is refused when a wet cell is outside it or it is not canonical; the producer lists the basin cells that are not water with the lake's index; a commit answers `bowl_at` with the water and the dry basin cells and `lake_at` as before, and a commit without a bowl answers the water for the bowl
- the shore margin (owner, 2026-12-02): the bowl reaches 8 cells (one H1 cell) past the label over dry cells at or above the level; a rim notch under the level beyond the label stays out of the bowl and dry; the margin is the same in every tile of a partition
- rivers off only (the raster burn is deprecated, owner 2026-12-02): the bench and the tests bake and read without rivers; the existing rivers-on tests stay green, none is added
- the L codec is 4 and the reader also reads codec 3 (a commit baked before the bowl opens and reads its bowl as its water); the lakes' version stays 1; `PINNED_VERSIONS` of the region-bake fixture and its two hashes were measured again with the codec
- the rim read (TEST-183) reads the wet mask and the basin tables only: on the 4-region bench baked rivers off its numbers equalled the baseline before GEN-206 (alpine 3 of 4 lakes, 117 cells, 14.54 m; hills 1 of 1, 168, 46.74 m; piedmont 2 of 2, 90, 18.93 m; coast 25 of 28, 602, 3.53 m) and are 0 cells under the level with it (TEST-190)

#### Scenario: The bowl bake
- **WHEN** a region is baked with the bowl
- **THEN** every wet cell lies in its lake's bowl with its label, `lake_at` answers what it answered before, and `bowl_at` answers the lake over the dry cells of its basin

### Requirement: TEST-187 A dug bay floods from the lake through the editor's edit path and the tint is the sea's level
Tier-A tests SHALL cover the live flood (GEN-204) on synthetic lakes and the terrain shader's one tint rule (REND-070); a world test (`tests/lake_flood_edit.rs`) SHALL take an edit through `WorldTerrain::set_definition`, `refresh_flood`, the water plan's `forget` and the next plan over the world's field; a tier-C test (`gpu_water`) SHALL render a bay and an island through the flood and the tint against the water pass.

Verify: A, C
Status: active
Source: Lead 2026-12-03 (E5 follow-up; the owner's frames 4604, 11912, 19035), lead 2026-12-05 (the regression of #1818), REND-065, REND-070, GEN-204, TEST-185
Detail:
- tier A, the flood: a bay dug into the bank floods from the lake's edge through the edited cells and an unedited notch beside it stays dry; a pit the lake does not reach stays dry, and so does ground the edit left above the level; the flood is the same for the discs in any order and covers a face dug everywhere; a flood stops at its caps and says so; a bay dug across the edge of a face floods on the neighbouring face; a lower lake does not keep a higher one from flooding a channel above its own level; `LiveLakes` serves the baked water, the flood and the bowl whole, counts the changes of the flood, and drops it with the edit
- tier A, the plan (`water_lake`): a lake node over the source is planned where no sample is baked wet and its mask is the source's cells; an edit makes the plan forget the named tiles only; the liquid of the source is the sea's
- tier A, the shader and the poses file: both lit fragments tint by the height above the sea's level and the terrain shader reads no water record or lake mask (REND-070); the water module declares the records once; `[place] items_from` is parsed and refused naming the key when it is not a file name
- the world test: a world with a stub lake (a disc of baked water at a level over the ground): before an edit the bank, the bay's cells and the untouched ring are dry; after a dug hollow the bay is wet through the world's water field and the plan's masks gain wet samples, the untouched ring stays dry; a ridge raised across the bay's channel dries the bay and the plan's masks lose wet samples; taking the ridge back floods it again; an island raised in the water dries; taking the edits back dries the bay; a world that opens with the items in its definition gives the same lakes as an edited one; with no item the live and the baked surface agree and nothing floods
- tier C, the flood: the unedited scene's water, then a bay of 1.5 km radius and 1,500 m depth whose disc reaches the shore: without the edit in the flood list the water is unchanged, with it the water grows by at least 40 px and keeps every pixel it had; a bay 9 km away is not reached; an island of 900 m radius raised 4,000 m removes at least 40 px and adds none
- tier C, the tint: see TEST-194 (every pixel the water pass draws no water on is the pixel of the frame without the water plan)
- replays (the owner's look rule, 2026-12-03: "Replay is enough"): `capture-stills` with `[place] items_from = "<F9 bundle>"` over the bench shows frames 4604 and 11912 flooded with the sea-level tint (REND-070), and 19035 as it was

#### Scenario: A dug bay and a raised island
- **WHEN** a bay is dug into the bank next to a lake and an island is raised in the water
- **THEN** the bay floods from the lake, ground the lake does not reach stays dry, the island dries, and the ground tint is the sea level's everywhere
