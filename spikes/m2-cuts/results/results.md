# M2 cuts (S-GroundTex-5 E5)
Status: running (twin done 2026-12-11; GPU on E1's port waits for crusader's push and an RTX window)
Row: E5, P, spikes lane; branch `spike/e5-cuts` (from `spike/e5-methods` f1c21f5bc), never merged
Question: which of three cost cuts of M2 keep D2's bars, and what each saves on the ported path (E1 + E4 + E5 at most 2.5 ms at every pose)
Constraints: the twin (`ground_reqs`) for REND-081 to 087, level 11, BC7 off; the GPU cost only on E1's ported function (lead, 2026-12-11); park after 2 lane-days (2026-12-12 night) with this record

## The cuts (switch `PLANET_SPIKE_E5_CUT`, a comma list)
| Cut | Rule (twin, `e5.rs`) |
|---|---|
| `tap2` | a set under blend weight 0.5 reads its strongest hex tap alone; faded in over its weight 0.5 -> 0.4 (no step where two sets cross 0.5) |
| `biplanar` | the third plane's cosine becomes the plane weights' floor: at most two planes, each fading out continuously |
| `tile1` | a tile whose every point has a second material weight under 0.03 (level 11's fade) reads one set; exact by construction |

## The twin's bars (raw: `raw/<variant>-<bar>.txt`; base = level 11 as E3 left it, identical to E3's `e3-l11-*` files)
| Bar | base | `tap2` | `biplanar` |
|---|---|---|---|
| REND-081 stretch at 45 deg, worst plane / weighted mean | 1.560 / 1.446 | n/a (one set) | 1.505 / 1.432 (better) |
| REND-082 repetition | as E3 | n/a | identical |
| REND-084 crests, 24 M2 cases: share / max over 1.2 x / contrast | 0 / 5 / 0 | n/a | 0 / 5 / 0 |
| REND-085 bedding | as E3 | n/a | within 0.002 |
| REND-086 seam | as E3 | n/a | identical |
| REND-087 single sets, 30 deg, 1 km | rock +1.94, grass +1.01, scree +0.63, soil +0.63, snow +0.03 % | identical | identical |
| REND-087 rock + grass, shader rule (length-preserving), 1 km / 64 m | -0.45 / -3.65 % | identical | identical |
| REND-087 rock + grass, normalised with break-up, 1 km / 64 m | -5.71 / -9.80 % | -5.86 / -9.88 % | identical |
| `tap2`'s 2 mm step, p99.9 at grass 0.1 / 0.2 / 0.3 / 0.4 / 0.5 (relative) | 1.617 / 1.285 / 1.121 / 0.977 / 0.943 | 1.617 / 1.289 / 1.137 / 0.995 / 0.943 | identical |

- REND-083 reads the weights only: no cut changes it.
- `tap2`'s step tail grows at most 1.8 % (grass 0.4); the 2 mm step is mostly the textures' own micro-relief, so a hex-cell edge of the one-tap set is not seen above it.
- `tile1`'s share of one-material tiles (second weight under 0.03 at every 0.5 m point, break-up at a 0.5 m footprint):

| Ground | 8 m | 16 m | 32 m | 64 m |
|---|---|---|---|---|
| pad 5 deg | 1.00 | 1.00 | 1.00 | 1.00 |
| ramp 20 -> 50 deg over 200 m | 0.48 | 0.40 | 0.33 | 0 |

- Not a cut's effect: flat rock drifts +8.8 % at 1 km in every variant (E3's slope-0 row; E3's gate read the 30-degree rows).

## Reading (twin only)
- All three cuts keep D2's bars on the twin; `biplanar` slightly improves REND-081.
- The cost of each is unmeasured: the GPU cuts go onto crusader's `change/material-port` (E1) and are timed at the 13 poses in an RTX window from the lead.
