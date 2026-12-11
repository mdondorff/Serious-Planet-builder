## ADDED Requirements

### Requirement: LOOK-016 Each surface material's appearance names its texture set, f0 and metallic
LOOK-015's appearance SHALL hold, per material and in the fallback, three more keys: `set` (the name of a set of the pack, REND-090; absent: no texture, the albedo and roughness alone), `f0` (from 0 to 1, default 0.04) and `metallic` (from 0 to 1, default 0); the lit plan carries per material the set's layer index in the pack (or none), f0 and metallic, which the material uniform holds (E1). A value outside its range SHALL be refused naming its key; a set the pack does not hold SHALL be refused naming the set when the pack is bound.

Verify: A
Status: planned
Source: Lead 2026-12-10 (S-GroundTex-5 E3, order #243; IDs), LOOK-015, REND-090, ADR 0138 point 13
Detail:
- the keys sit beside `albedo` and `roughness` in `fallback` and in each `[[body.<id>.surface_material.material]]`; the canonical text writes them only when not the default; a listed material's keys default to no set, 0.04 and 0, not to the fallback's; schema version 12; a file of version 11 or older migrates with its fallback and its listed materials at no set, f0 0.04 and metallic 0, and the materials it does not list take this version's Earth defaults (a set is read only with a bound pack and the function on, so the plans and goldens without a pack stay as they were);
- the Earth defaults of WDEF-021's preset name the library's sets: rock `Rock030`, scree `Gravel026`, snow `Snow006`, grass `Grass004`, soil, sand and wet ground `Ground037` (SPIKE-160's mapping), shore and seabed none; f0 0.04 and metallic 0 for all;
- the set is a name, never a position: a material's appearance does not depend on where it is (LOOK-015).

#### Scenario: The keys
- **WHEN** a look gives rock `set = "Rock030"`, `f0 = 0.05`, grass `metallic = 1.5`, and a version-11 fixture is read
- **THEN** rock reads and writes back equal, the metallic is refused naming its key, and the fixture migrates with no set, f0 0.04 and metallic 0
