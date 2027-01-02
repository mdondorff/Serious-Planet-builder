# STATE (step 8; rules: part 9 of docs/step-8-editing-task-for-antigravity.md)
- Working now: Claude (cloud session, Linux aarch64, 2 cores, 7 GB), since 2027-01-02
- Last finished: item 4.1, documents and STATE.md (8020dd4a); base before it: 7894ada3 (G6)
- In work: item 4.2, code written (`keep_land` in `src/mesh_erosion.rs`, unit test passes), not yet checked on R1h; then item 4.3, five regions one at a time
- Next command: `proto-terrain bake --region R1h --margin 320 --threads 2 --mesh --exits --crossings --l13 --lakes --smooth-courses --valleys --bends --out target/proto-runs/step8-base.part`
- Not to be trusted yet: every result of item 4.2 and 4.3; tag `proto-step8-base` is not set
- Approved by the owner: preparation (part 4) and part A only; this session does part 4 only
