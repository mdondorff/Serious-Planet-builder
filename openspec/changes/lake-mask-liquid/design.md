# Design notes: lake-mask-liquid (S-GroundTex-5 S3)

- The mask threshold is the water pass's (`lake_mask_at(...) < 0.5` discards, REND-065): the material's seabed and the drawn water share one footprint; a scaled `mask (W - h)` would read shallow liquid outside the drawn water.
- The atlas slot goes into the tile reference's material word (lane w) because the terrain pass binds no water node records; `river_layers` holds the rivers' words only. 14 bits hold every slot (RIVER_SLOTS 2048).
- The mask's size is `CELLS + 1` (`lake_mask_words` drops any other), so the word needs no size field.
- `material_liquid` stays as it is: the tier-B node oracle (`probe_material_node`) calls it, and the probe binds no coverage atlas. `material_lake` is called only from the fragment paths.
- A frame without a water pass (`water_frame` false) uploads no masks; its lake words keep 0x3fff and read the fill, as before S3.
- GPU check of the lake term: frame 65416's material view (WARP), the lake's ground drawn as seabed under its water; no tier-B oracle (the probe would need the atlas bound).
