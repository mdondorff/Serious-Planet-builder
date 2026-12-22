Opened: 2026-12-21
Exit: S-Instancing-1 R1 (mode R)
Question: Which surface do the drawn material choice (REND-080) and cover suitability (ADR 0145 point 5) read slope from, so that local-relief facets (ADR 0144) no longer flip the drawn material into speckle?
Hypothesis: The landform surface GEN-221 already names (the band-limited surface at level 13, about 38 m on the Earth), carried to the GPU in the channel block's spare 16 bits, removes the speckle at no slot bytes and a few word loads.
Constraints: 1 day of agent work; shared machine (heavy lock, kill by PID only); no `cargo xtask perf` (perf window by the lead); production path for renders, omissions labelled; CON-11 (no planet-radius values in shaders), CON-14, CON-30; no goldens blessed.
Out of scope: cover placement code (X2); lighting and detail normals; cliffs; a GEN-221 code change (named, not built).
Evaluation (quantitative): BUILD-093 registers / local memory / binary of the lit compact fragment against main's composed source (`cargo xtask shader-stats`, RTX 3080 Ti); slot bytes against GEN-025 (12,124 B at cells 32); extra height evaluations per tile against the tile's own 1,089; speck share (`code/r1-speck.py`, calibrated below); grid probe (`code/r1-grid.py`); fragment time at alpine-30m <= +0.1 ms (REND-077, perf window, not run here).
Evaluation (visual): alpine golden pose `lit_default_world_alpine_30m_lowsun` (640 x 360, WARP, CI pack) and `piedmont-m300` crop-3 (`1240..2480, 980..1430` of 2560 x 1440, RTX, `look-compare`), before/after.
Falsifier: rock specks remain at either pose with the pick on, or a lattice-aligned edge appears.
Code location: branch `spike/material-scale` b31ce2e0e (throwaway; pushed); `prototype.patch` here. Switches: `PLANET_SPIKE_MATERIAL_SLOPE=1`, `PLANET_SPIKE_MATERIAL_SOURCE=relief-free` (e), `PLANET_SPIKE_MATERIAL_LEVEL=N` (default 13), `PLANET_SPIKE_MATERIAL_MIX=k`, `PLANET_SPIKE_GRID_MASK=path` (alpine test only)
Finding: The slope of the relief-free surface `B + L` (e), carried in the channel words' spare 16 bits, removes the speckle (alpine lower right 9.34 % -> 0.10 %, piedmont crop-3 4.96 % -> 2.50 %), keeps every relief-free golden byte-identical (measured), adds no tile-edge signal (grid probe band/control 1.17 vs 1.16 under (a)) and costs 168 registers, 0 B local, +640 B binary and 0 slot bytes; no fixed baseline (c) does both, since 38 m erases real small landforms and 9.5 m leaves a stamp patch.
Decision: park: keep the mesh normal (the row's park default) until the lead or the owner accepts the speck metric set after the first rows (one dated line below); the evidence favours (e), and the ADR draft stays proposed. Unpark: that line, then research-review again, then promote (e).
Research-Review: NOT READY a4588ef43 (second review, 2026-12-22): Q1, Q2 and Q4 yes; Q3 no: the speck threshold (12) was set after the first rows, no owner or lead line accepts it, and the calibration's timing is not shown by a file.
2026-12-22 (R1 agent): metric `code/r1-speck.py` (share of `|L - box9(L)| > 12`) was set at 22:20 on 2026-12-21, after the first renders (22:06, 22:19). Its synthetic calibration (`code/r1-calib.py`) first ran on 2026-12-22 before the (e) numbers existed (agent transcript only); the committed `calib.txt` is a re-run at 01:53, after them. No pass threshold is set: the speck numbers describe, they do not gate.
Metric acceptance (open): `<date> <lead or owner>: accepted the speck metric and threshold 12 set after the first rows` or a new pre-set metric and threshold.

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
| (c) band-limited surface at a fixed level, 9 x 9 block in the channel words' spare 16 bits | prototyped: 168 regs, 0 B local, +640 B binary (+0.35 %); 4 word loads + bilinear | 0 slot bytes (MESH_VERSION step); ancestor block +45 heights at L16, +117 L15, +357 L14, +12 L17+ (own 1,089) | L13: gone; L15: one stamp patch left | L13: lost (pad rim, bowl flank); L15: pad and bowl rims lost | as (e) |
| (c') parent block (L-1 normal, in the slot today) | ~0 | 0 | partial at 30 m, stays at 1.8 m | kept | camera-LOD-dependent (against ADR 0138 p7) |
| (d) `mix(landform, mesh, k)` | prototyped at k = 0.35: as (c) + one mix | as (c) | gone at L13; faint facet tint back | as (c) | as (c) |
| **(e) slope of the relief-free surface `B + L`, same 9 x 9 transport** | **prototyped**: the GPU code of (c), unchanged: 168 regs, 0 B local, +640 B binary | 0 slot bytes; 117 relief-free heights per relief tile (81 points + 36 halo, counted from the code, not timed); a relief-free height read on `HeightField` (default `None`) | gone (measured below) | kept: relief-free fixtures byte-identical (measured below) | probe: no tile-edge signal (below) |

- Raw GPU counts: `shader-stats.txt`. (e) changes only CPU code (`crates/generators`), so its shader is (c)'s byte for byte.
- (e)'s CPU read is `h_pre` of ADR 0144's relief stage (`ErosionField::relief_pre_height`, a copy of `relief_sample` up to `h_pre`); wrappers forward it; authored stamps (`StampStage`) are ignored in the spike.

## Measured
| Pose (speck share, `code/r1-speck.py`) | (a) | (c) L13 | (c) L15 | (d) L13, k 0.35 | (e) |
|---|---|---|---|---|---|
| alpine golden, lower right (220..640, 220..360) | 9.34 % | 0.10 % | 2.02 % | 0.42 % | 0.10 % |
| alpine golden, whole frame | 5.26 % | 2.34 % | 3.30 % | 2.43 % | 2.34 % |
| piedmont-m300 crop-3 | 4.96 % | 2.48 % | not run | 2.94 % | 2.50 % |
| piedmont-m300 full: pixels over 8 counts vs (a) (look-compare index) | - | 12.51 % | not run | 7.34 % | 12.53 % |

- (e) and (c) L13 agree at both poses: on these fixtures `B + L` has no feature finer than the L13 band (102 m layer cells), and all relief sits above it.
- Reading, not measured: the remaining speck share looks like the stamps' cast and self shadow (no shadow-off render was made).

### Speck metric calibration (TEST-155 style, 2026-12-22)
| Synthetic speck contrast (1 x 1 and 2 x 2 specks, shares 1 / 5 / 20 %, flat, gradient and real blurred backgrounds) | measured share against known |
|---|---|
| 8 (below threshold) | 0 (blind by design) |
| 13 | 84.3-100 % of known (worst at a 20 % share) |
| 16, 30, 60 | within 0.04 percentage points |
| no specks, all backgrounds | 0.00 % |

- At the alpine pose under (a), 42 % of counted speck pixels lie at contrast 12-16 (median 17): the (a) shares are lower bounds by at most about 7 % relative; the before/after direction stands.

### Grid probe (alpine pose, 2026-12-22)
- Mask: the same frame with the tile overlay (`Overlay::Tiles`, `PLANET_SPIKE_GRID_MASK`); line pixels = overlay outliers of the overlay colour in components of 60 px or more; band = lines dilated 1 px; control = the band moved 8 and 12 px (same regions, off the edges). 755 nodes, levels 7-16, one cube face (Face 1): no cube-face edge in view.

| Image | speck band | speck control | band / control | gradient band / control |
|---|---|---|---|---|
| (a) | 9.93 % | 8.57 % | 1.16 | 1.15 |
| (e) | 7.99 % | 6.85 % | 1.17 | 1.14 |
| `|e - a|` mean | 5.29 | 5.17 | 1.02 | - |

- (e) adds no signal along tile (node) edges: its ratios equal (a)'s, and its change against (a) is the same on and off the edges.
- Not probed: cube-face edges (none in view), the 9 x 9 word lattice inside a tile (bilinear, C0; no crease seen by eye at either pose), the L13/L14 boundary in flight.

## Golden impact (WARP on this machine; switch off, then on)
| Golden | off (vs blessed) | (c) L13 | (c) L15 | (e) |
|---|---|---|---|---|
| lit_material_pad_eye1p8m | match | 22,246 px, max 94 | 16,503 px | match |
| lit_material_flank_30m | 4 px, max 1 (driver noise) | 64,364 px, max 95 | 57,842 px | 4 px, max 1; candidate byte-identical to off |
| lit_material_site_3km | match | 770 px, max 73 | match | match |
| lit_material_shore_60m | 1 px, max 1 | 1 px | 1 px | 1 px; byte-identical to off |
| lit_default_world_alpine_30m_lowsun | 150,534 px, max 59 (this WARP driver 10.0.26100.10248 differs from the goldens') | 215,205 px, max 106 | 200,153 px | 215,191 px, max 106 |
| gpu_one_material*, gpu_liquid* | pass | pass | not run | pass |

- (e) confirms the projection: relief-free goldens do not move; only the relief-world alpine golden moves (declared change, for the owner's `/bless` after acceptance).

## Pick
- **(e), the slope of the relief-free surface `B + L`**, for the drawn material; the mesh normal stays the lighting, detail and shadow normal.
- One slope for GEN-221, the shader and ADR 0145 p5's cover suitability (ADR 0144 p2 already chooses relief from the pre-relief slope, so material, relief and cover read one surface, with no cycle).
- Production form differs from the spike in one point: the code is written on every tile of a world with relief, not only above level 13, so the drawn material does not change with the camera's LOD (ADR 0138 p7). Cost: 117 heights per tile at every level.
- ADR 0138 point 11 changes: draft `adr-draft-material-slope-surface.md` (proposed, ID from the lead). ADR 0145 point 5 changes only if X2 shows a cover class needs facet slope.

## Open (owner and lead)
- Metric acceptance (lead or owner): the open line in the header; unparks the row.
- Look (owner): speckle gone, the green facet band at the alpine pose leaves (sheets below).
- Perf window: fragment time at alpine-30m (REND-077, gate +0.1 ms) and tile generation with the switches on (`relief-timing`, TEST-248), spike sha b31ce2e0e. GPU code equals (c)'s.
- Not run: 1.8 m relief poses, flight across the L13/L14 boundary, lavapipe, cube-face edges, authored stamps; the look-compare stills bind no ground pack (test-render's default); the alpine golden binds the CI pack.

## Visuals
![alpine 30 m low sun: (a) vs (e)](images/alpine-30m-lowsun-a-vs-e.jpg)
Alpine golden pose, WARP, CI pack: (a) mesh normal, (e) relief-free slope.

![piedmont-m300 crop-3: (a) vs (e)](images/piedmont-crop3-a-vs-e.jpg)
Piedmont 300 m crop-3, RTX 3080 Ti, capture-stills via look-compare, no ground pack: (a) top, (e) bottom.

![piedmont-m300 full, (a)](images/piedmont-m300-mesh.jpg)
![piedmont-m300 full, (e)](images/piedmont-m300-relieffree.jpg)
Piedmont 300 m full frame, RTX, 1280 x 720: (a), (e).

![grid probe mask](images/alpine-grid-probe-mask.jpg)
Grid probe: the tile-overlay frame (left); line yellow, band green, interior blue (right).

![alpine 30 m low sun: (a), (c) L13, (c) L15, (d)](images/alpine-30m-lowsun-sheet.jpg)
![piedmont-m300 crop-3: (a), (c) L13, (d)](images/piedmont-crop3-sheet.jpg)
![fixture goldens, blessed vs (c) L13](images/material-goldens-sheet.jpg)
![fixture goldens, blessed vs (c) L15](images/material-goldens-l15-sheet.jpg)
Earlier rows: (c) and (d) at both poses; the fixture goldens under (c) L13 and L15 (pad and bowl rims erased), which (e) leaves byte-identical.
