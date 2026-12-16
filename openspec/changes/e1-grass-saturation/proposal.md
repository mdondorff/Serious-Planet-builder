## Why
- S-GroundTex-8 E1: with `far_g` fixed the Earth default grass reads too saturated (owner, 2026-12-15, during the TEST-235 bless); the lead set a cut of about 15 % chroma at the same luminance, not more (grass is an artist's data decision later).

## What changes
- LOOK-015: the grass default albedo `0.10, 0.20, 0.045` becomes `0.110, 0.195, 0.063` (luminance 0.1674 against 0.1676 of Rec. 709, chroma times 0.85). Pure look data in `crates/frame/src/look/file.rs`; no key, no schema bump, no shader change.
- A look file that lists grass keeps its value; a file without the list takes the new default (LOOK-015's rule for a changed default).

## Expected golden changes:
- the lit goldens of TEST-235 that draw grass with the Earth default: the grass albedo moves by 15 % chroma; `affects=lit`.

## Impact
- crates/frame (look defaults), spec look (LOOK-015).
- Cost: none (a constant of the plan's table).
