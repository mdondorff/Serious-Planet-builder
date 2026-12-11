## Decisions
- Option (1) of 2026-12-11 (lead): the sea term gated by the node's sea mark, the fill depth per pixel everywhere. Ungated (option 2) would draw every dry depression under the sea as seabed; a mask (option 3) is new baked data.
- The sea mark is the water plan's own fact: `WaterNode.lake` false, the node's body not a lake (`lake_of_body`); `mask == None` is not enough (a lake past the atlas's slots or without a lake source has none).
- `max(sea, fill)`: on a sea node over a lake bed both apply; the larger wins (deeper water decides the material).
- The CPU function is the authority (TEST-226's class): the shader computes the same f32 operations, bit-exact.

## Measures
- Node-shaped step: at a shared node edge, the liquid depth of the same ground point read with each node's word. REND-092 makes it a function of the point's `h` and `fill` alone except across a sea / not-sea edge where `h < W_sea` (the known limit).
- F9 pose: the stills scene at `f9.toml` (bench world s9-bench-c1, seed 14), view 14 (dominant material) and lit, before and after; the count of node-edge steps from the frame's plan and tiles.
- Cost: the stills' or bench's ground shading with the function on, before and after, RTX (a perf window), at most 0.05 ms.

## Cost table (RTX, material-bench --perf, function on; terrain median ms, two runs each; 2026-12-11)
| pose | before r1 | before r2 | after r1 | after r2 | after - before |
|---|---|---|---|---|---|
| cone-lowsun | 15.356 | 15.516 | 15.303 | 15.383 | -0.093 |
| cone-normal | 2.866 | 2.890 | 2.903 | 2.877 | +0.012 |
| cone-oblique | 16.841 | 17.065 | 16.963 | 16.765 | -0.089 |
| edge-across | 18.586 | 18.499 | 18.219 | 18.567 | -0.149 |
| lod-step-high | 19.320 | 19.250 | 19.364 | 19.494 | +0.144 |
| lod-step-near | 15.189 | 15.095 | 14.923 | 14.970 | -0.195 |
| pad-eye | 9.146 | 9.129 | 9.173 | 9.034 | -0.034 |
| pad-footprint | 2.177 | 2.170 | 2.183 | 2.157 | -0.003 |
| pad-material | 2.234 | 2.481 | 2.245 | 2.458 | -0.006 |
| pad-top | 16.561 | 16.372 | 16.434 | 16.453 | -0.023 |
| rough-mid | 3.177 | 3.216 | 3.165 | 3.149 | -0.040 |
| rough-near | 3.800 | 3.863 | 3.780 | 3.738 | -0.073 |
