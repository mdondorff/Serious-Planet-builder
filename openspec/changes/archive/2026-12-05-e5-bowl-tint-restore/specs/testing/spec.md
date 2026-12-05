## ADDED Requirements

### Requirement: TEST-194 The bowl and the tint leave no straight cut at a mask or a record
Tier-A tests SHALL cover the bowl served whole by `LiveLakes` and the node mask over it, and the terrain shader's sea-level tint (REND-065, REND-070); a tier-C test SHALL show that the water pass's mask leaves no cut in the tint.

Verify: A, C
Status: active
Source: Lead 2026-12-05 (the regression of #1818; the owner's frames 55698, 7317, 19035, 27391, 11912), REND-065, REND-070, GEN-204, CON-28
Detail:
- tier A (`lake_flood`): `LiveLakes::bowl_at` answers the water and the flood first and the commit's bowl whole otherwise, none past its rim or on another face; `lake_at` stays the water
- tier A (`water_lake`): a node over the bowl carries the lake and every sample over the bowl is in its mask, up to the rim and not beyond it
- tier A (`terrain`): the lit fragments tint by `in.height - g.extra.x` and the terrain shader reads no water record
- tier C (`gpu_water`): with the mask wet on stripes over ground under the level, no pixel the water pass draws no water on differs from the frame without the water plan
- replays: `capture-stills` over the S6 bench (`items_from` is not read by builds before #1818, so the reference ignores the edits) shows 55698, 7317, 19035, 27391 and 11912 as the build before #1818 (3c70983f1) draws them, plus the water over the dug ground

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each clause of REND-065's bowl and REND-070 has an assertion that cites TEST-194

## MODIFIED Requirements

### Requirement: TEST-187 A dug bay floods from the lake through the editor's edit path and the tint follows the water
Tier-A tests SHALL cover the live flood (GEN-204) on synthetic lakes and the terrain shader's one tint rule (REND-070); a world test (`tests/lake_flood_edit.rs`) SHALL take an edit through `WorldTerrain::set_definition`, `refresh_flood`, the water plan's `forget` and the next plan over the world's field; a tier-C test (`gpu_water`) SHALL render a bay and an island through the flood and the tint against the water pass.

Verify: A, C
Status: active
Source: Lead 2026-12-03 (E5 follow-up; the owner's frames 4604, 11912, 19035), REND-065, REND-070, GEN-204, TEST-185
Detail:
- tier A, the flood: a bay dug into the bank floods from the lake's edge through the edited cells and an unedited notch beside it stays dry; a pit the lake does not reach stays dry, and so does ground the edit left above the level; the flood is the same for the discs in any order and covers a face dug everywhere; a flood stops at its caps and says so; a bay dug across the edge of a face floods on the neighbouring face; a lower lake does not keep a higher one from flooding a channel above its own level; `LiveLakes` serves the baked water, the flood and the bowl whole, counts the changes of the flood, and drops it with the edit
- tier A, the plan (`water_lake`): a lake node over the source is planned where no sample is baked wet and its mask is the source's cells; an edit makes the plan forget the named tiles only; the liquid of the source is the sea's
- tier A, the shader and the poses file: both lit fragments tint by the height above the sea's level and the terrain shader reads no water record or lake mask (REND-070); the water module declares the records once; `[place] items_from` is parsed and refused naming the key when it is not a file name
- the world test: a world with a stub lake (a disc of baked water at a level over the ground): before an edit the bank, the bay's cells and the untouched ring are dry; after a dug hollow the bay is wet through the world's water field and the plan's masks gain wet samples, the untouched ring stays dry; a ridge raised across the bay's channel dries the bay and the plan's masks lose wet samples; taking the ridge back floods it again; an island raised in the water dries; taking the edits back dries the bay; a world that opens with the items in its definition gives the same lakes as an edited one; with no item the live and the baked surface agree and nothing floods
- tier C, the flood: the unedited scene's water, then a bay of 1.5 km radius and 1,500 m depth whose disc reaches the shore: without the edit in the flood list the water is unchanged, with it the water grows by at least 40 px and keeps every pixel it had; a bay 9 km away is not reached; an island of 900 m radius raised 4,000 m removes at least 40 px and adds none
- tier C, the tint: with the lake's mask wet on stripes, every pixel the water pass draws no water on is the pixel of the frame without the water plan (no cut along the stripes)
- the lake tests of `gpu_water` read the class view with `class_map_of_water`: a pixel that differs from the frame without a water plan and is no palette colour is ground (a lake node tints only the ground its water covers, so the terrain differs outside the water), not an error; the other tests keep the strict `class_map`
- replays (the owner's look rule, 2026-12-03: "Replay is enough"): `capture-stills` with `[place] items_from = "<F9 bundle>"` over the bench shows frames 4604 and 11912 flooded with the tint and the water agreeing, and 19035 as it was

#### Scenario: A dug bay and a raised island
- **WHEN** a bay is dug into the bank next to a lake and an island is raised in the water
- **THEN** the bay floods from the lake, ground the lake does not reach stays dry, the island dries, and the tint agrees with the water drawn
