## ADDED Requirements

### Requirement: TEST-186 The viewer's overlay text, label and F9 fields are asserted
Tier-A tests SHALL cover VIEW-085: the overlay's lines, the window title, the label's choice, F2, the key table's row for F2, the bundle's `label` and `branch` lines, the build information and the files F9 writes.
No golden image of a sprint view is made.

Verify: A
Status: active
Source: owner 2026-12-03 (S-Erosion-6 side track S2), VIEW-085
Detail:
- the overlay's lines for a label, a build, statistics, an altitude, a readiness summary and a notice: each field present, the build commit cut to nine characters, `+dirty` and `unknown` shown, a missing gpu time and a missing report said, a long status wrapped with no part lost;
- the window title with and without a notice, in its short and its long form;
- the label's choice: `PLANET_LABEL` over `PLANET_SPIKE_O3_LABEL` over `main`, blank values unset, inner white space joined;
- F2 toggling the overlay and no other switch, the key table listing F2 and the key handling taking it (VIEW-081);
- the bundle's `label` and `branch` lines round-tripping, a bundle without them reading as before, half a stamp and a bare line refused;
- the build information being the compiled-in one (the crash commit equals it; no git is asked at run time), and the font having the glyphs of an overlay line;
- F9's files: the clean scene written, the scene with the lines drawn in written second, the notice naming both, a failed clean write leaving no second file; the lines drawn only in the top left.

#### Scenario: Fixtures
- **WHEN** the tests run
- **THEN** each statement of VIEW-085 that a test can reach has an assertion that cites VIEW-085 and TEST-186; the egui drawing and the real window's title are a look at the viewer
