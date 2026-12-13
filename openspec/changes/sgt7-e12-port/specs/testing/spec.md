## ADDED Requirements

### Requirement: TEST-238 Per-tile one-material flag is tested by CPU fuzzing and 13-pose parity
REND-094 SHALL be tested at tier A for interval bounds (`trap_range`, `weight_bounds`), spherical-cone slope containment (including sharp ridges and fine/parent morphs), lake/preview exclusions, `node_words` sea-level decoding (including `plan.water = None` with `NODE_SEA_BIT` and dropped sea levels with `NODE_SEA_BIT == 0`), and a CPU fuzz sweep confirming zero violations (`>= 0.005` second-material weight at any point of any flagged tile); and at tier C on 13 poses comparing flag-on against flag-off renders (`0 px > 2/255`).

Verify: A, C
Status: active
Source: S-GroundTex-7 E1 (docs/milestones/S-GroundTex-7.md, docs/archive/S-GroundTex-6/E1-record.md), REND-094, REND-092
Detail:
- tier A (`crates/frame/tests/one_material.rs`): trapezoid interval exactness, interval weight bounds enclosing point weights across all Earth v5 rules, sharp-ridge spherical-cone bound (`+-35 deg` normals whose midpoint has `slope_cos = 1.0`), lake and preview exclusions, `apply_one_material_flags` decoding `sea` from `part.node_words` + `part.table` (with `plan.water = None` and with dropped sea levels), and CPU fuzz across multi-level tiles, rules, and sea levels (`0` violations `>= 0.005` across 473,175 sampled points);
- tier C (`crates/render/tests/gpu_one_material_and_nopop.rs`): 13 synthetic poses on `Reference(1)` (store-free CI suite covering alpine, hills, piedmont, coast, and arid climates with the CI ground pack bound) rendered with `apply_one_material_flags` vs `clear_one_material_flags`, asserting `0` pixels differ by more than `2/255` (measured `max_diff = 0/255`, `858/3,492` nodes flagged); RTX `ground-baseline` 13 poses are measured separately under REND-077.

#### Scenario: CPU fuzz and 13-pose parity
- **WHEN** the CPU fuzz suite samples flagged tiles and the tier-C test renders 13 poses with the flag on and off
- **THEN** CPU fuzz reports `0` violations `>= 0.005` and every pose reports `0` pixels differing by more than `2/255`

### Requirement: TEST-239 Height blend, far normaliser, and Earth v5 metrics are tested
REND-091's height blend and `far_g` direct-light normaliser and WDEF-021's Earth preset v5 SHALL be verified against `REND-083 (c)` (`<= 1 m` rock/grass transition width), `REND-087` (`<= 2 %` rock-grass mix drift from 2 mm to 100 m on a 1 km, 30-degree patch), LOD 6.5-8 no-pop altitude sweep, M2 composite oracle (`oracle_m2.rs`), Earth v5 shallow-water/sand/forest tests, and `REND-077` RTX ground-baseline timing (`<= 2.5 ms` at the 10 non-alpine poses, REND-091; all 13 poses reported).

Verify: A, B, C
Status: active
Source: S-GroundTex-7 E1 & E2 (docs/milestones/S-GroundTex-7.md, docs/archive/S-GroundTex-6/{E2,E3}-record.md), REND-091, REND-083, REND-087, REND-077, WDEF-021, BUILD-093, ADR 0142
Detail:
- tier A (`crates/render/tests/ground_metrics.rs`):
  - `REND-083 (c)`: rock/grass local transition width on a 10 m ramp with E2 height blend (`k = 0.5, d = 0.05`) <= 1.0 m (measured median 0.150 m, p90 0.350 m over 24 transects);
  - `REND-087`: rock-grass mix direct-light luminance drift over 2 mm..100 m on a 1 km, 30-degree patch with 24 m + 6 m break-up, E2 height blend, and E3 `far_g` normaliser <= 2.0 % on the S-GroundTex-5 design 5b decoded-pack twin (measured +1.34 % on CI-128 with shader-aligned `diffuse`; +0.89 % on 1024 v2); plus post-filter stereographic `m2_twin` E2 HB delta check (<= 0.5 %, measured +0.18 % CI-128, -0.02 % 1024 v2);
