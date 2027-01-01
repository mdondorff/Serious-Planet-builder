# streaming-cache Specification

## Purpose
Getting generated data to the renderer without blocking a frame (CON-22): injected time, I/O and spawning (CON-04), content-addressed persistent keys, the tile pack store with verification and compaction (CON-05, ADRs 0018, 0019, 0024, 0025, 0029), the persisted global bake blocks and stage outputs (ADR 0026), and the scheduling, cancellation and memory budgets of the residency system (CON-20, CON-21).

## Requirements

### Requirement: STRM-001 Injected time, I/O and spawning
Streaming and scheduling code SHALL receive time, I/O and task spawning through injected interfaces, and tests SHALL be able to run it with a fake clock, fake I/O with injectable latency and failures, and a deterministic single-threaded spawner. The start-up load of the roots (the tiles at the render floor, LOD-011: six level-0 tiles at floor 0, 384 level-3 tiles at floor 3) SHALL hand all its jobs to the spawner before it waits for any, so a pool loads them concurrently; the tiles SHALL become resident in tile-id order (face, then position) once all have arrived, so the resident set, its slots and its change order do not depend on the spawner, the thread count or the order the jobs finish (CON-14); the load of the roots is exempt from the per-frame upload cap (STRM-006, a declared exception, ADR 0064 amending ADR 0033 point 9: 384 slots are 3.6 MiB, three and a half frames at the cap, and a floor tile has no coarser stand-in), so all roots are written in the first frame, before it is drawn, as a load step of the body, not a steady frame (the same reading as the upload of a body's static tables); the roots stay resident for the body's life (STRM-007 never evicts them), so a teleport never reloads them, and the exemption is that of the tiles at the render floor level, so in practice that load only: every other tile counts against the cap, and the cap and the one-tile rule govern the tiles behind the roots in the first frame too; the readiness report (ADR 0045 point 5) SHALL show the roots loaded so far in the window title while they load; if one fails, the others SHALL be cancelled, nothing SHALL become resident, and the error SHALL name the failing tile.

Verify: A
Status: active
Source: CON-04, CON-14, LOD-011, ADR 0045 point 5, ADR 0062, ADR 0064

#### Scenario: Fake clock
- **WHEN** a scheduler test advances a fake clock by 5 s
- **THEN** exactly the jobs due within 5 s run, in a reproducible order

#### Scenario: Concurrent roots
- **WHEN** the roots (six at floor 0, 384 at floor 3) are loaded on the manual spawner and on pools of 1, 2 and 8 threads
- **THEN** all jobs were handed over before the first wait, a pool as large as the root count has all loads in flight together, and the resident set is identical in every case

#### Scenario: A failing root
- **WHEN** one root fails to load
- **THEN** the other roots are told to stop, no root is resident, the slots are given back and the error names the failing tile and its cause

#### Scenario: Roots beyond the cap
- **WHEN** the 384 floor tiles are loaded at start-up with the default cap of 1 MiB
- **THEN** all 384 are written in the first frame, before it is drawn (4.0 MiB at floor 3 with the 10,968 B slot of GEN-025, more than the cap), and every later frame writes at most the cap or one tile

#### Scenario: Teleport keeps the roots
- **WHEN** the dive and a teleport to the antipode run over many frames
- **THEN** no floor tile is evicted or loaded again after start-up, and the bytes of every later frame obey the cap

### Requirement: STRM-002 Never block a frame
For every visible node some level of detail SHALL be available: missing tiles SHALL be requested parent-first, and a frame SHALL never wait for generation, I/O or a plan (STRM-016).

Verify: A
Status: active
Source: CON-22, ADR 0032 point 5

#### Scenario: Fast dive
- **WHEN** a scripted orbit-to-ground dive runs with fake I/O of 200 ms latency
- **THEN** every frame has a resident tile for every visible node

#### Scenario: Teleport
- **WHEN** the camera jumps to the other side of the planet while the plan of the new place is still being computed
- **THEN** the frame after the jump draws a cover plan from the resident tiles (never blank, no height field evaluated by the frame), and the frame never waits for the plan

#### Scenario: Mouse look
- **WHEN** a seeded script of yaw and pitch steps with reversals and a 180 degree turn runs at a fixed position
- **THEN** every node of each frame's own plan is served by a drawn tile of its own, an ancestor or its descendants

#### Scenario: Rotation at the settled state
- **WHEN** a camera at the settled state (R resident) only turns, at any rate up to a 180 degree turn in 0.2 s, with and without pitch changes
- **THEN** in every frame the detail lag against the fresh plan of the frame's own camera is 0 and no node of it is uncovered, and nothing is requested, cancelled or uploaded (ADR 0031 point 3: rotation never fetches and never blurs)

### Requirement: STRM-003 Content-addressed keys
A persistent tile cache key SHALL be the first 16 bytes of BLAKE3 (`derive_key` mode, context `planet-builder cache key v1`) over a canonical encoding of everything the artefact depends on (ADR 0018, clarified by ADR 0023): the format tag, the kind, the hash version and generator version, the implementation id, the face mapping id, the body id and the 128-bit body parameter hash (id, seed, radius, reference surface), the tile id, the key of its source artefact with a presence byte (a mesh from its heights), its output parameters (resolution, grid size, skirt fraction, mesh version) in ascending tag order, and the read set as entries (a node entry with the 128-bit content hash of the node read, and a query entry with the kind, the parameters and the 128-bit result hash of each spatial query, an empty result included), nodes sorted by path then queries by kind and parameters, duplicates collapsed. A cell or body query's result hash covers the matching items' ids, content hashes and direction bits in id order; a footprint query (kind 3, WDEF-007) covers the items in application order (priority, then id big-endian), each as a 16-byte id and a 128-bit item hash that contains its anchor, reach, bound, layer and priority. A region summary entry (kind 4, WDEF-008) has the parameters `body u32 | layer (u32 length + UTF-8) | level u8 | node raw id u64` and the 16-byte node hash itself as its result, a cell hashed under `planet-builder cell hash v1` and an inner node under `planet-builder summary node v1`. The format tag is 2 for a key that carries no footprint (kind 3) or region summary (kind 4) entry, byte for byte as before, and 3 for a key that carries one, so no stored entry is invalidated and the two layouts never alias (ADR 0066 point 2). Every variable-length part SHALL be length-prefixed and every list preceded by its count, every hash that feeds a key SHALL have its own `derive_key` context, a change of any input SHALL change the key, equal keys SHALL imply equal tile bytes (checked by STRM-004, `cache-verify`), and the encoding SHALL have a version tag and pinned known answers that are the same on every platform.

Verify: A
Status: active
Source: CON-05, CON-06, CON-14, ADR 0006, ADR 0018, ADR 0066

#### Scenario: Version bump
- **WHEN** the generator version changes
- **THEN** every key changes and no stale tile is served

#### Scenario: Every input
- **WHEN** any single input of a key changes (kind, versions, implementation, mapping, body, body parameters, tile, source key, an output parameter, a node entry, a query entry)
- **THEN** the key changes, and a set of generated inputs gives distinct encodings and keys

#### Scenario: Orders
- **WHEN** the same output parameters or reads are given in another order or with duplicates
- **THEN** the key is the same

#### Scenario: Reads
- **WHEN** a field that reads cells is keyed
- **THEN** its persistent key follows the same per-tile reads as its 64-bit key (one source), and a field that says it reads cells but reports none cannot be keyed

#### Scenario: Empty query
- **WHEN** a spatial query found nothing and an item is then added to that cell, or is added elsewhere
- **THEN** the key changes in the first case and not in the second

#### Scenario: Format tag per key
- **WHEN** a key carries no footprint or summary entry, and when it carries one
- **THEN** the first has tag 2 and the bytes it always had (the pinned known answers are unchanged) and the second has tag 3

### Requirement: STRM-004 Cache verification
`cargo xtask cache-verify <dir>` SHALL regenerate an evenly spaced sample (or all) of the entries of a tile store from the definition (`--world <file>` or the default planet with `--seed`; both together are refused) and compare each with what the store holds, and SHALL refuse a directory that does not exist. Every entry SHALL be decoded first, whatever its key: an entry that cannot be read or decoded, and every record the pack scan found unusable, SHALL be reported with its pack, offset and key and fail the command. An entry whose key is the key the current definition gives for its tile SHALL carry the generator version, hash version and node set id the definition gives and SHALL equal the regeneration sample for sample (bit for bit, judged on the decoded heights, not on the compressed bytes); a difference SHALL fail the command and be reported with the tile (id, face, level, x, y), the pack and its offset, the key and either the disagreeing metadata or the first differing sample with both values. An entry under a key the current definition no longer gives SHALL be counted as stale: *explained* when its versions or node set id differ from the current ones, *without a known reason* when they are all equal (a node value changed, or the key function drifted); stale entries are not failures, but a run in which nothing could be compared (an empty store, only entries of another kind or all entries stale) SHALL fail, unless `--allow-stale` says the definition changed on purpose and at least one entry is stale (ADR 0025 point 4). Entries of a kind the verifier does not regenerate SHALL be counted. `generate --cache-dir <dir> --region FACE,LEVEL` SHALL write the tiles of one face at one level (at most level 6, at most 4 GiB of raw tiles, a resolution the codec accepts) into a store, reusing tiles already stored under the current key whose payload decodes, so that a second run writes nothing. The store options SHALL be refused by every other mode and when combined with options they would silently ignore.

Verify: A
Status: active
Source: CON-05, report §16, ADR 0006, ADR 0019, ADR 0025

#### Scenario: Missing input in a key
- **WHEN** a cached tile was produced with an input that is not part of its key, and that input's value differs between building and verifying (or the record was written wrongly)
- **THEN** cache-verify reports the tile ID, the pack offset and the first differing sample (or the disagreeing metadata), and fails

#### Scenario: Clean store
- **WHEN** every sampled entry was generated from the current definition
- **THEN** all match and the command passes, whatever the sample size

#### Scenario: Changed definition
- **WHEN** the definition changed since the entries were stored
- **THEN** they are counted as stale (explained or not), and the command fails because it compared nothing unless `--allow-stale` is given or other entries do match

#### Scenario: Nothing to compare
- **WHEN** the store is an existing empty directory, has only entries of another kind or only packs that are skipped
- **THEN** the command fails because it compared nothing, with or without `--allow-stale` (no entry is stale)

#### Scenario: Damage
- **WHEN** a payload fails its CRC, is damaged inside a stale entry, or the pack scan skipped a record
- **THEN** it is reported with pack, offset and key and the command fails

#### Scenario: Incremental invalidation
- **WHEN** one authored item is edited and the region is built again
- **THEN** exactly the tiles whose footprint and margin hold its cell are written and the rest are reused

### Requirement: STRM-008 Tile store
Tiles SHALL be stored in append-only packs with a rebuildable index (ADR 0019, clarified by ADR 0024): each record carries its content key, kind, tile, versions, node set id, payload length and a CRC-32C of the payload and of its own header and is never updated in place; the index is a sorted array ordered by (kind, face, level, Hilbert index of the tile) and strictly increasing in (that sort key, content key), so one record has one entry, written atomically and always rebuildable from the data by one scan, and a missing, damaged or stale index, or one that names records outside the data, SHALL be rebuilt, never trusted. A torn tail (a record cut short, or a zero-filled remainder) SHALL be truncated by the writer and ignored by readers; a record whose payload fails its CRC SHALL be skipped (a miss to regenerate, naming the file, offset and key when it is read, and then a plain miss for that store, which an older pack's copy of the key does not answer, so a long-lived store reports it once) without cutting the records after it; a header that fails its CRC in the middle of a pack SHALL stop readers there and leave the pack untouched while the writer continues in a new one; a file that ends before the length a scan took from its metadata (cut under the reader) SHALL be a torn tail at that position, and any other read error SHALL be an error, never a torn tail. A cache SHALL degrade to misses: a pack still being created, shorter than its header, made under an older hash version or not a pack SHALL be skipped by readers and reported, never fail the store, and a pack of another body SHALL be refused naming the file. A lookup SHALL binary-search the run of entries with the tile's sort key and match the content key, several keys per tile SHALL coexist, and when a key is held twice the later record in a pack and the newer pack win. A pack SHALL roll over at a size limit and sequence numbers SHALL never wrap. One writer per directory SHALL hold an advisory OS lock that a crash releases, across rollovers, a second writer SHALL be refused naming the holder, and readers SHALL need no lock. The Hilbert curve SHALL be the standard one (consecutive indices are neighbouring cells, the four children of a cell take four consecutive indices) and the CRC the standard CRC-32C.

Verify: A
Status: active
Source: CON-05, CON-22, ADR 0003, ADR 0019, ADR 0024

#### Scenario: Round trip and ordering
- **WHEN** records are appended, the pack finished and the store opened
- **THEN** every record is found by its kind, tile and key, an unknown key is a miss, and index entries are in Hilbert order within a kind, face and level

#### Scenario: Crash
- **WHEN** a writer crashed mid-record, or left a zero-filled tail
- **THEN** readers ignore the tail and the writer truncates it; a lock file left behind blocks nothing, and a writer process that is killed releases its lock

#### Scenario: Damage
- **WHEN** a payload byte flips, or a record header byte flips
- **THEN** a flipped payload is a miss for that record only (the records after it stay readable and no writer cuts them), and a damaged header leaves the pack untouched for a writer that continues in a new pack

#### Scenario: Repeated damage
- **WHEN** a long-lived store meets the same payload that fails its CRC twice
- **THEN** the first lookup is `Corrupt` and later ones a miss, even if an older pack holds an intact copy of the key

#### Scenario: Cut under a scan
- **WHEN** a pack file is shorter than the length a scan took from its metadata
- **THEN** the scan ends in a torn tail at the first incomplete record instead of failing

#### Scenario: Index
- **WHEN** the index is missing, damaged, older than the data or names records outside it
- **THEN** it is rebuilt by a scan and the rebuilt index equals the one a writer writes

#### Scenario: Writers
- **WHEN** a second writer opens a locked directory, even while the first rolls packs over
- **THEN** the second is refused naming the holder

#### Scenario: Stores
- **WHEN** a pack is of an older hash version, still being created, or not a pack
- **THEN** readers skip it and report it, and a pack of another body is refused naming the file

### Requirement: STRM-009 Height tile payload
A height tile SHALL be stored as a payload with a codec version, its resolution and the raw length, followed by an LZ4 block of its `(res + 1)^2` heights as little-endian `f32` bytes shuffled by byte index (ADR 0019). Decoding SHALL give back every `f32` bit pattern exactly (NaN payloads, signed zeros, subnormals), SHALL refuse a payload that is short, of another version, of a resolution that is not a power of two up to 4096, whose raw length does not match its resolution or whose block is damaged, and SHALL never allocate more than the resolution allows. The encoder SHALL refuse a tile the decoder would refuse (a resolution that is not a power of two up to 4096, a number of heights that does not match). Tiles SHALL be compared on decoded heights, never on compressed bytes.

Verify: A
Status: active
Source: CON-05, CON-14, ADR 0019, ADR 0025

#### Scenario: Round trip
- **WHEN** a tile is encoded and decoded
- **THEN** every height has the same bits, and a smooth tile is smaller than its raw size

#### Scenario: Layout
- **WHEN** a hand-built payload of the documented layout is decoded
- **THEN** it gives the expected heights, independent of the compressor in use

#### Scenario: Hostile payload
- **WHEN** a payload is truncated, has another version, resolution or raw length, or a damaged block
- **THEN** decoding fails with an error naming what is wrong

### Requirement: STRM-010 Node set id
Every record of a world SHALL carry a node set id: the first 16 bytes of BLAKE3 `derive_key` (context `planet-builder node set v1`) over the paths of the field's field-wide reads and of the body's radius node (`body.0.radius_m`), deduplicated, sorted by UTF-8 byte order and concatenated, each as its byte length (u32 little endian) followed by its UTF-8 bytes, with no count prefix (ADR 0025 point 3). It SHALL depend on which nodes are read and not on their values, SHALL be equal for the records of one world, and its encoding SHALL have a pinned known answer that is the same on every platform. It is per world for a field that reads no items; for a field that reads items (`reads_cells`) the id function (`node_set_id_of_tile`) SHALL give a per-tile id, which a record writer of such a field SHALL use (the writers are wired with the first stored item-reading stage, E2; no production field reads items before then), and it also SHALL cover the identities of the tile's own item queries (for a footprint query: kind, body, layer, tile id and halo bits; for a region summary node: kind, body, layer, level and node id; never a result or a hash), so it depends on which reads the tile makes and not on what they found, and equal tiles of a world have equal ids (ADR 0025 point 3, ADR 0066).

Verify: A
Status: active
Source: CON-05, CON-14, ADR 0019, ADR 0025, ADR 0066

#### Scenario: Pinned encoding
- **WHEN** the node set id of the default planet is computed by hand from its sorted paths and compared with the library's
- **THEN** they are equal and equal to the pinned known answer, another seed gives the same id, and every stored record carries it

### Requirement: STRM-011 Stage output keys
A staged field output that is stored SHALL be keyed by the first 16 bytes of BLAKE3 in `derive_key` mode (context `planet-builder stage key v1`, so it can never equal a height or mesh key) over a canonical encoding with its own format tag: the hash version, the field's version, stage tag, id, implementation id and halo (as bits, `-0.0` read as `0.0`), the scope (the whole body, or one tile; the tile with raw id 0 never aliases the global scope), the body id and the 128-bit hash of its parameters, the face mapping id, the output resolution, the read set of the definition as entries (nodes by path, then queries by kind and parameters, duplicates collapsed) and the 128-bit keys of the outputs of the fields it reads, by field id (ADR 0022, ADR 0023 point 10, ADR 0026 point 6). A change of any of them SHALL change the key, a version bump of one field SHALL re-key exactly its consumers, the order of inputs and reads SHALL NOT matter, a missing, extra or unknown input and a scope of the wrong kind for the field's stage SHALL be programming errors that panic, and the encoding SHALL have a format tag, a pinned layout (ADR 0026 point 6) and known answers that are the same on every platform. A bake stored as blocks keeps this one stage key; each block is a kind-3 record whose content key chains it (STRM-012, ADR 0026 point 6), and a reader lists the stage key once (ADR 0027 point 6).

Verify: A
Status: active
Source: CON-05, CON-07, CON-08, CON-14, ADR 0006, ADR 0022, ADR 0023, ADR 0026

#### Scenario: Re-keying
- **WHEN** one field's version or halo, or the resolution, face mapping, body, parameters or reads change
- **THEN** exactly the keys that depend on it change

#### Scenario: Scope and inputs
- **WHEN** a global field is keyed for a tile, a regional field globally, or an input is missing or extra
- **THEN** it panics

#### Scenario: Pinned layout
- **WHEN** the encoding of a small global field is written out byte by byte
- **THEN** it equals the encoding, and the keys of a three-stage example equal their known answers

### Requirement: STRM-012 Global bake blocks
A global-coarse bake SHALL be stored in the tile store as blocks (ADR 0026 points 2 and 6): block `b` of a grid of `res = B << L` cells per face edge is the level-`L` tile `b`, a pack record of kind 3 holding its `(B + 1)^2` samples of four `f32` channels (continentalness, elevation, temperature, precipitation). The payload SHALL be `codec version (u8 = 1) | B (u32 LE, a power of two up to 1024) | raw length (u32 LE, 16 (B + 1)^2) | LZ4 block` of four planes in that channel order, each `(B + 1)^2` little-endian `f32` row-major (`k` fastest) and byte-shuffled, one plane after the other; decoding SHALL give back every `f32` pattern exactly, SHALL refuse a short payload, another version, a `B` that is not a power of two up to the limit, a wrong raw length or a damaged block without allocating more than `B` allows, and the encoder SHALL refuse what the decoder would. The bake SHALL have one stage key (STRM-011, `Scope::Global`, `res` as the resolution), and each block's content key SHALL be the ADR 0018 encoding with kind 3, the block's tile, the stage key as its source, `B` under tag 1 and `res` under tag 4, the face mapping and body parameter fields as in the stage key and an empty read set; two blocks of one bake, another `B`, another `res`, another seed and another body SHALL have different keys, and the keys SHALL have pinned known answers. The node set id of every block SHALL be ADR 0025 point 3's construction over the body's seed node path only (`world.seed` for body 0, `derived.body.N.seed` otherwise; not the radius, which only the body parameter hash covers; ADR 0026 consequences), with a pinned known answer written out from the ADR text. Only the canonical layout of a grid SHALL be stored: blocks of `min(res, limit)` cells (limit 1024) that are the tiles of the level that covers the grid (ADR 0027 point 1), derived from `res` by the build and checked by the keyer and by verification (another layout is refused or unreadable); a stored bake SHALL be readable as a lattice source for the reader of GEN-015 that finds each block through that layout and names a missing or damaged block, its key and why. A block's grid (`res`) SHALL be derived from its tile level and its cells, never passed separately, and a record whose cells and level make no grid the tiled bake accepts SHALL be unreadable, never keyed. A build SHALL refuse a bad shape before it opens or creates anything, SHALL write again a block whose stored payload has other cells than its key says, SHALL accept no further block for computing after a write fails (the batch already running finishes), and SHALL bound the blocks alive by a memory budget whatever the thread count. Building SHALL write the blocks the store does not hold under their current key and compute no others, hold at most one batch of blocks in memory, and write nothing on a second run. `generate --global-dir --global-res N` SHALL build a bake of N cells per face edge and print the time per sample, `generate --verify-global` SHALL regenerate stored blocks and compare them bit for bit by the rules of STRM-004 (decode first, stale entries counted, a run that compared nothing fails unless `--allow-stale` and something is stale, a missing directory refused), `generate --global-products` SHALL write the cube nets and maps, and options they would ignore, combinations of them and a resolution that is not a power of two or is finer than the stated finest grid SHALL be refused naming the limit.

Verify: A
Status: active
Source: CON-05, CON-14, ADR 0018, ADR 0019, ADR 0025, ADR 0026

#### Scenario: Round trip and layout
- **WHEN** blocks of 1 to 32 cells with NaN patterns and signed zeros are encoded and decoded, and a one-cell block is written out by hand
- **THEN** every bit comes back and the bytes equal the documented layout

#### Scenario: Keys
- **WHEN** a block key is computed for another tile, `B`, `res`, seed or body
- **THEN** it differs, and the stage key, block key and node set id equal their known answers

#### Scenario: Build and verify
- **WHEN** a bake is built twice and verified, then verified under another seed, or with a block made from another seed or a damaged payload
- **THEN** the second build writes nothing, the first verify matches every block, the other seed is stale and compares nothing, and the bad blocks are reported with tile, pack, offset and first differing sample

### Requirement: STRM-013 Compaction and the size cap
`planet_cache::pack::compact` (`cargo xtask cache-compact <dir>`, `planet generate --compact-cache <dir>`) SHALL rewrite the live records of a store directory into fresh packs and remove the packs it read, under the directory's writer lock (a held lock is refused, naming the holder), never editing a pack in place (ADR 0019 space reclamation, ADR 0024). A record is live when the caller's predicate says so (for the CLI: a height tile or a global block whose generator version, hash version and definition node set id equal the current definition's; a record of a kind the build does not know is kept); each key keeps its winning copy only (the newest pack, the later offset within a pack), and a key whose newest copy is damaged is dropped with the older copies it hides (ADR 0024 point 8). Packs of another hash version SHALL be removed with the packs read, a file that is not a usable pack of the store SHALL be left alone and reported, and a pack of another body SHALL be an error that removes nothing. The kept records SHALL be written in index order (kind, face, level, Hilbert, then content key) into packs that roll over at the size limit, numbered after the highest existing sequence number, so the output bytes are a pure function of the set of records kept: independent of which pack held a record, of the order the records were first written, of dead and duplicate records and of timing (CON-14); compacting an already compact store rewrites the same bytes under new sequence numbers; the report carries a BLAKE3-128 hash of a framed stream of the output packs (per pack: the marker "pack", its header, its records, the marker "end", its length), independent of file names. When a cap in bytes is given and the live records exceed it (headers and payloads of the kept records; pack headers and index files come on top), records SHALL be evicted by rank, lowest first, ties to the later index order, stopping at the first record that does not fit: the default rank is the sequence number of the pack of the winning copy (write order, not last use; after a compaction the ranks tie and the later index order goes first, ADR 0029); the kept set therefore depends on the rank input, and for a given rank the output bytes are as above; the rank is an input, so a last-hit sidecar (ADR 0019) replaces it without changing the mechanism. Records after a damaged record header in a pack are dropped (they were unreachable); a key with an intact copy and a CRC-failed copy in the same pack keeps the intact one, as the reader does. Eviction happens only through this rewrite. Not covered: an entry whose read nodes changed value but not path set cannot be told dead from the metadata (ADR 0019); until the node set id is per tile (ADR 0026), a global block's liveness is that of the bake's seed node.

Verify: A
Status: active
Source: CON-05, CON-14, CON-22, ADR 0019, ADR 0024, ADR 0025, ADR 0029

#### Scenario: Dead and superseded records
- **WHEN** a store holds records of an old generator version and older copies of keys written again
- **THEN** compaction keeps one copy of each live key, every kept record reads back equal, and the dead ones are gone

#### Scenario: Byte determinism
- **WHEN** the same live set was written in different orders, split into different packs and with dead records mixed in
- **THEN** the compacted packs are byte for byte equal and their hashes match

#### Scenario: Size cap
- **WHEN** the live records exceed the cap
- **THEN** the lowest-ranked (by default the oldest) are evicted, the kept bytes are within the cap, and a second run changes nothing

### Requirement: STRM-014 Concurrent store source
A stored global bake read as a lattice source (STRM-012) SHALL return, for every vertex, the same bits whatever the number of threads reading it, the order of the reads and the state of its block cache, and SHALL let concurrent readers of already-decoded blocks proceed without a lock on the read path (the 20-thread rate over the store is at least 80 % of the in-memory rate: measured ad hoc; asserted by proxy, as the shared lock being taken only when a thread changes block, and one decode per distinct block). Its decoded blocks SHALL be bounded by a byte budget (default 512 MiB, at least one block): blocks resident in the shared cache (including blocks being decoded) SHALL never exceed it. Threads that want the same block that is not resident SHALL share one decode. A block that cannot be read SHALL be reported to every reader that wanted it, SHALL not be cached, and SHALL be read again by readers that arrive after the failed read (readers already waiting for it get its error).

Verify: A
Status: active
Source: STRM-012, CON-14, CON-20, ADR 0027 point 7, ADR 0033, M4 item 7b

#### Scenario: Identical at any thread count
- **WHEN** tiles of the eroded field are generated over a stored bake at 1, 4 and 20 threads (tier A: 1 and 3 threads on four tiles of every face (levels 0 to 2 and (4, 9, 15)); the full sweep is tier B, `oracle_concurrent_source`)
- **THEN** every tile is bit-identical to the others and to the tile over an in-memory bake of the same grid

#### Scenario: One decode per block
- **WHEN** many threads read the same blocks of a cold source whose budget holds them
- **THEN** every block is decoded exactly once

#### Scenario: Lock only on a change of block
- **WHEN** 20 threads generate tiles over a stored bake whose budget holds the working set
- **THEN** the shared-cache lock is taken for a small fraction of the lattice reads, and the decodes equal the decodes of one thread (the distinct blocks)

#### Scenario: Budget
- **WHEN** reads touch more blocks than the budget holds
- **THEN** resident bytes never exceed the budget and every read still returns the stored sample

#### Scenario: Missing block
- **WHEN** a block is missing or damaged
- **THEN** every reader gets the error naming the block, its key and why, and nothing is cached

### Requirement: STRM-005 Cancellation and prioritisation
Requests SHALL be in three classes, highest first: the missing nodes of the draw set D (ancestors before descendants; within the class by screen-space error times visibility), the rest of the residency set R (coarse before fine, nearer before farther; the view direction may order within this class but not change its membership), and prefetch (R at a position predicted from the camera translation only; yaw and pitch rates are never extrapolated). Prefetch SHALL be requested only while no request of the other two classes is waiting or running, and only into free capacity, and SHALL never evict a tile of R or D. A queued or in-flight request SHALL be cancelled only when its tile is in none of D, R and the prefetch set (with their ancestors); leaving the view frustum is never a reason. When the prefetch set changes (the travel direction changed), its requests that are no longer in it are cancelled first. An in-flight job SHALL stop at its next height sample, and the tile of a cancelled job SHALL NOT become resident (a cancelled job is never revived: if its tile is needed again it is requested anew after the job ends). Dropping the streamer (a teardown) SHALL cancel every request that is not resident: the queued ones never reach the spawner, the dispatched ones are told to stop, a dispatched job that has not started SHALL end without calling the source, and a job in flight SHALL stop at its next height sample, so a teardown waits only for the jobs in flight and for their current sample. Dropping the plan pipeline SHALL close its worker: a plan job that has not started does not run, and a running one starts no residency set, prefetch set or follow-up plan after its own. A teleport is served by the same path: the requests that left R and the prefetch set while still queued are cancelled before they start. The order of requests SHALL be a pure function of the inputs, independent of the thread count (CON-14).

Verify: A
Status: active
Source: report §4, ADR 0031 points 2, 3 and 6, CON-04, CON-14

#### Scenario: Rotation requests nothing
- **WHEN** the camera turns through 360 degrees at a fixed position with R fully resident and fitting the capacity
- **THEN** nothing is requested and nothing is cancelled (while R is still filling, a rotation only reorders queued requests)

#### Scenario: Cancel
- **WHEN** a node leaves R before its job starts
- **THEN** the job is cancelled and never runs, and a node that only leaves the frustum is not cancelled

#### Scenario: Order
- **WHEN** D, the rest of R and a prefetch set are all missing
- **THEN** D is dispatched before the rest of R and that before prefetch, ancestors before descendants in D and coarse before fine in R

#### Scenario: Prefetch is translation only
- **WHEN** a prefetch position is predicted for a camera with a velocity and any yaw or pitch rate
- **THEN** it depends on the position, the velocity and the look-ahead only, and prefetch requests wait for free capacity and for the higher classes

#### Scenario: Travel change
- **WHEN** the prefetch set changes while prefetch requests are queued
- **THEN** the queued requests outside the new set are cancelled and the others stay

#### Scenario: Teardown
- **WHEN** the streamer is dropped with N requests queued, some dispatched jobs waiting in the spawner and k jobs in flight
- **THEN** no queued or waiting job calls the source, each of the k jobs in flight stops at its next height sample, and no tile becomes resident

#### Scenario: Teardown of the loop
- **WHEN** the managed loop is dropped with a plan job waiting in the plan worker's spawner, or with a plan job running and a newer request pending
- **THEN** the waiting job plans nothing, and the running job finishes its plan and selects no residency set and spawns no follow-up job

#### Scenario: Teleport
- **WHEN** the camera jumps while many requests of the old R are queued
- **THEN** the requests the new R does not contain are cancelled before they start, and every request started after the jump is in the new wants

#### Scenario: Stage boundary
- **WHEN** an in-flight job is cancelled
- **THEN** it stops before its next stage and its tile does not become resident

#### Scenario: Rotation through the loop
- **WHEN** the managed frame loop (STRM-017) runs a 360 degree turn at a fixed position with R resident, plans and R coming from the worker and tiles from fake I/O
- **THEN** every frame of the turn dispatches, cancels, queues, uploads and evicts nothing, the worker reuses the previous R instead of selecting one, and each settled frame equals the synchronous plan of its view

#### Scenario: Order through the loop
- **WHEN** the camera jumps and the loop fills the new place
- **THEN** every request of the new draw set with its ancestors precedes the first request of the rest of R, ancestors precede descendants, and every frame draws something with no blank node

### Requirement: STRM-006 Upload and memory budgets
Terrain SHALL have its own share of the VRAM cap (2 GiB at the 8 GiB mid tier, 3 GiB at the 14 GiB high tier, configurable), a ceiling and not a target, counted in pooled fixed-size slots so that a test needs no device. The allocated terrain bytes (the blocks of the pool, index buffers, node records) SHALL be a pure function of the pool configuration and SHALL never exceed the share; a configuration whose fixed items exceed their reserve (0.125 GiB) or that holds no block is refused. The pool holds the compact format (ADR 0033 point 3, REND-016), the only tile format (ADR 0062): a block is one storage buffer of at most 128 MiB (ADR 0054; 12,237 slots of 10,968 bytes = 134,215,416 B at cells 32, GEN-025), so the mid share holds 15 blocks = 183,555 slots and the high share 23 = 281,451 (ADR 0033 point 3 re-cut: -11.2 % against 231,090 and 354,338; the driver and channel blocks grew ADR 0063's slot); the record and the climate block are part of the slot and charged per slot, so the fixed reserve holds no per-slot item and no tile size can overflow it with records (the share is a ceiling). A tile SHALL live in one slot of a pool with a free list; allocated, retiring and free slots SHALL always add up to the pool's capacity, and a slot that was given back SHALL NOT be reused until the frames in flight that may read it have retired. Resident tiles plus jobs in flight SHALL never exceed the pool's capacity in slots. When the share is smaller than the residency set R the manager SHALL degrade in this order and never touch the view first: tiles outside R and prefetch tiles are evicted first; then the leaves of R that are not in the draw set D, its ancestors or the roots are replaced by their ancestors (sibling groups merged), farthest first and, among equally far, finest first; only if D with its ancestors and the roots alone exceed the share (a budget failure, reported with the slot counts) are tiles of D replaced by their ancestors, farthest and finest first, as a declared exception to LOD-008's pixel guarantee. The result SHALL be a pure function of R, D and the capacity, and SHALL NOT depend on the order of the inputs. At the standard views the slots needed by R with its ancestors and by D with its ancestors SHALL stay within pinned counts and within pinned fractions of the share's slots.

The per-frame upload cap (ADR 0033 point 9) is a byte count of **tile data** written to the pool in one frame, counted per tile as the size of its upload in the sink's format (the compact slot of 10,968 B at cells 32; the cap is a configuration value, `UploadBudget::tile_bytes_per_frame`, starting at 1 MiB, about 95 compact slots at cells 32). Finished tiles the pool has not received SHALL wait in the order draw set D with its ancestors and the roots (ancestors before descendants, then plan order), then R with its ancestors, then the prefetch set, then the rest; a frame SHALL write the longest prefix of that order whose bytes fit the cap, SHALL stop at the first tile that does not fit (a tile is deferred to the next frame, never dropped, never overtaken by a later tile of any class), and SHALL always write at least one tile when any waits, so a tile larger than the cap is written alone and cannot starve; the cap is exceeded only by that one tile and by the start-up load of the roots (the tiles at the render floor, LOD-011), which is written in the first frame whatever its bytes, before the cap and the one-tile rule govern the tiles behind it (a declared exception, STRM-001, ADR 0064). A tile that is evicted while it waits is forgotten. The tiles that wait are not drawn: the frame draws their deepest resident ancestors or the cover (STRM-016), so no frame is blank for the deferral. The order and what is written are a pure function of the wants and the finished set, not of the thread count or the order the jobs finished (CON-14). The per-frame node records (the indirect path's `indirect_frame_bytes`) are a CPU write into a ring, cannot be deferred and are not tile data: they are reported as their own line (`node_bytes`) and count against CON-21's 2 ms (owner's decision, ADR 0033), outside the tile cap unless the configuration puts them inside (`node_records_in_cap`: the tile allowance is the cap minus the node bytes of the previous drawn plan). The cap of 1 MiB per frame is accepted (ADR 0033 point 9); changing it is a configuration change. The RAM split (point 8) is STRM-033.

Verify: A, C
Status: active
Source: CON-14, CON-20, CON-21, ADR 0031 point 4, ADR 0033 points 1-3, 9 (accepted 2026-10-16) and 10, ADR 0054, ADR 0032, STRM-002, STRM-016, STRM-017, GEN-025, ADR 0063, ADR 0062 point 4, SPIKE-12 Q3

#### Scenario: Terrain share
- **WHEN** the pools are configured for a tier
- **THEN** the allocated bytes (all blocks, index buffers, node records) are at most the tier's terrain share, one more block would not fit, and the real GPU allocation equals the model for the blocks in use

#### Scenario: Slot accounting
- **WHEN** slots are acquired and released in any order over many frames
- **THEN** in use plus retiring plus free always equal the capacity, no slot is handed out twice, and a slot released at frame f is not acquired before frame f plus the frames in flight

#### Scenario: Cap
- **WHEN** residency demand exceeds the pool
- **THEN** resident tiles plus jobs in flight stay at or below the capacity in slots, tiles outside R and prefetch go first, then R tiles farthest and finest first for draw requests, and D with its ancestors and the roots are never evicted

#### Scenario: Small share
- **WHEN** the share is smaller than R
- **THEN** the draw set and the roots stay at full detail, the surroundings are replaced by ancestors (farthest and finest first), every direction is still covered by some resident level, and the slots in use never exceed the share

#### Scenario: Budget failure
- **WHEN** D with its ancestors and the roots exceed the share
- **THEN** the report says so with the slot counts, the farthest and finest draw tiles are asked for as their ancestors, and the roots stay

#### Scenario: Headroom
- **WHEN** the ten standard views are planned over the default world, against the slots of `tier_compact_pool` (the pools the renderer allocates)
- **THEN** R with ancestors is at most 10 % and the ground-1m D with ancestors at most 6 % of the mid tier's 183,555 compact slots (R at most 10 % of the high tier's 281,451), the allocation model stays inside both shares, and the compact slot grew from 9,488 B to 10,968 B (`MESH_VERSION` 11: the channel block, GEN-126), so the pins are the same fractions of 183,555 and 281,451 slots

#### Scenario: Compact pools
- **WHEN** the tier pools are configured for the compact format at cells 32, 64 and 16
- **THEN** at cells 32 the mid and high shares hold 15 and 23 blocks of at most 128 MiB (12,237 slots at cells 32) and one more block would not fit, the fixed items (index buffers, node records) stay inside their reserve, and a tile size with many small slots per block gets fewer blocks

#### Scenario: Per frame through the loop
- **WHEN** the managed frame loop (STRM-017) turns through eight directions with a share much smaller than R
- **THEN** in every frame resident tiles and jobs in flight stay at or below the capacity, in use plus retiring plus free equal the capacity, no frame reports a budget failure, each view ends at full detail as the synchronous plan, and the frames report the tiles degraded and evicted

#### Scenario: Upload cap
- **WHEN** the managed frame loop (STRM-017) runs the dive script and a teleport on fakes with tiles of 58,608 bytes (larger than the compact slot, so that few tiles fit a frame's cap) and the default cap, tiles finishing faster than the cap lets them in
- **THEN** in every frame the bytes written are at most the cap or exactly one tile, a frame that defers is full (the next tile did not fit), the tiles written are in class order with ancestors first and nothing that waits ranks before the last tile written, the streamer's resident tiles are the sink's plus the waiting ones, and no frame is blank

#### Scenario: Larger than the cap
- **WHEN** every tile is larger than the cap
- **THEN** one tile is written per frame while any waits, the roots first, and the view is never blank once the roots are in

#### Scenario: Upload order on any thread count
- **WHEN** the same script runs with tile jobs finishing on 1, 2 and 8 threads
- **THEN** the tiles written, their bytes and the deferred counts of every frame are identical

#### Scenario: Fill time at the cap
- **WHEN** the 8,763 slots of a full ground-1m fill wait at the default cap
- **THEN** it takes 93 frames of 95 compact tiles (10,968 B each)

#### Scenario: Node records
- **WHEN** a frame is drawn
- **THEN** its node-record bytes are reported apart from the tile bytes, and shrink the tile allowance only when the configuration counts them inside the cap

#### Scenario: The record is charged per slot
- **WHEN** the tier pools are configured with the slot of 10,968 B and the fixed reserve of 0.125 GiB
- **THEN** the mid share holds 15 blocks and 183,555 slots and the high share 23 blocks and 281,451 slots, the fixed items stay inside their reserve

### Requirement: STRM-007 Resident capacity
The streamer SHALL count its capacity in pooled slots (STRM-006): a slot is reserved when a job is dispatched and given back when the tile is evicted, cancelled or failed, so resident tiles plus jobs in flight SHALL NEVER exceed the capacity. It SHALL evict only to make room for waiting requests, in this order: tiles in none of D, R and the prefetch set, and prefetch-only tiles, least recently used first; for draw requests only, then tiles of R that are not in D, farthest first and finest first. It SHALL NEVER evict a root (a tile at the render floor level, LOD-011) or a tile of the current draw set or one of its ancestors, SHALL NOT let a residency or prefetch request evict a tile of R, and SHALL retry failed tiles only after a configured delay measured on the injected clock. A tile that left R stays resident until the capacity needs its slot. A loop that mirrors the resident set into a renderer SHALL place each tile that becomes resident in the slot the streamer assigned to it and never choose a slot itself, SHALL forget each evicted tile before any other tile is written to its slot, and SHALL hold exactly the streamer's resident set; there is no exception (no tile lives outside its streamer slot, ADR 0062).

Verify: A
Status: active
Source: CON-04, CON-20, ADR 0031 point 3, ADR 0033 point 3, LOD-011, ADR 0062

#### Scenario: Interest moves away
- **WHEN** the wanted set moves to other tiles and the capacity is full
- **THEN** the oldest unused tiles are evicted to make room, roots and the draw set stay, the capacity is never exceeded, and a failed tile is not retried before the delay

#### Scenario: Order of eviction
- **WHEN** a draw request finds no free slot and the pool holds stale tiles, prefetch tiles and R tiles
- **THEN** the stale tile goes first, then the prefetch tile, then the farthest R tile, and the draw set and the roots are untouched

#### Scenario: No eviction by R
- **WHEN** a residency request finds no free slot and only R tiles could be evicted
- **THEN** it waits and nothing is evicted

#### Scenario: Reuse after retirement
- **WHEN** a tile is evicted for another
- **THEN** the other tile takes that slot only after the frames in flight have retired

#### Scenario: Placement follows the manager
- **WHEN** a loop mirrors the streamer's resident set into a renderer's slots over many frames of eviction and refill
- **THEN** after every frame the renderer holds exactly the streamer's resident tiles, each in the slot the streamer assigned, no slot holds two tiles, and a tile is written to a slot only after the streamer has evicted its previous tile

### Requirement: STRM-015 Residency set
The residency set R SHALL be a pure function of the camera position, the LOD parameters (LOD-008 distances and per-node height bounds) and the horizon cut. The view direction is not an input: yaw and pitch do not change it. R SHALL hold the selected leaves in all directions (the leaves of the selection clamped to the ceiling of the tiles too steep to morph, LOD-008, ADR 0074) and all their ancestors down to the render floor (a tile above the floor is never a member, LOD-011), in ascending tile-id order, each with a distance, and SHALL contain the draw set (LOD-007) of every view from the same position. In a frame loop R SHALL be computed on the plan worker from the camera position only, after the plan of the same job has been delivered (no frame waits for it), on the plan's own selection cache, so that R evaluates no origin height and no mesh key and adds only the height volumes of the tiles the plan's frustum cut did not visit (where a field can be too steep to morph the plan's own job walks the position-only selection too, to find the ceiling of LOD-008, so those volumes are then the plan's); a request with the same position and parameters as the previous R SHALL reuse that set without selecting anything.

Verify: A
Status: active
Source: ADR 0031 points 1 and 6, LOD-007, LOD-008, CON-03, LOD-011, ADR 0062

#### Scenario: Yaw independent
- **WHEN** the draw set is selected from one position for many yaw angles
- **THEN** every draw-set tile is in R, and R is identical for all of them

#### Scenario: Closed under parents
- **WHEN** R is computed
- **THEN** every ancestor of every member that is not above the render floor is a member, in ascending tile-id order, and no member is above the floor

#### Scenario: R on the worker shares the plan's cache
- **WHEN** a plan and then R are made from one position on one selection cache
- **THEN** R evaluates no origin height and no mesh key, adds the height volumes of the tiles outside the frustum, and a repeat of R or R for a turned view at the same position evaluates the field zero times and equals the first R

#### Scenario: Thread count and reuse
- **WHEN** the worker makes R for three requests (a position, a turn at that position, another position) on 1, 2 and 8 threads
- **THEN** every R equals the pure function of its position, the turn gets the very same set, and only the other position selects a new one

### Requirement: STRM-016 Frame pipelining
A frame loop SHALL never wait for the plan of its camera and never wait for the GPU of the frame it has just submitted. Plans SHALL be computed on a worker, one at a time, a request that arrives while one runs replacing any request that waits; a plan SHALL be a pure function of its request (camera, LOD parameters, frame setup, field), so the plan made for a camera is the same for any thread count, spawner and timing, and equals the synchronous plan of that camera; the origin heights of the nodes a plan cache has not seen SHALL be evaluated on worker threads, once per tile. The frames in flight SHALL be counted and SHALL NEVER exceed the bound `MAX_FRAMES_IN_FLIGHT` (a configuration constant, 2): at the bound the loop waits for the oldest frame, the only wait it knows, and counts it; a slot the renderer releases SHALL be reusable only that many frames later. Frame N SHALL draw the newest completed plan if it is usable for frame N's camera (same frame size, view, grid and lens, the camera moved at most a quarter of the split distance of the plan's finest level and turned at most 0.5 degrees), rebased to that camera and covers the frame's view, otherwise the cover. A plan made for another camera covers the frame's view when, for every tile of the frame's own cover, it draws that tile or finer tiles filling every child of it that is in the frame's view (recursively), and none of its nodes is blank; a coarser ancestor does not count (the cover can show more detail), and a tile it does not draw at all is a sliver that turned into view (`plan_covers_view`, a pure function of the camera, the cover, the drawn set and the cached tile bounds); a plan made for exactly the frame's request needs no test. Every drawn node whose tile (with its mesh key) is not resident SHALL be drawn by its deepest resident ancestor as a stand-in over the quadrant of the ancestor that holds the node, and a resident tile under a quadrant that a stand-in draws is not drawn (no part is drawn twice) while the resident tiles beside it are, so a tile that has not streamed in does not take its resident siblings back to their parent; a node with no resident ancestor SHALL be counted blank (zero while the roots, the tiles at the render floor of LOD-011, are resident; a floor tile that has not arrived is blank, there is no coarser stand-in). A node SHALL carry the quadrants of its tile that it draws, as a mask of four bits (bit k for child k of the tile's children, `0b1111` the whole tile, the default); the fragment stage SHALL discard the fragments of a terrain or water node whose tile coordinates lie in a quadrant the mask leaves out, after the derivatives of the fragment, and a node drawn whole SHALL give the same frame as before the mask existed, drawn by pipelines whose fragment stage holds no `discard` for the mask (the nodes drawn over some quadrants go in their own draws, after the whole ones, through pipelines made with the cut on); the text form of a plan SHALL carry the mask only when it is not the whole tile. The cover SHALL be the plan's own selection with "resident" as the condition for descending, a pure function of the camera, the LOD parameters, the resident set and the cached bounds of the tiles of the newest R (each tile's geometry and height-bounds volume as the plan computed them; the frame path evaluates no height field): from the resident roots (floor tiles), a tile is split while the plan's LOD test says so (the distance to its volume below the level's split distance) and at least one child in view is resident, otherwise the tile is drawn whole; the resident children in view go on down the walk and the tile stands in over the quadrants of the children in view that are not resident; in view means what the plan means (not beyond the horizon, not outside the frustum, not outside the tight cut of LOD-007), and a child that the horizon, the frustum or the cut culls never stops its parent's descent, nor does a tile that is not in R when the bounds are those of R for exactly the camera's position and parameters (the plan never selects it); the leaves, the missing children among them, are then balanced as the plan's are (2:1), and a leaf that is not resident is drawn by its nearest resident ancestor over the quadrant that holds it; the tiles of the cover are the stand-in parent and its resident children side by side, and `plan_covers_view` counts a tile drawn over some quadrants as its drawn children. Known limits, until the missing tile has streamed in: a hairline crack can open along the cut between a stand-in's quadrant and a finer resident sibling (the stand-in has no skirt there), and the level difference across the cut is not held to 2:1 where the missing child lay beside finer tiles. With every tile of R resident the cover of a camera SHALL equal the plan of that camera, node for node and level for level, whatever the camera's direction, every tile drawn whole; with tiles missing it is the deepest resident tiles and never blank, and always a subset of the resident tiles. A plan made for exactly the frame's request with every node resident SHALL be drawn unchanged, so once plans have settled the frame equals the synchronous frame. The wants of a frame loop SHALL be the nodes of the newest delivered plan (the draw set) and the newest delivered R, handed to the residency manager (STRM-017); a loop that has not yet received R asks for the draw set alone.

