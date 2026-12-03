Opened: 2026-12-03
Exit: S-Erosion-6 E2 (mode P; SPIKE-149's row for the learned directional read, on the branch `spike/o3-raisr`, a child of explorer's `spike/o3-upscale`)
Question: does a learned directional read of main's stored `L` (216 static 5 x 5 filters of 24 angles x 3 strengths x 3 coherences, 16 sub-cell phases, fitted offline by least squares on 3DEP 1 m lidar degraded through K7 to a 102 m grid) hold D1's bars on main's four bench bakes, and does it show no 102 m square steps at 400 m to 1 km? Status after round 2 (the last): the func and num bars hold; the look is the owner's (2026-12-08); the held-out gain against the plain upsample is 0.9 % to 1.6 %.
Hypothesis: the stair-steps of the stored grid are the decode's: a 5 x 5 filter that turns with the local gradient moves along the gully instead of across it.
Constraints: every lever on a switch, off = main bit for bit (`PLANET_SPIKE_O3_RAISR=1`); `f64` and `libm` only, bit-exact on any thread count (CON-14); no store or bake change; rivers off; the training data public domain, outside the repo, with provenance (CON-27).
Out of scope: K5 and K7 solvers, a re-bake, a port (under ADR 0108 the fitted table becomes a named Earth preset parameter, not a kernel literal). The shootout sheets (main, E1, E2, E3, E2 + E3p) are explorer's.
Falsifier: after two rounds no fitted row meets D1's bars and shows no 102 m steps, or the filters cannot hold the bars at a cube edge and at water.
Time box: 2 rounds. Round 1 (a D8 trench of my own as the degradation) is in `round1/`; round 2 (K7's own carve, the lead's 08:00 order) is this package.

# E2: the learned directional read of `L`, round 2 (spikes lane, 2026-12-03)

