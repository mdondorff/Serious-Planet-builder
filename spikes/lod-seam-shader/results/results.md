# SPIKE-157 results: the LOD seam, shader side (S-GroundTex-1 E3, ground-textures O2)

Opened: 2026-12-08
Exit: S-GroundTex-1 E3 (mode R; the lead's order 2026-12-07, ground-textures O2)
Finding: the stored texel normals (each tile's own two-cell stencil) cause the seam: 20-39 % of level-boundary pixel pairs over 2/255 at levels 12-16; a level-independent stencil of 1.6 km or more takes levels 12-17 to the floor; the ground detail, albedo and weights are not causes.
Decision: continue (lead, 2026-12-08): the fix goes to S-GroundTex-2 (E1 compares the three options of "Where the fix goes", E2 builds the owner's pick); no promotion.
Status: closed 2026-12-08
Question: which input of the ground shading (the stored texel normals, the footprint of the ground detail, the edge texels, the climate block, the slope-driven albedo) jumps across a level boundary of the plan, outside the morph band, and which stage owns the fix?
Hypothesis: the stored texel normals are the cause: each tile computes them at a stencil of its own cells, so neighbouring levels show different normals for one world point, and the shader shades each node with its own, without a blend over the morph band; the footprint of the ground detail adds no seam.
Constraints: shader side only (the world inputs are SPIKE-156); the bench (REND-073) over synthetic terrain, no world and no bake; RTX 3080 Ti, no perf window; spike switches never merged.
Evaluation (quantitative): the seam statistic (boundary pairs over 2/255 above the local gradient, by level pair, against the interior pairs) on the bench's poses, and the CPU twin's change of the shader's inputs from level L to L+1 (`seam-cpu-twin.txt`).
Out of scope: the fix itself (next sprint, O2); the world inputs and the climate block's sampling scale (SPIKE-156, E4); real worlds, the far field, the water pass, the clipmap shadow and a moving camera.
Evaluation (visual): the bench's `near` and `mid` poses on the rough ramp, the lit and lighting views beside their level mask (`visuals-near-lighting.png`), per-level normals against the normals at a level-independent stencil, judged by the boundary seam statistic below (pairs over 2/255 at or under the interior floor).
Falsifier: no input of the shading shows more than the interior floor (about 5 % of pairs over 2/255) across the level boundaries on the rough ramp, or the on/off change of the normals' stencil leaves the boundary pairs where they were.
Code location: branch `spike/lod-seam-shader` at a56b4b489 (worktree `.claude/worktrees/agitated-cohen-5190bf`); `crates/app/examples/seam_cpu.rs` (throwaway), the switches `PLANET_SPIKE_ROUGH`, `PLANET_SPIKE_MASK`, `PLANET_SPIKE_FIXED_NORMAL_M`, `PLANET_SPIKE_GEO_NORMAL`; the same files in `spikes/lod-seam-shader/results/harness/` and `spike-switches.patch`.

Research package for exit item E3 (explorer, 2026-12-08). Not a measurement (no perf window); Rasierklinge RTX 3080 Ti, adapter `hardware`, 1280 x 720, clipmap shadow off. Spike switches: `spike-switches.patch` and branch `spike/lod-seam-shader` (never merged; against main 550e50218). Tools: `harness/`.

## Answer
- **The cause is the stored texel normals.** Each compact tile computes its normals from heights at a stencil of one of its own cells (`normals::lattice_normals`: a central difference over two cells), so two tiles of different levels store different normals for one world point, and the shader (`tile_normal`, REND-068) shades each node with its own, with no blend over the morph band (the morph moves vertices only).
- **Reproduced:** on rough ground, 20 to 39 % of the pixel pairs across a level boundary jump by more than 2/255 over the local gradient at levels 12 to 16 (spacing 76 to 10 m); the interior floor is 0.1 to 5 % of pairs.
- **Confirmed on/off:** one change, the normals taken at a level-independent stencil of 1.6 km or more, brings every level pair of 12 to 17 to the floor (0.0 to 0.6 %); intermediate stencils fall in order (25, 100, 200, 400, 800 m). The change needs no other edit.
- **Ruled out:** the ground detail (footprint `fwidth`, anchors): with the normals fixed and detail on, at most 2.1 % of the pairs exceed 2/255 (the floor). The albedo and the material weights from the slope: 0 to 0.3 % of the pairs.
- **A second, separate source:** the climate (9 x 9 per tile) jumps at the boundary too (temperature view: 8 to 10 % of the pairs over 2/255, p99 8 to 10.5/255, against 0.1 % inside); it is the sampling scale of a world input, E4's side, and it does not move the lit picture on this bench (albedo 0 to 0.3 %).
- **`lod-step` alone does not reproduce it.** On the smooth ramp every input differs by at most 0.2/255 between neighbouring levels (CPU twin below): a smooth surface has the same normal at every scale. The seam shows where the surface has relief at the scale of a level's spacing; the bench needs a rough ramp (below).

## Gate
| Gate (sprint file) | Result |
|---|---|
| func: delta over 2/255 outside the morph band | yes, on a rough ramp: the pairs are the node boundaries, where a node's morph is complete (its geometry is the parent's), so the delta is shading only; not on the smooth `lod-step` |
| func: one cause confirmed on/off | yes: the normal stencil (level-independent vs per level) |

## Method
1. **CPU twin (tier A, cheapest first).** For a world point and a level, `compact_tile_field` builds the real tile; the harness reads what the shader reads (the bilinear texel normal, the bilinear climate) and shades with the CPU albedo and a fixed sun. `harness/seam_cpu.rs`, output `seam-cpu-twin.txt`: the largest change from level L to L+1 over 40 to 90 points per feature.
2. **Pictures.** The bench (REND-073) draws the same plan twice: lit, and on the debug path with the level colours (`PLANET_SPIKE_MASK`): the mask. A pair of neighbouring pixels is a boundary pair when its two mask colours differ and no other boundary lies within one pixel. Seam statistic: `|I(p) - I(p+1)|` minus the mean of the two neighbouring jumps (the local gradient), max over the channels, 0 to 255. The interior pairs (same level) give the floor. `harness/seam.py`, `harness/seam_levels.py` (by level pair, the level read from the mask colour).
3. **Rough ramp (spike switch `PLANET_SPIKE_ROUGH`).** The ramp of `lod-step` plus eight directional waves from 2 km to 16 m wavelength, amplitude 1.2 % of the wavelength (a constant slope per octave, rms about 0.15), faded by the ramp's windows; the height bounds are widened by 52 m.
4. **On/off switches.** `PLANET_SPIKE_FIXED_NORMAL_M=m`: the normals from heights at a stencil of `m` metres whatever the level. `PLANET_SPIKE_GEO_NORMAL`: the normal from the screen-space derivative of the surface (not used for the verdict: the facets of the triangles swamp the statistic, interior 22 to 26 % over 2/255).

## Evidence
### CPU twin: change from level L to L+1 at one world point (largest over the points; units of 1/255 of the display)
| feature | levels 9 to 10 | 11 to 12 | 13 to 14 | 15 to 16 | 17 to 18 |
|---|---|---|---|---|---|
| `lod-step` (smooth ramp) | 0.14 | 0.03 | 0.03 | 0.02 | 0.02 |
| `pad` (skirt in the points) | 21.8 | 5.5 | 0.9 | 0.05 | 0.01 |
| `cone` (apex and foot in the points) | 20.3 | 10.6 | 5.5 | 4.6 | 0.45 |
| `cube-edge` (ridge of 700 m) | 21.0 | 5.8 | 0.3 | 0.02 | 0.01 |
- The change in the lit value follows the change in the normal (up to 225 mrad at 9 to 10 on the ridge) and decays with the spacing; the albedo from the slope changes by at most 8/255, mostly 0.
- Climate: up to 2.2 C between levels 9 and 10, 0.1 C at 13 to 14, 0.007 C from 16.

### Pictures, `near` pose (400 m up, levels 7 to 17), lighting view, ground detail off: boundary pairs over 2/255, by level pair
| levels (spacing) | per-level normals (now) | stencil 25 m | 100 m | 200 m | 400 m | 800 m | 1,600 m | 3,200 m |
|---|---|---|---|---|---|---|---|---|
| 12-13 (76 m) | 39.4 % | 38.5 | 42.3 | 39.4 | 24.6 | 15.7 | 0.0 | 0.0 |
| 13-14 (38 m) | 32.1 % | 29.3 | 17.9 | 12.6 | 8.1 | 1.7 | 0.0 | 0.0 |
| 14-15 (19 m) | 28.3 % | 11.6 | 1.8 | 2.0 | 0.0 | 0.0 | 0.0 | 0.0 |
| 15-16 (10 m) | 20.0 % | 0.1 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 |
| 16-17 (5 m) | 0.1 % | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 | 0.0 |
- Interior pairs over 2/255 at the same poses: 4.9 % (per level), 2.3 (25 m), 0.6 (100 m), 0.4 (200 m), 0.3 (400 m): the floor is the real relief of the surface, not a seam.
- A stencil that reaches 1.6 km removes the seam and the shading detail with it (the field has waves of 16 m to 2 km): it is the proof of the cause, not a fix. `mid` pose (1.5 km up, levels 7 to 15): the same order (34 % at 11-12 and 23 % at 12-13 per level; 0.0 and 0.6 % with 1.6 km); `by-level-pair.txt`.
- The vanishing of the seam below 5 m at the per-level stencil is the wavelength limit of the test terrain (16 m), not a property of the levels.

### Other views, `near` pose (boundary pairs over 2/255; interior in brackets)
| view | default | ground detail on |
|---|---|---|
| lit | 25.1 % (4.8) | 24.9 % (4.8) |
| lighting | 24.9 % (4.9) | not drawn with detail (debug view) |
| albedo | 0.0 % | 0.3 % (the detail does not act in this view) |
| temperature | 9.8 % (0.1) | 9.8 % (0.1) |
- Ground detail on, normals at 1,600 m (lit view, `detail-by-level.txt`): at most 2.1 % of the pairs of any level pair 12 to 17 (`near`) and at most 0.9 % (`mid`, 11 to 15): the footprint and the anchors add no seam.

## Visuals
- `visuals-near-lighting.png` (a 640 x 320 crop of the `near` pose, three panels): the lighting view with the per-level normals, the same view with the normals at a 1.6 km stencil, and the level mask of the plan. The boundaries of the mask (the pink-green edge at the top, the green-purple edge at the bottom) are where the seam is measured: in the first panel the lit value steps by 2 to 10/255 across them; in the second none does.
- A second symptom is visible in the first panel without any boundary: the regular grid pattern is the texel sampling of waves of 16 to 64 m at a tile's own cell size (aliasing of fine relief by the per-level normals); the 1.6 km stencil has none because it has no fine relief.

## Attribution
| input the order names | verdict | basis |
|---|---|---|
| normal (stored texel normals) | **the cause** | CPU twin; 20 to 39 % over 2/255 at levels 12 to 16; the stencil on/off |
| footprint (`fwidth(local)` of the detail) | not a cause on this bench | detail on, normals fixed: at the floor |
| edge texels | a consequence, not a separate cause | the border texels of two tiles of one level are equal (the lattice ring, COORD-007); across levels they differ by the same law as every texel, which is the normal mismatch |
| climate block (9 x 9) | a second source, E4's side | temperature view 8 to 10 % over 2/255; no effect on the lit picture here |
| slope-driven albedo and material weights | no | albedo view 0 to 0.3 % |

## Where the fix goes (named, not built)
- **Stage: the tile packer's normals (C2, `compact_tile_field` / `lattice_normals`) with a blend by the morph factor in the shader (C3/C8, `fs_lit_view` and `fs_lit_atmo_view`).** Not the lighting (`shade_lit`), not the ground detail, not the plan.
- Why the stage: a level's normals can only hold what its spacing resolves; a boundary needs the child to show, at the end of its morph band, what the parent shows. Three options for the next sprint (O2), each testable at tier A on the CPU twin first:
  1. a second normal set per tile at the parent's stencil (two cells of the parent, four of the child), blended with the child's by the morph factor the vertex stage already has: slot +4.4 KB per tile at 32 cells (one more word per texel) (GEN-025 grows; a compact-format version);
  2. normals from a level-independent source (a fixed-scale normal product keyed by place, the "inputs at fixed scales" direction): the same normal at every level, with the detail below the finest level carried by the ground detail;
  3. the shader derives the normal from the heights of its own texels and neighbours at a stencil in metres (no stored normals): costs a heights read per fragment, and the border needs the neighbour's texels.
- The acceptance bar for any of them, from this package: boundary pairs over 2/255 at or under the interior floor for every level pair, on the rough ramp, by the statistic above.

## What this does not show
- Rough ground is synthetic (waves, 16 m to 2 km); a real world's spectrum (eroded, K5/K7) sets the levels at which a seam shows. Check on `worlds/s9-bench-c1` (four regions) before the option is chosen.
- Poses at 400 m and 1.5 km; the 300 km far field, the water pass, the clipmap shadow (off) and a moving camera are not covered. SPIKE-25's per-frame detector (flashing as the level changes in motion) is not used: a static boundary seam needs no frame pair. It is the tool if a seam is reported only in motion.
- The effect on the final tone-mapped picture is the one of the statistic (8-bit, local gradient removed), not an owner look.

## Reproduce
- Build: `cargo build --release -p planet` with `spike-switches.patch` applied (`git apply`); the poses and the runs: `harness/run-commands.txt (the four runs as shell lines to paste; a script is not allowed in the repo, CON-25)`; statistics: `python -I harness/seam.py DIR...`, `python -I harness/seam_levels.py POSE DIR...`; the CPU twin: copy `harness/seam_cpu.rs` to `crates/app/examples/` and `cargo run --release -p planet --example seam_cpu`.
- Variants run: per-level normals; fixed stencils 25, 100, 200, 400, 800, 1,600, 3,200 m; screen-space normals; ground detail on and off; views lit, albedo, lighting, temperature; poses `near`, `mid` on the rough ramp and `cone`.

## Follow-ups (not done here)
- E1 PR 2: a rough ramp as a bench feature (a spike switch here), with the seam statistic as its tier-C check and the CPU twin as the tier-A oracle (REND-073 amendment, TEST-213).
- O2's fix: choose among the three options on the bench's four-region world; the CPU twin and the statistic are the gate.
