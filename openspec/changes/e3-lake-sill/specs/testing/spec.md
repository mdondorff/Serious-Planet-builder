## ADDED Requirements

### Requirement: TEST-209 The effective level of a lake follows the fine sill
The effective level (GEN-219) SHALL be tested on grids of local cells.

Verify: A
Status: active
Source: Lead 2026-12-07 (S-Erosion-9 E3), GEN-219
Detail:
- tier A (`bake_lake_level`): a closed basin keeps its H1 level; a lake on a plain that slopes to the sea is dropped; a pit whose sill to the sea is under its level is lowered to the sill; two lakes joined under both levels stand at the lower level; a lake above a sill over the lower lake is capped at the sill; a sill above both levels changes nothing; an inland depression under the sea level is a wall and not the sea
- the levels do not depend on the order of the seeds or of the lake list (CON-14)

#### Scenario: The grids
- **WHEN** the lake-level function runs on each scene
- **THEN** the levels, the dropped lakes and the count of lowered lakes are the stated ones

### Requirement: TEST-210 A baked lake on a plain open to the sea is dropped and a closed lake keeps its water
The writer SHALL apply the effective level (GEN-219) to a baked commit.

Verify: A
Status: active
Source: Lead 2026-12-07 (S-Erosion-9 E3), GEN-219
Detail:
- tier A (`lake_bed_baked`, a fixture face baked in four tiles): a plain that runs down to the sea under the fixture lake's H1 level of 450 m: no cell is water, the stored lake is dry, and no land cell of the plain stands at or under the sea (the sea floor); the test fails with the level stage off
- the closed fixture (the ridge): the stored level is the H1 level, the lake is wet and the bed covers the plain
- the bench record: the coast at taper 40 (GEN-219's Detail); `lake_rims` prints the census

#### Scenario: A coastal plain
- **WHEN** the fixture face is baked over a plain that runs down to the sea
- **THEN** the lake is dropped and its plain is dry land

### Requirement: TEST-211 The spill cell of a lake is read the same from the plane and the compact grid
The H1 cell of a lake's spill SHALL be read from `spill_id` as the low half for the column and the high half modulo the H1 cells of a face for the row.

Verify: A
Status: active
Source: Numerics review 2026-12-06 (S-Erosion-8 E4 B: the compact cube grid files `face * n + row` in the high half), lead 2026-12-07 (S-Erosion-9 E3), GEN-206, GEN-210, GEN-214
Detail:
- tier A (`sea_floor`, `lake_rims`): `spill_cell` gives (3, 4) for the plane id and for the compact id of every face; the sea floor and the rim floor exempt the spill H1 cell of a compact id; the rim lakes of the census read it the same
- the decode is shared by the writer's floors and the censuses (`lake_rims`, `lake_holes`)

#### Scenario: A compact id
- **WHEN** a lake of face 5 has the spill id `(5 * n + 4) << 32 | 3`
- **THEN** its spill H1 cell is (3, 4) and both floors leave it alone
