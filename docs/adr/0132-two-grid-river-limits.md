# 0132 Two-grid river limits: B's rivers are off by default
Status: accepted (owner, 2026-11-29)
Date: 2026-11-29
Maintained: 2026-11-29, links: the archived source path (S-Erosion-1 closed).
Source: `docs/archive/S-Erosion-1/e2-two-grid-claims.md` (the claims checked on main, 2026-11-29); ADR 0129 points 2 to 4; SPIKE-108, SPIKE-143, `docs/archive/P3/river-graph/attribution-184w-2026-11-25.md`

## Context
- ADR 0129 keeps B (`region_bake`) as the production chain and records why the multi-scale river graph stopped. It does not record why B's own rivers look poor.
- B routes on the regional grid (814 m, jittered D8 receivers) and burns those routes into the local grid (102 m, 8 local cells a regional cell) as raster trenches of at least one local cell (`k7.rs`, `river.rs`).
- The straight and 45-degree runs come first from K5's regional solve, not from the burn: the flats of the start surface route along the chessboard, and the carve incises those routes (SPIKE-108; attribution-184w: S0 holds the straight trunk valley). The burn draws them again on the 102 m grid. They stay with rivers off, so they are no reason for the off default.
- Two grids fix the widths: on R1h, 97.5 % of H1's channel length is narrower than one local cell (102 m) and none is wider than 300 m (measured 2026-11-29).
- The face-edge refusal is also the solve's: the regional solve runs inside one face with a margin (`region_bake.rs`).

## Decision
1. `bake-region` and `region_bake` take `--rivers on|off`; the default is off. Off burns no H1 channels into K7 and builds no channel graph; K5, K7 erosion, the ocean and `CommitLakes` stay on.
2. No river code is deleted: river planning, rendering and the store (`frame/river.rs`, `render/graph.rs`, `cache/graph_store.rs`, `cache/river_read.rs`, WDEF-012) stay compiled and tested, and `--rivers on` stays covered by tests (ADR 0129 point 3).
3. The two-grid limits are structural, so the off default is not a tuning step:
   - smoothing an 814 m route moves the water 80 to 140 m (0.8 to 1.4 local cells) off the carved trench, so a smooth river needs a corridor re-carve (computed, not measured: L sin(theta / 2) / 4 for a spline through the step midpoints, L = 814 m, theta 45 to 90 degrees);
   - the width floor is one local cell, so sub-cell rivers are drawn as 102 m channels;
   - a baked trench cannot be dried, filled or rerouted by an edit without fighting stored terrain.
4. Rivers can return as a vector layer above finished terrain (`docs/design/rivers-after-erosion.md`), reading the retained rendering and store modules with sub-cell widths; that layer needs its own ADR. ADR 0129 point 4's conditions for restarting procedural river graphs stand.
5. The face-edge limit is not lifted by rivers off: the margin of the regional solve stays inside one face.

## Consequences
- Valleys, ocean and lakes come from erosion and hydrology alone; K5's own straight valleys stay and are fixed at their source (the base's pits and flats), not in the river code.
- `--rivers off` changes the baked heights and the commit's inputs identity (`region_inputs_id`); stores baked with rivers on are stale for an off bake.
- Ground detail and instancing read slope, curvature, sediment depth and drainage-accumulation wetness, not a river ribbon.
- Tests: `--rivers on` stays bit-equal to the earlier bake; `--rivers off` bakes no channel graph and keeps lakes.

## Licences of adopted code or techniques
None.
