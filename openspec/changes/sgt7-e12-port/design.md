# Design: sgt7-e12-port

## 1. Material Uniform Layout (`set_aux2`)
`MaterialTable` (`crates/frame/src/surface_material.rs` and `crates/render/src/material.rs`) appends `set_aux2: array<vec4<f32>, 8>` immediately after `set_aux: array<vec4<f32>, 8>` (`SET_AUX2_VEC4 = SET_AUX_VEC4 + MAX_LAYERS`, growing `MATERIAL_TABLE_BYTES` from 14,752 B to 14,880 B, well under WebGPU's 16,384 B minimum uniform limit):
- `set_aux2[k].x = mean_height` (from pack manifest v2, `[0, 1]`)
- `set_aux2[k].y = far_g` (from pack manifest v2, `[0.01, 1.0]`, the 1x1 last mip's `g = L`)
- `set_aux2[k].z = 0.0`, `set_aux2[k].w = 0.0`

Using dedicated `f32` lanes avoids bit-packing into `set_aux[k].w` and eliminates both load-time BC7 decode and per-pixel last-mip texture fetches (`e5_nrtop`).

## 2. Spill Fix, Height Blend & `far_g` Normaliser (`m2.wgsl`, `terrain.rs`, `atmosphere.rs`, `material.rs`)
1. **Spill fix (`REND-091`):** `E5Frag` drops `tvx: array<vec3<f32>, 4>` and `tvy: array<vec3<f32>, 4>` (which caused 80 B/thread of local memory at 168 registers) and stores `pu = up - nrm * dot(up, nrm)`. Each active vertical tap rebuilds its two plane axes via `e5_vaxes(f, cs)` with identical arithmetic.
2. **Height blend at S1's cut (`REND-091`):**
   - `m2_ah` reads `vec4<f32>` from `albedo_height` (alpha is height); `E5Sample` carries `h: f32` blended with the same plane weights, variance-preserving gain, hex weights, and distance fades (`e5_far` sets `s.h = e2_mean_h(k)`).
   - `ground_sets` samples `sa` (if `b.wa > 0`) and `sb` (if `b.wb > 0`). When both are active, it computes:
     - `ea = b.wa + 0.5 * (sa.h - mean_h(first))`
     - `eb = b.wb + 0.5 * (sb.h - mean_h(second))`
     - `em = max(ea, eb)`
     - `ba = b.wa * max(ea - em + 0.05, 0.0)`, `bb = b.wb * max(eb - em + 0.05, 0.0)`
     - `t = (b.wa + b.wb) / max(ba + bb, 1e-30)`, `wa = ba * t`, `wb = bb * t`.
   - At far LOD (`tf == 1`), `sa.h == mean_h(first)` and `sb.h == mean_h(second)`, so `ea == b.wa`, `eb == b.wb`, and the blend smoothly collapses with M2's distance fade without popping over LOD 6.5-8.
3. **`far_g` normaliser (`REND-091`):**
   - `e5_far(k, nrm)` sets `s.n = nrm * e5_far_g(k)` (no texture fetch).
   - `ground_sets` computes `gnorm = w0 + wa * far_g[first] + wb * far_g[second]` alongside `diffuse = w0 + wa * length(sa.n) + wb * length(sb.n)`.
   - `MaterialLit` returns `(mul, rough, normal, diffuse)` where `mul = gs.albedo / gbase` and `diffuse = gs.diffuse / max(gs.gnorm, 1e-3)` (`1.0` when the pack is unbound or the material function is off).
   - In `fs_lit_atmo_view`: `amb = parts.amb * dm`, `dir = parts.dir * (dm * ml.diffuse)`.
   - In `fs_lit_view`: `let mul = select(ml.mul, ml.mul * ml.diffuse, g.mode.x == 0u);`.
   - Past the distance fade (`tf == 1`), `diffuse == gnorm` so the direct-light factor is exactly `1.0`, and ambient light / albedo view take no diffuse factor (`1.0`).

## 3. Per-Tile One-Material Flag (`REND-094`)
- **Word layout (`tile_refs[node].w`):** bit 29 `NODE_ONE_MATERIAL_BIT`, bits 16..21 material slot (`0..63`).
- **Sound CPU bounds (`crates/frame/src/one_material.rs`):**
  - `TileDriverRanges::from_compact_tile(tile)` summarizes a `CompactTile` once (~80 B):
    - **Slope cosine:** computes the unit mean `m` of all fine + parent unit normals, half-angle `phi = max_i acos(clamp(n_i . m, -1, 1))`, direction spread `alpha = max_ij acos(clamp(d_ij . up_center, -1, 1))`, and central angle `theta = acos(clamp(m . up_center, -1, 1))`. Because a circular cone around `m` is convex and scale-invariant, every bilinear interpolation, normalization, and fine/parent morph stays in the cone; by the spherical triangle inequality, `slope_cos` lies strictly in `[cos(min(pi, theta + phi + alpha + eps)), cos(max(0, theta - phi - alpha - eps))]` (or `[-1, 1]` if `cos(phi) <= 0`).
    - **Height:** `[min, max]` over all `(cells + 1)^2` fine heights (morph averages even vertices, staying inside the convex hull).
    - **Climate:** `[min, max]` of the 9x9 `climate_words` temperature and precipitation; lapse subtracts `lapse_c(h_max)` from `temp_min` and `lapse_c(h_min)` from `temp_max`.
    - **Drivers & channels:** `[min, max]` of the 9x9 `driver_words` (`soil`, `moisture`, `insolation`) and `channel_words` (`fill`, `erosion`).
  - **Plan-time exclusions & unions:**
    - Lake nodes (`plan.water` with `wn.lake == true` or `NODE_LAKE_BIT` in `part.node_words`) are never flagged (lake cover reads the water mask).
    - Previewed nodes (`node.preview` or `node.state == TileState::Previewed`) are never flagged (live edit preview overrides `tile_normal`).
    - Nodes with fine-channel atlas entries (`plan.channel_atlas`) union the decoded atlas `(soil, fill, erosion)` ranges (cached when `texels` are uploaded; conservatively unflagged if an atlas node has unseen texels).
    - `liquid_depth_m` is `[max(sea_lo, fill_lo), max(sea_hi, fill_hi)]`; `height_m` is `[h_lo - water_level_m, h_hi - water_level_m]`; `breakup` is `[0, 1]`.
  - **Interval evaluation (`weight_bounds`):** exact unimodal trapezoid bounds (`trap_range`) + monotonic interval bounds on overlays, substrates (`p_lo / max(p_lo + sum_{j!=i} p_j_hi, 1)`), and fallback. If any material slot `s < 64` has `lo >= 1.0 - 0.005`, set `NODE_ONE_MATERIAL_BIT | (s << 16)`.
  - **Live-viewer performance:** `TerrainRenderer` caches `TileDriverRanges` alongside resident tile slots on upload (cleared on `forget`), so `window.rs` looks up ranges in O(1) without rebuilding `CompactTile` on the frame thread; `stills`/`litperf` compute and cache on demand from `HeightField`.

## 4. Earth Preset v5 & `SCHEMA_VERSION` 4 -> 5 (`WDEF-002`, `WDEF-021`)
- `SurfaceMaterialTable::earth_v4()` preserves the exact v4 table.
- `SurfaceMaterialTable::earth()` (v5) modifies `earth_v4()` in three places:
  1. `shore` (id 6): `height_m [-2.0, -1.5, 1.5, 3.0]` k=1.0, `liquid_depth_m [-inf, -inf, 0.0, 1.0]` k=0.0; `seabed` (id 7): `liquid_depth_m [0.0, 1.0, inf, inf]` k=0.0. Across `liquid_depth_m = d in [0, 1]` at sea level (`h = -d`), `height_m + k*(br - 0.5) >= -1.5` for all `br in [0, 1]`, so `shore + seabed = (1 - d) + d = 1.0` with zero soil fallback leak.
  2. `sand` (id 5): `precipitation_mm [-inf, -inf, 250.0, 900.0]` k=150.0 (matching `grass`'s `k = 150.0`).
  3. `forest` surface-type rule: `bias = { moisture: 0.2 }`, `scale = { 10 (forest): 2.0 }`.
- `MIGRATIONS` adds `Migration { from: 4, apply: write_earth_v4 }` using `entry(b).or_insert_with(...)` so v1-v3 files keep `earth_v3` written by step 3->4, table-less v4 files receive `earth_v4`, and explicit tables are preserved.

## 5. Verification & Measurements
- **Register / local-memory refactor (`ground_sets`):** collapsing `sa` immediately into 6 scalars (`sa_lum, sa_rough, sa_n, ea`) and deferring `w0`/accumulators past `e5_sample_f(b.second, ...)` eliminated the `+80 B local` spill observed in `spike/sgt6-e12-look` (`base-hb`: `168 regs, 80 B local, 182,272 B`).
- **`BUILD-093` `shader-stats`** (`NVIDIA GeForce RTX 3080 Ti Laptop GPU`, driver `621.01`, naga `30.0.1`, `terrain-compact-lit-atmosphere-dcb1d51235dd2324.wgsl`, `SURFACE_MATERIAL=1`):
  - `vs+fs_lit_atmo` FS: **`168 regs, 0 B local, 0 B stack, 181,632 B`**; VS: `116 regs, 0 B local, 0 B stack, 42,112 B`.
- **`REND-077` 3-round RTX timing** (`2560x1440`, `s9-bench-c1`, `--rivers off`, `--ground-pack sgt7-ground-1024-v2`, Earth v5):
  - 11/13 poses `<= 2.50 ms`: `alpine-300m-midday 2.450`, `hills-300m-midday 2.100`, `hills-300m-sunset 1.946`, `hills-30m-midday 2.208`, `piedmont-300m-midday 1.826`, `piedmont-300m-sunset 1.852`, `piedmont-30m-midday 2.016`, `coast-300m-midday 1.920`, `coast-300m-sunset 1.766`, `coast-30m-midday 1.817`, `coast-300m-west 2.096`.
  - Remaining 2 alpine poses: `alpine-300m-sunset 2.589 ms` (`+0.089 ms`), `alpine-30m-midday 2.991 ms` (`+0.071 ms` over S-GT-6 v3's `2.92 ms`; `-0.389 ms` faster than v4 `base-hb 3.380 ms` and `-0.087 ms` faster than v4 `base-nohb 3.078 ms` — Earth v4/v5 flags `0/2,959` alpine nodes vs v3's `429/2,959`).
- **Functional & numeric checks:**
  - `REND-083 (c)` rock/grass transition: median **`0.150 m`**, p90 **`0.350 m`** (`<= 1.0 m`).
  - `REND-087` rock-grass mix (1 km, 30 deg, 2 mm -> 100 m): decoded-pack twin **`+1.34 %`** on CI-128 (`<= 2.0 %`, shader-aligned `diffuse` formula; **`+0.89 %`** on 1024 v2 vs `+1.00 %` without E3 `far_g`); post-filter stereographic `m2_twin` E2 HB delta **`+0.18 %`** on CI-128 (`-0.02 %` on 1024 v2; isolates pre-existing `REND-090` stereographic bilinear Jensen bias `+4.71 %` on `Rock030` mip 0).
  - `TEST-238` CPU fuzz: `2,103/3,840` tile-rule-sea cases flagged, `473,175` sampled points, **`0 violations`** (`>= 0.005`).
  - `TEST-238` 13-pose flag parity: **`0 px > 2/255`** (`max_diff = 0/255`).
  - `TEST-239` LOD 6.5-8 no-pop (`150 -> 950 m`): central luma `134.94 -> 134.42 -> 134.62 -> 135.12 -> 135.56 / 255` (max step `0.52/255`).
