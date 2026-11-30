## MODIFIED Requirements

### Requirement: BUILD-026 Heavy commands queue on machine-wide slots
`cargo xtask test` (every form), `prepush`, `capture`, `accept`, `store` and `heavy <command>` SHALL take one of the heavy-run slots outside every worktree (`PLANET_HEAVY_SLOTS`, default 2) before they run, and a command that finds every slot held SHALL wait, saying "waiting for <holders>" (what, process, worktree, slot) at the start of the wait and every 30 seconds. `perf`, `gate` (but `gate --small`), `repro --window` and `heavy --exclusive <command>` SHALL wait until no slot is held and hold every slot while they run. A slot SHALL be an operating-system file lock, so that it is released when the holder's process ends however it ends. `check`, `spec-lint`, `layering` and the other light commands SHALL take no slot.

Verify: A
Status: active
Source: opus-planner (2026-10-25): three lanes' runs each got about one core; the owner needs to clear the machine without messaging anyone; lead 2026-11-14 (queue order, overdue warning: a later waiter took the lock first; a hung holder blocks everyone without a word); owner 2026-11-14 ("Please do": two slots, exclusive timing and window runs; short jobs waited behind 30-60 min probes); lead 2026-11-15 (explorer #156: a docs-only prepush waited 45 min for a 5 s spec-lint; two later arrivals took both slots over older live tickets)

#### Scenario: A queue
- **WHEN** a second heavy command starts while the first runs, and then the first ends
- **THEN** the second says it is waiting for the first's holder note and runs once the first has let go, and no message is printed when nobody waited

#### Scenario: Two slots
- **WHEN** two ordinary jobs start, and then a third
- **THEN** the first two run side by side in slots 1 and 2, the third waits naming both holders, and it takes the slot the first one frees

#### Scenario: An exclusive run
- **WHEN** `perf` starts while one slot is held, and an ordinary job arrives after it while the other slot is free
- **THEN** `perf` waits until no slot is held and then holds both, its notes say "exclusive", and the ordinary job runs only after `perf`

## ADDED Requirements

### Requirement: BUILD-080 The slots are files in one state directory
The slots are the files `heavy.lock` (slot 1, the single lock's name, so an older xtask shares it), `heavy.lock.1`, ... in the state directory: `PLANET_STATE_DIR`, else `SeriousPlanetData/tmp/heavy` in the nearest ancestor of the workspace that holds the data root (ADR 0121), else `%LOCALAPPDATA%\planet`, else `$XDG_STATE_HOME/planet`, else `~/.local/state/planet`. Each held slot has a holder note naming its slot, or "exclusive". The data root comes before `%LOCALAPPDATA%` because the desktop app redirects `%LOCALAPPDATA%` for its sessions, and a terminal and a session must see one lock. A prepush whose plan is spec-lint alone (a docs-only diff) SHALL take no slot and prepare no scratch folder.

Verify: A
Status: active
Source: BUILD-026 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: The state directory
- **WHEN** the state directory is resolved from the main checkout and from a worktree under the same data root
- **THEN** both name the data root's `tmp/heavy` folder

#### Scenario: A docs-only prepush
- **WHEN** a prepush's changed paths are docs, specs and spike results only, and when one is a crate or a K7 path
- **THEN** the first takes no slot and the second does

### Requirement: BUILD-081 Waiting heavy commands go in arrival order
Waiters SHALL go in arrival order: a command that finds no slot it can take, or other waiters queued, SHALL take a ticket (a file in `tickets/` of the state directory named by its arrival time, held under an operating-system file lock, with a note beside it), and only the oldest live ticket SHALL try the slots (an ordinary one the first free slot, an exclusive one every slot); a newcomer SHALL queue behind the tickets even while a slot is free, so an exclusive waiter is never starved by later ordinary jobs. A ticket that cannot be opened (but one that is gone) SHALL count as live, so that its waiter keeps its place.

Verify: A
Status: active
Source: BUILD-026 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: Arrival order
- **WHEN** two commands queue behind a holder one after the other, and a third arrives while the lock is free but one is still queued
- **THEN** the first queued runs first, the second next, and the third waits saying how many are queued ahead

#### Scenario: A ticket that cannot be opened
- **WHEN** a waiter's ticket cannot be opened, and when it is gone
- **THEN** the first still queues its waiter in its place and the second does not

### Requirement: BUILD-082 Stale tickets, older holder notes and overdue holders
A holder note that names no slot (a heavy command of an xtask older than the slots and the ticket queue, which takes `heavy.lock` without queueing: a `target/debug/xtask.exe` run directly) SHALL be named as such in the waiting message. A ticket whose file lock is free and that is older than 5 seconds belongs to an ended process and SHALL be removed by the next reader. Each holder that has held its slot longer than the overdue limit (`PLANET_HEAVY_OVERDUE_MIN`, default 90 minutes) SHALL be named in the waiters' messages as "overdue: <holder note>, held N min"; a slot SHALL never be broken automatically.

Verify: A
Status: active
Source: BUILD-026 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: A dead ticket
- **WHEN** a ticket's file lock is free and it is older than 5 seconds, and another is younger
- **THEN** the older is removed by the next reader and the younger is kept

#### Scenario: A holder note without a slot
- **WHEN** a holder note names no slot
- **THEN** the waiting message names it as an xtask older than the slots and the ticket queue

#### Scenario: An overdue holder
- **WHEN** a holder has held its slot 100 minutes with the limit at 90, beside another holder of 10 minutes
- **THEN** the waiters' message says "overdue: <its holder note>, held 100 min" and nothing about the other, and the waiters still wait

### Requirement: BUILD-083 The owner's quiet flag holds every heavy command
While the file `quiet` exists in the state directory every heavy command SHALL wait before it takes the lock and say that the flag is up (`cargo xtask quiet on|off|status` makes and removes it); a command already running SHALL finish. A flag older than 60 minutes SHALL be ignored, with a warning that names its age (the owner can forget it), and `quiet on` SHALL renew it.

Verify: A
Status: active
Source: BUILD-026 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: The quiet flag
- **WHEN** the quiet flag file exists and a heavy command starts, and the file is then removed
- **THEN** the command waits and says the flag is up, and goes once the flag is down; `quiet on`, `status` and `off` raise, show and lower it

#### Scenario: A flag the owner forgot
- **WHEN** the flag is two hours old, and then `quiet on` is run
- **THEN** the first is ignored with a warning naming the age and the second holds again

### Requirement: BUILD-084 A heavy command's children and a run without the lock
A heavy command SHALL set `PLANET_HEAVY_HELD` to its process id for its children, and a process whose `PLANET_HEAVY_HELD` names the process of the holder note SHALL take nothing and wait for nothing (a stale or wrong value is no pass). A state directory that cannot be used, or `PLANET_HEAVY_LOCK=off`, SHALL run the command without the lock and say so, and a heavy command run inside another in the same process SHALL take the lock once.

Verify: A
Status: active
Source: BUILD-026 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: A child of the holder
- **WHEN** a process whose `PLANET_HEAVY_HELD` is the holder's id asks for the lock, and then ones with another id, an empty or a non-numeric value, and none
- **THEN** the first goes at once and holds no lock of its own, the others wait, and after the holder is done the id is no pass
