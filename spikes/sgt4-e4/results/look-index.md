# E4 look: motion checks as stills (owner, 2026-12-10)

Rendered by crusader on the RTX, 2026-12-10 18:58 to 19:53. Binary: spike/sgt4-e4 93091617f. World: `worlds/s9-bench-c1` (seed 14, rivers off). Size 2560x1440. Every still is from `test-render --scene capture-stills`, and every process exited cleanly.

| Column | What it is |
|---|---|
| today | the product the E4 cost run timed: the surface material function on (Earth appearances), today's ground detail, `sm_mean` generated, front to back |
| E4 | the same, with the function's top two feeding M2 at level 11 in place of today's detail (`PLANET_SPIKE_E5=m2 _E5_LADDER=11 _E4=1`) |

Commands: `C:/DEV/SeriousPlanetData/tmp/crusader-e4/look_run.py`, poses in `tmp/crusader-e4/poses/`, sheets from `look_sheets.py`.

## Files
| File | What it shows |
|---|---|
| `13-poses/<pose>.png` | E4 at the 13 baseline poses, full size |
| `contact-13.png` | the 13 poses, today beside E4 |
| `descent-alpine.png`, `descent-coast.png` | one ground point, 10 altitudes |
| `pan-alpine.png` | an orbit pan at alpine |

- **13 poses:** these are fresh renders. The cost run drew only E4 as stills, no today. Its stills match the fresh E4 stills (mean difference 5 to 9 counts) and are far from today's (15 to 29 counts).
- **Descents:** the region's centre, pitch 30 degrees down, the camera back by altitude / tan 30, so the view centre stays near one ground point. Altitudes 1000, 500, 250, 120, 60, 30, 15, 8, 4 and 2 m. Sun 30 degrees up (declination 20, alpine 13.25 h).
- **Pan:** 8 stills at 60 m, orbiting the same ground point: heading 0 to 42 degrees, about 11 m sideways a step. The tile grid and the LOD rings move under the view.

## Where M2's fades fall (computed, not measured)
- Each descent row's label gives the view centre's footprint and each set's texture lod: lod = log2(footprint / (period / 1024)).
- The footprint is about 0.0032 x altitude metres a pixel: flat ground, pitch 30, a 60 degree fov over 1440 rows.
- Periods:

  | Sets | Period |
  |---|---|
  | grass | 1.41 m |
  | soil and scree | 1.88 m |
  | rock and snow | 2.81 m |

- The fade bands:

  | Lod | What M2 does |
  |---|---|
  | 4 to 6 | the taps fade to the strongest tap |
  | 6.5 to 8 | that tap fades to the set's far value |
  | 8.5 to 9.5 | level 4's distance fade |

- At the view centre, the bands fall at these altitudes:

  | Band | Altitudes |
  |---|---|
  | 4 to 6 | grass about 8 to 15 m; soil and rock about 15 to 30 m |
  | 6.5 to 8 | grass about 60 m; soil 60 to 120 m; rock about 120 m |
  | far value | grass from about 120 m; soil and rock from about 250 m |

- Inside one still, the lod grows toward the top of the frame, so each band crosses the frame as a horizontal zone. At 15 to 60 m the 4-to-6 and 6.5-to-8 zones are in the upper half of the frame.

## What to look at (crusader's reading, for the owner's look)
- **Specular, alpine descent and pan:** E4 draws a strong white specular hot spot on the slope toward the sun at every altitude from 250 m down. At 30 to 2 m it is near-white. Today shows only a faint sheen there. The likely cause is M2's per-set roughness, which replaces the look's ground gloss (LOOK-010); not checked. This is the main difference in the alpine sheets, and it moves with the view (pan).
- **Coast descent at 15 to 2 m:** E4 is smoother than today. Today's procedural mottling is gone and only M2's fine grain remains. The colour is the same soil and sand of the function. A glare shows at the lower left at 30 to 2 m.
- **Fade bands:** no band edge is visible at sheet scale at any altitude. Look at full size at 15, 30 and 60 m, in the upper half of the frame.
- **Popping (pan):** between the 8 steps, no change in the ground other than the view's own is visible at sheet scale. Compare a fixed patch from one step to the next at full size: `stills/` in `tmp/crusader-e4/look/` hold the 2560x1440 frames.
- **Patch outlines:** both columns show the function's hard-edged patch outlines (GEN-222's break-up) the same way. They are not E4's.
- **No other artefact seen:** no hole, seam, grid or swirl at sheet scale.

## v2: the roughness fix and the owner's F9 (2026-12-10 20:05 to 20:40, RTX, binary 47f74f2e3)
- `descent-alpine.png` and `descent-coast.png` now show three columns: today, E4 v1 (93091617f), E4 fix (47f74f2e3). The v1 sheets are kept as `-v1`.
- Gloss: the fix brings E4's sun sheen down to today's level at every altitude. E4's roughness now has the look's appearance roughness as its level (grass 0.75), with the texture's variation around it. Before, Grass004's own map gave 0.26. The fix is in M2's roughness stage, under E4 only.
- `geometry-alpine.png`: no ground detail and the function off, beside today and E4. The curved hard outlines show in the geometry column too. They come from the terrain's shape, most likely the crease band (GEN-109), not from GEN-222's break-up and not from E4. The 30 m baseline pose's E4 column is v1 (that pose was not redone).
- Coast 2 to 15 m: still smoother than today with the fix. M2 replaces today's detail normal octaves. This goes to the owner as a look question; not built.
- `f9-27989/`: the owner's F9 (20:15), the hills region's edge at 25.0 N 23.1 W, 56 km. The bundle replay cannot rebuild the region world, so the camera was rendered as a pose: `plain.png` (today's default: function off, no E4) and `e4.png`.
  - The staircase water outlines and the straight edge show in both: they are the world's water data at the region's edge, not E4.
  - The dark square blocks below the edge and the tile-shaped tone patches show only with the surface material function on (E1, REND-080): its liquid depth is `max(W - h, 0)` on nodes the water plan marks, so a whole node takes the shore or seabed material and its neighbour does not.
