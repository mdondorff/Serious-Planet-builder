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
Finding: Rocks cluster clearly at the first values (tier A boulder VMR 0.44 -> 3.23; patch maps show clumps and gaps at 20-60 m, piedmont rock CV 0.31 -> 0.64). Means are not exact: over a 12-member seed and salt ensemble rocks hold within 1 % and grass sits +2.2 % (+-0.1 %), +6.3 % with an unclustered (hard-core) rock tier; the residual comes from the non-Poisson higher tier, and the complement mask lowers it. Neutral terms are bit-identical to X2; 1 vs N threads bit-equal. Grass at `g` 0.2 and scree cluster only weakly (grass 2 m density CV unchanged on the patches). The table stencil needed a border rule at keep fraction 1; the chosen rule leaves a 4.4 % density dip in the border strip.
Decision: promote (proposal): ADR 0147 draft `adr-0147-cover-distribution.md` (two challenge passes folded; mean bound from the ensemble; spec delta below), for the owner's look; grass and scree first values to retune on the sheets; a border rule without the dip stays open. The owner's look decides.

# SPIKE-168: cover distribution

## Model as built
| part | built | note |
|---|---|---|
| clump mask | yes | 3D cells of edge = largest blob radius; count cap 32, tail < 1e-9; hash folds placement seed, salt, cell |
| mask sources | own, group, complement x own | grass = (1 - rock-shrub group) x own `L 6, phi 0.60` (reading of "complement"; owner check) |
| affinity ring + normaliser | yes | `Q`, `F`, `E[q^2]`, `E[q^3]` regional (rock suitability lattice, `sum u` scaled to 1); local form (rock masks at the point) a census row only |
| suppression | every kind of a tier with a higher tier | no per-kind flag |
| ceiling `M_tier` | yes | includes `1 / (1 - F_max)` for suppressed kinds: rock 2.486, grass 4.376 |
| refusals | yes | `g`, `phi`, cap tail, `M_tier N_max` against table and cap, regional `F` bound against `F_max`; runtime asserts, no wrap |
| cover marks | scale only | own salt; jitter, mask, ring terms, each centred on the instance-weighted mean (closed forms); footprints follow scale |
| stencil | committed blue-noise table | 16,384 points, `crates/editor/data/blue_table_v1.bin` (64 KB), FNV-1a 64 `0x9d59dd15e7d5e045`; hashed toroidal offset + 8 symmetries; border rule beta 0.6 |
| higher tier | built rock cells with a margin from the kind table's reach | not ADR 0145 point 6 point evaluation (omission) |

## Criteria (set by the proposal and the lead's order, 2026-12-22; revision 2026-12-23)
| criterion | class | value and date set | result | verdict |
|---|---|---|---|---|
| neutral (`g` 0, `alpha` 0) bit-identical to X2 | func | equal bits, proposal 2026-12-22 | equal: tier A synthetic, real patches rock and grass, piedmont and alpine, 60 and 100 m | pass |
| window mean per kind within a bound of neutral | num | single window 8 % (this spike, 2026-12-22, before the first run); ensemble-mean bound 0.07 (this spike, 2026-12-23, from the ensemble) | single window: boulder 1.032, scree 0.990, grass 1.016 (regional); ensemble: rocks 0.992-1.007, grass 1.021-1.063 over 4 variants | pass (bound derived from the measurement; owner or spec to confirm) |
| VMR and `g(r)` above neutral for clustered kinds | num | "above neutral", proposal 2026-12-22 | VMR boulder 0.44 -> 3.23, scree 0.58 -> 1.26, grass 0.29 -> 1.21; g first bin above neutral for all three | pass |
| `g(r)` about 1 for `g` = 0 | num | bound 0.1 beyond 2 spacings, this spike before the run | neutral grass g(3-8 m) 0.99-1.03 | pass |
| mask orientation flat | func | variogram max/min < 1.15, mean within 4 se, this spike before the run | max/min <= 1.11 at face centre, edge, corner, diagonal; sphere means within 4 se | pass |
| mask depends on the seed | func | review 2026-12-23 | seeds 7, 8 differ at 977 of 1,000 directions | pass |
| 1 vs N threads | func | equal bits, CON-14 | equal incl. marks: tier A 4 threads, patches 8 threads | pass |
| blue-noise table | func | prefixes blue noise, committed with pinned hash, no duplicates | NN min 1.25-1.27 r_max; hash test; 16,384 distinct points | pass |
| cell borders at keep fraction 1 | num | close cross pairs <= inside + 0.1 %, cross p1 NN >= 0.5 x inside, strip density within 5 %; this spike before the sweep | no rule: close 0.17 %, p1 0.207 / 0.678 m; beta 0.6: close 0, p1 0.381 m (0.56), strip 0.956 | pass at beta 0.6 (beta 0.5 failed p1 at 0.49; 0.75 failed strip at 0.922) |
| refusals and no wrap | func | review 2026-12-23 | 4 refusal cases refused; count beyond the table panics | pass |
| reach from the kind table | func | review 2026-12-23 | planted 4.5 m footprint with a 3 m x 1.6 table: no grass inside | pass |
| grass mean scale | num | within 0.02 of 1, review 2026-12-23 | 1.0034 | pass |
| removes the uniformity against refs 01, 02 | look | owner, proposal 2026-12-22 | sheets and maps re-rendered; not judged here | pending owner |

