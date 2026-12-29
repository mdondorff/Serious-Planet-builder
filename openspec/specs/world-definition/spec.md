# world-definition Specification

## Purpose
The WorldDefinition as the single source of truth for all world content (CON-05): a versioned file format with tested migrations (CON-10), canonical hashing, recorded reads so a generator's keys cover exactly what it read (CON-06, ADR 0006), and incremental invalidation when the definition changes (ADR 0007).

## Requirements

### Requirement: WDEF-001 Single source of truth
The WorldDefinition SHALL be the only source of world content; every runtime representation (tiles, meshes, textures, instances) SHALL be regenerable from it and from nothing else.

Verify: A
Status: planned
Source: CON-05

#### Scenario: Regenerate
- **WHEN** all cached tiles are deleted and regenerated from the definition
- **THEN** the regenerated tiles are bit-identical to the deleted ones

### Requirement: WDEF-002 Schema version and migrations
The WorldDefinition SHALL be stored as TOML with a top-level `schema_version` (6; the Detail lists the steps), independent of the generator version. Loading SHALL require the version, reject a newer one and a gap in the migration chain with an error that names what to do, apply the migrations from the file's version to the current one in order, and fail with the step's message when a migration fails. Files of every older schema version in the fixture set SHALL load through tested migrations and equal the current-layout definition of the same content. Values SHALL be non-negative integers (a `u64` above `i64::MAX`, and only that, as a canonical decimal string) and finite floats, typed by their literal except for the paths the program reads (`world.seed` an integer, `body.<n>.radius_m`, `body.<n>.sea.level_m`, `body.<n>.sea.min_area_fraction` and every `liquid.<k>.*` node a float, `body.<n>.sea.liquid` an integer, where an exact integer literal is accepted for the float and a float for the integer is an error); the one string value is `world.height_field` (letters, digits, `_` and `-`), which every other path rejects as a string and which is rejected as a number, the one array is `world.site` (GEN-108), and the tables `surface_material` and `cover` follow their own keys (WDEF-021, WDEF-024); any other value, a negative integer, a key outside letters, digits, `_` and `-`, or a reserved name (`derived`, `schema_version`) SHALL be an error naming the path. Writing SHALL be canonical (version first, sorted tables, shortest round-trip floats) and reading it back SHALL give the same nodes, height-field id and tables bit for bit.

Verify: A
Status: active
Source: CON-10, WDEF-021, WDEF-024, S-GroundTex-7 E2, S-Instancing-2 X1 schema step
Detail:
- version 6 since the cover kind table of a body (WDEF-024): a body without a table places no cover; the step from 5 writes the Earth cover table into every body of the file without one whose surface material table (explicit, else the Earth preset) names every material the Earth table uses, so a version-5 file keeps the cover it was drawn with; a file of version 5 or older that holds a `cover` table is refused; a version-3 file (its migrated preset has no `forest`) gets no cover table;
- version 5 since the Earth preset of version 5 (WDEF-021: shallow-water overlap, sand break-up `k = 150`, `forest` surface-type rule targeting `forest` id 10): the step from 4 writes version 4's preset into every body of the file without a table (while leaving bodies that already carry an explicit table or version 3's migrated table untouched), so an older file means what it meant;
- version 4 since the Earth preset of version 4 (WDEF-021): the step from 3 writes version 3's preset into every body of the file without a table, so a file means what it meant;
- version 3 since the surface material table of a body (WDEF-021): a body without a table has the Earth preset, so the migration from version 2 is the identity;
- version 2 since the liquid table and the sea of a body (WDEF-006): version 2 only adds keys, so the migration from version 1 is the identity.

#### Scenario: Old fixture
- **WHEN** a fixture written by an older schema version is loaded
- **THEN** it migrates and equals the current-version fixture of the same content (the version 1 fixture through the identity step to version 2, the version 2 fixture through the identity step to version 3, the version 3 fixture through the step that writes version 3's Earth preset to version 4 and keeps it through step 4 to version 5, the version 4 fixture through the step that writes version 4's Earth preset to version 5, and the version 4 and 5 fixtures through the step that writes the Earth cover table to version 6, which the version 3 fixture does not get because its material table has no `forest`; the engine is also tested with a synthetic three-version chain)

#### Scenario: Unloadable file
- **WHEN** the version is missing, newer than the build, or has no migration path, or a value cannot be stored exactly
- **THEN** loading fails with an error that names the version or the path

#### Scenario: Height field id
- **WHEN** a file sets `[world] height_field = "cpu-terrain-v1"`, and when it sets the same path to a number or any other path to a string
- **THEN** the first loads, equals the definition built in code and round-trips; the others fail naming the path

### Requirement: WDEF-003 Canonical hashing
Every definition node SHALL have a content hash over a canonical byte encoding (path, value type and exact value bits) that does not depend on field order, platform or insertion history, and the definition hash SHALL be a function of the set of nodes only, taken from the parsed nodes of a TOML file and never from its bytes, so comments, key order, whitespace and table style never change it. The height-field id of the definition (`world.height_field`, GEN-018), when set, SHALL enter the base hash as one more entry under that path, and a definition that names none SHALL hash exactly as it did before the id existed. `world.site` (GEN-108) is held outside the nodes and enters no hash.

Verify: A
Status: active
Source: ADR 0006

#### Scenario: Formatting
- **WHEN** the same definition is written with other comments, key order, spacing, table style or numeric spelling of an exact value (`6.371e6`, `6371000`)
- **THEN** it loads to the same nodes and the same hash

#### Scenario: Reordered fields
- **WHEN** the same definition is built with its entries inserted in a different order
- **THEN** the node hashes and the definition hash are equal

#### Scenario: Height field in the hash
- **WHEN** a definition names a height field, another names a different one, and a third names none
- **THEN** the three hashes differ, and the third equals the hash of the same nodes without the id

### Requirement: WDEF-004 Read recording
Generators SHALL read definition inputs only through a context that records every read with the hash of the node read; the hash of the recorded read set SHALL be what enters cache keys in place of the seed, a body's id SHALL be part of that read set, and spatial queries record the hash of each cell read (WDEF-005), and a missing node SHALL be an error naming it. A field built directly from a seed (`Reference(seed)`, the single planet's seed) SHALL key exactly like one built through a context over a definition with that world seed for `BodyId(0)`; other bodies key by their derived seed and id, so their fields come from the generator.

Verify: A
Status: active
Source: CON-06, ADR 0006

#### Scenario: Unrecorded read
- **WHEN** a generator is given a definition whose unread node changes
- **THEN** its output and key are unchanged, and when a read node changes both change

#### Scenario: Bodies
- **WHEN** the same generator reads two bodies of one definition
- **THEN** their keys differ

### Requirement: WDEF-005 Incremental invalidation
Authored items SHALL be indexed by spatial cell, a `TileId` of the tangent-warp mapping at a level per body chosen so a cell is about 40 km wide (level 8 at Earth's radius, computed with `libm` from the body's radius), re-filed whenever the body's radius changes, and each item SHALL keep its unit direction so a move inside a cell is a change. The cell is the lookup index and no longer the invalidation unit: a generator SHALL read the items of a layer for a tile only through a footprint query (WDEF-007) that records the items whose reach touches the tile, so a read is never silently stale; a tile coarser than the cell level, or one that needs more than 16 rings of candidate cells, scans the items of the body, and the result is the same set whichever way the candidates are found (a tile three or more levels above the cell level records region summaries instead of the result, WDEF-008). A cell query that records the hash of one cell, an empty cell included, remains for readers of a whole cell. A field that queries items SHALL say so (`reads_cells`) and report the read set of each tile (`inputs_hash_for`, given the mapping, which must be the tangent warp), so that adding, moving, editing or removing an item changes the keys of exactly the tiles its reach touches and no others, and editing a node no generator read changes no key. The definition hash SHALL cover the items, the base hash (ADR 0007) the nodes only, and a definition with items SHALL NOT be written to a TOML file that cannot carry them.

Verify: A
Status: active
Source: report §5, ADR 0006, ADR 0007, ADR 0066

