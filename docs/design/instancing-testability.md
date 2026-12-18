# Instancing: components, oracles and design seeds
Status: proposed design concept, non-binding (cartographer, 2026-12-11 to 2026-12-18, after Fable's and Carbon's reviews; moved into the repo 2026-12-18). Epic: `docs/epics/instancing.md`. Placement rules: the cover-placement ADR (draft; ID from the lead).
Binding versions live in each OpenSpec change's design and tasks; current values live in the specs (ADR 0055). Rules P1-P5 as in `ground-textures-testability.md`. Numbers checked against main on 2026-12-18; re-check before a sprint takes a row.

## 1. Components
| # | Component | Oracle | Tier | Outcome |
|---|---|---|---|---|
| IC1 | kind table (schema bump, migration, presets) | older fixtures load; a barren preset places no plants | A | O1 |
| IC2 | `place(cell)` | 1 against N threads; neighbour cells; partition and face edges (CON-30); candidates per area at a face centre, edge and corner on three radii; shared cell-edge density bit-identical; fresh against incremental after a height stamp inside the cell, one outside but within GEN-221's level-13 stencil or ADR 0144's driver reach, a surface-material table edit, a distant region edit (0 resident cells rebuilt) and a kind-table edit (CON-29) | A, B | O1 |
| IC3 | progressive rank and distance thinning | CPU function and WGSL on identical inputs; no density step at a cell border at 50 % and 10 % keep | A, C | O1, O2 |
| IC4 | GPU cull | REND-008 against REND-011 in f32 with a stated band at a plane; stable order; two runs give identical pixels (REND-053 pattern) | B, C | O2 |
| IC5 | base gap | `abs(h_auth - h_drawn)` p95 and max per distance bin on flat and >= 30-degree ground over the 4-region plans, ADR 0144 filtered tiles included (A); then at every LOD and at 1 m far from the origin (C) | A, C | O2, O3 |
| IC6 | handover | luminance and colour of ground plus instances against ground per range bin, within 5 %, against the pack's `mean_luminance` (BUILD-092) | C | O4 |
| IC7 | layer 2 | synthetic boxes against an analytic shadow; `min` with layer 1; no swim under camera motion | C | O5 |
| IC8 | foliage on layer 1 | dense grass at a 2-degree backlit sun: upsample edge flicker, blade luminance with and without transmission | C | O2 |
| IC9 | exclusions | a curved lake shoreline through a cell and a 5 m ledge inside a flat level-13 cell: no candidate under water at its own direction, no upright shrub above the kind's slope cutoff; the cutoff identical on 1 and N threads and both OS at the spec's normal baseline | A | O1 |

## 2. Decided (owner, 2026-12-18)
- Base: measure first (IC5), default to embed. Embed while p95 stays inside a skirt (e.g. <= 0.10 m within 45 m for grass, <= 0.25 m within 120 m for rocks and shrubs); small pebbles fade before the terrain's chord error exceeds their height; a GPU snap only if steep or capped tiles exceed the embed depth.
- "Per tile" (2026-12-05) means the placement cell; the term enters `docs/domain.md` with the ADR.
- Trees stay out (2026-12-05).

## 3. Design seeds for O1-O4 (estimates)
| Input | Value | Source |
|---|---|---|
| density | sampled on a lattice per cell with shared border directions, interpolated per candidate | Horizon Zero Dawn (GDC 2017) |
| candidates | progressive blue-noise stencil per cell, cell-hashed rotation and offset | Kopf 2006; Yuksel 2015 |
| cell borders | an edge-compatible tiling or a `min_spacing` suppression strip; a strip that reads the neighbour widens the cell's region footprint by `min_spacing` | Carbon, 2026-12-18 |
| class sum | divided by `max(S_class, 1)` (GEN-221's substrate rule) | cover-placement ADR point 5 |
| culling | Hi-Z occlusion later (unmeasured) | Haar and Aaltonen 2015 |
| meshes | procedural v1: Voronoi or noise boulders, est. 16-64 archetypes x 3 LODs; Bezier blade clumps | Peytavie 2009; Ghost of Tsushima |
| talus | scree and boulders from 30 degrees, peak 33-35, below steep faces with deposit > 0 | MIT 12.090; EGU 2009 |
| spacing | boulders about 6 m, clumps about 1 m | Horizon footprints |
| grass range | 45 m, then the ground's far tint | Outerra; SPIKE-28 |
| blades | est. 400-600 k as sizing | Ghost of Tsushima; SPIKE-28 |
| cost | about 0.45-0.65 ms per million visible triangles at 1440p; GPU cull 0.05 ms per million placed | SPIKE-28 |
| contact | base colour and normal per instance over the bottom 10-20 cm, from CPU placement and the pack's stats; contact shadows for small instances | cover-placement ADR point 10 |
| channels | HAND-style wetness, lithology, curvature as candidate driver channels (none on main) | 2026-12-05 audit |

## 4. Open questions (2026-12-18)
| # | Question | Recommendation |
|---|---|---|
| Q2 | placement at cell build or a world-build stage | at cell build, in a bounded key-scoped cache; first a tier-A bench of the point query over one cell |
| Q3 | grass as geometry or alpha cards | O2 measures both, with fragments and a depth prepass |
| Q4 | first kinds | 2 rocks, 2 grasses, 1 shrub, procedural |
| Q5 | vegetation budget line | draw <= 1.5 ms and layer 2 <= 0.5 ms with caster passes, inside lighting's objects floor; locked from O2 |
| Q8 | region-edit locality | a per-cell hash of the regions that touch the cell (ADR point 6) |
