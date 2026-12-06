## ADDED Requirements

### Requirement: TEST-198 The region bake reads its body, sea level and drivers from named places
Tier-A tests SHALL show that the region bake reads its body, sea level and H1 parameters from its spec, that the definition's sea reaches the spec, and (BUILD-088) that no production source names a silent default driver outside the list; the height bounds are the spec's `height_bounds`, the Earth preset's value (ADR 0108) for the default.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E3 part 1, the K1-K8 wiring audit), GEN-175, GEN-177, BUILD-088
Detail:
- a definition without a sea gives body 0 and sea level 0; a definition with a sea at 120 m gives 120 (`RegionSpec::of_definition`);
- a region baked with the sea at 150 m is another commit than one at 0 m and its commit spec carries 150 m (K7's sea level); the land tiles or the hydrology differ;
- the lake ids of a region on another body differ from the planet's, and `hydro_params()` carries the spec's body;
- the default bake keeps its bytes (the TEST-168 pins hold without a stage version);
- the scan of BUILD-088 finds a silent default in a production file outside the list, and ignores comments, test modules and the listed files.

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement above has an assertion that cites TEST-198 (or BUILD-088)
