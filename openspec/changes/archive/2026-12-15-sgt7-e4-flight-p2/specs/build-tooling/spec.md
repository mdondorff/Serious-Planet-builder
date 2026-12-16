## MODIFIED Requirements

### Requirement: BUILD-094 The flight replay drives a logged camera path through the viewer's managed loop
`test-render --perf --scene flight-replay --repro BUNDLE --replay-path PATH --out-dir DIR [--gpu-every N]` SHALL replay the path's poses (VIEW-024) through the viewer's managed loop: the pipelined rig over the bundle's world with the viewer's resident cap and the lit path, the camera on the path's own clock (Detail). It SHALL write `DIR/flight.txt`, one line per frame with the columns of the Detail, a waited frame's GPU time per pass on every Nth frame (default 30), and print the run's totals. `--perf` SHALL run it on the reference adapter after the readiness gate, `--perf-smoke` on the software adapter labelled never a measurement; without either flag it SHALL be refused.

Verify: A, C
Status: active
Source: Lead 2026-12-12 (S-GroundTex-6 E4: the owner's P1, P2 and the 20 ms CPU of the flight of 2026-12-11, frame 47911; the regions world and the bundle's launch options after the first RTX attempt), Lead 2026-12-13 (S-GroundTex-7 E4: stationary-camera `plan_age_frames` and bit-exact `pose_at`), VIEW-024, VIEW-026, STRM-016, REND-077, REND-028
Detail:
- the order of the checks: the inputs, then (with `--perf`) the reference-adapter check and the readiness gate;
- the inputs, checked before any GPU work: a terrain repro bundle with a world and its F9 path file (`frame-<n>-path.txt`); refused, naming the file or option: a missing `--repro`, `--replay-path` or `--out-dir`, a file that is not a terrain bundle, a seed-only bundle, a path that does not parse or holds no pose;
- the clock: frame k shows the pose at `t0 + elapsed`, `t0` the path's first sample time, `elapsed` the replay's wall time since its first frame; positions interpolate linearly, forward and up by a normalised linear blend (equal consecutive samples keep their bit-exact vectors without re-normalisation); the replay ends at the last sample's time;
- the line columns, in order: `frame wall_ms t_ms pose kind resident slots_in_use main_free evicted uploaded queued in_flight substituted blank plan_age_frames plan_ms scheduler_ms upload_ms record_ms gpu` and, on a waited frame, the named GPU times of REND-077 (`terrain water sky_view aerial_perspective sky_composite exposure_histogram exposure_adapt tonemap layer1 span`), else `-`; a replay frame does not time layer 1 (`-`);
  - `kind`: the drawn plan's `exact`, `stale` or `cover`; `substituted`: the plan's nodes drawn as a resident ancestor; `blank`: with nothing resident;
  - `plan_age_frames`: `0` when the drawn plan was made for this frame's exact camera (e.g. a stationary camera whose tiles are still streaming, P1), otherwise the frame minus the frame whose camera the drawn plan was made for; `-` for a cover;
  - `plan_ms` the worker time of a plan delivered in the frame (0 when none), `record_ms` the renderer's CPU record time;
- the waited frame: every Nth frame renders waited (`render(..., true)`) instead of submitting, which stalls the loop for that frame; its line says `gpu`, the others `-`; `--gpu-every 0` is refused;
- the totals: frames, the largest `resident`, the evictions, the frames with `substituted` or `blank` above 0 and the longest such run (P1), the largest `plan_age_frames` and the longest run above 0 in seconds (P2), the p50 and p95 of `plan_ms` over the frames that delivered a plan and of `record_ms` over all frames (the CPU), and the first waited frame's GPU times;
- the world: with `--regions FILE` the bundle's definition over the file's ready regions, opened as the viewer opens them (VIEW-079; `--rivers`, `--items` as there), its height field id checked against the bundle's (a difference is refused, naming both); without it the bundle's own world (VIEW-026's rebuild);
- the launch options: the regions file, the rivers mode (with regions), the look and the ground pack the window recorded (VIEW-071) are taken for each the command line does not give, each named in the log (`flight-replay: from the bundle: ...`); the recorded regions are left out, and named, when the command line names another world (`--store`, `--commit`, `--global-res`, `--erosion`, `--erosion-store`, `--allow-memory-bake`);
- not covered: a commit flight (`open_commit` is `cargo xtask repro --window`'s, BUILD-054); a pack folder changed in place since the flight (only its path is recorded); a recorded path missing on another machine refuses the run naming it, and the option overrides it;
- `cargo xtask perf stream flight-replay` passes `--repro`, `--replay-path`, `--out-dir` and `--gpu-every` through;
- `--perf-smoke` stops after 40 frames or at the path's end, and labels its totals never a measurement.

#### Scenario: The owner's flight
- **WHEN** the scene replays `frame-47911-path.txt` with its bundle on the reference machine
- **THEN** it draws every frame to the path's end and writes `flight.txt` and the totals

#### Scenario: A stationary camera with tiles still streaming
- **WHEN** the camera stops moving and its plan has landed while P1 tiles are still streaming
- **THEN** `plan_age_frames` is `0` and consecutive equal poses stay bit-exact through the final sample

#### Scenario: A seed-only bundle
- **WHEN** the bundle holds no world
- **THEN** the run is refused before any GPU work, naming the bundle

#### Scenario: Without a perf flag
- **WHEN** `--scene flight-replay` is given without `--perf` or `--perf-smoke`
- **THEN** the run is refused, naming the two flags
