## MODIFIED Requirements

### Requirement: LOOK-015 The appearance of each surface material is look data keyed by its stable id
The look file SHALL hold an optional table `[body.<id>.surface_material]` (schema version 11): `on`, whether the lit plan turns on the shader's material function (REND-080; default false), a `fallback` appearance, and per material id of WDEF-021 an appearance: an albedo (three numbers from 0 to 1) and a roughness (from 0.02 to 1). A material the file does not list SHALL take the fallback appearance; the fallback's default is an albedo of 0.18 in each channel and a roughness of 0.8. The appearance SHALL never depend on position. A value outside its range, an id outside 1 to 65,535 or an id given twice SHALL be refused naming its key.

Verify: A
Status: active
Source: Lead 2026-12-09 (S-GroundTex-3 E3: appearance is look data, LOOK-015), ADR 0138 point 13, S-GroundTex-5 S5 (owner, 2026-12-11), WDEF-021, REND-080, LOOK-001, CON-10
Detail:
- the keys: `on = false`; `fallback = { albedo = [r, g, b], roughness = x }`; `[[body.<id>.surface_material.material]]` with `id`, `albedo` and `roughness`; the canonical text writes `on`, the fallback and the materials by id;
- an id the body's table does not hold is kept and read by no material (the look may name materials of another body's table); the lit plan carries the appearance of the table's materials in the table's order, each the file's entry or the fallback;
- a file of schema version 10 or older migrates with no table: `on` false and the default fallback, which draws what it drew (REND-080 off);
- the Earth defaults of the materials of WDEF-021's preset when the file lists none, taken from today's ground look: the albedo of rock, grass, soil, scree and wet ground is the ground detail's material tone (rock 0.285, 0.275, 0.265; grass 0.10, 0.20, 0.045; soil 0.12, 0.08, 0.05; scree 0.33, 0.31, 0.29; wet 0.07, 0.06, 0.05); that of shore, seabed and snow LOOK-001's beach, seabed and snow albedo; the roughness is the look's per material where it has one (LOOK-010), else 0.8;
- sand's default albedo is 0.48, 0.39, 0.27: half way between S5's first value 0.53, 0.44, 0.31 (a third of the way from the detail's tone 0.58, 0.50, 0.36) and LOOK-001's desert 0.42, 0.33, 0.22 (the owner, 2026-12-12);
- forest's (id 10) default is LOOK-001's forest albedo 0.045, 0.075, 0.03 with grass's roughness;
- a change of an Earth default changes no key and no schema version (LOOK-002 raises it for keys and tables): a file that does not list the material takes the default of the build that reads it; a file with a `material` list replaces the defaults, so it lists forest to give it more than the fallback; a file that lists a former default now differs from the default, so its plan carries the table (and its key moves);
- the plan's text and key carry the table only when it is not the default (the defaults leave every plan, key and golden as they were).

#### Scenario: The table
- **WHEN** a look file turns the function on, gives rock an albedo, lists an id twice, gives a roughness of 0.01 and names an id of no table, and a version-10 fixture is read
- **THEN** the first two read and write back equal, the repeated id and the roughness are refused naming their keys, the unknown id is kept and unread, and the fixture migrates with the function off

### Requirement: LOOK-016 Each surface material's appearance names its texture set, f0 and metallic
LOOK-015's appearance SHALL hold, per material and in the fallback, three more keys: `set` (the name of a set of the pack, REND-090; absent: no texture, the albedo and roughness alone), `f0` (from 0 to 1, default 0.04) and `metallic` (from 0 to 1, default 0); the lit plan carries per material the set's layer index in the pack (or none), f0 and metallic, which the material uniform holds (E1). A value outside its range SHALL be refused naming its key; a set the pack does not hold SHALL be refused naming the set when the pack is bound.

Verify: A
Status: active
Source: Lead 2026-12-10 (S-GroundTex-5 E3, order #243; IDs), LOOK-015, REND-090, ADR 0138 point 13
Detail:
- the keys sit beside `albedo` and `roughness` in `fallback` and in each `[[body.<id>.surface_material.material]]`; the canonical text writes them only when not the default; a listed material's keys default to no set, 0.04 and 0, not to the fallback's; schema version 12; a file of version 11 or older migrates with its fallback and its listed materials at no set, f0 0.04 and metallic 0, and the materials it does not list take this version's Earth defaults (a set is read only with a bound pack and the function on, so the plans and goldens without a pack stay as they were);
- the Earth defaults of WDEF-021's preset name the library's sets: rock `Rock030`, scree `Gravel026`, snow `Snow006`, grass `Grass004`, soil, sand and wet ground `Ground037` (SPIKE-160's mapping), forest `Grass004` (the nearest set: the library has no forest set, so near the camera forest draws Grass004's luminance and normals in forest's colour), shore and seabed none; f0 0.04 and metallic 0 for all;
- the set is a name, never a position: a material's appearance does not depend on where it is (LOOK-015).

#### Scenario: The keys
- **WHEN** a look gives rock `set = "Rock030"`, `f0 = 0.05`, grass `metallic = 1.5`, and a version-11 fixture is read
- **THEN** rock reads and writes back equal, the metallic is refused naming its key, and the fixture migrates with no set, f0 0.04 and metallic 0
