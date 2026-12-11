# S-GroundTex-5 E4 record: look layers (parked)
Row: E4 [ground-textures O5], mode P, lane crusader (from explorer, 2026-12-11)
Final state: parked, keep-off (owner, 2026-12-11: "decision: park E4")
Research package: `spikes/look-layers/results/results.md` on `spike/look-layers` 0ebf0302d (tag `spike/look-layers-final`, pushed with the branch)

## Criteria (set at the sprint's opening, 2026-12-10)
| Criterion | Class | Value | Result | Verdict |
|---|---|---|---|---|
| Cost | num | at most 0.4 ms added ground shading, worst pose | first build +0.84 to +1.68 ms; the cut +0.35 to +1.09 ms (13 poses, RTX) | fail |
| D2's bars | num | REND-081 to 086 no worse | not measured with the layers | open |
| REND-083 (c) | num | at most 1 m on the ramp | first build (d 0.05, k 0.5), twin: p90 0.65 m in TEST-234's local form (the lead, 2026-12-11; the rows' mean form reads 40-47 m for any blend); the cut not run | pass (first build) |
| REND-087 | num | at most 2 % (owner, 2026-12-11) | rock + grass +1.39 % (first build, twin); single flat sets over (Rock030 +8.45, Gravel026 +4.90 %), the same with layers off | pass for the pair |
| Look | look | descents and the 13 stills | finding 1 (first build); the cut's stills not made | fail |

## Cost on the RTX (`material_map` median, ms; raw in `e4-cost/`)
- First build (value noise, 2 extra positions): worst +1.68 (alpine-30m); per layer at hills: blend 0 to 0.15, meso 0.26 to 0.56, macro 0.37 to 0.47.
- The cut (GEN-222 with km octaves as the one noise; meso from its 8 m gradient; macro one multiply): worst +1.09 (alpine-300m-sunset); layers off -0.07 to +0.70.
- Paired drift (hills-30m): main 1.98 / 1.96, spike layers off 2.04 / 2.16; main is not slower.
- Split at the three alpine poses (one pass each, spread about 0.15):

| Component (over) | 300 m midday | 300 m sunset | 30 m midday |
|---|---|---|---|
| Spike plumbing (main) | +0.10 | +0.15 | +0.08 |
| km octaves (plumbing) | +0.51 | +0.18 | +0.47 |
| Grass moisture (plumbing) | +0.20 | +0.21 | +0.06 |
| Height blend (layers off) | +0.26 | +0.54 | +0.39 |
| Meso / macro (layers off) | +0.11 / +0.06 | +0.31 / +0.16 | +0.17 / +0.17 |

## The compiled fragment (`cargo xtask shader-stats`, BUILD-093; `fs_lit_atmo`, `SURFACE_MATERIAL=1`; NVIDIA 621.01, examples)
Rows map to each variant's own dump (`target/shader-dump/<variant>/`, hashes in `e4-shader-stats.txt`).
| Build | Registers | Local B per thread | Binary B |
|---|---|---|---|
| main (E1) | 168 | 80 | 176,896 |
| spike plumbing | 168 | 96 | 177,664 |
| layers off (km + moisture) | 168 | 96 | 186,624 |
| the cut | 168 | 144 | 191,872 |
| first build (approx.: old layers, no km) | 168 | 176 | 200,576 |

- E1 already uses 80 B of local memory (spills or indexed arrays; the driver does not separate them); E4 adds 16 to 96 B and code (+9.0 KB for the km octaves and the moisture response, which also execute).
- Every build sits at 168 registers: no register step, so no occupancy change. Reading (inferred, not measured): the cost follows executed work and local-memory traffic.

## Finding 1 (frame-35510): the pits are E4's meso
- Present with all layers and with normal maps off; absent on E1 and with meso off: value noise on a face-plane grid tilting the normal. The wormy relief is geometry.

## Found on the way
- Flat rock (+8.45 %) and scree (+4.90 %) drift at slope 0: zero-mean layers cannot carry it; a per-set, per-level gain from the pack would cancel it (not built).

## What stays on the tag
- Twin `ground_reqs e4-*`; `E4_*` in `m2.wgsl` from `PLANET_SPIKE_E4_*`; GEN-222 version 2 and the grass moisture response (deltas in `change/look-layers-port`, not merged).

## Seeds (owner, 2026-12-11)
- Split the height blend (albedo_height.a already fetched) from the meso and macro noise (projection: nearly free at hills, 0 to 0.15 ms; 0.26 to 0.54 ms at alpine).
- Heavy noise octaves only after E5's per-tile flag or the lighting epic's shader split; then the km octaves per node on the CPU.
- First find and lower E1's 80 B of local memory (shader-cost skill), since every layer adds to it.
