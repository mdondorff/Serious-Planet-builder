## MODIFIED Requirements

### Requirement: BUILD-018 Tier C runs from the OS build archive, in four balanced parts on Windows and two on Linux
Each OS SHALL build its workspace test binaries and `xtask` once into a nextest archive (`build-windows`, `build-linux`, `test --archive-out FILE`) and upload both; the tier-C jobs (`windows (WARP) C 1/4` to `C 4/4`, `linux (lavapipe) C 1/2` and `2/2`) SHALL run from their OS's archive with no build and no `rust-cache` restore, each needing only its own OS's build. Each Windows part SHALL run `test gpu --archive-file FILE --warp-shard N/4` (four disjoint heavy buckets plus complement `--partition hash:N/4`), so every tier-C test runs in exactly one part within BUILD-014's 16 min budget and `warp-heavy` holds within each part. Each Linux part SHALL run `test gpu --archive-file FILE -- --partition hash:N/2`. Artifacts SHALL carry the part (`review-<OS>-N`, `test-logs-<OS>-gpu-N`).

Verify: A
Status: active
Source: opus-planner (2026-10-19; 2026-11-03, inbox #74; #1125); ag2 companion `4B` (2026-12-19: unified single OS build archive, zero rust-cache on archive runners, balanced `--warp-shard N/4` replacing unbalanced `count:N/4`); S-Instancing-1 S3 (2026-12-21: per-OS build jobs, Linux tier C in two parts; the WARP buckets are unchanged, their parts measured 678 to 827 s on 2026-12-21), BUILD-005, BUILD-014

#### Scenario: Balanced parts from the OS archive
- **WHEN** the repository check test reads the workflow file
- **THEN** `build-windows` and `build-linux` each archive the workspace and upload `ci-archive-<OS>` and `ci-xtask-<OS>`, the Windows tier-C job holds four parts that need `build-windows` and run `--warp-shard {part}/4`, the Linux tier-C job holds two parts that need `build-linux` and run `-- --partition hash:{part}/2`, none restores `rust-cache`, and all carry the part in their artifact names

#### Scenario: The archive and target-selection arguments
- **WHEN** `test --archive-out FILE`, `test gpu --archive-out FILE`, `--archive-file FILE`, `--warp-shard N/4` and `--ab-shard N/4` are given alone, together, or with `test fast`
- **THEN** `test --archive-out` archives `--workspace`, `test gpu --archive-out` archives `gpu_all` of `planet` and `planet-render`, non-archive A/A+B builds exclude `gpu_all` (and `test fast` excludes `oracle_all`), the `--warp-shard` and `--ab-shard` buckets are pairwise disjoint and resolve to real tests, and invalid combinations are refused with their reason

### Requirement: BUILD-036 Tiers A and B run in four archived parts per OS; each OS builds alone and the checks run beside the shards
CI SHALL build once per operating system in its own job (`build-windows`, `build-linux`): the workspace archive, uploaded with `xtask` and `planet`, and nothing else. Check (both OSes), spec-lint and licences (CON-27) (once, on Linux), the determinism manifest (GEN-003) and the run-mode starts (CON-01) SHALL be jobs of their own that need no test shard; `determinism` SHALL need the two manifest jobs. The A+B jobs (`A+B 1/4` to `4/4` per OS) SHALL need only their OS's build, restore no `rust-cache`, and run `test --archive-file FILE --ab-shard N/4` (BUILD-098), artifacts carrying the part (`test-logs-<OS>-ab-N`, `review-<OS>-ab-N`).

Verify: A
Status: active
Source: opus-planner (2026-11-03, inbox #79, #1134; ab-balanced-parts); ag2 companion `4B` (2026-12-19: single OS build archive eliminates 6 redundant compiles, archive-aware `oracle_test_layout`, `determinism` decoupled from `test`); S-Instancing-1 S3 (owner, 2026-12-21: per-OS build jobs, post-archive checks off the critical path, four A+B parts), BUILD-005, BUILD-014

#### Scenario: Per-OS builds, four archived parts, checks beside them
- **WHEN** the repository check test reads the workflow file
- **THEN** each build job runs the archive step and the uploads and none of the checks; `check`, `spec-lint`, `licences` and the manifest jobs exist and need no test shard; `determinism` needs both manifest jobs; each A+B job needs only its own OS's build, restores no `rust-cache`, holds parts 1 to 4 running `--archive-file ... --ab-shard {part}/4`, and carries the part in its artifact names

## ADDED Requirements

### Requirement: BUILD-098 Every sharding of CI runs each test exactly once
The union of the parts of every sharding of the CI workflow SHALL equal the unsharded `nextest list` of the same archive: no test missing, none twice. The shardings are the A+B parts (`test --ab-shard N/4`: four disjoint heavy buckets plus the complement with `--partition hash:N/4`), the tier-C Windows parts (`--warp-shard N/4`, BUILD-018) and the tier-C Linux parts (`--partition hash:N/2`). `cargo xtask shard-proof --archive-file FILE` SHALL fail naming every test that runs in no part, in two parts, or in a part but not in the list, and every bucket entry that names no test; the `shard proof` CI job SHALL run it on the Linux archive of every run.

Verify: A
Status: active
Source: S-Instancing-1 S3 (owner, 2026-12-21: identical test set proved), BUILD-018, BUILD-036, BUILD-014
Detail:
- A tier-A test holds the buckets disjoint, non-empty and resolving to real functions, and the workflow's part counts equal the sharding's.
- `--ab-shard N/4` belongs to `test` (tiers A and B), not to `test fast`, `test gpu` or `--archive-out`; `--warp-shard N/4` keeps its rules (BUILD-018).
- The buckets are balanced on measured durations of the 2026-12-21 main run (`docs/tools/perf/ci-history.tsv` has the job times; the per-test times come from the run's `test-logs-*` artifacts); a re-balance is a change of the constants only.
- The proof runs on the Linux archive: test names do not depend on the OS and the buckets name no `cfg`-gated test; a bucket entry absent from that archive fails it.
- No sccache (S2, parked).

#### Scenario: A test is in exactly one part
- **WHEN** `shard-proof` lists tier A+B, tier C on Windows and tier C on Linux from the Linux archive, unsharded and by part
- **THEN** each union equals its unsharded list, every test appears once, and a test dropped from or doubled across the parts is named with its parts

#### Scenario: A part's difference is named
- **WHEN** the parts of a sharding miss one test, repeat one and add one that is not in the list
- **THEN** the difference names each of the three with its label and parts
