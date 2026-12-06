## ADDED Requirements

### Requirement: TEST-205 The base's land floor and C1 read are tested at a step and at a valley
Tier-A tests SHALL cover GEN-215: the read beside a drop to a flat floor, the bits of the read away from a step and above 400 m, the lack of a step and a kink across lattice lines, the overshoot of the sixteen samples, the land floor's identity within the knee, its monotone and C1 shape, and the flat floor on a real seed.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-9 E1), GEN-215, GEN-107
Detail:
- a lattice falling to a floor of 1.0 m (the probe of SPIKE-154) reads at least 1.0 m on a fine grid, where today's blend (computed in the test) reads under 0; a smooth lattice reads today's bits on 4,000 random positions;
- across lattice lines beside the drop the value steps by less than two f32 ulps and the slope (second-order one-sided differences) by less than 2 % of itself; the capped read overshoots less than the blend at the foot, and never more than `C1_OVERSHOOT`; the known answers of GEN-107 are re-pinned with `READER_C1_VERSION` 2;
- `land_elevation` is the old rule for a positive band, a base at the floor and a band within the knee, never under the old rule or the room, strictly decreasing in the depth to the last bit of the f64, C1 at the knee, and on a window of seed 14 around the alpine pocket no land point stands at 0.9 to 1.1 m under a base above 5 m (the old rule leaves 4,674 of 90,000);
- `TEST-168`'s pins and the field's bounds tests (GEN-107) pass with the capped blend.

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-215 that a fixture can reach has an assertion that cites it and TEST-205; not tested: the bench numbers of GEN-215 (a probe example, not in the repository) and the look
