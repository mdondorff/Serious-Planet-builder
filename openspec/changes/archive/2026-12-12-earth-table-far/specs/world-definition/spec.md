## MODIFIED Requirements

### Requirement: WDEF-002 Schema version and migrations
The WorldDefinition SHALL be stored as TOML with a top-level `schema_version` (4; the versions and their steps in the Detail), independent of the generator version. Loading SHALL require the version, reject a newer one and a gap in the migration chain with an error that names what to do, apply the migrations from the file's version to the current one in order, and fail with the step's message when a migration fails. Files of every older schema version in the fixture set SHALL load through tested migrations and equal the current-layout definition of the same content. Values SHALL be non-negative integers (a `u64` above `i64::MAX`, and only that, as a canonical decimal string) and finite floats, typed by their literal except for the paths the program reads (`world.seed` an integer, `body.<n>.radius_m`, `body.<n>.sea.level_m`, `body.<n>.sea.min_area_fraction` and every `liquid.<k>.*` node a float, `body.<n>.sea.liquid` an integer, where an exact integer literal is accepted for the float and a float for the integer is an error); the one string value is `world.height_field` (letters, digits, `_` and `-`), which every other path rejects as a string and which is rejected as a number, the one array is `world.site` (GEN-108), and the table `surface_material` follows its own keys (WDEF-021); any other value, a negative integer, a key outside letters, digits, `_` and `-`, or a reserved name (`derived`, `schema_version`) SHALL be an error naming the path. Writing SHALL be canonical (version first, sorted tables, shortest round-trip floats) and reading it back SHALL give the same nodes, height-field id and surface material tables bit for bit.

Verify: A
Status: active
Source: CON-10, WDEF-021
Detail:
- version 4 since the Earth preset of version 4 (WDEF-021): the step from 3 writes version 3's preset into every body of the file without a table, so a file means what it meant;
- version 3 since the surface material table of a body (WDEF-021): a body without a table has the Earth preset, so the migration from version 2 is the identity;
- version 2 since the liquid table and the sea of a body (WDEF-006): version 2 only adds keys, so the migration from version 1 is the identity.

