## 1. Frame
- [x] 1.1 Tier A: a lake node with its mask wet reads the lake's depth over the ground; with the mask dry it is unchanged; the word's marks and slot (TEST-233)
- [x] 1.2 `NodeLiquid`, `liquid_levels`, `build_part_liquid`, `with_lake_mask_slot`, `lake_liquid`, `node_liquid_masked`

## 2. Render and app
- [x] 2.1 matplan passes `liquid_levels`
- [x] 2.2 The terrain pass writes each lake node's mask slot into its material word (`water::lake_mask_slots`)
- [x] 2.3 WGSL `material_lake` in `material_drivers` and `sm_drivers`
- [ ] 2.4 Frame 65416's material view (WARP) before and after: the lake's ground reads seabed under its water

## 3. Close
- [ ] 3.1 numerics-reviewer, spec-guardian, verifier; prepush