The cover SHALL apply the ceiling of the residency set's bounds (LOD-008, ADR 0074) as the plan does: a tile whose children the ceiling forbids is a leaf (it is drawn when it is in view), and the leaves are clamped to the ceiling after the balance, so that with every tile of R resident the cover is the plan node for node on a field with tiles too steep to morph.

Verify: A, C
Status: active
Source: ADR 0032 point 5, ADR 0031 point 3, optimization review item A, STRM-002, LOD-007, CON-03, CON-14, CON-22, LOD-011, ADR 0062, SPIKE-18 (2026-10-20)

#### Scenario: Same plans as the synchronous loop
- **WHEN** a fixed camera script runs with a worker that finishes one plan between frames
- **THEN** every plan delivered equals the synchronous plan of the camera it was requested for, in request order, and with the camera still the frame is the synchronous plan

#### Scenario: Thread count
- **WHEN** the same cameras are planned on 1, 2 and 8 worker threads
- **THEN** the plan hashes are equal, and equal to the synchronous plans

#### Scenario: Latest request wins
- **WHEN** four requests arrive while the first plan runs
- **THEN** the first and the last are planned, the two between are counted as superseded

#### Scenario: Frames in flight
- **WHEN** a loop submits frames to a GPU that finishes a frame every third submission
- **THEN** frames in flight never exceed the bound, the peak reaches it, the waits are counted, and a GPU that keeps up never makes the loop wait

