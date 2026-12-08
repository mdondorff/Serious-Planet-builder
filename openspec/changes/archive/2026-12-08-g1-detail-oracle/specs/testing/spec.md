## ADDED Requirements

### Requirement: TEST-217 The ground detail's octave is tested by its twin's properties and by a compute-entry oracle
Tier-A tests of `look/detail.rs` SHALL cover the twin of REND-076: the corner values in [-1, 1), the plane's value and gradient bounds and its zero gradient along the dropped axis, the world anchoring to 1e-9 over random splits, the gradient equal to the finite difference of the value, and the footprint fade (full under 0.06 of the cell, monotone, zero from 0.25). Tier-B tests (`oracle_ground_shading.rs`) SHALL run `gd_octave` from a compute entry over random cases and over a footprint sweep under the bounds of REND-076, on the software adapter and with `--real` on the discrete GPU.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-1 E1 PR 2), owner 2026-12-07 (P2, P3), REND-076
Detail:
- the bounds are in the test header before the cases (CON-31: a failing bound is a finding, never loosened to pass);
- the random cases: 3,000 over shifts 0, 3, 6, 8, 9 and 11, salts 0 to 5, one plane or two blended, offsets within 8 m, footprints from 0 to 0.3 of the cell; at least half are not skipped; the sweep: 301 footprints from 0 to 0.3 of the cell at shifts 0 and 6 and salts 0 and 1;
- a failure names the case, the component, the two values and their difference.

#### Scenario: The twin
- **WHEN** `cargo xtask test fast` runs
- **THEN** the twin's properties hold

#### Scenario: The oracle
- **WHEN** `cargo xtask test` runs tier B
- **THEN** the shader's octave agrees with the twin within the bounds
