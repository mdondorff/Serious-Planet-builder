## ADDED Requirements

### Requirement: TEST-246 Band-limited relief, parent parity, fine exactness and deviation bound
Tier-A tests SHALL verify `GEN-236` and `GEN-237`: smooth octave fade (`0` at `lambda <= 2 s`, `1` at `lambda >= 4 s`, monotone between); single-pass child parent-band bit-equality with the parent tile's own band across coasts, lakes, rims, bowls, cube edges and corners; fine-level bit-equality with `height(dir)`; `|height(dir) - tile_height| <= tile_deviation_bound_m` across levels; `GEN-203` cap bounds enclosing filtered heights; widened `WaterBook` `min_height` and `TileDriverRanges`; key sensitivity to `BAND_LIMIT_VERSION` and `MESH_VERSION`; wrapper forwarding; and the refreshed `globalperf` step baseline.

Verify: A
Status: active
Source: S-Erosion-10 E2 (`handoff-e2-2026-12-19.md`), GEN-025, GEN-203, GEN-236, GEN-237, CON-14

#### Scenario: Band-limit invariants across levels and wrappers
- **WHEN** tier-A tests run over synthetic and baked fields with noise and stamp recipes across levels 12 to 18 and through every `HeightField` wrapper
- **THEN** every fade weight, single-pass parent height, fine-level bit-exact check, deviation bound, `GEN-203` bound, conservative caller range and key-sensitivity assertion passes

### Requirement: TEST-247 Morph continuity, far-out precision, CPU-caller guard and LOD-012 check
Tier-A and tier-C tests SHALL verify `LOD-015` and `LOD-016`: full-morph (`m = 1`) vertex positions, heights and normals matching the parent tile on both CPU (`CompactTile::shade_vertex`) and GPU (`COMPACT_VERTEX`); bit-equal shared same-level border vertices including cube-face edges; 1.8 m far-from-origin precision (`CON-11`, `CON-13`, `<= 1 mm` step, zero float32 jitter at Earth radius); the CPU-caller allowlist source guard; and zero `LOD-012` held-back tile regressions with recipes enabled.

Verify: A, C
Status: active
Source: S-Erosion-10 E2 (`handoff-e2-2026-12-19.md`), owner D1/D8 guards (2026-12-17), ADR 0144 point 8, LOD-012, LOD-015, LOD-016, CON-11, CON-13

#### Scenario: Morph, precision, guard and LOD-012
- **WHEN** the morph continuity, far-out 1.8 m precision, CPU-caller guard and `LOD-012` selection tests run with noise and stamp recipes
- **THEN** `L`/`L + 1` vertices and edges meet with zero step, 1.8 m precision stays within 1 mm at Earth radius, unauthorized tile-height reads fail, and `LOD-012` has zero held-back regressions

### Requirement: TEST-248 Quiet tile-generation timing harness and +25 % gate
A `cargo xtask` subcommand (never a shell script, CON-25) SHALL time compact tile generation over levels 12 to 17 and levels 14 to 17 separately, at 1 thread and 20 threads, taking the least of 3 rounds, comparing `main` against local relief (`recipes-r2` noise and stamps, reporting meadow noise vs stamps for D2). Unit tests SHALL verify CLI parsing, deterministic table formatting and refusals; the gate (`<= +25 %` on 12–17 and 14–17, 1T and 20T) SHALL be measured only in an owner-confirmed quiet window.

Verify: A
Status: active
Source: S-Erosion-10 E2 (`handoff-e2-2026-12-19.md`, D2), owner D1 guards (2026-12-17), CON-25, GEN-236

#### Scenario: Timing harness verification and quiet gate
- **WHEN** unit tests exercise the `xtask` timing command and the command runs in an owner-confirmed quiet window
- **THEN** unit tests verify argument handling and summary formatting, and the quiet run reports 12–17 and 14–17 (1T and 20T) deltas for noise and stamps plus meadow D2 figures

### Requirement: TEST-249 Cutover goldens, 4-region look sheet and REND-077 frame time
Cutover verification (`GEN-238`) SHALL confirm that the default Earth world (seed 14) runs with local relief active on land, old stores are refused by key without modification, moved goldens pass `cargo xtask golden-review` with lit/sky/water goldens blessed by the owner (`/bless`), the 4-region `look-compare` sheet (1.8 m, 30 m, 300 m, low-sun oblique, frames `f12418`, `f13341`, `f47911`, `f51129`, low-coast pose) and flight pass `look-review` and owner look, and `REND-077` frame time meets the sprint gate in a confirmed perf window; streaming lag is TEST-252's (owner, 2026-12-21).

Verify: A, C
Status: active
Source: S-Erosion-10 E2 (`handoff-e2-2026-12-19.md`), ADR 0017, ADR 0096, REND-077, GEN-238, TEST-252

#### Scenario: Cutover verification before merge
- **WHEN** the default world switches to the shipped recipe table
- **THEN** tier-A and tier-C checks confirm active recipes and key refusal, `golden-review` and `/bless` resolve moved goldens, the 4-region sheet passes `look-review` and owner sign-off, and quiet perf measurements confirm frame time

### Requirement: TEST-251 Relief-edge break-up parity, bounds, determinism and WGSL twin
Tier-A and tier-C tests SHALL verify `GEN-239`: explicit `k = 0` / `-0.0` bit-equality with absent across canonical TOML, `ReliefPlan` bytes, `LocalRelief::key()`, `ErosionField::inputs` hash, `height`, and `tile_heights_filtered`; validation refusals for negative, non-finite, unused-driver, dead `response_*_breakup`, and `radius_m > MAX_BREAKUP_RADIUS_M` inputs; key sensitivity and independent `BREAKUP_VERSION` folding for `k > 0`; CPU oracle parity on `slope_deg`, `curvature`, node driver `hardness`, `response_slope_deg`, and `response_height_over_sea_m`; `GEN-203` `range_for_cap` soundness on lower/upper edges and monotone slope upper bound; 1 vs 20 thread bit-exactness (`CON-14`); cross-face cube-edge parity and continuity; and `GEN-235` WGSL twin parity (`<= 1 mm` on `R`, `<= 1e-5` on shares) with non-zero break-up gains across interior, all 12 cube edges, all 8 corners, and far points.

Verify: A, C
Status: active
Source: S-Erosion-10 E2 (`handoff-e2-tonight-2026-12-20.md`), GEN-222, GEN-235, GEN-239, GEN-203, CON-14

#### Scenario: Break-up invariants and GPU twin parity
- **WHEN** tier-A and tier-C tests run on recipes with `k = 0` and `k > 0`
- **THEN** `k = 0` is bit-equal to absent, invalid gains are refused, `k > 0` matches the oracle, cap bounds remain sound, 1 vs 20 threads and cube edges match bit-for-bit, and the WGSL twin agrees within `1 mm` and `1e-5`
