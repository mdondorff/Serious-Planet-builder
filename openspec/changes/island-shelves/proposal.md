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
- Ground below sea level that is no part of an ocean lies dry (ADR 0041). It gets no ocean floor any more but stays above -430 m (owner, 2026-12-31: "Dry ... and 3000m deep below sea sounds like an error"; option A).
- It lands switched off (ADR 0118 point 2, routing rule 6): `SEA_FLOOR` stays `Lattice`; the output and the versions do not change.
- A separate change switches it on after the owner's look, with `CLASS_SOURCE_VERSION` and `GLOBAL_VERSION` raised, new pinned values and the goldens it moves, folds the kind into the bake's identity if a bake can choose it, rewrites the statements of GEN-118 and GEN-136, and removes the lattice where nothing else reads it (`--shelf-preview` reads its distances today).

## Alternatives
- **The Voronoi mesh of the terrain prototype** (`proto/terrain-rivers`, jittered sites) as the sampling of the coast: measured against sampling twice as fine. At 2.4 km the floor within 100 km of a coast is off by over 100 m on 0.24 and 0.22 % of it (seeds 14 and 1), on regular samples 0.08 and 0.11 %. No gain, so the samples stay regular. The Voronoi idea is used on the coast points, where it removes the grid from the read. No code of the prototype is taken.
- **A finer lattice with a width per island** (labelled land masses): one strait of one cell changes an island's size class, and the read keeps the lattice's kinks.

## Measured
Production cells (512), base before erosion, 3 million directions, `Lattice` / `Points`.

| Seed | Sea 5 to 15 km from a coast deeper than 1,000 m | Ocean shallower than 200 m (Earth 7 to 9 %) | Floor moved by over 500 m | Coast points | Memory |
|---|---|---|---|---|---|
| 14 | 0.27 / 0.00 % | 11.5 / 9.5 % | 13.6 % of the sea | 476,030 | 84 MB |
| 1 | 0.36 / 0.01 % | 10.9 / 8.9 % | 12.5 % of the sea | 433,544 | 76 MB |

| Radius of a lone round island, km | 4 | 10 | 30 | 400 |
|---|---|---|---|---|
| Shelf width with `Points`, km | 6.2 | 12.7 | 37.3 | 77.0 |

Against ETOPO1 (NOAA), means over five hand-picked regions of 700 to 800 km each, 2.7 km cells; Earth's depths are read from grey-scale maps in steps of 20 m:

| | Earth | `Lattice` | `Points` |
|---|---|---|---|
| Slope on the margins, median and 90 % | 2.9, 7.5 deg | 3.3, 4.1 deg | 3.0, 6.0 deg |
| Relief of about 7, 15, 30 km width (rms) | 83, 146, 205 m | 30, 71, 182 m | 63, 135, 217 m |
| Share of the sea 1,000 to 4,000 m deep | 41 % | 14 % | 33 % |

- Build: 7 s for a world on 2 cores, once a process and world; the index follows with the reads. One read in every cell of 20 km, build included, one core: 10 s with `Lattice`, 31 s with `Points`.
- Read of a sea point by the class source: 4.3 us with `Lattice`, 8.0 us with `Points`; at the bake's 1.1 billion sea vertices about one hour of processor time more. Land costs nothing more.
- These numbers come from a lab build with stand-ins for the third-party crates (`libm` among them) on Linux arm64 and Rust 1.100.1, not the pinned toolchain.

## Impact
- Specs: GEN-118 and GEN-136 modified.
- Code: `crates/generators/src/coast_points.rs`, `crates/generators/src/enclosed.rs` (new), `crates/generators/src/classes.rs`, `crates/generators/src/shelf.rs`.
- Rivers and lakes: no file of theirs changes. Look, goldens, stores: none while it is off.

## Earth-specific values (ADR 0108 point 4)
Validated fields of `ShelfProfile::islands` (`IslandShelf::earth`), numerical ones as constants of `generators::coast_points`. The world definition holds none of `ShelfProfile` yet.

| Name | Default | Unit | Class and source |
|---|---|---|---|
| `SUBCELLS`, `FIELD_REACH` (constants) | 8, 0.06 | -, land depth | numerical |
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
| `enclosed_depth_m` | 430 | m | Earth state: the shore of the Dead Sea, the lowest dry land |
| `ocean_min_area_fraction` | 1 million km2 of Earth | share of the sphere | Earth state, `EARTH_OCEAN_MIN_AREA_FRACTION` |
| `BLOCK` (constant) | 4 | cells | numerical |
| `offshore_depth` | 0.01 | land depth | calibration, start value: about 4 km off a usual coast |

## Not covered
- Erosion under the sea and planets without a sea: `docs/parking.md`, landform-erosion O11 (#2181).
- Water in enclosed basins: K5 to K7 take ground at or under sea level as an outlet, so rivers end at the basin's edge and no lake forms. For the rivers work: `CoastPoints::is_enclosed` tells such ground from the ocean on the whole planet; a test against the edge of a solved box takes a basin wider than the box for the ocean.
- The whole ocean stays about 77 % deeper than 4,000 m: no mid-ocean ridges.
- The effect on climate, bake and renderer with the switch on.
- Islands and slopes keep no memory of volcanoes, reefs or sediment: the width reads land, margin and continent value only. Sediment from rivers would be a further driver.
- Wide channels between islands can still reach the abyss (seed 1, 26 N, 32 W), as the Sulu Sea does.
