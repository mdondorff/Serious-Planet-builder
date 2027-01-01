## Why
The coast lattice (GEN-136, 20 km cells) finds the coast on its own cell edges. An island between the nodes gives no crossing, so the abyss starts at its beach (`global-maps-check`, 2026-12-30). 335 and 389 islands of seeds 14 and 1 have no node on them, all under 1,600 km2.

A finer lattice alone finds them and gives each one the full passive shelf: a disc of 80 km around an islet.

The same fade that hides the lattice's error at the coast raises needles of 4,500 m where the continent value nearly surfaces without land.

## What Changes
- GEN-118, GEN-136: a second sea floor, `SeaFloor::Points`. The coast is a set of points, sampled at about 2.4 km near sea level. Every point carries its own shelf and slope width, and the floor is the shallowest of their profiles: a weighted Voronoi diagram of the coast, read exactly. Nothing is interpolated.
- The width follows the land within 150 km of the point: small at an islet, the margin's width at a continent, wider in a bay. The margin type (active, passive) stays.
- The variation comes from the depth of the continent value, a field the source already evaluates: shoals widen a shelf, deep ground narrows it.
- A cone of the same depth replaces the fade: a shoal or an islet under the samples stands on a slope.
- Where two shelves meet, the line wanders and is rounded (owner, 2026-12-31): a fault of the base stays visible, because nothing after the base works on the sea floor (`erosion_layer::coast_fade`), and enclosed basins under the ocean's area threshold can lie dry. The rounding is a mean over reads of the formula, not a filter of a stored result; the relief by width is the same with 3 and 6 km.
- The floor beyond the slopes follows the depth of the continent value, 1,500 m to the abyss, as between islands on Earth.
- Ground below sea level that is no part of an ocean lies dry (ADR 0041). It gets no ocean floor any more but a floor of its own above -430 m, with a relief after Earth's dry basins (owner, 2026-12-31).
- It landed switched off (#2180). Switched on by the owner's word (2026-12-31): `SEA_FLOOR` is `Points`, `CLASS_SOURCE_VERSION` 12, `GLOBAL_VERSION` 10; stored worlds are baked again.
- The class lattice and the provinces no longer ask for the sea floor where their values do not depend on it: the same bits.

## Alternatives
- **The Voronoi mesh of the terrain prototype** (`proto/terrain-rivers`, jittered sites) as the sampling of the coast: measured against sampling twice as fine. At 2.4 km the floor within 100 km of a coast is off by over 100 m on 0.24 and 0.22 % of it (seeds 14 and 1), on regular samples 0.08 and 0.11 %. No gain, so the samples stay regular. The Voronoi idea is used on the coast points, where it removes the grid from the read. No code of the prototype is taken.
- **A finer lattice with a width per island** (labelled land masses): one strait of one cell changes an island's size class, and the read keeps the lattice's kinks.

## Measured
Production cells (512), base before erosion, 3 million directions, `Lattice` / `Points`.

| Seed | Sea 5 to 15 km from a coast deeper than 1,000 m | Ocean shallower than 200 m (Earth 7 to 9 %) | Floor moved by over 500 m | Coast points | Memory |
|---|---|---|---|---|---|
| 14 | 0.27 / 0.00 % | 11.5 / 9.4 % | 13.6 % of the sea | 476,030 | 43 MB after the first reads, 135 MB with every cell read |
| 1 | 0.36 / 0.01 % | 10.9 / 8.9 % | 12.5 % of the sea | 433,544 | 41 MB after the first reads, 123 MB with every cell read |

| Radius of a lone round island, km | 4 | 10 | 30 | 400 |
|---|---|---|---|---|
| Shelf width with `Points`, km | 6.2 | 12.7 | 37.3 | 77.0 |

Against ETOPO1 (NOAA), means over five hand-picked regions of 700 to 800 km each, 2.7 km cells; Earth's depths are read from grey-scale maps in steps of 20 m:

| | Earth | `Lattice` | `Points` |
|---|---|---|---|
| Slope on the margins, median and 90 % | 2.9, 7.5 deg | 3.3, 4.1 deg | 3.0, 6.0 deg |
| Relief of about 7, 15, 30 km width (rms) | 83, 146, 205 m | 30, 71, 182 m | 63, 135, 217 m |
| Share of the sea 1,000 to 4,000 m deep | 41 % | 14 % | 33 % |

Dry ground against GEBCO 2021, 1.2 km cells, the ground below sea level only (Qattara, Turpan, Lake Eyre, Danakil against the three largest basins of seeds 1 and 14):

| | Earth | `Points` |
|---|---|---|
| Depth | 123, 159, 16, 111 m | 377, 214, 240 m |
| Ground deeper than half the depth | 62, 58, 72, 32 % | 43, 56, 62 % |
| Slope, median and 99 % | 0.04 to 0.36, 0.3 to 2.6 deg | 0.12 to 0.28, 0.8 to 1.7 deg |
| Relief of about 5 km width (rms) | 1.3 to 11.7 m | 3.1 to 7.5 m |
| Area | 3,500 to 20,300 km2 | 230,000 to 370,000 km2 |

- Lines of the lattices, seeds 1 and 14: the dry ground bends over 120 m by 0.6 and 0.7 cm in the mean on the lines of the samples and the same beside them (a control held at the samples' values: 11 and 14 cm); its slopes lie within 5 degrees of the lattice's axes on 11.0 % of the places (evenly: 11.1 %); none of it is level. On 7 million paths of 600 m near the shore 6 cross from dry ground to ocean or to another basin without land between, with a step of at most 0.3 m.
- Dry ground against straight lines of 600 m, the spacing of the bake, seeds 1, 14 and 7: over 1 m off on 0.2 to 1.0 % of the lines by the width of the basin.
- Build: 5 s for a world on 2 cores, once a process and world; the index follows with the reads. One read in every cell of 20 km, build included, one core: 10 s with `Lattice`, 28 s with `Points`.
- Read of a sea point by the class source: 4.3 us with `Lattice`, 8.0 us with `Points`; at the bake's 1.1 billion sea vertices about one hour of processor time more. Land costs nothing more.
- These numbers come from a lab build with stand-ins for the third-party crates (`libm` among them) on Linux arm64 and Rust 1.100.1, not the pinned toolchain.

## Impact
- Specs: GEN-118, GEN-136, GEN-197, GEN-198 and STRM-073 modified.
- Code: `crates/generators/src/coast_points.rs`, `crates/generators/src/enclosed.rs`, `crates/generators/src/dry_basin.rs` (new), `crates/generators/src/lithology.rs`, `classes.rs`, `shelf.rs`, `bake/inputs.rs` and `bake/preview.rs` there; `crates/cache/src/global_store.rs`; `skeleton.rs` and `editwin.rs` in `crates/app/src` (the body's least ocean).
- Rivers and lakes: no file of theirs changes. Look: the sea floor and the dry basins. Goldens: below. Stores: baked again.

## Earth-specific values (ADR 0108 point 4)
Validated fields of `ShelfProfile::islands` (`IslandShelf::earth`), numerical ones as constants of `generators::coast_points`. The world definition holds none of `ShelfProfile` yet.

| Name | Default | Unit | Class and source |
|---|---|---|---|
| `SUBCELLS`, `FIELD_REACH` (constants) | 8, 0.05 | -, land depth | numerical |
| `WANDER_OCTAVES`, `SEAM_POINTS` (constants), layers `0x5348_0001` to `_0003` | 4, 12 | - | numerical |
| levelling of the distance in the variation (kernel) | 0.5 | km | numerical, under a sample |
| `land_reach_km` | 150 | km | calibration, start value |
| `min_shelf_km`, `min_slope_share` | 0.5, 0.35 | km, - | calibration, start values |
| `bay_widening` | 0.4 | - | calibration, start value |
| `typical_depth` | 0.0038 | land depth | measured on the continent value of seeds 14 and 1, with the exponent 3/4 of the distance (fixed in the kernel) |
| `variation` | 0.5 to 1.6 | - | calibration, start value |
| `cone_depth` | 0.04 | land depth | calibration, start value |
| `basin_depth_m`, `basin_range` | 1,500, 0.02 to 0.2 | m, land depth | calibration: Tongue of the Ocean 1,200, Exuma Sound 1,850, Bohol Sea 1,470, basins off California 1,260 to 1,970 m (ETOPO1) |
| `wander_km`, `wander_share` | 48, 0.12 | km, - | calibration, start values |
| `seam_km` | 4 | km | calibration; under the finest wavelength of the continent value |
| `offshore_depth` | 0.01 | land depth | calibration, start value: about 4 km off a usual coast |

Validated fields of `ShelfProfile::dry` (`DryFloor::earth`), and constants of `generators::dry_basin` and `generators::coast_points`:

| Name | Default | Unit | Class and source |
|---|---|---|---|
| `depth_m` | 430 | m | Earth state: the shore of the Dead Sea, the lowest dry land |
| `ocean_min_area_fraction` | 1 million km2 of Earth | share of the sphere | Earth state, `EARTH_OCEAN_MIN_AREA_FRACTION` |
| `least_depth_m`, `depth_per_km` | 80, 3 | m, m/km | calibration on the four basins |
| `shift_share`, `shift_km`, `far_side`, `pan_share` | 0.1, 50, 0.3, 0.7 | -, km, -, - | calibration on the four basins |
| `scarp_depth` | 0.012 | land depth | calibration: about 5 km off a usual coast |
| `rolling`, `benches`, `bench_weight`, `hills` | 1, 5, 0.7, 1 | - | calibration, look |
| `rolling_km` | 70, 30, 13, 6 | km | look |
| `hills_km` | 90, 22, 8 | km | look |
| `hard_km` | 110 | km | look; the strength is `bench_weight` |
| `bench_basin_km` | 60, 160 | km | numerical: no bench narrower than the bake's lattice |
| `puddle_m`, `puddle_depth` | 20, 0.02 | m, land depth | numerical: ground under a sample |
| `BEND`, `LOW_RAMP` (constants) | 0.08, 0.05, 0.15 | share of the ramp | numerical: no edge and no level ground where two rules meet |
| `ROLLING`, `HILLS` (constants): stretch; share or weight by wavelength | 1.6, 1.6, 1.3, 1 and 0.16, 0.10, 0.055, 0.03; 1.8, 1, 1 and 1, 0.22, 0.1 | - | look, shape of the noise; the strengths are `rolling` and `hills` |
| edges of the smooth steps in `dry_basin::floor_m`: pan 0.75 to 1 with half the rolling, 0.92 of it off in the pan; bench 0.55 to 1; hard ground -0.2 to 0.5; hills over 0.42, half at 0.25 more, and in basins with a draw over 0.35 to 0.65; scarp half at 0.5 of its depth, 0.35 of it at the shore and the rest half at 1.25 of its depth; low side 30 degrees off the vertical, fading under 0.3 of its part along the surface; layers `0x5348_0010`, `_0011` | as named | - | look, shape of the curves |
| `BLOCK` (constant) | 4 | cells | numerical |

Expected golden changes:
- lit_default_world_alpine_30m_lowsun: the test bakes its world with cells of about 150 km; two sea vertices beside the site get another depth, which tilts the interpolated ground under the camera. At full resolution the ground of the site is the same to the bit.

## Not covered
- Erosion under the sea and planets without a sea: `docs/parking.md`, landform-erosion O11 (#2181).
- Water in enclosed basins: K5 to K7 take ground at or under sea level as an outlet, so rivers end at the basin's edge and no lake forms. For the rivers work: `CoastPoints::basin` tells such ground from the ocean on the whole planet; a test against the edge of a solved box takes a basin wider than the box for the ocean.
- The whole ocean stays about 77 % deeper than 4,000 m: no mid-ocean ridges.
- A measurement of a full bake and of the frame time with the switch on (Rasierklinge).
- Islands and slopes keep no memory of volcanoes, reefs or sediment: the width reads land, margin and continent value only. Sediment from rivers would be a further driver.
- Wide channels between islands can still reach the abyss (seed 1, 26 N, 32 W), as the Sulu Sea does.
