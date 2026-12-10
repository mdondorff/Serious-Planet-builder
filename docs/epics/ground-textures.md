# Epic: Ground textures
Created: 2026-12-05
Status: active (owner, 2026-12-07)
Vision: the ground reads as real material from 1.8 m to 2 km, chosen by world data that renderer and game share, inside a measured budget, ready for more packs without shader rewrites.
Unlocks: material packs, rocks and plants, cliffs, material authoring; the surface material for physics, sounds and effects.
Directions:
- a new material system replaces today's ground shading; no current look is kept (owner, 2026-12-05);
- the surface material is world data, CPU canonical, read by shader and game (ADR 0138);
- inputs at fixed physical scales, never per LOD level;
- measurable look requirements set before O4: stretch on flat ground, repetition, the rock/grass edge, cost;
- BC7 sets in `SeriousPlanetData/library/` with a sha256 manifest; one tiny committed pack for CI;
- painted layers: seams reserved, not built.
- individually testable (owner, 2026-12-07; components C1-C9: digest `epic-drafts/ground-textures-testability.md`): P1 each interface's requirements (IDs, tiers) before its code; P2 a tier A/B oracle before the code passes (f64 twin, compute-entry run or a property); P3 every new WGSL function has a compute-entry oracle with a declared bound, none tested only through a picture; P4 a defect is reproduced at the cheapest tier first; a picture-only one gets a lower-tier test before its fix; P5 the look gate judges appearance only.
Non-goals: packs beyond rock and grass; virtual texturing; displacement, POM, cliff meshes; instancing; the sunset-ambient change.
Exit signal: rock and grass on the material bench and the 4-region flight, no level-step seam over the spec bound, far views to 300 km without a regression or a visible handover, the budget met on Rasierklinge, the owner's look.

## Target outcomes
| ID | Outcome | Why it matters | Acceptance signal | State |
|---|---|---|---|---|
| O1 | Bench and baseline | look loops need no bake; no cost numbers exist | bench scene over synthetic tiles, `lod-step`, compute-entry oracles, look reload; BUDG-002's 5.0 ms split measured; BC on lavapipe checked | done (S-GroundTex-2) |
| O2 | LOD-stable inputs | the open LOD seam tears textures | edge texels consistent across levels; `lod-step` within its bound; slope: the blended normal | done (S-GroundTex-2) |
| O3 | Surface material, new material system | shading is hard-coded and view-dependent | world table (own hash), substrates with ordered overlays, CPU point query, GPU twin in its bound; off until the owner's look | done (S-GroundTex-4) |
| O4 | Spike: rock + grass | projection and tiling decide the look | P on `spike/*`: methods judged against the O4 requirements, incl. hex fetch cost, frame flips at crests, bedded rock under rotation; the owner picks | done (S-GroundTex-4) |
| O5 | Port, world, sign-off | the winner reaches the product | X port; regions with the driver channels; 4-region flight and far views; budget; the owner's look | in S-GroundTex-5 |

## Open tensions and guardrails
- O1-O5 run on synthetic fixtures and the four-region bench `worlds/s9-bench-c1`; landform-erosion O8 (the planet bake) is the later gate before planet-wide use (owner, 2026-12-10).
- Inputs at fixed scales: settled by O2 (S-GroundTex-2; T0, the atlas, the blended normal).
- Budget: the ground share is 2.5 ms (REND-044; owner, 2026-12-10).
- Every outcome states its expected golden changes.
- Each sprint close reports M1-M6 of `epic-drafts/ground-textures-process-experiment.md`; the epic's close compares them with S-Erosion-1 to 9.

## Sprint steering log
- 2026-12-05 | draft | from the 2026-12-04 package and two reviews
- 2026-12-07 | active | promoted after S-Erosion-9; first sprint S-GroundTex-1 on O1, O2 (owner)
- 2026-12-07 | S-GroundTex-1 | component-tested rules P1-P5 and measures M1-M6 (owner)
- 2026-12-08 | S-GroundTex-1 closed
- 2026-12-09 | S-GroundTex-2 | O1, O2 done; next O3, O4
- 2026-12-09 | S-GroundTex-3 | O3, O4 open (E5 parked, M2 carried); next S-GroundTex-4
- 2026-12-10 | S-GroundTex-4 | O3, O4 done (E1, M2, front to back promoted); next O5
