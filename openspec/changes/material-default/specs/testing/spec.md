## MODIFIED Requirements

### Requirement: TEST-226 The GPU surface material function is tested against the CPU function, off and on
The shader's material function of REND-080 SHALL be tested at tier B against the CPU function from compute entries, its inputs and plan parts at tier A, its look table (LOOK-015) at tier A, and its views and its off state at tier C (Detail).

Verify: A, B, C
Status: active
Source: Lead 2026-12-09 (S-GroundTex-3 E3, order #226), REND-080, LOOK-015, GEN-221, GEN-222, TEST-225
Detail:
- tier B (`crates/render/tests/oracle_material.rs`, written before the WGSL by explorer): the hash over random cells of the whole i32 range and its limits, bit-exact; 3,000 octaves and cell edges, negative cells and cells of 1.92e9, the cells bit-exact and the values within 2e-6; 3,000 directions as anchor and offset (offsets -3.7, 5.2 and 17.875, directions on the planes' blend edges, cube edges and corners), within 2e-6 of `breakup_from_cells`; the Earth preset under each of its nine rules and none over 2,000 random driver vectors with every corner hit, a zero-sum table (the fallback 1) and shares around S = 1 with overlays, every weight within 1e-4 and the sum 1 within 1e-4; a table whose ramps are at the narrowest width of REND-080's bound (2^-6 of their corners) at magnitudes of 0.7 and 5,000, within 1e-4; at tier A every preset table meets that width; a table beyond the GPU's room refused; the shader's node reads on real node records and words (the offset, the break-up, the liquid depth, the rule; origins whose anchor cells are NaN or subnormal bit patterns) and its shade (the mean appearance within 1e-3, the three largest weights within 1e-4, the dominant material);
- tier A: the plan's table packing and its refusal beyond the room; the node's rule chosen from the region that holds its origin direction (application order, two layers); the anchor cells and fractions from f64 against `breakup`'s own cells; the fragment's offset formula against an f64 `32 R (u - u0)` at offsets up to 2 km on bodies of 1,737 km and 6,371 km (the bound derived: at 2 km the offset is 64,000 cells, where an f32 step is 3.9e-3 cells; the formula rounds about five times at that size, and its f32 inputs `up0`, `rho` and `1/|origin|` once each, about 1.8e-2 in all: within 2e-2 cells; the first value of 1e-2 was under that derivation, measured 1.2e-2; presentation, not the oracle's identical inputs); the look table's reads, refusals and migration;
- tier C (software adapter): every golden view drawn with a look that writes `on = false` is unchanged; the suite's default-look goldens moved once with the owner's D2 (the function on by default), through TEST-235's bless; the `surface-material` and `surface-weights` views of the material bench draw with no hole and give the dominant material the CPU function gives at the bench's feature points;
- on the reference machine: the terrain pass with the function on against off at the ground baseline's poses (REND-044), reported in the PR;
- not tested: a region's edge on the GPU (presentation by REND-080), the look of the function turned on (the owner's look).

#### Scenario: Against the CPU
- **WHEN** the oracle runs on the software adapter
- **THEN** the hash and the octave cells are bit-exact, the break-up within 2e-6, the weights within 1e-4

#### Scenario: Off
- **WHEN** tier C runs with a look that writes `on = false`
- **THEN** no golden moves

### Requirement: TEST-232 The ported ground textures are tested against the CPU, off and on
REND-091 SHALL be tested before its WGSL is written (Detail):
- the set sums, the blend and M2's sampling at tier B, against CPU twins from compute entries;
- the uniform's packing, the refusals and the off path's source at tier A;
- the off state and the bench's draw at tier C;
- the cost on the reference machine.

Verify: A, B, C
Status: active
Source: Lead 2026-12-10 (S-GroundTex-5 E1, order #241), REND-091, REND-080, REND-090, TEST-226, E5-O5 (`spike/e5-methods` f1c21f5bc `crates/render/tests/oracle_e5.rs`; `docs/archive/S-GroundTex-4/E3-record.md`), SM-O4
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
  - albedo (linear) within 2/255 per channel;
  - the un-normalised normal within 2e-2 per component;
  - fragments closer than 1.5 m to a cube edge left out;
  - judged only at heights within 5 m where a vertical plane is read (E5-O5's recorded f32 limit);
- tier B, the composite: a fragment's albedo, roughness, diffuse factor and shading normal against a CPU composite of the twin's samples and the CPU's weights, within per-case bounds derived from the parts and printed; both sides take the same `acc` and per-layer sums (their error terms 0 and 1e-6), plus 1e-5 for f32; a normal whose bound exceeds 1 (a blend shorter than about 0.07) tests nothing and is counted and printed:

  | Output | Bound |
  |---|---|
  | albedo | `abs(acc) x sum_i w_i (2/255) / m_i + abs(acc) x sum_i abs(dw_i) (l_i / m_i + 1)` |
  | roughness | the albedo's form with E5-O5's 2/255 over the set's mean roughness |
  | diffuse factor | `sum_i w_i 2e-2 sqrt(3)` plus the weights' term |
  | shading normal, per component | `2 x sum_i w_i 2e-2 sqrt(3) / abs(blend)` (normalising at most doubles an error over the blend's length) |

- tier A: the packing of the material uniform:
  - the second vec4 per slot (LOOK-016) and the per-set constants (mean luminance, mean roughness, period) from the look and the pack's manifest;
  - the plan part's set names (one `smats` line per slot) read back from its text and resolve against the pack into the per-slot layers and `flags.y`;
  - refused, naming the cause: a slot naming a set or layer the pack lacks, more than 8 layers, a mean luminance below 0.01, a mean roughness below 0.02, a period that is not a positive multiple of 15/32 m;
- tier A: the product pipelines' source holds none of REND-091's symbols (the static check of TEST-226's off path);
- tier A, the pack's source (`crates/app/tests/ground_pack_option.rs`, xtask's `judged_pack_args` tests): the viewer window's discovery (the nearest data root, the largest `ground-<N>`, the others logged, the window only), `planet test-render` binding none without the option, and `cargo xtask perf` passing the discovered pack to the runs that judge REND-044 or BUDG-002 and refusing them when none is found;
- tier C (software adapter): every golden drawn with a look that writes `on = false` unchanged; the material bench with the function on and the CI pack bound draws with no hole;
- on the reference machine: REND-091's cost at the 10 non-alpine poses on REND-089's order, in the PR;
- not tested: the look (the owner's), the alpine poses' cost (E5's cuts).

#### Scenario: The pack unbound changes nothing
- **WHEN** the tier-C goldens run with no ground pack bound
- **THEN** every golden is REND-080's without REND-091 (the function on by default since D2, blessed through TEST-235) and the product pipelines' sources hold none of REND-091's code
