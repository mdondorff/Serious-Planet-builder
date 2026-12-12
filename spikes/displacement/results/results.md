# SPIKE-164 results: displacement on the ground (S-GroundTex-6 E5, the desk form)

## The owner's question: does displacement need another renderer?
- No. Vertex displacement of the finest ring needs only a texture read in the vertex stage, which is core WebGPU: wgpu 30 runs it on the RTX, WARP and lavapipe alike, in today's renderer.
- What a switch would add: hardware tessellation (finer triangles made on the GPU where needed) and mesh shaders (geometry generated per cluster). wgpu 30 has no tessellation; its mesh shaders are experimental, native only, and compile through naga for Vulkan only.
- What it would cost: CON-26 parity. WARP (DX12 software) and lavapipe (Vulkan software) are the adapters tiers B and C and CI run on; neither runs these features (DX12 needs passthrough shaders, lavapipe fails on naga's mesh code), so a product path built on them could not be tested there, or would need a second path kept equal to it. Plus the renderer's rewrite.
- What tessellation would buy over today's ring: triangles finer than its 7.46 cm, so silhouettes of stones under 15 cm. Lumps of 15 cm and more need no switch.

Opened: 2026-12-12 (filler; the lead's order of 2026-12-12: desk part first, a prototype and RTX timing only on an idle machine, stop by 2026-12-13 04:00)
Exit: S-GroundTex-6 E5 (parked by the owner 2026-12-12, unparked as filler the same day in the lighter form of `docs/milestones/S-GroundTex-6/E5-record.md`)
Question: can the ground show relief finer than the heightfield (stones, lumps, rock texture depth) by displacement or parallax within wgpu 30, BUDG-002 without lighting's reserve, CON-26 parity and CON-28's CPU authority?
Hypothesis: vertex displacement of the finest ring by the texture sets' height, faded by the LOD morph, costs little (the ring already has dense vertices) but carries only lumps of 15 cm and more; parallax on rock costs taps per pixel that the ground share cannot spare; tessellation and mesh shaders are not available on every adapter.
Constraints: no machine use for the desk part; counts from `cargo xtask shader-stats` on proxies only; no timing (no RTX window asked).
Out of scope: a correct M2 mapping in the vertex stage; collision against the displaced surface; cliffs (a separate layer, owner 2026-11-01).
Evaluation (quantitative): (set 2026-12-12 at the desk part's start, from the owner's refinements of 2026-12-12) the ms over E1 inside BUDG-002 without lighting's 2.6 ms reserve; the GPU features wgpu 30 offers; WARP and lavapipe parity (CON-26); the gap to the CPU height (CON-28).
Evaluation (visual): none (no prototype picture).
Falsifier: a feature missing on WARP or lavapipe that the method needs; a cost estimate above the room BUDG-002 leaves at the midday poses (about 0.2 to 0.4 ms); a CPU-height gap with no bound.
Code location: none in the crates; the proxies are the dumped WGSL edited by a script (its text in `shader-stats.txt`).

## Results
- `desk.md`: the features, the ring's density, the parallax taps, the budget, the CPU-height gap.
- `shader-stats.txt`: the terrain vertex shader with 1 and 3 height taps: 116 to 118 and 120 registers, +256 and +640 B of code, the fragment shader unchanged (RTX, driver 621.01; proxies).

| Method | Features (wgpu 30) | CON-26 parity | Cost (estimate) | What it shows | CPU gap |
|---|---|---|---|---|---|
| Hardware tessellation | none | - | - | - | - |
| Mesh shaders | `EXPERIMENTAL_MESH_SHADER`, naga to Vulkan only | fails (DX12 passthrough only; llvmpipe fails on naga's mesh code) | - | - | - |
| Vertex displacement, finest ring, morph-faded | core (vertex `textureSampleLevel`) | holds | +2 to +4 VS registers; tens of thousands of vertex taps a frame: hundredths of a ms (not timed) | lumps of 15 cm and more (vertices 7.46 cm apart); silhouettes | the amplitude per set; shadows read CPU heights |
| Parallax occlusion on rock, 8 steps | core | holds | about 27 extra taps per rock pixel with M2's hex sampling: in the order of the ground share's 0.26 ms room or more | texel depth, no silhouette | the same |

Finding: the features exclude tessellation and mesh shaders (no tessellation in wgpu 30; mesh shaders fail CON-26); vertex displacement of the finest ring is cheap by the counts (+2 to +4 vertex registers, no fragment change) but limited to lumps of 15 cm and more by the ring's 7.46 cm spacing, and needs a declared metric amplitude per set, which is also its gap to the CPU height (CON-28) and to the shadows' CPU heights; parallax on rock costs about 27 taps per rock pixel, which (an estimate, with about a quarter of a 1440p frame rock) the ground share's room (0.26 ms or more at the non-alpine poses, none at alpine) cannot carry without a cut elsewhere. Not measured: any timing; a correct M2 mapping in the vertex stage (more registers than the proxy).
Decision: reject (park; the lead, 2026-12-12): no change now and no other renderer. Vertex displacement of the finest ring is the cheap path when the owner wants stone silhouettes up close (a declared amplitude per set; the morph fade; every pass that draws the tile; one paired REND-077 window first); parallax waits for a cost cut in the ground share; tessellation and mesh shaders are out under CON-26.

## Visuals
None: no prototype was rendered (the desk form); the numbers are driver counts on proxies (`shader-stats.txt`) and estimates (`desk.md`).
