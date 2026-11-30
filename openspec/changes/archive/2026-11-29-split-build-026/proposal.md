## Why
BUILD-027 lists 10 requirements whose text sits in a `#### Detail` block. BUILD-026 holds 475 words there. Lead's order 2026-11-29 (S-Erosion-1 side track, owner): split each, keep every normative statement and number, delete the line from `xtask/src/detail_blocks.txt`.

## What Changes
- BUILD-026 keeps the slots, the waiting message and the exclusive runs; its title drops the quiet flag; the light-commands sentence moves into its statement.
- BUILD-080 (the slot files, the state directory, a docs-only prepush), BUILD-081 (arrival order, tickets), BUILD-082 (stale tickets, older holder notes, overdue holders), BUILD-083 (the quiet flag), BUILD-084 (children of a holder, a run without the lock) carry the Detail sentences word for word; the scenarios and the `// spec:` citations in `xtask/src/heavy.rs` and `prepush.rs` follow their text.
- `BUILD-026` leaves `detail_blocks.txt`.

## Impact
- Specs: BUILD-026 modified, BUILD-080 to BUILD-084 added.
- Code: comments only (`xtask/src/heavy.rs`, `prepush.rs`) and `xtask/src/detail_blocks.txt`.
