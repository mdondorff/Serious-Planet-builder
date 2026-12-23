## MODIFIED Requirements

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

## ADDED Requirements

### Requirement: WDEF-024 The cover kind table of a body
The definition file SHALL hold, per body, an optional cover kind table in the top-level table `cover`: `[cover.<body>]` with its mask groups, kinds and surface-type rules. It adds schema version 6: a body without a table places no cover and inherits none, the step from version 5 writes the Earth cover table into every body of the file that has none and whose surface material table names every material the Earth table uses, and a file of an older version that holds the table SHALL be refused. The table is world data beside the nodes: it SHALL enter no node hash, no definition hash and no base hash; its words enter a placement cell's key (GEN-240, GEN-241).

Verify: A
Status: active
Source: ADR 0145 point 4 (accepted, owner 2026-12-22), ADR 0147 (accepted, owner 2026-12-23), S-Instancing-2 X1 schema step, WDEF-002, WDEF-021, GEN-240, CON-10
Detail:
- the file place: `[cover.<body>]` (a body index, no leading zeros); `[[cover.<body>.group]]` with `name`, `scale_m`, `phi`, `salt`; `[[cover.<body>.kind]]` with `id`, `name`, `class` (`rock`, `shrub`, `ground_cover`), `sub_tier` (default 0), `spacing_m`, `footprint_m`, `slope_max_k`, `compat = { <material name> = x, ... }`, `response = [{ channel, at, breakup }, ...]` (as WDEF-021's), `g` (default 0), `mask` (absent: none; `{ source = "own", scale_m, phi, salt }`, `{ source = "group", group = "<name>" }` or `{ source = "complement", group = "<name>", scale_m, phi, salt }`), `affinity = { alpha, width_m, targets = ["rock", ...] }` and `scale = { k_jitter, k_mask, k_ring, lo, hi }`; `[cover.<body>.surface_type.<name>]` with `scale = { <kind name> = s, ... }`; a number may be an integer or a float literal;
- materials and kinds are named in the file and held by id: a compatibility names a surface material of the body's table (the Earth preset where the body has none), a scale names a kind, a mask group is named by its group;
- the refusals loading and `WorldDefinition::set_cover` give are GEN-240's, each naming the body (`cover.<n>`), the kind and the fault, and an unknown key anywhere in the table, a class that is not one, a group or kind or material the table does not hold, a surface type outside WDEF-012's table;
- canonical text: groups in order, kinds by id, `compat` and rule scales by name, every key written except `sub_tier`'s default aside, `g = 0` and an absent mask, affinity or scale omitted when neutral; numbers as the shortest round-trip float; the section follows the surface material tables and precedes the relief tables; parse(canonical(x)) equals x bit for bit and the same table gives the same bytes;
- the Earth cover table (`CoverKindTable::earth()`, the preset the step writes and a new Earth-like world starts from): the X2 spike's boulder, scree and grass clump with their spacings, footprints, cutoffs, compatibilities and responses, and SPIKE-168's retuned terms (boulder: the group mask `rock_shrub`, `L` 25 m, `phi` 0.35, `g` 0.8; scree: its own mask `L` 15 m, `phi` 0.30, `g` 0.9; grass: the complement of the group mask times its own mask `L` 6 m, `phi` 0.40, `g` 0.55, an affinity to rocks `alpha` 1.5, `w` 2.5 m, scale marks on every kind); a later change of the preset is a new schema version whose step writes the former preset into the files that relied on it; its words are pinned by a test;
- `WorldDefinition::cover(body)` is the barren table for a body without one; `explicit_cover` and `cover_bodies` give the held ones.

#### Scenario: Round trip and hashes
- **WHEN** a definition with the Earth cover table is written and read back, and hashed with and without the table
- **THEN** the table reads back equal bit for bit, the text is a fixed point of write after read, and the definition hash, the base hash and the nodes are equal with and without it; a body without a table writes no cover text

#### Scenario: The step from version 5
- **WHEN** a version-5 file without a cover table is loaded, once with the default surface material table and once with a table that lacks a material the Earth cover table names, and a version-5 file that holds a cover table
- **THEN** the first body has the Earth cover table, the second has none, the third is refused naming `cover`, and a version-7 file is refused as newer

#### Scenario: Faults
- **WHEN** a table with each fault (a gain above 1, an unknown class, an unknown key, a group or a material or a kind not in the table, a target not ranking above the kind, a footprint above 8 m) is loaded
- **THEN** each is refused naming the body and the kind, and no table is held