#### Scenario: Stand-ins
- **WHEN** some tiles of a plan are not resident
- **THEN** each such node is drawn by its deepest resident ancestor over the quadrant that holds it, no part is drawn twice (a tile lies under another only beside the quadrants the other draws), the tiles are in the draw order of REND-089 (nearest first by their volumes in the cached bounds), and origins and matrix follow the frame's camera

#### Scenario: Cover
- **WHEN** only the roots are resident, or part of a plan's tiles with their ancestors
- **THEN** the cover holds resident tiles only, none under a quadrant another draws, serves every node of the full plan from above or below, and is the same for the same inputs

#### Scenario: A missing tile keeps its siblings
- **WHEN** the cover is made with R resident except one leaf in view and what is under it
- **THEN** its resident siblings are drawn at their level or finer, their parent is drawn over the missing leaf's quadrant only, and with R complete every tile is drawn whole

#### Scenario: The quadrants on the screen
- **WHEN** a node is drawn over one quadrant, over each of the four and over two
- **THEN** the pixels of the four single quadrants partition those of the whole node, each covers the centre of its own quadrant (child k = 2 times the x half plus the y half) and no other, and two quadrants cover the union of theirs

#### Scenario: Jump
- **WHEN** the camera jumps with the plan of the new place still on the worker
- **THEN** frame 0 draws a cover without evaluating the field, the worker's plan arrives later and is drawn with stand-ins, and once its tiles are resident the frame is the synchronous plan

#### Scenario: Stale plan
- **WHEN** the camera moves by 0.9 or 1.1 times the limit, or turns by 0.4 or 0.6 degrees, or the frame size or view differs
- **THEN** the plan is usable below the limit and unusable above it, and for a different size or view

#### Scenario: Origin heights on workers
- **WHEN** a cold plan is made with four threads
- **THEN** its origin heights are evaluated on more than one thread, once per node, a warm plan evaluates none, and the plan equals the single-threaded one

#### Scenario: Pipelined image
- **WHEN** the terrain scene runs through the pipelined loop from a cold start, and after a jump to another view
- **THEN** the first frame is a cover and the image the loop settles on equals the synchronous path's

#### Scenario: The cover is the plan with R resident
- **WHEN** every tile of R of a position is resident and the cover is made for the ten standard views and for a rotation script (0.2 to 15 degrees a frame, pitch changes) at that position
- **THEN** the cover equals the plan of the same camera, node for node and level for level

#### Scenario: Partial residency
- **WHEN** a third of R's leaves (with their ancestors) is resident, with or without cached bounds
- **THEN** the cover holds resident tiles only, no tile under a quadrant another draws, and every node of the plan has a cover tile at it, above it or below it

#### Scenario: A plan that does not cover the frame
- **WHEN** a frame's camera is turned away from the plan's camera so that the plan does not cover its view, and again by small steps
- **THEN** the frame draws the cover (the plan of its own camera) where the plan does not cover the view and the plan where it does, exactly as `plan_covers_view` says, and no node of the frame's own plan is drawn coarser than the plan draws it or missing

#### Scenario: Cold start at the floor
- **WHEN** the orbit view is drawn from a cold start without a pre-fill, and then with the pre-fill of STRM-021
- **THEN** the start-up load of STRM-001 makes all 384 floor tiles resident before frame 0 (from the pack with the pre-fill, generated without it, a visible cold-start cost that is reported), so no frame is blank in either case

