---
name: sidelane
description: Coordinate remote or GitHub-hosted sidelane work via `docs/sidelane/{backlog.md,in-progress.md,done.md}` using the 3-PR lifecycle (claim docs PR -> work PR -> closing docs PR) on `ag2/*` companion branches (`Sprint: companion`, `BUILD-087`). Use when picking, tracking, or closing laptop-free / non-GPU tasks in a remote or parallel session, or when checking active sidelane status and recent landings.
---
# Sidelane: GitHub-coordinated remote work

Files in the repository (single source of truth for remote sidelane sessions; readable by lead, lanes, and companions):
- `docs/sidelane/in-progress.md` — **active status**: currently claimed items and open work/Draft PRs.
- `docs/sidelane/done.md` — **recent changes**: completed items with merged PR `#`, merge SHA, and routed follow-ups.
- `docs/sidelane/backlog.md` — **queue**: laptop-free candidates (`>= 6` items) and active parallel exclusions.

## Session start
1. Sync `origin/main` and read `docs/constitution.md`, `docs/routing.md` (rule 20), `docs/sidelane/in-progress.md`, `docs/sidelane/done.md`, and `docs/sidelane/backlog.md`.
2. Check active sprint (`docs/milestones/`), `docs/status.md`, and open GitHub PRs (`gh pr list --state open`) to avoid collisions with sprint exits or parallel tracks (currently excluded: pyramid/grid-artifact erosion and rivers/hydrology).
3. Work inside a dedicated worktree under `.agents/worktrees/` (e.g. `slot-a`, `slot-b`) on `ag2/*` branches (`BUILD-039`, `BUILD-087`, `BUILD-091`); keep the root checkout clean on `main`.

## 1. Start (`PR1` — atomic claim docs PR)
1. Pick one item `SL-NNN` from `docs/sidelane/backlog.md` and create branch `ag2/claim-sl-NNN` from `origin/main`.
2. In one docs-only commit:
   - Remove the item from `docs/sidelane/backlog.md`.
   - Add it to `docs/sidelane/in-progress.md` (`ID`, `Title`, `Tier`, `Claimed by`, `Claim PR` once opened or branch ref, `Claimed (UTC)`, `Work PR / Status`).
   - Replenish `docs/sidelane/backlog.md` with **1** fresh laptop-free item (next sequential `SL-*` ID) so the queue stays at `>= 6` items; check `HEAD`, active sprint, `docs/status.md`, `docs/parking.md`, and `docs/sidelane/in-progress.md`. Keep `docs/parking.md` untouched during claim (cite it in `Source`).
3. Run `cargo xtask spec-lint` and `cargo test -p xtask repocheck::`.
4. Push `ag2/claim-sl-NNN`, open a docs PR with `Sprint: companion`, watch `docs (spec-lint)` and `pr-gate`, and squash-merge on green.
5. **Claim rule:** only a merged `PR1` counts as a successful claim. Do not start code work before `PR1` merges.
6. **Conflict rule:** if `PR1` conflicts with another merged claim PR, re-fetch `origin/main`:
   - If the chosen `SL-NNN` is already claimed, close `PR1` and pick another item.
   - If another item was claimed, rebase onto `origin/main`, keep the queue at `>= 6`, re-verify, and merge.
7. **Stale claims:** if an entry in `docs/sidelane/in-progress.md` is older than **48 h** with no open work PR or Draft PR (`gh pr list --state open`) referencing its `SL-*` ID, a later sidelane may return it to `backlog.md` or reclaim it via a docs PR.

## 2. Progress (`PR2..N` — work PRs)
1. Branch `ag2/<slug>` from the updated `origin/main` (usually one PR per item; split only when cleaner).
2. Follow `docs/constitution.md` (`CON-01`..`CON-31`) and `CLAUDE.md`:
   - OpenSpec change under `openspec/changes/<slug>/`, archived to `openspec/changes/archive/<YYYY-MM-DD>-<slug>/proposal.md` (delete `design.md` and `tasks.md`) in the same PR.
   - Failing test first at the cheapest falsifying tier (`CON-17`), citing requirement IDs (`// spec: ...`, `CON-16`).
   - One-line log fragment in `docs/log.d/<YYYY-MM-DD>-<slug>.md`.
