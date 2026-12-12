## 1. Tier A
- [x] 1.1 The path's clock: the pose at an elapsed time (interpolation, before and after the samples)
- [x] 1.2 The line format and the totals (P1 runs, P2 plan age, CPU p50/p95) over synthetic frames
- [x] 1.3 The option checks: --repro, --replay-path, --out-dir; a seed-only bundle refused

## 2. The scene
- [x] 2.1 `flight-replay` in streamperf.rs over the lit Driver (the bundle's world, the viewer's resident cap)
- [x] 2.2 Every Nth frame waited with the GPU pass times
- [x] 2.3 Registration: lib.rs scene tables, `cargo xtask perf stream flight-replay`
- [x] 2.4 Tier C: VIEW-026's window test replays its own bundle and path with --perf-smoke on the software adapter

## 2b. The regions world (after the first RTX attempt: the bundle of frame 47911 records the regions world, which the bundle alone cannot rebuild)
- [x] 2b.1 VIEW-071: the F9 bundle records `open_regions`, `open_rivers`, `open_look` and `open_ground_pack`; tier A round trip
- [x] 2b.2 BUILD-094: `--regions FILE` opens the regions world with the height-field check; the bundle's launch options fill what the command line leaves out; tier A

## 3. On the RTX (the lead's window)
- [ ] 3.1 The owner's path end to end; the first waited frame against ground-baseline at the first pose (10 %)
- [ ] 3.2 The table per path attributing P1, P2 and the 20 ms CPU (the row's record)

## 4. Close
- [ ] 4.1 numerics-reviewer (if a shader or core path moves), spec-guardian, verifier; prepush
