## MODIFIED Requirements

### Requirement: STRM-065 The erosion layer is a separate store beside the bake
The erosion layer SHALL be stored as its own store beside the global bake (`global16384`), which it SHALL NOT rewrite. It SHALL hold these records:
- each tile's local change `L` with its lake mask (kind 13, STRM-082);
- each tile's driver channels, the fill plane included (kind 21, STRM-088, STRM-089);
- the basin tables, the channel graph and the commit record (STRM-082, STRM-084).

Verify: A
Status: active
Source: ADR 0088 points 4 and 7, M9 draft decision 7 (owner: a separate layer first), ADR 0088/0089 accepted 2026-11-01; SPIKE-61 (tile changes about 7-10 GB); record kind 12 (the face change) approved by the owner 2026-11-03 as temporary working data, retired with the legacy chain (ADR 0135)

Detail: The pass-1 face records (kind 12), the drainage area and depth channels (kinds 14 and 15), the fill depth (kind 17) and the scratch heights (kind 18) of the legacy chain are retired (ADR 0135); their numbers are never reused, and no build reads them; a compaction judges a record of a retired kind by the world's bake versions as before (STRM-013). The store SHALL be keyed by the bake's stage key, the versions of the class-weights and relief channels and the kernels' parameters (ADR 0006); a reader SHALL refuse a record whose key is not the one its commit names, naming both keys. A record kind is never reused once it is retired.

#### Scenario: A killed bake and a foreign record
- **WHEN** a bake is killed before its commit record is written, and a record under another key than the commit names is read
- **THEN** the previous commit stays current (STRM-082) and the record is refused with both keys named (STRM-083)

