# Learnings archived from S-GroundTex-5 (housekeeping 2026-12-17; moved verbatim from docs/learnings.md)

## 2026-12-11 Texture sets chosen by the top two slots step where one set's slots split the weight
Scope: renderer surface material (REND-080, REND-091)
- Choosing sets by the top two material slots steps wherever two slots of one set split the weight (F9 31857: an ellipse along a break-up-shifted precipitation contour, grass dropped as the third). Summing the weights per set first and blending over the third, `w_i = (s_i - s3) / (s1 + s2 - 2 s3 + 0.02)`, is continuous in the weights; a three-way tie gives the flat level.
- Generate `sm_mean` from the uniform's bytes: from the plan's raw table every material fell into layer 0, which only a picture showed.

## 2026-12-11 Library normal maps: proxy bounds miss, stereographic halves the error, lengths are not 1
Scope: ground texture pack (REND-090, BUILD-092)
- BC5 normals missed bounds set before data; a stereographic direction halves Rock030's p99 at 1024 (9.3 against 16.4 degrees).
- ambientCG normal maps are not unit length: under M2's length shading each set darkens by its mean g (128 / 1024: Grass004 0.51 / 0.56 to Snow006 0.91 / 0.93); `pack.toml` records `mean_g`. Whether to divide by it is a look question (E4).
