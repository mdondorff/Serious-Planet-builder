## ADDED Requirements

### Requirement: REND-080 The terrain shader evaluates the surface material function as presentation
When the lit plan turns it on (off by default), the terrain shader SHALL evaluate the surface material function of GEN-221 per fragment as presentation data (ADR 0138 points 10, 11 and 14): over the driver vector of the fragment's own reads, the break-up of GEN-222 from the node's integer anchor, and the body's table and the node's surface-type rule carried by the plan (CON-03). On identical inputs its hash words and octave cells SHALL be the CPU's bit for bit, its break-up within 2e-6 and its weights within 1e-4 (on a table of the ramp width of the Detail). Turned off, no pixel SHALL change, and the product pipelines SHALL hold none of its code.

Verify: A, B, C
Status: active
Source: Lead 2026-12-09 (S-GroundTex-3 E3, order #226; the readings of the gate), ADR 0138 points 8, 10, 11, 13 and 14, ADR 0137, GEN-221, GEN-222, WDEF-021, REND-044, REND-079, LOOK-015, CON-03, CON-11
Detail:
- the driver vector (WDEF-021's channels) from the fragment's reads: `slope_cos` the dot of the normalised `tile_normal(in)` (the morph-blended normal of ADR 0137, never the look's detail normal) with up; `height_m` the fragment's height less the water level; `liquid_depth_m` `max(W - h, 0)` on a node the water plan marks as carrying water, W that node's level (the frame's distinct levels in the table's uniform, 256 slots, a slot per water node in its word; a water node past the slots draws no liquid and is counted in the plan's part (`levels_dropped`, the text line `smatd`) and the stills' and the bench's log), else 0; `temperature_c` and `precipitation_mm` from `tile_climate`; `soil_depth_m`, `moisture` and `insolation` from `tile_drivers`; `fill_depth_m` and `erosion_depth_m` from `tile_channels` (the fragment's one atlas read, REND-079); `breakup` the GPU's own GEN-222;
- the break-up's anchor: per node the cell `floor(32 R d0)` of each axis as an i32 and its fraction, `d0` the direction of the node's origin, from f64 on the CPU, and `rho = R / |origin|`; the fragment's offset in 1/32 m is `32 R (u - u0)`, `u = normalize(up0 + l k)`, formed without a planet-scale value as `R (u - u0) = up0 R (1/|v| - 1) + l rho / |v|` with `R delta = 2 rho (l . up0) + rho k |l|^2` and `R (1/|v| - 1) = -R delta / (s (1 + s))`, `s = sqrt(1 + delta)` (CON-11); the cells and the hash are the CPU's for the same anchor and offset; the offset of a fragment is presentation;
- the break-up bound, declared before the oracle: an octave's position is an integer under `2^s` plus a fraction, one f32 rounding at a magnitude under 1,024 (at most 6.1e-5) before the exact division by `2^s >= 256` (2.4e-7); the weight `3t^2 - 2t^3` has a slope of at most 1.5 (3.6e-7, plus three roundings of values under 1, 1.8e-7); a corner value `hash / 2^32` rounds once (6e-8); the bilinear blend adds four roundings and the corners' and weights' errors (about 1.1e-6 an octave); the octaves' amplitudes sum to 1 and the plane weights round relatively (2e-7 after the division): about 1.4e-6 in all, 2e-6 with margin;
- the weights' bound: the responses' corners and the driver vector are f32, the products and the overlays' remainders f32: 1e-4 absolute covers 16 responses of an entry and the normalisation; the weights sum to 1 within 1e-4;
- the bound's table: every ramp at least 2^-6 of its larger corner's magnitude wide (`b - a >= max(|a|, |b|) / 64`; a response's f32 error is then under about 1.5e-5; the Earth preset's narrowest is 0.067); a narrower ramp's error grows as the f32 step at its corners over its width, and a step (`a == b`) at a corner that is not an f32 number moves by one f32 step (presentation; the world table is not refused for it);
- the table on the GPU: a uniform of its own (group 0, binding 10) with room for 32 entries (substrates, overlays), 128 responses, 64 materials' appearance, 16 surface-type rules and the frame's 256 water levels; a table beyond that is a plan error naming the count, never drawn wrong;
- the surface-type rule of a node: chosen on the CPU, the rule of the region that holds the node's origin direction (WDEF-012's application order), carried in lane w of the node's tile reference (bits 0 to 7 the rule, 8 to 15 the level slot, bit 31 water); it acts as a bias on a driver and a scale on a suitability (ADR 0138 point 9), never as an override; near a region's edge the weights are presentation;
- the node record grows by one `vec4` (the anchor's fractions and `rho`; the cells in the fourth lanes of `phase[6..8]`): 224 bytes (REND-027);
- turned on, the lit ground's albedo and roughness are the weights' mean of the materials' appearance (LOOK-015) in place of the climate albedo and the ground detail's tone; the detail's octaves and normal are unchanged;
- two views, appended to the shade views after REND-075's (indices 14 and 15): `surface-material` (the dominant material's appearance colour; the lower id on a tie) and `surface-weights` (the three largest weights as red, green and blue in the order of their size), drawn with the function whether or not the lit plan turns it on; the plan carries the part when the look turns the function on or the view is one of the two, else none;
- the pipelines: the function is compiled in only by a pipeline-overridable constant (`SURFACE_MATERIAL`) of the material pipelines, made on the first frame whose plan carries the part; the product pipelines leave it out (compiled in but unexecuted, it cost 0.9 to 1.5 ms of the terrain pass at the alpine poses, 2026-12-09); a measurement variant (REND-044's `NoMaterial`) never draws the material pipelines, so its share holds the function;
- cost: the terrain pass with the function on against off at the ground baseline's poses on the discrete GPU (`cargo xtask perf stream ground-baseline` with and without a `--look` file that turns it on), against REND-044's share, reported (a window on the reference machine), not gated here.

#### Scenario: Off
- **WHEN** every golden view is drawn with the lit plan's material function off (the default)
- **THEN** no golden changes

#### Scenario: The function against the CPU
- **WHEN** compute entries run the shader's hash, octave, break-up and weights over the inputs the CPU function is given
- **THEN** the hash words and the octave cells are the CPU's bit for bit, the break-up is within 2e-6 and every weight within 1e-4

## MODIFIED Requirements

### Requirement: REND-027 Climate and slope reach the fragment stage
The tile's climate field (GEN-021) SHALL reach the fragment stage: the fragment stage reads the 9 x 9 texture from the climate block of the tile's slot (GEN-025; the tile reference and the block are visible to the fragment stage) and interpolates it bilinearly at the fragment's tile coordinates. The node record (224 bytes) SHALL carry the unit up vector of the tile origin and the inverse of its distance from the planet centre, decided in f64 and rounded once; the fragment stage SHALL form up as `normalize(up0 + local x inv_r)` from the tile-local position, so no planet-radius value reaches the stage (CON-11 v1.4). Class and bound of each attribute (ADR 0035): the stored climate texture is a **field** (GEN-021: the GPU decode is exact); the climate at a fragment is presentation data, the bilinear interpolation of the stored texels (the climate views agree with the colour of the analytic climate at the point under each pixel with a mean error of at most 0.02 on the orbit view and 0.005 on the 20 km view (at most 3 % of pixels, the limb, more than 0.1 off)); the up vector is presentation data within 5e-7 rad of the exact radial direction at every tile-local offset up to 1 km from the origin of a tile at 8,848 m or at -11,000 m, anywhere on the planet; temporal stability at 1 m (CON-11): the slope input changes by at most 3e-7 between fragments 1 mm apart at the worst case (a finest-level tile far from the origin), the albedo selected from it by at most 1/255, two tiles that cover one point agree about up within 5e-7 rad, and the shading depends only on tile-local quantities, never on the camera; the albedo, the radiance, the sun direction (f32, 6e-8) and the water level (f32) are presentation data with the bounds of REND-025 and LOOK-003.

Verify: B, C
Status: active
Source: ADR 0039 points 2 and 3, ADR 0035, ADR 0043, ADR 0033 point 4, CON-11, CON-14, REND-016, GEN-025, ADR 0062, REND-080
Detail:
- the temperature at a fragment is the stored sea-level temperature T0 less the lapse of the fragment's own height above the datum (GEN-220);
- the record grew from 208 bytes by the break-up anchor of the surface material function (REND-080).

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

### Requirement: REND-015 Indirect multi-draw
The terrain renderer SHALL be able to submit a plan's draws as indirect multi-draws built from the plan on the CPU: one `DrawIndexedIndirect` record per planned node in the plan's order (`first_instance` = the node's index, `base_vertex` 0, because a compact tile has no vertex buffer and the vertex stage pulls from the block (ADR 0054), `instance_count` 1, the index count of the tile grid), grouped into runs of consecutive nodes that sit in one block of the pool, one `multi_draw_indexed_indirect` per run, with the per-node records in a storage buffer the shader indexes with the instance index. The per-draw loop SHALL remain, selectable (`--draw per-draw|indirect`), as the fallback where the adapter lacks `INDIRECT_FIRST_INSTANCE` or indirect execution, and as the reference: both paths SHALL draw identical images for the same plan. The records SHALL come from the plan and the slots alone (no GPU-side culling or decisions, CON-03); per-frame globals, node records and argument records SHALL live in a ring so a frame in flight is never overwritten (STRM-016); shaders SHALL read only camera-relative and tile-local values (REND-005). The bytes written per frame for node and argument records SHALL be reported (TEST-011).

Verify: A, C
Status: active
Source: CON-03, CON-11, ADR 0033, M4 item 7 (review item C), REND-080

#### Scenario: Records equal the plan
- **WHEN** the draw list of a standard view's plan is built from the slots of its tiles
- **THEN** there is one record per node in the plan's order, `first_instance` equals the node index, `base_vertex` is 0, the runs cover the records, and the bytes per frame (224 B node record, the 192 B of origin, colour, morph interval and grid phases, the 16 B up vector of ADR 0039 and the 16 B break-up anchor of REND-080, plus 20 B argument record per node) stay within nodes x 244 B (the pin moved from 212 and 228 with the record) for each of the ten views (a declared addition to the pinned counts)

#### Scenario: Identical images
- **WHEN** the ten scripted views are rendered in the level and relief views, with the tiles placed by the free list and scattered over blocks, once per-draw and once indirect, on the software adapter and on the discrete GPU
- **THEN** the images are identical and the renderer reports the same draws, triangles and node-record bytes, one argument record per node, and one multi-draw per run (more than one where the nodes sit in several buffers)

#### Scenario: Unsupported adapter
- **WHEN** indirect mode is requested on an adapter without the feature
- **THEN** the renderer keeps the per-draw loop and reports the mode in effect

#### Scenario: Frames in flight
- **WHEN** more frames than the ring is deep are submitted without waiting, alternating two plans
- **THEN** the last frame shows its own plan, and `--stream` and `--pipelined` runs on either path settle on the same image
