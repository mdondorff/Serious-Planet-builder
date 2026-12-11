## MODIFIED Requirements

### Requirement: REND-070 The terrain tint is the height above the sea's level
The terrain pass SHALL tint the ground of both lit fragments by its height above the sea's level, whatever the water pass records. The tint SHALL read neither the water pass's node records nor the lake mask, so no node edge, mask edge or record boundary cuts the tint; only the surface material's liquid term (REND-092) reads them, gated by the water pass's own draw predicate. The water pass alone draws a lake's water over ground the live terrain puts under the lake's level (REND-065).

Verify: A, C
Status: active
Source: Lead 2026-12-03 (E5 follow-up, option D; owner's frames 4604 and 11912), lead 2026-12-11 (S3, owner's I1/I2; a downstream fix by the fix-at-source rule's reason: lakes are live (GEN-204 flood, LiveLakes), so the baked fill channel cannot hold them, and the water pass's mask is the live answer, REND-065), lead 2026-12-05 (the regression of #1818: the lake-level tint cut green land and sand along node edges; owner's frames 55698, 7317, 19035), REND-030, REND-065, CON-07, CON-28
Detail:
- the terrain shader takes `in.height - g.extra.x` (the sea's level) for the shading and the detail of both lighting paths; the water pass's per-node record, the lake mask function and the draw predicate (`water_drawn`) are declared once in the terrain shader's head; the tint reads none of them (the lit tail and the atmosphere path name none), the surface material's lake term reads the record under the predicate
- the tint of ground under a lake's level that the water pass covers shallowly, or not at all, is the sea-level tint (green land stays green where the lake is shallower than the water's transparency); a tint against the lake's own level, continuous at a mask edge, is a separate decision of the owner
- history: #1818 tinted a lake node's ground against the lake's own level where its mask was wet and gave ground under the sea's level the sea-level height where the mask was dry or the node had no record; that cut the tint along the cells of the mask and the nodes of the plan

#### Scenario: Ground between the stripes
- **WHEN** a lake's mask is wet on diagonal stripes over ground under the level, with the surface material off
- **THEN** every pixel the water pass draws no water on is the pixel of the same frame without the water plan: no cut along the stripes

### Requirement: REND-092 The surface material's liquid depth is the fragment's own
The surface material function (REND-080) SHALL read a fragment's liquid depth as `max(sea, fill, lake)` (terms in the Detail): the sea's depth on a sea node, the fragment's fill depth, and the lake's depth on a node with the lake mark where the water pass draws its water. A lake node SHALL carry no level in its material word; the renderer SHALL set its lake mark only in a frame that writes its water record. The CPU functions `liquid_depth` and `lake_liquid` are the authority; the shader SHALL compute them bit-exact, the lake term from the cover it samples. Known limit: a dry basin below the sea inside a sea node is drawn wet (ADR 0051 point 6).

Verify: A, B, C
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 E2, order #242; the sea term gated by the node's sea mark; S3, the lake's level under its mask, frame 65416; the word's free bits for E5), owner's F9 frame 27989 (2026-12-10), REND-080, REND-079, REND-065, ADR 0051 point 6
Detail:
- `sea` = `max(W_sea - h, 0)` on a sea node (a water node of the plan whose body is not a lake, `WaterNode.lake` false), W_sea that node's level, h the fragment's height; else 0;
- `fill` = the fragment's fill depth (`tile_channels`, REND-079; 0 where the tile has no bake);
- `lake` = `W_lake - h` on a node whose material word carries the lake mark, where REND-065's predicate holds (below the level, the lake mask wet), W_lake the level of its water pass record; else 0;
- the known limit's fix: a per-texel ocean mask (ADR 0051 point 6, the tile-local mask);
- why: REND-080 read `max(W - h, 0)` over every node the water plan marks as wet, W that node's level, so a lake node took shore or seabed materials over all its ground below the lake's level and its neighbour did not: node-shaped blocks along the hills region's coast (F9 27989);
- the sea term stays per node because the fragment has no ocean signal: ungated it would draw every dry depression under the sea as seabed (the owner's canon, 2026-12-06, frame 11912; GEN-210 lifts only cells whose base is above the sea);
- across a node edge the liquid depth of one ground point is then a function of the point's `h` and `fill` alone, except between a sea node and one that is not where `h < W_sea` (the known limit), and at a lake node's edge where the water pass draws its water there (the water's own edge);
- the node material word (lane w of the node's tile reference):

  | Bits | Field | Written by |
  |---|---|---|
  | 0 to 7 | the rule word (REND-080) | the material plan |
  | 8 to 15 | a sea node's level slot in the table's uniform (REND-080's slots) | the material plan |
  | 16 to 29 | free (E5 plans a per-tile one-material flag and a material index here) | none |
  | 30 | the lake mark | the renderer, on every lake node in a frame that writes the water records |
  | 31 | the sea mark | the material plan |
- why the lake term (S3): the baked fill (GEN-120's pit depth) does not hold the lake stage's lakes, so under the piedmont lake of frame 65416 the fill alone drew grass under the water;
- the lake term reads the node's water pass record: its level and its mask word (group 0 binding 2);
- it gates by the water pass's own draw predicate, one WGSL function: `water_wet`, `W - h > 0` and the cover wet from 0.5;
- the cover is the lake mask's read, 1 on a lake node whose mask has no atlas slot (the water pass draws such a node wherever it is below its level);
- the rim: the term changes pixels the water pass leaves dry, and leaves dry ground under drawn water, only in a one-pixel band at the drawn water's edge;
- the rim's cause: one predicate at two sample points, where the view ray meets the water's surface (the water pass) and where it meets the ground (the lake term), apart by the parallax over `W - h` and the surface's displacement; at a shoreline `W - h` is near 0 and so is the rim (the lead, 2026-12-11: bounded, no exact form now);
- the renderer marks every lake node in a frame with a water pass; a lake node without the mark (no water pass in the frame) reads the fill alone;
- GEN-221's CPU liquid (the body's connected sea by its ocean mask, and lakes where the source holds them) stays the authority; REND-092's presentation stands the lake's mask in for a lake's extent and the sea node's mark in for the ocean mask;
- the fill is read per node (its channel block or its atlas level, REND-079), so across an edge of two levels the two reads of one ground point can differ by their bilinear difference: a step there predates REND-092 (the `fill_depth_m` driver reads the same);
- the water plan's text form writes ` lake` on a lake node's `wnode` line; a line without it reads as a lake when it names a mask (plans written before REND-092);
- cost before the lake term (E2), RTX, `material-bench --perf`, 12 poses at 2560 x 1440, the function on (2026-12-11): after minus before -0.046 ms on the mean (bar 0.05 ms), -0.195 to +0.144 ms a pose, within the before runs' own spread of -0.189 to +0.247 ms;
- cost of the lake term (S3), RTX, `ground-baseline --perf` at frame 65416's pose (a lake in view), 2560 x 1369, the function on, three rounds of main (fb1816ffd) and S3 interleaved (2026-12-11): the terrain pass +0.007 ms on the mean (bar 0.05 ms; rounds -0.014, +0.048, -0.013 ms), the material map +0.030 ms;
- the F9 pose (2026-12-11): main's 91 nodes with a level were all lake nodes; with REND-092 no lake node carries a level; the dominant-material view changes 6.6 % of its pixels.

#### Scenario: A lake edge across nodes
- **WHEN** a lake's shore runs across the edge of two nodes, one of them a lake node of the water plan whose mask is dry at the edge
- **THEN** each ground point of the edge has the same liquid depth from either node, the fill depth there

#### Scenario: A lake node under its mask
- **WHEN** a marked lake node's mask is wet at a fragment below the lake's level
- **THEN** its liquid depth is at least `W_lake - h` (the seabed under the water), and where the water pass draws no water it is the same as without the lake term, but for the rim

#### Scenario: A dry basin below the sea
- **WHEN** a node that is not sea holds ground below the sea level and no fill
- **THEN** its liquid depth is 0 (dry ground, not seabed)

#### Scenario: The CPU and the GPU
- **WHEN** the shader's liquid read runs on the draw's node words, heights and fill depths
- **THEN** it equals `liquid_depth` bit for bit

### Requirement: REND-080 The terrain shader evaluates the surface material function as presentation
When the lit plan turns it on (off by default), the terrain shader SHALL evaluate the surface material function of GEN-221 per fragment as presentation data (ADR 0138 points 10, 11 and 14): over the driver vector of the fragment's own reads, the break-up of GEN-222 from the node's integer anchor, and the body's table and the node's surface-type rule carried by the plan (CON-03). On identical inputs its hash words and octave cells SHALL be the CPU's bit for bit, its break-up within 2e-6 and its weights within 1e-4 (on a table of the ramp width of the Detail). Turned off, no pixel SHALL change, and the product pipelines SHALL hold none of its code.

Verify: A, B, C
Status: active
Source: Lead 2026-12-09 (S-GroundTex-3 E3, order #226; the readings of the gate), ADR 0138 points 8, 10, 11, 13 and 14, ADR 0137, GEN-221, GEN-222, WDEF-021, REND-044, REND-079, LOOK-015, CON-03, CON-11; Lead 2026-12-10 (S-GroundTex-5 E1: with the pack bound, REND-091 replaces the detail)
Detail:
- the driver vector (WDEF-021's channels) from the fragment's reads: `slope_cos` the dot of the normalised `tile_normal(in)` (the morph-blended normal of ADR 0137, never the look's detail normal) with up; `height_m` the fragment's height less the water level; `liquid_depth_m` the fragment's own (REND-092); `temperature_c` and `precipitation_mm` from `tile_climate`; `soil_depth_m`, `moisture` and `insolation` from `tile_drivers`; `fill_depth_m` and `erosion_depth_m` from `tile_channels` (the fragment's one atlas read, REND-079); `breakup` the GPU's own GEN-222;
- the break-up's anchor: per node the cell `floor(32 R d0)` of each axis as an i32 and its fraction, `d0` the direction of the node's origin, from f64 on the CPU, and `rho = R / |origin|`; the fragment's offset in 1/32 m is `32 R (u - u0)`, `u = normalize(up0 + l k)`, formed without a planet-scale value as `R (u - u0) = up0 R (1/|v| - 1) + l rho / |v|` with `R delta = 2 rho (l . up0) + rho k |l|^2` and `R (1/|v| - 1) = -R delta / (s (1 + s))`, `s = sqrt(1 + delta)` (CON-11); the cells and the hash are the CPU's for the same anchor and offset; the offset of a fragment is presentation;
- the break-up bound, declared before the oracle: an octave's position is an integer under `2^s` plus a fraction, one f32 rounding at a magnitude under 1,024 (at most 6.1e-5) before the exact division by `2^s >= 256` (2.4e-7); the weight `3t^2 - 2t^3` has a slope of at most 1.5 (3.6e-7, plus three roundings of values under 1, 1.8e-7); a corner value `hash / 2^32` rounds once (6e-8); the bilinear blend adds four roundings and the corners' and weights' errors (about 1.1e-6 an octave); the octaves' amplitudes sum to 1 and the plane weights round relatively (2e-7 after the division): about 1.4e-6 in all, 2e-6 with margin;
- the weights' bound: the responses' corners and the driver vector are f32, the products and the overlays' remainders f32: 1e-4 absolute covers 16 responses of an entry and the normalisation; the weights sum to 1 within 1e-4;
- the bound's table: every ramp at least 2^-6 of its larger corner's magnitude wide (`b - a >= max(|a|, |b|) / 64`; a response's f32 error is then under about 1.5e-5; the Earth preset's narrowest is 0.067); a narrower ramp's error grows as the f32 step at its corners over its width, and a step (`a == b`) at a corner that is not an f32 number moves by one f32 step (presentation; the world table is not refused for it);
- the table on the GPU: a uniform of its own (group 0, binding 10) with room for 32 entries (substrates, overlays), 128 responses, 64 materials' appearance, 16 surface-type rules and the frame's 256 sea levels; a table beyond that is a plan error naming the count, never drawn wrong;
- the sea's levels: the frame's distinct sea levels take the uniform's slots, a slot per sea node in its word; a sea node past the slots draws no sea and is counted in the plan's part (`levels_dropped`, the text line `smatd`) and in the stills' and the bench's log;
- the surface-type rule of a node: chosen on the CPU, the rule of the region that holds the node's origin direction (WDEF-012's application order), carried in lane w of the node's tile reference (the word's map: REND-092); it acts as a bias on a driver and a scale on a suitability (ADR 0138 point 9), never as an override; near a region's edge the weights are presentation;
- the node record grows by one `vec4` (the anchor's fractions and `rho`; the cells in the fourth lanes of `phase[6..8]`): 224 bytes (REND-027);
- turned on, the lit ground's albedo and roughness are the weights' mean of the materials' appearance (LOOK-015) in place of the climate albedo and the ground detail's tone; without the material texture pack the detail's octaves and normal are unchanged; with the pack bound, REND-091 replaces the detail (its octaves, normal and tone) and this multiplier;
- two views, appended to the shade views after REND-075's (indices 14 and 15): `surface-material` (the dominant material's appearance colour; the lower id on a tie) and `surface-weights` (the three largest weights as red, green and blue in the order of their size), drawn with the function whether or not the lit plan turns it on; the plan carries the part when the look turns the function on or the view is one of the two, else none;
- the pipelines: the function is compiled in only by a pipeline-overridable constant (`SURFACE_MATERIAL`) of the material pipelines, made on the first frame whose plan carries the part; the product pipelines leave it out (compiled in but unexecuted, it cost 0.9 to 1.5 ms of the terrain pass at the alpine poses, 2026-12-09); a measurement variant (REND-044's `NoMaterial`) never draws the material pipelines, so its share holds the function;
- cost: the terrain pass with the function on against off at the ground baseline's poses on the discrete GPU (`cargo xtask perf stream ground-baseline` with and without a `--look` file that turns it on), against REND-044's share, reported (a window on the reference machine), not gated here.

#### Scenario: Off
- **WHEN** every golden view is drawn with the lit plan's material function off (the default)
- **THEN** no golden changes

#### Scenario: The function against the CPU
- **WHEN** compute entries run the shader's hash, octave, break-up and weights over the inputs the CPU function is given
- **THEN** the hash words and the octave cells are the CPU's bit for bit, the break-up is within 2e-6 and every weight within 1e-4
