## ADDED Requirements

### Requirement: BUILD-094 The flight replay drives a logged camera path through the viewer's managed loop
`test-render --perf --scene flight-replay --repro BUNDLE --replay-path PATH --out-dir DIR [--gpu-every N]` SHALL replay the path's poses (VIEW-024) through the viewer's managed loop: the pipelined rig over the bundle's world with the viewer's resident cap and the lit path, the camera at each frame the path's pose at the elapsed replay time (interpolated between samples, the path's own clock). It SHALL write `DIR/flight.txt`, one line per frame with the columns of the Detail, a waited frame's GPU time per pass on every Nth frame (default 30), and print the run's totals. After the readiness gate it SHALL run on the reference adapter; `--perf-smoke` SHALL run it on the software adapter, labelled never a measurement.

Verify: A, C
Status: active
Source: Lead 2026-12-12 (S-GroundTex-6 E4: the owner's P1, P2 and the 20 ms CPU of the flight of 2026-12-11, frame 47911), VIEW-024, VIEW-026, STRM-016, REND-077, REND-028
Detail:
- the inputs: a terrain repro bundle with a world (a seed-only bundle is refused, naming it: the managed loop needs a world) and its F9 path file (`frame-<n>-path.txt`); refused like VIEW-026: no `--out-dir`, a path that does not parse or holds no pose;
- the clock: frame k shows the pose at `t0 + elapsed`, `t0` the path's first sample time, `elapsed` the replay's wall time since its first frame; positions interpolate linearly, forward and up by a normalised linear blend; the replay ends at the last sample's time;
- the line columns, in order: `frame wall_ms t_ms pose kind resident slots_in_use main_free evicted uploaded queued in_flight substituted blank plan_age_frames plan_ms scheduler_ms upload_ms record_ms gpu` and, on a waited frame, the named GPU times of REND-077 (`terrain water sky_view aerial_perspective sky_composite exposure_histogram exposure_adapt tonemap layer1 span`), else `-`; a replay frame does not time layer 1 (`-`);
  - `kind`: the drawn plan's `exact`, `stale` or `cover`; `substituted` and `blank`: the plan's nodes drawn as a resident ancestor and with nothing resident (P1);
  - `plan_age_frames`: the frame minus the frame whose camera the drawn plan was made for (`-` for a cover), the lag of P2;
  - `plan_ms` the worker time of a plan delivered in the frame (0 when none), `record_ms` the renderer's CPU record time;
- the waited frame: every Nth frame renders waited (`render(..., true)`) instead of submitting, which stalls the loop for that frame; its line says `gpu`, the others `-`;
- the totals: frames, the largest `resident`, the evictions, the frames with `substituted` or `blank` above 0 and the longest such run (P1), the largest `plan_age_frames` and the longest run above 0 in seconds (P2), the p50 and p95 of `plan_ms` and `record_ms` (the CPU), and the first waited frame's GPU times;
- `cargo xtask perf stream flight-replay` passes `--repro`, `--replay-path`, `--out-dir` and `--gpu-every` through;
- `--perf-smoke` stops after 40 frames.

#### Scenario: The owner's flight
- **WHEN** the scene replays `frame-47911-path.txt` with its bundle on the reference machine
- **THEN** it draws every frame to the path's end and writes `flight.txt` and the totals

#### Scenario: A seed-only bundle
- **WHEN** the bundle holds no world
- **THEN** the run is refused, naming the bundle
