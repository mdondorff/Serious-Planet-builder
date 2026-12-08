## MODIFIED Requirements

### Requirement: TEST-218 The ground baseline's statistics, log and options are tested without a measurement
The statistics of REND-077, the shape of its log and the options of its scenes SHALL be tested at tier A, and the adapter's facts line at tier C.

Verify: A, C
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E2), REND-077, REND-044, TEST-050; owner 2026-12-08 (the floor of the flag), lead 2026-12-08 (the adapter's BC fact in the CI log)
Detail:
- tier A (`baselinestats`): the median of round medians, the nearest-rank p95 over all frames, the spread over the absolute median and the flag (10 % or more of the median and 0.05 ms or more) on fixed series (an odd and an even count, one round, an empty series, a series with a spike that moves neither the median nor the p95 of the 41 frames of a round; a 14 % spread of a 0.05 ms pass (0.007 ms) under the floor not flagged, a 16 % spread of 0.06 ms flagged, 0.1 ms of 5 % not flagged);
- tier A: the material map's share is the median of the per-round differences with the difference of the p95s; a share that is zero or negative under noise is flagged; its frames are those of the product draw;
- tier A: the log holds the scene (of either run), the adapter, the BC fact, the size, `frames_per_round`, the rounds and the flag's two limits (`flag_spread`, `flag_floor_ms`), and every named time of every pose with `median_ms`, `p95_ms`, `spread`, `spread_ms`, `flag` and `frames`; a time the frames did not run is `null`;
- tier A (app): `--regions` is taken by `capture-stills`, `shadow-cost`, `shadow-layer1` and `ground-baseline`, excludes `--store`, `--commit`, `--erosion`, `--erosion-store`, `--global-res`, `--allow-memory-bake`, `--class-source` and `--legacy-source`, and is refused for the other scenes naming the four; `--poses` names `ground-baseline`; a run of either scene on a software adapter is refused as not a discrete GPU;
- tier A (xtask): `perf stream ground-baseline` and `perf stream material-bench` pass `--regions`, `--poses`, `--out-dir`, `--rivers`, `--channels`, `--size` and `--seed` to the scene, and neither is part of `perf stream all`;
- tier C (`gpu_hello_triangle`): the test prints `adapter facts: ...` with `TEXTURE_COMPRESSION_BC yes` or `no` for the software adapter, and `.config/nextest.toml` keeps its output when it passes, so the CI log names the fact (D2 of S-GroundTex-1);
- the measurement itself is the lead's window (REND-077): it is not a test.

#### Scenario: The log
- **WHEN** the rows of two poses are written to the log, one without water
- **THEN** every named time of both poses has the six fields, the pose without water has `water` as `null`, and the scene, the adapter, the BC fact and the size are there
