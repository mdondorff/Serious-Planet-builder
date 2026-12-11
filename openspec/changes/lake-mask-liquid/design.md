# Design notes: lake-mask-liquid (S-GroundTex-5 S3)

- The mask threshold is the water pass's (`lake_mask_at(...) < 0.5` discards, REND-065): the material's seabed and the drawn water share one footprint; a scaled `mask (W - h)` would read shallow liquid outside the drawn water.
- The level and mask word come from the water pass's node record (group 0 binding 2, already in the terrain bind group). A first draft put the mask's atlas slot in the material word (bits 16 to 29) and the lake's level in the level slot; that left no free bits, and E5 needs at least 7 (the lead, 2026-12-11).
- The records are written only in a frame with a water pass (`water_frame`); the renderer sets the lake mark only then, so a stale record of an earlier frame is never read.
- `material_liquid` stays as it is: the tier-B node oracle (`probe_material_node`) calls it, and the probe binds no records or atlas. `material_lake` is called only from the fragment paths.
- The record's level is the plan's `level_m` as written (no `+ 0.0`): a zero depth may be -0 on the GPU; the CPU twin returns +0. The values compare equal.
- GPU check of the lake term: frame 65416's material view (WARP), the lake's ground drawn as seabed under its water; no tier-B oracle.
