## MODIFIED Requirements

### Requirement: REND-077 The ground baseline times every named pass at the bench's poses
`test-render --perf --scene ground-baseline --poses FILE --out-dir DIR --regions FILE` (the four regions of the bench world) and `test-render --perf --scene material-bench --poses FILE` (the synthetic bench, no store) SHALL, after the readiness gate, time each settled pose at 1440p with the clipmap shadow on, in three interleaved rounds of the product shader and the `NoMaterial` build (REND-044), 41 waited frames a round after the warm-up. For every named time they SHALL log the median of the round medians, the p95 over all timed frames and the spread of the round medians over the median, and flag a spread of 10 % or more that is also 0.05 ms or more. They SHALL print `TEXTURE_COMPRESSION_BC` of the adapter.

Verify: A, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E2; the gate numbers on the real bench, the material bench as the second run), REND-044, REND-052, REND-028, ADR 0020, epic ground-textures O1; owner 2026-12-08 (the gate is spread under 10 % or under 0.05 ms absolute: a tone-map pass of 0.05 ms moves by microseconds; layer 1 at low sun and `scene_copy` are tracked outside the sprint), lead 2026-12-08 (D2: the software adapter's BC fact in the CI log)
Detail:
- the named times, in the log's order: `terrain` (the milestone's "raster": the one GPU pass that draws the terrain), `terrain_no_material` (the build with the material map compiled out, `MeasureVariant::NoMaterial`), `material_map`, `layer1`, `water`, `sky_view`, `aerial_perspective`, `sky_composite`, `exposure_histogram`, `exposure_adapt`, `tonemap`, `scene_copy`, `span` (the frame's GPU span);
- `material_map` is REND-044's share: its median is the median of the per-round differences (the round median of the product draw minus that of the build without the map), its p95 the p95 of the product draw's frames minus that of the build's, its spread the largest minus the smallest per-round difference over the absolute median; its frames are those of the product draw;
- `layer1` is REND-052's total: the sum of the five resolve passes of a frame;
- the spread of every time is over its absolute median, so a share near zero or negative under noise is flagged, not passed; the p95 is the nearest rank, the `ceil(0.95 n)`-th smallest;
- the flag needs both: the spread is 10 % or more of the median and 0.05 ms or more in milliseconds (the log carries `flag_spread` and `flag_floor_ms`); a spread under the floor is timer jitter on a pass of hundredths of a millisecond;
- a time the frames did not run (no water in view) is logged as absent (`null`), never as 0;
- the log holds the scene, the adapter, `texture_compression_bc`, the size, `frames_per_round`, the rounds and, for every pose, every named time with `median_ms`, `p95_ms`, `spread`, `spread_ms`, `flag` and `frames` (all its timed frames); its default file is `perf/logs/ground-baseline.json` (`ground-baseline-material-bench.json` for the bench's run), or `--out`; the run's table is printed;
- `--regions FILE` (the ready regions of the file, as the viewer opens them: VIEW-079) and `--channels on` apply to `ground-baseline`, one poses file for each region (`docs/tools/poses/ground-baseline/`, run by `run-commands.txt`); the material bench takes its poses file (`docs/tools/poses/material-bench.toml`) and needs no `--out-dir`;
- ground detail is at full strength in both runs (REND-044);
- the adapter's facts (`TEXTURE_COMPRESSION_BC`, `TIMESTAMP_QUERY`, indirect draws) are one line, `adapter facts: ...` (`GpuContext::adapter_facts_line`): a window run prints it, and the tier C hello-triangle test prints it for the software adapter with its output kept when it passes, so the CI log of WARP and of lavapipe names the fact;
- a run on a software adapter, or on any adapter but the reference GPU, is refused (ADR 0020): the baseline is a measurement, never a smoke run;
- a window run reports the machine's readiness gate, and a refusal ends it.

#### Scenario: The statistics
- **WHEN** three round medians of 2.0, 2.1 and 2.0 ms with frames up to 2.6 ms are summarised
- **THEN** the median is 2.0 ms, the p95 is the 95th percentile of all the frames, the spread is 0.1 ms over 2.0, and the time is not flagged

#### Scenario: The floor
- **WHEN** a pass of 0.05 ms has round medians 0.050, 0.057 and 0.050 ms, and a pass of 0.35 ms has round medians 0.35 and 0.41 ms
- **THEN** the first has a spread of 14 % and 0.007 ms and is not flagged, and the second has 16 % and 0.06 ms and is flagged
