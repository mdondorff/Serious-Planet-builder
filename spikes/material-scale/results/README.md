Opened: 2026-12-21
Exit: S-Instancing-1 R1 (mode R)
Question: Which surface do the drawn material choice (REND-080) and cover suitability (ADR 0145 point 5) read slope from, so that local-relief facets (ADR 0144) no longer flip the drawn material into speckle?
Hypothesis: The landform surface GEN-221 already names (the band-limited surface at level 13, about 38 m on the Earth), carried to the GPU in the channel block's spare 16 bits, removes the speckle at no slot bytes and a few word loads.
Constraints: 1 day of agent work; shared machine (heavy lock, kill by PID only); no `cargo xtask perf` (perf window by the lead); production path for renders, omissions labelled; CON-11 (no planet-radius values in shaders), CON-14, CON-30; no goldens blessed.
Out of scope: cover placement code (X2); lighting and detail normals; cliffs; a GEN-221 code change (named, not built).
Evaluation (quantitative): BUILD-093 registers / local memory / binary of the lit compact fragment against main's composed source (`cargo xtask shader-stats`, RTX 3080 Ti); slot bytes against GEN-025 (12,124 B at cells 32); extra height evaluations per tile against the tile's own 1,089; fragment time at alpine-30m <= +0.1 ms (REND-077, perf window, not run here).
Evaluation (visual): alpine golden pose `lit_default_world_alpine_30m_lowsun` (640 x 360, WARP) and `piedmont-m300` crop-3 (`1240..2480, 980..1430` of 2560 x 1440, RTX, `look-compare`), before/after.
Falsifier: rock specks remain at either pose with the landform slope on, or a lattice-aligned edge appears.
Code location: branch `spike/material-scale` 4b678b557 (local to the R1 worktree; throwaway); `prototype.patch` here. Switches: `PLANET_SPIKE_MATERIAL_SLOPE=1`, `PLANET_SPIKE_MATERIAL_LEVEL=N` (default 13), `PLANET_SPIKE_MATERIAL_MIX=k`
Finding: The landform slope at level 13 reduces the speck metric (alpine lower-right speck share 9.34 % -> 0.10 %, piedmont crop-3 4.96 % -> 2.48 %) at 168 registers, 0 B local, +640 B binary and 0 slot bytes, but no fixed baseline separates relief from landform: 38 m also erases real small landforms (fixture pad rim, 20 m bowl flank: 22,246 and 64,364 px moved) and 9.5 m (level 15) leaves a stamp patch (2.02 %). Projection, not run: the slope of the relief-free surface `B + L` would separate them by origin, leave relief-free goldens byte-identical and ride the same transport.
Decision: revise: prototype (e), the relief-free slope (a relief-free height read on `HeightField` into the same 9 x 9 transport), render both poses and the goldens, then close with promote; the (c) transport and GPU cost stand.
Research-Review: NOT READY (research-review, 2026-12-22, 4c8f6a1aa): pick (e) not prototyped; speck metric set after the first rows and not calibrated (TEST-155); shadow and grid claims unmeasured. Answered by the Decision above.
2026-12-22 (R1 agent): the speck metric (`target/r1-speck.py`, share of `|L - box9(L)| > 12`) was set after the first renders (22:06 / 22:19, metric 22:20); it has no synthetic calibration; read its numbers as a description, not a gate.

# SPIKE-167: the surface the drawn material reads slope from

## Cause (S-Erosion-10's attribution, confirmed)
- REND-080's slope driver is `dot(tile_normal, up)`, the morph-blended mesh normal; at levels 14+ it carries ADR 0144's relief (stamps about 3 m amplitude; GEN-236 keeps them at 4.8 m vertices and finer).
- GEN-221 (CPU) reads slope at level 13 (38 m cells). ADR 0138 point 11 assumed the two agree "at the landform scale"; relief broke the assumption.
- Rock (`slope_cos` 0.70-0.80, 36.9-45.6 deg) flips on 1.3-5.4 m facets of a 34-35 deg landform: the specks.

