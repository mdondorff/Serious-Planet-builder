## MODIFIED Requirements

### Requirement: GEN-043 The coupled run through the climate views
`generators::coupled` SHALL draw the stored run onto a tile's climate texture (9 x 9 texels, GEN-021) so the viewer's climate views show the global river network: with the height lens the temperature channel holds the run's height (sea at -30 C, land from the height grey of the height debug view up to 40 C) and the precipitation channel is 0; with the area lens the precipitation channel holds the drainage area on the log scale of the area map (0 mm at one cell's area, 3000 mm at the largest area of the run) and the temperature channel is -30 C.

Verify: A
Status: active
Source: opus-planner (2026-10-24, M8-1 part c), ADR 0077

#### Scenario: What a tile shows
- **WHEN** the lenses are applied to the tiles of a run on a small lattice, to the whole face as one tile and to a fine tile
- **THEN** the height lens holds sea at -30 C and land above it, the area lens holds the largest area of a texel's cells (the main stem on the wet half of the scale from the coarse tile), the other channel is flat, and two draws are equal

### Requirement: GEN-063 The stationary uplift of the coupled run
`coupled::stationary_uplift` SHALL give each land cell the uplift `rho K A^m S` in m/year, `A` the drainage area and `S = (z - max(z_r, 0)) / distance` the slope to the receiver, both taken from the input heights `z` by the run's priority flood, jittered receivers and accumulation, so that the implicit update `z = (z + dt U + f z_r) / (1 + f)` leaves the input where it is at `rho` 1 (to a few f32 ulps; not the cells in a depression, which the flood raises, nor land cells under `min_height_m`, which the step lifts to it, nor the cells that drain to either, which read the moved height).

Verify: A
Status: active
Source: owner (2026-10-25, via opus-planner): plausible relief in M8; ADR 0080 point 4, `openspec/changes/m8-relief/proposal.md` items 5 and 6, GEN-040

#### Scenario: The input is kept
- **WHEN** a 24-cell world runs 20 steps on its stationary uplift at `rho` 1 and, from the same heights, on a constant uplift of 1e-3 m/year
- **THEN** the median height change over land is under a tenth of the constant run's and under 20 m, one step moves every land cell that is not in a depression, under the height floor or draining to such a cell by at most 4 f32 ulps (coastal cells included), the uplift is never negative, `rho` 0 gives zero everywhere and `rho` 2 gives exactly twice the field, and in a world without sea the outlets and the cells in pits get 0

### Requirement: GEN-064 The hill band and the landform driver of the bake
`global::sample` SHALL add to the elevation of land a hill band: a ridged multifractal of three octaves at the frequencies 796, 1592 and 3184 per unit direction (wavelengths of 8, 4 and 2 km at Earth's radius; they scale with the body's radius) on the warped direction (which stretches them locally), weights 1, 1/2 and 1/4 of `(1 - |n|)^2`, normalised, times an amplitude and times `smoothstep(0, 0.1, land depth)`. The band SHALL be 0 over the sea and at the coast and never negative, and at most `HILL_BAND_MAX_M` (1000 m).

Verify: A
Status: active
Source: owner (2026-10-25, via opus-planner): plausible relief in M8; ADR 0080 points 1, 3 and 5, `openspec/changes/m8-relief/proposal.md`

#### Scenario: Where the band is and how large
- **WHEN** 40,000 directions spread over the sphere are sampled
- **THEN** the band is between 0 and 1000 m, 0 over the sea, positive over a quarter of the land at least

#### Scenario: Gentle at 100 m
- **WHEN** the band is stepped 100 m along 300 great circles
- **THEN** the largest step is under 90 m (58 m recorded; the warp stretches the octaves locally, so this is a regression guard and not a bound: a 1 km octave or a doubled frequency would move it by far more)

### Requirement: GEN-065 The coupled run keeps the relief of its input
`CoupledParams::erode` SHALL select what the run does and SHALL be part of the key of the stored run (STRM-043). With it off, `run` SHALL return `coupled::filled_state`: the heights are the priority-flood filled surface of the input (a cell outside a depression keeps its input height bit for bit, a cell in one takes the level of the fill, the sea is untouched), the receivers are those of the jittered steepest descent on that surface and the drainage areas their accumulation (every receiver lower than its cell, the outlets draining the land area), in one pass, in the fixed order of the run, with `libm` (CON-14).

Verify: A
Status: active
Source: planner (2026-10-25, after the rebuild: the stationary uplift did not hold the input on the real bake), ADR 0080 point 4, GEN-040, GEN-063

#### Scenario: A real reduced bake
- **WHEN** the global-coarse field baked at 256 cells and reduced to 64 per face edge runs without erosion for 80 steps
- **THEN** the heights are the filled surface, every cell outside a depression has its input height bit for bit and the median of |run - input| over land above 1000 m is 0, while the eroding run of the same input moves it by over 100 m (1,175 m measured), and the receivers are downhill and the outlets drain the land

