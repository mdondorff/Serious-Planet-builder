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
