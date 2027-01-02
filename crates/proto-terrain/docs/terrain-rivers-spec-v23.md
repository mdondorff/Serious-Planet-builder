# Spec: terrain without grid artifacts, one river network, editable rivers and lakes

**Version 23, 2027-01-01. Valid from step 8 on; G6 is accepted (owner, 2027-01-01).** Proven as far as the lab can (part 6). Since version 20: after G6 the risks are tested before any more polish, editing first (part 5), an edit has three levels with times (42, 44), lost rivers count as a fault (W9), and this chain works above sea level only (45); reasons in `claude/promotion-plan.md`. Part 7 says where each rule of version 13 went (`claude/archive-spec-terrain-rivers-v13.md`). Lab numbers are in the project's findings documents. State of the branch and first tasks: `claude/handover-terrain-rivers-v14.md`.

**How it stays small.** A new fault is first explained by an existing rule, or becomes a check. A change is merged into existing text and replaces words instead of adding them. A new rule is the last resort. Every change raises the version.

Written for the session that builds a clean prototype on a branch from main. Lab code is evidence, not code to copy. Language, modules and algorithms are open unless a rule says otherwise.

---

## 1. Goals (owner)

| No. | Goal |
|---|---|
| 0 | No visible grid artifacts, without losing relief that looks good. Crests stay sharp |
| 1 | River routing with authoring, including lakes |
| 2 | River carving with variable width, down to 5 m |
| 3 | Physical editing: a new major river changes the drainage of its neighbours |
| 4 | Meandering rivers that carved a broad valley; only today's narrow river stays carved |
| 5 | Less than 1 % of river length runs uphill, lakes and dry outlets excepted |

**Stay close to main.** Order of stages, terrain function, rock, uplift, rain and stored formats stay. K7 goes. K5's grid and solver are replaced by the mesh, the only large replacement. No new stage without the owner's decision. Fallback if the mesh does not fit into memory: K5's grid with an offset read, all other parts the same.

---

## 2. Basic rules

They hold in every stage. Most faults found in the lab broke one of them.

**Rule 1, hand-over.** Where several rivers, lakes, basins or rules reach the same place, they hand over gradually.
- A value that belongs to rivers (level, bank slope, width) is a mean over all rivers in reach, weighted by the distance to their **banks**, not to their centre lines.
- Where valleys, floors and fill come from several waters, the **lowest** surface counts, rivers and lakes alike, each from its own mean level. Raised ground beside water is the exception: a bank strip follows the mean, which beside a river is that river's own level, and a lake shore keeps the lake's level, also beside a lower river.
- This also holds between two stretches of the same river, inside a bend for example.
- A reach fades to nothing before it ends. No rule starts, stops or changes its owner from one cell to the next.
- Only inside a channel does one river count alone: the one whose bank is nearest.

**Rule 2, one water network.** Rivers and lakes are decided once and kept as lines, outlines and levels, never as cells.
- There is no second network. Later stages add small streams (25) and lakes (17, 18) to this one, and refine it.
- A river lies on the ground or in a lake, never on a dyke. Once its level is final, the ground is cut to it. No second copy of a height may exist that the river's final level could contradict.
- A level never rises downstream. Rivers never cross or touch themselves or another river.

**Rule 3, exact reading.** Reading a grid or mesh gives back the true shape, without the grid **and without softening it**.
- This does not mean straight-line (bilinear) reading or a filter. Both are forbidden: one shows the cells, the other loses relief.
- The read must return the true value at every sample and pass smoothly between them (spline coefficients, not heights). It is never clipped to its neighbours.
- What the samples cannot hold, above all knife-sharp crests, is added from the exact terrain function when the ground is viewed, as far as erosion has left the old relief. This is the reference for a good read: no grid visible, nothing soft.
- A sample that feeds a coarser level is the mean over its area, not one point. In an erosion level, shapes one or two mesh cells wide are noise of the method and must not reach the result.
- One exception: an erosion level passes on only its rivers and its broad shape (25).
- Blurring or refining a grid to hide it is no fix. If a grid cannot be fixed at its source, say why.

**Rule 4, one decision per hollow.** Every closed hollow becomes exactly one of three: a lake, a dry basin (salt flat), or part of a valley. The decision comes from inflow, evaporation, outlet and sediment. Nothing is filled flat, and no fill stands higher than the rim, nor above the bank of the water it starts at.

