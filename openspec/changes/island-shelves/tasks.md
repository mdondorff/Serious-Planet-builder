## 1. The switch, off
- [x] 1.1 `coast_points.rs`: coast points, widths, index, floor (GEN-118, GEN-136)
- [x] 1.2 `SeaFloor`, `SEA_FLOOR`, `ClassSource::with_sea_floor` in `classes.rs`
- [x] 1.3 Tests in `tests/coast_points.rs` and the index's unit test
- [x] 1.3b Seams that wander and are rounded, basins by the continent value, variation without a corner (owner, 2026-12-31)
- [x] 1.4 Owner's look at the maps of seeds 14 and 1
- [x] 1.5 `numerics-reviewer`, `spec-guardian` on the state with 1.3b
- [x] 1.6 `verifier` from the CI logs (#2180)

## 2. Switching on (owner, 2026-12-31)
- [x] 2.1 Build cost: the cells near the coast are sampled in quarters, the index is built in blocks on their first read; same points, same floor
- [x] 2.2 `SEA_FLOOR` to `Points`, `CLASS_SOURCE_VERSION` 12, `GLOBAL_VERSION` 10
- [x] 2.3 Enclosed dry ground gets no ocean floor (`enclosed.rs`)
- [x] 2.3b A relief for the dry floor after Earth's basins (`dry_basin.rs`; owner, 2026-12-31: "Proceed with 1")
- [ ] 2.3c Owner's look at the result
- [ ] 2.4 Pinned values, goldens through `golden-review`
- [x] 2.5 Statements of GEN-118 and GEN-136
- [ ] 2.6 Reviews, `verifier`, archive
