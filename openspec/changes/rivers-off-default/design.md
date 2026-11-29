## Decisions
- One constant: every default read goes through `RIVERS_DEFAULT` (cache: `BakeArgs`, `bake_entry`, `region_state`; app: `Options`, `WorldArgs`), so the flip is the constant and its comment; no call site changes.
- Tests that stated the old default are restated, not weakened: the app's region tests bake in the default mode and see an editor asked for rivers open none (the mirror of the E1 clause); the open line names `--rivers on`.
- A flagless bake has a new effective identity (the `norivers` word) while its bytes are those of `--rivers off` before: the same bytes under the same identity as an explicit `--rivers off` bake.
- No migration: stale commits are not rewritten (owner, 2026-11-05).
