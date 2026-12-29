## Why
The precipitation shows straight-edged blocks (owner, 2026-12-11; `docs/parking.md`, "Straight rain bands"). Cause: the monsoon term of GEN-117 takes the gradient of the land share by differences on a lattice of 64 cells a face, read bilinearly. That gradient has a kink at every lattice line. `run_season` takes the convergence of the wind, a second derivative, so it jumps at the lines, and forced condensation turns each jump into a rain edge.

The parking entry named the transport by the kinked wind. That is the smaller part: with the monsoon left in the wind and taken out of the convergence only, the median step on gentle land falls from 19 to 3 mm, as without a monsoon. A finer land lattice makes it worse (99 % step without mountains 1,057 against 400 mm at 256 cells): the 17 yes/no samples stay noisy and the differences grow.

A single smooth average of the land (the first version of this change, 1,200 km) removes the blocks and draws smooth ribbons instead: without mountains the rain of seed 1 peaks 500 to 600 km inland (1,980 mm against 1,500 mm nearer the coast). The wind of one scale ends at one distance from the coast, and its convergence gathers there. A larger radius spreads the ribbon and loses the shape of the land (owner, 2026-12-28).

## What Changes
- GEN-117: a second land field, `MonsoonLand::Heat`: the heat of the land averaged at six scales, with the gradient of the averages' own weight. The scales sum to the wind towards a heated area with friction, so the rain falls off from the coast. High land heats more (owner: variety from physical drivers, not from an artifact).
- With `Heat` the zonal bands lose the kink at the thermal equator, which draws a faint line of rain along 12 degrees north and south.
- It lands switched off (ADR 0118 point 2, routing rule 6): `MONSOON_LAND` stays `Lattice`, the output and `OROGRAPHY_VERSION` do not change (the pinned values hold).
- A separate change switches it on after the owner's look at the maps, with version 2, new pinned values and the goldens it moves, and removes `Lattice`.

## Measured
Production lattice (512), the class source, CPU, `Lattice` / `Heat`. "Without mountains": the same land at height 0, so only the wind makes structure. Step: the difference of the annual rain between neighbouring lattice cells on land. Variation: the spread of the rain at 300 to 1,000 km, in shares of its mean, within 54 degrees of the equator.

| Seed | Median step without mountains, mm | 99 % step, mm | Land mean, mm | Dry land (aridity under 0.5) | Variation | Land that changes by over a quarter |
|---|---|---|---|---|---|---|
| 14 | 15.6 / 3.1 | 401 / 163 | 996 / 956 | 10.1 / 12.0 % | 14.9 / 17.6 % | 26 % |
| 15 | 5.6 / 2.0 | 351 / 155 | 772 / 782 | 6.6 / 5.7 % | 13.2 / 15.3 % | 19 % |
| 1 | 26.4 / 3.1 | 434 / 178 | 1,153 / 1,109 | 8.9 / 10.5 % | 15.4 / 18.2 % | 35 % |

- Round continent (the test): `Lattice` 152 to 198 % off its circle's mean, `Heat` 9 to 10 %.
- The build of a production climate takes about 24 s instead of 12 s on 2 cores.

These numbers come from a lab build of the same source that is not in the repository.

## Impact
- Specs: GEN-117 modified.
- Code: `crates/generators/src/orography.rs`.
- Look, goldens, stores: none while it is off.

## Earth-specific values (ADR 0108 point 4)
Named constants of `generators::orography` with Earth as the default. No parameter of the world definition holds them yet; they are lifted with the climate's others (`docs/design/adr-a3-earth-audit.md`).

| Name | Default | Unit | Class and source |
|---|---|---|---|
| `HEAT_SCALES` | 6 | - | numerical: 100 to 3,200 km by octaves |
| `HEAT_RADIUS_M` | 100,000 | m | numerical: five cells of the climate's lattice at Earth's radius. The lattice is angular, so another radius needs it as an angle |
| `HEAT_REACH_M` | 600,000 | m | calibration, start value judged on the maps of seeds 1, 14 and 15 (atmosphere, rotation) |
| `HEAT_HEIGHT_M` | 2,500 | m | calibration, start value judged on the same maps (atmosphere) |
| `HEAT_MAX` | 2.5 | - | calibration, start value, as above |

## Not covered
- `HEAT_REACH_M`, `HEAT_HEIGHT_M` and `HEAT_MAX` are start values. High plateau edges get much rain: seed 1, 12 S, 40 W, an edge from 500 to 2,300 m, up to 4,900 mm against 900 mm today.
- A dry rim of about two lattice cells (40 km) stays on some dry coasts: the convergence is taken over 3 cells, and at the shore half of that is sea.
- Straight wet flanks remain where the base elevation has them (seed 14, 32 S, 79 E: a mountain belt with planar flanks and sharp edges). That is the base, not the climate.
