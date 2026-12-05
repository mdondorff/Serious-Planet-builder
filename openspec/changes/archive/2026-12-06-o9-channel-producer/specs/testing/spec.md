## ADDED Requirements

### Requirement: TEST-197 The driver channels are the codes of the regional fields and K7's deposit, equal on any thread count
Tier-A tests SHALL cover GEN-208 and STRM-088 on a fixture region bake and on the codes.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E2), GEN-208, STRM-088, ADR 0135 (proposed)
Detail:
- a region bake names a channel record for every L tile of its commit, the commit text reads back to the same commit, and each tile's area and moisture planes are the region front's codes of the tile's block of regional cells;
- the planes are the same bytes on one and eight threads; the regional codes are the same on one and eight threads and for another tile grid; the area plane reads the climate's runoff weight (it is the discharge) and the moisture plane does not;
- K7's deposited depth is never negative, zero where nothing settled, the same bits on one and two threads, and the GEN-160 digests of the heights and the change hold;
- a commit without channels keeps its text and id; naming the channels changes the id and only as a function of the keys;
- a record round-trips; a reader whose spec makes another key, and a record of another version, tile size or codec or with a cut stream, are refused with what was found and the key;
- the codes are monotone, fixed and round-trip within half a step, and the erosion depth is STRM-075's removal from the deposit and the change.

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-208 and STRM-088 has an assertion that cites it and TEST-197
