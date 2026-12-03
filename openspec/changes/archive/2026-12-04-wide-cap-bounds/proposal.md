## Why
The owner's flight of 2026-12-03 (bundles `frame-5545` at 216-545 m and `frame-10584` at 68-216 m) held 69 and 71 leaves back on gentle ground, on main with E4 (the replay reproduces both recorded plans, plan hashes 757419f11ba0ed59 and 615aac75661045ac; main without E4 reproduces neither). A tile is held back when the bounds of its four neighbours leave its morph interval no room (LOD-008, ADR 0074); the tiles that failed were 461 at levels 16 and 17 (frame-5545) and 286 at level 19 (frame-10584), against a sampled range of 42, 14 and 9 m and a bound of 927 m (limit 857), 456 m (428) and 117 m (107). E4's tight ranges stop where the cap's box is wider than their limits:
- level 16 (box 3.9 layer cells): the layer's tight range needs 3 cells, the base's grids 1.5, the pin's squares 1; base 320 m + pinned detail 348 + layer 258;
- level 17 (box 1.9 cells): the pin's interpolant stencil refuses a box that meets more than 3 x 3 centres, so the pinned term falls back to the detail's global range [-28, +326 m] (328 m of 456);
- level 19 (box 0.5 cell): the layer's 1/32 grid needs a box of 12 spacings (0.375 cell), so the 1/8 grid's slope margin leaves 91 m of 117.

## What Changes
- `ErosionLayer::cap_hull` (the pin's interpolant over any box `TIGHT_BOX_CELLS` takes, the least and greatest centre of the cells it meets and the cells beyond them); the pinned term uses it where `cap_stencil` (at most 2 x 2 cells, for the squares) refused.
- `TIGHT_BOX_CELLS` 3 -> 4; the layer's and the base's grids take up to 24 spacings (were 12) and gain a 1/4 grid.
- `bound_read --replay BUNDLE,...` (the owner's bundles over the bench regions); tier A tests for the hull and the caps of 0.35 to 1.27 cells.
- GEN-203 modified (the limits); TEST-184 modified (the replay bar).

## Impact
- Specs: GEN-203, TEST-184 modified; GEN-102, GEN-187 and LOD-012 read as before (the ranges nest with the cap and lie inside the earlier ones).
- Code: `crates/generators/src/{erosion_layer,erosion,terrain}.rs`, `crates/generators/tests/runtime_layer.rs`, `crates/app/examples/bound_read.rs`.
- Replays: frame-5545 and frame-10584 plan with 0 capped leaves and 0 tiles too steep to morph (from 69 / 71 and 461 / 286); the least room left on the replays 0.69 and 0.87 of the limit (1 is none).
- Bench, 100 poses 2 m to 1 km above the ground with a capped leaf: alpine 3 %, hills 0 %, piedmont 2 %, coast 0 % (from 19 / 0 / 8 / 0 % with E4); 0 of 3,573,600 points of caps outside the bound at levels 13 to 22.
