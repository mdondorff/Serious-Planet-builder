## ADDED Requirements

### Requirement: REND-076 One octave of the ground detail has an f64 twin and a compute-entry oracle
The terrain shader's `gd_octave` (one octave of the ground detail: the noise and its footprint fade) SHALL agree with its f64 twin `look::detail::octave` when run from a compute entry, the value and the gradient within the bounds of the offset's domain (Detail). The octave SHALL be anchored to the world (one value for every split of a world point into an origin cell and an offset). Its gradient, in lattice units and scaled by 1 / sqrt 2 on the even salts, SHALL be the derivative of its value. It SHALL fade out between a footprint of 0.06 and 0.25 of its cell (over sqrt 2 on even salts) and be exactly 0 beyond.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-1 E1 PR 2: the ground-detail oracle), owner 2026-12-07 (P2, P3), LOOK-009, REND-074, SPIKE-157
Detail:
| domain | tile-local offset | value | gradient |
|---|---|---|---|
| near | up to 32 lattice units | 1e-4 | 5e-4 |
| far | up to 256 lattice units (8 m at shift 0) | 5e-4 | 3e-3 |

- a lattice unit is a cell of the octave, `2^shift` of 1/32 m; the offset in lattice units is `|local| 32 / 2^shift`;
- the shader's position is an f32 sum, so each lattice coordinate is off by at most half an ulp of its magnitude;
- the turned lattice of the even salts forms `q.x - q.y` in f32, one more half ulp of up to twice the magnitude: per coordinate at most `2 ulp(d) / 2 + ulp(2 d) / 2` for an offset of `d` lattice units;
- near, `d <= 32`: 7.6e-6 per coordinate; the value, whose slope is at most 3 per coordinate, is off by at most 4.6e-5 (bound 1e-4) and the gradient, whose slope is at most 12 and 9, by at most 2.3e-4 (bound 5e-4);
- far, `d <= 256` (8 m at shift 0): 6e-5 per coordinate; the value is off by at most 3.6e-4 (bound 5e-4) and the gradient by at most 1.8e-3 (bound 3e-3);
- the hash is integer arithmetic and agrees exactly;
- the cases do not compare a fade within 1e-4 of the skip threshold, where the two precisions decide differently;
- an octave past the skip threshold is exactly 0 on both;
- an octave is visible only where a pixel covers under a quarter of its cell, and at the production tolerance (6 px at 1440p) a node is about 0.15 of its distance across, so the offset of a visible octave is under about 25 lattice units: inside the near domain;
- the probe layout: the module of `compact_terrain_shader(32)` plus the entry `probe_octave`, which calls the shader's own `gd_octave` on a record of the integer cell (an exact f32 number, `|cell| < 2^24`), the fraction, the offset, the plane weights, the footprint, the shift and the salt;
- not tested here: the wrapper `ground_detail` (the node record's anchor, the `fwidth` footprint, the material sums), offsets over 256 lattice units, and any picture.

#### Scenario: One octave
- **WHEN** a compute entry calls `gd_octave` over random cells, fractions, offsets, plane weights, footprints, shifts and salts and the twin is evaluated over the same f32 words
- **THEN** the values and gradients differ by at most the bounds of the offset's domain, and an octave past its footprint threshold is exactly 0

