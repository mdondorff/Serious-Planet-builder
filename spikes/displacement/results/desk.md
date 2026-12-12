# SPIKE-164 (S-GroundTex-6 E5): displacement research, the desk part (spikes, 2026-12-12)

Filler under the owner's terms of 2026-12-12: the desk part first, with no machine use; a prototype and RTX timing only when no other lane queues a window or tier C. This file holds the desk part; `results.md` will close the package with the `Decision:` line.

## 1. What wgpu 30.0.1 offers (from `wgpu-types-30.0.1/src/features.rs`, the version in `Cargo.lock`)
| Need | wgpu 30 | Consequence |
|---|---|---|
| Hardware tessellation (hull/domain) | none | no on-GPU refinement of the ring; the vertex density is the mesh's |
| Geometry shaders | none | no per-primitive amplification |
| Mesh and task shaders | `EXPERIMENTAL_MESH_SHADER`, native only; naga generates them for Vulkan only (DX12 and Metal need passthrough shaders); its own doc notes llvmpipe failing on naga's mesh-shader code | breaks WARP and lavapipe parity (CON-26): not a product path |
| Texture sampling in the vertex stage | core WebGPU (`textureSampleLevel` with an explicit LOD) | vertex displacement needs no feature |
| Compute; multi-draw indirect with count | `MULTI_DRAW_INDIRECT_COUNT` (DX12, Vulkan 1.2+); compute core | a compute-written displaced vertex buffer is possible but not needed (see 2) |
| Writable storage in the vertex stage | `VERTEX_WRITABLE_STORAGE`, all native | not needed |

## 2. The finest ring's density
- LOD-010: the finest level's sample spacing is 7.46 cm (level 22 at 32 cells, production default).
- So the finest ring already has a 7.46 cm vertex grid: vertex displacement samples the set's height there and moves the vertex along the normal, with no denser mesh. Its Nyquist limit is a 15 cm wavelength.
- The rock set (`Rock030`) repeats every 2.8125 m over 1,024 texels, 2.7 mm a texel: a vertex spans about 27 texels, so vertex displacement carries only the height map's low frequencies (lumps of 15 cm and more); everything finer stays a shading effect (M2's normals today, parallax in 3).
- Displacement must fade with the LOD morph (CDLOD) to the coarser level's undisplaced surface, or the ring's edge pops; the fade is the morph factor itself (the same in every pass that draws the tile).

## 3. Parallax on rock
| Method | Height taps per rock pixel | With M2's hex sampling (3 taps a set, REND-091) | Silhouettes |
|---|---|---|---|
| Parallax offset (one step) | 1 | 3 | no |
| Steep parallax / POM, 8 steps | 8 + refinement | about 27 | no |
| POM, 16 to 32 steps (Tatarchuk 2006 range) | 16 to 32 | 48 to 96 | no |
- Costs scale with the rock pixels on screen and the steps; POM's step count must fall with distance and with the view angle.
- Parallax shifts texels but never moves the silhouette; vertex displacement moves the silhouette but only at the vertex scale.

## 4. The budget (BUDG-002, REND-077 at the bench, RTX, medians)
| Pose | terrain pass | shadow layer 1 | water | sum | terrain-water-shadows share |
|---|---|---|---|---|---|
| hills-300m-midday | 3.77 ms | 1.31 ms | 0.05 ms | 5.13 ms | 5.5 ms |
| hills-300m-sunset | 3.80 ms | 2.79 ms | 0.05 ms | 6.64 ms | 5.5 ms |
| hills-30m-midday | 3.63 ms | 1.63 ms | 0.05 ms | 5.31 ms | 5.5 ms |
- (E1's table of 2026-12-11, `lanes/digest/sprints/S-GroundTex-5/e1-cost/`; the sunset layer 1 is tracked outside the sprint.) The 2.6 ms headroom is reserved for lighting (owner, 2026-12-11): it is not available.
- So displacement has about 0.2 to 0.4 ms at midday poses and none at sunset, unless it replaces a cost: within the ground share (2.5 ms) the non-alpine poses sit at 1.84 to 2.24 ms with S1 (0.26 ms or more of room); outside it, the terrain pass.

## 5. The gap to the CPU height (CON-28)
- CON-28: the CPU is the height's only authority (collision, picking, physics, the editor); a displaced render surface departs from it by the displacement's amplitude.
- The set's height channel has no metric amplitude today (`albedo_height.a` is normalised; REND-083 (c)'s height blend is at most 1 m); a displacement needs a declared amplitude per set, and that amplitude is the gap. A rock lump of 10 cm is a 10 cm gap between what the ball rolls on and what the eye sees.
- Shadows: the march and the clipmap read CPU heights (REND-051/052); a displaced surface self-shadows by its CPU height, not its rendered one, so a lump's own shadow is missing (parallax has the same gap, without the silhouette).

## 6. Estimate before any prototype (to confirm with `cargo xtask shader-stats` and one timing window)
- Vertex displacement of the finest ring: one height sample (and its hex blend: 3) per vertex of the finest tiles near the camera; at the 1 m and 30 m poses the finest tiles number in the tens, about 1,000 vertices each: tens of thousands of vertex samples a frame, a cost in the hundredths of a millisecond; the risk is register pressure in the terrain vertex shader, not throughput.
- POM on rock, 8 steps with M2's hex sampling: about 27 extra taps per rock pixel; at a 1440p frame with a quarter of it rock, that is in the order of the ground share's room (0.3 ms) or more, before the steps fall with distance.
- Both are estimates from tap counts, not measured; the shader-stats run (registers, spills) and one paired REND-077 window decide.
