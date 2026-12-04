## MODIFIED Requirements

### Requirement: GEN-203 Cap bounds over a small cap are tight
Over a cap inside a face whose box is at most 4 cells wide, the eroded field's height bounds SHALL take the base, the layer's change and the pinned term (GEN-187), each intersected with its earlier range (GEN-016, GEN-102, GEN-187): the C1 base read and the monotone layer read at the points of fixed grids over the box, plus and minus the read's slope bound times the spacing; the pinned term square by square of fixed grids, the detail's noise bounds over a square less the interpolant at its corners. Every grid the box is narrow enough for SHALL be taken, so the bounds hold and nest (LOD-012). Another cap keeps the earlier ranges, save the crease band's blend (Detail).

Verify: A
Status: active
Source: Lead 2026-12-02 (S-Erosion-6 E4: tight LOD height bounds, owner 2026-12-02), ADR 0028 point 3, ADR 0074, GEN-102, GEN-187, LOD-008, LOD-012

Detail:
- the box is the cap's face coordinates widened by 2 per radian (`FACE_LIPSCHITZ`) in cells; interior means 3.5 cells of the layer from the face's edge, and 3 lattice cells at the low edge and 4 at the high edge for the bake (no cross-fade, no ghost, no clamp);
- the grids are the multiples of a spacing in cells (not grids of the cap): the base 1/4, 1/8, 1/32, 1/128 and 1/512 (a box of at most 24 spacings), the layer 1/4, 1/8, 1/32 and 1/128 (the same), and for a box of at most 4 cells the range of the layer cells the reads lie between (a tile of level 16 on a bake of 102 m cells has a box of 3.9 cells, of level 17 1.9, of level 19 0.5); the 4-cell limit is the layer's and the pin's, the base's own is its 24 spacings of the 1/4 grid, 6 lattice cells;
- the base read's slope is at most `C1_SLOPE_IN_FACE` (1.875: 1.5, the largest sum of the Catmull-Rom derivative's weights, times 1.25, the largest sum of the row weights) times the largest difference of adjacent samples along each axis in its window; only the C1 base (the eroded field's) takes the grids, the terrain field's bilinear base keeps its range;
- the layer read's slope is at most `READ_SLOPE_FACTOR` (4) times the largest difference of two touching cells of its window: a monotone cubic's slope is at most 2 times its segment's difference, the harmonic slope's partials sum to at most 1.6 (peak 1.5908), and 2 + 2 (4 / 27) 4 1.6 = 3.9;
- the pinned term over a box that meets at most 2 x 2 layer cells and at most 8 squares of a grid of 1/8, 1/16, 1/32, 1/64 or 1/128 cell: per square the detail's range (the cap's amplitude intervals times the noise bounds over the cap that holds the square, radius `(pi / 4)(1 + w^2) sqrt(2) s / n`, `w` the tangent of the far corner's face angle) less the bilinear interpolant's extremes at the square's corners, the union over the squares, the grids' ranges intersected; the centre details are read as the field reads them (GEN-187); a box meeting more than 2 x 2 cells, up to 5 x 5 (6 x 6 centres), has no squares and takes the least and greatest centre of the cells it meets and the cells beyond them (`cap_hull`; a point's interpolant is the blend of the four centres round it);
- the crease band's blend `(1 - s) a + s b` takes the extremes at the corners of the intervals of its share, the plain and the banded detail, for every cap that reaches the blend (the share is nondecreasing in the base elevation);

#### Scenario: Small caps
- **WHEN** random caps of 1e-7 to 1e-3 rad, on face edges and at a cube corner too, are bounded over a synthetic bake and layer, each with caps inside it
- **THEN** every sampled height lies in the bounds, the inner bounds lie in the outer's within `MONOTONE_SLACK_M`, and the median bound of a 6 m cap is under 5 m wide

#### Scenario: Caps a few cells wide
- **WHEN** caps of 0.35 to 1.9 layer cells (boxes of 1.1 to 6 cells) are bounded over a synthetic bake and layer, with caps inside them, and the pin's hull is asked for boxes of up to 4 cells and beyond
- **THEN** the hull holds every centre a read in the cap blends and is refused beyond 4 cells, every sampled height lies in the bounds, the inner bounds lie in the outer's, and a cap of 0.6 to 1.27 cells is at most 0.8 of the width main had before

#### Scenario: The slope constants
- **WHEN** the partials of the harmonic slope are swept and the cubic read's slope is taken over adversarial 4 x 4 stencils
- **THEN** the partials sum to at most 1.6 and the slope is at most `READ_SLOPE_FACTOR` times the largest touching difference
