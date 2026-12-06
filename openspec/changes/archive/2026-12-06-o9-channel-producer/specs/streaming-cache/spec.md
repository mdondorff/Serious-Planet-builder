## ADDED Requirements

### Requirement: STRM-088 The tile's driver channels are a kind 21 record read through the commit
The channels of an L tile SHALL be one record of kind 21 (`TileChannels`) per tile, filed under the tile's quadtree id, keyed in the L tile's family, and named by the commit beside the tile.

Verify: A
Status: active
Source: ADR 0135 (accepted, owner 2026-12-06), GEN-208, STRM-072, STRM-075, STRM-082
Detail:
- payload: `codec (u8, value 1) | tile (u32 LE) | ratio (u32 LE, local cells to a regional cell) | channels version (u32 LE) | key (16 bytes) |` a brotli stream (quality 5, window 22 bits) of three planes, each row as its first byte and the wrapping differences along the row: the deposit code `tile x tile`, then the area and moisture codes `tile / ratio` squared, without a halo;
- the key is the L tile's key family with the channels' version and the ratio among its parameters, so another code or ratio is another key and never a mix; a change of a code's scale bumps the version;
- the commit names the records on optional `channels <face> <ti> <tj> <key>` lines at the same commit version: its id hashes them only when it names any, so a commit baked without keeps its text and its id and reads as before, and a build older than this refuses a commit that names them;
- a record found under another key than the commit names, or damaged, or of another codec, version or tile size, is an error naming what was found and the key; a reader of a tile the commit names no channels for gets none;
- a smooth read of a regional plane within half a regional cell of a tile's edge reads the neighbouring tile's cells (as STRM-072's depth); a fill plane would be another codec.

#### Scenario: Old and new commits
- **WHEN** a commit without channel lines and a commit with them are read
- **THEN** the first reads as before with no channels, the second gives each tile's planes, and a reader made for another spec refuses a record naming both keys
