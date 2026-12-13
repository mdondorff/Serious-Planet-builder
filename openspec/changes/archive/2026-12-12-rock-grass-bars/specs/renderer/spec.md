## ADDED Requirements

### Requirement: REND-081 The ground's rock and grass pattern keeps its proportions
The largest stretch of any projection the ground's rock and grass method uses with a weight over 0.05 (`1 / |n . e|` for a planar map; the ratio of the singular values of the map's Jacobian on the tangent plane in general) SHALL be at most the bar at every place on the planet: (a) at most 1.25 on slopes of 0 to 30 degrees; (b) on slopes of 0 to 90 degrees, at most 1.75 for the worst active plane and at most 1.50 for the weight-averaged mean.

Verify: A, B
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: REND-081 split into (a) and (b)); SPIKE-159 (the metric and its control); SPIKE-160 (M2's projection); the lead's IDs (2026-12-09)
Detail:
- the metric: the white-box plane stretch, p99 over 72 azimuths (TEST-227); a black-box structure tensor of the summed pattern does not see a blend's stretch (SPIKE-159's revision) and is a second column only;
- tiers: A the method's twin (TEST-227), B the WGSL map against the twin;
- results:

  | Method | (a) 0-30 deg | (b) worst / mean | Source |
  |---|---|---|---|
  | before the ground textures | 1.04 to 1.92; 1.73 flat at a cube diagonal | 1.92 | SPIKE-159 |
  | M2 (the product's) | 1.00 to 1.155 | 1.574 / 1.448 | SPIKE-160; S-GroundTex-4 E3 no worse |

#### Scenario: A cube diagonal
- **WHEN** the pattern is measured on flat ground at a cube diagonal, where three face planes meet
- **THEN** the largest active stretch is at most 1.25

### Requirement: REND-082 The ground's pattern does not repeat
No secondary autocorrelation peak of the ground pattern's luminance on flat ground SHALL exceed 0.15, at near range (64 m, 12.5 cm pitch) and at aerial range (2 km, 4 m pitch).

Verify: A, C
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: as proposed); SPIKE-159; SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- the metric: the highest autocorrelation outside the central lobe (FFT); the controls, a set tiled at 4 m and at 32 m, read 0.87 to 0.997;
- tiers: A the twin, C the bench's top-down pose (REND-073), the same statistic on the picture;
- results:

  | Method | Near | Aerial | Source |
  |---|---|---|---|
  | before the ground textures | 0.060 to 0.104 | 0.045 | SPIKE-159 |
  | M2 (the product's) | 0.009 to 0.020 | 0.008 to 0.009 | SPIKE-160 |
  | M2 after the cost ladder | 0.009 to 0.018 | - | S-GroundTex-4 E3 |
  | M1 (dropped) | 0.22 to 0.47 | 0.33 to 0.62 | SPIKE-160 |

#### Scenario: A tiled control
- **WHEN** the metric runs on a set tiled at 4 m
- **THEN** it reads over 0.15, so the metric separates (TEST-227)

### Requirement: REND-083 The rock/grass edge is a narrow, ragged band
Where the rock weight crosses 0.5 with the slope, the boundary SHALL (a) lie within a slope band of 3 to 8 degrees from 10 % to 90 % rock, (b) wander laterally by at least 2 m at correlation lengths of 4 to 40 m, and (c) change luminance within at most 1 m.

Verify: A, C
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: (b) with islands of 1 to 2 m reported, (c) measured in O5); SPIKE-159; SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- tiers: A the material function's point query, C the bench's cone pose (REND-073);
- islands under 1 m and under 2 m across are counted and reported with (b), not gated (D2);
- (c) is measured in ground-textures O5 (S-GroundTex-5 E4's ramp, parked 2026-12-11);
- results:

  | Part | Before the ground textures | M2 | Note |
  |---|---|---|---|
  | (a) | 12.6 deg at patch 0, 5.9 deg at 0.5 | 12.6 deg | the material table's band, not the method's |
  | (b) | 0 m at patch 0 (a straight contour) | 14.3 m excursion, 11.8 m correlation; islands: 0 under 1 m, 2 of 4 under 2 m | the shared break-up (GEN-222) |
  | (c) | 75 m | not measured | O5 |

#### Scenario: The slope band
- **WHEN** the rock weight is read along a slope ramp
- **THEN** its rise from 10 % to 90 % spans 3 to 8 degrees

### Requirement: REND-084 A crest shows no frame flip
Across a crest of flanks of 30 to 80 degrees, the lit pattern's boundary pairs at a 2 mm pitch SHALL stay within the flanks' own statistic: the crest zone's maximum at most 1.2 times the flanks' maximum and its share at most the flanks' share plus 1 point; the contrast at the crest SHALL be at least 0.85 of the flanks'.

Verify: A, C
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: as proposed); SPIKE-159 (the 2 mm pitch after the control); SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- tiers: A the twin, C the bench's ridge pose;
- the control: a hard frame switch reads a maximum of 47 to 103 where the dominant plane changes;
- results:

  | Method | Maximum over 1.2 x the flanks | Contrast under 0.85 | Source |
  |---|---|---|---|
  | before the ground textures | none | none | SPIKE-159 |
  | M2 | 7 of 36 cases | 4 of 36 | SPIKE-160 |
  | M2 after the cost ladder | 5 of 24 (3 before) | - | S-GroundTex-4 E3; the lead accepted it 2026-12-10 |

