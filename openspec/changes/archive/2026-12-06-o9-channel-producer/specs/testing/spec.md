## ADDED Requirements

### Requirement: TEST-197 The driver channels are the codes of the regional fields and K7's deposit, equal on any thread count
Tier-A tests SHALL cover GEN-208 and STRM-088 on a fixture region bake and on the codes.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E2), GEN-208, STRM-088, ADR 0135
Detail:
- a region bake names a channel record for every L tile of its commit, the commit text reads back to the same commit, and each tile's area and moisture planes are the region front's codes of the tile's block of regional cells;
- the planes are the same bytes on one and eight threads;
- K7's deposited depth is never negative, zero where nothing settled, the same bits on one and two threads, and the change's bits are the digests K7 had before it;
- a commit without channels keeps its text and id; naming the channels changes the id and only as a function of the keys;
- a reader whose spec makes another key refuses the record naming both keys;
- the codes are monotone, fixed and round-trip within half a step, and the erosion depth is the net lowering.

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-208 and STRM-088 has an assertion that cites it and TEST-197
