## ADDED Requirements

### Requirement: TEST-213 The material bench is tested at tier A and tier C
Tier-A tests of `materialbench.rs` SHALL cover the bench's field (REND-073): it is pure and deterministic, the pad is flat within 2 km of its anchor, the cone has a constant slope between its apex and its foot, the ramp's heights span the snowline of the climate and its climate and channels vary along it, the ridge is symmetric across the face edge, every height is within `max_abs_height_m`, the height bounds are sound and monotone over random caps, the plan of every committed pose reaches level 13 and has level steps, and the committed poses file parses and names only features of the bench. A tier-C test SHALL run the scene on the software adapter and read its outputs.

Verify: A, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1), owner 2026-12-07 (P1, P4), REND-073, TEST-050
Detail:
- tier A, pure functions: `MaterialBench::height_m`, `channels_at`, `bounds_m` (the `HeightField` bounds), `read_poses`, `level_steps` and the CPU plan of a pose (`plan_of_pose`, the same function the scene draws); no GPU;
- the bounds: 600 random caps on and beside the four features, 40 points of each inside its bounds, and an inner cap inside the bounds of the outer within `MONOTONE_SLACK_M`; the plan's depth is the cheapest tier that found the first defect of the bench (the plan stood at level 9 under the default global bound, found in a picture, 2026-12-07; owner's P4);
- the snowline check reads the climate formula of the field (`climate_from_elevation` over its own heights, GEN-021), not a constant: the foot is above the snow band's upper edge (-1 C of `AlbedoParams::EARTH`), the top below its lower edge (-8 C), at least 10 of 401 points of the ramp are inside the band, and the climate block of the ramp's tile spans more than 5 C;
- tier C (`gpu_bench.rs`, the software adapter, 160 x 90, no shadow march): a PNG of the size per pose, a `bench.txt` row per pose with its columns, a non-empty `nodes-<pose>.txt`, and the refusal of a pose with no `feature`; it needs no store;
- a defect of the bench found by a picture first gets a tier-A test of the field before its fix (owner's P4).

#### Scenario: The field
- **WHEN** the field is read at the same directions twice, and along the ramp
- **THEN** the values are equal bit for bit, and the ramp passes the snowline

#### Scenario: The scene
- **WHEN** the scene runs on the software adapter with a poses file of one pose per feature
- **THEN** the files named in REND-073 exist and `bench.txt` has one row per pose

### Requirement: TEST-214 The ground shading's compute-entry oracles run at tier B
Tier-B tests (`oracle_ground_shading.rs`) SHALL run the compute entries of REND-074 on the software adapter and, with `--real`, on the discrete GPU, and compare the weights and the driver and channel reads with their f64 twins under the bounds of REND-074; a failure names the input, the material or the code, the two values and their difference.

Verify: B
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1 PR 2), owner 2026-12-07 (P2, P3), REND-074, REND-025
Detail:
- the bounds are those of REND-074's statement, stated in the test's header before its cases (CON-31: a failing bound is a finding, never loosened to pass);
- the f64 twins: `MaterialParams::weights` (frame), `drivers::tile_drivers_at` and the channel decode (generators);
- a new WGSL function of the ground path adds a compute entry and a case here in the same change (owner's P3).

#### Scenario: The oracles
- **WHEN** `cargo xtask test` runs tier B
- **THEN** the weights and the reads of the compact tile agree with the twins within the bounds, on the software adapter
