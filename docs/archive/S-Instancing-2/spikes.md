# Closed spikes of S-Instancing-2 (SPIKE-168 to 169; index rows moved from docs/spikes.md by `cargo xtask archive-milestone`)

Each spike's report is in its results folder.

| Id | Title | Status | Results |
|---|---|---|---|
| SPIKE-169 | Relief-aware material term on today's slope (S-Instancing-2 R1) | closed 2026-12-23, parked (owner; term to ground-textures O6): the term removes single-facet flips (alpine 30 m 0.179 % -> 0.042 %) but the noise-carried part mottles the piedmont and bare ground rises 13 % -> 38-45 %; 168 regs, 0 local | `spikes/material-relief-term/results/README.md` |
| SPIKE-168 | Cover distribution: clump mask, affinity ring, marks, blue-noise table (S-Instancing-2 P2) | closed 2026-12-23, promoted (owner; ADR 0147 accepted, ported by #2144): rocks clump at 20-60 m with the mean kept (VMR 0.44 -> 3.27); grass with complement mask and rock affinity; ensemble within 0.05 of neutral except grass over evenly spaced rocks 1.074; border dip strip 4.0 %, corner 9.0 %; look: much better than X2 (owner) | `spikes/cover-distribution/results/README.md`, `docs/archive/S-Instancing-2/P2-record.md` |
