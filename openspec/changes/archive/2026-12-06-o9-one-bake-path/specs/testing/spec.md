## ADDED Requirements

### Requirement: TEST-198 The region bake reads its body, sea level and H1 parameters from named places
Tier-A tests SHALL show that the region bake reads its body and sea level from its spec (GEN-212), that the definition's sea reaches the spec, that a body other than the planet is refused, and (BUILD-088) that no production source names a silent default driver outside the list.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E3 part 1, the K1-K8 wiring audit), GEN-175, GEN-177, GEN-212, BUILD-088
Detail:
- a definition without a sea gives body 0 and sea level 0; a definition with a sea at 120 m gives 120 (`RegionSpec::of_definition`);
- a region baked with the sea at 150 m is another commit than one at 0 m, its commit spec carries 150 m (K7's sea level), the rounds' carve parameters carry it, and the land tiles or the hydrology differ;
- the H1 parameters carry the spec's body, a body other than the planet and a sea level that is not a number are refused by `check`, and a region spec's height bounds are the Earth preset's;
- the default bake keeps its bytes (the TEST-168 pins hold without a stage version);
- the scan of BUILD-088 finds a silent default in a production file outside the list, and ignores comments, test modules and the listed files.

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement above has an assertion that cites GEN-212 or BUILD-088 and TEST-198; not tested: that `bake_entry_progress` applies `of_definition`, that the base ignores the definition's items, and that the outlets, the climate's land test and the land tiles each read the sea level separately (one assertion covers them together)