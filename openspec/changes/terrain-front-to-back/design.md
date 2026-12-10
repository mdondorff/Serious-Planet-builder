## Context
- SPIKE-162 measured the terrain pass's depth complexity with a counter view (the pass's own draws, an additive count) and found tile order back to front; a sort by the selection's distance made it about 1 a pixel with byte-equal stills.
- CON-03: the renderer executes the plan, so the order is the plan's; the renderer draws `plan.nodes` as listed (whole nodes, then cut nodes).
- STRM-016 requires the cover of a fully resident R to equal the plan node for node; the cover has the cached bounds of R (each tile's volume as the plan computed it).
- STRM-017's draw wants took their priority from the plan's index: the order fed the upload queue under the cap.

## Decisions
1. The key is the selection's distance from the camera to the node's height-bounds volume (`SelectedNode::distance_m`); equal distances by TileId ascending (the owner's tie-break, 2026-12-10), so the order is total and deterministic.
2. The cover uses the same key through `TileBounds::distance` (the volumes R cached); a tile the bounds lack (a stand-in from outside R) falls back to the distance to its level's radius bound around its origin. With R fully resident every tile is in the bounds, so cover and plan agree node for node.
3. The draw wants keep the tile order (sorted by tile in place, no allocation): streaming is unchanged by this change. Nearest-first streaming is a separate, measured decision.
4. The sort works on compact keys `(distance, tile, index)` and gathers the nodes once: sorting the nodes themselves took 0.36 ms for 4,096, the index sort 0.21 ms, the compact keys 0.15 to 0.18 ms.
5. The pass groups its draws by class and by block, the blocks in the order of their first node, the plan's order within each group (`build_draw_list_grouped`), in both draw modes (the owner's note, 2026-12-10: check the runs on a fragmented pool). Without the grouping, nearest first split the runs wherever neighbouring nodes sit in different blocks: on 128-slot blocks 2 runs became up to 191 (view 9, 234 nodes). With it the runs are the tile order's (one per class and block) and the shaded count stays 1.004 to 1.082 on pools of 3 to 576 slots a block. Chosen over keeping the plan's order: the multi-draw count is bounded by the blocks, and the overdraw lost across blocks is small. A settled view of the product fits one block (12,237 slots at cells 32 against at most about 3,000 nodes).
6. The counter stays in the render crate as measurement code (`TerrainRenderer::depth_complexity`): its own pipelines and depth target, its own submission, no timestamps; it is the oracle's instrument, never used by a product frame.

## Risks
- Equal-depth ties: a fragment that ties a previous one at the same depth loses under `Greater`, so an order change could pick another winner where two nodes produce the same depth at a pixel (coincident surfaces). Measured: none at the 13 poses and the ten views (byte-equal); the oracle keeps checking.
- Draw calls: bounded by the grouping (decision 5): one multi-draw per class and block in either order.

## Open (for the lead)
- The bench-pose oracle needs an app seam (a diagnostic `--draw-order tile` for the stills and the bench); the scripted views stand for it, and SPIKE-162's record holds the 13 baseline poses in both orders on WARP and the RTX.
- Nearest-first streaming priority (decision 3).
