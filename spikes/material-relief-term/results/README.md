Opened: 2026-12-22 (reserved by the lead); run 2026-12-22 23:50 to 2026-12-23 03:30
Exit: S-Instancing-2 R1 (mode P, prototype)
Question: Can a relief-aware material term keep a distinct material on ADR 0144 relief features without single-facet flips, on today's drawn slope (the mesh normal)?
Hypothesis: A recipe-carried term (each recipe's own unit value, boxed at a fixed physical scale, weighted by its share and response) added to the mesh slope turns facet flips into patches that follow the relief's features.
Constraints: about 5 h (47 min of it queued behind another lane's exclusive prepush); shared machine (heavy lock, kill by PID only); no perf run; no golden blessed; production path for renders, omissions labelled; CON-11, CON-14, CON-28.
Out of scope: GEN-221 (CPU) change (ADR 0145 keeps it); cover placement; ADR 0138 text (no amendment drafted: the result does not support one).
Evaluation (quantitative): flip metric on the surface-material view (`code/r1-flips.py`, set 2026-12-23 02:30, after the first lit renders); SPIKE-167's speck metric (threshold 12, owner 2026-12-22) on lit stills; grid probe (`code/r1-grid.py`); BUILD-093 counts.
Evaluation (visual): `look-compare` sheets with `--ground-pack ground-1024`, RTX 3080 Ti, 2560 x 1440: alpine 30 m and 1.8 m low sun (the low-sun obliques), piedmont-m300 full and crop-3; alpine golden pose (WARP, CI pack) off/on.
Falsifier: facet flips remain where the term acts, or the term draws its own pattern (lattice or blotches) not tied to a relief feature.
Code location: branch `spike/material-relief-term` (throwaway; pushed), code at c51f121e2. Switches: `PLANET_SPIKE_MRT=1` (write the term), `PLANET_SPIKE_MRT_K=k` (shader gain; 0 = main bit for bit), `PLANET_SPIKE_MRT_NOISE=b` (noise recipes' weight, default 0), `PLANET_SPIKE_MRT_STEP=m` (box step, default 4 m), `PLANET_SPIKE_MRT_C` (presence part, default 0), `PLANET_SPIKE_MRT_VIEW=1` (term as albedo), `PLANET_SPIKE_MRT_STATS=1`, `PLANET_SPIKE_GRID_MASK=path` (golden test only).
Finding: The term removes single-facet flips where it acts (alpine 30 m material view: isolated flips 0.179 % -> 0.042-0.076 %, small islands 114 -> 33-47 /Mpx; piedmont crop-3: isolated flips 1.12 % -> 0.60-0.70 %, small islands 1,020 -> 387-504 /Mpx), adds no tile-edge signal, and costs 0 registers, 0 B local and +2,176 B binary; but it is not neutral in coverage (bare ground 13 % -> 38-45 % in crop-3) and, through the meadow noise recipe, draws a camouflage pattern of bare blotches at the noise's 48 m scale over the whole piedmont (full-frame flips 0.40 % -> 0.64-1.21 %). The stamp recipe alone gives a clean feature-following term but is 0 where the alpine specks are (they come from meadow facets).
Decision: park (proposal): keep main's drawn material; the term as built is not promoted. Re-open only with the owner's look on the alpine sheets and a coverage-neutral form (below), one round of at most 0.5 day, else close at the day-1.5 park line.
Research-Review: not run (park, not promote).

# SPIKE-169: a relief-aware material term on today's slope

## The term
- Per point, on the CPU (`LocalRelief::spike_material_term`, `ErosionField::spike_material_term_at`): `u = f * sum_i s_i r_i b_i (c + box3x3(v_i / A_i))`.
  - `s_i r_i`: the recipe's share and amplitude response (GEN-232), the same bits the relief uses; `f` the land split; 0 under the sea and in a full bowl.
  - `v_i / A_i`: the recipe's unit value (stamps: `sum w_f e_f / sqrt(sum w_f^2)`, unit RMS; noise: its fBm over `A`), boxed 3 x 3 at offsets of `max(4 m, vertex spacing)`: a fixed physical scale on fine tiles, the tile's own band on coarse ones.
  - `b_i`: the recipe's material weight (prototype: stamps 1, noise from `PLANET_SPIKE_MRT_NOISE`; production: a key in the recipe text, GEN-232). `c = 0` in every run.
  - Reads no drawn slope and no surface material (no cycle, ADR 0144 point 2); never the raw facet slope.
- Transport: the height word's free top byte (q holds at most 2^24 - 1 levels, GEN-019), coded `128 + round(127 clamp(u / 2, -1, 1))`, 0 = none. 0 slot bytes. Every CPU reader masks (`SPIKE_Q_MASK`); the mesh key re-keys while the switch is on.
- Shader (`spike_mrt`): bilinear over the own lattice, mixed by the morph factor with the bilinear over the even lattice (the parent's vertices); `slope_cos = dot(n, up) - K u`, compiled only when `K != 0`.
- Term range (alpine, tiles L16-19, noise carried, `PLANET_SPIKE_MRT_STATS`): mean per-tile p5 -0.78, p50 0.03, p95 0.78 (2,640 tiles); stamps only (L16-18): p5 -0.45, p95 0.44 (1,449 tiles).

## Criteria
| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| Facet flips where the term acts | look + metric | owner 2026-12-22 ("R1 neither"; main better despite specks); flip metric set 2026-12-23 02:30 | alpine 30 m material view isolated flips 0.179 -> 0.076 / 0.042 %, islands 114 -> 47 / 33 /Mpx; crop-3 isolated flips 1.117 -> 0.701 / 0.595 %, islands 1,020 -> 504 / 387 /Mpx | pass |
| No new pattern of the term's own | look | brief 2026-12-22 (falsifier) | piedmont full: bare blotches at the meadow noise's scale everywhere (sheet); full-frame flips 0.399 -> 0.644 / 1.207 %, islands 1,144 -> 1,294 / 1,890 /Mpx | fail |
| Rock stays on relief features (main's strength over (e)) | look | owner 2026-12-22 | alpine 30 m: rock/scree on the relief's crests in coherent patches; coverage 19 -> 40-45 % grey | pass, coverage changed (owner's look) |
| Speck metric (SPIKE-167, threshold 12) | descriptive | owner 2026-12-22 | rises everywhere it is measured on lit stills (table below): it counts the scree and rock texture, whose area grows | not a gate (SPIKE-167 calibration note) |
| Grid probe | metric | SPIKE-167 method, 2026-12-22 | band / control 0.87 off, 0.94 on; `|on - off|` band / control 0.98 | pass |
| BUILD-093 | count | ADR 0142 | FS 168 regs, 0 B local, +2,176 B binary (+1.2 %); VS unchanged except +128 B for the mask | pass (timing not run) |
| ADR 0145 agreement diagnostic | diagnostic | brief: "if cheap" | not run | omitted |

## Measured
### Flip metric, surface-material view (`code/r1-flips.py`: green against grey by hue, sky excluded)
| Pose | main | K 0.15 | K 0.30 |
|---|---|---|---|
| piedmont full: isolated flips % / small islands /Mpx / grey % | 0.399 / 1,144 / 16.8 | 0.644 / 1,294 / 27.5 | 1.207 / 1,890 / 34.8 |
| piedmont crop-3 | 1.117 / 1,020 / 13.1 | 0.701 / 504 / 38.5 | 0.595 / 387 / 45.2 |
| alpine 30 m | 0.179 / 114 / 21.1 | 0.076 / 47 / 40.5 | 0.042 / 33 / 45.6 |
| alpine 1.8 m | 0.002 / 1 / 20.6 | 0.004 / 5 / 19.0 | 0.003 / 4 / 18.5 |

- The speck metric on the material view (flat colours, no texture) falls at alpine 30 m: 7.55 -> 4.37 / 3.30 %; it rises at piedmont full 5.44 -> 12.02 / 17.06 % and crop-3 16.01 -> 23.52 / 24.50 %.

### Lit stills (`code/r1-patches.py`; speck % / green % / green patches /Mpx / grey patches /Mpx)
| Pose | main | K 0.15 | K 0.30 | K 0.50 |
|---|---|---|---|---|
| alpine 30 m | 0.63 / 81.0 / 29 / 62 | 1.59 / 60.5 / 20 / 10 | 1.99 / 55.1 / 10 / 7 | 2.29 / 52.4 / 9 / 6 |
| alpine 1.8 m | 25.94 / 83.6 / 7 / 59 | 26.28 / 84.0 / 2 / 30 | 26.02 / 84.4 / 6 / 26 | 25.73 / 84.1 / 3 / 20 |
| piedmont full | 1.75 / 52.0 / 64 / 39 | 4.82 / 45.7 / 64 / 142 | 9.04 / 41.1 / 69 / 256 | not run |
| piedmont crop-3 | 4.96 / 69.7 / 181 / 170 | 8.67 / 53.9 / 115 / 163 | 11.38 / 49.0 / 108 / 127 | not run |
| alpine golden pose, WARP, CI pack, lower right / whole (K 0.30) | 9.31 / 5.51 | - | 16.33 / 13.19 | - |

- `look-compare` pixels over 8 counts against main: alpine 30 m 95.99 / 98.15 / 98.55 %; alpine 1.8 m 21.61 / 44.60 / 72.51 %; piedmont 29.55 / 46.64 %.
- Stamps only (`PLANET_SPIKE_MRT_NOISE=0`, K 0.08, alpine 30 m): 2.9 % of pixels over 8 counts; the term view shows it 0 near the camera, where the specks are.
- Main with the switch off matches the blessed alpine golden on this WARP (test pass, 2026-12-23).

## Readings (not measured)
- Alpine 30 m: the white facet speckle becomes large scree patches on the meadow noise's crests, grass in its hollows; edges soft at K 0.30 and 0.50, a speck fringe at K 0.15.
- Alpine 1.8 m: grass in the term's hollows, scree on its crests; fewer scattered scree bits than main.
- Piedmont: the meadow-carried term mottles every moderate slope into green and bare blotches (camouflage); the stamp areas on the ridge read as before. In the K 0.30 diff the sky darkens slightly: the frame's exposure follows the brighter ground.
- Golden pose: the rock patch at lower right grows into a continuous band across the slope.

## Why it fails as built, and the one form worth a round
- The term is zero-mean, but the material responses are not symmetric around the landform's slope (alpine 0.82 sits inside the grass ramp 0.80-0.88), so a symmetric push turns grass into scree far more than the reverse: coverage moves.
- The meadow's noise is everywhere on land; carrying it makes its 48 m pattern a material pattern everywhere.
- A coverage-neutral form: shift by `K (u - E[u | landform])` only inside the facet-flip band (where `|slope_cos - ramp corner| < spread of the facet slope`), stamps carried, noise carried only by a recipe that says so. Not built.

## Cost
- GPU: `shader-stats.txt` (RTX 3080 Ti, driver 621.01, naga 30.0.1; constants `SURFACE_MATERIAL=1`; source K 0 against K 0.30 of the same binary): FS 168 -> 168 registers, 0 B local, 181,632 -> 183,808 B binary; VS 120 registers, 44,544 B (SPIKE-167's main: 44,416 B; +128 B is the height mask).
- CPU (counted from the code, not timed): one extra relief point read per vertex (drivers, lattice) plus 9 boxed reads per carried recipe and face (stamps: 27 bilinear taps each); about the cost of the relief stage again per tile. The stills' draw times (alpine 30 m: 72 s main, 153-269 s with the term) were taken with other runs in the second heavy slot: not a measurement.

## Omissions
- No perf window: fragment time (REND-077) and tile generation (TEST-248) not run.
- Shore fade `F` not applied to the term (land split and bowls only).
- Term at even vertices equals the parent's only where the box step is fixed (fine tiles); on coarse tiles the step follows the spacing, so morph-to-parent differs slightly; no flight run across a level boundary.
- Material view: the classes are a hue proxy (green against grey), not material ids; the bottom 12 % (note text) cut.
- Grid probe at the golden pose only (one cube face, levels 7-16); no cube-face edge in view.
- Lavapipe not run; no stamped (authored) relief world rendered.
- ADR 0145's agreement diagnostic not run; no ADR 0138 draft (nothing to amend under park).

## Visuals
![alpine 30 m](images/alpine-30m-sheet.jpg)
Alpine 30 m low sun, RTX, ground-1024: main, K 0.15, K 0.30, K 0.50, then the diffs against main.

![alpine 30 m material view](images/alpine-30m-mat-sheet.jpg)
Alpine 30 m, surface-material view: main, K 0.15, K 0.30 and the diffs.

![alpine 1.8 m](images/alpine-1p8m-sheet.jpg)
Alpine 1.8 m low sun: the same columns.

![piedmont](images/piedmont-sheet.jpg)
Piedmont 300 m: main, K 0.15, K 0.30 and the diffs.

![piedmont material view](images/piedmont-mat-sheet.jpg)
Piedmont 300 m, surface-material view: main, K 0.15, K 0.30 and the diffs.

![piedmont crop-3](images/piedmont-crop3.jpg)
Crop-3 (1240..2480, 980..1430): lit (top), material view (bottom); main, K 0.15, K 0.30.

![term view](images/term-view-alpine-30m.jpg)
The term itself at alpine 30 m (noise carried): red pushes to rock, blue to grass.

![golden pose](images/golden-pose-off-on.jpg)
Alpine golden pose, WARP, CI pack: off (left), K 0.30 (right).
