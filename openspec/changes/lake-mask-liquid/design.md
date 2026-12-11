# Design notes: lake-mask-liquid (S-GroundTex-5 S3)

- The mask threshold is the water pass's (it discards below 0.5, REND-065): the material's seabed and the drawn water share one footprint; a scaled `mask (W - h)` would read shallow liquid outside the drawn water.
- The level and mask word come from the water pass's node record (group 0 binding 2, already in the terrain bind group). A first draft put the mask's atlas slot in the material word (bits 16 to 29) and the lake's level in the level slot; that left no free bits, and E5 needs at least 7 (the lead, 2026-12-11).
- The records are written only in a frame with a water pass (`water_frame`); the renderer sets the lake mark only then, on every lake node, so a stale record of an earlier frame is never read.
- A lake node whose mask has no atlas slot (or has no mask) is drawn by the water pass wherever it is below its level; its cover is 1 (`lake_cover`), so its material reads the lake there too (numerics review: marking only masked nodes left a node-shaped step against a masked neighbour).
- One predicate in the terrain shader's head, `water_wet(depth, cover)` (`depth > 0`, cover from 0.5): the water pass discards by `water_drawn` = `water_wet(depth, lake_cover(mask, aux))`, and `material_lake_depth` gates by `water_wet` (the lead, 2026-12-11), so the lake term changes no pixel the water pass leaves dry. The term returns `W - h` (positive) or `+0`, as `lake_liquid`.
- `material_lake` returns at once on an unmarked node: no record load or atlas read on the ground away from lakes.
- The water pass's `depth` is `W - h_morph` interpolated from its vertices; the terrain fragment's is `W - h` from its interpolated height: equal up to the interpolation's rounding.
- GPU checks: the arithmetic (`material_lake_depth`) at tier B through `probe_material_node` (a level and a cover per case, bit-exact against `lake_liquid`); the record and atlas read, which the probe does not bind, at tier C (`gpu_water`: the stripes with the material on); frame 65416's material view (WARP) for the look.
- `material_liquid` stays as it is; `material_lake` is called only from the fragment paths.
