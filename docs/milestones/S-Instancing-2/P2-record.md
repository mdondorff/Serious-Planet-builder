# S-Instancing-2 P2 record: cover distribution (promoted)
Row: P2, mode P, lead (opus). Code: `spike/cover-distribution` 886820900 (throwaway, pushed). Package: `spikes/cover-distribution/results/README.md` (SPIKE-168). Evidence: digest `sprints/S-Instancing-2/p2/` (maps, census) and `p2/rerender/` (drawn sheets, look-review).
Model: clump masks (own, group, complement x own), factor `c = 1 - g + g m/phi`; affinity ring to named higher classes with a Poisson normaliser; summed footprint suppression; salted cover marks; 65,536-point blue-noise table; rank-dependent border rule. Decision: ADR 0147 (accepted, owner 2026-12-23); ported by the X1 schema step (#2144).

## Criteria (set at sprint open 2026-12-22)
| criterion | class | value and date set | result | verdict |
|---|---|---|---|---|
| neutral terms equal X2 bit for bit | func | sprint open 2026-12-22 | bit-identical on the same stencil, 1 and 8 threads (spike; #2144) | pass |
| window mean within the bound of neutral | func | bound 0.05, ADR 0147 (owner 2026-12-23) | production `place(cell)` ensemble (#2144 body, `cover_distribution` ignored test): every kind within 0.05 on 2 and 3 tiers (max 1.0168 +- 0.0069), except grass over evenly spaced rocks 1.0736 +- 0.0173 (spike, hard-core rocks: 1.052) | pass; the open case accepted as an intermediate state (owner, 2026-12-23) |
| `g(r)` > 1 below `L` | func | sprint open 2026-12-22 | boulder VMR 0.44 -> 3.27 (package, tier A); grass after retune 0.99 -> 3.27 (piedmont 200 m, digest `p2/index.md`) | pass |
| ADR draft challenged | func | sprint open 2026-12-22 | three challenge passes (two reviews, the owner's F1-F8); accepted | pass |
| border dip bounded | func | ADR 0147 (owner 2026-12-23) | strip 4.0 %, 4-cell corner 9.0 +- 0.8 %, cube corner 6.0 +- 1.0 % against 6 % / 15 % (package) | pass |
| look against refs 01, 02 at 1.8/30/300 m and top-down | look | sprint open 2026-12-22 | drawn sheets off / X2 / ADR 0147, piedmont and alpine, 1.8/30/60 m nadir/300 m (`p2/rerender/`) | pass (owner, below) |

## Owner's verdict
- Look: "the rendering looks much better compared to x2" on the re-rendered sheets `p2/rerender/` (owner, 2026-12-23); look tuning goes to human authoring, enabling it is the epic's part (owner, 2026-12-23).
- Decision: "P2 promote" (owner, 2026-12-23).
- Instancing O1 stays open (owner, 2026-12-23): the kind-table hash as a repro-bundle field (status Tracked) and the open mean case.

## Notes for authoring (look-review, not gates)
- Alpine 1.8 m: one boulder about 2 m from the eye fills a third of the frame (clump plus a large scale mark), and the ground reads darker in 98 % of pixels (cause unknown).
- Cost: a production grass cell builds in 76-88 ms on 3 tiers on a flank (#2144 body; spike, synthetic: 159.8 ms; X2: 75 ms); budgets stay open (ADR 0147 Consequences).

## What stays
- Main: ADR 0147 terms in `place(cell)` and the Earth kind table (#2144); the default Earth world holds that table (fix 2026-12-23).
- The branch and package stay as reference.
