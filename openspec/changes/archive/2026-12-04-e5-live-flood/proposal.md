## Why
The owner's early flight of 2026-12-03 (frames 27391, 4604, 11912, 19035, 25415) showed E5's bowl clipping live water at its H1 footprint, dug ground outside it tinted wet with no water, and the terrain tint and the water pass disagreeing. The attribution (crusader, `lanes/digest/look-S-Erosion-6-e5-shore/attribution.md`): water stood only inside the bowl's footprint (the H1 label cells plus 8 cells), so an edit outside it could not flood; the terrain shader tints ground against the sea's level alone, never against the lake the water pass draws (CON-07, CON-28). The lead picked option A2 + D (2026-12-03 23:15) and the owner's look rule is "replay is enough" (frames 4604 and 11912 flooded with the tint and the water agreeing, 19035 as it is).

## What Changes
- The live flood (GEN-204): `flood_edited` grows a lake from its baked wet cells over the live surface through the cells an edit touched that lie under the lake's level, 4-connected, at the mask's cell size; unedited ground under the level (the sub-level rim notches) is never flooded. `LiveLakes` is the lake source the viewer reads: the baked water and the flood, not the baked bowl (A2).
- `WorldTerrain::refresh_flood` runs after the definition changes and at the start of the viewer; `with_lake_masks` gives a world another lake source.
- REND-065: the plan and the water producer read `LiveLakes`; the bowl rows of codec 4 stay in the store and are no longer read by the water pass.
- REND-070 (D): the terrain pass reads the water pass's node record: ground of a lake node with a mask is tinted by the lake's level where the mask is wet, and ground of a dry mask is never given the seabed's colour; every other node keeps the sea's rule.
- Tests (TEST-187): tier A (the flood on synthetic lakes, the shader's single rule), tier B (a world with a stub lake through `set_definition`, `refresh_flood`, `forget` and the plan), tier C (`gpu_water`: bay and island through the flood; the tint against the water pass). `capture-stills` reads `[place] items_from = "<F9 bundle>"` so a replay shows the owner's edits.

## Impact
- Specs: REND-065 modified, REND-070 and GEN-204 added; TEST-185 modified, TEST-187 added.
- Code: `crates/generators/src/lake_flood.rs`, `crates/app/src/{worldfield,window,stills}.rs`, `crates/render/src/{terrain,atmosphere,water}.rs`.
- Goldens: the lake class-view golden `water_class_lake_mask_stripes` moves (the dry mask's ground is no longer tinted); water goldens escalate to the owner's `/bless`.
- `class_map_of_water` (`gpu_water`, the lake tests) reads a frame whose terrain differs outside the water too: a lake node tints only the ground its water covers, so the class view differs from the frame without a plan on ground that is no palette colour; the strict `class_map` stays for every other test (recorded in TEST-187).
- Known limits: floods are recomputed over all items at each edit (bounded by the caps); the drag preview of an edit in flight is not flooded; rivers end at the baked water, not at a flooded bay; the lit tint of a lake whose mask slot was dropped keeps the sea's rule.
- The 25415 sawtooth (the 32 x 32 node mask at one L cell) is not changed here; parking item "lakes cut off at node edges".

Expected golden changes:
- water_class_lake_mask_stripes: the class view of a lake node whose mask is wet on stripes; the ground of the dry mask is no longer tinted by the sea's rule, so the terrain pixels beside the water change (REND-070)

Bound tests:
- water_class_lake_mask_stripes: a_lake_node_draws_its_water_only_where_its_mask_is_wet, the_ground_of_a_lake_is_tinted_only_where_the_water_pass_draws_its_water
