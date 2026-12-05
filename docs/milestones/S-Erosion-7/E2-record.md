# S-Erosion-7 E2: record (1 round, parked 2026-12-04, the record 2026-12-05)
Mode P at its round limit (rounds 1 -> park, keep E1). Nothing is promoted; E1's smoothed read (GEN-205, #1822) stays. Research: SPIKE-150, `spikes/o3-roughness/results/` (`results.md`, `bars-e2-amp8.txt`, three sheets), code on `spike/o3-roughness` (head `205581d24`).
Lever: one additive pass `rough_term` (`rough.rs`) over E1's read: grooves at cross wavelengths 30, 60 and 120 m, averaged 180 m along the downhill direction of `B + L_smooth`, weighted by slope (0 under 0.10, 1 from 0.35), curvature, lithology hardness, climate, the coast fade and the halo weight; switches `PLANET_SPIKE_ROUGH*`; off = E1 bit for bit.

| Criterion | Class | Value (D1, set 2026-12-04) | 8 m round | Verdict |
|---|---|---|---|---|
| 1 determinism | func | bit-identical, 1 and 8 threads, batch = single | every bench window | pass |
| 2 seams | num | within the plain gap + 1 mm | unchanged from E1 | pass |
| 3 bounds | func | every sample inside the cap's bounds, widened by the lever's amplitude | every sample inside | pass |
| 4 water, shores | num | 0 on wet cells + 1-cell ring | 0 of 516 to 4,096 samples differ | pass |
| 6 relief | num | 10 km +-10 %, 2 km -20/+15 % of E1's (lever off; against main E1's own bars) | 1.0000 / 0.9978 (alpine), 1.0000 elsewhere | pass |
| 7 step read | num | <= max(1.15 x E1's, 12) | alpine 6.93 -> 4.58, hills 5.54 -> 5.54, piedmont 11.52 -> 11.75, coast 19.20 -> 19.20 | pass |
| 9 look | look | owner's flight, 400 m to 1 km | not flown | park |

- Why park: the lever is safe but weak. It moves the ground only where the slope is over 0.10 (alpine centre window p50 1.4 m, p99 3.5 m; hills 0 %, piedmont 5.9 %, coast 0 % of samples by over 0.5 m). The sheets (my reading, not the owner's look): a faint ripple at the owner's four poses (1.8 to 6 km up), a fine ripple across the slope, not gullies down it, at 300 m over the alpine place; E1's terrace rows along the gullies (frame 16658) unchanged. Measured, against E1 at the 300 m slant poses: alpine 8 m changes 4.6 % of the pixels by over 8 counts and 16 m 11 %, piedmont 0.28 % and 0.62 %. At the owner's four poses the shares are against main and include E1's own change (8 m 27.4 / 9.8 / 13.1 / 2.2 % against 23.0 / 8.7 / 12.3 / 2.1 % for E1 alone), so the lever's own share there was not measured.
- The 16 m bars were not run.

## What stays on the spike branch
- `spike/o3-roughness`: `rough.rs`, `e2_bars.rs`, `step_read.rs`; nothing is ported. The results, three downscaled sheets and the register rows are on main (#1835).
- Sheets and indexes: `lanes/digest/look-S-Erosion-7-E2/`.

## Reopen note
- Only on the owner's word, after the owner's flight at 400 m to 1 km says whether the texture is the missing roughness.
- Then: a lower slope floor (hills, piedmont and coast stay untouched today), grooves along the contour like gullies instead of grain down the slope, the 16 m bars, look-compare slant poses at 400 m to 1 km against E1.
- A port is an OpenSpec change (IDs from the lead): ADR 0108 (no Earth length in the kernel), CON-14 (`f64`, `libm`), the lever's keys in the field key, a perf window for the decode cost.
