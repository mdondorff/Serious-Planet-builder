## 1. Tier A
- [x] 1.1 The path's clock: the pose at an elapsed time (interpolation, before and after the samples)
- [x] 1.2 The line format and the totals (P1 runs, P2 plan age, CPU p50/p95) over synthetic frames
- [x] 1.3 The option checks: --repro, --replay-path, --out-dir; a seed-only bundle refused

## 2. The scene
- [x] 2.1 `flight-replay` in streamperf.rs over the lit Driver (the bundle's world, the viewer's resident cap)
- [x] 2.2 Every Nth frame waited with the GPU pass times
- [x] 2.3 Registration: lib.rs scene tables, `cargo xtask perf stream flight-replay`
- [x] 2.4 Tier C: VIEW-026's window test replays its own bundle and path with --perf-smoke on the software adapter

## 3. On the RTX (the lead's window)
- [ ] 3.1 The owner's path end to end; the first waited frame against ground-baseline at the first pose (10 %)
- [ ] 3.2 The table per path attributing P1, P2 and the 20 ms CPU (the row's record)

## 4. Close
- [ ] 4.1 numerics-reviewer (if a shader or core path moves), spec-guardian, verifier; prepush
