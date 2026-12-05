## ADDED Requirements

### Requirement: STRM-088 The tile's driver channels are a kind 21 record read through the commit
The channels of an L tile SHALL be one record of kind 21 (`TileChannels`) per tile, filed under the tile's quadtree id, keyed in the L tile's family, and named by the commit beside the tile.

Verify: A
Status: active
Source: ADR 0135, GEN-208, STRM-072, STRM-082
Detail:
- payload: `codec (u8, value 1) | tile (u32 LE) | ratio (u32 LE, local cells to a regional cell) | channels version (u32 LE) | key (16 bytes) |` a brotli stream (quality 5, window 22 bits) of three planes, each row as its first byte and the wrapping differences along the row: the deposit code `tile x tile`, then the area and moisture codes `tile / ratio` squared;
- the key is the L tile's key family with the channels' version and the ratio among its parameters, so another code or ratio is another key and never a mix;
- the commit names the records on `channels <face> <ti> <tj> <key>` lines; its id hashes them only when it names any, so a commit baked without keeps its text and its id and reads as before;
- a record found under another key than the commit names is an error naming both keys;
- a reader of a tile the commit names no channels for gets none.

#### Scenario: Old and new commits
- **WHEN** a commit without channel lines and a commit with them are read
- **THEN** the first reads as before with no channels, the second gives each tile's planes, and a reader made for another spec refuses a record naming both keys
