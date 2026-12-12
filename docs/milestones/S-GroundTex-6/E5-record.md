# S-GroundTex-6 E5 record: displacement research (SPIKE-164, parked)
Row: E5 [ground-textures], mode R, lane spikes
Final state: parked (the lead, 2026-12-12: `Decision: reject (park)`; no other renderer)
Research package: `spikes/displacement/results/results.md` (the desk form: features, literature costs, shader-stats on proxies; nothing timed)
## Criteria (set at the sprint's opening, 2026-12-12)
| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| A research package with a `Decision:` line | func | S-GroundTex-6 open, 2026-12-12 | `spikes/displacement/results/results.md`, Decision: reject (park) | pass |

## History
- 2026-12-12: parked by the owner (heavy on the shared machine), unparked as filler the same day in the desk form; closed the same evening.

## What the package says
- No other renderer is needed for vertex displacement: a texture read in the vertex stage is core WebGPU and runs on the RTX, WARP and lavapipe.
- A switch would add tessellation and mesh shaders; wgpu 30 has no tessellation, its mesh shaders compile for Vulkan only, and neither runs on WARP and lavapipe (CON-26).
- Vertex displacement of the finest ring (vertices 7.46 cm apart): +2 to +4 vertex registers on proxies (RTX, driver 621.01), the fragment shader unchanged; lumps of 15 cm and more; a declared amplitude per set is also its gap to the CPU height and to the shadows (CON-28).
- Parallax on rock: about 27 extra taps per rock pixel with M2's hex sampling, over the ground share's room (0.26 ms or more at the non-alpine poses, none at alpine).
- Not done: any timing; a correct M2 mapping in the vertex stage.

## Stays
- The parking line of 2026-12-11 (`docs/parking.md`, "Next sprint") for when stone silhouettes are wanted: vertex displacement of the finest ring, morph-faded, a declared amplitude per set, one paired REND-077 window first.
- Owner's look: none.
