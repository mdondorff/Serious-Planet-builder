## ADDED Requirements

### Requirement: REND-094 Per-tile one-material flag skips the shader material function
The CPU frame plan SHALL conservatively bound all eleven surface-material drivers (GEN-221) over every drawn tile and evaluate the body's surface-material table (WDEF-021) in interval arithmetic. Whenever a single material slot's lower weight bound is at least `1 - 0.005` (`ONE_MATERIAL_EPS = 0.005`), the plan SHALL set bit 29 (`NODE_ONE_MATERIAL_BIT`) and write the 6-bit material slot index in bits 16..21 of `tile_refs[node].w` (`SurfaceMaterialPart::node_words`). Lake nodes (from `plan.water` or `NODE_LAKE_BIT` in `part.node_words`), previewed nodes (`node.preview` or `TileState::Previewed`), and fine-channel atlas nodes with unseen texels SHALL remain unflagged. When bit 29 is set, `material_lit` in the terrain fragment shader SHALL bypass `sm_drivers` and `sm_mean` and read that material slot's appearance and texture layer directly.

Verify: A, C
Status: active
Source: S-GroundTex-7 E1 (promoted from S-GroundTex-6 E1, `docs/archive/S-GroundTex-6/E1-record.md`, `tag spike/sgt6-e12-look` a1b0fa63d), REND-080, REND-091, REND-092, GEN-221, CON-03, CON-14
Detail:
- `TileDriverRanges::from_compact_tile` summarizes each `CompactTile` once on upload (cached per resident tile in `TerrainRenderer` for O(1) live-viewer lookup without rebuilding tiles on the frame thread, CON-22):
  - `slope_cos`: spherical-cone bound enclosing all fine and parent unit normals (`phi = max_i acos(n_i . mean_n)`), tile sample directions (`alpha = max_ij acos(d_ij . up_center)`), and a `1e-4` rad rounding margin (`libm` in f64, CON-14), falling back to `[-1, 1]` if `cos(phi) <= 0`; because a cone around `mean_n` is convex and scale-invariant, every bilinear interpolation, normalization, and fine/parent morph stays inside the bound;
  - `height_m`: `[min, max]` of fine heights;
  - climate: `[min, max]` of 9x9 `climate_words`, with lapse applied conservatively (`[temp_min - lapse(h_max), temp_max - lapse(h_min)]`);
  - drivers and channels: `[min, max]` of 9x9 `driver_words` (`soil`, `moisture`, `insolation`) and `channel_words` (`fill`, `erosion`), unioned with decoded fine-channel atlas texels (`AtlasCellRanges::from_atlas_texels`) when a node uses `plan.channel_atlas`;
  - `sea`: decoded directly from `part.node_words[k]` (`NODE_SEA_BIT` and bits 8..15 indexing `part.table` at `LEVELS_VEC4`, matching `node_liquid` and `material.rs`), so `liquid_depth_m` is `[max(sea_lo, fill_lo), max(sea_hi, fill_hi)]`;
  - `breakup`: always `[0, 1]`.
- `trap_range` computes the exact min/max of each unimodal trapezoid response over an interval (with break-up widening `[-k/2, +k/2]`); `weight_bounds` propagates exact monotonic bounds through overlays, substrates (`p_lo / max(p_lo + sum_{j != i} p_j_hi, 1)`), and fallback.
- Flagging condition: `lo[slot] >= 1.0 - 0.005` and `slot < 64`.
- On a flagged node, `material_lit` skips `sm_drivers` and `sm_mean`, sets `ms.acc = mtab.appearance[slot]`, and sets `ms.l0 = sm_mask(layer, 0.0)` and `ms.l1 = sm_mask(layer, 4.0)` from `layer = mtab.slot_aux[slot].z` (with `NO_LAYER = 255.0` producing zero masks for materials without a set), feeding `ground_sets` identically to a weight-1.0 unflagged fragment.

#### Scenario: Flagged tile has zero violations under CPU fuzzing
- **WHEN** `one_material_bits` flags a tile across Earth v5 rules and sea levels
- **THEN** no sampled point on that tile (including interior bilinear positions, parent morphs, and break-up extremes) weighs any second material at `>= 0.005`

#### Scenario: Flagged renders match unflagged renders
- **WHEN** terrain poses are rendered with `NODE_ONE_MATERIAL_BIT` enabled versus cleared
- **THEN** `0` pixels differ by more than `2/255` across all 13 tested poses

