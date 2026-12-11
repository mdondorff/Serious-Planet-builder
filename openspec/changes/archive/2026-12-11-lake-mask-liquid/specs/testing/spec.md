## MODIFIED Requirements

### Requirement: TEST-233 The per-pixel liquid depth is tested at node edges, against the CPU and for its cost
REND-092 SHALL be tested: at tier A, `liquid_depth`, `lake_liquid` and the node word on the cases of the Detail, and fixtures of a lake edge and an ocean edge across two nodes with no step at the edge; at tier B, the shader's liquid read against `liquid_depth` and its lake term against `lake_liquid` bit-exact (TEST-226's node oracle); at tier C, the lake bed with the material on; at the F9 pose (frame 27989) sheets of main against the change; and the terrain pass's cost with the function on at most 0.05 ms above main's on the mean, on the RTX.

Verify: A, B, C, D
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 E2, order #242; S3), REND-092, TEST-226
Detail:
- tier A cases: the sea, a fill, both, a dry basin below the sea and the known limit; a marked lake node with its mask wet (the lake's depth over the ground) and dry (unchanged); the word's free bits 16 to 29; the tint paths naming no water record and the lake term gated by the water pass's predicate;
- tier B: TEST-226's node oracle with the fill depth, a lake level and a cover;
- the F9 sheets: every node whose word changes is a lake node;
- the cost: over the bench's poses (E2), at frame 65416's pose (S3);
- a step: the liquid depths of one ground point read through the two nodes of an edge differ by more than 1e-3 m;
- the known limit is counted and reported, not gated (ADR 0051 point 6);
- the lake term (S3): its arithmetic (`material_lake_depth`) at tier B bit-exact against `lake_liquid` (TEST-226's node oracle with a level and a cover about the threshold); its record and mask read, which the probe cannot bind, at tier C on 16-cell lake mask stripes with the material on (the bed under the drawn water the bed a sea at the lake's level draws; the pixels the water pass leaves dry unchanged but the rim: each changed one touches drawn water (8-neighbour), and each drawn-water pixel with another bed touches a pixel without water, each side at most 1 % of the drawn-water pixels, the counts reported; the sea term past the drawn water counted); the bound is the material-on case's only: TEST-194's material-off stripes stay exact; frame 65416's material view (WARP, before and after S3) for the owner's look;
- the F9 pose: the owner's frame bundle cannot rebuild the world, so the pose is crusader's `f9.toml` over `worlds/s9-bench-c1` (seed 14); the sheets (dominant material and lit, WARP, a diff panel; the lit view also moves with the exposure) go to the owner's next look, and the plan's nodes classify the change (lead, 2026-12-11);
- the cost: a perf window on Rasierklinge (the lead's), the bench's ground shading before and after.

#### Scenario: The fixtures
- **WHEN** the lake-edge and ocean-edge fixtures are read through both nodes of their edge
- **THEN** no point of the edge has a step

#### Scenario: The F9 pose
- **WHEN** the F9 pose is drawn by main and by the change with the function on, dominant material and lit
- **THEN** only lake nodes change their words, the dominant-material view's changed pixels are counted, and the sheet goes to the owner's look

### Requirement: TEST-187 A dug bay floods from the lake through the editor's edit path and the tint is the sea's level
Tier-A tests SHALL cover the live flood (GEN-204) on synthetic lakes and the terrain shader's one tint rule (REND-070); a world test (`tests/lake_flood_edit.rs`) SHALL take an edit through `WorldTerrain::set_definition`, `refresh_flood`, the water plan's `forget` and the next plan over the world's field; a tier-C test (`gpu_water`) SHALL render a bay and an island through the flood and the tint against the water pass.

Verify: A, C
Status: active
Source: Lead 2026-12-03 (E5 follow-up; the owner's frames 4604, 11912, 19035), lead 2026-12-05 (the regression of #1818), REND-065, REND-070, GEN-204, TEST-185
Detail:
- tier A, the flood: a bay dug into the bank floods from the lake's edge through the edited cells and an unedited notch beside it stays dry; a pit the lake does not reach stays dry, and so does ground the edit left above the level; the flood is the same for the discs in any order and covers a face dug everywhere; a flood stops at its caps and says so; a bay dug across the edge of a face floods on the neighbouring face; a lower lake does not keep a higher one from flooding a channel above its own level; `LiveLakes` serves the baked water, the flood and the bowl whole, counts the changes of the flood, and drops it with the edit
- tier A, the plan (`water_lake`): a lake node over the source is planned where no sample is baked wet and its mask is the source's cells; an edit makes the plan forget the named tiles only; the liquid of the source is the sea's
- tier A, the shader and the poses file: both lit fragments tint by the height above the sea's level and the tint paths read no water record or lake mask (REND-070; only REND-092's lake term reads them, under `water_wet`); the terrain shader's head declares the records once; `[place] items_from` is parsed and refused naming the key when it is not a file name
- the world test: a world with a stub lake (a disc of baked water at a level over the ground): before an edit the bank, the bay's cells and the untouched ring are dry; after a dug hollow the bay is wet through the world's water field and the plan's masks gain wet samples, the untouched ring stays dry; a ridge raised across the bay's channel dries the bay and the plan's masks lose wet samples; taking the ridge back floods it again; an island raised in the water dries; taking the edits back dries the bay; a world that opens with the items in its definition gives the same lakes as an edited one; with no item the live and the baked surface agree and nothing floods
- tier C, the flood: the unedited scene's water, then a bay of 1.5 km radius and 1,500 m depth whose disc reaches the shore: without the edit in the flood list the water is unchanged, with it the water grows by at least 40 px and keeps every pixel it had; a bay 9 km away is not reached; an island of 900 m radius raised 4,000 m removes at least 40 px and adds none
- tier C, the tint: see TEST-194 (every pixel the water pass draws no water on is the pixel of the frame without the water plan)
- replays (the owner's look rule, 2026-12-03: "Replay is enough"): `capture-stills` with `[place] items_from = "<F9 bundle>"` over the bench shows frames 4604 and 11912 flooded with the sea-level tint (REND-070), and 19035 as it was

#### Scenario: A dug bay and a raised island
- **WHEN** a bay is dug into the bank next to a lake and an island is raised in the water
- **THEN** the bay floods from the lake, ground the lake does not reach stays dry, the island dries, and the ground tint is the sea level's everywhere

### Requirement: TEST-194 The bowl and the tint leave no straight cut at a mask or a record
Tier-A tests SHALL cover the bowl served whole by `LiveLakes` and the node mask over it, and the terrain shader's sea-level tint (REND-065, REND-070); a tier-C test SHALL show that the water pass's mask leaves no cut in the tint.

Verify: A, C
Status: active
Source: Lead 2026-12-05 (the regression of #1818; the owner's frames 55698, 7317, 19035, 27391, 11912), REND-065, REND-070, GEN-204, CON-28
Detail:
- tier A (`lake_flood`): `LiveLakes::bowl_at` answers the water and the flood first and the commit's bowl whole otherwise, none past its rim or on another face; `lake_at` stays the water
- tier A (`water_lake`): a node over the bowl carries the lake and every sample over the bowl is in its mask, up to the rim and not beyond it
- tier A (`lake_water`): the lake producer over `LiveLakes` with the live surface answers wet in a bowl cell the bake left dry where the surface is under the level, dry where it is above and past the rim (CON-28)
- tier A (`terrain`): the lit fragments tint by `in.height - g.extra.x` and the tint paths (the lit tail, the atmosphere path) read no water record; only REND-092's lake term reads one
- tier C (`gpu_water`): with the mask wet on stripes over ground under the level, no pixel the water pass draws no water on differs from the frame without the water plan
- replays: `capture-stills` over the S6 bench (`items_from` is not read by builds before #1818, so the reference ignores the edits) shows 55698, 7317, 19035, 27391 and 11912 as the build before #1818 (3c70983f1) draws them, plus the water over the dug ground

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each clause of REND-065's bowl and REND-070 has an assertion that cites TEST-194
