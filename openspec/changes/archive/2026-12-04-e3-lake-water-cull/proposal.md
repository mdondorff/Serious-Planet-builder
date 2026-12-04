## Why
The owner's frame-25415 showed the water of a lake cut along node-aligned edges ("culling too aggressively"), ground below the lake's level showing as sand or dark ground beside it (parking item "lakes cut off at node edges"). The attribution of 2026-12-03 blamed the lake mask's resolution; the masks-off render, the tint experiment, the node and water-node colourings and the plan's node dump of 2026-12-04 show the cause: a water node exists only for a terrain-plan node, and the frustum cut of the node selection raised a tile's volume only to the field's one water level, the sea's (ADR 0053 point 3). A lake stands at its level up to hundreds of metres over its bed (frame-25415: 313 m over the bed, the level 142 m over it), so tiles whose bed lies under the lower edge of the view were cut with the water the view sees. Owner decision 2026-12-04: `E3 = water over masked ground`.

## What Changes
- `HeightField::water_cull_level_at(centre, angular_radius)` (default: `water_cull_level()`) names the level the frustum cut keeps per tile; `tile_volume` reads it. `HeightField::water_cull_key` keys the selection cache by the lakes' identity (the commit and the flood's revision).
- `LakeMaskSource::highest_level_in` (box of cells), `highest_level` (the source's highest lake) and `cull_key`; `LakeCull` turns a cap into the boxes of its face cells; `WaterBounded::with_lakes` and `field_chain_lakes` give the viewer's field the lakes.
- The baked lakes answer per mask tile from a level memo (`CommitLakes`), the regions by their owner (`MultiLakes`), and the live flood by the box of its cells of each lake (`FloodOverlay::highest_level_in`, GEN-204), so a node over a channel dug far from the baked water is kept.
- A cap of 0.01 rad or more takes the source's highest lake level, so the cut level nests in the cap (LOD-012).
- ADR 0134 (proposed) extends the sea-only level of ADR 0053 point 3.
- Tests (TEST-188): tier A (the selection over a deep lake, the dug channel, the nesting), a world test (the viewer's world over a stub lake), tier C (`gpu_water`: a deep lake from above).

## Impact
- Specs: REND-071 and TEST-188 added (the nesting of the level is a scenario of REND-071; LOD-012 is unchanged).
- Code: `crates/generators/src/{height,water,lake_water,lake_flood,chain,stamp}.rs`, `crates/cache/src/lake_read.rs`, `crates/frame/src/lod.rs`, `crates/app/src/{worldfield,multiregion,editscale}.rs`.
- Plans: plans near a lake hold more nodes (the tiles whose bed lies under the view and whose water lies in it); plan text, node counts and the plan hash differ there from before; how many more is not bounded here and is measured in a perf window (the lead's call); a world with no lake plans as before.
- Known limits: a flood's box is tested, not its cells (the cut keeps more, never less); a lake with no baked water in a mask tile and no flood there names no level (such a tile has no lake node either); a read error keeps more: the field names water up to its greatest height for that cap and the error is printed once.
- Performance: the selection asks the cut level once per tile volume (cached with it); `CommitLakes` reads a mask tile once for its level; no measurement (a perf window is the lead's call).

Expected golden changes:
- none: the lit and water goldens draw fields that name no lake level; the plans of the viewer's world change only near a lake

Bound tests:
- none: no golden changes
