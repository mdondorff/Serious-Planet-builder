## ADDED Requirements

### Requirement: REND-093 The ground's look layers blend the sets by height and add a meso-normal and a zero-mean macro layer
On the ground sets of REND-091, with LOOK-017's keys, the lit ground SHALL: blend the top two sets by height, `b_i = w_i max(a_i - max(a) + d, 0)` with `a_i = w_i + k (h_i - mean_i + 0.5)`, renormalised to the sum of the two weights (weights 0 and 1 untouched, the sum kept, continuous in the weights; `h` E3's height through M2's planes, taps and fades, `mean_i` the set's mean height from the pack); tilt the shading normal by the gradient of GEN-222's 8 m octave read as a 4 m height, faded by the footprint over 0.06 to 0.25 of 8 m and weighted by each material's meso strength; and multiply the albedo by `1 + a km / 0.4`, `km` GEN-222's km part (zero mean), so the layer keeps the mean. Both come from the material function's one break-up evaluation. With every key at 0 the frame SHALL be REND-091's.

Verify: A, B, C
Status: planned
Source: Lead 2026-12-11 (S-GroundTex-5 E4, the IDs), SPIKE-163 (`spike/look-layers`, crusader), owner 2026-12-11 (the macro layer mean-preserving, REND-087 at most 2 %), REND-091, REND-090, ADR 0138
Detail:
- why: the sets' edge on a slope band was a straight blend over 61 to 96 m (REND-083 (c), local form); the height blend puts it at 0.10 m median, 0.95 m at most (d 0.05, k 1) on SPIKE-163's ramp;
- centred heights (`h - mean + 0.5`): uncentred, the blend's S-curve near and the flattened heights far gave rock + grass +20.69 % drift; centred with k 0.5, +1.46 % at most (SPIKE-163);
- the layers read GEN-222's break-up (world cells, continuous over the sphere, CON-11) from the function's one evaluation: no separate noise and no texture read;
- not carried: the flat rock and scree drift at slope 0 (+8.45 / +4.90 %), a finding for the owner: zero-mean layers cannot offset a near-range brightening.

#### Scenario: Keys at zero
- **WHEN** the look's blend, meso and macro keys are 0
- **THEN** the lit ground equals REND-091's byte for byte

#### Scenario: The blend's ends
- **WHEN** one set's weight is 0 or 1, or the two weights sum to `s`
- **THEN** the blended weights are 0 or 1 and sum to `s`

## MODIFIED Requirements

### Requirement: REND-091 The ground's material textures follow the function's sets
When the lit plan turns the surface material function on (REND-080) and the material texture pack is bound (REND-090), the terrain shader SHALL replace today's ground detail with M2's hex sampling of the two largest texture sets of the function's weights summed per set (Detail). The sets' weights SHALL be continuous in the function's weights everywhere. The albedo and roughness levels SHALL be the function's mean, and the sets their variation. Turned off, no pixel SHALL change, and the product pipelines SHALL hold none of its code.

Verify: A, B, C
Status: active
Source: Lead 2026-12-10 (S-GroundTex-5 E1, order #241); owner 2026-12-11 (AO out of g: REND-090, #2000); owner with Carbon 2026-12-10 (D1 of S-GroundTex-4: E1 and M2 promoted into O5); `spikes/sgt4-e4/results/` (E4; F9 31857's hard edge from the cut by slot); SPIKE-161, SPIKE-160, REND-080, REND-044, REND-089, REND-090, LOOK-015, LOOK-016, GEN-221; owner 2026-12-11 via the lead (#244: the pack's source, E3's task 4.3)
Detail:
- the look layers on the two sets (the height blend, the meso-normal, the macro layer): REND-093;
- depends on REND-090 (E3's layout, the pack and its manifest), LOOK-016 (E3's per-material set, f0 and metallic), REND-089 (#1982's draw order) and REND-044 at 2.5 ms (the change `ground-share-2p5`); archived only after they are on main;
- the pack's source:
  - the folder named by `--ground-pack DIR` (`planet editor`, the viewer, `planet test-render`, `cargo xtask perf`), loaded by the app (REND-090's loader) before any device opens and passed to the terrain renderer when it is made, fixed for the renderer's life;
  - without the option no pack is bound; no look key and no environment variable name it (CON-04);
  - a folder that holds no loadable pack refuses the run, naming the folder and the cause; `planet generate` refuses the option (the pack never changes a tile);
  - the unlit debug paths (the edit and envelope perf scenes, the pipelined script) draw no lit plan and bind none;
- the textures (REND-090): group 0 binding 8 `albedo_height` (rgb the albedo in sRGB, a the height), 9 `normal` (the direction's stereographic projection, decoded after the filter), 12 `rough_ao` (r the roughness, g = the mip's mean normal length; AO out of g, owner 2026-12-11), 11 the sampler (trilinear, repeat), one layer per set in all three; binding 10 stays REND-080's table;
- the weights: GEN-221's on REND-080's drivers in SPIKE-161's generated form (`sm_mean` built from the body's table when the pipeline is made); each material slot names its set by its LOOK-016 entry's name, carried in the plan's material part and resolved by the renderer against its bound pack (a name the pack lacks refused, naming it and the pack's sets); a material without a set (LOOK-016's shore and seabed) adds to no layer;
- the sets: the slots' weights summed per layer in two vec4 accumulators, added by a component mask, never an indexed local array; at most 8 layers, a pack or table naming more refused at plan time naming the count; the largest sum `s1`, the second `s2` and the third `s3` by comparisons (the lower layer first on a tie);
- the blend, with `D = s1 + s2 - 2 s3` and `e = 0.02`: `w1 = (s1 - s3) / (D + e)` and `w2 = (s2 - s3) / (D + e)`; the rest `w0` is the flat share (a ratio of 1, the geometric normal, a diffuse factor of 1);
- the scale: `w1` and the faded `w2` are multiplied by `T`, the layers' total (the weight of the materials with a set, at most 1), so the textured share never exceeds it; `w0 = 1 - T (w1 + f w2)`, at least `e / (D + e)`;
- continuity: the denominator is at least `e`, so every weight is continuous in the sums; where two sets swap rank the formula is symmetric; where the second and third swap, the departing set's weight is 0; a three-way tie gives `w1 = w2 = 0`;
- the second set's fade: `f = smoothstep(0.03, 0.06, w2)`; the second set is sampled only where `f > 0`; its weight becomes `f w2`, and `(1 - f) w2` moves to the flat share, so the weights still sum to 1;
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

#### Scenario: Off by default
- **WHEN** the lit plan carries no surface material part, or the part with the function off, or the pack is not bound
- **THEN** every golden is unchanged and the product pipelines hold none of REND-091's code

#### Scenario: The pack comes from the command line
- **WHEN** `planet test-render` runs the material bench with `--ground-pack` naming the CI pack, and again without the option with `PLANET_GROUND_PACK` set
- **THEN** the first run binds the pack and draws the sets; the second binds none and draws as with the function's pack unbound

#### Scenario: A bad pack folder is refused
- **WHEN** `--ground-pack` names a folder with no `pack.toml`
- **THEN** the run is refused before a device opens, naming the folder and the missing manifest
