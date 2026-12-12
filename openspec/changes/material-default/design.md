# Design notes: material-default (D2's switch)

- The look schema stays at 12: the default's meaning changes for files without the key, which is D2's intent; the canonical writer always writes `on`, so a stored file keeps its value. A schema step that wrote `on = false` into older files would defeat D2.
- Discovery only in the editor mode: tests run from inside `C:/DEV/...`, and the temporary folder of `xtask test` lies under `SeriousPlanetData/tmp`, so a discovering `test-render` would draw the machine's pack locally and none on CI.
- Several packs are refused rather than ranked: the run names its pack with `--ground-pack` (no hidden choice).
- The nearest data root wins: the ancestors of the working directory first, then of the executable.
