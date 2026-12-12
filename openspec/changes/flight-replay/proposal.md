## Why
S-GroundTex-6 E4 (the lead, 2026-12-12): the owner's flight of 2026-12-11 showed P1 (tiles not resident on a horizon scan), P2 (the view lagging the camera by up to 30 s) and a CPU frame of about 20 ms at 8,086 plan nodes (frame 47911). F9 wrote the flight's camera path (`frame-47911-path.txt`, 525 samples over 60 s) and the world's repro bundle. The existing replay (VIEW-026) plans each pose on its own; it does not run the viewer's managed loop, so it cannot show residency, evictions, plan lag or the loop's CPU and GPU times.

## What Changes
- BUILD-094 (new, build-tooling): `test-render --perf --scene flight-replay --repro BUNDLE --replay-path PATH --out-dir DIR` replays the path through the viewer's managed loop (the pipelined rig over the bundle's world, the viewer's resident cap, the lit path) on the path's own clock, and writes one line per frame: residency, slots, evictions, the plan's nodes not resident, plan, scheduler, upload and record times, the drawn plan's age, and on every Nth frame a waited frame's GPU time per pass. It prints the run's totals for P1, P2 and the CPU.
- TEST-237 (new, testing): tier A the path's clock and interpolation, the line format and the totals on synthetic frames; tier A each refusal of the inputs and options; tier C VIEW-026's window test replays its own bundle and path (`--perf-smoke`, software adapter); on the RTX the owner's path end to end and the first pose's GPU totals within 10 % of the ground baseline at that pose.
- `cargo xtask perf stream flight-replay` passes the options through.
- VIEW-071 (modified): the F9 bundle records the window's `--regions` (with its `--rivers`), `--look` and ground pack; BUILD-094 opens the regions world from them (or `--regions FILE`) and checks its height field against the bundle's. The first RTX attempt found frame 47911's bundle unreplayable: it records the regions world but not the regions file.

Expected golden changes: none.
