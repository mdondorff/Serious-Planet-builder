# S-GroundTex-4 E4 results: E1 feeds M2 (the surface material function's top two choose M2's sets)

Opened: 2026-12-10
Exit: S-GroundTex-4 E4 (the owner's decision to run E4 and the owner's two notes, 2026-12-10; the lead's orders the same day)
Question: what do the ground shading and the terrain pass cost at the 13 baseline poses when E1 (SPIKE-161's generated `sm_mean`) feeds its top two into M2 at E3's level 11 and the draws are front to back (SPIKE-162), and does the bench still hold against L11's sheet?
Hypothesis: none set before the run beyond the lead's two lines; the record reads the numbers against them.
Constraints: spike code on `spike/sgt4-e4` (never merged); E1's weights and break-up the only ones (the owner's note 1); the RTX only in lead-granted windows.
Out of scope: explorer's grouped front-to-back order (REND-089, in promotion); per-node weights (D2); a set map for bodies other than the Earth preset.
Evaluation (quantitative): the owner's note 2, per pose, median and p95, front to back: no material, E1, M2, all ground shading against REND-044's 2.0 ms, the whole terrain pass against BUDG-002's 5.0 ms.
Evaluation (visual): the RTX bench sheet (today, L11, E4 at E3's 10 bench poses) against L11's sheet (`spikes/e5-methods/results/images/e3-final-*`); the owner's 4-region flight (`lanes/digest/sprints/S-GroundTex-4/e4-flight/flight.md`).
Falsifier: ground shading over 2.0 ms at a pose falsifies "E4 fits REND-044 there"; a terrain pass over 5.0 ms falsifies "E4 fits BUDG-002 there".
Code location: `spike/sgt4-e4` 93091617f, the gloss fix on 47f74f2e3 (merges spike/sm-spillfree cceee5aab, spike/e5-methods f1c21f5bc, spike/terrain-overdraw 6176171a3; `spikes/sgt4-e4/run.md` there holds the definition and the commands).
Status: promoted into O5 (owner with Carbon, 2026-12-10, D1 of S-GroundTex-4; `docs/milestones/S-GroundTex-4/E4-record.md`)
Finding: E1 feeding M2 at level 11, front to back, costs 2.11 to 3.39 ms of ground shading at the 13 poses (non-alpine 2.11 to 2.44 within D2's 2.5 ms, alpine 2.65 to 3.39 over), M2 about two thirds of it; the owner's look is positive, the gloss fixed on the tag, F9 27989 and 31857 carried to O5.
Decision: promote (owner, 2026-12-10, D1 of S-GroundTex-4)
Research-Review: ready (research-review agent, 2026-12-10, 925356dfb)

## E4's definition (spike/sgt4-e4)
- `PLANET_SPIKE_E4=1` with `PLANET_SPIKE_E5=m2`: M2's ground detail takes `sm_mean`'s top two (slot, weight), computed from REND-080's drivers (the entry's tile normal, height, liquid depth, climate, drivers, channels, GEN-222's break-up).
- M2's `material_weights()` call and its slope break-up (`e5_noise` at 768 and 192) are cut from the shader source. M2's macro tint noise (2048 and 512) stays.
- Slot to M2 set, from the Earth preset's names:

  | Material | M2 set |
  |---|---|
  | rock | Rock030 |
  | scree | Gravel026 |
  | snow | Snow006 |
  | grass | Grass004 |
  | every other | Ground037 |

- Two slots of one set are one sample, their look colours mixed by weight.
- The world colour is the look's appearance. The lit multiplier is M2's tone over the climate albedo; roughness is M2's.
- E4 draws through the material pipelines. Without them it drew flat: fixed before the run.

## The 13 poses (RTX, 2026-12-10 17:34 to 17:54, the gate ok everywhere; `cost.txt`)
| Region | No material | E1 | M2 | Ground shading (2.0) | Terrain pass (5.0) |
|---|---|---|---|---|---|
| hills | 1.70 to 1.75 | 0.63 to 0.76 | 1.44 to 1.50 | 2.12 to 2.26 | 3.83 to 3.98 |
| piedmont | 1.58 to 1.82 | 0.64 to 0.80 | 1.33 to 1.77 | 2.11 to 2.44 | 3.69 to 4.30 |
| coast | 1.48 to 1.60 | 0.59 to 0.88 | 1.43 to 1.56 | 2.11 to 2.42 | 3.65 to 3.90 |
| alpine | 1.88 to 2.23 | 0.91 to 1.06 | 1.73 to 2.49 | 2.65 to 3.39 | 4.56 to 5.63 |

Medians in ms.

- Ground shading is over 2.0 ms at 13 of 13 poses. The terrain pass is under 5.0 ms at 12 of 13; alpine-30m-midday is 5.63 ms.
- M2 is about two thirds of the ground shading, E1 about one third.
- E4 costs 0.37 to 1.22 ms more than today's product (the function plus today's detail) in the same order.
- E1 alone keeps its own mean albedo, which E4 does not draw, so M2's column may read slightly low.
- Spreads over 10 % are flagged on several E1 and M2 splits (shares of 0.6 to 1.8 ms). The ground and terrain columns carry one flag.
- The order is SPIKE-162's ungrouped spike order (6176171a3), not explorer's grouped order in promotion (REND-089). The ungrouped order can split a pass into many more draws.

## The bench sheet (RTX, 2560x1440; `images/e4-final-sun30.jpg`, `e4-final-sun10.jpg`; full sheets in `lanes/digest/sprints/S-GroundTex-4/e4-final/`)
- L11's diff numbers against today equal those of E3's final sheet at all 10 poses. The merge leaves M2 unchanged.
- E4 at all 10 poses: no hole, seam, grid, cell outline or swirl at sheet scale.
- E4's colours come from the function (the Earth table and appearances); today and L11 take the bench's dry climate and the poses file's rock curve. The colour comparison is therefore not like for like:

  | Pose | E4 |
  |---|---|
  | pad | dark soil with grass patches |
  | cone (27 degrees) | grass, not rock |
  | ridge | grass with a narrower light crest band |
  | ramp | grass |

- E4's darker ground raises the adapted exposure, so its sky reads brighter.
- The first sheet attempt crashed in L11's test-render (0xc0000005, the Vulkan RTX). The retry drew all 30 stills; L11 alone at 3 poses ran clean. It did not recur.

## The owner's flight
- Command, binary and dry run: `lanes/digest/sprints/S-GroundTex-4/e4-flight/flight.md`.
- Dry run, 75 s: the four regions opened in 2.0 to 3.1 s.
- Two stall reports: a first frame of 4.3 s (pipelines made) and a present of 7.3 s.
- No crash.
- `flight.md` (a copy, here): the command; it now runs 47f74f2e3.

## Oracles (`raw/oracles.txt`: the run summary lines, WARP)
| Oracle | Commit | Result |
|---|---|---|
| SM-O4, SM-O5 | 155ef6915 (the code of 93091617f) | pass |
| E5-O5, E4 off and on | 155ef6915 | pass |
| E5-O5, E4 on | 47f74f2e3 (the gloss fix) | pass |
| overdraw O1-O3 | 155ef6915 | pass |
| the slot-to-set map | 155ef6915 | pass |

## The owner's look (owner, 2026-12-10, in the lead's session)
- "generally positive and promising"; too little variance at 20 to 100 m, not structural in the owner's view.
- `look-index.md` (a copy of `lanes/digest/sprints/S-GroundTex-4/e4-look/index.md`): the 13-pose contact sheet, the descents, the orbit pan, the geometry check, and the F9 frame.
- F9 frames (in `C:/Users/matth/target/review`, not committed):

  | Frame | Where | Attribution |
  |---|---|---|
  | frame-27989 | the hills region's edge, 25.0 N 23.1 W, 56 km up, looking west | the staircase water and the straight edge are world data (also without E4); the square blocks come from E1's per-node liquid depth (REND-080) |
  | frame-31857 | alpine, 37.47 S 161.98 W, 2.5 m up | a hard-edged ellipse of Ground037: E4's top-two cut by material slot (inferred, not measured) |

- Coast at 2 to 15 m (e4-look): E4 is smoother than today. M2 replaces today's detail normal octaves; a look question to the owner.

## The gloss fix and the cost table
- The cost table (`cost.txt`) is 93091617f's. The gloss fix (47f74f2e3) changes only how the roughness value is formed: it reads each top set's last-mip roughness and the slot's appearance roughness, then divides and clamps once per set.
- What the fix adds per fragment, exactly:

  | Kind | Added |
  |---|---|
  | texture reads | up to two one-texel reads of the last mip (`e5_nrtop(k).w`, one per top set; the level-5 constants are off) |
  | uniform reads | two (`mtab.appearance[id].w`) |
  | ALU | per top set a max, a division, a multiply and a clamp; a weighted mix of the two appearance roughnesses where two slots share a set |
  | removed | the moisture factor (a clamp, a multiply-add and a multiply) |

- M2's taps are unchanged, and there are no new full-resolution reads.
- The fix's cost is not measured; the table stands for 93091617f.
- The redone descents (`look-index.md`, v2) show the fix: the sheen at today's level at every altitude.
