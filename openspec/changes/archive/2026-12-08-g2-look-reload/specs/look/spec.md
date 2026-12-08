## ADDED Requirements

### Requirement: LOOK-014 The window reloads the look file when it changes
A viewer or editor window whose look comes from a file (LOOK-005: `--look F`, else `<stem>.look.toml` beside `--world`, the beside file also when it did not exist at the start) SHALL reload that file when it is edited, with no restart, no bake and no change of the store. The values below are declared before the tests.

Verify: A, C
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E5), epic ground-textures O1, LOOK-005, VIEW-007, ADR 0035
Detail:
- watching: the frame loop SHALL compare the file's modification time and length with those it last saw at most once every 250 ms of the frame clock, by a stat alone; it SHALL read the file only when they differ; a run with no look file and no `--world` SHALL watch nothing;
- reading: a changed file SHALL be read and parsed as at the start (LOOK-001, LOOK-002), once per stamp;
- applying: a good file SHALL give the window the body's `LookParams` of the new file (the Earth default for a body without an entry); the lit path's atmosphere flag SHALL be decided again as at the start (the window says so when it turns on or off); the lit and atmosphere passes SHALL be warmed again when the flag changed (REND-017); the exposure SHALL snap on the next lit frame as on a first frame (VIEW-007);
- refusing: a file that cannot be read, does not parse or is bad SHALL leave the look the window has; the window SHALL show the error text of LOOK-002 (path, full key, value) in its notice and on stderr once for that stamp, and the next edit SHALL be read; a file that was removed SHALL leave the look as it is without a message;
- scope: a reload SHALL change only the look and the atmosphere flag: no tile, bake, store file, cache key, streamer job, resident tile or plan node is made, dropped or recomputed because of it;
- equal to a fresh start: the lit plan of the first frame after a reload SHALL equal, field for field, the lit plan of a window started on the same file with the same radius, camera and dt, and the frame drawn from it SHALL equal that frame pixel for pixel (a difference of 0);
- timing: on the discrete GPU the first frame drawn with the new look SHALL be presented within 1,000 ms of the file's modification time (the poll's 250 ms, the read, the parse and one frame);
- the smoke run SHALL take `PLANET_SMOKE_LOOK_EDIT=FILE`, write the text of FILE over the watched look file at frame 12, wait until the reload happened (or its give-up) and print `look reloads: <n> (worst edit to frame <ms> ms)` when a reload happened and `look refusals: <n>` when a file was refused; a refusal ends the wait as a reload does.

#### Scenario: An edit
- **WHEN** a window runs on a look file and the file is rewritten with another sun and another exposure range
- **THEN** within 250 ms of the frame clock the window reads it once, the next lit frame carries the new look with the exposure snapped

#### Scenario: A bad edit
- **WHEN** the file is rewritten with a value outside its range, and later with a good one
- **THEN** the look stays, the notice and stderr name the path, the key and the value once, and the good file is read at its next stamp

#### Scenario: A file that appears
- **WHEN** a window started with `--world` and no look file beside it, and the file is created
- **THEN** the window loads it as it would at a start
