## r2e2 against main
| region | window | in the halo: samples / differing | beyond: differing, p50 / max change (m) | determinism, batch = single, bounds | ms per 1000 samples (1 thread) main / row | seam gap max main / row (m) |
|---|---|---|---|---|---|---|
| alpine | centre | 0 / 0 | 4096 of 4096: 1.501 / 29.77 | yes | 94.43 / 74.81 | 7.62e-03 / 7.69e-03 |
| alpine | lake | 2248 / 0 | 1664 of 1848: 0.241 / 2.81 | yes | 46.89 / 86.78 | 7.62e-03 / 7.69e-03 |
| alpine | sea | 916 / 0 | 2461 of 3180: 0.173 / 12.05 | yes | 33.94 / 103.03 | 7.62e-03 / 7.69e-03 |
| hills | centre | 0 / 0 | 4096 of 4096: 0.087 / 1.26 | yes | 13.39 / 106.46 | 1.08e-03 / 8.73e-04 |
| hills | lake | 2068 / 0 | 1820 of 2028: 0.360 / 5.46 | yes | 15.44 / 51.48 | 1.08e-03 / 8.73e-04 |
| piedmont | centre | 0 / 0 | 4096 of 4096: 0.768 / 10.56 | yes | 6.20 / 44.96 | 7.30e-03 / 6.87e-03 |
| piedmont | lake | 1412 / 0 | 2527 of 2684: 0.531 / 10.12 | yes | 4.13 / 39.56 | 7.30e-03 / 6.87e-03 |
| coast | centre | 1352 / 0 | 2277 of 2744: 0.017 / 0.19 | yes | 12.61 / 42.22 | 2.29e-04 / 2.29e-04 |
| coast | lake | 2440 / 0 | 1440 of 1656: 0.056 / 1.28 | yes | 6.82 / 23.91 | 2.29e-04 / 2.29e-04 |
| coast | sea | 4096 / 0 | 0 of 0: 0.000 / 0.00 | yes | 4.06 / 10.98 | 2.29e-04 / 2.29e-04 |
| region | 10 km relief p50 row / main | 2 km relief p50 row / main |
|---|---|---|
| alpine | 0.999 (gate 0.90-1.10) | 1.000 (gate 0.80-1.15) |
| hills | 0.998 (gate 0.90-1.10) | 1.002 (gate 0.80-1.15) |
| piedmont | 0.998 (gate 0.90-1.10) | 1.004 (gate 0.80-1.15) |
| coast | 0.997 (gate 0.90-1.10) | 0.995 (gate 0.80-1.15) |

## r2e2c against main
| region | window | in the halo: samples / differing | beyond: differing, p50 / max change (m) | determinism, batch = single, bounds | ms per 1000 samples (1 thread) main / row | seam gap max main / row (m) |
|---|---|---|---|---|---|---|
| alpine | centre | 0 / 0 | 4096 of 4096: 1.547 / 29.69 | yes | 94.43 / 213.68 | 7.62e-03 / 7.67e-03 |
| alpine | lake | 2248 / 0 | 1664 of 1848: 0.260 / 2.81 | yes | 46.89 / 79.11 | 7.62e-03 / 7.67e-03 |
| alpine | sea | 916 / 0 | 2461 of 3180: 0.173 / 12.05 | yes | 33.94 / 78.34 | 7.62e-03 / 7.67e-03 |
| hills | centre | 0 / 0 | 4096 of 4096: 0.087 / 1.26 | yes | 13.39 / 101.32 | 1.08e-03 / 8.73e-04 |
| hills | lake | 2068 / 0 | 1820 of 2028: 0.360 / 5.46 | yes | 15.44 / 62.49 | 1.08e-03 / 8.73e-04 |
| piedmont | centre | 0 / 0 | 4096 of 4096: 0.768 / 10.56 | yes | 6.20 / 55.51 | 7.30e-03 / 6.87e-03 |
| piedmont | lake | 1412 / 0 | 2527 of 2684: 0.531 / 10.12 | yes | 4.13 / 36.86 | 7.30e-03 / 6.87e-03 |
| coast | centre | 1352 / 0 | 2277 of 2744: 0.017 / 0.19 | yes | 12.61 / 125.05 | 2.29e-04 / 2.29e-04 |
| coast | lake | 2440 / 0 | 1440 of 1656: 0.056 / 1.28 | yes | 6.82 / 61.72 | 2.29e-04 / 2.29e-04 |
| coast | sea | 4096 / 0 | 0 of 0: 0.000 / 0.00 | yes | 4.06 / 19.10 | 2.29e-04 / 2.29e-04 |
| region | 10 km relief p50 row / main | 2 km relief p50 row / main |
|---|---|---|
| alpine | 0.999 (gate 0.90-1.10) | 1.000 (gate 0.80-1.15) |
| hills | 0.998 (gate 0.90-1.10) | 1.002 (gate 0.80-1.15) |
| piedmont | 0.998 (gate 0.90-1.10) | 1.004 (gate 0.80-1.15) |
| coast | 0.997 (gate 0.90-1.10) | 0.995 (gate 0.80-1.15) |

