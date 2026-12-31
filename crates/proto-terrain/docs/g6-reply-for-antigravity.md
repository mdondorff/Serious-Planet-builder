# Review of step 7 (bends) and cost, gate G6, commit 9b42760, spec v19

Self-contained. The spec stays at v19. Where A3 and A4 differ from the wording of rules 33 and 34, this file counts.

**Verdict: good base, not ready yet. Four points before G6: wrong width at river joins (A1), bends that are too even and too rare on medium rivers (A2), lakes stored as water surface instead of ground (A3), and beads along the edge of broad valley floors (A4). A3 and A4 are new since the first version of this file.** The cost audit is excellent and is accepted, with one correction (B).

How I checked: I built your code and ran F1, n2, FootW and Dry with `--bends`, F1 and n2 also without, plus six test variants, all with `--margin 320`. The bend, W1, W2, W8 and W10 numbers of the four regions match your table. In F1 my own tools also give 0.00 % for W2 and W8, and a planted fault of 4 % shows as 3.97 %. I did not repeat D1, D2 and the cost audit, and I did not run the other seven regions.

## Confirmed
- The largest river in F1 has natural bends in a broad valley.
- The kinks in wide rivers are gone. FootW (1250 to 1400, 440 to 590) is clean.
- W1, W10 and W12 are clean in the regions I ran. Handing over the curve works.

## A. Before G6

**A1. A side river takes the main river's water just before the join.** Its last 0.2 to 1.7 km get the area, width and discharge of the trunk. In pictures this is a thick stub.

| Example (102 m cells) | upstream | last piece |
|---|---|---|
| FootW 1380, 672 | a brook | 22,201 km2, 182 m wide |
| F1 1385, 217 | a small stream | 4,326 km2, 35 m wide |
| F1 796, 514 | nothing at all: the piece starts by itself | 17,038 km2, 68 m wide |
| Dry 1236, 367 | a small stream | 48,677 km2, 24 m wide |

I count about 24 such short pieces in F1, 12 in FootW, 9 in Dry and 1 in n2 (solved window, start over 1,000 km2, shorter than 3 km, no lake; a few lie at the window edge). It also happens **without** `--bends` (27 in F1), so it comes from step 6, and I missed it at G5. Likely cause, not proven: the stretch between the old and the new join lies on sites that carry the trunk's flow. A side river must keep its own area, discharge and width until the bank of the larger river (rule 31). Remove pieces without inflow.
**New check, please add it to W9:** along every river, area may only grow by what flows in. Report each jump above 20 % without an inflow, and each river of 300 km2 or more that starts from nothing. Mark: none.

**A2. Bends.** The owner's goal is meandering rivers in broad valleys, and bends must not repeat evenly (rule 29).

| F1, rivers in the box | length to valley | difference between neighbouring bends | bend height (median) |
|---|---|---|---|
| 30 to 80 m, as built | 1.03 | **5 %** | 0.8 widths |
| over 80 m, as built | 1.18 | 29 % | 1.6 widths |
| 30 to 80 m, 3 times the time (660 steps) | 1.22 | 13 % | 1.7 widths |
| 30 to 80 m, patchy banks and 500 steps | 1.19 | 31 % | 1.9 widths |
| over 80 m, patchy banks and 500 steps | 1.26 | 25 % | 2.8 widths |

- Medium rivers barely bend, and where they do, it looks like a coil (F1 330 to 480, 1060 to 1210). More time alone makes the coil bigger, not more natural.
- A longer upstream effect (4 or 8 widths instead of 1.4) is no way out: the bends almost disappear.
- **What worked in my test:** the bank resists unevenly. I multiplied the mobility by `exp(1.2 * 2 * e)`, with `e` the sum of three smooth noise fields (400, 1200, 4000 m, only sizes between 2 and 80 widths, each -0.5 to 0.5), read 1.5 widths ahead of the moving bank. Tight bends stayed under the mark (0.7 to 0.8 %).
- **Please take the cause from the ground first (rule 5):** in nature the river makes this pattern itself. Filled old loops are tough clay, fresh bars are loose sand. You already know the swept belt and the cut-off loops, so they can set the strength. Add rock and side rivers. Noise only fills what is left. Seed it by planet position, never by window (rule 6).
- My test has a fault you must avoid: a small stream (about 10 m wide, F1 370 to 385, 1140 to 1160) got a tight coil on one stretch. None of my three noise sizes fits such a narrow river. Scale the pattern with river width, and keep streams under 12 m calm.
- Keep time as a world setting. Suggested start: 500 steps. **The owner has seen my test picture and approves this amount of bending as the default.**
- Watch the belt limit: with more time, the river runs along the edge of the belt in long straight pieces (F1 1080 to 1380, 100 to 400). Fade the limit earlier, or let the belt width vary with the valley.
- Report the difference between neighbouring bends per width class. Mark: at least 20 %. Expect about 1.2 to 1.5 for length to valley on soft flat land. n2 may stay calmer, since its valleys are narrow. Show it.

**A3. The store holds the water surface of lakes, not the ground.** `L = surf_102_final - B`, and `surf_102_final` is `surf_102_water_curr`. So inside every lake the stored ground lies exactly at the water level. The lake bed is lost, although `surf_102_ground_curr` still has it (FootW, lake at 1367 to 1385, 544 to 573: median depth 7 m, at most 18 m).

