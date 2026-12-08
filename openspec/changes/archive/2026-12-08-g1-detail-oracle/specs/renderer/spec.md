## ADDED Requirements

### Requirement: REND-076 One octave of the ground detail has an f64 twin and a compute-entry oracle
The terrain shader's `gd_octave` (one octave of the ground detail: the integer hash, the planar smoothstep value noise with analytic gradients, the footprint fade) SHALL agree with its f64 twin `look::detail::octave` within 1e-4 on the value and 1e-3 on the gradient, for tile-local offsets of at most 8 m, when run from a compute entry. The octave SHALL be anchored to the world (one value for every split of a world point into an origin cell and an offset), its gradient SHALL be the derivative of its value, and it SHALL fade out between a footprint of 0.06 and 0.25 of its cell and be exactly 0 beyond.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-1 E1 PR 2: the ground-detail oracle), owner 2026-12-07 (P2, P3), LOOK-009, REND-074, SPIKE-157
Detail:
- the bounds follow from the arithmetic: the shader's position is an f32 sum of a remainder, a fraction and the offset scaled by `32 / 2^shift`; at 8 m and shift 0 that is 256 cells, so the lattice position is off by at most 1.5e-5, the value (slope at most 3 per lattice unit) by 4.6e-5 and the gradient (slope at most 6) by 9e-5; the hash is integer arithmetic and agrees exactly;
- the cases skip a fade within 1e-4 of the skip threshold (the f32 and the f64 decide differently there) and compare the rest; an octave past the threshold is exactly 0 on both;
- the gradient of an even octave is scaled by 1 / sqrt 2 on purpose (the tilt per octave does not depend on the turn of the lattice); the twin carries the scale;
- the probe layout: the module of `compact_terrain_shader(32)` plus the entry `probe_octave`, which calls the shader's own `gd_octave` on a record of the integer cell, the fraction, the offset, the plane weights, the footprint, the shift and the salt;
- not tested here: the wrapper `ground_detail` (the node record's anchor, the `fwidth` footprint, the material sums), the pictures, offsets over 8 m (the precision of a large tile-local position is CON-11's business).

#### Scenario: One octave
- **WHEN** a compute entry calls `gd_octave` over random cells, fractions, offsets, plane weights, footprints, shifts and salts and the twin is evaluated over the same f32 words
- **THEN** the values differ by at most 1e-4 and the gradients by at most 1e-3, and an octave past its footprint threshold is exactly 0

