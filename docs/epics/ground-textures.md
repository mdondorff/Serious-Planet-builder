# Epic: Ground textures
Created: 2026-12-05
Status: active (owner, 2026-12-07)
Vision: the ground reads as real material from 1.8 m to 2 km, chosen by world data that renderer and game share, inside a measured budget, ready for more packs without shader rewrites.
Unlocks: material packs, rocks and plants, cliffs, material authoring; the surface material for physics, sounds and effects.
Directions:
- a new material system replaces today's ground shading; no current look is kept (owner, 2026-12-05);
- the surface material is world data, CPU canonical, read by shader and game (ADR draft);
- inputs at fixed physical scales, never per LOD level;
- measurable look requirements set before O4: stretch on flat ground, repetition, the rock/grass edge, cost;
- BC7 sets outside git with a sha256 manifest; one tiny committed pack for CI;
- painted layers: seams reserved, not built.
- individually testable (owner, 2026-12-07; components C1-C9: digest `epic-drafts/ground-textures-testability.md`): P1 each interface's requirements (IDs, tiers) before its code; P2 a tier A/B oracle before the code passes (f64 twin, compute-entry run or a property); P3 every new WGSL function has a compute-entry oracle with a declared bound, none tested only through a picture; P4 a defect is reproduced at the cheapest tier first; a picture-only one gets a lower-tier test before its fix; P5 the look gate judges appearance only.
Non-goals: packs beyond rock and grass; virtual texturing; displacement, POM, cliff meshes; instancing; the sunset-ambient change.
Exit signal: rock and grass on the material bench and the 4-region flight, no level-step seam over the spec bound, far views to 300 km without a regression or a visible handover, the budget met on Rasierklinge, the owner's look.

## Target outcomes
| ID | Outcome | Why it matters | Acceptance signal | State |
|---|---|---|---|---|
| O1 | Bench and baseline | look loops need no bake; no cost numbers exist | bench scene over synthetic tiles, `lod-step`, compute-entry oracles, look reload; BUDG-002's 5.0 ms split measured; BC on lavapipe checked | open |
| O2 | LOD-stable inputs | the open LOD seam tears textures | slope at two fixed scales; edge texels consistent across levels; `lod-step` within its bound | open |
| O3 | Surface material, new material system | shading is hard-coded and view-dependent | world table (own hash), substrates with ordered overlays, CPU point query, GPU twin in its bound; off until the owner's look | open |
| O4 | Spike: rock + grass | projection and tiling decide the look | P on `spike/*`: methods judged against the O4 requirements, incl. hex fetch cost, frame flips at crests, bedded rock under rotation; the owner picks | open |
| O5 | Port, world, sign-off | the winner reaches the product | X port; regions with the driver channels; 4-region flight and far views; budget; the owner's look | open |

## Open tensions and guardrails
- O1-O4 run on synthetic fixtures and the four-region bench `SeriousPlanetData/worlds/s9-bench-c1` (driver channels, S-Erosion-8 E2); landform-erosion O8 (the planet bake) returns as the gate before O5 (owner, 2026-12-07).
- Inputs at fixed scales: the GPU's climate is a 9 x 9 block per tile (GEN-021, texel = tile edge / 8, 32 m to 1.25 km), so a snowline or lapse edge moves with the LOD level. D3 (owner, 2026-12-08): T0 in the block; deposit, fill, erosion depth via a per-view atlas.
- Budget: a ground share inside BUDG-002's 5.0 ms, 1.5-2.0 ms unless the owner widens BUDG-002.
- Every outcome states its expected golden changes.
- Each sprint close reports M1-M6 of `epic-drafts/ground-textures-process-experiment.md`; the epic's close compares them with S-Erosion-1 to 9.

## Sprint steering log
- 2026-12-05 | draft | from the 2026-12-04 package, the design partner's review and Carbon's review
- 2026-12-07 | active | promoted after S-Erosion-9; first sprint S-GroundTex-1 on O1, O2 (owner)
- 2026-12-07 | S-GroundTex-1 | component-tested rules P1-P5 and measures M1-M6 (owner)
- 2026-12-08 | S-GroundTex-1 | O1 open (look reload left), O2 open (causes known)
