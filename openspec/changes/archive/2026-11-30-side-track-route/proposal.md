## Why
While a lane's exit work waits on the owner, finished no-regret fixes sat on held branches until the sprint closed (S-Erosion-1: `docs/learnings.md`, the firewall refused every PR that named no exit). The owner's routing rules 17 and 18 (2026-11-29) allow a side track; S-Erosion-2 E2 builds its mechanical part.

## What Changes
- `cargo xtask plan --pr` (`xtask/src/sprintfile.rs`, `plancmd.rs`): a `change/*` PR whose title names an open item `S<n>` of the sprint file's `## Side track` section passes the firewall as an X or M exit does; it is refused when it changes `docs/tools/stages/manifest.txt`, a golden named on the section's `Sprint views:` line or the declaration of a constant named on `Stage versions:`. `--diff-file` carries the PR's Rust diff (`xtask/src/prbody.rs` writes it).
- The section (`SideTrack`): the two lists, a table with an `S<n>` ID, a source and `no, because ...` on whether the item affects the sprint's work, at most 3 open; `plan` and `spec-lint` check it. It stays out of the sprint file's 4,096 bytes and has its own cap of 1,536 (`sprintlint.rs`).
- Routing rule 17's Check cell names the route; `docs/parking.md` keeps only the process sweep; `/sprint-open` and `/sprint-close` name the section.
- BUILD-086 (the route), BUILD-076 (the section's cap and checks), TEST-176.

## Not in this change
- The ADR sweep (`Maintained: ... process: current rules in docs/routing.md` on ADRs 0055, 0075, 0120, 0130, 0131): ADR 0078 point 8 makes a maintenance PR docs-only with one kind of edit, so it is its own PR.
- The sprint file of S-Erosion-2 (the lead's file) gets its section from the lead.

## Impact
- Specs: BUILD-086 and TEST-176 added, BUILD-076 modified.
- Code: `xtask/src/{sprintfile,sprintlint,plancmd,prbody}.rs`; tests in those files.
- No change in the renderer, the generators, a stage version or a golden.

## Limits of the output check
- It matches exact names: a `const NAME:` line in a Rust file for `Stage versions:`, a golden's file stem (`.png` under `tests/goldens/`) for `Sprint views:`, the path of the stage manifest. A version held as a static, an enum or a macro, a generator change that bumps nothing, and a golden outside `tests/goldens/` are not seen; the lead names every constant and view when drafting the section (`/sprint-open`).
- The section is read from the merge base (`--base-sprint-file`), so a PR cannot add its own item or empty the lists; the lead's edit of the section is a docs-only PR.
