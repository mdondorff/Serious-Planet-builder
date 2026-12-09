# 0137 The compact slot carries the parent's normals
Status: accepted (owner, 2026-12-09, with the E2 bound at the direction-matched control; the option chosen on 2026-12-08; proposed by explorer). Amends ADR 0033 point 4 (the slot's content) and ADR 0073 point 3 (the shared edge words are what the blend relies on).
Date: 2026-12-09
Source: SPIKE-157 (`spikes/lod-seam-shader/results/results.md`); SPIKE-158 (`spikes/normal-options/results/results.md`); owner 2026-12-08; GEN-025, REND-078, TEST-219

## Context
- The lit ground shows each level's own texel normals. The relief finer than a level's spacing is sampled differently at every level, so the normal jumps where two levels meet (SPIKE-157).
- Two tiles of one level share the normal words along their common edge (ADR 0073 point 3). A fine tile morphed fully onto its parent's grid lies on its coarse neighbour's edge, where the parent and the neighbour share those words.
- SPIKE-158 compared three sources of a level-stable normal on a CPU twin: the parent's normals blended by the morph factor, a normal derived in the shader from the texels' heights, a fixed-scale product.
- The derived normal does not fit the slot: without a ring of texels the slot does not hold, tiles of one level disagree at their shared edge. The fixed-scale product is seam-free only at a stencil of about a kilometre and removes the lit relief below it at every level.
- The parent's normals reach no seam at the CPU twin at any level pair read, on the bench's rough ramp and on the alpine window.

## Decision
1. **A compact tile carries a second normal source: its parent's normal words of the tile's quadrant**, in the slot after the texels (the parent block). The words are the parent's own, bit for bit, built by the one vertex rule of ADR 0073 from the parent's lattice directions.
2. **The lit fragment shows the own normal blended with the parent's by the vertex morph factor**: the own normal where the factor is 0, the parent's where it is 1. The stored normals stay canonical for the vertex stage, previews and the debug views.
3. **The words keep the codec of GEN-019**; there is no second format. A tile of the compact floor has no compact parent and holds its own even texels.
4. **The layout, the blend and the bounds live in GEN-025, REND-078 and TEST-219.**

## Options not taken
- A full second normal set of the tile (the whole lattice, not the quadrant): the same result for four times the bytes.
- A quantised second set (8 bits): passed on the CPU twin with one point of margin; not taken for the saving of half a block.
- The derived normal and the fixed-scale product: see Context.

## Consequences
- The slot grows by the block, so the pool holds proportionally fewer tiles, the per-frame upload cap carries fewer tiles, and fill times, packs and pre-fills grow in proportion; the figures are in GEN-025, STRM-006 and the change's proposal.
- A tile job asks the field for the stencil points of the quadrant that lie beyond its own ring, in the same batch as its lattice; it does not read any other tile. Not measured; tracked with the streaming lag.
- A fragment where the morph factor is above 0 reads the block as well; where it is 1 it skips its own texels.
- The pixel-pair statistic of SPIKE-157 needs a control of the same direction: the pairs of a level boundary run across the view, and the inside of a tile jumps 1 % along a row of the picture and 22 % along a column (REND-078, TEST-219). Against it the boundary pairs stay over at the coarser levels; the bound is asserted where it holds and the rest is Tracked.
- The fine tile is at the end of its morph along the edges that face a coarser tile along the view; along lateral edges it is only partly morphed, where the jump is between a blended and a coarse normal; SPIKE-158 assumed the end everywhere.
- Every key, persistent key and pre-filled pack changes once (CON-07); the lit, sky and water goldens that show the ground move and go to the owner's /bless.
- Not decided here: the climate and the fine channels at the levels; a morph that follows the pixel's footprint.
- Reversible by the version bump; the format is the owner's.

## Licences of adopted code or techniques
None.
