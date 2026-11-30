## ADDED Requirements

### Requirement: VIEW-084 An F9 capture records the sun, and capture-stills takes it
An F9 press SHALL write one line `sun <local_hours> <declination_deg> <offset_h>` into the path file and into the bundle when the lit path is drawn: the local solar time at the camera, the sun's declination and the hours the sun keys had moved the look's sun (VIEW-054). A pose of `test-render --scene capture-stills` SHALL take it with `sun_from = "<file>"`, a path file or bundle beside the poses file or at an absolute path, in place of `sun_local_hours` and `sun_declination_deg`. A file without the line, a malformed line, or `sun_from` beside those keys SHALL be refused, naming the pose and the file.

Verify: A, C
Status: active
Source: lead 2026-11-30 (S-Erosion-3 E5: explorer recovered the owner's 13:00 / 38.44 degree sun of frame 3555 by hand), VIEW-024, VIEW-054, TEST-048
Detail:
- the line stands before `samples` in the path file and before `world_toml` in the bundle; no format version changes: a file without it reads as before, and an older build refuses a file with it;
- `local_hours` is the sun of the frame, the offset included; `offset_h` is informational;
- the still re-renders the frame's local solar time at the eye's longitude, so a pose at the frame's place gets the frame's light exactly;
- the file is the first `sun` line of the head (before the bundle's `---`).

#### Scenario: An owner frame under its own light
- **WHEN** a pose names `sun_from = "frame-3555-path.txt"`
- **THEN** its still is lit by the sun the path file records

#### Scenario: A file that cannot give a sun
- **WHEN** the file has no `sun` line (written before this requirement), a malformed one, is missing, or the pose also gives `sun_local_hours`
- **THEN** the poses file is refused naming the pose and the file
