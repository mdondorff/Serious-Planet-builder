## ADDED Requirements

### Requirement: TEST-232 The ported ground textures are tested against the CPU, off and on
REND-091 SHALL be tested before its WGSL is written (Detail):
- the set sums, the blend and M2's sampling at tier B, against CPU twins from compute entries;
- the uniform's packing, the refusals and the off path's source at tier A;
- the off state and the bench's draw at tier C;
- the cost on the reference machine.

Verify: A, B, C
Status: planned
Source: Lead 2026-12-10 (S-GroundTex-5 E1, order #241), REND-091, REND-080, REND-090, TEST-226, E5-O5 (`spike/e5-methods` f1c21f5bc `crates/render/tests/oracle_e5.rs`; `docs/archive/S-GroundTex-4/E3-record.md`), SM-O4
Detail:
- tier B, the function: TEST-226's oracle and SM-O4 run unchanged on the generated form (the weights within 1e-4, the hash and cells bit-exact, the break-up within 2e-6);
- tier B, the set sums: a compute entry over the Earth preset under every rule and none, every response's corners hit, with layers of two slots and of one. Each per-layer sum is within `n x 1e-4` of the CPU's GEN-221 weights summed by layer, `n` the layer's slot count (REND-080's weight bound, summed);
- tier B, the blend on the GPU's own sums: each layer's weight against the formula in f64 on the same sums, within 1e-6 (a handful of f32 operations on values at most 1 over a denominator of at least 0.02);
- tier B, the blend against the CPU: each layer's weight, compared by layer and not by rank, within `12 x dS / (D + 0.02) + 8 dS`:
  - `dS` is the largest per-layer sum error above;
  - `3 / (D + 0.02)` bounds the sum of a weight's partial derivatives in the three sums;
  - the fade multiplies the second's by at most 4 (`f <= 1`, plus `w2 f' <= 0.06 x 50`);
  - the scale `T` (the layers' total, at most 1) adds at most `8 dS` (eight layers);
  - comparing by layer keeps a rank swap within `dS` from failing;
- tier B, the continuity: along driver paths through a crossing of the second and third sums, a crossing of the first and second, and a three-way tie, sampled at steps of 1e-3:
  - each layer's weight changes between neighbouring steps by at most `12 x ds / (D_min + 0.02) + 8 ds + 1e-6`;
  - `ds` is the largest per-layer sum change between the steps (measured), `D_min` the smaller `D` of the two;
  - a step of the weights beyond that bound fails;
- tier B, the sampling: M2's ported sample of one set against E5-O5's CPU twin on the same texels (the decoded CI pack of REND-090, or its uncompressed form on an adapter without BC), within E5-O5's bounds:
  - albedo (linear) within 2/255 per channel;
  - the un-normalised normal within 2e-2 per component;
  - fragments closer than 1.5 m to a cube edge left out;
  - judged only at heights within 5 m where a vertical plane is read (E5-O5's recorded f32 limit);
- tier B, the composite: a fragment's albedo, roughness and diffuse factor against a CPU composite of the twin's samples and the CPU's weights, within a per-case bound derived from the parts and printed:
  - albedo: `|acc| x sum_i w_i (2/255) / m_i + 1e-3 x ratio + |acc| x sum_i |dw_i| (l_i / m_i + 1)`;
  - roughness and the diffuse factor the same, with their own texel bounds (the roughness E5-O5's 2/255 over the set's mean roughness; the diffuse factor `sum_i w_i 2e-2 sqrt(3)`);
  - the shading normal per component within `2 x sum_i w_i 2e-2 sqrt(3) / |blend|` (normalising at most doubles an error over the blend's length);
  - the probe feeds the same `acc` and per-layer sums to both sides, so the terms in `acc`'s and the weights' errors are measured as zero and 1e-6, and 1e-5 is added for f32;
- tier A: the packing of the material uniform:
  - the second vec4 per slot (LOOK-016) and the per-set constants (mean luminance, mean roughness, period) from the look and the pack's manifest;
  - the plan part's set names (one `smats` line per slot) read back from its text and resolve against the pack into the per-slot layers and `flags.y`;
  - refused, naming the cause: a slot naming a set or layer the pack lacks, more than 8 layers, a mean luminance below 0.01, a mean roughness below 0.02, a period that is not a positive multiple of 15/32 m;
- tier A: the product pipelines' source holds none of REND-091's symbols (the static check of TEST-226's off path);
- tier C (software adapter): every golden with the function off unchanged; the material bench with the function on and the CI pack bound draws with no hole;
- on the reference machine: REND-091's cost at the 10 non-alpine poses on REND-089's order, in the PR;
- not tested: the look (the owner's), the alpine poses' cost (E5's cuts).
