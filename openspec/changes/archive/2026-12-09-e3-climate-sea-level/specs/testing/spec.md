## MODIFIED Requirements

### Requirement: TEST-213 The material bench is tested at tier A and tier C
Tier-A tests of `materialbench.rs` SHALL cover the bench's field (REND-073): purity, the bound of `max_abs_height_m`, flatness far from every feature, no channel seam at the antimeridian, the shapes of pad, cone, ridge, ramp and rough ramp, sound and monotone height bounds, the plan depth and level steps of every committed pose, and the poses file's parse and refusals. The twin of the shader's per-level reads SHALL be exact at tile texels, the smooth ramp SHALL show no level seam and the rough ramp SHALL show it (the baseline of the open seam, SPIKE-157). A tier-C test SHALL run the scene on the software adapter and read its outputs, the level masks included.

Verify: A, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1), owner 2026-12-07 (P1, P4), REND-073, TEST-050, SPIKE-157
Detail:
- tier A, pure functions: `MaterialBench::height_m`, `channels_at`, `bounds_m` (the `HeightField` bounds), `read_poses`, `level_steps` and the CPU plan of a pose (`plan_of_pose`, the same function the scene draws); no GPU;
- the field is pure and deterministic, within `max_abs_height_m`, has every channel present, is exactly the plain farther than 100 km from every feature, and has no channel seam at the antimeridian;
- the pad is flat inside its radius, the cone has a constant slope within 1 % between 1.2 and 2.8 km, the ridge is symmetric across the face edge and spans two faces;
- the snowline check reads the climate formula of the field (`climate_from_elevation` over its own heights, GEN-021; the block's sea-level temperature less the fragment's lapse gives the same, GEN-220), not a constant: the foot is above the snow band's upper edge (-1 C of `AlbedoParams::EARTH`), the top below its lower edge (-8 C), at least 10 of 401 points of the ramp are inside the band, and the temperature over the ramp's tile (the block less the lapse of the field's height at each texel) spans more than 5 C;
- the rough ramp's waves are at most `ROUGH_MAX_M`, reach at least 0.4 of it and have a root mean square slope between 0.05 and 0.4, and `lod-step` has none (exactly half way up at its anchor);
- the bounds: 150 random caps on and beside each of the five features, 40 points of each inside its bounds, and an inner cap inside the bounds of the outer within `MONOTONE_SLACK_M`;
- the plan's depth of each committed pose is tested at tier A (owner's P4: a defect found in a picture first gets a lower-tier test);
- the committed poses file parses, names only features of the bench and each feature at least once; `level_mask` is read as true, false or absent and refused otherwise;
- the twin (`tile_reads`) is the normal and the climate the shader reads from the compact tile of one level at a world point (REND-068, GEN-021), in f64 over the stored words: at tile texels the normal is within 1e-5 of the stored texel's decode and the climate within 1e-3 C (of the stored word's f16 decode less the lapse of the field's height at the point, GEN-220) and 1e-2 mm of the stored word's f16 decode; its agreement with the picture is the business of the views of REND-075;
- the measure (`lit_8bit`) is the default albedo table (`AlbedoParams::EARTH`) times the cosine of the normal to a sun 30 degrees above the horizon in the east, as 8-bit sRGB, with no exposure, atmosphere or ambient: 2/255 of it measures the seam and is not the picture's value;
- the seam is read at 90 points along a ramp, 22 km either side of its anchor, alternately on its axis and 8 km east of it, as the change of the measure from level L to L+1;
- smooth ramp: under 2/255 at every pair from 9 to 19; 2/255 is the visibility threshold of SPIKE-157 and of the sprint's gate, and a smooth surface has one normal at every scale;
- rough ramp: over 2/255 at a tenth of the points or more at the pairs 12-13, 13-14 and 14-15, whose spacings (76, 38 and 19 m) leave waves of the ramp's 16 m to 2 km between what a level resolves (twice its spacing) and what the next resolves; SPIKE-157 counts boundary pixel pairs over 2/255 above the local gradient (20 to 39 % in its pictures), a different statistic of the same effect;
- the rough bar is the baseline of the open seam: the change that fixes the seam amends this requirement so that the rough ramp shows none over 2/255;
- tier C (`gpu_bench.rs`, the software adapter, 160 x 90, no shadow march): a PNG of the size per pose, a level mask of the same size per pose when the file asks (`level_mask`) that holds at least 3 colours on `ramp` and is not the lit picture, a `bench.txt` row per pose with its columns, a non-empty `nodes-<pose>.txt`, and the refusal of a pose with no `feature`; it needs no store;
- the mask is drawn after the lit frame is read, so the lit picture is the same with and without it;
- a defect of the bench found by a picture first gets a tier-A test of the field before its fix (owner's P4).

#### Scenario: The field
- **WHEN** the field is read at the same directions twice, and along the ramp
- **THEN** the values are equal bit for bit, and the ramp passes the snowline

#### Scenario: The level seam
- **WHEN** the lit measure of points along `lod-step` and `lod-step-rough` is read at neighbouring levels
- **THEN** the smooth ramp changes by under 2/255 and the rough ramp by over 2/255 at a tenth of its points at levels 12 to 15

#### Scenario: The scene
- **WHEN** the scene runs on the software adapter with a poses file of one pose per feature
- **THEN** the files named in REND-073 exist and `bench.txt` has one row per pose

## ADDED Requirements

### Requirement: TEST-220 The climate at sea level is tested on the CPU and against the shader
The sea-level climate block and the lapse of GEN-220 SHALL be tested at tier A on the CPU and at tier B against the shader's own code.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E3, order #217), GEN-220, GEN-021, TEST-214, REND-074
Detail:
- tier A (`generators/tests/climate`): the texels of a field with no bake do not change with the field's heights; over a lattice with a known elevation and temperature the block is the reader's value of `T + LAPSE * max(e, 0) / 1000` at the 81 positions; with a relief scale every lattice node's converted temperature less the lapse of its scaled elevation is the bake's own temperature (GEN-033: a relief scale moves no climate), and a gathered read of a scaled source equals the direct one; the G-RT fixture lattice converts to the coarse node's temperature at sea level inside its cell, whatever the exact elevation (`fixturebase`); `global::temperature_c(seed, d, h)` equals `temperature_c(seed, d, 0) - lapse_c(h)` to 1e-9 over random seeds, directions and heights from -4,000 to 9,000 m; the known answers of the content hashes and of the version word are re-recorded under `CLIMATE_VERSION` 2;
- tier A (the knee fixture, `materialbench`): on a coast from which the ground rises 1 : 1 to 300 m (its height crosses 100 to 300 m over 200 m of ground), for the level pairs 8-9 to 16-17, the iso-line of five temperatures (at 120 to 280 m of ground) found from `sample_at` over each level's tile moves by less than 5 m per pair; the same search over the pre-change construction (the temperature texels made with the height) moves by more than 50 m at least once, so the bound is not vacuous;
- tier A: the coupled lens's texels plus the lapse of the lens's height equal the lens colour;
- tier B (compute entry `probe_climate` of `ground_probe`): the shader's `tile_climate` over a slot whose climate block holds random f16 words, at texel centres and between them and at heights from -100 to 9,000 m, is within 0.01 K of the twin (the block's bilinear read in f64 less `lapse_c`), and its precipitation within 0.01 mm (at a texel's centre exactly the texel's decode); the bounds are declared in the test's header before the cases;
- a golden candidate of the temperature view or the lit views is a declared change of GEN-220 and goes through `golden-review`.

#### Scenario: The oracle of the lapse
- **WHEN** the shader's climate is read at a texel centre, between texels and at heights from below the datum to 9,000 m
- **THEN** its temperature is within 0.01 K of the twin's and its precipitation within 0.01 mm
