# Second review of G6, commit 0bed1a6, spec v20

Self-contained. The spec stays at v20.

**Verdict: A3 and A4 are done, A1 is done except for one old fault, A2 is only half done. Two points before G6: large rivers that stop in the middle of a valley (B1), and wide rivers that lost their bends (B2).** Please fix only these two. All other polishing waits.

How I checked: built your code, ran F1, n2, FootW, M1b and Dry with `--bends`, F1 also without, all with `--margin 320`, with the old code beside it for F1, FootW, M1b and Dry. W1, W2, W8, W9, W10, W12 of the five regions match your table or are very close. D1, D2 and the other six regions were not repeated.

## Confirmed
- **A1, widths at joins.** The thick stubs are gone. I compared your river areas with the area on the 814 m mesh: F1 agrees. In FootW a river (286, 699) starts with 58 instead of 1,451 km2. That is right: a closed lake upstream takes the water.
- **A2, medium rivers.** Natural and uneven (F1 330 to 480, 1060 to 1210).
- **A3.** Lakes have their bed, and the shore read at 10 m is smooth. Two shores in M1b that your check calls open look closed and natural to me. Accepted.
- **A4.** The dots along broad valley floors are practically gone.
- **Dry with `--bends`** gives W9 = 0 in my run too, so the false alarm is fixed.

## B1. Large rivers stop in the middle of a valley (M1b)
| End of the river (102 m cells) | Area at the end | What continues |
|---|---|---|
| 80, 92 | 30,181 km2, 129 m wide | nothing; a brook with 52 km2 starts nearby |
| 780, 223 | 3,508 km2 | nothing for about 10 km, then a small river |
| 287, 905 | 1,330 km2 | a river with 505 km2, then nothing for about 14 km |

It is older than this commit: the previous one had 18 such places in M1b, and I missed them at G5. Your fix removed 15.

**Cause.** In `rivers.rs`, `pieces.retain` drops a handed stretch if it lies badly in the 204 m ground (`bad_frac > 0.08`, `max_off_m > 35`, or `drop_orphan`). The river above then finds no parent and ends as `SeaOrEdge`. The stretch is traced again with local water only, so the water from upstream is lost.
**Why no check saw it.** `w9_unexplained_ends: 0` is a fixed number, not a measurement.

**What I tested:** M1b without dropping anything. Two of the three gaps close, and nothing gets worse: W1 0.84 % (0.80), W2 0.66 % (0.69), W8 0.14 % (0.16), W10 0, W12 0. The third gap (287, 905) has another cause that I did not trace.

**Please:**
1. Do not drop a stretch of a river. If it lies badly, fit it into the lowest line of its valley (rule 30), and always pass on course, area and discharge from upstream.
2. Measure open ends: a river that ends outside a lake, the sea and the solved edge is an error. Also check that at each end a river with at least 80 % of its area carries on.
3. New comparison with the 814 m mesh: every river of 300 km2 or more there must have a river with at least 60 % of its area in the network, within 14 cells of 102 m. Lakes, and stretches below closed or dry lakes, are left out. This found the fault.
4. The new reconciliation (section 4B) resets a start of 250 km2 or more without inflow. That is right below a closed or dry lake and hides an error anywhere else. Print each reset with its reason; without such a lake it counts as an error.
5. Prove 2 and 3 with a planted gap, as with W8.

Run this in all 11 regions, above all in the mountain regions R1h, n1 and Unseen1.

## B2. Wide rivers lost their bends
The owner approved the shape of the largest river in F1 at the last review. It is now worse: straight pieces with corners (F1 960 to 1380, 60 to 320). Rivers of 12 to 25 m also got a fine, even zigzag (F1 960 to 1080, 60 to 230). See `g6-second-bends.png`.

| F1 | share of length in straight pieces, rivers over 80 m | length to valley, over 80 m |
|---|---|---|
| before | 23 % | 1.18 |
| now | 32 % | 1.17 |
| my test | 14 % | 1.24 |

(Straight: at least 10 widths long, within 0.35 widths of a line. In FootW the share rose from 37 to 54 %; my test gives 37 % again.)

Your numbers for uneven bends pass, because corners also count as uneven. So the mark of 20 % is not enough on its own.

**What worked in my test:** wide rivers as before, medium rivers as now, small ones calm.
- From 80 to 120 m width, fade out everything new: uneven banks, the varying belt limit, the earlier fade of the belt (back to 0.72 to 1.0), and `rock_nudge` back to 0.035.
- Total time for rivers over about 140 m as before (220 steps at 0.23): factor 0.42 on the present 500 steps. In between `(80 / W)^1.5`.
- Bends begin at 18 m and reach full strength at 45 m: `smoothstep(18, 45, W)`, squared as now.

Result in F1: length to valley 1.13 (30 to 80 m) and 1.24 (over 80 m), neighbour difference 28 % and 29 %, tight bends 0.05 %, longest straight river 11.8 km, W1, W2, W8 and W10 at 0. FootW: over 80 m 1.18 (now 1.09, before 1.17), W1 0.19 %, W2 0.56 %, W8, W9 and W10 at 0. Medium rivers in FootW get a little calmer (1.03, now 1.06), which is acceptable in those narrow valleys. Your A4 number rises a little (F1 0.64 to 1.13, FootW 1.14 to 1.51 at the worst place); please look at those two places.

Simpler is better: if fewer factors give the same picture, take fewer. Please add the share of straight pieces to the report, per width class.

## C. G6 is met when
1. B1: no open end and no missing river in all 11 regions, checks proven with a planted gap.
2. B2: the wide river in F1 has its bends back, the zigzag is gone, medium rivers stay as now.
3. W1, W2, W8, W10, W12, D1 and D2 are as good as now.
4. The owner has seen F1, n2, FootW and M1b.

Stop at G6 again. **After that no more polishing.** The owner wants the risks of the whole chain tested next, editing first. The order comes with the next message; please do not start step 8 on your own.
