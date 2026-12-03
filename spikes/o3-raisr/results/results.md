Opened: 2026-12-03
Exit: S-Erosion-6 E2 (mode P; SPIKE-149's row for the learned directional read, on the branch `spike/o3-raisr`, a child of explorer's `spike/o3-upscale`)
Question: does a learned directional read of main's stored `L` (216 static 5 x 5 filters of 24 angles x 3 strengths x 3 coherences, 16 sub-cell phases, fitted offline by least squares on 3DEP 1 m lidar degraded to a 102 m grid with one-cell D8 steps) hold D1's bars on main's four bench bakes, and does it show no 102 m square steps at 400 m to 1 km? Status: the numeric and functional bars hold (below); the look is the owner's (2026-12-08); a held-out gain against the plain upsample is 0.3 % to 3 %.
Hypothesis: the stair-steps of the stored grid are the decode's: a 5 x 5 filter that turns with the local gradient moves along the gully instead of across it.
Constraints: every lever on a switch, off = main bit for bit (`PLANET_SPIKE_O3_RAISR=1`); `f64` and `libm` only, bit-exact on any thread count (CON-14); no store or bake change; rivers off; the training data public domain, outside the repo, with provenance (CON-27).
Out of scope: K5 and K7 solvers, a re-bake, a port. The shootout sheets (main, E1, E2, E3, E2 + E3p) are explorer's.
Falsifier: after two rounds no fitted row meets D1's bars and shows no 102 m steps, or the filters cannot hold the bars at a cube edge and at water.
Time box: 2 rounds. Round 1 is this package.

# E2: the learned directional read of `L`, round 1 (spikes lane, 2026-12-03)

