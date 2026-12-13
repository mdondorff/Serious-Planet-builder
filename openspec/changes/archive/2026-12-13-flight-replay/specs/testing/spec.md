## ADDED Requirements

### Requirement: TEST-237 The flight replay is tested on its clock, its lines and its totals, and on the owner's path
BUILD-094 SHALL be tested at tier A, at tier C and on the reference machine, each as the Detail lists.

Verify: A, C
Status: active
Source: Lead 2026-12-12 (S-GroundTex-6 E4's gates), BUILD-094, REND-077
Detail:
- tier A: the pose at an elapsed time (before the first sample, between two, after the last), the line's columns, the totals over synthetic frames, each refusal of BUILD-094's inputs and options, the height-field check of the regions world, the launch options taken from a bundle unless given, and the launch record a window writes (VIEW-071);
- tier C: the window test of VIEW-026 replays its own bundle and path with `--perf-smoke` on the software adapter (at most 40 frames or to the path's end, a line per frame, GPU times on the Nth frames only);
- the reference machine: the owner's path (frame 47911) end to end, with the first waited frame's `terrain` and `span` within 10 % of the ground baseline (REND-077) at the path's first pose;
- the 10 % comparison: the ground baseline's medians at the first pose (a poses file written from the path's first sample) against the replay's first waited frame, on the same build and pack;
- the owner's path runs in a window the lead grants (not in CI: the bundle and the path are the owner's capture, kept outside the repository); its two gates are recorded in the row, not asserted by a test;
- the tier-C smoke is part of VIEW-026's window test and is skipped with it where no display exists (`PLANET_NO_DISPLAY`).

#### Scenario: The clock
- **WHEN** samples at t 0 ms and t 100 ms are read at elapsed 50 ms and at elapsed 250 ms
- **THEN** the first pose is halfway between the two samples and the second is the last sample, with the replay at its end

#### Scenario: The smoke
- **WHEN** the window test replays its bundle and path with `--perf-smoke --gpu-every 5`
- **THEN** `flight.txt` holds at most 40 frame lines, the line of frame k says `gpu` exactly when k is a multiple of 5, and the run prints the smoke label and the totals
