# SPIKE-158 results: LOD-stable normal options (S-GroundTex-2 E1, ground-textures O2)

Opened: 2026-12-08
Exit: S-GroundTex-2 E1 (mode R; the lead's order #215, 2026-12-08; package for D1 by 2026-12-10)
Finding: option 1 reaches the bound at every level pair on the ramp and on the real alpine spectrum (boundary pairs over 2/255 0.0 % against 14-30 % today), exactly at 15 bits and within 2.2/255 at 8 bits, for +1,156 B (+11.8 %) or +580 B (+5.9 %) of slot as the parent's 17 x 17 texel block; option 3 fails the real-spectrum bound in its only slot-compatible form (1.0-2.1 % over 2/255 with a ring of 2) and needs a ring the slot does not hold; option 2 passes only at a 1.2 km stencil, with a p95 look change of 17-24/255.
Decision: continue (signed by the lead 2026-12-08): D1 takes option 1 in form 1b at 15 bits (owner, 2026-12-08); no promotion.
Status: closed 2026-12-08 (package; the lead's D1 by 2026-12-10)
Question: which normal source removes the level-boundary seam of the lit ground at the lowest cost: option 1 (a parent-stencil normal set blended by the morph factor), option 3 (the shader derives the normal from its texels' heights at a stencil in metres), and, costed only, option 2 (a fixed-scale normal product)?
Hypothesis: option 1 reaches the interior floor at every level pair by construction, because a child fully morphed onto its parent shows the parent's own normals, which the coarse neighbour shares bit for bit along the edge; its cost is a second normal block (a 17 x 17 parent-quadrant block, +1,156 B, is enough, not a full 33 x 33 set at +4,356 B). Option 3 with one stencil in metres reaches the floor only at the pairs whose spacing is under the stencil, and needs a ring of texels beyond the tile at its edges, which the 32-cell slot does not hold.
Constraints: SPIKE-157's CPU twin (`tile_reads`, `lit_8bit` of `crates/app/src/materialbench.rs`, `compact_tile_field`) on a spike branch (`spike/normal-options`, never merged); fields: the bench's `lod-step-rough` and the alpine commit of `C:/DEV/SeriousPlanetData/worlds/s9-bench-c1` (read only, seed 14); no GPU picture, no perf window (reads per fragment and bytes are counted from the shader and the slot layout, not measured); heavy runs under `cargo xtask heavy`; time box 2 lane-days (to 2026-12-10), then park with the record.
Out of scope: the build of the chosen option (E2); the climate and fine-channel reads (E3, E4); a GPU seam picture of an option (E2's tier-C test); moving-camera flashing (SPIKE-25's detector); the far field and the water pass.
Evaluation (quantitative): the seam statistic per level pair and option, bytes and reads per option; every value below was set on 2026-12-08, before any run:
- Seam: per level pair 10-11 to 16-17 (spacing 306 to 5 m), per option, per field (`lod-step-rough` ramp, alpine window): the share of boundary pairs over 2/255 and the p50, p95, p99 of the pair value. A boundary pair: two points 0.5 m either side of the shared edge of a level-(L+1) tile (fully morphed there, m = 1) and its coarse neighbour of level L, the lit measure of `lit_8bit` (default albedo table, sun 30 degrees above the horizon in the east, one fixed temperature and precipitation for both sides so only the normal differs), 0 to 255, max over the channels, minus the mean of the two neighbouring same-side differences (the local gradient, SPIKE-157's statistic).
- Reference outside the candidate: today's per-level normals (the baseline, which must reproduce TEST-213's rough-ramp bar of at least 10 % over 2/255 at the pairs 12-13 to 14-15) and the interior floor of the same field: the same statistic for pairs inside one tile of level L+1, 0.5 m apart, at the same places.
- Bound (pass): at every level pair 10-11 to 16-17 on both fields, the share over 2/255 is at most the interior floor plus 1 point, and p99 is at most 4/255. A form that misses the bound at any pair is named with the pair and the share.
- Cost, per option: bytes per tile at 32 cells against today's 9,812 B (GEN-025); words read per fragment (counted from `tile_normal` in `crates/render/src/compact.rs`); the rows of the golden set that change (the lit goldens under `tests/goldens/<adapter>/`, named).
- Quantisation of the second set: the same bound with the parent normals in 8, 10, 12 and 15 bits per octahedral component.
Evaluation (visual): none for E1: a table of numbers on the CPU twin; the picture of an option is E2's (a tier-C seam statistic and the owner's bench sheet).
Falsifier: option 1 shows more than the bound at any level pair on either field (the hypothesis that the child's morph-complete normals equal the coarse neighbour's would be wrong), or option 3 reaches the bound at every pair from the tile's own heights with no ring.
Code location: branch `spike/normal-options` (the twin extension `crates/app/examples/normal_options.rs` on SPIKE-157's `seam_cpu.rs` and main's `materialbench`); throwaway.

## Oracles (tier A, before the options run; the example refuses to print a table unless all pass)
| # | Oracle | Source |
|---|---|---|
| O1 | the baseline (today's normals) on `lod-step-rough` over 2/255 at 10 % of the points or more at the pairs 12-13, 13-14, 14-15, and on `lod-step` (smooth) under 2/255 at every pair | TEST-213 (SPIKE-157) |
| O2 | option 1 at m = 0 is today's normal; at m = 1 it is the parent tile's own bilinear normal at the same world point, to 1e-9 in f64 | the definition of option 1 |
| O3 | two level-L tiles sharing an edge read the same stored normal word at every shared texel (the lattice ring, GEN-019): the premise that makes O2's m = 1 case seamless | GEN-019, COORD-007 |
| O4 | the derived normal of option 3 at a stencil of 1 cell equals the stored texel normal within 0.01 degrees at interior texels | GEN-019 (CON-14) |
| O5 | the pair statistic on a synthetic step: a known jump of 6/255 gives 6/255; two identical sides give 0 | the statistic itself |

## Proposed requirement text (for E2; IDs come from the lead)
The ground shading of a plan node SHALL read, at every point on the shared edge between a node of level L+1 and its coarser neighbour of level L, a normal such that the lit measure of TEST-213 differs by at most 2/255 across the edge at all but the interior floor's share of the edge's points. A node SHALL show its own texel normals at morph factor 0 and the normals of its parent's stencil at morph factor 1, mixed by the morph factor the vertex stage forms (REND-009) and renormalised; the material slope reads the same normal. Tiers: A (the CPU twin: the statistic per level pair on `lod-step-rough` and a real-world window), B (the WGSL against the CPU twin through a compute entry), C (the bench's boundary pairs over 2/255 at or under the interior floor, TEST-213 amended).

## Answer
- **Option 1 reaches the bound at every level pair on both fields, by construction.** A child fully morphed (m = 1) shows its parent's own normals; the coarse neighbour shares the edge texels with the parent bit for bit (O3), so the boundary jump is zero (alpine p99 0.00 to 0.01 / 255 at 15 bits). The hypothesis holds; the falsifier did not fire.
- **A 17 x 17 parent-quadrant block is enough; a full second 33 x 33 set adds nothing.** 1a (full set) and 1b (the parent's 17 x 17 texels) read the same (O2: 1b at m = 1 equals the parent's read to 1e-9). At 8 bits per octahedral component 1b still passes (alpine: 0.2 % of the pairs over 2/255 at 13-14, p99 at most 1.0, max 2.2); at 10 bits the max is 1.1.
- **Option 3 does not fit the 32-cell slot.** From the tile's own heights with the index clamped at the tile edge (`3-slot`, `3m-slot`), 20 to 72 % of the pairs exceed 2/255, worse than today: two tiles of one level no longer agree at their shared edge. With a ring of texels beyond the tile it works in two forms only. The blend of the stored normal and a 2-cell derived normal (`3m-ring`, ring of 2) misses the bound on the real spectrum (alpine 1.0 to 2.1 % over 2/255 at every pair but 16-17; the ramp is clean), because the child's blended normal is close to, not equal to, the parent's bilinear read. A fixed stencil (`3-ring-hN`) reaches the floor only at pairs finer than its own level; it passes at 10-11 only at a stencil of 1.2 km (h8), with a ring of 2^(level - 8) texels (512 at level 17: 16 tile widths) and the shading detail below 1.2 km gone (p95 look change 17 to 24 / 255).
- **Option 2 (the fixed-scale product) is the same function as `3-ring`**, computed from the world instead of from the tile, so the same table holds: seam-free only at 1.2 km, with the look cost above. Costed only, as ordered: no per-tile bytes if it replaces the stored normals, but a per-commit product at a fixed scale (a store product and a format decision), and every lit ground pixel changes.
- **The real spectrum is harsher than the ramp for today's normals** (alpine 14 to 30 % of the pairs over 2/255, p99 4.7 to 7.4, max 16, at every pair 10-11 to 16-17; the ramp 20 to 48 % at 10-16 and 0.1 % at 16-17): the real surface has relief at every scale down to 5 m, the ramp's waves stop at 16 m.

## Gate
| Gate (sprint file) | Result |
|---|---|
| num: boundary pairs over 2/255 per level pair per option | tables below. Bound (at most 1 % over 2/255 and p99 at most 4/255): base fails everywhere; 1a and 1b (15, 12, 10, 8 bits) pass at every pair on both fields; 3m-ring fails on alpine at 10-11, 12-13, 13-14, 14-15, 15-16 (11-12 sits at 1.0); 3-ring-h12 fails at 10-11 and 11-12 (and 12-13 on alpine); 3-ring-h10 fails at 10-11 on alpine; 3-ring-h8 passes; 3-slot and 3m-slot fail everywhere |
| num: bytes per tile, reads per fragment | cost table below (counted, not measured: no perf window) |

## Method
`crates/app/examples/normal_options.rs` on `spike/normal-options` (SPIKE-157's twin: the real compact tile of `compact_tile_field`, the shader's bilinear `tile_normal`, `lit_8bit`). For an anchor and a level pair (L, L+1): the tile c of level L+1 containing the anchor; each of its two edges that lie on its parent's boundary (shared with the coarse tile q, the neighbour's parent); 24 points along the edge; four points in a line across the edge at -1.5, -0.5, +0.5, +1.5 pitches of 0.5 m (the c side read at m = 1, the q side its own normals); pair value = |I(+0.5) - I(-0.5)| minus the mean of the two neighbouring same-side differences, max over the channels, 0 to 255. Interior floor: the same four points 4 cells inside c at m = 0. "Swap" = |lit at m = 0 - lit at m = 1| just inside the edge: what the child gives up at the end of its morph band. "Look" = the option's interior shading (m = 0) against today's. Fields: `lod-step-rough` (seed 7, 16 anchors along the ramp, 768 pairs per level pair) and the alpine commit of `worlds/s9-bench-c1` (seed 14, 12 anchors in a 6 km disc round the highest 4 km sample, 2,315 m, 576 pairs per level pair; the viewer's field). Oracles O2 to O5 hold at every run (O4: the derived 1-cell normal is within 0.0064 degrees of the stored one). O1: on `lod-step` (`raw/smooth.csv`) the baseline is under 2/255 at every pair; on the rough ramp it is over 2/255 at 20 to 48 % of the boundary pairs (TEST-213's bar is 10 % of the points at 12-13 to 14-15).

## Evidence
Cells: share over 2/255 (%) / p99 / max, in 1/255. Interior floor: 0.0 % over 2/255 at every pair for every option, p99 at most 0.06 (the surface is smooth at 0.5 m; the GPU statistic's 0.1 to 5 % floor comes from triangles and pixel sampling, which this twin does not have, so the bound reduces to "at most 1 % over 2/255 and p99 at most 4"). `raw/ramp.csv`, `raw/alpine.csv` and `raw/smooth.csv` hold every column.

### Rough ramp (`lod-step-rough`)
| option | 10-11 | 11-12 | 12-13 | 13-14 | 14-15 | 15-16 | 16-17 |
|---|---|---|---|---|---|---|---|
| base (today) | 26.2 / 4.2 / 4.8 | 48.2 / 5.7 / 6.7 | 29.7 / 4.7 / 6.9 | 20.4 / 3.6 / 5.0 | 29.3 / 3.6 / 4.1 | 22.0 / 3.8 / 5.0 | 0.1 / 1.6 / 2.2 |
| 1a, 15 bit (33 x 33 set) | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 |
| 1b, 15 bit (17 x 17 block) | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 |
| 1b, 10 bit | 0.0 / 0.1 / 0.2 | 0.0 / 0.1 / 0.2 | 0.0 / 0.1 / 0.2 | 0.0 / 0.1 / 0.2 | 0.0 / 0.1 / 0.2 | 0.0 / 0.1 / 0.2 | 0.0 / 0.1 / 0.2 |
| 1b, 8 bit | 0.0 / 0.6 / 0.7 | 0.0 / 0.6 / 0.7 | 0.0 / 0.6 / 0.7 | 0.0 / 0.6 / 0.7 | 0.0 / 0.5 / 0.6 | 0.0 / 0.5 / 0.7 | 0.0 / 0.5 / 0.7 |
| 3, slot only (clamped), stencil of level 12 | 71.7 / 11.7 / 14.3 | 71.2 / 12.9 / 15.7 | 65.1 / 12.8 / 19.5 | 64.1 / 14.1 / 17.3 | 63.8 / 14.6 / 18.7 | 64.2 / 15.0 / 16.5 | 65.1 / 14.0 / 17.9 |
| 3 + blend, slot only | 41.9 / 6.2 / 7.4 | 44.4 / 6.7 / 7.8 | 39.8 / 7.6 / 10.1 | 37.0 / 6.1 / 7.9 | 28.3 / 5.7 / 7.3 | 35.9 / 5.1 / 6.9 | 22.4 / 3.2 / 4.1 |
| 3 + blend, ring of 2 | 0.0 / 1.6 / 1.8 | 0.0 / 1.7 / 1.9 | 0.0 / 1.4 / 1.7 | 0.1 / 1.7 / 2.2 | 0.0 / 1.1 / 1.6 | 0.0 / 0.7 / 0.8 | 0.0 / 0.4 / 0.5 |
| 3 / 2, ring, stencil of level 12 (76 m) | 26.2 / 4.2 / 4.8 | 48.2 / 5.7 / 6.7 | 0.0 / 1.4 / 1.7 | 0.0 / 0.6 / 0.7 | 0.0 / 0.3 / 0.3 | 0.0 / 0.1 / 0.1 | 0.0 / 0.0 / 0.0 |
| 3 / 2, ring, level 10 (300 m) | 0.0 / 1.6 / 1.8 | 0.0 / 1.1 / 1.3 | 0.0 / 0.5 / 0.7 | 0.0 / 0.2 / 0.2 | 0.0 / 0.1 / 0.1 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 |
| 3 / 2, ring, level 8 (1.2 km) | 0.0 / 0.5 / 0.6 | 0.0 / 0.2 / 0.2 | 0.0 / 0.1 / 0.1 | 0.0 / 0.1 / 0.1 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 |

### Alpine window (the real spectrum)
| option | 10-11 | 11-12 | 12-13 | 13-14 | 14-15 | 15-16 | 16-17 |
|---|---|---|---|---|---|---|---|
| base (today) | 29.9 / 7.4 / 8.2 | 18.1 / 6.6 / 11.1 | 21.5 / 6.3 / 12.3 | 21.7 / 6.1 / 8.0 | 25.9 / 6.5 / 16.1 | 20.0 / 6.5 / 11.9 | 14.1 / 4.7 / 5.8 |
| 1a, 15 bit | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.1 | 0.0 / 0.0 / 0.0 |
| 1b, 15 bit | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.1 | 0.0 / 0.0 / 0.0 |
| 1b, 12 bit | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.1 | 0.0 / 0.0 / 0.1 | 0.0 / 0.0 / 0.1 | 0.0 / 0.0 / 0.1 | 0.0 / 0.0 / 0.1 | 0.0 / 0.0 / 0.0 |
| 1b, 10 bit | 0.0 / 0.1 / 0.2 | 0.0 / 0.1 / 1.1 | 0.0 / 0.2 / 0.5 | 0.0 / 0.2 / 0.4 | 0.0 / 0.2 / 0.3 | 0.0 / 0.1 / 0.2 | 0.0 / 0.1 / 0.1 |
| 1b, 8 bit | 0.0 / 0.5 / 0.7 | 0.0 / 0.6 / 1.6 | 0.0 / 0.7 / 1.6 | 0.2 / 1.0 / 2.2 | 0.0 / 0.5 / 1.6 | 0.0 / 0.4 / 0.5 | 0.0 / 0.5 / 0.6 |
| 3, slot only (clamped), level 12 | 52.4 / 17.1 / 30.1 | 44.8 / 17.7 / 20.9 | 39.6 / 17.3 / 22.3 | 36.8 / 18.7 / 24.3 | 37.5 / 12.6 / 19.5 | 44.4 / 14.2 / 16.3 | 49.7 / 15.5 / 17.2 |
| 3 + blend, slot only | 32.3 / 12.1 / 13.7 | 25.3 / 9.8 / 12.6 | 25.7 / 8.7 / 14.3 | 20.7 / 6.4 / 7.5 | 23.1 / 7.4 / 13.2 | 21.4 / 7.9 / 16.1 | 21.0 / 5.6 / 10.9 |
| 3 + blend, ring of 2 | 1.2 / 2.5 / 2.9 | 1.0 / 2.0 / 3.6 | 2.1 / 2.5 / 4.2 | 1.6 / 2.3 / 3.0 | 1.4 / 2.1 / 4.4 | 2.1 / 2.1 / 2.5 | 0.7 / 1.4 / 2.3 |
| 3 / 2, ring, level 12 (76 m) | 29.9 / 7.4 / 8.2 | 18.1 / 6.6 / 11.2 | 2.1 / 2.5 / 4.2 | 0.0 / 1.0 / 1.3 | 0.0 / 0.6 / 0.8 | 0.0 / 0.3 / 0.4 | 0.0 / 0.1 / 0.2 |
| 3 / 2, ring, level 10 (300 m) | 1.2 / 2.5 / 2.9 | 0.2 / 1.1 / 4.7 | 0.0 / 0.6 / 1.5 | 0.0 / 0.2 / 0.3 | 0.0 / 0.1 / 0.2 | 0.0 / 0.1 / 0.1 | 0.0 / 0.0 / 0.0 |
| 3 / 2, ring, level 8 (1.2 km) | 0.0 / 0.6 / 0.7 | 0.0 / 0.2 / 0.3 | 0.0 / 0.1 / 0.2 | 0.0 / 0.1 / 0.1 | 0.0 / 0.0 / 0.1 | 0.0 / 0.0 / 0.0 | 0.0 / 0.0 / 0.0 |

### What the child gives up, and what a fixed stencil costs in look (alpine, lit measure, 1/255)
- Swap (m = 0 against m = 1, option 1): p50 0.7 to 1.2, p95 3.3 to 4.4 at every pair. The morph band is 0.3 of the node's split distance (`morph_band`; at `earth_1080p` the split distance is 156 spacings), so 47 spacings, about 280 pixels at tau 6 px per spacing: at most 4/255 over 280 pixels, 0.015/255 per pixel, no visible band.
- Look change at m = 0 of a fixed stencil (`3-ring`): level-12 stencil p50 1.0 to 3.2, p95 3.3 to 13.2 over levels 13-17; level 10: p50 1.0 to 3.8, p95 4.1 to 17.0; level 8 (the one that passes): p50 5.0 to 8.8, p95 16.9 to 24.5. Option 1 and the blend change nothing at m = 0 by definition.

## Cost per option (counted; GEN-025 slot 9,812 B at 32 cells = 2,453 words; the ADR 0033 pool holds a fixed number of bytes of slots)
| option | bytes added to the slot | slot | pool tiles vs today | words read per fragment (lit stages) | seam bound |
|---|---|---|---|---|---|
| today | 0 | 9,812 | 1.00 | 4 texel normal words + 4 oct decodes | fails |
| 1a, 33 x 33 set, 4 B | +4,356 (+44.4 %) | 14,168 | 0.69 | 8 + 8 decodes | passes |
| 1a, 2 B per texel (8 bit) | +2,178 (+22.2 %) | 11,990 | 0.82 | 8 (two texels per word) + 8 decodes | passes (as 1b at 8 bit) |
| **1b, 17 x 17 block, 4 B (15, 12 or 10 bit)** | **+1,156 (+11.8 %)** | 10,968 | 0.89 | 8 + 8 decodes | passes |
| **1b, 17 x 17 block, 2 B (8 bit)** | **+578, padded to 580 (+5.9 %)** | 10,392 | 0.94 | 8 + 8 decodes (the two block texels of an axis often share a word: 6 to 8 loads) | passes: alpine max 2.2 / 255 at one pair |
| 3 + blend, ring of 2 (280 height words) | +1,120 (+11.4 %) | 10,932 | 0.90 | 4 stored + 16 heights (4 corner texels x 4 neighbours at stride 2), each through `place` | fails on alpine |
| 3 pure (stored normals dropped, heights ring of 2) | -4,356 + 1,120 = -3,236 (-33 %) | 6,576 | 1.49 | 12 (stride 1) + 16 (stride 2) heights, 28 `place` evaluations | not run as such: the blend with the stored normal replaced by the stride-1 derived one (O4: 0.0064 degrees apart); fails like the blend; drops the canonical normal word (GEN-019, ADR 0073) that the vertex stage, previews and debug views read |
| 3 fixed stencil of 1.2 km | ring of 2^(level - 8) texels, 512 at level 17 | not a slot | - | 16 heights | passes, p95 look change 17 to 24 / 255 |
| 2 fixed-scale product (1.2 km) | 0 if it replaces the stored normal words; else a per-commit product | 9,812 | 1.00 | 4 (unchanged) | passes, the same look cost as the line above |
- Option 1 needs the child's quadrant (two bits, `x & 1` and `y & 1`) and the morph factor: the node record and `in.morph` hold both already (REND-009), so no new vertex output; the vertex stage's `out.normal` and the debug views keep the stored normal.
- Option 1 and the tile build: the parent's normals at a child's quadrant need the parent's stencil of 2 child cells, so the build reads a ring of 2 instead of 1 (144 more heights on the 1,225 a tile reads today, 12 %), from the same field at the same directions, so the block equals the parent's stored words bit for bit and no parent tile is built. A `MESH_VERSION` bump, since the slot changes. Not measured.

## Expected golden changes
- `tile_normal` (REND-068) is read only by the lit fragment stages (`fs_lit_view`, `fs_lit_atmo_view`); the debug stage `fs_view` keeps the vertex normal. Under option 1 a lit pixel changes where its node has m > 0 and the parent's normals differ from its own: about 1/255 at p50 on rough ground (swap), nothing at m = 0 (the near disc) and little on the smooth synthetic ground of most goldens.
- Candidates (declared change per adapter, ADR 0061): `lit_aerial20km_ev15`, `lit_aerial20km_albedo_ev15` (the slope-driven albedo reads the normal), `lit_ground1m_ev15`, `lit_ground_eye0p5m_natural_ev14p5`, `lit_ground_eye1p8m_natural_ev14p5`, `lit_ground_march_{2,10}deg_ev14p5`, `lit_ground_march_aerial_{2,10}deg_ev14p5`, `lit_orbit_ev15`, `lit_orbit_lighting_ev15`, `lit_orbit_ev_bands`, `river_lit_near`; through the atmosphere stage possibly `sky_aerial20km_ev15`, `sky_ground1m_ev15`, `sky_ground1m_sunset_ev11`, `sky_orbit_ev15` and `water_class_*` where terrain is drawn lit. Unchanged: the `terrain_*` debug goldens, `lit_orbit_temperature_ev15`, `lit_orbit_precipitation_ev15`, the LUT goldens. The exact set is E2's declared proposal (`prepush --declared`); the bench's rough-ramp lit goldens (a sprint view) change by construction.
- A fixed stencil (option 2, `3-ring`) changes every lit ground pixel at every level.

## What this does not show
- Pictures: the twin has no triangles, pixel sampling or GPU; its floor is 0 where the GPU statistic's is 0.1 to 5 %. The bar of E2 is the GPU statistic (boundary pairs at or under the interior floor). The twin shows the construction is exact (1b at 15 bits: p99 0.00 to 0.01 / 255), not the picture.
- The morph factor on the coarse-facing edge is taken as 1 (the plan's design). The edge masks of capped nodes (ADR 0074: a fine edge held at m = 0) are not modelled; two levels apart is not covered (the plan balances neighbours to one level).
- Tiles near a face edge or cube corner (option 3's extended lattice is refused there); option 1's block would read the parent's ring normals (GEN-019).
- Not measured: fragment cost (the 2.0 ms ground share, D1's condition), tile build cost, the pool effect in a flight. D1's test "option 3 if its reads fit the 2.0 ms ground share" cannot pass for option 3 on the seam alone: it fails the bound on the real spectrum whatever its reads cost.
- 12 and 16 anchors on two fields; one sun (30 degrees, east); one fixed climate. The bench's other three regions are not run (alpine is the real spectrum the order names).

## For D1 (the lead's)
- From the numbers: option 1 in the form 1b, the parent's 17 x 17 texel normals of the child's quadrant, at 15 bits (+1,156 B, +11.8 %, pool 0.89) or 8 bits (+580 B, +5.9 %, pool 0.94). The 8-bit form passes with a margin of one point on the real spectrum (alpine max 2.2 / 255 at one pair, 0.2 % of that pair over 2/255); 10 and 12 bits have no packing advantage over 15 (still one word) and are not needed. It changes the GEN-025 slot and `MESH_VERSION`, a format: the owner's.
- Option 3 fails the real-spectrum bound in its only slot-compatible form (the blend with a ring of 2: 1.0 to 2.1 % over 2/255 on alpine) and needs a ring the slot does not hold; its stored-normal-free form changes the canonical normal (ADR 0073). Not recommended; its reads are not the reason.
- Option 2 passes only at 1.2 km and removes the lit relief below it at every level: a look decision of the owner's (O3's ground detail would have to carry it), not a seam fix at the lowest cost.
- Cases to pin in E2 (tier A first): O2 (1b at m = 1 equals the parent's read) and O3 (shared edge words equal); this example's statistic on `lod-step-rough` and a real-world window per level pair (bound: at most 1 % over 2/255, p99 at most 4); a compute-entry oracle of the WGSL blend (`mix(own, block_bilinear, m)` against `read_fine`); the material slope reading the blended normal.

## Visuals
None: a table of numbers on the CPU twin (no picture is in E1's scope; the bench sheet is E2's).

## Reproduce
- Branch `spike/normal-options`; `cargo build --release -p planet --example normal_options`; `normal_options ramp --anchors 16`, `normal_options smooth --anchors 16`, `cargo xtask heavy target/release/examples/normal_options.exe alpine C:/DEV/SeriousPlanetData/worlds/s9-bench-c1/regions/alpine --anchors 12` (about 4 minutes on Rasierklinge); other options by `--opts base,1b-8bit,3m-ring,...`. Outputs in `raw/`.
