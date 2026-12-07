## Why
S-Erosion-9 E3 (the owner's Q6 decision of 2026-12-06: lake levels against fine sills; fix at the source stage). A lake's H1 level is the coarse spill of its basin; the fine stored surface can drain the water below it. With the bed of GEN-214 such a lake floods every cell under the H1 level joined to its zone: explorer's taper-40 bench (E2, PR 1888) gave the coast lake 8688821553475663783 an H1 level of 3.39 m against a fine sill to the sea of -0.03 m, 2,038,081 wet cells (22 % of the region box), 8,721 wet cells beside the sea at another level and 8,777 dry rim cells 3.42 m under its level (one seam counted twice). Attribution: `lanes/digest/sprints/S-Erosion-9/e3-coast-attribution.md`.

## What Changes
- GEN-219 (new): a lake's effective level is its H1 level capped by the minimax sill, over the pre-floor stored surface of the cell set, to the sea or to a lower lake's water; a lake with no water holding against the drain is dropped (stored dry, its zone ordinary ground); lakes in ascending level, so pairs joined below both levels stand at the lower and a sill above the lower lake caps the upper.
- GEN-214 (modified): the bed floods to the effective level; the spill guard is gone (the sill bounds the flood; the floors keep the H1 spill cell's exemption, and the bench records the 208 dry cells beside the water in the spill squares, 37 under the level, no square-shaped feature); the pair bullet says the step at a corridor between two lakes is removed.
- GEN-206, GEN-209 (modified): the effective level in the rim floor, the version 5, the stage order; TEST-183, TEST-199, TEST-203 (modified): the spill cell read as TEST-211 says, the census's own spill guard named, the bed function's optional guard named.
- The mask leaves the seeds the level stage excluded dry (`lake_mask_beds` takes the cells); K7 reports its fixed (channel) core cells (`K7Result::channel`) and the refloor leaves them alone.
- The writer (`bake_l`): K7 on every tile, then the level stage, the floors of pass one re-applied for the effective levels (from K7's `raised`; the sea floor for a dropped lake's zone), the beds, the basin tables with the effective levels, the masks. `RIM_FLOORS_VERSION` 5: stores made before are refused.
- TEST-209 (the function on grids), TEST-210 (the baked fixture), TEST-211 (the spill cell of a compact id: `spill_cell`, shared by the writer's floors and the censuses; the numerics review's tracked item, `bake/mod.rs:228`).
- `lake_rims` and `lake_holes` read the spill cell with `spill_cell` (`rim_lakes`, `rim_floor`, `sea_floor` take the H1 cells of a face).

## Impact
- Specs: generator-pipeline (GEN-219, GEN-214), testing (TEST-209, TEST-210, TEST-211). Code: `crates/generators/src/bake/lake_level.rs` (new), `crates/cache/src/l_writer.rs`, `lake_rims.rs`, `lake_holes.rs`, `layer_l.rs`, `crates/generators/src/bake/lakes.rs` (`spill_cell`).
- Stores baked before are stale (`RIM_FLOORS_VERSION` 5): every region commit is re-baked. Explorer's E2 (K5's taper, PR 1888) merges once the combined bench passes the rim census with this change.
- Bench (taper 40, rivers off, seed 14): coast rim cells under their level 8,777 -> 0, wet cells beside the sea at another level 8,721 -> 0, wet cells beside another lake's water more than 0.25 m apart in level 1,864 -> 146; 22 of 44 coast lakes lowered, none dropped; alpine, hills and piedmont: no lake lowered, their censuses equal the earlier ones.
- Expected golden changes: none.
- Not in this change: the frame cost of nothing (no render change); the stitch of beds across commit edges (GEN-218, E5).
