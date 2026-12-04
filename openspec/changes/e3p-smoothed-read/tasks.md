## 1. Generators
- [x] 1.1 `kernel_read`, `ErosionLayer::change_pair` and `change_smoothed`, `LAYER_READ_VERSION` 3
- [x] 1.2 `water_halo`: `cell_weight`, `block_weights`, the memo
- [x] 1.3 The field's blend, `halo_weight`, `halo_wet`, `with_water_halo`, `with_plain_read`; `ErosionSwitch.halo`
- [x] 1.4 The tight range over both reads and the window hull

## 2. App
- [x] 2.1 The halo of the commit's baked lakes at the three world builds and `with_lake_masks`

## 3. Tests (TEST-189)
- [x] 3.1 Kernel, weights, memo, field away from water, bar 4 form, continuity, steep-ground bounds, batches
- [ ] 3.2 The dug bay and the long channel in the viewer: smoothed = plain at the shore, flood, tint and water agree
- [ ] 3.3 D1 bars 1 to 4 and 6 on main's bench regions; the replay of the owner's e3p stills

## 4. Close
- [ ] 4.1 `cargo xtask test fast`, `spec-lint`, `prepush`; golden review for the declared changes
- [ ] 4.2 numerics-reviewer, spec-guardian, verifier
- [ ] 4.3 Log fragment, archive, PR
