## ADDED Requirements

### Requirement: TEST-237 The flight replay is tested on its clock, its lines and its totals, and on the owner's path
BUILD-094 SHALL be tested: at tier A, the pose at an elapsed time (before the first sample, between two, after the last), the line's columns and the totals over synthetic frames; at tier C, a short synthetic path over a small world on the software adapter (`--perf-smoke`) that runs to its end and writes a line per frame with GPU times on the Nth frames only; and on the reference machine the owner's path (frame 47911) end to end, with the first waited frame's `terrain` and `span` within 10 % of the ground baseline (REND-077) at the path's first pose.

Verify: A, C
Status: active
Source: Lead 2026-12-12 (S-GroundTex-6 E4's gates), BUILD-094, REND-077
Detail:
- the 10 % comparison: the ground baseline's medians at the first pose (a poses file written from the path's first sample) against the replay's first waited frame, on the same build and pack;
- the owner's path runs in a window the lead grants (not in CI: the bundle and the path are the owner's capture, kept outside the repository).

#### Scenario: The clock
- **WHEN** samples at t 0 ms and t 100 ms are read at elapsed 50 ms and at elapsed 250 ms
- **THEN** the first pose is halfway between the two samples and the second is the last sample, with the replay at its end
