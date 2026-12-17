# 0144 Local relief after the bake: driver-keyed recipes, unpinned on land, band-limited tiles
Status: accepted (owner, 2026-12-17; S-Erosion-10 D1)
Date: 2026-12-17
Source: SPIKE-166 (`spikes/local-relief/results/results.md`, rounds 1 and 2, #2058, #2061); owner decisions D1-D8 of 2026-12-17 (`lanes/digest/review/2026-12-17-e3-port-questions.md`); challenge review `lanes/digest/review/2026-12-17-challenge-adr-0144.md`; ADR 0098, ADR 0122, ADR 0133, ADR 0138

## Context
- The crease band kept by ADR 0098 point 2 (about 12-200 m) draws the "wormy" relief on land (SPIKE-166 attribution): one crease form over several octaves, chosen by elevation alone.
- SPIKE-166 replaced it on land with relief chosen per point from text recipes: worms gone, no cut under a lake level, GPU twin within CON-14's height bound. Relief chosen by the drawn material formed a cycle (material follows the final slope), so it is chosen from the stage's drivers.
- ADR 0122 point 1's pin draws the layer's cell grid as amplitude (cell-phase modulation well above the unpinned floor). ADR 0133 point 2 already lifted exact centres away from water. Routing, lakes and the live flood (GEN-204) read the stored `B + L`, not the drawn ground.
- Sampling every octave at every vertex misses the tile-generation gate. Coarse tiles alias the short octaves anyway. Unpinned and band-limited, the prototype meets the gate (quiet run, 2026-12-17).
- CON-07: CPU systems (collision, picking, placement) read the field; picking marches `height(dir)`. The frame's water plan reads a tile's lowest drawn vertex, a presentation read.

## Options
- Pin: (a) keep the bilinear pin: the grid pattern stays. (b) a local pin: weaker pattern, more machinery, slower. (c) unpinned, water held by a level rule: no pattern, least machinery, fastest. Chosen: c.
- Tiles: (a) band-limited by level. (b) the full field at every level: misses the gate. (c) a raised gate: worse streaming lag. (d) relief generated on the GPU: CON-28 conflict once collision reads it. Chosen: a.

## Decision
1. Where the erosion layer is read, on land, the crease band of ADR 0098 point 2 is replaced by local relief, a sum of recipes. Land is where the ground without relief stands above the body's sea level. Under the sea, and on a body without a sea level, ADR 0098 and ADR 0122 stand unchanged.
2. A recipe's weight is a product of driver responses: per point, the pre-relief slope and curvature; per driver node, height over the sea level, climate, rock hardness and channel state. The drawn surface material is never an input. Weights are sharpened and normalised; a fallback recipe takes the rest.
3. Driver nodes sit on a fixed lattice of the layer's cells and are read through a smooth, noise-displaced kernel, so no answer depends on residency (CON-29, CON-30) and the lattice draws no axis form. The nodes' reach is declared, and an edit's invalidation footprint widens by it (CON-29).
4. Recipes are world data. Their text, and any stamp pack's content hash, enter the field's key (CON-05); no process-global state selects them. Every term's range, over any cap or part the bounds use, holds 0.
5. The relief is not pinned to the stored samples (amends ADR 0122 point 1 and ADR 0133 point 1 for this term). The stored `B + L` stays the routing and lake surface.
6. At every water level (a baked lake's level near its bowl, and the sea level on the coast), the relief is scaled by a smooth fade of `h_pre - level`: 0 at and under the level, full above a height band. `h_pre` is the ground without relief. The band is wide enough that the relief never draws ground under the level where `h_pre` stands above it; a floor at the level remains only as a tested safety net. Bowls show no lift, rims and coasts no cut, shores no step.
7. On a river line's trench, the relief is 0 with ADR 0122 point 2's fade.
8. A tile holds the relief filtered to its vertex spacing, with no step between levels. At full morph, a tile draws its parent's surface, and vertices shared across a level edge are equal. Levels fine enough to hold every term equal `height(dir)`. The filtered tile is presentation of the field, with a declared deviation bound (CON-14): CPU systems that need the field read `height(dir)`, never tile vertices.
9. The CPU is canonical (CON-28). Relief, driver lattice and stamp tiling cross cube-face edges without a step and without a calm band (variance kept). The GPU twin evaluates the same compiled plan as a test oracle; it builds no tile.

## Consequences
- The bakes and stores do not change; every land tile over the layer re-keys; lit goldens move as a declared change.
- GEN-109, GEN-187, GEN-203 and GEN-205 (the coast's wet test) change for the unpinned land term; new requirements state the driver interface, the shore fade, the filtered tile and its deviation bound.
- To test: bowl lift 0, cut under a water level 0, safety-net binds counted; morph and level-edge continuity; cube-edge continuity and variance on the CPU and the twin; precision far from the origin (CON-11, CON-13); cap bounds hold for filtered tiles; tile generation reported by level.
- The morph invariant of point 8 has a cost in time or memory; the gate counts it.
- A placement layer (outcrops, dunes with crests, heightmap stamps) can read the same driver nodes.

## Licences of adopted code or techniques
- Hex-tiled stamp blending with a variance-preserving blend follows a published technique (Heitz and Neyret 2018, by-example noise with a histogram-preserving blend). No source is copied; the port checks the spike's code for borrowed source before it merges.
