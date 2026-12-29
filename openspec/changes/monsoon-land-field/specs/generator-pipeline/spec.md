## MODIFIED Requirements
### Requirement: GEN-094 The plate mask and the uplift fields
The default class source SHALL compute, as pure functions of the seed and the direction:

Verify: A
Status: active
Source: ADR 0089 decision 3, ADR 0088/0089 accepted 2026-11-01; SPIKE-79 (14 plates, warp 0.35), SPIKE-80 (width variety, flanks, back-arc), SPIKE-91 (belt width, segments, rings); planner critiques of the preview (2026-11-01 and 2026-11-02, inbox #39 and #40); numerics review of the preview (the jumps at plate bisectors); the rounded foot: owner 2026-12-29

Note: GEN-123's uplift field (ADR 0103) may overtake the uplift part (lead, 2026-11-14).

Detail: - **Plates:** 14 centres and Euler-pole rotation vectors (rates 0.3 to 1.0, dimensionless) from a hash of the seed and a draw index; up to 64 draws (draw 0 the seed itself, then derived seeds) are scored by the share of land (8192 points of a Fibonacci sphere) that lies near a convergent margin, `(1 - smoothstep(150, 450 km, d)) smoothstep(0.05, 0.35, convergence)` of its two nearest plates, and the first draw with the highest score is kept, so that the belts stand on the continents (GEN-105); the direction warped by 0.35 times a two-octave fBm of frequency 1.3. A plate's **land share** is the fraction of its area that is land, from 2048 points of a Fibonacci sphere assigned by the warped direction's nearest centre.
- **Pairs:** the pairs (nearest, second), (nearest, third) and (second, third) of the three nearest centres of the warped direction, with angles `a1` to `a4` for the four nearest. Every term below is the largest over the pairs, each pair's term weighted by the product of its two plates' weights, a plate of rank `r` (1 to 3) weighing `smoothstep(0, 0.05 rad, a4 - a_r)` (so a plate has weight 0 where it trades places with the fourth, and two plates that trade places keep their weights), and for (second, third) also by `1 - smoothstep(0, 0.04 rad, a2 - a1)`. Each pair's term is symmetric in its two plates, so the mask is continuous where the nearest plate changes. (The pair's signed distance below is positive on the side of the plate with the lower index, which is what keeps the term continuous where the nearest plate changes.)
- **Margin distance** `d` of a pair: half the angular difference of its two centres' angles, times the body's radius. The preview uses 6,371 km; the bake SHALL read the body's radius from the definition (CON-11).
- **Convergence** of a pair: the difference of the two plates' velocities (rotation vector cross direction) against the unit margin normal (from the first towards the second centre, in the tangent plane), positive where they move towards each other.
- **Distances to the coast and to the coastal line:** the signed `(land depth - 0.10) / |gradient|` (`d_c`, positive inland of the line) and `land depth / |gradient|` for the coast, both of the smooth land depth (the continent stage without its detail octaves and islands, GEN-104: the full value's gradient changes several times over one lattice cell), the gradient by central differences of 0.004 rad along the axes x, y and z with the radial part removed (a first-order estimate, valid near the line, the gradient floored at 1e-9).
- **Core:** the larger of a belt `smoothstep(0.05, 0.35, convergence) max(0, 1 - |u - b| / W_b)` and a coastal belt `a o near smoothstep(0.05, 0.35, convergence) max(0, 1 - |d_c - b| / (0.8 W_b))`, times the strike factor. Here `u` is the signed distance to the margin of the pair (positive on the side of the plate with the lower index, so that it is continuous where the nearest plate changes), `d_c` the signed distance to the line at land depth 0.10, and `b = 120 km` times a two-octave fBm of frequency 3.0 in `[-1, 1]` bends the trace of the belt sideways. `W = 200 + 220 n` km with `n` a two-octave fBm of frequency 2.5 in `[0, 1]`; `W_b = max(125 km, W (0.55 + 0.45 s) (0.9 + 0.2 h))`, so that a belt tapers in width as well as in height towards the ends of its segment, never under 125 km (the coastal belt's half-width 0.8 W_b is at least 100 km). `a = smoothstep(0.38, 0.56)` of a two-octave fBm of frequency 0.9 in `[0, 1]`; `o = c_x (1 - c_y) + c_y (1 - c_x)` is 1 where one plate of the pair is oceanic and the other not, with `c = smoothstep(0.15, 0.40, land share)`; `near = 1 - smoothstep(250, 500 km, d)`. The coastal belt thus lies only where a convergent margin with an oceanic side is within a few hundred km. The strike factor is `s (0.45 + 0.55 h)`, with `s = smoothstep(0.25, 0.55, g)`, `g` a two-octave fBm of frequency 2.8 in `[0, 1]` (gaps between segments where it is low), and `h` a two-octave fBm of frequency 5.0 in `[0, 1]` (the height and width along the strike).
- **Foot:** each `max(0, t)` of the core (`t = 1 - |...| / W_b`, and of the coastal belt) is read as `footed(t, f)`: `t` from `f` on, `(t + f)^2 / (4 f)` between `-f` and `f`, 0 below. The slope of the belt then starts at 0 at its foot; nothing is lowered, and each term from `f` on keeps its bits. `f` is `BELT_FOOT`: 0 (the hard foot) with `MonsoonLand::Lattice`, `BELT_FOOT_ROUNDED` 0.3 with `MonsoonLand::Heat` (GEN-117), so that one switch changes both. The flank keeps the hard foot. Changing the switch raises `CLASS_SOURCE_VERSION` and `GLOBAL_VERSION`.
- **Flank:** the same terms at three times `W_b` (bent the same way), also times the strike factor (the mask exposes it as `strike`). **Old margin:** `(1 - smoothstep(-0.05, 0.15, convergence)) max(0, 1 - d / 300 km)`.
- **Back-arc:** for the pairs with the nearest plate: `smoothstep(0.7, 0.95, convergence) (1 - smoothstep(450, 700 km, d)) smoothstep(0, 150 km, d) smoothstep(0, 150 km, d1) smoothstep(0.1, 0.5, inland) smoothstep(-0.08, 0.08, share_nearest - share_other)`, `d1` the distance to the nearest margin: it is 0 at a margin and prefers the plate with the larger land share smoothly.
- **Hilly country:** `smoothstep(0.50, 0.76, c_h) smoothstep(0.1, 0.4, smooth land depth)`, `c_h` a three-octave fBm of frequency 2.2 in `[0, 1]` (hills away from the belts; the smooth depth, because the rough `inland` changes several times over one lattice cell).
- **Plateau field:** `smoothstep(0.45, 0.70, c) smoothstep(0.2, 0.6, inland) (1 - smoothstep(0.2, 0.6, max(flank, back-arc)))`, `c` a three-octave fBm of frequency 1.6.
Core, flank and old margin SHALL be multiplied by the coast gate `smoothstep(50, 300 km, distance to the smooth coast) smoothstep(0, 0.3, smooth land depth) smoothstep(0, 0.2, land depth)`, 0 where the smooth or the full land depth is not positive (no belt in the sea or on land the smooth coast does not hold; no belt stops at the coast in a step), where land depth is the continentalness minus the sea level and `inland` is the bake's `smoothstep(0.02, 0.35, land depth)` (`global.rs` `terrain`). The mask SHALL replace the range zone as the mountain strength. No gate of the mask SHALL switch over less than 100 km. The numbers here are start values (SPIKE-79, SPIKE-80, round 1 of the preview iteration); R7 tunes them. The planet-wide check of the belts is TEST-082.

#### Scenario: Pure and continuous
- **WHEN** the mask is evaluated on 1 and 8 threads, at points 1e-12 either side of cube edges and corners, and at points 1e-9 rad either side of a plate bisector
- **THEN** both runs give identical bits, the points either side of a cube edge differ by under 1e-9 in every term, and those either side of a bisector by under 1e-6 in core, flank, old margin, back-arc, plateau field and `e0` in km

#### Scenario: The rounded foot
- **WHEN** seed 14's belt is read from its crest at 24.62 S, 80.2 E eastward to the plain with a foot of 0 and of 0.3
- **THEN** the crest has the same bits, no point is lower with the rounded foot, the flank has the same bits, the sharpest turn of the slope over 50 km from 100 km off the crest on is under half the hard foot's, and a foot of 0 gives the bits of `max(0, t)`

### Requirement: GEN-117 The orographic climate
A relief-aware climate SHALL give, at a direction, a wind vector for two seasons, the annual precipitation (the two seasons' rain summed, read per point), the aridity `P / PET` (`PET = 300 + 45 T`, at least 150 mm) and a seasonality value in `[0, 1]`. It SHALL be built from the base elevation alone, never from a class weight, by a fixed number of order-independent iterations (f64 forcing, f32 lattices), the same bits for any thread count, never stored, and keyed by `OROGRAPHY_VERSION` and its lattice size. Precipitation SHALL be higher on a windward flank than on its lee. A class-source world's precipitation channel SHALL be this value clamped to 0 to 4,500 mm, with `GLOBAL_VERSION` bumped.

Verify: A
Status: active
Source: owner 2026-11-05, ADR 0104, SPIKE-102 F2 and F3; the heat of the land: owner 2026-12-28, 2026-12-29
Detail:
- The monsoon term blows towards the land in the summer hemisphere and away from it in winter. Two land fields give its direction and strength (`MonsoonLand`); a product uses `MONSOON_LAND`, today `Lattice`. Changing it raises `OROGRAPHY_VERSION` and `GLOBAL_VERSION`; it also sets the foot of the mountain belts (GEN-094).

| | `Lattice` | `Heat` |
|---|---|---|
| Source | share of land: 17 points within 1,000 km of each node, 64 cells a face edge | heat: share of land of a cell (4 points) times `1 + height / 6,000 m`, at most 2.5 |
| Averaged | once | at 6 scales: radius `R` 100 km to 3,200 km by octaves, five cells of its own samples each (512 to 16 a face edge, joined two by two), weight `(1 - (c / R)^2)^3` of the chord `c` |
| Gradient | differences of the bilinear read 510 km to each side | the weight's own derivative, summed with the share `s^2 exp(-s^2 / (2 L^2))`, `s^2 = R^2 / 10`, `L` 600 km |
| Strength | linear, capped at 3 per radian | linear, 1 at a straight low coast |
| Zonal bands | distance `abs(x)` from the thermal equator | `x tanh(x / 4 degrees)`, without the kink at 0 |

- A limit of `Lattice`: its gradient has a kink at every line of its lattice, so the convergence of the wind jumps there: rain in blocks with straight edges.
- The numbers of `Heat` are named constants of `generators::orography` with Earth as the default, as the climate's others; they become parameters with those (ADR 0108).
- `Heat` SHALL show no trace of its lattice: around a round continent the divergence of the monsoon term stays within 20 % of the largest mean on a circle. Its convergence SHALL fall from 150 km to 1,200 km inland.
- A climate lattice coarser than 512 cells (tests) leaves out the scales with finer samples than its own.

#### Scenario: Windward and lee
- **WHEN** the field is built on 1 and 8 threads over a synthetic ridge across the wind and over the class source, and read across a face edge
- **THEN** the bytes agree for any thread count, the windward flank is wetter than the lee by a ratio above 1.5 on the ridge, more iterations change the annual precipitation by under 2 %, an interior far from the sea is drier than a coast at the same latitude, seasonality stays in `[0, 1]`, the aridity equals `P / PET`, and the value is continuous across a face edge

#### Scenario: The heat of the land
- **WHEN** the monsoon term of `Heat` is taken around a round continent of 2,500 km radius at a face's middle, off its axes and at a corner of the cube, and the climate of the ridge is built with it on 1 and 4 threads
- **THEN** its divergence on circles 1,800 to 3,200 km from the middle departs from the circle's mean by under 20 % of the largest mean (`Lattice`: by over 100 %), the convergence falls with every 150 km inland, land at 0, 6,000 and 12,000 m has the heat 1, 2 and 2.5, the bits agree for any thread count, the windward flank and the coast stay wetter, the monsoon blows onshore in summer and offshore in winter, and the rain is continuous across a face edge
