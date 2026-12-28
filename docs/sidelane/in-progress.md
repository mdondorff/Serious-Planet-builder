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
| `SL-002` | Classify `[cover.*]` edits in `worldload::classify_world_change` (`WDEF-024` hot-reload parity) | Tier 1 | `ag2-remote` (`slot-a`) | `#2162` | 2026-12-28T09:22Z | PR `#2163` (CI running) |
| `SL-005` | Add `cover_hash` and short `build_hash` (`< 16` alphanumeric chars) to `TerrainBundle` and `ReproBundle` | Tier 2 (Draft) | `ag2-remote` (`slot-b`) | `ag2/claim-sl-005` | 2026-12-28T09:38Z | claimed (starting Draft PR) |
