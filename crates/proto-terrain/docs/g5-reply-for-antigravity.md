# Review of step 6 (rivers and valleys), gate G5, commit 9030b33, spec v18

Self-contained. The spec stays at v18.

**Verdict: strong result. Two points must be done before G5 can be approved: a small bug that cuts a long ditch (A1), and the second 204 m erosion pass that the spec asks for (A2).** Please stop at G5 again after that. Bends (step 7) come later.

How I checked: I built your code and ran M1b, FootW, FootEsouth, F1, n2, R1h, Dry and Unseen1 with `--margin 320`. The numbers I compared with your table (M1b, FootW, Dry) match. I measured W2 and W8 with my own tools and looked at the pictures. I did not repeat your D1 and D2 tests, and I did not run n1, Unseen2 and U4_Plain.

## Confirmed

- Rivers sit in their valleys, and the network and the lakes fit together.
- W2 by my own flood (river lines drawn, lakes as exits): at most 0.72 % in the eight regions (FootEsouth). M1b 0.53 %, FootW 0.48 %, F1 0.00 %.
- W8 by my own tool: at most 0.07 % in the regions above. A planted fault of 4 % shows as 3.7 to 4.1 %, so my tool works.
- River more than 5 m above the old ground: at most 0.10 % of the length.
- The outlet scratches in M1b are gone. The shared hollow graph and the shaped floors are in.

## A. Before G5

**A1. A long ditch across filled plains.** In Dry, 102 m cells from about (80, 1010) to (560, 420), the river cuts a narrow ditch, up to 21 m deep and about 70 km long, across a filled basin. The checks do not show it.

Cause, in step 5 of `build_river_network_204` (`rivers.rs`): the ground under the line is read as `z_cut`, and as the filled height only if the **nearest** mesh site is filled. At the edge of a fill one sample then reads the old floor, 10 to 20 m too low. The level may never rise again downstream, so that single sample lowers the whole river after it.

Fix that I tested: read the same ground that the store has before the valleys, everywhere:

`zg[i] = base(dir) + eval_mls(z204_after - base204, ...)`

This drops the `in_fill` test and `delta204_cut`.

| | before | with the fix |
|---|---|---|
| Dry: mean / deepest valley cut | 3.5 / 21.5 m | 1.3 / 14.0 m |
| Dry: A1 L6 | 0.028 | 0.018 |
| M1b: W12 walls | 1 | 0 |
| M1b: W1 / W8 | 0.48 / 0.58 % | 0.46 / 0.57 % |
| FootW: W1, W2, W8, W12 | | same or better |

Please also add a check, so this cannot return: take the lowest stored ground so far along the river (before the valley cut). Report the share of length where the river lies more than 5 m below that. Before the fix I measured Dry 5.0 %, M1b 10.2 %, FootW 4.4 %, F1 2.8 %, and 0 to 0.9 % in R1h, n2 and Unseen1. In M1b most of these places are not at a fill (433 drops, 17 near a fill), so find out what lowers the river there.

**A2. The second 204 m pass is missing.** The spec's chain is: erosion 204 m, river steps, **erosion 204 m again with these rivers**, then valleys. Rule 45 says the same: tiles compute ground "once before the river steps, once after". The code goes from the river steps straight to the valley cut, and `findings.md` does not mention it.

Why it matters: in M1b a tenth of the river length is cut more than 33 m below the old ground. The small side streams have not reacted to that. They end above the river, and the valley is only the formula's wall. The second pass lets the slopes and small streams grow down to the final rivers.

Please build it, switchable: same mesh, final rivers and lakes as fixed beds (rule 25), ground per tile only. Rivers, levels and lakes are **not** solved again. Report with and without it: valley cut depth (median, 90 %, 99 %), W1, W2, W8, W12, relief R2 and R10, time, and the D2 border test. Show M1b 540, 840 and 900, 1300 (150 cells wide) with both. If it makes no useful difference, say so with the numbers. Then the owner can decide to drop it.

## B. Reporting, no new work

- **W8 in M1b is 0.58 %**, slightly over the mark of 0.5 %. Your table does not flag it. My tool gives 0.07 % there, so the two count differently. Please run the planted fault from the spec (4 % of the length raised by 40 m) with your tool and report what it shows.
- **Lake outlets in the store: 9 of 13 in M1b, 27 of 32 in FootEsouth.** In M1b the stored ground at the outlets I could check stands at most 5.1 m above the lake. The rivers there are 5 to 19 m wide and a stored cell is 102 m, so this looks like the cell mean, not a blocked river. Use the same 5 m tolerance as W1, and list any outlet that is still above it.
- **Frame time** is listed for G5, but the prototype has no close view yet. It moves to G7. Please write that down as open.
- **Valley wall:** you replaced the straight wall by one that gets steeper with distance. That is fine and it works. Rule 33 asks for the same wall in the close view, so step 8 must use this formula too.

## C. For the start of step 7 (do not do it now)

- **Kinks in wide rivers.** Rivers wider than 80 m have bends tighter than twice their width on 4 to 9 % of their length in M1b, FootW, R1h and Unseen1 (1 % in n2). Example: FootW about (1300 to 1350, 500 to 540), 181 m wide. The course is traced again on the 204 m mesh, and its zigzag has the same size for every river. Smoothing should therefore grow with the river's width.
- **A2 straight rivers:** still over 12 km in F1, n1, Dry, R1h, FootW, U4_Plain and FootEsouth (24.8 km). Judge this after the bends.

## D. G5 is met when

1. A1 is fixed and the new check is in the table for all 11 regions, with the cause of the M1b drops named.
2. The second pass is in, or there are numbers that show it is not needed.
3. W1, W2, W8 to W10 and W12 are reported again for all regions, with every value over its mark flagged.
4. D2 is still exact at the border with the second pass.
