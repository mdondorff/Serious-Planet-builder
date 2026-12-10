# Design: texture-pack (S-GroundTex-5 E3)
Agreed with sonnet-crusader (E1, the port) on 2026-12-10 before either codes; E1's change cites this note. IDs from the lead (2026-12-10): REND-090, BUILD-092, TEST-231, LOOK-016, ADR 0140.

## 1. The bind group (terrain bind group 0)
| Binding | Name | Type | Format (BC adapter) | Fallback (no BC) | Content |
|---|---|---|---|---|---|
| 8 | `albedo_height` | `texture_2d_array<f32>` | `Bc7RgbaUnormSrgb` | `Rgba8UnormSrgb` | rgb the albedo (sRGB); a the height, linear (BC7's sRGB leaves alpha linear) |
| 9 | `normal` | `texture_2d_array<f32>` | `Bc5RgUnorm` | `Rg8Unorm` | the tangent normal's direction x, y in [0, 1] -> [-1, 1]; z = sqrt(max(0, 1 - x^2 - y^2)) |
| 10 | the material uniform | uniform | - | - | REND-080's table; E1 adds per slot a second vec4 and per set constants (section 4) |
| 11 | `material_sampler` | sampler | filtering, repeat u and v, trilinear; no anisotropy (E5 measures it) | same | |
| 12 | `rough_ao` | `texture_2d_array<f32>` | `Bc5RgUnorm` | `Rg8Unorm` | r the roughness; g = AO x L (section 2) |
- One layer per set, the same layer order in all three, 1024 x 1024 with the full chain (11 levels); the layer order, each set's period in metres and mean roughness come from the pack manifest.
- The fallback is chosen at device creation (`TEXTURE_COMPRESSION_BC` absent: lavapipe in CI), decoded from the same pack at load (`bcdec_rs`, ADR 0140); the same bindings and the same shader; BC7 texels equal, BC5 within 1/255 (hardware may interpolate BC5 above 8 bits).
- Without a pack, one-layer 1 x 1 arrays of the same formats; the function stays off.

## 2. The normal's length in g (REND-087)
- BC5 holds the direction's x and y only; the shader rebuilds a unit direction. M2's shading (SPIKE-160 L11) takes the diffuse as tone x |n|, |n| the length of the blended, unnormalised tangent normals: the mips' averaging shortens them, which keeps the mean lit luminance over footprints (REND-087).
- So each mip texel stores L, the length of the box mean of the unnormalised tangent normals (at mip 0 the source's own length), folded into g: g = AO x L. The shader's tangent vector is (x, y, z) x g; tone x |blend| then is L11's shading with the AO applied.
- Without it, SPIKE-160's normalised-shading runs drifted -1 to -11 %; the gate is at most 2 % per set.

## 3. The pack (BUILD-092)
- `cargo xtask pack-assets` reads library sets (ADR 0139) through their manifests (CC0 1.0 only, sha256 checked) and writes a pack: `pack.toml` (version, size, mips, the sets in layer order with name, period, mean roughness, mean luminance (linear, Rec. 709, mip 0 after the flatten), the source manifest's archive sha256) and three files, `albedo_height.bc`, `normal.bc`, `rough_ao.bc` (a 32-byte header: magic, version, format, size, layers, mips; then the blocks layer by layer, level by level), each pinned by sha256 in `pack.toml`.
- Per set, in f32 linear before the mips: the albedo's low frequencies flattened (SPIKE-160 (F)); the normal map's mean x and y removed (T0); the height from Displacement (16-bit) to [0, 1]; roughness and AO as read. Mips are box means in linear light; L per texel from the unnormalised normals.
- The encoder: `intel_tex_2` 0.5.0 (ISPC, BC7 alpha profile "slow", BC5); offline only, never at runtime.
- Packs live in `SeriousPlanetData/library/packs/<name>/` (ADR 0121, 0139); the committed CI pack `tests/assets/ground-pack/` holds the five sets at 128 x 128 (8 levels), under 1 MB, and is the only pack bytes CI reads.

## 4. What E1 adds in the material uniform (agreed, specified in E1's change)
- Per material slot a second vec4 beside LOOK-015's (albedo, roughness): (f0, metallic, the set's layer index, flags), from LOOK-016; it replaces the spike's Earth-only slot-to-set map: +1 KB for 64 slots.
- Per set: the mean roughness, the mean luminance and the period in metres. Both levels come from the function's means and the sets' variation as ratios to their own means: the albedo is the function's mean albedo x the texel's luminance / the set's mean luminance, the roughness the function's mean roughness (REND-080's acc.w) x the texel's roughness / the set's mean roughness; no last-mip read, no set carries a colour of its own (E1, REND-091, `openspec/changes/material-port/`).

## 5. Oracles and bounds (TEST-231; set before the code)
| Oracle | Bound |
|---|---|
| decode of each BC7 level against its source level (albedo rgb in sRGB8, height) | RMS at most 4/255 a channel, p99 at most 16/255 |
| decode of each BC5 normal level | angle RMS at most 3 deg, p99 at most 8 deg |
| decode of each BC5 rough_ao level | RMS at most 4/255 a channel, p99 at most 16/255 |
| the pack's manifest | a changed byte, a missing file, a licence other than CC0, a set twice refused naming it |
| the CI pack | under 1 MB; binds on WARP and the fallback path (lavapipe) |
| the sprint's gate | REND-087 at most 2 % per set (the twin reading the decoded pack); E5-O5's bounds (the GPU against the twin on the decoded texels); M2 no slower than L11 (the RTX, a lead window) |
