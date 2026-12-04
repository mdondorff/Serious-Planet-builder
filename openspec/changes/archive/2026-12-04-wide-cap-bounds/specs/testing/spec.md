## MODIFIED Requirements

### Requirement: TEST-184 LOD height bounds hold every height of a cap and are tight on the bench
The `bound_read` example SHALL read, over the cap of random tiles of a bench of baked regions, the field's `height_bounds` against the heights sampled in it, per region and level, and the leaves the plan holds back (`capped`, ADR 0074) over random near-ground poses; `--contain N` checks a grid and N random points of every cap, and `--replay BUNDLE,...` plans the poses of the owner's repro bundles over the same field. Every point of a cap SHALL lie in its bound (levels 13 to 22). The bound range over the sampled range, the coast's excess, the held-back share and the replayed poses SHALL meet the bars below.

Verify: A
Status: active
Source: Lead 2026-12-02 (S-Erosion-6 E4: containment on every bench tile, tightness against today's) and 2026-12-03 (the bars), GEN-203, LOD-008, LOD-012, BUILD-069

Detail:
- the bars (lead 2026-12-03, from main's baseline): at level 20 the bound range over the sampled range at most 10 at p50 and 30 at p95 on alpine, hills and piedmont; the coast's bound range at most 2 m plus the sampled range at p50 and p95; of 100 poses 2 m to 1 km above the ground the share with a capped leaf at most half of main's (alpine 45 %, piedmont 31 %, hills 19 %, coast 15 %);
- the bench is the four regions of S-Erosion-1 (alpine, hills, piedmont, coast) baked by main for S-Erosion-2 (`regions.toml` with `regions/<name>` commits, rivers off, seed 14); the example opens them as the viewer does (`WorldTerrain::open_regions_in_memory`, `.bounding_water()`); 300 tiles a region and level from random places of the region's box, a tile whose sampled maximum is under the sea skipped; the ratio counts tiles whose sampled range is at least 1 m; the poses take the window's LOD parameters (cells 32, tau 3 at 720 px, finest level 22);
- main 77b343dc1 (baseline, 2026-12-03): level-20 bound over sampled range p50 / p95 alpine 80 / 308, hills 77 / 123, piedmont 74 / 159; coast bound range 43 m / 83 m over 0.1 / 0.3 m sampled; with the cap shrunk to a ten-thousandth of its radius the bound stays 156, 16, 77 and 40 m wide (a floor of the layer's pyramid nodes and of the pin's reach, not of the cap); poses with a capped leaf alpine 89 %, hills 37 %, piedmont 61 %, coast 29 % (8,957, 3,127, 4,908 and 2,096 capped leaves);
- E4's change (GEN-203, 1,000 tiles a region at level 20): alpine 8.5 / 20.5, hills 6.1 / 8.6, piedmont 7.5 / 17.5; coast bound 0.8 m / 2.0 m over 0.1 / 0.3 m sampled; poses with a capped leaf alpine 19 %, hills 0 %, piedmont 8 %, coast 0 %; 0 of 3,573,600 points of caps outside the bound at levels 13 to 22 (60 tiles a level and region, 1,489 points a tile);
- the replay (lead 2026-12-03, the owner's rule "replay is enough"): the poses of `frame-5545` (216 to 545 m above the ground) and `frame-10584` (68 to 216 m) of the owner's flight of 2026-12-03 plan with no capped leaf and no tile too steep to morph; the recorded plans, on the code that flew (the plan hashes match it), held 69 and 71 leaves back, with 461 and 286 tiles too steep to morph (levels 16 and 17; level 19);
- tier A: `tests/runtime_layer.rs` (the contract of GEN-203 on a synthetic bake and layer: caps of 1e-7 to 1e-3 rad, at face edges and a cube corner, hold every height and nest; the tight layer range is inside the pyramid's and narrow; the squares of a cap hold it, carry the interpolant's weights and nest across a cell line; the pin's hull holds every centre a box of up to 4 cells reads and is refused beyond; caps of 0.35 to 1.9 cells hold every height and nest, and a cap of 0.6 to 1.27 cells is at most 0.8 of the width main (f04338221) had on that world, the median of any cap under a quarter of the global range (the test's own constants); the slope constants of the cubic reads hold on adversarial stencils, the C1 base's in `global.rs`).

#### Scenario: Random caps over a synthetic world
- **WHEN** caps of 1e-7 to 1e-3 rad are bounded over a synthetic bake and layer, with caps inside them
- **THEN** every height sampled in a cap lies in its bounds and the inner bounds lie in the outer's within `MONOTONE_SLACK_M`

#### Scenario: The owner's replay (a recorded read: the bundles are the owner's F9 files)
- **WHEN** `bound_read --replay` plans the poses of `frame-5545` and `frame-10584` over the bench regions
- **THEN** no leaf is capped

#### Scenario: The bench (a recorded read, not a test: it needs the baked bench under `SeriousPlanetData`)
- **WHEN** `bound_read` runs over the four regions at levels 13 to 22
- **THEN** no point of a cap lies outside its bound and the level-20 ratios and the held-back shares are those above