3. Verify before pushing: `cargo xtask check`, `cargo xtask spec-lint`, targeted/workspace tests, `cargo test -p xtask repocheck::`, independent read-only subagent reviews (`verifier`, `spec-guardian` when touching `openspec/`, `numerics-reviewer` when touching `core`/`generators`/`*.wgsl`), and `cargo xtask pr-body-check`. Distinguish tests run vs not run locally (`CON-31`).
4. PR body carries bare stamps (`BUILD-044`, `BUILD-075`, `BUILD-087`): `Sprint: companion`, `Verifier: PASS <sha>`, plus `Spec-Guardian: PASS <sha>` / `Numerics: PASS <sha>` as required by paths.
5. **Merge policy by tier:**
   - **Tier 1 (cold zone):** watch all Windows + Linux `ci`, `docs`, and `pr-gate` checks; read `gh pr checks <n>` all green in a separate command; squash-merge (`gh pr merge <n> --squash --delete-branch`).
   - **Tier 2 (hot crates `core`/`generators`/`cache`/`render`/`frame`, `*.wgsl`, ADRs, schemas, looks):** open as a **Draft PR** (`gh pr create --draft`) for owner review (run cross-model ADR challenge per `docs/routing.md` rule 19 for new/amended ADRs). Leave the item in `docs/sidelane/in-progress.md` while awaiting owner review.

## 3. End (`PR3` — closing docs PR)
1. After the work PR merges into `main`, branch `ag2/close-sl-NNN` from `origin/main`.
2. Remove the row from `docs/sidelane/in-progress.md` and prepend it to `docs/sidelane/done.md` with exact `Date`, `ID`, `Title`, `Tier`, merged `Work PR` (`#<n>`), `Merge SHA`, and concise summary/follow-ups.
3. Route uncovered bugs or deferred work discovered during the task:
   - Append to `docs/parking.md` under `## Sidelane findings` (naming the relevant epic ID if any; never edit `docs/epics/*.md` directly, preserving `BUILD-079`'s 4 KB cap and lead ownership), and/or
   - Add a concrete laptop-free follow-up item to `docs/sidelane/backlog.md`.
4. Run `cargo xtask spec-lint` and `cargo test -p xtask repocheck::`, push `ag2/close-sl-NNN`, open the closing docs PR with `Sprint: companion`, and squash-merge on green.

## 4. Backlog review & maintenance pass (with or without the owner)
Run periodically or on request to keep `docs/sidelane/backlog.md` verified against `HEAD`, open PRs, and active parallel tracks:
1. **Present & fact-check every item:** verify each backlog entry against current `HEAD` and list it with:
   - one sentence technical description (exact files/symbols and verification tier);
   - one sentence explanatory description (why it matters);
   - one short sentence of relationships/concepts: `Classification` (bug fix, feature, hardening, edge case, hygiene, ...), `Domain` (erosion, pre-bake, runtime, instancing, CI, logic, ...), `Source` (epic, parking, status, analysis, ...), and `Tier`.
2. **Assess & confirm each item:**
   - **With the owner:** collect keep / adjust / reject verdicts per item (checking cross-development risk against parallel tracks).
   - **Autonomous maintenance pass (without the owner):** audit every item against `HEAD`, open PRs, active sprint, and parallel exclusions; reject items already fixed, superseded, or colliding with active tracks, and flag ambiguous scope trades rather than guessing.
3. **Clean up & backfill:** update `docs/sidelane/backlog.md` with confirmed/adjusted items, clean up rejected items and stale upstream notes (e.g. outdated lines in `docs/parking.md` when the source was `docs/parking.md` and confirmed obsolete), and backfill open slots to `>= 6` via a docs PR (`ag2/backlog-maint-<YYYY-MM-DD>`).
4. **Loop until full:** if the list is confirmed and holds `>= 6` valid items, maintenance is complete; otherwise return to step 1 for any newly backfilled or adjusted entries.

## Protected boundaries
- Never edit `docs/status.md`, `docs/milestones/<M>.md`, or `docs/epics/*.md`.
- Never run `cargo xtask perf`, `cargo xtask store`, or `cargo xtask quiet off`.
- Never add `.sh`, `.ps1`, `.bat`, or `.cmd` scripts (`CON-25`, `BUILD-002`).
