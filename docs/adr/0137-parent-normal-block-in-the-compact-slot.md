# 0137 The compact slot carries the parent's normal block
Status: proposed (explorer, 2026-12-09, for S-GroundTex-2 E2; the owner chose the option on 2026-12-08, D1; the owner accepts the format). Amends ADR 0033 point 4 and ADR 0073 point 3.
Date: 2026-12-09
Source: SPIKE-157 (`spikes/lod-seam-shader/results/results.md`); SPIKE-158 (`spikes/normal-options/results/results.md`); owner 2026-12-08 (D1: option 1b at 15 bits)

## Context
- The lit ground shows each level's own texel normals: the 16 to 64 m relief is sampled differently at every level, so a level boundary jumps over 2/255 at 20 to 39 % of its pixel pairs on rough ground (SPIKE-157).
- Two tiles of one level share the normal words along their common edge (ADR 0073 point 3); a fine tile that has morphed fully onto its parent's grid (morph factor 1) lies on the coarse neighbour's edge.
- SPIKE-158 compared three sources of a stable normal on the CPU twin: the parent's normals blended by the morph factor (1), a normal derived in the shader from texel heights (3), a fixed-scale product (2).
- Option 3 does not fit the 32-cell slot (20 to 72 % of the pairs over 2/255, worse than today, without a ring of texels the slot does not hold); option 2 is seam-free only at a stencil of 1.2 km and removes the lit relief below it at every level.
- Option 1 reaches 0 % over 2/255 at every level pair 10-11 to 16-17 on the bench's rough ramp and on the alpine window, at 15 bits.

## Decision
1. **A compact tile carries a second normal source: the parent block**, the normal words of its parent tile's own texels in the tile's quadrant, `(cells / 2 + 1)^2` words after the texels (GEN-025); `MESH_VERSION` 12.
2. **The words are the parent's own, bit for bit**, built from the parent's lattice directions and heights by the one vertex rule of ADR 0073 (`vertex_normal`); a tile of the render floor holds its own even texels.
3. **The lit fragment shows `normalize(mix(own, parent, m))`**, `m` the vertex morph factor (REND-078); the parent block is read only where `m > 0`, the own texels not where `m >= 1`; the stored normals stay canonical for the vertex stage, previews and the debug views.
4. **15 bits per component** (the codec of GEN-019, no second format); 8 bits passed at one point of margin on the real spectrum and was not taken.

## Consequences
- Slot 9,812 -> 10,968 B at 32 cells (+1,156 B, +11.8 %); the compact pool holds 0.89 of the tiles (183,555 and 281,451 slots at the mid and high share); the per-frame upload cap carries 95 tiles instead of 106.
- A tile above the render floor asks the field for 357 more heights in its batch (+29 % on the 1,222 of the lattice; SPIKE-158 estimated +12 % and did not measure); in the same batch call, so each source block is read once; the tile build is not measured yet.
- A fragment with `m > 0` reads 4 more words and decodes 4 more normals; where `m >= 1` it reads 4 fewer than before. The cost is reported against the S-GroundTex-1 E2 baseline in one window.
- On the GPU the boundary pixel pairs reach the interior level only at the finest pairs read (14-15); at 11-12, 12-13 and 13-14 an excess remains (+7.5, +5.4, +1.3 points at 960 x 540, without the blend +10.4, +8.0, +7.9); the cause is not found (not the morph band's width). The limit of SPIKE-158's assumption that the fine edge is at `m = 1`: it holds along the far edges and not along lateral ones.
- Every key, persistent key and pre-filled pack changes once (CON-07); the lit, sky and water goldens that show the ground move (declared in the change, the owner's /bless).
- Not decided here: the climate and fine channels at the levels (E3, E4); a morph that is a function of the pixel's footprint.
- Reversible by the version bump; the format is the owner's.

## Licences of adopted code or techniques
None (a blend of two stored normals).
