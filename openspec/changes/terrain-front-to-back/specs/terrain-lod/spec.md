## ADDED Requirements

### Requirement: LOD-ORDER The plan draws its terrain nodes nearest first
The plan builder SHALL list a plan's terrain nodes in draw order, nearest first: by the distance from the camera to the node's height-bounds volume (the selection's distance, LOD-008), ties by the finer level first, then by the tile. The cover of STRM-016 SHALL order its nodes by the same key from its cached bounds, and a tile the bounds lack by the distance to the sphere of its level's radius bound around its origin. The order SHALL change no pixel of a frame; it changes which fragments early depth rejects. The streaming wants keep the tile order (STRM-017). Ordering 4,096 nodes SHALL take at most 0.25 ms (median), on the plan worker.

Verify: B, C
Status: active
Source: SPIKE-162 (S-GroundTex-4 E2), CON-03, STRM-016, LOD-008, owner's decision to promote E2 (pending)
Detail:
- why: in tile order a face's coarse levels draw before its fine ones (back to front), so the fragment stage ran 1.33 to 2.53 times a covered pixel at the 13 baseline poses; nearest first it runs 1.01 to 1.03 times (SPIKE-162);
- the key is the plan's own (the selection's distance to the volume), so a cover of a fully resident R is the plan node for node and in the same order (STRM-016);
- the order is total: equal keys by the finer level, then by the tile; a tile is in a plan once;
- the pass draws the whole nodes in this order, then the cut nodes in this order (STRM-016's two pipelines).

#### Scenario: Nearest first
- **WHEN** a plan is built for a camera over terrain whose tiles overlap on screen
- **THEN** its nodes are in non-decreasing order of the distance to their volumes, ties by the finer level, then by the tile

#### Scenario: The picture is the tile order's
- **WHEN** a plan and the same plan re-ordered by tile are drawn
- **THEN** the two frames are equal byte for byte and rasterize the same fragments, and the plan shades no more fragments than the re-ordered one

#### Scenario: Cover
- **WHEN** every tile of R is resident
- **THEN** the cover lists the plan's nodes in the plan's order
