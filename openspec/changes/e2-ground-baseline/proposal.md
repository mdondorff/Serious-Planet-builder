## Why
S-GroundTex-1 E2 [ground-textures O1] (lead, 2026-12-07): no cost numbers exist for the ground before the material system is built. D1 (the ground share of BUDG-002) and D2 (BC7 or an RGBA8 fallback) need a baseline: the terrain pass, the material map's share (REND-044), layer 1 (REND-052), the frame's other GPU passes, and the adapter's `TEXTURE_COMPRESSION_BC`, on the bench's poses (the four regions of `worlds/s9-bench-c1`: water, shadow layer 1 on), repeatable from one scripted capture.

## What Changes
- REND-077 (new): `test-render --perf --scene ground-baseline --poses FILE --regions FILE` (run by `perf stream ground-baseline`; the gate numbers, on the four regions of `worlds/s9-bench-c1`) and `--scene material-bench` (the synthetic bench, store-free, for repeatable comparisons) time, after the readiness gate, each settled pose at 1440p in three interleaved rounds of the product shader and the `NoMaterial` build: the terrain pass, the material map's share, layer 1's five passes, water, the atmosphere's three passes, the exposure and tone-map passes, the scene copy and the frame's GPU span. For every named time the log holds the median of the round medians, the p95 over all timed frames and the spread of the round medians over the median; `TEXTURE_COMPRESSION_BC` of the adapter is printed. It is a baseline, not a pass/fail: a time with a spread over 10 % is flagged.
- `--regions FILE` opens the ready regions of a regions file for the stills scenes (`capture-stills`, `shadow-cost`, `shadow-layer1`, `ground-baseline`) as the viewer does (VIEW-079), with `--channels on` allowed.
- TEST-218 (new): tier A for the statistics (median of round medians, p95, spread, the flag) and the log's shape; the option checks and the refusal of a software adapter (both scenes), all at tier A.
- No shader, stage or golden change; the renderer only reports the adapter's `TEXTURE_COMPRESSION_BC`. The per-pass GPU times are those of REND-028; nothing new is stamped.

## Impact
- Specs: renderer (REND-077), testing (TEST-218). Code: `crates/app/src/{baselinestats,stills,streamperf,lib}.rs`, `crates/render/src/{lib,gate}.rs` (the BC fact), `xtask/src/testcmd.rs` (the scene name); poses files `docs/tools/poses/ground-baseline/{alpine,hills,piedmont,coast}.toml`.
- Not in this change: a budget verdict (D1 decides), the window itself (the lead opens it), a lavapipe run (CI).
