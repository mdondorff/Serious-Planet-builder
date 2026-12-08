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
- the snowline check reads the climate formula of the field (`climate_from_elevation` over its own heights, GEN-021), not a constant: the foot is above the snow band's upper edge (-1 C of `AlbedoParams::EARTH`), the top below its lower edge (-8 C), at least 10 of 401 points of the ramp are inside the band, and the climate block of the ramp's tile spans more than 5 C;
- the rough ramp's waves are at most `ROUGH_MAX_M`, reach at least 0.4 of it and have a root mean square slope between 0.05 and 0.4, and `lod-step` has none (exactly half way up at its anchor);
- the bounds: 150 random caps on and beside each of the five features, 40 points of each inside its bounds, and an inner cap inside the bounds of the outer within `MONOTONE_SLACK_M`;
- the plan's depth of each committed pose is tested at tier A (owner's P4: a defect found in a picture first gets a lower-tier test);
- the committed poses file parses, names only features of the bench and each feature at least once; `level_mask` is read as true, false or absent and refused otherwise;
- the twin (`tile_reads`) is the normal and the climate the shader reads from the compact tile of one level at a world point (REND-068, GEN-021), in f64 over the stored words: at tile texels the normal is within 1e-5 of the stored texel's decode and the climate within 1e-3 C and 1e-2 mm of the stored word's f16 decode; its agreement with the picture is the business of the views of REND-075;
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
