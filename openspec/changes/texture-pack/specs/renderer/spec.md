## ADDED Requirements

### Requirement: REND-090 The ground textures are three block-compressed arrays in one bind-group layout
The terrain renderer SHALL bind the ground's texture sets from one pack (BUILD-092) as three `texture_2d_array<f32>` in terrain bind group 0, one layer per set in the pack's layer order, each with the full mip chain: binding 8 `albedo_height` (`Bc7RgbaUnormSrgb`: rgb the albedo, a the height, linear), binding 9 `normal` (`Bc5RgUnorm`: the tangent normal's direction as its stereographic projection) and binding 12 `rough_ao` (`Bc5RgUnorm`: r the roughness, g = L, the length of the mip's mean normal; AO out of g, owner 2026-12-11), sampled through binding 11 (filtering, repeat in u and v, trilinear, no anisotropy). The shader SHALL decode the direction as p = 2c - 1, n = (2p, 1 - |p|^2) / (1 + |p|^2) (stereographic, lead 2026-12-10 after TEST-231's measurement: design 5a) and take the tangent vector as the direction times g, so the length of the blended vectors scales the diffuse as SPIKE-160's level 11 did (REND-087). An adapter without `TEXTURE_COMPRESSION_BC` SHALL bind the same pack decoded at load into `Rgba8UnormSrgb`, `Rg8Unorm` and `Rg8Unorm`, with the same bindings and the same shader.

Verify: A, C
Status: planned
Source: Lead 2026-12-10 (S-GroundTex-5 E3, order #243; IDs), the layout agreed by spikes and sonnet-crusader (2026-12-10, `openspec/changes/texture-pack/design.md`), SPIKE-160 (L11, T0, (F)), REND-080, REND-087, REND-088, ADR 0139, ADR 0140
Detail:
- L is the length of the box mean of the unnormalised tangent normals of the texel (at mip 0 the source map's length after T0, at most 1), so a mip's g carries the shortening that the averaging of the directions gives;
- AO is not in the pack (owner, 2026-12-11: AO out of g; a linear BC7 `rough_ao` with AO in b doubled the roughness and L errors, design 5b); it stays in the library's sources, which the pack command reads and checks (BUILD-092); the lighting epic's ambient x AO takes it by a re-pack of the same sources (a fourth array of one channel, BC4, 0.5 B a texel, beside the three), with no new source asset format;
- the pack's layer order, each set's period (in 1/32 m, `period_u`), bedded flag, mean roughness and mean luminance reach the shader through the material uniform (E1's change, REND-091), never from a position;
- the decoded fallback equals the hardware's BC7 decode texel for texel (BC7's decode is integer-exact) and its BC5 decode within 1/255 (BC4 and BC5 may be interpolated above 8 bits; challenge-adr F1, 2026-12-10);
- the bindings stay at their numbers when the material function is off (the arrays bound, unread); without a pack (a clone without the library, a missing pack path) they hold one-layer 1 x 1 arrays of the same formats and the function stays off.

#### Scenario: The layout on both paths
- **WHEN** the CI pack is bound on an adapter with BC and on the fallback path (lavapipe or WARP with the feature off)
- **THEN** both bind group layouts are the four entries at 8, 9, 11 and 12 with the stated types, the arrays hold the pack's layers and levels, and a compute entry reads equal BC7 texels from both and BC5 texels within 1/255

#### Scenario: The normal length
- **WHEN** a set's tangent normals are averaged over a mip and stored as direction and g
- **THEN** the direction times g equals the averaged unnormalised normal within TEST-231's references

## MODIFIED Requirements

### Requirement: REND-091 The ground's material textures follow the function's sets
When the lit plan turns the surface material function on (REND-080) and the material texture pack is bound (REND-090), the terrain shader SHALL replace today's ground detail with M2's hex sampling of the two largest texture sets of the function's weights summed per set (Detail). The sets' weights SHALL be continuous in the function's weights everywhere. The albedo and roughness levels SHALL be the function's mean, and the sets their variation. Turned off, no pixel SHALL change, and the product pipelines SHALL hold none of its code.

Verify: A, B, C
Status: active
Source: Lead 2026-12-10 (S-GroundTex-5 E1, order #241); owner 2026-12-11 (AO out of g: texture-pack design 5b); owner with Carbon 2026-12-10 (D1 of S-GroundTex-4: E1 and M2 promoted into O5); `spikes/sgt4-e4/results/` (E4; F9 31857's hard edge from the cut by slot); SPIKE-161, SPIKE-160, REND-080, REND-044, REND-089, REND-090, LOOK-015, LOOK-016, GEN-221; owner 2026-12-11 via the lead (#244: the pack's source, E3's task 4.3)
Detail:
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
