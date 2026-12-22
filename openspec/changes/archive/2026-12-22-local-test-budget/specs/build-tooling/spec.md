## MODIFIED Requirements

### Requirement: BUILD-016 The pre-push gate is one command
`cargo xtask prepush` SHALL run, in this order and stopping at the first failure, `cargo xtask check` (fmt, clippy, layering), `cargo xtask test fast`, and `cargo xtask test gpu` (tier C on the software adapter) when the branch's changed files (the diff against `origin/main` and the working tree, as `test fast` reads them) include a golden-producing path. A path is golden-producing when it is in `crates/render`, `crates/frame`, `crates/generators`, `crates/core`, `crates/streaming`, `crates/world-def`, `crates/cache`, `crates/app` or `crates/testkit` (but not an `examples/` or `benches/` file of them, nor a test file other than `tests/gpu_*.rs`), ends in `.wgsl`, is under `tests/goldens/`, or is `Cargo.toml`, `Cargo.lock` or under `.cargo/`. `crates/editor`, `crates/perf`, `xtask/`, `docs/`, `openspec/`, `.github/` and root files are not. The command prints which of the two cases applies before it starts, the name of each step as it begins, and at the end one line with the time of every step and the total (the scenario below); a failure ends the command with a non-zero status. Golden differences that appear on the lavapipe adapter only stay CI's job (ADR 0061).

