## ADDED Requirements

### Requirement: TEST-197 The driver channels are the codes of the regional fields and K7's deposit, equal on any thread count
Tier-A tests SHALL cover GEN-208 and STRM-088 on a fixture region bake and on the codes.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E2), GEN-208, STRM-088, ADR 0135 (accepted, owner 2026-12-06)
Detail:
- a region bake names a channel record for every L tile of its commit, the commit text reads back to the same commit, and each tile's area and moisture planes are the region front's codes of the tile's block of regional cells;
- on one L layout the planes, the deposit included, are the same bytes on one, two and eight threads and on a second run (GEN-182, CON-14); the regional planes are equal across L tilings (another tile size and halo) and threads; the area plane reads the climate's runoff weight (it is the discharge) and the moisture plane does not;
- K7's deposited depth is never negative, zero where nothing settled, the same bits on one and two threads, and the GEN-160 digests of the heights and the change hold;
- a commit without channels keeps its text and id; naming the channels changes the id and only as a function of the keys;
- a record round-trips; another ratio or tile is another key; a reader whose spec makes another key, and a record of another version, tile size or codec, with a cut stream or whose payload names another key, are refused with what was found and the key;
- the codes are monotone, fixed and round-trip within half a step, and the erosion depth is STRM-075's removal from the deposit and the change.

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-208 and STRM-088 that a fixture can reach has an assertion that cites it and TEST-197; not tested: that the stored deposit plane is the code of K7's deposit tile by tile, the refusal by a build older than STRM-088, and the smooth read at a tile edge (no reader yet)