#### Scenario: Local edit
- **WHEN** an item in one cell is added, moved, edited or removed
- **THEN** only tiles whose footprint query returns the old or the new item (the tile's cap, its halo and the item's reach) change height and mesh key, and restoring the item restores every key exactly

#### Scenario: Empty cell
- **WHEN** a generator queried a cell or a tile footprint and found nothing, and an item is then added there
- **THEN** its read set and so the keys of the tiles that queried it change; an item out of every reach changes nothing

#### Scenario: Radius edit
- **WHEN** a body's radius changes across a cell-level boundary
- **THEN** its items follow to the cells of the new level and are still returned by the queries that cover them

#### Scenario: Hashes
- **WHEN** items are inserted in any order, or all removed
- **THEN** the definition hash is equal for equal content and equals the node hash when there are no items; the base hash never changes with items

### Requirement: WDEF-006 Liquid kinds and the sea of a body
Liquid kinds SHALL be a **parameter table in the world definition**, not a code enum (the owner's M5 constraint 3, ADR 0041 point 3): a row is a kind id `<k>` and nine float nodes `liquid.<k>.colour_r|colour_g|colour_b` (the liquid's colour in deep water, linear RGB, each in [0, 1]), `emission_r|emission_g|emission_b` (emitted radiance in units of the scene's sun illuminance, linear RGB, each at least 0; water 0, lava above), `viscosity_pa_s` (above 0), `wave_amplitude_m` (at least 0; 0 means no waves) and `wave_length_m` (above 0 when there are waves); a row with a missing, non-numeric, non-finite or meaningless node SHALL be an error naming it. A world that defines no `liquid.*` node SHALL have the Earth table, one liquid with id 0, water; a world that defines any SHALL have exactly the rows it defines (nothing merged), so a definition that never mentions liquids keeps the hash it had and a definition with a table is a different definition (WDEF-003). The **sea** of a body SHALL be three optional nodes with Earth defaults: `body.<n>.sea.level_m` (the water level W of the sea, a finite float, default 0), `body.<n>.sea.liquid` (the kind id, an integer up to `u32::MAX`, default 0) and `body.<n>.sea.min_area_fraction` (the area threshold of the ocean connectivity as a fraction of the body's surface, from 0 to 1, default `EARTH_OCEAN_MIN_AREA_FRACTION`, 1e6 km^2 of an Earth surface); a wrong type, a non-finite level or a fraction outside [0, 1] SHALL be an error naming the node. A generator reads the table and the sea through the recording context (`GenContext::liquids`, `GenContext::sea`), which records the nodes the definition sets (none when it sets none), so adding or changing a node changes the read set of exactly the generators that read it. Class of the attributes (ADR 0035): colour, emission, wave amplitude and wavelength are **presentation parameters held as definition nodes** (nothing in a generator or a CPU system reads them; bound: exact, the validated ranges above); viscosity is world data that a field may read later; the sea's level, liquid and threshold are field inputs (GEN-022, GEN-023). Because the nodes are in the definition, editing a liquid's colour changes the definition hash (CON-09 cost, ADR 0051 point 1); the look file (ADR 0042 point 6) overrides how a liquid is presented for display only, and where it sets a value it wins over the definition's. The sea's liquid SHALL name a row of the table, and a body whose sea names none SHALL be refused when its bake is opened, naming the node.

Verify: A
Status: active
Source: owner's M5 constraint 3, ADR 0041 points 1 to 3, ADR 0006, ADR 0035, CON-05, CON-10

#### Scenario: Defaults
- **WHEN** a definition sets no liquid and no sea
- **THEN** its table is the Earth table (water), its sea is level 0 of liquid 0 at the Earth threshold, its hash is the hash it had before the table existed, and a generator that reads them records nothing

#### Scenario: A table
- **WHEN** a world defines liquids 0 and 7 (water and lava) and a sea of kind 7
- **THEN** its table has exactly those rows, every field of every row is in the hash, the sea names kind 7, another body has the Earth sea, and a read of the table records its nodes

#### Scenario: A dangling kind
- **WHEN** a body's sea names liquid 5 and the table has no such row
- **THEN** opening its bake is refused naming `body.0.sea.liquid` and the kind

#### Scenario: Bad rows
- **WHEN** a row has a colour above 1, a negative emission, a zero viscosity, waves without a wavelength, a missing node or an integer where a float is read
- **THEN** it is refused naming the liquid and the field, and nothing is written by a refused row

#### Scenario: The file
- **WHEN** a hand-written file defines two liquids and a lava sea with integer literals for float nodes
- **THEN** it loads to the definition built in code and writes back canonically

#### Scenario: What the bake reads of the sea (ADR 0051 point 1)
- **WHEN** the bake reads the sea nodes
- **THEN** it reads them from the definition directly, outside the recording context, and the area threshold reaches the ocean block key as an output parameter (STRM-023)

