# E3 attribution: the wormy local relief (SPIKE-166, S-GroundTex-8)

Status: done for f35510 and f47911; f58210 not measured (no F9 path in the repo, `tmp/` or the lanes; asked of the lead).
Author: explorer, 2026-12-16. World: `tmp/ag2/sgt7-rebake/regions.toml`, seed 14, main 901414443 plus the probe patch.

## Verdict
- The wormy relief is the crease octaves 7 to 11 together (wavelength 12 to 195 m, kept by the crease band, GEN-109), not the base lattice and not the layer's change.
- No single octave carries it: each of 11, 10, 9, 8 carries 18 to 26 % of the crease slope energy (octave 7: 9 to 15 %); removing any one octave lowers the high-passed slope RMS by 1 to 5 % and the worms stay.
- The base (bake C1 read) plus the layer's faded change is smooth at these scales: panel 3 of each sheet shows no worm. The layer's change carries the 100 to 200 m band (1 to 2 m RMS) as broad forms, not creases.
- The crease form itself makes the worms: octave term `0.25 - (1 - |n|)^3` is a valley along the zero set of a noise field, which closes into loops and branches. Rounding the cusp (`|n|` to `sqrt(n^2 + 0.1^2) - 0.1`, panel 14) keeps the worms (slope RMS 0.205 against 0.213 on f47911).
- The pin (GEN-187) adds a second, grid-aligned effect: octaves 7 and 8 (195 and 97 m) are about the layer's cell (101.8 m, Nyquist 204 m), so the bilinear interpolant of their centre values is aliased. Kept alone on the base (panel 12 of f47911) they show vertical and horizontal bands at the layer's cell spacing (68 px at 1.5 m). The pin lowers the amplitude near a centre.

## Terms and how they were switched off
- Probe: `ErosionField::height_terms` splits one height into base `e`, the layer's faded change, and each crease octave after the pin (sum equals `field.height` to 1.1e-13 m over 676 points per pose). Patch: `e3-attr-probe.patch` (hidden methods in `crates/generators/src/erosion.rs`, `WorldTerrain::erosion_probe`, example `crates/app/examples/e3_attr.rs`); not merged.
- Footprint: 384 m square at 1.5 m around the pose's place, north up. Panels are CPU hillshades (sun azimuth 225 deg, 18 deg high), not the renderer's stills.
- Sheets (not in the repo, size): `C:/DEV/SeriousPlanetData/tmp/explorer-e3/run4/attr-35510-sheet.png`, `first-pose-47911-sheet.png`; reports `*-report.md` beside them. Panel order: 1 full, 2 unpinned detail, 3 base + change, 4 base only, 5 base + detail (no change), 6 to 10 full without octave 11, 10, 9, 8, 7, 11 without octaves 7 and 8, 12 octaves 7 and 8 on base + change, 13 octaves 0 to 6 on base + change, 14 rounded cusp.

## Numbers
Crease terms are after the pin; slope RMS of one term alone; shares of the pinned crease slope energy.

| term | f35510 slope RMS | share | f47911 slope RMS | share |
|---|---|---|---|---|
| octave 11 (12.2 m) | 0.0371 | 24 % | 0.0595 | 22 % |
| octave 10 (24.3 m) | 0.0385 | 26 % | 0.0630 | 24 % |
| octave 9 (48.6 m) | 0.0350 | 22 % | 0.0589 | 21 % |
| octave 8 (97.2 m) | 0.0322 | 18 % | 0.0606 | 22 % |
| octave 7 (194 m) | 0.0295 | 15 % | 0.0376 | 9 % |
| octaves 0 to 6 | 0.0002 | 0 % | 0.0004 | 0 % |
| all crease | 0.0751 | 100 % | 0.1281 | 100 % |

RMS height per wavelength band (m, Gaussian band pass):

| term | pose | 12-25 | 25-50 | 50-100 | 100-200 |
|---|---|---|---|---|---|
| base + change | f35510 | 0.025 | 0.099 | 0.423 | 1.875 |
| all crease (pinned) | f35510 | 0.075 | 0.121 | 0.180 | 0.206 |
| base + change | f47911 | 0.042 | 0.166 | 0.697 | 2.257 |
| all crease (pinned) | f47911 | 0.128 | 0.217 | 0.361 | 0.405 |

- The crease octaves exceed base + change below 50 m (3 x at 12-25 m); the relief that reads as worms is slope, not height.
- The pin's amplitude modulation (RMS of octaves 7 to 11, pinned against unpinned, by the nearest layer centre's bilinear weight):

| nearest weight | f35510 pinned / unpinned | f47911 pinned / unpinned |
|---|---|---|
| 0.00-0.40 (between four centres) | 0.72 / 1.70 | 1.48 / 2.59 |
| 0.55-0.70 | 0.76 / 1.89 | 1.25 / 2.42 |
| 0.85-0.97 | 0.40 / 1.96 | 0.57 / 2.22 |
| 0.97-1.01 (at a centre) | 0.11 / 1.97 | 0.15 / 2.26 |

## Drivers (min / median / max over the footprint)
| driver | f35510 | f47911 |
|---|---|---|
| base elevation m | 2317 / 2361 / 2372 | 1497 / 1567 / 1630 |
| slope factor `carve` | 0.150 / 0.158 / 0.218 | 0.739 / 0.811 / 0.890 |
| landform `l` | 0.4649 | 0.4559 |
| crease band share | 1 | 1 |

- Amplitude of an octave: `A(e) carve` for octaves 0 to 3, `A(e) (carve + (1 - carve) l)` for octaves 4 to 11, `A(e) = 80 + 900 smoothstep(-200, 300, e)` m; each octave `0.55^o / sum` of it, times the crease term (GEN-061).
- The octaves 7 to 11 therefore respond to the base elevation (saturated above 300 m), the base slope (`carve`) and the landform driver (range-zone strength times coast distance, a smooth function of seed and place, 39 km lattice).
- They do not respond to rock, precipitation or moisture: no such input reaches the term. On f35510 (alpine, `carve` 0.16) the fine octaves run at `0.16 + 0.84 x 0.46` = 0.55 of full amplitude through `l`; on f47911 at 0.90.

## What follows for the E3 prototype
- The 12 to 200 m relief has one author: the crease octaves; a replacement must change that term (shape, driver response), not the base or the layer.
- A cusp-free shape is not enough; worm loops come from `|n|` valleys along a zero set. A driver-chosen basis (ridged and billow, stamp noise) changes the topology.
- Octaves 7 and 8 are the grid-visible part: keep them out of the pin, or move the pin's interpolant to a finer grid, or drop the pin for them (GEN-187 amends).
- Open: f58210 (no path file); a render still of each switch through the renderer (not done: the term switches live in the probe, not in the viewer).
