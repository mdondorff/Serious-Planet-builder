## ADDED Requirements

### Requirement: TEST-196 The sea's second wet test leaves no false wet in a deep trench and meets the falsifier
Tier-A tests SHALL cover GEN-205's second wet test at the sea: ground high over the sea in a trench the layer cuts deep below its base is dry, a cell whose centre surface is at or under the sea is wet, and the falsifier of the wet estimate holds.

Verify: A
Status: active
Source: Lead 2026-12-05 (the owner's look at frame-11645: the bead chain in a zero-weight blob made by the margin at the steepest slope in a trench; the tile-streaming lag), GEN-205, TEST-189
Detail:
- over a layer whose change cuts about 450 m below a high base (a trench floor 100 to 170 m over the sea, steep ledges between), no place whose plain surface stands 40 m or more over the sea within 8 cells weighs under 1;
- a cell whose centre plain surface is at or under the sea is wet (weight 0 at it), and the weight at a cell centre of a coast equals that of the same field with the second test made by hand (the plain surface read at the five points);
- TEST-189's falsifier still counts 0 wet-by-direct-read pixels with a halo weight over 0 over the synthetic cliff coasts (tier A), and over the four bench regions in the PR (`e1_bars`, reported, not a tier);
- a block that reads its neighbours' wet flags from the memo weighs, bit for bit, as one that tests its whole window (over a lake and over the sea's coast);
- the wet test's reads are the plain surface only (the halo weight is not read by it).

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-205's second wet test has an assertion that cites GEN-205 and TEST-196

