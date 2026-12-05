## ADDED Requirements

### Requirement: GEN-208 The region bake produces the tile's driver channels at fixed scales
K7 SHALL return the depth deposited on its core cells, and the region bake SHALL write for each L tile it bakes the deposited depth, the drainage area and the moisture as 8-bit codes at scales fixed by the format (STRM-088).

Verify: A
Status: active
Source: Owner 2026-12-05 (S-Erosion-8 D2: deposit, drainage_area, moisture; curvature none; lithology analytic at tile pack), ADR 0135 (proposed; the owner decides the moisture definition and the fill at acceptance), GEN-110, GEN-111, GEN-129, GEN-177
Detail:
- the deposited depth of a core cell is the surface after thermal and the deposition sweep minus the surface the incising carve left, clamped at 0, f32 metres; it is read before the pit spreading, the final channel pass and the rim floors, so those stages are not deposit, and a cell they move afterwards keeps a deposit it no longer holds (the erosion depth overstates there); K7 keeps one more f64 window per tile in flight and returns `tile x tile` f32; its heights and stored change do not depend on it (the GEN-160 digests hold); GEN-111's definition stays the legacy chain's;
- the deposit code is GEN-111's `round(12 sqrt(m))`, 0 to 451.56 m, on the local grid;
- the drainage area code is `round(6 (log2(area in m2) - 10))` clamped to 0..255, of the area of the regional routing on the filled surface as the one weighted route returns it, the discharge `Q` in m2 of reference runoff that the channels and the lakes were made from (GEN-129; readers read discharge), one byte a regional cell; 0 is 1,024 m2 or less, a step is a sixth of an octave, and the floor is a format constant for any body (Earth's smallest regional cell is about 2^19 m2, code 56); it replaces GEN-110's code for the new chain;
- the moisture code is `round(255 runoff / 3,000 mm a year)` clamped, of the runoff the region's hydrology ran with (the climate's m/s times `generators::runoff::SECONDS_PER_YEAR`), one byte a regional cell; 3,000 mm lies above the runoff at which the hydrology's weight saturates (`WEIGHT_MAX` x `RUNOFF_REF_MM`, 2,400 mm), and a wetter cell reads 255;
- the codes are constants of the format (`TILE_CHANNELS_VERSION`) and use `libm`; the planes are the same bytes on any thread count and tile baking order (CON-14, CON-30); the deposit shares K7's tile grid as part of its definition (GEN-182), while the area and moisture planes are functions of the region's window alone and do not depend on the L tiling;
- the erosion depth is not stored: it is STRM-075's `max(0, deposited - (change + pit))` from the deposit plane and the tile's decoded change (kind 13, before the coast fade and before overrides), with no pit where the commit has no fill plane (`erosion_depth_m`); curvature is not stored; lithology is analytic at tile pack.

#### Scenario: The codes
- **WHEN** an area, a runoff or a depth is coded and decoded
- **THEN** the codes are monotone, an octave of area is six steps, 3,000 mm a year is 255, a not finite value is 0, and the round trip is within half a step
