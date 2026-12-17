270 tiles (levels 12-17, 3x3 around each of 5 places), 32 cells; ms a tile

| variant | 1 thread | 20 threads (wall / tile) | vs main 1T | vs main 20T | tiles bit-equal on 1 and N threads |
|---|---|---|---|---|---|
| main | 6.08 | 1.118 | +0 % | +0 % | yes |
| noise | 8.78 | 1.705 | +44 % | +53 % | yes |
| r2noise | 9.40 | 1.763 | +55 % | +58 % | yes |
| r2stamps | 9.57 | 1.960 | +57 % | +75 % | yes |
| r2noise+band=1 | 7.68 | 1.479 | +26 % | +32 % | yes |
| r2stamps+band=1 | 7.61 | 1.419 | +25 % | +27 % | yes |

One thread, ms a tile by level (least of the rounds):

| variant | 12 | 13 | 14 | 15 | 16 | 17 |
|---|---|---|---|---|---|---|
| main | 7.69 | 5.75 | 5.50 | 5.63 | 5.71 | 5.93 |
| noise | 12.33 | 7.82 | 7.79 | 7.94 | 8.14 | 8.24 |
| r2noise | 11.25 | 9.07 | 8.41 | 8.40 | 8.34 | 8.80 |
| r2stamps | 15.68 | 8.53 | 8.06 | 8.28 | 8.20 | 8.31 |
| r2noise+band=1 | 6.03 | 5.42 | 8.34 | 8.62 | 8.81 | 8.84 |
| r2stamps+band=1 | 6.34 | 5.84 | 7.96 | 7.62 | 8.65 | 8.78 |
