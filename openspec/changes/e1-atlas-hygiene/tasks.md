## 1. Tests first
- [x] 1.1 The static load count (`atlas_loads.rs`), red on main (16)
- [x] 1.2 The frozen-form oracle (`oracle_atlas.rs`), red on main at the valueless texels
- [x] 1.3 The settled-frame bound and the pending node (`commit_channels.rs`)

## 2. Code
- [x] 2.1 One atlas read per fragment, the morph skips
- [x] 2.2 `plan_with`, the build off the frame thread, the shared atlas plan of the window, the stills and `test-render`
- [x] 2.3 The RTX figures from the stills over alpine (the lead accepts them for the gate; an in-window p99 is tracked), into the PR

## 3. Close
- [ ] 3.1 Numerics, spec-guardian, verifier; prepush; PR (`Sprint: S-GroundTex-3`, `Exit: E1`)
- [ ] 3.2 Archive: REND-079, REND-074, STRM-090, TEST-225; the log line
