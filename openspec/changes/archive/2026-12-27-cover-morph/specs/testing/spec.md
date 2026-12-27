## ADDED Requirements

### Requirement: TEST-256 Work counts of a turn and back and of a flight
A tier-A benchmark SHALL drive the managed frame loop (STRM-017) with fakes through a turn of 10 degrees and back at a loaded place, a flight of 240 km and a turn after the flight, and SHALL gate counts only (CON-20), printing each count with its limit (Detail).

Verify: A
Status: active
Source: owner 2026-12-26 (a performance benchmark in CI), CON-20, LOD-017, STRM-015, STRM-007
Detail:
- tiles of 16 cells, viewport / tau 120 (twice the viewer's tolerance, so the script fits a tier-A test's time limit on a slow runner), finest level 16, reference field; R is about 6,700 tiles, the capacity R plus 1,000;
- guards: the turn draws over 10,000 exact nodes; the flight draws over 50 covers and 2,000 exact nodes and evicts over 1,000 tiles.

| Count | Limit |
|---|---|
| exact nodes above the floor drawn without a morph interval, turn | 0 |
| tiles dispatched or evicted, turn and back | 0 |
| frames until the first view is exact again | 2 |
| exact nodes above the floor drawn without a morph interval, flight | 0 |
| tiles of the first view not resident after the flight and a turn of 10 degrees | 0 |

#### Scenario: Turn, flight, turn
- **WHEN** the script runs
- **THEN** every count is at most its limit, and a failure prints every count with its limit