- tier A (`crates/frame/tests/one_material.rs`, `crates/world-def/tests/surface_material.rs`): Earth v5 shallow-water overlap (zero soil leak across `0.0..1.0 m`), sand `k = 150`, and `forest` surface-type rule targeting `forest` (id 10);
- tier B (`crates/render/tests/oracle_m2.rs`): `E5Sample.h` propagation, height-blend composite with `1e-30` normalisation floor (including near `r = 0.44` isoline), and `diffuse / max(gnorm, 1e-3)` within derived bounds;
- tier C (`crates/render/tests/gpu_one_material_and_nopop.rs`): LOD 6.5-8 altitude sweep (`150..950 m`) shows smooth central luminance with no pop (max adjacent step 0.52/255);
- reference machine (`BUILD-093` example counts, ADR 0142: `NVIDIA GeForce RTX 3080 Ti Laptop GPU`, driver `621.01`, naga `30.0.1`, `fs_lit_atmo`, `SURFACE_MATERIAL=1`): `168 regs, 0 B local, 0 B stack, 181,632 B`; `REND-077` 3-round RTX timing (1440p, `ground-1024` v2, Earth v5): 11/13 poses <= 2.5 ms (all 10 non-alpine 1.766-2.208 ms + `alpine-300m-midday` 2.450 ms), `alpine-300m-sunset` 2.589 ms, `alpine-30m-midday` 2.991 ms.

#### Scenario: Transition, drift, and no-pop
- **WHEN** the rock/grass transition ramp, 1 km 30-degree rock-grass drift patch, and LOD 6.5-8 altitude sweep run
- **THEN** transition median is `<= 1.0 m`, decoded-pack mix drift is `<= 2.0 %`, and the LOD 6.5-8 sweep shows no pop

## MODIFIED Requirements

### Requirement: TEST-231 The pack command and the ground texture format are tested against decode references
The pack command (BUILD-092) and the format (REND-090) SHALL be tested at tier A on fixture sets and on the committed CI pack (manifest version 2), and locally on the library's sets, against the decode references below (bound moved after a result, lead 2026-12-10): the decode of every level against its source level no more than 10 % worse than its set's reference, the manifest's refusals (including version 1 refusal naming `cargo xtask pack-assets` and out-of-range `mean_height` / `far_g`), and the CI pack's size; and at tier C the CI pack bound on the BC path and on the fallback path.

