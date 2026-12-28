# Sidelane in progress (active status)

Live status of tasks currently claimed by remote or GitHub-coordinated sidelane sessions. Other sessions (lead, lanes, companions) read this file to avoid file and topic collisions.
Queue: `docs/sidelane/backlog.md`. Recent completed changes: `docs/sidelane/done.md`. Workflow: `.claude/skills/sidelane/SKILL.md`.

## Rules
- An entry exists here only after its claim docs PR (`PR1`) merges into `main` (atomic claim lock).
- A **Tier 2** item stays here after its Draft PR opens (with the Draft PR linked in `Work PR / Status`) until the owner merges or closes it.
- **Stale claims:** an entry older than **48 h** with no open work PR or Draft PR referencing its `SL-*` ID may be returned to `docs/sidelane/backlog.md` or reclaimed by another sidelane via a docs PR.

## Active claims
| ID | Title | Tier | Claimed by | Claim PR | Claimed (UTC) | Work PR / Status |
|---|---|---|---|---|---|---|
| `SL-003` | ADR `0001..0134` `README.md` status/amendment sync and M4 moved-link fixes (`0031`, `0033`; no erosion/hydrology overlap) | Tier 1 | `ag2-remote` (`slot-a`) | `ag2/claim-sl-003-and-sl-008` | 2026-12-28T21:08Z | claimed (preparing work PRs) |
| `SL-008` | Audit `docs/parking.md` against `HEAD` for resolved/stale entries (e.g. `WDEF-021` v5 shallow-water overlap & forest rule) | Tier 1 | `ag2-remote` (`slot-b`) | `ag2/claim-sl-003-and-sl-008` | 2026-12-28T21:08Z | claimed (preparing work PR) |
