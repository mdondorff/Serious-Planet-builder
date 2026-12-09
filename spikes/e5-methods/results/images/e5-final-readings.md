# The final sheet (RTX), crusader, order #231, 2026-12-09

- `e5-final-sun30.jpg`, `e5-final-sun10.jpg`: per row one pose of `poses-e5.toml` (pad at 1.8 m, pad at 30 m, cone oblique, ridge crest, ramp at 300 m); columns today, M1, M2, then M1 and M2 against today (red brighter, blue darker, over 8 counts).
- Drawn by `cargo xtask look-compare --scene material-bench --poses spikes/e5-methods/results/poses-e5.toml --size 2560x1440 --adapter hardware --run e5-final` with the variants today (no switch), m1 (`PLANET_SPIKE_E5=m1`), m2 (`PLANET_SPIKE_E5=m2`); branch spike/e5-gpu on c45b7c2b3. The numbers are in `e5-final-index.md`; the full-size sheets are in `lanes/digest/sprints/S-GroundTex-3/e5-final/` (not committed).
- Sun: 30 and 10 degrees above the horizon at each feature's latitude, afternoon, declination 20 degrees (the hour solved per pose, see the file's header).

My readings (not measured):
- Ramp at 300 m, both suns: M1 shows a grid of square patches (its 64 m cells) across the plain; M2 has no grid.
- Pad at 1.8 m: today's coarse relief shading (the ground detail's octaves) is replaced in both methods by finer, flatter texture; at 30 m M1 shows faint straight cell edges, M2 none.
- Cone: sand-coloured in all three (the look's rock band of 18 to 28 degrees takes little of the 27-degree cone at these footprints); the methods draw it darker than today.
- Ridge crest: today's pale band on the sunlit flank is broken into patches with grass in both methods (the shared break-up of the material boundary).
- The diff panels' red sky in most sheets is the exposure: the methods' darker ground raises the adapted exposure, so the sky reads brighter; the sky itself is not drawn differently (at pad 1.8 m, 10 degrees, the sky's diff is zero).
- M1 and M2 differ from today by nearly the same pixel shares at every pose (index); their difference is in the pattern (M1's cells), not the mean.
