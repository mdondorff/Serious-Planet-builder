# Ground textures: components, oracles and the process experiment
Status: proposed design concept, non-binding (design partner session, 2026-12-05 and 2026-12-07; moved into the repo 2026-12-18). Epic: `docs/epics/ground-textures.md`.
Binding versions live in each OpenSpec change's design and tasks; current values live in the specs (ADR 0055). Outcomes O1-O4 are done (S-GroundTex-2 to 4); their rows were taken up by those sprints' changes.

## 1. Rules (the epic's Directions)
| # | Rule |
|---|---|
| P1 | Each component's interface is written as spec requirements (IDs, tiers) before its code. |
| P2 | Each interface has an oracle at tier A or B before the implementation passes: a CPU f64 twin, a compute-entry run of the WGSL function (REND-025 pattern), or a stated property. |
| P3 | Every new WGSL function has a compute-entry oracle with a declared bound; none is tested only through a picture. |
| P4 | A defect is reproduced at the cheapest tier that shows it, then fixed; a picture-only reproduction gets a lower-tier test before the fix merges. |
| P5 | The look gate judges appearance only; a correctness defect first found there counts as a process miss. |

## 2. Pipeline (feed-forward; no stage reads a later one)
```
C1 bake drivers --I1--> C2 tile packer --I2--> C3 shader decode --I3--+
                                                                      v
C6 asset import --I6--> texture arrays          C4 classifier --I4--> C8 composer --I8--> C9 lighting
                              |                       ^                  ^
                              +----> C7 sampler --I7--+------------------+
                                        ^
C5 UV and projection --I5---------------+
```

## 3. Components
| # | Component | Interface out | Oracle | Tier | Kind |
|---|---|---|---|---|---|
| C1 | bake drivers (erosion depth, deposit, drainage area, lithology) | I1: stored kinds, keyed, bit-exact | partition and incremental invariance (CON-29, CON-30) | A, B | engineering |
| C2 | tile packer | I2: slot bytes, quantisation | round trip; border texels equal between neighbours and levels | A | engineering |
| C3 | shader decode | I3: f32 drivers per fragment | the CPU twin of the tile read | B | engineering |
| C4 | classifier (surface material, ADR 0138) | I4: weights per material | f64 function (GEN-221) against the compute entry | A, B | engineering; rule values are world data |
| C5 | UV and projection | I5: uv per projection, gradients, weights | f64 mirror far from the origin; continuity across tile, level and face edges; stretch ratio | A, B | a measurable choice |
| C6 | asset import (library sets to block-compressed arrays) | I6: layers plus per-set metadata (mean albedo, height range, provenance) | validator: licence, sha256, albedo band, unit normals; decode bit-exact | A | engineering; which set is look |
| C7 | sampler and anti-tiling | I7: albedo, normal, roughness, height per material | CPU sampling of a synthetic texture; repetition metric (autocorrelation peak at the period) | B, C | a measurable choice |
| C8 | composer (top-K, height blend, overlays, distance fade) | I8: albedo, shading normal, roughness | f64 twin; luminance drift across altitudes; seam delta on `lod-step` and `cube-edge` | B, C | engineering; blend values are look |
| C9 | lighting | radiance | f64 terrain radiance via compute entries (REND-025) | B | unchanged by this epic |

## 4. Research risks and their guards
| Risk | Guard |
|---|---|
| materials look wrong because the drivers are wrong | judge on synthetic fixtures with known drivers first; check a world defect in the driver view before any material change |
| the LOD seam's cause is open | time-box the diagnosis (about 2 lane-days), then fixed-scale inputs regardless |
| "looks real" has no number | the owner picks among variants that already pass every numeric gate |
| the budget is unknown | measure the baseline before the spike; each variant carries its cost |

Why this differs from the river-graph work (ADR 0129): feed-forward stages each with its own view, oracles for every stage but the final look, look edits that reload in milliseconds, and numeric gates set before the spike.

## 5. Process measures (each sprint close, ADR 0130)
| # | Measure | Target |
|---|---|---|
| M1 | defects by the tier that first found them (A/B, C goldens, owner look) | correctness defects at the owner's look: 0 |
| M2 | share of new WGSL functions with a compute-entry oracle | 100 % |
| M3 | share of interfaces with spec IDs before their code merged | 100 % |
| M4 | owner look rounds per outcome | <= 2 |
| M5 | days from a defect report to its attributed stage | <= 1 |
| M6 | fixes that needed a re-bake or a world store | 0 |

- Baseline: M1, M4 and M5 counted for S-Erosion-1 to 9 from their reports (estimates marked).
- The epic's close compares the counts side by side and says whether P1-P5 carry over to later epics.
- Limits: the final look is end-to-end by nature; the aim is that the look gate never finds a bug. The erosion comparison is made with hindsight.
