120000 random land points a region (the detail not 0); bins: the point's phase in the layer cell, 8 x 8; modulation: highest bin RMS over lowest outside the centre bins; centre: the RMS of the bins nearest a centre over the mean; alignment: sum |g|^2 cos 4 theta over sum |g|^2 (theta the gradient's angle to the face axes; 0 isotropic, 1 all along the axes)

| variant | region | points | detail RMS m | modulation | centre / mean | alignment |
|---|---|---|---|---|---|---|
| noise+pin_kernel=0.35 | alpine | 120000 | 0.92 | 3.37 | 0.33 | +0.015 |
| noise+pin_kernel=0.35 | hills | 120000 | 0.23 | 1.32 | 0.56 | -0.015 |
| noise+pin_kernel=0.35 | piedmont | 120000 | 0.40 | 1.46 | 0.56 | +0.019 |
| noise+pin_kernel=0.35 | coast | 120000 | 7.57 | 1.55 | 0.28 | +0.020 |
| noise+pin_kernel=0.5 | alpine | 120000 | 0.86 | 3.87 | 0.30 | +0.016 |
| noise+pin_kernel=0.5 | hills | 120000 | 0.23 | 1.36 | 0.57 | -0.016 |
| noise+pin_kernel=0.5 | piedmont | 120000 | 0.40 | 1.48 | 0.55 | +0.018 |
| noise+pin_kernel=0.5 | coast | 120000 | 6.92 | 2.54 | 0.16 | +0.015 |
| stamps+pin_kernel=0.35 | alpine | 120000 | 0.92 | 3.41 | 0.35 | +0.007 |
| stamps+pin_kernel=0.35 | hills | 120000 | 0.24 | 1.35 | 0.57 | +0.027 |
| stamps+pin_kernel=0.35 | piedmont | 120000 | 0.41 | 1.56 | 0.55 | +0.049 |
| stamps+pin_kernel=0.35 | coast | 120000 | 7.57 | 1.55 | 0.28 | +0.020 |
