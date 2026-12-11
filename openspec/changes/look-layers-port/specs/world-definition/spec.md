## MODIFIED Requirements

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
- the grass's `moisture` response (S-GroundTex-5 E4, the lead, 2026-12-11) is full from 0.45, so the unbaked ground's neutral 0.5 keeps the grass and dry baked ground gives way to soil; as a change of the preset it is a new schema version whose step writes the former preset into the files that rely on it;
- the Earth preset (materials by id; trapezoid corners `[a, b, c, d]`; `k` the break-up amplitude; "-" none):

| id | name | as | responses |
|---|---|---|---|
| 1 | rock | substrate | `slope_cos` [-inf, -inf, 0.70, 0.80] k 0.06 |
| 2 | scree | substrate | `slope_cos` [0.70, 0.78, 0.84, 0.90] k 0.04 |
| 3 | soil | fallback | - |
| 4 | grass | substrate | `slope_cos` [0.80, 0.88, inf, inf] k 0.04; `precipitation_mm` [250, 500, inf, inf] k 150; `temperature_c` [-4, 2, inf, inf] k 2; `liquid_depth_m` [-inf, -inf, 0, 0.25]; `moisture` [0.2, 0.45, inf, inf] k 0.05 |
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
