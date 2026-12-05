## Why
The E5 follow-up (#1818) made two changes that together cut the lakes' water and the ground tint along the cells of the mask and the nodes of the plan: `LiveLakes` served only the baked water and the flood, "never the baked bowl", and the terrain shader tinted a lake node's ground against the lake's own level (`tint_height`, REND-070). The baked wet mask is dry where the basin lies above the level on the bake's surface, while the live surface `B + L` lies under the level there, so water went missing in cell-aligned blocks, nodes lost their water record, and ground that was green land showed as sand in straight blocks (owner's frames 55698 and 7317, the shore teeth of 19035, 11912's channel; no blocks at #1817, blocks at #1818 and on every build since, with or without edits).

Evidence (S6 bench, every candidate built on #1818's code, reference = #1817 `3c70983f1`; sheets `lanes/digest/look-S-Erosion-7-e3-shore/regress/cmp-s6-<pose>.png`): the bowl served whole plus the renderer's tint reverted matches the reference at 55698, 7317, 19035, 27391 and 11912 except the intended water over dug ground; the bowl alone leaves the ground beige, the tint revert alone leaves the straight blocks. Lead's decision 2026-12-05: the sea-level tint and the full baked bowl, the live flood over edits kept.

## What Changes
- `LiveLakes::bowl_at` (the lake source of the viewer): the water (baked or flooded) first, otherwise the commit's bowl whole; `lake_at` stays the water. The water plan's tile bowl, the nodes' lake masks and the CPU lake producer read it as before #1818; the water pass decides per fragment where water shows (`W - h > 0`).
- The terrain and atmosphere lit fragments tint by the height above the sea's level again (`in.height - g.extra.x`); the water pass's node record and lake mask function are declared in the water module again, and a frame without the water pass no longer clears records (`water_live` removed). `crates/render/src/{terrain,atmosphere,water}.rs` are #1817's.
- Specs: REND-065 (statement, Detail, a scenario) and REND-070 (rewritten: the tint is the height above the sea's level) modified; GEN-204 (Detail) modified; TEST-187 (Detail) modified; TEST-194 added.
- Tests changed (CON-31, none weakened; the subject of each moved):
  - `the_ground_of_a_lake_is_tinted_only_where_the_water_pass_draws_its_water` (`gpu_water`) replaced by `the_ground_tint_is_the_sea_levels_whatever_the_water_pass_draws_so_a_mask_edge_cuts_no_tint`: old, the ground a lake's dry mask leaves is brighter than the sea rule's (more than 20 pixels change, nine tenths brighter); new, every pixel the water pass draws no water on is the pixel of the frame without the water plan.
  - `the_lit_fragments_tint_by_the_water_pass_records_and_never_by_the_sea_level_alone_and_the_water_module_declares_them_once` (`terrain.rs`) replaced by `the_lit_fragments_tint_by_the_sea_level_alone_and_read_no_water_record`: old, `tint_height` reads the record and the mask with threshold one half; new, both lit fragments take `in.height - g.extra.x` and the terrain shader reads no record; the water module still declares the record and the mask function once.
  - New: `the_live_lakes_serve_the_commits_bowl_whole_with_the_water_and_the_flood_and_the_wet_mask_stays_the_water` (`lake_flood`), `a_nodes_mask_over_the_viewers_lakes_holds_the_whole_bowl_so_no_straight_cut_stands_at_the_edge_of_the_baked_water` (`water_lake`). The other tests of #1818 pass unchanged.
- Not in this change: the foam-edged pockets of 27391 and the dark pools of 11912 come back with the whole bowl (they are in #1817's picture too); a connected-bowl rule that keeps them dry exists on the parked branch `change/e5-bowl-restore` (not pushed) and waits for the owner's word after the replay. A lake-level tint that is continuous at the mask edge is a separate decision.

## Impact
- Code: `crates/generators/src/{lake_flood,lake_water}.rs` (the source and docs), `crates/render/src/{terrain,atmosphere,water}.rs` (the revert), `crates/frame/src/water.rs` (docs), tests in `lake_flood.rs`, `crates/frame/tests/water_lake.rs`, `crates/render/tests/gpu_water.rs`, `crates/render/src/terrain.rs`.
- Plans: lake nodes over a bowl are planned again where no sample is baked wet; the ground of a lake node is tinted by the sea's level (as at #1817).
- Cost: the bowl lives in the commit's codec-4 store; its reads are those of #1817's water plan.
- Limits: the bowl is read whole, so basin cells whose live surface is under the level and no edit touched draw water (the pockets above).

Expected golden changes:
- water_class_lake_mask_stripes: the class view of a lake node whose mask is wet on stripes; the ground tint is the sea's rule again, so the terrain pixels beside the water return to the picture of #1817 (REND-070; the new candidate equals `3c70983f1`'s golden on the software adapter)

Bound tests:
- water_class_lake_mask_stripes: a_lake_node_draws_its_water_only_where_its_mask_is_wet, the_ground_tint_is_the_sea_levels_whatever_the_water_pass_draws_so_a_mask_edge_cuts_no_tint
