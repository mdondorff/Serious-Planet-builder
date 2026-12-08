## 1. Constant and CPU twin
- [ ] 1.1 `global::LAPSE_C_PER_KM`, `climate::temperature_at`, `ClimateTexture::sample_at`; tests first (identity with `temperature_c`)
## 2. The block
- [ ] 2.1 `SeaLevelLattice`; `climate_tile_direct` reads through it; `height_climate`, `analytic_climate` at sea level; versions 2; known answers re-recorded
- [ ] 2.2 the coupled lens plus its lapse
## 3. The shader
- [ ] 3.1 `tile_climate` applies the lapse; `{LAPSE_C_PER_M}` from the Rust constant
- [ ] 3.2 `probe_climate` compute entry and its tier B test
## 4. The knee fixture
- [ ] 4.1 iso-line shift per level pair under 5 m (and the old construction over 50 m); `tile_reads` twin
## 5. Close
- [ ] 5.1 spec-guardian, numerics-reviewer, verifier, prepush, golden-review for the declared changes, PR, archive PR
