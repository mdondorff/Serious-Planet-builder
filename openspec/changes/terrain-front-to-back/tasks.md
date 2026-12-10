## 1. Spec and IDs
- [x] 1.1 LOD-ORDER, TEST-ORDER and the STRM-016 / STRM-017 deltas written before the code
- [ ] 1.2 the lead's IDs in place of LOD-ORDER and TEST-ORDER (spec, code comments, tests)

## 2. Order
- [x] 2.1 `order_front_to_back` (compact keys, one gather) and `cover_order_key` in `planet_frame`
- [x] 2.2 the plan builder orders by the selection's distance; `draw_plan_states` by `TileBounds::distance`, the radius bound as fallback
- [x] 2.3 the managed loop's draw wants sorted by tile (streaming unchanged: `scheduler_equivalence` at main's digests)

## 3. Tests
- [x] 3.1 tier B: the order rule and the sort time of 4,096 nodes (alone in its nextest group)
- [x] 3.2 tier C: the counter's oracles and the nearest-first oracle at the ten scripted views on WARP
- [x] 3.3 the plan snapshots re-recorded (pure reorder checked), the floor record compared in tile order, the stand-in and wants tests on the new rule

## 4. Before merge (after `decision: promote E2`)
- [ ] 4.1 prepush, test gpu on WARP and the RTX (no golden expected to move)
- [ ] 4.2 the bench-pose oracle through an app seam, if the lead keeps it in scope
- [ ] 4.3 reviewers: numerics-reviewer (the sort's keys), spec-guardian, verifier
