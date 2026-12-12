## MODIFIED Requirements

### Requirement: VIEW-071 An F9 bundle records the commit and the site of the run
An F9 repro bundle written by a window SHALL record in its head the options it was started with (the lines of the Detail), each path absolute and escaped as a world line, so that a replay opens the same world, look and pack at the same place. A run without an option records no line for it. The bundle format stays version 3; a bundle without the lines reads as before, the lines survive a write and a read, and a build that predates a line refuses a bundle that holds it. `open_commit` and `open_site` are read by `cargo xtask repro --window` (BUILD-054), the others by the flight replay (BUILD-094); none decides anything in the plan replay of VIEW-026.

Verify: A
Status: active
Source: Lead 2026-11-13 (P2 E3), crusader's #124 diagnosis (a bundle without --commit cannot be replayed faithfully), VIEW-024, VIEW-069; Lead 2026-12-12 (S-GroundTex-6 E4: the bundle of frame 47911 named no regions file, so its replay could not rebuild the regions world; the gap fixed at its source)
Detail:
- the lines: `open_commit PATH` (`--commit`), `open_site LAT,LON` (`--site`, degrees), `open_regions PATH` (`--regions`) with `open_rivers on|off` (its `--rivers`), `open_look PATH` (`--look`), `open_ground_pack PATH` (the pack bound, given or discovered, REND-091).

#### Scenario: A bundle of a commit flight
- **WHEN** a bundle records `open_commit`, `open_site`, `open_regions`, `open_rivers off`, `open_look` and `open_ground_pack` and is written and read back
- **THEN** every value is equal after the read, paths with a space and a backslash included, and a bundle of a run without the options has none of the lines
