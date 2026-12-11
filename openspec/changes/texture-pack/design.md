# Design: texture-pack (S-GroundTex-5 E3)
Agreed with sonnet-crusader (E1, the port) on 2026-12-10 before either codes; E1's change cites this note. IDs from the lead (2026-12-10): REND-090, BUILD-092, TEST-231, LOOK-016, ADR 0140.

## 1. The bind group (terrain bind group 0)
| Binding | Name | Type | Format (BC adapter) | Fallback (no BC) | Content |
|---|---|---|---|---|---|
| 8 | `albedo_height` | `texture_2d_array<f32>` | `Bc7RgbaUnormSrgb` | `Rgba8UnormSrgb` | rgb the albedo (sRGB); a the height, linear (BC7's sRGB leaves alpha linear) |
| 9 | `normal` | `texture_2d_array<f32>` | `Bc5RgUnorm` | `Rg8Unorm` | the tangent normal's direction, stereographic: p = (x, y) / (1 + z) stored as p / 2 + 1/2; decode p = 2c - 1, n = (2p, 1 - |p|^2) / (1 + |p|^2) |
| 10 | the material uniform | uniform | - | - | REND-080's table; E1 adds per slot a second vec4 and per set constants (section 4) |
| 11 | `material_sampler` | sampler | filtering, repeat u and v, trilinear; no anisotropy (E5 measures it) | same | |
| 12 | `rough_ao` | `texture_2d_array<f32>` | `Bc5RgUnorm` | `Rg8Unorm` | r the roughness; g = L (section 2; AO out of g, owner 2026-12-11) |
- One layer per set, the same layer order in all three, 1024 x 1024 with the full chain (11 levels); the layer order, each set's period (metres and `period_u` in 1/32 m, a multiple of 15), its bedded flag and mean roughness come from the pack manifest.
- The fallback is chosen at device creation (`TEXTURE_COMPRESSION_BC` absent: lavapipe in CI), decoded from the same pack at load (`bcdec_rs`, ADR 0140); the same bindings and the same shader; BC7 texels equal, BC5 within 1/255 (hardware may interpolate BC5 above 8 bits).
- Without a pack, one-layer 1 x 1 arrays of the same formats; the function stays off.

## 2. The normal's length in g (REND-087)
- BC5 holds the direction's stereographic projection only (5a); the shader decodes a unit direction. M2's shading (SPIKE-160 L11) takes the diffuse as tone x |n|, |n| the length of the blended, unnormalised tangent normals: the mips' averaging shortens them, which keeps the mean lit luminance over footprints (REND-087).
- So each mip texel stores L, the length of the box mean of the unnormalised tangent normals (at mip 0 the source's length after T0, at most 1: numerics review F2), stored as g = L. The shader's tangent vector is (x, y, z) x g; tone x |blend| then is L11's shading. AO is not stored (owner, 2026-12-11, section 5b).
- Without it, SPIKE-160's normalised-shading runs drifted -1 to -11 %; the gate is at most 2 % per set.

## 3. The pack (BUILD-092)
- `cargo xtask pack-assets` reads library sets (ADR 0139) through their manifests (CC0 1.0 only, sha256 checked) and writes a pack: `pack.toml` (version, size, mips, the sets in layer order with name, period_m, period_u, bedded, mean roughness, mean luminance (linear, Rec. 709, mip 0 after the flatten), the source manifest's archive sha256) and three files, `albedo_height.bc`, `normal.bc`, `rough_ao.bc` (a 32-byte header: magic, version, format, size, layers, mips; then the blocks layer by layer, level by level), each pinned by sha256 in `pack.toml`.
- Per set, in f32 linear before the mips: the albedo's low frequencies flattened (SPIKE-160 (F)); the normal map's mean x and y removed (T0); the height from Displacement (16-bit) to [0, 1]; roughness as read; AO read and validated, not stored (5b). Mips are box means in linear light; L per texel from the unnormalised normals.
- The encoder: `intel_tex_2` 0.5.0 (ISPC, BC7 alpha profile "slow", BC5); offline only, never at runtime.
- Packs live in `SeriousPlanetData/library/packs/<name>/` (ADR 0121, 0139); the committed CI pack `tests/assets/ground-pack/` holds the five sets at 128 x 128 (8 levels), under 1 MB, and is the only pack bytes CI reads.

## 4. What E1 adds in the material uniform (agreed, specified in E1's change)
- Per material slot a second vec4 beside LOOK-015's (albedo, roughness): (f0, metallic, the set's layer index, flags), from LOOK-016; it replaces the spike's Earth-only slot-to-set map: +1 KB for 64 slots.
- Per set: the mean roughness, the mean luminance, the period (`period_u`, 1/32 m, crusader 2026-12-10: M2's row spacing 13/15 of it is an integer) and the bedded flag (bit 0 of E1's `set_aux` flags). Both levels come from the function's means and the sets' variation as ratios to their own means: the albedo is the function's mean albedo x the texel's luminance / the set's mean luminance, the roughness the function's mean roughness (REND-080's acc.w) x the texel's roughness / the set's mean roughness; no last-mip read, no set carries a colour of its own (E1, REND-091, `openspec/changes/material-port/`).

## 5. Oracles and bounds (TEST-231; set before the code)
| Oracle | Bound |
|---|---|
| decode of each BC7 level against its source level (albedo rgb in sRGB8, height) | RMS at most 4/255 a channel, p99 at most 16/255 |
| decode of each BC5 normal level | angle RMS at most 3 deg, p99 at most 8 deg |
| decode of each BC5 rough_ao level | RMS at most 4/255 a channel, p99 at most 16/255 |
| the pack's manifest | a changed byte, a missing file, a licence other than CC0, a set twice refused naming it |
| the CI pack | under 1 MB; binds on WARP and the fallback path (lavapipe) |
| the sprint's gate | REND-087 at most 2 % per set (the twin reading the decoded pack); E5-O5's bounds (the GPU against the twin on the decoded texels); M2 no slower than L11 (the RTX, a lead window) |

### 5a. Bound moved after a result (lead, 2026-12-10)
- Reason: the three decode bounds above were set before data as proxies; the library's sets miss them at the encoder's best profile (intel_tex_2 0.5.0, BC7 alpha slow, BC5). The sprint gate rests on what they proxied: REND-087 per set with the decoded pack, E5-O5 on decoded texels, and the look.
- The decode bounds become a guard: each set's measured worst level (below) is its reference; a set fails when any figure is more than 10 % worse. Encoder regressions still fail.
- The synthetic fixtures stay structural (layout, mips, channels, rim); their BC7 figures are the encoder's worst cases (an independent gradient per channel; white noise), recorded as references, not quality targets.
- The references (worst level per set; BC7 and rough_ao in /255, the normal in degrees; the stereographic normal; Rasierklinge). The p99s in /255 are whole codes and get at least one code (`max(1.1 r, r + 1)`), else 10 % of a small one would pin one CPU's ISPC kernel (numerics review F1):

| Set | Size | BC7 RMS | BC7 p99 | Normal RMS | Normal p99 | rough_ao RMS | rough_ao p99 |
|---|---|---|---|---|---|---|---|
| Rock030 | 128 | 2.65 | 7 | 3.01 | 7.40 | 2.19 | 7 |
| Gravel026 | 128 | 4.84 | 13 | 2.54 | 5.05 | 2.23 | 5 |
| Snow006 | 128 | 1.20 | 3 | 0.58 | 1.79 | 0.71 | 2 |
| Grass004 | 128 | 4.18 | 11 | 1.05 | 2.01 | 1.50 | 4 |
| Ground037 | 128 | 3.18 | 9 | 0.73 | 1.27 | 1.13 | 3 |
| Rock030 | 1024 | 2.66 | 7 | 3.67 | 9.31 | 2.38 | 8 |
| Gravel026 | 1024 | 4.84 | 13 | 3.48 | 8.08 | 2.60 | 8 |
| Snow006 | 1024 | 1.20 | 3 | 1.51 | 3.96 | 0.96 | 3 |
| Grass004 | 1024 | 6.24 | 17 | 2.87 | 5.94 | 3.56 | 9 |
| Ground037 | 1024 | 5.09 | 15 | 2.94 | 6.21 | 2.19 | 7 |
| Grad (fixture) | 64 | 20.37 | 54 | 1.14 | 1.99 | 0.79 | 2 |
| Check (fixture) | 64 | 1.77 | 5 | 1.14 | 1.99 | 0.82 | 2 |
| Noise (fixture) | 64 | 29.25 | 99 | 1.14 | 1.99 | 0.81 | 2 |

- The normal encodings measured (lead's option (c)), worst level, normal RMS / p99 in degrees at 1024:

| Set | x, y (z rebuilt) | hemi-octahedral, turned 45 deg | stereographic |
|---|---|---|---|
| Rock030 | 4.61 / 16.36 | 3.83 / 10.67 | 3.67 / 9.32 |
| Gravel026 | 3.58 / 10.61 | 3.75 / 10.01 | 3.48 / 8.08 |
| Snow006 | 1.47 / 3.85 | 1.45 / 3.98 | 1.51 / 3.96 |
| Grass004 | 2.81 / 5.82 | 2.91 / 6.75 | 2.87 / 5.94 |
| Ground037 | 2.88 / 6.04 | 2.95 / 6.95 | 2.94 / 6.21 |

- No encoding brings every set inside 3 deg / 8 deg: at 1024 the residue is BC5's eight steps per block across mip 0's micro-relief, not the rim. Stereographic halves Rock030's p99; the lead adopted stereographic (2026-12-10) for one division and a dot in the decode; the 3 deg / 8 deg targets stay unmet at 1024 (Rock030, Gravel026) and the 1.1 x guard covers them.

### 5b. AO out of g (owner, 2026-12-11)
- REND-087 on the decoded 1K pack failed with g = AO_mip x L: rock +2.76 %, scree +5.33 % (1 km, 30 deg; the twin reading the pack). The cause: each level's mean AO times its normals' length; the mip-0 clamp is neutral, BC adds at most +0.15 points (`spikes/m2-cuts/results/results.md`, spike/e5-cuts).
- With g = L every set passes: rock +1.78, scree +1.05, grass -0.70, soil +0.76, snow -0.43 %, the mix -0.97 %; AO folded into the vectors before the mips left rock +2.07 %.
- The owner's look: `lanes/digest/sprints/S-GroundTex-5/e3-ao/` (product against g = L at 15 poses; up to +5.7 sRGB lighter at midday).
- AO in the pack: a linear BC7 `rough_ao` (r roughness, g L, b AO) at the same 1 B a texel doubled the roughness and L errors (1024, level 0, per channel: Grass004 r 7.92 g 6.58 /255; Gravel026 3.69 4.49), over TEST-231's references; so `rough_ao` stays BC5 (r roughness, g L) and AO stays in the library's sources for a later re-pack (indirect use: ambient x AO; the lighting epic after ground-textures, owner 2026-12-11): REND-090 names the path, a fourth one-channel BC4 array (0.5 B a texel) from the same sources, not measured here.
- REND-091's `rough_ao` line (g = L) is changed in the open change `ground-pack-source`'s MODIFIED block (one block per requirement across open changes).

