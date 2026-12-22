## Why
- CI wall time is set by the slowest chain: `build` (both OSes, the slow one decides) then check, spec-lint and smokes inside the build, then A+B 3/3 at a median of 18.2 min (status Tracked `CI over BUILD-014's 16 min`, 2026-12-21; runs 50846162503, 50838910133 at 29.2 to 38.6 min).
- Owner (2026-12-21): open S3, CI pipeline phase 2, identical test set proved, no sccache.

## What changes
- `build` becomes `build-windows` and `build-linux`: each uploads the archive, `xtask` and `planet` and ends; the shards of an OS need only that OS's build.
- Check, spec-lint, licences, the determinism manifest and the run-mode starts leave the build: jobs of their own beside the shards (`determinism` needs the two manifest jobs).
- A+B runs in four parts per OS: `test --ab-shard N/4` (heavy bucket plus complement `hash:N/4`, as `--warp-shard`).
- Tier C on Linux in two hash parts. `WARP_SHARDS` stays: the 2026-12-21 parts measured 798, 823, 678 and 827 s (heavy bucket run serially plus the rest), within budget; the per-test durations of the logs do not add up to the part times, so a re-bucket would be a guess.
- Check runs on both OSes; spec-lint and licences run once, on Linux (they read the source and the manifests, not the platform).
- `cargo xtask shard-proof --archive-file FILE` and the `shard proof` CI job: the union of every sharding equals the unsharded list (BUILD-098).

## Out of scope
- sccache (S2 parked); any stage version, golden, manifest or engine change; test selection or limits.

## Impact
- Specs: build-tooling (BUILD-018, BUILD-036 modified; BUILD-098 added).
- Code: `.github/workflows/ci.yml`, `xtask/src/{testcmd,repocheck,main}.rs`.
- Numerics: none.
