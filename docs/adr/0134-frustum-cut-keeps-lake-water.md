# 0134 The frustum cut keeps the water of lakes, not only the sea's
Status: proposed (crusader, 2026-12-04; the lead accepts it as a renderer culling rule that is easy to reverse)
Date: 2026-12-04
Source: ADR 0053 point 3 (the sea's level of the frustum cut; the rule lives in ATMO-016); the owner's frame-25415 ("culling too aggressively") and the parking item "lakes cut off at node edges"; the lead, 2026-12-04 (the design, four points); the challenge of 2026-12-04 (`lanes/digest/review/2026-12-04-challenge-adr-0134.md`); S-Erosion-7 E3

## Context
- A water node exists only for a terrain-plan node; a node the frustum cut drops has no water.
- ADR 0053 point 3 raises a tile's cull volume to the field's one water level, the sea's, so a camera low over the sea keeps the water above a seabed it does not see.
- A lake's water stands at the lake's level, up to hundreds of metres over its bed. Frame-25415 is 313 m over a lake bed with the level 142 m over it; the nodes whose bed lies under the lower screen edge were cut, though their water is in view.
- The result is whole nodes without water: ground below the level shows as sand or dark ground along straight, node-aligned edges (renders with the lake masks off, with the water pass coloured by node, and the plan's nodes, 2026-12-04).

## Options
1. One level for every tile, the highest lake of the world: one high lake raises the cut volume of every tile in the world, so far-off tiles are kept, drawn and requested.
2. A water selection of its own, apart from the terrain plan: a second selection with its own cache, and a water node that no terrain node carries (against the plan's shape, CON-03).
3. A level per tile from the lakes near the tile (chosen): the extra nodes are those a lake's water needs, near the lake.

## Decision
1. The frustum cut keeps a water level per tile: the sea's level, and the levels of the lakes with water near the tile (REND-071). The volume of a tile whose terrain lies below it reaches up to it, for the frustum test only.
2. The level nests in the tile's cap (LOD-012); a cap too wide to look up names the highest lake of the lake source.
3. The lakes answer per tile; the live flood of GEN-204 is included.
4. The node selection's cache is keyed by the lakes' identity; a change of the flood drops the cached volumes and makes the residency set again, and nothing else; a lake source that cannot be read keeps more water, never less.

## Consequences
- ADR 0053 point 3 is extended: the sea's level is the floor of the per-tile level.
- Plans near a lake hold more nodes (the tiles whose bed lies under the view and whose water lies in it); plan text, node counts and the plan hash differ there from before, so replay and perf baselines taken before and after are not comparable near lakes. A world with no lake plans as before.
- Reversal: the per-tile level back to the field's one level; no stored data changes.
- Tests: REND-071, TEST-188.

## Licences of adopted code or techniques
None.
