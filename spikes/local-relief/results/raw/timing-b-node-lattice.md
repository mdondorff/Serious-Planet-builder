timing round 0 main: 10.29 ms 1T, 1.194 ms 20T, bit-equal true
timing round 0 noise: 11.22 ms 1T, 1.904 ms 20T, bit-equal true
timing round 0 noise+node_gradient=0: 14.62 ms 1T, 1.892 ms 20T, bit-equal true
timing round 0 noise+centre_drivers=2: 13.01 ms 1T, 1.717 ms 20T, bit-equal true
timing round 0 stamps: 57.78 ms 1T, 10.650 ms 20T, bit-equal true
timing round 0 sub12: 46.24 ms 1T, 2.538 ms 20T, bit-equal true
timing round 1 main: 6.94 ms 1T, 1.153 ms 20T, bit-equal true
timing round 1 noise: 10.77 ms 1T, 1.735 ms 20T, bit-equal true
timing round 1 noise+node_gradient=0: 10.10 ms 1T, 1.986 ms 20T, bit-equal true
timing round 1 noise+centre_drivers=2: 10.89 ms 1T, 2.045 ms 20T, bit-equal true
timing round 1 stamps: 20.53 ms 1T, 4.680 ms 20T, bit-equal true
timing round 1 sub12: 17.54 ms 1T, 2.604 ms 20T, bit-equal true
timing round 2 main: 7.42 ms 1T, 1.190 ms 20T, bit-equal true
timing round 2 noise: 10.49 ms 1T, 1.729 ms 20T, bit-equal true
timing round 2 noise+node_gradient=0: 9.71 ms 1T, 1.579 ms 20T, bit-equal true
timing round 2 noise+centre_drivers=2: 8.57 ms 1T, 1.420 ms 20T, bit-equal true
timing round 2 stamps: 10.25 ms 1T, 3.319 ms 20T, bit-equal true
timing round 2 sub12: 14.16 ms 1T, 3.307 ms 20T, bit-equal true
270 tiles (levels 12-17, 3x3 around each of 5 places), 32 cells; ms a tile
| variant | 1 thread | 20 threads (wall / tile) | vs main 1T | vs main 20T | tiles bit-equal on 1 and N threads |
|---|---|---|---|---|---|
| main | 6.94 | 1.153 | +0 % | +0 % | yes |
| noise | 10.49 | 1.729 | +51 % | +50 % | yes |
| noise+node_gradient=0 | 9.71 | 1.579 | +40 % | +37 % | yes |
| noise+centre_drivers=2 | 8.57 | 1.420 | +23 % | +23 % | yes |
| stamps | 10.25 | 3.319 | +48 % | +188 % | yes |
| sub12 | 14.16 | 2.538 | +104 % | +120 % | yes |