**Rule 5, variety from causes.** Differences come from physical driver maps (rock hardness, erodibility, soil depth, slope, water, dryness) and world settings. Noise only fills in what they leave open and never sets where or how large a shape is. Never use the drawn material as input: it follows the slope and would form a loop. Driver maps are read by rule 3; a sharp change is allowed only at a real rock border.

**Rule 6, repeatable.** The same inputs give the same bits on every machine, thread count and tile order, and an incremental bake equals a fresh one. Every random value depends on seed and planet position or river id, never on a window. All of it works across cube edges.

---

## 3. Solution

```
terrain function
 → base, read finely → water plan → erosion 814 m → bends of large rivers
 → erosion 204 m → river steps (fit, joins, levels, lakes, sediment)
 → valleys cut last → store 102 m
 → at view time: crests, valleys, local relief, banks, channel
```

### 3.1 Base
7. Every level reads the terrain function as finely as its own result, by area (rule 3). The stored base stays; `L` holds the difference to exactly the base the runtime reads. Cache the fine base: river edits do not change it.
8. **Fast read.** Only the folded noise is sharp. Read the smooth parts at a few places per tile and evaluate the noise at every point.
9. Land outside baked regions keeps the old base. Fade the border or accept it until the planet is baked.

### 3.2 Water plan, before erosion
10. **Exits.** Every river that leaves the solved area has a real level there, from one coarse route over the whole planet.
11. **Crossing a basin** without a lake follows the water's own overflow route on the mesh, inside the basin along its deepest line, never a shortcut into another valley. It cuts no more than about 150 m. Higher barriers are left to the erosion.
12. The result is the course graph: rivers, lakes, outlets, exits.

### 3.3 Lakes
13. A lake has id, level, outline, inflows, outlet and state: open, closed (level below the outlet, perhaps with a dry outlet from wetter times), or dry. A dry basin is a lake without water and follows all lake rules.
14. **Many rivers in, one out** (owner). The outlet carries all inflow minus evaporation. A second drawn river either moves the outlet or starts as its own river with its own source and a discharge set by the author.
15. **Outlet.** Decided once, on the mesh that uses it, for all lakes from downstream to upstream.
    - It starts inside the lake, where the way out leaves it for the last time, and falls until the water can really go on.
    - It counts as a river however small, and keeps its height limit during erosion all the way to the next lake or the sea.
    - Levels in a chain fall strictly. A lake may be raised by at most 10 m for that, otherwise it is no lake. The next one is never lowered.
16. **Erosion and lakes.** The level is the base of all inflows; the lake is neither cut nor filled. Closed and dry basins rise with the land around them; open lakes are held by their outlet.
17. **When a lake goes.** It is removed if a valley cuts its shore open, if it stands more than 10 m above the lowest bed of the river that feeds it anywhere along its way, or if its rivers bring enough sediment to fill it within the world's **lake age**. This is checked from the 814 m level on and in the whole solved area: one wrong lake fills every basin upstream. Before erosion its ground then erodes like any other; after erosion it becomes valley (18).
    - Sediment = upstream area × lake age, highest lake first. Lake age means metres worn off the **whole upstream area** (erosion rate × years), not a layer in the lake; a lake keeps the sediment from those below.
    - Lake age is a world setting: 1 m after erosion (owner), a separate one for lakes planned before erosion (trial 0.2 m). Lakes set by the author are never filled; warn if a valley would cut one open.
    - Keep the step separate, so that a new age after erosion does not repeat the erosion.
