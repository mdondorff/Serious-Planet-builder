## ADDED Requirements

### Requirement: STRM-090 The fine channels of levels 11 to 13 are read from an atlas of the plane's own cells
A node at level 11 to 13 of a view with channels (VIEW-066) SHALL carry the plane's own cells of the deposit, the fill and the erosion depth (STRM-075) in a slot of one Rgba8Unorm atlas, with a one-cell border; a level-11 node SHALL also carry the plane's 16-cell box means. The slot word SHALL be in lane y of the node's tile reference. The fragment SHALL read the cells with the plane's own bilinear rule, each code decoded to metres before the mix, and at level 11 SHALL show `mix(fine read, 16-cell read, morph factor)`.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E4, orders #217 and #222), owner 2026-12-08 (S-GroundTex-1: one atlas, the block box-averaged at levels 10 and coarser), SPIKE-156 section 11, STRM-075, GEN-126, REND-074
Detail:
- a slot holds the image of `n + 2` by `n + 2` texels, `n` the node's cells of the plane on one tile edge (the bench: 48, 24 and 12 at levels 11, 12 and 13), texel `(i + 1, j + 1)` the plane's cell `(i, j)` of the tile and the border the neighbouring cells (clamped to the face as STRM-075 reads), plus at level 11 an image of 18 by 18 texels of the 16-cell box means: each the mean in metres of the plane's cells over the box (`n / 16` cells a side, `n` a multiple of 16 at level 11 by the level's cell count, else the slot is refused);
- the codes: R the stored deposit code (`round(12 sqrt(m))`, no loss), G the fill and B the erosion depth as `round(255 sqrt(d / D_MAX))` with `FILL_MAX_M` 256 m and `EROSION_MAX_M` 1,024 m (the block's 64 m cap is not the atlas's), A 255 for a cell with a value and 0 for a texel outside the commit's cells; a metre value is the decode of its code, and the atlas holds each plane to the half step of its code: deposit 0, fill at most 1.0 m at 64 m and 0.5 m at 16 m, erosion at most 2.0 m at 64 m;
- the plane's own bilinear read is the shader's: four `textureLoad` of the cell centres, each decoded, mixed in metres (no hardware filter), so the read at a cell centre is the cell's decoded value and between centres the plane's mix;
- the slot word: bit 31 set when the node has a slot, bits 0-15 the slot, bits 16-23 `n`, bit 24 the 16-cell image; a node with no word (levels 10 and coarser, 14 and finer, a node whose cells are absent) reads the channel and driver blocks as before;
- the atlas holds `ATLAS_SLOTS` slots of 50 by 68 texels (13.6 kB each, estimated: the node counts of a view are to be measured); the plan carries each node's slot and, for a slot to write this frame, its pixels, so the renderer executes the plan and decides nothing (CON-03); the nearest nodes keep their slots when the atlas overflows and the plan's stats count the dropped ones; the pixels are built on the CPU from the reader and cached per tile in a byte-bounded LRU by tile (REND-064's form);
- the handover (the owner's bound, S-GroundTex-2 E4): the deposit's step at the level 10/11 handover after the morph blend (the child at the end of its band shows the 16-cell read, level 10 shows its box-averaged block, GEN-126) is at most 0.15 of the plane's p5-p95 spread at p95 on the alpine commit (SPIKE-156: deposit 0.125, fill 0.053, erosion depth 0.033), and at the 13/14 handover (the exact read against level 14's block) at most 0.15 at p95 (SPIKE-156: at most 0.10); levels 11 to 13 among themselves have no step (the same cells);
- no new fragment storage buffer (VIEW-001's count is unchanged): the atlas is a texture read with `textureLoad`.

#### Scenario: The atlas holds the plane's cells
- **WHEN** the slot of a level-12 node is built from a stored commit and read at the centre of each of its cells
- **THEN** each channel is the plane's value at that centre within the half step of its code, and the border cells are the neighbours'

#### Scenario: The handover
- **WHEN** a level-11 node at the end of its morph band is read beside its parent's block
- **THEN** the deposit differs by at most 0.15 of the plane's p5-p95 spread at p95 over the edge points