### Requirement: STRM-017 Managed frame loop
The frame loop SHALL be driven by the residency manager. Each iteration SHALL (1) hand the manager the wants (STRM-016): the draw set D of the newest delivered plan and the residency set R of the newest delivered worker result, and the prefetch set of the newest delivered worker result capped by the free share (STRM-018; empty when the loop has no prefetch source or the camera is not travelling); (2) execute the changes of the resident set on the renderer: a tile that became resident is written to the slot the manager assigned (`upload_at`) within the per-frame upload budget (STRM-006: the finished tiles wait in class order and the rest stay finished-but-not-placed for a later frame), an evicted tile is forgotten, and the renderer decides nothing about placement; (3) draw from the tiles the renderer holds. The manager's capacity SHALL be the renderer's pool, in slots (STRM-006), so that what the manager places the renderer can hold. The loop SHALL report, for every frame it draws, the counts of its iteration after the time columns (TEST-012): `resident`, `in_flight`, `queued`, `dispatched`, `cancelled`, `blocked`, `evicted`, `uploaded`, `degraded`, `upload_bytes` (tile bytes written), `deferred` (finished tiles waiting for the budget) and `node_bytes` (the frame's node-record bytes, STRM-006). The prefetch counts of a frame (wants after the cap, prefetch requests cancelled) are carried in the frame's counts but are not log columns. The one-shot streamed path (`--stream`) SHALL use the same manager with D from the plan and R of the camera position selected on the plan's cache, and SHALL draw the same meshes as the synchronous path; it has one camera and no travel, so its prefetch set is empty (STRM-018). No golden, plan count or mesh version changes with the wiring: once the plans have settled, the image of the managed loop equals the synchronous frame.

Verify: A, C
Status: active
Source: ADR 0031 points 2, 3, 4 and 6, ADR 0032 point 5, ADR 0033 points 1-3 and 9, STRM-005, STRM-006, STRM-007, STRM-015, STRM-016, CON-03, CON-04

#### Scenario: Wants from the worker
- **WHEN** the plan and R of a position are delivered
- **THEN** the next iteration's wants are exactly that plan's nodes in tile order (the plan draws nearest first, REND-089; the streaming priority stays the tile order) and that R's tiles with their distances, and a rotation that delivers only a new plan leaves the residency wants unchanged

#### Scenario: Per-frame counts
- **WHEN** the pipelined terrain scene runs on the software adapter with `--out-dir`
- **THEN** its per-frame log has the time columns followed by the twelve count columns (the nine of the scheduler, then `upload_bytes deferred node_bytes`), the last frame shows resident tiles in slots and no blocked or degraded tile, and the run summary reports the slots resident of the pool

#### Scenario: Streamed equals synchronous
- **WHEN** the terrain scene runs with `--stream`
- **THEN** the image equals the synchronous scene's image bit for bit

#### Scenario: Pipelined equals synchronous
- **WHEN** the terrain scene runs through the managed loop from a cold start and after a jump
- **THEN** the loop settles on the synchronous frame of the last view

### Requirement: STRM-018 Prefetch along travel
The prefetch set (STRM-005 class 3) SHALL be computed from the camera's recent translation only, on the injected clock: the position history of the last `window_ms` gives a velocity, the camera is predicted `look_ahead_ms` ahead along it, and the set is R of the predicted position minus R of the current position, ordered coarse before fine and nearer to the predicted position first. The prediction SHALL be a pure function of the sequence of `(time, position)` samples: no view direction, yaw or pitch rate enters it, so a rotation at a fixed position (zero velocity exactly) and a stationary camera produce an empty set and no request. The predicted displacement SHALL be capped (`max_distance_m`), a descent SHALL NOT be extrapolated below `min_altitude_fraction` of the current altitude, and a speed below `min_speed_mps` SHALL predict nothing. A step between consecutive samples larger than `teleport_base_m + teleport_altitude_fraction * altitude` SHALL be a teleport: the history is cleared and nothing is extrapolated from the old direction. The set SHALL be computed on the plan worker after R, on the plan's cache, never on the frame, and SHALL be a pure function of the two positions (the same for any thread count, CON-14). The managed loop SHALL hand the manager only as many missing prefetch tiles as there are free slots in the main pool (tiles already resident cost nothing), so a full share makes no prefetch request; the free count is that of the end of the previous iteration, so the bound that holds at every instant is the streamer's own (prefetch dispatches only into a free slot and the manager never evicts R or D for it, STRM-005). When the prediction changes the manager cancels the prefetch requests that left the set (`cancelled_prefetch`). The constants (`PrefetchConfig`: look-ahead 2000 ms, window 400 ms, minimum speed 0.5 m/s, distance cap 50 km, minimum altitude fraction 0.5, teleport step 500 m plus 10 % of the altitude) are conservative starting values; ADR 0031's owner question 2 (how far ahead) SHALL be decided from the first dive and teleport measurements by changing these constants only.

Verify: A
Status: active
Source: ADR 0031 points 2.3, 3 and 5, ADR 0032, STRM-005, STRM-015, STRM-017, CON-03, CON-14

#### Scenario: Rotation prefetches nothing
- **WHEN** a camera with its prefetch source on turns 360 degrees at a fixed position, R resident
- **THEN** the velocity is exactly zero, the prefetch set is empty and no request is made or cancelled

#### Scenario: Travel prefetches ahead
- **WHEN** the camera travels in a straight line at 600 m/s over a fixed script with the same machine speed, with and without the prefetch source
- **THEN** with it at most half as many draw-set tiles are first seen missing as without, and more are already resident when they first appear

#### Scenario: Free share only
- **WHEN** the share is too small for R and the camera travels
- **THEN** in every frame the missing prefetch tiles wanted number at most the free slots, none while no slot is free, and no frame is over the share or blank

#### Scenario: Direction change and teleport
- **WHEN** the camera turns round, or jumps farther than the teleport step
- **THEN** after turning round the queued prefetch requests that left the set are cancelled; after a jump the velocity is reset, nothing is predicted and the prefetch wants are empty within three frames

#### Scenario: Off the critical path and deterministic
- **WHEN** a frame is begun with a predicted position
- **THEN** it evaluates no height field; the set arrives with R from the worker and equals R-ahead minus R-here, identical on 1, 2 and 8 threads

### Requirement: STRM-019 Scheduler work follows changes
The frame thread's scheduler work in a frame (collecting completions, applying the wants, queueing requests, making room, dispatching) SHALL be proportional to what changed since the previous frame (the tiles added to or removed from a request class, the completions, the requests that start, the evictions they need), not to the size of the wants. A frame in which nothing changed SHALL touch no element (the scheduler counts the elements it reads in sequential passes and the elements it writes, `SchedWork`, CON-20); a frame in which the draw set turns (the plan changed, R did not) SHALL write no tile of the residency or prefetch class and read only the draw set; a frame in which c tiles join or leave R SHALL write a number of elements proportional to c (times the levels climbed), independent of how many tiles R holds, plus one sequential pass over the lists that differ; a priority change alone SHALL write no tile of a class and re-order no request that nothing reads. The requests, their order, the cancellations, the evictions and the answers of every frame SHALL be those of a scheduler that recomputes everything from the wants each frame (STRM-005, STRM-007, CON-14): the order does not depend on how the wants were handed over (all lists every frame, or only those that changed), the spawner or the thread count. The residency manager SHALL fit the wants to the pool (STRM-006, STRM-007) only when R with the closure of D could exceed it, and when the pool holds them SHALL report the numbers of the pure fit without running it. The frame thread's scheduler time (`scheduler_ms`, TEST-012) is reported per frame; its target is a p99 of at most 2 ms in every streaming scene, tracked in the perf window (a time budget is measured on the reference machine only, CON-20).

Verify: A
Status: active
Source: perf window 1 (2026-10-16), M4 fix F2, STRM-005, STRM-007, STRM-017, CON-14, CON-20, ADR 0031

#### Scenario: Settled frame
- **WHEN** every tile of R is resident, nothing is queued or running and the wants do not change, for R of N and of 4N tiles
- **THEN** a scheduler frame reads and writes no element, through the streamer and through the managed loop (still camera, 30 frames)

#### Scenario: Turn
- **WHEN** the camera turns at a fixed position with R resident (the plan changes every frame, R does not)
- **THEN** no tile of the residency or prefetch class is written in any frame, the reads are those of the draw set, and nothing is requested or cancelled

#### Scenario: Changes proportional to c
- **WHEN** c = 1, 10 and 100 finest tiles are removed from R, or c finer tiles are added below its leaves, with R of N and of 4N tiles
- **THEN** the elements written are at most 4c (removal) or 8c (addition, including the requests that start) and are the same for N and 4N, and the elements read are those of one pass over R and the c tiles

#### Scenario: Same decisions as the full recomputation
- **WHEN** the scripted runs (streamer alone with pools that hold R, that are smaller than R, with failures; the managed loop with prefetch, an upload budget and pools smaller than R) are replayed
- **THEN** the full per-frame record (answers, counts, dispatch order, resident changes, written tiles) equals the digests taken from the scheduler that recomputed everything every frame

### Requirement: STRM-020 Dispatch follows the generation pool
The number of tile jobs the scheduler lets run at once (`StreamConfig::max_in_flight`) SHALL equal the number of threads of the tile generation pool, derived from it (`GenWorkers`) and not stated separately; the default is the terrain share (BUDG-003; 6 on the reference machine, an example), which the rig then holds as its ceiling. `--gen-workers N` and `--gen-reserve N` override the share, uncapped: N workers, or the machine's hardware threads less N, never below one worker and never above the hardware threads (`GenWorkers::workers_for(cores, reserve)`, a pure function; perf window 2), a parameter of the pipelined loop and the streaming perf scenes (`--gen-reserve 0` gives a worker per hardware thread; an override's log records `pool: override N (share S)` and its console marks the frame verdicts as not at the BUDG-003 share), and the plan worker's threads are not part of it. The reserve and the size change when jobs run, not what is requested or in which order, so no result depends on them (CON-14). While requests wait, every frame SHALL refill every free place so that the jobs in flight equal the limit, in the order of the request queue (STRM-001, STRM-005), and a worker that finishes between two frames SHALL NOT idle until the next frame: the scheduler hands the spawner `queue_ahead` jobs beyond the running ones (`--gen-ahead N`, default the worker count in the application, 0 in `StreamConfig::default()`), dispatched in queue order and cancelled like any other job (a queued job stops at its start). The jobs handed over at once are `max_in_flight + queue_ahead`; the order of requests SHALL be a function of the wants, the resident set, the failure times and that limit, not of the spawner or the thread count (CON-14), and the cancellation, teardown and failure semantics of STRM-005 are unchanged. With a held demand larger than the pool can finish, the tiles generated per second SHALL be at least 80% of workers divided by the job duration for 4, 8 and 20 workers, where refilling at frame boundaries alone reaches about half of it for jobs just longer than a frame. The generation workers SHALL run at below-normal OS priority by default (`--gen-priority below-normal|normal`; ADR 0046): each worker thread sets its own priority before its first job (`ThreadPool::with_priority`, carried by `GenWorkers::priority`; Windows `SetThreadPriority(THREAD_PRIORITY_BELOW_NORMAL)`, Linux `setpriority` with nice +5 on the thread; a platform without the call, or a refusal, leaves the worker at normal priority and the pool working), so that the OS gives the frame thread its core back when both want it, which a reserve of cores alone does not give it once other processes or the driver's threads take the reserved cores (the ablation of docs/learnings.md, "Generation workers at below-normal priority"). A priority changes when a thread runs, never what it computes: the size, the job limit, the request order and every result are the same at either priority (CON-14), the pool's workers read back the priority they were built with (`priority::current`), and the calling thread keeps its own. The session log records it in `protocol.gen`. The default limit depends on the machine, so a run that must be reproducible (CI, goldens, a perf comparison) pins `--gen-workers` and `--gen-ahead`.

Verify: A
Status: active
Source: ADR 0092, perf window 2 (2026-10-16), M4 fix, perf window 3 and F10 (ADR 0046), STRM-001, STRM-005, TEST-018, ADR 0031, ADR 0032, CON-04, CON-14

#### Scenario: In flight equals the job limit, every worker busy
- **WHEN** a demand larger than the pool is held on N = 4, 8 and 20 model workers
- **THEN** from the first frame the jobs in flight equal N plus the queue ahead and N workers are busy in every frame in which requests wait, and from the second frame each frame dispatches exactly the jobs that completed since the last

#### Scenario: Throughput follows the generation model
- **WHEN** the same demand, and the dive script, run on workers of 18 ms a job with frames of 1/60 s
- **THEN** the tiles per second are at least 80% of N / 18 ms (N = 4, 8, 20 for the held demand; 8 and 20 for the dive), and with no queue ahead (the previous refill) fewer than 70% of it

#### Scenario: Same order for the same limit
- **WHEN** wants that move are run with limits 8 + 0, 4 + 4 and 2 + 6
- **THEN** the dispatch order is identical

#### Scenario: Teardown with a full pool
- **WHEN** the streamer is dropped with N running and as many queued jobs
- **THEN** no job loads a tile afterwards and none is left waiting

#### Scenario: Default pool size
- **WHEN** the pool size is derived for 1 to 64 hardware threads and reserves of 0 to 70
- **THEN** it is the threads less the reserve, one when the reserve covers them all, never above the threads (18 workers for 20 threads and a reserve of 2, 2 for 4); the machine's default is its terrain share with as many jobs queued as workers, and `--gen-workers` overrides both, with the override and the share in the log (`pool: override 18 (share 6)`) and the console line that the frame verdicts are not at the BUDG-003 share

#### Scenario: Workers read back their priority
- **WHEN** a pool is built with below-normal priority, and one with the default, and each runs jobs that read the priority of their thread
- **THEN** on Windows and Linux every job of the first reads below normal and every job of the second reads normal, the thread that built the pool is unchanged, and `GenWorkers` of equal size give equal job limits at either priority

#### Scenario: Option
- **WHEN** the options are parsed without `--gen-priority`, with `below-normal`, with `normal` and with another value
- **THEN** the pool's priority is below normal, below normal, normal, and the last is an error naming both values

### Requirement: STRM-021 Pre-filled coarse tiles
The bake step SHALL also write the finished render tiles of levels `F..=N` (F the render floor, LOD-011, default 3, `--floor-level N` on `generate --prefill-dir` too; default `N = 4`, 1,920 tiles; `--prefill-levels N` names N, 0 disables, an N below F writes nothing and says so; F is the effective floor min(floor, max_level) of the run, as in LOD-011; at most 8) into the tile pack of the bake, as records of kind 2 (`Kind::Mesh`) with the existing record format and the ADR 0018 mesh key of the tile (`mesh_key_inputs`: field, tile, cells, skirt fraction, `MESH_VERSION` and the climate version word) plus one output parameter naming the form of the stored tile (the compact form, 1; a tile below the render floor is never stored or looked up, and a floor below 3 is refused, because levels 0-2 have no compact form), so that no existing key, record format or version changes. The payload SHALL be the tile exactly as the generators build it, every `f32`, `u16` and `f64` bit (`codec version | form | cells | raw length | LZ4 block`), and SHALL decode to a tile equal to the generated one (payload version 3 since MESH_VERSION 8: the compact form is the slot of GEN-025; a payload of the former vertex form (form byte 0) is refused naming it; a version-1 or version-2 payload is refused naming the version, and records written under MESH_VERSION 7 are unreachable because `MESH_VERSION` is part of the key, so a pack pre-filled under version 7 yields only misses, `missing_tiles` lists every tile and the pre-fill writes the tiles again; the stale records stay in the pack until compaction, ADR 0029); a payload that is short, of another version or form, of cells that are not a power of two from 2 to 1024, of a wrong raw length or damaged SHALL be refused naming what is wrong, and the decoder SHALL NOT allocate more than the cells allow. A pre-filled tile SHALL equal the tile the streamer generates on demand for the same field, cells and finest level, bit for bit, whatever the number of threads that wrote it (CON-14): tiles are generated on any number of threads, coarsest first, and appended in the fixed order level, face, row, column, so the bytes of the pack do not depend on the thread count. A tile at or below the run's finest level SHALL NOT be stored or looked up (until ADR 0062 its key was the finest-level class of GEN-010; nothing was ever stored under it, so the removal of the class cannot make a record answer for a tile whose key changed), and a pre-fill that reaches it, or goes deeper than 8, SHALL be refused before it writes. The pre-fill SHALL be idempotent: a tile the pack already holds under the current key whose payload decodes is skipped, a run that finds none missing opens no writer and changes no byte or file time, a deeper run adds only the new levels, and a record that does not decode counts as missing and is written again (the newer record wins). `generate --global-dir D` SHALL pre-fill after the bake and print the tiles, payload bytes, growth of the packs and wall time; `generate --prefill-dir D --global-res N [--prefill-levels L] [--threads T] [--cells C] [--finest-level F] [--tile-format F]` SHALL pre-fill an existing bake in place and refuse a store that holds no bake of that definition and size. The streamer's tile source (`MeshSource`) SHALL take a tile of level 8 or coarser from the pack when the pack holds it under the current key and generate it otherwise (a cache degrades to a miss: a damaged record, another version, another field, other cells or the other form is a generation, never an error), and a world opened `cold` SHALL never read a tile from the pack (the cold reader of `dive-cold`, TEST-019). Pre-filled tiles are caches evicted with their bake (ADR 0045 point 1) and are not read by `verify-cache` or `verify-global`, which report them as records of another kind.

Verify: A
Status: active
Source: owner (2026-10-16, option A), ADR 0045 point 3, ADR 0018, ADR 0019, STRM-008, STRM-003, CON-05, CON-13, CON-14, M4 fix queue (F9), LOD-011, GEN-025, ADR 0062

#### Scenario: Codec
- **WHEN** compact tiles (level 4, cells 16 and 32) are encoded and decoded, a payload of the former vertex form is decoded, and hostile payloads are decoded
- **THEN** every bit of the tile comes back, and a short payload, another version or form, bad or huge cells, a wrong raw length and a damaged block are each refused naming the cause without allocating by the claim

#### Scenario: Keys
- **WHEN** the key of a tile is made for another field, other cells or another tile
- **THEN** it differs

#### Scenario: Idempotent and thread-independent
- **WHEN** levels 3-4 are pre-filled on one thread and on five, the pre-fill is run again, and a deeper one is run
- **THEN** the pack files of the two runs are byte-identical, every stored tile equals the generated one, the second run generates and writes nothing and touches no file, and the deeper run adds only the new levels

#### Scenario: Limits and misses
- **WHEN** a pre-fill reaches the run's finest level or goes deeper than 8, and a store pre-filled for one field is read for another seed, other cells or a finest tile
- **THEN** the first is refused before writing anything and the others are misses

#### Scenario: Damaged record
- **WHEN** a record under a tile's key holds a payload that does not decode
- **THEN** the tile counts as missing, a repeated pre-fill writes it again and the newer record is the one read

#### Scenario: The streamer reads the pack
- **WHEN** a bake of an eroded-field world is pre-filled to level 4 through `generate`, and the streamer's tile source loads tiles of levels 3-4 and a level-5 tile
- **THEN** the level 3-4 tiles are taken from the pack and equal the generated ones (also through the staged, cancellable path), the level-5 tile is generated, a cold reader of the same store reads none from the pack and builds the same tiles

#### Scenario: The commands
- **WHEN** `generate --global-dir` bakes with `--prefill-levels 3`, `--prefill-dir` pre-fills an existing bake to level 3, then 4, then 4 again, and the options are misused
- **THEN** the reports count 384 then 1,920 tiles with 384, 1,536 and 0 written, the last run grows the packs by 0 bytes, `--prefill-levels 0` is disabled, and a missing `--global-res`, a store of another size, a depth over 8, a finest level inside the pre-fill and a clash with another command are each refused naming the cause

#### Scenario: A pack pre-filled under an older mesh version
- **WHEN** a pack holds records written under MESH_VERSION 7 keys with version-2 payloads and the tiles of levels 3 to 4 are looked up and pre-filled
- **THEN** every lookup is a miss, a version-2 payload is refused even under the current key, the pre-fill writes every tile again and the new records decode to the generated tiles

#### Scenario: Floor and levels
- **WHEN** a pre-fill with floor 3 and N = 4 runs, and one with floor 0 is requested
- **THEN** the pack holds 1,920 tiles, none of levels 0-2, every stored tile equals the generated one, and the floor 0 pre-fill is refused before it writes (levels 0-2 have no compact form)

#### Scenario: The floor on the command line
- **WHEN** `generate --prefill-dir D --global-res N --floor-level 0 --prefill-levels 1` and the same with `--floor-level 3` run, and `--floor-level 5` with `--finest-level 4` is given
- **THEN** the first is refused naming the floor below level 3 and the compact format, the second (N below F) writes nothing and says so, and the third is refused naming 5 and 4 (LOD-011)

### Requirement: STRM-022 Tile load counters
The streamer, the block source, the tile pack and the streaming perf scenes SHALL record what a tile's load costs and where it goes, as readings that no decision reads (the request order, the dispatch, the cache contents and every result stay a function of the wants, the resident set, the failure times and the limits, CON-14): (1) the streamer SHALL log every tile job that ran its load (`Streamer::job_log`, `JobSample`): the microseconds from dispatch to start, the microseconds of the load, the number of loads inside their source when it started (itself included), the tile's level, and whether it produced a tile; a job cancelled before it starts is not logged; (2) the stored-bake reader (`StoreSource::stats`) SHALL count its shared-cache lookups and hits, the blocks pushed out of the cache for the budget, the lookups that found a block another thread was still decoding, the decodes, and the nanoseconds all threads together spent on the cache lock, fetching a block's record and decoding it, with `shared_lookups - shared_hits = decodes` when no read fails and `evictions = decodes - budget` once the budget is exceeded, and SHALL expose per thread the nanoseconds spent getting blocks and the blocks it decoded (`thread_block_wait_ns`, `thread_block_decodes`); a read inside the block the thread read last SHALL touch no shared counter or lock; (3) the tile pack SHALL count its lookups, those that found a record and the nanoseconds they took (`TileStore::read_stats`); (4) the world's terrain SHALL count the pre-filled tile lookups that reached the pack, those that found the tile, the lookups skipped for a tile too deep to be stored, their nanoseconds, the fields built, and the jobs' own block wait and decodes (`WorldTerrain::counters`); (5) each streaming perf case SHALL write into its log, for the measured frames, the `load_` counts of those readings (`load_jobs`, the median, p99, maximum and sum of the load time and the median, p99 and sum of the queue wait, the median load time by concurrency band and by level band, the block cache's decodes, lookups, hits, evictions, waits, lock, fetch and decode time, residency and budget, the decodes and lookups per 1000 tiles, the pack's and the pre-filled lookups' counts and time, the jobs' block wait and decodes, the fields built, and the start-up load of the roots before the first frame: `load_startup_roots`, their number, and `load_startup_roots_ms`, the milliseconds it waited for them, a reading of the cold start) and, in a run that is not a smoke run, a CPU calibration before and after the case (`load_calib_before_*`, `load_calib_after_*`: a fixed ALU kernel's time alone, and its median and maximum time on as many threads as the generation pool has at once, the same value computed on every call); (6) the regression comparison SHALL record these counts and SHALL NOT report a change of any count named with the prefix `load_`, nor judge any budget by one.

Verify: A, C
Status: active
Source: perf window 3 (2026-10-16), M4 fix F11, STRM-014, STRM-020, STRM-021, TEST-012, TEST-018, CON-14, CON-20, LOD-011

#### Scenario: The job log counts jobs, levels, outcomes and concurrency
- **WHEN** jobs run on a manual spawner, with a source that fails one level, with a job cancelled before it starts, and on a pool of four workers whose loads meet at a barrier
- **THEN** one sample is logged per job that ran (the dispatched count), the levels are those of the dispatched tiles, a failed load is not `done`, a cancelled job is not logged, loads one at a time have concurrency 1 and four loads inside the source together give a sample with concurrency 4 and none above

#### Scenario: The block source counts its cache exactly
- **WHEN** one thread reads a grid through a cache of five blocks, and eight threads read it through a cache that holds every block
- **THEN** the lookups are the hits plus the decodes, the evictions are the decodes beyond five, nothing waited for another thread, the thread's decodes equal the source's, and with the roomy cache every block is decoded once with no eviction and no more waits than hits, every read returning the stored bits

#### Scenario: The pack counts its lookups
- **WHEN** blocks are decoded through a store and a key it does not hold is asked for
- **THEN** the store counts one lookup that found a record per decode, and the missing key one lookup that found none

#### Scenario: The pre-filled lookups are counted
- **WHEN** pre-filled tiles of levels 3-4 are loaded through the streamer's source, then a level-5 tile and a level-9 tile
- **THEN** each tile loaded on the pack's world is a lookup and a find, the cold reader counts none, the level-5 tile is a lookup without a find, the level-9 tile is skipped without a lookup, and the pack saw at least those lookups

