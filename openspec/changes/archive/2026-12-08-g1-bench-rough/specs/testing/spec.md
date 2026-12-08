## MODIFIED Requirements

### Requirement: TEST-213 The material bench is tested at tier A and tier C
Tier-A tests of `materialbench.rs` SHALL cover the bench's field (REND-073): pure, deterministic, flat far from every feature, no seam of the channels at the antimeridian; pad, cone, ridge and ramp as stated; sound and monotone height bounds; the plan of every committed pose reaches level 13 and has level steps; the poses file parses. The twin of the shader's per-level reads SHALL be exact at tile texels, the smooth ramp SHALL show no level seam, and the rough ramp SHALL show it. A tier-C test SHALL run the scene on the software adapter.

Verify: A, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1), owner 2026-12-07 (P1, P4), REND-073, TEST-050
Detail:
- tier A, pure functions: `MaterialBench::height_m`, `channels_at`, `bounds_m` (the `HeightField` bounds), `read_poses`, `level_steps` and the CPU plan of a pose (`plan_of_pose`, the same function the scene draws); no GPU;
- the bounds: 150 random caps on and beside each of the five features, 40 points of each inside its bounds, and an inner cap inside the bounds of the outer within `MONOTONE_SLACK_M`;
- the plan's depth of each committed pose is tested at tier A (owner's P4: a defect found in a picture first gets a lower-tier test);
- the snowline check reads the climate formula of the field (`climate_from_elevation` over its own heights, GEN-021), not a constant: the foot is above the snow band's upper edge (-1 C of `AlbedoParams::EARTH`), the top below its lower edge (-8 C), at least 10 of 401 points of the ramp are inside the band, and the climate block of the ramp's tile spans more than 5 C;
- the twin (`tile_reads`, `lit_8bit`): the normal and the climate the shader reads from the compact tile of one level at a world point (REND-068, GEN-021), exact at the texels (normal within 1e-5, climate within the f16 decode);
- the level seam (SPIKE-157; bounds declared before the numbers): the lit value of 90 points along a ramp changes from level L to L+1 by under 2/255 at every pair from 9 to 19 on `lod-step` (a smooth surface has one normal at every scale), and by more than 2/255 at a tenth of the points or more at the pairs 12-13, 13-14 and 14-15 on `lod-step-rough` (the pictures of SPIKE-157: 20 to 39 % of the boundary pixel pairs; the twin: 41, 58 and 37 %); this is the baseline the fix of O2 turns round, whose spec makes the rough bar "none over 2/255";
- tier C (`gpu_bench.rs`, the software adapter, 160 x 90, no shadow march): a PNG of the size per pose, a level mask of the same size per pose when the file asks (`level_mask`), a `bench.txt` row per pose with its columns, a non-empty `nodes-<pose>.txt`, and the refusal of a pose with no `feature`; it needs no store;
- a defect of the bench found by a picture first gets a tier-A test of the field before its fix (owner's P4).

#### Scenario: The field
- **WHEN** the field is read at the same directions twice, and along the ramp
- **THEN** the values are equal bit for bit, and the ramp passes the snowline

#### Scenario: The scene
- **WHEN** the scene runs on the software adapter with a poses file of one pose per feature
- **THEN** the files named in REND-073 exist and `bench.txt` has one row per pose
