## ADDED Requirements

### Requirement: GEN-193 A region bake has no rivers unless asked for
A region bake that is not told otherwise SHALL bake with rivers off (`RIVERS_DEFAULT` is false): `bake-region`, `bake_entry` and the editor's ready check take the mode `--rivers on|off` names, off when absent. A regions file names no mode, so its boxes take the default. `--rivers on` SHALL stay a bake of the identity and bytes it had before the flag (GEN-177). No store format changes.

Verify: A
Status: active
Source: owner 2026-11-29 (S-Erosion-1 D2), ADR 0132, GEN-177, BUILD-078

#### Scenario: A bake that names no rivers
- **WHEN** a region of a regions file is baked with no `--rivers`
- **THEN** its commit has no channel graph and K7 got no channel, it is `ready` for the default mode and `stale` for rivers on, and `--rivers on` bakes the commit that mode baked before this requirement

#### Scenario: Commits of the old default
- **WHEN** a commit baked with rivers (the former default, no mode named) meets a command that names none
- **THEN** it reads `stale` and is neither written to nor deleted; it is `ready` under `--rivers on`; a commit baked with `--rivers off` stays `ready`

## MODIFIED Requirements

### Requirement: GEN-177 A region of a face is baked to a commit with a channel graph
A region bake SHALL take a rectangle of regional cells of one face, a base, a climate and a size spec, solve the regional surface, find the hydrology, and write the L tiles of the land tiles, the basin tables, the channel graph and the commit.
- A region within 4 regional cells of a face edge is refused.
- The bytes are the same at any thread count and on a second run.
- Every flood epsilon and the f32 choice come from the world's precision (GEN-175); a height beyond its radius R is refused.
- A world whose epsilon is not the profile's is refused before any work (the commit spec records none).
- No store format changes.

Verify: A
Status: active
Source: Architect 2026-11-12 (item 15, G-RT fixture), STRM-084, GEN-170, ADR 0132, GEN-193

#### Scenario: A fixture region
- **WHEN** a region of a small fixture face is baked
- **THEN** the commit holds a graph, its channels read back through the reader and its tiles are present

#### Scenario: Rivers off
- **WHEN** the same region is baked with `rivers` off
- **THEN** K7 gets no channel (no trench burn), the commit has no graph, the ocean, the lakes and the basin tables stay, the land tiles are the same ones, the bytes are the same at any thread count, and its identity differs from the bake with rivers

#### Scenario: Rivers on
- **WHEN** a region is baked with `rivers` on (`RegionSpec::rivers` true; `--rivers on`; GEN-193 makes off the default)
- **THEN** its identity and bytes are those of the bake before the flag
