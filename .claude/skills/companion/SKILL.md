---
name: companion
description: Work as the Claude companion (`claude-companion`, `cc/*` branches) while the Antigravity lead leads (routing rules 20-21, docs/routing-companion-cc.md). Use at session start in companion mode, when the owner says "next" or picks a backlog item ("take A2"), when a backlog item merges, and before any cargo, GPU or window run.
---
# Companion: owner requests and the `cc` backlog

Detail: `docs/routing-companion-cc.md`. Files: `C:/DEV/SeriousPlanetData/lanes/cc-{backlog,state,outbox,done}.md`.

## Session start
1. `cargo xtask ag2-mode status` prints `companion` for this clone; `lead` means a reverse handover, and the lead's rules apply instead.
2. Read `cc-state.md`, then the Active queue of `cc-backlog.md`, then the active sprint file (read only).
3. Do nothing more until the owner asks: no loop, no wakeup, unless the owner starts one.

## Taking an item
1. "next" takes the top of Active, else the first candidate of Scope A; "take <ID>" takes that one; a direct request becomes an Active item `R<n>`.
2. Move it to Active (at most 2), then replenish its scope to 4 candidates, each checked against the active sprint file, `ag2-backlog.md` and `docs/parking.md`.
3. Branch `cc/<id>` from `origin/main`. A change of spec text follows the OpenSpec workflow of `CLAUDE.md`; an ID comes from the lead or from `cargo xtask next-id`, named in `cc-outbox.md` before the PR.
4. Tier 2 paths (hot crates, `*.wgsl`, ADRs, formats, looks, goldens, `docs/routing.md`): a draft PR; the owner or the lead merges.

## Before cargo, GPU or a window
- In the same command: the tail of `lanes/ag2-outbox.md`; hold on an open window or a lead-announced timing run.
- `CARGO_BUILD_JOBS=4 NEXTEST_TEST_THREADS=4` on every cargo run; never `cargo xtask perf`, never `quiet off`.
- A heavy run of my own gets a `cc-outbox.md` line before it starts and one when it ends.

## The PR
- Body: `Sprint: companion` (or the active sprint's name when the lead handed over a row), `Verifier: PASS <sha>` and the BUILD-075 lines the paths need.
- `cargo xtask prepush` with `set -o pipefail` before every push; merge a Tier 1 PR only after reading its checks green.

## Finalize
1. The item leaves Active; `cc-done.md` gets `- <date> | <ID> | PR <n> | <result>`.
2. `cc-state.md` rewritten; a `cc-outbox.md` entry.
3. The PR carried its log fragment `docs/log.d/<date>-<id>.md`.

Never write `docs/status.md`, `docs/milestones/`, `docs/epics/`, `docs/parking.md`, `lanes/digest/**` or `lanes/ag2-*`.