#### Scenario: The load counts are a pure summary
- **WHEN** fixed jobs and counters are summarised
- **THEN** the medians, tails, sums, bands and per-1000 figures are those of the inputs, every name has the prefix `load_` and none repeats, no jobs give zeros, the calibration kernel gives the same value for the same work and reports its thread count, and a comparison of two logs that differ only in `load_` counts reports no changed count

#### Scenario: A smoke log carries the counts
- **WHEN** the streaming scenes run in smoke mode on the software adapter
- **THEN** every log has the job, block, pack, pre-fill and field counts, the pack's lookups are at least the block decodes, and no calibration

### Requirement: STRM-023 Ocean blocks in the store
The ocean-connectivity channel of a bake (GEN-022) SHALL be stored beside its sample blocks as blocks of a record kind of their own (`Kind::GlobalOcean` = 4): block `b` of a grid of `res = B << L` cells per face edge is the level-`L` tile `b`, holding its `(B + 1)^2` bits, row-major (`k` fastest), the first vertex in the lowest bit of the first byte. The payload SHALL be `codec version (u8 = 1) | B (u32 LE, a power of two up to 1024) | raw length (u32 LE, ceil((B + 1)^2 / 8)) | LZ4 block`; decoding SHALL give back every bit exactly and SHALL refuse a short payload, another version, a `B` outside the limit, a wrong raw length, a damaged block and a bit set beyond the last vertex, without allocating more than `B` allows, and the encoder SHALL refuse what the decoder would. The content key SHALL be the ADR 0018 encoding with kind 4, the implementation id `cpu-ocean-connectivity-v1`, `GLOBAL_VERSION`, the block's tile, the bake's stage key as its source, `B` under tag 1, `res` under tag 4, the area threshold (the bits of the `f64` fraction of the body's surface, WDEF-006) under tag 7 and an empty read set; two blocks, another `B`, `res`, seed, body or threshold SHALL have different keys, the sea nodes of the definition SHALL reach the key only through the threshold and SHALL NOT change the stage key or a sample block's key (the sea is not an input of the bake), and the key SHALL have a pinned known answer. The node set id and the liveness rule of an ocean block are those of the sample blocks (STRM-012, STRM-013). `build_global` SHALL analyse every block it bakes on the worker thread that baked it while the block is in memory, decode and analyse (in batches bounded as the bake's) the blocks it did not bake, merge the reports, and write the ocean blocks the store lacks from a second pass over the stored blocks; a build that finds every ocean block under its current key SHALL recompute nothing, and another threshold SHALL add its channel without baking again. A `StoreOceanSource` SHALL read the stored channel as an ocean lattice (it finds a vertex's block through the canonical layout, keeps a bounded number of decoded blocks and names a missing or damaged block and its key). `verify_global` SHALL decode ocean blocks first, treat a record under another key as stale (explained when its versions or node set id differ), and compare a record under the world's key bit for bit with the channel recomputed from the stored sample blocks, naming the tile, pack, offset and first differing vertex. `generate --global-dir` SHALL print the channel's blocks written and already stored, its sea components and oceans, the threshold, the time beyond the bake, the analysis thread time inside it and the merger's bytes. Stored bakes and meshes of `GLOBAL_VERSION` 3 are unreachable under the new keys (no `MESH_VERSION` change).

Class (ADR 0035): the storage of GEN-022's **field**; bound: exact, every bit. Ocean blocks of an older threshold stay live (liveness judges versions and node set only) until compaction drops them with their bake.

Verify: A
Status: active
Source: ADR 0041 point 2, ADR 0018, ADR 0019, ADR 0026, ADR 0027, STRM-012, STRM-013, CON-05, CON-14

#### Scenario: Codec
- **WHEN** ocean blocks of 1 to 32 cells are encoded and decoded, a one-cell block is written out by hand, and hostile payloads (short, another version, hostile cells, wrong raw length, cut, a spare bit set) are decoded
- **THEN** every bit comes back, the bytes equal the documented layout, and each hostile payload is refused by name without allocating

#### Scenario: Keys
- **WHEN** an ocean key is computed for another tile, `B`, `res`, seed, body or threshold, and for a definition that sets the sea
- **THEN** it differs for each, equals the key of the same threshold set in code, the sample block keys and the stage key do not move with the sea, and the known answer is pinned

#### Scenario: Build, reuse and read
- **WHEN** a bake is built twice, then read back through the store source, and built again with another threshold
- **THEN** the second build writes nothing and recomputes no table, the stored channel equals the in-memory computation and the serial reference at every vertex, the third adds the new channel without baking, and one thread or three give the same payloads

#### Scenario: Verify
- **WHEN** a store with a flipped vertex, a damaged ocean block and a block of another threshold is verified
- **THEN** the first is a mismatch naming its vertex, the second is unreadable, the third is stale, and a missing sample block is named by the table computation

### Requirement: STRM-024 Helper threads of a tile job keep the job's priority
Threads a tile job starts (the parallel block reads of `WaterBook::fill`) SHALL set the priority the job runs at before they read; a new thread starts at normal priority and would otherwise take cores from the frame thread that the below-normal workers leave it (STRM-020). A platform without priorities leaves them at normal.

Verify: A
Status: active
Source: perf window 7 dive frames 65-112 (spikes of 53-61 ms with 36 jobs in flight), STRM-020

#### Scenario: A fill in a below-normal job
- **WHEN** a thread at below-normal priority fills the water of a tile
- **THEN** every field query of the fill runs on a thread at below-normal priority

### Requirement: STRM-025 The water summary in the store
The coarse level of W (GEN-024) of a bake SHALL be stored beside its blocks as one record of a kind of its own (`Kind::GlobalWaterSummary` = 5), filed under the root tile of face 0. The payload SHALL be `codec version (u8 = 2) | res (u32 LE) | B (u32 LE) | raw length (u32 LE, 7 x 6 (res / d)^2) | LZ4 block` of the flag bytes of all cells, their band elevations as a byte-shuffled little-endian `f32` plane, then their floors as a plane of low bytes and a plane of high bytes (version 1, ADR 0058, had no floor plane and is refused); decoding SHALL give back every flag, every elevation and every floor bit for bit and SHALL refuse a short payload, another version, a resolution above the tiled limit, a block size that makes no summary or a header that implies more than `6 * 1024^2` cells (all before allocating), a wrong raw length, a cut or damaged block and a flag bit the version does not know. The content key SHALL be the ADR 0018 encoding with kind 5, the implementation id `cpu-water-summary-v2+cpu-ocean-connectivity-v1+cpu-wet-floor-v1` (the summary is a function of the floor, so renaming the ocean or floor implementation renames the summary), `GLOBAL_VERSION`, the root tile of face 0, the bake's stage key as its source, `B` under tag 1, `res` under tag 4, the ocean area threshold under tag 7 and an empty read set; another bake, grid, `B`, seed, body or threshold SHALL have another key, the sea level and liquid of the definition SHALL NOT enter it, and the key SHALL have a pinned known answer. The liveness rule is that of the sample blocks (STRM-013). `build_global` SHALL write the summary after the ocean channel and the floor blocks (STRM-032), from the stored sample blocks and floor blocks in batches bounded as the ocean passes, when the store lacks it under its current key, and SHALL recompute nothing when it has it: a store with the blocks, the ocean channel and the floor blocks and no summary under the current key gains only the summary (the migration of a store built before this requirement, idempotent: a version-1 summary is under another key and stale), and another threshold adds its own without baking again. `load_water_summary` SHALL name the record, its key and the command (`generate --global-dir DIR`) when the summary is missing, damaged or of another shape, and the viewer SHALL refuse a store that has the ocean channel and no summary, or no floor blocks (STRM-032), with that message; there is no fallback to the point query. `verify_global` SHALL decode summary records first, treat a record under another key as stale, and compare a record under the world's key cell by cell with the summary recomputed from the stored sample and floor blocks, naming the first differing cell (flags, band elevation and floor). `generate --global-dir` SHALL print whether the summary was written, its bytes and the seconds it took. No `GLOBAL_VERSION` or `MESH_VERSION` change: sample blocks, ocean blocks and tiles keep their keys.

Class (ADR 0035): the storage of GEN-024's **field**; bound: exact, every bit.

Verify: A
Status: active
Source: ADR 0058, ADR 0041 point 2, ADR 0018, ADR 0019, STRM-012, STRM-013, STRM-023, CON-05, CON-14

#### Scenario: Codec
- **WHEN** a summary is encoded and decoded, its header is read, and hostile payloads (short, another version including 1, hostile resolution or block size, wrong raw length, cut, an unknown flag bit) are decoded
- **THEN** every flag, elevation and floor comes back bit for bit (infinities included), the header holds the documented words, and each hostile payload is refused by name without allocating

#### Scenario: Keys
- **WHEN** a summary key is computed for another grid, `B`, seed, threshold, and for a definition with another sea level
- **THEN** it differs for each of the first four, equals the key of the same bake under the other sea level, the record is live by the rule of the sample blocks, a block size that is not the canonical layout makes no record, and the known answer is pinned

#### Scenario: Build, reuse and threads
- **WHEN** a bake is built on one and on three threads, built again, and built with another threshold
- **THEN** the two summaries are equal to each other and to the summary of the in-memory bake, the second build writes no block, ocean block, floor block or summary, and the other threshold adds its own summary without baking

#### Scenario: Migration
- **WHEN** a store holding every record but the summary is built over
- **THEN** no block is baked or analysed again, the summary is written and equals the one a fresh build writes, and a further build writes nothing

#### Scenario: Verify
- **WHEN** a store with one cell flipped, a damaged summary record and another threshold's summary is verified
- **THEN** the first is a mismatch naming the cell, the second is unreadable, the third is stale, and a clean store passes

#### Scenario: The viewer refuses a store without it
- **WHEN** the terrain of a store that has the blocks and the ocean channel but no summary is opened
- **THEN** it is refused naming the summary record and `generate --global-dir`

### Requirement: STRM-026 Refresh of resident tiles
When an item edit changes what some tiles read (the footprint find of the edit, WDEF-007), the streamer SHALL request each resident tile of that set again without dropping it (`Streamer::refresh`): the tile stays resident and served from its slot until the new version arrives, the new version takes a second slot, replaces the old one when its job completes (the loop is told with a new `Added` change) and gives the old slot back. The request SHALL be of the tile's class (draw, residency or prefetch) and, in the residency and prefetch classes, ahead of the other requests of the class (rank 0 instead of the level: an exception to the order of STRM-005, "coarse before fine", for edited tiles only), so edited tiles are not queued behind the rest of R; a draw request has no rank to go ahead of. A resident tile in no class SHALL be evicted instead of refreshed. A tile whose job is running SHALL be told to stop and its result SHALL be dropped. A resident tile that has not been replaced yet SHALL stay marked stale and SHALL be requested again whenever nothing is running for it and something wants it (when its job ended without replacing it, after the retry delay of a failed job, or when it is wanted again after it lost every class), so no tile ever holds a version made from the field before the edit and a failed refresh is never forgotten. A refresh request that is still queued when its tile leaves every class SHALL be dropped and counted as cancelled (the class it was queued under no longer lists the tile); the tile stays resident and stale. While a tile is refreshed it holds two slots (an exception to STRM-006 and STRM-007 that lasts until the new version replaces it, the old slot then returning to the pool); a refresh that finds no free slot waits, and the old version is served meanwhile. The frame loop's edit event (`ManagedLoop::edit`) SHALL forget the plan cache entries (origin height, mesh key, volume) of the found tiles, refresh them and ask for a new plan at the next frame although the camera did not move.

Verify: A
Status: active
Source: SPIKE-13 variant D, ADR 0066, ADR 0021 point 2, M6 plan row E1, window 13 (2026-10-19)

#### Scenario: The old version is served
- **WHEN** a resident tile is refreshed and the job has not finished
- **THEN** the tile is resident in its old slot with its old payload, a second slot is in use, and when the job completes the payload is the new one, in the second slot, and the old slot is back after the frames in flight retire

#### Scenario: Nothing to refresh
- **WHEN** a tile that is resident but in no class, or was never loaded, is named by a refresh, also while a job of the resident one runs
- **THEN** the first is evicted (its job dropped) and the second is left alone, and no request is queued

#### Scenario: A running job
- **WHEN** a refresh names a tile whose job is running, once for a first load and once for a refresh job
- **THEN** the job is told to stop, its result is dropped, and the tile ends with the version of the last field, served all the time if it was resident

#### Scenario: Ahead of the rest of the class
- **WHEN** a refresh of a fine tile and a request of a coarser tile of the residency class are both waiting
- **THEN** the refresh starts first

#### Scenario: A failed refresh
- **WHEN** the job of a refresh fails
- **THEN** the old version is served meanwhile and the refresh is requested again after the retry delay, until the new version replaces the old

#### Scenario: Quiet
- **WHEN** nothing is stale and the wants did not change
- **THEN** a frame scans and updates nothing, also after a refresh has completed, and a refresh counts one unit of work per request it queues (STRM-019)

#### Scenario: The edit event
- **WHEN** an edit event names the resident tiles it changed while the camera stands still
- **THEN** a new plan is delivered although the request did not change, the old tiles are drawn until their refreshes finish, and the frame is the synchronous frame of the new field again afterwards, with every requested refresh counted as a replacement

#### Scenario: The tile leaves every class
- **WHEN** a refresh is queued for a resident tile of a residency set made from a selection (closed under its ancestors) and the wants then change so that the tile is in no class before the request starts
- **THEN** no job starts, the request is dropped and counted as cancelled, the tile stays resident with its old payload, and when it is wanted again the new version replaces it

#### Scenario: Every re-keyed tile is in the edit's set
- **WHEN** a hill is added inside a face, near a face edge, near a cube corner and with a 40 km reach, and the mesh keys of every tile of levels 0 to 5 and of the tiles round the edit down to level 12 are taken before and after
- **THEN** every tile whose key changed is in the edit's set (`planet_editor::feed::edited_tiles`), including the coarse tiles whose region summary covers the whole body (WDEF-008, levels 0 to 2 at Earth's radius), which every edit re-keys

### Requirement: STRM-028 The terrain reads the current definition
A world's terrain SHALL hold its definition as a replaceable shared value and SHALL build every field from a snapshot of it taken when the field is built; a field built before a replacement SHALL keep the definition it was built from (a plan or tile job in flight finishes on the definition it started with, and its keys name it through the item revision and the footprint entries). A replacement SHALL be refused, naming both hashes, when the new definition's base hash differs from the current one's, because the bake the fields read was made from the base. The field of a definition that holds stamps SHALL be the base field with one stamp stage (GEN-026) per layer that holds a stamp, lowest layer first (the layer stack of ADR 0007, then other layer names by name), each at its place in the stack (layers outside it follow the stack's seven, in name order), below the water bound; the field of a definition without stamps SHALL be what it was. The plan worker's residency set SHALL be selected again when the definition's revision changes, whatever the camera did. A caller that edits items SHALL replace the definition first and then name the edited tiles to the managed loop.

Verify: A
Status: active
Source: ADR 0066 points 4 and 5, M6 plan (live definition)

#### Scenario: Swap
- **WHEN** the definition of a shared terrain is replaced by one with a stamp, then by one with a stamp in a second layer, then by one without items
- **THEN** each next field has the stamps of its definition, a field built before the replacement keeps its heights, and the last field equals the first

#### Scenario: Another base
- **WHEN** a definition with another radius is offered
- **THEN** the call is refused and the definition and its revision are unchanged

### Requirement: STRM-027 Authored stage keys
The height key of a tile of an authored stage SHALL chain the stage below (ADR 0066 point 4; the chained height key is the stage key of that point, and `stage_key` of STRM-011 is not used because a stamped tile is a `Kind::Height` record that the mesh key and the tile store chain on): its source SHALL be the key of the same tile, at the same resolution, of the stage it reads (the base first, preferred over a field-wide source key), its generator version SHALL be the stage version, its implementation id the stage's, its output parameters SHALL include the layer name (tag 8) and the layer's index in the stack of ADR 0007 (tag 9, not its priority), and its reads SHALL be the layer's footprint or region summary entries of the tile (WDEF-007, WDEF-008) plus the nodes the stage reads. The mesh key of the tile SHALL chain the stage's height key as it chains any height key. A change of the base SHALL re-key every tile of the stage; a change of the stage version, the layer name or its index SHALL re-key the tiles of that layer and of the layers above it that the stage acts on (a tile it passes through is keyed as the stage below, STRM-029); an edit of an item SHALL re-key the tiles whose footprint or summary entries change (at least those its reach touches, none beyond the margin of the query). Inserting a layer into the stack SHALL bump the stage version of every layer above it. A layer name outside the stack of ADR 0007 SHALL take the index after the stack's last, in name order among such layers (the app's field stacks its stages so). Every wrapper of a height field SHALL forward the chain (`upstream`, `stage_params`, `item_revision`, `passes_through`) with its other keying methods. A key without a stage SHALL be byte for byte what it was. The plan cache SHALL hold the origin height, mesh key and volume of a tile of a stamped field under the tile's footprint hash (the field's `inputs_hash_for`), taken again only when the field's item revision changes (a number that differs after every edit of the definition and between any two definitions of the process, a clone included), so a persistent cache plans what a fresh one plans after any put, change, delete, undo or reload, whoever made the edit; the explicit invalidation of the edited tiles stays as the fast path.

Verify: A
Status: active
Source: ADR 0066 point 4, ADR 0068, ADR 0006, CON-08

#### Scenario: Chain
- **WHEN** the base seed, the stage version, the layer name or the stack index changes, and when a stamp far from the tile changes
- **THEN** the stage's tile key, for a tile the stage acts on, changes in the first four cases and not in the last, and the mesh key follows the height key

#### Scenario: Edit locality
- **WHEN** a stamp is added, moved, edited or removed
- **THEN** the keys of the tiles its footprint finds change, none beyond the query's margin does, and removing it restores every key

#### Scenario: Two layers
- **WHEN** a base change and then an edit in the lower layer are made under a two-layer stack
- **THEN** the first re-keys the tiles of both layers and the second re-keys the upper layer's tiles of that place and no other

#### Scenario: Wrappers
- **WHEN** the source files of the code base are scanned for wrappers that forward `source_key`
- **THEN** each also forwards `upstream`, `stage_params`, `item_revision` and `passes_through`

#### Scenario: Plan cache
- **WHEN** a stamp is put, changed, deleted and put back through a shared definition, or the definition is replaced by another with the same number of edits, between plans of one persistent cache
- **THEN** each plan equals the plan of a fresh cache, and a plan after no edit takes no footprint hash

#### Scenario: Unstaged keys
- **WHEN** the keys of a base field are computed
- **THEN** they equal the pinned known answers of the key tests, which are unchanged

### Requirement: STRM-030 The roots reach the GPU before frame 0
The frame loop SHALL offer a pre-frame step that writes the roots to the tile sink (`ManagedLoop::upload_roots`): every resident tile at or above the streamer's render floor, in one batch, outside the per-frame cap (STRM-001, ADR 0064), recorded as resident exactly as the first frame records them. A harness that has loaded the roots SHALL call it before its first measured frame, so that frame 0 writes no root and obeys the cap of STRM-006 and the limits of CON-21; the perf rig (`Rig::new`) SHALL call it at the end of its start-up. A caller that does not call it SHALL see the old behaviour: the first frame writes the roots. The step SHALL change no other tile, no count and no key, and the first plan draws the roots as it did.

Verify: A, C
Status: active
Source: STRM-001, ADR 0064, window 13 (2026-10-19)

#### Scenario: Before frame 0
- **WHEN** the roots are loaded and `upload_roots` is called, then the first frame is begun
- **THEN** the sink holds every root in its slot, the first frame uploads none of them (uploaded 0, upload bytes 0) and writes nothing more, and the loop knows every root as resident

