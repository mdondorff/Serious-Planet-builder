## ADDED Requirements

### Requirement: WDEF-021 The surface material table of a body
The WorldDefinition SHALL hold, per body, a surface material table (ADR 0138): materials with stable ids and names, the substrates with trapezoid responses over the driver vector, the overlays in their order, a fallback substrate with no responses, and the surface-type rules; it is held beside the nodes, so it enters no node hash. A body without a table SHALL have the Earth preset. The file SHALL be schema version 3, the table of body `n` at `[surface_material.<n>]`. Loading SHALL refuse a table with any fault of the Detail, naming the body, the entry and the fault; writing SHALL be canonical and emit only the tables the definition holds, and reading back SHALL give the same table bit for bit.

Verify: A
Status: active
Source: ADR 0138 points 1 to 4 and 9, ADR 0108, S-GroundTex-3 E2, CON-10, WDEF-002, WDEF-012
Detail:
- a material has a stable id from 1 to 65,535 and a unique name; the overlays are listed lowest first; the surface-type rules hold, per entry of WDEF-012's table, a bias per driver channel and a suitability scale per material;
- a response is a trapezoid `[a, b, c, d]` over one channel of the driver vector with an optional break-up amplitude `k` (channel units, default 0); the channels and their order are `DRIVER_CHANNELS` (`DRIVER_VECTOR_VERSION` 1) in world-def, and GEN-221 reads that vector;
- a body without a table in a version-3 file has the Earth preset of version 3, so the migration from version 2 is the identity and changes no key; a later change of the preset is a new schema version whose step writes the former preset into every file that relied on it;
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
- the Earth preset (materials by id; trapezoid corners `[a, b, c, d]`; `k` the break-up amplitude; "-" none):

| id | name | as | responses |
|---|---|---|---|
| 1 | rock | substrate | `slope_cos` [-inf, -inf, 0.70, 0.80] k 0.06 |
| 2 | scree | substrate | `slope_cos` [0.70, 0.78, 0.84, 0.90] k 0.04 |
| 3 | soil | fallback | - |
| 4 | grass | substrate | `slope_cos` [0.80, 0.88, inf, inf] k 0.04; `precipitation_mm` [250, 500, inf, inf] k 150; `temperature_c` [-4, 2, inf, inf] k 2; `liquid_depth_m` [-inf, -inf, 0, 0.25] |
| 5 | sand | substrate | `slope_cos` [0.82, 0.90, inf, inf]; `precipitation_mm` [-inf, -inf, 200, 350] k 100; `liquid_depth_m` [-inf, -inf, 0, 0.25] |
| 6 | shore | substrate | `height_m` [-0.5, 0, 1.5, 3] k 1; `slope_cos` [0.85, 0.92, inf, inf]; `liquid_depth_m` [-inf, -inf, 0, 0.25] |
| 7 | seabed | substrate | `liquid_depth_m` [0.25, 1, inf, inf] |
| 8 | wet | overlay 1 | `moisture` [0.65, 0.85, inf, inf] k 0.1; `slope_cos` [0.90, 0.96, inf, inf] |
| 9 | snow | overlay 2 | `temperature_c` [-inf, -inf, -4, 0] k 2 |

- the Earth preset's surface-type rules (WDEF-012's names; unlisted entries have no bias and scale 1):

| surface type | bias | scale |
|---|---|---|
| rock | - | rock 3, scree 2 |
| sand | - | sand 3, shore 2 |
| grass | - | grass 3 |
| snow | `temperature_c` -8 | - |
| forest | `moisture` 0.2 | grass 2 |
| ice | `temperature_c` -15 | - |
| desert | `precipitation_mm` -300 | sand 2 |
| wetland | `moisture` 0.4 | wet 2 |
| urban | - | grass 0.3 |

- the Earth preset is the only preset: every body has a sea (WDEF-006); a body without a liquid surface writes its own table without `shore` and `seabed`;
- schema version 3 is this table's step only; ADR 0117 (proposed: driver regions as a world-level table) plans a step of its own and names no number, so when it is built it is the next version after 3 and its step runs after this one (an identity step here, so the order adds nothing to migrate).

#### Scenario: The preset
- **WHEN** a definition without a table is read, and one with the Earth preset written into its file
- **THEN** both bodies have the table above, entry by entry, and the two surface material hashes (WDEF-022) are equal

#### Scenario: Migration
- **WHEN** the version-2 fixture is loaded and written back
- **THEN** it migrates to version 3, every body the file has holds the Earth preset, it equals the version-3 fixture of the same content, its definition hash, base hash and class inputs are those of the version-2 load, its material hash is the preset's, and the text written is version 3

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
- the bundles: `TerrainBundle` (format 3) and `ReproBundle` (format 2) record the hash beside the definition hash; a bundle of an older format loads with none;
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

## MODIFIED Requirements

### Requirement: WDEF-002 Schema version and migrations
The WorldDefinition SHALL be stored as TOML with a top-level `schema_version` (3; the versions and their steps in the Detail), independent of the generator version. Loading SHALL require the version, reject a newer one and a gap in the migration chain with an error that names what to do, apply the migrations from the file's version to the current one in order, and fail with the step's message when a migration fails. Files of every older schema version in the fixture set SHALL load through tested migrations and equal the current-layout definition of the same content. Values SHALL be non-negative integers (a `u64` above `i64::MAX`, and only that, as a canonical decimal string) and finite floats, typed by their literal except for the paths the program reads (`world.seed` an integer, `body.<n>.radius_m`, `body.<n>.sea.level_m`, `body.<n>.sea.min_area_fraction` and every `liquid.<k>.*` node a float, `body.<n>.sea.liquid` an integer, where an exact integer literal is accepted for the float and a float for the integer is an error); the one string value is `world.height_field` (letters, digits, `_` and `-`), which every other path rejects as a string and which is rejected as a number, the one array is `world.site` (GEN-108), and the table `surface_material` follows its own keys (WDEF-021); any other value, a negative integer, a key outside letters, digits, `_` and `-`, or a reserved name (`derived`, `schema_version`) SHALL be an error naming the path. Writing SHALL be canonical (version first, sorted tables, shortest round-trip floats) and reading it back SHALL give the same nodes, height-field id and surface material tables bit for bit.

Verify: A
Status: active
Source: CON-10, WDEF-021
Detail:
- version 3 since the surface material table of a body (WDEF-021): a body without a table has the Earth preset, so the migration from version 2 is the identity;
- version 2 since the liquid table and the sea of a body (WDEF-006): version 2 only adds keys, so the migration from version 1 is the identity.

#### Scenario: Old fixture
- **WHEN** a fixture written by an older schema version is loaded
- **THEN** it migrates and equals the current-version fixture of the same content (the version 1 fixture through the identity step to version 2 and the version 2 fixture through the identity step to version 3; the engine is also tested with a synthetic three-version chain)

#### Scenario: Unloadable file
- **WHEN** the version is missing, newer than the build, or has no migration path, or a value cannot be stored exactly
- **THEN** loading fails with an error that names the version or the path

#### Scenario: Height field id
- **WHEN** a file sets `[world] height_field = "cpu-terrain-v1"`, and when it sets the same path to a number or any other path to a string
- **THEN** the first loads, equals the definition built in code and round-trips; the others fail naming the path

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
