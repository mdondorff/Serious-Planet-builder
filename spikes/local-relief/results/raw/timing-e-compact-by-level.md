270 tiles (levels 12-17, 3x3 around each of 5 places), 32 cells; ms a tile

| variant | 1 thread | 20 threads (wall / tile) | vs main 1T | vs main 20T | tiles bit-equal on 1 and N threads |
|---|---|---|---|---|---|
| main | 5.90 | 1.093 | +0 % | +0 % | yes |
| noise | 8.91 | 1.799 | +51 % | +65 % | yes |
| stamps | 9.30 | 1.981 | +57 % | +81 % | yes |
| noise+pin_kernel=0.35 | 8.94 | 1.839 | +51 % | +68 % | yes |

One thread, ms a tile by level (least of the rounds):

| variant | 12 | 13 | 14 | 15 | 16 | 17 |
|---|---|---|---|---|---|---|
| main | 7.36 | 5.55 | 5.52 | 5.50 | 5.72 | 5.77 |
| noise | 12.55 | 8.00 | 7.98 | 8.01 | 8.25 | 8.66 |
| stamps | 16.11 | 7.81 | 7.80 | 7.81 | 7.84 | 8.12 |
| noise+pin_kernel=0.35 | 11.30 | 8.55 | 8.18 | 8.06 | 8.37 | 8.67 |
