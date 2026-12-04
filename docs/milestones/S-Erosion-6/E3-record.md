# S-Erosion-6 E3: record (2 rounds, promoted: e3p)
Mode P at its round limit. Promoted on the owner's look (2026-12-03, the early flight of main, e3p and e3r2-fast) and D3 C+ (owner, 2026-12-03): no K7 re-bake; e3p is ported to main in S-Erosion-7 with one bounded roughness pass. Research: `spikes/o3-upscale/results/results.md` on `spike/o3-upscale` (SPIKE-149, head 09f0281a4). Sheets: lanes digest `look-S-Erosion-6-E3/`; bars `bars-s6.txt`, `bars-s6-round2.txt`.

Rows: **e3** = the layer through the cubic B-spline over 4 x 4 cells, pin off, creases 6 m; **e3p** = e3 with GEN-187's pin kept; **e3r2-fast** = kernel at a 0.5 mix with GEN-188's read, creases steered by base plus smoothed change (`STEER_L=2`), 30 m taps, pin kept.

| Criterion | Class | Value and date set | e3 | e3p | e3r2 (bars 1-4, 6: exact steering `STEER_L=1`; fast not read) | Verdict |
|---|---|---|---|---|---|---|
| 1 determinism, 1 and 8 threads, batch = single | func | bit-identical (2026-12-02) | pass | pass | pass | pass |
| 2 seams: L tile edge point, +-0.5 mm pairs | num | gap <= main's + 1 mm (+ 2 mm probe) (2026-12-02) | gap 0 (`seam-bar2.txt`) | gap 0 (`seam-bar2.txt`) | gap 0; alpine 0.62 mm, main 0.63 (`round2/index.md`) | pass |
| 3 LOD-008, LOD-012 | func | every candidate (2026-12-02) | pass | pass | pass | pass |
| 4 water: delta_h on wet cells and 1-cell ring | num | 0 (2026-12-02) | 0 of 14,532 | 0 | 0 | pass |
| 6 relief 10 km / 2 km p50 | num | +-10 % / -20 to +15 % of main (2026-12-02) | coast 1.779 / 1.712 | 0.995-0.997 / 0.995-0.998 | 0.997-0.999 / 0.996-0.999 | e3 fails (pin off sinks the plain 9 m); e3p, e3r2 pass |
| 7 102 m step read, alpine / hills / piedmont / coast | reported | lattice peak, 1 = none; main 39 / 14 / 80 / 19 | - | 7 / 6 / 12 / 10, rounded from 7.3 / 5.5 / 11.5 / 9.9 (with `STEER_L=2`, not flown: 7.0 / 5.5 / 9.4 / 9.9) | flown e3r2-fast: 18.7 / 8.9 / 52.4 / 14.0 (the only read of the fast steering) | reported (sonnet-spikes, `spike/o3-raisr-final`) |
| 8 decode, dense tiles, 8 threads | reported | ms vs main 12 (no perf window) | - | 17-25 | 22 (exact steering 55-75) | reported; a perf window before the port |
| 9 look | look | the owner's flight (2026-12-02) | not flown | **2026-12-03: "e3p is - speaking visually and naively - in essence just blurring main. e3r2 is doing a bit less blur, but still too close on the pixelated. e3p is better."** | as quoted | e3p picked; D3 C+ |

- Terrace rows of frame 24270's lowland (multi-cell features of `L`) stay in every row.
- Numerics reviews: round 1 one blocker (failed read memoised as dry; fixed, tested), round 2 no blocker and three should-fix items, all fixed.
- **Test gap:** no tier-A case runs the creases on steep ground (the synthetic planet is too smooth for the crease weight, slope 0.10-0.35, to act): the crease bound margin, the steering, the taps and the fast steering's blend near a cube edge are checked on the bench windows only. The port adds that test.

## What stays on the tag
- Port switch set (e3p): `PLANET_SPIKE_O3_KERNEL4=1 PLANET_SPIKE_O3_CREASE=6 PLANET_SPIKE_O3_PIN=1`; code `o3.rs`, `erosion.rs`, `erosion_layer.rs`, the water-halo weight (`cell_weight`, certificate, made on demand) and tier-A tests in `crates/generators/tests/runtime_layer.rs`.
- Branch `spike/o3-upscale` head 09f0281a4 (E2's `_RAISR` merged); pinned build `sprints/S-Erosion-6-spike/bin/planet_spike_o3_685a6d5fb.exe` until the owner releases it. Dumps `tmp/explorer-e2/` deleted by the explorer after the close.
