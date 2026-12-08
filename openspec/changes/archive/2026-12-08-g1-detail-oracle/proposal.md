## Why
Owner's P2 and P3 (2026-12-07): every new WGSL function has a compute-entry oracle with a declared bound; the ground detail's noise is tested only through pictures today. E1 PR 1 gave the material weights and the driver reads theirs; this change gives one octave of the detail (`gd_octave`, the noise the LOD seam work of SPIKE-157 ruled out as a cause) its twin and its oracle.

## What Changes (E1 PR 2b)
- `crates/frame/src/look/detail.rs` (new): the f64 twin of `gd_octave` with `gd_plane`, `gd_shear` and `gd_finish`, and five tier-A property tests (corner range and plane bounds, world anchoring, the gradient equals the derivative on every plane, continuity across cell edges, footprint fade).
- `planet_render::ground_probe::probe_detail_octave`: a compute entry that calls the shader's own `gd_octave`; the probe's record grows to five `vec4` (the weights and the driver probes pad to it).
- Tier-B tests in `oracle_ground_shading.rs`: 3,000 random cases and a footprint sweep against the twin under bounds derived in the spec and declared in the test header before the cases, in two domains of the offset (near, 32 lattice units: value 1e-4, gradient 5e-4; far, 256 lattice units, 8 m at shift 0: 5e-4 and 3e-3).
- REND-076 and TEST-217.

## Impact
- No change of the product shader (`terrain.rs`, `atmosphere.rs`, `compact.rs`), of any golden or look; the probe is a test entry appended to the shader text.
- Not in this change: the wrapper `ground_detail` (node anchor, `fwidth` footprint, material sums) and the endpoint views (dominant material, shading normal, footprint): REND-075 and TEST-216, the next change.

## Earth-specific values (ADR 0108 points 1 and 4)
None: the octave is dimensionless lattice arithmetic over the 1/32 m cell of the node record.

## Test fixtures
New tier-A tests in `look/detail.rs`; two tier-B tests; the existing oracles are unchanged and still pass with the longer probe record.