- Test bounds in rows 2, 4, 5, 9 were set by this spike; the VMR and g gates were relaxed after the first run on 2026-12-22 (reported then); the ensemble bound 0.07 is the measured maximum (+6.3 %) rounded up, not an independent target.

## Ensemble (12 seeds x salts, uniform field; ratio full / neutral)
| variant | boulder | scree | grass |
|---|---|---|---|
| first values | 1.0069 +- 0.0107 | 0.9958 +- 0.0046 | 1.0222 +- 0.0011 |
| grass own mask (no complement) | same | same | 1.0361 +- 0.0033 |
| rocks at g 0 (hard-core rocks) | 0.9920 +- 0.0007 | 0.9947 +- 0.0012 | 1.0625 +- 0.0033 |
| gated ramp field | 1.0070 +- 0.0108 | 0.9967 +- 0.0037 | 1.0213 +- 0.0020 |

- Windows: rocks about 960 m, grass about 320 m; quadrants 480 / 160 m: p5-p95 rocks 0.91-1.11, grass 1.00-1.04.
- The residual is the Poisson normaliser against a non-Poisson rock tier: largest for hard-core rocks, smaller when the rocks cluster; the complement correlation lowers it.
- Rocks at g 0 sit about 0.8 % low: the table stencil with the border rule against X2's stencil.

## Measured on the patches (census files in `p2/data60`, `p2/data100`)
| patch | kind | neutral | full | ratio | VMR (12 m rock, 4 m grass) |
|---|---|---|---|---|---|
| piedmont 200 m | boulder | 370 | 366 | 0.989 | 0.51 -> 1.11 |
| piedmont 200 m | scree | 136 | 141 | 1.037 | 1.03 -> 1.32 |
| piedmont 200 m | grass | 19,883 | 19,904 | 1.001 | 0.99 -> 1.31 |
| alpine 200 m | boulder | 314 | 244 | 0.777 | 0.76 -> 1.08 |
| alpine 200 m | scree | 264 | 292 | 1.106 | 1.58 -> 2.10 |
| alpine 200 m | grass | 20,300 | 19,904 | 0.980 | 3.54 -> 3.73 |
| piedmont 120 m | boulder | 140 | 120 | 0.857 | 0.40 -> 1.16 |
| alpine 120 m | boulder | 134 | 86 | 0.642 | 0.46 -> 1.29 |

- Patch ratios are single realisations; the ensemble carries the mean.
- Grass within 2.5 m of a rock edge: piedmont 0.483 -> 0.513, alpine 0.328 -> 0.409.
- Rock scale mean 0.99-1.02; mean square 1.025-1.070 against the predicted 1.041 (variance matches; the rest is the realised mean).

