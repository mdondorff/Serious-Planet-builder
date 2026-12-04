# 0134 The frustum cut keeps the water of lakes, not only the sea's
Status: proposed (crusader, 2026-12-04; the lead accepts it as a renderer culling rule that is easy to reverse, 2026-12-04)
Date: 2026-12-04
Source: ADR 0053 point 3 (now the sentence on the water level in ATMO-016); the owner's frame-25415 ("culling too aggressively") and the parking item "lakes cut off at node edges"; the lead, 2026-12-04 (the design, four points); S-Erosion-7 E3

## Context
- A water node exists only for a terrain-plan node (`WaterNode.node` indexes the plan); a node the frustum cut drops has no water.
- ADR 0053 point 3 raises a tile's cull volume to the field's one water level, the sea's, so a camera low over the sea keeps the water above a seabed it does not see.
- A lake's water stands at the lake's level, up to hundreds of metres over its bed. Frame-25415 is 313 m over a lake bed with the level 142 m over it; the nodes whose bed lies under the lower screen edge were cut, though their water is in view.
- The result is whole nodes without water: ground below the level shows as sand or as dark ground along straight, node-aligned edges (renders with the lake masks off, with the water pass coloured by node, and the plan's nodes, 2026-12-04).

## Decision
1. A field names the water level the frustum cut keeps per tile: `HeightField::water_cull_level_at(centre, angular_radius)`, by default `water_cull_level()`. The volume of a tile whose terrain lies below that level reaches up to it, for the frustum test only.
2. The viewer's world names the highest of the sea's level and the levels of the lakes that have water within the cap (`LakeMaskSource::highest_level_in`, `LakeCull`). A cap of 0.05 rad or more takes the highest level of any lake of the source, so the level nests with the cap (LOD-012).
3. The baked lakes answer per mask tile from a memo read once; the live flood (GEN-204) answers from the box of its cells of each lake, so a node over a channel dug far from the baked water is kept.
4. The selection cache is keyed by the lakes' identity (`HeightField::water_cull_key`: the commit's id and the live flood's revision), so its tile volumes are dropped when the flooded cells change. A read error keeps more (water up to the field's greatest height for that cap).

## Consequences
- ADR 0053 point 3 stands for the sea; its single level is the floor of the per-tile level.
- A flooded edit that changes the flooded cells drops the cached volumes of the selection once.
- A camera over a lake plans a few more nodes (the tiles whose bed lies under the view and whose water lies in it); a field with no lake plans as before.
- Reversal: `water_cull_level_at` back to the default; no stored data changes.
- Tests: REND-071, TEST-188 (a deep lake under a camera looking down: every pixel that sees the water is in a selected tile; the levels nest; a dug channel far from the baked water is kept).

## Licences of adopted code or techniques
None.
