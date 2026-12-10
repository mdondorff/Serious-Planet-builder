# S-GroundTex-4 E3 record: M2's cost ladder (promoted)
Row: E3 [ground-textures O4], mode P, lane spikes (orders #236, #237)
Final state: promoted (owner, 2026-12-10, D1: E1 and M2 into O5)
Research package: `spikes/e5-methods/results/results.md` (SPIKE-160; on main), code on `spike/e5-methods` f1c21f5bc
## Criteria (the sprint's gate, set at the sprint's opening, 2026-12-09, before the code)
| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| REND-088 cost | num | M2 at most 1.0 ms over the function-off frame at the 13 baseline poses (2026-12-09) | level 11, BC7 off: 2.52-5.98 ms, median 3.17 (RTX, 1440p, 2026-12-10) | fail |
| The ladder | num | each step measured (2026-12-09) | five 30-degree bench poses, mean: 8.33 -> 7.16 (frame once per fragment) -> 6.39 (no integer division or indexed arrays) -> 4.67 (distance fade) -> 4.42 (two taps) -> 4.08 (two-stage fade) -> 3.39 ms (UDN axes); dropped as measured: one call site 7.26, constant means 4.99, up-plane fast path 5.15; BC7 -0.07 | measured |
| REND-081 to 086 | num | no worse than SPIKE-160 (2026-12-09) | stretch, repetition near (0.009-0.018), edge, seam no worse; REND-084's crest max-over-flanks 5 of 24 against 3 | no worse, except REND-084 max-over-flanks (5 of 24 against 3) |
| REND-087 rock drift | num | measured with the normal maps' mean tilt removed at import (2026-12-09) | +1.94 % at the 1 km patch, 30,000 points (E5: +2.01 %) | measured, under 2 % |
| Before/after sheet | look | a fresh M2 sheet at E3's end (the lead, 2026-12-10) | `images/e3-final-sun30.jpg`, `sun10.jpg` on the branch: level 11 reads as E5's M2, no grid or cell outline | drawn |
## Found on the way (fixed in twin and WGSL)
- The texture normal sat on the projection plane's normal, so a slope on one plane shaded as flat ground (rock drift +15 -> +4 %).
- F0: the up plane's normal map turned +r while its uv turned -r: bumps mis-lit in 6 of 8 in-plane turns of the non-bedded sets on the owner's E5 sheet (look verdict stands).
- Level 7's BC7 encoder (mode 6 only) misses REND-087 (-2.40 %): an artifact of the spike's encoder; the product form (BC5 normals plus roughness, or a full BC7 encoder) is O5's.
## Owner's decision
- Accepted for promotion (lead, 2026-12-10): REND-084 already failed in SPIKE-160 (7 of 36 for both methods); the rise from 3 to 5 of 24 is carried into S-GroundTex-5, where E4's gate rechecks REND-081 to 086.
- D1 (owner, 2026-12-10): promote E1 and M2 into O5, with REND-088's 1.0 ms not met; M2's 2.52-5.98 ms is the measured cost carried.
## What stays on the tag
- `spike/e5-methods` f1c21f5bc: `e5.wgsl` with the ladder (`PLANET_SPIKE_E5_LADDER` 0 to 11; 3, 5 and 6 dropped behind constants), `PLANET_SPIKE_E5_BC`, the split masks, the BC7 mode-6 encoder and decoder in `e5lib.rs`, the twin `ground_reqs` (`e5-*`), E5-O5 (`oracle_e5`), the raw files of every run.
- Not built: a full BC7 or BC5 encoder; per-node set selection; option B+ (a note for D2: `lanes/digest/review/2026-12-10-d2-bplus-design.md`).
