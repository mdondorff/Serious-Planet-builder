## ADDED Requirements

### Requirement: GEN-212 The region bake reads its body, sea level and height bounds from its spec
The region bake SHALL take the body's id, the sea level and the height bounds from its spec (`body`, `sea_level_m`, `height_bounds`), and its base from the seed's class inputs.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E3 part 1, the K1-K8 wiring audit), GEN-175, GEN-177, ADR 0108
Detail:
- the body's id is the word of H1's identities (`HydroParams::earth_of_body`); the planet's is 0 and the only body baked: the commit spec records no body and the readers of the basin table and the channel graph rebuild their key with body 0, so another body is refused (`RegionSpec::check`) until the commit spec carries it (an owner question, CON-10);
- the sea level is that of the outlets of the rounds and of H1, of the rounds' carve (`region_carve_params`), of the land tests and of K7; the default is 0 m;
- the entry takes the body and the sea from the definition (`RegionSpec::of_definition`); the height bounds are the Earth preset's (`EARTH_HEIGHT_BOUNDS`) until a definition names others, in metres above the datum of the base;
- the sea level is in K7's tile key and in the commit spec; in the basin table's and the graph's keys it is only through the definition's hash in `inputs_id` (named, not changed);
- the base is the seed's class inputs sampled on the layout's lattice; the definition's other nodes and its authored items enter the identity and change no value of the base;
- the default (planet, 0 m, Earth bounds) bakes the bytes it baked before these were fields; a commit baked from a definition with a sea other than 0 before this change read the sea as 0 and reads `ready` until rebaked.

#### Scenario: Another sea
- **WHEN** a region is baked with the sea at 150 m
- **THEN** the rounds' carve, K7 and the commit spec carry 150 m, the commit differs, and a region on another body is refused naming the commit spec
