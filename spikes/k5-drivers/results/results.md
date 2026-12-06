Opened: 2026-12-05
Exit: S-Erosion-7 (a measurement before O8's full bake; the owner's word 2026-12-05: "As spikes is free, measure now"; id SPIKE-153 from the lead)
Question: What does K5's regional solve cost and change when it gets the climate and rock drivers (runoff weight, rock hardness times vegetation as K, uplift) that the old pass-1 path gave it, against `Drivers::default()` as main passes today?
Hypothesis: the drivers cost almost nothing in time and memory (three more per-cell arrays) and change the ground by a visible amount; the safety bars of S-Erosion-1 (M1 closed basins, p95 depth) may move.
Constraints: scratch switch `PLANET_SPIKE_K5_DRIVERS` (off = `Drivers::default()`, bit-equal to main); the four S-Erosion-7 bench regions (alpine, hills, piedmont, coast), seed 14, rivers off, copied to `tmp/s7-k5d/{off,on}`; one heavy job at a time; no code on main.
Out of scope: tuning the drivers (a per-region normalisation of K, an uplift scale); rivers on (deprecated, owner 2026-12-02); any change on main.
Evaluation (quantitative): per region, peak RAM and bake wall time off against on; relief p50 and p95 at 2, 5 and 10 km; M1 (seed 15) closed basins and p95 depth, 5 km relief CV and 25 km block-mean elevation std (the S-Erosion-1 bars: basins at most 23.97 %, p95 depth at most 600 m); lake count; lake rim cells under the level; the share of land cells whose B + L moves by more than 20 m; extrapolation to a planet bake.
Evaluation (visual): `sheet-top300`, `flank7` and a 30 km oblique pose of the S-Erosion-1 E3 compare poses, drivers off against on, labelled, through `cargo xtask look-compare`.
Falsifier: the drivers cost more than a few per cent of time or RAM, or break the rims (any rim cell under its lake's level), or change nothing visible.
Code location: branch `spike/k5-drivers` (the switch in `crates/cache/src/region_bake.rs` and `regions_file.rs`, `bake_regions` prints the peak memory, `bl_dump --no-k7`, `frame_map`; throwaway, never merged).
Finding: the drivers cost nothing measurable: peak memory 167-179 MiB a region process off and on (differences within 10 MiB); the K5 solve and hydrology step 15.4-21.8 s off against 15.4-40.4 s on in the first run, and 15.9 and 18.1 s against 16.1 and 16.8 s in a repeat (the 40.4 s was noise); the whole region bake 74-163 s with a noise of about 30 %; every rim stays sound (0 rim cells under the level in all eight bakes). They change the ground a lot: the share of land cells whose B + L moves by more than 20 m is 80.8 % (alpine), 48.5 % (hills), 26.7 % (piedmont) and 0.9 % (coast); the hills lose 41 % of their 10 km relief p50 (108.1 to 63.4 m) and the lake count falls on three regions (48 to 41, 33 to 26, 62 to 48). On M1 the old safety bars fail: closed basins 23.97 % to 29.66 % and p95 depth 499 to 750 m (bar 600 m), with the 2, 5 and 10 km relief up 9 to 13 %. Extrapolation: about 125 s a region of about 98,000 km2, about 1,520 regions for the land of an Earth-size planet, about 52 hours one region at a time on this machine, RAM no limit (about 175 MiB a region process).
Decision: continue with a revision: the drivers are cheap enough for O8's bake but not as they stand; they need a calibration (a per-region normalisation of K or an uplift scale) so that M1's basins and p95 depth hold the S-Erosion-1 bars and the hills keep their relief before they are a default; the look of the sheets is the owner's to judge. Signed by the lead 2026-12-05 (proposed by sonnet-spikes): continue with a revision; the calibration is S-Erosion-8's E1 (draft).

# SPIKE-153: K5 with climate and rock drivers, cost and change (spikes lane, 2026-12-05)
Status: all measures done; Decision signed by the lead 2026-12-05; round 2 (attribution, the exponent on K, E1 landed in #1865 with q 0.25): `round2.md`.

## What was built
- `solve_region` (`crates/cache/src/region_bake.rs`) passes `&Drivers::default()` to `solve_rounds_memo` on main. With `PLANET_SPIKE_K5_DRIVERS` set it fills three per-cell arrays at the region's cells, from the same sources the old pass-1 face path used (`pass1_face_rock`), threaded over `spec.threads`:
  - `k_scale` (f64): `carve_factor(d)` times `climate_k(d, z).k` (rock hardness times the vegetation factor, average about 1);
  - `uplift` (f32): `uplift_at(d)` (U/K at K 1);
  - `runoff` (f32): `runoff_weight(d)` (the Budyko-based weight).
- The switch mixes a constant into `region_inputs_id_for`, so an on-bake never reads as an off-bake's commit (reading an on-commit with the tools needs the env set).
- Off is bit-equal to main: the four off bakes reproduce main's commits (alpine 21dcd012c437c041, hills afb511935e397f06, piedmont f2d74496c9227832, coast 6940fcde02e29593).

## Cost per region (one region a process, rivers off)
| Region | peak RAM off / on (MiB) | bake total off / on (s) | K5 solve + hydrology off / on (s) | L tiles off / on (s) |
|---|---|---|---|---|
| alpine | 174 / 179 | 119.8 / 152.8 | 15.7 / 15.4 | 73.5 / 72.5 |
| hills | 176 / 173 | 162.6 / 139.7 | 21.8 / 40.4 | 76.7 / 74.1 |
| piedmont | 170 / 173 | 133.7 / 123.2 | 14.9 / 15.4 | not recorded |
| coast | 169 / 179 | 73.9 / 77.3 | 6.4 / 7.9 | not recorded |
- Noise is large: the bake total moves by about 30 % between runs of the same switch. Repeat of the hills bake, two runs each: solve + hydrology off 15.9 and 18.1 s, on 16.1 and 16.8 s; L tiles off 73.5 and 76.7 s, on 72.5 and 74.1 s; peak off 175 and 178 MiB, on 167 and 175 MiB. The 40.4 s of hills' first on-run is noise.
- Cost of the drivers: about 0 to 1 s and 0 to 10 MiB a region.

## What changes
| Measure | alpine off / on | hills off / on | piedmont off / on | coast off / on |
|---|---|---|---|---|
| lakes | 48 / 41 | 33 / 26 | 62 / 48 | 57 / 60 |
| channel cells | 37,987 / 39,906 | 29,764 / 25,366 | 61,628 / 62,461 | 25,689 / 24,689 |
| rim cells under the level | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| rim cells | 1,975 / 2,436 | 78,154 / 70,129 | 15,687 / 11,322 | 16,532 / 19,474 |
| flat-dry rim / bowl cells within 0.25 m of the level, off | 178 / 221 | 1,407 / 1,422 | 261 / 269 | 2,828 / 3,422 |
| the same, on | 673 / 736 | 1,844 / 1,984 | 179 / 187 | 4,537 / 5,783 |
| 2 km relief p50 (m) | 282.5 / 286.1 | 27.9 / 17.4 | 159.0 / 161.1 | 14.9 / 14.4 |
| 10 km relief p50 (m) | 941.0 / 939.9 | 108.1 / 63.4 | 543.4 / 514.9 | 48.9 / 51.2 |
| 10 km relief p90 (m) | 1403.5 / 1407.7 | 294.9 / 252.6 | 1292.8 / 1281.1 | 60.7 / 67.7 |
| land cells with abs(d(B + L)) over 20 m | 80.8 % | 48.5 % | 26.7 % | 0.9 % |
| abs(d(B + L)) p50 / p95 / max (m) | 62 / 228 / 898 | 19 / 159 / 266 | 9.8 / 63 / 362 | 7.8 / 15 / 43 |
- B is identical off and on (the base differs by more than 0.01 m on 0.0 % of the cells); only K5's regional change differs, and L's share equals B + L's.
- The flat-dry cells (reported, not barred) grow on alpine, hills and coast and fall on piedmont; not diagnosed.
- Rims stay sound: GEN-206's floors hold with the drivers on (0 cells under the level in all eight bakes).

## M1 and R1h safety bars (S0 read, `bl_dump --no-k7`, `measure_e5.py`)
| Measure | M1 (seed 15) off | M1 on | R1h (seed 14) off | R1h on |
|---|---|---|---|---|
| closed basins (% of land) | 23.97 | 29.66 (bar 23.97: fails) | 6.51 | 8.29 |
| basin depth p50 / p95 (m) | 206 / 499 | 248 / 750 (bar 600: fails) | 19 / 157 | 19 / 138 |
| 2 km relief p50 / p95 (m) | 735 / 1593 | 819 / 1931 | 107 / 564 | 96 / 604 |
| 5 km relief p50 / p95 (m) | 1566 / 2557 | 1735 / 2849 | 242 / 964 | 220 / 1009 |
| 10 km relief p50 / p95 (m) | 2399 / 3046 | 2612 / 3310 | 432 / 1280 | 406 / 1292 |
| 5 km relief CV | 0.136 | 0.149 | 0.880 | 0.923 |
| 25 km block-mean elevation std (m) | 777 | 837 | 293 | 276 |
- The bars are the S-Erosion-1 and S-Erosion-7 E5 ones (basins at most 23.97 %, p95 depth at most 600 m). Whether they apply to a K5 with drivers is the lead's call; they fail on M1 as read.
- `measure.txt` also holds the `base` reads (before K5): equal off and on.

## Extrapolation to a planet bake (O8)
| Quantity | Value | Basis |
|---|---|---|
| region box | 3072 cells a side, about 313 km, about 97,800 km2 | `RegionLayout::PRODUCTION` |
| land of an Earth-size planet | about 149 million km2, about 1,520 regions (a lower bound: coast boxes are part sea) | Earth land |
| time per region | about 123 s mean (74-163 s), off and on equal within noise | the eight bakes |
| time, one region at a time | about 52 h (about 125 s per 100,000 km2) | 1,520 x 123 s |
| RAM per region process | about 175 MiB (167-179) | the eight bakes |
| RAM against 12 GB | no limit: 68 region processes would fit; the time is the limit | 12 GB / 175 MiB |
- The drivers add about 0 to 1 s a region: under 1 % of the planet bake.
- Not measured: several regions at once (the bake threads share the cores), a region over the sea, a polar region.

## Sheets (drivers off against on, `cargo xtask look-compare`, 2560 x 1440, label "K5 drivers off" / "K5 drivers on", the difference panel against off)
- `images/sheet-top300-off-on.jpg`, `images/sheet-flank7-off-on.jpg`, `images/sheet-oblique30-off-on.jpg`; the full-size PNGs are in `lanes/digest/look-S-Erosion-7-K5D/`.
- My readings, not measures. top300: the difference is confined to the alpine box (a tilted rectangle) as fine red and blue ridge-line streaks; at 300 km the ranges read as the same ranges. flank7: the flank, the lake at the upper right and the big shapes are the same with drivers on; the ridge and valley lines move, and the small ribbed streams (dotted ribs at the centre left in off) soften; the difference panel is strong everywhere on the flank. oblique30 (30 km up, pitch 30 degrees): the massifs, the lake in the middle and the pale flats at the left are the same in both; the ridge lines and valley floors differ everywhere (the difference panel is red and blue streaks across the whole frame, no quiet area); on reads a little more cut, with sharper small ridges, off a little softer.
- The owner's look decides whether the on-look is better; the numbers say it is a different ground, not a damaged one (rims sound, the base untouched).

## Reproduce
- Build `planet` and the `planet_cache` examples in release on branch `spike/k5-drivers`; `bake_regions --seed 14 --regions regions.toml --rivers off` with and without `PLANET_SPIKE_K5_DRIVERS=1` (the on commits need the env to be read back).
- `raw/`: `measure.txt` (M1 and R1h S0 reads), `change_share.py` and `change_share.txt`, `lake_rims-{off,on}.txt`, `relief-{off,on}.txt`, `bake-<region>-{off,on}.log` (timings and peak memory), `hills-repeat-{off,on}.log`.
