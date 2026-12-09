# S-GroundTex-3 E5 record: rock and grass methods (parked)
Row: E5 [ground-textures O4], mode P, lane spikes (orders #230; crusader #231, #233; explorer #232)
Final state: parked (owner, 2026-12-09): M1 dropped; M2 carried to S-GroundTex-4 E3
Research package: `spikes/e5-methods/results/results.md` on `spike/e5-methods` c2bbdb059 (SPIKE-160)
## Criteria (D2's bars, owner with Carbon, 2026-12-09, set before any run)
| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| REND-081 stretch | num | 0-30 deg <= 1.25; 0-90 deg worst plane <= 1.75, mean <= 1.50 (2026-12-09) | M1 1.00-1.155, 1.574 / 1.448; M2 the same projection | pass both |
| REND-082 repetition | num | <= 0.15 near and aerial (2026-12-09) | M1 0.22-0.47 / 0.33-0.62; M2 0.009-0.020 / 0.008-0.009 | M1 fail, M2 pass |
| REND-083 (a) edge band | num | 3-8 deg (2026-12-09) | 12.6 deg, the material table's band, not the method's | fail both (table) |
| REND-083 (b) raggedness | num | excursion >= 2 m at 4-40 m; islands 1-2 m reported (2026-12-09) | 14.3 m / 11.8 m; 0 islands under 1 m, 2 of 4 under 2 m (shared break-up) | pass both |
| REND-084 crests | num | max <= 1.2 x flanks, contrast >= 0.85 (2026-12-09) | max over in 7 of 36, contrast under in 4 (both) | fail both |
| REND-085 bedding | num | coherence >= 0.4, angle p95 <= 5 deg for a bedded set (2026-12-09) | no bedded set in the library (Rock030 0.07-0.49) | not testable |
| REND-086 continuity | num | twin 1e-9, WGSL in the compute-entry bound (2026-12-09) | M1 0.2-3.0 % against 0.8-2.2 % inside; M2 1.2-3.0 % against 0.8-2.5 %; E5-O5 passes on WARP and RTX | pass both |
| REND-087 drift | num | <= 2 % at the 1 km patch (2026-12-09, lead) | rock M1 +2.74 %, M2 +2.01 %; other sets and the mix pass | M1 fail, M2 on the bar |
| REND-088 (a) samples | num | <= 24 on the worst path (2026-12-09) | M1 32, 64 in the cube-edge band; M2 24, 48 in the band | M1 fail, M2 pass outside the band |
| REND-088 (b) cost | num | method share <= 1.0 ms (2026-12-09) | #231 over the off frame: M1 +4.3 to +8.7, M2 +6.0 to +12.4 ms; #233 split, mean M1 6.18, M2 7.86, 1.67 / 2.27 ms left with all six parts off; #233's M2 no-cut runs 10-34 % below #231's, unexplained | fail both |
| Look | look | the owner picks (sheet below) | look-review: M1 four grid findings, M2 none | owner: park, M2 carried |
## Owner's look
- Verdict: park E5; M1 dropped, M2 carried to S-GroundTex-4 E3 (owner, 2026-12-09).
- Sheets: `spikes/e5-methods/results/images/e5-final-sun30.jpg`, `e5-final-sun10.jpg`; review `images/e5-final-look-review.md` (all on the branch).
## What stays on the tag
- `spike/e5-methods` c2bbdb059 (methods, twin, loader, `ground_reqs`), `spike/e5-gpu` 06805d2bb (cost split), `spike/e5-breakup` ae167807c (break-up fade, E5-O5).
- Unbuilt: removing each normal map's mean tilt at import (M1's squares; a candidate cause of M2's rock drift, tested in S-GroundTex-4 E3).
- For S-GroundTex-4 E3: one tap saved 0.03 ms in M2 (warp divergence), so the projection and frame once per fragment, no local arrays or `e5_fdiv` and a warp-coherent distance fade come before per-pixel pruning.
