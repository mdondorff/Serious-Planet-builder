270 tiles (levels 12-17, 3x3 around each of 5 places), 32 cells; ms a tile

| variant | 1 thread | 20 threads (wall / tile) | vs main 1T | vs main 20T | tiles bit-equal on 1 and N threads |
|---|---|---|---|---|---|
| main | 5.98 | 1.147 | +0 % | +0 % | yes |
| r2noise | 8.67 | 1.705 | +45 % | +49 % | yes |
| r2noise+node_jitter=0 | 8.17 | 1.603 | +37 % | +40 % | yes |
| r2stamps | 9.10 | 1.924 | +52 % | +68 % | yes |
| r2noise+band=1 | 7.22 | 1.429 | +21 % | +25 % | yes |
| r2noise+node_jitter=0+band=1 | 6.95 | 1.383 | +16 % | +21 % | yes |
| r2stamps+band=1 | 6.91 | 1.369 | +16 % | +19 % | yes |
| r2stamps+node_jitter=0+band=1 | 6.58 | 1.351 | +10 % | +18 % | yes |

One thread, ms a tile by level (least of the rounds):

| variant | 12 | 13 | 14 | 15 | 16 | 17 |
|---|---|---|---|---|---|---|
| main | 7.63 | 5.63 | 5.65 | 5.54 | 5.60 | 5.72 |
| r2noise | 10.64 | 8.43 | 8.37 | 8.17 | 8.12 | 8.27 |
| r2noise+node_jitter=0 | 10.26 | 8.36 | 7.54 | 7.45 | 7.52 | 7.82 |
| r2stamps | 14.84 | 8.21 | 8.05 | 7.75 | 7.74 | 7.91 |
| r2noise+band=1 | 5.99 | 5.75 | 7.97 | 7.68 | 7.86 | 8.09 |
| r2noise+node_jitter=0+band=1 | 5.89 | 5.59 | 7.58 | 7.43 | 7.46 | 7.74 |
| r2stamps+band=1 | 6.12 | 5.78 | 7.17 | 6.69 | 7.76 | 7.93 |
| r2stamps+node_jitter=0+band=1 | 6.22 | 5.45 | 6.43 | 6.35 | 7.40 | 7.63 |
