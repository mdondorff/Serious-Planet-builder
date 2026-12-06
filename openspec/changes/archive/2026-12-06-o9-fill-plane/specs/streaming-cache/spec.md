## ADDED Requirements

### Requirement: STRM-089 The fill plane is the channel record's fourth plane and the layer adds it back before the bounds are built
The channel record SHALL hold the fill plane (GEN-213) as its fourth plane, and the layer read through a commit SHALL add `fill_m(code)` to each cell of the tile's stored core before the tile's min/max pyramid is built, where the commit names the tile's channels.

Verify: A
Status: active
Source: Owner 2026-12-06 (ADR 0135: guards 2 and 3), STRM-083, STRM-088, GEN-203, GEN-205, GEN-213
Detail:
- payload codec 2, channels version 2: the three planes of STRM-088 and then the fill plane, `tile x tile` u16 little-endian, each row as its first value and the wrapping differences along the row, in the same brotli stream; a record of codec 1 is refused naming both codecs, and every commit made before reads `stale` (`REGION_FRONT_VERSION` 3);
- the surface is `B + L + fill`: the layer's cell is the f32 stored core plus the f32 of `fill_m(code)`, and a commit that names no channels for a tile reads `B + L` as before; the range check of the layer (the change's limit of 8,191.75 m) applies to the filled tile;
- guard 2: GEN-203's tight height bounds come from the pyramid, so they hold the added-back surface; guard 3: the smoothed read (GEN-205), the water halo and the field's height read the filled cells, the halo's weights depend on the lakes alone and do not move, and a lake's water and bowl cells have fill 0 (GEN-213), so a bed read from a stencil of cells that carry none is as without the fill; a point whose 4 x 4 stencil reaches a filled cell has its slope bent by it and stays between the cells it is read between.

#### Scenario: Added back
- **WHEN** a tile of a commit with channels is read through the layer
- **THEN** every cell is the stored core plus the fill, and the tile's bounds hold the lowest and the highest of them

## MODIFIED Requirements

### Requirement: STRM-083 The runtime reads L through a commit and draws one commit at a time
The runtime SHALL read the L tiles of the new chain through the commit their bake wrote, as the surface change `L` plus the fill plane where the commit names the tile's channels (STRM-089), and SHALL swap the drawn commit only when every needed part of the new one is ready.
- A tile the commit does not name is a tile with no land; a named tile the store lacks, a key other than the commit spec's, a damaged record or a change outside the layer's range is an error naming the tile.
- Tiles are decoded once while they stay in a bounded cache; the layer's identity is the commit id.

Verify: A
Status: active
Source: Architect 2026-11-10, A3 section 7.4, CON-22

Detail: - A new commit becomes the drawn one when the tiles the caller needs of it read and its basin tables are in the store; until then the previous commit is drawn, and a frame reads one commit only.

#### Scenario: Swap
- **WHEN** a new commit is offered with a table or a tile not yet in the store, and then complete
- **THEN** the previous commit stays drawn until the new one is complete, and a frame in flight keeps reading the previous commit

### Requirement: STRM-088 The tile's driver channels are a kind 21 record read through the commit
The channels of an L tile SHALL be one record of kind 21 (`TileChannels`) per tile, filed under the tile's quadtree id, keyed in the L tile's family, and named by the commit beside the tile.

Verify: A
Status: active
Source: ADR 0135 (accepted, owner 2026-12-06), GEN-208, STRM-072, STRM-075, STRM-082
Detail:
- payload: `codec (u8, value 2) | tile (u32 LE) | ratio (u32 LE, local cells to a regional cell) | channels version (u32 LE, 2) | key (16 bytes) |` a brotli stream (quality 5, window 22 bits) of the planes, each row as its first value and the wrapping differences along the row: the deposit code `tile x tile`, then the area and moisture codes `tile / ratio` squared, without a halo, then the fill plane (STRM-089); codec 1 (three planes) is refused naming both;
- the key is the L tile's key family with the channels' version and the ratio among its parameters, so another code or ratio is another key and never a mix; a change of a code's scale bumps the version;
- the commit names the records on optional `channels <face> <ti> <tj> <key>` lines at the same commit version: its id hashes them only when it names any, so a commit baked without keeps its text and its id and reads as before, and a build older than this refuses a commit that names them;
- a record found under another key than the commit names, or damaged, or of another codec, version or tile size, is an error naming what was found and the key; a reader of a tile the commit names no channels for gets none;
- a smooth read of a regional plane within half a regional cell of a tile's edge reads the neighbouring tile's cells (as STRM-072's depth); the fill plane is STRM-089's.

#### Scenario: Old and new commits
- **WHEN** a commit without channel lines and a commit with them are read
- **THEN** the first reads as before with no channels, the second gives each tile's planes, and a reader made for another spec refuses a record naming both keys
