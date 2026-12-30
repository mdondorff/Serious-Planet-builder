## Why
The coast lattice (GEN-136, 20 km cells) finds the coast on its own cell edges. An island between the nodes gives no crossing, so the abyss starts at its beach (`global-maps-check`, 2026-12-30). 335 and 389 islands of seeds 14 and 1 have no node on them, all under 1,600 km2.

A finer lattice alone finds them and gives each one the full passive shelf: a disc of 80 km around an islet.

The same fade that hides the lattice's error at the coast raises needles of 4,500 m where the continent value nearly surfaces without land.

## What Changes
- GEN-118, GEN-136: a second sea floor, `SeaFloor::Points`. The coast is a set of points, sampled at about 2.4 km near sea level. Every point carries its own shelf and slope width, and the floor is the shallowest of their profiles: a weighted Voronoi diagram of the coast, read exactly. Nothing is interpolated.
- The width follows the land within 150 km of the point: small at an islet, the margin's width at a continent, wider in a bay. The margin type (active, passive) stays.
- The variation comes from the depth of the continent value, a field the source already evaluates: shoals widen a shelf, deep ground narrows it.
- A cone of the same depth replaces the fade: a shoal or an islet under the samples stands on a slope.
- It lands switched off (ADR 0118 point 2, routing rule 6): `SEA_FLOOR` stays `Lattice`; the output and the versions do not change.
- A separate change switches it on after the owner's look, with `CLASS_SOURCE_VERSION` and `GLOBAL_VERSION` raised, new pinned values and the goldens it moves, folds the kind into the bake's identity if a bake can choose it, rewrites the statements of GEN-118 and GEN-136, and removes the lattice where nothing else reads it (`--shelf-preview` reads its distances today).

## Alternatives
- **The Voronoi mesh of the terrain prototype** (`proto/terrain-rivers`, jittered sites) as the sampling of the coast: measured against sampling twice as fine. At 2.4 km the floor within 100 km of a coast is off by over 100 m on 0.24 and 0.22 % of it (seeds 14 and 1), on regular samples 0.08 and 0.11 %. No gain, so the samples stay regular. The Voronoi idea is used on the coast points, where it removes the grid from the read. No code of the prototype is taken.
- **A finer lattice with a width per island** (labelled land masses): one strait of one cell changes an island's size class, and the read keeps the lattice's kinks.

## Measured
Production cells (512), base before erosion, 3 million directions, `Lattice` / `Points`.

| Seed | Sea 5 to 15 km from a coast deeper than 1,000 m | Ocean shallower than 200 m (Earth 7 to 9 %) | Floor moved by over 500 m | Coast points | Memory |
|---|---|---|---|---|---|
| 14 | 0.27 / 0.03 % | 11.5 / 9.3 % | 8.0 % of the sea | 476,030 | 83 MB |
| 1 | 0.36 / 0.07 % | 10.9 / 8.7 % | 7.4 % of the sea | 433,544 | 74 MB |

| Radius of a lone round island, km | 4 | 10 | 30 | 400 |
|---|---|---|---|---|
| Shelf width with `Points`, km | 5.4 | 12.8 | 37.4 | 78.5 |

- Build: 25 to 28 s for a world on 2 cores, once a process and world. Read: about 0.2 us a sea point.
- These numbers come from a lab build with stand-ins for the third-party crates (`libm` among them) on Linux arm64 and Rust 1.100.1, not the pinned toolchain.

## Impact
- Specs: GEN-118 and GEN-136 modified.
- Code: `crates/generators/src/coast_points.rs` (new), `crates/generators/src/classes.rs`, `crates/generators/src/shelf.rs`.
- Rivers and lakes: no file of theirs changes. Look, goldens, stores: none while it is off.

## Earth-specific values (ADR 0108 point 4)
Validated fields of `ShelfProfile::islands` (`IslandShelf::earth`), numerical ones as constants of `generators::coast_points`. The world definition holds none of `ShelfProfile` yet.

| Name | Default | Unit | Class and source |
|---|---|---|---|
| `SUBCELLS`, `FIELD_REACH` (constants) | 8, 0.06 | -, land depth | numerical |
| `land_reach_km` | 150 | km | calibration, start value |
| `min_shelf_km`, `min_slope_share` | 0.5, 0.35 | km, - | calibration, start values |
| `bay_widening` | 0.4 | - | calibration, start value |
| `typical_depth` | 0.0038 | land depth | measured on the continent value of seeds 14 and 1, with the exponent 3/4 of the distance (fixed in the kernel) |
| `variation` | 0.5 to 1.6 | - | calibration, start value |
| `cone_depth` | 0.04 | land depth | calibration, start value |

## Not covered
- Tests of the bay widening and of a radius other than Earth's.
- The effect on climate, bake and renderer with the switch on.
- Islands and slopes keep no memory of volcanoes, reefs or sediment: the width reads land, margin and continent value only. Sediment from rivers would be a further driver.
- Deep holes can stay inside island groups (seed 1, 2 N, 179 E).
