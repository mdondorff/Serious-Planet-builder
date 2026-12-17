400000 random points a region. Lake zone: a bowl cell within 2 cells (reach weight > 0, the nearest bowl's lake). rim: lake-zone points with h_pre at or above the level; bind: the net acted (h_pre >= level, the faded ground under it; for the round-1 guard: the guard acted); lift: in a bowl cell, h_pre under the level and the drawn ground above it. Coast: h_pre 0 to 20 m above the sea; flat coast: 0.05 to 2 m. cross: the drawn ground and h_pre on different sides of the sea. faded land: land points (h_pre > sea) with fade < 0.5. steep rim: rim points with the pre-relief slope over 20 deg. A/Anom: the most negative relief over the nominal amplitude.

| variant | region | lake zone | rim | rim binds (steep) | worst rim cut m | bowl pts | lifts | coast | flat coast | coast binds (flat) | worst coast cut m | cross | faded land % | max -rel/A_nom | max -rel/A_bnd |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| r2noise+pin=0+shore=1+relief_scale=0 | alpine | 561 | 204 | 0 (0) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 |
| r2noise+pin=0+shore=1+relief_scale=0 | hills | 52386 | 30212 | 0 (0) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 |
| r2noise+pin=0+shore=1+relief_scale=0 | piedmont | 11615 | 8397 | 0 (0) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 |
| r2noise+pin=0+shore=1+relief_scale=0 | coast | 16788 | 10561 | 0 (0) | 0.00 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 |
| r2noise+pin=0 | alpine | 561 | 312 | 110 (0) | 24.48 | 525 | 1 | 6025 | 1248 | 1656 (999) | 33.42 | 1360 | 0.0 | 0.00 | 0.00 |
| r2noise+pin=0 | hills | 52386 | 30212 | 53 (2) | 0.75 | 49245 | 74 | 4183 | 412 | 41 (36) | 0.48 | 8 | 0.0 | 0.00 | 0.00 |
| r2noise+pin=0 | piedmont | 11615 | 8397 | 4 (0) | 0.42 | 10652 | 16 | 2396 | 292 | 20 (16) | 0.65 | 4 | 0.0 | 0.00 | 0.00 |
| r2noise+pin=0 | coast | 16788 | 10486 | 305 (0) | 10.51 | 14492 | 436 | 149737 | 73116 | 69783 (57824) | 39.98 | 69835 | 0.0 | 0.00 | 0.00 |
| r2noise+pin=0+shore=1+shore_band_m=1 | alpine | 561 | 204 | 0 (0) | 0.00 | 525 | 0 | 4381 | 387 | 0 (0) | 0.00 | 0 | 0.0 | 3.62 | 1.31 |
| r2noise+pin=0+shore=1+shore_band_m=1 | hills | 52386 | 30212 | 4 (1) | 0.27 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 |
| r2noise+pin=0+shore=1+shore_band_m=1 | piedmont | 11615 | 8397 | 0 (0) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 |
| r2noise+pin=0+shore=1+shore_band_m=1 | coast | 16788 | 10561 | 3 (0) | 0.09 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 4.7 | 3.50 | 1.27 |
| r2noise+pin=0+shore=1+shore_band_m=2 | alpine | 561 | 204 | 0 (0) | 0.00 | 525 | 0 | 4381 | 387 | 0 (0) | 0.00 | 0 | 0.1 | 3.62 | 1.31 |
| r2noise+pin=0+shore=1+shore_band_m=2 | hills | 52386 | 30212 | 0 (0) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 |
| r2noise+pin=0+shore=1+shore_band_m=2 | piedmont | 11615 | 8397 | 0 (0) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 |
| r2noise+pin=0+shore=1+shore_band_m=2 | coast | 16788 | 10561 | 2 (0) | 0.08 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 6.5 | 3.50 | 1.27 |
| r2noise+pin=0+shore=1+shore_band_m=4 | alpine | 561 | 204 | 0 (0) | 0.00 | 525 | 0 | 4381 | 387 | 0 (0) | 0.00 | 0 | 0.1 | 3.62 | 1.31 |
| r2noise+pin=0+shore=1+shore_band_m=4 | hills | 52386 | 30212 | 0 (0) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.7 | 3.56 | 1.29 |
| r2noise+pin=0+shore=1+shore_band_m=4 | piedmont | 11615 | 8397 | 0 (0) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 |
| r2noise+pin=0+shore=1+shore_band_m=4 | coast | 16788 | 10561 | 1 (0) | 0.07 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 10.2 | 3.50 | 1.27 |
| r2noise+pin=0+shore=1+shore_band_m=8 | alpine | 561 | 204 | 0 (0) | 0.00 | 525 | 0 | 4381 | 387 | 0 (0) | 0.00 | 0 | 0.2 | 3.62 | 1.31 |
| r2noise+pin=0+shore=1+shore_band_m=8 | hills | 52386 | 30212 | 0 (0) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.9 | 3.56 | 1.29 |
| r2noise+pin=0+shore=1+shore_band_m=8 | piedmont | 11615 | 8397 | 0 (0) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.9 | 3.65 | 1.32 |
| r2noise+pin=0+shore=1+shore_band_m=8 | coast | 16788 | 10561 | 0 (0) | 0.00 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 17.3 | 3.50 | 1.27 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125 | alpine | 561 | 204 | 0 (0) | 0.00 | 525 | 0 | 4381 | 387 | 1 (1) | 0.08 | 0 | 0.0 | 3.62 | 1.31 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125 | hills | 52386 | 30212 | 17 (1) | 0.27 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125 | piedmont | 11615 | 8397 | 2 (0) | 0.10 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125 | coast | 16788 | 10561 | 32 (0) | 0.36 | 14492 | 0 | 81345 | 13758 | 51 (51) | 0.29 | 0 | 3.8 | 3.50 | 1.27 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=2 | alpine | 561 | 204 | 0 (0) | 0.00 | 525 | 0 | 4381 | 387 | 0 (0) | 0.00 | 0 | 0.0 | 3.62 | 1.31 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=2 | hills | 52386 | 30212 | 5 (1) | 0.22 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=2 | piedmont | 11615 | 8397 | 0 (0) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=2 | coast | 16788 | 10561 | 14 (0) | 0.23 | 14492 | 0 | 81345 | 13758 | 22 (22) | 0.13 | 0 | 3.9 | 3.50 | 1.27 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | alpine | 561 | 204 | 0 (0) | 0.00 | 525 | 0 | 4381 | 387 | 0 (0) | 0.00 | 0 | 0.0 | 3.62 | 1.31 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | hills | 52386 | 30212 | 0 (0) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | piedmont | 11615 | 8397 | 0 (0) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | coast | 16788 | 10561 | 3 (0) | 0.09 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 4.2 | 3.50 | 1.27 |


Wet test: the halo weight (GEN-205) at coast points (h_pre within -5..30 m of the sea, and lake-zone points) against the first variant's.

| variant | region | points | weight differs | max |dw| |
|---|---|---|---|---|
| r2noise+pin=0 | alpine | 7264 | 448 | 0.990 |
| r2noise+pin=0 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0 | coast | 20000 | 936 | 1.000 |
| r2noise+pin=0+shore=1+shore_band_m=1 | alpine | 7264 | 448 | 0.990 |
| r2noise+pin=0+shore=1+shore_band_m=1 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=1 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=1 | coast | 20000 | 927 | 1.000 |
| r2noise+pin=0+shore=1+shore_band_m=2 | alpine | 7264 | 448 | 0.990 |
| r2noise+pin=0+shore=1+shore_band_m=2 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=2 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=2 | coast | 20000 | 922 | 1.000 |
| r2noise+pin=0+shore=1+shore_band_m=4 | alpine | 7264 | 448 | 0.990 |
| r2noise+pin=0+shore=1+shore_band_m=4 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=4 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=4 | coast | 20000 | 696 | 1.000 |
| r2noise+pin=0+shore=1+shore_band_m=8 | alpine | 7264 | 441 | 0.990 |
| r2noise+pin=0+shore=1+shore_band_m=8 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=8 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=8 | coast | 20000 | 267 | 1.000 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125 | alpine | 7264 | 448 | 0.990 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125 | coast | 20000 | 933 | 1.000 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=2 | alpine | 7264 | 448 | 0.990 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=2 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=2 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=2 | coast | 20000 | 932 | 1.000 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | alpine | 7264 | 448 | 0.990 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | coast | 20000 | 927 | 1.000 |
