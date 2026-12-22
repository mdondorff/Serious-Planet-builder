# 0147 Cover distribution: clump masks, affinity ring, marks and stencil
Status: proposed (SPIKE-168 draft from the cartographer's proposal signed by the owner 2026-12-22; challenge-adr first pass folded 2026-12-23; for the owner after the P2 look)
Date: 2026-12-22
Source: the owner's X2 look (2026-12-22: placement too uniform against references 01, 02); lead review 2026-12-22; clustering proposal `lanes/digest/review/2026-12-22-instancing-clustering-proposal.md` (owner sign-off 2026-12-22); ADR 0145 r3 challenge F3, F4 (2026-12-22); SPIKE-168; ADR 0145, GEN-221, GEN-222, CON-10, CON-14, CON-27, CON-29, CON-30
Term: clump mask, affinity ring, mark (`docs/domain.md`)

## Context
- ADR 0145 thins one progressive stencil by suitability; drivers vary at >= 38 m, so instances lie evenly spaced with slowly drifting density.
- References 01, 02 show clumps and gaps at 4-50 m, same-kind patches, grass dense at rock bases and size variety; 04 shows uniform grass, so every term is per kind.
- Kind choice and size are independent per candidate; the R2 stencil shows rows where the keep fraction nears 1.
- A modulated `u_k` above 1 clips under ADR 0145's `rank_i < S` (r3 challenge F3); the affinity normaliser reads the higher tier's suitability, not its instances (F4).

## Decision
1. **Mean-preserving.** Every term keeps each kind's expected density per spec window, footprints included (owner, 2026-12-22); bare ground comes from responses and compatibility only.
2. **Clump mask.** A mask source is a kind's own mask, a group mask shared by several kinds, or a group's complement times the kind's own mask. A mask is a 3D sparse-convolution field at the surface point `R d` (f64): planet-fixed 3D cells, edge equal to the largest blob radius, hold a capped Poisson count of blob centres (integer hash, inverse CDF); each blob is a bump `(1 - rho^2)^2` of hashed radius in a spec range around the scale `L`; `m = 1 - prod(1 - K_j)` over the 27 cells around the point, in a fixed order. Then `E[m] = phi` at every direction (complement products: independent salts, `phi = (1 - phi_group) phi_own`), with no grid, plane or face seam. The kind's factor is `c = 1 - g + g m / phi`. No world read.
3. **Affinity ring.** A kind names higher-ranked classes with strength `alpha` and width `w`; the ring value is `q = 1 - prod(1 - q_j)`, `q_j` falling linearly from 1 at a footprint's edge to 0 at `w` beyond it. Factor `a = (1 + alpha q) / ((1 + alpha Q)(1 - F))`, and `a = 0` inside a higher footprint (ADR 0145 point 6). `Q` and `F` are the Poisson ring and footprint shares from the higher tier's expected density at the direction, read from that tier's suitability lattice (ADR 0145 point 3's read set, point 7(d)); `F` is clipped at the spec's `F_max`; `(1 - F)` applies to every suppressed kind, with or without affinity.
4. **Ceiling.** `S' = sum_k u_k c_k a_k` after ADR 0145 point 5's `max(S_tier, 1)`. `M_tier` is the tier's largest peak `(1 - g + g / phi)(1 + alpha) / (1 - F_max)` (the last factor for suppressed kinds), so `S' <= M_tier` and nothing clips. The stencil holds `M_tier` times the spacing's candidates; candidate `i` is kept iff `rank_i < S' / M_tier`, picks its kind by cumulative `u_k c_k a_k / S'` and stores `rank_i M_tier / S'` (ADR 0145 r3 point 3). Neutral terms give `M_tier = 1`, `c = a = 1` and ADR 0145 point 3 bit for bit.
5. **Marks.** Each attribute (rank, kind pick, yaw, scale, variant, tint, burial) reads its own salted hash. Scale is `1` plus centred terms of jitter, mask (`m - phi`) and ring (`q - Q`), clamped to a spec range; a footprint follows its scale up to ADR 0145 point 6's maximum, and the higher tier's `F` uses the scale's mean square. Burial reads `soil_depth_m`.
6. **Stencil.** A precomputed, rank-ordered, toroidal blue-noise table (weighted sample elimination, progressive halvings), mapped into each cell by a hashed toroidal offset and one of the 8 square symmetries; table generator, seed and size are part of the stencil identity (ADR 0145 point 7(a)) and provenance (CON-27).
7. **Not decided here.** Slope-aspect orientation and relief curvature (GEN-221 channels, ADR 0145 point 4); parent-offspring clusters (if masks read as blobs); elongated blobs (Q9).

## Consequences
- Tests: neutral terms bit-identical to ADR 0145; window mean per kind against neutral; mask mean and orientation flat at face centre, edge, corner; variance-to-mean and `g(r)` above neutral when clustered, `g(r)` about 1 beyond two spacings at `g = 0`; no lower instance inside a higher footprint; ring reach edit fresh against incremental; attribute independence; `cover_density` parity with the factors (ADR 0145 point 10); handover tint on expected covered area (`E[s^2]`); 1 and N threads, partitions, face edges and corners.
- Spec deltas: kind fields (`L`, `phi`, `g`, mask source, affinity list, scale terms, `gamma`); blob radius range, count cap and its tail bound; `F_max`; table size; maximum footprint reach plus `w` per rank level; gate bounds.
- Cost: candidates scale with `M_tier` (2.5x rock, 4.4x grass at the first values); each candidate evaluates its kinds' masks (27 cells) and one ring read.
- Mean preservation is exact for the mask and for a Poisson higher tier; a clustered higher tier leaves a measured residual in the suppressed kind's mean (spec bound).

## Licences of adopted code or techniques
None adopted. Sparse convolution noise (Lewis 1989), weighted sample elimination (Yuksel 2015), Cox, Thomas and Matern processes are published methods; the table generator is the project's own code.
