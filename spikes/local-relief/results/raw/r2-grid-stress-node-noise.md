120000 random land points a region (the detail not 0); bins: the point's phase in the layer cell, 8 x 8; modulation: highest bin RMS over lowest outside the centre bins; centre: the RMS of the bins nearest a centre over the mean; alignment: sum |g|^2 cos 4 theta over sum |g|^2 (theta the gradient's angle to the face axes; 0 isotropic, 1 all along the axes)

| variant | region | points | detail RMS m | modulation | centre / mean | alignment | 2-cell modulation |
|---|---|---|---|---|---|---|---|
| r2noise+node_interp=0+node_jitter=0 | alpine | 120000 | 2.76 | 1.22 | 1.00 | +0.102 | 1.24 |
| r2noise+node_interp=0+node_jitter=0 | hills | 120000 | 2.69 | 1.11 | 1.03 | +0.101 | 1.20 |
| r2noise+node_interp=0+node_jitter=0 | piedmont | 120000 | 2.90 | 1.12 | 1.01 | +0.102 | 1.24 |
| r2noise+node_interp=0+node_jitter=0 | coast | 120000 | 8.34 | 1.11 | 1.02 | +0.072 | 1.09 |
| r2noise+node_jitter=0 | alpine | 120000 | 2.66 | 1.21 | 0.98 | +0.062 | 1.16 |
| r2noise+node_jitter=0 | hills | 120000 | 2.58 | 1.09 | 1.01 | +0.055 | 1.10 |
| r2noise+node_jitter=0 | piedmont | 120000 | 2.78 | 1.11 | 0.99 | +0.063 | 1.12 |
| r2noise+node_jitter=0 | coast | 120000 | 8.33 | 1.11 | 1.02 | +0.045 | 1.09 |
| r2noise | alpine | 120000 | 2.66 | 1.23 | 0.98 | +0.019 | 1.16 |
| r2noise | hills | 120000 | 2.58 | 1.08 | 1.00 | +0.023 | 1.11 |
| r2noise | piedmont | 120000 | 2.78 | 1.10 | 1.00 | +0.020 | 1.12 |
| r2noise | coast | 120000 | 8.33 | 1.11 | 1.02 | +0.018 | 1.09 |
