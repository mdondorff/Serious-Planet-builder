## MODIFIED Requirements

### Requirement: WDEF-023 The relief recipe table of a body
The definition file SHALL hold, per body, an optional relief recipe table in the top-level table `relief`: `[relief.<body>]` with `blend_power` and the recipes in their order as `[[relief.<body>.recipe]]`. The section adds no schema step: `SCHEMA_VERSION` stays 5 and a definition without the section parses and hashes bit for bit as it did. The table is world data beside the nodes: it SHALL enter no node hash, no definition hash and no base hash, and its canonical bytes SHALL enter the height field's inputs hash (GEN-232).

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
- **THEN** the first writes no relief text and keeps schema version 5, and the definition hash and the base hash are equal with and without the table

#### Scenario: Round trip
- **WHEN** a table with noise and stamp recipes is written and read back, and two texts that differ only in key order, spacing, integer against float literals and a negative zero are read
- **THEN** the table reads back equal, the text is a fixed point of write after read, and the two texts give the same canonical bytes

#### Scenario: Faults
- **WHEN** a table with each fault of GEN-232's or GEN-239's Detail is loaded
- **THEN** each is refused naming the body and the key (and the recipe where one is involved), and no table is held
