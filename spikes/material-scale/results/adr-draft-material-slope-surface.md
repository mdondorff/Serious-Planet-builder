# ADR draft: the drawn material reads slope from the landform surface, not the mesh normal (amends ADR 0138 point 11)
Status: proposed (SPIKE-167, S-Instancing-1 R1, 2026-12-21; draft in the spike package, ID from the lead; for the owner's acceptance)
Date: 2026-12-21
Source: SPIKE-167 (`spikes/material-scale/results/README.md`); ADR 0138 points 6, 7, 10, 11; ADR 0144 points 2, 8; ADR 0145 point 5; ADR 0108; GEN-221, GEN-236, GEN-126, GEN-025, REND-078, REND-080, REND-044; CON-11, CON-14, CON-29, CON-30

## Context
- ADR 0138 point 11 lets the GPU read slope from the morph-blended mesh normal, on the claim that it matches the CPU at the landform scale; it rejects a fixed-scale slope channel.
- ADR 0144 relief (stamps up to about 3 m amplitude, 1.5-40 m wavelengths) survives the band limit at levels 14+ (GEN-236), so the mesh normal now carries facets the CPU's landform slope (GEN-221: level-13 lattice, about 38 m on the Earth) does not.
- Result: the drawn material flips rock on 1.3-5.4 m facets (alpine golden pose) and 2-18 m specks (piedmont crop-3); the CPU point query, placement and gameplay never see these specks.
- ADR 0145 point 5 has cover read a separate finite-difference slope at a physical baseline: three slope definitions (mesh, GEN-221, cover) for one ground.

## Decision
1. The surface material's slope driver, on the CPU (GEN-221) and the GPU (REND-080), is the slope of one **landform surface**: the band-limited surface (GEN-236) at the material level `L_m`, its lattice normals (GEN-019) bilinear.
2. `L_m` follows from `body.radius_m` (ADR 0108) as the coarsest level whose lattice cell is at most the spec's landform baseline (38 m on the Earth: level 13 at 32 cells); a fixed level number is not used.
3. A compact tile finer than `L_m` carries the landform slope as a 9 x 9 block in the spare 16 bits of its channel words (GEN-126, GEN-025; no slot bytes added; MESH_VERSION step); a tile at `L_m` or coarser leaves the code 0 and the GPU reads its morph-blended normal.
4. The mesh normal stays the lighting, detail and shadow normal (REND-078); only the material driver changes.
5. ADR 0145 point 5's slope cutoff reads the same landform slope (one function), unless X2 shows a cover class needs a finer baseline; then that class names its baseline in the kind table.
6. Amends ADR 0138 point 11 (slope bullet) and withdraws its "fixed-scale slope channel" rejection for this channel; points 6, 7 and 10 stand.

## Consequences
- Speckle from relief facets leaves the drawn material; relief still shows in light and shadow.
- Every lit golden on a relief world at levels 14+ moves (declared change); goldens without relief or below level 14 stay byte-identical.
- CPU: one band-limited block of heights per tile at the ancestor's level (+45 heights at L16, +117 at L15, +357 at L14, +12 finer; the tile itself has 1,089). GPU: 4 word loads and a bilinear in the material path.
- GEN-221 changes from full-band point samples to the band-limited surface (version step): the CPU stops aliasing relief at 38 m too.
- Grid risk: the landform slope is bilinear on the `L_m` lattice (C0 kinks on 38 m cell lines); the break-up (GEN-222) perturbs the threshold. A grid census at 30 m and 300 m is part of the change's look gate.
- Rejected: the parent block (camera-LOD-dependent, leaves specks at 1.8 m); a per-texel second normal (+36 % slot); reading the ancestor's slot on the GPU (other block bindings); screen-space filtering (view-dependent).