#### Scenario: Without the call
- **WHEN** the first frame is begun without `upload_roots`
- **THEN** it writes the roots, beyond the cap, as before (ADR 0064)

#### Scenario: A measured frame
- **WHEN** the streaming scenes run in smoke mode
- **THEN** frame 0 of every scene's frame log writes at most the per-frame cap

### Requirement: STRM-031 Pre-emption of stale refreshes
Refresh work made stale by a newer edit SHALL NOT be computed (ADR 0072). When `Streamer::refresh` (STRM-026) names a tile again: a refresh of it that is still waiting, queued or held, SHALL stay one entry and be counted as `refresh_coalesced`; a job running for it SHALL be told to stop (once; STRM-005 polling) and be counted as `refresh_cancelled`; and a result that arrives for a job stopped by a refresh SHALL be dropped before the tile is made resident or uploaded and be counted as `refresh_dropped`. The three counts SHALL be part of the stream statistics. `Streamer::set_refresh_settle(ms)` SHALL set a settle window on the injected clock: with `ms` above 0 a resident tile that a refresh named is not requested until `ms` have passed since the latest refresh that named it, it stays resident and stale and is served from its old version meanwhile (STRM-026), and the request is made at the first step after that; a tile that is no longer in any class when the window ends is not requested (it stays stale, as in STRM-026). With `ms` 0, the default, nothing is held and the streamer behaves as before this requirement. A refresh SHALL be dispatched in its class (STRM-026) and the draw class goes before the residency and prefetch classes, so the refreshes of the tiles the plan draws start before those of tiles it does not draw, whatever the order the edit names them in. `ManagedLoop::set_refresh_settle` SHALL forward the setting and the editor window SHALL set 25 ms (above one 60 Hz drag interval, about 17 ms, so a drag still coalesces). Twenty edits of one resident tile, each a call of `ManagedLoop::edit` less than the settle window after the one before, SHALL start at most two refresh jobs for it (the one that may already run at the first edit, and one after the last).

Verify: A
Status: active
Source: ADR 0072, owner (2026-10-20), STRM-026, STRM-005

#### Scenario: Coalesced
- **WHEN** a tile is named by three refreshes while its refresh request waits in the queue, and again while the settle holds it
- **THEN** one request is dispatched when it is its turn or the window ends, and the coalesced count is the number of refreshes that found an entry waiting

#### Scenario: Cancelled and dropped
- **WHEN** a refresh job is running for a tile and a later edit names it, and the job ends with a result
- **THEN** the job was told to stop once and counted as cancelled, its result is dropped before the tile is made resident (the old version is still the resident one, and nothing is uploaded) and counted as dropped, and the tile is refreshed once from the newest definition

#### Scenario: Settle
- **WHEN** twenty edits of one resident tile come 10 ms apart with a settle of 40 ms, and a single edit comes with a settle of 40 ms and of 0
- **THEN** the twenty start at most two jobs and the last result is made from the last definition, the single edit's job starts 40 ms after it with the settle and at once without it, and a streamer whose settle was never set behaves as before

#### Scenario: Drawn first
- **WHEN** an edit names resident tiles of the draw, residency and prefetch classes in the opposite order
- **THEN** their refreshes are dispatched draw first, then residency, then prefetch

### Requirement: STRM-032 The wet floor in the store
The global bake's store SHALL hold the wet floor (GEN-031) as blocks of record kind 6, one per sample block, each `(B + 1)^2` codes. The payload SHALL be `codec version (u8) | B (u32 LE) | raw length (u32 LE) | LZ4 block` of the low bytes of the codes followed by their high bytes, and the decoder SHALL refuse a version it does not read, a `B` that is not a power of two up to the block limit, a raw length other than `2 (B + 1)^2` and a damaged or short LZ4 block, without allocating more than `B` allows. The key SHALL be the ocean block's inputs of the same tile with kind 6 and the implementation id `cpu-wet-floor-v1+cpu-ocean-connectivity-v1`, so that it depends on the bake, the area threshold of the ocean channel and both rules, and not on the sea level. `build_global` SHALL write the floor blocks the store lacks after the ocean blocks and before the summary, from the stored sample and ocean blocks, with the same result for every thread count, and a second run SHALL write none. `StoreWetFloorSource` SHALL implement `FloorLattice` over the store: a block that is missing, damaged or of other cells is an error naming the block, its key and the `generate --global-dir DIR --global-res N` command that writes it, never a default, and the viewer SHALL refuse a store that has the ocean channel and no floor blocks with that message. `verify_global` SHALL decode every kind 6 record, count one under another key as stale, and compare one under the world's key with the floors recomputed from the stored blocks. A record of kind 6 SHALL be live when its versions and node set id equal the world's (STRM-013).

Verify: A
Status: active
Source: ADR 0071 point 3, STRM-025, STRM-014

#### Scenario: Payload
- **WHEN** a block with every sentinel is encoded and decoded, and payloads with a wrong version, a wrong or huge `B`, a wrong raw length and a truncated LZ4 block are decoded
- **THEN** the codes round-trip bit for bit and each bad payload is an error without a large allocation

#### Scenario: Key
- **WHEN** the floor key of a tile is compared with the ocean and sample keys of it, with that of another seed and that of another area threshold
- **THEN** all differ, and a record of an older generator version is not live

#### Scenario: Build and read
- **WHEN** a 32-cell bake is built on one and on three threads and read through `StoreWetFloorSource`, then built again, then built for another threshold
- **THEN** every vertex equals the in-memory floor, the second build writes no block of any kind, and the other threshold adds only its ocean and floor blocks

#### Scenario: Missing and verified
- **WHEN** a store is read for a threshold whose floor blocks it does not hold, and a fresh store is verified
- **THEN** the error names the block, its key and the command, and the verification finds no mismatch and some matching records

### Requirement: STRM-029 A tile a stage passes through keys as its source
By exception to STRM-027, a tile a stage passes through (GEN-027) SHALL have the keys of the stage below it, in both key domains (the 128-bit persistent height and mesh keys and the 64-bit height and mesh keys of the plan, the batch keyer included), whatever the number of stages and whatever wraps them; a tile the stage acts on SHALL be keyed as STRM-027 says. So the first stamp of a world, in any layer, re-keys only the tiles its footprint touches, the tiles out of its reach keep the keys they had without the stage, and the pre-filled tiles of the plain world serve them.

Verify: A
Status: active
Source: ADR 0068, ADR 0066 point 4

#### Scenario: Both domains
- **WHEN** a stamp stage with an item near one tile is keyed at a far tile and a coarse far tile, alone, under a second stage, and wrapped in the water bound, and at the tile under the stamp
- **THEN** the far tiles' height, mesh and 64-bit keys and the batch keyer's equal the plain field's in every form, and the tile under the stamp differs in every form

#### Scenario: First stamp of a world
- **WHEN** the first stamp is put into the definition of a world through `set_definition`, and then a stamp in a second layer
- **THEN** a tile out of reach keeps the key it had in the plain world, and the tile under the stamp is re-keyed

### Requirement: STRM-033 The RAM share of terrain is capped by counts
Terrain's RAM share SHALL be 3 GiB of the 8 GiB of CON-21. Its parts SHALL be capped by counts asserted at tier A (CON-20): the bake blocks alive at most 0.5 GiB (20 blocks of 1024 cells while baking; the runtime reader's cache holds at most 512 MiB, `SOURCE_CACHE_BYTES`, 31 blocks of 1024 cells), the tile pack index at most 1 GB, staged and in-flight tile bytes at most 0.1 GB, plan caches at most 0.1 GB, the chunk horizon's height tiles at most 64 (96.5 MB at 614 cells, STRM-059), and generated but deferred tiles at most 2,048. The process working set is measured in the dive perf scene (TEST-019), not in a test.

Verify: A
Status: planned
Source: ADR 0033 point 8 (accepted 2026-10-16), opus-planner (2026-10-22, M7 H2: a cap a test asserts becomes active; the rest stay planned), STRM-059; the reader's cache from 16 blocks to `SOURCE_CACHE_BYTES` (ADR 0033 point 6) and 0.5 GB to 0.5 GiB, errata (SPIKE-89, opus-planner 2026-11-01)

#### Scenario: A cap
- **WHEN** a part of the share reaches its cap
- **THEN** the count stops at the cap (blocks evicted, tiles deferred or refused) and the test names the part, its count and its cap

### Requirement: STRM-069 Cover tile states
The frame that draws the cover (`DrawKind::Cover`, STRM-016) SHALL label each cover tile by whether it is the tile the plan of the frame's camera would draw: a resident tile drawn whole at the level the plan's selection gives it is exact; only a tile that stands in for a tile of the plan that is not resident (a coarser tile, a tile drawn over some quadrants, or a tile the balancing made by splitting one of those) is a stand-in. With every tile of the residency set resident no cover tile is a stand-in, so the F3 stale-tile overlay (VIEW-014) does not show a camera that only turns as a stand-in.

