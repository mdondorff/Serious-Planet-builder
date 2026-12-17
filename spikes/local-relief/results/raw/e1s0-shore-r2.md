400000 random points a region. Lake zone: a bowl cell within 2 cells (reach weight > 0, the nearest bowl's lake). rim: lake-zone points with h_pre at or above the level; bind: the net acted (h_pre >= level, the faded ground under it; for the round-1 guard: the guard acted); lift: in a bowl cell, h_pre under the level and the drawn ground above it. Coast: h_pre 0 to 20 m above the sea; flat coast: 0.05 to 2 m. cross: the drawn ground and h_pre on different sides of the sea. faded land: land points (h_pre > sea) with fade < 0.5. steep rim: rim points with the pre-relief slope over 20 deg. A/Anom: the most negative relief over the nominal amplitude.

| variant | region | lake zone | rim | rim binds (steep) | worst rim cut m | bowl pts | lifts | coast | flat coast | coast binds (flat) | worst coast cut m | cross | faded land % | max -rel/A_nom | max -rel/A_bnd |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+relief_scale=0 | alpine | 561 | 204 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+relief_scale=0 | hills | 52386 | 30212 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+relief_scale=0 | piedmont | 11615 | 8397 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+relief_scale=0 | coast | 16788 | 10561 | 0 (0; 0 reach<1) | 0.00 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=2 | alpine | 561 | 204 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.1 | 3.62 | 1.31 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=2 | hills | 52386 | 30212 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=2 | piedmont | 11615 | 8397 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=2 | coast | 16788 | 10561 | 2 (0; 2 reach<1) | 0.08 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 6.5 | 3.50 | 1.27 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | alpine | 561 | 204 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.0 | 3.62 | 1.31 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | hills | 52386 | 30212 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | piedmont | 11615 | 8397 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | coast | 16788 | 10561 | 3 (0; 3 reach<1) | 0.09 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 4.2 | 3.50 | 1.27 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | alpine | 561 | 204 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.0 | 3.62 | 1.31 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | hills | 52386 | 30212 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | piedmont | 11615 | 8397 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | coast | 16788 | 10561 | 2 (0; 2 reach<1) | 0.08 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 4.6 | 3.50 | 1.27 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1+slope_read=1 | alpine | 561 | 204 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.0 | 3.62 | 1.31 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1+slope_read=1 | hills | 52386 | 30212 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1+slope_read=1 | piedmont | 11615 | 8397 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1+slope_read=1 | coast | 16788 | 10561 | 2 (0; 2 reach<1) | 0.08 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 4.6 | 3.50 | 1.27 |
| r2stamps+pin=0+shore=1+wet_pre=1+shore_band_m=4 | alpine | 561 | 204 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.1 | 3.83 | 1.70 |
| r2stamps+pin=0+shore=1+wet_pre=1+shore_band_m=4 | hills | 52386 | 30212 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.7 | 4.24 | 1.53 |
| r2stamps+pin=0+shore=1+wet_pre=1+shore_band_m=4 | piedmont | 11615 | 8397 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 4.02 | 1.50 |
| r2stamps+pin=0+shore=1+wet_pre=1+shore_band_m=4 | coast | 16788 | 10561 | 3 (0; 3 reach<1) | 0.14 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 10.2 | 4.02 | 1.45 |


Wet test: the halo weight (GEN-205) at coast points (h_pre within -5..30 m of the sea, and lake-zone points) against the first variant's.

| variant | region | points | weight differs | max |dw| |
|---|---|---|---|---|
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=2 | alpine | 7264 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=2 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=2 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=2 | coast | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | alpine | 7264 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=1 | coast | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | alpine | 7264 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | coast | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1+slope_read=1 | alpine | 7264 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1+slope_read=1 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1+slope_read=1 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1+slope_read=1 | coast | 20000 | 0 | 0.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+shore_band_m=4 | alpine | 7264 | 0 | 0.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+shore_band_m=4 | hills | 20000 | 0 | 0.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+shore_band_m=4 | piedmont | 11622 | 0 | 0.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+shore_band_m=4 | coast | 20000 | 0 | 0.000 |
