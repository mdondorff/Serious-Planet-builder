## ADDED Requirements

### Requirement: REND-089 The plan draws its terrain nodes nearest first
The plan builder SHALL list a plan's terrain nodes nearest first by the distance from the camera to the node's height-bounds volume (the selection's distance, LOD-008), equal distances by TileId ascending. The nodes a frame draws for the cover of STRM-016 SHALL be ordered by the same key from its cached bounds. The pass SHALL draw this order within each class and block (REND-015). Where no two nodes give a pixel the same depth, the order SHALL change no pixel, only which fragments early depth rejects. The selection's order (LOD-001) and the streaming wants (STRM-017) keep the tile order. Ordering 4,096 nodes SHALL take at most 0.25 ms (median).

Verify: B, C
Status: active
Source: SPIKE-162 (S-GroundTex-4 E2; decision: promote, owner 2026-12-10), CON-03, REND-015, STRM-016, LOD-008
Detail:
- why: in tile order a face's coarse levels draw before its fine ones (back to front), so the fragment stage ran 1.33 to 2.53 times a covered pixel at the 13 baseline poses; nearest first it runs 1.01 to 1.03 times (SPIKE-162);
- the key is the plan's own (the selection's distance to the volume), so a cover of a fully resident R is the plan node for node and in the same order (STRM-016);
- a tile the cover's cached bounds lack is ordered by the distance to the sphere of its level's radius bound around its origin (`cover_order_key`);
- the order is total and deterministic: equal distances (a camera inside several volumes gives 0) by TileId ascending; a tile is in a plan once;
- where it runs: the plan builder sorts on the plan worker (STRM-016); a cover or stale frame sorts the nodes it draws on the frame thread (an exact frame keeps its plan's order);
- equal depths: under the reversed-Z `Greater` test the first fragment at a depth wins, so two nodes giving a pixel the same depth could draw differently in another order; TEST-230's tied count finds them: 0 to 1 pixels per scripted view on WARP and lavapipe, on node edges; lavapipe's colour there depends on the order;
- the pass groups its draws by class (the whole nodes, then the cut nodes, STRM-016's two pipelines) and by block (the blocks in the order of their first node), in this order within each group, so a view spread over several blocks keeps one multi-draw per block and class (REND-015); both draw modes draw in the grouped order;
- measured on the scripted views (TEST-230): nearest first, grouped, shades 1.004 to 1.082 fragments a covered pixel on pools of 3 to 576 slots a block, with the runs of the tile order (1 to 4 runs at 128 and 576 slots; without the grouping the nearest-first order split 2 runs into up to 191).

#### Scenario: Nearest first
- **WHEN** a plan is built for a camera over terrain whose tiles overlap on screen
- **THEN** its nodes are in non-decreasing order of the distance to their volumes, equal distances by TileId ascending

#### Scenario: The picture is the tile order's
- **WHEN** a plan and the same plan re-ordered by tile are drawn
- **THEN** the two frames are equal byte for byte and rasterize the same fragments, and the plan shades no more fragments than the re-ordered one

#### Scenario: Cover
- **WHEN** every tile of R is resident
- **THEN** the cover lists the plan's nodes in the plan's order

## MODIFIED Requirements

### Requirement: REND-015 Indirect multi-draw
The terrain renderer SHALL be able to submit a plan's draws as indirect multi-draws built from the plan on the CPU: one `DrawIndexedIndirect` record per planned node (`first_instance` = the node's index, `base_vertex` 0, because a compact tile has no vertex buffer and the vertex stage pulls from the block (ADR 0054), `instance_count` 1, the index count of the tile grid), grouped by class and block, REND-089's order within each, one `multi_draw_indexed_indirect` per run of one class and block, with the per-node records in a storage buffer the shader indexes with the instance index. The per-draw loop SHALL remain, selectable (`--draw per-draw|indirect`), as the fallback where the adapter lacks `INDIRECT_FIRST_INSTANCE` or indirect execution, and as the reference: both paths SHALL draw identical images for the same plan. The records SHALL come from the plan and the slots alone (no GPU-side culling or decisions, CON-03); per-frame globals, node records and argument records SHALL live in a ring so a frame in flight is never overwritten (STRM-016); shaders SHALL read only camera-relative and tile-local values (REND-005). The bytes written per frame for node and argument records SHALL be reported (TEST-011).

Verify: A, C
Status: active
Source: CON-03, CON-11, ADR 0033, M4 item 7 (review item C), REND-080, REND-089

#### Scenario: Records equal the plan
- **WHEN** the draw list of a standard view's plan is built from the slots of its tiles
- **THEN** there is one record per node, grouped by class and block in REND-089's order, `first_instance` equals the node index, `base_vertex` is 0, the runs cover the records, and the bytes per frame (224 B node record, the 192 B of origin, colour, morph interval and grid phases, the 16 B up vector of ADR 0039 and the 16 B break-up anchor of REND-080, plus 20 B argument record per node) stay within nodes x 244 B (the pin moved from 212 and 228 with the record) for each of the ten views (a declared addition to the pinned counts)

#### Scenario: Identical images
- **WHEN** the ten scripted views are rendered in the level and relief views, with the tiles placed by the free list and scattered over blocks, once per-draw and once indirect, on the software adapter and on the discrete GPU
- **THEN** the images are identical and the renderer reports the same draws, triangles and node-record bytes, one argument record per node, and one multi-draw per run (more than one where the nodes sit in several buffers)

#### Scenario: Unsupported adapter
- **WHEN** indirect mode is requested on an adapter without the feature
- **THEN** the renderer keeps the per-draw loop and reports the mode in effect

#### Scenario: Frames in flight
- **WHEN** more frames than the ring is deep are submitted without waiting, alternating two plans
- **THEN** the last frame shows its own plan, and `--stream` and `--pipelined` runs on either path settle on the same image
