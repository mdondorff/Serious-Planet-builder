## Source
- SPIKE-163 (S-GroundTex-5 E4), `spike/look-layers` e22b318b9 (main 073e0d79f merged); results `spikes/look-layers/results/results.md` on that branch.
- The spike's three layers run in the twin (`crates/app/examples/ground_reqs/e4.rs`) and the shader (`crates/render/src/m2.wgsl`) behind spike switches, off by default.

## Decisions
- The height blend: `b_i = w_i max(a_i - max(a) + d, 0)`, `a_i = w_i + k (h_i - mean_i + 0.5)`, renormalised to `w_a + w_b`.
  - Centred heights (`- mean_i`): uncentred, rock + grass drifted +20.7 % (REND-087); centred at k 1, +2.2 to +2.8 %; centred at k 0.5, +1.3 to +1.5 %.
  - Spread-normalised heights were worse (+3.2 %); not ported.
  - Defaults `d` 0.05, `k` 0.5: REND-083 (c) local p90 0.65 m, rock + grass drift +1.39 % with the other layers on.
  - Applied only where both sets are read (`w_a > 0` and `w_b > 0`); weights 0 and 1 untouched.
- The height: the albedo fetch's alpha (E3's height, linear), carried in `E5Sample.h` through the planes (`e5_cell_f`), the taps (`e5_m2_f2`), the tap and distance fades and the face mix; no extra texture read.
- The mean height per set: a pack manifest value (`mean_height`, BUILD-092) in `set_aux`; the spike's top-mip alpha read (`e4_mean_h`) is replaced.
- The meso-normal: 2D value noise on the face plane (`e4_noise_grad`, analytic gradient), 4 m and 1.3 m octaves (cells 128 and 42 in 1/32 m), heights c / 4, faded by the footprint as `e5_noise`; the gradient is projected on the shading normal's tangent plane; the strength is the sum of the two sets' weights times each material's meso strength.
- The macro layer: `1 + a (0.7 n48 + 0.3 n16)` from `e5_noise` (cells 1536 and 512 in 1/32 m), on the composite's albedo; zero mean at every range.
- Cube edges: the meso and macro fields are evaluated on both faces inside a 96 m band and cross-faded by the edge distance, as the sets are (REND-086).
- The spike's 3D world noise (the twin) and the shader's 2D face-plane noise differ in form; the port's oracle twin uses the shader's 2D form.

## Code mapping (spike -> product)
| Spike piece | Product | Note |
|---|---|---|
| `E5Sample.h` and its plumbing (m2.wgsl) | as is | no extra read |
| `e4_height_blend`, `e4_noise_grad`, `e4_fields`, the composite in `ground_sets` (m2.wgsl) | as is | constants become uniform reads |
| `E4_HB_D`, `E4_HB_K`, `E4_MACRO` constants and the env override in `terrain.rs::ground_sets_source` | LOOK-017 `blend_d`, `blend_k`, `macro` per body, in the material uniform (the flags vec4's spare lanes or one new vec4) | the env override is dropped (CON-04) |
| `E4_MESO`, `E4_MESO_SETS` (a set-index mask) | LOOK-017 `meso` per material (0 to 1) in `slot_aux.w` (spare), summed with the slots' weights per layer like the sets | the mask is dropped |
| `e4_mean_h(k)` (top-mip alpha read) | `set_aux` lane from the manifest's `mean_height` (BUILD-092, pack version 2: the mean of the f32 linear height at mip 0) | `set_aux.w`'s bits stay the bedded flag |
| `E4_MEANG` and the spike's `set_aux.w` packing of mean_g | only if the owner keeps it at D1: a look switch and a `set_aux` lane from the manifest's `mean_g` | else dropped |
| `ground_reqs` `e4-edge`, `e4-drift`, `e4-blend` | tier-B oracles from compute entries against CPU twins (TEST-232's form), tier A for the keys and the packing | the gate's twin bars stay on the spike's tool |
| `crates/render/src/e5lib.rs`, `crates/app/examples/ground_reqs/*`, `bcdec_rs` | not ported | spike tooling |

## Uniform packing (LOOK-017's keys: `blend_d`, `blend_k`, `macro` per body, `meso` per material)
| Field | Home |
|---|---|
| `blend_d`, `blend_k`, `macro` per body | a new vec4 after `set_aux` (with one spare lane), or the flags vec4's lanes z and w plus one |
| `meso` per material | `slot_aux.w` (today 0) |
| mean height per set | `set_aux` (a fourth float: `set_aux.w` holds the bedded bit; the period moves to an integer lane or the mean height takes a new vec4 per set) |

## Tests (TEST-234)
- Tier A: the keys' defaults, ranges and refusals; the look schema's migration; the uniform packing (values at their offsets).
- Tier B: the blend formula against f64 (weights 0 and 1 exact, the sum within 1e-6, the slope bound); the noise gradient against a CPU twin of the 2D face-plane noise (finite differences within a derived bound); the composite with the layers against the CPU composite within TEST-232's bounds plus the layers' terms.
- The gate (twin): REND-083 (c) local form at most 1 m p90 on the ramp (SPIKE-163 defines the form: the runs where the blended rock share is between 0.1 and 0.9; the row-mean form stays about 40 m for any blend); REND-087 at most 2 % per set at 30 degrees; REND-081, 082, 084 to 086 no worse.
- The RTX cost: at most 0.4 ms over E1 at the 13 poses.

## Open at D1
- The RTX cost of the layers (SPIKE-163's window, after the owner's flight).
- The look: the 13 stills and the descents (E1, E4, E4 with mean_g), and the owner's flight of 2026-12-11.
- REND-081, 082, 084 to 086 with the layers on the twin (not run on the spike).
- The flat rock and scree drift (+8.45 / +4.90 % at slope 0) is not carried by these layers; a per-set, per-level gain from the pack would cancel it (the owner's finding).
