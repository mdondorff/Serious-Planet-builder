## MODIFIED Requirements

### Requirement: GEN-025 Compact slot layout
A compact tile SHALL be one slot of contiguous bytes, the same in the CPU tile, the pack payload (STRM-021), the pool block (REND-016) and the shader's reads (ADR 0062 point 2), with the stride and the offsets of the Detail as constants of the layout version and `MESH_VERSION` 12 (payload version 4). The slot SHALL be bit-identical across runs, thread counts and operating systems, with every value tile-local or a unit vector (CON-11).

Verify: A, B
Status: active
Source: ADR 0062 point 2, ADR 0063, ADR 0076 (proposed, for M10), SPIKE-12 Q3, ADR 0033 points 3-4, GEN-019, GEN-021, GEN-074, GEN-126, CON-11, CON-14, SPIKE-158, owner 2026-12-08 (D1: option 1b at 15 bits)
Detail:
- the stride is `1,100 + 8 (cells + 1)^2 + 4 (cells / 2 + 1)^2` bytes, a multiple of 4 for every even cell count, with these offsets:

| offset | bytes | content |
|---|---|---|
| 0 | 128 | header: nine control points, `hr_min`, `hr_step`, origin height, skirt depth, flags |
| 128 | 324 | climate block (GEN-021) |
| 452 | 324 | driver block (GEN-074) |
| 776 | 324 | channel block (GEN-126) |
| 1100 | 8 (cells + 1)^2 | texels (GEN-019), row-major |
| 1100 + 8 (cells + 1)^2 | 4 (cells / 2 + 1)^2 | parent block (the coarse normals of REND-078), row-major |

- the parent block holds, for the tile's quadrant `(qx, qy)` of its parent tile, the normal words of the parent's own texels: word `(a, b)` is the normal word of texel `(qx cells / 2 + a, qy cells / 2 + b)` of the parent, bit for bit, for `a` and `b` from 0 to `cells / 2`;
- a tile with no parent in the compact format (the compact floor, level 3) holds in word `(a, b)` its own normal word of texel `(2 a, 2 b)`;
- the builder asks for the heights of the block's stencil neighbours that lie beyond the tile's own ring, `4 (cells / 2 + 1)` of them (68 at cells 32), in the same batch as the tile's own (GEN-020): 1,290 directions at cells 32 for a tile above the compact floor, 1,222 at the floor; the block's vertices are the tile's even lattice points and are asked once.

#### Scenario: Offsets and stride
- **WHEN** a slot is built at cells 16, 32 and 64
- **THEN** the strides are 3,736, 10,968 and 39,256 bytes (8,712 B of texels and 1,156 B of parent block at cells 32), every stride is a multiple of 4 and the shader reads the slot only as `u32` words from a block bound whole (REND-016), and the header, climate block, driver block, channel block, texels and parent block sit at the offsets of the table

#### Scenario: One byte string
- **WHEN** a tile's slot is encoded to the pack payload, decoded, uploaded to a block and read back
- **THEN** the four byte strings are equal and equal the CPU builder's, and the shader's reads of header, climate, driver, texel and parent-block words at the offsets agree with the CPU mirror

#### Scenario: The parent block
- **WHEN** a tile and its parent are built, on an interior tile, on a tile at a cube-face edge and on a tile at a cube corner, in each quadrant (the corners at cells 16)
- **THEN** the tile's parent block equals the parent's texel normal words of its quadrant bit for bit, and a tile of the render floor holds its own even texels

#### Scenario: Determinism and version
- **WHEN** the slots of 24 tiles are built on 1, 2 and 4 threads
- **THEN** the content hashes are equal to each other and to the committed known answers of `MESH_VERSION` 12; the parent block follows the texels and each key and persistent key changes with the version
