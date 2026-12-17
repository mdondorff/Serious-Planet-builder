# SPIKE-166 Natural local relief: a driver-chosen relief of 12-200 m after the bake (S-GroundTex-8 E3)

Opened: 2026-12-16
Exit: S-GroundTex-8 E3 (mode P)
Question: can a text recipe per surface material give 12-200 m relief after the bake that reads as rock and meadow, not as uniform creases, within frame time unchanged and tile generation <= +25 %?
Hypothesis: replacing the crease band on land by recipe relief (noise or stamps) chosen by ADR 0138's material weights removes the worms, keeps the store bit-equal under GEN-187's pin, and costs about what the creases cost once the drivers are read at fixed cells.
Constraints: CPU canonical (CON-28), libm and integer hashes, bit-exact on any thread count (CON-14, CON-30); no planet-radius value in WGSL (CON-11); the store unchanged (pin at the layer's centres, SPIKE-113); no cut under a lake's level in its rim and shore band; one heavy job at a time; about 3 agent-days; sheet by 2026-12-18 12:00.
Out of scope: product geometry under 12 m; boulders and overhangs; lake extent and sill on the final surface (O8); a node-graph UI; the port to main.
Evaluation (quantitative): tile generation against main on the same tiles, 1 thread and all threads (<= +25 %); GPU twin against the CPU (bound declared before measuring: |GPU - CPU| <= 1 mm, CON-14's height bound); water-guard violations in the band (target 0); grid check (cell-phase RMS modulation and four-fold axis alignment of the relief's gradient) against main.
Evaluation (visual): look-compare sheets, columns main, noise, stamps, sub-12 m; poses at 1.8 m, 30 m and 300 m over the four bench regions (alpine at the owner's f47911 and f35510); sun 20 degrees up; CPU hillshade crops of five places.
Falsifier: the variants keep the worms or show a grid form, or cost over +25 % with no lever left.
Code location: branch `spike/local-relief` (throwaway; never merged).
Finding: recipe relief chosen by ADR 0138's material removes the worms in both methods, keeps the store bit-equal, meets the water guard (0 cuts) and the twin bound (0.11 mm against 1 mm); tile generation costs +44 % (noise) and +47 % (stamps) against the +25 % gate, and the GEN-187 pin draws the layer's grid as amplitude in main and in every pinned variant.
Decision: revise (lead, 2026-12-17; row parked unless the owner rules otherwise at the look): tile generation fails +25 %; the port waits for a pin ADR, the cost levers and a quiet timing run; the owner picks noise or stamps on the sheet.

## Answer (2026-12-17; sheet and numbers at `spike/local-relief` 025537e1f unless a row says otherwise)
- **Worms: gone in both methods.** On land the crease band (GEN-109) is replaced, not retuned (E3 attribution, `attribution.md` beside this record, #2056: the worms are the crease form over octaves 7-11). Rock and meadow get their own relief from ADR 0138's material weights; the CPU hillshades show no loop-and-branch valleys in either method (Visuals).
- **Look, my reading (not measured):** stamps rock reads as gullied bands with ribs down the fall line (piedmont, f47911); noise rock reads mottled and craggy; both meadows read as soft hummocks, smoother than main; on soil (f35510) the variants are calm where main shows its worm network, perhaps too calm (the meadow recipe's 0.6 m). Faults: stamps draw a thin bright gouge where a little rock weight mixes into meadow (f35510 30 m). No grid-aligned form seen in any still. The owner picks from the sheet.
- **Store:** relief pinned at the layer's centres (GEN-187's bilinear pin): at 16,000 random stored samples the drawn ground equals base plus change exactly, every variant (`raw/store-check.md`). Per the attribution no recipe term sits above a 64 m lattice cell; the 100-200 m band stays with the layer's change.
- **Water guard:** 0 cuts under a lake's level in the band, every variant and region; without the guard the relief would cut at 110-118 of 57,456 band points; main's creases cut at 105.
- **GPU twin:** within the 1 mm bound declared before measuring: max |GPU - CPU| 0.11 mm on WARP, 0.075 mm on the RTX, 24,000 cases a run, 0 over the bound.
- **Grid check:** no axis alignment (four-fold index -0.03 to +0.05 for the variants, +0.03 to +0.06 for main); the pin leaves a cell-periodic amplitude pattern in every pinned variant and in main (RMS near a stored sample about half the mean; modulation 1.5-1.8 against 1.1-1.3 unpinned). Its own finding below.
- **Tile generation: the +25 % gate is not met.** Compact tiles of levels 12-17: noise +44 % (1 thread) / +57 % (20 threads), stamps +47 % / +73 % after two output-neutral fixes (run g); +34 to +40 % at levels 13 to 17, +65 % (noise) and +108 % (stamps) at level 12. Machine shared with other lanes' prepush; least of three interleaved rounds; not a quiet measurement.
- **Frame time:** unchanged by construction: the relief changes vertex heights only; same vertex and index counts, no new pass, nothing per pixel (the twin is a compute oracle outside the frame). Not measured (no perf window).
- **Flight streaming lag:** worse, by the tile-generation share, most on coarse tiles; capture-stills draw times (RTX, shared machine, not a measurement), alpine-f47911: eye main 150 s, noise 203 s; 300 m main 77 s, noise 234 s.
- **Recommendation:** show the owner stamps first (rock reads as eroded rock, not texture), with noise beside it; port only after the cost levers below bring tile generation under +25 %.

## Method
- **Stage:** in the eroded field's height (`crates/generators/src/erosion.rs`), on land (blended in over 10 m above the sea level of the base) the crease detail is replaced by the recipe relief; the GEN-187 pin then subtracts its bilinear interpolant at the layer's four centres; then the water guard. Every eroded field built after the run installs it (`PLANET_RELIEF=noise|stamps|sub12`, `PLANET_RELIEF_RECIPE=FILE`). The relief's text is in the field's key, so a changed recipe keys new tiles.
- **Recipe file:** `spikes/local-relief/recipes.txt` on the spike branch, copied here as `results/recipes.txt` (the sheet's copy: `C:/DEV/SeriousPlanetData/tmp/sgt8-e3/bin/recipes-025537e1f.txt`). `[recipe NAME]`: amplitude, noise basis, octaves, derivative damping, domain warp, gullies, stamp family and hex cell, driver response trapezoids over slope and height over the sea. `[material]`: each ADR 0138 material to a recipe and a scale (rock, scree, snow to rock; grass, soil, forest, sand, wet to meadow; shore and seabed to none). `[run]`: the stage's switches (sub-12 m floor, pin, driver lattice).
- **Drivers:** on a fixed lattice, every 2nd layer cell centre (203 m): each node holds ADR 0138's driver vector (temperature from the bake and the lapse rate, precipitation, height over the sea, break-up; the channels when present) folded into per-entry factors of the material function without its slope response. A point interpolates the four nodes' factors and multiplies in the slope response at its own slope (the bake's gradient plus the layer change's from one stencil read). Unit test: at a node the factors give `material_weights` to 1e-12 at any slope. Liquid depth is 0 (the guard handles water); the region surface-type rule is not applied.
- **Noise method:** domain-warped 3D gradient noise (integer hash, quintic fade, a fixed rotation per octave so no lattice axis lines up), derivative damping of later octaves by the slope the earlier made (smooth hollows, sharp ridges), and for rock a gully term: per corner of a rotated lattice a cosine across the fall line, each corner turned up to 0.45 rad and with its own spacing, a profile with narrow V floors.
- **Stamps method:** 3 exemplars a family (rock, meadow), 256 x 256 at 2 m, made at start by a deterministic landscape-evolution run (stream power over multiple-flow-direction routing, hillslope diffusion, a talus limit) on a tilted noise surface, high-passed (sigma 16 m), plane removed, unit RMS (`images/exemplars-*.png`); hex tiling on the face plane turned 17 degrees (three cells, weights b^4, variance-preserving blend); each hex vertex's exemplar turned so its downhill axis follows the fall line there, offset by a hash.
- **Sub-12 m column:** the noise method continued from 12 m down to 1 m lattice cells (gain 0.55); prototype, not product.
- **Water guard:** within one cell of a lake's bowl (bilinear weight over the four cell centres, so it fades in over a cell) the drawn ground is `max(h, min(h_pre, level))`: relief may raise ground and never cuts below the level where the ground without it stands at or above the level. Band below: weight 1.
- **Probe:** `cargo run --release -p planet --example relief_probe -- --task crops|grid|guard|pin|timing|cost|spots|watch` on the editor's world (`--regions .../sgt7-rebake/regions.toml`, seed 14, rivers default, channels off).
- **Twin:** `crates/render/src/local_relief.wgsl`, compute entries `lr_noise_probe`, `lr_stamp_probe`; test `crates/render/tests/oracle_local_relief.rs` (in `oracle_all`), 4,000 cases a recipe and mode, positions as an integer anchor split per lattice term plus an f32 offset (CON-11), the CPU's own plan of terms.

## Numbers
### Relief at five places (768 m squares at 1.5 m, `raw/crops.md`)
| place | main RMS m | noise RMS m | stamps RMS m | main slope RMS | noise slope RMS | stamps slope RMS |
|---|---|---|---|---|---|---|
| f35510 (alpine) | 0.82 | 0.44 | 0.48 | 0.082 | 0.041 | 0.079 |
| f47911 (alpine) | 1.31 | 0.86 | 0.94 | 0.128 | 0.101 | 0.185 |
| hills | 0.22 | 0.27 | 0.27 | 0.021 | 0.022 | 0.022 |
| piedmont | 0.22 | 0.38 | 0.37 | 0.021 | 0.033 | 0.031 |
| coast | 0.13 | 0.14 | 0.14 | 0.010 | 0.012 | 0.011 |

### Water guard (300,000 random points a region, `raw/guard.md`)
| variant | band points | cuts drawn | cuts without the guard |
|---|---|---|---|
| main | 57,456 | 105 | 105 |
| noise | 57,456 | 0 | 114 |
| stamps | 57,456 | 0 | 118 |
| sub-12 m | 57,456 | 0 | 110 |

### GPU twin (bound 1 mm, declared before measuring; `raw/twin-*.txt`)
| case | WARP max / p99 m | RTX max / p99 m | over the bound |
|---|---|---|---|
| noise rock | 1.0e-4 / 8.0e-5 | 1.7e-5 / 1.1e-5 | 0 |
| noise rock, sub-12 m | 1.1e-4 / 8.1e-5 | 3.5e-5 / 1.7e-5 | 0 |
| noise meadow | 4.4e-6 / 2.8e-6 | 4.1e-6 / 2.4e-6 | 0 |
| stamps rock | 8.7e-5 / 3.7e-5 | 7.5e-5 / 3.7e-5 | 0 |
| stamps meadow | 3.5e-6 / 2.1e-6 | 3.6e-6 / 2.0e-6 | 0 |

### Grid check (120,000 random land points a region; `raw/grid-*.md`)
| variant | cell-phase RMS modulation (hills / piedmont / coast) | RMS near a stored sample / mean | four-fold alignment (range over the 4 regions) |
|---|---|---|---|
| main (creases, pinned) | 1.64 / 1.79 / 1.73 | 0.46-0.50 | +0.031 to +0.064 |
| noise | 1.60 / 1.72 / 1.56 | 0.42-0.47 | -0.019 to +0.022 |
| stamps | 1.53 / 1.73 / 1.58 | 0.45-0.47 | +0.005 to +0.050 |
| sub-12 m | 1.60 / 1.72 / 1.55 | 0.43-0.48 | -0.031 to -0.002 |
| noise, unpinned (estimator floor; moves the store) | 1.17 / 1.29 / 1.12 | 0.93-1.02 | -0.020 to +0.020 |
| noise, pin without the variance compensation | 1.47 / 1.53 / 1.41 | 0.47-0.53 | -0.020 to +0.022 |
| noise, local pin r 0.35 cell | 1.32 / 1.46 / - | 0.56 | -0.015 to +0.020 |

- Modulation: the highest RMS of the 8 x 8 bins of the point's phase in the layer cell over the lowest (the four corner bins left out); alpine is left out of the column (its rock bands make the estimator's own spread 2.8 unpinned). Alignment: sum |g|^2 cos 4 theta over sum |g|^2 of the relief's gradient against the face axes (0 isotropic, 1 all along the axes).
- The local pin's coast row is not valid: there it left the sea floor's creases unpinned (see Findings).

### Tile generation (270 tiles: levels 12-17, 3 x 3 around five places, 32 cells; least of three interleaved rounds; tiles bit-equal on 1 and 20 threads in every row)
| prototype step | tile | noise 1T / 20T | stamps 1T / 20T | sub-12 m 1T / 20T |
|---|---|---|---|---|
| a: drivers read at every point (first build, loaded machine) | mesh | +231 % / +366 % | +340 % / +553 % | +568 % / +869 % |
| b: drivers read in full at each layer centre (heavy --exclusive) | mesh | +81 % / +80 % | +86 % / +100 % | +92 % / +85 % |
| c: node lattice 2 cells, factors, slope at the point (sheet, 025537e1f) | compact | +67 % / +65 % | +83 % / +76 % | +82 % / +81 % |
| d: c with the local pin (r 0.35 cell) | compact | +45 % / +61 % | +51 % / +74 % | +53 % / +70 % |
| e: c again, by level below | compact | +51 % / +65 % | +57 % / +81 % | - |
| g: e with the slope's stencil kept per thread and no allocation a point (same output, a9246530d+) | compact | +44 % / +57 % | +47 % / +73 % | +73 % / +70 % |

One thread, ms a tile by level (run e, `raw/timing-e-compact-by-level.md`):

| variant | 12 | 13 | 14 | 15 | 16 | 17 |
|---|---|---|---|---|---|---|
| main | 7.36 | 5.55 | 5.52 | 5.50 | 5.72 | 5.77 |
| noise | 12.55 | 8.00 | 7.98 | 8.01 | 8.25 | 8.66 |
| stamps | 16.11 | 7.81 | 7.80 | 7.81 | 7.84 | 8.12 |
| noise, local pin | 11.30 | 8.55 | 8.18 | 8.06 | 8.37 | 8.67 |

Run g, same layout (`raw/timing-g-stencil-cache-no-alloc.md`):

| variant | 12 | 13 | 14 | 15 | 16 | 17 |
|---|---|---|---|---|---|---|
| main | 7.43 | 5.57 | 5.61 | 5.69 | 5.56 | 5.73 |
| noise | 12.27 | 7.95 | 7.65 | 7.64 | 7.92 | 8.04 |
| stamps | 15.44 | 7.69 | 7.51 | 7.33 | 7.30 | 7.67 |
| sub-12 m | 14.67 | 8.34 | 8.22 | 8.26 | 8.49 | 8.63 |

- Main: 5.3-6.1 ms a tile on one thread, 1.0-1.2 ms wall a tile on 20 threads. Per height on a dense 2 m grid (one thread): main 4.6-6.1 us, noise 7.2-7.4 us, stamps 6.2 us (`raw/cost-split.txt`).
- Where the time went, per height on a dense grid (one thread): step a: driver reads 10 us (layer gradient 2.7, material function 4.5, the rest the climate and change reads). At the sheet's code: main 6.2-6.7 us; the stage without relief 5.5 us (the creases it replaces cost 0.7 us); inputs alone (node factors, the slope's stencil read) 7.6-8.0 us; noise reads about 1 us, the slope's read about 1 us (`raw/cost-split-factors.txt`).
- The overhead is about 2 us a vertex at every level (the relief's noise reads, one layer stencil read for the slope, the node factors); level 12 adds the pin's centre reads (four centres a vertex once the vertex spacing passes the cell; main does the same with its cheaper creases) and, for stamps, the fall line at many hex vertices.
- Runs c, d and e of the same code differ by up to 16 points: the machine was shared; the rows are not a quiet measurement.

## Findings
- **The pin draws the layer's grid as amplitude, in main too.** Subtracting the bilinear interpolant of the centres zeroes the relief at every stored sample and halves its RMS near them; over a cell the RMS varies 1.5-1.8 x (unpinned 1.1-1.3 x). That is a 101.8 m lattice of calmer spots, no axis-aligned line (alignment index under 0.06). The variance compensation tried here (1 / sqrt(1 + sum w^2)) makes it worse; a local pin (the nearest centre faded out within 0.35 cell) lowers it a little and costs less only at level 12; the sea floor must keep the bilinear pin (the local pin left the creases' long wavelengths there: a -3 m offset on the coast).
- **Drivers must be read on fixed cells, not per point.** Read per point the drivers cost twice the whole height; on a lattice of nodes with the slope applied per point they cost about 1 us. Material from node slopes alone (no per-point slope) lost the rock bands narrower than about 200 m (f47911's rock RMS fell from 0.86 to 0.46 m).
- **Stamps are cheaper than noise per point on fine tiles** (6.2 against 7.3 us a height: one exemplar read per hex tap against about a dozen gradient-noise reads) and dearer on coarse tiles, where the fall line per hex vertex is read for few vertices.
- **Relief of 12-64 m changes slope more than height:** at f47911 stamps raise the relief's slope RMS from main's 0.128 to 0.185 at a lower height RMS (0.94 against 1.31 m).

## Cost levers (measured where built)
| lever | expected | needs |
|---|---|---|
| local pin (built, measured) | none at levels 13-17, -10 % at level 12 (run e) | a pin decision; the sea floor keeps the bilinear pin |
| the slope's stencil kept per thread, no allocation a point (built, run g, output unchanged) | -7 points (1 thread) | - |
| the slope's tangent frame per layer cell instead of per point (four face mappings a point today) | a few tenths of a us (estimate) | the slope changes in the last bits |
| one warp shared by the recipes (built, measured) | none: +60 % against +59 % (`raw/timing-f-shared-warp.md`) | - |
| tiles coarser than the relief sample band-limited relief (octaves under two vertex spacings left out) | most of the coarse-tile share | a decision whether a tile's vertex heights may be a filtered field (CON-05, CON-07); collision reads the full function |
| GPU generation of the relief part through the twin | the relief's CPU share | CON-28: the relief is presentation only if no CPU system reads it, else an ADR |

## Toward the vision
The aim (owner, 2026-12-16): an author shapes relief below 200 m through recipes that see the stage's inputs, with fast pictures and a cost and implications readout; variety by driver (rock, meadow, dunes, more later), blended into the coarse maps with the right local variance; the hard constraints as above.

What this structure gives a later authoring interface:

| part | today (text) | what a graph UI would do with it |
|---|---|---|
| recipe | `[recipe NAME]` blocks: generators (noise, gullies, stamp family) and driver response trapezoids | a node per generator, curves as editable trapezoids; the text stays the saved form and the key |
| compiled plan | `noise_plan`: the recipe's lattice terms (cell, weight, rotation, salt), made once | the graph compiles to plans; the CPU function and the GPU twin both run the plan, so a new node is one CPU function, one WGSL function and its oracle case |
| material map | `[material]`: surface material to recipe and scale | a column per material of ADR 0138's table; sand or scree maps to a recipe without code |
| driver interface | a fixed node lattice on the stored layer's cells: per node the driver vector folded into the material function's factors; per point only the slope response | the curve editor's inputs; fixed cells keep every answer independent of what is resident (CON-29, CON-30) and cost about 1 us a height |
| stage boundary | after the bake, inside the eroded field's height: base + change + pinned relief, then the water guard | unchanged; O8's lake extent and sill on the final surface read the field after this stage |
| cost readout | `relief_probe --task watch` regenerates the 45 tiles around f47911 on a saved recipe and prints ms against main; `--task cost` splits a height's cost | a cost bar per recipe and per node, from the same probe |
| look loop | `relief_probe --task crops`: CPU hillshades of five places in about 10 s a variant | the preview pane; the renderer's stills stay the final check |

What it would have to change:
- **The pin.** The bilinear pin keeps the store bit-equal but draws the layer's grid as amplitude and removes everything near two cells and above. A stage that owns the band below 200 m wants either a local pin (built here: one centre, faded within 0.35 cell) or a store contract that does not freeze the drawn ground at the centres (routing and lakes read the store; O8 re-derives lake extent on the final surface). A decision for an ADR, not taken here.
- **Features with identity.** Outcrops, dunes with a crest line, boulder fields are not a noise field. The stamps' hex vertices are already placement sites with a turn from the fall line; a placement layer (jittered sites chosen by drivers, each a stamp with its own scale and turn, read through the same node lattice) is the bolder structure, and dunes belong there. Not built; the stamps are its first step.
- **Coarse tiles.** The relief is a pure function sampled at every vertex; at coarse levels that is aliasing at full cost. Band-limiting by level needs a decision on whether a tile's heights may be a filtered field.
- **Hot reload in the editor:** reload re-keys every eroded field (the recipe text is in the key); the editor must drop resident tiles on a key change.

## Could not do
- Dunes (time); the region surface-type rule and liquid depth in the relief's material drivers; cube-edge blending of the driver lattice, the hex tiling and the layer gradient (the four bench regions lie inside faces).
- Hot reload in the editor: the CPU loop (`--task watch`) regenerates the 45 tiles around f47911 on a saved recipe and prints the cost readout (`raw/watch-reload.txt`); the editor would have to drop resident tiles when the field's key changes.
- A quiet timing run: every timing shared the machine with other lanes' prepush.

## Recommendation
- Park, with stamps first in the owner's look: worms gone, store unchanged, water guard and twin met; the tile-generation gate is not.
- A port needs, in order: the pin decision (local pin or a store contract that does not freeze the samples at the centres), the noise-read reductions, then a quiet REND-077/BUDG timing of tile generation and flight lag. Estimate: 2-3 PRs for the stage, recipe parser and twin with oracle; 1 PR for the driver lattice; plus the pin ADR.

## Visuals
Full sheets (look-compare, with the diff panels against main and `index.md`): `C:/DEV/SeriousPlanetData/tmp/sgt8-e3/sheet/sgt8-e3-<place>/` (113 MB, not committed); RTX 3080 Ti, 1920 x 1080 a still, capture-stills over the regions world with the ground pack `sgt7-ground-1024-v2`, binary 025537e1f. Below, each pose as a 2 x 2 grid: main (top left), noise (top right), stamps (bottom left), sub-12 m prototype (bottom right). Poses: eye 1.8 m, pitch 4 degrees; 30 m, 150 m behind, pitch 15; 300 m, 900 m behind, pitch 20; sun 20 degrees up (`results/poses/`).

![CPU hillshades of five places](images/crops-hillshade.jpg)
CPU hillshade, 768 m squares at 1.5 m, north up; columns main, noise, stamps, sub-12 m; rows f35510, f47911, hills, piedmont, coast. Geometry only: main's loops, the variants' rock bands and meadows.

![exemplars rock](images/exemplars-rock.png)
The three rock exemplars (256 x 256 at 2 m, downhill to the bottom), hillshaded at 4 m RMS.

![exemplars meadow](images/exemplars-meadow.png)
The three meadow exemplars, same scale.

### Alpine, the owner's frame f47911 (grass slope near rock bands)
![alpine-f47911 eye](images/alpine-f47911-eye.jpg)
eye height: the grass slope uphill; the creases' ripples in main, smoother ground in the variants. My reading, not measured.

![alpine-f47911 m30](images/alpine-f47911-m30.jpg)
30 m: rounded meadow; main's worm ripples gone in the variants. My reading, not measured.

![alpine-f47911 m300](images/alpine-f47911-m300.jpg)
300 m: the valley and the rock-banded peak; differences small at this distance. My reading, not measured.

### Alpine, the owner's frame f35510 (soil and scree dome)
![alpine-f35510 eye](images/alpine-f35510-eye.jpg)
eye height: main's crease ridge across the view; the variants flat-rolling. My reading, not measured.

![alpine-f35510 m30](images/alpine-f35510-m30.jpg)
30 m: main's worm network on the dome; noise smooth; stamps one bright gouge where a rock exemplar mixes in (the thin-line fault). My reading, not measured.

![alpine-f35510 m300](images/alpine-f35510-m300.jpg)
300 m: the dome from above; main reticulated, the variants calm. My reading, not measured.

### Hills (dry sand and soil)
![hills eye](images/hills-eye.jpg)
eye height: low relief everywhere; little to choose. My reading, not measured.

![hills m30](images/hills-m30.jpg)
30 m: main's faint crease ripples against soft hummocks. My reading, not measured.

![hills m300](images/hills-m300.jpg)
300 m: the plain; the differences are near the threshold of seeing. My reading, not measured.

### Piedmont (a 33-degree slope with rock bands)
![piedmont eye](images/piedmont-eye.jpg)
eye height on the rock-meadow slope. My reading, not measured.

![piedmont m30](images/piedmont-m30.jpg)
30 m (looking over the slope): noise rock mottled; stamps rock streaked down the fall line; main crease-textured. My reading, not measured.

![piedmont m300](images/piedmont-m300.jpg)
300 m: the slope and the valley; stamps' rock bands read as gullied rock. My reading, not measured.

### Coast (a flat sand plain 2 m above the sea)
![coast eye](images/coast-eye.jpg)
eye height: the relief fades near the sea level; all four nearly alike. My reading, not measured.

![coast m30](images/coast-m30.jpg)
30 m: flat; differences small. My reading, not measured.

![coast m300](images/coast-m300.jpg)
300 m: the plain and the shore line; no puddle or cut at the shore. My reading, not measured.

## Reproduce
- Branch `spike/local-relief`; binary of the sheet `C:/DEV/SeriousPlanetData/tmp/sgt8-e3/bin/planet-025537e1f.exe`, recipe `.../recipes-025537e1f.txt`.
- Sheet: `bash spikes/local-relief/results/sheet-commands.sh.txt` (look-compare with `--regions` and `--ground-pack`, added on the branch); poses `results/poses/` (`make_poses.py`).
- Numbers: `cargo run --release -p planet --example relief_probe -- --task crops|guard|grid|pin|timing [--variants main,noise,stamps,sub12]`; a variant takes run keys after `+` (`noise+pin_kernel=0.35`); `PLANET_PROBE_COMPACT=1` times compact tiles.
- Twin: `cargo test --release -p planet-render --test oracle_all oracle_local_relief -- --nocapture` (`PLANET_ADAPTER=hardware` for the RTX).

