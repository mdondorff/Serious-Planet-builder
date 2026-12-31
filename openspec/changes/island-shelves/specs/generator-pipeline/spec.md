## MODIFIED Requirements
### Requirement: GEN-118 Shelf profile
The default class source SHALL give the ocean floor a continental shelf: from the coast of the field the floor falls linearly to the shelf break over a width that blends smoothly between a passive and an active value by the margin activity at that coast, then down the continental slope to the abyssal depth. The distance to the coast and the margin activity SHALL be read from the coast lattice (GEN-136); the floor SHALL fade in from the coast and keep a minimum of water. Land SHALL be unchanged. Every depth, width and ramp SHALL be a validated field of `ShelfProfile` with the Earth preset below as default (ADR 0108); both versions change.

Verify: A
Status: active
Source: owner 2026-11-05 (planner inbox #83), SPIKE-102, ADR 0107, ADR 0108, planner inbox #84; the shelf by island size: owner 2026-12-30, its seams: owner 2026-12-31, ADR 0118

Detail:
- Two sea floors (`SeaFloor`); a product uses `SEA_FLOOR`, `Points` since class source version 12. Changing it raises `CLASS_SOURCE_VERSION` and `GLOBAL_VERSION`.
- `Lattice`: the statement above.
- `Points`: every coast point (GEN-136) carries its own profile, and the floor is the shallowest of them at the direction. No distance is stored on a lattice.
- `Points`, width: with `s` twice the share of land around the point (weight `(1 - (r / 150 km)^2)^2`; 1 at a long straight coast, near 0 at a small island), the shelf width is the margin's width times `sqrt(min(s, 1)) (1 + 0.4 max(s - 1, 0))`, at least 0.5 km, and the slope width the preset's times `0.35 + 0.65 sqrt(min(s, 1))`.
- `Points`, variation: the distance `x` km to a point counts as `x / f`. `f` is `sqrt(0.0038 u^(3/4) / depth)`, `depth` the sea's depth in the continent value and `u = sqrt(e^2 + 0.25)`, `e` the distance in km scaled to Earth's radius; it levels off towards 0.5 and 1.6 without a corner. Ground that nearly surfaces widens a shelf, deep ground narrows it.
- `Points`, basins: the floor beyond the slopes, and the end of every slope, is `1,500 + (abyssal - 1,500) smoothstep(0.02, 0.2, depth)` m deep: shallower between islands, the abyss in the open sea.
- `Points`, shoals: the floor does not lie under that depth times `smoothstep(0, 0.04, depth)`. This replaces the coast ramp; the minimum of water stays.
- `Points`, enclosed ground: a connected area below sea level under the ocean's least area (ADR 0041 point 2: 1 million km2 on Earth) lies dry and gets no ocean floor. Its floor `h` m deep becomes `h c / (h + c)`, `c` 430 m: the ground near its shore stays, nothing reaches `c`. The areas are found on the samples of the coast points; no ground changes sides of the sea level.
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
| depth of enclosed dry ground stays under, least ocean (`Points`) | 430 m, 0.196 % of the sphere | Earth state (shore of the Dead Sea; ADR 0041) |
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
- **THEN** construction refuses it, and so it does for the `Points` parameters: a length, share or depth that is not positive and finite (the wandering share and the rounding may be 0: no wandering, no rounding), a slope share over 1, a negative bay widening, a variation whose limits do not lie on both sides of 1, a basin above the shelf break or under the abyssal plain, a basin range without two ordered edges, a wandering share under 0 or over 0.2, a least ocean over the sphere, or a negative rounding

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
- **WHEN** a sea of 500 km radius lies in a planet of land, with Earth's least ocean and with a smaller one, a basin covers a cube corner with and without a channel to the ocean, and a noise's areas are compared with the bake's ocean rule (GEN-022) on the same samples
- **THEN** the sea is dry and above -430 m everywhere, or an ocean of over 4,000 m; the basin is one area and the channel makes it ocean; and no sample below sea level differs from the bake's rule

#### Scenario: Seams
- **WHEN** the slopes of two islands meet, with and without the wandering and the rounding
- **THEN** the change of slope over 1 km across the line is under 0.4 of the unrounded one, the line's positions across its straight course spread over more than 1.5 km within 40 km, and another seed moves it by over 0.5 km somewhere

#### Scenario: The switch
- **WHEN** a source with `Points` is compared with the default source over the sphere
- **THEN** the default is `Lattice`, land is bit-identical, the sea is between the abyssal depth and 0, the share of the ocean shallower than 200 m is of Earth's order, the floor has no jump, and it meets the land within 5 m at a coast

### Requirement: GEN-136 Coast distance lattice
The class source SHALL read the distance to the coast of its own field from a lattice over the cube faces: per point the signed distance to the nearest sea-level crossing of the continent value (sea positive, land negative, at most a cap of the widest shelf plus the slope) and the margin activity at that crossing. The crossings SHALL be found on the lattice's cell edges, the nearest by a bounded search; the read SHALL be bilinear and continuous across face edges. The lattice SHALL be built on the first read and its bytes SHALL not depend on the thread count. The distance SHALL not read the field's gradient.

Verify: A
Status: active
Source: planner inbox #84, #89, GEN-118, ADR 0107, ADR 0108

Detail:
- With `SeaFloor::Points` (GEN-118, switched off) the coast is a set of points instead: a cell of the lattice with a corner within 0.06 of sea level in the continent value, or with land and sea among its corners, is sampled 8 times finer, and every sign change on an edge between two samples is a coast point.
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