#### Scenario: Old fixture
- **WHEN** a fixture written by an older schema version is loaded
- **THEN** it migrates and equals the current-version fixture of the same content (the version 1 fixture through the identity step to version 2, the version 2 fixture through the identity step to version 3, and the version 3 fixture through the step that writes version 3's Earth preset to version 4; the engine is also tested with a synthetic three-version chain)

#### Scenario: Unloadable file
- **WHEN** the version is missing, newer than the build, or has no migration path, or a value cannot be stored exactly
- **THEN** loading fails with an error that names the version or the path

#### Scenario: Height field id
- **WHEN** a file sets `[world] height_field = "cpu-terrain-v1"`, and when it sets the same path to a number or any other path to a string
- **THEN** the first loads, equals the definition built in code and round-trips; the others fail naming the path

### Requirement: WDEF-021 The surface material table of a body
The WorldDefinition SHALL hold, per body, a surface material table (ADR 0138): materials with stable ids and names, the substrates with trapezoid responses over the driver vector, the overlays in their order, a fallback substrate with no responses, and the surface-type rules; it is held beside the nodes, so it enters no node hash. A body without a table SHALL have the Earth preset. The file SHALL be schema version 3 or newer, the table of body `n` at `[surface_material.<n>]`. Loading SHALL refuse a table with any fault of the Detail, naming the body, the entry and the fault; writing SHALL be canonical and emit only the tables the definition holds, and reading back SHALL give the same table bit for bit.

Verify: A
Status: active
Source: ADR 0138 points 1 to 4 and 9, ADR 0108, S-GroundTex-3 E2, S-GroundTex-5 S5 (owner, 2026-12-11: D2's far look option 3), ADR 0039, CON-10, WDEF-002, WDEF-012
Detail:
- a material has a stable id from 1 to 65,535 and a unique name; the overlays are listed lowest first; the surface-type rules hold, per entry of WDEF-012's table, a bias per driver channel and a suitability scale per material;
- a response is a trapezoid `[a, b, c, d]` over one channel of the driver vector with an optional break-up amplitude `k` (channel units, default 0); the channels and their order are `DRIVER_CHANNELS` (`DRIVER_VECTOR_VERSION` 1) in world-def, and GEN-221 reads that vector;
- a body without a table in a file of version 4 has the Earth preset below (version 4's); in a file of version 3 or older it had version 3's preset, which the step from 3 writes into the file (WDEF-002); a later change of the preset is a new schema version whose step writes the former preset into every file that relied on it;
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
- the Earth preset of version 4 (materials by id; trapezoid corners `[a, b, c, d]`; `k` the break-up amplitude; "-" none; grass, sand and forest on the climate albedo's ramps of ADR 0039: desert to vegetation over 250 to 900 mm a year, vegetation to forest over 1,000 to 2,200 mm; snow lies as the climate albedo's does: from -1 C, full at -8 C, sticking by the slope; the owner, 2026-12-12):

| id | name | as | responses |
|---|---|---|---|
| 1 | rock | substrate | `slope_cos` [-inf, -inf, 0.70, 0.80] k 0.06 |
| 2 | scree | substrate | `slope_cos` [0.70, 0.78, 0.84, 0.90] k 0.04 |
| 3 | soil | fallback | - |
| 4 | grass | substrate | `slope_cos` [0.80, 0.88, inf, inf] k 0.04; `precipitation_mm` [250, 900, 1000, 2200] k 150; `temperature_c` [-4, 2, inf, inf] k 2; `liquid_depth_m` [-inf, -inf, 0, 0.25] |
| 5 | sand | substrate | `slope_cos` [0.82, 0.90, inf, inf]; `precipitation_mm` [-inf, -inf, 250, 900] k 100; `liquid_depth_m` [-inf, -inf, 0, 0.25] |
| 6 | shore | substrate | `height_m` [-0.5, 0, 1.5, 3] k 1; `slope_cos` [0.85, 0.92, inf, inf]; `liquid_depth_m` [-inf, -inf, 0, 0.25] |
| 7 | seabed | substrate | `liquid_depth_m` [0.25, 1, inf, inf] |
| 8 | wet | overlay 1 | `moisture` [0.65, 0.85, inf, inf] k 0.1; `slope_cos` [0.90, 0.96, inf, inf] |
| 9 | snow | overlay 2 | `temperature_c` [-inf, -inf, -8, -1] k 2; `slope_cos` [0.55, 0.80, inf, inf] |
| 10 | forest | substrate (after seabed) | `slope_cos` [0.80, 0.88, inf, inf] k 0.04; `precipitation_mm` [1000, 2200, inf, inf] k 150; `temperature_c` [-4, 2, inf, inf] k 2; `liquid_depth_m` [-inf, -inf, 0, 0.25] |

- the Earth preset of version 3 (what the step from 3 writes): ids 1 to 9 of the table above, grass's `precipitation_mm` [250, 500, inf, inf] k 150, sand's `precipitation_mm` [-inf, -inf, 200, 350] k 100, snow's `temperature_c` [-inf, -inf, -4, 0] k 2 without the `slope_cos` response, and no forest; the same surface-type rules;

- the Earth preset's surface-type rules (WDEF-012's names; unlisted entries have no bias and scale 1; the same in versions 3 and 4):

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
- schema versions 3 and 4 are this table's steps only; ADR 0117 (proposed: driver regions as a world-level table) plans a step of its own and names no number, so when it is built it is the next version after 4 and its step runs after these.

#### Scenario: The preset
- **WHEN** a definition without a table is read, and one with the Earth preset written into its file
- **THEN** both bodies have version 4's table above, entry by entry, version 3's preset is the former table entry by entry, and the two surface material hashes (WDEF-022) are equal

#### Scenario: Migration
- **WHEN** the version-1, version-2 and version-3 fixtures are loaded and written back, a version-3 file with body 0 left out, body 1 listed and body 2 with its own table is loaded, and the version-4 fixture is loaded
- **THEN** the older fixtures migrate to version 4 with version 3's preset written into their body, equal each other, keep the definition hash, base hash and class inputs of a built world, have version 3's preset's material hash, and write version 4 text with the table; bodies 0 and 1 get version 3's preset and body 2 keeps its table; the version-4 fixture has version 4's preset and equals the built world

#### Scenario: Refusal
- **WHEN** a table is loaded with each fault of the Detail in turn
- **THEN** loading fails naming the body, the entry and the fault

#### Scenario: Round trip
- **WHEN** a table with open ends, integer corners, break-up amplitudes, two overlays and three surface-type rules is written and read back
- **THEN** the text is canonical and the table equal bit for bit
