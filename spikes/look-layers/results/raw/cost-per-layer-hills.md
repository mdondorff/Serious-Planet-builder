# E4 (SPIKE-163) cost per layer: hills, RTX, 2026-12-11 14:48-14:56 (crusader)
Ground shading (`material_map`, the median of three round medians) at the 3 hills poses, each layer alone, against E1 (spike binary, layers off). The full run is in `table.txt` (E4 adds 0.84 to 1.68 ms at the 13 poses; gate 0.4 ms).

| Layer | ms alone (300 m midday / 300 m sunset / 30 m midday) | Taps and ALU per pixel (where it runs) | The cheapest cut I see |
|---|---|---|---|
| Height blend (d 0.05, k 0.5) | +0.08 / -0.00 / +0.15 | 2 texture reads (the sets' top-mip alpha, `e4_mean_h`) plus about 20 ALU where both sets are read; the height rides in the albedo fetch already made | the sets' mean height from the pack manifest in `set_aux` (BUILD-092's `mean_height`): no texture read; and only where `0 < w < 1` (already so) |
| Meso (0.3, soil and snow) | +0.33 / +0.26 / +0.56 | one more `e5_pos_axis` per face, 2 octaves of 2D value noise with an analytic gradient (8 hashes, 4 integer splits), doubled inside the 96 m cube-edge band | the gradient of the break-up's own 8 m (and 32 m) octave, whose hashes the material function already computes per fragment on world cells (seamless, no band): ALU only |
| Macro (0.15) | +0.42 / +0.37 / +0.47 | the same `e5_pos_axis` per face, 2 octaves of value noise (8 hashes, 4 integer splits), doubled in the band | the km octaves the owner asked for in GEN-222's break-up (2,048 m and 512 m; their hashes are paid for once in the material function): macro = `1 + a (b_km - 0.5)`, one multiply |
| All three (E4) | +1.08 / +0.96 / +1.03 | shared `e5_pos_axis` | the three cuts together |

## The plan for the cut (to measure in the next window)
- One noise source per fragment: GEN-222's break-up with its km octaves (CPU canonical and WGSL), evaluated once in the material function.
  - It drives the material boundaries (the owner's item 1), the macro brightness and the meso gradient.
  - It is seamless on world cells (three planes, no face band), so the layers need no second position or edge duplicate.
- Height blend unchanged; `mean_height` from the manifest.
- Moisture responses (a table change) cost nothing in the shader (one more response per material in the generated `sm_mean`).
- Estimate, not measured: height blend 0.1, km octaves 0.1 to 0.2 (two octaves x up to three planes x four hashes), meso and macro ALU about 0.05: 0.25 to 0.35 ms at the worst pose.
