## Why
The precipitation shows straight-edged blocks (owner, 2026-12-11; `docs/parking.md`, "Straight rain bands"). Cause: the monsoon term of GEN-117 takes the gradient of the land share by differences on a lattice of 64 cells a face, read bilinearly. That gradient has a kink at every lattice line. `run_season` takes the convergence of the wind, a second derivative, so it jumps at the lines, and forced condensation turns each jump into a rain edge.

The parking entry named the transport by the kinked wind. That is the smaller part: with the monsoon left in the wind and taken out of the convergence only, the median step on gentle land falls from 19 to 3 mm, as without a monsoon. A finer land lattice makes it worse (99 % step without mountains 1,057 against 400 mm at 256 cells): the 17 yes/no samples stay noisy and the differences grow.

## What Changes
- GEN-117: a second land field, `MonsoonLand::Smooth`: the share of land as a smooth weighted mean, its gradient from the weight's own derivative. It lands switched off (ADR 0118 point 2, routing rule 6): `MONSOON_LAND` stays `Lattice`, the output and `OROGRAPHY_VERSION` do not change (the pinned values hold).
- A separate change switches it on after the owner's look at the maps, with version 2, new pinned values and the goldens it moves, and removes `Lattice`.

## Measured
Production lattice (512), the class source, CPU. "Without mountains": the same land at height 0, so only the wind makes structure. Step: the difference of the annual rain between neighbouring lattice cells on land.

| Seed | Median step without mountains, mm, Lattice / Smooth | 99 % step, mm | Land mean, mm | Land that changes by over a quarter |
|---|---|---|---|---|
| 14 | 15.6 / 4.7 | 401 / 95 | 996 / 972 | 25 % |
| 15 | 5.6 / 2.8 | 351 / 103 | 772 / 796 | 18 % |
| 1 | 26.4 / 6.6 | 434 / 111 | 1,153 / 1,130 | 32 % |

- Round continent (the test): `Lattice` 152 to 198 % off its circle's mean, `Smooth` 7 to 9 %.
- Dry land (aridity under 0.5): seed 14 10.1 to 11.7 %, seed 15 6.6 to 6.4 %, seed 1 8.9 to 10.3 % of land.
- 128 cells for the samples or 256 for the gradient change the 99 % step by at most 1 mm.
- The build takes no longer.

These numbers come from a lab build of the same source that is not in the repository.

## Impact
- Specs: GEN-117 modified.
- Code: `crates/generators/src/orography.rs`.
- Look, goldens, stores: none while it is off.

## Not covered
- `LAND_RADIUS_M` (1,200 km) is a start value; it sets the width of the wet belts along coasts.
- Straight wet flanks remain where the base elevation has them (seed 14, 32 S, 79 E: a mountain belt with planar flanks and sharp edges). That is the base, not the climate.
