# 0147 Cover distribution: clump masks, affinity ring, cover marks and stencil
Status: proposed (SPIKE-168 draft from the cartographer's clustering proposal signed by the owner 2026-12-22; challenge-adr passes folded 2026-12-22 and 2026-12-23; for the owner after the look)
Date: 2026-12-23
Source: the owner's look at the first instancing patch (2026-12-22: placement too uniform against references 01, 02); clustering proposal `lanes/digest/review/2026-12-22-instancing-clustering-proposal.md` (owner sign-off 2026-12-22); ADR 0145 r3 challenge (2026-12-22: clipping above `S = 1`; the normaliser's read set); SPIKE-168 package (spec delta, ensemble); ADR 0145, GEN-221, CON-05, CON-10, CON-14, CON-27, CON-29, CON-30
Term: clump mask, affinity ring, cover mark (`docs/domain.md`)

## Context
- ADR 0145 thins one progressive stencil by suitability; drivers vary at >= 38 m, so instances lie evenly spaced with slowly drifting density.
- References 01, 02 show clumps and gaps at 4-50 m, same-kind patches, grass dense at rock bases and size variety; 04 shows uniform grass, so every term is per kind.
- Kind choice and size are independent per candidate; the low-discrepancy stencil shows rows where the keep fraction nears 1.
- A modulated `u_k` above 1 clips under ADR 0145's `rank_i < S`; a normaliser reading the higher tier's instances would widen the read set.

## Decision
1. **Mean within bound.** Every term keeps each kind's expected density within the spec's window bound, footprints included; exact for the mask alone (mean-preserving: owner, 2026-12-22). Bare ground comes from responses and compatibility only.
2. **Clump mask.** A union of smooth compact bumps in planet-fixed 3D at `R d`, hashed from placement seed, mask salt and 3D cell; no grid, plane or face seam; no world read. A kind's factor is `c = 1 - g + g m / phi`, `g` in `[0, 1]`.
3. **Mask sources.** A kind reads its own mask, a group mask shared by several kinds, or a group's complement times its own.
4. **Affinity ring.** A ring value falling to 0 at width `w` beyond higher-ranked footprints raises a kind's factor; a Poisson normaliser from the higher tier's regional expected density (its suitability; ADR 0145 point 3's read set) restores the mean.
5. **Suppression.** Every lower-ranked kind is 0 inside higher footprints (ADR 0145 point 6) and takes the footprint-share normaliser; a kind table whose regional footprint share can pass the spec's cap is refused.
6. **Ceiling.** The stencil holds `M_tier` times the spacing's candidates, `M_tier` the tier's largest peak factor; keep test and stored rank per ADR 0145 point 3. A kind table whose `M_tier` times the largest cell count passes the table size or the candidate cap is refused. Neutral terms give ADR 0145 bit for bit.
7. **Cover marks.** Each attribute reads its own salted hash. Scale is 1 plus jitter, mask and ring terms, each centred on its mean over the kind's instances, clamped; a footprint follows its scale within the maximum footprint reach.
8. **Stencil.** A rank-ordered toroidal blue-noise table, committed as data with a pinned hash (the stencil identity, ADR 0145 point 7(a)), mapped per cell by a hashed offset and symmetry; ADR 0145 point 3's border rule applies at every keep fraction.
9. **Reading of ADR 0145 point 3.** "Preserve the kind's regional mean" reads as "within the spec's window bound" (ADR 0078 maintenance line on 0145, naming this ADR).
10. **Not decided here.** Slope-aspect orientation and relief curvature (GEN-221 channels); parent-offspring clusters; elongated blobs.

## Consequences
- Residual mean sources, each bounded in the spec: masks correlated across kinds (a complement), a non-Poisson higher tier (hard-core or clustered), gates and liquid the normaliser does not see.
- Tests: neutral bit-identical; ensemble window mean per kind within the bound; mask mean and orientation flat at face centre, edge, corner; variance-to-mean and `g(r)` above neutral when clustered; no lower instance inside a higher footprint at the table's largest reach; cross-border nearest neighbours at keep fraction 1; refusals; table hash; ring reach edit fresh against incremental; `cover_density` parity with the factors; 1 and N threads, partitions, face edges and corners.
- Spec deltas: mask kernel and cells, ring shape, closed forms, `M_tier`, refusals, table format and hash, border rule, window bound, cold-query cost (package section "Spec delta").
- Cost: candidates scale with `M_tier`; each candidate past the rank bound evaluates its kinds' masks and one ring read; a cold point query evaluates `M_tier` times as many higher candidates. Per-cell budgets at the cap stay open until the cover implementation measures them.

## Licences of adopted code or techniques
None adopted. Sparse convolution noise (Lewis 1989), weighted sample elimination (Yuksel 2015), Cox, Thomas and Matern processes are published methods; the table generator is the project's own code.
