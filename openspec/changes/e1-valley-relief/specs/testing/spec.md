## ADDED Requirements

### Requirement: TEST-212 The valley floors keep their relief under the land floor
Tier-A tests SHALL cover the band-damping part of GEN-215: the class source's band never passes its reference depth (`-MOUNTAIN_BAND_CENTRE wm amp`) and a land point stands at or above `e0 - room`, above the sea; and on lattice nodes of seed 14's alpine range the median 3 x 3 and 5 x 5 node relief of the nodes the first form of the floor bent is at least 0.8 of the old rule's, while the first form of the floor (computed in the test) does not reach it.

Verify: A
Status: active
Source: Owner 2026-12-07 (revise E1: add a valley-relief preservation bar next to the 0.1 m gate so a 36 % relief loss cannot pass silently), lead 2026-12-07 (order #206), GEN-215
Detail:
- the bench gate, measured with `bl_dump` and not in tier A (it needs the K5 solve and K7 over the alpine region, about 3 minutes): the median 9 x 9 and 33 x 33 relief of the final surface over the alpine cells that the first form of the floor bent is at least 0.9 and 0.79 of pre-E1's (the 33 x 33 value is the owner's bar, pending: review/2026-12-07-e1-revision-questions.md; this form: 1.05 and 0.7986), land cells with B <= 0 are 0 (pre-E1 7,824), 9 x 9 base cells flatter than 0.1 m are not more than the first form's (40; now 36), and the alpine K5 floor cells (s0 <= 0.25 m) are not over 15,956 (D2's bar: 25 % of main's 63,826; now 12,507);
- the fixture's numbers on the nodes (3 x 3, 5 x 5): old rule 66.7 and 151.8 m, this form 57.2 (0.86) and 123.3 (0.81), the first form 19.5 (0.29) and 82.9 (0.55); the fixture reads the class source's own weights (no arid blend), so its numbers are not the bench's;
- not tested here: the look (the owner's alpine floors).

#### Scenario: The relief bar
- **WHEN** the nodes of the alpine window that the first form bent are read under the old rule, this form and the first form
- **THEN** this form's median 3 x 3 and 5 x 5 relief is at least 0.8 of the old rule's and the first form's is under it

#### Scenario: The band's reference depth
- **WHEN** the band is evaluated at the land points of the alpine window of seeds 14 and 3
- **THEN** it is not deeper than `-MOUNTAIN_BAND_CENTRE wm amp` and no point stands under `e0 - room`

## MODIFIED Requirements

### Requirement: TEST-205 The base's land floor and C1 read are tested at a step and at a valley
Tier-A tests SHALL cover GEN-215: the read beside a drop to a flat floor, the bits of the read away from a step and above 400 m, the lack of a step and a kink across lattice lines, the overshoot of the sixteen samples, the land floor's identity where the base leaves the band its room, its monotone, slope-keeping and C1 shape, and the flat floor on a real seed.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-9 E1), owner 2026-12-07 (revise E1: the valley floors keep their relief), GEN-215, GEN-107
Detail:
- a lattice falling to a floor of 1.0 m (the probe of SPIKE-154) reads at least 1.0 m on a fine grid, where today's blend (computed in the test) reads under 0; a smooth lattice above the cap's 400 m, a plane at 30 to 145 m and a drop whose lowest node is 600 m read today's bits on thousands of random positions; the same drop raised from 0 to 500 m reads without a jump between two offsets 1 m apart;
- across lattice lines beside the drop the value steps by less than two f32 ulps and the slope (second-order one-sided differences) by less than 2 % of itself; the capped read overshoots less than the blend at the foot, and never more than `C1_OVERSHOOT`; the known answers of GEN-107 are re-pinned with `READER_C1_VERSION` 2;
- `land_elevation` is the old rule for a positive band, a base at the floor and a base whose room holds the reference depth, never under the old rule, the room or the band's own value, strictly decreasing in the depth to the last bit of the f64 (bases of 450, 50 and 5 m, bands to -1,670 m under the reference depth 1,670 m), keeps a slope at depth (over 5 m for 100 m of band at -1,000 m), is C1 across a band of 0 and continuous in the base where the room reaches the reference depth and where the damping changes its form, and on a window of seed 14 around the alpine pocket no land point stands at 0.9 to 1.1 m under a base above 5 m (the old rule leaves 4,674 of 90,000);
- the field's bounds hold over caps of 10 m to 3 km and parts of a cell on and beside the drop for a drop at the datum, with its lowest node at 150 and 350 m and at 600 m; `TEST-168`'s pins and the other bounds tests of GEN-107 pass with the capped blend.

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each statement of GEN-215 that a fixture can reach has an assertion that cites it and TEST-205; not tested: the bench numbers of GEN-215 (a probe example, not in the repository) and the look
