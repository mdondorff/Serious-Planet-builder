# Tasks: `local-relief-band-limit` (`S-Erosion-10` E2)

## PR E2-0: OpenSpec change (docs-only)
- [x] Author `proposal.md`, `design.md`, `tasks.md`, and spec deltas (`GEN-025`, `GEN-236..238`, `LOD-015..016`, `TEST-246..249`).
- [ ] Run `cargo xtask spec-lint`, `Spec-Guardian`, `Verifier`, `cargo xtask prepush`, and merge E2-0.

## PR E2-1: Band-limited relief, single-pass parent morph, conservative callers, and LOD-012 check
- [ ] Implement `band_weight`, single-pass child+parent relief evaluation, coarse early-out, fine-level bit-exactness, and `deviation_bound_m` in `crates/generators/src/local_relief/` and `crates/generators/src/erosion_relief.rs` (`GEN-236`, `GEN-237`).
- [ ] Add `HeightField` band-limit methods (`band_limit_version`, `tile_deviation_bound_m`, `tile_heights_filtered`, `tile_heights_and_climate`) and forward them through all wrappers (`Box`, `Bound`, `WaterBounded`, `StampStage`, `CoupledLensField`, `CancelGuarded`, `Timed`).
- [ ] Extend `CompactTile` (`MESH_VERSION = 13`, `parent_heights`, `deviation_bound_m`), `COMPACT_VERTEX` WGSL (`crates/render/src/compact.rs`), `meshpack` (`PAYLOAD_VERSION = 5`), and tile/mesh/manifest keys (`GEN-025`, `LOD-015`).
- [ ] Widen `WaterBook` `min_height` (`worldfield.rs`) and `TileDriverRanges::from_compact_tile` (`one_material.rs`) by `deviation_bound_m`; record `globalperf` step baseline (`GEN-237`).
- [ ] Add `TEST-246` and `TEST-247` (smooth fade, single-pass parent parity, fine exactness, deviation bound, `GEN-203` bounds on filtered tiles, `L`/`L+1` morph continuity, shared level-edge equality, 1.8 m far-out precision, CPU-caller guard `LOD-016`, and `LOD-012` held-back count check with recipes).
- [ ] Pass `Numerics`, `Spec-Guardian`, `Verifier`, `cargo xtask prepush`, CI, and merge E2-1.

## PR E2-2: Quiet tile-generation timing harness and +25 % gate
- [ ] Build `cargo xtask` tile-generation timing subcommand covering levels 12–17 and 14–17 separately, 1T and 20T, least of 3 rounds, main vs `recipes-r2` noise and stamps (`TEST-248`).
- [ ] Stop and request an owner-confirmed quiet window before running the timing measurement.
- [ ] Run quiet timing, verify `<= +25 %` gate (12–17 and 14–17, 1T and 20T), report meadow noise vs stamps for D2, and merge E2-2.

## PR E2-3: Default-world cutover, goldens, look sheet, and perf window
- [ ] Switch the default world (Earth preset, seed 14) onto the recipe table (method per D2; default stamps rock, noise meadow) (`GEN-238`, `TEST-249`).
- [ ] Run `cargo xtask golden-review` and escalate moved lit/sky/water goldens to owner `/bless`.
- [ ] Build 4-region `cargo xtask look-compare` sheet (1.8 m, 30 m, 300 m, low-sun oblique, f12418/f13341/f47911/f51129, low-coast pose) and run `look-review` canon check.
- [ ] Measure REND-077 frame time and streaming lag in an owner-confirmed perf window.
- [ ] Merge E2-3 only after owner look and `/bless`.

## PR E2-4: Relief-edge break-up (`GEN-239`, `TEST-251`)
- [ ] Add optional `when_breakup`, `response_slope_breakup`, and `response_height_breakup` using `GEN-222` `breakup(d)` (`k = 0` bit-identical, slot words `486..512`, `GEN-203` `range_for_cap` widened by `±0.5 * k`, `GEN-235` WGSL twin updated).
- [ ] Add `TEST-251` (TOML round-trip/refusals, `k = 0` parity, key sensitivity, CPU oracle, `range_for_cap` soundness, 1 vs 20 threads, cube edge, WGSL twin parity) and record micro-cost (`us/height`).
- [ ] Pass `Numerics`, `Spec-Guardian`, `Verifier`, `cargo xtask prepush`, CI, and merge before rebasing E2-3.

## PR Archive: Archive `local-relief-band-limit`
- [ ] Sync `WDEF-023`, `GEN-025` (plus slot-size references in `GEN-019`, `STRM-006`, `REND-016`), `GEN-236..239`, `LOD-015..016`, `TEST-246..249`, `TEST-251` (`Status: active`) into `openspec/specs/` and archive change to `openspec/changes/archive/<date>-local-relief-band-limit/`.
- [ ] Write closing report (`C:/DEV/SeriousPlanetData/lanes/ag2-e2-carbon-report.md`, companion-mode path for `lanes/digest/e2-carbon-report.md` per `BUILD-062`).
