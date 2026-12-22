# ADR 0146: the surface material reads slope from the pre-relief surface (amends ADR 0138 point 11)
Status: proposed (SPIKE-167, S-Instancing-1 R1, 2026-12-22; ID reserved by the lead; draft in the spike package; for the owner's acceptance)
Date: 2026-12-22
Source: SPIKE-167 (`spikes/material-scale/results/README.md`); GEN-026, GEN-028, WDEF-011; ADR 0138 points 6, 7, 10, 11; ADR 0144 points 2, 5, 8; ADR 0145 point 5; GEN-221, GEN-236, GEN-126, GEN-025, REND-078, REND-080, REND-044; CON-11, CON-14, CON-29, CON-30

## Context
- ADR 0138 point 11 lets the GPU read slope from the morph-blended mesh normal, on the claim that it matches the CPU at the landform scale, and rejects a fixed-scale slope channel.
- ADR 0144 relief survives the band limit at levels 14+ (GEN-236): the mesh normal carries 1-6 m facets, and the drawn material flips rock on them (alpine golden pose, piedmont crop-3).
- SPIKE-167: a band-limited surface at a fixed level removes the speckle only at a baseline (38 m) that also erases real small landforms; at 9.5 m stamp patches remain. No fixed scale separates relief from landform.
- SPIKE-167 prototype of this decision: speckle gone at both poses, relief-free goldens byte-identical, no tile-edge signal (grid probe).
- ADR 0144 point 2 already chooses relief from the pre-relief slope; point 5 keeps `B + L` as the stored routing surface.

## Decision
1. The surface material's slope driver, on the CPU (GEN-221) and the GPU (REND-080), is the slope of the pre-relief authoritative surface: `B + L` with the authored height stamps and line items over it (GEN-026, GEN-028, WDEF-011), the field without ADR 0144's relief `R`. On a body or a region without relief it equals today's surface.
2. Every compact tile of a world with relief carries that slope as a 9 x 9 block in the spare 16 bits of its channel words (GEN-126, GEN-025), at every level, so the material does not depend on the camera's LOD (point 7); no slot bytes are added; MESH_VERSION steps. A world without relief writes code 0, and the GPU reads the morph-blended normal.
3. The mesh normal stays the lighting, detail and shadow normal (REND-078).
4. ADR 0145 point 5's suitability reads the same slope; a cover class that needs facet slope (scree on stamp faces) names it in the kind table (X2 decides).
5. Amends ADR 0138 point 11's slope bullet and withdraws its "fixed-scale slope channel" rejection for this channel; points 6, 7 and 10 stand.

## Consequences
- Relief draws in light and shadow, never in the material; material, relief and cover read one slope, with no cycle.
- Relief-free goldens stay byte-identical (SPIKE-167, measured); relief-world lit goldens move (declared change).
- X2 cover points whose drawn material differs from GEN-221's: piedmont 43.96 % -> 14.45 %, alpine 32.07 % -> 13.50 % with the CPU still on its level-13 slope (SPIKE-167).
- CPU: a relief-free height read on `HeightField`; the relief stage returns `h_pre` per vertex, so a tile adds 36 relief-free heights (the block's halo ring; the spike reads all 117), counted from the code, timed in the perf window; GPU: 4 word loads and a bilinear (SPIKE-167: 168 registers, 0 B local, +640 B binary on the RTX 3080 Ti).
- Rejected: a fixed-level band-limited slope (erases landforms or keeps stamps, SPIKE-167); the parent block (camera-LOD-dependent); a per-texel second normal (+36 % slot); screen-space filtering (view-dependent).
