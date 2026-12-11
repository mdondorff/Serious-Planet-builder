# Learnings archived from docs/learnings.md (2026-12-11, the cap of ADR 0075)

Entries whose scope closed with S-Erosion-1; verbatim.

## 2026-11-29 Process gotchas from S-Erosion-1's side track
Scope: process
- The firewall (`plan --pr`) refused fixes that touched nothing the sprint measured: a code PR could only name an exit, so blocked lanes held finished branches until the close. The route landed (BUILD-086, #1752, 2026-11-30): rule 17.
- A file list is no measure of interference: a change high in the pipeline reaches every later stage. Rule 17 checks outputs (version bumps, the stage manifest, goldens) instead (owner, 2026-11-29).
- `gh run rerun` replays the original event: a PR body edited after the run still fails the rerun; rerun the run that the `edited` event started.
- A process rule written as an ADR costs an ADR, a spec delta and code for one paragraph; process now lives in `docs/routing.md` (owner, 2026-11-29).
- pr-gate asks for a `Numerics:` line on any change under `crates/core/`, also a comment-only citation change (S9, #1766): run the numerics-reviewer or keep citation moves out of core in one PR.
