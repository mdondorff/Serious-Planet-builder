# S-GroundTex-6 E1 record: M2 cost levers (promoted)
Row: E1 [ground-textures O5], mode P, lane crusader
Final state: promoted (owner, 2026-12-12: "D1 promote both", E1 and E2), into the port; alpine-30m's budget gap stays a named limit
Branch: tag `spike/sgt6-e12-look` (a1b0fa63d; E1 on `spike/sgt6-e1` 6102e6b10, merged with E2); tables in `lanes/digest/sprints/S-GroundTex-6/`

## Criteria (set at the sprint's opening, 2026-12-12)
| Criterion | Class | Value | Result | Verdict |
|---|---|---|---|---|
| Cost | num | ground at most 2.5 ms at all 13 poses (REND-044, REND-077) | with the fix, the flag and E2 (`e12-net-table.txt`): 12 of 13 at most 2.5; alpine-30m 2.92 | owner exception (2026-12-12, D1 promote both): alpine-30m a named limit |
| TEST-226 | num | the material function's bounds | render tier A+B 99/99 and the flag's tests 2/2 at the tag a1b0fa63d; its prepush OK (`tag-tests-a1b0fa63d.txt`) | pass |
| Flag on against off | func | 13 poses, 0 px over 2/255 (tier C) | 0 px differ at all 13 on `spike/sgt6-e1` 6102e6b10 (E1 alone; the tag adds E2, off by default); the flagged path proven live (red tint, hills-30m 625 of 731 nodes) | pass |

## Step 1, the spill fix
- E5Frag stored 8 per-plane axes per face frame; at 168 registers the driver kept 80 B per thread in local memory (BUILD-093). The frame now stores the tangent-projected up; each vertical tap rebuilds its two axes (same arithmetic): 168 registers, 0 B local.
- Against main 830275730: -0.14 to -0.26 ms at all 13 poses (`e1-fix-table.txt`).

## Step 2, the per-tile one-material flag
- The plan (CON-03) bounds the 11 drivers over each drawn tile from its own data (texel heights and normals, the parent block's normals, the climate, driver and channel blocks, the sea word, the break-up's full range) and evaluates GEN-221 in interval arithmetic; one material at least 0.995 everywhere sets word bit 29 and the slot in bits 16-21. A flagged node skips the drivers and sm_mean.
- Nodes flagged: alpine 14.5 %, hills 85 %, piedmont 90 %, coast 46 %.
- Fix in both, flag on against off (`e1-flag-table.txt`): hills -0.44 to -0.53, piedmont -0.42 to -0.51, coast -0.08 to -0.38, alpine +0.07 to -0.25 ms.

## Net with E2 (`e12-net-table.txt`; one RTX window, 23:27, material_map medians, ms)
| Pose | main with S1 | fix + flag + E2 | Net |
|---|---|---|---|
| alpine-300m-midday | 2.74 | 2.48 | -0.26 |
| alpine-300m-sunset | 2.67 | 2.50 | -0.17 |
| alpine-30m-midday | 3.23 | 2.92 | -0.31 |
| hills-300m-midday | 2.48 | 2.25 | -0.23 |
| hills-300m-sunset | 2.41 | 2.27 | -0.15 |
| hills-30m-midday | 2.45 | 2.27 | -0.18 |
| piedmont-300m-midday | 2.22 | 1.95 | -0.27 |
| piedmont-300m-sunset | 2.12 | 2.03 | -0.08 |
| piedmont-30m-midday | 2.43 | 2.31 | -0.12 |
| coast-300m-midday | 2.18 | 2.02 | -0.16 |
| coast-300m-sunset | 2.11 | 1.92 | -0.19 |
| coast-30m-midday | 2.21 | 1.91 | -0.30 |
| coast-300m-west | 2.25 | 2.05 | -0.19 |
- Net -0.08 to -0.31 at all 13; 12 of 13 at most 2.5; worst alpine-30m-midday 2.92.

## Named limit
- alpine-30m: 2.92 ms against 2.5 with E1 and E2 (mixed rock, scree and snow; the flag covers 14.5 % of its nodes).

## Next lever
- The material function costs 1.1 to 1.3 ms at alpine (one material everywhere, `e1-ceilings.txt`; the second face frame: -0.01 to -0.14, not a lever). Per-node pruning on the CPU (dead entries, saturated responses, unused channels; exact) is the next lever (`sm-mean-cpu-note.md`).

## The port's entry criteria
- An OpenSpec change with IDs: the spill fix (REND-091), the flag's word bits and CPU rule (the material part's spec), a CPU fuzz test (no point of a flagged node weighs a second material at or above 0.005), the flag on against off image test at the 13 poses (tier C), TEST-226 green, numerics-reviewer on the WGSL and the interval code.
- The cost re-measured on main with REND-077's three rounds; shader-stats before and after (BUILD-093).
