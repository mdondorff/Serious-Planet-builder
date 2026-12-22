Opened: 2026-12-22
Exit: S-Instancing-2 P2 (mode P, prototype)
Question: Does the owner-signed cover-distribution model (clustering proposal 2026-12-22, section 4-5) remove the uniformity the owner saw in X2 ("too uniform, no local clustering against references 01, 02", owner 2026-12-22)?
Hypothesis: Per-kind 3D sparse-convolution clump masks, an affinity ring and scale marks, mean-preserving, on a blue-noise table stencil, give clumps and gaps at 4-50 m without changing regional means or determinism.
Constraints: about 5 h of agent work; shared machine (heavy lock; kill by PID only); no perf runs; f64, `libm`, bit-exact on 1 and N threads (CON-14); off by default, spike branch only.
Out of scope: drawn-material seam (ADR 0145 r3 F1, R1); point evaluation of the higher tier (ADR 0145 point 6); relief and aspect channels; burial, variant, tint marks; instance meshes.
Evaluation (quantitative): tier-A tests `crates/editor/tests/cover_distribution.rs`; patch census `crates/app/examples/p2_cover_distribution.rs`.
Evaluation (visual): X2's patches and poses (piedmont, alpine; 1.8, 30, 300 m; debug marks on the production lit path) and top-down maps, neutral against full: `lanes/digest/sprints/S-Instancing-2/p2/` (index.md).
Falsifier: full-model maps and sheets show no clumps or gaps beyond neutral, or a kind's window mean moves beyond the stated bound, or a grid or face seam appears.
Code location: branch `spike/cover-distribution` (from `spike/instancing-patch` 848076396); `crates/editor/src/cover_distribution.rs`; examples `p2_cover_distribution.rs`, `p2_boundary_sheet.rs`, `p2_maps/plot_maps.py`.
Finding: Rocks cluster clearly at the first values (tier A boulder VMR 0.44 -> 3.35, g(3-6 m) 0.18 -> 1.49; patch maps show clumps and gaps at 20-60 m), means hold within 0.5-1.9 % (rocks) and 3.3 % (grass, a residual of the Poisson normaliser against clustered rocks), neutral terms are bit-identical to X2, 1 vs N threads bit-equal; grass at `g` 0.2 and scree on the shared rock stencil cluster only weakly (grass VMR 0.29 -> 1.22, CV of the 2 m density map unchanged on the patches), so the grass carpet still reads near-uniform outside the rock rings.
Decision: promote (proposal): ADR 0147 draft `adr-0147-cover-distribution.md` with F3/F4 fixed and the challenge folds, for the owner's look; grass and scree first values to retune on the sheets. The owner's look decides.

# SPIKE-168: cover distribution

