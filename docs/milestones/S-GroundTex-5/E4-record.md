# S-GroundTex-5 E4 record: look layers (parked)
Row: E4 [ground-textures O5], mode P, lane crusader (from explorer, the lead's order 2026-12-11)
Final state: parked, keep-off (the lead, 2026-12-11: no further cut in this design; D1 park against promote to the owner)
Research package: `spikes/look-layers/results/results.md` on `spike/look-layers` (tag `spike/look-layers-final`)

## Criteria (the sprint's gate, set at the sprint's opening, 2026-12-10)
| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| Cost | num | at most 0.4 ms of added ground shading at the worst pose (2026-12-10) | first build +0.84 to +1.68 ms; the cut +0.35 to +1.09 ms (13 poses, RTX, 2026-12-11) | fail |
| D2's bars | num | REND-081 to 086 no worse (2026-12-10) | not measured on the twin with the layers | open |
| REND-083 (c) | num | at most 1 m on the ramp (2026-12-10) | local form p90 0.65 m at d 0.05, k 0.5 (twin) | pass |
| REND-087 | num | at most 2 % (owner, 2026-12-11) | rock + grass +1.39 % (first build's layers, twin); the cut's not re-run | pass (first build) |
| Look | look | descents and the 13 stills (2026-12-10) | finding 1: the first build's meso makes metre-scale pits; the cut's stills not made | fail (first build) |

## Cost on the RTX (ground shading, `material_map` median, ms)
| Build | Worst pose | Non-alpine poses | Per layer |
|---|---|---|---|
| First build (value noise on the face plane, 2 extra positions) | +1.68 alpine-30m | +0.84 to +1.36 | hills: blend 0 to 0.15, meso 0.26 to 0.56, macro 0.37 to 0.47 |
| The cut (one noise source: GEN-222 with km octaves; meso from the 8 m gradient; macro one multiply) | +1.09 alpine-300m-sunset | +0.35 to +0.67 | layers off +0.23 to +0.70; layers alone +0.16 to +0.55 |

- Paired drift (hills-30m, main / spike layers off, twice): 1.98 / 2.04 / 1.96 / 2.16. Main's E1 is not slower; the spike build carries 0.05 to 0.2 ms.
- Split per component at the three alpine poses (one pass each, spread about +-0.15 ms; `e4-cost/split-table.txt`):

| Component (added over) | 300 m midday | 300 m sunset | 30 m midday |
|---|---|---|---|
| Spike build offset (main) | +0.10 | +0.15 | +0.08 |
| km octaves alone (the offset) | +0.51 | +0.18 | +0.47 |
| Grass moisture alone (the offset) | +0.20 | +0.21 | +0.06 |
| Height blend (layers off) | +0.26 | +0.54 | +0.39 |
| Meso (layers off) | +0.11 | +0.31 | +0.17 |
| Macro (layers off) | +0.06 | +0.16 | +0.17 |
| All (main) | +1.16 | +1.07 | +1.14 |

## Finding 1 (owner's frame-35510): the pits are E4's meso
- Present with all layers and with the sets' normal maps off; absent on E1 and with meso off.
- Cause: value noise on a face-plane grid (4 m and 1.3 m cells) tilting the normal; a checkerboard of pits at 300 m. The wormy relief is geometry.

## Found on the way
- Flat rock (+8.45 %) and scree (+4.90 %) drift at slope 0: zero-mean layers cannot carry it; a per-set, per-level gain from the pack can.
- REND-083 (c)'s old form (rows' mean) misses a local transition; the local form is TEST-234's.

## What stays on the tag (`spike/look-layers-final`)
- Twin: `ground_reqs e4-blend`, `e4-edge`, `e4-drift`. Shader: `E4_*` in `m2.wgsl` from `PLANET_SPIKE_E4_*` (HB, HB_K, MESO, MACRO, MEANG, NONORMAL, CUT, NOKM, NOMOIST).
- GEN-222 version 2 (km octaves) and the grass moisture response: deltas in `change/look-layers-port` (not merged).
- Binaries and raw tables: `lanes/digest/sprints/S-GroundTex-5/e4-cost/`.

## Seeds for the next sprint
- The km octaves are the largest single cost (up to 0.51 ms per pixel): evaluate them per node on the CPU (2,048 m and 512 m vary slowly) into the plan; macro then costs one multiply.
- Height blend carries REND-083 (c) but costs 0.26 to 0.54 ms at alpine (0 to 0.15 at hills): `mean_height` from the manifest drops its two texture reads (not built); measure it alone first.
- The moisture response's cost (up to 0.21 ms) is likely the weights' shift to more two-set pixels, not its ALU (not attributed).
- Meso: a detail normal baked in the pack, or dropped; no procedural per-pixel noise (finding 1).