#### Scenario: The key
- **WHEN** two specs differ only in `erode`
- **THEN** their keys differ

## ADDED Requirements

### Requirement: GEN-194 A lens texel keeps the largest area of its cells
A texel's height is the run's at its cell; its area is the largest in the cells the texel covers, so a river a coarse tile cannot resolve still shows. The texture is a pure function of the run, the lens and the tile.

Verify: A
Status: active
Source: GEN-043 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: A coarse texel
- **WHEN** the area lens is drawn for a coarse tile whose texel covers cells of a river, and drawn twice
- **THEN** the texel holds the largest area of those cells, so the river shows, and both draws are equal

### Requirement: GEN-195 The lens field puts the lens over any field
`generators::chain::CoupledLensField` SHALL put the lens over any field: every height, key and reading is the base's, the climate is the lens's, and the climate version word (hence the mesh key of every tile) carries the run's identifier, the lens and the run's algorithm version. The lens's read records and its answer to whether it reads cells SHALL be those of the layer the key walk reaches below it at the tile (`key_source`, STRM-029), so a tile a stage passes through keys like the base's, never panics the key.

Verify: A
Status: active
Source: GEN-043 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: The lens field
- **WHEN** a field is wrapped in the lens
- **THEN** its heights are equal to the base's bit for bit, its climate is the lens's, and its mesh key differs from the base's and between the two lenses and between two runs

#### Scenario: A pass-through stage
- **WHEN** a stamp stage that passes a tile through lies under the lens
- **THEN** the mesh key of the tile still carries the lens

### Requirement: GEN-196 The stationary uplift is zero at sea and outlets and part of the run's identity
Sea cells, outlets and cells whose drop to the receiver is not positive SHALL get 0, the result SHALL be linear in `rho` (a factor of zero or more) and a pure function of its arguments in the fixed order of the run (CON-14). The coupled run of a world SHALL, when it erodes (`CoupledParams::erode`, off for M8, GEN-065), take this field with `rho` `UPLIFT_RHO` (1) in place of a constant uplift; `rho` and `UPLIFT_FIELD_VERSION` SHALL be part of the declared identity of the run's inputs (STRM-043).

Verify: A
Status: active
Source: GEN-063 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: Sea and determinism
- **WHEN** the field is made twice on a 12-cell world
- **THEN** both agree bit for bit and every sea cell is 0

### Requirement: GEN-197 The hill band's amplitude and the landform driver
The amplitude SHALL be `30 + 145 smoothstep(0, 0.25, m) + 825 smoothstep(0.25, 0.7, m)` m for the mountain strength `m = landform x (0.25 + 0.75 ridge)`. `global::landform(seed, d)` SHALL be the range-zone strength times the distance from the coarse coast (`smoothstep(0.02, 0.35, depth)` of the coarse continent value of GEN-104, whose rough full coast the driver's lattice could not hold; the driver is 0 at the coarse coast, not exactly at the full value's), in `[0, 1]`, a pure function of the seed and the direction that does not read the band.

Verify: A
Status: active
Source: GEN-064 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: By landform
- **WHEN** land with landform under 0.02 and land with landform over 0.5 are compared
- **THEN** the plains carry at most 40 m and the mean band of the ranges is at least eight times the plains'

#### Scenario: Known answers
- **WHEN** the landform driver is read at four fixed directions
- **THEN** its bits are the pinned ones (GLOBAL_VERSION 9, the version of the recorded answers)

### Requirement: GEN-198 The hill band's clamp, driver and version
The bake's elevation clamp and the field's `max_abs_height_m` SHALL stay as they are while the highest base and range (6200 m) plus `HILL_BAND_MAX_M` stay below the clamp. The hill band's mountain strength SHALL read the same driver. `GLOBAL_VERSION` SHALL be 9, the code's current value (6 was the continent stage, GEN-104; ADR 0006: the constant's own comment keeps the history of the bumps).

Verify: A
Status: active
Source: GEN-064 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: The clamp
- **WHEN** 40,000 directions spread over the sphere are sampled
- **THEN** the elevation never exceeds the clamp, and the highest base plus range plus the band is below it

### Requirement: GEN-199 A world's run has erosion off
A world's run SHALL have it off (`coupledworld::COUPLED_ERODE`) and SHALL not make the stationary uplift of GEN-063 then. With it on, the stream-power steps of GEN-040 SHALL run as they did.

Verify: A
Status: active
Source: GEN-065 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: A world's run
- **WHEN** the parameters of a world's run are read
- **THEN** `erode` is off, so the run keeps the relief of its input and makes no stationary uplift
