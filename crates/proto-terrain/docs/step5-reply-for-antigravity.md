# Review of step 5 (lakes), commit 094904b, spec v18

Self-contained. The spec stays at v18; nothing in it changes.

**Verdict: good base, G4 not passed yet.** Three things must be fixed (A1 to A3), three rules are missing (B), two checks do not measure what they claim (C). Please stay in step 5 until D is met.

How I checked: your code, `--margin 320`, your regions plus two new mountain-foot regions that you have not seen. Your own numbers for M1b, n2, F1 and Dry reproduce exactly. Please add both regions to `regions.rs`:

```
RegionDef { name: "FootEsouth", face: 2, seed: 14, i0: 5280, i1: 5471, j0: 2400, j1: 2591, role: "mountain foot", unseen_gate_only: false },
RegionDef { name: "FootW",      face: 2, seed: 14, i0: 3744, i1: 3935, j0: 2496, j1: 2687, role: "mountain foot", unseen_gate_only: false },
```

Keep as is: water balance (open, closed, dry), sediment as a separate step after routing, one outlet with many inflows, determinism, shared 814 m level at borders, lakes off = identical output, relief kept.

## A. Must be fixed

**A1. Many hollows are still undecided (rule 4).** After the lake step the 204 m mesh still has hollows of at least 0.5 km2 and 5 m depth, outside kept lakes:

| Region | before the step | after the step | deepest left |
|---|---|---|---|
| M1b | 25 (247 km2) | 27 (113 km2) | 82 m |
| FootW | 31 (4,010 km2) | 33 (2,414 km2) | 217 m |
| FootEsouth | 41 (572 km2) | 43 (265 km2) | 316 m |
| Dry | 15 (985 km2) | 17 (106 km2) | 29 m |
| F1 | 7 (639 km2) | 18 (85 km2) | 13 m |
| n2 | 3 (16 km2) | 0 | 0 |

Causes in `solve_post_erosion_lakes_204`:
1. The limit `flare_slope = 0.016` on the raise (step 3) stops the fill in narrow, deep hollows. Only about 35 % of the computed fill is applied in M1b, FootW and FootEsouth. So "W12 = 0 walls" is partly reached by not filling.
2. Hollows are handled one by one in index order. Even without the limit, M1b keeps 18, FootW 13 and FootEsouth 27. Likely reason (not proven): a later fill downstream raises a sill that was cut before.

**What works in my test:** keep the sill cut and its flare. Replace the per-hollow fill and the raise limit by **one flood**: start at all outlets and kept lakes (open and closed at their level, dry at their floor), always continue at the lowest site, and set
`F(v) = max(cut_ground(v), F(u) + 0.0002 * distance)`.
The raise is `F - cut_ground`. Neighbouring filled sites then differ by at most the slope times the distance, so on the mesh this fill makes no walls.

| Region | hollows left | walls by your W12 | your relief R2 / R10 median after the step (before it), m |
|---|---|---|---|
| M1b | 0 | 0 | 807 / 2,552 (808 / 2,566) |
| Dry | 0 | 0 | 13.6 / 39.2 (14.1 / 41.2) |
| F1 | 0 | 0 | 15.9 / 38.6 (18.7 / 47.9) |
| FootW | 0 | 20, longest 3.5 km | 175 / 582 (186 / 615) |
| FootEsouth | 1 (1 km2, 10 m) | 5, longest 1.2 km | 224 / 725 (227 / 731) |

Two things are **still open** and are yours to solve:
- Walls in the two foot regions. They sit on raised ground far from lakes, where the raise (up to 200 m or more) is interpolated from 204 m sites to the 102 m store.
- F1 loses 15 to 20 % relief, because every small dip is filled too. Dips under 5 m or 0.5 km2 should stay.

Three attempts of mine that did **not** work, so you can skip them:
- Limiting the flood to the large hollows only: new hollows appear at their edges (F1: 42).
- A 0.4 % sideways slope for the whole flood: F1 relief R10 falls from 47.9 to 29.2 m.
- Handing the fill surface to the store with `max(ground, F)`: more walls, not fewer (my blend at the edge was simple).

**A2. Water standing on a slope.** In FootW, 3 of 33 lakes have an open shore. One is a 15 km2 block of water with straight 45-degree edges, up to about 230 m above the ground beside it (102 m cell about 558, 738; level 408 m, ground 165 to 230 m). Cause in `extract_lakes_102_and_checks`: the flood stops at `max_cells`. The search for a closed level then starts at `lo = seed_z`, but never checks that `lo` itself is closed. The last flood still leaks and is painted as a lake. The seed is also only the lowest cell of an 11 x 11 window, which can lie on an open slope. Never paint a lake whose flood leaks. Take the seed from inside the lake's own outline.

**A3. Lakes across tile borders.** A lake is skipped when its floor point is more than 20 cells outside the box, even if its water reaches into the box. The neighbour tile would then show a lake that this tile does not. I read this in the code and did not see it in a picture. Please select lakes by outline, not by floor point, and run the border test with a large lake that crosses the border.

## B. Rules that are missing or replaced

- **Rule 17:** two of three removal tests are missing: a valley cuts the shore, and the lake stands more than 10 m above the lowest bed of its feeding river. Only the sediment test exists.
- **Rule 19, sediment budget:** the fill does not check whether the sediment is enough. This matters: the full fill needs 267 km3 in FootW and 2 km3 in M1b. If the sediment does not fill a hollow, it is not a valley. It stays a lake or a dry basin (rules 4 and 18).
- **Rule 20:** the fans only depend on the distance from the channel. They need to start at side valleys, with size by upstream area. If you want to do this later, say so in the findings and do not report it as done.
- **Rule 21:** the lake level is lowered until the shore is closed. The rule says: keep the level and raise the low ground beyond the outline. Lowering makes ragged lakes with strips and islands (M1b, around cell 694, 734).

## C. Checks

- **W3:** "outlet connected" and "level flat" are set to true in the code, not measured. "Shore closed" is nearly true by construction, because the level is lowered. The no-wall test has its own tolerance (`* 1.25 + 0.005`). Please measure the first two on the stored result and report the plain comparison beside your tolerance.
- **Blocked land (blk%):** the number floods the raw store. It counts lakes and ignores river lines, so it is not W2. Please exclude lakes and treat them as exits. The mark for W2 stays at G5, when the rivers are in. For G4, report the **hollows left on the mesh** as in A1.
- **Limits before erosion:** the limits for planned lakes (15 / 40 km2, 12 / 150 / 250 m, 250 km2, three times the area) are not in the spec and were picked on the test regions. Please make them named settings, list them in the findings, and report the lake count with and without them. M1b now has 10 lakes. My earlier lab run had 69 at the same lake age of 1 m. Do not tune towards 69, just show where the lakes go.

## D. G4 is met when

1. No hollow of at least 0.5 km2 and 5 m is left on the mesh outside lakes and dry basins, in all regions including FootW and FootEsouth.
2. W12 is 0 in the same runs, and every region keeps at least 90 % of its relief R2 and R10.
3. W3 is measured on the store, all shores are closed, and no lake stands on a slope.
4. One large lake across a tile border is identical from both sides.
5. The table shows, for each region: lakes planned, removed by each test of rule 17, and left as open, closed and dry; fill volume against sediment volume.

If 1 and 2 cannot both be reached, stop and report the numbers. Please do not add a new limit to pass one of them.
