## Why
SPIKE-162 (S-GroundTex-4 E2): the plan lists its terrain nodes in tile order, so within a face the coarse levels draw before the fine ones, roughly back to front. The fragment stage then runs 1.33 to 2.53 times per covered pixel at the 13 baseline poses. Drawn nearest first it runs 1.01 to 1.03 times, every still byte-equal. On the RTX, alpine-30m's terrain pass without the material falls from 3.33 to 2.21 ms (-34 %), and today's ground shading from 1.32-3.08 ms to 1.01-1.50 ms at every pose: inside REND-044's 2.0 ms. Decision: promote E2 (owner, 2026-12-10).

## What Changes
- REND-089 (new, renderer, beside REND-015): the plan builder lists the nodes nearest first by the selection's distance to each node's volume, equal distances by TileId ascending (the owner's tie-break); the cover (STRM-016) orders by the same key from its cached bounds; the order changes no pixel; ordering 4,096 nodes at most 0.25 ms.
- REND-015 (modified): the pass's records are grouped by class and block, REND-089's order within each, one multi-draw per class and block (the owner's note: without the grouping, nearest first split 2 runs into up to 191 on a pool of 128-slot blocks); the statement is shorter (`xtask/src/long_statements.txt` lowered).
- STRM-016 (modified): the stand-in scenario's "the tiles are in ascending id order" becomes REND-089's draw order.
- STRM-017 (modified): the wants' scenario reads the draw set in tile order: the streaming priority stays what it was, so streaming does not change with the draw order.
- TEST-230 (new, testing): the WARP oracle with the depth complexity counter at the scripted views (at most 1.10 shaded fragments a covered pixel, no more than tile order, the same bytes and rasterized fragments), the counter's own oracles, and the tier-B order and sort-time tests.
- The selection's order (LOD-001, tile order) is unchanged; only the plan's draw order changes.
- Code: `planet_frame::order_front_to_back` and `cover_order_key`, `TileBounds::distance`, `draw::build_draw_list_grouped` (both draw modes draw the grouped order); the plan builder and `draw_plan_states` order their nodes; the managed loop's draw wants sort by tile; the counter `TerrainRenderer::depth_complexity` (crates/render/src/overdraw.rs, measurement only, used by tests).

## Impact
- Pictures: none (byte-equal at the 13 baseline poses on WARP in SPIKE-162 and at the ten scripted views in TEST-230). No golden is expected to change.
- Plans: every plan's node order changes, its node set does not. Re-recorded, declared: `crates/frame/tests/data/terrain_plans.txt`, `terrain_views.txt` and `terrain_plan_orbit.txt` (the orbit listing sorts to the old file line for line; the summaries keep every count, only the order-dependent hashes move).
- Tests moved to the new rule, declared; none weakened, skipped or deleted:
  - `crates/frame/tests/floor.rs` `floor_zero_reproduces_the_plans_recorded_before_the_floor`: compares each plan in tile order against the unchanged pre-floor record (checked: the new plans sorted by tile give the recorded hashes exactly); the order is TEST-230's;
  - `crates/frame/tests/pipeline.rs` `a_plan_node_that_is_not_resident_is_drawn_by_its_deepest_resident_ancestor`: "ascending tile-id order" becomes "nearest first";
  - `crates/frame/tests/managed.rs` `the_wants_are_the_delivered_plan_and_r_and_a_rotation_leaves_the_residency_wants_alone`: the draw wants in tile order.
  - `crates/frame/tests/cover.rs` (the cover with R resident): now also checks the cover's order against the plan's (REND-089), not only its set.
  - `crates/render/tests/gpu_rivers.rs` `the_coverage_lands_where_its_samples_are_along_both_axes_of_the_node`: it took the first river node, which was the lowest tile while plans were in tile order; it now names that node (the river node of the lowest tile) instead of relying on the order (nearest first, the first river node is a tile the strip barely shows on: 5 changed pixels or fewer). The assertions are unchanged.
- Streaming: unchanged. `scheduler_equivalence`'s loop digests are the ones of main (with the wants in plan order they moved: under the 500-tile cap the loop completed, cancelled and evicted other tiles).
- Cost: the plan builder's sort on the plan worker, 0.15 to 0.18 ms for 4,096 nodes (alone); a cover or stale frame sorts the nodes it draws on the frame thread (an exact frame keeps its plan); the managed loop sorts the draw wants by tile in place when a plan arrives. `.config/nextest.toml` runs the sort-time test alone.

## Not covered
- Nearest-first streaming priority (the wants in draw order): a separate decision with its own measurement (it changes which tiles load first under the upload cap).
- The bench-pose oracle (`test-render --scene material-bench` in both orders) needs a seam in the app (a diagnostic draw-order option); the scripted views stand for it in TEST-230 (store-free, the same kinds of views), and SPIKE-162's record holds the 13 baseline poses in both orders.

## Terms for docs/domain.md (the lead's file; proposed here)
- draw order: the order in which the plan lists its terrain nodes, nearest first (REND-089).
- depth complexity: per pixel, the terrain fragments the pass shades (passing the depth test) or rasterizes; TEST-230's counter.
