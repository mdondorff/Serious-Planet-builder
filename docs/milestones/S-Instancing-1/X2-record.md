# S-Instancing-1 X2 record: rocks and grass on a shared boundary
Row: X2 [instancing O1], mode P, lead (opus). Code: `spike/instancing-patch` (#2100 folded in), off by default, no golden or schema step.
Patches (120 m): piedmont region of store `sgt7-rebake` (18.627355, -0.437412); alpine golden pose (-37.367734, -162.402043). Slope: mesh normal 4.65 m (R1 open). Evidence: digest `sprints/S-Instancing-1/x2/`.

## Criteria (set at sprint open, 2026-12-21)
| criterion | class | value and date set | result | verdict |
|---|---|---|---|---|
| IC2 place bit-exact 1 vs N threads | func | equal bits, 2026-12-21 | equal, both classes, both patches, 8 threads | pass |
| IC9 lake, ledge exclusions | func | #2100 test, 2026-12-21 | pass (synthetic) | pass |
| in-memory kind table, barren places nothing | func | 2026-12-21 | pass | pass |
| census per mechanism | func | 2026-12-21 | below | pass |
| no grid | func | canon; bounds (border density +-5 %, chi2/dof < 1.5, face density 1 %) set by X2 2026-12-21 | flat test: 1.01, 0.04, < 1 %; border spacing unbound (F5, F8) | partial |
| build ms per cell | num | recorded, 2026-12-21 | cold 62-216 (GEN-221 reads), warm 13-22 | recorded |
| boundary sheet 1.8/30/300 m, low sun | look | owner, 2026-12-23 | sheet in the digest; debug marks (see omissions) | pending |

## Census (piedmont / alpine; per mille of grass unless stated)
| mechanism | A independent | B footprint suppression | C shared stream | D contact blend |
|---|---|---|---|---|
| grass in rock footprints | 74 / 74 | 0 / 0 | 0.4 / 2.8 | 94 % / 97 % of A poke through |
| grass on CPU rock/scree | 243 / 453 | 236 / 447 | 242 / 446 | as A |
| grass on drawn rock/scree | 468 / 376 | 472 / 376 | 470 / 373 | as A |
| rocks on drawn non-rock (of rocks) | 469 / 362 | as A | 477 / 348 | as A |
| grass boundary/interior | 0.86 / 0.73 | 0.84 / 0.74 | 0.85 / 0.74 | as A |
| cell border: NN p1 cross vs inside (m) | 0.23/0.80, 0.21/0.66 | same | 0.32/0.80, 0.30/0.66 | as A |
| base gap p95 L16 grass / rock (m) | 0.15/0.14, 0.29/0.35 | same | same | same |
| cost | - | +0.2 ms/cell, +2.2 m reach | rocks on grass tier | none |

## ADR 0145 points against the code
| point | finding |
|---|---|
| 1 field, bit-exact | confirmed |
| 2 tiers from radius | confirmed; whole levels give 152.7/38.2 m, not 128/32 m (F6) |
| 3 equal-area stencil | area, face edges confirmed; no border spacing rule: NN p1 0.14 vs 0.72 m flat (F5); R2, not blue noise (F8) |
| 4 kind table | confirmed; scree "below steep faces" not expressible (F7) |
| 5 within-class only | contradicted for two classes: 74 per mille overlap; needs a cross-class rule (D2) |
| 6 identity | cross-class read widens 6(d) beyond the 2.2 m footprint (F3) |
| 9 cover_density | a cross-class rule must enter the cold query (F4) |
| 10 ground seam | contradicted: 38-47 % of grass on drawn rock/scree, three slope sources (F1); base gap over the 0.10 m skirt (F9) |
| 7, 8, 11-13 | not run |

## Challenge (`/challenge-adr 0145`, 2026-12-21: revise before accepting) and answers
| # | answer |
|---|---|
| F1 BLOCKER seam | agreed; one slope authority for drawn material and cover, after R1 (owner) |
| F2 point 5 | agreed; D2: class rank rock > shrub > ground cover with suppression (B); reject C (one tier, cross-class sums) and D alone |
| F3 6(d) reach | agreed; B as a point evaluation of the rock stencil, reach in the spec |
| F4 cover_density | agreed; the query subtracts the same footprint term |
| F5, F8 | agreed; strip rule, asserted bound; say low-discrepancy |
| F6 tiers | agreed; spec states realised edges |
| F7 scree | park: a context channel widens 6(d); out of O1 |
| F9 base gap | agreed; embed depth per level from IC5 |
| F10-11 | noted |

Omissions: sheet marks are CPU-projected debug marks (ray-march occlusion; no meshes, lighting, shadows: X1 not merged); base gap twin has no morph, ADR 0144 filter or quantisation; alpine uses the golden harness world.

## Close
Parked with this record (default). ADR 0145 stays proposed. Owner: F1 slope authority (with R1), D2 pick, sheet look 2026-12-23.
