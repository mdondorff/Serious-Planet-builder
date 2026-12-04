## ADDED Requirements

### Requirement: VIEW-085 The viewer names its build and variant in an overlay, in the title and in the F9 files
The viewer window SHALL draw a debug overlay that names the variant label and the build (commit and branch) of the binary beside the frame statistics; F2 SHALL toggle it, it SHALL be on at the start, and the editor mode's panels take its place. The window title SHALL be `planet [<label>] | <fps> fps`. F9 SHALL write the overlay's lines into `frame-<n>.png` and the scene alone as `frame-<n>-clean.png`, and the bundle SHALL record the label, the branch and the build's commit.

Verify: A
Status: active
Source: owner 2026-12-03 (S-Erosion-6 side track S2, "Add the viewer side track to the current sprint"; the early flight of three variants), lead 2026-12-03 (23:20), VIEW-024, VIEW-026, VIEW-080, VIEW-081, VIEW-084, TEST-071
Detail:
- the overlay shows, in the top left corner and taking no pointer input: the variant label; the build commit (nine characters) and branch; the frame rate, the cpu time and the gpu time; the altitude; the stream and bake status (`Readiness::summary`); the rest of what the window title carried before this requirement (presentation, view, camera, held keys, switches, world, hints), wrapped at 96 columns; and for 8 seconds after F9 (VIEW-026) the notice of the capture;
- the label is the value of `PLANET_LABEL`, else of `PLANET_SPIKE_O3_LABEL`, else `main`; a value empty after trimming is unset, and white space inside a value becomes `_` (the bundle writes the label as one word);
- the build commit and branch are those of the working tree the binary was compiled in (`crates/app/build.rs` records `git rev-parse HEAD` and the branch), not those of the directory it runs in; `+dirty` is appended to the commit where tracked files of `crates`, `Cargo.toml` or `Cargo.lock` differed from it when the binary was built; a detached HEAD has the branch `detached`; a build with no git has `unknown` for both;
- where no overlay is on the screen (`--no-ui`, the editor mode, the overlay hidden with F2) the rest of the title as VIEW-003, VIEW-052, VIEW-078 and VIEW-080 describe it follows the label; where those requirements say the title shows something, the overlay shows it when it is on the screen; the notice of a capture follows the label in both forms;
- the overlay's text is a pure function of the label, the build, the statistics, the altitude, the readiness summary, the status and the notice (`planet_frame::overlay`), so a test reads it without a window; it is egui like the shell, and F9 draws its lines into the picture whether or not it is shown;
- the picture's lines use the review tooling's bitmap font (`planet_render::annotate::draw_text`; the label at twice the size, the glyph size growing with the picture height) and are not a golden; `frame-<n>-clean.png` is written first, so a failed second write never loses it;
- the bundle's `label` and `branch` lines follow its `commit` line and come together; no format version changes: a bundle without them reads as before, and an older build refuses a bundle with them (as VIEW-084's sun line); the bundle's `commit` is the build commit, and the crash and refusal reports name it (the working directory's HEAD was recorded before this requirement: a binary run from another checkout named the wrong commit, and `cargo xtask repro` then replayed the wrong tree);
- the label is not part of any cache key, definition hash or generated value (CON-14): it only names the picture.

#### Scenario: The overlay says what drew the frame
- **WHEN** the viewer runs with `PLANET_LABEL=e3p` and the overlay on
- **THEN** its first line is `e3p`, its second names the build commit and branch, and the title reads `planet [e3p] | 60 fps` at 60 frames a second

#### Scenario: No label set
- **WHEN** neither `PLANET_LABEL` nor `PLANET_SPIKE_O3_LABEL` is set (or both are blank)
- **THEN** the label is `main`

#### Scenario: F9 keeps both pictures
- **WHEN** F9 is pressed
- **THEN** `frame-<n>.png` holds the scene with the overlay's lines, `frame-<n>-clean.png` the scene alone, and the bundle's `label`, `branch` and `commit` name the variant and the build

#### Scenario: Toggling
- **WHEN** F2 is pressed
- **THEN** the overlay is hidden, and a second press shows it again; the window title keeps its label and gains the rest of the former title, and F9's files are as before

## MODIFIED Requirements

### Requirement: VIEW-037 A failure that ends the window leaves a crash report, and F9 saves the frame
A panic, an error that ends the editor run, and a lost GPU device SHALL write `target/review/crashes/<UTC time>.txt` (`PLANET_CRASH_DIR` overrides the directory; `crash::report`, once per run) holding the message, the location, the backtrace, the build commit (VIEW-085), the command line, the camera path of the last minute (the F9 path file, refreshed about once a second) and the last 200 log lines, and print its path. A plan refusal the window degrades from (VIEW-032) SHALL write the same report (`crash::snapshot`, every time, without using up the once-per-run report) and name it in the title notice. F9 SHALL also write the final tone-mapped scene without the egui panels beside the bundle and the path file (files: VIEW-085); the F9 notice names it.

Verify: A
Status: active
Source: opus-planner (2026-10-20), VIEW-024, VIEW-026, VIEW-032, VIEW-085

#### Scenario: A report
- **WHEN** a report is written after a log line was noted
- **THEN** the file holds the message, location, backtrace, commit, command line, path text and the log line, and a second request in the same run writes nothing
