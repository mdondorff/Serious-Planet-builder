## ADDED Requirements

### Requirement: TEST-257 A turn and back in a grown window moves no tile
A tier-A test SHALL drive the managed frame loop (STRM-017) with fakes at the parameters of a window opened 720 high and grown to 1440, with the viewer's cap of resident tiles (VIEW-070) as the capacity, through a load, a turn of 10 degrees, a load and the turn back, and SHALL gate counts only (CON-20).

| Count | Limit |
|---|---|
| tiles of R | 24,000 (the cap) |
| tiles of the first view not resident after the turn | 0 |
| tiles loaded or evicted by the turn | 0 |
| tiles loaded or evicted by the turn back | 0 |

Verify: A
Status: active
Source: owner 2026-12-26 (detailed tiles dropped and loaded again after a small turn), CON-20, VIEW-006, VIEW-070, STRM-006
Detail:
- tiles of 16 cells, finest level 16, reference field; guard: R is over half the cap.

#### Scenario: Turn and back
- **WHEN** the script runs
- **THEN** every count is at most its limit, and a failure prints all of them