18. **Hollows left by erosion** become lakes at spill height if large enough and wet enough, otherwise dry basins, or they are cut through and filled as valley. Every river ends in the lake at its level, and only the largest continues at the outlet. The lake's level reaches up into the river's mouth. Inside the outline there are no banks, strips or dykes.
19. **Fill** starts at the bank height of the lowest water nearby, rises gently away from it, meets the rim at the rim's height, and only goes as far as the sediment lasts. The river's course is decided before filling.
20. **Shaped floors** (owner). Part of the fill, no own stage: gravel fans at side valleys (size by upstream area, never more than that valley's sediment), steeper sides near steep land, from the drivers of rule 5 and lake age. A world setting scales it, 0 turns it off. Only shapes over about 1 km; smaller ones belong to main's local relief and sand sea (`arid.rs`). Lake floors come later and may only change ground inside the outline and at least 1 m under water.
21. **Shore.** The outline follows the ground at the water level at the finest scale. Beyond it, ground below the level is raised to it, also beside a lower river; only the outlet stays open. Lakes in contact, with islands or across tile borders give one result.
22. **How many.** Lakes hold the land upstream higher and cost relief. Keep those worth it. World settings: outlet resistance, lake age, evaporation, smallest and largest size.

### 3.4 Erosion
23. **Method.** A deterministic irregular mesh at 814 m, then 204 m; water shared among several lower neighbours; slope smoothing that keeps ridges. A point may lie anywhere in its cell with equal chance (full jitter, no relaxation); neighbours are symmetric. No stream is drawn onto square cells at any level. Another method is fine if it passes the checks. **Smoothing belongs on slopes, not in valleys:** it fades out where much water flows, otherwise it fills the valleys again after every step, and gradually on steep crests. Water sharing and smoothing are weighted by the length of the shared cell edge.
24. **At the 814 m level a river falls at least 1 m per km where it breaks a barrier**, and never below its exit. This value mattered more than any other.
25. **Each level cuts only its own share.** The 814 m level fixes the beds of large rivers, about 300 km² and more, drawn rivers and outlets. The 204 m level takes over the broad shape and these beds, unchanged and without gaps: every mesh cell the line passes through belongs to the bed. One missing point dams the river. Smaller streams follow the water there, end where they first meet a larger river, and cut with the water of at most about 5 km²: the 814 m level has already cut them, and a second full cut leaves slits one cell wide (3). Before a bed is fixed, compare the river with the ground the 204 m level will really have; hollows on it are decided first (18). Ground beside a fixed bed does not end below it; streams do not go below the river beside them.
26. No erosion step at 102 m. Everything in main that reads K7's outputs gets them from the 204 m level. Sediment and slope collapse, if wanted, run on the 204 m mesh.
27. A region without any river must work.

### 3.5 Rivers
28. Each reach has course, discharge, width, bed, level and state. Width = 7.2 · √discharge, so the network must reach down to about 50 km². A stretch may later split into several arms inside its own valley floor (large islands); do not rule that out. Not part of this work.
29. **Smooth courses, then bends.** Between the 814 m and the 204 m level, the fixed rivers, about 12 m wide and more, become smooth curves, and **the valley moves with its river**. Then they shift sideways over simulated time, driven by their own curves, with cut-off of narrow necks. Only the last course is kept; the widened floor is land at bank height. The 204 m level takes both as fixed.
    - Size from river width, a cap and a time setting, by world and author; less in hard rock, steep reaches and against high walls; none in gorges and lakes; never through a watershed. Bends must not repeat evenly.
    - Bends can be switched off, smooth courses stay. Old arms are optional.
30. **Fit.** After the 204 m level, each river without a widened floor moves as a whole into the lowest line of its valley and takes its level from that ground. Lower is always better, also on steep slopes. Order and mouth stay. The shift follows the smoothed course, changes slowly along the way and works in free directions.
31. **Joins.** A side river ends where its bank first meets the bank of a larger one, checked after the fit. It comes down evenly and meets it at one level. Where a river would touch itself, the short way stays. A stream that joined a stretch that is cut off or moved follows the old stretch to the river.
32. **Storage.** The present form (8-connected chains) cannot hold smooth courses. Decide by ADR.

### 3.6 Ground
33. **Valleys are cut last**, from the final rivers, into the stored ground: the same walls as in the close view, as a mean over the area of each sample (3). Only a river's own valley is never below its exact one; the edge of a broad floor is as gentle as the store needs to hold it. **The floor lies at bank height, not at the water**; the height counts at the upstream edge of the river's width. Shores are not cut open, and courses and levels do not change here.
34. **The store holds the ground**: base plus change plus valleys, also under lakes, without river beds and banks. Read it with GEN-205's kernel on coefficients, also beside rivers, where main switches to the plain read (GEN-188) today. Single-cell readers get the height, not the coefficient. Rounding must not bring back the grid of the 611 m base. The broad floor of rule 29 lives only here; the close view does not keep its own copy.
35. **Crests** at view time: exact function minus stored base, times the share of old relief that erosion has kept (relief between neighbouring 204 m points, after / before). Everywhere, without a mask, before valleys and banks.
36. **Close view.** Walls, banks and channel are functions of the distance to the river, its level and the bank slope, by rule 1. The channel is carved after local relief. Water surface and bed come from the same line. **Inside its channel a river is wet where the ground lies below its level, as in a lake**, not by distance from its line: this leaves room for bars, small islands and uneven banks. Line, level and width are smooth curves, not straight pieces. Soft edges between two surfaces never reach below the river's bank.
37. **Ground beside water stays above it**, local relief included, for every recipe. A strip beside the river is lifted where needed, bumps stay. Farther away, dips below the level are allowed and stay dry. The strip is a safety net: if it lifts much, an earlier stage is wrong.
38. **Carving follows the rock** (owner). Every carving step takes local ground properties as input: soft ground gives wide, shallow channels, gentle banks and lively bends, hard rock the opposite. Discharge stays the main control; how strongly the rock acts is a world and author setting. The first version may use factor 1.
39. **Banks follow the bend** (trial, 2026-12-28). The two banks may differ and the width may vary along a river: steep outer bank, shallow inner bank; the width first by rock and softness (5). All of it follows from the river line, so nothing more is stored. The final look is tuned in the rebuild, in the real renderer.
40. **All distances.** River and shore look the same from far and near; below one cell the river is drawn from the network. Coarse display levels must not show gaps in the bank strip.

### 3.7 Editing
41. **Course edits** (new major river, other mouth, blocked outlet; place, remove, raise, lower or dry out a lake, choose its outlet) act on the water plan. Neighbours lose or gain water; that is wanted. **Detail edits** (a bend, width, depth, floor width) act on the network and change no neighbour.
42. **Preview,** within 1 s (owner), on the full 814 m level: shows, before confirming, which rivers lose or gain water and how deep a drawn river cuts through a divide.
43. The author can lock a river or lake: its headwaters and its way to the mouth stay. A drawn river that meets a locked one ends there. A drawn river gets both a falling line and a fixed flow direction. If a course edit removes a river with a detail edit, that edit is marked as orphaned.
44. **Ground.** An edit bakes only what it changes, in the background, what the author sees first. It is finished when every stored height and river equals a fresh bake; tiles finer than the store are made when they are viewed, as always. A course edit is finished within 10 minutes (owner's limit; aim 2), a detail edit within 10 s (trial). Undo gives back the same bits.

### 3.8 Tiles
45. **Along rivers once, ground per tile.** The 814 m level is solved once per landmass, with the sea as border. Ground below 0 m in the base, sea or dry basin, keeps main's floor (GEN-118) and is an exit; erosion never takes other land below 0 m, at any level (owner, for now). Everything that runs along a river (bends, fit, joins, levels, which lakes are cut open) runs once for the whole river. Tiles of the 204 m level overlap by 15 km and only compute ground, once, before the river steps. A tile's edge is not an exit; hollows are solved in one shared graph. Inflow enters at the real stream. main already has a landmass solver for its square grid (GEN-147, GEN-149, ADR 0112) and fixed tiles (ADR 0119); use the same ideas.

**Budgets,** judged by C1:
- **Streaming:** at most 25 % more processor time per fine tile than main (TEST-248), also seen from afar; tiles, drawn points, stored bytes and work per pixel as today; no tile reloaded on a turn and back (TEST-256, TEST-257). Height bounds of hidden tiles must include the valleys.
- **Generation:** the whole planet within terrain's 9.6 h (BUDG-014) and 12 GB, about 60 bytes per mesh point for the largest landmass (143 million points); terrain memory as today (BUDG-005).

---

## 4. Checks

Same definitions for today's chain and the new one. River lines of 200 km² and more unless stated. **Numbers do not replace looking:** a visible fault that no check finds is a missing check. At every gate the owner sees the stage pictures and a view in the renderer.

| ID | Rule | Measure | Mark |
|---|---|---|---|
| A1 | 3 | Lattice lock at every stage for 611, 814, 204 m: mean second difference by place inside a period, (max − min) / mean; 5 and 7 cells as controls | ≤ 1.5 × the larger control |
| A1b | 3 | Single straight walls along the axes, two suns, compared with the same terrain turned | none over 5 km |
| A2 | 4, 23 | Longest straight river (within 250 m of a line) | ≤ 12 km |
| A3 | 23 | Direction bias: valley cells within 10° of the axes and diagonals, minus an isotropic control | ≤ 0.05, or not above the **fine** base |
| A4 | 3 | Grid imprint at 5 m, with crests, and at 10 m along the edges of broad floors: how much crease strength or brightness varies with the place inside a stored cell | crests ≤ 0.1; edges reported, mark after the first runs |
| R1 | 0 | Relief at 2 and 10 km against today, without lakes | ≥ 90 %; explain over 120 %. Neither 100 % nor the lab's number is the target: part of today's depth is false, and one large river can decide the value |
| R2 | 3 | Same solve at half the cell size, by wavelength | reported |
| W1 | 2 | Uphill: water level against final terrain, 5 m tolerance at 102 m scale; 0 % on the graph. Wet outlets do not count, dry ones only below their highest point | < 1 % of length |
| W2 | 4 | Land over 5 m below its lowest exit, outside lakes and dry basins; river lines drawn without gaps | ≤ 1 % |
| W3 | 1, 4 | Lakes and dry basins: outlet connected, one level in the lake's record, shore closed when read from the stored ground at 10 m, 17 to 27 % of the outline within 10° of the axes, no wall (ground rises no faster at the edge than farther away) | all |
| W4 | 28 | Mean channel width along a reach against discharge, from 5 m | within one fine cell |
| W5 | 37 | Ground beside a river below its water, with local relief, at 5 m; also with recipes ten times stronger | < 0.5 % |
| W6 | 37 | Water escapes: ground below the river's level that is connected to it | none |
| W7 | 30 | Bank strip lifted by more than 1 m | < 1 % |
| W8 | 18, 30 | River over 20 m above low ground within 600 m, **before** any strip is built. Only ground nearest to that river, without ground 5 m higher between; 3 km at the box edge left out; tool proven with a planted fault (4 % raised by 40 m must show as about 4 %). Also report over 5 m directly beneath the river | ≤ 0.5 % of length |
| W9 | 2, 31 | Rivers crossing themselves or others, open ends (an end at or below 0 m counts only where the base is below 0 m), area that grows without an inflow or gets lost on the way, large rivers of the 814 m level missing in the network | none; ends explained |
| W10 | 33 | Ground over 30 m left across a river of 12 m or more, in the **stored** ground, outside lakes | none, except gorges narrower than a cell |
| W11 | 1 | **New.** Thin steps: height jumps over 0.5 m between points 5 m apart that their surroundings do not have, without local relief and crests, away from water; also inside bends of steep streams | none outside gorges |
| W12 | 1, 4 | **New.** Walls of fill: neighbours in the store differ by 4 m more than the ground without fill, 0.5 km from rivers, 0.8 km or longer | none |
| D1 | 6 | Bit-equal across threads, runs, systems | exact |
| D2 | 45 | Difference at tile borders | exact, or see G2 |
| C1 | 8, 45 | Cost without the owner's machine: ratios to main in the same run, and counts. Generation: processor time per stage, base read without cache, scaled to the planet's land. Streaming: time per tile, counts. Peak memory | budgets in 3.8; unclear is a finding, not a pass. Real machine before promotion |

### Harness
- **One command** bakes a region and writes heights after every stage (fine function, base, prepared base, 814 m, 204 m, valleys, today's chain, stored and read back, fine crops), as pictures and as plain numbers, with commit, parameters, seed and region. Side data: water, lakes, river graph, drainage area.
- **Pictures:** height, hillshade and difference to the stage before, same scale, today's chain beside it, sun **top left**, a second one top right, rivers and lakes as overlay.
- Every new stage can be switched off alone. Today's chain stays bit-identical. A quick mode records time per stage. One command bakes two overlapping boxes and compares them.
- Extend what main has: `bake-region`, `bl_dump`, `stage_sheet.rs` and `stages`, `look-sheet`, `transects`, `window_reads.rs`, `river-gate`, `windows-draw`, `look-compare`.
- Solve margin 320 cells, and production's 200 as a second run. Results that need the wider one are a finding.
- Crops of about 5 × 5 km at 1 to 2 m: a 5, a 20 and a 100 m wide river, a lake outlet, a confluence, a gorge.

### Regions
Regional cells (12288 per face, 814 m), inclusive. All rows except the U rows have been seen, the first five were used for tuning. The U rows were drawn on the branch before any result; look at them only once, after G3. n1's large diagonal folds are real terrain.

| Name | Face, seed | Cells |
|---|---|---|
| F1 plain | 4, 15 | 5088-5279 × 3552-3743 |
| n1 | 5, 15 | 9408-9599 × 2880-3071 |
| n2 | 4, 15 | 1920-2111 × 1344-1535 |
| M1b mountains | 4, 15 | 6912-7103 × 10272-10463 |
| Dry | 2, 15 | 8640-8831 × 10080-10271 |
| R1h alpine | 1, 14 | 8352-8543 × 768-959 |
| Unseen 1 | 4, 16 | 8640-8831 × 672-863 |
| Unseen 2 | 2, 16 | 9504-9695 × 5856-6047 |
| New 1 | 3, 16 | 2112-2303 × 7776-7967 |
| New 2 | 0, 16 | 3168-3359 × 5568-5759 |
| New 3 | 3, 17 | 9312-9503 × 7296-7487 |
| New 4 | 4, 17 | 9696-9887 × 1344-1535 |
| Wet/dry border | 1, 17 | 5472-5663 × 1728-1919 |
| U3 highland | 2, 17 | 1920-2111 × 3456-3647 |
| U4 plain | 1, 17 | 7680-7871 × 5760-5951 |
| U5 A and B, overlapping | 1, 17 | 4224-4415 and 4320-4511 × 1920-2111 |
| U6 near a cube edge | 2, 17 | 96-287 × 3456-3647 |

---

## 5. Order of work

| Step | Content | Gate |
|---|---|---|
| 1 | Harness with today's chain | G0: today's known faults are measured and visible. Done |
| 2 | Base fix (7), K5 and K7 unchanged | G1: A1 at the base and after K7. Done, owner's look pending |
| 3 | Rough solver, memory per point, borders | G2, below. Done |
| 4 | Erosion on the mesh with exits and basins (10 to 12, 23 to 27) | G3: A1 to A3, R1 without lakes; W1, W2 reported |
| 5 | Lakes (13 to 22) | G4: W3, W12, D1; one outlet with several inflows shown; number of lakes and river length in lakes before and after sediment; relief with lakes, without, and before erosion |
| 6 | Smooth courses (29) first, then rivers and valleys (28, 30 to 34), K7 off | G5: W1, W2, W8 to W10 in all regions with lakes, D2. Done |
| 7 | Bends (29) | G6: owner's look on F1 and n2, C1 for generation. Done |
| 8 | Editing (41 to 44), without an editor: an edit solved alone, first at 814 m, then through to the store; locks, undo | G7: incremental equals fresh, preview against bake, times of 42 and 44 by C1, equal bits on Windows and Linux |
| 9 | Close view (35 to 40), plain, in main's renderer on a software graphics driver; rivers and lakes written and read per tile; materials, plants and collision read the new ground; the edit of step 8 arrives | G8: W4 to W7, W11, A4, owner's look, C1 for streaming, about 2 GB for the rivers and lakes of the planet |
| 10 | A whole landmass of about 20 million points with coast, dry basins and a cube edge (6, 45) | G9: memory per point, no seam, lakes closed |
| 11 | Bake time: fast read (8) and the best known speed step | G10: C1 for generation |
| 12 | The owner's machine: frame time, flight, one timed region and edit | G11: budgets of 3.8 |

**Steps 8 to 12 test risks.** Each can stop or change the solution; what then is in `claude/promotion-plan.md`, part 5. They get no polish: looks go on a list for the rebuild on main. Only step 12 needs the owner's machine; the owner decides after G8 whether to go on, and after G11 whether to rebuild.

- After G3, meet the new regions once.
- **G2 passes if** two boxes with the same 814 m result agree from 15 km inside their edges, with the river steps run once for both, join without a visible step, broken river or second water level, also with a lake on the border, and the mesh fits its budget (3.8); otherwise the fallback (1). For the first prototype, one large window whose 814 m result all boxes share is enough.
- **Prototype:** no OpenSpec changes, requirement IDs or ADRs; decisions go into one findings file. Bit-equality across machines, incremental bakes, cube edges and budgets are checked for blockers, not finished.
- **Old workarounds** for grid faults in main (list in `claude/no-last-step.md`) are removed one at a time, only after the new chain is proven.
- **Promotion:** repository rules apply. ADRs needed for the edit model below erosion (with the conditions of ADR 0129 point 4), landmass and tiles as solve domains, the finer base input, the mesh in place of K5's grid, and river geometry below 102 m (ADR 0132 point 4).
- **Not part of this work:** rain pattern and dry basins below the sea (#2183), both on main, taken over once between steps 8 and 9; erosion below 0 m, coasts, tides, deltas, glaciers, water rendering, multiplayer.

### Traps in how to work
- Judge every stage, not only the last, and before the safety nets have run.
- Do not tune on the regions used as proof, and do not claim speed on the owner's machine from C1.
- Do not bake a box on top of its finished neighbour.
- Do not raise the cut limit to meet the uphill mark, and do not add noise or average rotated runs against patterns.
- Look at 1 to 20 m per pixel, with an exact read (3), with **and** without local relief.

### Open questions
1. Can the mesh re-solve only what an edit changes, with equal bits, and how long does that take for the largest landmass (step 8)?
2. How much of the planet will be baked, and does land without a bake need the base fix too?

### Starting values from the lab
| What | Value |
|---|---|
| Base samples | 2 × 2 per 102 m cell, 4 × 4 per 814 m cell |
| Fast read | 3 × 3 places per 35 × 35-point tile; tested up to 76 m point spacing; holds while the band rules of GEN-179 are off |
| Mesh 814 / 204 m | rounds × steps 4 × 5 / 4 × 3; strength 0.05 / 0.05; sharing 1.25 / 1.30; smoothing 0.05 / 0.032; deepest breach 500 / 140 m; smallest fall 1e-3 / 2e-4; water for cutting and its fade: all / at most 120 mean cells (areas for network and widths stay whole) |
| Smoothing 814 / 204 m | per step: strength × water fade × crest fade × (weighted mean of the neighbours − own height). Water fade 1 / (1 + A / A0), A = shared upstream area, A0 = 10 / 16 mean cells. Crest fade 1 / (1 + (s / 0.14)²), s = steepest slope to a neighbour, only where the ground is above its neighbours' mean |
| Weights by shared edge | water sharing: edge length × slope^sharing; smoothing: edge length / distance |
| Basin crossing (11) | least effort from the overflow point inwards, cost per metre exp(4 × (1 − depth / greatest depth of the basin)); then each point lowered to just below the one upstream |
| Mesh read | radius 2.4 cells; 814 to 204 m: broad shape with radius 4 cells |
| Fixed beds | ground held for 3 cells of 102 m, fading over 8 |
| Hollows after erosion | lake from 0.5 km² and 5 m depth, smaller ones on a drawn river always go; sill cut by half the depth, at most 150 m, the rest filled |
| Bank height | water plus a quarter of the channel depth, 0.5 to 3 m |
| Fill | rises 0.4 % sideways, 0.08 % along the river |
| Floors | rise 0.06 to 1.5 %; reach fades between 3.4 and 4.8 km |
| Smooth courses | each point moves to 1/4, 1/2, 1/4 of its upstream neighbour, itself and its downstream neighbour, 6 times; the shift of the ground fades over about 2.5 cells of 814 m |
| Bends | course smoothed over 480 m; upstream effect fades over 1.4 widths; 500 steps on unevenly firm banks (owner); belt at most 5 widths each side; banks blend over 2 km |
| Fit | shift up to 460 m; changes by at most the way travelled; sideways direction from the course smoothed over 1 km or 12 widths |
| Self-contact | closer than 1.3 widths |
| Joins and lake mouths | come down over at least 600 m |
| River mean (rule 1) | weight (1 − e/2500 m)² / (e² + (12 m)²)², e = distance to the bank, 0 inside; points every 10 m |
| Valley foot | wall starts at half a width, at least 35 m, rounded over 30 m to each side; edge of a broad floor in the store: slope 0.10, rounded over 150 m, mean with weights falling to zero one cell away. Too wide for small steep streams, where it shows as a ledge: let it follow river size and rock (38) |
| Cost of rule 1 | lab, one core, tile on a river: 0.5 to 2.2 ms (thinned points), 2 to 7 % of today's tile; 1.1 to 3.8 ms with all points |
| Bank strip | water + 0.3 m; full over half a width (30 to 100 m), gone at twice that |
| Lake shore | water inside the outline plus 120 m |
| Rivers in a tile | keep only pieces that can matter; thin the line to half a vertex on coarse tiles, and with distance, each point then counting for the length it stands for |

---

## 6. Proof

Details: `claude/hand-over-rule-and-bend-trial.md`.

| Rule | Shown in the lab | Left for real code, and where |
|---|---|---|
| 1 | Bank level, valley, floors and fill in 12 regions; cost per tile | bank strip on small steep streams (G8); cost (G8), real machine (promotion) |
| 2 | Second copy of the valley floor removed, result better | – |
| 3 | Crests with rivers, 23 places in 12 regions: imprint at most 0.09 (mark 0.1), no visible grid | the same in the renderer (G8) |
| 4 | Fill limited by rim and lowest water in 12 regions | evaporation for hollows after erosion (G4) |
| 5 | Shaped floors | carving by rock (G8) |
| 6 | Repeated runs equal on one machine | other machines, cube edges (promotion) |

An independent reading against version 13 found 41 lost or weakened conditions; all are corrected. Left out on purpose: that slope collapse shares its material among all lower neighbours, tool names and side data of the harness in full, and the note that added parts can be ported one by one.

---

## 7. Where the old rules went

"Check" means it lives on as a measure, "value" as a starting value.

| Old | New |
|---|---|
| HR1 to HR8 | harness in 4 |
| B1, B2, B3 | 3, 7; value |
| B4 | 9 |
| B5 | 8; value |
| WP1 | 10 |
| WP2 | 4, 11 |
| WP3 | 6 |
| WP4 | 12 |
| L1, L3 | 13 |
| L2 | 4, 13, 17: planned before erosion, hollows after it in 18 |
| L4 | 16 |
| L5 | 15; geometry instead of raster: 2 |
| L6, L7 | 21 |
| L8 | 14, 17, 22, 41 |
| L9 | 22; check R1 |
| L10 | 18; value |
| L11 | 17 |
| L12 | 2, 18, 21 |
| L13 | 18; check W8 |
| L14 | 14, 31 |
| L15 | 17, 19; value |
| L16 | 4, 13, 18 |
| L17 | 16 |
| L18, L19 | 20; value |
| E1 | checks A1 to A3 |
| E2, E7, E9 | 23; value |
| E3 | 24 |
| E4 | 25; value |
| E5 | 25; value |
| E6 | 6 |
| E8 | 3; check R2 |
| E10 | 27 |
| E11 | 3 |
| N1, N2 | 28 |
| N3 | 2 |
| N4 | check W1 |
| N5 | 32 |
| MV1 to MV3, MV5, MV7, MV8, MV10 | 29; value |
| MV4 | 29, 34 |
| MV6 | 6, 45 |
| MV9 | 31 |
| MV11 | 2, 31; value |
| KR1, KR5, KR6 | 26 |
| KR2 | 3, 34 |
| KR3 | 36 |
| KR4 | 21; value |
| KR7 | budgets in 3.8; value |
| KR10 | 33 |
| KR11 | 3, 35 |
| FC1 | 34, 36 |
| FC2, FC3 | 36 |
| FC4 | 40 |
| FC5 | 6, 45 |
| FC6 | budgets |
| FC7 | 1 |
| LR1, LR2, LR3, LR6 | 37; value |
| LR4 | 1, 2 |
| LR5 | 30; value |
| LR7 | 40 |
| LR8 | 36 |
| LR9 | 3 |
| CR1, CR2, CR5 | 38 |
| CR3, CR4 | 5, 38 |
| ED1 | 41, 42 |
| ED2 | 43 |
| ED3 | 43 |
| ED4 | 42 |
| ED5, ED6 | 44 |
| ED7 | 43 |
| ED8 | 42 |
| TB1 to TB5 | 45; second pass dropped |
| 2.11: variety, no hard edges | 5, 1 |
