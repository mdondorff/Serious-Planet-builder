## MODIFIED Requirements

### Requirement: REND-027 Climate and slope reach the fragment stage
The tile's climate field (GEN-021) SHALL reach the fragment stage: the fragment stage reads the 9 x 9 texture from the climate block of the tile's slot (GEN-025; the tile reference and the block are visible to the fragment stage) and interpolates it bilinearly at the fragment's tile coordinates. The node record (208 bytes) SHALL carry the unit up vector of the tile origin and the inverse of its distance from the planet centre, decided in f64 and rounded once; the fragment stage SHALL form up as `normalize(up0 + local x inv_r)` from the tile-local position, so no planet-radius value reaches the stage (CON-11 v1.4). Class and bound of each attribute (ADR 0035): the stored climate texture is a **field** (GEN-021: the GPU decode is exact); the climate at a fragment is presentation data, the bilinear interpolation of the stored texels (the temperature at sea level, less the lapse of the fragment's own height, GEN-220) (the climate views agree with the colour of the analytic climate at the point under each pixel with a mean error of at most 0.02 on the orbit view and 0.005 on the 20 km view (at most 3 % of pixels, the limb, more than 0.1 off)); the up vector is presentation data within 5e-7 rad of the exact radial direction at every tile-local offset up to 1 km from the origin of a tile at 8,848 m or at -11,000 m, anywhere on the planet; temporal stability at 1 m (CON-11): the slope input changes by at most 3e-7 between fragments 1 mm apart at the worst case (a finest-level tile far from the origin), the albedo selected from it by at most 1/255, two tiles that cover one point agree about up within 5e-7 rad, and the shading depends only on tile-local quantities, never on the camera; the albedo, the radiance, the sun direction (f32, 6e-8) and the water level (f32) are presentation data with the bounds of REND-025 and LOOK-003.

Verify: B, C
Status: active
Source: ADR 0039 points 2 and 3, ADR 0035, ADR 0043, ADR 0033 point 4, CON-11, CON-14, REND-016, GEN-025, ADR 0062

#### Scenario: Up vector
- **WHEN** 1,584 tile origins and offsets, anywhere on the planet and at 8,848 m, -11,000 m and sea level, are evaluated by the shader's `up_at` and compared with the exact radial direction
- **THEN** every angle is at most 5e-7 rad (measured 1.4e-7) and every vector is a unit vector

#### Scenario: Stability at 1 m
- **WHEN** 1,001 fragments 1 mm apart along three axes of a tile at 8,848 m are evaluated against a surface at the middle of the soil-to-rock transition
- **THEN** the slope input changes by at most 3e-7 and the albedo by at most 1/255 between neighbours, and two neighbouring tiles agree about up at one point within 5e-7 rad

#### Scenario: Climate views
- **WHEN** the temperature and precipitation views of the orbit and the 20 km view are drawn
- **THEN** their colours are the colours of the world's climate at the point under each pixel within the bounds above

#### Scenario: Formats
- **WHEN** every view is drawn with the tiles in different slots of the pool (the only tile format since ADR 0062 leaves no second format to compare)
- **THEN** the pictures are identical, so the shading does not depend on where a tile sits

### Requirement: REND-073 The material bench draws synthetic terrain through the production ground path
`test-render --scene material-bench --poses FILE --out-dir DIR` SHALL draw a synthetic field through the production tile, lit and atmosphere path over the seed-only world, with no store, bake or world file. The field SHALL be a pure function of the direction with five features at fixed places (`pad`, `cone`, `cube-edge`, `lod-step`, and `lod-step-rough`, the ramp with relief down to 16 m), a climate block at sea level (GEN-220) and driver and channel blocks that vary across the features; `lod-step` SHALL span the snowline; the height bounds SHALL be sound and monotone (LOD-008, LOD-012). Each `[[pose]]` names its `feature`. The run SHALL write one PNG per pose, `bench.txt`, `nodes-<pose>.txt` and, when the poses file asks, `<pose>-levels.png` (the plan's level colours).

Verify: A, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1, order and the `lod-step` span), epic ground-textures O1 (`docs/epics/ground-textures.md`), TEST-050, REND-016, GEN-021
Detail:
- features (`materialbench::FEATURES`, latitude and longitude in degrees): `pad` (20, 10) a flat disc of 2 km radius, 220 m above the plain, skirt 400 m; `cone` (20, 14) 3 km radius, 1,500 m, constant slope, rounded apex of 150 m; `cube-edge` (0, 45) a ridge of 500 m and 700 m width along the plane x = y, across the edge of faces 0 and 1; `lod-step` (35, 100) a ramp of 4,800 m over 40 km to the north, 30 km across; `lod-step-rough` (35, 130) the same ramp plus 8 directional waves of 2,000 m wavelength halving to 16 m, amplitude 1.2 % of the wavelength, under the ramp's windows (SPIKE-157); the plain is 80 m;
- the field is a `HeightField` with its own implementation id, `VERSION` and channel identity (a change of its output raises `VERSION`); its climate is `height_climate` (the block at sea level, GEN-021, GEN-220), and the fragment's lapse with the field's heights makes the ramp cross the snowline; its channels (soil, drainage area, fill, erosion) are periodic in the east and north distance, with whole periods round the circumference (no seam at the antimeridian), every sample present;
- the field is the plain, exactly, farther than 100 km from every feature (the ramp's plateau fades out between 50 and 70 km of its anchor);
- the height bounds are the sum of each feature's bounds from the distances of the cap to the feature (every term is monotone in the distance it reads);
- the plan of every committed pose reaches level 13 or finer: a cell of the finest tile near the eye is under the 6 px tolerance at 1440p for an eye from 1.8 m to 9 km;
- every committed pose's plan has level steps;
- the top-level key `level_mask = true` of the poses file writes `<pose>-levels.png` for each pose: the same plan drawn on the debug path with the colour of each node's level, for the seam statistic of SPIKE-157;
- the poses file is `capture-stills` (TEST-050) with the key `feature`, which anchors the pose in place of `[place]`; a pose without it, an unknown feature or a repeated pose name is refused with the list of valid names; `[look]` of the file is the look override of the run (ground detail is off unless the file turns it on);
- `bench.txt` per pose: feature, size, eye latitude and longitude, eye height, heading, pitch, sun hour, node count, minimum and maximum level, number of level steps (a fine tile with a coarser neighbour across an edge);
- the world is `WorldTerrain::of_options`: it names the sea and the body and holds no bake; the plan's field is the bench; ground detail (LOOK-009) is the production shader's;
- not a measurement: the run says so and has no gate, no timestamps and no log; out of scope: the editor's look reload, the compute-entry oracles (REND-074).

#### Scenario: A pose on the lod-step
- **WHEN** the scene runs with a poses file whose pose names `lod-step`
- **THEN** one PNG of the pose's size, a `bench.txt` row and a `nodes-<pose>.txt` of the plan's nodes are written, and the field's heights along the ramp pass the snowline

#### Scenario: A pose with no feature
- **WHEN** a `[[pose]]` has no `feature` or an unknown one
- **THEN** the run refuses the file and names the features that exist
