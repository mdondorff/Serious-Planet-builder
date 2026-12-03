## ADDED Requirements

### Requirement: GEN-203 Cap bounds over a small cap are tight
Over a cap well inside one face whose box is a few cells wide, the eroded field's height bounds SHALL take the base, the layer's change and the pinned term (GEN-187), each intersected with its earlier range (GEN-016, GEN-102, GEN-187): the C1 base read and the monotone layer read at the points of fixed grids over the box, plus and minus the read's slope bound times the spacing; the pinned term square by square of fixed grids, the detail's noise bounds over a square less the interpolant at its corners. Every grid the box is narrow enough for SHALL be taken, so the bounds hold and nest (LOD-012). Another cap keeps the earlier ranges, save the crease band's blend (Detail).

Verify: A
Status: active
Source: Lead 2026-12-02 (S-Erosion-6 E4: tight LOD height bounds, owner 2026-12-02), ADR 0028 point 3, ADR 0074, GEN-102, GEN-187, LOD-008, LOD-012

Detail:
- the box is the cap's face coordinates widened by 2 per radian (`FACE_LIPSCHITZ`) in cells; interior means 3.5 cells of the layer from the face's edge, and 3 lattice cells at the low edge and 4 at the high edge for the bake (no cross-fade, no ghost, no clamp);
- the grids are the multiples of a spacing in cells (not grids of the cap): the base 1/8, 1/32, 1/128 and 1/512 (a box of at most 12 spacings), the layer 1/8, 1/32 and 1/128 (the same), and for a box of at most 3 cells the range of the layer cells the reads lie between;
- the base read's slope is at most `C1_SLOPE_IN_FACE` (1.875: 1.5, the largest sum of the Catmull-Rom derivative's weights, times 1.25, the largest sum of the row weights) times the largest difference of adjacent samples along each axis in its window; only the C1 base (the eroded field's) takes the grids, the terrain field's bilinear base keeps its range;
- the layer read's slope is at most `READ_SLOPE_FACTOR` (4) times the largest difference of two touching cells of its window: a monotone cubic's slope is at most 2 times its segment's difference, the harmonic slope's partials sum to at most 1.6 (peak 1.5908), and 2 + 2 (4 / 27) 4 1.6 = 3.9;
- the pinned term over a box that meets at most 2 x 2 layer cells and at most 8 squares of a grid of 1/8, 1/16, 1/32, 1/64 or 1/128 cell: per square the detail's range (the cap's amplitude intervals times the noise bounds over the cap that holds the square, radius `(pi / 4)(1 + w^2) sqrt(2) s / n`, `w` the tangent of the far corner's face angle) less the bilinear interpolant's extremes at the square's corners, the union over the squares, the grids' ranges intersected; the centre details are read as the field reads them (GEN-187); a box meeting 3 x 3 centres without squares takes the least and greatest centre of the interpolant;
- the crease band's blend `(1 - s) a + s b` takes the extremes at the corners of the intervals of its share, the plain and the banded detail, for every cap that reaches the blend (the share is nondecreasing in the base elevation);

#### Scenario: Small caps
- **WHEN** random caps of 1e-7 to 1e-3 rad, on face edges and at a cube corner too, are bounded over a synthetic bake and layer, each with caps inside it
- **THEN** every sampled height lies in the bounds, the inner bounds lie in the outer's within `MONOTONE_SLACK_M`, and the median bound of a 6 m cap is under 5 m wide

#### Scenario: The slope constants
- **WHEN** the partials of the harmonic slope are swept and the cubic read's slope is taken over adversarial 4 x 4 stencils
- **THEN** the partials sum to at most 1.6 and the slope is at most `READ_SLOPE_FACTOR` times the largest touching difference

## MODIFIED Requirements

### Requirement: GEN-102 Cap bounds read the layer's pyramid
The field's height bounds over a cap SHALL take the layer's part from the layer's min/max pyramid (STRM-066), narrowed over a small cap by GEN-203:
- the nodes the cap reaches, widened by 4 cells (2 for the stencil, 2 for the cross-fade at a cube edge), on every face it touches; a node wholly inside is taken whole;
- below the 32-cell blocks only for a cap of at most 8 cells' radius, down to nodes of 2 cells;
- a cap that reaches more than 36 tiles takes the layer's global range;
- the layer adds the product of that range and the coast fade's interval over the cap's base elevation (GEN-113).

Verify: A
Status: active
Source: ADR 0088 points 3 and 8, ADR 0088/0089 accepted 2026-11-01; SPIKE-82, SPIKE-83 (the steep classes plan to level 18 with no capped tile, 2.5-4 us per lookup)

Detail: With the relief channels on the bounds SHALL also take:
- the channels' range `[k_min, k_max, m_min, m_max]` over the cap: the union of the ranges of the blocks the cap touches, from a pyramid of the block ranges (a node wholly inside the cap is taken whole), and for a block the cap only touches the min and max of the lattice points of the nodes of 2 cells it touches;
- the base `m + k (e - m) + k detail` over the intervals of `e`, `m`, `k` and the detail (products of intervals, a sound bound that ignores the correlation of `e` and `m`);
- the planet-wide bound `max|1 - k| max|m| + k_max (max|e| + max|detail|)`, from `(1 - k) m + k (e + detail)`.
Because each pyramid level holds the range of the levels below and of the nodes, the bounds of nested caps SHALL nest (LOD-012). The plan check at production parameters is TEST-083.

#### Scenario: Sound and nested
- **WHEN** 20,000 random caps of radius 1e-6 to 0.01 rad over a synthetic layer are bounded, rims and face edges included, each with a nested cap inside it
- **THEN** every sampled height lies in its cap's bounds, and each inner cap's bounds lie within its outer cap's (within LOD-012's slack)

