## MODIFIED Requirements

### Requirement: BUILD-085 One command draws the look-compare sheets
`cargo xtask look-compare --poses FILE --variant NAME ... --variant NAME ...` SHALL draw the pose file for two or more variants through `test-render --scene capture-stills` and write, under `target/review/look-compare/<run>/`, a sheet `sheet-<pose>.png` a pose and an `index.md`.
A sheet SHALL show the variants' stills side by side, then each later variant's difference against the first. The command SHALL name no variant better.
A variant with `--crops DIR` SHALL also get its step rows (BUILD-071); `look-sheet --steps --scale M` SHALL set the metres at which the step tint saturates.

Verify: A
Status: active
Source: lead 2026-11-29 (S-Erosion-2 E1), explorer's E3 compare (`look-S-Erosion-1-E3-compare`), BUILD-067, BUILD-071, TEST-048; owner 2026-12-03 (S-Erosion-6 side track S1), VIEW-069, TEST-128
Detail:
- a variant: a name, `--commit DIR` or `--store DIR`, and optionally `--bin EXE`, `--env KEY=VALUE`, `--what TEXT` and `--crops DIR` (a crop store, BUILD-067); the options after a `--variant` are that variant's;
- `--adapter hardware` by default, `--size`, `--seed` and `--scale` (default 2 m) optional;
- the step rows go to `steps/<name>/`;
- `index.md` says how each variant was drawn and gives, per sheet and variant, the share of pixels over 8 counts, the mean and the largest difference against the first;
- `variants.txt` in the run folder records each variant (what, world, binary, switches, crops);
- each still names its variant: the scene gets `--note "<name> - <what>"` (just `<name>` for a variant with no `--what`), so the picture prints which variant drew it;
- a binary left out is this checkout's release build of `planet`;
- refused, naming it: fewer than two variants, a variant with neither `--commit` nor `--store`, both of them, a name given twice, an option before the first `--variant`, `--scale` with no crops, a missing binary or poses file, an unknown option or a malformed value;
- the sheets and the pictures of the tool are for the lead's and the owner's eyes.

#### Scenario: Two variants
- **WHEN** the command runs with two variants and a pose file
- **THEN** each variant's stills are drawn by `capture-stills` with its commit, binary and switches, and a sheet per pose holds the two stills and their difference

#### Scenario: Numbers beside the picture
- **WHEN** a sheet is written
- **THEN** `index.md` lists the pixel share over 8 counts, the mean and the largest difference of each later variant against the first, and calls none better

#### Scenario: The step scale
- **WHEN** `look-sheet --steps --scale 200` runs
- **THEN** the step panels saturate at 200 m and `steps.txt` is unchanged

