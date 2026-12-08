## ADDED Requirements

### Requirement: TEST-218 The ground baseline's statistics, log and options are tested without a measurement
The statistics of REND-077, the shape of its log and the options of its scene SHALL be tested at tier A.

Verify: A
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E2), REND-077, REND-044, TEST-050
Detail:
- tier A (`baselinestats`): the median of round medians, the nearest-rank p95 over all frames, the spread over the median and the 10 % flag on fixed series (an odd and an even count, one round, an empty series, a series with a spike that moves neither the median nor the p95 of the 41 frames of a round); the material map's share is the difference of the round medians and its p95 the difference of the p95s;
- tier A: the log holds every named time of every pose with `median_ms`, `p95_ms`, `spread`, `spread_ms`, `flag` and `frames`, the adapter, the BC fact, the size, the frames and the rounds; a time the frames did not run is `null`;
- tier A (app): `--regions` is taken by `capture-stills`, `shadow-cost`, `shadow-layer1` and `ground-baseline`, excludes a stored world, a commit and the old layer, and is refused for the other scenes naming the four; `--poses` names `ground-baseline`; a run of either scene on a software adapter is refused as not a discrete GPU;
- tier A (xtask): `perf stream ground-baseline` and `perf stream material-bench` pass `--regions`, `--poses`, `--out-dir`, `--rivers` and `--channels` to the scene and is not part of `perf stream all`.
- the measurement itself is the lead's window (REND-077): it is not a test.

#### Scenario: The log
- **WHEN** the rows of two poses are written to the log, one without water
- **THEN** every named time of both poses has the six fields, the pose without water has `water` as `null`, and the adapter, the BC fact and the size are there