## MODIFIED Requirements

### Requirement: REND-092 The surface material's liquid depth is the fragment's own
The surface material function (REND-080) SHALL read a fragment's liquid depth as `max(sea, fill, lake)` (terms in the Detail): the sea's depth on a sea node, the fragment's fill depth, and the lake's depth on a node with the lake mark where the water pass draws its water. A lake node SHALL carry no level in its material word; the renderer SHALL set its lake mark only in a frame that writes its water record. The CPU functions `liquid_depth` and `lake_liquid` are the authority; the shader SHALL compute them bit-exact, the lake term from the cover it samples. Known limit: a dry basin below the sea inside a sea node is drawn wet (ADR 0051 point 6).

Verify: A, B, C
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 E2, order #242; the sea term gated by the node's sea mark; S3, the lake's level under its mask, frame 65416; the word's free bits for E5), S-GroundTex-7 E1 (REND-094 bit 29 + bits 16..21), owner's F9 frame 27989 (2026-12-10), REND-080, REND-079, REND-065, REND-094, ADR 0051 point 6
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
  | 16 to 21 | one-material slot index `0..63` (REND-094, valid when bit 29 is set) | the material plan |
  | 22 to 28 | free | none |
  | 29 | the one-material mark (REND-094; never set on a lake or previewed node) | the material plan |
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

#### Scenario: One-material bit coexists with sea and lake marks
- **WHEN** a sea node carries a level slot in bits 8..15 and `NODE_ONE_MATERIAL_BIT` (bit 29) with a slot in bits 16..21
- **THEN** the sea mark (bit 31), level slot (bits 8..15), rule word (bits 0..7), and one-material slot (bits 16..21, bit 29) do not overlap, and a lake node never sets bit 29

### Requirement: REND-091 The ground's material textures follow the function's sets
When the lit plan turns the surface material function on (REND-080) and the material texture pack is bound (REND-090), the terrain shader SHALL replace today's ground detail with M2's hex sampling of the two largest texture sets of the function's weights summed per set (Detail), height-blended at S1's cut using `albedo_height.a` and normalized on direct light by each set's far normal length `far_g` from the material uniform. The sets' weights SHALL be continuous in the function's weights everywhere. The albedo and roughness levels SHALL be the function's mean, and the sets their variation. Turned off, no pixel SHALL change, and the product pipelines SHALL hold none of its code.

