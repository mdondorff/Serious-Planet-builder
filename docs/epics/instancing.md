# Epic: Instancing: rocks, ground cover and shrubs
Created: 2026-12-11
Status: active (owner, 2026-12-21)
Vision: rocks, grass and shrubs stand where the world data puts them, from 1.8 m to 2 km without a visible handover, lit and shadowed like the ground, inside triangle, memory and upload budgets.
Unlocks: dynamic-lighting O3, layer 2 shadows, forests, cliff meshes, collision.
Directions:
- placement is a field (CON-07, CON-14) per placement cell: a fixed physical scale per placement tier from the body radius (ADR 0108), never a LOD tile (CON-30);
- inputs: GEN-221's weights and drivers (lake-aware), the local height and slope at each candidate, a kind table in the WorldDefinition;
- the plan names resident cells (CON-03); buffers hold cell-local f32 offsets, one origin per cell (CON-11); the GPU culls behind amended REND-008 and REND-011 and draws indirect;
- the base gap to the morphed surface is measured, then embedded or snapped;
- the budget counts triangles and fragments; uploads and builds rank below terrain (STRM-006, BUDG-004);
- rocks first; procedural meshes in v1 behind a mesh-library interface (owner, 2026-12-05); a CI pack under 1 MB;
- lighting's surface contract with thin foliage; no alpha blending into `sun-direct`; rocks and shrubs cast by layer 2 (ADR 0085 point 8);
- tested per `docs/design/instancing-testability.md` (P1-P5) on `instancing-bench`.
Non-goals: trees and canopy (owner, 2026-12-05); cliff meshes; wind beyond a sway; collision; authored items; hardware RT.
Exit signal: the bench and the 4-region flight from 1.8 m to 2 km, orbit and 300 km unchanged; base and handover within bounds; backlit grass and shadows at sunset; budgets on Rasierklinge; the owner's look.

## Target outcomes
| ID | Outcome | Why it matters | Acceptance signal | State |
|---|---|---|---|---|
| O1 | Placement field | density from world data | ADR (ADR 0076's cover part); a schema bump, presets, hash in the repro bundle; `place(cell)` bit-exact on 1 and N threads, invariant across faces and radii, area-true, no grid; no cover in lakes or on ledges; edit locality per the ADR; build ms per cell | open |
| O2 | Bench and draw path | lighting O3 needs the cost and a foliage contract | `instancing-bench`, synthetic density; f32 cull parity, stable order, repeat-run pixels; indirect equals a per-draw fallback; ms per M triangles and fragments, overdraw with and without a prepass, alpha test against coverage, layer-1 upsample on grass, backlit blades; base gap measured; instance view | open |
| O3 | Real load | the path on terrain | O1's cells on the 4 regions; base gap within bound at every LOD and at 1 m far from the origin; VRAM, RAM and upload caps by count | open |
| O4 | LOD, handover, assets | cost follows triangles | LOD ladders, far cards; the dense pose in budget; handover against the ground pack within 5 % per range bin; procedural and CI packs | open |
| O5 | Shadows | contact and sunset shadows | layer 2 cascades, texel-snapped, faded into layer 1, `min`; one REND-020 delta with lighting O3; caster passes counted; a 3 m shrub; 2-degree sun cost | open |
| O6 | Lit world, sign-off | the stack on real terrain | lighting's receivers incl. foliage; flights at four times of day; budgets; debug views; the owner's look | open |
| O7 | Near-range realism | cards read far off the target | per `docs/design/instancing-near-range.md`: research row, then blade grass, textured rocks, pebbles; owner's look | open |

## Open tensions and guardrails
- Order: O1 and O2 start together; O2 before lighting O3; O3 after O1; O5 after lighting O3; O6 after lighting O5.
- BUDG-002 has no vegetation line; the game share is reserved for lighting (owner, 2026-12-11); lighting's budget ADR sets it from O2.
- O2-O3, O7 off by default; no golden moves before O6; O7 after O3.

## Sprint steering log
- 2026-12-11..18 | draft, reviews
- 2026-12-21, 22 | S-Instancing-1 | opened on O1, O2; + O7; closed (owner)
- 2026-12-22 | S-Instancing-2 | opened on O1, O3 (owner)
- 2026-12-23 | S-Instancing-2 | O1 open (ADR 0145, 0147 and `place(cell)` on main; the kind-table hash in the repro bundle and grass over evenly spaced rocks remain, owner); O3 open (piedmont drawn, look pass; 3 regions remain); closed (owner)
