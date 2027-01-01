## MODIFIED Requirements
### Requirement: GEN-118 Shelf profile
The default class source SHALL give the ocean floor a continental shelf from the points of the field's coast (GEN-136): from every point the floor falls linearly to the shelf break, then down the continental slope to the deep floor, over widths that blend smoothly by the margin activity there and follow the land around it. The floor SHALL be the shallowest of these profiles and keep a minimum of water. Ground below sea level that no ocean reaches SHALL get a dry floor instead, above the lowest dry land of the body. Land SHALL be unchanged. Every depth, width and ramp SHALL be a validated field of `ShelfProfile`, by default the Earth preset below (ADR 0108); both versions change.

Verify: A
Status: active
Source: owner 2026-11-05 (planner inbox #83), SPIKE-102, ADR 0107, ADR 0108, planner inbox #84; the shelf by island size: owner 2026-12-30, its seams: owner 2026-12-31, ADR 0118; the dry floor: owner 2026-12-31, ADR 0041

Detail:
- Two sea floors (`SeaFloor`); a product uses `SEA_FLOOR`, `Points` since class source version 12. Changing it raises `CLASS_SOURCE_VERSION` and `GLOBAL_VERSION`.
- `Lattice`: one profile at the distance to the coast from the lattice (GEN-136), with a width by the margin alone; the floor fades in from the coast.
- `Points`: every coast point (GEN-136) carries its own profile, and the floor is the shallowest of them at the direction. No distance is stored on a lattice.
- `Points`, width: with `s` twice the share of land around the point (weight `(1 - (r / 150 km)^2)^2`; 1 at a long straight coast, near 0 at a small island), the shelf width is the margin's width times `sqrt(min(s, 1)) (1 + 0.4 max(s - 1, 0))`, at least 0.5 km, and the slope width the preset's times `0.35 + 0.65 sqrt(min(s, 1))`.
- `Points`, variation: the distance `x` km to a point counts as `x / f`. `f` is `sqrt(0.0038 u^(3/4) / depth)`, `depth` the sea's depth in the continent value and `u = sqrt(e^2 + 0.25)`, `e` the distance in km scaled to Earth's radius; it levels off towards 0.5 and 1.6 without a corner. Ground that nearly surfaces widens a shelf, deep ground narrows it.
- `Points`, basins: the floor beyond the slopes, and the end of every slope, is `1,500 + (abyssal - 1,500) smoothstep(0.02, 0.2, depth)` m deep: shallower between islands, the abyss in the open sea.
- `Points`, shoals: the floor does not lie under that depth times `smoothstep(0, 0.04, depth)`. This replaces the coast ramp; the minimum of water stays.
- `Points`, enclosed ground: a connected area below sea level under the ocean's least area (ADR 0041 point 2: 1 million km2 on Earth) lies dry. The areas are found on the samples of the coast points; no ground changes sides of the sea level. The least area is the body's (`body.<n>.sea.min_area_fraction`), and part of the store's key.
- `Points`, enclosed ground, known limit: the samples lie 2.4 km apart, the bake's vertices 0.6 km. A strait between the two can make an area dry here and ocean there, or the reverse. On seeds 1 and 14 no dry ground of the bake is missed, and 214 of 16 million reads are dry here only, none deeper than 173 m.
- `Points`, dry floor, after Earth's dry basins (Qattara, Turpan, Danakil, Lake Eyre): `least + (depth - least) x ramp x scarp x (1 - hills)`, `least` the least water of a sea at the place (5 m from a field depth of 0.01 on).
  - `depth`: per basin by the world's seed, evenly in the logarithm from 80 to 430 m, at most 3 m a km of the basin's width (the root of its area).
  - `ramp`: `1 - (1 - t)^2`, `t` the field's depth read off against the basin's low side, by 0.1 of its width and at most 50 km, over 0.7 of the basin's greatest field depth; at least 0.3 of the depth at the place, so that the ground falls where that read lies on land. One shore drops, the other rises slowly; the ground where `t` nears 1 is the pan.
  - on the ramp: rolling ground (wavelengths 70, 30, 13 and 6 km), and 5 benches where the ground is hard (places 110 km apart), from none in a basin 60 km wide to all of them at 160 km: in a smaller one their steps are narrower than the bake's lattice holds; hills in a part of the basins (90, 22 and 8 km).
  - no cut: with the Earth preset the ground of a basin is nowhere exactly level and has no edge. Two rules meet over a width (0.08 of `t`, 0.05 of the ramp); the rolling ground is `ramp x exp(rolling / (ramp + 0.15))`; a hill is `x^2 / (x^2 + 0.25^2)` of its noise above 0.42. An edge stored on the bake's lattice comes out as steps along the lattice.
  - `scarp`: `x^2 / (x^2 + h^2)`, `x` the field depth and `h` half of 0.012: 0 at the shore, towards 1 with the depth; times 0.35 to 1 by the same rule with `h` 0.015 at the place displaced by the coast's noise: bays and spurs.
  - an area too small for a sample: towards 20 m deep, half of it at a field depth of 0.01.
- `Points`, seams: a line where two shelves meet has no ruled course and no edge. The floor is read at a direction displaced by a noise (4 octaves from 48 km, each component at most 0.12 of the octave's wavelength, by the world's seed), as the mean of 12 reads of the formula within 4 km of it. Both fade to 0 at the coast by `depth / (depth + 0.01)`. The rounding stays under the finest wavelength of the continent value (31 km). No stored result is smoothed.

The Earth preset of `ShelfProfile`:

| Parameter | Earth default | Kind |
|---|---|---|
| break depth, abyssal depth | 130 m, 4,500 m | Earth state |
| active width, slope width | 30 km, 90 km | Earth state |
| passive width | 80 km | calibration (Earth's mean shelf width, about 80 km; tuned so that the share of the ocean under 200 m is of Earth's order on a coast longer than Earth's) |
| active within (distance), active convergence | 150 to 450 km, 0.05 to 0.35 | calibration |
| coast lattice cells, coast ramp (land depth) | 512, 0.01 | calibration |
| minimum water, its ramp | 5 m, 0.01 | calibration |
| land reach, least shelf, least slope share, bay widening (`Points`) | 150 km, 0.5 km, 0.35, 0.4 | calibration |
| typical depth at 1 km (`Points`) | 0.0038 | measured on the continent value of seeds 14 and 1 |
| variation, cone depth (`Points`) | 0.5 to 1.6, 0.04 | calibration |
| basin depth and its range (`Points`) | 1,500 m, 0.02 to 0.2 | calibration on ETOPO1: Bahamas, Bohol Sea, basins off California |
| dry floor: depth, least ocean | 80 to 430 m, 0.196 % of the sphere | Earth state (shore of the Dead Sea; ADR 0041) |
| dry floor: depth a km of width, shift, far side, pan, scarp, benches and their weight, rolling, hills | 3 m, 0.1 and at most 50 km, 0.3, 0.7, 0.012, 5 and 0.7, 1, 1 | calibration on GEBCO 2021: Qattara, Turpan, Danakil, Lake Eyre |
| dry floor: wavelengths of the rolling ground, the hills and the hard places | 70, 30, 13, 6 km; 90, 22, 8 km; 110 km | look |
| dry floor: ground too small for a sample, its ramp | 20 m, 0.02 | numerical |
| dry floor: widths of a basin between which the benches set in | 60 to 160 km | numerical |
| wandering, its share, rounding, their fade at the coast (`Points`) | 48 km, 0.12, 4 km, 0.01 | calibration |

#### Scenario: Profile
- **WHEN** the profile is read at 0 km, at the shelf width, at the foot of the slope and beyond, and along a walk of quarter-km steps
- **THEN** the floor is 0 at the coast, minus the break depth at the shelf width, minus the abyssal depth at the foot of the slope and beyond, never rises seaward, and has no step over 20 m in a quarter km

#### Scenario: Margin type
- **WHEN** the active weight is 0, 1 and between, far from any margin, and at a non-converging margin
- **THEN** the width is the passive value at 0 and the active value at 1 with a smooth blend and no switch, and a coast far from a margin or at a non-converging one is passive

#### Scenario: The field
- **WHEN** the field is sampled over the sphere
- **THEN** land is bit-identical to the field before the shelf (pinned points), the sea is between the abyssal depth and 0, the share of the ocean shallower than 200 m is of Earth's order, the abyss is reached, and at every coast of the field the floor meets the land within 5 m

#### Scenario: Parameters
- **WHEN** a parameter set has a non-positive or non-finite depth or width, a break not above the abyssal plain, a ramp with equal or reversed edges, or cells that are not a power of two
- **THEN** construction refuses it, and so it does for the `Points` parameters: a length, share or depth that is not positive and finite (the wandering share and the rounding may be 0: no wandering, no rounding), a slope share over 1, a negative bay widening, a variation whose limits do not lie on both sides of 1, a basin above the shelf break or under the abyssal plain, a basin range without two ordered edges, a wandering share under 0 or over 0.2, a negative rounding, or for the dry floor a length, depth, wavelength or number of benches that is not positive and finite, ground too small for a sample or a least water deeper than the deepest basin, a shallowest basin deeper than the deepest, bench widths that are not two ordered ones from 0 on, a share outside 0 to 1, or a rolling over 2

#### Scenario: The preview
- **WHEN** `generate --shelf-preview DIR [--seed N | --world F] [--km N]` is run, and combined with another generate command or with `--world` and `--seed`
- **THEN** it writes the bathymetry map, a passive and an active coast region at 2 km and 10 km and `shelf.txt` (the shelf share of the ocean, and by margin type the distance from the coast of the field to the shelf break p10, p50 and p90 and to the foot of the slope p50, against Earth's), and refuses the combinations, naming them

#### Scenario: Island size
- **WHEN** the floor of `Points` is read off the beach of a lone round island of 4, 10, 30 and 400 km radius
- **THEN** the shelf break lies farther out by a factor above 1.5 from each size to the next, under 10 km at 4 km, under 25 km at 10 km, and between 60 and 110 km at 400 km

#### Scenario: Margin and variation
- **WHEN** the shelf of an island of 60 km radius is read with `Points`, without wandering and rounding, at an active margin, over a shoal of 0.6 and over ground of 1.8 times the usual depth
- **THEN** the active shelf has the ratio of the active to the passive width, the shoal widens the shelf by over 20 % and the deep ground narrows it by over 20 %

#### Scenario: Bays, basins and other radii
- **WHEN** without wandering and rounding the shelf of a round sea of 120 km radius is read with and without the bay widening, the floor without a coast over the field's depth, and an island of 30 km radius on a planet of 3,000 km radius
- **THEN** the widening makes the shelf wider by 4 to 40 %, the floor falls from about 1,500 m to the abyss with the field and never rises, and the island's shelf is within 8 % of its width on Earth's radius

#### Scenario: Enclosed ground
- **WHEN** a sea of 500 km radius lies in a planet of land, with Earth's least ocean and with a smaller one, an area too small for a sample is read, a basin covers a cube corner with and without a channel to the ocean, and a noise's areas are compared with the bake's ocean rule (GEN-022) on the same samples
- **THEN** the sea is one dry basin above -430 m everywhere, or an ocean of over 4,000 m; the small area is at most 20 m deep; the basin is one area and the channel makes it ocean; and no sample below sea level differs from the bake's rule

#### Scenario: Dry floor
- **WHEN** 20 round basins of 150 km radius are cut in 12 directions without noise, 40 with it, the dry ground of the default source is read at pairs of places 9 m apart, and its bend over 120 m on the lines of the samples the basins are found on and half a cell beside them
- **THEN** along the low side the way from one shore to half the depth is over twice that from the other; the basins' depths range from under 130 to over 300 m; 32 to 72 % of the ground, as on Earth, is deeper than half the depth; the shore stays at 0; nothing reaches -430 m or rises above 0; no pair differs by 5 m; no km of the cuts is level, and no slope changes by 0.0003 within 1 m; the bend, counted up to 0.2 m a place, on the lines is 0.8 to 1.25 times that beside them; and in a basin wide enough to hold its axis the floor has no step there

#### Scenario: Seams
- **WHEN** the slopes of two islands meet, with and without the wandering and the rounding
- **THEN** the change of slope over 1 km across the line is under 0.4 of the unrounded one, the line's positions across its straight course spread over more than 1.5 km within 40 km, and another seed moves it by over 0.5 km somewhere

#### Scenario: The switch
- **WHEN** a source with `Points` is compared with the default source over the sphere
- **THEN** the default is `Points`, land is bit-identical, the sea is between the abyssal depth and 0, the share of the ocean shallower than 200 m is of Earth's order, the floor has no jump, and it meets the land within 5 m at a coast

### Requirement: GEN-136 Coast distance lattice
The class source SHALL find the coast of its own field as points: the sea-level crossings of the continent value between neighbouring samples. For `SeaFloor::Lattice` and the shelf preview it SHALL read the distance to the coast from a lattice over the cube faces: per node the signed distance to the nearest crossing on the lattice's cell edges (sea positive, land negative, at most a cap of the widest shelf plus the slope) and the margin activity there, by a bounded search; that read SHALL be bilinear and continuous across face edges. Both SHALL be built on the first read, with bytes that do not depend on the thread count. The distance SHALL not read the field's gradient.

Verify: A
Status: active
Source: planner inbox #84, #89, GEN-118, ADR 0107, ADR 0108

Detail:
- The samples: a cell of the lattice (GEN-118's cells) with a corner within 0.05 of sea level in the continent value, or with land and sea among its corners, is divided in quarters down to an eighth of its edge, its half and its quarter by the same rule within 0.025 and 0.0125, and every sign change on an edge between two samples is a coast point.
- An index over the lattice's cells lists the points that can decide the floor in a cell. It SHALL drop only points that never decide: a read has the bits of one over every point. It is built in blocks of 4 x 4 cells on their first read. It marks the cells no point reaches even from a displaced direction; there the floor is the open sea's.

#### Scenario: Exactness
- **WHEN** the field is a circular island and the lattice is read at points within the cap
- **THEN** the distance equals the arc to the island's edge within a quarter of a cell

#### Scenario: Sign, cap and no coast
- **WHEN** a point lies on land, in the sea, beyond the cap, or the world has no coast
- **THEN** the distance is negative, positive, the cap, or the cap with activity 0

#### Scenario: Continuity and threads
- **WHEN** the lattice is read at two directions 6 m apart across the sphere, and built on 1 and 5 threads
- **THEN** the read changes by under 0.01 and the bits are the same

#### Scenario: Parameters
- **WHEN** the cell count is not a power of two
- **THEN** construction refuses it

#### Scenario: Small islands
- **WHEN** an island of 4 km radius lies between the nodes of the lattice, and when a field nearly surfaces without a coast point
- **THEN** the floor of `Points` leaves the beach without a step over 60 m in 100 m and is shelf 2 km out, and without a point it meets sea level at depth 0 and leaves it gently

#### Scenario: The index of the points
- **WHEN** the floor of `Points` is read over islands of unlike size close together, and from a lone coast point beyond a cell's tip at every cube corner, through the index and over every point, over 200 points of random widths at a cube corner, an edge and elsewhere on four radii, a cell marked as open sea or just out of a point's reach is read with and without its mark, and a build on 1 and 5 threads is compared
- **THEN** the bits are the same, those of the mark to 1e-9 m

### Requirement: GEN-197 The hill band's amplitude and the landform driver
The amplitude SHALL be `30 + 145 smoothstep(0, 0.25, m) + 825 smoothstep(0.25, 0.7, m)` m for the mountain strength `m = landform x (0.25 + 0.75 ridge)`. `global::landform(seed, d)` SHALL be the range-zone strength times the distance from the coarse coast (`smoothstep(0.02, 0.35, depth)` of the coarse continent value of GEN-104, whose rough full coast the driver's lattice could not hold; the driver is 0 at the coarse coast, not exactly at the full value's), in `[0, 1]`, a pure function of the seed and the direction that does not read the band.

Verify: A
Status: active
Source: GEN-064 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: By landform
- **WHEN** land with landform under 0.02 and land with landform over 0.5 are compared
- **THEN** the plains carry at most 40 m and the mean band of the ranges is at least eight times the plains'

#### Scenario: Known answers
- **WHEN** the landform driver is read at four fixed directions
- **THEN** its bits are the pinned ones (GLOBAL_VERSION 10, the version of the recorded answers)

### Requirement: GEN-198 The hill band's clamp, driver and version
The bake's elevation clamp and the field's `max_abs_height_m` SHALL stay as they are while the highest base and range (6200 m) plus `HILL_BAND_MAX_M` stay below the clamp. The hill band's mountain strength SHALL read the same driver. `GLOBAL_VERSION` SHALL be 10, the code's current value (6 was the continent stage, GEN-104; ADR 0006: the constant's own comment keeps the history of the bumps).

Verify: A
Status: active
Source: GEN-064 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: The clamp
- **WHEN** 40,000 directions spread over the sphere are sampled
- **THEN** the elevation never exceeds the clamp, and the highest base plus range plus the band is below it
