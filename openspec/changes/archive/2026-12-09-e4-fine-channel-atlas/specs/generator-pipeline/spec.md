## MODIFIED Requirements

### Requirement: GEN-126 The channel block of a compact tile
A compact tile SHALL carry a channel block of 81 words after its driver block, one word per texel of the 9 x 9 grid: bits 0-7 the fill depth code (GEN-213), bits 8-15 the erosion depth code, every other bit zero; a code is `round(255 sqrt(depth / 64 m))` and the neutral word 0. A field that reads baked channels SHALL give both depths per texel and the builder write them; a texel without a depth or with a failed read SHALL be 0, and a slot read back with a reserved bit set SHALL be refused. `CHANNEL_BLOCK_VERSION` and the depth scale SHALL enter the channel identity of a field's climate version word (GEN-119).

Verify: A, C
Status: active
Source: planner inbox #67 (owner, 2026-11-05, ADR 0101, STRM-076 (retired)), GEN-119, GEN-120 (retired), GEN-213; lead 2026-12-08 (S-GroundTex-2 E4), STRM-090
Detail:
- at levels 10 and coarser (`BOX_MAX_LEVEL`) each texel of the two depths, and of the soil code that holds the deposit (GEN-119), is the mean of the plane's values over the texel's footprint (the tile's edge over 8), taken at 8 x 8 points, the centres of an equal split of the footprint (`BOX_POINTS`); at finer levels the texel is the plane's value at its lattice point;
- the mean is of the present values in a fixed order; a texel with none has none; a footprint that leaves the face (a texel on a face edge) is its lattice point alone, so two faces share the border texel;
- `CHANNEL_BLOCK_VERSION` is 2, and `BOX_MAX_LEVEL` and `BOX_POINTS` enter the channel identity with it (ADR 0108: `BOX_MAX_LEVEL` 10 is the parent of the coarsest atlas level on the alpine commit, 82.4 m cells and 98,304 cells a face edge, source SPIKE-156 section 11);
- the node of the coarsest atlas level carries its parent's block texels (STRM-090), so it ends its morph band on what the parent shows, within the half step of the atlas code.

#### Scenario: The channel block
- **WHEN** a compact tile is built over a field that gives fill and erosion depths, over a field without channels, over fields wrapping one, with a failed read at a texel, and its slot is rebuilt from its bytes
- **THEN** each texel holds the square-root codes of its depths with every other bit zero, the field without channels has the zero block, every wrapper forwards the depths, a texel without a depth is 0, the slot round-trips and a set reserved bit is refused, and the keys with channels differ from those without

#### Scenario: The shader reads the block
- **WHEN** a tile holds a uniform channel block and the fill and erosion views are drawn, and a tile holds the neutral block
- **THEN** each view is the CPU mirror's false colour of the decoded depth within 0.003, and the neutral block shows 0 m
