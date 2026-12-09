## Why
S-GroundTex-3 E3 [ground-textures O3] (lead order #226; ADR 0138 accepted). E2 made the surface material world data with a CPU point query (GEN-221, GEN-222, WDEF-021, WDEF-022). The ground shader still draws the look's material weights (LOOK-008). E3 adds the shader's evaluation of the same function, as presentation data: on the fragment's own reads (the morph-blended normal for the slope, never the detail normal), the break-up from the node's integer anchor, the table and the node's surface-type rule from the plan, and the appearance per material id from the look. Off by default, so nothing moves; the switch to it (every lit golden) is a later step that needs REND-044 met.

## What Changes
- REND-080 (added): the shader's material function, its inputs, its bounds against the CPU function (hash words and octave cells bit-exact, break-up within 2e-6, weights within 1e-4), the GPU's room for a table, the per-node rule and water bit, the anchor, two views (`material`, `material-weights`), the lit ground's albedo and roughness from the appearance when on, and the cost reported against REND-044.
- LOOK-015 (added): the look file's `surface_material` table: `on`, a fallback appearance, an appearance per material id (schema version 11).
- REND-027 (modified): the node record is 224 bytes (the break-up anchor).
- TEST-226 (added): the tests; the tier-B oracle is explorer's, written before the WGSL (the lead's offer, 2026-12-09).

## Impact
- Specs: renderer (REND-080, REND-027), look (LOOK-015), testing (TEST-226).
- Code: `crates/render/src/{terrain,compact,ground_probe,lit}.rs` (the functions, the uniform, the node record, the views), `crates/frame` (the plan's table, appearance and per-node rule; the node record bytes), `crates/frame/src/look/file.rs` (LOOK-015, schema 11), `crates/app` (the plan's table from the world definition).
- Goldens: none expected (off by default; the views are new and not goldens). The node record's size moves the memory figures that count it (the draw list's bytes), not a picture.
- Stage versions: none (presentation only).
- Not in this change: the switch to the function by default and the goldens it moves; texture sets (O4); the detail octaves per surface material.
