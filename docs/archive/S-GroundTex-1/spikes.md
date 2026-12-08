# Closed spikes of S-GroundTex-1 (SPIKE-156 to 157; index rows moved from docs/spikes.md by `cargo xtask archive-milestone`)

Each spike's report is in its results folder.

| Id | Title | Status | Results |
|---|---|---|---|
| SPIKE-156 | Ground inputs at fixed scales: the shift of a snowline and a lapse edge per level pair, and the bleed of the kind 21 channels (S-GroundTex-1 E4, spikes lane) | closed 2026-12-08: climate iso-line shift 434 m to 1.4 km per level pair above the 610 m node (bench climate a 9.8 km staircase), bilinear edge 0.80 cells, deposit and fill fixed-scale only from level 14, three read options for D3 | `spikes/ground-inputs/results/results.md` |
| SPIKE-157 | LOD seam, shader side: which input of the ground shading jumps at a level boundary (S-GroundTex-1 E3, explorer) | closed 2026-12-08: the stored texel normals (each tile's own stencil); fix stage named, not built (S-GroundTex-2) | `spikes/lod-seam-shader/results/results.md` |
