## ADDED Requirements

### Requirement: GEN-208 The region bake produces the tile's driver channels at fixed scales
K7 SHALL return the depth deposited on its core cells, and the region bake SHALL write for each L tile it bakes the deposited depth, the drainage area and the moisture as 8-bit codes at scales fixed by the format (STRM-088).

Verify: A
Status: active
Source: Owner 2026-12-05 (S-Erosion-8 D2: erosion_depth, deposit, drainage_area, moisture; curvature none; lithology analytic at tile pack), ADR 0135, GEN-110, GEN-111, GEN-177
Detail:
- the deposited depth of a core cell is the surface after thermal and the deposition sweep minus the surface the incising carve left, clamped at 0, f32 metres; the stored change's bits do not depend on it;
- the deposit code is GEN-111's `round(12 sqrt(m))`, 0 to 451.56 m, on the local grid;
- the drainage area code is `round(6 (log2(area in m2) - 10))` clamped to 0..255, so 0 is 1,024 m2 or less and a step is a sixth of an octave, of the regional routing's area on the filled surface (the MFD area, m2), one byte a regional cell;
- the moisture code is `round(255 runoff / 3,000 mm a year)` clamped, of the runoff the region's hydrology ran with, one byte a regional cell;
- the codes are constants of the format (`TILE_CHANNELS_VERSION`), the same on any region, planet size, thread count and tile baking order; they use `libm` (CON-14, CON-30);
- erosion depth is not stored: it is the net lowering `max(0, -L)` (`erosion_depth_m`); curvature is not stored; lithology is analytic at tile pack.

#### Scenario: The codes
- **WHEN** an area, a runoff or a depth is coded and decoded
- **THEN** the codes are monotone, an octave of area is six steps, 3,000 mm a year is 255, a not finite value is 0, and the round trip is within half a step
