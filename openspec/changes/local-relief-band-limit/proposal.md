## Why
- S-Erosion-10 E2 (owner, 2026-12-17; lead handoff `lanes/digest/handoff-e2-2026-12-19.md`): make ADR 0144's CPU local-relief stage affordable (`<= +25 %` tile generation) and switch it on for the default world.
- Full-spectrum relief on coarse tiles cost +45–68 % tile generation in SPIKE-166 while aliasing octaves shorter than two vertex spacings; band-limiting tiles met the +25 % gate (+16–25 % under load; quiet spike probe +5–19 % noise, −4 to +8 % stamps over levels 12–17).
- Owner D1 decision (2026-12-17, `review/2026-12-17-e3-port-questions.md`): option (a) — tiles are presentation of the field — with four guards: smooth octave fade by vertex spacing (no hard cutoff), fine levels bit-equal to `height(dir)`, conservative `GEN-203` / `LOD-012` bounds, and levels 14–17 timed separately in a quiet window.
- Lead CPU-caller audit (`sprints/S-Erosion-10/cpu-callers.md`): widen `WaterBook::min_height` and `TileDriverRanges::from_compact_tile` by the filtered-tile deviation bound, keep `cache-verify` self-consistent, record `globalperf`'s new step baseline once, fold band-limit and relief versions into tile/meshpack/manifest keys, and enforce by test that CPU field systems read `height(dir)`.

## What changes
- `GEN-025` (modified): extend the compact tile slot (`MESH_VERSION = 13`, `PAYLOAD_VERSION = 5`) with `parent_heights` (`4 (cells / 2 + 1)^2` B right after `parent_words`: stride `1,100 + 8 (cells + 1)^2 + 8 (cells / 2 + 1)^2` B = `12,124 B` at 32 cells) and `deviation_bound_m: f64` in the meshpack header.
- New `GEN-236`: smooth per-term octave fade by tile vertex spacing (`smoothstep(2s, 4s, lambda)`), single-pass parent-band partial sum, fine-level bit-exactness with `height(dir)`, `BAND_LIMIT_VERSION` in tile/meshpack/manifest keys, and `HeightField` wrapper forwarding.
- New `GEN-237`: declared filtered-tile deviation bound (`tile_deviation_bound_m`), conservative `GEN-203` tile/cap bounds, widened `WaterBook` dry-tile cut and `TileDriverRanges::from_compact_tile`, unchanged self-consistent `cache-verify`, and refreshed `globalperf` step baseline.
- New `GEN-238`: default-world (Earth preset, seed 14) cutover to the shipped `[relief]` recipe table (method per recipe settled by D2; default stamps for rock, noise for meadow), old-store key refusal, `golden-review` / owner `/bless`, and 4-region `look-compare` sheet with `look-review` and owner sign-off.
- New `LOD-015`: morphing to the parent band (`parent_heights`) so a fully morphed tile draws its parent's exact surface and shared level-edge vertices are equal.
- New `LOD-016`: presentation-vs-field split (`CON-07`, ADR 0144 point 8) enforced by a Tier-A CPU-caller guard test, plus 0 held-back regressions under `LOD-012`.
- New `TEST-246` to `TEST-249`: E2 functional, morph/precision/LOD-012, quiet tile-generation timing (`cargo xtask`), and cutover/look/perf verification gates.

## Out of scope
- Placement layer, heightmap stamp packs beyond E1's seam, editor hot reload of recipes, bodies without a sea level (`S-Erosion-10` out of scope).
- Material-side fixes (`N2` flecks, frame 38416 blends), frame 91603 lake gaps, and O8 planet rebake / final-surface lakes.
- Alpine `<= 2.5 ms` shader levers (`S-Erosion-10` E3).

## Expected golden changes:
- none: this PR (`E2-0`) is docs/spec only; `E2-1` keeps the default world without recipes (pixel-identical renders on non-recipe worlds); `E2-3` declares the moved lit/sky/water goldens on cutover and escalates them to owner `/bless`.

## Impact
- Specs: `generator-pipeline` (`GEN-025`, `GEN-236..238`), `terrain-lod` (`LOD-015..016`), `testing` (`TEST-246..249`).
- Code (follow-up PRs `E2-1`..`E2-3`): `crates/generators` (`local_relief`, `erosion_relief`, `erosion`, `height`, `compact`, `mesh`, `manifest`, `water`, `stamp`, `chain`), `crates/cache` (`key`, `meshpack`, `tiles`), `crates/frame` (`water`, `one_material`, `pool`, `managed`, `terrain`, `upload`), `crates/render` (`compact`, `terrain`), `crates/app` (`worldfield`, `globalperf`, `skeleton`, `editscale`, `worldload`), `xtask` (E2-2 timing subcommand).
- Keys: `MESH_VERSION` bumps 12 -> 13 and `BAND_LIMIT_VERSION` enters tile/meshpack/manifest keys; old stores are refused by key without modification.
