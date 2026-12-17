270 tiles (levels 12-17, 3x3 around each of 5 places), 32 cells; ms a tile

| variant | 1 thread | 20 threads (wall / tile) | vs main 1T | vs main 20T | tiles bit-equal on 1 and N threads |
|---|---|---|---|---|---|
| main | 5.95 | 1.117 | +0 % | +0 % | yes |
| noise | 9.47 | 1.882 | +59 % | +69 % | yes |
| noise+shared_warp=1 | 9.49 | 1.813 | +60 % | +62 % | yes |

One thread, ms a tile by level (least of the rounds):

| variant | 12 | 13 | 14 | 15 | 16 | 17 |
|---|---|---|---|---|---|---|
| main | 7.59 | 5.63 | 5.46 | 5.44 | 5.58 | 5.73 |
| noise | 12.87 | 8.44 | 8.51 | 8.47 | 8.75 | 8.98 |
| noise+shared_warp=1 | 12.78 | 8.39 | 8.47 | 8.46 | 8.69 | 8.91 |