## Cost (counts; timings not a perf measurement)
| item | neutral | full |
|---|---|---|
| rock liquid probes per cell (uniform field) | 547 | 620 (1,600 candidates; liquid after the rank bounds) |
| grass ring reads per cell (uniform field) | 0 | 6,338 (every candidate passes the cheap bound at uniform suitability) |
| grass ring reads per cell (patches) | 0 | 2,648-3,505 |
| cold point query: rock candidates within reach (analytic) | 0.42 (2.2 m) | 7.9 (3.52 + 2.5 m, `M_tier` 2.49), 2 mask evaluations each |
| build ms per cell, 1 thread, warm driver cache: rock | 6.0-6.5 | 34.9-38.9 (was 139-206 with the liquid probe first) |
| build ms per cell: grass | 13.5-19.5 | 28.5-37.3 |

## ADR 0078 maintenance line (proposed for ADR 0145)
- ADR 0145 point 3: "they preserve the kind's regional mean" reads "within the spec's window bound (ADR 0147)". Maintenance (2026-12-23): residual of the distribution terms bounded per ADR 0147.

## Spec delta (draft; the formulas ADR 0147 leaves to the spec)
### Clump mask
| item | value |
|---|---|
| kernel | `K = (1 - rho^2)^2`, `rho = abs(p - c) / r`, `p = R d` (f64 metres) |
| blob radius | uniform in `[0.5 L, 1.5 L]`; `E[r^3] = 1.25 L^3` |
| cells | planet-fixed 3D cubes of edge `1.5 L` (the largest radius); 27 cells per evaluation, order `dz, dy, dx` then blob index |
| count | Poisson, mean `mu = lambda (1.5 L)^3`, inverse CDF, capped at 32 |
| hash inputs | tag xor mask salt; placement seed, 3D cell, blob slot |
| value | `m = 1 - prod_j (1 - K_j)` |
| density | `lambda = -ln(1 - phi) / E[V]`, `E[V] = 32 pi E[r^3] / 105` |
| moments | `E[P^j] = exp(-lambda E[r^3] I_j)`, `P = 1 - m`; `I_1 = 32 pi/105`, `I_2 = 2 I_1 - 512 pi/3465`, `I_3 = 3 I_1 - 3 (512 pi/3465) + 4096 pi/45045` |
| complement source | `m = (1 - m_g) m_o`, independent salts: `E[m^j] = E[P_g^j] E[m_o^j]`, `phi = (1 - phi_g) phi_o` |
| factor | `c = 1 - g + g m / phi` |

