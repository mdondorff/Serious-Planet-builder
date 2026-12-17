400000 random points a region. Lake zone: a bowl cell within 2 cells (reach weight > 0, the nearest bowl's lake). rim: lake-zone points with h_pre at or above the level; bind: the net acted (h_pre >= level, the faded ground under it; for the round-1 guard: the guard acted); lift: in a bowl cell, h_pre under the level and the drawn ground above it. Coast: h_pre 0 to 20 m above the sea; flat coast: 0.05 to 2 m. cross: the drawn ground and h_pre on different sides of the sea. faded land: land points (h_pre > sea) with fade < 0.5. steep rim: rim points with the pre-relief slope over 20 deg. A/Anom: the most negative relief over the nominal amplitude.

| variant | region | lake zone | rim | rim binds (steep) | worst rim cut m | bowl pts | lifts | coast | flat coast | coast binds (flat) | worst coast cut m | cross | faded land % | max -rel/A_nom | max -rel/A_bnd | max -rel/A_neg / rel/A_pos (over) | reach edge pts / step > 5 cm / worst step m | h_pre vs B+L sea flips | relief share coast / flat coast |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+relief_scale=0 | alpine | 561 | 204 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 | 0.000 / 0.000 (0) | 2 / 0 / 0.00 | 1644 | 0.973 / 0.883 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+relief_scale=0 | hills | 52386 | 30212 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 | 0.000 / 0.000 (0) | 151 / 0 / 0.00 | 0 | 1.000 / 1.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+relief_scale=0 | piedmont | 11615 | 8397 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 | 0.000 / 0.000 (0) | 47 / 0 / 0.00 | 0 | 1.000 / 1.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+relief_scale=0 | coast | 16788 | 10561 | 0 (0; 0 reach<1) | 0.00 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 | 0.000 / 0.000 (0) | 114 / 0 / 0.00 | 70718 | 0.841 / 0.625 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | alpine | 561 | 204 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.0 | 3.62 | 1.31 | 0.684 / 0.745 (0) | 2 / 0 / 0.00 | 1644 | 0.973 / 0.883 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | hills | 52386 | 30212 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 | 0.672 / 0.761 (0) | 151 / 1 / 0.16 | 0 | 1.000 / 1.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | piedmont | 11615 | 8397 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 | 0.690 / 0.694 (0) | 47 / 2 / 0.12 | 0 | 1.000 / 1.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | coast | 16788 | 10561 | 2 (0; 2 reach<1) | 0.08 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 4.6 | 3.50 | 1.27 | 0.708 / 0.737 (0) | 114 / 8 / 0.38 | 70718 | 0.841 / 0.625 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | alpine | 561 | 204 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.0 | 3.62 | 1.31 | 0.684 / 0.745 (0) | 2 / 0 / 0.00 | 1644 | 0.973 / 0.883 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | hills | 52386 | 30212 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 | 0.672 / 0.761 (0) | 151 / 1 / 0.30 | 0 | 1.000 / 1.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | piedmont | 11615 | 8397 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 | 0.690 / 0.694 (0) | 47 / 2 / 0.14 | 0 | 1.000 / 1.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | coast | 16788 | 10561 | 2 (0; 2 reach<1) | 0.08 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 5.3 | 3.50 | 1.27 | 0.708 / 0.737 (0) | 114 / 12 / 0.50 | 70718 | 0.841 / 0.625 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=1 | alpine | 561 | 204 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.0 | 3.62 | 1.31 | 0.684 / 0.745 (0) | 2 / 0 / 0.00 | 1644 | 0.973 / 0.883 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=1 | hills | 52386 | 30212 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 | 0.672 / 0.761 (0) | 151 / 1 / 0.30 | 0 | 1.000 / 1.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=1 | piedmont | 11615 | 8397 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 | 0.690 / 0.694 (0) | 47 / 2 / 0.14 | 0 | 1.000 / 1.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=1 | coast | 16788 | 10561 | 0 (0; 0 reach<1) | 0.00 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 5.3 | 3.50 | 1.27 | 0.708 / 0.737 (0) | 114 / 12 / 0.50 | 70718 | 0.841 / 0.625 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | alpine | 572 | 215 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.0 | 3.62 | 1.31 | 0.684 / 0.745 (0) | 2 / 0 / 0.00 | 1644 | 0.973 / 0.883 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | hills | 53910 | 31736 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 | 0.672 / 0.761 (0) | 151 / 1 / 0.30 | 0 | 1.000 / 1.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | piedmont | 12035 | 8817 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 | 0.690 / 0.694 (0) | 47 / 2 / 0.14 | 0 | 1.000 / 1.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | coast | 17801 | 11535 | 1 (0; 1 reach<1) | 0.04 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 5.3 | 3.50 | 1.27 | 0.708 / 0.737 (0) | 114 / 12 / 0.50 | 70718 | 0.841 / 0.625 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | alpine | 561 | 204 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.1 | 3.97 | 1.58 | 0.632 / 0.615 (0) | 2 / 0 / 0.00 | 1644 | 0.973 / 0.883 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | hills | 52386 | 30212 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.7 | 4.28 | 1.55 | 0.681 / 0.643 (0) | 151 / 2 / 0.33 | 0 | 1.000 / 1.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | piedmont | 11615 | 8397 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 4.16 | 1.51 | 0.662 / 0.665 (0) | 47 / 2 / 0.47 | 0 | 1.000 / 1.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | coast | 16788 | 10561 | 3 (0; 3 reach<1) | 0.41 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 5.7 | 3.99 | 1.44 | 0.647 / 0.664 (0) | 114 / 18 / 0.55 | 70718 | 0.841 / 0.625 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | alpine | 572 | 215 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4380 | 387 | 0 (0) | 0.00 | 0 | 0.1 | 3.97 | 1.58 | 0.632 / 0.615 (0) | 2 / 0 / 0.00 | 1644 | 0.973 / 0.883 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | hills | 53910 | 31736 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4183 | 412 | 0 (0) | 0.00 | 0 | 5.7 | 4.28 | 1.55 | 0.681 / 0.643 (0) | 151 / 2 / 0.33 | 0 | 1.000 / 1.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | piedmont | 12035 | 8817 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2396 | 292 | 0 (0) | 0.00 | 0 | 0.8 | 4.16 | 1.51 | 0.662 / 0.665 (0) | 47 / 2 / 0.47 | 0 | 1.000 / 1.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | coast | 17801 | 11535 | 1 (0; 1 reach<1) | 0.01 | 14492 | 0 | 81345 | 13758 | 0 (0) | 0.00 | 0 | 5.8 | 3.99 | 1.44 | 0.647 / 0.664 (0) | 114 / 18 / 0.55 | 70718 | 0.841 / 0.625 |


Wet test: the halo weight (GEN-205) at coast points (h_pre within -5..30 m of the sea, and lake-zone points) against the first variant's.

| variant | region | points | weight differs | max |dw| |
|---|---|---|---|---|
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | alpine | 7264 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.5+shore_amp=1 | coast | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | alpine | 7264 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | coast | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=1 | alpine | 7264 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=1 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=1 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=1 | coast | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | alpine | 7264 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | piedmont | 11622 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | coast | 20000 | 0 | 0.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | alpine | 7264 | 0 | 0.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | hills | 20000 | 0 | 0.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | piedmont | 11622 | 0 | 0.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2 | coast | 20000 | 0 | 0.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | alpine | 7264 | 0 | 0.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | hills | 20000 | 0 | 0.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | piedmont | 11622 | 0 | 0.000 |
| r2stamps+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+shore_band_mult=1.125+shore_amp=2+lake_reach=2 | coast | 20000 | 0 | 0.000 |
