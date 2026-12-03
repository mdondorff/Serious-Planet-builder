## e2 against main
| region | window | in the halo: samples / differing | beyond: differing, p50 / max change (m) | determinism, batch = single, bounds | ms per 1000 samples (1 thread) main / row | seam gap max main / row (m) |
|---|---|---|---|---|---|---|
| alpine | centre | 0 / 0 | 4096 of 4096: 0.829 / 17.43 | yes | 94.43 / 52.62 | 7.62e-03 / 8.33e-03 |
| alpine | lake | 2248 / 0 | 1664 of 1848: 0.093 / 1.05 | yes | 46.89 / 25.11 | 7.62e-03 / 8.33e-03 |
| alpine | sea | 916 / 0 | 2461 of 3180: 0.101 / 3.77 | yes | 33.94 / 29.11 | 7.62e-03 / 8.33e-03 |
| hills | centre | 0 / 0 | 4096 of 4096: 0.056 / 0.97 | yes | 13.39 / 55.58 | 1.08e-03 / 1.02e-03 |
| hills | lake | 2068 / 0 | 1820 of 2028: 0.157 / 1.65 | yes | 15.44 / 32.98 | 1.08e-03 / 1.02e-03 |
| piedmont | centre | 0 / 0 | 4096 of 4096: 0.369 / 4.72 | yes | 6.20 / 99.67 | 7.30e-03 / 8.10e-03 |
| piedmont | lake | 1412 / 0 | 2527 of 2684: 0.300 / 4.55 | yes | 4.13 / 66.36 | 7.30e-03 / 8.10e-03 |
| coast | centre | 1352 / 0 | 2277 of 2744: 0.011 / 0.14 | yes | 12.61 / 226.76 | 2.29e-04 / 2.29e-04 |
| coast | lake | 2440 / 0 | 1440 of 1656: 0.040 / 0.86 | yes | 6.82 / 88.79 | 2.29e-04 / 2.29e-04 |
| coast | sea | 4096 / 0 | 0 of 0: 0.000 / 0.00 | yes | 4.06 / 37.31 | 2.29e-04 / 2.29e-04 |
| region | 10 km relief p50 row / main | 2 km relief p50 row / main |
|---|---|---|
| alpine | 1.000 (gate 0.90-1.10) | 1.001 (gate 0.80-1.15) |
| hills | 0.998 (gate 0.90-1.10) | 1.002 (gate 0.80-1.15) |
| piedmont | 0.996 (gate 0.90-1.10) | 1.000 (gate 0.80-1.15) |
| coast | 0.995 (gate 0.90-1.10) | 0.998 (gate 0.80-1.15) |

## e2c against main
| region | window | in the halo: samples / differing | beyond: differing, p50 / max change (m) | determinism, batch = single, bounds | ms per 1000 samples (1 thread) main / row | seam gap max main / row (m) |
|---|---|---|---|---|---|---|
| alpine | centre | 0 / 0 | 4096 of 4096: 0.914 / 17.47 | yes | 94.43 / 166.04 | 7.62e-03 / 7.84e-03 |
| alpine | lake | 2248 / 0 | 1664 of 1848: 0.110 / 1.49 | yes | 46.89 / 91.76 | 7.62e-03 / 7.84e-03 |
| alpine | sea | 916 / 0 | 2461 of 3180: 0.101 / 3.77 | yes | 33.94 / 130.96 | 7.62e-03 / 7.84e-03 |
| hills | centre | 0 / 0 | 4096 of 4096: 0.056 / 0.97 | yes | 13.39 / 29.18 | 1.08e-03 / 1.02e-03 |
| hills | lake | 2068 / 0 | 1820 of 2028: 0.157 / 1.65 | yes | 15.44 / 19.34 | 1.08e-03 / 1.02e-03 |
| piedmont | centre | 0 / 0 | 4096 of 4096: 0.369 / 4.72 | yes | 6.20 / 32.25 | 7.30e-03 / 8.10e-03 |
| piedmont | lake | 1412 / 0 | 2527 of 2684: 0.300 / 4.55 | yes | 4.13 / 23.48 | 7.30e-03 / 8.10e-03 |
| coast | centre | 1352 / 0 | 2277 of 2744: 0.011 / 0.14 | yes | 12.61 / 260.64 | 2.29e-04 / 2.29e-04 |
| coast | lake | 2440 / 0 | 1440 of 1656: 0.040 / 0.86 | yes | 6.82 / 149.01 | 2.29e-04 / 2.29e-04 |
| coast | sea | 4096 / 0 | 0 of 0: 0.000 / 0.00 | yes | 4.06 / 58.97 | 2.29e-04 / 2.29e-04 |
| region | 10 km relief p50 row / main | 2 km relief p50 row / main |
|---|---|---|
| alpine | 1.000 (gate 0.90-1.10) | 1.001 (gate 0.80-1.15) |
| hills | 0.998 (gate 0.90-1.10) | 1.002 (gate 0.80-1.15) |
| piedmont | 0.996 (gate 0.90-1.10) | 1.000 (gate 0.80-1.15) |
| coast | 0.995 (gate 0.90-1.10) | 0.998 (gate 0.80-1.15) |

