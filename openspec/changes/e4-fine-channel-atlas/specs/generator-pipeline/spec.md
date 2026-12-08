## MODIFIED Requirements

### Requirement: GEN-126 The channel block of a compact tile
A compact tile SHALL carry a channel block of 81 words after its driver block, one word per texel of the 9 x 9 grid: bits 0-7 the fill depth code (GEN-213), bits 8-15 the erosion depth code, every other bit zero; a code is `round(255 sqrt(depth / 64 m))` and the neutral word 0. A field that reads baked channels SHALL give both depths per texel and the builder write them; a texel without a depth or with a failed read SHALL be 0, and a slot read back with a reserved bit set SHALL be refused. At levels 10 and coarser each texel of the two depths, and of the soil code that holds the deposit (GEN-119), SHALL be the mean of the plane's values over the texel's footprint (the tile's edge over 8), taken at at 8 x 8 points, the centres of an equal split of it; at finer levels the texel is the plane's value at its lattice point as before, and levels 11 to 13 also have the atlas (STRM-090). `CHANNEL_BLOCK_VERSION` (2) and the depth scale SHALL enter the channel identity of a field's climate version word (GEN-119).

Verify: A, C
Status: active
Source: planner inbox #67 (owner, 2026-11-05, ADR 0101, STRM-076 (retired)), GEN-119, GEN-120 (retired), GEN-213

#### Scenario: The channel block
- **WHEN** a compact tile is built over a field that gives fill and erosion depths, over a field without channels, over fields wrapping one, with a failed read at a texel, and its slot is rebuilt from its bytes
- **THEN** each texel holds the square-root codes of its depths with every other bit zero, the field without channels has the zero block, every wrapper forwards the depths, a texel without a depth is 0, the slot round-trips and a set reserved bit is refused, and the keys with channels differ from those without

#### Scenario: The shader reads the block
- **WHEN** a tile holds a uniform channel block and the fill and erosion views are drawn, and a tile holds the neutral block
- **THEN** each view is the CPU mirror's false colour of the decoded depth within 0.003, and the neutral block shows 0 m