#### Scenario: A 45-degree crest
- **WHEN** the pattern is lit across a crest of 45-degree flanks
- **THEN** the zone's maximum is at most 1.2 times the flanks' and its contrast at least 0.85 of theirs

### Requirement: REND-085 A bedded rock keeps its layers level
A material declared bedded SHALL keep its layers level on faces of 45 to 90 degrees at every azimuth: a coherence of at least 0.4 and an angle of the dominant gradient to the dip of at most 5 degrees at p95.

Verify: A
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: as proposed); SPIKE-159; SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- tier A, the twin, 12 azimuths; a material not declared bedded is exempt;
- the control: a bedded synthetic set reads a coherence of 0.48 to 0.82 and an angle p95 of 0.7 to 5.1 degrees;
- results:

  | Set | Coherence | Angle | Verdict |
  |---|---|---|---|
  | Rock030 (the library's rock) | 0.07 to 0.49 | random | not bedded: the bar is not testable on the library |

#### Scenario: A bedded set on a cliff
- **WHEN** a material declared bedded is drawn on a 70-degree face at 12 azimuths
- **THEN** its coherence is at least 0.4 and its angle p95 at most 5 degrees

### Requirement: REND-086 The ground's pattern is continuous across faces and levels
The ground pattern at a world point SHALL be the same from the tiles of the two faces at a cube edge and from the tiles of neighbouring levels: the twin within 1e-9 of its range, the WGSL within its compute-entry bound (REND-076).

Verify: A, B
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: as proposed); SPIKE-159; SPIKE-160 (E5-O5); the lead's IDs (2026-12-09)
Detail:
- the metric: `|P_A - P_B|` from the tiles of two faces and of two levels (13/14, 16/17); the f32 part is TEST-217's;
- results:

  | Method | Twin | Pairs over 2/255 at a cube edge | Inside | Source |
  |---|---|---|---|---|
  | before the ground textures | 0 | - | - | SPIKE-159 |
  | M2, after the edge cross-fade | - | 1.2 to 3.0 % | 0.8 to 2.5 % | SPIKE-160; E5-O5 passes on WARP and RTX |

#### Scenario: A cube edge
- **WHEN** a world point on a cube edge is read from the tiles of both faces
- **THEN** the twin's two values agree within 1e-9 of its range

### Requirement: REND-087 The ground's mean luminance does not drift with distance
The mean lit luminance of a ground patch per material SHALL drift by at most 2 % as the footprint grows from 2 mm to 100 m, at a 1 km patch (40 cells of the 24 m octave).

Verify: A, C
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: as proposed); the lead 2026-12-09 (the 1 km patch); owner 2026-12-11 (AO out of g: REND-090); SPIKE-159; SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- tiers: A the twin (slope 30 degrees, 30,000 points, noise about 0.3 %), C the bench's altitude series;
- results:

  | Set | Before the ground textures | M2 (SPIKE-160) | M2, normal maps' mean tilt removed (S-GroundTex-4 E3) | The decoded pack (REND-090) |
  |---|---|---|---|---|
  | rock | -6.6 % (the cracks) | +2.01 % | +1.94 % | passes every set (AO out of g) |
  | grass, scree, soil | +0.7 to +1.4 % | within 1 % | - | passes |

#### Scenario: Rock at 1 km
- **WHEN** the rock's mean lit luminance is measured from a 2 mm to a 100 m footprint over the 1 km patch
- **THEN** it drifts by at most 2 %

### Requirement: REND-088 The ground's rock and grass sampling has a sample and time budget
The rock and grass sampling SHALL take (a) at most 24 texture samples on its worst path and (b) at most 1.0 ms of the method's share, within REND-044's ground shading, at every pose of the ground baseline (REND-077).

Verify: A, C
Status: planned
Source: Owner with Carbon 2026-12-09 (D2 of S-GroundTex-3: as proposed); owner with Carbon 2026-12-10 (D1 of S-GroundTex-4: M2 promoted with (b) not met); SPIKE-159; SPIKE-160; the lead's IDs (2026-12-09)
Detail:
- tiers: A a WGSL count test for (a); C `cargo xtask perf stream ground-baseline` in a perf window for (b);
- results:

  | Part | M2 | Source |
  |---|---|---|
  | (a) | 24 on the worst path; 48 in the cube-edge band (about 1e-6 of the surface) | SPIKE-160 |
  | (b) | 2.52 to 5.98 ms over the function-off frame at the 13 baseline poses (RTX, 1440p) | S-GroundTex-4 E3, 2026-12-10 |
- D1 (owner, 2026-12-10) promoted M2 with (b) not met; the ground shading's whole cost is bounded by REND-044 (2.5 ms).

#### Scenario: The worst path
- **WHEN** the WGSL of the method is counted on its worst path outside the cube-edge band
- **THEN** it takes at most 24 texture samples