Verify: A
Status: active
Source: owner (2026-10-21, P1-4), STRM-016, VIEW-014; added by turn-cover (#522) as STRM-033, an ID already taken by the RAM share, so never synced; synced as STRM-069 (opus-planner, 2026-11-01)

#### Scenario: A turn
- **WHEN** the camera turns away from the view of the plan in hand over a residency set that is complete, and again over one with tiles missing
- **THEN** the first frame draws the cover with every tile exact; the second draws exact the tiles at the plan's level and stand-in exactly the tiles that stand in for a missing one

### Requirement: STRM-070 The refresh set holds the coarse tiles re-keyed through their region summary
The tiles an item edit names for refresh (STRM-026, `planet_editor::feed::edited_tiles_reading`) SHALL include every resident coarse tile (WDEF-008) that reads its region summary and whose summary cover holds the anchor cell of an edited item, in its state before or after the edit, whether or not the item's reach touches the tile. A tile reads its summary when it is a root or an item of a stamp layer touches it with the stage's halo. The cover SHALL be tested without building it: the fewest `neighbors8` steps from the anchor cell to the tile's cells, at most its margin rings (any anchor for a whole-body cover). The find SHALL use the stamp stage's halo.

Verify: A
Status: active
Source: opus-planner (2026-11-01, inbox #62, option 2), WDEF-007, WDEF-008, ADR 0045 point 7, ADR 0066, VIEW-061, edit-stale-diagnostics

#### Scenario: An edit in a coarse tile's summary margin
- **WHEN** a hill is the only item in a level-5 tile and a 3 km-reach hill is added 250 km outside that tile's edge, and the mesh keys of the coarse tiles round it are taken before and after
- **THEN** every tile whose key changed (tiles of levels 3, 4 and 5) is in the edit's set, and the set holds no coarse tile whose key did not change

#### Scenario: The find's halo is the stage's
- **WHEN** the find's halo and the stamp stage's halo are compared
- **THEN** their bits are equal, so the covers the find walks are the ones the keys read

### Requirement: STRM-034 The plan cache keeps what an edit cannot reach
`SelectionCache::note_item_change(from, to, changes)` SHALL announce item-revision transitions and `ItemChange` locations. The next plan SHALL keep footprint hashes of tiles unreachable by the changes (widened tile cap/cover, never whole-body tiles) and certificates/cap bounds beyond eight change radii, re-checking the rest; unannounced or broken revision chains SHALL re-check all tiles. Plans SHALL match a fresh cache node for node. Where an eroded field draws local relief (GEN-230), layer or node-input changes SHALL reach every tile within the field's read reach (GEN-231), widening tile halos and commit invalidation footprints by it.

Verify: A, B
Status: active
Source: opus-planner (2026-10-22, SPIKE-29: the plan after an edit took 70 to 75 % of a cold plan), STRM-027, STRM-026, ADR 0074; ADR 0144 point 3 (accepted, owner 2026-12-17), GEN-231 (the read reach), TEST-243, S-Erosion-10 E1
Detail:
- the read reach: `ErosionField::relief_read_reach_cells`, in layer cells: the larger of the field's reach without recipes (GEN-205's halo, 8 cells: the 6 centre distances of the weight's smoothstep, the rim ring of a bowl and the bilinear read's cell; the pin's 4 cells) and `NODE_REACH_CELLS` (7), and for stamp recipes the largest tiling cell in layer cells plus 3 (the fall line is read at hex vertices up to a cell away, with the drivers' 2-cell stencils); a field without a recipe table keeps its reach;
- the widening in `SelectionCache::keep_across` (`HeightField::read_reach_rad`, scaled by `1.65 > sqrt(8/3)` for cube-corner diagonals) and `ErosionField::layer_edit_reaches_tile` is active;
- TEST-243 asserts it: a tile within the reach is invalidated and rebuilt, one beyond it keeps its key, both equal a fresh build (CON-29).

#### Scenario: The oracle
- **WHEN** ten random edits (put, change of place and size, removal; at the view, at a cube corner and a face edge, elsewhere) are announced one by one to two caches, each planned after the edit and compared with a fresh cache's plan
- **THEN** every plan equals the fresh one, and the persistent cache computes fewer footprint hashes than the fresh one in every plan

#### Scenario: Chains and gaps
- **WHEN** two edits are announced one after the other and planned once, then an edit nobody announced, then an announcement to a revision the field does not have
- **THEN** each plan equals the fresh one, and after the unannounced edit the tiles are checked again from all (at least half of a fresh cache's checks)

#### Scenario: The reach test
- **WHEN** tiles of levels 0 to 17 round random edits (including the largest reach, cube corners and face edges) and elsewhere have their reads hashed before and after the edit
- **THEN** every tile the test spares has the same hash before and after, and it spares at least a third of the tiles

### Requirement: STRM-035 The reach of a change
A change at direction `d` with reach `r` can alter the reads of a tile when the angle from the tile's centre to `d` is within `reach(tile) + r / R` (`R` the definition's radius), widened as WDEF-007's touch test widens its limit (twice its margins) and by 1e-7 rad. `reach(tile)` is the cap of the tile with halo 1 for a fine tile; for a coarser one, its angular radius plus `(rings + 2) * 1.5` nominal cell edges (`summary::margin_rings` at halo 1), infinite when the margin needs more rings than the index allows. A tile so reached SHALL be taken as changed without its hash being made. 
Verify: A
Status: active
Source: opus-planner (2026-10-22, SPIKE-29), STRM-034, LOD-012

#### Scenario: Just beyond the reach
- **WHEN** an item is put just beyond the reach the cache gives a tile (by 10 micro-radians to 0.02 radians, with reaches of 1 m to 40 km, in a random direction), for tiles of levels 0 to 17 at 60 places
- **THEN** the cache spares the tile and its read hash is the same as without the item

### Requirement: STRM-036 The window announces its edits
Every definition the editor hands to the generator (a put, a change, a delete, an undo, a redo, a load) SHALL be announced to the plan cache before the next plan, with the places of the items that differ from the definition it replaces (`WorldDefinition::item_changes_from`) and the field's item revisions before and after.

Verify: A
Status: active
Source: opus-planner (2026-10-22, SPIKE-29), STRM-028, STRM-034

#### Scenario: Put, undo and redo
- **WHEN** a stamp is put, undone and redone in the editor, and each definition it hands over is compared with the one before
- **THEN** each gives the same one place (the stamp's), once as it was and once as it is, so the cache is told every change

### Requirement: STRM-037 The reach of a change on bounds
Certificates and cap bounds of a tile SHALL be dropped when the angle from its centre to a change is within 8 angular radii of the tile plus `r / R`, widened the same way. Certificates SHALL also be dropped when the set of levels that read height bounds (`reads_bounds`) differs, not when the field's largest height does. At most 32 announcements SHALL be kept.

Verify: A
Status: active
Source: opus-planner (2026-10-22, SPIKE-29), STRM-034, LOD-012

#### Scenario: The oracle
- **WHEN** the random edits of STRM-034 are planned
- **THEN** every plan equals a fresh one, with the certificates and cap bounds kept beyond the reach of each change

### Requirement: STRM-043 The coupled run is stored as a channel
The result of the global coupled run (GEN-040) SHALL be stored as a `TileChannel` of kind 7 in blocks of the canonical layout of its lattice (`GlobalWorld::layout(n)`): per cell the height, the drainage area in m2 and the receiver's global cell index, one `B x B` block per tile, as byte-shuffled planes in an LZ4 block. The key SHALL carry the lattice size, the steps, every run parameter, the base resolution, the algorithm version and a hash of the run's inputs, so a changed value gives every block a new key. A block read back SHALL equal what was written bit for bit; a block of another `B`, a short or damaged payload SHALL be an error naming the block.

Verify: A
Status: active
Source: opus-planner (2026-10-23, M8-1 part c), ADR 0077, R5

#### Scenario: Round trip and keys
- **WHEN** a run on a small lattice is written and read back, and a run parameter, the steps, the base resolution or an input changes
- **THEN** the arrays are equal bit for bit, every key differs from the first run's, and a payload cut short or of another `B` is refused naming the block

### Requirement: STRM-045 The coarse horizon is stored as a channel
The coarse horizon (GEN-045) SHALL be stored as a `TileChannel` of kind 9 in blocks of the canonical layout of its observer lattice (`GlobalWorld::layout(m)`): per observer cell the record of GEN-045 (`2 a + 2` bytes for `a` azimuths), one `B x B` block per tile, as an LZ4 block with the record length in its header. The key SHALL carry the observer lattice size, every parameter of the march and its version, and the whole coupled run it is computed from (STRM-043's spec and inputs hash), so a changed value gives every block a new key and no key equals a coupled-run block's.

Verify: A
Status: active
Source: opus-planner (2026-10-24, M8-5), STRM-043

Detail: A block read back SHALL equal what was written bit for bit; a block of another `B`, another azimuth count, a short or damaged payload, or one missing under the current key SHALL be an error naming the block. A world with a store SHALL read the stored channel on a thread of its own when it gets its horizon jobs and never wait for it on the frame path (CON-22): a world without a stored map shades with the chunk horizon alone and says once how to make it (`planet generate --coarse-horizon <store dir> --global-res N`, which reads the stored coupled run, marches and stores the channel, printing a progress line and its wall time); a stored map that the renderer cannot read (not 16 azimuths, fewer than 2 cells a face edge) is a failure naming the counts.

#### Scenario: Round trip and keys
- **WHEN** the coarse horizon of a small run is written and read back, and a march parameter, the observer lattice or the coupled run changes
- **THEN** the map is equal bit for bit, the block of a tile holds the observer cells under it, every key differs from the first one's and from the coupled run's, and a payload cut short, of another `B` or azimuth count, or missing is refused naming the block

### Requirement: STRM-048 The chunk horizon follows its chunk
`streaming::horizonjobs::HorizonJobs` SHALL run the horizon map of a chunk (GEN-044) as a job that starts only once its `ChunkSource` reports the chunk ready, on the injected spawner, at most `workers` at once, nearest first, and never waits for one (CON-22): until its map lands a tile reads the coarse horizon alone (`horizon(key)` is `None`).

Verify: A
Status: active
Source: opus-planner (2026-10-24, M8-5; coalescing added the same day), STRM-064, CON-22, ADR 0086

Detail: Each map carries a state word, the hash of the march and of the results of the chunk and of every chunk its bake reads (0 for one that is not ready). A map whose word differs from the current one is baked again, with the state word checked at dispatch and not at each landing, and only once the word has been unchanged for `settle_ms` of the injected clock, so the landing of eight neighbours one after another costs one re-bake, not eight; the number of re-bakes is in the stats. A map is dropped when its chunk leaves the source. With a disk cache a map is looked up by its tile and its state word before it is baked, and stored after: a map made against other neighbours, or another march, is a miss, and a failing entry is a logged miss.

#### Scenario: Landing and coalescing
- **WHEN** a chunk becomes ready in the source, then its horizon job runs, then its eight neighbours land one every 100 ms, then the jobs are asked after the settle window
- **THEN** no job starts before the heights, the update returns with the job waiting, the tile reads no map until it lands, the neighbours' landings start no bake until the neighbourhood has settled, and then one re-bake reads all nine chunks (two bakes, one re-bake in all)

#### Scenario: Eviction, the march and the disk
- **WHEN** the source evicts a chunk, the march changes, and a second world starts from the same disk cache
- **THEN** the chunk's map is dropped with it, a map of another march is not taken for the first, the same chunk with the same neighbourhood reads its map from the disk with no bake, and one with another neighbourhood is a miss

### Requirement: STRM-049 The world bakes the chunk horizon
A world with a chunk lattice (one that reads a bake) SHALL be able to enable the horizon jobs (`WorldTerrain::enable_horizon`, refused without the lattice) with a baker that samples the world's own field over the chunk and a halo and bakes its horizon (GEN-044). `horizon_frame` SHALL run one frame of the jobs for the chunks the plan's tiles read, nearest first, and `horizon_map` SHALL return the landed map or none. The same world SHALL give the same map.

Verify: A
Status: active
Source: opus-planner (2026-10-24, M8-5), STRM-048, STRM-026

Detail: A world with a chunk lattice SHALL be able to enable the horizon jobs (`WorldTerrain::enable_horizon`, refused without the lattice), with a baker that samples the world's own field (the base and the stamps) at the cell directions of the chunk lattice over the chunk and a halo of `ceil(range / cell) + 2` cells (past a face edge on the extended cube plane), bakes the horizon of the chunk's cells (GEN-044) and reads the chunk and the chunks around it, nine in all and eight at a cube corner (STRM-048's state word), which holds only while the halo fits in one chunk edge: `enable_horizon` refuses a range whose halo is longer, and a march the bake would refuse, naming the cause (`chunk_horizon_params` gives the world's own, the range cut to a chunk edge less two cells). A world that is gone or a field that cannot be built gives a map of zeros of the right length, never a short one. `horizon_frame` SHALL run one frame of the jobs for the chunks the plan's tiles read, nearest first, and `horizon_map` SHALL return the landed map or none. The march's hash SHALL carry the lattice and the bake version; the edits enter through the chunk's edit word (STRM-057). The same world SHALL give the same map. The cell is the chunk lattice's (8 m at the default).

#### Scenario: A flight
- **WHEN** a world over the base terrain with a small lattice flies 12 s on a fake clock, then stands still, then gets an edit
- **THEN** every ready chunk has its map after its heights, the maps are one byte per azimuth per cell, the same world gives the same maps, the re-bakes stay within two per chunk, an unchanged world bakes nothing more, and an edit at the chunks bakes the maps it touches again

### Requirement: STRM-050 The chunk horizon on the pack disk cache
The chunk horizon map SHALL be stored on the tile pack under its tile, the march and its state word (the `HorizonDisk` of STRM-048), so a second run of a world reads a map made against the same neighbourhood instead of baking it. It needs a record kind of its own in the pack.

Verify: A
Status: planned
Source: opus-planner (2026-10-24, M8-5), STRM-048

#### Scenario: A second run
- **WHEN** a world flies over the same chunks twice with a pack on disk
- **THEN** the second run reads the maps from the pack and bakes none

### Requirement: STRM-046 The viewer draws the base terrain only
No app code computes detail on top of the base terrain (ADR 0086), so every tile the viewer, the editor and the scenes draw SHALL be the base. No frame SHALL wait for a bake (CON-22).

Verify: A
Status: active
Source: D7 (runtime generation, disk cache), ADR 0077 point 7, STRM-043, owner fallback 2026-10-28, ADR 0086

#### Scenario: Off by default
- **WHEN** the window opens a world with a stored coupled channel
- **THEN** it starts no job but the tile and horizon jobs and computes nothing on top of the base

### Requirement: STRM-055 The job log tells a refresh and its waits
The job log (STRM-022) SHALL record for each job the milliseconds from the request of its tile to its dispatch (the wait in the streamer's queue) and whether it rebuilds a stale resident tile (a refresh, STRM-026). `refresh_summary` SHALL put the refresh jobs of a slice in one line: their count and the median, 90th percentile and largest of the streamer-queue wait, the spawner-queue wait and the load, in milliseconds; none without a refresh. The viewer SHALL write that line every 10 s while there are refreshes. The readings decide nothing (CON-14).

Verify: A
Status: active
Source: m8-refresh-priority, STRM-022, STRM-026

#### Scenario: A refresh after a wait
- **WHEN** a resident tile is refreshed and 250 ms of the clock pass before the step that dispatches it
- **THEN** its sample is a refresh that is done with a streamer queue wait of 250 ms, the samples of the missing tiles before it are not refreshes with a wait of 0, and the summary counts the one refresh

### Requirement: STRM-044 The world loads the stored coupled run or makes it
A world SHALL take its coupled run (GEN-040) from the stored channel (STRM-043) beside its bake when that holds the run, and otherwise make the run and write it there; a world over an in-memory bake makes it and stores nothing. The run's lattice is `min(bake resolution, 2048)` cells per face edge and its input is the bake's elevation reduced onto that lattice (GEN-056) with a constant uplift and erodibility, and its spec (lattice, steps, bake resolution, parameters, identity of the input) is the key of STRM-043, so another bake, lattice, step count or parameter is another run and never reads the stored one; finding a stored run reads nothing of the bake.

Verify: A
Status: active
Source: opus-planner (2026-10-24, M8-1 part c), ADR 0077

#### Scenario: Made once, then loaded
- **WHEN** the run of a small world is asked for twice from a store directory, then once with another step count
- **THEN** the first call makes and stores it, the second reads it back with identical maps, the third makes another run with another identifier, and a world without a store makes the run in memory

### Requirement: STRM-087 The coupled run is made once on a thread
The load or run SHALL happen once on a thread, never in a frame (CON-22); until it is ready the fields stay plain, and a failure is a message naming the cause, never a default.

Verify: A
Status: active
Source: STRM-044 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: Once, and plain until ready
- **WHEN** the run's slot is worked twice, and the lens is asked for before the run is ready
- **THEN** the run is made once and reported, and the fields stay plain until it is ready

### Requirement: STRM-051 The coupled run is made by an explicit command with progress
`planet generate --coupled-run <store dir> --global-res N [--world F | --seed S]` SHALL make the coupled run of the bake stored in the directory (the viewer's `load_or_run`: the stored channel is read when it is there, else the run is made and stored) and print the stages and the wall time. The reduction of the bake onto the run's lattice SHALL report the bands it has done (`reduce_bake_with`, called once per band with the count done and the total, from any thread); the run SHALL print a line at most every 10 s with the share done, the seconds so far and the projected total. The reduced heights SHALL NOT depend on the reporting or the thread count (CON-14).

Verify: A
Status: active
Source: opus-planner (2026-10-25, M8-R rebuild)

#### Scenario: Progress
- **WHEN** a bake is reduced with a progress callback on 1 and on 4 threads
- **THEN** the callback is called once per band with counts that reach the total, and the heights equal those of `reduce_bake`

### Requirement: STRM-057 A chunk's horizon is baked again only when an edit touches it
The state word of a chunk's horizon (STRM-048) SHALL carry, instead of the definition's revision, the hash of the items of every stamp layer that touch the chunk and the halo the march reads around it (`HorizonBaker::edit_word`), 0 for none. An edit that touches none of a chunk's items SHALL NOT bake its map again; one that does SHALL, once the neighbourhood has settled, at most once per chunk.

Verify: A
Status: active
Source: m8-chunk-version, STRM-048, STRM-049

#### Scenario: An edit far from the flight
- **WHEN** a world with the horizon jobs has every map landed and gets an edit outside every chunk's halo
- **THEN** no map is baked again; an edit at the chunks bakes at most one map per chunk it touches

### Requirement: STRM-058 The main thread never takes the plan cache's lock
The plan job holds the plan cache's lock for the whole plan, which can take a second while chunk and horizon jobs hold the cores, so the main thread SHALL NOT take it. Everything the main thread asks of the cache (the tiles of an edit, a change of the item revision) SHALL wait in one ordered queue that the plan job applies, under the lock, before it plans. The queue SHALL stay bounded: a clear replaces what was queued before it, tile drops merge without duplicates, and a queue that outgrows the cache becomes a clear.

Verify: A
Status: active
Source: SPIKE-44 step 2, CON-22

#### Scenario: The queue is bounded
- **WHEN** two thousand overlapping tile drops are asked, more item changes than the cache keeps follow, and a clear follows
- **THEN** the queue holds one merged tile drop with no tile twice past 4,096 tiles, the item changes the cache keeps, and after the clear one entry that makes the tile drops after it moot while an item change after it is still queued in order

#### Scenario: A landing waits for the plan job
- **WHEN** a chunk lands while the plan cache holds the origin heights of tiles that read it and of tiles that do not, and two landings come together
- **THEN** the landing runs nothing on the calling thread, and a plan that starts after it finds no origin height of a tile that reads a landed chunk and all the others

### Requirement: STRM-059 Chunk horizons share height tiles
The chunk horizon baker (STRM-049) SHALL assemble the height raster of a chunk from chunk-sized blocks of heights that chunks share in a bounded cache, and the map SHALL be byte-identical to one baked from a raster evaluated whole.

Verify: A
Status: active
Source: opus-planner (2026-10-26, criterion 6), STRM-048, STRM-049, GEN-085, ADR 0083 point 4

Detail: Blocks inside the face are kept; a block past a face edge is evaluated each time. The cache is bounded (`HEIGHT_TILES_MAX`, 64: 96.5 MB at 614 cells) and evicts the least recently used. A block is kept under a key of everything its heights depend on: the bake version, the two version numbers kept from the removed code (10 and 1, so no stored map is lost), the lattice, the world's baked input, the definition apart from its items, the coupled lens and its readiness, and the items that touch the block with the stamp stage's halo. Limit: the position setting of a layer outside `LAYER_STACK` is not in the key.

#### Scenario: Neighbours and edits
- **WHEN** a chunk and then its eastern neighbour are baked, a hill is put in the neighbour, and the chunk is baked again
- **THEN** the second bake evaluates the three blocks it lacks and reads six, the third evaluates the blocks the hill reaches and no others, and every map equals the uncached one

### Requirement: STRM-064 The horizon maps are baked from the base terrain
The horizon jobs SHALL bake the maps of the chunks of the plan's tiles (chunk-grid level 11 and finer) from the base terrain and the stamps, in the format, march and slots of STRM-048, and SHALL bake a map again when an edit or a change of the world word reaches it.

Verify: A
Status: active
Source: owner fallback 2026-10-28, opus-planner M8-F step 2, STRM-048, STRM-060, finding 16 of the owner test 2026-10-27, ADR 0092

Detail: Every chunk counts as ready with no change. The bakes run on a pool of their own in the idle class, at most half the terrain share at once, at least one (BUDG-003, ADR 0092) and one thread a bake: a map takes about 6 s on one thread and the march scales poorly inside a map (4 threads: 1.5x) and linearly across maps; bakes that need the same height tile at once wait for the first to evaluate it. The result does not depend on how many bakes run at once (CON-14). The jobs keep the maps of the wanted chunks (at most 24) and, of the others, the most recently wanted up to the configured number beyond them. An edit that reaches a chunk or the halo of its march, a neighbour included, changes its edit word; a change of the world word (the coupled lens, the base of the definition, the stage) changes every word; the map is baked again once its word has been unchanged for the settle window. A height tile of the bake is kept only if no edit was published since the field it was evaluated from was built.

#### Scenario: Base-only maps
- **WHEN** the horizon jobs run over the base terrain and two chunks are wanted
- **THEN** both start at once, land, and are baked again after an edit word change and the settle window; maps of chunks no longer wanted go beyond the cap, the oldest first

#### Scenario: Window without a stage
- **WHEN** the window runs lit over a store
- **THEN** `chunk jobs` stays `None` and the horizon jobs bake at least one map (judged by the real-store gate `cargo xtask gate`; the small-world run reports it, because a software adapter is too slow to wait for a bake)

### Requirement: STRM-060 Background jobs run in classes and a bake never holds a tile worker
The shared job pool SHALL run a waiting job of a better class before any waiting job of a worse class (`JobClass`: visible streaming and edits, prefetch, idle; ADR 0083 point 2), in submission order within a class, and SHALL NOT preempt a running job. Idle jobs SHALL run on at most `idle_cap` workers of the pool. The chunk horizon jobs (STRM-049) SHALL be idle jobs, so that no other job waits for a horizon bake.

Verify: A
Status: active
Source: opus-planner (2026-10-27, window 8), ADR 0083 point 2, STRM-049, ADR 0086

#### Scenario: A queued job against waiting bakes
- **WHEN** a one-worker pool is busy and idle, prefetch and visible jobs are submitted in that order
- **THEN** the visible jobs start first, then the prefetch job, then the idle jobs; with an idle cap of 1 on three workers, a second idle job does not start while the first runs and two visible jobs run beside it

### Requirement: STRM-061 A horizon bake stops when an edit makes it stale
The chunk horizon baker SHALL march on its configured threads. A bake whose chunk's edit word (STRM-057) changed while it ran SHALL return no map: the job SHALL publish and store nothing, free its slot, and the chunk SHALL be baked again against the new word once the neighbourhood has settled (STRM-048).

Verify: A
Status: active
Source: opus-planner (2026-10-27, window 10), STRM-048, STRM-057, STRM-060, ADR 0086

#### Scenario: A bake made stale by an edit
- **WHEN** a horizon job's baker reports that the heights went stale while it ran
- **THEN** no map lands or is published for the chunk, the cancelled count is 1, the job's slot is free, and the next update bakes the chunk again and that map lands

### Requirement: STRM-071 An edit's find covers resident and in-flight tiles
The footprint find of an item edit (WDEF-007) and every refresh of all tiles (the coupled lens switched) SHALL run over the resident tiles and the tiles whose job is in flight (`ManagedLoop::edit_candidates`): a job reads the field when it starts, so a tile still loading when the definition changes would otherwise land with the old field's key and never be refreshed (STRM-026). A named in-flight tile's job SHALL be told to stop and the tile SHALL load again from the new field. A request still queued in the streamer is not named: its job starts on the new field.

Verify: A
Status: active
Source: opus-planner (2026-11-03), the edit-latency smoke at 5 tile workers (#1117), STRM-026, STRM-005

#### Scenario: A tile loading at the edit
- **WHEN** a drawn tile the edit touches has read the old field and its job waits, the edit lands with the find over the candidates, and the job then finishes
- **THEN** the view becomes exact and the tile holds the new field's key

#### Scenario: The find over the resident tiles alone
- **WHEN** the same edit lands with the find over the resident tiles only
- **THEN** the tile stays resident, not stale, on the old key, and the view never becomes exact

#### Scenario: Tiles queued at the edit
- **WHEN** two jobs run at a time, so touched tiles of the view still wait in the streamer's queue when the edit lands
- **THEN** they are not named, and each loads the new field's key

### Requirement: STRM-075 The reader of the kind 21 channels owns its handles and gives the erosion depth
The reader of the kind 21 channels (`CommitChannels`, ADR 0135) SHALL own its store and world handles and implement the generators' `ChannelSource` over one commit: the deposited depth, the drainage area, the moisture and the fill depth (GEN-213) at a direction, each read bilinearly in its plane's own grid, and the erosion depth `max(0, deposited - (change + pit))` of `erosion_depth_m` (GEN-208), the change and the pit read from the layer's own decoded tile (shared with the heights; no fill plane counts 0).

Verify: A
Status: active
Source: planner inbox #65 and #67 (2026-11-05), ground-channels-2b PR 4a, ADR 0135 (the legacy `LayerChannels` reader, STRM-072, is retired with the legacy chain, S-Erosion-8 E3; this requirement is for the reader of kind 21), GEN-208, STRM-088, STRM-089; lead 2026-12-07 (S-GroundTex-1 E5)
Detail:
- it reads under the commit's keys and decodes a tile once for workers asking together, in a byte-bounded least-recently-used cache (default 64 MiB, the newest tile kept); an evicted tile read again gives the same planes;
- a record the commit names but the store lacks, or a damaged one, or one under another key, is an error naming the tile and the commit, never a stop; a tile the commit names no channels for gives none (`Ok(None)`); a commit that names no channels has no reader, and the refusal says so;
- the values at a cell centre are the decoded codes: the deposit `depth_m(code)` metres, the area `code / 6 + 10 - log2(cell)` as log2 of pass 1's cells (`ChannelSource`'s unit), `cell` the area in m2 of one regional cell at the face centre, `(radius_m pi / 2 / regional cells)^2` of the commit's grid (814 m a side at 12,288 cells on 6,371 km; the commit's radius, not an Earth literal), the moisture `code / 255` (the annual runoff over 3,000 mm), the fill `fill_m(code)`, the erosion depth `max(0, depth_m(deposit) - core)` with `core` the layer's cell (the stored change plus the fill, STRM-089): equal to `erosion_depth_m(code, change, pit)`; between centres the read is bilinear, the erosion depth taken per cell and then interpolated;
- the plane grids are the local cells (deposit, fill) and the regional cells (area, moisture; the record's ratio); a read within one plane cell of a tile's edge reads the neighbouring tile's cells (STRM-088), clamped at the face's edge (no cross-fade across a cube edge); a cell whose tile has no channels takes the mean of the present cells beside it (left, right, below, above), else of the present diagonal ones: a value of the cell alone, so the read is continuous across the edges and corners of tiles without channels; a cell with no present neighbour has none, and a read of one gives none; a read over the commits of several regions takes each cell from the commit that holds its tile, so a read between two commits mixes both; a direction that is not finite or is zero is an error;
- its identity hashes the commit's id, the channels version, the version of the read rule and the ratio: another commit is another source.

#### Scenario: The reader
- **WHEN** a reader of the kind 21 channels exists
- **THEN** it reads under the commit's keys, decodes a tile once for workers asking together, and gives the erosion depth as `erosion_depth_m` does

### Requirement: STRM-080 The basin table is a stored kind
The lakes of the lake producer (GEN-163) SHALL be stored as one record of kind 19 per cube face, sorted by basin id, holding per lake the id, the floor and spill ids, the three levels, `q_in`, `q_out`, the area, the cells, the class and flags, and the tiles that hold its water.
- The key covers the table and producer versions, the hydrology parameters, the tile grid, the base id and the other inputs' identity: a table of another spec reads as absent.
- A damaged record or one of another version or grid is refused naming what was found; a decoder reserves no more than the payload allows; the encoder refuses what the decoder refuses.

Verify: A
Status: planned
Source: Architect 2026-11-10, GEN-163, item 15

#### Scenario: Round trip and refusals
- **WHEN** a table is written, read, and read under another spec, version or grid, and a payload is damaged
- **THEN** the lakes come back in id order, another spec reads as absent, and every damaged or foreign record is refused with the found value in the message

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

### Requirement: STRM-085 The runtime reads the channels of a tile through the commit and reports a failed read
The runtime SHALL read the channels that can touch an L tile through the same commit as the L tiles, decode them once in a byte-bounded least-recently-used cache, and return an error naming the tile and the commit for a missing or damaged block, never stopping the process.
- A commit without a channel graph has no reader, and the refusal says so.
- The bound is a reader parameter (default 64 MiB); the newest tile is kept.
- An evicted tile read again gives the same channels.

Verify: A
Status: active
Source: Architect 2026-11-10, item 15 PR 8; A3 section 7.4, CON-22

#### Scenario: A missing block
- **WHEN** the commit names a graph block whose record the store lacks
- **THEN** the read of a tile that block meets returns an error naming the tile and the missing record

### Requirement: STRM-086 The viewer's stored world gives the frame its river source
A stored world opened with the new chain's commit for `--erosion` SHALL hold a river source over the runtime reader of the commit the layer is read under when the commit holds a channel graph, and none when it does not; the source SHALL give the frame's river plan the grid of the commit's channels (the face edge and the L tile edge in cells, the nominal cell size of the K7 grid) and the channels of an L tile through the reader's bounded cache.
- The erosion note says whether the commit has a channel graph.
- The source reads under the same commit as the layer's tiles (CON-22).

Verify: A
Status: active
Source: Architect 2026-11-12 (item 15 PR 8), STRM-085, REND-059

#### Scenario: A commit without a graph
- **WHEN** a stored world is opened with a commit that holds no channel graph
- **THEN** it has no river source and its note says "no channel graph"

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

### Requirement: STRM-066 The layer has a min/max pyramid
The layer SHALL hold, with each tile, the min and max of each block of 32 x 32 cells of the tile's core, of each coarser level from 2 x 2 blocks below, and of the whole tile. It SHALL be stored with its tile or built when the tile is decoded (PR 6 builds it at decode, in f32, exactly over the dequantised core), and read through a `planet-generators` trait that `planet-cache` implements (CON-02). A stored pyramid holds `u16` over `[-H, H]` with `H` the body field's `max_abs_height_m`, the min rounded down and the max up.

Verify: A
Status: active
Source: ADR 0088 point 8, ADR 0088/0089 accepted 2026-11-01; SPIKE-83 (32 x 32 blocks; about 90 MB for the planet, built in seconds); built at decode accepted by the planner 2026-11-04 (kind 13's format stays as it is)

#### Scenario: Exact, rounded outward and nested
- **WHEN** a tile's pyramid is built at decode, or stored and read back, for tiles of 96, 100 and 40 cells
- **THEN** each node's range equals (built) or holds with an outward error under two steps (stored) the range of its cells, and each coarser node holds its children's range

### Requirement: STRM-067 The class weights are stored with the bake
The class-weights lattice (GEN-093, its geometry and its `u8` weights) SHALL be stored with the global bake as one channel with its class-list version, because class paint makes it more than a function of the seed. A store whose class-list version differs from the generator's SHALL be refused, naming both versions. A store without the channel SHALL open as before the channel existed.

Verify: A
Status: active
Source: ADR 0089 decisions 1 and 8, ADR 0080 point 3 (its "not stored" ends with ADR 0089's acceptance), ADR 0088/0089 accepted 2026-11-01

Detail: The channel is record kind 11 (`GlobalClassWeights`), one record per cube face filed under the face's level-0 tile; its key carries the bake's stage key as its source, the bake's resolution under tag 4, the cells per face edge under tag 1 and the number of classes under tag 14 (not the class-list version, so that a store of another version is found and refused). A record's payload is `codec (u8, value 1) | class-list version (u32 LE) | class-source version (u32 LE) | cells (u32 LE) | the lattice's content hash (16 bytes) |` the face's weights (`u8`, row `j` outer, then `i`, 8 bytes a point). A store with records of the kind but of another class-list version, an incomplete face set or weights that do not match the hash is an error naming the record. The reader returns the stored class-source version and the caller compares it with the generator's (the key does not carry it); the class weights SHALL be loaded before the relief channels, because a changed class-list version is refused for the weights but reads as absent for the channels. The layout is in the m9-bake design.

#### Scenario: Old and new stores
- **WHEN** `global16384` (without the channel) and a new store with the channel are opened
- **THEN** the old store opens unchanged, the new one reads the weights byte for byte as written, and a store of another class-list version is refused

### Requirement: STRM-068 The relief channels are stored with block ranges
The relief channels of GEN-099 (`k` and `m`, f32 on the coupled lattice, min and max per 32 x 32 block) SHALL be stored beside the global bake, versioned, as record kind 10 (`GlobalRelief`), one record per cube face filed under the face's level-0 tile: `codec (u8, value 1) | cells (u32 LE) |` the face's `k` plane then `m` plane (f32 little-endian, row `j` outer, then `i`). The block ranges are not stored: the reader recomputes them from the planes.

Verify: A
Status: active
Source: ADR 0088 point 1, ADR 0088/0089 accepted 2026-11-01; SPIKE-66, m9-bake design

Detail: The key carries the bake's stage key as its source, the bake's resolution (tag 4), the cells (tag 1) and, under tag 13, the channels' version, the class-list and class-source versions, the hash of the class lattice the channels were computed from, the step limit `max_step`, the ring radius and the taper: a changed lattice, version or parameter reads as absent, never as wrong. A store without the kind opens and reads as absent (the same as before the channel existed). Liveness (STRM-013): records of kinds 10 and 11 are judged like the bake's blocks (generator version, hash version and node set id equal the world's); a stale record is dropped by compaction. Together with the class-weights channel (STRM-067) they SHALL stay under 1 GB for a planet of Earth's size; the limit is a start value from the m9-bake design.

#### Scenario: Block ranges and size
- **WHEN** the channels of a synthetic bake are stored and read back, and their size for a planet is computed from the lattice sizes
- **THEN** every value lies in its block's stored range, and the planet size is under 1 GB

### Requirement: STRM-072 The layer's channels are stored beside kinds 12 and 13
The drainage area (GEN-110) and the deposited depth (GEN-111) SHALL be stored in the layer's store as record kinds 14 and 15, versioned and keyed, and read through a small API:
- kind 14 (`LayerArea`), one record per cube face filed under the face's root tile: `codec (u8, value 1) | cells (u32 LE, pass 1's cells a face edge) | key (16 bytes) |` a brotli stream (quality 5, window 22 bits) of the face's own cells as area codes (row `j` outer, then `i`), each row as its first byte and the wrapping differences along the row;

Verify: A
Status: deprecated
Source: owner 2026-11-04 (planner inbox #58.3, M9 plan I5a(c)); STRM-065, GEN-110, GEN-111; legacy chain: retires with the one bake path (ADR 0135, accepted), whose channels are GEN-208's and STRM-088's; retired with the legacy chain (ADR 0135, S-Erosion-8 E3, change o9-legacy-removal): the layer's channels of kinds 14 and 15 and `copy_areas`; the tile's channels are STRM-088's kind 21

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

Detail: - the class source's identity (`BakeInputs::id()`, covering the class source's and class list's versions, the lattice size and the class tables), the identity of the climate, the seed and the body's least ocean (`body.<n>.sea.min_area_fraction`; GEN-118: ground under it lies dry) enter the bake's read set as a query entry (kind 6; its parameters in that order, little-endian, its result zero; a read-set entry that is not a node of the definition, STRM-011), so the stage key and every key sourced from it differ from the legacy world's and from another seed's;
- a class source built for another seed or another least ocean than the world's SHALL be refused, naming both;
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

#### Scenario: Least ocean
- **WHEN** a definition with another least ocean is asked for its class source and its stage key, and a class source of another least ocean is given to a world
- **THEN** the class source has the definition's value, the key differs from that of Earth's value, and the second is refused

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

### Requirement: STRM-078 The store of a landmass build is measured from real pack records
The G-STORE measurement SHALL encode a build's state as pack records in tiles of 208 km and report, per item of A3 section 10, the records, the payload bytes and the bytes on disk with record headers and index entries, per land cell.
- Items without a builder SHALL be labelled estimated.
- The measurement SHALL NOT decide a store format.
- Gate G-STORE is not closed by this requirement.

Verify: D
Review: the measurement table of the g-store change (its design notes in PR #1316, removed at the archive), judged by the planner (the gate is a numeric gate, A3 section 12.1)
Status: planned
Source: A3 section 10 (G-STORE)

#### Scenario: the prototype landmass at two resolutions
- **WHEN** `landmass_scale 1 8 dump` and `landmass_scale 2 8 dump` are followed by `store_measure 1` and `store_measure 2`
- **THEN** the report lists every item with bytes on disk per land cell, and the written pack and index sizes match the sum of the records and index entries

### Requirement: STRM-079 The field bake, the space of a replacement and a compaction, and the edit items are measured on real records
The G-STORE remainder measurement SHALL report the field bake of the new chain, the space of replacement versions and the authored edit items, each from real bytes.

Verify: D
Review: the measurement tables of the g-store-2 change (its design notes in PR #1294, removed at the archive), judged by the architect (the gate is a numeric gate, A3 section 12.1)
Status: planned
Source: A3 section 10 (G-STORE), briefing item 14

Detail: - The field bake SHALL be the four channels of the production sample (`global::class_sample`) on the vertices of tiles of 208 km, encoded as the production block and as a narrow-channel variant with stated steps, reported in bytes a vertex by the land share of the tile, and in GB at the Earth case.
- A replacement SHALL be measured on the real packs of the build: new records of the footprint of an edit written beside the version 1, then `pack::compact`; the bytes on disk at rest, beside, at the peak during the compaction and after SHALL be reported for a median edit, the largest sampled edit and a full re-bake.
- The authored edit items SHALL be reported as the bytes of their canonical file text.
- Steady state and peak temporary space SHALL be reported as separate figures.
- The measurement SHALL NOT decide a store format and SHALL NOT close G-STORE.

#### Scenario: the prototype landmass
- **WHEN** `landmass_scale 1 8 dump`, `store_measure 1` and `store_space 1` have run
- **THEN** the field bake, the replacement table and the edit item sizes are printed, and the directory after the compaction holds the records of the live set only

### Requirement: STRM-084 The channel graph is a stored kind read through the commit
The bake SHALL store the channel graph as one record of kind 20 per L tile, holding the pieces of the segments inside the tile's block of H1 cells and one H1 cell beyond it, and the commit record SHALL name the blocks (commit layout version 3).
- A piece is a run of vertices of one segment on one face: the segment id and part, its first vertex's index, the segment's vertex count and all its lake cuts (so the producer's pieces follow from any one piece), the planar steps, the `Q_w` and bed codes.

Verify: A
Status: active
Source: Architect 2026-11-10 and 2026-11-11

Detail: - A damaged record, another layout or key, or a block other than the one asked is refused naming the record; a count the payload cannot hold is an error.
- A feed over the commit reads the blocks a window touches and returns K7's channels; a graph in area units is refused by the writer.
- Channels read through the commit give the L tiles of a bake that had them in memory.

#### Scenario: Round trip
- **WHEN** a face is baked with a graph and then baked again with the channels read through its commit
- **THEN** every L tile of the second bake equals the first byte for byte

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
- a smooth read of a regional plane within half a regional cell of a tile's edge reads the neighbouring tile's cells (as the depth of the retired legacy channels did); the fill plane is STRM-089's.

#### Scenario: Old and new commits
- **WHEN** a commit without channel lines and a commit with them are read
- **THEN** the first reads as before with no channels, the second gives each tile's planes, and a reader made for another spec refuses a record naming both keys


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

### Requirement: STRM-090 The fine channels of the nodes that span 12 to 48 cells are read from an atlas of the plane's own cells
A node of a view with channels (VIEW-066) whose edge spans 12 to 48 cells of the plane SHALL carry the plane's own cells of the deposit, the fill and the erosion depth (STRM-075) in a slot of one Rgba8Unorm atlas with a one-cell border, and the coarsest such node SHALL also carry the 5 by 5 texels its parent's block shows over it. The slot word SHALL be in lane y of the node's tile reference. The fragment SHALL read the cells with the plane's own bilinear rule, each code decoded to metres before the mix, and the coarsest node SHALL show `mix(fine read, the parent's block quadrant, morph factor)`.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E4, orders #217, #222 and #223), owner 2026-12-08 (S-GroundTex-1: one atlas, the block box-averaged at levels 10 and coarser), SPIKE-156 section 11, STRM-075, GEN-126, REND-074; lead 2026-12-09 (S-GroundTex-3 E1: the build off the frame thread, the stills), CON-22, REND-079
Detail:
- a slot holds the image of `n + 2` by `n + 2` texels, `n` the node's cells of the plane on one tile edge (a whole number from 12 to 48: on the alpine commit 48, 24 and 12 at levels 11, 12 and 13), texel `(i + 1, j + 1)` the plane's cell `(i, j)` of the tile and the border the neighbouring cells (clamped to the face as STRM-075 reads);
- the coarsest such node (`2 n` over 48, level 11 on the alpine commit) carries the quadrant of its parent's block below its cells: 5 by 5 texels, texel `(i, j)` the value the block of the parent (GEN-126) shows at its texel `(4 qx + i, 4 qy + j)`, `(qx, qy)` the node's quadrant of the parent: the footprint means through the block's own codes (the soil code over 8 m for the deposit, the depth codes over 64 m), as an atlas texel. It is read with the block's own bilinear rule (nodes at the integers), so at the end of the node's morph band (factor 1) the node shows what its parent shows. A parent above `BOX_MAX_LEVEL` (a commit whose cells put the coarsest atlas level lower down) has a block of lattice points: the node carries no quadrant and its handover has no blend;
- the codes: R the stored deposit code (`round(12 sqrt(m))`, no loss), G the fill and B the erosion depth as `round(255 sqrt(d / D_MAX))`, A 255 for a cell with a value and 0 for a texel outside the commit's cells; a value above its scale clamps to code 255; the half step of a code is about 0.50 m at 64 m and 0.25 m at 16 m for the fill, about 1.0 m at 64 m for the erosion depth, 0 for the deposit of a stored cell;
- the scales (ADR 0108 point 4): `FILL_MAX_M` 256 m (Earth-calibrated: the alpine commit's fill reaches 67 m steps; held by this format, no world-definition parameter yet) and `EROSION_MAX_M` 1,024 m (the alpine commit's spread is 685 m; the same); `BOX_MAX_LEVEL` is GEN-126's;
- the plane's own bilinear read is the shader's: four `textureLoad` of the cell centres, each decoded, mixed in metres (no hardware filter), so the read at a cell centre is the cell's decoded value and between centres the plane's mix; a texel without a value makes the read absent only where it carries weight, and the node then reads the blocks. `tile_channels` caps the fill and the erosion depth at the block's 64 m (GEN-126): the ground shading consumes no more, so their steps above 64 m are masked by it; a fragment makes the read once and reads the quadrant only inside the morph band (REND-079);
- the slot word is in lane y of the node's tile reference, the lane the reference left free, not in the river layers' buffer (both are fragment-visible storage buffers already bound; no new one): bit 31 set when the node has a slot, bits 0-15 the slot, bits 16-23 `n`, bit 24 the quadrant; a node with no word (coarser nodes, finer ones, a node whose cells are absent) reads the channel and driver blocks as before; the deposit the atlas gives the drivers is capped at 8 m like the soil code;
- the atlas holds `ATLAS_SLOTS` slots of 50 by 55 texels (11 kB each, estimated: the node counts of a view are to be measured), one texture for every frame of the ring; the plan carries each node's slot and, for a slot to write this frame, its texels, so the renderer executes the plan and decides nothing (CON-03); a tile keeps its slot while it is drawn, the least recently drawn slot (a total order of the tiles) is taken for a new tile and its texels are rebuilt from the readers if the tile comes back, the nodes that get none are counted in the plan and cost no reads, and at most 16 slots are written a frame (the others come on the next frames and read the blocks meanwhile); a tile the store cannot give is skipped, its node reads the blocks, and it is asked again on the next frame (the tiles built before it keep their slots and their texels are in the frame's entries);
- where the slot images are built (CON-22): in the window, as `Prefetch` jobs of the terrain share, off the frame thread (at most 32 queued a frame; at most 256 queued, running or ready and not yet placed; the ready images of tiles a frame does not ask are dropped once 128 wait), a node reading its blocks until its image is ready; the frame's room (its free slots and those of tiles it does not draw) is counted once, and each image asked for, pending or built, takes one, so a node is built only when it would get a slot and a frame asks for no more images than it can place; a node whose image is pending holds no slot; which frame a node's image arrives in depends on the pool's timing (the image itself does not); every other view (the stills, the `test-render` scenes, a test) builds the images in the plan, so no frame it captures depends on a pool's timing, and the stills build all of a pose's slots on its first frame;
- the plan's time on the frame thread: a settled frame (every atlas node holds its slot) builds and writes nothing and plans 1,000 nodes within 0.5 ms (the gate's tier-B bound; a timed assertion of the CPU tests, a median of 21 plans with a margin of over 80 on the measured 0.003 to 0.006 ms); on the reference machine the stills over the alpine region report the first plan's build of the pose's slots and the settled plan's time (CON-20); an in-window p99 waits for a window harness that closes by itself;
- the views that build it: with `--channels on`, the window over a commit (`--commit`, `--erosion`) or the regions (`--regions`), and the stills scenes of `test-render` (`capture-stills`, `shadow-cost`, `shadow-layer1`, `ground-baseline`), which log each pose's atlas nodes by level; without `--channels` nothing changes (GEN-073);
- the handover (the owner's bound, S-GroundTex-2 E4): the deposit's step at the level 10/11 handover after the morph blend is at most 0.15 of the plane's p5-p95 spread at p95 on the alpine commit, and at the 13/14 handover (a hard step: the exact read against level 14's block) at most 0.15 at p95; levels 11 to 13 among themselves have no step (the same cells). These figures are measured by the example `atlas_handover` on the real commit, which is not in CI, and recorded in the PR; the tests assert the mechanism: the quadrant equals the parent's block within the half step of the atlas code, so the node ends its band on its parent's read;
- no new fragment storage buffer (VIEW-001's count is unchanged): the atlas is a texture read with `textureLoad`.

#### Scenario: The atlas holds the plane's cells
- **WHEN** the slot of a node is built from a stored commit and read at the centre of each of its cells
- **THEN** each channel is the plane's value at that centre within the half step of its code, and the border cells are the neighbours'

#### Scenario: The handover
- **WHEN** the quadrant of a node of the coarsest atlas level is compared with the block the tile builder makes for its parent
- **THEN** each texel equals the block's within the half step of the atlas code

#### Scenario: A build off the frame thread
- **WHEN** a frame asks for a node whose image is being built off the frame thread
- **THEN** the node holds no slot and takes none from a drawn tile, reads its blocks, and gets a slot with its texels in the frame its image is ready; a frame with room for one image asks for one

### Requirement: STRM-091 The rain map is a record of the global bake
The global bake SHALL store its rain map (GEN-243) as one record of kind 22 under a key that has the bake's stage key as its source. `build_global` SHALL write the record when the store does not hold it under that key, from the stored blocks, without baking a block again; `verify_global` SHALL compare it with the map recomputed from the stored blocks. A store without the record SHALL open, and its far tiles SHALL draw their own rain.

Verify: A
Status: active
Source: owner 2026-12-31, ADR 0148 (proposed), GEN-243, STRM-012, STRM-025
Detail:
- key: kind 22, the root tile of face 0, the stage key as source, the bake's resolution under tag 4, implementation `rain-map-v1`, no reads; another rain is another stage key and so another map;
- payload: codec version (u8), the bake's resolution (u32), raw length (u32), one LZ4 block of the codes as a plane of low bytes and a plane of high bytes; at most 3.2 MB before the LZ4 block;
- a hostile header is refused before anything is allocated;
- a store made before this record gains it with `generate --global-dir DIR`; until then the world says so once, naming that command.

#### Scenario: Built once, added to an older store
- **WHEN** a bake is built on 1 and 3 threads, built again, and a store with every record but this one is built again
- **THEN** both maps equal the map of the same bake in memory, the second build writes nothing, and the older store gains only the map

#### Scenario: Verified
- **WHEN** a map with one wrong node, and one with an unknown codec version, stand under the current key
- **THEN** `verify_global` names the node and the damaged record