## What is built
- `crates/generators/src/o3_raisr.rs`: the read. A node is a quarter of a 102 m cell (25.5 m). The plain upsample of the cells at a node is GEN-188's monotone cubic. A node's value is that plus `d . (tap - centre)` over the 24 taps of the 5 x 5 window of the plain upsample, `d` the filter chosen by the node's phase (one of 16 positions in its cell) and by the structure tensor of the window's gradients (7 x 7 patch, central differences, a triangle weight): angle (24 bins of the gradient's orientation), strength (the rms gradient, 3 buckets), coherence (`(s1 - s2) / (s1 + s2)`, 3 buckets). The point is read from the 4 x 4 filtered nodes round it by the monotone cubic again. Phase 0 (the node on a cell centre) is the identity, so the read is the stored sample at every centre (the pin's exactness, GEN-187), and a filter of zeros is the plain upsample.
- `crates/generators/data/o3_raisr_tables.bin`: the fitted tables (332 KB: the cuts and 16 x 216 x 24 `f32` taps). `table_id()` (a hash of the bytes) enters the field's key while the switch is on.
- Hooks (behind `PLANET_SPIKE_O3_RAISR`, off = main): `O3::raisr`, `erosion_layer::read_face`, `ErosionField::layer_change` (so the water halo of D1 bar 4 fades it as it fades E1 and E3), and the LOD bound: the layer's range over the cap widened by 2 cells, then widened by the filters' largest L1 norm times that range (`o3_raisr::Tables::max_l1`, 1.73): a node is its plain upsample (inside the cells' range) plus `d . (patch - centre)`, at most `|d|_1` times the patch's range from it.
- `crates/app/examples/raisr_fit.rs`: the fit (`inspect` and `fit`), deterministic, CPU only; `crates/testkit/src/dem3dep.rs`: a reader for the 3DEP GeoTIFFs (LZW, predictors 1 and 3, tiled).
- Non-local reads named for a port (CON-30): a read reaches up to 8 x 8 cells round the point (nodes 3 nodes either side of the 4 x 4 nodes, each from 4 x 4 cells), more than main's 4 x 4.

## The fit and its data (CON-27)
- Source: USGS 3D Elevation Program 1 m DEM (public domain), five 10 km tiles in `C:/DEV/SeriousPlanetData/dem/3dep-1m/` (`NOTES.md`; downloaded 2026-12-03 by the lead on the owner's go): Cascades (WA_CentralWildfire), Grand Canyon (AZ), Great Smokies (TN), Valley and Ridge (PA), a Mississippi floodplain (AR). Sizes and FNV-1a hashes of the files are in `fit.json`.
- Truth: the 1 m tile box-averaged to 6 m (a 6 x 6 block, NaN if any pixel is no-data). A block of 17 x 17 6 m pixels is one 102 m cell; `Bc` its mean; the stored change `L` of a cell is the surface at its centre pixel (a point sample) less `Bc`, less a one-cell D8 trench (3 m) along the channels of the point-sampled surface (D8 flow accumulation of 15 cells or more: the staircase K7's raster burn leaves; the trench's depth and threshold are this package's assumptions, not K7's). The target of a node is the 6 m truth there (bilinear) less the plain upsample of `Bc`; the input is the plain upsample of `L`. So the filters learn to turn a point-sampled surface with a one-cell D8 channel into the smooth gully the lidar shows.
- 16 phases of the degradation (the 102 m grid's origin shifted by 4 x 4 whole 6 m pixel steps) give 16 times the samples: 8.19 million training nodes for 3,240 filters (2,500 each on average), no filter left as the plain upsample. Ridge 2 (relative to the mean diagonal of the normal equations, towards the plain upsample), strength and coherence cuts at the terciles of the training nodes.
- The fitting tool's code revision in `fit.json` names the last commit before it; the tool is `raisr_fit` of the commit that adds this package.
- Regularisation: ridge 0.02 (the first run, one phase of the degradation, 120 samples a filter) overfits (the held-out tile 4.5 % worse than the plain upsample, filters of L1 norm up to 110); more phases and ridge 2 hold the L1 norm at 1.7 (`raw/`).

## Held-out error against the plain upsample (diagnostic, D1 bar: reported)
RMSE of the node value against the 6 m truth less the plain base, over the nodes that are not cell centres; two folds, the table fitted on the other four tiles:
| held out | nodes | plain upsample | learned | change |
|---|---|---|---|---|
| Great Smokies (TN), slope under 0.1 / 0.1 and over | 2.05 M | 7.355 m | 7.330 m | -0.3 % (-0.5 % / +0.1 %) |
| Grand Canyon (AZ), slope under 0.1 / 0.1 and over | 0.79 M | 14.127 m | 13.720 m | -2.9 % (-0.4 % / -3.3 %) |
In sample (the shipped table, all five): 1 % to 10 % lower RMSE (`fit-report.txt`). The error is dominated by what a 102 m grid cannot carry (aliasing of the point sample, the carved trench, 7 to 14 m on mountain tiles); the filters recover a few percent of it. The held-out gain is small on a steep tile with gentle gullies and larger on canyon relief.

## D1's bars on main's four bench bakes (`bars-e2.md`, `o3_bars`, rivers off, seed 14; rows E2 = `PLANET_SPIKE_O3_RAISR=1`, E2c = E2 with `PLANET_SPIKE_O3_CREASE=6`)
| bar | result |
|---|---|
| 1 determinism | bit-identical on 1 and 8 threads, batch = single reads: yes in every window (tier A: 2 tests, centres exact, key moves) |
| 2 seams | gap across an L tile edge within main's + 1 mm in every region (alpine 8.33e-3 m against main's 7.62e-3, hills 1.02e-3 / 1.08e-3, piedmont 8.10e-3 / 7.30e-3, coast equal); cube-face edge: a tier-A pair test within main's gap + 1 mm |
| 3 LOD bounds | every sample inside the bounds in every window (bounds are loose: ±1 to 4 km over a 64-sample window, see below); nesting: tier A |
| 4 water and shores | 0 samples of the lake and its 1-cell ring, and of the sea and its ring, differ from main (lake windows 1,412 to 2,440 samples, sea 916 to 4,096); a tier-A test with a disc lake: faded to main bit for bit inside the ring, the learned read acting beyond 7 cells |
| 6 relief | 10 km relief p50 against main 1.000 / 0.998 / 0.996 / 0.995 (alpine, hills, piedmont, coast), 2 km 1.001 / 1.002 / 1.000 / 0.998: inside the gates |
| 7 102 m step read | not measured (reported only; no calibration; the slope-spectrum read of `window_read` was not run on the decoded surface) |
| 8 decode time | indicative only (other builds ran beside it): the learned read costs about 4 to 18 times main's per sample on one thread (ms per 1000 samples main / E2: hills 13 / 56, piedmont 6 / 100, coast 13 / 227; the alpine rows, 94 / 53, were read cold and say nothing); a read computes 100 plain upsamples and 16 filters; a perf window before any port |
| change against main | p50 0.01 to 0.83 m, max 0.14 to 17.4 m beyond the halo (alpine centre 0.83 / 17.4, hills 0.06 / 0.97, piedmont 0.37 / 4.7, coast 0.01 / 0.14): the learned read stays close to the plain cubic |
| 9 look | the owner's flight, 2026-12-08: the shootout sheets (explorer): E2 differs from main by well under a metre at the median, so the look is subtle |

## What this says
- The filters are safe: they hold every func and num bar, the read is exact at the centres, and it fades at water like E1 and E3.
- They are weak: a held-out gain of 0.3 % to 3 % in RMSE and a median change of 0.01 to 0.8 m against main. Whether the lower D8-step energy shows in the owner's look is for the flight; the metric cannot say it (an RMSE rewards smoothing the very steps the read is meant to turn).
- The bound is the cost: the LOD range widens by 1.73 times the cells' range on both sides (sound for any patch, not tight). Bound the post-filter range per filter on the cells of the patch (the filters' negative lobes only) and the cap's own range would tighten it; not done in round 1.

## Not measured / not done
- The owner's look; the shootout sheets (explorer's `look-compare` columns E2 and E2 + E3p: E2 is exclusive with the 4-cell kernel in `PLANET_SPIKE_O3_*`, so E2 + E3p is a row for explorer to define (the kernel replaces the read the filters turn)).
- Bar 7 (the 102 m step read of the decoded slope spectrum) and a decode-time measurement in a perf window.
- The D8 trench's depth and threshold (3 m, 15 cells) are assumed, not K7's; a degradation that matches K7's raster burn would fit the real steps better (round 2, if wanted: carve with K7's width law from `bake/k7.rs`).
- A fit to B + L rather than the point sample's `L`: the real stored `L` is the K5 and K7 solvers' change, not a carved lidar surface; no real L has a lidar truth in the bench.
- CON-30: the decode reads 8 x 8 cells; a port needs a non-local-read note.
