# Design notes: lake-mask-liquid (S-GroundTex-5 S3)

- The mask threshold is the water pass's (`lake_mask_at(...) < 0.5` discards, REND-065): the material's seabed and the drawn water share one footprint; a scaled `mask (W - h)` would read shallow liquid outside the drawn water.
- The level and mask word come from the water pass's node record (group 0 binding 2, already in the terrain bind group). A first draft put the mask's atlas slot in the material word (bits 16 to 29) and the lake's level in the level slot; that left no free bits, and E5 needs at least 7 (the lead, 2026-12-11).
- The records are written only in a frame with a water pass (`water_frame`); the renderer sets the lake mark only then, so a stale record of an earlier frame is never read.
- `material_liquid` stays as it is: the tier-B node oracle (`probe_material_node`) calls it, and the probe binds no records or atlas. `material_lake` is called only from the fragment paths.
- One WGSL predicate, `water_drawn(mask_word, depth, aux)` (`depth > 0` and the mask wet from 0.5), in the terrain shader's head: the water pass discards by it and `material_lake` gates by it (the lead, 2026-12-11), so the lake term changes no pixel the water pass leaves dry. The term returns `W - h` (positive) or `+0`, as `lake_liquid`.
- The water pass's `depth` is `W - h_morph` interpolated from its vertices; the terrain fragment's is `W - h` from its interpolated height: equal up to the interpolation's rounding.
- GPU check of the lake term: frame 65416's material view (WARP), the lake's ground drawn as seabed under its water; no tier-B oracle.
