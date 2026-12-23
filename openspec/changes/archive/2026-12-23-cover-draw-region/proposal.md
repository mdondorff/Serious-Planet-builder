## Why
- S-Instancing-2 row X2 (lead, 2026-12-22): X1's placed cells (rocks and grass) drawn through the bench's draw path on one region (piedmont), off by default.
- ADR 0145 point 11: the renderer executes a plan that names resident cells (CON-03); the instances are uploaded like tiles.

## What changes
- `planet_frame::cover::CoverPlan`: an optional part of `TerrainPlan` (`cover`, `cdraw` text lines): the keys, origins and counts of the resident cells, the cover's scene-unit light and its distance thinning. A plan without it has the text and hash it had.
- `planet_render::cover::CoverRenderer`: per-cell GPU buffers and uniforms; one compute pass of the REND-095 cull and one render pass with an indirect draw per kind per cell into the lit HDR scene target against the terrain's depth, recorded before the water. A queue (`CoverInbox`) makes cells resident and evicts them by key; the first upload enables the pass. New fragment entry `fs_scene` (linear scene units, the terrain's pre-exposure).
- `planet::coverfeed::CoverFeed` (`--cover on`, `PLANET_COVER=1`; off by default): the cells of X1's `place` around the camera, nearest first, within a per-plan build budget (a still builds all), named in the plan by `assemble_lit`; the in-memory X2 kind table (boulder, scree, grass clump; no schema step).
- The base gap per class and drawn level (`CoverFeed::base_gap`, IC5 on the real LOD path with the vertex stage's morph), logged by the stills with the counts of the cover pass.
- `PlacedInstance` carries the surface normal of the cutoff's height reads (the base blend).
- Specs: REND-096, TEST-255; LOD-016 (the audited allowlist of modules that read tile vertex heights gains `coverfeed.rs`: the base-gap diagnostic compares the placement height with the drawn mesh, placement reads the field).

## Out of scope
- LOD ladders and the handover (O4), shadows (O5), the atmosphere's ambient on the cover (a constant sky term until then), clustering (P2), the schema step (D2), shrubs.

## Expected golden changes:
- none: with the switch off no part is made and no pass is enabled; `cargo xtask test gpu` gives no candidate.

## Impact
- Specs: renderer (REND-096), testing (TEST-255).
- Code: `crates/frame/src/{cover,terrain,terrain_text,instances}.rs`, `crates/render/src/{cover,instancing,terrain}.rs`, `crates/app/src/{coverfeed,framestep,window,litperf,stills,worldfield,lib}.rs`, `crates/generators/src/cover/place.rs` (the normal), tests.
- Numerics: new f32 code in a shader and the CPU twin of the drawn height; f64 camera-relative origins (CON-11).
