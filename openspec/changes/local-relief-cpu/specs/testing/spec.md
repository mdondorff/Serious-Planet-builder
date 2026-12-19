## ADDED Requirements

### Requirement: TEST-240 The local relief stage, its drivers, its recipes and its packs are asserted
Tier-A tests SHALL cover GEN-230, GEN-231, GEN-232 and GEN-233, and the additions to GEN-109, GEN-187 and GEN-205 for worlds with recipes: a world without recipes bit for bit, the land split, the keys, cube edges and corners, the point drivers, residency, the recipe table and its faults, the shares, the slope limit, the stamp pack's clip and manifest, the crease share, the centres and the wet test.
No golden image is made.

Verify: A
Status: planned
Source: S-Erosion-10 E1 (gate: cube-edge continuity and variance), ADR 0144 points 1 to 5 and 9, GEN-230, GEN-231, GEN-232, GEN-233, GEN-109, GEN-187, GEN-205
Detail:
- a world without a recipe table, and a body without a sea level, equal today's field bit for bit at random directions, at cell centres and across cube edges, with today's keys;
- the split: `f` equals `smoothstep(sea, sea + 2.5 m, B + L)` bit for bit, also at coast cells whose corner estimate lies within a quarter of GEN-205's margin of the sea; every height where `B + L` is at or under the sea equals `h_pre` bit for bit;
- the keys: one recipe value, the recipe order, a stamp pack's hash and `LOCAL_RELIEF_VERSION` each move the inputs hash; texts with one canonical form give one key; the implementation id carries `+localrelief`;
- cube edges and corners: pairs 0.13 mm apart across every edge and at every corner differ by under 1 mm; every weight lies in `[0, 1]`; the relief's RMS in the 2-cell cross-fade band is 0.9 to 1.1 of the RMS 4 to 8 cells in, at constant node products of 1 and of 0.5, 10^5 points each, for noise and stamp recipes;
- the point drivers equal the slope and Laplacian of `B_s + L_s` from the analytic gradients within 1e-9, on water, its ring and away from it, over a non-flat bake base; pairs 1e-7 cells apart across layer and bake lattice lines differ in curvature by at most 1e-6 1/m;
- residency: one point read cold, after neighbouring tiles, after other faces' tiles and in batches on 1 and 8 threads gives the same bits of every driver, weight and height;
- no process-global state: two worlds with different recipe tables read in one process, interleaved on 8 threads, each give the heights of a process that reads it alone, bit for bit;
- the material is no input: changing the body's surface material table moves no relief height and no field key;
- the recipe table round-trips bit for bit, compiles to the same plan bytes twice, and every fault of GEN-232's Detail is refused naming the body, the recipe and the key;
- the shares are finite, lie in `[0, 1]`, sum to `min(1, sum w)` within 1e-12, a recipe of weight 0 adds exactly 0, all-zero weights and weights of 1e-120 give finite shares (0 for all-zero), at blend powers 1 and 3;
- a recipe whose slope bound exceeds its limit is refused naming the recipe, its bound and the limit; one under it compiles (written with the compiler's proven constants, GEN-232);
- the crease share (GEN-109): the crease detail is today's where `B + L` is under the sea, scaled by `1 - f` inside the split and 0 above it;
- the centres (GEN-187): in a world with recipes, more than two cells from a cube edge, a centre under the sea or on water is the base plus the faded change bit for bit, and one on land that plus `F f R`;
- the wet test (GEN-205): the halo weights of a world with recipes, with the relief term on and at 0, the crease share's pin on, are the same bits at every coast and lake-zone cell;
- the stamp pack: no clipped value exceeds 3.5 in magnitude, values within 2.5 are unchanged bit for bit, the manifest's range equals the packed values' min and max exactly and holds 0, a family whose range excludes 0 is refused, and one changed texel changes the content hash.

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of GEN-230 to GEN-233 that fixes a result has an assertion that cites its requirement and TEST-240

### Requirement: TEST-241 The shore fade's water gates are counted
Tier-A tests SHALL count, over synthetic fixtures (lakes with steep rims over 20 degrees and with flat shores, a cascade of two lakes, cliff coasts of 5 to 300 m and flat coasts 0.05 to 2 m over the sea, a river line), the three water gates of GEN-234 as separate checks, and SHALL assert the shore fade's continuity and the river line's zero. The same counts over the four bench regions are reported evidence (Detail).

Verify: A
Status: planned
Source: S-Erosion-10 E1 (gate: bowl lift 0, water-level cut 0, net binds counted), owner 2026-12-18 (sanity check 1: post-net cuts and pre-net binds as two checks), `results/e1-step0b.md` section 3, GEN-234, GEN-205
Detail:
- bowl lift: points of bowl cells whose `h_pre` is under their lake's level, drawn above it: 0;
- water-level cut after the net: points whose `h_pre` stands at or over the sea, or over a lake's level where `w_r = 1`, and whose drawn ground lies under it: 0; partial cuts where `0 < w_r < 1` are counted and reported; each is also a pre-net bind, so the bind gate below bounds their number and depth (GEN-234);
- safety-net binds before the net: points whose `h_pre` stands at or over a level and whose height before the net lies under it, counted per 10^6 land points (`h_pre` over the sea): at most 5, none deeper than 0.1 m under the level (GEN-234);
- steep rims and flat coasts are counted apart; a rim point within 2 cells of a bowl cell has 0 binds;
- continuity: pairs 1e-7 cells apart across the reach's 2- and 3-cell distances, across `h_pre = level` in the 2-3 cell ring with a forced bind, across the band's top, across a cross-fade band's edge on a coast at a cube edge and across a trench's fade differ by under 1 mm;
- cascades: across the switch of the nearest lake between the two lakes of a cascade the largest step of the drawn ground is reported (it is not a gate);
- the river line: the relief is 0 on the trench, partial in the fade cell and full two cells out;
- the bench evidence (reported in the PR body, not a tier): the same three counts over 400,000 random points a region on the four bench regions (`C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml`), steep rims and flat coasts apart.

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each count has an assertion that cites GEN-234 and TEST-241, and each prints its count and its deepest value

### Requirement: TEST-242 The relief's proven bounds hold and nest
Tier-A tests SHALL check GEN-203's relief terms: each per-term bound against an adversarial and a random sample, every term's range over every cap holding 0, the cap bounds over random and nested caps at cube edges and corners, and 0 points over a bound in a sampled bench of at least 10^6 relief evaluations. The widths of a world with recipes are reported.

Verify: A
Status: planned
Source: S-Erosion-10 E1 (gate: GEN-203 bounds), ADR 0144 point 4, challenge review of ADR 0144 F4, `results/e1-step0b.md` section 2 (0 over the bound in about 13 M evaluations), GEN-203, GEN-233, LOD-012
Detail:
- the gradient noise against `N = 1.9173` at the maximising fraction and its mirror images and at 10^7 random points: at most `N`;
- billow and ridged at the noise maximum (2.9399), the fBm term with gains in (0, 1], the gullies and the stamps against their bounds of GEN-203's table, the stamps' factor inside a face, in an edge band and at a corner (`sqrt 3`, `sqrt 6`, 3) included;
- the relief over 10^6 points of a synthetic bake and layer with noise and stamp recipes, interior, edge and corner: 0 points over the point's `[-neg, pos]` and over its cap's bounds;
- the range of each term over every cap the bounds use holds 0;
- nested caps of 1e-7 to 1e-2 rad: an inner cap's bounds lie in the outer's within `MONOTONE_SLACK_M`, and an inner cap's recipe set is a subset of the outer's;
- reported, not a tier: the median and 90th percentile width of caps of 6 m, 100 m and 1 km on land of a world with recipes against the world without, per method.

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each bound has an assertion that cites GEN-203 and TEST-242, and the width table is printed

### Requirement: TEST-243 An edit within the node reach equals a fresh build
A tier-B test SHALL build tiles of a world with recipes, apply a commit that changes the layer's change next to a tile, refresh incrementally, and compare with a fresh build from the edited world.

Verify: B
Status: planned
Source: S-Erosion-10 E1 (gate: edit next to a tile within node reach = fresh build, CON-29, tier B), ADR 0144 point 3, challenge review of ADR 0144 F7, GEN-231, STRM-034, CON-29, CON-30
Detail:
- the field's read reach `r` is GEN-231's (the larger of the reach without recipes and `NODE_REACH_CELLS`); the changed cell lies 1, 4, 6 and 7 layer cells outside the tile, at `r`, and `r + 1` cells outside it;
- one changed cell inland, one on a coast where the change flips a sea wet flag (GEN-205);
- within the reach the tile is invalidated and its rebuilt heights equal the fresh build's bit for bit; beyond it the tile keeps its key and its heights equal the fresh build's bit for bit;
- the same on 1 and 8 threads, and with the tiles built in two orders.

#### Scenario: Within and beyond the reach
- **WHEN** the test runs
- **THEN** every compared height is the same bits, and the invalidated set is the tiles within `r` layer cells of the change

### Requirement: TEST-244 The WGSL oracle twin agrees with the CPU
A tier-C test SHALL run GEN-235's twin on the software adapters and compare it with the CPU over one plan with noise and stamp recipes.

Verify: C
Status: planned
Source: S-Erosion-10 E1 (gate: twin <= 1 mm incl. cube edges and corners), ADR 0144 point 9, GEN-235, CON-14
Detail:
- 10^5 random points, points within 2 layer cells of every cube edge, the 8 corners, and points far from the origin of a face (CON-11);
- `R` within 1 mm and each share within 1e-5 at every point, at blend powers 1 and 3; the largest difference is printed by region (interior, edge, corner);
- the twin reads the plan's bytes as the CPU compiled them (a hash of the buffer is asserted equal).

#### Scenario: The twin
- **WHEN** the test runs on WARP and on llvmpipe
- **THEN** every difference is within its bound on each adapter

### Requirement: TEST-245 The relief's drivers draw no grid form
Tier-A tests SHALL assert, on a synthetic isotropic layer, that the slope driver read from the C2 driver surface adds at most 0.05 of four-fold alignment over the stored change's own, and that each recipe's share keeps its across-line phase modulation at or under 2.6 at 0.5 m crops. A tier-B test SHALL assert the same per region on the four bench regions.

Verify: A, B
Status: planned
Source: S-Erosion-10 E1, owner 2026-12-18 (B2: a relative alignment gate, margin 0.05; the rock weight's phase modulation kept beside it, piedmont relies on it), `results/e1-step0.md` (b) (modulation 2.9-6.9 plain, 1.4-2.6 smoothed), `results/e1-step0b.md` section 1, GEN-231
Detail:
- alignment: `sum |g|^2 cos 4 theta / sum |g|^2`, theta from the face x axis, `g` the gradient of the slope driver (5-point stencil, 1.5 m along the face axes) at 40,000 random land points; the reference is the same statistic of the stored change's slope; the gate: driver alignment at most the reference plus 0.05 per region;
- modulation: across-line gradient energy of each non-fallback recipe's share binned by its phase in the layer cell (16 bins), the highest bin over the mean, on 256 m crops at 0.5 m; the gate: at most 2.6 per crop;
- tier A: a synthetic isotropic layer (spectral slope 3, 1024^2 cells) over a non-flat bake base read by the C1 Catmull-Rom (so a driver that read the C1 base would show its lattice); the plain-read driver's values are printed beside the smoothed one's (the falsifier's strength);
- tier B: the four bench regions of `C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml` and the crops at the owner's frames 12418, 13341, 51129 and 47911; without the store the test reports NOT RUN, never a pass;
- the gate tightens by itself once the region bake's lattice is fixed (the reference falls with it).

#### Scenario: Synthetic and bench
- **WHEN** the tests run
- **THEN** each region's driver alignment is at most its reference plus 0.05 and each crop's modulation at most 2.6, and the report prints both numbers per region and per crop
