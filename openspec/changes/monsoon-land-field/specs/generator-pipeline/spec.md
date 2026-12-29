## MODIFIED Requirements
### Requirement: GEN-117 The orographic climate
A relief-aware climate SHALL give, at a direction, a wind vector for two seasons, the annual precipitation (the two seasons' rain summed, read per point), the aridity `P / PET` (`PET = 300 + 45 T`, at least 150 mm) and a seasonality value in `[0, 1]`. It SHALL be built from the base elevation alone, never from a class weight, by a fixed number of order-independent iterations (f64 forcing, f32 lattices), the same bits for any thread count, never stored, and keyed by `OROGRAPHY_VERSION` and its lattice size. Precipitation SHALL be higher on a windward flank than on its lee. A class-source world's precipitation channel SHALL be this value clamped to 0 to 4,500 mm, with `GLOBAL_VERSION` bumped.

Verify: A
Status: active
Source: owner 2026-11-05, ADR 0104, SPIKE-102 F2 and F3; the heat of the land: owner 2026-12-28, 2026-12-29
Detail:
- The monsoon term blows towards the land in the summer hemisphere and away from it in winter. Two land fields give its direction and strength (`MonsoonLand`); a product uses `MONSOON_LAND`, today `Lattice`. Changing it raises `OROGRAPHY_VERSION`.

| | `Lattice` | `Heat` |
|---|---|---|
| Source | share of land: 17 points within 1,000 km of each node, 64 cells a face edge | heat: share of land of a cell (4 points) times `1 + height / 2,500 m`, at most 2.5 |
| Averaged | once | at 6 scales: radius `R` 100 km to 3,200 km by octaves, five cells of its own samples each (512 to 16 a face edge, joined two by two), weight `(1 - (c / R)^2)^3` of the chord `c` |
| Gradient | differences of the bilinear read over 510 km | the weight's own derivative, summed with the share `s^2 exp(-s^2 / (2 L^2))`, `s^2 = R^2 / 10`, `L` 600 km |
| Strength | linear, capped at 3 per radian | linear, 1 at a straight low coast |
| Zonal bands | distance `abs(x)` from the thermal equator | `x tanh(x / 4 degrees)`, without the kink at 0 |

- The rain reads the convergence of the wind, a derivative of that gradient. `Lattice` has a kink at every line of its lattice, so its convergence jumps there: rain in blocks with straight edges.
- The shares of `Heat` sum to the kernel of a wind towards a heated area with friction over `L`. One scale alone, or a cap, ends the wind at one distance from the coast: a ribbon of rain along it.
- `Heat` SHALL show no trace of its lattice: around a round continent the divergence of the monsoon term stays within 20 % of the largest mean on a circle. Its convergence SHALL fall from 150 km inland on.
- A climate lattice coarser than 512 cells (tests) leaves out the scales with finer samples than its own.

#### Scenario: Windward and lee
- **WHEN** the field is built on 1 and 8 threads over a synthetic ridge across the wind and over the class source, and read across a face edge
- **THEN** the bytes agree for any thread count, the windward flank is wetter than the lee by a ratio above 1.5 on the ridge, more iterations change the annual precipitation by under 2 %, an interior far from the sea is drier than a coast at the same latitude, seasonality stays in `[0, 1]`, the aridity equals `P / PET`, and the value is continuous across a face edge

#### Scenario: The heat of the land
- **WHEN** the monsoon term of `Heat` is taken around a round continent of 2,500 km radius at a face's middle, off its axes and at a corner of the cube, and the climate of the ridge is built with it on 1 and 4 threads
- **THEN** its divergence on circles 1,800 to 3,200 km from the middle departs from the circle's mean by under 20 % of the largest mean (`Lattice`: by over 100 %), the convergence falls with every 150 km inland, land at 0, 2,500 and 9,000 m has the heat 1, 2 and 2.5, the bits agree for any thread count, the windward flank and the coast stay wetter, the monsoon blows onshore in summer and offshore in winter, and the rain is continuous across a face edge
