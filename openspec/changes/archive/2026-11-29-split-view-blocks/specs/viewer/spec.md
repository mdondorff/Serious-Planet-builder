## MODIFIED Requirements

### Requirement: VIEW-053 K shows the global coupled run
K SHALL cycle what the climate views show on the lit path (`Command::CycleCoupledLens`): the climate (at the start), the heights of the global coupled run (temperature view), its drainage area (precipitation view), and the climate again. The window asks the world for the lens (GEN-043, STRM-044), which loads or makes the run on a thread; the resident tiles are refreshed once the run is ready, or at once when the lens goes off, so no frame waits and a tile is drawn from its old version until the new one is uploaded (STRM-026).

Verify: A
Status: active
Source: opus-planner (2026-10-24, M8-1 part c)

#### Scenario: The key
- **WHEN** K is pressed four times in a viewer
- **THEN** the lens is the heights, the area, off and the heights again, no other switch changes, and the help text and the editor's help name K

#### Scenario: Ready, then off
- **WHEN** the lens is asked for on a world, and again switched off
- **THEN** the fields the world builds carry the lens (its climate and mesh key, the base heights) only once the run is ready, and are the plain fields again with the lens off

### Requirement: VIEW-054 The shade view and the time of day of the lit viewer
J SHALL cycle `ViewerState::shade_view` through normal (`ShadeView::Lit`), shadow (the march's visibility, REND-051) and, since M8-6 (GEN-074), soil depth, moisture and insolation; the lit frames SHALL draw that view unless the coupled lens (K) is showing. `[` and `]` SHALL move `ViewerState::sun_offset_h` by `-SUN_STEP_H` and `+SUN_STEP_H` (0.5 hours, wrapping at 24) and Backslash SHALL set it to 0. A lit frame SHALL take `sun_with_offset(look_sun, sun_offset_h)` for `LitPlan::sun_dir`: the look's declination with the sub-solar longitude moved west 15 degrees an hour (the convention of `shading::sun_direction`), the look's sun itself at 0; the editing light (H) SHALL win over it. Both states start at the look's own (normal view, offset 0), so every golden stays.

Verify: A
Status: active
Source: opus-planner (2026-10-25), owner: horizon shadows cannot be seen in the viewer; VIEW-042, ADR 0085, REND-051

#### Scenario: Keys and sun
- **WHEN** J is pressed six times, then `]` twice and `[` once, then `[` twice more, then Backslash
- **THEN** the shade view goes shadow, soil depth, moisture, insolation, normal, shadow; the offset is 0.5, then 23.5 hours, then 0

#### Scenario: A known pose
- **WHEN** the look's sun is noon on the equator at longitude 0 and a camera is at longitude 0
- **THEN** the camera reads 12:00; six hours later the sun is on the -y axis and the camera reads 18:00; a camera 90 degrees west of the first reads 12:00 for that sun; a sun of another declination keeps it

### Requirement: VIEW-055 One key table
`planet_frame::keytable::KEYS` SHALL be the only list of the keys the window takes: each entry has the `Debug` names of its `KeyCode`s (none for a chord or the mouse), its label, its action (a viewer command, a key of the editor mode, a held key or other), its group (editing, camera and movement, view and debug), the mode that accepts it (either, editor off, editor on), its help text and, where it has one, the state shown beside it.

Verify: A
Status: active
Source: opus-planner (2026-10-25), owner: the keys visible in the app at all times and always current; VIEW-003, VIEW-022, VIEW-042, VIEW-054

#### Scenario: The modes
- **WHEN** the entries of the editor off and the editor on are listed
- **THEN** the viewer lists Esc (quit) and no editing key, the editor lists the tools, Ctrl+Z, F1 or ? and Esc (step back), each help text and row come from the same entries, and a row with a state shows it (vsync on, the shade view, the sun)

### Requirement: VIEW-056 A stall names its culprit
The window's frame SHALL time its phases (`stall::StallProbe::mark` after each) and the locks the main thread waits on (`stall::read`, `stall::write` and `stall::lock` record a wait of 2 ms or more in a thread-local of the thread that began the frame).

Verify: A
Status: active
Source: opus-planner (2026-10-25), owner: the editor stalls and Windows reports it not responding, one unnamed thread busy; VIEW-037

#### Scenario: A lock waited on
- **WHEN** the timed acquires report waits of 40 ms, 2 ms and 1.999 ms under three names in a frame that is a stall
- **THEN** the 40 ms and 2 ms waits are recorded with their names, longest first, the shorter one is not, and the next frame starts with no waits

#### Scenario: A lock waited on, real threads
- **WHEN** `cargo xtask perf wallclock` runs, another thread holds a mutex for 40 ms while the main thread acquires it through the timed acquire, and an uncontended acquire is made too
- **THEN** only the held lock is recorded, with its name and a wait of at least 20 ms, and the next frame starts with no waits; a wall-clock check (BUILD-003), not tier A
## ADDED Requirements

### Requirement: VIEW-078 The title names the coupled lens and where its run stands
The window title names the lens and where the run stands (working, stored run, run just made, or why there is none); the keys help and the editor's help name K.

Verify: A
Status: active
Source: VIEW-053 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: The title words
- **WHEN** the lens status is made for the height lens and the area lens while the run is idle, working and failed
- **THEN** each names what is shown, says the run is working, or gives the cause of the failure

### Requirement: VIEW-080 The title and the help name the shade view and the sun
The title SHALL name a shade view other than normal, and the local solar time at the camera of a moved sun (`local_solar_hours`: 12 when the sun is on the camera's meridian) while the editing light is off. The usage and editor help texts SHALL name J, `[`, `]` and Backslash.

Verify: A
Status: active
Source: VIEW-054 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: The title
- **WHEN** the title is made at the start, and with the shadow view and a sun six hours later
- **THEN** it adds nothing, and adds "shade view shadow" and "sun 18:00 local solar time"; with the editing light on it does not claim the time

### Requirement: VIEW-081 The key table answers every lookup
`command_for`, `edit_key_for` and `held_for` SHALL answer from it, the window's `key_command`, `edit_key` and `set_held` SHALL call them, and the usage text (`KEYS_HELP`, `EDIT_KEYS_HELP`), the F1 list and `rows` (the rows of the panel, with their state) SHALL be made from it. Every viewer command and every key of the editor mode SHALL have an entry, no code SHALL be listed twice for the same kind of action, a key the window handles SHALL be in the table and a key the table lists SHALL be handled, and a mode SHALL list exactly the entries it accepts.

Verify: A
Status: active
Source: VIEW-055 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: Handled and listed
- **WHEN** every key a person can press that the window might bind is looked up in the handling and in the table
- **THEN** a key is handled exactly when it is listed, a command's keys are the ones the lookup finds, and a misspelt name in the table is caught

### Requirement: VIEW-082 A frame of a second or more is a stall with a report
A frame that takes at least one second, less the time of an F9 capture (TEST-173), SHALL be a stall: the report `stall (the window went on)` SHALL be written with the crash report's means (at most one in ten seconds, the others one log line) and SHALL list the phases longest first, the locks waited on longest first, the tile streamer's jobs in flight and queued and the chunk and horizon job counts, and, when a report is written, the title SHALL carry a notice with the frame time and the longest phase (a stall the limit leaves to one log line leaves the title as it was, so it does not flicker).

Verify: A
Status: active
Source: VIEW-056 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: A frame over a second
- **WHEN** a frame has phases of 20, 900 and 300 ms and took 1.3 s, and another took 0.4 s
- **THEN** the first is a stall listing the phases longest first and the second is none, and a report is due at most once in ten seconds
### Requirement: VIEW-083 The stall probe reads only the clock and every frame thread has a name
The probe SHALL read only the clock. Every thread the program starts for the frame, the streaming pool and the scoped workers of the generators SHALL have a name.

Verify: A
Status: active
Source: VIEW-056 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: Named workers
- **WHEN** a scoped worker is started with `spawn_named`
- **THEN** its thread has the name it was given
