## MODIFIED Requirements

### Requirement: GEN-222 The break-up noise on world cells
The break-up `b(d)` at a direction `d` of a body of radius `R` SHALL be integer-hash value noise on planet-fixed world cells, in `[-0.4, 1.4]` with mean 1/2, continuous over the whole sphere (ADR 0138 point 8): no plane is chosen from the direction alone, the three planes are blended by weights continuous in `d`, and the GPU (E3) forms the same cells from the node's integer anchor (CON-11). It SHALL be the same bits on every platform (CON-14) and carry a version (`BREAKUP_VERSION` 2) that the surface material hash folds (WDEF-022).

Verify: A
Status: active
Source: ADR 0138 point 8, CON-11, CON-14, REND-055, REND-076, S-GroundTex-3 E2
Detail:
- the position `p = R d` on the reference sphere in metres, in units of 1/32 m: `q = 32 p`; per axis the cell `c = floor(q)` and the fraction `f = q - floor(q)`; a caller with an integer anchor passes the anchor and its local offset, and the function moves the offset's whole part into the cell first, exactly, so both forms give the same bits; `R` at most 6.0e7 m, so `|c| < 1.92e9`, within the GPU anchors' 32-bit range with 10 % margin;
- the planes: `x` over `(y, z)`, `y` over `(z, x)`, `z` over `(x, y)` (`plane` 0, 1, 2); their weights `w_a = max(|d_a| - 1/2, 0)^2`, normalised to sum 1 (the sum is above 0.006): the blend is C1 where a plane comes in, so a gradient of `b` has no crease;
- four octaves, `(shift, salt, amplitude, centred)` = `(10, 4, 0.65)`, `(8, 5, 0.35)` (cells of 32 m and 8 m) and, centred about their mean, `(16, 6, 0.5)` and `(14, 7, 0.3)` (cells of 2,048 m and 512 m; a centred octave adds `amplitude (value - 1/2)`; S-GroundTex-5 E4, the lead, 2026-12-11: material boundaries bend at km scale): on a plane with in-plane axes `u, v`, the octave's cell `i = c_u >> shift` (floor), its position `t = ((c_u - (i << shift)) + f_u) / 2^shift`, the same for `v`; the corner values are `hash(i, j, plane, salt) / 2^32` and the octave's value is their bilinear blend with the weights `3t^2 - 2t^3`;
- the hash on 32-bit wrapping integers: `x = (i as u32) * 0x8da6_b343 ^ (j as u32) * 0xd816_3841 ^ (16 * plane + salt) * 0xcb1a_b31f`, then `x ^= x >> 16; x *= 0x7feb_352d; x ^= x >> 15; x *= 0x846c_a68b; x ^= x >> 16`;
- `b = sum over planes of w_a times the sum over octaves of amplitude times value` (the centred octaves' `value - 1/2`); the km part (the two centred octaves) is what REND-093's macro layer reads;
- the lengths (1/32 m, 32 m and 8 m) are ground-detail scales, not body parameters (ADR 0108 audit line);
- bound: for a body of radius 1e4 m to 6.0e7 m, two directions whose points `R d` are 1 cm apart, in any direction, differ in `b` by at most 2e-3 (the octaves' slopes `1.5 sqrt(2) 0.65 / 32 + 1.5 sqrt(2) 0.35 / 8`, 0.136 per metre, plus the weights' slope, of order `1 / R` per metre and negligible against 0.136 per metre over that range); continuity holds on any body.

#### Scenario: Continuous
- **WHEN** `b` is evaluated at points 1 cm apart along paths that cross the planes' blend zones, a cube face edge, a cube corner, an octave cell edge and the 1/32 m cell edge
- **THEN** no step exceeds 2e-3, and every value is in `[0, 1]`

#### Scenario: Anchored to the world
- **WHEN** `b` is evaluated at a point through its integer cell and fraction, and through an anchor cell plus a whole-cell offset and the same fraction
- **THEN** the two are bit-identical
