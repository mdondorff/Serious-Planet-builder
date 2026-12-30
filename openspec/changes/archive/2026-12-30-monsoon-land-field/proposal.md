## Why
The precipitation shows straight-edged blocks (owner, 2026-12-11; `docs/parking.md`, "Straight rain bands"). Cause: the monsoon term of GEN-117 takes the gradient of the land share by differences on a lattice of 64 cells a face, read bilinearly. That gradient has a kink at every lattice line. `run_season` takes the convergence of the wind, a second derivative, so it jumps at the lines, and forced condensation turns each jump into a rain edge.

The parking entry named the transport by the kinked wind. That is the smaller part: with the monsoon left in the wind and taken out of the convergence only, the median step on gentle land falls from 19 to 3 mm, as without a monsoon. A finer land lattice makes it worse (99 % step without mountains 1,057 against 400 mm at 256 cells): the 17 yes/no samples stay noisy and the differences grow.

A single smooth average of the land (the first version of this change, 1,200 km) removes the blocks and draws smooth ribbons instead: without mountains the rain of seed 1 peaks 500 to 600 km inland (1,980 mm against 1,500 mm nearer the coast). The wind of one scale ends at one distance from the coast, and its convergence gathers there. A larger radius spreads the ribbon and loses the shape of the land (owner, 2026-12-28).

## What Changes
- GEN-117: a second land field, `MonsoonLand::Heat`: the heat of the land averaged at six scales, with the gradient of the averages' own weight. The scales sum to the wind towards a heated area with friction, so the rain falls off from the coast. High land heats more (owner: variety from physical drivers, not from an artifact).
- GEN-094: with `Heat` the foot of a mountain belt is rounded over 0.3 of its half-width (`BELT_FOOT_ROUNDED`). Today a belt is a tent with a corner at its foot, and rain that follows the slope has a step there: seed 14, 26.6 S, 85 E, from 1,569 to 318 mm within 56 km. One switch for both (owner, 2026-12-29).
- With `Heat` the zonal bands lose the kink at the thermal equator, which draws a faint line of rain along 12 degrees north and south.
- It lands switched off (ADR 0118 point 2, routing rule 6): `MONSOON_LAND` stays `Lattice` and `BELT_FOOT` with it 0; the output, `OROGRAPHY_VERSION` and `CLASS_SOURCE_VERSION` do not change (the pinned values hold).
- A separate change switches it on after the owner's look at the maps, with `OROGRAPHY_VERSION` 2, `CLASS_SOURCE_VERSION` 12 and `GLOBAL_VERSION` raised, new pinned values, the planet-wide belt checks (TEST-082) and the goldens it moves (`LITHOLOGY_VERSION` and `UPLIFT_VERSION` too, as their province terms read the core), and removes `Lattice` and the hard foot.

## Measured
Production lattice (512), the class source, CPU, `Lattice` with the hard foot / `Heat` with the rounded one. "Without mountains": the same land at height 0, so only the wind makes structure. Step: the difference of the annual rain between neighbouring lattice cells on land. Variation: the spread of the rain at 300 to 1,000 km, in shares of its mean, within 54 degrees of the equator.

| Seed | Median step without mountains, mm | 99 % step, mm | Land mean, mm | Dry land (aridity under 0.5) | Variation | Land that changes by over a quarter |
|---|---|---|---|---|---|---|
| 14 | 15.6 / 3.1 | 401 / 163 | 996 / 919 | 10.1 / 11.8 % | 14.9 / 16.3 % | 25 % |
| 15 | 5.6 / 2.0 | 351 / 155 | 772 / 757 | 6.6 / 5.5 % | 13.2 / 14.0 % | 19 % |
| 1 | 26.4 / 3.1 | 434 / 178 | 1,153 / 1,060 | 8.9 / 10.8 % | 15.4 / 16.3 % | 33 % |

- Round continent (the test): `Lattice` 152 to 198 % off its circle's mean, `Heat` 6 to 10 %.
- The build of a production climate takes about 25 s instead of 13 s on 2 cores; the rounded foot has no measurable share in it.
- The rounded foot, seed 14 (routing at 10 km without erosion): 4 % of the land rises by more than 5 m; 0.9 % of it drains to another mouth; rivers over 100 m3/s move by more than 25 km on 0.5 % of their length, 8 % in the foot zones. It reaches the rivers through the ground, hardly through the rain. The new rain changes the river water that reaches the sea by -12 %.

These numbers come from a lab build of the same source that is not in the repository.

## Impact
- Specs: GEN-094 and GEN-117 modified.
- Code: `crates/generators/src/orography.rs`, `crates/generators/src/classes.rs`.
- Look, goldens, stores: none while it is off.

## Earth-specific values (ADR 0108 point 4)
Named constants of `generators::orography` and `generators::classes` with Earth as the default. No parameter of the world definition holds them yet; they are lifted with the climate's others (`docs/design/adr-a3-earth-audit.md`).

| Name | Default | Unit | Class and source |
|---|---|---|---|
| `HEAT_SCALES` | 6 | - | numerical: 100 to 3,200 km by octaves |
| `HEAT_RADIUS_M` | 100,000 | m | numerical: five cells of the climate's lattice at Earth's radius. The lattice is angular, so another radius needs it as an angle |
| `HEAT_REACH_M` | 600,000 | m | calibration, start value judged by the author on the maps of seeds 1, 14 and 15 (atmosphere, rotation) |
| `HEAT_HEIGHT_M` | 6,000 | m | calibration, start value judged by the author on the same maps (atmosphere); 2,500 draws a hard line of 4,900 mm along a plateau edge |
| `HEAT_MAX` | 2.5 | - | calibration, start value, as above |
| `BELT_FOOT_ROUNDED` | 0.3 | - | shape, start value: 0.15 leaves half of the step in the rain |

## Not covered
- For the switch-on: `the_valley_floors_keep_their_relief_against_the_old_rule_and_the_first_floor_fails_the_bar` (GEN-215) reads 0.797 against its bar of 0.8 with the switch on (0.81 off; a stand-in `libm`). The bar stays (CON-31): the cause is looked for first.
- `HEAT_REACH_M`, `HEAT_HEIGHT_M` and `HEAT_MAX` are start values. High plateau edges get more rain: seed 1, 12 S, 40 W, an edge from 500 to 2,300 m, up to 2,400 mm.
- A dry rim of about two lattice cells (40 km) stays on some dry coasts: the convergence is taken over 3 cells, and at the shore half of that is sea.
- The belts keep their even slopes and their sharp crest; only the foot changes. After erosion a river at a belt's foot can take another course (seed 14, face 1, cells 8352-8543 x 768-959: the main river leaves south instead of west).
