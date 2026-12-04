## Why
A window of the viewer (or a still the owner keeps with F9) does not say which build and which variant drew it: the title shows frame rate and a status line, a spike variant is told apart by an environment variable nobody sees, and the bundle's `commit` is the working directory's `git rev-parse HEAD`, which names the checkout the binary happened to run in, not the commit it was built from. S-Erosion-6's early flight (owner, 2026-12-03) showed three variants of one binary in three windows that could not be told apart. S-Erosion-6 side track S2 (owner, 2026-12-03: "Add the viewer side track to the current sprint").

## What Changes
- A small debug overlay in the viewer window outside the editor, on by default, toggled with F2: the variant label, the binary's build commit and branch (compiled in), the frame rate, the cpu and gpu times, the altitude, the stream and bake status that the title carried, and the notice of the last F9.
- The variant label is `PLANET_LABEL` (alias `PLANET_SPIKE_O3_LABEL`, which the spike builds already use), `main` when neither is set. The window title keeps a short label plus the frame rate; where no overlay is on the screen (`--no-ui`, the editor mode, F2 off) the rest of the former title follows it.
- F9 writes `frame-N.png` as the scene with the overlay's lines drawn in, and the clean scene as `frame-N-clean.png`; the bundle records the label and the branch, and its `commit` is the commit the binary was built from (a build script records it), `+dirty` where the tracked files differed at the build. The crash and refusal reports name the same commit.

## Impact
- Specs: VIEW-085 added (viewer); TEST-186 added (testing). VIEW-037 is amended (F9's two pictures, the build commit of a report); VIEW-003, VIEW-052, VIEW-078 and VIEW-080 read "the title": where the overlay is on the screen it meets them, elsewhere the long title does (VIEW-085).
- Code: `crates/frame` (overlay text, the viewer's toggle, the key table, the bundle's two lines), `crates/app` (`build.rs`, the build info, the egui overlay, F9, the crash report's commit).
- No stage, manifest or golden changes; no golden of a sprint view; the bundle format version is unchanged (a bundle with the new lines is refused by an older build, as VIEW-084's).
