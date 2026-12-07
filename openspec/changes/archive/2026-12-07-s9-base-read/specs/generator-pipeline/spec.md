## ADDED Requirements

### Requirement: GEN-215 The base keeps its land above the sea without a flat floor, and its C1 read does not overshoot at a step
A land point of the class source under a negative hill band SHALL stand at `land_elevation(e0, band)`: the band untouched within a knee of the room the base leaves it, bent beyond it, never below `MIN_LAND_M + 0.1 (e0 - MIN_LAND_M)`, strictly increasing in the band, so that a valley floor follows the base and is no flat floor of `MIN_LAND_M`. `read_elevation_c1` SHALL take capped tangents at a node on a step or an extremum at or under 400 m, so that its read beside a drop to a flat floor undershoots the floor by a small share of the drop (0.2 m on the probe box) and stays above the sea where the floor is above it.

Verify: A
Status: active
Source: Owner 2026-12-06 (S-Erosion-9 D1: a smooth floor, no flat 1.0 m shelf; GEN-022 as is), lead 2026-12-06 (E1: a tangent cap, not a clamp), SPIKE-154 section 2, spikes' census section 5 (the 52 alpine pits are the read's overshoot), GEN-098, GEN-107, GEN-188
Detail:
- the floor: the room is `LAND_FLOOR_SHARE (0.9) (e0 - MIN_LAND_M)`, the knee `LAND_FLOOR_KNEE (0.85)` of it; beyond the knee the depth is `knee + width x / (1 + x)` with `width = room - knee` and `x = (depth - knee) / width` (C1 at the knee, never above the depth it had, and strictly increasing in the reals; in the f64 for bands 2 m apart down to about -1,670 m and a base of 5 m or more, tested at 450, 50 and 5 m); a base at or under `MIN_LAND_M` and a band not negative read as before; `CLASS_SOURCE_VERSION` 10 (the class store is another key);
- the cap: a node's Catmull-Rom tangent is kept within `TANGENT_KNEE` (2) times the smaller adjacent difference on a monotone passage and within `EXTREMUM_KNEE` (0.25) times it at an extremum or beside a flat node, and beyond that bent smoothly to `TANGENT_LIMIT` (3) and `EXTREMUM_LIMIT` (0.5) times it; a flat neighbour gives tangent 0; the cap acts in full at nodes at or under `EARTH_C1_CAP_FULL_BELOW_M` (100 m above the datum) and fades by a smoothstep to nothing at `EARTH_C1_CAP_NONE_ABOVE_M` (400 m), so a mountain read is today's; the cap acts wherever a tangent exceeds the knee of the smaller adjacent difference (adjacent differences of one sign that differ by more than a factor of 3, an extremum whose larger difference is over 1.5 times the smaller, a node beside a flat one), sea floor included, so goldens of low ground move; the two heights are Earth values (ADR 0108: the proposal's table);
- an interval whose two tangents are uncapped reads as the Catmull-Rom weights always gave it, bit for bit; one with a capped tangent is the Hermite cubic with the capped tangents; the read is C1 across lattice lines, to within the rounding of the weights (both intervals of a node use its one tangent; about 1 micrometre beside a capped node, where a weight rounds to zero a hair before the line), a lattice point is its own sample, and inside a cell the slope of the column pass can jump where the cap changes regime (the smaller adjacent difference, the monotone and extremum limits and the height fade are not smooth in the row values), which is measured and not bounded; `READER_C1_VERSION` 2;
- `tight_c1_range` takes the value from the same blend (`blend_stencil`) and keeps the slope slack of GEN-107, derived for the linear blend: for the capped blend it is not proven but checked (TEST-205's bounds test over a capped lattice at the datum, in the fade and above it, and a randomized search of the numerics review found no read outside it); the overshoot of the capped blend over the range of its sixteen samples is checked, not derived, against `C1_OVERSHOOT` (the foot test and the bounds test of TEST-205);
- measured (a probe example, not in the repository) on the alpine box of the S-Erosion-7 bench, 9.4 M reads of the 101.8 m cells, seed 14, 2026-12-07: the old blend on the old lattice reads 7,824 cells at or under 0 m (lowest -16.8 m) and 30,463 at 0.9 to 1.1 m; the cap alone takes the first to 0 (lowest +0.825 m, so the undershoot of the 1.0 m floor is 0.175 m) and moves 5.7 % of the reads by more than 0.1 m, 0.65 % by more than 1 m; with the floor the old blend's lowest read on the new lattice is already +1.009 m (the flat floor was the step: the floor alone removes the pits) and the cap guards the steps the floor leaves; the shipped read moves 5.5 % of the reads by more than 0.1 m and 0.52 % by more than 1 m against the old blend. The guarantee against a read at or under 0 is empirical: the bench's count of land cells at or under 0 m is the gate.

#### Scenario: The foot of a drop
- **WHEN** a lattice falls through nodes of 232.2 m and 2.2 m to a floor of exactly 1.0 m and is read on a fine grid
- **THEN** on this fixture the read never goes under 1.0 m (today's Catmull-Rom reads -16 m), has no step and no kink across a lattice line, and overshoots the range of its sixteen samples less than the Catmull-Rom does at the foot

#### Scenario: A valley floor
- **WHEN** a land point of base 450 m has bands of 0 to -2,000 m
- **THEN** its elevation falls with the band, to the last bit of the f64 (never equal for two bands down to -1,670 m), stays above 45 m, and a base of 650 m stands at least 15 m higher: the floor follows the base

## MODIFIED Requirements

### Requirement: GEN-098 The hill band follows the class
The hill band SHALL keep GEN-064's three octaves, weights, warped direction and coast ramp, and SHALL take the amplitude `30 + 145 smoothstep(1, 5, k) + 650 smoothstep(5, 7.5, k)` m from the untapered blended `k` (GEN-097) instead of the range zone's mountain strength. `HILL_BAND_MAX_M` SHALL become 825 m.

Verify: A
Status: active
Source: ADR 0089 decision 6, ADR 0088/0089 accepted 2026-11-01; SPIKE-80 (the hill landforms fail criterion 1 without the band), SPIKE-82

Detail: Where the class is mountains or high mountains the band SHALL be x4.5 as high (the factor is blended by the two classes' weight), its noise a ridged multifractal of five octaves (16, 8, 4, 2 and 1 km, each octave weighted by the previous one's ridge so that the ridges stay connected) in place of the three octaves, blended by the same weight, and centred (0.45 of the unit noise, its mean, is subtracted, so that the larger band does not lift the median elevation); land SHALL stay above the sea level where the base is (the shore of the continent stage is kept), not on a flat floor of 1 m (GEN-215: `land_elevation`, `CLASS_SOURCE_VERSION` 10). A cap's bounds SHALL carry the band's per-octave noise bounds at the cap: for the hill octaves as before (`HILL_BAND_MAX_M`), and where the mountain weights are not 0 the ridged octaves' bound in `[0, 1]` and the factor 4.5 (the band's maximum is `0.55 * 4.5 * 825` m, about 2.0 km, and its minimum `-0.45 * 4.5 * 825` m before the land floor), all inside the clamp of 9000 m. The curve and the factors are start values (SPIKE-80; SPIKE-101, SPIKE-102 run a: x4.5 ridged centred reaches 0.79 of Everest's 3 km relief on the base); R7 tunes them. `CLASS_SOURCE_VERSION` SHALL become 6.

#### Scenario: Band by class
- **WHEN** the band is evaluated at the same direction with `k` 1, 5 and 7.5
- **THEN** its amplitude is 30, 175 and 825 m, and its value lies in the bounds of every cap that holds the direction

#### Scenario: The mountain band
- **WHEN** the band is evaluated at 500 or more land points whose mountain and high-mountain weights sum to over 0.99
- **THEN** its value lies in `[-0.45, 0.55]` of `4.5` times the amplitude of GEN-098's curve, and its mean is within 0.05 of that amplitude of 0

### Requirement: GEN-107 C1 read of the bake and the field cpu-erosion-v2
A reader of directions SHALL give the bake's elevation by a C1 interpolant (`read_elevation_c1`): the separable Catmull-Rom blend (tension 0.5, with the capped tangents of GEN-215 where they act) of the 4 x 4 lattice samples around the position, in `f64` on the stored `f32` elevations, rounded to `f32` once (a ghost node is the neighbour's `f32` read). A lattice point SHALL read as its own stored sample, with the weight-zero nodes not read. Nodes beyond a face edge SHALL be the bilinear read (`read_direction`) of the direction of the extended face coordinates, that is the neighbour face's own samples (the third face's at a cube corner).

Verify: A
Status: active
Source: Owner 2026-11-03 (pyramid blocks), inbox #50, E2b probe, ADR 0027, ADR 0028

Detail: The read SHALL be a pure function of the direction, so a point on a face edge or at a cube corner reads the same bits whichever adjacent face's coordinates it was given in, on any thread count and in any batch. Across a cell edge inside a face the slope SHALL be continuous (its jump far below the bilinear read's); across a face edge the jump SHALL be reduced, not removed. The reader's version (`READER_C1_VERSION`) and known answers SHALL be pinned. The blend takes capped tangents at steps near the datum (GEN-215, `READER_C1_VERSION` 2).

