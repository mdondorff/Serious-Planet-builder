# Claude companion (`cc`)

Dormant from 2026-12-16 (owner): `opus-architect` leads again (rule 21). Owner, 2026-12-13. Detail of `docs/routing.md` rules 20 and 21 for the Claude companion. Process, not an ADR: changed on the owner's word with a dated line.

## Role
- Session `claude-companion` (Opus). Active while `ag2-lead` leads; after a reverse handover (rule 21) the session returns to `opus-architect`.
- Work starts only on the owner's message: a direct request, or a pick from the backlog ("next", "take A2"). No autonomous loop unless the owner starts one.
- No sprint rows, no lane orders, no IDs, no perf windows: the lead's. An item that needs a new requirement ID asks the lead, or uses `cargo xtask next-id` and names the ID in `cc-outbox.md` before the PR.

## Files (`C:/DEV/SeriousPlanetData/lanes/`)
| File | Holds |
|---|---|
| `cc-backlog.md` | the process, the Active queue (at most 2), three scope tables of 4 candidates each |
| `cc-state.md` | role, worktree, done, open, next; rewritten when an item closes and before a clear |
| `cc-outbox.md` | `## <time> <subject>` ... `--- end` entries: heavy runs announced, IDs taken, items finished |
| `cc-done.md` | one line per finished item: date, ID, PR, result |

- Never written: `docs/status.md`, `docs/milestones/`, `docs/epics/`, `docs/parking.md`, `lanes/digest/**`, `lanes/ag2-*`.
- `agent-guard` keeps the Antigravity harness out of `lanes/cc-*` (BUILD-062).

## Backlog process
1. A picked item moves to Active with its branch `cc/<id>`.
2. Replenish its scope to 4 candidates. A candidate is checked against the active sprint file, `ag2-backlog.md` and `docs/parking.md`; an item the lead or ag2 holds is not added; a parked item names its parking line, and the owner's pick moves it out.
3. Finalize after the merge: the item leaves Active, a `cc-done.md` line, `cc-state.md` and `cc-outbox.md` updated; the PR carries its log fragment (`docs/log.d/`).

## PR tiers
| Tier | Paths | Route |
|---|---|---|
| 1 | cold zones (`xtask/`, `crates/{app,editor,world-def}/`, `openspec/`, `.claude/`, docs other than the lead's) | `cc/<id>`, `Sprint: companion`, merged by the companion on green CI plus `Verifier:` (rule 3) |
| 2 | hot crates (`crates/{core,generators,cache,render,frame}/`), `*.wgsl`, ADRs, formats, looks, goldens, `docs/routing.md` | draft PR; the owner or the lead merges |

- pr-gate refuses an off-sprint `cc/*` PR on hot crates, `*.wgsl`, `docs/status.md`, `docs/milestones/`, the stage manifest, `tests/goldens/` and `Stage versions:` constants (BUILD-087); ADRs, formats, looks and `docs/routing.md` go Tier 2 by judgement.
- The review stamps of BUILD-075 apply as on any PR.

## Machine
- Builds throttled: `CARGO_BUILD_JOBS=4`, `NEXTEST_TEST_THREADS=4`.
- Before any cargo, GPU or window run: the heavy lock (`cargo xtask heavy`) and the tail of `lanes/ag2-outbox.md`; an open window or a lead-announced timing run means hold.
- Never `cargo xtask perf`, never `quiet off`.
