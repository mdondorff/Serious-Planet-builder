## ADDED Requirements

### Requirement: TEST-260 A flight rebuilds the clipmap once every few kilometres
A tier-A test SHALL plan the viewer's clipmap over a flight of 10 km in steps of 100 m, 100 m above the ground, and SHALL gate counts only (CON-20).

| Count | Limit |
|---|---|
| rebuilds of every level after the first | 2 |
| workgroups a pass of any other update | a tenth of a rebuild's |

Verify: A
Status: active
Source: owner 2026-12-27 (stalls when the shadow map updates), CON-20, REND-046
Detail:
- workgroups as TEST-259 counts them; R is complete at every step;
- measured: 2 rebuilds of 628,289, the other updates at most 57,011 (a step of 100 m each).

#### Scenario: Flight
- **WHEN** the flight is planned
- **THEN** both counts are within their limits, and a failure prints them
