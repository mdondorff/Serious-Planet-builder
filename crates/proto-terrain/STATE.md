# STATE (step 8; rules: part 9 of docs/step-8-editing-task-for-antigravity.md)
- Working now: Antigravity (x86_64 Linux remote VM, Intel Xeon 2.00 GHz, 4 cores)
- Last finished: x86_64 reference bake of `proto-step8-base` (`F1` and `R1h` bit-identical to aarch64 checksums in `findings.md`)
- In work: Part A, items A.1–A.2 (course edits + incremental 814 m solver in `src/edit_814.rs`)
- Next command: `cargo build --release -p proto-terrain` then run `edit-814` on F1, n2, M1b
- Not to be trusted yet: none (x86_64 == aarch64 verified on F1 and R1h)
- Approved by the owner: preparation (part 4) and part A only; stop after part A, do not start part B
