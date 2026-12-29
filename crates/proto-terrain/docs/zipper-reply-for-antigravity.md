# Reply to the zipper diagnostic (Unseen1, commit `12f2629`)

Your diagnosis of what the teeth are is right: a deep trench one mesh cell wide, cut on the 204 m level. But it can be fixed now, at the source, with one existing value. No blur, no wider read, no less jitter.

**The valid spec is now version 18** (`terrain-rivers-spec-v18.md`, attached). Save it under `crates/proto-terrain/docs/` in place of the older one. New since version 16: rule 25 (5 km² limit, beds without gaps), rule 29 and step 6 (smooth courses before bends), and starting values for both.

**Two changes now, before G3:** the 5 km² limit (skip it if you already did it) and beds without gaps. Smooth courses come first in step 6, not now.

## Change 1: the 5 km² limit
### Cause
`mesh_204.max_area_m2` is 300 km². In the lab this limit is **120 mean cells of the 204 m mesh, about 5 km²**, and always was. Up to version 16 the spec did not say so, and our handover told you to raise it together with `fixed_river_min_m2`. That was our mistake, not yours. The two values are independent.

Why the limit belongs there: the 814 m level has already cut these streams with their full water. If the 204 m level cuts them again with full water, a 139 km² stream digs a 160 m deep slit one cell wide. The 204 m level should only add what the 814 m level cannot see: small streams and slopes. Valleys of larger streams come from the 814 m level and, from 50 km² on, from step 6.

### Change
`mesh_204.max_area_m2 = 120 * dx² (about 4.98 km²)`. Keep `fixed_river_min_m2 = 300 km²` and `mesh_814.max_area_m2 = 0`. Change nothing else.

The limit applies to the water used for cutting and for the water fade, as in your code today. It must not change the drainage area used for the river network, widths or checks.

### What we measured in your code (m = 320, final 102 m)

| Region | R2 / R10 at 300 km² | at 5 km² | Control | Narrow cuts over 20 m deep, % of area: 300 -> 5 km² |
|---|---|---|---|---|
| Unseen1 | 29.5 / 154.7 | 23.4 / 122.9 | 22.3 / 101.8 | 2.74 -> 1.22 |
| n2 | 87.1 / 230.3 | 77.1 / 214.7 | 80.3 / 241.5 | 2.47 -> 0.28 |
| M1b | 851.6 / 2607.8 | 803.5 / 2558.7 | 788.4 / 2474.9 | 20.5 -> 17.2 |
| F1 | 20.1 / 49.9 | 18.6 / 47.8 | 22.5 / 58.2 | 0 -> 0 |
| Dry | 14.7 / 44.9 | 14.7 / 44.9 | 23.2 / 59.8 | 0.11 -> 0.11 |

- Unseen1, box 2: both ravines (2a and 2b) lose their teeth. 2b stays as a shallow valley, 2a almost disappears until step 6 cuts its valley from a smooth line (139 km² is inside the network). The lab's finished Unseen1 has 26.4 / 120 m, so R10 now fits; at 300 km² it was too deep.
- We also tried 50 and 20 km² on Unseen1. The teeth get weaker but stay visible in places. 5 km² is the value the lab used in all its regions.
- F1 falls to 83 / 82 % of Control and n2 to 96 / 89 %. The lab's finished F1 is 19.1 / 49.1 m, so this is expected. Report it, do not tune it back.
- W8 does not change noticeably. A1 stays within its mark in these five regions (final stage, plain value); n2 is right at it (L8 0.009 against Lctrl 0.006, where all values are tiny).

## Change 2: beds without gaps
### Cause
In `run_fine_204_from_coarse` a 204 m site belongs to a fixed bed if it lies within `core_c = 0.90` cells of the line. On a full-jitter Voronoi mesh the line also passes through cells whose site is farther away. Those sites keep their old height and dam the river. In each region 220 to 300 sites are missing. Everything upstream of such a dam then counts as a hollow, and Rule 18 takes the bed away there.

