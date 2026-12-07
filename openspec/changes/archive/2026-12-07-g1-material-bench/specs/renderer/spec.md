## ADDED Requirements

### Requirement: REND-073 The material bench draws synthetic terrain through the production ground path
`test-render --scene material-bench --poses FILE --out-dir DIR` SHALL draw a synthetic field through the production tile, lit and atmosphere path over the seed-only world, with no store, bake or world file. The field SHALL be a pure function of the direction with four features at fixed places (`pad`, `cone`, `cube-edge`, `lod-step`), a climate block that follows its heights and a driver and channel block that vary across the features; `lod-step` SHALL span the snowline, and the height bounds SHALL be sound and monotone in the cap (LOD-008, LOD-012). Each `[[pose]]` names its `feature`. The run SHALL write one PNG per pose, `bench.txt` and `nodes-<pose>.txt`, and state that it is not a measurement.

Verify: A, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1, order and the `lod-step` span), epic ground-textures O1 (`docs/epics/ground-textures.md`), TEST-050, REND-016, GEN-021
Detail:
- features (`materialbench::FEATURES`, latitude and longitude in degrees): `pad` (20, 10) a flat disc of 2 km radius, 220 m above the plain, skirt 400 m; `cone` (20, 14) 3 km radius, 1,500 m, constant slope, rounded apex of 150 m; `cube-edge` (0, 45) a ridge of 500 m and 700 m width along the plane x = y, across the edge of faces 0 and 1; `lod-step` (35, 100) a ramp of 4,800 m over 40 km to the north, 30 km across; the plain is 80 m;
- the field is a `HeightField` with its own implementation id, `VERSION` and channel identity (a change of its output raises `VERSION`); its climate is `height_climate` of the heights (GEN-021), so the ramp crosses the snowline; its channels (soil, drainage area, fill, erosion) are periodic in the east and north distance, with whole periods round the circumference (no seam at the antimeridian), every sample present;
- the field is the plain, exactly, farther than 100 km from every feature (the ramp's plateau fades out between 50 and 70 km of its anchor);
- the height bounds are the sum of each feature's bounds from the distances of the cap to the feature (every term is monotone in the distance it reads);
- the plan of every committed pose reaches level 13 or finer: a cell of the finest tile near the eye is under the 6 px tolerance at 1440p for an eye from 1.8 m to 9 km;
- every committed pose's plan has level steps;
- the poses file is `capture-stills` (TEST-050) with the key `feature`, which anchors the pose in place of `[place]`; a pose without it, an unknown feature or a repeated pose name is refused with the list of valid names; `[look]` of the file is the look override of the run (ground detail is off unless the file turns it on);
- `bench.txt` per pose: feature, size, eye latitude and longitude, eye height, heading, pitch, sun hour, node count, minimum and maximum level, number of level steps (a fine tile with a coarser neighbour across an edge);
- the world is `WorldTerrain::of_options`: it names the sea and the body and holds no bake; the plan's field is the bench; ground detail (LOOK-009) is the production shader's;
- not a measurement: no gate, no timestamps, no log; out of scope: the editor's look reload, the compute-entry oracles (REND-074).

#### Scenario: A pose on the lod-step
- **WHEN** the scene runs with a poses file whose pose names `lod-step`
- **THEN** one PNG of the pose's size, a `bench.txt` row and a `nodes-<pose>.txt` of the plan's nodes are written, and the field's heights along the ramp pass the snowline

#### Scenario: A pose with no feature
- **WHEN** a `[[pose]]` has no `feature` or an unknown one
- **THEN** the run refuses the file and names the features that exist

### Requirement: REND-074 The ground shading's functions run from compute entries and agree with their f64 twins
The terrain shader's `material_weights` and the compact tile's driver and channel reads (`tile_drivers`, `tile_channels`) SHALL be callable from a compute entry of the product module and, on the software adapter and the discrete GPU, SHALL agree with their f64 twins within these bounds, declared before the oracle: the six material weights within 1e-5 absolute of `MaterialParams::weights` over the same f32 words, their sum 1 within 1e-5 or all 0; a driver or channel value within 1e-6 of its full scale (soil 8 m, moisture and insolation 1, fill and erosion 64 m) of `tile_drivers_at` and the channel decode, at every code from 0 to 255 and at bilinear positions.

Verify: B
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1 order: driver decode exact to GEN-074's codes, material weights within a tolerance the spec delta sets before the test), owner 2026-12-07 (individually testable, P1 to P3), REND-025, GEN-074, GEN-126, LOOK-008
Detail:
- bound for the weights: a response is `s s (3 - 2 s)` of an f32 quotient, each factor within 4e-7 of the f64 value; at most 10 factors multiply (about 4e-6) and the sum divides (up to about 8e-6 in all): 1e-5 absolute covers that worst case; the twin reads the f32 words of the table (`MaterialParams::as_f32`) and the inputs as f32, so only the arithmetic differs;
- bound for the reads: a code decodes as `f32(code) / 255` (soil: squared and times 8; the channels: squared and times 64), then a bilinear mix of four texels and a blend with the neutral value: a few f32 ulps of the full scale, which 1e-6 of it covers; one step of a linear code is 4e-3 of the full scale and of a square-root code at least 1.5e-5 (code 0), so a wrong code or a missed bit is over 15 times the bound;
- no case is excluded from the comparison of the weights: a product that underflows in f32 where the twin's does not is a fault of the shader;
- the probe layout: the module of `compact_terrain_shader(32)` plus compute entries, the Globals uniform (binding 0) for the table, one block slot and one tile reference (groups 1 and 2) for the reads; the entries call the shader's own functions, never a copy;
- cases: the weights over random inputs of every input's range, over inputs on a curve's `lo` and `hi`, and, for a table with no interval (every pair equal), every weight exactly 0; the drivers over all 256 codes of each channel at a texel's centre and over bilinear positions of a 9 x 9 block whose words the test draws;
- not tested here: `ground_detail` (it needs a pixel footprint; its function oracle is a later requirement), the endpoint views, any picture.

#### Scenario: The weights
- **WHEN** a compute entry calls `material_weights` over random inputs and the f64 twin is evaluated over the same f32 words
- **THEN** every weight differs by at most 1e-5 and the weights sum to 1 within 1e-5, or are all 0

#### Scenario: The driver decode
- **WHEN** a compute entry reads a 9 x 9 block of driver words at every code and at bilinear positions
- **THEN** the values are within 1e-6 of their full scale of `tile_drivers_at`, and the channel values of a bilinear mix of `decode_depth` (the mix is the test's own twin)
