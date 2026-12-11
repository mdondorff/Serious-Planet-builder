## 1. Tests first (REND-091)
- [x] 1.1 Tier A: `--ground-pack DIR` parses on every mode that draws; a folder without a loadable pack is refused naming it; `PLANET_GROUND_PACK` no longer read (a static check of the render crate's source)
- [ ] 1.2 Tier C: TEST-232's bench draws the sets with `--ground-pack` and draws without the pack when only the old variable is set

## 2. Code
- [x] 2.1 render: `TerrainRenderer::with_pools_and_ground(..., Option<GroundPack>)`; the other constructors pass none; `groundpack::env_pack` removed
- [x] 2.2 app: `Options.ground_pack`, loaded once (refusal before a device opens) and passed at every renderer site that draws the product (editor, viewer, test-render scenes, stills, perf)
- [x] 2.3 xtask: `perf stream` passes `--ground-pack` through

## 3. Review and archive
- [ ] 3.1 spec-guardian, verifier, prepush, PR
- [ ] 3.2 archive after #1992 (REND-091 in openspec/specs) is merged: sync REND-091, delete design.md and tasks.md, log fragment
