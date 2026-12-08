## ADDED Requirements

### Requirement: REND-077 The ground baseline times every named pass at the bench's poses
`test-render --perf --scene ground-baseline --poses FILE --regions FILE` (the four regions of the bench world) and `test-render --perf --scene material-bench --poses FILE` (the synthetic bench, no store) SHALL, after the readiness gate, time each settled pose at 1440p with the clipmap shadow on, in three interleaved rounds of the product shader and the `NoMaterial` build (REND-044), 41 waited frames a round after the warm-up. For every named time they SHALL log the median of the round medians, the p95 over all timed frames and the spread of the round medians over the median, and flag a spread of 10 % or more. They SHALL print `TEXTURE_COMPRESSION_BC` of the adapter.

Verify: A
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E2; the gate numbers on the real bench, the material bench as the second run), REND-044, REND-052, REND-028, ADR 0020, epic ground-textures O1
Detail:
- the named times are the terrain pass (the milestone's "raster": the one GPU pass that draws the terrain), the material map's share (REND-044: the product draw minus the build with the material map compiled out, `MeasureVariant::NoMaterial`; its p95 is that of the full draw minus that of the build without the map), layer 1 (REND-052: the five resolve passes, their sum), water, sky view, aerial perspective, sky composite, exposure histogram and adapt, tone map, the scene copy and the frame's GPU span;
- a time the frame did not run (no water in view) is logged as absent, never as 0;
- the log is `perf/logs/ground-baseline.json` (poses, each with its named times as `median_ms`, `p95_ms`, `spread`, `spread_ms`, `flag`, `frames`), and the run's table is printed; `--regions FILE` (the ready regions of the file, as the viewer opens them: VIEW-079) and `--channels on` apply to `ground-baseline`, one poses file for each region (`docs/tools/poses/ground-baseline/`); the material bench takes its poses file (`docs/tools/poses/material-bench.toml`);
- ground detail is at full strength in both runs (REND-044);
- a run on a software adapter, or on any adapter but the reference GPU, is refused (ADR 0020): the baseline is a measurement, never a smoke run;
- a window run reports the machine's readiness gate, and a refusal ends it.

#### Scenario: The statistics
- **WHEN** three round medians of 2.0, 2.1 and 2.0 ms with frames up to 2.6 ms are summarised
- **THEN** the median is 2.0 ms, the p95 is the 95th percentile of all the frames, the spread is 0.1 ms over 2.0, and the time is not flagged
