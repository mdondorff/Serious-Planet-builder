## Why
S-GroundTex-1 E1 (ground-textures O1, epic `docs/epics/ground-textures.md`): the ground work has no bench. Today's look loops need a baked world (`capture-stills` needs a store or an in-memory bake), no scene draws the same terrain twice with an exact shape, and nothing checks the ground shading's inputs against numbers. The LOD seam of the ground detail (O2, E3) cannot be reproduced without a place where the level boundary crosses a known surface. PR 1 carries the scene and its synthetic terrain (REND-073, TEST-213) and, first by the owner's rule P1 to P3 of 2026-12-07 (individually testable), the requirement IDs and tiers of the ground shading's compute-entry oracles with the first oracles (REND-074, TEST-214); PR 2 adds the oracle of `ground_detail`, the endpoint views and the lod-step views.

## What Changes (PR 1)
- `test-render --scene material-bench --poses FILE --out-dir DIR`: the scene draws synthetic terrain through the production tile, lit and atmosphere path (the plan, the compact tiles with their climate and driver blocks, the lit plan with the look's atmosphere and the clipmap shadow), over the seed-only world: no store, no bake, no world file. One PNG per pose, `bench.txt` (the camera, the sun, the plan's nodes by level and its level steps) and `nodes-<pose>.txt` (every node: tile, level, morph interval).
- The terrain is `MaterialBench` (`crates/app/src/materialbench.rs`), a `HeightField` that is a pure function of the direction: a plain of 80 m with four features at fixed places: `pad` (a flat disc, 2 km radius), `cone` (3 km radius, 1,500 m, constant slope), `cube-edge` (a ridge along the cube edge between faces 0 and 1 at latitude 0) and `lod-step` (a ramp rising 4,800 m to the north over 40 km that crosses the snowline and the lapse edge). Its climate is the field's own (GEN-021, a non-uniform 9 x 9 block per tile that follows the height) and its driver block holds synthetic channels (soil, moisture, fill and erosion codes that vary across the features), so the soil, moisture, fill and erosion views show structure.
- The poses file is the one of `capture-stills` (TEST-050) with one more key per `[[pose]]`: `feature`, which anchors the pose; `docs/tools/poses/material-bench.toml` is the committed file.
- REND-073 and TEST-213 (tier A and C).
- REND-074 and TEST-214 (tier B): `planet_render::ground_probe` compiles the product module with compute entries that call the shader's own `material_weights`, `tile_drivers` and `tile_channels`; `oracle_ground_shading.rs` compares them with the f64 twins (`MaterialParams::weights`, `tile_drivers_at`, the channel decode) under bounds declared in the spec and in the test header before the cases (weights 1e-5 absolute; reads 1e-6 of full scale).

## Impact
- No change of any existing scene, key, golden or look: the field has its own implementation id and version, and the scene is new. `parse_pose` and `parse_look` of `stills.rs` are extracted (same text, same behaviour) so that both scenes read poses alike.
- `lod-step` is the place spikes' E4 and E3 read: a level boundary of the plan on a ramp whose heights cross the snowline, on a climate block that is not uniform; `nodes-<pose>.txt` gives the morph intervals.
- Not changed: the editor's look reload (out of scope, S-GroundTex-1); the shader (the probes are test entries appended to the product module's text; `terrain.rs` and `compact.rs` are untouched).
- Not in this PR: the oracle of `ground_detail` (its `fwidth` footprint is no compute input), the endpoint views (dominant material, shading normal, footprint) and the lod-step views: PR 2.

## Earth-specific values (ADR 0108 points 1 and 4)
The bench is synthetic test tooling on the Earth's radius of the seed-only world; its feature sizes (metres) and places are fixtures of the bench, not world parameters, and no world or look value is added.

## Test fixtures
New: tier A tests of the field in `materialbench.rs`, a tier C test `crates/app/tests/gpu_bench.rs` (the scene on the software adapter) and the tier B `crates/render/tests/oracle_ground_shading.rs`. Nothing existing is relaxed.
