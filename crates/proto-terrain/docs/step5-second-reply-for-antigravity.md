# Second review of step 5 (lakes), commit bb57c2f, spec v18

Self-contained. The spec stays at v18.

**Verdict: very good revision. One thing must be removed before step 6: the outlet notch (A). Then G4 is ready for the owner's approval.** Three smaller lake points belong into step 6 (B).

How I checked: I built your code and ran M1b, FootW, FootEsouth, F1 and Dry with `--margin 320`. Your W3, W12 and hollow numbers reproduce exactly. Relief is kept in all five. I also looked at the pictures. I did not repeat your border, thread and lakes-off tests.

Confirmed as fixed: the water block at FootW 558, 738; no undecided hollows on the mesh; no walls; sediment budget; lakes chosen by outline; W3 measured on the store. Planned limits, ablation and the deferred fans are reported openly. That is exactly what was needed. The ablation also settles the lake count: without the limits M1b loses half its relief, so please keep them.

## A. Remove before step 6: the outlet notch

`extract_lakes_102`, block "Rule 15 102 m Outlet Notch" and `if any_outlet_cut { ... }`.

It draws **straight parallel scratches** into the mountains, at 45 degrees and horizontal. See M1b, 102 m cells x 880 to 1040, y 1310 to 1470. With the block switched off the same place is clean. Grid marks are the owner's first priority, so this cannot stay.

Cause: the cut spreads from cell to cell in 8 directions with the cost `|z(v) - z(u)| + 0.016 * cell`. On steep ground this copies ridges sideways along the grid directions. The checks do not see it: W12 only looks for steps above 4 m, and the slope was chosen to stay just below that (3.26 m, by your comment). Please do not tune a slope to a check's threshold. Look at a picture instead.

**Do not replace it with another cut.** The outlet is a river. Step 6 cuts its bed anyway (rules 28 and 30). So:
- G4: check "outlet connected" on the 204 m mesh. On the store it will fail for most open lakes (2 of 13 pass in M1b without the notch). That is expected and is no G4 failure.
- G5: check it on the store, with the rivers in.

This also removes a few hundred lines. `lakes.rs` has grown to about 3,570 lines, so please take the chance to delete what the notch needed.

## B. To do inside step 6

**B1. Flat islands at water level.** In FootW one lake at level 94 m has flat islands exactly at water level, where the ground was 30 to 80 m below it before (cells around 866, 189; 880, 198; 906, 204; 848, 256). Likely cause, not proven: a neighbour's sill cut lowers ground that belongs to the lake (for example from 45 m to 4 m). That ground is then treated as a hollow of its own and filled up to the lake. Rule: ground below a kept lake's level that is connected to it is lake. The sill cut and the fill leave it alone.

**B2. Very high shore raise.** Rule 21 is meant for low spots at the shore. FootW raises 230 cells, by up to 190 m; FootEsouth 40 cells, by up to 51 m. That is a dam, not a shore. Please check whether B1 already removes most of it. If a lake still needs a high dam, report it with its position instead of building it. The same goes for the lake that is dropped on a slope (`rej_slope`): it is kept on the mesh but has no water in the store.

**B3. Large hollows across tiles (rule 45).** Your test is clear: up to 261 m difference at the border for basins wider than the overlap. Solve the hollows in one shared graph for the landmass, as rule 45 says. This is needed for D2 at G5. Do it early in step 6, because the rivers depend on which lakes exist.

**Fans (rule 20).** Deferring them was right, because they need the side valleys. Please add them in step 6 once the rivers and their upstream areas are fixed. The filled land is very flat now: median slope 0.09 to 0.16 %, before the fill 0.9 to 3.6 %. The owner has already said that basins look too flat.

## C. Order from here

1. Remove the notch. Run M1b, FootW and FootEsouth again. Send one picture of M1b x 880 to 1040, y 1310 to 1470, and the W3 table with the outlet measured on the mesh.
2. Wait for the owner's approval of G4.
3. Step 6: smooth courses first (rule 29), as planned, with pictures of M1b spot A, the Unseen1 boxes and the U4 spot. Then B3, B1 and B2, then rivers and valleys, then the fans.

For G5, note: outside lakes, land more than 5 m below its lowest exit is still 4.8 % in M1b, 5.2 % in FootW and 3.1 % in FootEsouth on the store (lakes counted as exits, my flood). Narrow outlets close when the mesh is read at 102 m. The rivers should open them. W2 asks for 1 % or less.
