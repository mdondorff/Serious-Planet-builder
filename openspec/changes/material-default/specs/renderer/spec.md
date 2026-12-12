## MODIFIED Requirements

### Requirement: REND-080 The terrain shader evaluates the surface material function as presentation
When the lit plan turns it on (on by default since the owner's D2; LOOK-015), the terrain shader SHALL evaluate the surface material function of GEN-221 per fragment as presentation data (ADR 0138 points 10, 11 and 14): over the driver vector of the fragment's own reads, the break-up of GEN-222 from the node's integer anchor, and the body's table and the node's surface-type rule carried by the plan (CON-03). On identical inputs its hash words and octave cells SHALL be the CPU's bit for bit, its break-up within 2e-6 and its weights within 1e-4 (on a table of the ramp width of the Detail). Turned off, no pixel SHALL change, and the product pipelines SHALL hold none of its code.

Verify: A, B, C
Status: active
Source: Lead 2026-12-09 (S-GroundTex-3 E3, order #226; the readings of the gate), ADR 0138 points 8, 10, 11, 13 and 14, ADR 0137, GEN-221, GEN-222, WDEF-021, REND-044, REND-079, LOOK-015, CON-03, CON-11; Lead 2026-12-10 (S-GroundTex-5 E1: with the pack bound, REND-091 replaces the detail); the owner's D2 of S-GroundTex-5 (on by default)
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
- **WHEN** every golden view is drawn with the lit plan's material function off (a look file that writes `on = false`)
- **THEN** no golden changes

#### Scenario: The function against the CPU
- **WHEN** compute entries run the shader's hash, octave, break-up and weights over the inputs the CPU function is given
- **THEN** the hash words and the octave cells are the CPU's bit for bit, the break-up is within 2e-6 and every weight within 1e-4

### Requirement: REND-091 The ground's material textures follow the function's sets
When the lit plan turns the surface material function on (REND-080) and the material texture pack is bound (REND-090), the terrain shader SHALL replace today's ground detail with M2's hex sampling of the two largest texture sets of the function's weights summed per set (Detail). The sets' weights SHALL be continuous in the function's weights everywhere. The albedo and roughness levels SHALL be the function's mean, and the sets their variation. Turned off, no pixel SHALL change, and the product pipelines SHALL hold none of its code.

Verify: A, B, C
Status: active
Source: Lead 2026-12-10 (S-GroundTex-5 E1, order #241); the owner's D2 of S-GroundTex-5 and the lead, 2026-12-12 (the viewer discovers the pack); owner 2026-12-11 (AO out of g: REND-090, #2000); owner with Carbon 2026-12-10 (D1 of S-GroundTex-4: E1 and M2 promoted into O5); `spikes/sgt4-e4/results/` (E4; F9 31857's hard edge from the cut by slot); SPIKE-161, SPIKE-160, REND-080, REND-044, REND-089, REND-090, LOOK-015, LOOK-016, GEN-221; owner 2026-12-11 via the lead (#244: the pack's source, E3's task 4.3)
Detail:
- depends on REND-090 (E3's layout, the pack and its manifest), LOOK-016 (E3's per-material set, f0 and metallic), REND-089 (#1982's draw order) and REND-044 at 2.5 ms (the change `ground-share-2p5`); archived only after they are on main;
- the pack's source:
  - the folder named by `--ground-pack DIR` (`planet editor`, the viewer, `planet test-render`, `cargo xtask perf`), loaded by the app (REND-090's loader) before any device opens and passed to the terrain renderer when it is made, fixed for the renderer's life;
  - without the option the viewer window (`planet editor` with a window: not `--offscreen`, `--no-window`, `--smoke` or `--repro`) binds the folder `ground-<N>` of the largest `N` under the first `SeriousPlanetData/library/packs/` among the ancestors of the working directory, then of the executable (ADR 0121's data root); it logs the pack bound, each `ground-<N>` skipped and each other entry ignored; none when there is no data root or no such folder (owner's D2, S-GroundTex-5; the lead, 2026-12-12: a deterministic pick, not a refused start);
  - without the option every other app run (`planet test-render`, the editor's offscreen, no-window, smoke and repro runs) binds none, so a scene's pixels never depend on the data a machine holds; tests and goldens that draw a pack name the committed CI pack (`tests/assets/ground-pack`);
  - a `cargo xtask perf` run that judges REND-044 or BUDG-002 (the cost, layer-1, baseline and bench scenes, `perf lit`, and the streaming scenes with `--lit`) passes the pack by the viewer's rule explicitly as `--ground-pack` and logs it, so its timings measure what the owner sees; with none found it is refused, naming the option; a smoke run and a run that names its pack are unchanged (the lead, 2026-12-12);
  - no look key and no environment variable name a pack (CON-04);
  - a folder that holds no loadable pack refuses the run, naming the folder and the cause; `planet generate` refuses the option (the pack never changes a tile);
  - the unlit debug paths (the edit and envelope perf scenes, the pipelined script) draw no lit plan and bind none;
- the textures (REND-090): group 0 binding 8 `albedo_height` (rgb the albedo in sRGB, a the height), 9 `normal` (the direction's stereographic projection, decoded after the filter), 12 `rough_ao` (r the roughness, g = the mip's mean normal length; AO out of g, owner 2026-12-11), 11 the sampler (trilinear, repeat), one layer per set in all three; binding 10 stays REND-080's table;
- the weights: GEN-221's on REND-080's drivers in SPIKE-161's generated form (`sm_mean` built from the body's table when the pipeline is made); each material slot names its set by its LOOK-016 entry's name, carried in the plan's material part and resolved by the renderer against its bound pack (a name the pack lacks refused, naming it and the pack's sets); a material without a set (LOOK-016's shore and seabed) adds to no layer;
- the sets: the slots' weights summed per layer in two vec4 accumulators, added by a component mask, never an indexed local array; at most 8 layers, a pack or table naming more refused at plan time naming the count; the largest sum `s1`, the second `s2` and the third `s3` by comparisons (the lower layer first on a tie);
- the blend, with `D = s1 + s2 - 2 s3` and `e = 0.02`: `w1 = (s1 - s3) / (D + e)` and `w2 = (s2 - s3) / (D + e)`; the rest `w0` is the flat share (a ratio of 1, the geometric normal, a diffuse factor of 1);
- the scale: `w1` and the faded `w2` are multiplied by `T`, the layers' total (the weight of the materials with a set, at most 1), so the textured share never exceeds it; `w0 = 1 - T (w1 + f w2)`, at least `e / (D + e)`;
- continuity: the denominator is at least `e`, so every weight is continuous in the sums; where two sets swap rank the formula is symmetric; where the second and third swap, the departing set's weight is 0; a three-way tie gives `w1 = w2 = 0`;
- the second set's fade on its ratio to the first: `r = (s2 - s3) / max(s1 - s3, 1e-30)`, `f = smoothstep(0.44, 0.54, r)`; the second set is sampled only where `f > 0`; its weight becomes `f w2`, and `(1 - f) w2` moves to the flat share, so the weights still sum to 1; where the first and second swap `r = 1` (both full), so the blend stays continuous; the floor 1e-30 only guards 0 / 0 (at `s1 = s3`, `w2 = 0`) and keeps `r` within [0, 1], so `r = 1` at every swap;
- why the ratio over [0.44, 0.54] (S-GroundTex-6 S1, formerly S-GroundTex-5 S5; the owner's "cost b" and the lead's pick of the range, 2026-12-12; formerly the share `w2` over [0.03, 0.06]): WDEF-021's version-4 ramps (250 to 900 mm) mix sand and grass over wide areas, so two sets were sampled almost everywhere there; ground shading at hills-30m-midday rose from 1.95 ms (main) to 2.55 ms; with this fade it is 2.24 ms, the 300 m hills poses 2.14 to 2.23 ms (medians of three runs, RTX); a fade on the share alone (2.10 ms) jumps by up to 0.32 where the first and second swap near the third (numerics review); the look change at hills-30m against that share fade is at most 4/255;
- a set's sample: M2 at E3's level 11 of S-GroundTex-3 (the hex fetch with its cube-edge cross-fade, the two-stage fade over the set's lod 4 to 6 and 6.5 to 8, the distance fade to the set's far value); each set's period from the pack's manifest;
- the composite:

  | Output | Formula |
  |---|---|
  | albedo | the function's mean albedo (`acc.xyz`) times `w0 + w1 l1 / m1 + w2' l2 / m2`; `l` a set's texel luminance (Rec. 709, linear), `m` its mean luminance from the manifest (at least 0.01; a pack below is refused) |
  | roughness | the function's mean roughness (`acc.w`) times the same blend of each set's texel roughness over its mean roughness (at least 0.02; a pack below is refused), clamped to 0.02 to 1 |
  | diffuse factor | `w0 + w1 g1 + w2' g2`, `g` the length of a set's sampled tangent normal (its direction times `rough_ao.g`) |
  | shading normal | the normalised `w0 n_geo + w1 n1 + w2' n2` |

  f0 and metallic come from LOOK-016. With the pack bound, REND-080's lit multiplier and today's detail octaves, normal and tone are not applied. Both lit entries (with and without the atmosphere) light the fragment with the shading normal; they form the climate albedo from it, and the multiplier divides by that albedo, so it cancels;
- off: the function off, the pack not bound, or a debug view other than the albedo view (which shows the lit albedo, as under REND-080): today's ground detail and REND-080's multiplier as before;
- cost: all ground shading (REND-044's share) at most 2.5 ms, the median at each of the 10 non-alpine poses of the ground baseline (REND-077), RTX, with REND-089's order.

#### Scenario: A set leaves where the second and third tie
- **WHEN** a fragment's set sums are 0.5, 0.25 and 0.25
- **THEN** `w2` is 0, the second set is not sampled, and `w1` is 0.25 / 0.27

#### Scenario: Three equal sets
- **WHEN** a fragment's three largest set sums are equal
- **THEN** `w1` and `w2` are 0, and the fragment takes the function's mean with no texture variation

#### Scenario: Off without the function or the pack
- **WHEN** the look writes `on = false`, or the function is on and no pack is bound
- **THEN** the draw is today's ground detail with the function off and REND-080's with it on and no pack, and the product pipelines hold none of REND-091's code

#### Scenario: The pack comes from the command line
- **WHEN** `planet test-render` runs the material bench with `--ground-pack` naming the CI pack, and again without the option with `PLANET_GROUND_PACK` set
- **THEN** the first run binds the pack and draws the sets; the second binds none and draws as with the function's pack unbound

#### Scenario: The viewer discovers the pack
- **WHEN** the viewer window starts without `--ground-pack` below a data root whose `library/packs/` holds `ground-512`, `ground-2048` and a folder `experiments`
- **THEN** it binds `ground-2048` and logs `ground-512` as skipped and `experiments` as ignored

#### Scenario: A bad pack folder is refused
- **WHEN** `--ground-pack` names a folder with no `pack.toml`
- **THEN** the run is refused before a device opens, naming the folder and the missing manifest
