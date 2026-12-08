## ADDED Requirements

### Requirement: TEST-217 The ground detail's octave is tested by its twin's properties and by a compute-entry oracle
Tier-A tests of `look/detail.rs` SHALL cover the twin of REND-076: the range of the corner values and the bounds of the plane, the world anchoring over random splits, the gradient equal to the derivative of the value on every plane, the continuity of the value across cell edges, and the footprint fade. Tier-B tests (`oracle_ground_shading.rs`) SHALL run `gd_octave` from a compute entry over random cases in both domains of REND-076 and over a footprint sweep, on the software adapter and, with `--real`, on the discrete GPU.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-1 E1 PR 2), owner 2026-12-07 (P2, P3), REND-076
Detail:
- the corner values lie in [-1, 1) and the plane's value in [-1, 1] with a gradient of at most 6 and 0 along the dropped axis;
- the anchoring holds to 1e-9 for a shift of the origin cell by any number of cells with the offset moved by the same distance;
- the gradient equals the finite difference of the value, scaled by 1 / sqrt 2 on even salts, to 1e-5, along both axes of each of the three planes;
- the value across an edge of the lattice cells changes by under 1e-6 on each plane;
- the fade is 1 under 0.06 of the cell, falls monotonically and is 0 from 0.25 (the cell over sqrt 2 on even salts), and an octave past it is skipped;
- the bounds are in the test header before the cases (CON-31: a failing bound is a finding, never loosened to pass);
- the random cases cover the shifts 0, 3, 6, 8, 9, 10 and 11 and the salts 0 to 5, one plane or two blended, footprints from 0 to 0.3 of the cell, in the near and the far domain;
- the sweep covers footprints from 0 to 0.3 of the cell at two shifts and both lattices;
- at least half of the cases are compared, the others being skipped octaves;
- a failure names the case, the component, the two values and their difference.

#### Scenario: The twin
- **WHEN** `cargo xtask test fast` runs
- **THEN** the twin's properties hold

#### Scenario: The oracle
- **WHEN** `cargo xtask test` runs tier B
- **THEN** the shader's octave agrees with the twin within the bounds of each domain