### Change
Keep the 0.90 rule and add: walk along each fixed line in steps of 0.05 cells, take the nearest site at each step, and treat it like a site inside `core_c`. Do this in both places: where `z204_with_cuts` is lowered before `detect_hollows_204`, and where `fixed_bed` is set. Nearest sites along a line are always neighbours, so the chain has no gap. The nearest site must be searched in 5 x 5 cells around the point.

### What we measured in your code (limit 5 km², m = 320)

| Region | Uphill before -> after | Blocked | Longest straight river, all | Skipped as hollow |
|---|---|---|---|---|
| n2 | 22.4 -> 7.6 % | 4.25 -> 1.89 % | 19.9 -> 6.9 km | 16.0 -> 0.7 % |
| Unseen1 | 17.5 -> 13.9 % | 0.64 -> 0.35 % | 10.9 -> 10.9 km | 7.1 -> 0 % |
| M1b | 60.2 -> 50.1 % | 10.37 -> 7.17 % | 47.0 -> 13.3 km | 20.4 -> 5.7 % |
| F1 | 14.2 -> 11.0 % | 1.53 -> 1.27 % | 13.9 -> 13.5 km | not compared |
| Dry | 19.2 -> 15.2 % | 1.14 -> 0.63 % | 17.5 -> 9.7 km | not compared |

Relief stays the same. The teeth beside fixed rivers (M1b spot A) show along longer stretches, because the beds are now continuous. They remain a G5 check. This probably explains part of the large hollows and of n2's uphill jump in your G3 table; please check that and correct the text there.

## Later, first task of step 6: smooth courses (rule 29)
The owner saw a staircase in the large river of Unseen1. It is the raw line from 814 m site to 814 m site. It is not locked to the grid, but it is mesh-sized. Do not build it now. Recipe that worked in all five regions:
1. Rivers from 300 km²: six passes, each point becomes 1/4 upstream neighbour (the one with the largest area), 1/2 itself, 1/4 downstream neighbour. Sources and mouths stay. Side rivers share the point at the join, so joins stay joined. Bed levels stay with their points.
2. The ground moves along: when the 204 m level reads the 814 m change, it reads it at the place shifted back by the river's shift. The shift is the mean over nearby river points, weighted by exp(-d² / (2 x 2.5²)) / (d² + 0.3), d in 814 m cells, and fades to zero.
3. Moving the line without the ground pulls rivers out of their valleys. It needs change 2, otherwise the uphill share rises (28 instead of 13 % in Unseen1).

Not solved: courses get straighter until the bends follow (F1 15.9 km, M1b 16.6 km, Dry 13.6 km, mark 12 km). Lakes were not in the test; their outlets must move with the line.

## Your questions
1. **Did the lab see this zipper?** Not at this spot. The lab has the 5 km² limit, so these slits never formed.
2. **How did ravines under 50 km² stay clean?** For the same reason. No smooth valley carving down to 10 km² is needed, and no extra filter.
3. **Does step 6 remove it on rivers from 50 km²?** Do not rely on that. Rule 33 cuts a smooth valley into the ground, but it does not fill a slit that is already deeper. Avoid the slit first.

Your options: 1 and 2 are not needed for this. Leave out option 3 (slope collapse) for now. It lowers the uphill share, but uphill is due at G5 and must come from the river steps, not from slumping.

## What this does not fix
Teeth beside **fixed** rivers (M1b spot A) are almost unchanged. They come from the fixed bed, as we wrote in the G3 review. They stay a mandatory check at G5.

## Please do
1. Make changes 1 and 2, one after the other, and run all 8 regions after both, D1 and the border test. We expect the border difference to shrink, because less water crosses an edge; we have not tested that.
2. Show Unseen1 box 1 and 2, n2 and M1b spot A before and after, with both suns.
3. Keep the two Unseen1 boxes as fixed picture checks from now on.
4. Then the owner's look for G3. Do not run U3-U6 before that.
