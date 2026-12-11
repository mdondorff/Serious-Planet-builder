# S-GroundTex-5 E4: look layers (spike/look-layers)
Spike: SPIKE-163 (the lead, 2026-12-11). Lane: crusader (from explorer, the lead's order 2026-12-11). Park: 2 lane-days, then the record.
Question: do a height blend of the two sets, a per-material meso-normal and a 10-64 m macro layer pass E4's gate on E1's port?
Gate (sprint file): at most 0.4 ms; REND-081 to 086 no worse; REND-083 (c) at most 1 m on the ramp; look: descents and the 13 stills.
Inputs: per-set brightness spread (mean_g 0.51 to 0.93, up to 1.8x unauthored; spikes); flat rock +8.8 % at 1 km (spikes, `e5-drift`).
Constraint: the macro layer mean-preserving, REND-087 at most 2 % (owner, 2026-12-11). Pack: `library/packs/ground-1024`, g = L (AO out of g).

## The layers (twin `crates/app/examples/ground_reqs/e4.rs`; shader `crates/render/src/m2.wgsl`, constants `E4_*`)
| Layer | Rule | Switch |
|---|---|---|
| Height blend | the top two sets' weights: `b_i = w_i max(a_i - max(a) + d, 0)`, `a_i = w_i + k (h_i - mean_i + 0.5)`, renormalised to the sum; `h` E3's height (albedo alpha) through M2's planes, taps and fades; `mean` the set's top mip | `PLANET_SPIKE_E4_HB=d`, `_HB_K=k`, `_HB_CENTER=0` (off) |
| Meso-normal | the shading normal tilted by the tangential gradient of value noise at 4 m and 1.3 m (heights c / 4), slope amplitude `s`, weighted by the share of soil and snow | `PLANET_SPIKE_E4_MESO=s` |
| Macro | albedo times `1 + a (0.7 n48 + 0.3 n16)`, value noise, each octave faded by the footprint (zero mean at every range) | `PLANET_SPIKE_E4_MACRO=a` |

Weights 0 and 1 untouched, the sum kept (`ground_reqs e4-blend`, 100,000 cases; error 2.2e-16); the blend is continuous in the weights (largest slope 479 at d 0.05).

## REND-083 (c) on the ramp (`e4-edge`; slope 20 -> 50 deg over 200 m, break-up 24 m + 6 m, 64 rows, 0.05 m)
- The old form (the rows' mean luminance, 10-90 %) averages a boundary that moves along the row: it stays at 40-47 m for every blend (67 m off). The local form measures one transition: the runs where the blended rock share is between 0.1 and 0.9. The local form is TEST-234's (`change/look-layers-port`, unmerged; the lead, 2026-12-11), adopted after the old form's result above; the gate's 1 m bound is unchanged.

| d / k | local (c) median / p90 / max (m) | partial-blend share | rock islands under 1 m per row and 10 m |
|---|---|---|---|
| off | 61.25 / 88.15 / 96.05 | 66.2 % | 0.00 |
| 0.2 / 1 | 0.45 / 1.40 / 4.10 | 12.1 % | 0.77 |
| 0.1 / 1 | 0.20 / 0.60 / 1.85 | 6.4 % | 0.97 |
| 0.05 / 1 | 0.10 / 0.30 / 0.95 | 3.3 % | 1.01 |
| 0.2 / 0.5 | 0.65 / 3.35 / 13.95 | 12.1 % | 0.30 |
| 0.1 / 0.5 | 0.45 / 1.35 / 3.15 | 6.4 % | 0.31 |
| 0.05 / 0.5 | 0.25 / 0.65 / 2.25 | 3.2 % | 0.37 |

## REND-087 with the layers (`e4-drift`, patch 1 km, 20,000 points; max drift 2 mm to 100 m against 100 m)
- Rock + grass with the break-up at 42.3 deg (the blend's case): off -0.90 %; height blend uncentred d 0.1 k 1 +20.69 %; centred k 1: d 0.1 +2.62, d 0.05 +2.77, d 0.2 +2.43, d 0.3 +2.17; centred and spread-normalised: +3.18 / +3.35; centred k 0.5: d 0.05 +1.46, d 0.1 +1.41, d 0.2 +1.30 %.
- Cause: the blend maps the weight through an S-curve near (heights) and keeps it far (the heights flatten to their means); centring removes the sets' offset, k 0.5 halves the curve.
- The candidate d 0.05, k 0.5, meso 0.3, macro 0.15, single sets (flat / 30 deg): Rock030 +8.45 / +1.67, Grass004 -0.74 / -0.71, Gravel026 +4.90 / +1.16, Ground037 +0.69 / +0.46, Snow006 -0.74 / -0.81 %; rock + grass +1.39 %. Layers off: Rock030 +8.50 / +1.72, Gravel026 +4.95 / +1.20, Ground037 +0.94 / +0.83, Snow006 -0.45 / -0.45 %.
- Finding for the owner (the lead, 2026-12-11): the flat rock (+8.45 %) and scree (+4.90 %) drift at slope 0 is not carried by the meso or the macro layer. Both are zero-mean at every range, so they cannot offset a near-range brightening. A per-set, per-level gain from the pack (the mean lit luminance of each mip against the last) would cancel it; not built.

## Cost on the RTX (ground shading, `material_map` median; raw in `raw/cost-*.txt`, `raw/drift.txt`)
- First build (value noise on the face plane): +0.84 to +1.68 ms over E1 at the 13 poses; per layer at hills: blend 0 to 0.15, meso 0.26 to 0.56, macro 0.37 to 0.47 (`raw/cost-per-layer-hills.md`).
- The cut (commit bac4428c3: one noise source, GEN-222 version 2 with km octaves 2,048 m and 512 m; meso from the 8 m octave's gradient; macro one multiply; grass moisture response): +0.35 to +1.09 ms over main; worst alpine-300m-sunset.
- Split at the three alpine poses (`raw/cost-split.txt`, switches `PLANET_SPIKE_E4_NOKM`, `_NOMOIST`, commit c2e5882ee): km octaves +0.18 to +0.51, moisture +0.06 to +0.21, spike offset +0.08 to +0.15; over layers off: blend +0.26 to +0.54, meso +0.11 to +0.31, macro +0.06 to +0.17.
- Paired drift (hills-30m, A B A B): main 1.98 / 1.96, spike layers off 2.04 / 2.16 ms; main's E1 is not slower.
- Compiled fragment (`cargo xtask shader-stats`, `fs_lit_atmo`, `SURFACE_MATERIAL=1`, NVIDIA 621.01): registers 168 for main and every E4 variant; local memory per thread main 80 B, plumbing 96, layers off 96, the cut 144, first build (approx.) 176; binary main 176,896 B, the cut 191,872 B (`raw/shader-stats.txt`).
- Verdict: fail (gate 0.4 ms). Parked, keep-off (the lead, 2026-12-11); record `docs/milestones/S-GroundTex-5/E4-record.md`.

## Not done (parked)
- REND-081, 082, 084, 085, 086 on the twin with the layers; REND-087 with the cut's meso and macro.
- The look (descents and the 13 stills) with the cut.
- mean_g (the lead, 2026-12-11: answered at the look): the variant `e4g` divides each set's diffuse factor by its mean_g (`PLANET_SPIKE_E4_MEANG=1`; spike: mean_g in set_aux.w above the bedded flag); default off.