### Requirement: WDEF-009 128-bit item ids and content hashes
The id of an authored item (`ItemId`) and its content hash (`ItemHash`) SHALL be 128 bits (`u128`; ADR 0066 point 6, ADR 0023 point 2), and every encoding of an id SHALL be 16 bytes big-endian, so the byte order is the numeric order (the application order of equal priorities, the order of `item_ids`, the order of a footprint result). A hash that was defined over 64-bit ids and content hashes SHALL be unchanged for values below 2^64: the definition hash, the cell hash and the footprint hash (64-bit words) write the low words where the 64-bit value stood and the high words of the rows that have any, behind a marker and a count, after the rows (the header fixes the rows' number and width, so the tail cannot be taken for rows; no tail when every value is below 2^64); the cache's query-result hash (bytes) has no header, so it writes 40-byte rows of the low 8 bytes and, when a row is wide, a tail read from the end (the wide rows' index and high words, the count of wide rows, the count of rows and a marker byte: `20 n + 9` bytes, never a multiple of 40); the item hash of the footprint writes the content hash as 8 bytes when it is below 2^64 and as 16 bytes otherwise. A value above 2^64 SHALL reach every hash it reaches below it, and two different sets of items SHALL NOT hash alike because of the tail. The ULID text of an id and the item file are AUTH-005.

Verify: A
Status: active
Source: ADR 0066 point 6, ADR 0023 point 2, ADR 0018

#### Scenario: Wide values everywhere
- **WHEN** items with the largest id and content hash are put into a definition, found in a cell and in a footprint, and removed
- **THEN** they work as any item, the ids order numerically, and the definition hash is a function of the set of items whatever the insertion order

#### Scenario: Narrow values keep their hashes
- **WHEN** the pinned known answers of the footprint and summary hashes and a query result of ids and hashes below 2^64 (the old encoding written out in the test) are computed
- **THEN** they equal what a 64-bit build gave

#### Scenario: Wide never aliases narrow
- **WHEN** an id or a content hash differs from another only in its high 64 bits, in any row of a result
- **THEN** the definition, cell, footprint and query-result hashes all differ, and which row is wide matters

### Requirement: WDEF-007 Item reach and the footprint query
An authored item SHALL carry `reach_m` (the distance from its anchor beyond which it changes no output of any stage) and `max_delta_m` (a bound on the height change anywhere in its reach), both finite and at least 0, a layer name and an integer priority. An item whose `reach_m` is over one nominal cell edge (40 km, independent of the body's radius, so a radius edit cannot leave an item over it) or whose numbers are not finite SHALL be refused, naming the item and the limit, and the definition SHALL be unchanged. A footprint query (query kind 3) SHALL take the body, the layer, a tile of the tangent-warp mapping and a halo (a fraction of the tile edge, finite and in `[0, 1]`, `-0.0` read as `0.0`) and SHALL return the items of the layer whose anchor lies within the tile's bounding cap enlarged by the halo and the item's reach, tested in f64 with `libm` with a fixed relative margin, so a false positive can change a key and never an output and a false negative is a defect. For a tile that records region summaries (WDEF-008) the footprint result is what the generator receives and the read carries kind 4 entries instead; the rest of this requirement is about the kind 3 entry. Its entry in a read set SHALL be the parameters `body u32 | layer (u32 length + UTF-8) | tile raw id u64 | halo f64 bits` and the 128-bit hash of the result: the items in application order (priority, then id big-endian), each as a 16-byte id and a 128-bit item hash under `planet-builder footprint item v1` (the item file's own content hash keeps `planet-builder item hash v1`, ADR 0066 point 6), hashed under `planet-builder footprint result v1`; an empty result is that hash over empty input. An item whose reach touches no tile of a read SHALL leave that read's key unchanged when it is added, moved, edited or removed (a tile that records region summaries is re-keyed by any item anchored in the cells it reads, a false positive). An item with a brush stamp that holds strokes SHALL be returned only when the reach test passes and some stroke reaches the cap: the angle between the cap's centre and the stroke's polyline (its point for a dab) is at most the stroke's radius over the body's radius plus the cap's angle, with the same margins (a stroke changes no output beyond its radius, GEN-030, and a distance to a polyline moves by at most the distance moved); the item's reach is a disc round its first point that holds the whole stroke and is several times the stroke's own area, so a long stroke re-keys only the tiles along it.

Verify: A
Status: active
Source: ADR 0066 points 1 and 2, SPIKE-13

#### Scenario: A brush stroke re-keys the tiles along it
- **WHEN** a brush item of one 20-point stroke 712 m long (radius 150 m, and the same at 1 km) is added and the footprint query is run for the tiles round it at levels where the reach disc holds at least 100 tiles
- **THEN** every tile with a sample within the stroke's radius of the polyline returns the item, and at least a third fewer tiles return it than the reach disc round the first point holds

#### Scenario: Reach limits the re-key
- **WHEN** an item with a reach of 150 m is added at a place and the keys of every tile of levels 8 to 16 are compared before and after
- **THEN** exactly the tiles whose bounding cap enlarged by the halo is within 150 m of the anchor, up to the margin, change their key, and removing the item restores every key

#### Scenario: Reach over the limit
- **WHEN** an item is put with a reach over one cell edge, a negative or non-finite reach or bound, or an empty layer name
- **THEN** the call is refused with the item id and the limit and the definition is unchanged, an item of the same id staying where it was

#### Scenario: Result material
- **WHEN** the same items are inserted in any order, or an item changes its direction, reach, bound, layer or priority
- **THEN** the result hash is equal for equal content in application order and changes with each of those fields, and an empty result is the pinned hash of empty input

#### Scenario: Tile alone
- **WHEN** a stage that reads items generates a tile alone, and the same samples are cut from its parent's grid or generated after its neighbours
- **THEN** the samples are bit-identical, whatever the order of generation

#### Scenario: Declared against recorded reads
- **WHEN** a generator samples items while a recording context observes it
- **THEN** every item it touched is in the footprint result its tile declared, and its output is unchanged beyond `reach_m` of every item and within `max_delta_m`

### Requirement: WDEF-008 Region summaries
A tile that is three or more levels above the cell level (it covers 64 cells or more) SHALL record its item read as region summary entries (query kind 4) instead of the footprint result: the smallest set of nodes of a Merkle quadtree over the cell grid that covers exactly its own cells and the margin ring of cells around them, one entry per node with the parameters `body u32 | layer (u32 length + UTF-8) | level u8 | node raw id u64` and the node hash as the result. A leaf SHALL be a cell at the body's cell level, hashed under `planet-builder cell hash v1` over its item rows in application order (each a 16-byte id and the 128-bit footprint item hash); an inner node SHALL be hashed under `planet-builder summary node v1` over its level and its four child hashes in child order; an empty subtree SHALL be the same function over empty children, so its hash depends on its level. The tree SHALL be kept per body and layer and an edit SHALL rewrite one node per level; the margin ring SHALL be wide enough that every item whose reach can touch the tile has its anchor in a covered cell: `ceil((cap arc - the arc from the tile centre to its nearest edge great circle) x radius + 40 km) / narrowest cell edge) + 1` rings, the narrowest cell edge being half the nominal width of a cell, and a tile that needs more than 64 rings SHALL read the six face roots. The items a generator receives for the tile SHALL be the footprint result. The halo of a field's footprint query is fixed by the field implementation and its version, so two reads of one tile with equal nodes never receive different items under an equal key. The node set of a tile is a pure function of the tile, the halo and the body's radius, so it SHALL be memoised across reads (a process-wide memo that starts over past a fixed size) without changing any result or key.

Verify: A
Status: active
Source: ADR 0066 point 3, SPIKE-13

#### Scenario: Edit under a coarse tile
- **WHEN** an item is added, moved, edited or removed inside the covered cells of a coarse tile
- **THEN** the tile's keys change, and an edit beyond the margin ring changes none

#### Scenario: One node per level
- **WHEN** an item is put or removed
- **THEN** exactly one node per level above its cell is rewritten, and every node equals the one a rebuild from the items gives

#### Scenario: Cover memo
- **WHEN** the node set of one tile, halo and radius is read twice, with a negative zero for a zero halo, and by several threads at once
- **THEN** the reads share one memoised set that equals the uncached one, and another halo, radius or tile is another set

#### Scenario: Node set
- **WHEN** the nodes of a tile's read are listed
- **THEN** they cover exactly the tile's cells and the margin ring's cells, with no overlap, and an empty subtree hashes differently at each level

### Requirement: WDEF-010 Stamp items
An authored item SHALL carry a kind and its parameters; the kinds are none, `hill`, `crater` and `plateau` (GEN-026), with `height_m` for a hill (signed), `depth_m` for a crater (at least 0) and `target_m` for a plateau (an absolute height) in an item file, one parameter in the stamp and two reserved at 0. A stamp SHALL be refused, naming the item and the reason, when `reach_m` is not above 0, a parameter is not finite, the hill's height or the crater's depth is above its `max_delta_m` in absolute value, or a crater's depth is negative. The content hash of a stamp SHALL be derived from its kind and parameters (BLAKE3-128 under `planet-builder stamp v1`; a given hash that disagrees is refused), so the kind and the parameters are part of every hash that covers the content: the item hash (WDEF-007), the footprint result, the region summary leaves (WDEF-008) and the definition hash; no hash format changes, and an item with no stamp hashes as it did before kinds existed. The footprint query SHALL return the stamp with each item, in the cap form (`footprint_items_cap`) as well as the tile form. An item file's `kind` and that one parameter SHALL map to the stamp (the stamp's reach is the file's `reach_m`, its bound the file's `max_delta_m`), the map SHALL round-trip, a stamp kind without its parameter SHALL be refused by the file's validation naming the key, other keys SHALL be ignored (they are in no hash), and for a stamp kind the item's content hash SHALL be the stamp's (the name, the notes and the recorded versions re-key nothing); a kind that is none of the three is a plain item that keeps the file hash.

Verify: A
Status: active
Source: ADR 0066 point 6, ADR 0067, M6 plan row E2

#### Scenario: Refusal
- **WHEN** a stamp is put with no reach, an amount above its bound, a negative crater depth or a non-finite parameter
- **THEN** the call is refused naming the item and the reason, and the definition is unchanged

#### Scenario: Hash
- **WHEN** the kind or a parameter of a stamp changes, and when an item of kind none is hashed
- **THEN** the content hash, the item hash, the footprint result, the summary leaf and the definition hash change in the first case, and the pinned known answers of the footprint and summary tests are unchanged in the second

#### Scenario: One source of truth
- **WHEN** a stamp is put with a content hash that is not the one its kind and parameters give
- **THEN** it is refused

#### Scenario: Item file
- **WHEN** a hill, a crater and a plateau item are written as files with their parameter, read back and put into a definition
- **THEN** each stamp equals the one it was made from, its content hash is the stamp's and stable, a stamp kind without its parameter is refused naming the key, and a kind that is none of the three keeps the file hash

### Requirement: WDEF-011 Line items
The stamp kinds SHALL include `ridge` and `channel` (ADR 0069): an open polyline of 2 to 64 points (`[[points]]` of the item file, AUTH-005), the first of which is the item's anchor, with the parameters `amount_m` (the crest height of a ridge, the bed depth of a channel; finite, at least 0, at most `max_delta_m`) and `width_m` (the half-width of the line; finite, at least 1). The item's `reach_m` SHALL be at least `width_m` plus the largest distance, on the body's sphere, of a point from the anchor, and stays within one nominal cell edge (WDEF-007), so the polyline and its width fit inside the reach. The stamp of a line item SHALL hold `[amount_m, width_m, 0]` and the points as unit directions, and its content hash SHALL be derived from the kind, the three numbers and, for a stamp with points, their count (`u32`) and bit patterns in order under `planet-builder stamp v1` (WDEF-010), so a change of a point, the width or the amount re-keys the tiles the line touches; a stamp without points hashes as before. An item file's `kind` and its two `[params]` keys SHALL map to the stamp and back, round-trip, and a line kind without either key SHALL be refused naming the key. A put of a line item SHALL be refused, naming the item and the reason, when a number is not finite or negative, the amount is above `max_delta_m`, the width is under 1 m, there are fewer than 2 or more than 64 points, two consecutive points coincide, a point lies farther from the anchor than `reach_m - width_m`, a point is not a unit direction, or the first point is not the anchor (to 1e-9 rad); the definition is then unchanged. The footprint of a tile (WDEF-007) SHALL return the line item with its points, shared and immutable. The `group` and `part` of an item file (a long line split into linked items by the command layer) SHALL not enter the stamp: the world definition sees independent items.

Verify: A
Status: active
Source: ADR 0069, M6 plan row E5, owner (2026-10-19), WDEF-010

#### Scenario: Refusal
- **WHEN** a ridge is put with a negative amount, an amount over `max_delta_m`, a width under 1 m, one point, 65 points, a repeated consecutive point, a point beyond `reach_m - width_m` of the anchor, or a non-finite number
- **THEN** the call is refused naming the item and the reason and the definition is unchanged

#### Scenario: Item file
- **WHEN** a ridge and a channel are written as files, read back and put
- **THEN** each stamp equals the one it was made from, the anchor is the first point, a missing `width_m` is refused naming the key, and the content hash is the stamp's

#### Scenario: Re-key
- **WHEN** a point, the width or the amount of a line changes, and when only its `group` or `part` changes
- **THEN** the footprint hash of a tile under the line changes in the first case and that of a tile out of reach does not, and the second case changes no hash

### Requirement: WDEF-012 Regions and surface types
The world definition SHALL hold a surface-type table (ADR 0069), a table of data and not a code enum, with the entries `rock`, `sand`, `grass`, `snow`, `forest`, `ice`, `desert`, `wetland` and `urban` in this order, each with its name and a debug tint (an sRGB colour). The item kind `region` SHALL be a closed polygon of 3 to 64 points (`[[points]]`, AUTH-005; the polygon closes from the last point to the first, which is the anchor) with the parameters `surface_type` (a whole number, the index of an entry of the table) and `mask_mode` (a whole number: 0 none, 2 cut inside: the edits of the layer are removed inside the outline and stay outside it), and the item's `mask_layer` (the name of the layer whose edits the region clips; required for mode 2, refused for mode 0). The mode 1, clip outside, is not available yet: it is refused naming the reason (a region that clips everything outside it must be read by every tile of its layer, which the footprint does not do; see `openspec/changes/region-mode1/design.md`). A region changes no height itself. The item's `reach_m` SHALL cover every point and stay within one nominal cell edge (WDEF-007), so a polygon larger than one reach is refused naming the limit. A put of a region SHALL be refused, naming the item and the reason, when an index is outside the table, a parameter is not a whole number, the mode is not 0 or 2 (mode 1 with the reason above), `mask_layer` is missing for mode 2 or given for mode 0, the polygon has fewer than 3 or more than 64 points, two consecutive points coincide (the last and the first included), the polygon crosses itself or has no area, a point lies beyond `reach_m` of the anchor, a point is not a unit direction, or the first point is not the anchor; the definition is then unchanged. A point is inside a region when it lies inside or on the polygon by the even-odd rule on the gnomonic projection of the points onto the tangent plane at the anchor (f64), a point behind that plane being outside. A region of mode 2 SHALL be filed in the layer `mask_layer` names, so the footprint of a tile of that layer returns it with its points when its cap meets the reach. A region's content hash SHALL be derived under `planet-builder stamp v1` (WDEF-010) by the rule of the Detail. A region of mode 0 stays in the item's own layer and changes no height.

Verify: A
Status: active
Source: ADR 0069, M6 plan row E5, owner (2026-10-19), WDEF-010, ADR 0138 points 5 (applied to the surface type and mode-0 polygons) and 9, WDEF-022
Detail:
- the content hash is of the kind, the mode and, for mode 2, the points; it leaves out the surface type and the points of a mode-0 region: a change of a point or the mode of a mode-2 region re-keys the tiles it touches, and a change of the surface type or of a mode-0 region's points moves the body's surface material hash (WDEF-022) and no height key;
- a region's surface type acts on the surface material through the table's surface-type rules (WDEF-021, GEN-221): it biases drivers and scales suitability, and never sets a material.

#### Scenario: The table
- **WHEN** the table is read
- **THEN** it has the nine entries in the order above, each with a tint, and an index of 9 or more is refused

#### Scenario: Refusal
- **WHEN** a region is put with an index outside the table, a mode of 3, a mode 1, a mode 2 without `mask_layer`, a mode 0 with one, two points, a self-crossing polygon or a point beyond its reach
- **THEN** the call is refused naming the item and the reason (mode 1 naming the missing footprint read) and the definition is unchanged

#### Scenario: Inside
- **WHEN** points inside, outside, on an edge and at a vertex of a concave polygon are tested, near the pole and across the antimeridian included
- **THEN** inside and on-edge points are inside, the others outside, and the answer does not depend on the order or starting point of the polygon's points

#### Scenario: Footprint
- **WHEN** the footprint of a tile that meets a mode-2 region of its layer and of one that does not is asked, and of a tile of another layer
- **THEN** the first returns the region with its points, the second and the third do not

#### Scenario: Re-key
- **WHEN** a point, the mode or the mask layer of a mode-2 region changes, and then its surface type changes
- **THEN** the footprint hash of a tile it clips changes for each of the first three and that of an unaffected tile does not, and the surface type changes no footprint hash and moves the body's surface material hash

### Requirement: WDEF-013 Brush items
The stamp kinds SHALL include `brush` (ADR 0070): an ordered list of 1 to 64 strokes (`[[strokes]]` of the item file, AUTH-005), each with a kind (`raise`, `lower`, `smooth` or `flatten`), `radius_m` (finite, at least 1, at most one nominal cell edge), `strength_m` (finite, above 0: the largest height change of the stroke at its centre line), for a flatten `target_m` (finite: the height it levels towards, metres above the reference surface) and 1 to 64 points of its own (4,096 in all), no two consecutive points of a stroke equal. The item has no `[params]` and no `[[points]]`; its anchor is the first point of the first stroke. The item's `reach_m` SHALL be at least the largest `radius_m` plus the largest distance, on the body's sphere, of a point from the anchor, and stay within one nominal cell edge (WDEF-007). The item's `max_delta_m` SHALL be at least the sum of the `strength_m` of its strokes and at most 100,000 m. The stamp of a brush item SHALL hold the parameters `[0, 0, 0]` and the strokes (kind code `u8`: 0 raise, 1 lower, 2 smooth, 3 flatten; radius, strength and target as bit patterns with `-0.0` made `0.0`, the target 0 bits when absent; the points as unit directions), shared and immutable, and its content hash SHALL be derived under `planet-builder stamp v1` (WDEF-010) from the kind, the three numbers and then, a brush having no points, directly the stroke count (`u32`) and per stroke the kind code, the three numbers as bits, the point count (`u32`) and the point bit patterns, so a change of a point, a radius, a strength, a target, a kind or the order of the strokes re-keys the tiles the item touches; a stamp without strokes hashes as before. A put of a brush item SHALL be refused, naming the item, the stroke and the reason, when a number is not finite, a radius is under 1 m or above a cell edge, a strength is not above 0, a flatten has no target or another kind has one, there are no strokes, more than 64 strokes, a stroke without points or with more than 64, more than 4,096 points in all, two consecutive points of a stroke coincide, a point lies farther from the anchor than `reach_m` less the largest radius, a point is not a unit direction, the first point is not the anchor (to 1e-9 rad), or `max_delta_m` is under the sum of the strengths; the definition is then unchanged. The footprint of a tile (WDEF-007) SHALL return the brush item with its strokes, shared and immutable. An item file's `kind` `brush` and its strokes SHALL map to the stamp and back and round-trip.

Verify: A
Status: active
Source: ADR 0070, M6 plan row E6, WDEF-010, WDEF-011

#### Scenario: Refusal
- **WHEN** a brush is put with a radius of 0.5 m, a strength of 0, a flatten without a target, a raise with a target, 65 strokes, a stroke of 65 points, 4,097 points in all, a repeated consecutive point, a point beyond `reach_m` less the largest radius, a `max_delta_m` under the sum of the strengths, or a non-finite number
- **THEN** the call is refused naming the item, the stroke and the reason and the definition is unchanged

#### Scenario: The stamp
- **WHEN** a brush item is put and its footprint is read, and each stroke field, a point and the order of two strokes change in turn
- **THEN** the footprint returns the item with its strokes, shared, the stamp's content hash equals the hash of the layout above computed independently in the test, every change gives another hash, and a ridge or a hill hashes as it did before

#### Scenario: Item file
- **WHEN** a brush item is converted to a file and back
- **THEN** the strokes round-trip bit for bit and the definition hash after putting it back is the one before

### Requirement: WDEF-014 The footprint query finds its candidates by reach class
The footprint query (WDEF-007) SHALL take its candidates from an index by reach class (`ReachIndex`). Items are filed in five classes by reach (largest reach 400 m, 1.6 km, 6.4 km, 25.6 km, 40 km), in cells whose nominal edge is at least twice the largest reach of the class. A query looks up the cells within the rings its cap needs, or takes the whole class when the lookups cost more than the entries, and checks each candidate against the cap on a widened chord before the exact touch test. The result SHALL equal the scan of every item's. The index is derived data, kept in step with every put and remove and rebuilt on a radius change.

Verify: A
Status: active
Source: opus-planner (2026-10-22, SPIKE-29 fix 4), WDEF-005, WDEF-007

#### Scenario: Equal to the scan
- **WHEN** 900 items of every reach class, two layers and two priorities, at random places across face seams, corners and the poles and in a cluster, are queried by point caps, small and large caps, whole-sphere caps and tiles of levels 4 to 20 with halos 0, 0.5 and 1, after the puts, after replacing 60 items, after removing 100 and after a change of the radius
- **THEN** every query gives the ids, in application order, that the scan of every item gives

#### Scenario: Near the cap
- **WHEN** 10,000 items of 300 m reach on a grid 2 km apart and five of 30 km are queried by a point cap, caps of 600 m, 5 km and 20 km, and a point over empty ground
- **THEN** the point cap looks at fewer than 400 entries, the caps at most 500, 1,500 and all, and the empty ground at most 10

### Requirement: WDEF-015 A tile's footprint reads without the result
`GenContext::read_footprint` SHALL record the reads of `query_footprint` (WDEF-007) without making its result. A tile coarser than the cell level records summary nodes and no items, so the footprint find, which builds every item that reaches the tile's cap, SHALL NOT be made for it. The records and the read-set hash SHALL equal those of `query_footprint` for every tile level, halo and layer, and the refusals SHALL be the same. The stamp stage declares its tile reads (`ItemReader::tile_reads`) through it. `summary::empty_hash128` SHALL give the hash of an empty subtree from a memo, not by a chain of hashes at every miss.

Verify: A
Status: active
Source: opus-planner (2026-10-22, SPIKE-29 follow-up: the plan after an edit), WDEF-007, WDEF-008

#### Scenario: Same reads
- **WHEN** a world of 120 items in two layers is read for tiles of levels 0, 3, 5, 8, 12 and 20 at four places, with halos 0, 0.25 and 1, by `query_footprint` and by `read_footprint`
- **THEN** the records and the read-set hashes are equal in every case, and a halo of 1.5, a NaN halo and a body that does not exist are refused by both

### Requirement: WDEF-016 The places where items differ
`WorldDefinition::item_changes_from(older)` SHALL return, for every item that is in one definition and not in the other, or is in both with another record (place, reach, layer, priority, amount or stroke), the unit direction and reach it has in `self` and the ones it has in `older`. An item that is the same in both SHALL give nothing. The places SHALL be returned for every such item (none left out), so that what depends on the items at a distance from them can tell what a change cannot reach (STRM-034).

Verify: A
Status: active
Source: opus-planner (2026-10-22, SPIKE-29: plan-cache-keep), STRM-034

#### Scenario: The differing items
- **WHEN** an item is added, one removed, one moved, one given another reach, one another priority and one put again unchanged
- **THEN** the places are those of the first five, as they were and as they are, and the unchanged one gives none

### Requirement: WDEF-017 The relief scale of a body
A body MAY set `body.<n>.relief_scale`, a factor from 1 to 4 (default 1), on the elevation of its global field about 0 m (the default world's sea level; below 1 the coast band of the water code, measured on the unscaled bake, would leave dry pits). A value that is not a number or lies outside the range SHALL be an error naming the node. `GenContext::relief_scale` SHALL record the node in the read set when the definition sets it and record nothing when it does not, so a definition that sets none keeps every key it had. The node is a float in the TOML file (`[body.0] relief_scale = 2.5`).

Verify: A
Status: active
Source: owner (2026-10-22, via opus-planner): exaggerated heights to judge relief, CON-05, CON-06

#### Scenario: The range and the reads
- **WHEN** a definition sets 1, 2.5, 3, 4, 0, 0.25, 4.01, NaN, and a plain one is read through a context
- **THEN** the first four are kept, the rest are refused with the node's path, a plain definition reads 1 and records nothing, and each set value has its own read-set hash and round-trips through the file

### Requirement: WDEF-018 The chunk stage setting in the definition
The `chunk_stage` settings of the layers (GEN-039) that differ from the default `under` SHALL enter the definition hash after the items. A definition with items SHALL also hash the chain-order era (`CHAIN_ORDER_ERA`, 2 since `under` became the default), so a world made under the `on-top` default has another key. A definition without items and without settings SHALL hash as it did before. The settings are set in code and are not carried by the TOML file yet. The setting acts on no build since ADR 0086; it is read into the hash so that the hash of a stored world does not change.

Verify: A
Status: active
Source: GEN-039, WDEF-003, m8-chunk-version

#### Scenario: Hash
- **WHEN** a layer is set to `on-top` and back to `under`
- **THEN** the hash differs while it is `on-top` and equals the plain definition's hash again afterwards

### Requirement: WDEF-019 The regions file names a world's region boxes outside the definition
A world's region boxes SHALL live in `regions.toml` beside its definition file (`<world-dir>/regions.toml`), outside the `WorldDefinition` and every cache key, like the site bookmarks.
The file SHALL hold `format_version = 1` and one `[[region]]` per box with exactly `name`, `face`, `tiles_per_edge`, `i0`, `j0`, `i1`, `j1`: an inclusive rectangle of L tiles of one face. Names SHALL be unique, 1 to 40 characters of `a-z`, `0-9`, `-`, `_`.
One rule, `check_box`, SHALL decide which boxes can be baked, for the bake and the editor alike; every box it accepts SHALL pass `RegionSpec::check`.
A box's commit SHALL live in `<regions-parent>/regions/<name>/`; its state `unbaked`, `ready` or `stale` SHALL be derived from that commit, never stored.

Verify: A
Status: active
Source: owner 2026-11-28 (S-Region-Authoring D1, the format; E1 and E2 Done when), GEN-177, REND-063, CON-05

#### Scenario: The format
- **WHEN** a file is written and read back, or a file holds another version, an unknown key, a missing or negative field, a bad or repeated name
- **THEN** the read gives the same boxes in order, or an error naming the key, field or name; a missing file reads as no boxes; a write replaces the file whole (a temporary file, then a rename)

#### Scenario: The shared box rule
- **WHEN** a box is checked in the production layout (12,288 regional cells, 128 L tiles of 768 local cells a face edge, a solve margin of 200 regional cells)
- **THEN** a side of 2 to 4 tiles inside tiles 3 to 124 of a face, with `tiles_per_edge = 128`, is accepted and passes `RegionSpec::check`; a box one tile further out, smaller, larger, empty, on face 6 or of another tile grid is refused with the reason

#### Scenario: The derived state
- **WHEN** a box has no commit, a commit of exactly its box, layout and inputs, a commit of another box, layout or definition (its items included), or a commit file that cannot be read
- **THEN** its state is `unbaked`, `ready`, `stale` or `stale`; a commit baked without the K5 drivers (GEN-211) reads `stale` for the production spec, whose identity carries them; the inputs id is the class inputs' key with the definition's hash, which holds the seed, the radius and the items, and the version constants of the stages the bake runs (K5, H1, the lakes, K7, the channel graph and lines, the C1 reader, the coarse generator, the L codec, the commit format, the lake rims (GEN-206), the lattice); a commit made with `--rivers off` never reads as one with rivers (the flag is in the spec's identity)

#### Scenario: The limit on items
- **WHEN** a world with items is baked
- **THEN** the base heights do not read the items (the class inputs are the seed's); the items enter the commit's identity only, so any item change makes every commit of the world `stale`, and the command says so

### Requirement: WDEF-020 Per-cell and hierarchical quadtree height-delta bound aggregates
`WorldDefinition` SHALL maintain a deterministic `CellBound` aggregate per body, layer, and summary quadtree node alongside `summaries` (WDEF-008), updated in `O(cell_level)` per item edit and rebuilt on radius `reindex`, without altering any definition hash, summary hash, or file schema. `summary_bound`, `layer_bound`, `cap_bound`, and `tile_bound` SHALL return conservative bounds (non-summing max/min for ridges/channels, additive sums for hills/craters/brushes/opaque items, seek target envelopes for plateaus/flatten, zero for regions) by pruning disjoint subtrees and merging contained subtrees in `O(nodes)` without scanning individual items.

Verify: A
Status: active
Source: owner 2026-12-04 (1D / SPIKE-29 per-cell bound aggregate), WDEF-007, WDEF-008, WDEF-014, GEN-028, CON-14, CON-29

#### Scenario: Determinism and containment
- **WHEN** mixed stamps (hill, crater, plateau, ridge, channel, region, brush, opaque) are inserted in different orders, removed, re-inserted, or reindexed
- **THEN** `summary_bound`, `layer_bound`, `cap_bound`, and `tile_bound` are bit-identical, never miss an item returned by `footprint_items_cap`, and `CellBound::apply_to_base` contains every height produced in any application order

#### Scenario: Cluster scaling
- **WHEN** `cap_bound_with_visits` queries a 5,000-item dense cluster over empty ground, a wide covering cap, or a fine cap
- **THEN** the query visits at most `64` summary quadtree nodes (never scanning individual items) and `layer_bound` runs in `6` face-root lookups

### Requirement: WDEF-021 The surface material table of a body
The WorldDefinition SHALL hold, per body, a surface material table (ADR 0138): materials with stable ids and names, the substrates with trapezoid responses over the driver vector, the overlays in their order, a fallback substrate with no responses, and the surface-type rules; it is held beside the nodes, so it enters no node hash. A body without a table SHALL have the Earth preset. From schema version 3 the table of body `n` SHALL be at `[surface_material.<n>]`. Loading SHALL refuse a table with any fault of the Detail, naming the body, the entry and the fault; writing SHALL be canonical and emit only the tables the definition holds, and reading back SHALL give the same table bit for bit.

Verify: A
Status: active
Source: ADR 0138 points 1 to 4 and 9, ADR 0108, S-GroundTex-3 E2, S-GroundTex-5 S5 (owner, 2026-12-11: D2's far look option 3), S-GroundTex-7 E2 (shallow-water overlap, sand k=150, forest rule targeting id 10), ADR 0039, CON-10, WDEF-002, WDEF-012
Detail:
- a material has a stable id from 1 to 65,535 and a unique name; the overlays are listed lowest first; the surface-type rules hold, per entry of WDEF-012's table, a bias per driver channel and a suitability scale per material;
- a response is a trapezoid `[a, b, c, d]` over one channel of the driver vector with an optional break-up amplitude `k` (channel units, default 0); the channels and their order are `DRIVER_CHANNELS` (`DRIVER_VECTOR_VERSION` 1) in world-def, and GEN-221 reads that vector;
- a body without a table in a file of version 5 or 6 has the Earth preset below (version 5's); in a file of version 4 it had version 4's preset (`earth_v4`), which the step from 4 writes into the file (WDEF-002); in a file of version 3 or older it had version 3's preset (`earth_v3`), which the step from 3 writes into the file and step 4 keeps; a later change of the preset is a new schema version whose step writes the former preset into every file that relied on it;
- the driver vector's channels, in order: `slope_cos`, `height_m`, `liquid_depth_m`, `temperature_c`, `precipitation_mm`, `soil_depth_m`, `moisture`, `insolation`, `fill_depth_m`, `erosion_depth_m`, `breakup` (GEN-221 says what each reads);
- file keys of `[surface_material.<n>]`: `fallback = "<name>"`; `[[surface_material.<n>.material]]` with `id` and `name`; `[[surface_material.<n>.substrate]]` and `[[surface_material.<n>.overlay]]` with `material = "<name>"` and `response = [{ channel = "<name>", at = [a, b, c, d], breakup = k }, ...]`; `[surface_material.<n>.surface_type.<name>]` with `bias = { <channel> = x, ... }` and `scale = { <material> = s, ... }`; a corner, a bias or a scale may be an integer or a float literal, an infinite corner is written `-inf` or `inf`;
- canonical order when written: the materials by id, the substrates and overlays in the table's order, the responses in their order, the rules and their keys by name;
- the faults loading refuses, one each:
  - no material, more than 64 materials, a repeated id or name, an id outside 1 to 65,535, a name outside letters, digits, `_` and `-`;
  - a substrate or an overlay naming no material of the table, a material used twice (substrates, overlays and the fallback together), a substrate without responses, more than 16 responses in an entry;
  - a fallback that is missing, or is a substrate or an overlay;
  - a response with an unknown channel, corners out of order (`a <= b <= c <= d`), a NaN corner, an infinite corner other than the open ends `a = b = -inf` and `c = d = inf`, a non-finite `k`;
  - a surface-type rule for a name outside WDEF-012's table, a bias of an unknown channel or not finite, a scale of a material not in the table, of the fallback, negative or not finite;
  - an unknown key anywhere in the table;
  - a table in a file of schema version 2 or older;
- a finite `a = b` or `c = d` is a step: allowed, and the weights are then not continuous at it (GEN-221);
- the Earth preset of version 5 (materials by id; trapezoid corners `[a, b, c, d]`; `k` the break-up amplitude; "-" none; version 4's ramps plus shallow-water overlap across 0.0 to 1.0 m liquid depth, `sand` precipitation break-up `k = 150`, and `forest` surface-type rule targeting `forest` id 10):

| id | name | as | responses |
|---|---|---|---|
| 1 | rock | substrate | `slope_cos` [-inf, -inf, 0.70, 0.80] k 0.06 |
| 2 | scree | substrate | `slope_cos` [0.70, 0.78, 0.84, 0.90] k 0.04 |
| 3 | soil | fallback | - |
| 4 | grass | substrate | `slope_cos` [0.80, 0.88, inf, inf] k 0.04; `precipitation_mm` [250, 900, 1000, 2200] k 150; `temperature_c` [-4, 2, inf, inf] k 2; `liquid_depth_m` [-inf, -inf, 0, 0.25] |
| 5 | sand | substrate | `slope_cos` [0.82, 0.90, inf, inf]; `precipitation_mm` [-inf, -inf, 250, 900] k 150; `liquid_depth_m` [-inf, -inf, 0, 0.25] |
| 6 | shore | substrate | `height_m` [-2, -1.5, 1.5, 3] k 1; `slope_cos` [0.85, 0.92, inf, inf]; `liquid_depth_m` [-inf, -inf, 0, 1] |
| 7 | seabed | substrate | `liquid_depth_m` [0, 1, inf, inf] |
| 8 | wet | overlay 1 | `moisture` [0.65, 0.85, inf, inf] k 0.1; `slope_cos` [0.90, 0.96, inf, inf] |
| 9 | snow | overlay 2 | `temperature_c` [-inf, -inf, -8, -1] k 2; `slope_cos` [0.55, 0.80, inf, inf] |
| 10 | forest | substrate (after seabed) | `slope_cos` [0.80, 0.88, inf, inf] k 0.04; `precipitation_mm` [1000, 2200, inf, inf] k 150; `temperature_c` [-4, 2, inf, inf] k 2; `liquid_depth_m` [-inf, -inf, 0, 0.25] |

- the Earth preset of version 4 (what the step from 4 writes): the table above with `sand` `precipitation_mm` `k = 100`, `shore` `height_m [-0.5, 0, 1.5, 3] k 1` and `liquid_depth_m [-inf, -inf, 0, 0.25]`, `seabed` `liquid_depth_m [0.25, 1, inf, inf]`, and `forest` surface-type rule scaling `grass` (id 4) by 2;
- the Earth preset of version 3 (what the step from 3 writes): ids 1 to 9 of version 4 above, grass's `precipitation_mm` [250, 500, inf, inf] k 150, sand's `precipitation_mm` [-inf, -inf, 200, 350] k 100, snow's `temperature_c` [-inf, -inf, -4, 0] k 2 without the `slope_cos` response, and no forest; version 4's surface-type rules;
- the Earth preset's surface-type rules in version 5 (WDEF-012's names; unlisted entries have no bias and scale 1):

| surface type | bias | scale |
|---|---|---|
| rock | - | rock 3, scree 2 |
| sand | - | sand 3, shore 2 |
| grass | - | grass 3 |
| snow | `temperature_c` -8 | - |
| forest | `moisture` 0.2 | forest 2 |
| ice | `temperature_c` -15 | - |
| desert | `precipitation_mm` -300 | sand 2 |
| wetland | `moisture` 0.4 | wet 2 |
| urban | - | grass 0.3 |

- the Earth preset is the only preset: every body has a sea (WDEF-006); a body without a liquid surface writes its own table without `shore` and `seabed`;
- schema versions 3, 4 and 5 are this table's steps only; ADR 0117 (proposed: driver regions as a world-level table) plans a step of its own and names no number, so when it is built it is the next version after 5 and its step runs after these.

#### Scenario: The preset
- **WHEN** a definition without a table is read, and one with the Earth preset written into its file
- **THEN** both bodies have version 5's table above, entry by entry, version 4's and version 3's presets match their former tables entry by entry, and the two surface material hashes (WDEF-022) are equal

#### Scenario: Migration
- **WHEN** the version-1, version-2, version-3 and version-4 fixtures are loaded and written back, a version-4 file with body 0 left out, body 1 listed and body 2 with its own table is loaded, and the version-5 fixture is loaded
- **THEN** the version-1..3 fixtures migrate to version 5 with version 3's preset, the version-4 fixture migrates to version 5 with version 4's preset (bodies 0 and 1 get version 4's preset, body 2 keeps its table), all keep their definition hash, base hash and class inputs, and the version-5 fixture has version 5's preset and equals the built world

#### Scenario: Shallow-water overlap and forest rule
- **WHEN** Earth preset v5 is evaluated on a gentle shore across `liquid_depth_m` in `[0.0, 1.0]` at sea level (`height_m = -liquid_depth_m`) for all break-up values in `[0, 1]`, and on the `1000..2200 mm` ramp with the `forest` surface-type rule
- **THEN** `soil` fallback is `0` everywhere in `[0.0, 1.0]` (`shore + seabed` raw suitability is `>= 1.0`, giving normalized weight `>= 0.5` for `d < 0.25` where grass/sand also respond and `1.0` for `d >= 0.25`), and the `forest` surface-type rule boosts `forest` (id 10) over `grass` (id 4)

#### Scenario: Refusal
- **WHEN** a table is loaded with each fault of the Detail in turn
- **THEN** loading fails naming the body, the entry and the fault

#### Scenario: Round trip
- **WHEN** a table with open ends, integer corners, break-up amplitudes, two overlays and three surface-type rules is written and read back
- **THEN** the text is canonical and the table equal bit for bit

### Requirement: WDEF-022 The surface material hash
A body's surface material hash SHALL be a function of the body's table (its canonical words, WDEF-021), of its regions in application order (WDEF-012: each one's id, filed layer, priority, mode, surface type and the bits of every point) and of its readers' version words, and of nothing else. It SHALL enter the point query's identity (GEN-221) and every repro bundle (CON-19), and SHALL not enter the definition hash, the base hash, the class inputs, a region's content hash or a tile's footprint hash.

Verify: A
Status: active
Source: ADR 0138 point 5 (applied to the surface type and to mode-0 polygons; a mode-2 polygon cuts heights and stays in the height key too, see WDEF-012), CON-19, CON-29, WDEF-003, WDEF-012
Detail:
- the readers' version words: `DRIVER_VECTOR_VERSION` (in the table's words), the point query's `MATERIAL_FUNCTION_VERSION` and implementation id (GEN-221) and `BREAKUP_VERSION` (GEN-222); world-def gives the words and the query's crate folds them with its versions (`surface_material_hash`), since the versions are its own;
- the bundles: `TerrainBundle` (format 3+) and `ReproBundle` (format 2+) record the hash beside the definition hash; a bundle of an older format loads with none;
- encoding: `planet_core::hash::hash_u64s` over the readers' version words, the table's words (WDEF-021's canonical order: a name as its bytes' words, a corner, a bias or a scale as its bits with `-0.0` read as `0.0`) and the regions' words;
- the surface type of a region and the points of a mode-0 region are in this hash and not in the region's content hash (WDEF-012); the anchor stays in the item record, so moving it changes the definition hash as any item's anchor does (WDEF-007);
- a consequence: every region of the body is in the hash, so any region edit moves the identity of every query of the body; a cache keyed by it has no locality;
- the query reads the regions through this hash, not through recorded reads (WDEF-004): the hash covers every region it can read.

#### Scenario: What moves it
- **WHEN** a corner of a response, a scale, a bias, the overlays' order, the fallback, a region's surface type, a region's point and a region's mode change in turn, and the hash is recomputed from the encoding of the Detail with each reader version word altered
- **THEN** the material hash changes each time, and it equals the documented encoding

#### Scenario: What it does not move
- **WHEN** the table is edited, a region's surface type changes, and a non-anchor point of a mode-0 region moves
- **THEN** the definition hash, the base hash, the class inputs key, the region's content hash and the footprint hash of every tile are unchanged, the height tile built over the region is the same bytes, and the material hash changes

#### Scenario: Bundles
- **WHEN** a terrain bundle and a repro bundle are written for a world and read back, and a bundle of the previous format is read
- **THEN** the first two carry the material hash bit for bit, and the older one loads with none

### Requirement: WDEF-023 The relief recipe table of a body
The definition file SHALL hold, per body, an optional relief recipe table in the top-level table `relief`: `[relief.<body>]` with `blend_power` and the recipes in their order as `[[relief.<body>.recipe]]`. The section adds no schema step of its own: `SCHEMA_VERSION` is unchanged by it and a definition without the section parses and hashes bit for bit as it did. The table is world data beside the nodes: it SHALL enter no node hash, no definition hash and no base hash, and its canonical bytes SHALL enter the height field's inputs hash (GEN-232).

Verify: A
Status: active
Source: ADR 0144 point 4 (accepted, owner 2026-12-17), owner 2026-12-18 (an optional, backward-compatible section, no schema bump: proposed ADR 0117 owns the next version), S-Erosion-10 E1 PR 2a, S-Erosion-10 E2 (`GEN-239`, owner 2026-12-20), GEN-232, WDEF-021, WDEF-002, CON-05, CON-06
Detail:
- the file place: `[relief.<body>]` (a body index, no leading zeros) with `blend_power` (an integer 1 to 4, default 1) and `[[relief.<body>.recipe]]`, one table per recipe, in order; the order is part of the table;
- a recipe's keys: `name` (letters, digits, `-` and `_`, unique), `method` (`noise` or `stamps`), `fallback` (default false), `when` (an inline table of weight trapezoids by driver name: `slope_deg`, `curvature`, `height_over_sea_m`, `temperature_c`, `precipitation_mm`, `hardness`, `soil_depth_m`, `moisture`, `erosion_depth_m`, `fill_depth_m`, `node_noise`; GEN-231), `when_breakup` (optional inline table of finite gains `>= 0` keyed by drivers present in `when`, `GEN-239`), `response_slope_deg` and `response_height_over_sea_m` (trapezoids, absent = 1), `response_slope_breakup` and `response_height_breakup` (optional finite gains `>= 0`, default `0`, requiring their matching response trapezoid when `> 0`, `GEN-239`), `slope_floor` (0 to 1, default 0), `amplitude_m`, `slope_max_deg` (default 90);
- a `noise` recipe adds `basis` (`perlin`, `billow`, `ridged`; default `perlin`), `wavelength_m`, `min_wavelength_m` (default 1), `lacunarity` (default 2), `gain` (default 0.5), `damping` (default 0), `warp_m` (default 0), `warp_wavelength_m` (default `wavelength_m`), `gully_m` (default 0), `gully_wavelength_m` (default 50), `gully_octaves` (1 to 4, default 1), `gully_slope_deg` (two corners, default 8 and 30);
- a `stamps` recipe adds `stamp` (the stamp id: letters, digits, `-`, `_`), `cell_m` and `texel_m`; a key of the other method is unknown;
- the refusals are GEN-232's and GEN-239's, each naming the body and the key, and the recipe where one is involved (a fault of the table as a whole names none: the recipe count, the fallback count, `blend_power`); a number may be an integer or a float literal in the file; a build before this requirement refuses a file that has the section as an unknown top-level key;
- canonical text: `[relief.<body>]` and the recipes in order, every key written (defaults resolved; zero/absent break-up gains omitted so tables without break-up keep their exact bytes), numbers as the shortest round-trip float, `-0.0` as `0.0`, the weight trapezoids and `when_breakup` in the driver order above; it follows the surface material tables in the file; parse(canonical(x)) equals x and the same table gives the same bytes;
- the accessor `WorldDefinition::relief_canonical_bytes(body)` gives the canonical text of the body's section as bytes, `None` for a body without a table; the relief stage that reads the bytes is specified by GEN-232.

#### Scenario: Without the section
- **WHEN** a definition without a `relief` section is loaded, written and hashed, and the same definition with a table is hashed
- **THEN** the first writes no relief text and keeps the schema version, and the definition hash and the base hash are equal with and without the table

#### Scenario: Round trip
- **WHEN** a table with noise and stamp recipes is written and read back, and two texts that differ only in key order, spacing, integer against float literals and a negative zero are read
- **THEN** the table reads back equal, the text is a fixed point of write after read, and the two texts give the same canonical bytes

#### Scenario: Faults
- **WHEN** a table with each fault of GEN-232's or GEN-239's Detail is loaded
- **THEN** each is refused naming the body and the key (and the recipe where one is involved), and no table is held

### Requirement: WDEF-024 The cover kind table of a body
The definition file SHALL hold, per body, an optional cover kind table in `[cover.<body>]` with mask groups, kinds and surface-type rules. It adds schema version 6: a body without a table places no cover and inherits none; upgrading from version 5 writes the Earth table into each body that has none and whose surface material table names every material it uses; an older file holding `cover` SHALL be refused. The table is world data beside the nodes: it SHALL enter no node, definition or base hash; its words enter placement cell keys (GEN-240, GEN-241) and its content hash enters repro bundles (CON-19, ADR 0145 point 7).

Verify: A
Status: active
Source: ADR 0145 point 4 and point 7 (accepted, owner 2026-12-22), ADR 0147 (accepted, owner 2026-12-23), S-Instancing-2 X1 schema step, SL-005 (#2165), WDEF-002, WDEF-021, GEN-240, CON-10, CON-19
Detail:
- the file place: `[cover.<body>]` (a body index, no leading zeros); `[[cover.<body>.group]]` with `name`, `scale_m`, `phi`, `salt`; `[[cover.<body>.kind]]` with `id`, `name`, `class` (`rock`, `shrub`, `ground_cover`), `sub_tier` (default 0), `spacing_m`, `footprint_m`, `slope_max_k`, `compat = { <material name> = x, ... }`, `response = [{ channel, at, breakup }, ...]` (as WDEF-021's), `g` (default 0), `mask` (absent: none; `{ source = "own", scale_m, phi, salt }`, `{ source = "group", group = "<name>" }` or `{ source = "complement", group = "<name>", scale_m, phi, salt }`), `affinity = { alpha, width_m, targets = ["rock", ...] }` and `scale = { k_jitter, k_mask, k_ring, lo, hi }`; `[cover.<body>.surface_type.<name>]` with `scale = { <kind name> = s, ... }`; a number may be an integer or a float literal;
- materials and kinds are named in the file and held by id: a compatibility names a surface material of the body's table (the Earth preset where the body has none), a scale names a kind, a mask group is named by its group;
- the refusals loading and `WorldDefinition::set_cover` give are GEN-240's, each naming the body (`cover.<n>`), the kind and the fault, and an unknown key anywhere in the table, a class that is not one, a group or kind or material the table does not hold, a surface type outside WDEF-012's table;
- canonical text: groups in order, kinds by id, `compat` and rule scales by name, every key written except `sub_tier`'s default aside, `g = 0` and an absent mask, affinity or scale omitted when neutral; numbers as the shortest round-trip float; the section follows the surface material tables and precedes the relief tables; parse(canonical(x)) equals x bit for bit and the same table gives the same bytes;
- the Earth cover table (`CoverKindTable::earth()`, the preset the step writes, a new Earth-like world starts from and the default Earth world holds, `worldfield::default_world`, GEN-238): the X2 spike's boulder, scree and grass clump with their spacings, footprints, cutoffs, compatibilities and responses, and SPIKE-168's retuned terms (boulder: the group mask `rock_shrub`, `L` 25 m, `phi` 0.35, `g` 0.8; scree: its own mask `L` 15 m, `phi` 0.30, `g` 0.9; grass: the complement of the group mask times its own mask `L` 6 m, `phi` 0.40, `g` 0.55, an affinity to rocks `alpha` 1.5, `w` 2.5 m, scale marks on every kind); a later change of the preset is a new schema version whose step writes the former preset into the files that relied on it; its words are pinned by a test;
- `WorldDefinition::cover(body)` is the barren table for a body without one; `explicit_cover` and `cover_bodies` give the held ones;
- the bundles: `TerrainBundle` (format 4+) and `ReproBundle` (format 3+) record `cover_hash` (`CoverKindTable::content_hash()`) beside `definition_hash` and `material_hash`; bundles of older formats load with `None` and refuse a `cover_hash` line on older headers.

#### Scenario: Round trip and hashes
- **WHEN** a definition with the Earth cover table is written and read back, and hashed with and without the table
- **THEN** the table reads back equal bit for bit, the text is a fixed point of write after read, and the definition hash, the base hash and the nodes are equal with and without it; a body without a table writes no cover text

#### Scenario: Bundles
- **WHEN** a terrain bundle (format 4) and a repro bundle (format 3) are written for a world and read back, and bundles of the previous formats (3 and 2) are read
- **THEN** the first two carry `cover_hash` bit for bit, the older formats load with `None`, and an older-header bundle carrying `cover_hash` is refused

#### Scenario: The step from version 5
- **WHEN** a version-5 file without a cover table is loaded, once with the default surface material table and once with a table that lacks a material the Earth cover table names, and a version-5 file that holds a cover table
- **THEN** the first body has the Earth cover table, the second has none, the third is refused naming `cover`, and a version-7 file is refused as newer

#### Scenario: Faults
- **WHEN** a table with each fault (a gain above 1, an unknown class, an unknown key, a group or a material or a kind not in the table, a target not ranking above the kind, a footprint above 8 m) is loaded
- **THEN** each is refused naming the body and the kind, and no table is held
