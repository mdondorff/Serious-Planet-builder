## ADDED Requirements

### Requirement: LOD-017 A frame drawn from the cover morphs as the plan does
An exact node of the cover (STRM-016) above the render floor SHALL carry the morph interval of its level: the end of the plan's interval (LOD-008), and as start the largest start over the leaves of that level in the position-only selection the residency set was made from. A stand-in, a root (LOD-011) and a node of a level that selection has no leaf of SHALL keep `[1e30, 1e30]`.

Verify: A
Status: active
Source: owner 2026-12-22 (flight finding in `docs/parking.md`), STRM-016, LOD-004, LOD-008, LOD-011

#### Scenario: Cover against plan
- **WHEN** every tile of R is resident and a frame with no base plan is drawn in eight directions, over the reference field and over steep ground
- **THEN** its nodes are the plan's, each interval ends where the plan's ends, and starts no earlier than the plan's and at most 6 % of the end distance later

#### Scenario: Turn and flight
- **WHEN** the managed loop turns 10 degrees and back at a loaded place and then flies 240 km
- **THEN** no frame draws an exact node above the floor without an interval

#### Scenario: Stand-ins
- **WHEN** a third of the finest tiles is not resident
- **THEN** every node that stands in carries `[1e30, 1e30]` and every exact node above the floor an interval

#### Scenario: Roots
- **WHEN** a camera 30,000 km up sees the roots of a render floor of 3
- **THEN** every root carries `[1e30, 1e30]`
