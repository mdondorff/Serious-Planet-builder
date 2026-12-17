270 tiles (levels 12-17, 3x3 around each of 5 places), 32 cells; ms a tile

| variant | 1 thread | 20 threads (wall / tile) | vs main 1T | vs main 20T | tiles bit-equal on 1 and N threads |
|---|---|---|---|---|---|
| main | 5.93 | 1.102 | +0 % | +0 % | yes |
| noise+pin_kernel=0.35 | 8.57 | 1.772 | +45 % | +61 % | yes |
| stamps+pin_kernel=0.35 | 8.96 | 1.921 | +51 % | +74 % | yes |
| sub12+pin_kernel=0.35 | 9.07 | 1.875 | +53 % | +70 % | yes |
