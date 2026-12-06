## ADDED Requirements

### Requirement: STRM-089 The fill plane is the channel record's fourth plane and the layer adds it back before the bounds are built
The channel record SHALL hold the fill plane (GEN-213) as its fourth plane, and the layer read through a commit SHALL add `fill_m(code)` to each cell of the tile's stored core before the tile's min/max pyramid is built, where the commit names the tile's channels.

Verify: A
Status: active
Source: Owner 2026-12-06 (ADR 0135: guards 2 and 3), STRM-083, STRM-088, GEN-203, GEN-205, GEN-213
Detail:
- payload codec 2, channels version 2: the three planes of STRM-088 and then the fill plane, `tile x tile` u16 little-endian, each row as its first value and the wrapping differences along the row, in the same brotli stream; a record of codec 1 is refused naming both codecs, and every commit made before reads `stale` (`REGION_FRONT_VERSION` 3);
- the surface is `B + L + fill`: the layer's cell is the f32 stored core plus the f32 of `fill_m(code)`, and a commit that names no channels for a tile reads `B + L` as before; the range check of the layer (the change's limit of 8,191.75 m) applies to the filled tile;
- guard 2: GEN-203's tight height bounds come from the pyramid, so they hold the added-back surface; guard 3: the smoothed read (GEN-205), the water halo and the field's height read the filled cells, the halo's weights depend on the lakes alone and do not move, and a lake's cells, its ring and the cell beside it have fill 0 (GEN-213), so the bed read from a stencil of those cells is as without the fill; a point at the shore whose 4 x 4 stencil reaches a pit two cells out has its slope bent by it and stays between the unfilled cells it is read between.

#### Scenario: Added back
- **WHEN** a tile of a commit with channels is read through the layer
- **THEN** every cell is the stored core plus the fill, and the tile's bounds hold the lowest and the highest of them
