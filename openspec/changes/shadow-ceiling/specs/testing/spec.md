## ADDED Requirements

### Requirement: TEST-258 The shadow march's steps are held against a CPU twin and a limit
A tier-C test SHALL march 4,096 receivers on steep synthetic ground over a clipmap as wide as the viewer's and SHALL gate counts only (CON-20), printing them per sun.

| Sun | Most steps a ray, mean | Least saved against the walk to the world's highest terrain |
|---|---|---|
| 60 degrees | 6.5 | 40 % |
| 25 degrees | 16 | 20 % |
| 6 degrees | 49 | 3 % |
| 2 degrees | 41 | 0 % |

Verify: C
Status: active
Source: owner 2026-12-27 (shadow performance tested without the reference machine), CON-20, REND-049, REND-052
Detail:
- the twin (`crates/render/tests/support/march_twin.rs`) is the shader's walk in f32 on the CPU, without the cube and the changed-cell flag; a change of the walk changes both;
- at most 1 % of the rays differ from the twin in steps, and at most 1 % in visibility by more than 0.02 (an adapter may contract or reorder f32 operations);
- no ray's visibility differs from the walk to the world's highest terrain;
- 13 levels of 256 texels, 1 m to 4,096 m; ridges of 24 km to 110 m.

#### Scenario: Steps
- **WHEN** the receivers are marched at the four suns
- **THEN** every count is within its limit, and a failure prints all of them