### Requirement: GEN-109 The crease band
`with_crease_band(CreaseBand)` MAY drop a field's crease octaves above the erosion layer's grid (ADR 0098):
- it works with or without the relief channels (without them `k` is 1 and `m` is not read); without the call the field is today's, bit for bit;
- an octave of at most `near` layer cells (2) keeps its weight, one of `far` (4) or more is dropped, between them a smoothstep in the log of its cell;
- above the sea level it blends in over `blend_m` (200 m); below it the creases are today's;

Verify: A
Status: active
Source: ADR 0098 (owner, 2026-11-03), ADR 0088 points 2 and 5, GEN-099; the channels optional: planner 2026-11-04 (the layer sits on the lattice read at `k` 1)

Detail: - the bounds take the weighted octaves, and where a cap reaches the blend the extremes at the corners of the intervals of the share, the plain and the banded detail (a convex blend, for every cap, GEN-203);
- the band enters the keys and the implementation id, not the field version.

#### Scenario: Off
- **WHEN** the field has the relief channels on or off and the call is not made, or the band keeps every octave, or its sea level is above every ground
- **THEN** every height equals today's field's to the bit, with and without the C1 base

#### Scenario: The weights
- **WHEN** the weight is read at 2 cells, 4 cells, their geometric mean and everything between and beyond
- **THEN** it is 1, 0 and 0.5, non-increasing, and the octaves of the Earth keep octaves 7 to 11, drop octaves 0 to 5 and weigh octave 6 below 0.02

#### Scenario: The sea floor, the land and the shore
- **WHEN** heights are read where the base is below the band's sea level, and along a line across a shore with a blend of 200 m and of 0
- **THEN** the first equal today's field's to the bit, most of the land's differ, and the largest step per half metre across the shore is a third of the hard step's or less, and under 3 m

#### Scenario: Bounds
- **WHEN** random caps, caps on cube edges and caps that reach the blend are bounded, and nested caps are compared
- **THEN** every height, also rounded to f32, lies within its bounds, the width of a cap on land is no more than today's, and an inner cap's bounds lie within the outer cap's, on both bases

#### Scenario: Keys
- **WHEN** the band's cell, cells, sea level or blend change, or it is switched on with and without the relief channels, and the relief channels are asked for after the band
- **THEN** the inputs hash and the implementation id differ (`+band` without the channels), the late call is refused, and a batch and every thread count give the single reads' bits