## What is built
- `crates/generators/src/o3_raisr.rs`: the read. A node is a quarter of a 102 m cell (25.5 m). The plain upsample of the cells at a node is GEN-188's monotone cubic. A node's value is that plus `d . (tap - centre)` over the 24 taps of the 5 x 5 window of the plain upsample, `d` the filter chosen by the node's phase (one of 16 positions in its cell) and by the structure tensor of the window's gradients (7 x 7 patch, central differences, a triangle weight): angle (24 bins of the gradient's orientation), strength (the rms gradient, 3 buckets), coherence (`(s1 - s2) / (s1 + s2)`, 3 buckets). The point is read from the 4 x 4 filtered nodes round it by the monotone cubic again. Phase 0 (the node on a cell centre) is the identity, so the read is the stored sample at every centre (the pin's exactness, GEN-187), and a filter of zeros is the plain upsample.
- `crates/generators/data/o3_raisr_tables.bin`: the fitted tables (332 KB: the cuts and 16 x 216 x 24 `f32` taps), now round 2's. `table_id()` (a hash of the bytes) enters the field's key while the switch is on.
- Hooks (behind `PLANET_SPIKE_O3_RAISR`, off = main): `O3::raisr`, `erosion_layer::read_face`, `ErosionField::layer_change` (so the water halo of D1 bar 4 fades it as it fades E1 and E3), and the LOD bound: the layer's range over the cap widened by 2 cells, then by the filters' largest L1 norm (2.55) times that range: a node is its plain upsample (inside the cells' range) plus `d . (patch - centre)`, at most `|d|_1` times the patch's range from it.
- `crates/app/examples/raisr_fit.rs`: the fit (`inspect` and `fit`, `--degrade k7|trench`), deterministic, CPU only; `crates/testkit/src/dem3dep.rs`: a reader for the 3DEP GeoTIFFs (LZW, predictors 1 and 3, tiled).
- Non-local reads named for a port (CON-30): a read reaches up to 8 x 8 cells round the point, more than main's 4 x 4.

## The fit and its data (CON-27)
- Source: USGS 3D Elevation Program 1 m DEM (public domain), five 10 km tiles in `C:/DEV/SeriousPlanetData/dem/3dep-1m/` (`NOTES.md`; downloaded 2026-12-03 by the lead on the owner's go): Cascades (WA_CentralWildfire), Grand Canyon (AZ), Great Smokies (TN), Valley and Ridge (PA), a Mississippi floodplain (AR). Sizes and FNV-1a hashes of the files, the parameters, the cuts and the table's hash are in `fit.json`.
- Truth: the 1 m tile box-averaged to 6 m (a 6 x 6 block, NaN if any pixel is no-data). A block of 17 x 17 6 m pixels is one 102 m cell; `Bc` its box mean.
- Degradation, round 2 (the lead's order): K7 as main runs it. `k7_tile` of `bake/k7.rs` with `K7Params::standard(seed 14, sea 0)` (the incising carve with its breach, thermal, the deposition sweep, pit spreading; the canonical flood), on a `TileGrid` of main's 102 m face lattice (98,304 cells an edge), tiles of 16 cells with a halo of 7. The surface `Bc` is both K7's base `B` and its start (the regional change is 0: the K5 solve has no lidar counterpart), mirrored beyond the 10 km tile's edge for the halos; a tile with a no-data cell within 3 cells of its core is not run. `L` is K7's change after the store's 0.25 m quantisation (`quantise`, `dequantise`), as `L` of a bake. The H1 raster burn of K6's channels (`burn_channels`, its width law) is not run: it exists only with `--rivers on`, which is deprecated and which the bench bakes (rivers off) do not carry, and there is no K6 graph on a lone DEM. So what the filters learn is the steps of K7's carve and thermal on a smooth surface, not a burn.
- K7 runs on 19 % of the Grand Canyon tile and 45 % of the Cascades tile (their no-data wedges), and on 96 % of each of the other three (six 16-cell tiles of the 98 cells); 16 phases of the degradation (the 102 m grid's origin shifted by 4 x 4 whole 6 m pixel steps) give 7.18 million training nodes for 3,240 filters (2,200 each on average), none left as the plain upsample. The target of a node is the 6 m truth there (bilinear) less the plain upsample of `Bc`; the input is the plain upsample of `L`. Ridge 10 (relative to the mean diagonal of the normal equations, towards the plain upsample); strength and coherence cuts at the terciles of the training nodes.
- Round 1's degradation (the point-sampled surface less `Bc` less a 3 m D8 trench where the flow accumulation reached 15 cells) is `--degrade trench`; its package is `round1/`.
- The fit's code revision in `fit.json` names the last commit before the one that adds this package.

## Held-out error against the plain upsample (diagnostic, D1 bar: reported)
RMSE of the node value against the 6 m truth less the plain base, over the nodes that are not cell centres; two folds (a tile held out, the table fitted on the other four), ridge 10 as shipped (ridge 2 beside it):
| held out | nodes | plain upsample | learned, ridge 10 | change (slope under 0.1 / 0.1 and over) | ridge 2 |
|---|---|---|---|---|---|
| Great Smokies (TN) | 2.01 M | 34.007 m | 33.710 m | -0.9 % (-0.4 % / -1.5 %) | -1.1 % |
| Grand Canyon (AZ) | 0.26 M | 70.256 m | 69.136 m | -1.6 % (-0.5 % / -1.6 %) | -3.0 % |
Round 1 (the trench degradation, ridge 2): Smokies -0.3 %, Grand Canyon -2.9 % on a plain RMSE of 7 to 14 m. The error is large here because K7's `L` carries little of the sub-cell relief of the lidar (the filters see a smooth surface with carve steps): the filters recover 1 to 3 % of what K7's output does not hold. Ridge 10 halves the largest filter norm (2.4 to 2.7, against 5.5 to 6.0 at ridge 2) for 0.2 to 1.4 points of the gain.

## D1's bars on main's four bench bakes (`bars-e2.md`, `o3_bars`, rivers off, seed 14; rows `r2e2` = `PLANET_SPIKE_O3_RAISR=1`, `r2e2c` = with `PLANET_SPIKE_O3_CREASE=6`)
| bar | result |
|---|---|
| 1 determinism | bit-identical on 1 and 8 threads, batch = single reads: yes in every window of both rows (tier A: 2 tests, centres exact, the key moves) |
| 2 seams | gap across an L tile edge within main's + 1 mm in every region (row / main: alpine 7.69e-3 / 7.62e-3 m, hills 8.73e-4 / 1.08e-3, piedmont 6.87e-3 / 7.30e-3, coast equal); cube-face edge: a tier-A pair test within main's gap + 1 mm |
| 3 LOD bounds | every sample inside the bounds in every window; nesting: tier A (the bound is loose: the layer's range widened by 2.55 times its width) |
| 4 water and shores | 0 samples of the lake and its 1-cell ring, and of the sea and its ring, differ from main (lake windows 1,412 to 2,440 samples, sea 916 to 4,096); a tier-A test with a disc lake |
| 6 relief | 10 km relief p50 against main 0.999 / 0.998 / 0.998 / 0.997 (alpine, hills, piedmont, coast), 2 km 1.000 / 1.002 / 1.004 / 0.995: inside the gates |
| 7 102 m step read | read, see `bar7.md`: main shows a 102 m peak 14 to 80 times its neighbourhood; E3p lowers it to 6 to 12, E1 by 8 to 33 %, **E2 raises it** (alpine 39 to 54, hills 14 to 60, coast 19 to 116) |
| 8 decode time | indicative only (other builds ran beside it): the learned read costs about 3 to 8 times main's per sample on one thread (ms per 1000 samples main / row: hills 13 / 106, piedmont 6 / 45, coast 13 / 42; the alpine rows, 94 / 75, were read cold); a perf window before any port |
| change against main | p50 0.02 to 1.5 m, max 0.19 to 29.8 m beyond the halo (alpine centre 1.50 / 29.8, hills 0.09 / 1.3, piedmont 0.77 / 10.6, coast 0.02 / 0.19): larger than round 1's (0.83 / 17.4 alpine) |
| 9 look | the owner's flight, 2026-12-08: the shootout sheets (explorer): E2 differs from main by about a metre at the median on the mountains |
Round 1's table read the same bars (all func and num bars held; `round1/bars-e2.md`).

## What this says
- The filters are safe: they hold every func and num bar, the read is exact at the centres, and it fades at water like E1 and E3.
- They are weak: a held-out gain of 0.9 % to 1.6 % in RMSE, and the learned read moves the surface by about a metre at the median against main on the mountains. Whether the lower D8-step energy shows in the owner's look is for the flight; the metric cannot say it (an RMSE rewards smoothing the very steps the read is meant to turn). Training on K7's own output rather than my trench made no difference to the gain, which is the finding: a 102 m `L` does not carry enough for a 5 x 5 filter to recover the 25 m gully, whichever steps it is trained on.
- The bound is the cost: the LOD range widens by 2.55 times the cells' range on both sides (sound for any patch, not tight); a bound per filter on the patch's own cells would tighten it, not done.

## Not measured / not done
- The owner's look; the shootout sheets (explorer's `look-compare` columns `PLANET_SPIKE_O3_RAISR=1` and `PLANET_SPIKE_O3_RAISR=1 PLANET_SPIKE_O3_CREASE=6`; E2 + E3p is exclusive in `from_env`, the kernel replaces the read the filters turn).
- Bar 7 and a decode-time measurement in a perf window.
- K7's burn (rivers on, deprecated): not part of any bench bake.
- A fit to the real stored `L` of the bench bakes: there is no lidar truth at their places, so the training is on US tiles with K7 run on their box-sampled surface.
- CON-30: the decode reads 8 x 8 cells; a port needs a non-local-read note.
