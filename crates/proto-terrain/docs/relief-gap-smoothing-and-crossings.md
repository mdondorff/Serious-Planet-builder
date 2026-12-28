# Why relief is low on the branch: basin crossings and slope smoothing

2026-12-28, lab. Review of `crates/proto-terrain/findings.md` at `d283b7c`. The branch code was read, not run. The numbers come from the lab solver at the 814 m level, margin 320, switched step by step to the branch's behaviour.

## Result
- **Exits alone hardly change n2. Basin crossings (rule 11) bring most of it.**
- **The branch's slope smoothing lacks two parts that the lab always had.** One is a fade where much water flows. Without it, smoothing fills the valleys again. Spec version 14 did not mention it; that was an omission of the spec, not a mistake of the branch. Version 15 has it (rule 23).
- With both, the lab level is reached without touching any strength.

## Relief at 10 km, 814 m level, in m
| | n2 | F1 | M1b |
|---|---|---|---|
| Before erosion | 108 | 22 | 2239 |
| Like the branch: raw border heights as exits, branch smoothing | 157.5 (branch reports 157.1) | 42.9 | 2430 |
| + real exits | 162.5 | not run | 2431 |
| + basin crossings (deepest cut before erosion: n2 107 m, F1 36 m) | 225.3 | 44.8 | 2438 |
| + lab smoothing | **274.2** | **48.3** | **2533** |

In n2 the ridges stay the same in every row (95 % height 706 to 710 m). Only the valley floors move (5 % height 456 to 344 m).

Lab smoothing with real exits but without crossings gives 189 m in n2: both parts are needed.

## What the lab does
For each point after every step: change = strength × water fade × crest fade × (weighted mean of the neighbours − own height).
- **Strength:** 0.05 at 814 m, 0.032 at 204 m, as on the branch.
- **Water fade:** 1 / (1 + A / A0). A is the upstream area carried by the shared water, A0 is 10 cells at 814 m and 16 cells at 204 m (cell = its own mean size squared).
- **Crest fade:** where the ground is higher than its neighbours' mean, 1 / (1 + (s / 0.14)²), s = steepest slope to a neighbour. It acts gradually from slope 0. The branch starts it only above 0.14.
- **Shared edge length:** the lab weights both the water sharing (edge length × slope^1.25 or 1.30) and the smoothing (edge length / distance) by the length of the common edge. The branch does not. Effect in n2 alone 8 m of 274.

## Consequences
- After exits and crossings, n2 would probably pass the 90 % mark even with the wrong smoothing (225 m here, a little more at 102 m; mark 217 m). Waiting for a miss would hide the fault.
- Lowering `diff_kappa` is the wrong cure: it also takes smoothing away from the slopes, where it belongs.
- Use margin 320 as the standard run, as in the spec. F1 gained 11 m on the branch from that alone.

## Not tested
The changed smoothing on the branch itself, borders with it, exits alone in F1 with branch smoothing. The crest fade was not separated from the water fade.
