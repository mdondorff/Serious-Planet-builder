## Why
The owner's E3 flight (2026-12-03) is rivers off and comes before E4 flips the default (lead, 2026-11-28, S-Erosion-1 E1 follow-up). The editor read only the default mode, so a rivers-off commit read `stale` and did not open.

## What Changes
- `editor --rivers on|off` (default `RIVERS_DEFAULT`, on): the bake mode whose region commits read `ready` and open; it goes into the same `region_inputs_id` check as `bake-region` (`region_state_for`), through `Options::rivers`, `WorldArgs::rivers` and `ready_commits(.., rivers)`.
- The open line (`BakeArgs::open_command`, the editor's per-box Open) adds `--rivers <mode>` when the mode is not the default, so the line `bake-region --rivers off` prints reopens its commits.

## Impact
- Specs: VIEW-079 (a scenario), BUILD-078 (the printed command scenario), TEST-168 (the editor clause).
- Code: `crates/app/src/{lib,window,regionedit}.rs`, `crates/cache/src/regions_file.rs`; tier-A tests in `crates/app/src/{lib,regionedit}.rs` and `crates/cache/tests/regions_file.rs` (TEST-168).
