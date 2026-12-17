400000 random points a region. Lake zone: a bowl cell within 2 cells (reach weight > 0, the nearest bowl's lake). rim: lake-zone points with h_pre at or above the level; bind: the net acted (h_pre >= level, the faded ground under it; for the round-1 guard: the guard acted); lift: in a bowl cell, h_pre under the level and the drawn ground above it. Coast: h_pre 0 to 20 m above the sea; flat coast: 0.05 to 2 m. cross: the drawn ground and h_pre on different sides of the sea. faded land: land points (h_pre > sea) with fade < 0.5. steep rim: rim points with the pre-relief slope over 20 deg. A/Anom: the most negative relief over the nominal amplitude.

| variant | region | lake zone | rim | rim binds (steep) | worst rim cut m | bowl pts | lifts | coast | flat coast | coast binds (flat) | worst coast cut m | cross | faded land % | max -rel/A_nom | max -rel/A_bnd | max -rel/A_neg / rel/A_pos (over) | reach edge pts / step > 5 cm / worst step m | h_pre vs B+L sea flips | relief share coast / flat coast |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+lake_reach=2+split_pre=1+split_m=2.5+relief_scale=0 | alpine | 572 | 244 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4851 | 263 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 | 0.000 / 0.000 (0) | 2 / 0 / 0.00 | 1173 | 0.990 / 0.851 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+lake_reach=2+split_pre=1+split_m=2.5+relief_scale=0 | hills | 53910 | 31736 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4115 | 355 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 | 0.000 / 0.000 (0) | 151 / 0 / 0.00 | 70 | 0.952 / 0.472 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+lake_reach=2+split_pre=1+split_m=2.5+relief_scale=0 | piedmont | 12035 | 8817 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2339 | 238 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 | 0.000 / 0.000 (0) | 47 / 0 / 0.00 | 63 | 0.945 / 0.499 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+lake_reach=2+split_pre=1+split_m=2.5+relief_scale=0 | coast | 17801 | 11805 | 0 (0; 0 reach<1) | 0.00 | 14492 | 0 | 84517 | 9462 | 0 (0) | 0.00 | 0 | 0.0 | 0.00 | 0.00 | 0.000 / 0.000 (0) | 117 / 0 / 0.00 | 67552 | 0.878 / 0.514 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+lake_reach=2+split_pre=1+split_m=2.5+shore_band_mult=1.125+shore_amp=2 | alpine | 572 | 244 | 0 (0; 0 reach<1) | 0.00 | 525 | 0 | 4851 | 263 | 0 (0) | 0.00 | 0 | 0.0 | 3.62 | 1.31 | 0.684 / 0.745 (0) | 2 / 0 / 0.00 | 1173 | 0.990 / 0.851 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+lake_reach=2+split_pre=1+split_m=2.5+shore_band_mult=1.125+shore_amp=2 | hills | 53910 | 31736 | 0 (0; 0 reach<1) | 0.00 | 49245 | 0 | 4115 | 355 | 0 (0) | 0.00 | 0 | 5.6 | 3.56 | 1.29 | 0.672 / 0.761 (0) | 151 / 1 / 0.30 | 70 | 0.952 / 0.472 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+lake_reach=2+split_pre=1+split_m=2.5+shore_band_mult=1.125+shore_amp=2 | piedmont | 12035 | 8817 | 0 (0; 0 reach<1) | 0.00 | 10652 | 0 | 2339 | 238 | 0 (0) | 0.00 | 0 | 0.8 | 3.65 | 1.32 | 0.690 / 0.694 (0) | 47 / 2 / 0.14 | 63 | 0.945 / 0.499 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+lake_reach=2+split_pre=1+split_m=2.5+shore_band_mult=1.125+shore_amp=2 | coast | 17801 | 11805 | 0 (0; 0 reach<1) | 0.00 | 14492 | 0 | 84517 | 9462 | 0 (0) | 0.00 | 0 | 3.5 | 3.50 | 1.27 | 0.708 / 0.737 (0) | 117 / 13 / 0.62 | 67552 | 0.878 / 0.514 |


Wet test: the halo weight (GEN-205) at coast points (h_pre within -5..30 m of the sea, and lake-zone points) against the first variant's.

| variant | region | points | weight differs | max |dw| |
|---|---|---|---|---|
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+lake_reach=2+split_pre=1+split_m=2.5+shore_band_mult=1.125+shore_amp=2 | alpine | 7632 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+lake_reach=2+split_pre=1+split_m=2.5+shore_band_mult=1.125+shore_amp=2 | hills | 20000 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+lake_reach=2+split_pre=1+split_m=2.5+shore_band_mult=1.125+shore_amp=2 | piedmont | 12041 | 0 | 0.000 |
| r2noise+pin=0+shore=1+wet_pre=1+slope_read=1+shore_band_m=0.5+lake_reach=2+split_pre=1+split_m=2.5+shore_band_mult=1.125+shore_amp=2 | coast | 20000 | 0 | 0.000 |
