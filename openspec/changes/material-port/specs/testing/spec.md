## ADDED Requirements

### Requirement: TEST-232 The ported ground textures are tested against the CPU, off and on
The set selection, the blend and M2's sampling of REND-091 SHALL be tested at tier B against CPU twins from compute entries, the uniform's packing at tier A, the off state and the bench's draw at tier C, and the cost on the reference machine (Detail). The oracles SHALL be written before the WGSL.

Verify: A, B, C
Status: planned
Source: Lead 2026-12-10 (S-GroundTex-5 E1, order #241), REND-091, REND-080, TEST-226, E5-O5 (`crates/render/tests/oracle_e5.rs`), SM-O4 (`crates/render/tests/oracle_sm.rs`)
Detail:
- tier B, the selection (a compute entry over the Earth preset under every rule and none, the corners of every response hit, two sets per layer and one): each per-set sum within 1e-4 of the CPU's GEN-221 weights summed by layer; the top two layers equal where the gap to the next sum exceeds 2e-4; `w1` within 1e-4 of the formula;
- tier B, the continuity: along a driver path through a crossing of the second and third sums with the first sum at least 0.1 above both, sampled at steps of 1e-3, the second set's blend weight at most 1e-4 at the crossing, and `w1` changes by at most 0.02 between neighbouring steps (no step);
- tier B, the sampling: M2's ported sample against E5-O5's CPU twin on the same texels, within E5-O5's bounds, on E3's layout (the CI pack, or its uncompressed form on an adapter without BC);
- tier B, the composite: the albedo, roughness and diffuse factor of a fragment against a CPU composite of the twin's samples and the CPU weights, within 1e-3;
- tier A: the material uniform's second vec4 per slot (LOOK-016) and the per-set constants (the mean roughness, the period), packed from the look and the pack's manifest, and a slot naming a layer the pack lacks refused, naming it;
- tier C (software adapter): every golden with the function off unchanged; the material bench with the function on draws with no hole;
- on the reference machine: REND-091's cost at the 10 non-alpine poses, in the PR;
- not tested: the look (the owner's), the alpine poses' cost (E5's cuts).
