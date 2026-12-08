## Context
Working notes with the code map: `C:/DEV/SeriousPlanetData/lanes/digest/sprints/S-GroundTex-2/e4-design-notes-crusader.md`. The lead decided (2026-12-08): keep the box-averaged block at levels 10 and coarser with the `CHANNEL_BLOCK_VERSION` bump, and add the 16-cell atlas mip blended by the morph factor (the form spikes measured to pass). The parent's 5 x 5 block carried by the child is the alternative if the mip is worse to build.

## Decisions
1. One Rgba8Unorm atlas, a slot a node at levels 11 to 13: `n + 2` squared texels of the plane's cells (border one cell) and, at the coarsest atlas level (11), 5 x 5 texels of the parent's block quadrant. A slot is 50 x 55 texels. The shader reads it with `textureLoad` of four cell centres, each decoded to metres, mixed in metres: no sampler, so the plane's own bilinear read (STRM-075) is reproduced and the sqrt code does not make the hardware filter mix codes.
2. The slot word lives in lane y of the tile reference (`tile_refs[node].y`, already fragment-visible, written each frame, free): no new storage buffer (VIEW-001's count of five stays).
3. Codes: the deposit is the stored u8 code (no loss), the fill and the erosion depth are sqrt codes over 256 m and 1,024 m (the block's 64 m cap would clamp them; the spike's erosion spread is 685 m). Each plane is held to the half step of its code, tested.
4. The CPU side: a public per-tile accessor on `CommitChannels` for the cells of a tile plane (the cell structure is private today), the atlas pixels built per node from it and cached per tile in a byte-bounded LRU; the plan carries slots and pixels (the river coverage's pattern, REND-059 to REND-064).
5. The blocks at levels 10 and coarser: each texel of the depths and the soil code is the mean over its footprint (8 x 8 points), `CHANNEL_BLOCK_VERSION` 2, which re-keys the meshes of fields that read channels through the channel word.
6. The shader: `tile_channels` and `tile_drivers` read the atlas for a node with a slot word (levels 11 to 13) and the block otherwise; at level 11 `mix(fine, the parent's block quadrant, in.morph)`. The fragment reads `in.morph` (the vertex's factor with the edge masks), which `fs_lit_view` has not read so far.

## Earth-specific values (ADR 0108 point 4)
| Value | Default | Unit | Source | Held by |
|---|---|---|---|---|
| `FILL_MAX_M` | 256 | m | the alpine commit's fill (spike steps up to 67 m); a scale of the code | the atlas format, STRM-090 |
| `EROSION_MAX_M` | 1,024 | m | the alpine commit's erosion spread of 685 m | the atlas format, STRM-090 |

## Risks
- The atlas's byte budget is an estimate (11 kB a slot) and the node counts of a view are not measured: this sprint measures no cost (lead); `ATLAS_SLOTS` is a named constant with the overflow rule of the river atlas.
- The shader reads the atlas in the lit fragment stage: the fragment's sampled-texture count (river coverage, the atmosphere's LUTs, now the atlas) stays under wgpu's default of 16.
- The form of the 10/11 step was decided by measurement on the real alpine commit: a mip of 16 boxes across the tile (my first reading of SPIKE-156's "16-cell mip", which means a box of 16 cells) gave a blended deposit step of 0.370 of the spread (the bound is 0.15; spikes' ideal box mean gave 0.125), so the child carries the parent's 5 x 5 block quadrant instead (the alternative the lead allowed): at the end of its band it shows exactly what its parent shows.
- A probe layout: `ground_probe` declares bindings 0, 8 and 9 only; the probe gains the atlas binding.
