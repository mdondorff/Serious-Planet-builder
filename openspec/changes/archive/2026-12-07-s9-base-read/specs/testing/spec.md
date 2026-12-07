## ADDED Requirements

### Requirement: TEST-205 The base's land floor and C1 read are tested at a step and at a valley
Tier-A tests SHALL cover GEN-215: the read beside a drop to a flat floor, the bits of the read away from a step and above 400 m, the lack of a step and a kink across lattice lines, the overshoot of the sixteen samples, the land floor's identity within the knee, its monotone and C1 shape, and the flat floor on a real seed.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-9 E1), GEN-215, GEN-107
Detail:
- a lattice falling to a floor of 1.0 m (the probe of SPIKE-154) reads at least 1.0 m on a fine grid, where today's blend (computed in the test) reads under 0; a smooth lattice above the cap's 400 m, a plane at 30 to 145 m and a drop whose lowest node is 600 m read today's bits on thousands of random positions; the same drop raised from 0 to 500 m reads without a jump between two offsets 1 m apart;
- across lattice lines beside the drop the value steps by less than two f32 ulps and the slope (second-order one-sided differences) by less than 2 % of itself; the capped read overshoots less than the blend at the foot, and never more than `C1_OVERSHOOT`; the known answers of GEN-107 are re-pinned with `READER_C1_VERSION` 2;
- `land_elevation` is the old rule for a positive band, a base at the floor and a band within the knee, never under the old rule or the room, strictly decreasing in the depth to the last bit of the f64 (bases of 450, 50 and 5 m, bands to -1,670 m), C1 at the knee, and on a window of seed 14 around the alpine pocket no land point stands at 0.9 to 1.1 m under a base above 5 m (the old rule leaves 4,674 of 90,000);
- the field's bounds hold over caps of 10 m to 3 km and parts of a cell on and beside the drop for a drop at the datum, with its lowest node at 150 and 350 m and at 600 m; `TEST-168`'s pins and the other bounds tests of GEN-107 pass with the capped blend.

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-215 that a fixture can reach has an assertion that cites it and TEST-205; not tested: the bench numbers of GEN-215 (a probe example, not in the repository) and the look