Rule 21 wants the shoreline to follow the ground at the water level at the finest scale. With a flat lake there is no crossing to find. I read both versions with a cubic spline: from the stored ground the shore is ragged with holes, from the ground with the bed it is smooth.

Please store the **ground** (`surf_102_ground_curr`, after the valley cut), and keep the lake level only in the lake's own record. Then:
- W3 "level flat" is checked on the lake's record, not on the stored ground. My earlier request to measure it on the store was misleading.
- Blocked land and W2 already treat lakes as exits. Check that no other number needs the flat lake.
- New part of W3: read the shoreline at 10 m from the stored ground with the store's own kernel. Mark: one closed line per shore, no holes or islands narrower than a cell that the ground at 102 m does not have.
- **At the outlet, height alone is not enough.** The ground beyond it lies below the lake level (FootW, same lake, outlet at 1364 to 1366, 553: 3 m below it in the channel, up to 0.6 m beside it). So lake water counts only where it is connected to the lake inside its outline plus the strip of 120 m, and it ends at the outlet, where the river takes over with its own level (rules 1, 18, 21). Close the line there for the check, and report any separate patch of water.
- Drawing the smooth shore itself belongs to step 8.

**A4. Beads along the edge of broad valley floors, found by the owner.** Example: FootW 1340 to 1360, 555 to 580. The edge shows a row of dots at every cell step. This is a grid pattern, the owner's first priority. An earlier version of this file left it to the close view. That was wrong: by rule 34 the broad floor lives only in the store, so nothing replaces it later.

Causes, in `cut_analytical_valleys_102`:
1. The edge rises about 14 m within roughly 30 m, a third of a cell. The store cannot hold that.
2. `z_cut = (sum_v / 9.0).max(z_center)` turns the mean back into the single point in the cell centre wherever the centre lies higher. My spec asked for this ("never below the exact valley", rule 33). It is right for narrow river valleys and wrong for the broad floor.

Fix that I tested on FootW: treat the two separately and take the lower one.
- **River valley:** as now, mean over the cell, never below the exact valley in the centre. I used 9 x 9 points.
- **Broad floor:** no limit by the centre; mean over the cell and its neighbours with weights falling linearly to zero one cell away, `(1 - |dx|) * (1 - |dy|)`, 9 x 9 points; and a gentler edge (`smooth_wall_offset` with 0.10 slope and 150 m rounding instead of 0.45 and 60 m).

| FootW | strength of the dots along the edge | W1 |
|---|---|---|
| as built | 4.0 | 0.14 % |
| true mean, nothing else | 2.4 | 0.18 % |
| weighted mean for all valleys | 1.6 | **2.44 %**, over the mark |
| the fix above | 0.9 | 0.18 % |

W2, W8, W10 and W12 stay as they were. The slope and the rounding are starting values.
**New check:** along every edge of a broad floor, read the stored ground with the store's own kernel at 10 m and measure how much the brightness of the hillshade varies from cell to cell. Report it for all regions, with one picture of the worst place.
The same dots along narrow rivers may stay in the store, because the close view draws those valleys itself.

**Text and code differ.** `findings.md` says 5 widths upstream effect, 120 steps, belt 6 widths, blend 4 km. The code has 1.4, 220, 5 and 2 km. Please correct the text.

## B. Cost: one correction
- **18 threads are not 18 times faster.** `spikes/edit-refresh/results/results.md` measured on the owner's machine that each job runs 2.1 times slower at 18 threads than alone. Your wall hours need that factor:

| Planet, owner's machine | linear | with the factor 2.1 | budget |
|---|---|---|---|
| Full, base read in full | 29 to 51 h | about 61 to 107 h | 9.6 h |
| Without the base read | 3.8 to 6.5 h | about 8 to 14 h | 9.6 h |

- So the computing part alone does not safely fit either. After the base read, the largest part is the 204 m level (95 of 130 processor hours).
- Order for later, all switchable, after the look is settled: (1) fast read for the 102 m samples (rule 8; their 51 m spacing lies inside the range I tested, at most 5 cm difference), (2) take the 204 m means from the same samples, (3) look at `B_611m` (77 h, a lot for so coarse a grid), (4) the 204 m level. My rough guess after (1) and (2) is 13 to 24 h, still over budget. Nothing to do now. Please add this to the findings.

## C. Reporting
- **A2 over 12 km** (F1 12.1, n1 13.5, Dry 14.4, R1h 16.3, FootW 16.4): report again after A2 above. For what is left, give the place and the reason, for example a straight rock valley.
- **FootEsouth W8 0.63 %** and the two lake outlets in M1b: list the places. They are accepted if they are steep gorges narrower than a cell.
- **For G7:** along narrow valleys the wall shows regular small teeth in the stored ground (Dry 1190 to 1280, 320 to 410). The close view must replace them. Please check it there. For broad floors see A4.

## D. G6 is met when
1. No side river carries foreign water, and the new W9 check is clean in all 11 regions.
2. Neighbouring bends differ by at least 20 % in both width classes, tight bends stay at or below 1 %, and W1, W2, W8, W10, W12, D1 and D2 are as good as now.
3. Lakes are stored with their bed, and the shoreline check is clean.
4. No dots are visible along broad valley floors, in FootW and F1.
5. The owner has seen F1, n2, FootW and Dry, before and after, whole region and one crop on a **medium** river each.

Stop at G6 again. Step 8 starts after the owner's look.
