Opened: 2026-12-22
Exit: S-Instancing-2 P2 (mode P, prototype)
Question: Does the owner-signed cover-distribution model (clustering proposal 2026-12-22, section 4-5) remove the uniformity the owner saw in X2 ("too uniform, no local clustering against references 01, 02", owner 2026-12-22)?
Hypothesis: Per-kind 3D sparse-convolution clump masks, an affinity ring and scale marks, mean-preserving, on a blue-noise table stencil, give clumps and gaps at 4-50 m without changing regional means or determinism.
Constraints: about 5 h of agent work, plus about 4 h for the owner's challenge (2026-12-23); shared machine (heavy lock; kill by PID only); no perf runs; f64, `libm`, bit-exact on 1 and N threads (CON-14); off by default, spike branch only.
Out of scope: drawn-material seam (ADR 0145 r3 F1, R1); point evaluation of the higher tier (ADR 0145 point 6); relief and aspect channels; burial, variant, tint marks; instance meshes.
Evaluation (quantitative): tier-A tests `crates/editor/tests/cover_distribution.rs`; patch census `crates/app/examples/p2_cover_distribution.rs`.
Evaluation (visual): X2's patches and poses (piedmont, alpine; 1.8, 30, 300 m; debug marks on the production lit path) and top-down maps, neutral against full: `lanes/digest/sprints/S-Instancing-2/p2/` (index.md).
Falsifier: full-model maps and sheets show no clumps or gaps beyond neutral, or a kind's window mean moves beyond the stated bound, or a grid or face seam appears.
Code location: branch `spike/cover-distribution` (from `spike/instancing-patch` 848076396); `crates/editor/src/cover_distribution.rs`; examples `p2_cover_distribution.rs`, `p2_boundary_sheet.rs`, `p2_maps/plot_maps.py`.
Finding: Rocks cluster clearly (tier A boulder VMR 0.44 -> 3.27; maps show clumps and gaps at 20-60 m). Revision 2026-12-23 (owner's challenge): with retuned grass (`g` 0.55) and scree (`g` 0.9) and a synthetic shrub tier (rock > shrub > grass), the 12-member ensemble holds every kind within 0.3 % of neutral (rocks 0.5 %); hard-core rocks push grass to +5.2 %. Neutral terms are bit-identical to X2 on the same stencil; 1 vs N threads bit-equal. The border rule keeps no cross-border pair closer than the loser's radius (exact, cube corner included) and leaves a 4.0 % dip in the 1 m strip, 9.0 % at 4-cell corners and 6.0 % at a cube corner; no dip-free rule found in the time box, so the dip is bounded in the spec and the ADR amends ADR 0145 point 3.
Decision: promoted (owner, 2026-12-23; ADR 0147 accepted; record `docs/milestones/S-Instancing-2/P2-record.md`). Was: ADR 0147 draft `adr-0147-cover-distribution.md` (three challenge passes folded, one owner challenge folded; amends ADR 0145 point 3; spec delta below), for the owner's look and D2; the owner sets the window bound (proposed 0.05) and the border bound (proposed 6 % strip, 15 % corner).

# SPIKE-168: cover distribution

## Model as built
| part | built | note |
|---|---|---|
| clump mask | yes | 3D cells of edge = largest blob radius; count cap 32, tail < 1e-9; hash folds placement seed, salt, cell |
| mask sources | own, group, complement x own | grass = (1 - rock-shrub group) x own `L 6, phi 0.40`; shrub reads the rock-shrub group |
| affinity ring + normaliser | yes | per kind a target class set (grass and shrub: rock); `Q`, `E[q^2]`, `E[q^3]` from the targets' regional density, `F` from every higher kind (suitability, `sum u` scaled to 1 per class) |
| suppression | every kind of a tier with a higher tier, inside every higher footprint | no per-kind flag |
| ceiling `M_tier` | yes | includes `1 / (1 - F_max)` for suppressed kinds: rock 3.10, shrub 5.63, grass 8.55 (retuned) |
| refusals | yes | finite fields, `g`, `phi`, effective `phi`, distinct salts, cap tail, targets, `M_tier N_max` (largest cell) against table and cap, summed `F` bound; runtime asserts, no wrap, no clip |
| cover marks | scale only | own salt; jitter, mask, ring terms of the chosen kind, each centred on the instance-weighted mean; footprints follow scale |
| stencil | committed blue-noise table v2 | 65,536 points, `crates/editor/data/blue_table_v2.bin` (256 KB), FNV-1a 64 `0xeb547811795cef16`, v1 (16,384 points) retired; hashed toroidal offset + 8 symmetries; border rule beta 0.6, `(rank, cell id)` order, edge distance on the sphere |
| higher tiers | built rock and shrub cells, margin from the kind table's reach | not ADR 0145 point 6 point evaluation (omission) |
| identity | `DistTable::content_hash`, `dist_cell_key` | every distribution field, the table hash, the seed |

## Criteria (set by the proposal and the lead's order, 2026-12-22; revisions 2026-12-23)
| criterion | class | value and date set | result | verdict |
|---|---|---|---|---|
| neutral (`g` 0, `alpha` 0) bit-identical to X2 on the same stencil | func | equal bits, proposal 2026-12-22 | equal: tier A synthetic, real patches rock and grass, piedmont and alpine | pass |
| window mean per kind within a bound of neutral | num | ensemble-mean bound: the owner sets it (proposed 0.05, this revision, before the three-tier run) | retuned 3 tiers: boulder 1.005, scree 1.000, shrub 0.999, grass 0.998; hard-core rocks: grass 1.052 | fail at 0.05 for grass over hard-core rocks (1.052); pass elsewhere; owner sets the bound or asks for a hard-core-aware normaliser |
| VMR and `g(r)` above neutral for clustered kinds | num | "above neutral", proposal 2026-12-22 | VMR boulder 0.44 -> 3.27, scree 0.58 -> 1.22, grass 0.29 -> 1.25 (first values) | pass |
| `g(r)` about 1 for `g` = 0 | num | bound 0.1 beyond 2 spacings, before the run | neutral grass g(3-8 m) 0.99-1.05 | pass |
| mask orientation flat | func | variogram max/min < 1.15, mean within 4 se | max/min <= 1.11 at face centre, edge, corner, diagonal | pass |
| 1 vs N threads | func | equal bits, CON-14 | equal incl. marks and ring values | pass |
| blue-noise table | func | prefixes blue noise, committed, pinned hash, no duplicates, size = candidate cap (F2) | NN min 1.24-1.30 r_max at 64 to 65,536; 65,536 distinct; regenerates bit-identical | pass |
| `N_max` and realised edge (F2) | num | largest cell of the level (X1 `check_params`), edge at most `sqrt(2)` x target | worst radius 15,103 km: 1.4141 x; face-centre cell largest (corner 0.77 of it); retuned grass 8.55 x 2,048 = 17,513 < 65,536 | pass |
| border rule property (F4.3) | func | no kept cross-border pair closer than the loser's radius, cube corner included; equal ranks: one loses | 63,254 close pairs over 16 face patches and 192 cube-corner runs: 0 violations | pass |
| border dip (F4.2) | num | 1 m strip at most 6 %, corners (1 m) at most 15 % (proposed for the spec, this revision, before the measurement) | strip 4.0 %, 4-cell corner 9.0 +- 0.8 %, cube corner 6.0 +- 1.0 % | pass (owner sets the bound) |
| refusals and no wrap (F3.2, F5) | func | review 2026-12-23; owner's challenge 2026-12-23 | 18 refusal cases refused, incl. summed `F`, NaN gain, infinite alpha, shared salts, effective `phi`, targets; count beyond the cap panics | pass |
| per-kind ring and targets (F5.4, F3.1) | func | owner's challenge 2026-12-23 | grass ring value exact near a rock, 0 near a shrub (not a target); a kind without affinity carries 0 | pass |
| re-keying (F7) | func | every distribution field and the seed change the key | 19 fields, seed, kind-table hash | pass |
| removes the uniformity against refs 01, 02 | look | owner, proposal 2026-12-22 | drawn sheets off / X2 / ADR 0147 (digest `p2/rerender/`): "much better compared to x2" (owner, 2026-12-23) | pass |

- Test bounds in rows 4, 5 were set by this spike; the VMR and g gates were relaxed after the first run on 2026-12-22. The earlier 0.07 bound (measured maximum rounded up) is withdrawn; 0.05 is proposed with a source (spec delta) and the owner sets it.

## Ensemble (12 seeds x salts, uniform field; ratio full / neutral, mean +- se)
| variant | boulder | scree | shrub | grass |
|---|---|---|---|---|
| retuned, 3 tiers | 1.0053 +- 0.0094 | 0.9998 +- 0.0055 | 0.9987 +- 0.0068 | 0.9980 +- 0.0054 |
| retuned, rocks at g 0 (hard-core rocks) | 0.9933 +- 0.0009 | 0.9934 +- 0.0008 | 1.0069 +- 0.0066 | 1.0521 +- 0.0090 |
| retuned, gated ramp field | 1.0058 +- 0.0099 | 0.9993 +- 0.0057 | 1.0025 +- 0.0080 | 0.9887 +- 0.0105 |
| first values, 2 tiers (X2's table) | 1.0057 +- 0.0096 | 0.9971 +- 0.0041 | - | 1.0232 +- 0.0009 |

- Windows: rocks and shrubs about 960 m, grass about 320 m; quadrants 480 / 160 m: p5-p95 (retuned) rocks 0.92-1.09, shrub 0.93-1.07, grass 0.91-1.08.
- The grass residual is the Poisson normaliser against a non-Poisson rock tier: largest for hard-core rocks; clustered rocks and the complement correlation lower it.

## Border rule (keep fraction 1, neutral terms on the table, beta 0.6)
| edge distance | 0-0.1 m | 0.1-0.25 m | 0.25-0.5 m | 0.5-1 m | 1 m strip | 4-cell corner (1 m) | cube corner (1 m) |
|---|---|---|---|---|---|---|---|
| dip | 13.7 % | 9.0 % | 3.4 % | 0.8 % | 4.0 % | 9.0 % +- 0.8 | 6.0 % +- 1.0 |

- Dip-free alternatives tried on paper in the time box: testing only against kept neighbour points reads the neighbours' density (ADR 0145 point 3 forbids it) and keeps the dip at keep fraction 1; a symmetric rule drops as many. A compensated keep threshold `S / (M_tier (1 - p(e)))` with the analytic drop probability `p` would flatten the mean but needs `M_tier` headroom of about 1.2 (edges) to 1.45 (corners) on every cell; not built.
- `cover_density` does not model the dip; its share of a cell's count is about the strip share (10 % of a 38 m cell) times the dip, 0.4 %, inside GEN-242's 12 % parity.

## Cost (counts; timings 1 thread, warm, uniform field; not a perf measurement)
| item | neutral | retuned |
|---|---|---|
| build ms per cell: rock | 1.5 | 5.5 |
| build ms per cell: shrub (over rock) | 0.5 | 11.1 |
| build ms per cell: grass (over rock and shrub) | 1.0 | 159.8 |
| candidates per cell: rock / shrub / grass | 644 / 362 / 1,448 | 1,996 / 2,042 / 12,386 |
| cold grass point query: higher candidates evaluated (rock direct / shrub / rock under shrubs) | 0 | 13.7 (9.8 / 0.5 / 3.4) |
| cold grass point query: time estimate (per-candidate build cost x count) | - | about 40 us (rock 2.7 us, shrub 5.4 us per candidate) |

- Grass over two tiers costs about 160x neutral on the synthetic field (warm closures make neutral cheap): 8.55 x the candidates, and each candidate past the cheap bound evaluates two masks and one ring read whose normaliser re-evaluates the higher tiers' suitability; a production ring read would read the lattice instead.
- The production cost check on X1's real point evaluation (ADR 0145 point 6, `CUTOFF_BASELINE_M` cutoff) with three tiers remains part of X1's schema step.

## Amendment of ADR 0145 point 3 (proposed, ADR 0147 point 9)
- "They preserve the kind's regional mean" becomes "they keep each kind's expected density within the spec's window bound".
- "No density step at borders or cube corners" becomes "a density dip in the border strip and at cube corners within the spec's bound, inside `cover_density`'s parity tolerance".
- The promotion PR adds `point 3 amended by 0147` to ADR 0145's Status line; no Maintained line (ADR 0078 points 1, 2).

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
| complement source | `m = (1 - m_g) m_o`, distinct salts (refused otherwise): `E[m^j] = E[P_g^j] E[m_o^j]`, `phi = (1 - phi_g) phi_o` |
| factor | `c = 1 - g + g m / phi` |

### Affinity ring and suppression
| item | value |
|---|---|
| targets | per kind a non-empty set of classes, each ranking above the kind's class |
| ring | `q_j = 1 - (d - r_j) / w` for `r_j <= d < r_j + w`, over the targets' footprints; `q = 1 - prod_j (1 - q_j)`, canonical index order |
| suppression | 0 inside the footprint of any higher-ranked instance (every higher tier) |
| higher density | `lambda_k = u_k / s_t^2`, `u` scaled so `sum u <= 1` per class (that tier's `S`) |
| ring integrals | `A_n = int q_j^n dA`: `A1 = pi w (E[r] + w/3)`, `A2 = pi w (2 E[r]/3 + w/6)`, `A3 = pi w (E[r]/2 + w/10)`, summed `lambda_k`-weighted over the targets' kinds |
| moments outside footprints | `Q = 1 - e^(-A1)`; `E[q^2] = 1 - 2 e^(-A1) + e^(-(2 A1 - A2))`; `E[q^3] = 1 - 3 e^(-A1) + 3 e^(-(2 A1 - A2)) - e^(-(3 A1 - 3 A2 + A3))` |
| footprint share | `F = 1 - exp(-sum_k lambda_k pi E[r_k^2] E_w[s_k^2])` over every kind of every higher tier |
| footprint mean square (runtime) | `E_w[s^2] = min(hi^2, 1 + kj^2/3 + km^2 Var_c(m) + kq^2 Var_a(q))`, `Var_a(q)` from the kind's own targets' ring moments, top-down by rank (transitive) |
| factor | `a = (1 + alpha q) / ((1 + alpha Q)(1 - F))`; `a = 0` inside a higher footprint; every lower-ranked kind takes `(1 - F)` |
| support (ADR 0145 point 7(d), CON-29) | per reading kind: the higher tiers' maximum footprint reach (`max foot_r_max * scale_hi`) plus `w`, plus one lattice interval of each higher tier's lattice (its suitability read for `Q`, `F`); transitively: each higher tier's own reads (its higher tiers' reach plus its `w`, plus their lattice interval) |

### Ceiling, marks, refusals
| item | value |
|---|---|
| peak | `(1 - g + g / phi)(1 + alpha) / (1 - F_max)` (last factor for kinds of a tier with a higher tier) |
| `M_tier` | largest peak of the tier, at least 1 |
| scale | `s = clamp(1 + kj (2h - 1) + km (m - c_m) + kq (q - c_q), lo, hi)`, `m`, `q` of the chosen kind |
| mask centre | `c_m = (1 - g) phi + g E[m^2] / phi` |
| ring centre | `c_q = (Q + alpha E[q^2]) / (1 + alpha Q)` |
| refusal: fields | any non-finite field (gains, bounds, alpha, width, footprint moments, mask scale and `phi`, beta) |
| refusal: `g`, `phi` | `g` outside `[0, 1]`; `phi` outside `(0, 0.9]`; effective `phi` (complement products included) below 0.05 |
| refusal: salts | two masks of the table with one salt |
| refusal: targets | empty, or a target not ranking above the kind's class |
| refusal: count cap | tail probability above `1e-9` |
| refusal: candidates | `M_tier N_max` above the table size or the candidate cap (both 65,536); `N_max = round(A_centre / s^2)`, `A_centre` the face-centre cell of the tier's level (the largest; X1 `check_params`) |
| refusal: footprint share | `1 - exp(-sum_t max_{k in t} pi E[r_k^2] B_k / s_t^2)` above `F_max` 0.25; `B_k = min(hi^2, 1 + kj^2/3 + km^2 Var_c(m) + delta_lo)` for a kind of the top tier without affinity (`delta_lo = lo^2 - max(s_min, 0)^2` when `s_min = 1 - abs(kj) - km c_m < lo`), else `hi^2` |
| runtime | a count beyond the table or the cap asserts; the table index never wraps; the share is never clipped (the refusal bounds it) |

### Stencil, border rule, bounds, identity, cold query
| item | value |
|---|---|
| table | 65,536 points (256 KB), rank order = prefix order; per point two little-endian u16 `q`, coordinate `(q + 0.5) / 65536`; FNV-1a 64 `0xeb547811795cef16` is the stencil identity |
| generator | 4x hashed random points, weighted sample elimination (Yuksel 2015, alpha 8, beta 0.65, gamma 1.5) to the size, progressive halvings (each stage's eliminated points take the upper ranks in reverse elimination order) |
| per-cell map | hash of (seed, cell, class): toroidal offset in `[0, 1)^2`, one of 8 square symmetries |
| border rule | candidate `i` (count `n`, cell area `A`) is dropped iff a stencil point `j` of a neighbour cell (`neighbors8`, deduplicated, across faces) with `rank_j < rank_i`, or equal rank and a lower cell id, lies within chord `beta sqrt(A / (2 sqrt(3) (i + 1)))`; `beta` 0.6; edge distance for the pre-test: the smallest `R abs(n . d)` over the cell's four edge planes, margin 1.1; reads only the neighbours' stencils |
| border bound | no kept cross-border pair closer than the loser's radius; widths in units of the kept spacing `s_k = s / sqrt(M_tier k)` at keep fraction `k` (the rule's radius scales with it): dip in a strip of one `s_k` at most 6 % (GEN-241's strip figure), within one `s_k` of a 4-cell or cube corner at most 15 % (proposed, owner sets); measured at `s_k` = 1 m only |
| window bound | ensemble-mean full / neutral within 0.05 per kind (proposed, owner sets; 12 seeds x salts, windows of 320 m at 1 m spacing, 960 m at 4-6 m); source: half the adult numerosity Weber fraction of about 0.11 (Halberda and Feigenson 2008), so the shift is not seen side by side; the order of GEN-241's 4 % cross-site agreement |
| identity | `CoverKindTable::content_hash` folds every distribution field (per kind: `g`, mask source and its `L`, `phi`, salt or group, affinity `alpha`, `w`, targets, scale gains and bounds, footprint moments), the group masks, the stencil with the table hash and `beta`; the cell key folds the seed (`placement_identity_words`); the implementation constants (`F_max`, `PHI_MIN_EFFECTIVE`, kernel, blob cap, border margin 1.1) fall under the placement version and `implementation_id` |
| cold point query | per lower candidate: the higher stencils' candidates within maximum footprint reach plus `w` (`M_tier` times the neutral count), each with its masks and its border rule (neighbour stencil points within the rule's radius, from a bucketed index of the table per cell; the spike scans every neighbour point); transitively up the rank (grass: rocks, shrubs, and the rocks under each shrub) |

### GEN-240, GEN-241, GEN-242 deltas
- GEN-240: the kind table gains the distribution terms and their refusals above; `content_hash` folds them (identity row).
- GEN-241: the stencil is the table v2 (replaces R2 for the distribution path); `N` scales by `M_tier`; the cell-edge rule becomes the rank-dependent radius above (replaces `BORDER_SPACING_FRACTION` 0.5 x spacing; the `(rank, cell id)` order stays); the No-grid scenario keeps the 6 % strip figure and adds the corner bound and the loser's-radius property.
- GEN-242: `distribution_factor` becomes `c a` per kind; the parity within 12 % holds with the border dip.

## Pictures
- Sheets: `p2/piedmont-p2-sheet.png`, `p2/alpine-p2-sheet.png` (2026-12-23 morning, first values; not re-rendered); maps re-rendered with the retuned values: `p2/maps/<place>-placement-neutral-full.png`, `p2/maps/<place>-density-neutral-full.png`; index with numbers: `p2/index.md`. Each image opened before citing.
- Density map CV: piedmont rock 0.31 -> 0.68, grass 0.33 -> 0.56; alpine rock 0.68 -> 0.84, grass 0.67 -> 0.78 (gauss 6 m / 2 m); grass VMR (4 m) piedmont 0.99 -> 3.27, alpine 3.54 -> 5.31

## Omissions
- Higher tiers from built rock and shrub cells with a margin from the kind table's reach, not ADR 0145 point 6's point evaluation; partition invariance of the ring not tested.
- Border dip bounded, not removed; the compensated rule not built; dip measured at kept spacing 1 m and keep fraction 1 only (scale invariance in kept-spacing units argued, not measured).
- Sub-tiers (ADR 0145 point 6) not modelled: checks are per class; production makes `TierCheck` per tier (class, sub-tier), treats only the topmost tier as exact and takes `lambda` from the tier's stencil spacing.
- Neutral terms on a tier with a higher tier are not ADR 0145 bit for bit (point 5's normaliser); amended in point 9, no test yet.
- A shrub reading the rock-shrub group mask and ringing to rocks correlates mask and ring; the runtime `E_w[s^2]` drops the cross term (the refusal uses `hi^2`).
- Ensemble on a uniform field and one ramp field only; no real-world ensemble; the synthetic shrub is not an authored kind.
- Scale's runtime footprint mean square ignores the clamp (the refusal bound does not).
- Marks: scale only; variant, tint, burial (`soil_depth_m`) not built.
- Sheets not re-rendered (CPU-projected debug marks; the maps carry the evidence).
- No `cover_density` parity, handover, or fresh-vs-incremental test for the full model.
- `docs/domain.md` terms (clump mask, affinity ring, cover mark) and the ADR index row go in the promotion PR.

## Second challenge pass (challenge-adr, first pass on the revision, 2026-12-23)
| item | answer |
|---|---|
| N1 hard-core residual breaks point 1 at 0.05 | criterion row now fail at 0.05 (grass 1.052); Consequences say residuals are measured on the spec's ensemble; the owner sets the bound or orders a hard-core-aware normaliser |
| N2 neutral not bit-identical under a higher tier | point 6 qualified; point 9 also amends "at neutral terms `M_tier = 1`"; test listed in Consequences |
| N3 border bound in metres | spec row in units of the kept spacing; measured at 1 m only (omission) |
| N4 sub-tiers | omission; production per tier |
| N5 cold query omits the border rule | spec row and Consequences add the border rule over a bucketed table index |
| N6 orientation across borders untested | test listed in Consequences |
| N7 mask-ring correlation | residual list and omissions |
| N8 `sqrt(2)` | written |
| N9 constants under the version | identity row |
| N10 placeholder, Status | maps filled; Status trimmed |

## Answers to the owner's challenge (2026-12-23, lead-verified list)
| item | what changed |
|---|---|
| F1 | ADR point 9 is a formal amendment of ADR 0145 point 3 (window bound); the promotion PR adds `point 3 amended by 0147` to ADR 0145's Status line, no Maintained line |
| F2 | table v2: 65,536 points (= `MAX_CELL_CANDIDATES`), 256 KB, hash `0xeb547811795cef16`, same deterministic generator, v1 retired; `N_max` from the face-centre cell (`largest_cell_count`, as X1's `check_params`); realised edge 1.4141 x target at the worst radius (bound `sqrt(2)`); the owner's grass case (17,513 candidates) passes |
| F3.1 | ADR point 4: a kind's affinity names its target classes; code `Affinity::targets`; ring reads only targets; `Q` from targets, `F` from every higher kind |
| F3.2 | refusal sums over higher tiers: `F = 1 - exp(-sum_t max_k ...)`; runtime clip removed (assert); a rock + shrub table each within `F_max` but over it together is refused |
| F3.3 | refusal bound `B_k`: closed form only where the weight is the mask factor alone (top tier, no affinity), else `hi^2`; runtime `E_w[s^2]` includes the ring variance from the kind's own targets, transitively |
| F3.4 | no ADR change (ADR 0145 points 3, 7(d)); spec support row lists footprint reach + `w` + one lattice interval of each higher tier, transitively |
| F4.1 | ADR point 8 states the rank-dependent radius and the `(rank, cell id)` order; value (`beta` 0.6) in the spec; GEN-241 delta |
| F4.2 | no dip-free rule found in the time box (alternatives in the border section); amendment route: ADR point 9 amends point 3's "no density step"; spec bound 6 % strip, 15 % corner; measured 4.0 %, 9.0 %, 6.0 %; `cover_density` parity holds (0.4 % of a cell) |
| F4.3 | equal-rank tie-break (`border_beats`); edge distance from the cell's edge planes (no tangent shear), margin 1.1; property test at a cube corner: 0 violations |
| F5.1 | refusal of shared salts across all masks (complement x own included) |
| F5.2 | finite checks on every ScaleMarks, Affinity, mask, footprint field and beta |
| F5.3 | effective `phi` at least 0.05 |
| F5.4 | per-kind ring reads (cached by width and targets); marks read the chosen kind's mask and ring |
| F6 | three-tier build ms and cold-query count probe above; production cost check on X1's point evaluation remains X1's schema step (ADR Consequences name it) |
| F7 | no ADR change; `DistTable::content_hash` folds every field and the table hash, `dist_cell_key` the seed; test re-keys on 19 fields and the seed |
| F8.1 | terms enter `docs/domain.md` in the promotion PR |
| F8.2 | grass retuned (`g` 0.55, effective `phi` 0.26), scree `g` 0.9, synthetic shrub tier; 12-member ensemble re-run; 0.07 withdrawn, 0.05 proposed with a source; the owner sets the bound |
| F8.3 | ADR point 6: "bit for bit on the same stencil" |
