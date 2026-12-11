## 1. Frame
- [x] 1.1 Tier A: a marked lake node with its mask wet reads the lake's depth over the ground; with the mask dry it is unchanged; the word's free bits (TEST-233)
- [x] 1.2 `NODE_LAKE_BIT`, `LAKE_MASK_WET`, `with_lake_mark`, `lake_liquid`, `node_liquid_lake`

## 2. Render
- [x] 2.1 The terrain pass marks the lake nodes whose record and mask it writes (`water::lake_marks`)
- [x] 2.2 The water record, `lake_mask_at` and the shared draw predicate `water_drawn` in the terrain shader's head; WGSL `material_lake` in `material_drivers` and `sm_drivers`; tier A: the tint paths name no record
- [x] 2.3 Tier C (`gpu_water`): the lake bed under the drawn water, the rim bounded (the lead, 2026-12-11)
- [ ] 2.4 Frame 65416's material view (WARP) before and after, for the owner's look
- [ ] 2.5 Cost: one paired, interleaved ground-baseline at frame 65416's pose, main against S3, three rounds (REND-077), in a window after crusader's; TEST-233's 0.05 ms bar

## 3. Close
- [ ] 3.1 numerics-reviewer, spec-guardian, verifier; prepush
