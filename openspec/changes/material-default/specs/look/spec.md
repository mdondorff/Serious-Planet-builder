## MODIFIED Requirements

### Requirement: LOOK-015 The appearance of each surface material is look data keyed by its stable id
The look file SHALL hold an optional table `[body.<id>.surface_material]` (schema version 11): `on`, whether the lit plan turns on the shader's material function (REND-080; default true since the owner's D2), a `fallback` appearance, and per material id of WDEF-021 an appearance: an albedo (three numbers from 0 to 1) and a roughness (from 0.02 to 1). A material the file does not list SHALL take the fallback appearance; the fallback's default is an albedo of 0.18 in each channel and a roughness of 0.8. The appearance SHALL never depend on position. A value outside its range, an id outside 1 to 65,535 or an id given twice SHALL be refused naming its key.

Verify: A
Status: active
Source: Lead 2026-12-09 (S-GroundTex-3 E3: appearance is look data, LOOK-015), the owner's D2 of S-GroundTex-5 (material on by default), ADR 0138 point 13, WDEF-021, REND-080, LOOK-001, CON-10
Detail:
- the keys: `on = false`; `fallback = { albedo = [r, g, b], roughness = x }`; `[[body.<id>.surface_material.material]]` with `id`, `albedo` and `roughness`; the canonical text writes `on`, the fallback and the materials by id;
- an id the body's table does not hold is kept and read by no material (the look may name materials of another body's table); the lit plan carries the appearance of the table's materials in the table's order, each the file's entry or the fallback;
- a file of schema version 10 or older migrates with no table: the default switch and the default fallback; the default is `on` true since the owner's D2 (S-GroundTex-5), so a file without the key draws the function; a file that writes `on` keeps its value (the canonical text always writes it);
- the default's change adds, moves and renames no key, so the schema stays at 12 (the module's rule for a schema step);
- the Earth defaults of the materials of WDEF-021's preset when the file lists none, taken from today's ground look: the albedo of rock, sand, grass, soil, scree and wet ground is the ground detail's material tone (rock 0.285, 0.275, 0.265; sand 0.58, 0.50, 0.36; grass 0.10, 0.20, 0.045; soil 0.12, 0.08, 0.05; scree 0.33, 0.31, 0.29; wet 0.07, 0.06, 0.05), that of shore, seabed and snow LOOK-001's beach, seabed and snow albedo; the roughness is the look's per material where it has one (LOOK-010), else 0.8;
- the plan's text and key carry the table only when it is not the default; the lit goldens drawn with the default moved once, through TEST-235's bless (D2).

#### Scenario: The table
- **WHEN** a look file turns the function on, gives rock an albedo, lists an id twice, gives a roughness of 0.01 and names an id of no table, and a version-10 fixture is read
- **THEN** the first two read and write back equal, the repeated id and the roughness are refused naming their keys, the unknown id is kept and unread, and the fixture migrates with the default switch (on)
