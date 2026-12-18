40000 random land points a region (bake base over sea + 10 m). Four-fold alignment `sum |g|^2 cos 4 theta / sum |g|^2` (in brackets the sin 4 theta term) of each field's gradient; theta against the face's x axis (face frame) or east (geographic frame). Slope-of rows: the gradient (5-point stencil 1.5 m along the face axes) of the slope magnitude (the slope driver's form); grad rows: the vector itself. Node rows: central differences of stored values one cell apart (no read kernel; isotropic data gives 0 +- 0.02 there, synthetic check).

| region | face | x axis from east deg | field | face frame | geographic frame |
|---|---|---|---|---|---|
| alpine | 1 | 10.9 | grad: bake base | +0.035 (+0.014) | +0.015 (+0.034) |
| alpine | 1 | 10.9 | grad: layer change, smoothed read | +0.137 (-0.070) | +0.147 (+0.047) |
| alpine | 1 | 10.9 | grad: layer change, plain read | +0.181 (-0.094) | +0.194 (+0.062) |
| alpine | 1 | 10.9 | grad: bake + smoothed layer | +0.129 (-0.064) | +0.137 (+0.046) |
| alpine | 1 | 10.9 | grad: B_s (bake B-spline) | +0.164 (+0.047) | +0.084 (+0.148) |
| alpine | 1 | 10.9 | grad: B_s + L_s | +0.124 (-0.064) | +0.133 (+0.042) |
| alpine | 1 | 10.9 | slope of: bake + smoothed layer (the driver) | +0.424 (+0.020) | +0.277 (+0.321) |
| alpine | 1 | 10.9 | slope of: bake base alone | -0.075 (+0.062) | -0.096 (-0.009) |
| alpine | 1 | 10.9 | slope of: smoothed layer alone | +0.400 (+0.022) | +0.259 (+0.306) |
| alpine | 1 | 10.9 | slope of: bake + plain layer (GEN-188) | +0.541 (-0.003) | +0.384 (+0.382) |
| alpine | 1 | 10.9 | slope of: B_s + L_s (GEN-231 driver) | +0.425 (+0.024) | +0.275 (+0.325) |
| alpine | 1 | 10.9 | slope of: B_s alone | +0.094 (+0.197) | -0.071 (+0.205) |
| alpine | 1 | 10.9 | slope of: main's drawn ground | -0.156 (-0.017) | -0.100 (-0.120) |
| alpine | 1 | 10.9 | nodes: layer change (stored) | +0.094 (+0.020) | +0.052 (+0.081) |
| alpine | 1 | 10.9 | nodes: layer change, cut over 2 m | +0.095 (+0.020) | +0.053 (+0.081) |
| alpine | 1 | 10.9 | nodes: layer change, slope 3-15 deg | +0.006 (+0.006) | +0.001 (+0.007) |
| alpine | 1 | 10.9 | nodes: bake base (read at bake cells) | -0.086 (+0.121) | -0.146 (+0.025) |
| alpine | 1 | 10.9 | nodes: layer change, slope under 3 deg | -0.053 (+0.049) | -0.073 (-0.003) |
| alpine | 1 | 10.9 | nodes: layer change, within 2 m | +0.138 (+0.202) | -0.034 (+0.241) |
| alpine | 1 | 10.9 | nodes: layer change, slope over 15 deg | +0.152 (+0.026) | +0.088 (+0.127) |
| alpine | 1 | 10.9 | nodes: layer change, fill over 2 m | -0.025 (+0.152) | -0.122 (+0.091) |
| alpine | | | node gradient energy by cell index mod 4: 0.96 0.99 0.99 1.05 | mod 6: 1.03 0.95 0.95 0.94 0.96 1.17 | |
| alpine | | | mod 24: 1.31 1.06 0.85 0.72 0.71 0.93 1.13 1.19 1.20 1.05 0.92 0.71 0.76 0.89 1.05 1.06 1.12 1.07 0.93 0.67 0.68 0.94 1.07 1.97 | | |
| alpine | | | (land points 39730, bake res 16384, layer cells 98304) | | |
| hills | 0 | 10.5 | grad: bake base | +0.166 (+0.118) | +0.044 (+0.197) |
| hills | 0 | 10.5 | grad: layer change, smoothed read | +0.270 (-0.224) | +0.351 (+0.015) |
| hills | 0 | 10.5 | grad: layer change, plain read | +0.272 (-0.186) | +0.327 (+0.044) |
| hills | 0 | 10.5 | grad: bake + smoothed layer | +0.272 (-0.224) | +0.352 (+0.017) |
| hills | 0 | 10.5 | grad: B_s (bake B-spline) | +0.436 (+0.131) | +0.237 (+0.387) |
| hills | 0 | 10.5 | grad: B_s + L_s | +0.275 (-0.224) | +0.354 (+0.019) |
| hills | 0 | 10.5 | slope of: bake + smoothed layer (the driver) | +0.245 (+0.032) | +0.160 (+0.187) |
| hills | 0 | 10.5 | slope of: bake base alone | +0.303 (+0.444) | -0.070 (+0.532) |
| hills | 0 | 10.5 | slope of: smoothed layer alone | +0.243 (+0.033) | +0.158 (+0.186) |
| hills | 0 | 10.5 | slope of: bake + plain layer (GEN-188) | +0.553 (+0.005) | +0.408 (+0.374) |
| hills | 0 | 10.5 | slope of: B_s + L_s (GEN-231 driver) | +0.246 (+0.032) | +0.161 (+0.188) |
| hills | 0 | 10.5 | slope of: B_s alone | +0.457 (+0.475) | +0.024 (+0.656) |
| hills | 0 | 10.5 | slope of: main's drawn ground | -0.071 (-0.053) | -0.017 (-0.087) |
| hills | 0 | 10.5 | nodes: layer change (stored) | +0.324 (-0.037) | +0.264 (+0.191) |
| hills | 0 | 10.5 | nodes: layer change, fill over 2 m | +0.304 (+0.061) | +0.184 (+0.249) |
| hills | 0 | 10.5 | nodes: layer change, slope under 3 deg | +0.156 (+0.035) | +0.092 (+0.130) |
| hills | 0 | 10.5 | nodes: bake base (read at bake cells) | +0.108 (+0.444) | -0.216 (+0.401) |
| hills | 0 | 10.5 | nodes: layer change, cut over 2 m | +0.325 (-0.043) | +0.269 (+0.188) |
| hills | 0 | 10.5 | nodes: layer change, slope 3-15 deg | +0.230 (-0.026) | +0.188 (+0.133) |
| hills | 0 | 10.5 | nodes: layer change, within 2 m | +0.317 (+0.060) | +0.195 (+0.258) |
| hills | 0 | 10.5 | nodes: layer change, slope over 15 deg | +0.459 (-0.059) | +0.377 (+0.268) |
| hills | | | node gradient energy by cell index mod 4: 1.02 0.97 1.02 0.98 | mod 6: 1.07 0.96 1.04 0.91 0.96 1.05 | |
| hills | | | mod 24: 1.52 0.91 0.82 0.72 0.69 0.65 0.89 1.19 1.45 1.17 1.01 0.69 0.75 0.90 1.15 0.93 0.99 1.35 1.11 0.85 0.74 0.84 1.17 1.51 | | |
| hills | | | (land points 40000, bake res 16384, layer cells 98304) | | |
| piedmont | 0 | -0.2 | grad: bake base | +0.029 (-0.046) | +0.029 (-0.046) |
| piedmont | 0 | -0.2 | grad: layer change, smoothed read | +0.255 (-0.005) | +0.256 (-0.005) |
| piedmont | 0 | -0.2 | grad: layer change, plain read | +0.377 (-0.065) | +0.379 (-0.064) |
| piedmont | 0 | -0.2 | grad: bake + smoothed layer | +0.235 (-0.020) | +0.235 (-0.020) |
| piedmont | 0 | -0.2 | grad: B_s (bake B-spline) | +0.050 (-0.038) | +0.050 (-0.038) |
| piedmont | 0 | -0.2 | grad: B_s + L_s | +0.216 (-0.024) | +0.216 (-0.024) |
| piedmont | 0 | -0.2 | slope of: bake + smoothed layer (the driver) | +0.824 (+0.002) | +0.824 (+0.006) |
| piedmont | 0 | -0.2 | slope of: bake base alone | -0.010 (-0.002) | -0.011 (-0.003) |
| piedmont | 0 | -0.2 | slope of: smoothed layer alone | +0.812 (-0.004) | +0.812 (+0.000) |
| piedmont | 0 | -0.2 | slope of: bake + plain layer (GEN-188) | +0.778 (+0.005) | +0.778 (+0.005) |
| piedmont | 0 | -0.2 | slope of: B_s + L_s (GEN-231 driver) | +0.825 (+0.002) | +0.825 (+0.006) |
| piedmont | 0 | -0.2 | slope of: B_s alone | +0.050 (+0.037) | +0.049 (+0.036) |
| piedmont | 0 | -0.2 | slope of: main's drawn ground | -0.044 (-0.068) | -0.045 (-0.068) |
| piedmont | 0 | -0.2 | nodes: layer change (stored) | +0.227 (+0.027) | +0.227 (+0.027) |
| piedmont | 0 | -0.2 | nodes: layer change, cut over 2 m | +0.227 (+0.027) | +0.227 (+0.027) |
| piedmont | 0 | -0.2 | nodes: layer change, slope over 15 deg | +0.329 (+0.052) | +0.329 (+0.052) |
| piedmont | 0 | -0.2 | nodes: bake base (read at bake cells) | +0.038 (-0.028) | +0.037 (-0.028) |
| piedmont | 0 | -0.2 | nodes: layer change, within 2 m | +0.163 (-0.062) | +0.161 (-0.066) |
| piedmont | 0 | -0.2 | nodes: layer change, slope under 3 deg | +0.033 (-0.033) | +0.032 (-0.033) |
| piedmont | 0 | -0.2 | nodes: layer change, slope 3-15 deg | +0.060 (-0.012) | +0.060 (-0.013) |
| piedmont | 0 | -0.2 | nodes: layer change, fill over 2 m | +0.185 (-0.044) | +0.183 (-0.052) |
| piedmont | | | node gradient energy by cell index mod 4: 1.31 0.78 0.79 1.13 | mod 6: 1.55 0.78 0.79 0.79 0.80 1.29 | |
| piedmont | | | mod 24: 4.12 0.81 0.71 0.58 0.58 0.68 0.78 1.03 1.00 0.88 0.72 0.57 0.59 0.71 0.88 1.00 0.98 0.90 0.73 0.56 0.56 0.71 0.89 3.01 | | |
| piedmont | | | (land points 40000, bake res 16384, layer cells 98304) | | |
| coast | 0 | 0.2 | grad: bake base | +0.000 (-0.016) | +0.000 (-0.016) |
| coast | 0 | 0.2 | grad: layer change, smoothed read | +0.133 (+0.009) | +0.133 (+0.011) |
| coast | 0 | 0.2 | grad: layer change, plain read | +0.180 (-0.007) | +0.180 (-0.004) |
| coast | 0 | 0.2 | grad: bake + smoothed layer | +0.118 (+0.007) | +0.117 (+0.009) |
| coast | 0 | 0.2 | grad: B_s (bake B-spline) | +0.114 (+0.014) | +0.114 (+0.016) |
| coast | 0 | 0.2 | grad: B_s + L_s | +0.117 (+0.005) | +0.117 (+0.007) |
| coast | 0 | 0.2 | slope of: bake + smoothed layer (the driver) | +0.129 (-0.062) | +0.130 (-0.059) |
| coast | 0 | 0.2 | slope of: bake base alone | +0.100 (+0.006) | +0.100 (+0.008) |
| coast | 0 | 0.2 | slope of: smoothed layer alone | +0.142 (-0.045) | +0.142 (-0.042) |
| coast | 0 | 0.2 | slope of: bake + plain layer (GEN-188) | +0.489 (-0.116) | +0.492 (-0.106) |
| coast | 0 | 0.2 | slope of: B_s + L_s (GEN-231 driver) | +0.155 (-0.057) | +0.156 (-0.053) |
| coast | 0 | 0.2 | slope of: B_s alone | +0.260 (+0.025) | +0.260 (+0.030) |
| coast | 0 | 0.2 | slope of: main's drawn ground | -0.098 (-0.070) | -0.097 (-0.072) |
| coast | 0 | 0.2 | nodes: layer change (stored) | +0.143 (+0.002) | +0.143 (+0.005) |
| coast | 0 | 0.2 | nodes: layer change, fill over 2 m | +0.139 (+0.014) | +0.138 (+0.017) |
| coast | 0 | 0.2 | nodes: layer change, slope under 3 deg | +0.148 (+0.002) | +0.148 (+0.005) |
| coast | 0 | 0.2 | nodes: bake base (read at bake cells) | +0.073 (+0.012) | +0.073 (+0.014) |
| coast | 0 | 0.2 | nodes: layer change, cut over 2 m | +0.150 (-0.013) | +0.151 (-0.010) |
| coast | 0 | 0.2 | nodes: layer change, within 2 m | +0.129 (+0.024) | +0.129 (+0.026) |
| coast | 0 | 0.2 | nodes: layer change, slope 3-15 deg | -0.048 (-0.011) | -0.049 (-0.011) |
| coast | | | node gradient energy by cell index mod 4: 1.00 1.01 0.99 1.00 | mod 6: 1.03 0.95 0.99 1.02 0.96 1.04 | |
| coast | | | mod 24: 1.33 1.11 0.90 0.76 0.75 0.89 1.11 1.13 1.20 1.03 0.95 0.73 0.78 0.84 1.09 1.23 1.18 1.12 0.91 0.73 0.78 1.07 0.98 1.41 | | |
| coast | | | (land points 14233, bake res 16384, layer cells 98304) | | |
