Opened: 2026-12-21
Exit: S-Instancing-1 R1 (mode R)
Question: Which surface do the drawn material choice (REND-080) and cover suitability (ADR 0145 point 5) read slope from, so that local-relief facets (ADR 0144) no longer flip the drawn material into speckle?
Hypothesis: The landform surface GEN-221 already names (the band-limited surface at level 13, about 38 m on the Earth), carried to the GPU in the channel block's spare 16 bits, removes the speckle at no slot bytes and a few word loads.
Constraints: 1 day of agent work; shared machine (heavy lock, kill by PID only); no `cargo xtask perf` (perf window by the lead); production path for renders, omissions labelled; CON-11 (no planet-radius values in shaders), CON-14, CON-30; no goldens blessed.
Out of scope: cover placement code (X2); lighting and detail normals; cliffs; a GEN-221 code change (named, not built).
Evaluation (quantitative): BUILD-093 registers / local memory / binary of the lit compact fragment against main's composed source (`cargo xtask shader-stats`, RTX 3080 Ti); slot bytes against GEN-025 (12,124 B at cells 32); extra height evaluations per tile against the tile's own 1,089; fragment time at alpine-30m <= +0.1 ms (REND-077, perf window, not run here).
Evaluation (visual): alpine golden pose `lit_default_world_alpine_30m_lowsun` (640 x 360, WARP) and `piedmont-m300` crop-3 (`1240..2480, 980..1430` of 2560 x 1440, RTX, `look-compare`), before/after.
Falsifier: rock specks remain at either pose with the landform slope on, or a lattice-aligned edge appears.
Code location: branch `spike/material-scale` 687c5eed2 (throwaway; switch `PLANET_SPIKE_MATERIAL_SLOPE=1`, blend `PLANET_SPIKE_MATERIAL_MIX=k`); `prototype.patch` here

# SPIKE-167: the surface the drawn material reads slope from

## Cause (from S-Erosion-10's attribution, confirmed here)
- REND-080's slope driver is `dot(tile_normal, up)`: the morph-blended mesh normal, which at levels 14+ carries ADR 0144's relief (stamps about 3 m, GEN-236 keeps them at 4.8 m vertices and finer).
- GEN-221 (CPU) reads slope at level 13 (38 m cells): no relief facets. ADR 0138 point 11 assumed the two match "at the landform scale"; relief broke that assumption.
- Rock (`slope_cos` 0.70-0.80, 36.9-45.6 deg) flips on 1.3-5.4 m facets of a 34-35 deg landform: the specks.

## Options
| Option | Slope source | GPU (BUILD-093, RTX 3080 Ti, driver 621.01) | Slot / CPU | Speckle | Grid risk | Fits |
|---|---|---|---|---|---|---|
| (a) mesh normal (today) | morph-blended texel normal | 168 regs, 0 B local (baseline) | 0 | stays (both poses) | none | ADR 0138 p11 as written; diverges from GEN-221 and ADR 0145 p5 |
| (b) field slope at a physical baseline, per point (FD of `height(dir)` at a few metres) | ADR 0145 p5's normal | not prototyped: needs the result per texel (+4 B/texel = +4,356 B/slot, +36 %) or a block | 4 heights per sample | a few-metre baseline keeps 3-6 m stamp facets | none (lattice-free) | ADR 0145 p5 as written; full-band point samples alias relief |
| (c) landform slope: band-limited surface at level `L_m` (GEN-221's 38 m), 9 x 9 block in the channel words' spare 16 bits | **prototyped** | 168 regs, 0 B local, binary +640 B (+0.35 %); 4 word loads + bilinear | 0 slot bytes (MESH_VERSION step); +45 heights at L16, +117 L15, +357 L14, +12 L17+ per tile (own: 1,089), plus one climate block per call (memoisable) | gone (both poses) | bilinear on the 38 m lattice; none seen at 30 m or 300 m | GEN-221's scale; amends ADR 0138 p11 |
| (c') parent block (L-1 normal, already in the slot) | not prototyped | ~0 (block already read in the morph band) | 0 | partial at 30 m, stays at 1.8 m (L21 parent) | none | camera-LOD-dependent: against ADR 0138 p7 and the ground-textures spec's fixed physical scales |
| (d) blend: `mix(landform, mesh, k)` | **prototyped** at k = 0.35 | as (c) + one mix | as (c) | gone; faint grass tint returns on facets | as (c) | as (c), one more look constant |

## Measured
| Pose | Metric (`target/r1-speck.py`: share of pixels with `|L - box9(L)| > 12`) | (a) mesh | (c) landform | (d) k = 0.35 |
|---|---|---|---|---|
| alpine golden, lower right (220..640, 220..360) | speck share | 9.34 % | 0.10 % | 0.42 % |
| alpine golden, whole frame | speck share | 5.26 % | 2.34 % | 2.43 % |
| piedmont-m300 crop-3 | speck share | 4.96 % | 2.48 % | 2.94 % |
| piedmont-m300 full (look-compare index) | pixels over 8 counts vs (a) | - | 12.51 % | 7.34 % |

- The remaining speck share is cast and self shadow of the stamps (lighting, ADR 0144's relief), not material.

## Golden impact
GOLDEN_IMPACT

## Pick
- **(c), the landform slope**, for the drawn material; the mesh normal stays the lighting and detail normal. (d) only if the owner wants facet tint back (one constant, same cost).
- One slope function for GEN-221, the shader and ADR 0145 p5's cover cutoff; GEN-221 moves from full-band point samples to the band-limited `L_m` surface (stops aliasing relief at 38 m); `L_m` from `body.radius_m` (ADR 0108), no level number in the shader (CON-11 holds: the shader sees a unit cosine).
- Changes ADR 0138 point 11 (slope bullet and the rejected "fixed-scale slope channel"): draft `adr-draft-material-slope-surface.md` (proposed, ID from the lead). ADR 0145 point 5 changes only if X2 needs a finer baseline for a cover class.

## Open (for the owner and the lead)
- Look: speckle gone, no new grid form, the meadow-to-scree change at the alpine pose (the green band leaves: it came from back-tilted facets).
- Perf window: fragment time at alpine-30m (REND-077, gate +0.1 ms) and tile generation with the switch on (`relief-timing`, TEST-248), at the spike sha.
- Not run: 1.8 m poses, flight, lavapipe; the ground pack is not bound in the look-compare stills (test-render's default, as in S-Erosion-10's sheets); the alpine golden binds the CI pack.

## Visuals
![alpine 30 m low sun: (a) mesh, (c) landform, (d) blend 0.35](images/alpine-30m-lowsun-sheet.jpg)
Alpine golden pose, WARP (this machine's driver 10.0.26100.10248, not the goldens'), lit with the CI pack; left to right (a), (c), (d).

![piedmont-m300 crop-3: (a), (c), (d) top to bottom](images/piedmont-crop3-sheet.jpg)
Piedmont 300 m crop-3, RTX 3080 Ti, production capture-stills via look-compare, no ground pack; top to bottom (a), (c), (d).

![piedmont-m300 full, (a) mesh](images/piedmont-m300-mesh.jpg)
![piedmont-m300 full, (c) landform](images/piedmont-m300-landform.jpg)
![piedmont-m300 full, (d) blend 0.35](images/piedmont-m300-blend035.jpg)
Piedmont 300 m full frame (downscaled to 1280 x 720), RTX; the speckled scree on the mid-left flank turns into one patch under (c).
