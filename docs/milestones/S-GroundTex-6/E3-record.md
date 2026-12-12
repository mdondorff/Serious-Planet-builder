# S-GroundTex-6 E3 record: the far vegetation tone (promoted)
Row: E3 [ground-textures O5], mode P, lane spikes
Final state: promoted (owner, 2026-12-12: "decision: D1 (E3) = promote into the port"; after the owner's flight on the spike build)
Evidence: stills and the flight build on `spike/e3-tone` 53a39535b (never merged; `PLANET_SPIKE_E3=amb|nog|norm|fix`); the flight note and sheets in the lanes' digest (`sprints/S-GroundTex-6/e3-flight.md`, `e3/`)
## Criteria (the sprint's gate, set at the sprint's opening, 2026-12-12, before the code)
| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| One term named | num | its variant removes at least half the shift (2026-12-12) | the ground sets' diffuse factor (the blended normals' length): the fix removes 67 % at planet-3000km and 76 % at alpine-300km | pass |
| REND-087 | num | at most 2 % near to far per set (2026-12-12) | per set unchanged by construction (a constant per set cancels in the ratio): rock +1.78, scree +1.05, grass -0.70, soil +0.76, snow -0.43 % (S-GroundTex-5's decoded-pack run, 2026-12-11); the rock-grass mix (-0.97 % before) not rerun | pass per set; mix open |
| The owner's flight | look | 300, 3,000, 12,000 km on the spike build (owner, 2026-12-12) | flown 2026-12-12 evening | promote |

## Attribution (RTX stills, 2560x1440, bench s9-bench-c1, land pixels, linear RGB; shift removed = 1 - |variant - today| / |S1 - today|)
| Pose | S1 - today | Factor on the direct term only | Factor dropped | The fix | S1's old albedo values |
|---|---|---|---|---|---|
| planet-3000km | (-0.003, +0.009, +0.019) | 22 % | 67 % | 67 % | -3 % |
| alpine-300km | (-0.005, +0.010, +0.036) | 34 % | 76 % | 76 % | 5 % |
- The term: `MaterialLit`'s multiplier carries `gs.diffuse`, the blended normals' length, on the direct and the ambient light. The pack's stored normals are short already at mip 0 (`mean_g`: Grass004 0.681) and the mips shorten them further, so the ground is lit below its albedo at every distance; from orbit the blue aerial perspective then dominates.
- The rest of the shift (about a quarter to a third) is the Earth table's colours, not the factor.

## The fix as flown
- The diffuse factor divided by the sets' blend of their last-mip normal length (each set's length at the pack's last level); the direct light keeps the ratio, the ambient light takes no factor (`PLANET_SPIKE_E3=fix`).
- At every LOD: the ratio runs from mean_g over the last-mip length near to exactly 1 past the sets' distance fade; no switch at a distance, no pop.
- Near, grass in direct sun is brighter than with S1 by 1 over its last-mip length; the normal map's own shading darkens it back on average (the mean holds over the footprints, REND-087).
- The spike reads the last mip per pixel (two one-texel fetches per set); not timed.

## The port's entry criteria (owner 2026-12-12, worded with the lead 2026-12-12)
1. The normaliser in the material uniform, no fetch per pixel: 1 over the set's last-mip normal length, from a new manifest value `far_g` written by the packer or computed at load; 1/`mean_g` only if rerun stills keep at least half the shift removed. RTX ground shading at most 2.5 ms at the 13 poses (REND-077).
2. REND-087 on the rock-grass mix at most 2 % (the twin, 1 km, 30 degrees).
- The owner's condition named `mean_g`. The spike's normaliser is the last-mip length, which is shorter, so 1/`mean_g` leaves far ground at last_len / mean_g of its albedo:

| Set | mean_g (pack.toml) | Last-mip length (`rough_ao.bc` g at the last level, BC5 decoded) | Far factor left with 1/mean_g |
|---|---|---|---|
| Rock030 | 0.849 | 0.655 | 0.772 |
| Gravel026 | 0.919 | 0.753 | 0.819 |
| Snow006 | 0.946 | 0.925 | 0.978 |
| Grass004 | 0.681 | 0.624 | 0.915 |
| Ground037 | 0.895 | 0.827 | 0.924 |
- Estimate, not rendered: with 1/`mean_g`, grass keeps about a quarter of its far darkening and rock about two thirds, so alpine-300km (rock and scree) would likely fall under half the shift removed.
- Batched with the shallow-water overlap (`docs/parking.md`, "Next sprint") in one Earth preset step, so TEST-235's lit goldens are re-blessed once.