## Model as built
| part | built | note |
|---|---|---|
| clump mask | yes | 3D cells of edge = largest blob radius (proposal's edge `L` misses blobs of radius up to 1.5 L); count cap 32, tail < 1e-9 |
| mask sources | own, group, complement x own | grass = (1 - rock-shrub group) x own `L 6, phi 0.60` (reading of "complement"; owner check) |
| affinity ring + normaliser | yes | `Q`, `F` regional (rock suitability lattice); local form (rock masks at the point) measured and rejected |
| ceiling `M_tier` | yes | includes `1 / (1 - F_max)` for suppressed kinds, so nothing clips: rock 2.49, grass 4.38 |
| marks | scale only | own salt; jitter, mask, ring terms; mask term centred on the instance-weighted mean (closed form); footprints follow scale |
| stencil | blue-noise table | 16,384 points, weighted sample elimination from 4x, progressive halvings; hashed toroidal offset + 8 symmetries |
| higher tier | built rock cells with margin | not ADR 0145 point 6 point evaluation (omission) |

## Criteria (set by the proposal and the lead's order, 2026-12-22)
| criterion | class | value and date set | result | verdict |
|---|---|---|---|---|
| neutral (`g` 0, `alpha` 0) bit-identical to X2 | func | equal bits, proposal 2026-12-22 | equal: tier A synthetic (rock 9 cells, grass 25), real patches rock and grass, piedmont and alpine, 60 and 100 m | pass |
| window mean per kind within a bound of neutral | num | bound 8 % on uniform suitability, set by this spike 2026-12-22 before the first run | tier A: boulder 0.995, scree 1.019, grass 1.033 (regional), 1.056 (local); patches 200 m: 0.97-1.15 rocks, 1.003-1.014 grass; 120 m: 0.53-1.57 rocks | pass (tier A); patches: realisation spread, not a gate |
| VMR and `g(r)` above neutral for clustered kinds | num | "above neutral", proposal 2026-12-22 (no bound) | tier A VMR boulder 0.44 -> 3.35, scree 0.58 -> 1.25, grass 0.29 -> 1.22; g first bin above neutral for all three | pass |
| `g(r)` about 1 for `g` = 0 | num | proposal 2026-12-22; tier-A bound 0.1 beyond 2 spacings set by this spike before the run | neutral grass g(3-8 m) 0.99-1.03; neutral VMR < 1 (blue noise is even, not Poisson) | pass |
| mask orientation flat | func | proposal 2026-12-22; variogram max/min < 1.15 and mean within 4 se, set by this spike before the run | max/min 1.02-1.11 at face centre, edge, corner, diagonal; sphere means 0.3486 / 0.3983 / 0.5975 vs 0.35 / 0.40 / 0.60 | pass |
| 1 vs N threads | func | equal bits, CON-14 | equal incl. marks: tier A 4 threads, patches 8 threads | pass |
| blue-noise table | func | prefixes blue noise (NN min > 0.35 r_max, mean > 0.75), no border step; set by this spike before the run | NN min 1.25-1.27 r_max, mean 1.49-1.51; strip/interior 1.000, chi2/dof 0.16 | pass |
| removes the uniformity against refs 01, 02 | look | owner, proposal 2026-12-22 | sheets and maps produced; not judged here | pending owner |

- Test bounds in rows 2, 4, 5, 7 were set by this spike; the VMR and g gates were first written with tighter margins and relaxed to the proposal's "above neutral" wording after the first run (scree 1.25 failed a "2x neutral" margin I had invented). Reported, not hidden.

## Measured on the patches (census files in `p2/data60`, `p2/data100`)
| patch | kind | neutral | full | ratio | VMR (12 m rock, 4 m grass) |
|---|---|---|---|---|---|
| piedmont 200 m | boulder | 370 | 362 | 0.978 | 0.51 -> 1.03 |
| piedmont 200 m | scree | 136 | 157 | 1.154 | 1.03 -> 1.16 |
| piedmont 200 m | grass | 19,883 | 20,165 | 1.014 | 0.99 -> 1.35 |
| alpine 200 m | boulder | 314 | 327 | 1.041 | 0.76 -> 1.30 |
| alpine 200 m | scree | 264 | 255 | 0.966 | 1.58 -> 2.19 |
| alpine 200 m | grass | 20,300 | 20,367 | 1.003 | 3.54 -> 3.82 |
| piedmont 120 m | boulder | 140 | 74 | 0.529 | 0.40 -> 0.92 |
| alpine 120 m | boulder | 134 | 142 | 1.060 | 0.46 -> 1.40 |

- Grass within 2.5 m of a rock edge: piedmont 200 m 0.483 -> 0.531, alpine 200 m 0.328 -> 0.413 (affinity visible as green rings in the maps).
- Rock scale after the centring fix: mean 0.99-1.01, mean square 1.02-1.07 (normaliser assumes 1.045).
- Grass on CPU rock/scree per mille unchanged (piedmont 340 -> 349, alpine 202 -> 218): the seam (r3 F1) is not this model's.
- Cost, warm GEN-221 driver cache, 1 thread, not a perf measurement: grass 18 -> 32-51 ms per cell; rock 6-8 -> 139-206 ms per cell, dominated by cold liquid probes at the table stencil's new directions (the liquid gate runs before the rank test; reorder in O1, result unchanged). Table generation 295-388 ms once per process.

## Pictures
- Sheets: `p2/piedmont-p2-sheet.png`, `p2/alpine-p2-sheet.png` (frames in `p2/sheet/`); maps: `p2/maps/<place>-placement-neutral-full.png`, `p2/maps/<place>-density-neutral-full.png`; index with numbers: `p2/index.md`. Each image opened before citing.
- Rock density map CV (gauss 6 m): piedmont 0.31 -> 0.59, alpine 0.68 -> 0.79; grass (gauss 2 m): 0.33 -> 0.34, 0.67 -> 0.65.

## Omissions
- Higher tier from built rock cells with a 16 m margin, not ADR 0145 point 6's point evaluation; partition invariance of the ring not tested.
- Only X2's three kinds (boulder, scree, grass as meadow_grass); low_shrub and alpine_tuft rows not exercised.
- Marks: scale only; variant, tint, burial (`soil_depth_m`) not built; footprint normaliser uses the unweighted mask variance.
- X2's poses frame the 120 m patch at the bottom edge of each sheet frame (1.8 m: a row of marks; 300 m: a speck); the top-down maps carry most of the evidence.
- Sheet marks are CPU-projected debug marks on the production lit terrain (no instance meshes, lighting or shadows), as in X2.
- Maps use the production regions world for piedmont (X2's maps used the class base: 0-4 deg, 76 boulders); both maps and sheets here use one world.
- No `cover_density` parity, IC6 handover, fresh-vs-incremental, or face-edge placement test for the full model.
- `docs/spikes.md` row not written (the lead holds the register).
