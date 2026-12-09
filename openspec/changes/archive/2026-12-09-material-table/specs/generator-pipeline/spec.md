## ADDED Requirements

### Requirement: GEN-221 The surface material point query
The surface material at a direction `d` of a body SHALL be one pure CPU function (ADR 0138 points 6 to 8), f64 and bit-exact on any platform and thread count (CON-14), of the body's table (WDEF-021), its regions (WDEF-012) and the driver vector at `d`, read only from keyed sources at fixed cells (the Detail's table). No input SHALL depend on which tiles are resident, cached or planned, or on how the work is partitioned (CON-29, CON-30). The answer SHALL be the weight of every material of the table, each in `[0, 1]`, summing to 1 within 1e-12, the dominant material (the largest weight; the lower id on a tie), the driver vector and the identity of the query.

Verify: A
Status: active
Source: ADR 0138 points 3, 4, 6 to 9, 11 and 14, S-GroundTex-3 E2, CON-07, CON-14, CON-29, CON-30, GEN-019, GEN-071, GEN-126, GEN-220, WDEF-006
Detail:
- the sources: the authoritative surface (the world's height field), the field's climate block, the commit's channel planes (`ChannelSource`, bilinear in the planes' own grids) when the caller gives them, and the liquid source, which the caller always gives (the body's connected sea from its ocean mask, and lakes where the source holds them); a cache may memoise a read and nothing else, and the query holds no state, so an edit and its revert give the fresh answer;
- the identity: the surface material hash (WDEF-022, with `MATERIAL_FUNCTION_VERSION` 1 and the implementation id `surface-material-v1`) folded with the field's identity (its implementation id, version, seed and climate version word, which carries `CLIMATE_VERSION` and the lapse of GEN-220), the channel source's and the liquid source's identities, and the body's radius and sea level; it names the sources, so two sources that read the same planes (one commit, or the same planes split into two) may have different identities while the weights, the drivers and the dominant material are bit-identical;
- the driver vector (WDEF-021's channels), with what each reads and its value without a channel source:

| # | channel | value at `d` | without channels |
|---|---|---|---|
| 0 | `slope_cos` | `n . d`, `n` the bilinear of the lattice normals (GEN-019's vertex rule, ADR 0073, from the field's heights) at the four corners of `d`'s cell of the level-13 tile of 32 cells that holds `d`, normalised: the landform scale, a fixed cell of the body's lattice (level 13, 32 cells: `pi R / 2 / 2^18`, about 38 m on the Earth, 10 m on a body of 1,737 km; the preset's slope corners are tuned to the Earth's 38 m) | - |
| 1 | `height_m` | `h - W`: `h` the field's height at `d`, `W` the body's sea level (WDEF-006) | - |
| 2 | `liquid_depth_m` | the liquid source's depth at `d`: `max(W - h, 0)` where the body's ocean mask holds `d` (`ocean_at`, the connected sea), the depth under a lake where the source holds one, else 0; so dry ground below `W` away from the sea is not seabed | - |
| 3 | `temperature_c` | the climate block of the level-13 tile, bilinear at `d` in f64 over its stored values: `T0 - LAPSE_C_PER_KM max(h, 0) / 1000` (GEN-220) | - |
| 4 | `precipitation_mm` | the same block's precipitation | - |
| 5 | `soil_depth_m` | the deposited depth (GEN-119) | 1 (GEN-071's neutral) |
| 6 | `moisture` | the stored moisture, else the wetness of the drainage area (GEN-071) | 0.5 |
| 7 | `insolation` | the insolation of the latitude (GEN-071's neutral; no plane holds it) | - |
| 8 | `fill_depth_m` | the pit depth (GEN-120) | 0 |
| 9 | `erosion_depth_m` | the erosion depth (GEN-126) | 0 |
| 10 | `breakup` | GEN-222 at `d` | - |

- the tile of a read is `TileId::from_direction`'s, so a direction on a tile edge belongs to one tile; two tiles share the lattice directions and heights of their common vertices (the heights come from the field, never from a mesh), so the normal and the climate are continuous across a level-13 tile edge;
- the region: every region item of the body, in every layer, sorted by application order (the layer it is filed in, so a mode-2 region sorts by its mask layer, in the stack order of ADR 0007, then priority, then id); the last that holds `d` (WDEF-012's inside test, a point on an edge inside) sets the rule; its surface type's rule adds its bias to a channel before every response reads it and multiplies a material's suitability or coverage by its scale; no region, no rule;
- a response's value `r(x)` of the trapezoid `[a, b, c, d]` at `x = channel + bias + k (breakup - 0.5)`: 1 for `b <= x <= c`, `(x - a) / (b - a)` for `a < x < b`, `(d - x) / (d - c)` for `c < x < d`, 0 otherwise;
- substrates: the suitability `s_i` of a substrate is its scale times the product of its responses; `S` is their sum (the fallback has no responses and is not in it); a substrate's share is `s_i / max(S, 1)` and the fallback's share is `max(0, 1 - S)`: the shares sum to 1, are continuous in the inputs where no response has a step (WDEF-021), and give the fallback everything when no substrate responds;
- overlays: the coverage `c_k` of an overlay is its scale times the product of its responses, clamped to `[0, 1]`; from the topmost overlay down, an overlay's weight is `c_k` times what the overlays above it leave (`1` less their coverages, multiplied), and the substrates' shares are multiplied by what all overlays leave;
- the query refuses a body whose radius is above 6.0e7 m (GEN-222's cell range) and a direction that is not a finite non-zero vector, naming it;
- the query's cost (BUDG-003) is reported by a tier-A timing over 1,000 directions, not gated;
- the current lit path is unchanged: LOOK-008, GEN-072, REND-055 and REND-056 stay as they are until E3's switch amends them (ADR 0138 consequences); LOOK-008's surface-type input is fed 0 today and reads no region (audited in `openspec/changes/archive/2026-12-09-material-table/proposal.md`);
- not covered: driver paint (ADR 0076, no paint layer yet); lake shores (the shore entries read the height above the sea level; `liquid_depth_m` covers a lake where the liquid source holds one); a lake source over the store (the trait is given; the store's lakes are a later reader).

#### Scenario: Residency and partition
- **WHEN** the query runs at about 1,500 directions (cube face edges and corners, the poles, and level-13 tile edges and vertices included) on 1 and 8 threads, in two orders, with a memoising cache of the field's height reads evicted at random between queries, and with the channel planes split into two commits at a tile boundary against one commit holding both
- **THEN** every answer's weights, drivers and dominant material are bit-identical (and the identity too, except where the sources differ by name)

#### Scenario: Zero-sum
- **WHEN** no substrate responds at a direction (every suitability 0) and no overlay covers it
- **THEN** the fallback's weight is 1 and every other weight is 0

#### Scenario: A surface type is a driver
- **WHEN** a region of type `snow` covers a direction at 2 C, a region of type `rock` covers a gentle slope, and a mode-2 region of type `sand` lies over a mode-0 region of type `grass` of another layer, in both stack orders, with a direction on their common edge
- **THEN** the first moves weight to `snow` through the temperature bias, the second to `rock` through its scale, the third takes the rule of the region last in application order, no weight is set by a type, and no height key or footprint hash changes

#### Scenario: Edit and revert
- **WHEN** a region's surface type is changed and changed back, and the table is edited and restored
- **THEN** the answers after the revert equal the fresh answers bit for bit

### Requirement: GEN-222 The break-up noise on world cells
The break-up `b(d)` at a direction `d` of a body of radius `R` SHALL be integer-hash value noise on planet-fixed world cells, in `[0, 1]`, continuous over the whole sphere (ADR 0138 point 8): no plane is chosen from the direction alone, the three planes are blended by weights continuous in `d`, and the GPU (E3) forms the same cells from the node's integer anchor (CON-11). It SHALL be the same bits on every platform (CON-14) and carry a version (`BREAKUP_VERSION` 1) that the surface material hash folds (WDEF-022).

Verify: A
Status: active
Source: ADR 0138 point 8, CON-11, CON-14, REND-055, REND-076, S-GroundTex-3 E2
Detail:
- the position `p = R d` on the reference sphere in metres, in units of 1/32 m: `q = 32 p`; per axis the cell `c = floor(q)` and the fraction `f = q - floor(q)`; a caller with an integer anchor passes the anchor and its local offset, and the function moves the offset's whole part into the cell first, exactly, so both forms give the same bits; `R` at most 6.0e7 m, so `|c| < 1.92e9`, within the GPU anchors' 32-bit range with 10 % margin;
- the planes: `x` over `(y, z)`, `y` over `(z, x)`, `z` over `(x, y)` (`plane` 0, 1, 2); their weights `w_a = max(|d_a| - 1/2, 0)^2`, normalised to sum 1 (the sum is above 0.006): the blend is C1 where a plane comes in, so a gradient of `b` has no crease;
- two octaves, `(shift, salt, amplitude)` = `(10, 4, 0.65)` and `(8, 5, 0.35)` (cells of 32 m and 8 m): on a plane with in-plane axes `u, v`, the octave's cell `i = c_u >> shift` (floor), its position `t = ((c_u - (i << shift)) + f_u) / 2^shift`, the same for `v`; the corner values are `hash(i, j, plane, salt) / 2^32` and the octave's value is their bilinear blend with the weights `3t^2 - 2t^3`;
- the hash on 32-bit wrapping integers: `x = (i as u32) * 0x8da6_b343 ^ (j as u32) * 0xd816_3841 ^ (16 * plane + salt) * 0xcb1a_b31f`, then `x ^= x >> 16; x *= 0x7feb_352d; x ^= x >> 15; x *= 0x846c_a68b; x ^= x >> 16`;
- `b = sum over planes of w_a times the sum over octaves of amplitude times value`;
- the lengths (1/32 m, 32 m and 8 m) are ground-detail scales, not body parameters (ADR 0108 audit line);
- bound: for a body of radius 1e4 m to 6.0e7 m, two directions whose points `R d` are 1 cm apart, in any direction, differ in `b` by at most 2e-3 (the octaves' slopes `1.5 sqrt(2) 0.65 / 32 + 1.5 sqrt(2) 0.35 / 8`, 0.136 per metre, plus the weights' slope, of order `1 / R` per metre and negligible against 0.136 per metre over that range); continuity holds on any body.

#### Scenario: Continuous
- **WHEN** `b` is evaluated at points 1 cm apart along paths that cross the planes' blend zones, a cube face edge, a cube corner, an octave cell edge and the 1/32 m cell edge
- **THEN** no step exceeds 2e-3, and every value is in `[0, 1]`

#### Scenario: Anchored to the world
- **WHEN** `b` is evaluated at a point through its integer cell and fraction, and through an anchor cell plus a whole-cell offset and the same fraction
- **THEN** the two are bit-identical