### Requirement: STRM-072 The layer's channels are stored beside kinds 12 and 13
The drainage area (GEN-110) and the deposited depth (GEN-111) SHALL be stored in the layer's store as record kinds 14 and 15, versioned and keyed, and read through a small API:
- kind 14 (`LayerArea`), one record per cube face filed under the face's root tile: `codec (u8, value 1) | cells (u32 LE, pass 1's cells a face edge) | key (16 bytes) |` a brotli stream (quality 5, window 22 bits) of the face's own cells as area codes (row `j` outer, then `i`), each row as its first byte and the wrapping differences along the row;

Verify: A
Status: deprecated
Source: owner 2026-11-04 (planner inbox #58.3, M9 plan I5a(c)); STRM-065, GEN-110, GEN-111; legacy chain: retires with the one bake path (ADR 0135, proposed), whose channels are GEN-208's and STRM-088's; retired with the legacy chain (ADR 0135, S-Erosion-8 E3, change o9-legacy-removal): the layer's channels of kinds 14 and 15 and `copy_areas`; the tile's channels are STRM-088's kind 21

Detail: - kind 15 (`LayerDepth`), one record per tile filed like kind 13: `codec (u8, value 1) | tile (u32 LE) | key (16 bytes) |` a brotli stream of the deposited plane of the core (codes of GEN-111, a square-root code `round(12 sqrt(m))`, same row coding; the scale and the factor 12 are in the key, `CHANNELS_VERSION` 4); the depth removed is derived by the reader as `max(0, deposited - change)` from the tile's kind 13;
- the keys carry, under tag 17, the channels' version, the scales of the codes and the key parameters of the layer they were made beside (the pass-1 layer's for kind 14, the tile layer's for kind 15), so a channel of another layer is an error naming both keys, never a recompute or a mix;
- a decoder refuses an unknown codec and a stream that does not decode to exactly the expected bytes, and reserves no more than that;
- the pass-1 store is temporary (STRM-065): the areas are copied beside the tiles before it is dropped, and a run over a layer stored before the channels existed computes the missing channels and writes what is stored no second time;
- liveness (STRM-013) is judged like the bake's blocks; a store without the kinds opens and reads as absent;
- the read API (`LayerChannels`) SHALL return, at a direction, the drainage area as log2 of cells (bilinear in codes over the four pass-1 cells around the point) and the deposited depth in metres (bilinear in metres between the cell centres around the point, read across tile borders; `removed_depth_m(deposited, change)` gives the depth removed; the area is not blended across a cube edge, where a catchment is cut at each face's halo), with bounded caches of the decoded faces and tiles; where the store holds no record it returns none.
The size of the channels for a planet SHALL be reported with the run that makes them, not bounded (the one-plane, 1 m form was chosen by the owner on 2026-11-04 at about 0.13 to 0.17 bytes a land cell for the depth, about 4 GB for the planet beside kind 13's 20 GB, 24 GB together; the rest of the persisted format awaits the owner's approval).

#### Scenario: The channels come back as computed
- **WHEN** three tiles are run into stores on 1 and on 8 threads and the six faces' areas are copied from the pass-1 store
- **THEN** the pack bytes are equal on both thread counts, the stored depth of every tile equals the computed one, a tile without a record reads as none, the copy writes nothing the second time, and the stored area equals the pass-1 store's

#### Scenario: Refusal and completion
- **WHEN** a depth is read under another layer's parameters, a record under the right key has its stream cut, and a store holds a tile without its depth
- **THEN** the first is an error naming both keys, the second an error naming the tile, and a run computes the third tile again, stores its depth only (the tile record stays one), and skips it on the next run

#### Scenario: The reader
- **WHEN** the depth is read at the centre of a core cell and the area at the same direction
- **THEN** the depth equals the cell's stored depth within 1 mm and the area is between 0 and 32 in log2 cells (at least one cell)

### Requirement: STRM-073 A store records the field source it was baked from
A bake from the class source (GEN-115) SHALL be another bake than the legacy one:

Verify: A
Status: active
Source: owner 2026-11-04 (planner inbox, change `field-bake-class-source`); STRM-065, ADR 0006

Detail: - the class source's identity (`BakeInputs::id()`, covering the class source's and class list's versions, the lattice size and the class tables) and the seed enter the bake's read set as a query entry (kind 6; its parameters are the identity then the seed, little-endian, its result zero; a read-set entry that is not a node of the definition, STRM-011), so the stage key and every key sourced from it differ from the legacy world's and from another seed's;
- a world that does not ask for the class source keeps every key it had;
- `GlobalWorld::check_source(store, res)` SHALL report `Ok(true)` when the store holds the first block of the bake under this world's key, `Ok(false)` when it holds no block of that tile, and an error naming the expected key, the key found and the source this world samples when it holds the tile under another key (another source, seed or version): refused, never mixed (ADR 0006);
- an offline reader (`generate --prefill-dir | --coupled-run` with `--global-dir`) SHALL build the world from what the store records: `GlobalWorld::for_store` returns the class world when the store holds the class bake, the legacy world when it holds that, refuses a store that holds both unless `--class-source` or `--legacy-source` says which, and refuses a choice the store does not hold and a store that holds neither (another seed, version or resolution), naming the keys;
- a stored result made from a bake (the coupled run, the coarse horizon, the layer) is keyed through a world that carries the bake's source (`LatticeSource::class_source`), so it is never read as the other source's.

#### Scenario: Keys
- **WHEN** the legacy world, the class world and another seed's class world are asked for their stage and block keys
- **THEN** the three differ, the same world asked twice gives the same key, and the legacy world's stage key is the pinned value it has always had

#### Scenario: Stores
- **WHEN** a class store is built on 1 and 4 threads and read with the legacy world and with another seed's class world, and a store with no blocks is read
- **THEN** the packs are equal on both thread counts, the stored block is the class field's, the readers of another source or seed get an error naming both keys, and the empty store reads as absent

#### Scenario: The offline reader
- **WHEN** `for_store` opens a class store, a legacy store, a store of both bakes (without and with a choice), a store for another seed and one of another resolution
- **THEN** it returns the class world, the legacy world, an error naming the two sources, the chosen world, and errors, and the pre-fill after a class bake reads the class store

#### Scenario: The command
- **WHEN** `generate --global-dir --class-source` is run twice and `--verify-global` with and without `--class-source`
- **THEN** the second run writes no block, the verify with it matches every entry, and the verify without it compares nothing

### Requirement: STRM-074 The layer has a manifest
The erosion layer's store directory SHALL hold a manifest, one plain text file (`layer-manifest.txt`), from which a reader rebuilds the keys of the layer's records and bounds its pyramid without options:

Verify: A
Status: deprecated
Source: owner 2026-11-04 (planner inbox, change `layer-manifest`); STRM-065, STRM-066, STRM-072, STRM-073; retired with the legacy chain (ADR 0135, S-Erosion-8 E3, change o9-legacy-removal): the layer manifest file; a commit record names the spec, the tiles and the channels (STRM-083, STRM-088)

Detail: - the first line is `layer-manifest 1`; then one `key value` line each for the seed, the radius, pass 1's and pass 2's cells a face edge, the tile and the halo (both resolved), the versions of the kernels and records (`bake_kernel_version`, `pass2_kernel_version`, `tile_layer_version`, `layer_version`, `channels_version`), the quantisation step of the change, the field source (`legacy`, or `class` and the class source's identity, STRM-073), the pyramid's block size (cells a side of a block of level 0) and the range of the change (`change_min_m`, `change_max_m`; absent while no tile is recorded);
- an `f64` is written as its decimal value then its bits in hex and read back from the bits, so every value round-trips exactly; a manifest that is not of this layout, repeats a key, lacks one or holds one end of the range is an error naming the file and what is wrong (the key, or the line that is not `key value`);
- it is written atomically: a temporary file in the directory, then a rename over the manifest, so a killed run or two runs leave no half manifest (a temporary file of a process killed between the write and the rename may remain and is never read; runs are not locked against each other, so two simultaneous runs can lose a widening: runs of one layer are sequential);
- a run adds to the manifest that is there: the shape, the versions and the source must be equal, else an error naming both texts (another layer's run is never mixed), and the range only widens, so after a planet run it is exactly the range of the layer's tiles;
- a reader compares the versions with its build's (`check_current`): each version that differs, and a quantisation step or a pyramid block size that differs, is named, and a layer of another version, step or block is refused, never read;
- the layer's command (`bake layer`) writes it after each run, over the tiles of the run, and its default pass-2 grid is the production one (98,304 cells a face edge) the viewer expects; `--tile-dir` writes the tile records and the manifest into a chosen directory, such as the field store's own, where the viewer reads the layer when it is given no other.

#### Scenario: The manifest round-trips
- **WHEN** a manifest of the production shape is made for a legacy and for a class world, with and without a range, written as text and parsed
- **THEN** the tile and the halo are resolved (3,072 and 128), the versions are this build's, the pyramid block size is the pyramid's, and every value (including a range that is not a short decimal) comes back equal to the bit

#### Scenario: Runs merge
- **WHEN** three runs with ranges [-100, 50], [-20, 400] and [-30, 40] are merged into one directory
- **THEN** the manifest says [-100, 400] after the second and the third, and the directory holds the manifest and no temporary file

#### Scenario: Another layer is refused
- **WHEN** a run of another pass-2 grid, another pass-2 kernel version or the other field source is merged, and a manifest with another bake kernel version and channels version is checked, and damaged manifests are read
- **THEN** each merge is an error naming both texts and writes nothing, the check names each version that differs, and each damaged manifest is an error naming the file and what is wrong

### Requirement: STRM-075 The reader of the kind 21 channels owns its handles and gives the erosion depth
The reader of the kind 21 channels (a later change, ADR 0135) SHALL own its store and world handles and implement the generators' `ChannelSource`: the drainage area, the deposited depth, the fill depth (GEN-213) and the erosion depth `max(0, deposited - (change + pit))` of `erosion_depth_m` (GEN-208), the change and the pit read from the layer's own decoded tile (shared with the heights; no fill plane counts 0).

Verify: A
Status: planned
Source: planner inbox #65 and #67 (2026-11-05), ground-channels-2b PR 4a, ADR 0135 (the legacy `LayerChannels` reader, STRM-072, is retired with the legacy chain, S-Erosion-8 E3; this requirement is for the reader of kind 21), GEN-208, STRM-088, STRM-089

#### Scenario: The reader
- **WHEN** a reader of the kind 21 channels exists
- **THEN** it reads under the commit's keys, decodes a tile once for workers asking together, and gives the erosion depth as `erosion_depth_m` does

### Requirement: STRM-076 The layer's fill depth is stored beside the other channels
The pit depth of GEN-120 SHALL be stored in the layer's tile store as record kind 17 (`LayerFill`), versioned and keyed like the channels of STRM-072:
- one record per tile filed like kind 13: `codec (u8, value 2) | tile (u32 LE) | key (16 bytes) |` a brotli stream of the core's 16-bit codes (GEN-120; 0.25 m steps, owner 2026-11-05, a key parameter; the rows' wrapping differences, little-endian), written by the post-pass (STRM-077);

Verify: A
Status: deprecated
Source: Owner 2026-11-05 (SPIKE-102 D1); planner inbox #67; STRM-065, STRM-072, GEN-120; retired with the legacy chain (ADR 0135, S-Erosion-8 E3, change o9-legacy-removal): kind 17; the fill plane is the kind 21 record's fourth plane (STRM-089)

Detail: - the key is the channels' key (STRM-072) with the step of the code (`FILL_STEPS_PER_M`) among the scales it holds, so a change of the code is another layer and never a mix; `CHANNELS_VERSION` 3; codec 1 records (8-bit codes, keep-pits #1192) are another key and are never read; kind 16 (a face's pass-1 depth) is not used;
- a record found under another key SHALL be refused naming both keys;
- the runtime layer (`StoreLayer`) adds the tile's depth to its change when it builds the tile, so the pyramid (GEN-102) holds the sum; the bake's manifest range (STRM-074) is the range of that sum; a tile with no fill record is built as it is stored.

#### Scenario: Keys
- **WHEN** the keys of the fill and the scratch heights are compared with the deposited depth's
- **THEN** they differ, and the step of the code is 4 a metre

### Requirement: STRM-077 The fill depth is written by a post-pass over the tiles' final heights
Pass 2 SHALL leave each tile's final core heights (f32 metres, `tile x tile`) as record kind 18 (`LayerHeights`) in a scratch store of its own, keyed like the channels; the post-pass `layer_fillpass::run_fill_pass` SHALL read only those and write kind 17 (STRM-076):

Verify: A
Status: deprecated
Source: planner inbox #67 (seam fix, option (a)); GEN-121, STRM-076; retired with the legacy chain (ADR 0135, S-Erosion-8 E3, change o9-legacy-removal): the post-pass and kind 18; the fill is GEN-213's stage of the region bake

Detail: - stage 1: the labelled flood of each core (GEN-121; the outlets are the cells at or below the sea level that the field bake's ocean connectivity (GEN-022, ADR 0041 point 2) calls ocean, read at the cell's direction: ocean when any of the four bake vertices of the lattice cell holding the direction is ocean (the water field's wet rule without the wet-floor term: a cell below the sea level on a dry vertex quad is an inland basin even where the water field draws a lake); a cell at or below the sea level that it does not call ocean is an inland basin, filled like any pit and counted in the report as `inland_low_cells` (of the tiles written); without a field store every such cell is an outlet) gives its territory edges and, for each border cell, its seed and height; then the graph: the tiles' edges and every pair of neighbouring border cells of two tiles of the run (`fillgeom::border_neighbours`: inside a face and across a cube edge or corner by the direction mapping the readers use), `w = max(z, z)`; a border cell whose neighbour is in a tile that is not in the run drains to the sea there, at its own height; then stage 3, per tile: the flood again, the level `max(level, G(label))` and the depth `level - z` as 16-bit codes; nothing but the heights is kept between the stages;
- the depth SHALL equal the depth below the planet-wide spill level of the assembled surface (GEN-121), the tiles a run does not hold being sea (a run over a region needs a margin that holds whole basins);
- the post-pass SHALL write the same bytes on any thread count, skip a tile that holds a fill record under the current key, and refuse a tile whose scratch heights are missing, naming the tile; a cell whose level no path from the sea reaches is written as 0 and counted;
- the surface that is flooded is the pass-2 surface (the window's interpolated base plus the change); the depth written is taken against the exact base plus the stored change at the cells that are pits of that surface (the post-pass takes the base closure and reads the tiles' stored change), clamped at 0 (planner and owner path 2026-11-05: the interpolation ripple of the base, p99 26 m on a mountain tile, is taken out of the filled floor; the cells above the level stay as outcrops), and the report counts the clamped cells;
- the post-pass SHALL refuse a tile directory that was filled for another set of tiles (the depth depends on which tiles a run holds) or another outlet mask (a sidecar file `fill-pass-tiles.txt` in the directory holds the tile-set hash and the outlet identity, `all` without a field store, else the lattice resolution and the store directory's name, so two stores of one name are not told apart; a store copied without it bypasses the guard), do nothing when every tile of the run holds its fill, and refuse a run whose scratch store lacks a tile before it floods any; pass 2 SHALL NOT recompute a tile that holds its fill record only for its scratch heights; a neighbour pair that is dropped because the neighbouring cell is not on its tile's border is counted in the report;
- the keys of kinds 17 and 18 carry the post-pass kernels' version (`FILL_KERNEL_VERSION`); a bump re-keys the scratch heights too (a leftover scratch is refused, never reused);
- the depth is taken against the base pass 2 was run with (a caller's closure, not part of the key: the layer's `inputs_id` identifies the field); the filled change changes the erosion depth the channel reader derives in a basin by the removed ripple (STRM-075);
- the scratch store SHALL be deleted once the post-pass has run (`bake layer` does so): it holds 38 MB a tile before compression and is not part of the layer.

#### Scenario: Bytes, resume and refusals
- **WHEN** the post-pass runs on 1 and on 8 threads over the 16 tiles of a face, runs again, is asked for a depth under another layer's key, and is given a tile the scratch store lacks
- **THEN** the packs are the same bytes, the second run writes nothing, the other layer's key is refused naming both keys, and the missing tile is refused naming it

#### Scenario: A region
- **WHEN** the post-pass runs over two tiles of a face whose basin spills into a tile it does not hold
- **THEN** the basin at the run's border is not filled: the tiles not held are sea; the same directory refuses a run over all the tiles of the face (another set of tiles)

#### Scenario: A rerun without scratch
- **WHEN** the post-pass has run, the scratch store is gone, and pass 2 and the post-pass are run again with a fresh scratch store
- **THEN** pass 2 recomputes no tile and the post-pass writes nothing and needs no heights

#### Scenario: The neighbours of a border cell
- **WHEN** the neighbouring cells of other tiles are named for the border cells of the tiles of a face and across a cube edge and corner
- **THEN** inside a face an edge cell touches three cells of the next tile, a corner cell five cells of three tiles, an inner cell none, and the relation is symmetric; across a cube edge the neighbours are border cells of the next face and mostly mutual, and a corner reaches two other faces

### Requirement: STRM-081 The local change L is a kind 13 record of layer version 3
The local change L of the new chain SHALL be stored as one record of kind 13 per tile: layer version 3, codec byte 4, the core's change in 0.25 m counts with K7's stats block, and no fill channel of its own (the fill plane is the kind 21 record's, STRM-089). An optional water section (empty for a tile without a lake) is outside the key, for the lake water mask and the lakes' bowl (GEN-167); a record of codec 3 (a commit baked before the bowl) is read with its bowl as its water, and any other codec is refused naming what was found.

Verify: A
Status: planned
Source: Architect 2026-11-10, item 14 (GEN-156), item 15; lead 2026-12-02 (S-Erosion-6 E5: the bowl in the water section; codec 3 still read; owner 2026-12-03 `decision: e5 codec c`)
Detail:
- the key covers the base's identity, K7's other inputs, the tile grid, K7's parameters and the kernel versions
- a record of the previous layer version, of another key or damaged is refused naming what was found; a tile of another key is never mixed in
- the water section is returned as stored and capped; codec 4 holds the bowl; codec 3 is codec 4's layout with the water rows alone, read, never written, so the commits baked before stay readable

#### Scenario: Round trip and refusals
- **WHEN** a tile of L is written and read, and read under another base, parameters or version, and a payload is damaged
- **THEN** the core is within half a quantisation step with the stats equal and the clamped cells counted, a previous-layer record is refused with both versions in the message, and every other mismatch is refused or reads as absent as stated

### Requirement: STRM-082 The bake writer commits the L tiles and the basin tables together
The bake writer SHALL write L tiles (each with its lake water mask), the six basin tables and then a commit record; a reader SHALL read them only through that commit.
- The commit record is a text file beside the L tile records, written last and atomically: the L spec, the id and the keys of the tiles, tables, graph blocks and channels (STRM-084, STRM-088).
- A key other than the reader's is refused naming both; a damaged record errors.
- A bake that fails before its commit leaves the previous commit current.
- An area feed, a halo under 8 and unsorted or overlapping lists are refused before any record; records are the same on any thread count.

Verify: A
Status: planned
Source: Architect 2026-11-10 and 2026-11-11, design section 14

#### Scenario: Round trip and refusals
- **WHEN** a small face is baked and read back through its commit, read under another spec, and baked with a feed in area units
- **THEN** every tile, mask and table reads back, the other spec is refused naming both keys and the area feed writes nothing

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
- a smooth read of a regional plane within half a regional cell of a tile's edge reads the neighbouring tile's cells (as the depth of the retired legacy channels did); the fill plane is STRM-089's.

#### Scenario: Old and new commits
- **WHEN** a commit without channel lines and a commit with them are read
- **THEN** the first reads as before with no channels, the second gives each tile's planes, and a reader made for another spec refuses a record naming both keys
