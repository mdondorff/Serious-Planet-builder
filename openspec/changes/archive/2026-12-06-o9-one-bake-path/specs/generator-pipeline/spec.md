## ADDED Requirements

### Requirement: GEN-212 The region bake reads its body, sea level and height bounds from its spec
The region bake SHALL take the body's id, the sea level and the height bounds from its spec (`body`, `sea_level_m`, `height_bounds`), and its base from the seed's class inputs.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E3 part 1, the K1-K8 wiring audit), GEN-175, GEN-177, ADR 0108
Detail:
- the body's id is the word of H1's identities (`HydroParams::earth_of_body`, the lake and segment ids); the planet's is 0;
- the sea level is that of the outlets of the rounds and of H1, of the land tests and of K7 (`K7Params::standard`); the default is 0 m;
- the entry takes the body and the sea from the definition (`RegionSpec::of_definition`); the height bounds are the Earth preset's (`EARTH_HEIGHT_BOUNDS`) until a definition names others;
- the base is the seed's class inputs sampled on the layout's lattice: the definition's other nodes and its authored items enter the commit's identity (`inputs_id`) and change no value of the base;
- the default (planet, 0 m, Earth bounds) bakes the bytes it baked before these were fields.

#### Scenario: Another sea and another body
- **WHEN** a region is baked with the sea at 150 m, and again on another body
- **THEN** K7's sea level in the commit is 150 m and the commit differs, and the lake ids of the other body differ from the planet's