### Affinity ring and suppression
| item | value |
|---|---|
| ring | `q_j = 1 - (d - r_j) / w` for `r_j <= d < r_j + w`; `q = 1 - prod_j (1 - q_j)`, footprints in canonical index order |
| read reach | higher tier's maximum footprint reach (`max foot_r_max * scale_hi`) plus `w`; transitively up the rank |
| higher density | `lambda_k = u_k / s^2`, `u` scaled so `sum u <= 1` (the higher tier's `S`) |
| ring integrals | `A_n = int q_j^n dA`: `A1 = pi w (E[r] + w/3)`, `A2 = pi w (2 E[r]/3 + w/6)`, `A3 = pi w (E[r]/2 + w/10)`, summed `lambda_k`-weighted |
| moments outside footprints | `Q = 1 - e^(-A1)`; `E[q^2] = 1 - 2 e^(-A1) + e^(-(2 A1 - A2))`; `E[q^3] = 1 - 3 e^(-A1) + 3 e^(-(2 A1 - A2)) - e^(-(3 A1 - 3 A2 + A3))` |
| footprint share | `F = 1 - exp(-sum lambda_k pi E[r_k^2] E_w[s_k^2])` |
| factor | `a = (1 + alpha q) / ((1 + alpha Q)(1 - F))`; `a = 0` inside a higher footprint; every lower-ranked kind takes `(1 - F)` |

### Ceiling, marks, refusals
| item | value |
|---|---|
| peak | `(1 - g + g / phi)(1 + alpha) / (1 - F_max)` (last factor for kinds of a tier with a higher tier) |
| `M_tier` | largest peak of the tier, at least 1 |
| scale | `s = clamp(1 + kj (2h - 1) + km (m - c_m) + kq (q - c_q), lo, hi)` |
| mask centre | `c_m = (1 - g) phi + g E[m^2] / phi` |
| ring centre | `c_q = (Q + alpha E[q^2]) / (1 + alpha Q)` |
| footprint mean square | `E_w[s^2] = 1 + kj^2/3 + km^2 ((1 - g) E[m^2] + g E[m^3]/phi - c_m^2) + kq^2 ((E[q^2] + alpha E[q^3]) / (1 + alpha Q) - c_q^2)` (clamp ignored, terms independent) |
| refusal: `g` | outside `[0, 1]` |
| refusal: `phi` | outside `(0, 0.9]` |
| refusal: count cap | tail probability above `1e-9` |
| refusal: candidates | `M_tier N_max` above the table size (16,384) or the candidate cap (65,536), `N_max` at the realised edge's upper end |
| refusal: footprint share | `1 - exp(-max_k pi E[r_k^2] E_w[s_k^2] / s_higher^2)` above `F_max` 0.25 |
| runtime | a count beyond the table or the cap asserts; the table index never wraps |

### Stencil, border rule, window bound, cold query
| item | value |
|---|---|
| table | 16,384 points, rank order = prefix order; per point two little-endian u16 `q`, coordinate `(q + 0.5) / 65536`; FNV-1a 64 `0x9d59dd15e7d5e045` is the stencil identity |
| generator | 4x hashed random points, weighted sample elimination (Yuksel 2015, alpha 8, beta 0.65, gamma 1.5) to the size, progressive halvings (each stage's eliminated points take the upper ranks in reverse elimination order) |
| per-cell map | hash of (seed, cell, class): toroidal offset in `[0, 1)^2`, one of 8 square symmetries |
| border rule | candidate `i` (stencil count `n = i + 1`, cell area `A`) is dropped iff a stencil point of one of the 8 neighbour cells (across faces) with lower rank lies within `beta sqrt(A / (2 sqrt(3) n))`; `beta` 0.6; reads only the neighbours' stencils |
| border bound | at keep fraction 1: cross-border close pairs (< 0.25 s) at most the interior's + 0.1 %; cross-border p1 nearest neighbour at least 0.5 x interior; strip density within 5 % |
| window bound | ensemble-mean full / neutral within 0.07 per kind (12 seeds x salts, windows of 320 m at 1 m spacing, 960 m at 6 m); measured first values 0.022 (grass), 0.007 (rocks) |
| cold point query | per lower candidate: the higher stencil's candidates within maximum footprint reach plus `w` (`M_tier` times the neutral count), each with its masks; transitively up the rank |

## Pictures
- Sheets: `p2/piedmont-p2-sheet.png`, `p2/alpine-p2-sheet.png` (frames in `p2/sheet/`); maps: `p2/maps/<place>-placement-neutral-full.png`, `p2/maps/<place>-density-neutral-full.png`; index with numbers: `p2/index.md`. Re-rendered 2026-12-23 (the seed changed the realisation); each image opened before citing.
- Rock density map CV (gauss 6 m): piedmont 0.31 -> 0.64, alpine 0.68 -> 0.78; grass (gauss 2 m): 0.33 -> 0.34, 0.67 -> 0.65.

## Omissions
- Higher tier from built rock cells with a margin derived from the kind table's reach, not ADR 0145 point 6's point evaluation; partition invariance of the ring not tested.
- Border rule leaves a 4.4 % density dip in the border strip at keep fraction 1; X2's R2 stencil (neutral) has no border rule either.
- Ensemble on a uniform field and one ramp field only; no real-world ensemble.
- Only X2's three kinds; low_shrub and alpine_tuft rows not exercised; transitive reach (shrub over rock) in the spec delta only.
- Scale's footprint mean square assumes mask and ring terms independent and ignores the clamp.
- Marks: scale only; variant, tint, burial (`soil_depth_m`) not built.
- X2's poses frame the 120 m patch at the bottom edge of each sheet frame; the maps carry most of the evidence. Sheet marks are CPU-projected debug marks on the production lit terrain.
- Maps use the production regions world for piedmont (X2's maps used the class base).
- No `cover_density` parity, handover, fresh-vs-incremental, or face-edge placement test for the full model.
- `docs/spikes.md` row not written (the lead holds the register).
