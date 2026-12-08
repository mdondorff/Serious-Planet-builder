## Why
The look loops of the ground textures (O3, O4) need to see the classifier and the sampling inputs without the picture's colour: which material dominates where, which way the shading normal points, how large a pixel's footprint is. The bench's quantities were only readable through the lit picture. Owner's P2 and P3 apply: the new colour function has an f64 twin and a compute-entry oracle.

## What Changes (E1 PR 2c)
- `ShadeView` gains `Material`, `ShadingNormal` and `Footprint` (names `material`, `normal`, `footprint`, indices 11 to 13), appended: no other view's index moves.
- `look::shading::endpoint_view_colour` (f64) and the shader's `endpoint_colour`: the dominant material's flat colour (six constants, the first of equal weights, black for none), `n / 2 + 1 / 2`, and a logarithmic footprint scale from 1 mm to 1 km.
- Shader: `GroundDetail` returns the six weights and the footprint; `ground_detail`'s early return for a strength of 0 stays for every other view and is skipped for the three new ones (so `material` and `normal` work with the detail off); both lit fragment stages (`fs_lit_view` in `terrain.rs`, `fs_lit_atmo_view` in `atmosphere.rs`) write the colour for modes 11 and up.
- Tests (TEST-216): tier A `crates/frame/tests/endpoint_views.rs`; tier B in `oracle_ground_shading.rs` against `ground_probe::probe_endpoint_colour`; tier C in `gpu_shading.rs` (the lit path without the atmosphere) and `gpu_bench.rs` (the atmosphere path).
- REND-075 and TEST-216; three poses of the committed bench file draw the views.

## Impact
- No other view's code path changes (the early return is unchanged for them and the new fields are stored, not read, by them); the goldens and the tests of the other views pass unchanged, no golden candidate. The viewer's J cycle is unchanged (the views are reached by `view` in a poses file or a look).
- Cost: `GroundDetail` grows by seven floats; `endpoint_colour` runs only in modes 11 and up.
- Not in this change: the viewer's key for the views; GEN-074's text names the driver views' indices 7 to 9, the real ones are 6 to 8 (an old error, not touched here).

## Earth-specific values (ADR 0108 points 1 and 4)
None: the palette and the footprint scale are false-colour conventions of a debug view.

## Test fixtures
New tests only; nothing existing is relaxed.
