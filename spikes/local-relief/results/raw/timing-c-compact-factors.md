timing round 0 main: 11.41 ms 1T, 1.172 ms 20T, bit-equal true
timing round 0 noise: 11.42 ms 1T, 1.933 ms 20T, bit-equal true
timing round 0 stamps: 11.13 ms 1T, 2.065 ms 20T, bit-equal true
timing round 0 sub12: 11.08 ms 1T, 2.126 ms 20T, bit-equal true
timing round 1 main: 6.09 ms 1T, 1.186 ms 20T, bit-equal true
timing round 1 noise: 10.14 ms 1T, 1.956 ms 20T, bit-equal true
timing round 1 stamps: 11.14 ms 1T, 2.221 ms 20T, bit-equal true
timing round 1 sub12: 12.31 ms 1T, 2.167 ms 20T, bit-equal true
timing round 2 main: 6.58 ms 1T, 1.251 ms 20T, bit-equal true
timing round 2 noise: 11.70 ms 1T, 2.481 ms 20T, bit-equal true
timing round 2 stamps: 13.58 ms 1T, 2.747 ms 20T, bit-equal true
timing round 2 sub12: 13.67 ms 1T, 2.559 ms 20T, bit-equal true
270 tiles (levels 12-17, 3x3 around each of 5 places), 32 cells; ms a tile
| variant | 1 thread | 20 threads (wall / tile) | vs main 1T | vs main 20T | tiles bit-equal on 1 and N threads |
|---|---|---|---|---|---|
| main | 6.09 | 1.172 | +0 % | +0 % | yes |
| noise | 10.14 | 1.933 | +67 % | +65 % | yes |
| stamps | 11.13 | 2.065 | +83 % | +76 % | yes |
| sub12 | 11.08 | 2.126 | +82 % | +81 % | yes |
