120000 random land points a region (the detail not 0); bins: the point's phase in the layer cell, 8 x 8; modulation: highest bin RMS over lowest outside the centre bins; centre: the RMS of the bins nearest a centre over the mean; alignment: sum |g|^2 cos 4 theta over sum |g|^2 (theta the gradient's angle to the face axes; 0 isotropic, 1 all along the axes)

| variant | region | points | detail RMS m | modulation | centre / mean | alignment | 2-cell modulation |
|---|---|---|---|---|---|---|---|
| noise | alpine | 120000 | 0.44 | 1.81 | 0.42 | +0.022 | 1.86 |
| noise | hills | 120000 | 0.22 | 1.60 | 0.46 | -0.019 | 1.59 |
| noise | piedmont | 120000 | 0.38 | 1.72 | 0.45 | +0.016 | 1.69 |
| noise | coast | 120000 | 0.17 | 1.56 | 0.47 | +0.010 | 1.60 |
| noise+pin=0 | alpine | 120000 | 0.98 | 2.82 | 0.93 | +0.020 | 2.43 |
| noise+pin=0 | hills | 120000 | 0.24 | 1.17 | 0.97 | -0.020 | 1.14 |
| noise+pin=0 | piedmont | 120000 | 0.42 | 1.29 | 0.93 | +0.019 | 1.23 |
| noise+pin=0 | coast | 120000 | 8.16 | 1.12 | 1.02 | +0.007 | 1.09 |
| r2noise | alpine | 120000 | 0.62 | 1.38 | 0.57 | +0.021 | 1.58 |
| r2noise | hills | 120000 | 0.35 | 1.21 | 0.64 | -0.025 | 1.26 |
| r2noise | piedmont | 120000 | 0.50 | 1.35 | 0.62 | +0.016 | 1.40 |
| r2noise | coast | 120000 | 0.23 | 1.35 | 0.56 | +0.005 | 1.43 |
| r2noise+pin=0 | alpine | 120000 | 1.06 | 2.43 | 0.92 | +0.024 | 2.03 |
| r2noise+pin=0 | hills | 120000 | 0.36 | 1.15 | 0.97 | -0.026 | 1.11 |
| r2noise+pin=0 | piedmont | 120000 | 0.51 | 1.26 | 0.92 | +0.015 | 1.23 |
| r2noise+pin=0 | coast | 120000 | 8.16 | 1.12 | 1.02 | +0.005 | 1.09 |
| r2noise+pin=0+node_jitter=0 | alpine | 120000 | 1.06 | 2.43 | 0.92 | +0.024 | 2.03 |
| r2noise+pin=0+node_jitter=0 | hills | 120000 | 0.36 | 1.15 | 0.97 | -0.026 | 1.11 |
| r2noise+pin=0+node_jitter=0 | piedmont | 120000 | 0.51 | 1.26 | 0.92 | +0.015 | 1.23 |
| r2noise+pin=0+node_jitter=0 | coast | 120000 | 8.16 | 1.12 | 1.02 | +0.005 | 1.09 |
| r2noise+pin_kernel=0 | alpine | 120000 | 0.66 | 1.60 | 0.46 | +0.025 | 1.74 |
| r2noise+pin_kernel=0 | hills | 120000 | 0.39 | 1.41 | 0.51 | -0.027 | 1.46 |
| r2noise+pin_kernel=0 | piedmont | 120000 | 0.55 | 1.54 | 0.50 | +0.015 | 1.56 |
| r2noise+pin_kernel=0 | coast | 120000 | 0.25 | 1.40 | 0.53 | +0.005 | 1.45 |
| r2stamps | alpine | 120000 | 0.60 | 1.36 | 0.61 | -0.006 | 1.53 |
| r2stamps | hills | 120000 | 0.36 | 1.21 | 0.66 | +0.012 | 1.29 |
| r2stamps | piedmont | 120000 | 0.51 | 1.44 | 0.61 | +0.131 | 1.58 |
| r2stamps | coast | 120000 | 0.24 | 1.42 | 0.54 | +0.003 | 1.43 |
