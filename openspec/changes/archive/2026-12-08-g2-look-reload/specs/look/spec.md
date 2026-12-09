## ADDED Requirements

### Requirement: LOOK-014 The window reloads the look file when it changes
A viewer or editor window whose look comes from a file SHALL reload that file when it is edited, with no restart, no bake and no change of the store. The file is the one `--look` names, else `<stem>.look.toml` beside `--world` (also when it did not exist at the start). LOOK-005's stop on a bad file applies at the start only.

Verify: A, C
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E5), epic ground-textures O1, LOOK-005, VIEW-007, ADR 0035
Detail:
- watching: the window compares the file's modification time and length with those of its last read, at most once every 250 ms of the frame clock, by a stat alone;
- watching: it reads the file only when they differ; a run with neither `--look` nor `--world` watches nothing;
- limit: an edit that keeps both the length and the modification time is not seen (file system time granularity);
- reading: a changed file is read and parsed as at the start (LOOK-001, LOOK-002), once per stamp;
- reading: a file that cannot be read (locked while an editor saves it) is refused with the read error once and is read again at every poll until it can be;
- applying: a good file gives the window the body's `LookParams` of the new file (the Earth default for a body without an entry);
- applying: the lit path's atmosphere flag is decided again by `lookload::atmosphere_fit`, the one function the start uses too;
- applying: when the flag changed, the lit and atmosphere passes are warmed again (REND-017);
- applying: the notice and stderr say `look reloaded: <path>`, followed by `; atmosphere on` or `; atmosphere off: <why>` when the flag changed;
- applying: the exposure snaps on the next lit frame as on a first frame (VIEW-007);
- refusing: a file that does not parse or is bad leaves the look; the notice and stderr give the error text of LOOK-002 (path, full key, value) and `; the look stays`, once per stamp;
- refusing: a removed file leaves the look without a message, and the next edit is read;
- scope: a reload sets the window's look and atmosphere flag; the lit plan, the ground look and the water plan of each frame are made from them as every frame is;
- scope: no tile, bake, store file, cache key, streamer job or resident tile takes the look;
- equal to a fresh start: the lit plan of the first frame after a reload equals, field for field, that of a window started on the same file with the same radius, dt and `reset`;
- equal to a fresh start: the renderer's frame from that plan equals the fresh start's frame in every pixel, in the scene colours and in the exposure (a difference of 0), with and without the atmosphere;
- timing: on the discrete GPU the first lit frame with the new look is presented within 1,000 ms of the file's modification time;
- smoke: `PLANET_SMOKE_LOOK_EDIT=FILE` writes the text of FILE over the watched file at frame 12, and the run waits for the reload or the refusal; with neither by the give-up frame the run fails;
- smoke: the summary prints `look reloads: <n> (worst edit to frame <ms> ms)` when a reload happened and `look refusals: <n>` when a file was refused;
- smoke: the verdict's atmosphere clauses are skipped when a reload changed the atmosphere flag.

#### Scenario: An edit
- **WHEN** a window runs on a look file and the file is rewritten with another sun and another exposure range
- **THEN** at its next poll the window reads the file once, and the next lit frame carries the new look with the exposure snapped

#### Scenario: A bad edit
- **WHEN** the file is rewritten with a value outside its range, and later with a good one
- **THEN** the look stays, the notice and stderr name the path, the key and the value once, and the good file is read at its next stamp

#### Scenario: A file that appears
- **WHEN** a window started with `--world` and no look file beside it, and the file is created
- **THEN** the window loads it as it would at a start
