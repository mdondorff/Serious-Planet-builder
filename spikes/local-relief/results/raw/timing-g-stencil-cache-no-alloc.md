270 tiles (levels 12-17, 3x3 around each of 5 places), 32 cells; ms a tile

| variant | 1 thread | 20 threads (wall / tile) | vs main 1T | vs main 20T | tiles bit-equal on 1 and N threads |
|---|---|---|---|---|---|
| main | 6.00 | 1.105 | +0 % | +0 % | yes |
| noise | 8.64 | 1.738 | +44 % | +57 % | yes |
| stamps | 8.84 | 1.915 | +47 % | +73 % | yes |
| sub12 | 10.39 | 1.882 | +73 % | +70 % | yes |

One thread, ms a tile by level (least of the rounds):

| variant | 12 | 13 | 14 | 15 | 16 | 17 |
|---|---|---|---|---|---|---|
| main | 7.43 | 5.57 | 5.61 | 5.69 | 5.56 | 5.73 |
| noise | 12.27 | 7.95 | 7.65 | 7.64 | 7.92 | 8.04 |
| stamps | 15.44 | 7.69 | 7.51 | 7.33 | 7.30 | 7.67 |
| sub12 | 14.67 | 8.34 | 8.22 | 8.26 | 8.49 | 8.63 |