## Options
| Option | GPU (BUILD-093) | Slot / CPU | Speckle | Real small landforms | Grid risk |
|---|---|---|---|---|---|
| (a) mesh normal (today) | 168 regs, 0 B local, 181,632 B binary | 0 | stays | kept | none |
| (b) FD normal of `height(dir)` at a few metres (ADR 0145 p5) | not prototyped; per texel +4 B (+36 % slot) or a block | 4 heights per sample | a few-metre baseline keeps 3-6 m stamp facets | kept | none |
| (c) band-limited surface at a fixed level, 9 x 9 block in the channel words' spare 16 bits | **prototyped**: 168 regs, 0 B local, +640 B binary (+0.35 %); 4 word loads + bilinear | 0 slot bytes (MESH_VERSION step); ancestor block +45 heights at L16, +117 L15, +357 L14, +12 L17+ (own 1,089), plus one unused climate block per call | L13: gone; L15: one stamp patch left | L13: lost (pad rim, bowl flank) and a ragged rock skirt at cone feet; L15: pad and bowl rims lost | bilinear on the level's lattice; no grid probe run (none seen by eye) |
| (c') parent block (L-1 normal, in the slot today) | ~0 | 0 | partial at 30 m, stays at 1.8 m | kept | none; camera-LOD-dependent (against ADR 0138 p7) |
| (d) `mix(landform, mesh, k)` | **prototyped** at k = 0.35: as (c) + one mix | as (c) | gone at L13; faint facet tint back | as (c) | as (c) |
| (e) slope of the relief-free surface `B + L`, same 9 x 9 transport | not prototyped; as (c) | 0 slot bytes; projection: about 117 relief-free heights per tile (no ancestor block); needs a relief-free height read on `HeightField` | projection: removed by origin (relief never enters) | kept: relief-free tiles write no code and draw today's mesh normal | none from relief; `B + L` has no feature below the 102 m layer cell, so 9 x 9 resolves it from L14 down |

- Raw counts: `shader-stats.txt` (adapter, driver, naga, source hashes).
- (c) at L13 is the closest proxy for (e) on the relief worlds rendered here: `B + L` sits below the L13 band (102 m cells) and the stamps above it. The proxy also drops the relief's 76-200 m band, which (e) would keep in the material.

## Measured
| Pose (metric `target/r1-speck.py`: share of pixels with `|L - box9(L)| > 12`) | (a) | (c) L13 | (c) L15 | (d) L13, k 0.35 |
|---|---|---|---|---|
| alpine golden, lower right (220..640, 220..360) | 9.34 % | 0.10 % | 2.02 % | 0.42 % |
| alpine golden, whole frame | 5.26 % | 2.34 % | 3.30 % | 2.43 % |
| piedmont-m300 crop-3 | 4.96 % | 2.48 % | not run | 2.94 % |
| piedmont-m300 full: pixels over 8 counts vs (a) (look-compare index) | - | 12.51 % | not run | 7.34 % |

- Reading, not measured: the remaining speck share looks like the stamps' cast and self shadow (no shadow-off render was made).

## Golden impact (WARP on this machine; switch off, then on)
| Golden | off (vs blessed) | (c) L13 | (c) L15 |
|---|---|---|---|
| lit_material_pad_eye1p8m | match | 22,246 px, max 94 | 16,503 px |
| lit_material_flank_30m | 4 px, max 1 (driver noise) | 64,364 px, max 95 | 57,842 px |
| lit_material_site_3km | match | 770 px, max 73 | match |
| lit_material_shore_60m | 1 px, max 1 | 1 px (unchanged) | 1 px |
| lit_default_world_alpine_30m_lowsun | 150,534 px, max 59 (this WARP driver 10.0.26100.10248 differs from the goldens') | 215,205 px, max 106 | 200,153 px |
| gpu_one_material*, gpu_liquid* (relative) | pass | pass | not run |

- Under (e) the four lit_material goldens (no relief) stay byte-identical by construction (code 0); only relief-world lit goldens move (today: the alpine golden). Inferred, not run.

## Pick
- **(e), the slope of the relief-free surface `B + L`** (recommended, not yet prototyped; the next step of the Decision), for the drawn material; the mesh normal stays the lighting and detail normal. Transport and GPU cost as the (c) prototype. (d) only if the owner wants facet tint back.
- One slope for GEN-221, the shader and ADR 0145 p5's cover suitability (ADR 0144 p2 already chooses relief from the pre-relief slope, so material, relief and cover read one surface, with no cycle).
- ADR 0138 point 11 changes (slope bullet; the rejected "fixed-scale slope channel"): draft `adr-draft-material-slope-surface.md` (proposed, ID from the lead). ADR 0145 point 5 changes only if X2 shows a cover class needs facet slope.

## Open (owner and lead)
- Look: speckle gone at both poses, no new grid form (no probe run); the green band at the alpine pose leaves (reading: it came from back-tilted facets, not measured).
- Perf window: fragment time at alpine-30m (REND-077, gate +0.1 ms) and tile generation with the switch on (`relief-timing`, TEST-248), spike sha 4b678b557.
- Not run: (e) itself, 1.8 m relief poses, flight, lavapipe, cube-face-edge continuity of the block; the look-compare stills bind no ground pack (test-render's default, as in S-Erosion-10's sheets); the alpine golden binds the CI pack.

## Visuals
![alpine 30 m low sun: (a), (c) L13, (c) L15, (d)](images/alpine-30m-lowsun-sheet.jpg)
Alpine golden pose, WARP, CI pack: (a) mesh, (c) L13, (c) L15, (d) L13 + 0.35 mesh.

![piedmont-m300 crop-3: (a), (c) L13, (d) top to bottom](images/piedmont-crop3-sheet.jpg)
Piedmont 300 m crop-3, RTX 3080 Ti, capture-stills via look-compare, no ground pack: (a), (c) L13, (d).

![piedmont-m300 full, (a)](images/piedmont-m300-mesh.jpg)
![piedmont-m300 full, (c) L13](images/piedmont-m300-landform.jpg)
![piedmont-m300 full, (d)](images/piedmont-m300-blend035.jpg)
Piedmont 300 m full frame, RTX, 1280 x 720: the speckled scree on the mid-left flank becomes one patch under (c).

![fixture goldens, blessed vs (c) L13](images/material-goldens-sheet.jpg)
![fixture goldens, blessed vs (c) L15](images/material-goldens-l15-sheet.jpg)
lit_material pad (1.8 m), flank (30 m), site (3 km), WARP: blessed golden left, (c) right. L13 erases the pad and bowl rims' rock and skirts the cone feet; L15 keeps the cones, still erases the rims.
