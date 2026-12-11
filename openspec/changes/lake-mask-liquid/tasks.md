## 1. Frame
- [x] 1.1 Tier A: a marked lake node with its mask wet reads the lake's depth over the ground; with the mask dry it is unchanged; the word's free bits (TEST-233)
- [x] 1.2 `NODE_LAKE_BIT`, `LAKE_MASK_WET`, `with_lake_mark`, `lake_liquid`, `node_liquid_lake`

## 2. Render
- [x] 2.1 The terrain pass marks the lake nodes whose record and mask it writes (`water::lake_marks`)
- [x] 2.2 The water record, `lake_mask_at` and the shared draw predicate `water_drawn` in the terrain shader's head; WGSL `material_lake` in `material_drivers` and `sm_drivers`; tier A: the tint paths name no record
- [ ] 2.3 Frame 65416's material view (WARP) before and after: the lake's ground reads seabed under its water

## 3. Close
- [ ] 3.1 numerics-reviewer, spec-guardian, verifier; prepush