Verify: A, B, C
Status: active
Source: Lead 2026-12-10 (S-GroundTex-5 E1, order #241); the owner's D2 of S-GroundTex-5 and the lead, 2026-12-12 (the viewer discovers the pack); owner 2026-12-11 (AO out of g: REND-090, #2000); owner with Carbon 2026-12-10 (D1 of S-GroundTex-4: E1 and M2 promoted into O5); S-GroundTex-7 E1 (promoted from S-GroundTex-6 E1 spill fix, E2 height blend at S1's cut, E3 `far_g` direct-light normaliser: `docs/archive/S-GroundTex-6/{E1,E2,E3}-record.md`, `tag spike/sgt6-e12-look` a1b0fa63d, `origin/spike/e3-tone` 53a39535b; owner 2026-12-12 and 2026-12-13); `spikes/sgt4-e4/results/` (E4; F9 31857's hard edge from the cut by slot); SPIKE-161, SPIKE-160, REND-080, REND-044, REND-089, REND-090, REND-094, BUILD-092, BUILD-093, LOOK-015, LOOK-016, GEN-221, ADR 0142; owner 2026-12-11 via the lead (#244: the pack's source, E3's task 4.3)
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
- spill fix (S-GroundTex-6 E1): `E5Frag` stores tangent-projected `pu = up - nrm * dot(up, nrm)` instead of `tvx[4]`/`tvy[4]`, and vertical taps rebuild their plane axes via `e5_vaxes(f, cs)`; in `ground_sets`, the first set's sample is collapsed to scalar luminance, roughness, height-blend elevation `ea`, and normal before calling `e5_sample_f(b.second, ...)` to avoid local-memory spills (example measurement on `NVIDIA GeForce RTX 3080 Ti Laptop GPU`, driver `621.01`, naga `30.0.1`, `fs_lit_atmo`, `SURFACE_MATERIAL=1`: `168 regs, 0 B local, 0 B stack, 181,632 B`, ADR 0142);
- uniform per-set constants (`set_aux2`, BUILD-092 v2): `MaterialTable` carries `set_aux2: array<vec4<f32>, 8>` (`MATERIAL_TABLE_BYTES = 14,880`) holding `(mean_height, far_g, 0, 0)` per set; `e5_far` uses `far_g` directly with zero texture fetches;
- height blend at S1's cut (S-GroundTex-6 E2): each set's height (`albedo_height.a`) rides M2's taps, planes, variance-preserving blend, and distance fades (`E5Sample.h`, faded to manifest `mean_height` at far). When both `wa0 > 0` and `wb0 > 0` (at S1's `[0.44, 0.54]` cut), `ea = wa0 + 0.5 * (ha - mean_h[first])`, `eb = wb0 + 0.5 * (hb - mean_h[second])`, `em = max(ea, eb)`, `ba = wa0 * max(ea - em + 0.05, 0)`, `bb = wb0 * max(eb - em + 0.05, 0)`, `t = (wa0 + wb0) / max(ba + bb, 1e-30)`, `wa = ba * t`, `wb = bb * t`; at far LOD (`ha == mean_h`, `hb == mean_h`) the blend collapses smoothly with M2's distance fade;
- the composite and `far_g` direct-light normaliser (S-GroundTex-6 E3):

  | Output | Formula |
  |---|---|
  | albedo | the function's mean albedo (`acc.xyz`) times `w0 + wa l1 / m1 + wb l2 / m2`; `l` a set's texel luminance (Rec. 709, linear), `m` its mean luminance from the manifest (at least 0.01; a pack below is refused) |
  | roughness | the function's mean roughness (`acc.w`) times the same blend of each set's texel roughness over its mean roughness (at least 0.02; a pack below is refused), clamped to 0.02 to 1 |
  | diffuse factor | `w0 + wa g1 + wb g2`, `g` the length of a set's sampled tangent normal (its direction times `rough_ao.g`) |
  | far normal length (`gnorm`) | `w0 + wa far_g[first] + wb far_g[second]`, `far_g` the set's 1 x 1 last-mip normal length from `set_aux2` (at least 0.01) |
  | direct-light diffuse ratio | `diffuse / max(gnorm, 1e-3)` on direct sun light only (`parts.dir * (dm * ml.diffuse)` in `fs_lit_atmo_view`; `select(ml.mul, ml.mul * ml.diffuse, g.mode.x == 0u)` in `fs_lit_view`), equal to `1.0` past the distance fade; ambient light and the albedo debug view take `1.0` (no diffuse factor) |
  | shading normal | the normalised `w0 n_geo + wa n1 + wb n2` |

  f0 and metallic come from LOOK-016. With the pack bound, REND-080's lit multiplier and today's detail octaves, normal and tone are not applied. Both lit entries (with and without the atmosphere) light the fragment with the shading normal; they form the climate albedo from it, and the multiplier divides by that albedo, so it cancels;
- off: the function off, the pack not bound, or a debug view other than the albedo view (which shows the lit albedo, as under REND-080): today's ground detail and REND-080's multiplier as before;
- cost: all ground shading (REND-044's share) at most 2.5 ms, the median at each of the 10 non-alpine poses of the ground baseline (REND-077), RTX, with REND-089's order. Measured on S-GroundTex-7 E1+E2 (`NVIDIA GeForce RTX 3080 Ti Laptop GPU`, 1440p, 3 rounds x 41 frames, Earth v5, `ground-1024` v2): all 10 non-alpine poses 1.766-2.208 ms and `alpine-300m-midday` 2.450 ms (11/13 <= 2.5 ms); `alpine-300m-sunset` 2.589 ms and `alpine-30m-midday` 2.991 ms (Earth v4/v5 flags 0/2,959 alpine nodes vs v3's 429/2,959; -0.389 ms faster than v4 `base-hb` 3.380 ms).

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

#### Scenario: Height blend preserves weights and collapses at far LOD
- **WHEN** two sets are active at S1's cut with heights `(h_a, h_b)` near and `(mean_h_a, mean_h_b)` past M2's distance fade
- **THEN** `wa + wb == wa0 + wb0` at every fragment (even near `r = 0.44` via the `1e-30` normalisation floor), direct-light diffuse ratio approaches `1.0` past the distance fade, and ambient light / albedo view take no diffuse factor
