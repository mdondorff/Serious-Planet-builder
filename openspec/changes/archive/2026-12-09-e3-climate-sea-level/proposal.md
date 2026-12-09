## Why
S-GroundTex-2 E3 [ground-textures O2], lead order #217 (owner, 2026-12-08, ground-textures epic D3: the climate at sea level). The tile's climate block stores the temperature at the height of the bake's lattice, read bilinearly at nine points per tile edge. At a coast or a knee of the lapse (the `max(h, 0)` of the climate's own lapse rate) the nine points sample the knee at the tile's own spacing, so the iso-lines of the temperature move by hundreds of metres from one level to the next (SPIKE-156). The block stores the temperature at sea level instead and the fragment applies the lapse with its own height.

## What Changes
- GEN-220 (added): the climate block's temperature is T0, the temperature at sea level; the temperature at height `h` above the datum is `T0 - LAPSE_C_PER_KM * max(h, 0) / 1000` (`planet_generators::global::LAPSE_C_PER_KM`, 6.5, the constant `temperature_c` already uses). The fragment (`tile_climate`) and the CPU query (`ClimateTexture::sample_at`) apply it with the same constant (CON-28); the shader gets the constant from the Rust one.
- GEN-021 (modified): the temperature channel is T0; a bake's lattice temperature is converted to T0 at the read (`T + LAPSE * max(e, 0) / 1000` per lattice sample, `e` the elevation the source gives, the relief scale included); a field without a bake takes T0 from its seed and directions. `CLIMATE_VERSION` 2 and `HEIGHT_CLIMATE_VERSION` 2: every mesh key changes.
- TEST-220 (added): tier A (T0 is height independent; the bake's conversion; the identity `T0 - lapse = temperature_c`; the iso-line shift per level pair on the knee fixture under 5 m, with the old construction measured as the non-vacuous case) and tier B (the shader's T within 0.01 K of the twin, a compute entry).
- The coupled lens (VIEW-053) stores its colour plus the lapse of its own height, so the lens still shows its value.
- Known-answer climate hashes and the version word are re-recorded; the temperature view's and the lit goldens change by the lapse applied at the fragment (a declared change, `golden-review`).

Expected golden changes:
- lit_orbit_ev15: the lit orbit view takes the temperature at the fragment's own height (GEN-220) where it took the block's interpolated, height-made value; alpine ground and the snowline move
- lit_orbit_ev_bands: the same, in the exposure bands view
- lit_orbit_temperature_ev15: the temperature view shows the fragment's temperature with the lapse of its own height
- sky_orbit_ev15: the sky view's terrain below it is the lit orbit view
- water_class_orbit: the water-class view's lit ground beside the water takes the same fragment temperature

Bound tests:
- lit_orbit_ev15: oracle_all::oracle_climate::the_shaders_climate_matches_the_twin_at_the_texel_centres_at_every_height, oracle_all::oracle_climate::the_shaders_climate_matches_the_twin_between_the_texels_and_at_the_border
- lit_orbit_ev_bands: oracle_all::oracle_climate::the_shaders_climate_matches_the_twin_at_the_texel_centres_at_every_height, oracle_all::oracle_climate::the_shaders_climate_matches_the_twin_between_the_texels_and_at_the_border
- lit_orbit_temperature_ev15: oracle_all::oracle_climate::the_shaders_climate_matches_the_twin_at_the_texel_centres_at_every_height, oracle_all::oracle_climate::the_shaders_climate_matches_the_twin_between_the_texels_and_at_the_border
- sky_orbit_ev15: oracle_all::oracle_climate::the_shaders_climate_matches_the_twin_at_the_texel_centres_at_every_height, oracle_all::oracle_climate::the_shaders_climate_matches_the_twin_between_the_texels_and_at_the_border
- water_class_orbit: oracle_all::oracle_climate::the_shaders_climate_matches_the_twin_at_the_texel_centres_at_every_height, oracle_all::oracle_climate::the_shaders_climate_matches_the_twin_between_the_texels_and_at_the_border

## Impact
- Specs: generator-pipeline (GEN-021, GEN-220), testing (TEST-220). Code: `crates/generators/src/{global,climate,coupled}.rs`, `crates/render/src/{compact,ground_probe}.rs`, `crates/app/src/materialbench.rs` (the twin of the shader's reads), tests.
- Not in this change: the fine-channel atlas (E4), the temperature view's own range, the normals (E1/E2).

## Recorded for the archive
- Merged in #1938; the owner blessed the ten golden candidates (five orbit views on WARP and llvmpipe) in a `/bless` session on 2026-12-09 (commit 372b1729d, squashed into 65a95685a).
- Limit 1: the gate fixture is a coast rising 1:1 to 300 m (0.58 m per level pair against the bound of 5 m), not a `lod-step` variant of the ramp.
- Limit 2: on the gentle `lod-step` ramp (about 0.4 K per km) the block's f16 step (0.0156 K above 16 C) moves an iso-line by up to about 8 m per level pair (measured once, not asserted); the 5 m bound holds where the lapse is steep.
- O3 candidate (the owner tracks it): a finer T0 encoding, a u16 fixed point in the same two bytes instead of f16, would remove limit 2.