The field `cpu-erosion-v2` (`HeightFieldKind::ErodedC1`, selected by `world.height_field`) SHALL be the eroded field of GEN-017 with its base read by `read_elevation_c1` (also in the slope stencil), under its own implementation id and version (`EROSION_C1_VERSION`), with a key family apart from `cpu-erosion-v1`, which SHALL stay unchanged. Its `height_bounds` SHALL contain the height of every direction of the cap (also rounded to `f32`): the scanned window SHALL grow by the stencil and the neighbour ghosts, the sample range and the largest lattice step SHALL be taken over every scanned face together, the range widened by 0.28125 of itself on each side (the overshoot of the blend) and the step multiplied by 2.25 in the slope bound. The determinism manifest SHALL list the field's heights at every face's edges and corners.

#### Scenario: Lattice points
- **WHEN** lattice points on faces, edges and corners are read, with a stored -0.0 among them, and a bake of one cell is given
- **THEN** each reads the bits of its stored sample (the sign of a zero kept) and the one-cell bake is refused, naming the resolution

#### Scenario: Slope continuity
- **WHEN** the slope jump across cell edges inside faces and across face edges is measured for the C1 and the bilinear reads
- **THEN** the C1 mean jump inside a face is below 5 % of the bilinear's and across a face edge below 50 %

#### Scenario: Same bits from either face
- **WHEN** points on the 12 edges (including near the corners) and the 8 corners are read from the coordinates of each adjacent face
- **THEN** the directions with equal bits read equal heights, and the others differ by under a millimetre

#### Scenario: Bounds
- **WHEN** random caps, caps on edges and corners, caps in the last cell before a face edge over a lattice whose neighbour face is 7,000 m higher, and caps over a lattice with spikes and steps are bounded
- **THEN** every sampled height, also rounded to f32, lies within the bounds, and the blend's overshoot stays below 0.28125 of the sample range

#### Scenario: Determinism
- **WHEN** heights are read singly, as a gathered batch and on 1, 2, 4 and 7 threads
- **THEN** all bits are equal, and the known answers and the versions are the pinned values