Verify: A, C
Status: active
Source: Lead 2026-12-10 (S-GroundTex-5 E3, order #243; IDs), S-GroundTex-7 E1 (pack manifest v2), BUILD-092, REND-090, ADR 0140
Detail:
- the figures per set, its worst level: BC7 albedo and height RMS and p99 (/255, all four channels); the BC5 normal direction's angle RMS and p99 (degrees); BC5 rough_ao RMS and p99 (/255); each RMS and degree figure at most 1.1 x its reference, each p99 in /255 (whole codes) at most max(1.1 x, + 1 code); a set or size without a reference fails;
- the bounds set before data (BC7 4/255 and 16/255, the normal 3 and 8 degrees, rough_ao 4/255 and 16/255) stay the targets; the library misses them at 1024: BC7 RMS Grass004 6.24, Ground037 5.09, Gravel026 4.84, BC7 p99 Grass004 17; the normal Rock030 3.67 / 9.31 deg, Gravel026 3.48 / 8.08 deg; rough_ao RMS Gravel026 4.05; at 128 BC7 RMS Gravel026 4.84 and Grass004 4.18;
- the library sets are checked at 128 and 1024 by an ignored test that reads `SeriousPlanetData/library` (ADR 0139);
- the references (worst level per set; intel_tex_2 0.5.0's profiles of BUILD-092; the stereographic normal; mip 0 at most unit length; Rasierklinge, 2026-12-10):

| Set | Size | BC7 RMS | BC7 p99 | Normal RMS (deg) | Normal p99 (deg) | rough_ao RMS | rough_ao p99 |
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

- the fixtures' BC7 figures are the encoder's worst cases (an independent gradient per channel; white noise), not quality targets;
- the tests decode with `bcdec_rs` and compare with the pack command's own pre-encode levels; they check decode error, never the encoder's bytes (ADR 0140: the ISPC kernels may differ by CPU target);
- the CI pack: under 1 MB in all, manifest version 2 (`mean_height` in `[0, 1]`, `far_g` in `[0.01, 1.0]`), its sha256 values equal `pack.toml`'s, the five sets and eight levels present; `GroundPack::load` refuses `version = 1` naming `cargo xtask pack-assets` and refuses out-of-range `mean_height` or `far_g`;
- tier C: on WARP the arrays bind at 8, 9 and 12 with BC and with the fallback, and a compute entry reads equal BC7 texels from both and BC5 texels within 1/255; without a pack the 1 x 1 arrays bind and the function stays off.

#### Scenario: References on fixtures
- **WHEN** fixture sets with a gradient, a checker, a noise albedo and a bumpy normal map are packed at size 64
- **THEN** every set's worst figures are at most 1.1 x their recorded references, the test prints each worst value, and two runs give the same bytes

### Requirement: TEST-232 The ported ground textures are tested against the CPU, off and on
REND-091 SHALL be tested before its WGSL is written (Detail):
- the set sums, the blend, M2's sampling (including `E5Sample.h` height), and the composite (height blend at S1's cut and `diffuse / max(gnorm, 1e-3)`) at tier B, against CPU twins from compute entries;
- the uniform's packing (including `set_aux2` `mean_height` and `far_g`), the refusals and the off path's source at tier A;
- the off state and the bench's draw at tier C;
- the cost on the reference machine.

Verify: A, B, C
Status: active
Source: Lead 2026-12-10 (S-GroundTex-5 E1, order #241), S-GroundTex-7 E1 (E1 spill fix, E2 height blend, E3 `far_g` normaliser, `set_aux2`), REND-091, REND-080, REND-090, TEST-226, E5-O5 (`spike/e5-methods` f1c21f5bc `crates/render/tests/oracle_e5.rs`; `docs/archive/S-GroundTex-4/E3-record.md`), SM-O4
Detail:
- tier B, the function: TEST-226's oracle and SM-O4 run unchanged on the generated form (the weights within 1e-4, the hash and cells bit-exact, the break-up within 2e-6);
- tier B, the set sums: a compute entry over the Earth preset under every rule and none, every response's corners hit, with layers of two slots and of one. Each per-layer sum is within `n x 1e-4` of the CPU's GEN-221 weights summed by layer, `n` the layer's slot count (REND-080's weight bound, summed);
- tier B, the blend on the GPU's own sums: each layer's weight against the formula in f64 on the same sums, within a bound derived per sample (`own_sums_bound`): each step's f32 rounding (u = 2^-24, the operands' magnitudes) carried through the shares (`u (s1 + s2 + 2 s3) / (D + e)` plus the denominator's `3 u (s1 + s2 + 2 s3 + e) w / (D + e)` plus u), the ratio (`(u (s2 + s3) + r u (s1 + s3)) / max(s1 - s3, 1e-30) + u`), the fade (`f'max` times the ratio's error plus the corners' rounding, `f'max = 1.5 / (FADE_HI - FADE_LO)`) and `T` (8 u), doubled for the products' rounding, plus 1e-7; never a measured worst case;
- tier B, the blend against the CPU: each layer's weight, compared by layer and not by rank, within `C x dS / (D + 0.02) + 8 dS`, `C = 3 + 3 FADE_HI / (FADE_HI - FADE_LO)` (19.2 at REND-091's [0.44, 0.54]):
  - `dS` is the largest per-layer sum error above;
  - `3 / (D + 0.02)` bounds the sum of a weight's partial derivatives in the three sums;
  - the fade on the ratio adds `w2 |df| <= f'max x 2 r / (D + e)` with `r <= FADE_HI` where `f' > 0` (the ratio's partials sum to `2 / (s1 - s3)`, and `w2 = r (s1 - s3) / (D + e)`), so `C = 3 + 2 x 1.5 FADE_HI / (FADE_HI - FADE_LO)`;
  - the scale `T` (the layers' total, at most 1) adds at most `8 dS` (eight layers);
  - comparing by layer keeps a rank swap within `dS` from failing;
- tier B, the continuity: along driver paths through a crossing of the second and third sums, a crossing of the first and second, and a three-way tie, sampled at steps of 1e-3:
  - each layer's weight changes between neighbouring steps by at most `C x ds / (D_min + 0.02) + 8 ds + 1e-6`; the paths include a first and second crossing near the third (`s1 - s3 = 0.018`, steps of 1e-7), where a fade on the second's share alone jumps, and within 1e-6 of it, where a ratio floor of 1e-6 jumps: in the CPU twin's test at `s1 - s3 = 4.4e-7` (a jump of up to 2.2e-5), on the GPU at `s1 - s3 = 3e-7` with the top three just under 0.125 (an f32 step 7.45e-9) and the other five layers at 0.123 (`T` near 0.99), where the jump (about 1.5e-5) exceeds a step's bound (about 8.2e-6); the static test ties the shader's floor literal to the twin's `RATIO_FLOOR`;
  - `ds` is the largest per-layer sum change between the steps (measured), `D_min` the smaller `D` of the two;
  - a step of the weights beyond that bound fails;
- tier B, the sampling: M2's ported sample of one set against E5-O5's CPU twin on the same texels (the decoded CI pack of REND-090, or its uncompressed form on an adapter without BC), within E5-O5's bounds:
  - albedo (linear) and height (`E5Sample.h`) within 2/255 per channel;
  - the un-normalised normal within 2e-2 per component;
  - fragments closer than 1.5 m to a cube edge left out;
  - judged only at heights within 5 m where a vertical plane is read (E5-O5's recorded f32 limit);
- tier B, the composite: a fragment's albedo, roughness, direct-light diffuse ratio (`diffuse / max(gnorm, 1e-3)`), and shading normal against a CPU composite of the twin's samples and height-blended weights (including near `r = 0.44` isoline with `1e-30` floor), within per-case bounds derived from the parts (including monotonic height-blend weight perturbation `dw` from `|dh| <= 2/255`) and printed; both sides take the same `acc` and per-layer sums (their error terms 0 and 1e-6), plus 1e-5 for f32; a normal whose bound exceeds 1 (a blend shorter than about 0.07) tests nothing and is counted and printed:

  | Output | Bound |
  |---|---|
  | albedo | `abs(acc) x sum_i w_i (2/255) / m_i + abs(acc) x dw |l1/m1 - l2/m2|` |
  | roughness | the albedo's form with E5-O5's 2/255 over the set's mean roughness |
  | direct-light diffuse ratio | `(sum_i w_i 2e-2 sqrt(3) + dw |g1 - g2| + |diffuse / gnorm| dw |far_g1 - far_g2|) / max(gnorm - dw |far_g1 - far_g2|, 1e-3)` |
  | shading normal, per component | `2 x (sum_i w_i 2e-2 sqrt(3) + dw |n1 - n2|) / abs(blend)` (normalising at most doubles an error over the blend's length) |

- tier A: the packing of the material uniform:
  - the second vec4 per slot (LOOK-016) and the per-set constants (`set_aux`: mean luminance, mean roughness, period, bedded; `set_aux2`: `mean_height`, `far_g`) from the look and the pack's manifest v2;
  - the plan part's set names (one `smats` line per slot) read back from its text and resolve against the pack into the per-slot layers and `flags.y`;
  - refused, naming the cause: a slot naming a set or layer the pack lacks, more than 8 layers, a mean luminance below 0.01, a mean roughness below 0.02, a `mean_height` outside `[0, 1]`, a `far_g` outside `[0.01, 1.0]`, a period that is not a positive multiple of 15/32 m;
- tier A: the product pipelines' source holds none of REND-091's symbols (the static check of TEST-226's off path), and direct-only `ml.diffuse` is wired in `fs_lit_atmo_view` and `fs_lit_view`;
- tier A, the pack's source (`crates/app/tests/ground_pack_option.rs`, xtask's `judged_pack_args` tests): the viewer window's discovery (the nearest data root, the largest `ground-<N>`, the others logged, the window only), `planet test-render` binding none without the option, and `cargo xtask perf` passing the discovered pack to the runs that judge REND-044 or BUDG-002 and refusing them when none is found;
- tier C (software adapter): every golden drawn with a look that writes `on = false` unchanged; the material bench with the function on and the CI pack bound draws with no hole;
- on the reference machine: REND-091's cost at the 10 non-alpine poses on REND-089's order, in the PR;
- not tested: the look (the owner's), the alpine poses' cost (tracked separately on E1/E3).

#### Scenario: The pack unbound changes nothing
- **WHEN** the tier-C goldens run with no ground pack bound
- **THEN** every golden is REND-080's without REND-091 (the function on by default since D2, blessed through TEST-235) and the product pipelines' sources hold none of REND-091's code
