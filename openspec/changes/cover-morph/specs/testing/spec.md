## ADDED Requirements

### Requirement: TEST-256 Work counts of a turn and back and of a flight
A tier-A benchmark SHALL drive the managed frame loop (STRM-017) with fakes through a turn of 10 degrees and back at a loaded place, a flight of 600 km and a turn after the flight, and SHALL gate counts only (CON-20), printing each count with its limit.

| Count | Limit |
|---|---|
| exact nodes above the floor drawn without a morph interval, turn | 0 |
| tiles dispatched or evicted, turn and back | 0 |
| frames until the first view is exact again | 2 |
| exact nodes above the floor drawn without a morph interval, flight | 0 |
| tiles of the first view not resident after the flight and a turn of 10 degrees | 0 |

Verify: A
Status: active
Source: owner 2026-12-26 (a performance benchmark in CI), CON-20, LOD-017, STRM-015, STRM-007
Detail:
- tiles of 16 cells, viewport / tau 240, finest level 16, reference field; R is about 22,000 tiles, the capacity R plus 1,000;
- guards: the turn draws over 50,000 exact nodes; the flight draws over 100 covers and 10,000 exact nodes and evicts over 1,000 tiles.

#### Scenario: Turn, flight, turn
- **WHEN** the script runs
- **THEN** every count is at most its limit, and a failure prints every count with its limit