Verify: A
Status: active
Source: owner and opus-planner (2026-10-19); ag2 companion `EFF A` F3 (2026-12-22: deduplicate `gate --small` when identical software-adapter test already passed in this prepush's `test gpu`)
Detail:
- `gate --small` deduplication (F3, 2026-12-22): when a `prepush` run includes `test gpu` covering `planet::gpu_all` `gpu_window` on `PLANET_ADAPTER=software` (full tier C or a scoped run selecting `gpu_window`), the static step plan omits the trailing `gate --small` step; at runtime `knowntierc::gpu_step` checks this run's `test-gpu-*.log` for a completed run (`Summary [`) with an exact `PASS [` line and no failure for `planet::gpu_all gpu_window::the_gate_passes_on_a_small_world_without_the_chunk_stage_which_is_the_default`. If confirmed passed, `gate --small` is skipped with a printed note; if not confirmed (for example `test gpu` passed via `BUILD-056` after that test aborted or timed out, or no log was readable), `prepush` runs `gate --small` as a fallback. When `test gpu` does not run or its `BUILD-095` scope excludes `gpu_window`, `gate --small` stays in the step plan unchanged.

#### Scenario: Gate small deduplication
- **WHEN** `prepush` plans an app window diff or `--full` (where `test gpu` runs `gpu_window` on `PLANET_ADAPTER=software`) versus a render-only diff or an editor-only diff, and when `test gpu` does or does not confirm `the_gate_passes_on_a_small_world_without_the_chunk_stage_which_is_the_default` passed in its log
- **THEN** the first omits duplicate `gate --small` when confirmed passed and falls back to running `gate --small` if not confirmed, while the render-only and editor-only plans keep `gate --small`

### Requirement: BUILD-049 The tests over 60 s on the Windows runner run one at a time
On CI (`--profile ci`, selected by the CI workflow and automatically when `CI` is set on software runs), the nextest profile SHALL keep the Windows runner `gpu_all` tests over 60 s in `warp-heavy` (`max-threads = 1`), `heavy-window` at `2` and `gpu-tier` at `8`, with `BUILD-098`'s shard proof running against `--profile ci`. Local software runs (`profile.default`) SHALL use separate local test groups (`local-warp-heavy`, `local-heavy-window`, `local-gpu-tier`) raised only after three clean scoped `test gpu` runs on the same commit. Neither profile SHALL change a slow-timeout, a test body, a skip or a retry.

Verify: A
Status: active
Source: Architect 2026-11-10 (the `look-2km` smoke took 248 s beside nine heavy tests in CI run 42780685812, `C 1/4`); ag2 companion `EFF A` F2 (2026-12-22: separate `[profile.ci]` from local `[profile.default]` after 3x local falsification), BUILD-003, BUILD-045, BUILD-098
Detail:
- `[profile.ci]` inherits `[profile.default]` (keeping all declared 450 s / 300 s slow-timeouts, priorities, `threads-required` and `success-output` rules) and overrides the four `gpu_all` test-group rules back to `warp-heavy` (`1`), `heavy-window` (`2`) and `gpu-tier` (`8`), including the `platform = 'cfg(windows)'` override naming the eight 60 s+ tests plus `gpu_water_coverage`.
- Every CI shard job (`test-windows`, `test-linux`, `gpu`, `gpu-linux`) passes `--profile ci`, `testcmd` also adds `--profile ci` when `CI` is set on software runs without an explicit `--profile` / `-P`, and `cargo xtask shard-proof` lists tests with `--profile ci` (`BUILD-098`).
- Local software runs (`[profile.default]`) use `local-warp-heavy = 2`, `local-heavy-window = 2` and `local-gpu-tier = 4` (verified across 3 consecutive idle scoped `test gpu` runs at 4 total WARP threads: `539.7 s`, `532.4 s`, `536.3 s` vs `761.6 s` `--profile ci` baseline, 0 timeouts, 0 `0xc0000005`; higher 8-12 process caps were falsified by `0xc0000005` / `gpu_skeleton` 300 s timeout); `--real` continues to use `[profile.real-gpu]` with `real-gpu-heavy = 2` and `REAL_GPU_THREADS = 4`.

#### Scenario: CI and local nextest profiles
- **WHEN** `.config/nextest.toml` and `.github/workflows/ci.yml` are checked
- **THEN** `[profile.ci]` keeps `warp-heavy = 1`, `heavy-window = 2`, `gpu-tier = 8` (including the `cfg(windows)` override) with no slow-timeout or retry change, every CI shard job passes `--profile ci`, and `[profile.default]` routes local software `gpu_all` tests to `local-warp-heavy`, `local-heavy-window` and `local-gpu-tier` while leaving tiers A and B uncapped

### Requirement: BUILD-096 Prepush holds the heavy-run lock exclusively
`cargo xtask prepush` SHALL acquire the machine-wide heavy-run lock (`BUILD-026`, `tmp/heavy/`) exclusively whenever its plan needs a heavy slot (`BUILD-080`), waiting in arrival order (`BUILD-081`) until every slot is free and holding every slot until prepush finishes; a docs-only prepush (`spec-lint` alone) SHALL take no slot or scratch folder. While xtask holds a local exclusive non-perf lock, it SHALL set `CARGO_BUILD_JOBS=12` and `NEXTEST_TEST_THREADS=12` (clamped to host parallelism) unless set in the environment; shared slot runs SHALL default to `4` and `4`; explicit environment values SHALL always win and perf windows SHALL never raise concurrency.

Verify: A
Status: active
Source: S-Erosion-10 side track S1 (lead handoff 2026-12-19: one heavy run at a time for prepush); ag2 companion `EFF A` F1 (2026-12-22: xtask-owned exclusive P-core concurrency budget with explicit env override), BUILD-026, BUILD-080, BUILD-081, TEST-250
Detail:
- `prepush` uses `heavy::with_exclusive("prepush", ...)` (holding all `PLANET_HEAVY_SLOTS` slots, holder notes labelled `exclusive`), preventing concurrent heavy jobs from contending on CPU, RAM and WARP during prepush;
- if another heavy job already holds any slot, `prepush` takes a FIFO ticket (`BUILD-081`) and prints `waiting for <holders>; \`prepush\` is queued`;
- when `--full` is passed, `prepush` includes `test gpu` and therefore needs the exclusive heavy lock even on a diff with no golden-producing crate path;
- concurrency budget (`heavy::concurrency_env_for`): when `CI` is unset and `xtask` holds an exclusive non-perf lock (`allows_exclusive_concurrency`: excludes `perf*` and `relief-timing*`), `xtask` injects `CARGO_BUILD_JOBS` (12) and `NEXTEST_TEST_THREADS` (12, capped at `SOFTWARE_GPU_THREADS = 4` on local software `test gpu` per the F2 falsification), each clamped to `available_parallelism().max(1)`, only for variables not already set to a non-empty value in the environment; shared slot runs inject `4` and `4` when unset; explicit `CARGO_BUILD_JOBS` / `NEXTEST_TEST_THREADS` (including companion's 4/4 launcher per ADR 0128 point 5), CLI `-j`/`--test-threads`, and `test gpu --real`'s `REAL_GPU_THREADS = 4` always win; CI and unlocked runs inject nothing.

#### Scenario: Exclusive vs shared concurrency budget
- **WHEN** concurrency environment variables are computed for exclusive non-perf, shared 2-slot, explicit env override, CI, unlocked, and `perf` / `relief-timing` modes
- **THEN** exclusive non-perf sets `12` / `12` (clamped to host parallelism), shared sets `4` / `4`, explicit env vars override each variable independently, and CI, unlocked, `perf` and `relief-timing` never raise concurrency
