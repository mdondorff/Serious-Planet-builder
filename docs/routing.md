# Sessions and routing

Owner, 2026-11-12 (ADR 0120). Read at session start.

Process lives in this file and the sprint and epic skills, not in ADRs (owner, 2026-11-29): the lead changes a rule on the owner's word with a dated line, and git history is the record. ADRs hold architecture, formats, numerics and scope. Process lessons go to `docs/learnings.md` with `Scope: process`.

## Roles and session names
To message a role, send to its session name in this table. When a session is recreated under a new name, this table changes.

| Role | Session name | Model | Owns |
|---|---|---|---|
| owner | - | - | direction, look approvals, architecture, formats, constitution, scope, milestone exit lists, moves from the parking list |
| lead (the owner's main contact) | `opus-architect` or `ag2-lead` (strictly one active at a time; rule 21, owner 2026-12-13); `opus-architect` active again from 2026-12-16 (owner) | Opus (Claude) or Antigravity lead model (Gemini) | what, how and when: the milestone exit list, the queue in `docs/status.md`, lane orders (paused while `ag2-lead` is active), IDs, perf windows, the gate ledger, gate verdicts, ADRs, the contract, reviews, the daily digest |
| production lane | `sonnet-explorer` (started by the lead, 2026-11-28; archived 2026-12-13; restarted as the only lane 2026-12-16, owner) | Sonnet | engine and production PRs |
| production lane | `sonnet-crusader` (archived 2026-12-13, owner) | - | - |
| exploration | lead subagents (owner, 2026-12-16; `sonnet-spikes` archived 2026-12-13) | Opus by default; the lead picks per row (Sonnet for mechanical work) | R and P rows: spikes, prototypes, literature, analysis; each row's brief names the model, the order (prototype first or research first), the time box and `Done when`; the lead reviews the result and merges |
| companion lane | `ag2-antigravity` | Antigravity | isolated cold-zone UI/editor, ahead-of-milestone prep, and OpenSpec/analysis PRs (ADR 0128) |
| companion lane | `claude-companion` (owner, 2026-12-13; while `ag2-lead` leads; dormant from 2026-12-16) | Opus (Claude) | owner requests and its own backlog `lanes/cc-backlog.md`; `cc/*` PRs ([routing-companion-cc.md](routing-companion-cc.md)) |

## Communication (owner, 2026-11-14)
Three levels; level 1 is the default, level 3 the exception.
1. **State, no message.** Order files, `<lane>-state.md`, the outbox (`C:/DEV/SeriousPlanetData/lanes/<lane>-outbox.md`, entries `## <time> <subject>` … `--- end`), the 2-hour heartbeat line, git.
2. **Notification, one message, no answer expected.** Only for:
   - a merged PR or a finished item that unblocks another lane (to that lane, and to `opus-architect`);
   - being blocked, with the blocker named;
   - a failed gate, or a correctness or integration risk.
3. **Decision, one request, one answer.** Only for what needs the lead: a departure from an ADR or the contract, a cross-lane change, a measurement against a contract number, an ID, a perf window. Use the template below.

Rules:
- No progress messages, no acknowledgements, no "received". Never a second message to clarify the first; make the first self-contained.
- **Peers first.** An interface owned by another lane: message that lane with a concrete proposal. The lead hears of it only if the two disagree.
- **The machine through the tooling.** Every heavy job (a bake, a probe, a replay, a test run, a spike example) runs as `cargo xtask heavy <command>` or as an xtask command that takes the lock. No messages about machine order. The owner clears the machine with `cargo xtask quiet on`.
- **Never idle while waiting.** Every decision request names a default. While waiting, work on the default or the next item in the order file.
- **Never end a turn without a pending wakeup.** A lane loop ends every turn with a wakeup at most 60 min away, also while waiting for an answer. A file watch alone is not enough: it expires.
- The lead's answers and rulings are also written into the lane's order file, so that a cleared or restarted session finds them.

Decision request (level 3):
```
DEC <lane>-<n>: <title>
To: opus-architect   Blocking: yes|no
Problem: <one or two lines, with numbers>
Options: A <...> | B <...> | C <...>
Recommendation: <letter>, <one line why>
Default: <what I do now, and if no answer by <time>; never "wait">
Evidence: <file paths>
```
Answer: `DEC <lane>-<n>: <letter>. <condition>`. `DEC` numbers live only in the lanes folder; the repository never cites them.

## Rules
Each rule names the check that enforces it, or `judgement` (ADR 0120 point 10; spec-lint fails an empty Check cell, BUILD-076).

| # | Rule | Check |
|---|---|---|
| 1 | Lane orders are entries in `C:/DEV/SeriousPlanetData/lanes/<lane>.md` (`<lane>` is `explorer`; owner, 2026-12-16. The lead's research subagents get their brief in the subagent call and record it in `lanes/research-log.md`), written only by the lead. A lane reads its file at the start of each turn. Every lane file holds the lane's next two items at all times. The lead sends a message only to stop or change running work, or to answer a decision. | judgement |
| 2 | Every work item names the exit item of the current milestone (`docs/milestones/`) that it serves. Anything else is on `docs/parking.md`, and nobody works on it (ADR 0120). | partly `cargo xtask plan`: open exits need queue rows (BUILD-053, BUILD-074); naming the exit is judgement |
| 3 | A lane merges its own PR when the conditions in the "Git" section of `CLAUDE.md` hold: read `gh pr checks` all green in a separate command before merging; re-read main's checks after merging; one merge at a time. | pr-gate (the `Verifier:` stamp, CI green); the merge steps are judgement |
| 4 | A PR that departs from an accepted ADR, changes a contract number or claims to close a gate waits for the lead's review before its merge. | judgement |
| 5 | No production PR for a look direction the owner has not seen. Look work stays in spike code until the owner picks a variant (ADR 0120). | partly `cargo xtask plan --pr`: an R or P row's PR stays off code (BUILD-074); what the owner has seen is judgement |
| 6 | A new generator stage, or a rule that changes results, lands switched off. A separate PR switches it on after its gate measure passes on the production path (ADR 0118). | judgement |
| 7 | A lane may restate a test's guard, the assertion that the test exercises its case, when a fix removes what it counted, if every property assertion is unchanged; the PR body says so. A raised tolerance or a changed property assertion goes to the lead (ADR 0118, CON-31). | judgement |
| 8 | A change that moves goldens runs `cargo xtask prepush --declared <proposal.md>` (BUILD-068): it passes only on exactly the proposal's declared candidates, and the candidates still go through golden-review. | `cargo xtask prepush --declared` (BUILD-068) |
| 9 | One heavy machine job at a time (a k=4 run, a region bake, a prepush with GPU tests). Perf runs only in a window the lead authorises. | partly the heavy lock: two slots by default, every slot for `--exclusive`, perf and gate (BUILD-026); one job at a time and the lead's window are judgement |
| 10 | A defect is traced to the stage that causes it before any fix row (owner, 2026-11-26). The fix goes to that stage, even an upstream stage, the base or a world parameter (precipitation, evaporation, sea level, relief); its rerun cost is budgeted, not used as a reason to defer. A gate measure compares against an outside reference as well as against the stage's own input. An owner remark applies to its stated scope only. | judgement |
| 11 | At most two switch-row generations per owner look item run before the owner has reviewed the last one's sheet; then heavy runs on that item pause (lead, 2026-11-25). | judgement |
| 12 | A geometric gate metric or look column is registered only after it passes TEST-155's calibration (BUILD-069): synthetic valleys at five angles and the start surface. Its value is set before any candidate row runs; a floor never comes from the candidate's own output (CON-31). | the calibration test fails a registered entry that misses its band (BUILD-069, TEST-155); setting the value before any row is judgement |
| 13 | When three or more owner decisions block a track, its lanes do tier A/B infrastructure work only, and the lead caps the queue rather than the lanes' speed. | partly `cargo xtask plan`: at most three open decisions, a fourth refused (BUILD-074); the lanes' A/B-only work while capped is judgement |
| 14 | Before an exit goes `look-pending`, its sheets pass `/look-review` (each finding fixed or answered in the sheet; owner, 2026-12-06), and the lead runs every command of the owner's sheet once on main, in a real window, past the world's open and without `--smoke`, and writes the result into the sheet. The sheet starts with `cargo xtask quiet on`: during the owner's run, lanes start no prepush, `heavy` job or window test (owner, 2026-11-28). | judgement |
| 15 | No routine clears (owner, 2026-11-28). A lane session keeps running; the app's automatic compaction manages its context. A lane rewrites `lanes/<lane>-state.md` at a sprint close and when its context passes about 75 %, so a fresh session can take over after a crash or a manual clear. The owner clears a lane only when it misbehaves, and the lead then sends it its restart (the state file, then the loop line in its order file). Trial from 2026-12-07 (owner, quota): a lane at a natural break writes its state file, stops its loop and is cleared by the lead (or by the owner if the app refuses); waiting lanes wake at 1800 s or more. | judgement |
| 16 | Epics (ADR 0131, owner, 2026-11-28). The lead keeps `docs/epics/<slug>.md`: at a sprint open, each outcome the sprint takes goes to `in <M>` and its exit rows start with `[<epic> O<n>]`; at the close, each such outcome goes to `done (<M>)`, `open` or `dropped (<why>)`, with a steering-log line, before `archive-milestone`. | partly `cargo xtask spec-lint` (BUILD-079): the link both ways, the shape and the archive |
| 17 | Side track (owner, 2026-11-29): while a lane's exit work is blocked, mostly on the owner, it may take a no-regret fix from the sprint file's side track: at most 3 open, about a lane-day each, each naming its source (a Tracked or parking item after a relevance check) and the lead's line `affects the sprint's work: no, because ...`; the owner may veto. A side-track PR changes no output the sprint measures: no version bump of a stage its exits use, no change to the stage manifest (BUILD-048), no golden of a sprint view. A fix that does goes into an exit by the owner's `decision:` line when it helps the sprint, or waits for the close; so do defects of the sprint's own results. | `cargo xtask plan --pr` and pr-gate (BUILD-086): a side-track PR names an open `S<n>` of the sprint file's `## Side track` section and changes no manifest, no golden of `Sprint views:` and no constant of `Stage versions:`; `spec-lint` checks the section (at most 3 open, a source, `no, because ...`; BUILD-076); the owner's veto is judgement |
| 18 | The structure checks stay hard (owner, 2026-11-29): the epic links (BUILD-079), the sprint file's shape (BUILD-076), the firewall (BUILD-074) and the review lines (BUILD-075). A process change that would loosen one of them needs the owner's word. | `cargo xtask spec-lint`, `cargo xtask plan --pr` and pr-gate enforce their parts; the owner's word is judgement |
| 19 | Every new or amended ADR gets a `/challenge-adr <NNNN>` review before it reaches the owner for acceptance (owner, 2026-12-04; Opus instead of Fable from 2026-12-07 to save quota, the owner reviews ADRs with Carbon too; when the author or lead runs in Antigravity, via a native read-only swarm reviewer of a different model family than the author's — e.g. `claude-opus-5-5-high` for Gemini authors — never an external CLI/account; owner, 2026-12-13). The lead runs it, or the author for its own ADR; each finding is fixed or answered, and the escalation cites the review file in `lanes/digest/review/` (or `tmp/ag2/` when authored from `companion` mode). | judgement |
| 20 | Companion route (owner, 2026-12-04; ADR 0128; `cc/*` owner, 2026-12-13): `ag2-antigravity` (`ag2/*`) and `claude-companion` (`cc/*`, [routing-companion-cc.md](routing-companion-cc.md)) push small isolated cold-zone PRs on their branches without taking a sprint exit or side-track slot, and without counting as unplanned sprint work. While a sprint is active, an off-sprint companion PR may not change hot engine crates (`crates/core/`, `crates/generators/`, `crates/cache/`, `crates/render/`, `crates/frame/`, `*.wgsl`), protected lead files (`docs/status.md`, `docs/milestones/`), `docs/tools/stages/manifest.txt`, `tests/goldens/`, or a `Stage versions:` constant. All review stamps (`Verifier:`, `Spec-Guardian:`, `Numerics:`), the R/P firewall, and the overdue rule still apply. | `cargo xtask plan --pr` and pr-gate (BUILD-087): an `ag2/*` or `cc/*` branch admits `Sprint: companion` (or `Sprint: <M>`) and is refused on hot crates, `*.wgsl`, protected lead files, `manifest.txt`, `tests/goldens/`, and named `Stage versions:` constants; `agent-guard` (BUILD-062) enforces workspace and lock boundaries |
| 21 | Lead handover and per-clone dual mode (owner, 2026-12-13): strictly one lead (`opus-architect` or `ag2-lead`) is active at a time. Fresh clones default fail-closed to `companion` mode (`BUILD-062`); only the owner flips a clone's mode via `cargo xtask ag2-mode`. To hand over to `ag2-lead`, the owner confirms `opus-architect` and the Claude lanes (`sonnet-*`) are stood down and paused after sprint close, verifies the handoff note under `lanes/digest/`, and runs `cargo xtask ag2-mode lead --reset-lead` in the dedicated clone; reverse handover resets `cargo xtask ag2-mode companion --reset-lead` before `opus-architect` resumes. While `ag2-lead` is active, Claude lanes receive no orders, sprint-exit persistent worktree-slot workers (`BUILD-091`) self-merge under rule 3, lead docs-only bookkeeping PRs use `docs/<id>` branches, and Tier 2 seam PRs go to the owner. The Claude companion takes no sprint row unless the lead hands one over in writing, and never writes the lead's files. Reverse handover 2026-12-16 (owner): `opus-architect` leads with one lane (`sonnet-explorer`) and research subagents; `ag2-antigravity` is a companion on `ag2/*`; the worktree slots (BUILD-091) stay in the ag2 clone. | judgement (owner sets `ag2-mode`; `agent-guard` BUILD-062 covers the `ag2` clone as a guardrail, not an OS sandbox) |
