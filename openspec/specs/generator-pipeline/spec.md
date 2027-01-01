# generator-pipeline Specification

## Purpose
The generators that turn a WorldDefinition into fields: pure, thread-count-independent and bit-identical across operating systems (CON-06, CON-14, ADRs 0006, 0010, 0023), staged global-coarse, regional and local with border, partition and coarse/fine agreement (CON-08, ADRs 0021, 0022), one implementation per layer (CON-07), and the global bake and the terrain and eroded height fields built on it (ADRs 0026-0028, 0030).

## Requirements

### Requirement: GEN-001 Pure generators
A generator SHALL be a pure function of its recorded definition reads, `generator_version`, `implementation_id` and tile ID, with no global state, wall-clock time or unseeded randomness.

Verify: A
Status: active
Source: CON-06, ADR 0006

#### Scenario: Repeat
- **WHEN** the same tile is generated twice in one process and in two processes
- **THEN** the outputs are bit-identical

### Requirement: GEN-002 Thread-count independence
Generator output SHALL not depend on the number of threads, and reductions SHALL use a fixed order.

Verify: A
Status: active
Source: CON-14

#### Scenario: Thread counts
- **WHEN** a region is generated with 1, 2 and 8 threads
- **THEN** all outputs are bit-identical

### Requirement: GEN-003 Cross-OS tile hashes
A determinism manifest SHALL list output hashes for a committed set of tiles (height and mesh, every face, cube corners, levels 0 to 28) and reference-surface round trips, plus the generator, hash, mesh and key-format versions and the height and mesh keys of the same tiles for the planet and for a moon built through the generator. It records the mesh version, so a change of it (9 since ADR 0073) is a reviewed change of the committed manifest. It SHALL also list the global bake at 64 cells per face edge (the whole-grid hash and the hash of every block of 16 cells at level 2), the raw `f64` height of the terrain field (`cpu-terrain-v1`) and of the eroded field (`cpu-erosion-v1`) at twelve face-coordinate points on every face (the four cube corners, the four edge midpoints, the centre and three further points on and near edges and corners), the component table and the channel of the ocean connectivity of that bake (`oceantable`, `oceangrid`, GEN-022), the versions and implementation ids of the bake and both fields, and the persistent known answers of ADR 0018 (keys, node, body and query hashes, the bake's stage and block keys, an ocean block's key and the node set id; written by `app`, ADR 0023 point 9). A one-ulp change in the value behind any of the new entries SHALL change that entry. CI SHALL write it on Windows and Linux and fail when the two differ, naming every differing entry.

Verify: A
Status: active
Source: CON-14, ADR 0010, ADR 0023

#### Scenario: CI comparison
- **WHEN** the determinism job diffs the Windows and Linux manifests
- **THEN** they are equal, and a difference names the kind, the tile or point and both values

#### Scenario: Mutation of a new entry
- **WHEN** the value behind any bake, block, terrain or eroded entry is changed by one ulp
- **THEN** exactly that line of the manifest changes

#### Scenario: Different builds
- **WHEN** the manifests carry different version lines
- **THEN** the report lists the version lines first and says the manifests come from different builds

### Requirement: GEN-004 Border agreement
Neighbouring tiles SHALL agree on every shared border sample, including across cube-face edges and at the eight corners.

Verify: A
Status: active
Source: CON-08, report §16

#### Scenario: Face edge
- **WHEN** two tiles on adjacent faces are generated
- **THEN** their shared border samples are identical

### Requirement: GEN-005 Partition invariance
Generating a region as one large tile or as many small tiles SHALL give the same values at every common sample.

Verify: A
Status: active
Source: CON-08, report §16

#### Scenario: Split
- **WHEN** a tile and its four children are generated
- **THEN** samples at common positions are equal

### Requirement: GEN-006 Coarse and fine agreement
A coarse tile SHALL agree with its four children within a stated tolerance at the coarse sample positions.

Verify: A
Status: active
Source: CON-08, report §16

#### Scenario: Tolerance
- **WHEN** a parent and its children are compared
- **THEN** the maximum difference is within the tolerance and is reported when exceeded

### Requirement: GEN-007 Staged generation
Generation SHALL be staged global-coarse, regional (per tile with a halo), local (per point), and a stage SHALL read only outputs of earlier stages: a field graph SHALL be refused when a field declares a read of a field of its own stage or a later one, of an unknown field, or the same input twice, when a field is declared twice, or when a halo is not a finite fraction in [0, 1] (regional fields only; `-0.0` is `0.0`), with an error naming the fields and stages. The key of a field's output SHALL cover the stage key version, the field's stage, id, version, implementation id and halo, its scope (the whole body for the global bake, a tile for regional and local outputs, the kind part of the key, and a scope of the wrong kind for the stage a bug that panics), the body, reference surface, face mapping and resolution, the recorded read set and the keys of the outputs it reads, so that changing one field's version, implementation id or halo re-keys exactly the fields downstream of it, and a key built without one of its inputs' keys SHALL be a bug that panics rather than a stale tile. The key layout SHALL carry its own version and pinned known answers. The graph checks declared reads; the reads contract test is the GEN-026 scenario "Reads contract over the authored stack" (ADR 0021 point 7).

Verify: A
Status: active
Source: CON-08, ADR 0006, ADR 0021 point 6, ADR 0022

#### Scenario: Illegal read
- **WHEN** a graph declares that a stage reads a later (or its own) stage's output
- **THEN** it is rejected with the field and stage names

#### Scenario: Chained keys
- **WHEN** one field's version, implementation id or halo changes
- **THEN** that field's key and the keys of every field that reads it, directly or not, change, and the keys of all other fields do not

#### Scenario: Scope
- **WHEN** a global field is keyed per tile, or a regional or local field globally
- **THEN** it panics; the tile with raw id 0 never aliases the global scope

### Requirement: GEN-008 One implementation per layer
Within one cache each field layer SHALL be produced by exactly one implementation, and neighbouring tiles SHALL share one `implementation_id`. The CPU implementation SHALL be the canonical reference, and a GPU implementation SHALL agree with it per field within `|Δ| ≤ max(rel·|v|, abs)`: heights rel 1e-6, abs 1 mm; normals 0.01°; masks abs 1e-4.

Verify: B
Status: planned
Source: CON-07, CON-14, ADR 0010

#### Scenario: Differential
- **WHEN** a GPU implementation is dispatched on test inputs
- **THEN** its read-back output matches the CPU output within the field's bound, and a failure reports the field, the tile, the sample and both values

#### Scenario: No mixed seams
- **WHEN** a cache holds tiles of one layer
- **THEN** every tile and its neighbours carry the same `implementation_id`

### Requirement: GEN-009 Field dumps
CPU code SHALL be able to write tile height maps (further field maps as fields appear) and the unfolded six-face cube net, whose cells are laid out so that shared edges are continuous, to PNG without any GPU.

Verify: A
Status: active
Source: report §16

#### Scenario: Face net
- **WHEN** the face-net dump is written
- **THEN** the PNG contains six distinct face colours and no background pixels inside the net

### Requirement: GEN-010 Mesh keys and known answers
A tile mesh SHALL carry a key covering everything its vertices depend on (tile height key, grid size, the body parameter hash with the radius, skirt fraction and a mesh version), and the mesh version SHALL be bumped whenever the CPU mesh output changes for the same inputs, the compact construction (GEN-019) changes or the key composition changes; version 5 introduced the compact tile, which carries the mesh key of its tile; version 6 added the finest-level class (LOD-010: a tile at or deeper than the view's finest level had its key rehashed with the class, because the format of a finest tile was decided from its relief), which `remove-vertex-render-path` removes without a version bump (ADR 0062: no decision depends on the relief any more, so a tile's key is its base key at every level; the class key only named in-memory tiles at the cap, and the persistent pack never stores a tile at or above the cap, STRM-021, so no stored record can answer to a key whose meaning changed); version 7 adds the climate field (GEN-021): a tile carries 9 x 9 f16 texels of temperature and precipitation, and the key names the climate version word (the climate, reader and bake versions) so a change of any of them re-keys every tile, while the vertex output and the compact geometry are unchanged (the committed mesh hashes, which do not cover the climate, stay as they were under version 6); version 8 changes the compact tile to the slot of GEN-025 (wide texel, climate block and record inside the slot): every key changes (the version is a key input), the content of the CPU meshes and the committed mesh hashes stay as they were; version 9 (ADR 0073) defines the canonical normal as the lattice normal (GEN-019): every key changes, the vertex heights and positions are unchanged and the committed mesh hashes are re-recorded. The plan's keys and the compact tiles of one view SHALL agree: a tile has one key whatever the finest level of the view (the same tile under another cap is the same tile with the same key). Persisted height tiles (STRM-009) are not meshes and are unchanged by it; persistent mesh keys (kind mesh) change with the version, and repro bundles of an older mesh version are refused with the versions named (TEST-008). Known-answer hashes of committed meshes SHALL be identical on every platform and SHALL be asserted next to the version they belong to.

Verify: A
Status: active
Source: ADR 0006, CON-14, LOD-010, GEN-025, ADR 0062

#### Scenario: Key follows inputs
- **WHEN** the seed, tile, grid size or radius of a mesh changes
- **THEN** its key changes, and equal inputs give equal keys

#### Scenario: Finest-level class
- **WHEN** the plan of a view is built with the cap 22 and with the cap 23
- **THEN** every draw tile has its base key under both caps (the class key is gone, ADR 0062), and the level-22 tile has the same key in both plans

#### Scenario: Known answers
- **WHEN** the committed meshes are generated
- **THEN** their content hashes equal the committed values, and the test fails if the mesh version differs from the one the values belong to

### Requirement: GEN-012 Body identity in keys
Every height key and mesh key SHALL cover the identity and parameters of the body it belongs to (ADR 0001, 0007): the body id, the id of its reference surface and, for a mesh, the body parameter hash (id, seed, radius and reference surface). Two bodies SHALL never share a key for the same tile, even with equal seeds, inputs and radii, a field built directly from a seed SHALL stand for the single planet (`BodyId(0)`), and a key composition that gains an input SHALL bump `KEY_FORMAT_VERSION` and re-record the known answers, which the determinism manifest compares between operating systems.

Verify: A
Status: active
Source: ADR 0001, ADR 0006, ADR 0007, M3 queue item 4

#### Scenario: Body alone changes the key
- **WHEN** two fields differ only in the body they describe
- **THEN** their height keys and mesh keys differ, and the planet through the default equals the field built directly from the seed

#### Scenario: Body parameters
- **WHEN** the body id, seed, radius or reference surface changes
- **THEN** the body parameter hash, and with it the mesh key, changes

### Requirement: GEN-011 Height bounds
A height field SHALL report sound bounds `(min, max)` of its height over every spherical cap (centre direction, angular radius), never excluding a height the field takes inside the cap, and the bounds of small caps SHALL follow the local relief closely enough for node volumes to hug the terrain; the default is the field's global range.

Verify: A
Status: active
Source: ADR 0016, LOD-008

#### Scenario: Soundness
- **WHEN** random points of random caps from sub-metre to several degrees are evaluated on the reference and the steep field
- **THEN** every height lies inside its cap's bounds

#### Scenario: Small caps
- **WHEN** the bounds of a cap of about 130 m are taken
- **THEN** they are tens of metres wide on the reference field, not the global range

### Requirement: GEN-013 Global-coarse field
The global-coarse stage SHALL provide one field with four channels, built per body through a generation context that records its reads (the world seed and the body's derived seed, and nothing else: not the radius, not other bodies; a missing node is an error naming it), continentalness, elevation, mean annual temperature and mean annual precipitation, as a pure function of the seed and a unit direction (integer hashing, IEEE `+ - * /` and `libm`, CON-14), under its own implementation id (`cpu-global-coarse-v1`) and version so existing goldens do not move (a change of its output bumps the version and re-records the known answers and plan snapshots that hash it, ADR 0006). Its channels SHALL be consistent: land (the stored `f32` continentalness above the sea level, which is exactly an `f32`, so readers in `f32` and `f64` agree) lies above sea level and ocean at or below it, with no step in elevation at the coast, temperature falls with latitude and, over land, with height, and precipitation follows latitude bands (a class-source world's: the orographic climate of GEN-117), the latitude being measured in COORD's axes (+z is the north pole, so the sine of the latitude is the z component of the unit direction; +x at longitude 0 and +y at longitude 90 degrees east lie on the equator). A bake SHALL evaluate it at the vertices of the six cube-face grids of a power-of-two resolution up to a stated limit, SHALL give the samples on a shared face edge equal bits, SHALL give the same result for every thread count, and SHALL refuse other resolutions naming the limit. A grid finer than the in-memory limit SHALL be baked as tile-aligned blocks (a power-of-two number of cells per block up to a stated limit, a stated finest grid and deepest level, the others refused naming the limit) handed to a consumer in a fixed order and holding at most one batch of `threads` blocks at once, with every sample equal to the level-0 lattice sample at the same position bit for bit, independent of thread count and block size. The bake SHALL be written as images (a cube net and an equirectangular map per channel) for review in `target/review/global-coarse/`, and its known answers (pointwise bit patterns and the hash of a small bake) SHALL be pinned and equal on every platform.

Verify: A
Status: active
Source: CON-06, CON-08, CON-14, ADR 0006, ADR 0022, architecture report §14 (M3 exit criteria)

#### Scenario: Thread independence
- **WHEN** the same seed is baked with 1, 2, 3, 7 and 64 threads
- **THEN** every sample has the same bits and equals the pointwise field at the same lattice direction

#### Scenario: Face edges
- **WHEN** vertices of different faces are the same direction
- **THEN** their samples are equal

#### Scenario: A world
- **WHEN** a 64-cell bake (and a 128-cell one for the lapse rate) is inspected
- **THEN** it has continents and oceans, deep ocean and high mountains, a warm equator and cold poles, colder high ground and a wetter equatorial belt than subtropics

#### Scenario: Blocks
- **WHEN** a grid is baked as blocks with 1 or 5 threads, or the lattice of a 256-cell face is inspected
- **THEN** the blocks arrive in the same order with the same bits, at most `threads` of them are alive at once, a block equals its window of the level-0 lattice, and the cube's edge directions are exactly 12 (res - 1) + 8 distinct ones

#### Scenario: Sea level
- **WHEN** a continentalness of exactly `0.1f32` is stored
- **THEN** it is sea for an `f32` reader and for the bake alike, and the next `f32` up is land

#### Scenario: Products
- **WHEN** the bake is rendered per channel
- **THEN** the cube net has the six faces on the known cross layout and is not flat, and the images are written for review

#### Scenario: Latitude axis
- **WHEN** the global-coarse field is sampled at +z, -z, +x and +y, and over a bake and an equirectangular map
- **THEN** the sine of the latitude is 1, -1, 0 and 0, the poles at +-z are the coldest places of every seed, the equator is warm, and the top and bottom rows of the equirectangular map are the poles

### Requirement: GEN-014 Field bake time and memory
A field bake (formerly "global bake") at 1 km cells or finer (16384 per face edge at Earth's radius) SHALL report its wall time on the reference machine against terrain's world-build share (BUDG-014), with no time limit of its own, measured by the perf harness, never in a test (CON-20). It SHALL stay within the resident memory budget (RAM no more than 8 GB, CON-21), which the tiled bake supports by never holding more than a batch of blocks (tested at tier A under GEN-013). The `global-bake` perf scene (`perf_global_bake`) cites this requirement for spec-lint (TEST-001). The harness entry is `cargo xtask perf global-bake` (ADR 0020 gate, default 16384 cells per face edge, log `perf/logs/global-bake.json`: wall time, most blocks alive and their bytes, store size).

Verify: C
Status: active
Source: architecture report §14 (M3 exit criteria), CON-20, CON-21; ADR 0097 point 3 (the ten-minute limit retired, owner 2026-11-03)

#### Scenario: Bake timing
- **WHEN** the field bake of a 1 km grid runs on the reference machine in a perf window
- **THEN** its wall time is reported with terrain's world-build share, and its resident memory stays within the budget

### Requirement: GEN-015 Reading the global bake
A reader of tile arrays SHALL give the global-coarse channels at a tile sample position `(k, l)` of tile `(x, y)` at level `L` with `m` cells per edge from the integer lattice index `(x m + k, y m + l)` of a face lattice of `m 2^L` cells (a halo of at most one tile edge: `k` and `l` from `-m` to `2 m`; a lattice position farther out is an error, never a clamp), never by inverting a direction (the pure-direction reader `read_direction` of GEN-016 is the second reader, ADR 0028 point 1): with the bake's own lattice of `res` cells (both powers of two) the cell and the weight are exact dyadic functions of the integer, and a position on the bake's lattice is the stored sample itself (a neighbour whose weight is zero is not read). Interpolation SHALL be bilinear in the form `a (1 - w) + b w` (along s, along t, then across) on `f64` values of the stored `f32` channels, rounded to `f32` once, so that a position on a face edge, read from either face that has it (the neighbours swap and `w` becomes `1 - w`), gives equal values (a zero compares equal to a zero of the other sign), and the same position SHALL read the same bits through any tile decomposition. A position beyond a face edge SHALL hold the edge value (ADR 0027 point 4). A bad tile shape, an out-of-range halo and a source that cannot give a vertex SHALL be errors that name what is wrong, and the reader's version (`READER_VERSION`) and known answers SHALL be pinned. Consumers SHALL decide land after interpolation from the interpolated continentalness as `f32`; the interpolated elevation is the elevation (a rule for the first regional field, tested there).

Verify: A
Status: active
Source: CON-05, CON-08, CON-14, ADR 0006, ADR 0022, ADR 0026, ADR 0027

#### Scenario: Lattice points and edges
- **WHEN** a position on the bake's lattice is read at any target resolution, or a position on a face edge between bake samples is read from each face that has it
- **THEN** the stored sample comes back (zero sign aside) and the faces agree

#### Scenario: Partition invariance
- **WHEN** one face position is read through tiles of different levels and cell counts
- **THEN** the bits are equal

#### Scenario: Halo and errors
- **WHEN** a position one sample beyond a face edge is read, or a tile shape or source is bad
- **THEN** the edge value comes back, or the error names the shape or the missing block

### Requirement: GEN-016 The terrain field
The terrain field SHALL be a pure function of the unit direction (ADR 0028): the global bake's elevation read at the direction (`read_direction`: face and face coordinates from the direction, bilinear blend of the lattice cell in floating point) plus detail noise in the direction whose amplitude is a nondecreasing function of that elevation, at most `DETAIL_MAX_M`. Every consumer SHALL call `height(dir)`, so the same world point has the same height bits from any tile, parent or child, neighbour across a face edge or cube corner, thread or consumer (COORD-007). Its `height_bounds` SHALL contain the height (also rounded to `f32`) of every direction of the cap, by the face-coordinate Lipschitz bound of ADR 0028 point 3 (faces scanned where the centre's extended coordinates are within `1 + L theta`; the global range for larger caps), and SHALL hug the terrain on small caps. The bounds SHALL add, beyond ADR 0028 point 3, `1e-6 m + 2.4e-7 |anchor|` to the slope spread (the anchor and the base at a cap point are both rounded to `f32` by the blend). The detail amplitude follows the base elevation (ocean below zero, rougher higher); it is a roughness, not a land decision, so the GEN-015 rule that consumers decide land from the interpolated continentalness is left to the first consumer that needs land (biomes, task 6), where it gets its test. A read failure of the bake SHALL give NaN from `height` and the global range from `height_bounds`, and be reported by `error()` (the first error seen; which one is kept can depend on thread timing, heights never do), never a plausible height. Its keys SHALL chain the bake: `inputs_hash` covers the bake's stage key and the persistent height key carries it as `source` (`HeightField::source_key`). The implementation id (`cpu-terrain-v1`) and `TERRAIN_VERSION` SHALL be pinned with known answers, and planning at cells 32 and viewport / tau 240 along the standard flight SHALL not be rejected for steepness (ADR 0016).

Verify: A
Status: active
Source: CON-05, CON-08, CON-14, COORD-007, ADR 0016, ADR 0022, ADR 0027, ADR 0028

#### Scenario: One point, one height
- **WHEN** the same direction is sampled by tiles of different levels, across face edges and cube corners, and from several threads
- **THEN** the height bits are equal

#### Scenario: Sound and tight bounds
- **WHEN** caps are centred at random points, near edge midpoints and at corners
- **THEN** every height in the cap lies within the bounds, and caps of a few hundred metres have bounds a few hundred metres wide

#### Scenario: Production planning
- **WHEN** the standard flight is planned at cells 32 and viewport / tau 240
- **THEN** no node is rejected for steepness

### Requirement: GEN-017 The eroded terrain field
The eroded terrain field SHALL be a pure function of the unit direction (ADR 0030 point 1, SPIKE-04 variant B), under its own implementation id (`cpu-erosion-v1`) and `EROSION_VERSION`, built from the same bake and keyed like the terrain field (GEN-016: the bake's stage key in `inputs_hash` and as `source`), plus the body's radius, which is read through the context (the slope is rise over run). Its height SHALL be the bake's elevation `E(dir)` plus `a(E) c(slope) S(dir)`: `a` the crease amplitude (80 m plus up to 900 m with the elevation), `c` a slope factor from 0.15 on flat ground to 1 at a slope of 0.2, `S` in [-0.75, 0.25] the weighted mean over 12 octaves of `0.25 - (1 - |n|)^3` with `n` the octave's lattice noise. The slope SHALL be the magnitude of a gradient of `E` measured over three bake cells either side of the direction as the sum, over the three coordinate axes, of the central difference along the tangent part `t` of the axis times `t` (independent of a tangent basis, so no seam where a basis would switch). `height_bounds` SHALL contain the height (also rounded to `f32`) of every direction of the cap by interval arithmetic: the bake's range from the lattice cells the cap can read (GEN-016), the slope interval from the gradient at the centre and a bound on its variation over the cap (`2.5 L K r (1 / delta + 2)` plus the `f32` rounding of the bake over `delta`: `L` the bake's Lipschitz constant over the cap widened by the stencil, `K` the Lipschitz constant of the stencil map, `r` the cap radius, `delta` the stencil half-width, 2.5 a bound on the sum of the tangent parts' lengths, and the `2` the movement of the tangent part with the point; capped by the steepest slope the bake allows), the amplitude interval from the elevation and slope-factor intervals (both nondecreasing), the crease interval from the per-octave noise bounds, and their product; a cap too wide for the terrain field's scan takes the global range, and one whose widened slope scan fails takes the full range of the slope factor. A read failure of the bake SHALL give NaN from `height` and the global range from `height_bounds` and be reported by `error()`. Planning at cells 32 and viewport / tau 240 along the standard flight SHALL not be rejected for steepness with these bounds, on the test bake and (at M3 acceptance) on a production-resolution bake. The production-resolution run is a recorded acceptance item, not a test: `generate --plan-check DIR --global-res N` plans the flight over a stored bake with the terrain and the eroded field, and its output is kept in `docs/archive/M0-M3/M3-plan-check-16384.txt`.

Verify: A
Status: active
Source: CON-05, CON-14, COORD-007, ADR 0016, ADR 0022, ADR 0028, ADR 0030

#### Scenario: Sound bounds across a steep ramp
- **WHEN** caps are centred at random points, near edge midpoints and corners, and on a lattice whose slope factor changes within the cap
- **THEN** every height of the cap lies within the bounds

#### Scenario: Tight bounds on small caps
- **WHEN** caps of 640 m are bounded on the test bake
- **THEN** the median bounds are a few tens of metres wide

#### Scenario: Steeper ground is cut deeper
- **WHEN** the same creases are applied on a steep ramp and on flat ground
- **THEN** the mean incision on the ramp is more than three times that on flat ground

#### Scenario: Production planning
- **WHEN** the standard flight is planned with the eroded field at cells 32 and viewport / tau 240
- **THEN** no node is rejected for steepness

#### Scenario: One height whichever tile asks
- **WHEN** the heights of the directions of a tile (its grid and halo) are asked for through that tile, a neighbour, its parent, its child and a tile on the far side of the planet, and through meshes of the tile at 8 and at 16 cells
- **THEN** every ask gives the same bits for a direction, and points that two neighbouring tiles share (the same bits of direction), also across a face edge or the cube corner, get the same height from either tile

### Requirement: GEN-018 The world names its height field
A world definition SHALL name its height field by implementation id (`world.height_field`). Resolution SHALL give the eroded field (`cpu-erosion-v1`, GEN-017) when the definition names none, the named field when the id is known (`cpu-erosion-v1`, `cpu-terrain-v1`, `cpu-ref-height-v2`), and otherwise an error that names the unknown id and lists every known id. The field built for a resolved id SHALL report that id as its `implementation_id`. Every path of `test-render --scene terrain` (a single view, `--flight`, `--stream`, `--bundle`, `--perf` and `--perf-smoke`) SHALL build its field from the world's resolution (`--world`, an unknown id being refused before any GPU work) over an in-memory bake of `--global-res` cells per face edge (default 256, at most 1024); `--repro` SHALL rebuild the field from the world the bundle records (TEST-008) and refuse `--world`. A view, stream, flight or bundle that names no world file is the seed-only world and SHALL name `cpu-ref-height-v2` explicitly, so no existing golden, plan snapshot or repro bundle changes; the perf scene that names no world file SHALL run the default world of `--seed` (the eroded field), because it measures the world a user gets, and SHALL report which field and bake it measured. A streamed mesh SHALL equal the synchronously generated mesh of the same field. The interactive editor has no window yet.

Verify: A
Status: active
Source: owner's decision of 2026-10-13 (M4 item 0) and of 2026-10-15 (M4 item 7d), ADR 0028, ADR 0030, CON-06, CON-07

#### Scenario: Default
- **WHEN** a definition names no height field
- **THEN** it resolves to `cpu-erosion-v1`

#### Scenario: Named
- **WHEN** a definition names `cpu-terrain-v1`
- **THEN** it resolves to `cpu-terrain-v1`, and the built field reports that id

#### Scenario: Unknown id
- **WHEN** a definition names an id no build knows
- **THEN** resolution fails with an error that contains the id and the list of known ids

#### Scenario: Every terrain path takes the world
- **WHEN** `--stream`, `--bundle`, `--perf` or `--perf-smoke` is given with `--world`, and when the perf scene is given none
- **THEN** the options are accepted, the field is the world's (the perf scene without a world: the eroded field over the `--global-res` bake), and a view with `--global-res` and no world is refused

#### Scenario: Streamed equals synchronous
- **WHEN** a terrain view with a world is rendered with and without `--stream`
- **THEN** the two frames are identical

### Requirement: GEN-019 Compact tile
The tile builder SHALL produce, for levels 3 and finer, a compact tile (ADR 0033 point 4): one 8-byte texel per grid vertex (`(cells + 1)^2` texels: a 32-bit height step count between the tile's own minimum and maximum, then in the second word two signed 15-bit octahedral normal components in bits 0-14 and 15-29, bits 30-31 zero), the tile's climate block (GEN-021: 81 words, 324 bytes), its driver block (GEN-074: 81 words, 324 bytes), its channel block (GEN-126: 81 words, 324 bytes) and a 128-byte header (nine tile-local control points of a biquadratic base surface on the shell through the tile origin, the height range `hr_min` and `hr_step`, the origin height, the skirt depth and the flags: bit 0 the orientation flip, every other bit zero), laid out as one slot of 10,968 bytes at cells 32 (GEN-025; `MESH_VERSION` 12). A compact tile keeps the minimum of 16 cells per tile edge (a build with fewer cells is refused naming the minimum). A tile's key SHALL be the mesh key of its tile (GEN-010). The canonical normal of a vertex (ADR 0073) SHALL be the cross product of the centred differences of the positions of its lattice neighbours, `n = (q(k+1, l) - q(k-1, l)) x (q(k, l+1) - q(k, l-1))` normalised with `q = d (R + h)` in f64, where `d` is the neighbour's unit direction and `h` its height; every face has `U x V` outward, so `n` is outward without a flip, and a flip is an assertion failure (except at the eight cube corners, below). The neighbours are the tile's own lattice points and a one-sample ring around them (without its four corners); a ring point across a tile edge inside a face is the next tile's lattice point, and one beyond a face edge is the neighbour tile's own lattice direction one cell inside it, on the row that continues the shared edge, found from the exact integer cube point and never by projecting the extended plane back (`TileId::ring_direction`). Two tiles sharing a vertex therefore read the same directions and compute bit-identical normals, inside a face and across the twelve cube edges (a cross product negates exactly when both operands or their order change sign). At a cube corner the three tiles read the same three edge points, order them canonically by the pair of faces that hold each (`TileId::corner_stencil`), form `(p1 - p0) x (p2 - p0)` from the same operands and orient it outward; their normals are bit-identical. The CPU mesh and the compact tile use this one definition. The stored normal SHALL equal the canonical CPU normal within 0.01 degrees (CON-14); the height SHALL be reconstructed as `hr_min + f32(q) * hr_step` with the step the relief over 16,777,215 (2^24 - 1 levels in the 32-bit field, so every `q` is an integer an f32 holds exactly and the CPU and the shader form the same `f32(q)`) and the range rounded outwards so no height is clamped, the height error SHALL be at most half a step plus f32 rounding of the sum (the step is at most 1 mm up to 1 mm x 16,777,215 = 16.7 km of relief in one tile; the f32 sum `hr_min + f32(q) * hr_step` adds about 2^-24 of the relief and of `|hr_min|`, so 1 mm of reconstruction error holds up to roughly 8 km of relief; the field stays 32 bits wide), and every tile SHALL be built compact whatever its relief (ADR 0062: there is no vertex fallback; the wide texel holds CON-13's 1 mm on steep finest tiles, SPIKE-12). The bound of the wide texel is the relief of one tile: the step is relief / 16,777,215, so it is at most 1 mm up to 16.7 km of relief in one tile and grows in proportion above (about 1.19 mm at 20 km, 2.4 mm at 40 km). The builder SHALL NOT refuse a tile for its relief: no spec carries a level-relevant tolerance that a larger step would break, so the bound is documented and tested (16.7 km and 20 km), not enforced. Tiles of levels 0-2 are not drawn (LOD-011) and not stored (STRM-021). The CPU mirror of the shader's vertex stage (position, morph target, skirts, heights, normal) SHALL agree with the canonical CPU mesh at every vertex of tiles of levels 3 to 26 within the model error, the quantisation step and f32 rounding, with the exact morph target (neighbour heights read from the texels), and neighbouring tiles of one level SHALL meet within the model error of the two (millimetres from level 12). Tiles SHALL be bit-identical across runs and thread counts, with known-answer hashes next to the mesh version they belong to. Every value in a tile SHALL be tile-local or a unit vector (CON-11).

Verify: A, B, C
Status: active
Source: ADR 0033 points 4 and 5, SPIKE-06, CON-11, CON-13, CON-14, LOD-010, GEN-025, ADR 0062, SPIKE-12

#### Scenario: Layout and bytes
- **WHEN** a tile is built at cells 32 and cells 64
- **THEN** it has 1,089 / 4,225 texels of 8 bytes, a 128-byte header and a 324-byte climate block and a 324-byte driver block and a 324-byte channel block (slots of 10,968 B and 39,256 B, GEN-025), no texel carries climate, and its key equals the mesh key of the same tile under `MESH_VERSION` 11

#### Scenario: Normals
- **WHEN** 200,000 random directions, the axes and the octahedron's fold are encoded and decoded, and the stored normals of tiles of levels 3 to 22 are compared with the CPU mesh
- **THEN** the largest angle is at most 0.01 degrees (measured 0.0072 with 15 bits)

#### Scenario: The lattice normal
- **WHEN** the lattice normals of tiles over a smooth wave of 20 km are compared with a converged normal (centred differences of 1 m in a tangent frame), inside a face and at the face edges, and a flat field is drawn
- **THEN** inside a face they agree within 0.0002 degrees, at a face edge (the ring point comes from the neighbour face) and at a cube corner within 0.015 degrees, and a sphere's normals are radial within 0.01 degrees

#### Scenario: Seams
- **WHEN** the tiles at the four corners of every face, and tiles on every face edge with their four neighbours, at levels 3, 12 and 22, are built on one and on three threads over the eroded and the steep field
- **THEN** every pair of vertices with the same direction bits, inside a face, across the twelve cube edges and at the eight cube corners (three tiles each), has the same compact word, the same CPU mesh normal and the same f64 normal bit for bit, and the thread count changes nothing

#### Scenario: The ring
- **WHEN** the ring points of tiles at face edges are compared with the neighbour tile's lattice, and the stencils of the corner tiles at the eight corners at levels 3, 12 and 22 are compared
- **THEN** every ring point beyond a face edge is a lattice point of the neighbour inside it and not on the shared edge, and the three tiles at a corner list the same three points in the same order

#### Scenario: Height step
- **WHEN** tiles of the eroded field at levels 3 to 26 are built
- **THEN** every texel is within half a step (plus f32 rounding) of the exact height, no level is clamped, and the step is at most 1 mm at every level for tiles up to 16.7 km of relief

#### Scenario: Format decision
- **WHEN** a finest tile of the steep stress field with more than 65.535 m of relief, a finest tile of the reference field and a coarse tile with large relief are built
- **THEN** all are compact tiles (there is no other form to decide on, ADR 0062), equal to the canonical mesh through the CPU mirror within the model error

#### Scenario: Format follows the cap
- **WHEN** the same steep tile is built with its level as the finest level and with a deeper cap
- **THEN** both are the same compact tile with the same key

#### Scenario: The relief bound of the wide texel
- **WHEN** a tile over a ramp field of 1,000, 16,700, 20,000 and 40,000 m of relief is built
- **THEN** it is built, not refused, and its height step is relief / 16,777,215: 1 mm or less up to 16.7 km, 1.19 mm at 20 km (GEN-019's documented bound)

#### Scenario: Model error and seams
- **WHEN** the CPU mirror of the shader is compared with the canonical mesh over tiles of levels 3 to 26 on the reference, eroded and steep fields, and neighbouring tiles of one level are compared along their shared edge
- **THEN** positions and morph targets are within the biquadratic bound, heights within the quantisation bound, normals within 0.01 degrees, and from level 12 neighbouring tiles meet within 3 mm

#### Scenario: Determinism
- **WHEN** the same tiles are built on 1, 2 and 4 threads
- **THEN** their content hashes are equal to each other and to the committed known answers

#### Scenario: Cliff tiles hold 1 mm
- **WHEN** finest tiles of the steep stress field (1,875 m of relief at level 9, 805 m at level 12, 142 m at level 16, 6.7 m at level 22) are built and compared with the canonical mesh through the CPU mirror
- **THEN** the height step is at most 1 mm and the height error at most 1 mm (f32 granularity of the compared heights) at every level, and the normal error at most 0.01 degrees (CON-13, CON-14; SPIKE-12 measured 0.0071 degrees at level 9 to 12; the step is relief / 16,777,215, 0.1 mm at level 9)

#### Scenario: Image noise of the wide texel
- **WHEN** the ten standard views are drawn from wide tiles and from the previous 16-bit tiles in the relief, normals and height views (recorded once at the change, then the old texel is gone)
- **THEN** at most 1.6 % of a frame's pixels differ, almost all by one level, and at most one pixel per frame by more than 8 levels (SPIKE-12 T10: rounding noise in the sense of ADR 0017)

### Requirement: GEN-020 Batch evaluation is order independent
A height field SHALL offer a batch evaluation of a list of directions that returns, for each direction and in the caller's order, exactly the value `height` returns for it (bit for bit). A field that reads a block-structured lattice source SHALL gather the lattice cells the whole batch reads, read them from the source grouped by block, and evaluate from those cells, so that a tile decodes each block it touches once, whatever the source's cache holds, instead of once per cache miss in raster order. The tile builders (the vertex mesh and the compact tile) SHALL obtain every height they need (lattice samples, the one-sample ring around them without its four corners, the origin: 1,222 directions at 32 cells against the 5,446 of the former four-point stencil, ADR 0073) through one batch call, together with the tile's climate (GEN-021: `heights_and_climate` gathers the cells of both in one pass, so a tile still decodes each block once however small the cache), and the tile SHALL be bit-identical in raster order and in block order, at any thread count. The batch SHALL poll its stop flag before each block group, every 64 directions of the footprint pass, every 64 cells of the gather and every 64 samples and read nothing once it is set. The batch SHALL also be available on up to `threads` threads (`heights_threaded`): the distinct blocks are dealt to the threads, each thread reading the cells of one block at a time, and the evaluation from the gathered cells is split over the threads; the values and the number of block reads SHALL NOT depend on `threads`, and a batch of two directions or more is gathered. No key, bake format, mesh version or golden changes by the batch itself (ADR 0073 changes the points it asks for).

Verify: A
Status: active
Source: opus-planner decision of 2026-10-15 (delegation), STRM-014, STRM-005, GEN-017, CON-14, M4 fix F3 (LOD-009)

#### Scenario: Bit identity
- **WHEN** a tile (a level-0 root, a coarse tile spanning many blocks, a fine tile, a tile on a face edge, one on a cube corner) is built in raster order and in block order, over the eroded field on an in-memory bake and on a source with a small cache (1 and 20 threads), and on a stored multi-block bake with a cache of one block against an unbounded one (the store at 1, 4 and 20 threads is also STRM-014's; tier A runs 1 and 3 threads, the full sweep is tier B, `oracle_concurrent_source`)
- **THEN** every vertex bit and the mesh key are equal

#### Scenario: Decodes against distinct blocks
- **WHEN** a coarse tile spanning many blocks is built over a source with a cache of a few blocks
- **THEN** the decodes are at most the distinct blocks the tile touches (also with a cache of one block), raster order many times that

#### Scenario: Cancellation
- **WHEN** the stop flag becomes set during a batch
- **THEN** the batch stops within 64 samples and reads nothing more

#### Scenario: Threaded batch
- **WHEN** a batch of 3, 52 and 300 directions is evaluated on 0, 1, 2, 5 and 20 threads
- **THEN** every value is bit for bit `height` of its direction and every distinct block is read exactly once; a set stop flag reads nothing, and a flag set during the reads stops every thread within 64 reads of its own

### Requirement: GEN-021 Climate field of a tile
A tile SHALL carry its climate (ADR 0039 point 2): the temperature at sea level T0 in degrees C (GEN-220) and the precipitation in mm per year at 9 x 9 points, texel `(a, b)` at tile sample `(a, b)` of a tile grid of 8 cells, two f16 values per texel, 324 bytes per tile, (the compact tile's climate block in its slot, GEN-025). It is a **field** (ADR 0035 point 1): it is produced by a generator, stored and keyed with the tile and read by the renderer, so it has its own implementation id (`cpu-climate-v1`) and version, and one implementation per cache with the CPU canonical (CON-07). Its values come from the global bake read with the integer reader of ADR 0027 (`read_tile_sample`, by every field over a bake: the terrain field and the eroded field; a wrapper of a field, such as the streamer's cancellable one, delegates `climate`, `climate_version_word` and `heights_and_climate` so a tile built through it has the key and the climate of the inner field; lattice position from integers, face-edge-symmetric interpolation, `READER_VERSION`); the bake's lattice temperature, made with the bake's own elevation, is converted to T0 per lattice sample before the read (GEN-220); a field without a bake (the reference generator, synthetic fields) takes the analytic global-coarse function of its seed at sea level at the same directions, a pure function of `(seed, mapping, tile)`. Both producers measure latitude in COORD's axes: +z is the north pole, so at +z the climate is that of latitude 90, at -z that of latitude -90 and at +x and +y that of the equator. The stored value SHALL be the f16 rounding (round to nearest, ties to even) of the reader's f32 value, computed with integer arithmetic and `libm` only, so the CPU result is the definition of the field, the implementation id `cpu-climate-v1` is part of the version word, the GPU decode (`unpack2x16float`) is exact and CON-14's CPU/GPU bound for this field is zero; against the bake the rounding costs at most 2^-11 of the value (declared quantisation: half a step, at most 0.008 degrees below 16 C and 0.016 below 32 C, 2 mm of precipitation below 2,048 mm and 4 mm below 4,096 mm; the field's range is 0 to 4,500 mm), a deviation from ADR 0039's "abs 0.01 degrees and 0.1 mm" that f16 cannot meet for large values, recorded here. The version word that enters every mesh key and persistent mesh key (`PARAM_CLIMATE_VERSION`) SHALL cover the climate version, `READER_VERSION` and `GLOBAL_VERSION`. Texels SHALL be bit-identical across runs, thread counts and operating systems, with known answers, neighbouring tiles SHALL share their border texels bit for bit (also across face edges), and an unreadable block SHALL be an error naming it (recorded like a height's, never a default).

Verify: A, C
Status: active
Source: ADR 0039 point 2, ADR 0027, ADR 0035, ADR 0033, CON-07, CON-14, CON-05, GEN-025, ADR 0062, GEN-220

#### Scenario: f16 rounding
- **WHEN** every finite f16 is decoded and re-encoded, and values at ties, at the largest finite value, at the subnormal range and beyond it are encoded
- **THEN** every round trip is exact, ties go to even, overflow gives infinity and the error of a normal value is at most 2^-11 relative

#### Scenario: Values from the bake
- **WHEN** the climate of tiles at several levels and faces is built over a bake and compared with `read_tile_sample` at the 81 positions
- **THEN** each texel is the f16 rounding of the reader's sea-level temperature (the bake's temperature plus the lapse of its elevation) and precipitation

#### Scenario: Shared borders
- **WHEN** neighbouring tiles of one face and tiles of different faces that share a border are built
- **THEN** texels at bit-equal directions are bit-equal

#### Scenario: Determinism
- **WHEN** the climate of 24 tiles is built on 1, 5 and 24 threads
- **THEN** the content hashes are equal to each other and to the committed known answers, and the version word equals its committed value

#### Scenario: Storage
- **WHEN** a compact tile of a field is built
- **THEN** it carries the climate of the field at the tile's 81 points, its climate block is 324 bytes in its slot, its texels are 8,712 bytes and hold no climate, and a field with another climate version word has another mesh key

#### Scenario: Fields over a bake
- **WHEN** the terrain field and the eroded field are built over a bake, and a tile is built through the streamer's cancellable wrapper of each
- **THEN** their climate is the reader's (not the analytic function's), their version word is the bake's, and the wrapped tile equals the unwrapped one including its key and climate

#### Scenario: Interpolation
- **WHEN** the texture is sampled at texel positions and between them
- **THEN** a texel position gives the texel, a midpoint the mean, and a vertex at a texel position takes the texel's value

#### Scenario: Latitude axis
- **WHEN** the climate texture is built (analytically and over a bake) for the tile at the +z pole, the tile at the -z pole and a tile on the equator at +x
- **THEN** the temperature texels at both poles are at least 30 degrees C colder than the equator's, and the version word names the current `GLOBAL_VERSION`

### Requirement: GEN-022 Ocean connectivity in the global bake
The global stage SHALL provide an **ocean-connectivity channel** (ADR 0041 point 2): one bit per vertex of the bake, set where the vertex belongs to the ocean. A vertex is **sea** when its stored continentalness satisfies `f64::from(continent) <= SEA_LEVEL_C` (the complement of the land rule); the sea vertices form a graph under 4-connectivity on the six cube-face grids in which the copies of a vertex on a shared face edge are **one node** (two copies on an edge, three at each of the 8 cube corners, found by exact integer cube points, never by floating point); its connected components are labelled by their smallest node id (a node's id is the smallest raw vertex id `face (res + 1)^2 + j (res + 1) + i` among its copies; future lake ids derive from the label); the **area** of a component is the sum over the copies of its nodes of the solid angle of the dual cell of the vertex clipped to its face (a half cell on an edge, a quarter at a corner; the closed form of a rectangle of the tangent plane, `libm::atan`), in fixed point at 2^-48 of the unit sphere, so that sums are integers and the six faces add up to the sphere to the rounding of each vertex; a component is **ocean** when its area reaches the **area threshold**, a fraction of the body's surface that is body data (`body.<n>.sea.min_area_fraction`, WDEF-006; the Earth default is 1e6 km^2, about 0.196 %), truncated to fixed point; every other sea component, an inland basin below sea level, is dry. The components SHALL be found by a **tiled union-find with one tile per bake block, during the bake**, never by recursion: each block is analysed while it is in memory (a scanline union-find with minimal roots; the nodes and the area of the vertices the block owns, a partition of every face in which a shared border vertex is counted once; the unions across the block's border as one record per maximal run of sea along a side and one per sea corner), the reports are merged in a global union-find over node ids with minimal roots, and a second pass labels each block again and sets the bits. The result (the table of components with label, nodes, area and ocean flag, and every bit) SHALL be bit-identical for every thread count, block size, block order and operating system (CON-14: a set function of the bake, integer sums, IEEE `+ - * /`, `sqrt` and `libm::atan`), and equal to a serial explicit-queue fill over the node graph (the CPU reference, which shares only the vertex-area formula, itself tested against the sphere and against the geometric area of a mid-face cell). Memory SHALL be bounded by the bake's batch: about 10 bytes per vertex beyond a block's samples while it is analysed, and one record per local component and per border run in the merger. Class: **field** (categorical, one bit per vertex, never interpolated); bound: exact, no tolerance (CPU only; there is no GPU twin). A bake with this channel is `GLOBAL_VERSION` 4; its known answers (the table hash and the channel hash of a small bake) SHALL be pinned and equal on every platform and in the determinism manifest (GEN-003). The area formula, the sea rule and the threshold are part of the version: a change of any of them bumps it.

Verify: A
Status: active
Source: ADR 0041 point 2, SPIKE-08, ADR 0026, ADR 0027, ADR 0035, CON-07, CON-14

#### Scenario: Against the serial reference
- **WHEN** real bakes (seeds 1 and 7 at 64 and 128 cells) and random site-percolation masks (res 1 to 32, 55 to 70 % sea, shared nodes equal) are computed tiled with blocks of 1 to the whole face and 1, 2, 3 or 4 threads, at thresholds 0, small, the Earth default, large and 1 (tier A: a slice of this grid (one seed at 64 cells, four of the seven mask sizes with two seeds), threads 1 to 3; the full sweep is tier B, `oracle_ocean_sweep`)
- **THEN** the components (label, nodes, area, ocean flag) and every bit equal the serial reference's, and the block reports can be merged in any order with the same table

#### Scenario: Nodes and areas
- **WHEN** the copies of every vertex of grids of 1 to 16 cells are enumerated, and the vertex areas of grids of 1 to 64 cells are summed
- **THEN** every copy names the same node (the smallest raw id), a grid has `6 (res - 1)^2 + 12 (res - 1) + 8` nodes with 12 (res - 1) edge nodes of two copies and 8 corner nodes of three, and the six faces add up to the sphere to the rounding of each vertex

#### Scenario: A dry basin one vertex from the ocean
- **WHEN** a basin below sea level sits behind a wall of land one vertex wide next to the open sea, with a threshold between them
- **THEN** the sea is one ocean component whose bits reach across the face edge to the copies on the neighbouring face, the basin and a one-vertex pond are separate components and stay dry, and the wall is not ocean

#### Scenario: Known answers
- **WHEN** the 128-cell bake of seed 1 is computed at the Earth threshold
- **THEN** its table has 5 components and its table hash and channel hash equal the pinned values on every platform

### Requirement: GEN-023 The water-level field W
The generators SHALL provide the water-level field W(dir) (ADR 0041 point 1): at a direction, either no water or a **sample** of the surface height above the reference surface in metres (`f64`), the **water-body id** (`u64`; the sea is `WaterBodyId::SEA` (= 1), ids with the top bit set are reserved for ids derived from the labels of the bake's components) and the **liquid kind** (`u32`, a row of the world's liquid table, WDEF-006). W SHALL be made by **producers** listed in a `WaterField` over a face mapping and the bake (a `LatticeSource`), most specific first, the first that reports water at a point winning; a producer is a pure function of the query (the direction, its position in the bake's lattice from `locate_direction` and the bake interpolated there by `read_direction`) and its own data. The only producer of M5 is the **sea**: a point is sea when the interpolated continentalness is at or below `SEA_LEVEL_C` **and** at least one of the lattice vertices with a non-zero weight in ADR 0027 point 2 (the lower corner always, the others when their axis weight is not zero) is **wet** (ADR 0071): an ocean vertex (GEN-022) or one whose wet floor (GEN-031) is at most `bound_code(B(W))`, the conduction bound of ATMO-019 at the sea's level (a `SeaProducer` without a floor lattice has the ocean vertices only); the channels are categorical and are not interpolated, and `wet_at` answers the vertex rule alone (a wet vertex weighs in the point), which the coastal band reads (ATMO-019); W is the sea level of the definition (`body.<n>.sea.level_m`, constant in M5), the kind the definition's sea liquid and the body `SEA`; an inland basin below sea level and land have no water. The coast is defined by the continentalness alone, whatever the level: M5 seas are at the Earth default 0, and a sea level other than 0 moves no coast (scenario "Sea level"). The set of vertices SHALL be the same nodes from either face of a shared face edge (the rule is edge-symmetric), an ocean channel or a floor lattice of another resolution than the bake SHALL be an error naming both, and a missing or damaged block of the bake or of the channel SHALL be an error naming it, never wet or dry. `plan_water(dir)` SHALL give the GPU-free plan data of a view: the level and the body and kind of the water at the direction, else the reference level of the first producer that has one (the sea's) else 0. Class: all attributes are **fields** (CON-07, ADR 0035): the level, the body id and the kind are CPU values, bit-exact for every thread count and operating system, with no GPU twin; the level of the sea equals the definition's value bit for bit. The field's version (`WATER_VERSION`) and implementation id (`cpu-water-level-v2`, `WATER_VERSION` 2 since ADR 0071) are recorded for the keys of whatever stores W later; nothing stores it in M5. The **retrofit** (ADR 0041 point 7): a synthetic lake (a basin with a fixed level inside a footprint, its own body id and a lava kind with emission) from a test-only producer SHALL go through the same `WaterField` path with no change to the sea producer: its water has its own level, body and kind, the sea's answers are the same with and without it, it never replaces sea, and the plan data follows it.

Verify: A
Status: active
Source: ADR 0041 points 1 and 7, ADR 0027 points 2 and 5, ADR 0035, owner's M5 constraints 1, 2, 3 and 5, CON-07, CON-14

#### Scenario: The sea
- **WHEN** 6,000 directions of the 128-cell bake of seed 1 are queried, and the vertices themselves
- **THEN** water is found only where the interpolated continentalness is at or below the sea level and a weighted vertex is ocean, with the sea's level, body and kind, ocean vertices are wet and land vertices dry, and the answers are the same on 1, 2 and 7 threads

#### Scenario: A dry basin
- **WHEN** a basin below sea level lies one vertex behind a wall of land, and points are queried between the ocean vertex and the wall, between the wall and the basin, and in the basin
- **THEN** the first is water (an ocean vertex carries weight), the others are dry although their continentalness is at or below sea level

#### Scenario: Edge symmetry
- **WHEN** a point on a shared face edge is expressed as a lattice position of either face
- **THEN** its weighted vertices are the same nodes

#### Scenario: Synthetic lake
- **WHEN** a lake producer with level L, body 2 and the lava kind is listed before the sea
- **THEN** its centre is water at L with body 2 and kind 1 (emitting), the same directions are dry without it, the sea's answers elsewhere are unchanged, and the plan water over the lake is its level and over dry land the sea level

#### Scenario: Over the store
- **WHEN** the field reads a stored bake and its stored ocean channel (STRM-023)
- **THEN** it gives the answers of the in-memory computation, with the sea level and liquid of the definition, and an ocean channel of another resolution is an error naming both

#### Scenario: Sea level
- **WHEN** the sea level is not 0
- **THEN** no coast of the continentalness test moves; the wet bound B(W) follows the level (ATMO-019), the water pass floods per vertex where `W - h_morph > 0`, so a negative level moves the waterline seawards and a positive level floods the ground that ATMO-019 conducts (ADR 0053 point 4, amended by ADR 0071)

### Requirement: GEN-024 The coarse level of the water field W
The generators SHALL provide a coarse level of W (ADR 0058, ADR 0071), the `WaterSummary` of a bake of `res` cells per face edge in blocks of `B` cells: one cell per `d x d` bake cells, `d = min(B, 64)`, so `6 (res / d)^2` cells (face, row, column, x fastest), each inside one block. A cell holds a flag and two numbers, functions of the bake and its wet floor (GEN-031) alone (the sea level and the liquid of the definition are no input):
- SEA: some lattice cell of the summary cell has a corner whose continentalness is not above `SEA_LEVEL_C` (a NaN counts as not above), the necessary condition for any point of that lattice cell to be sea (GEN-023);
- floor: the lowest wet floor (`u16`, 0 where an ocean vertex is, 0xFFFF where the sea reaches none) over the corners of the lattice cells of the summary cell;
- band elevation: the lowest corner elevation among the lattice cells that have a corner above `SEA_LEVEL_C`, infinity when none has, the necessary condition for a band point (ATMO-019).

`summarize_block` SHALL compute the cells of one block from its samples and its floors, and a summary SHALL be the same whatever the order of the blocks, the thread count or the block size `B` (beyond `d`). A tile at or above the bake's block level `log2(res / B)` (a tile whose area is at least one block's) SHALL be answered by `WaterSummary::tile_water`; a tile of a finer level is not answered (`None`: the field is asked point by point, GEN-023). The answer is the sea (the definition's level, the body `SEA`, its liquid) when any cell the tile's lattice rectangle touches, widened by one lattice cell on the low side (a border sample can lie a rounding error below the tile's edge and weigh the vertices there), has a floor at most `bound_code(B(W))` (ATMO-019) and has the SEA flag or a band elevation at most `B(W)`; else nothing. No distance, face mapping or radius enters the rule. A `SeaProducer` with a summary SHALL answer for the tiles of its summary, a `WaterField` answers when every producer does, and a summary of another resolution than the ocean channel SHALL be an error naming both. Class (ADR 0035): a **field** (CON-07) with no GPU twin; bound: exact, bit-exact for every thread count and operating system (CON-14); a coarse answer is a superset of the point query's, so it never misses water the 25 samples find, and a parent is wet wherever its children are (ATMO-019). Known limit: a sample that the direction mapping places on the neighbouring face of a face edge can weigh a vertex of that face that no cell of the tile's face holds; the floor's edge connectivity (GEN-031) covers it except for a NaN continentalness. A summary with more than `6 * 1024^2` cells SHALL NOT be made (refused before allocating). `SUMMARY_IMPLEMENTATION_ID` is `cpu-water-summary-v2`; the version-1 summary (ocean flags, no floor) is not read.

Verify: A
Status: active
Source: ADR 0058, ADR 0071, ADR 0041 point 2, ADR 0056, GEN-022, GEN-023, GEN-031, ATMO-019, CON-07, CON-14

#### Scenario: A hand-made block
- **WHEN** a block of 2 cells is summarised with no floor reached, with floors among its corners, with a sea corner and with a NaN corner, and a block of 128 cells with one sea corner and one floor
- **THEN** the flags, floors and band elevations are the documented ones (the floor is the lowest over every corner), the 128-cell block gives 2 x 2 cells and the cell holding column 5 and row 100 has SEA and that floor, and a block of the wrong size is refused

#### Scenario: Known tiles
- **WHEN** the six faces of a one-cell-per-face summary are asked, with sea at floor 0 on one, band reached on one, band not reached on one, band behind ground one code above the bound, and a high cell
- **THEN** the sea face and the reached band face are wet, the others are dry whatever their distance, the high cell is wet only at a level whose band covers it, the sea is at the definition's level, and a tile below the block level is not answered

#### Scenario: A real bake
- **WHEN** the summary of a bake of 256 cells is made in blocks of 32, 64 and 256 cells on one and on four threads, from blocks in order and in reverse, and compared with a summary read off the whole faces cell by cell from the serial floors
- **THEN** all agree bit for bit, and the summaries of the 64 and 256 blocks (both with `d` 64) are equal

#### Scenario: Parents
- **WHEN** every tile of the levels from 1 to the block level of a real bake is asked
- **THEN** the parent of every wet tile is wet

### Requirement: GEN-025 Compact slot layout
A compact tile SHALL be one slot of contiguous bytes, the same in the CPU tile, the pack payload (STRM-021), the pool block (REND-016) and the shader's reads (ADR 0062 point 2), with the stride and the offsets of the Detail as constants of the layout version and `MESH_VERSION` 13 (payload version 5). The slot SHALL be bit-identical across runs, thread counts and operating systems, with every value tile-local or a unit vector (CON-11).

Verify: A, B
Status: active
Source: ADR 0062 point 2, ADR 0063, ADR 0076 (proposed, for M10), SPIKE-12 Q3, ADR 0033 points 3-4, GEN-019, GEN-021, GEN-074, GEN-126, CON-11, CON-14, SPIKE-158, owner 2026-12-08 (D1: option 1b at 15 bits), ADR 0144 point 8 (S-Erosion-10 E2: `MESH_VERSION` 13 adds `parent_heights`, payload version 5 adds `deviation_bound_m`)
Detail:
- the stride is `1,100 + 8 (cells + 1)^2 + 8 (cells / 2 + 1)^2` bytes (`4,060`, `12,124` and `43,612` B at cells 16, 32 and 64), a multiple of 4 for every even cell count, with these offsets:

| offset | bytes | content |
|---|---|---|
| 0 | 128 | header: nine control points, `hr_min`, `hr_step`, origin height, skirt depth, flags |
| 128 | 324 | climate block (GEN-021) |
| 452 | 324 | driver block (GEN-074) |
| 776 | 324 | channel block (GEN-126) |
| 1100 | 8 (cells + 1)^2 | texels (GEN-019), row-major |
| 1100 + 8 (cells + 1)^2 | 4 (cells / 2 + 1)^2 | parent normal block (`parent_words`, REND-078), row-major |
| 1100 + 8 (cells + 1)^2 + 4 (cells / 2 + 1)^2 | 4 (cells / 2 + 1)^2 | parent height step counts (`parent_heights`, LOD-015), row-major |

- the parent normal block holds, for the tile's quadrant `(qx, qy)` of its parent tile, the normal words of the parent's own texels: word `(a, b)` is the normal word of texel `(qx cells / 2 + a, qy cells / 2 + b)` of the parent, bit for bit, for `a` and `b` from 0 to `cells / 2`;
- a tile with no parent in the compact format (the compact floor, level 3) holds in word `(a, b)` its own normal word of texel `(2 a, 2 b)` and its own height step count of texel `(2 a, 2 b)`;
- the builder asks for the heights of the block's stencil neighbours that lie beyond the tile's own ring, `4 (cells / 2 + 1)` of them (68 at cells 32), in the same batch as the tile's own (GEN-020), evaluated at the parent spacing `2 s` (GEN-236): 1,290 directions at cells 32 for a tile above the compact floor, 1,222 at the floor; the block's interior vertices are the tile's even lattice points and are evaluated once in the single pass;
- `hr_min` and `hr_step` cover both the tile's own relative heights (`h_own - h_origin`) and its `parent_heights` (`h_parent - h_origin`) without clamping, where `h_origin` stays the unfiltered `HeightField::height(centre)` matching `TerrainPlan` (`LOD-009`); on non-band-limited fields, render-floor tiles and fine levels where own equals parent, `parent_heights` equals the even texels' height step counts bit for bit;
- `meshpack` payload version 5 stores `deviation_bound_m: f64` beside `relief_m: f64` before the slot bytes; older payload versions are refused naming the version.

#### Scenario: Offsets and stride
- **WHEN** a slot is built at cells 16, 32 and 64
- **THEN** the strides are 4,060, 12,124 and 43,612 bytes (8,712 B of texels, 1,156 B of parent normal block and 1,156 B of parent height block at cells 32), every stride is a multiple of 4 and the shader reads the slot only as `u32` words from a block bound whole (REND-016), and the header, climate block, driver block, channel block, texels, parent normal block and parent height block sit at the offsets of the table

#### Scenario: One byte string
- **WHEN** a tile's slot is encoded to the pack payload (with `deviation_bound_m`), decoded, uploaded to a block and read back
- **THEN** the four byte strings and `deviation_bound_m` are equal and equal the CPU builder's, a slot of the old length or with reserved bits set is refused, and the shader's reads of header, climate, driver, texel, parent-normal and parent-height words at the offsets agree with the CPU mirror

#### Scenario: The parent block
- **WHEN** a tile and its parent are built, on an interior tile, on a tile at a cube-face edge and on a tile at a cube corner, in each quadrant (the corners at cells 16)
- **THEN** the tile's parent normal block equals the parent's texel normal words of its quadrant bit for bit, its `parent_heights` match the parent band's heights, and a tile of the render floor holds its own even texels

#### Scenario: Determinism and version
- **WHEN** the slots of 24 tiles are built on 1, 2 and 4 threads
- **THEN** the content hashes are equal to each other and to the committed known answers of `MESH_VERSION` 13; the parent normal and parent height blocks follow the texels and each key and persistent key changes with the version

### Requirement: GEN-026 The stamp stage
A stamp stage SHALL add the stamps of one layer of a world definition to a base height field. A stamp has an anchor, a reach `R` (its `reach_m`, above 0), a bound `M` (its `max_delta_m`), a kind and parameters in metres; with `d` the arc distance from the anchor to the point on the body's reference sphere, computed in f64 with `libm` as `radius * atan2(|a x p|, a . p)`, and `x = d / R`, its delta SHALL be zero for `x >= 1`, C1 at `x = 1`, and never exceed `M` in absolute value. A `hill` SHALL add `amount * (1 - x^2)^2`. A `crater` SHALL add `amount * (-bowl(x) + 0.2 * rim(x))` with `amount` its depth (at least 0), `bowl(x) = 1 - s(min(x / 0.8, 1))`, `rim(x) = (1 - ((x - 0.85) / 0.15)^2)^2` for `0.7 <= x <= 1` and 0 elsewhere, and `s(t) = t^2 (3 - 2t)`. A `plateau` SHALL add `w(x) * clamp(target - h, -M, M)` with `target` an absolute height above the reference sphere, `h` the running height at the point and `w(x) = 1 - s(clamp((x - 0.7) / 0.3, 0, 1))`; it reads nothing at its anchor. Stamps SHALL apply in application order (priority, then id), each to the running height. The stage's height at a point SHALL be the base height plus the stamps whose reach contains it, SHALL depend on nothing but the base heights, the stamps of the layer and the point, and SHALL be identical at any thread count, batch order and batch size (GEN-020); it fetches its items once per batch through a reader, so a point is a batch of one. The stage's `height_bounds` for a cap SHALL be the range of the running height at the points of the cap: the base bounds carried through the items whose reach touches the cap, in application order, in f64 with outward rounding. A hill and the bowl of a crater widen the range by the range of their delta, which is monotone in `x` (taken at the nearest and the farthest distance of the cap from the anchor; the crater's profile rises to the rim's crest at `x = 0.85` and falls beyond it, so its range is that of the two end values and, where the cap holds `x = 0.85`, the crest's). A plateau maps the range: `h + w clamp(target - h, -M, M)` is non-decreasing in `h` and linear in `w`, so the image of the range is taken from the ends of the range and the ends of the weight over the cap (`w` at the farthest and at the nearest distance). Where the weight is 1 over the cap the image is the range of the gap to the target; the declared bound `M` limits it and is never added on both sides. A cap on the flat top of a hill or of a plateau therefore grows by centimetres or by the extent of the base there, not by `M`, and planning finds no empty morph interval where the base found none, whatever the declared bounds of the items. A new stamp kind SHALL have a profile monotone in `x` on each part or a bounds rule of its own. The widening is done in the stage only. The stage SHALL delegate everything else (body, seed, surface, climate, water cull level) to the base, SHALL read the base only as a height field at points, and SHALL declare its items for a tile with the halo `STAGE_HALO` = 0.25 of the tile edge.

Verify: A, C
Status: active
Source: ADR 0066 points 1, 4 and 5, ADR 0067, ADR 0021 point 7, SPIKE-13, M6 plan row E2, owner test 2026-10-20 (CRSH-0001 to 0004)

#### Scenario: Profiles
- **WHEN** each kind is evaluated at fixed `x` from 0 to beyond 1
- **THEN** the values equal the pinned known answers, the delta and its slope are within 1e-12 of 0 at `x = 1`, it is exactly 0 beyond the reach, and its absolute value never exceeds `M` on a dense sweep

#### Scenario: Plateau
- **WHEN** a plateau is applied to a ramp
- **THEN** the ground inside `x <= 0.7` is flat to the clamp, the change is at most `M`, the weight is continuous at `x = 0.7`, and nothing changes beyond `x = 1`

#### Scenario: Order
- **WHEN** a hill and a plateau cover the same ground, in each order of priority
- **THEN** the heights differ and each equals its own sequential application

#### Scenario: Determinism
- **WHEN** a tile of a stamped field is generated at 1 and 3 threads, with its points in reversed order, and one point at a time
- **THEN** the heights are bit-identical

#### Scenario: Bounds
- **WHEN** every height of caps over stamps is sampled, a field with a stamp of bound 60 m is planned with tiles down to level 19 under the camera (the stage test), and a steep base with stamps under the camera is planned in the two ground views down to level 18 or finer
- **THEN** every sampled height lies within the stage's bounds, a cap on the top of a hill grows the bounds' extent by less than a tenth of `M`, and the plan finds no empty morph interval

#### Scenario: A plateau of a large declared bound
- **WHEN** a plateau of 15 km reach, a target of 300 m, -2,000 m or 4,000 m and a declared bound of 5 km is bounded over caps of 150 m to 2 km in its flat part and sampled over its edge, and plateaus overlap a hill and a crater over the reference terrain and over a steep base in random caps
- **THEN** a cap in the flat part grows the bounds' extent by less than the base's own extent plus 1 m (not by 10 km), and every sampled height lies within the bounds

#### Scenario: Declared against recorded reads
- **WHEN** the stage generates a tile with a recording reader
- **THEN** every item the reader returned is in the footprint result the tile declared, and the output is unchanged beyond `reach_m` of every stamp and within `max_delta_m`

#### Scenario: Tile alone
- **WHEN** a stamped tile over the eroded field (an in-memory bake) is generated alone and its samples are cut from its parent's grid
- **THEN** they are bit-identical, whatever the order of generation

#### Scenario: Stamped scene
- **WHEN** a stamped coast scene is drawn in the debug relief view on each adapter family
- **THEN** the frame hash equals the one recorded for that family (WARP and the RTX; an adapter with no recorded hash prints its own), the unstamped and the stamped scene differ, and the images are written to `target/review/stamps/` for inspection

#### Scenario: Reads contract over the authored stack
- **WHEN** the stack of stamp, line and brush stages generates tiles from continental to metre scale, near the items and far from them, through a recording reader
- **THEN** every item read is in the footprint its tile declared, removing the items the tile did not declare changes none of its heights (nor the key of a tile of level 11 or finer), and removing an item that was read re-keys the tile

### Requirement: GEN-028 The line stage
The stamp stage (GEN-026) SHALL also apply the line items `ridge` and `channel` (WDEF-011) of its layer. Let `d` be the distance in metres, on a sphere of the body's radius, from a point to the polyline of the item: the minimum over its segments of the great-circle distance to the segment (to the arc where the point's foot lies on it, else to the nearer endpoint), computed in f64 with `libm` from unit vectors, and `x = d / width_m`. The delta of a ridge SHALL be `amount_m (1 - x^2)^2` and that of a channel `-amount_m` for `x <= 0.3` and `-amount_m (1 - s((x - 0.3) / 0.7))` beyond, with `s(t) = t^2 (3 - 2t)`, both 0 for `x >= 1`; both are monotone in `x`. The stage SHALL apply the hills, craters and plateaus in application order and then add to the height `max(0, the largest ridge delta)` and then `min(0, the smallest channel delta)` (a delta that is 0 adds nothing, so a base of `-0.0` keeps its sign) over the line items whose reach contains the point, so the result does not depend on the order of the line items and overlapping parts of a line or crossing lines do not double. The delta range of a line item over a cap (the bounds of GEN-026, ADR 0067 point 4) SHALL come from the nearest and farthest distance of the cap to the polyline, `max(0, D - R a)` and `D + R a` for the distance `D` of its centre and its angle `a`, widened outward by the slack of the stamps, and SHALL enclose every delta the item adds at any sampled point of the cap. The stage's pass-through, key chain and footprint declaration are those of the stamps; a tile out of every line's reach is bit-identical to its source.

Verify: A
Status: active
Source: ADR 0069, ADR 0067, GEN-026, M6 plan row E5, owner (2026-10-19)

#### Scenario: Profiles
- **WHEN** the delta of a ridge and of a channel is evaluated from the polyline outward
- **THEN** both are monotone, the ridge is `amount_m` on the polyline and the channel `-amount_m` out to 0.3 of the width, and both are 0 at and beyond the width

#### Scenario: Corners and crossings
- **WHEN** a polyline bends sharply, two lines of one group meet at their end point, in either order, and a ridge crosses a channel
- **THEN** the height at the overlap is the same in both orders, a joint is not higher than one line's crest, and the crossing adds the ridge's and the channel's deltas

#### Scenario: Bounds
- **WHEN** a polyline and the caps around it, near the pole and across the antimeridian included, are sampled densely
- **THEN** every sampled delta lies within the range the bounds give, and the range is not wider than the stamp-sum rule would give

#### Scenario: Contract
- **WHEN** the stage runs on a tile with a recording reader
- **THEN** every line item it touched is in the footprint the tile declared, the output is unchanged beyond `reach_m` of every item and within `max_delta_m`, and a tile away from the lines keys and renders as its source

### Requirement: GEN-029 The region mask
The stamp stage (GEN-026) of a layer SHALL leave the height at a point as the base's when a region of mode 2 ("clip inside" in ADR 0069: the layer's edits are cut inside the outline and stay outside it; keeping them only inside is the mode 1, "clip outside") filed in that layer (WDEF-012) contains the point: every delta of the layer's items (hill, crater, plateau, ridge and channel, GEN-028) is cut there, whatever the order of the items; the edge is hard (a delta is kept or removed per point, never scaled in between). Where no region contains the point the stage is what it was. A region changes no height itself and a region of mode 0 changes nothing. The delta range of a stage over a cap (the bounds of GEN-026, ADR 0067 point 4) SHALL be that of the unmasked stage widened to hold 0 when a region of mode 2 is among the items that meet the cap (a point the region cuts has no delta at all). The pass-through of a tile with no item and no region in its footprint, the key chain, and the output being unchanged beyond `reach_m` of every item and region are those of the stamp stage; a region re-keys the tiles of its layer that its reach touches and no others.

Verify: A
Status: active
Source: ADR 0069, ADR 0067, GEN-026, M6 plan row E5, owner (2026-10-19)

#### Scenario: Inside
- **WHEN** a hill reaching across the edge of a mode-2 region and a ridge crossing it are applied
- **THEN** the height inside the region is the base's, the height outside carries the hill and the ridge, a region of mode 0 changes nothing, and the result does not depend on the order of the items

#### Scenario: Other layers
- **WHEN** a region clips layer A and a hill lies in layer B over the same place
- **THEN** layer B's hill is applied in full

#### Scenario: Bounds
- **WHEN** a mode-2 region overlaps stamps and lines and the caps around them are sampled densely
- **THEN** every sampled masked height lies within the bounds of the stage, and a point inside the region is the base's bit for bit

#### Scenario: Contract
- **WHEN** the stage runs on a tile with a recording reader
- **THEN** every region it touched is in the footprint the tile declared, a tile away from every item and region keys and renders as its source, and editing a region re-keys the tiles of its layer that it touches and no others

### Requirement: GEN-030 The brush stage
The stamp stage of a layer (GEN-026) SHALL apply the strokes of every brush item (WDEF-013) whose reach touches a point, in application order of the items and, within an item, in file order, to the running height `h` at the point's direction `dir` on a body of radius `R`: with `d` the angle between `dir` and the stroke's polyline (the minimum over its great-circle arcs, the angle to the point for a one-point stroke), `x = d R / radius_m` and the weight `w(x) = (1 - x^2)^2` for `x < 1` and 0 otherwise, a raise SHALL add `strength_m w`, a lower SHALL subtract it, a flatten SHALL add `w clamp(target_m - h, -strength_m, strength_m)` and a smooth SHALL add `w clamp((m - b) - s, -strength_m, strength_m)`, where `b` is the height of the procedural base (the field below every authored layer, whose key is field-wide: ADR 0066 point 4) at `dir`, `s` the sum of what the earlier smooth strokes of every brush item of the layer added at `dir`, in application order, so repeated strokes, whether of one item or of the many a session of drags makes, converge on `m` and never pass it, and `m` the mean of that base at the eight directions at the angle `radius_m / (2 R)` from `dir` on the bearings 0, 45, ... 315 degrees from the local east axis (f64, `libm`). The result SHALL be a function of the direction and the items alone: equal at a point two tiles share, and independent of the thread count, the batch and the order the points are asked in (CON-14). A region of mode 2 (GEN-029) that contains the point SHALL cut the brush like every item of its layer. The range of the brush strokes at a cap (GEN-026 bounds) SHALL be carried through the strokes in order as the other items' is: a raise adds `[s w(x_far), s w(x_near)]` and a lower the negative (the weight at the farthest and the nearest distance of the cap from the stroke), a flatten maps the range as a plateau of bound `s` does, and the smooth strokes between two flattens add at most `s w(x_near)` each and at most together the width `max(0, d_hi) - min(0, d_lo)` of the distance `d` of the height to the mean `m`, from the bounds of the procedural base over the cap and over the cap widened by the ring (what the strokes of the layer moved together stays between 0 and `d`); all widened by a few ulps, and the output of the strokes SHALL stay within it. A layer without a brush item SHALL give the output it gave before this requirement, and the stage SHALL read the procedural base only through the height field at points, never a lower authored layer off the tile's footprint, and a stroke or smooth that adds exactly 0 SHALL leave the bits of the running height alone.

Verify: A
Status: active
Source: ADR 0070, M6 plan row E6, GEN-026, GEN-028, owner test 2026-10-20 (brush 23)

#### Scenario: Each kind
- **WHEN** a stroke of each kind is applied over a flat input and over a slope, along and across the stroke, at its end and far from it
- **THEN** a raise adds `strength_m` on the line and 0 at `radius_m`, a lower is its negative, a flatten moves the height towards the target by at most `strength_m` and a second pass moves it further, a smooth moves a peak down and a pit up and leaves a plane unchanged, and every change is at most `strength_m` times the weight

#### Scenario: Order and seams
- **WHEN** an item with a raise then a flatten and the item with them swapped are applied, and the heights of a tile border are computed from the two tiles that share it, with one thread and with four
- **THEN** the two orders differ where they overlap, the shared points agree bit for bit, and the threads change nothing

#### Scenario: Bounds
- **WHEN** the bounds of a brush item at caps from the stroke's centre to far away are compared with the stage's output on a dense sample of each cap, in random caps over raise, lower, smooth and flatten strokes of several items over the reference terrain and a steep base, and with 64 smooth strokes at a point of a base with exact bounds
- **THEN** every output is inside the bounds (rounding of every stroke included), the stage moves the base by at most the sum of the strengths, and 32 smooth items of 40 m strength grow the extent of a fine tile by less than twice the base's extent plus 40 m

#### Scenario: Smooth strokes of several items converge together
- **WHEN** one to eight items each with a smooth stroke of 7 m strength are applied at one point over a peak, and the same strokes as the strokes of one item
- **THEN** the height lies between the ring mean and the peak, never past the mean, and equals the height of the one item bit for bit

#### Scenario: Smooth reads the procedural base and converges
- **WHEN** a smooth stroke is applied over a hill of a lower layer with two different heights, and one to six smooth passes are applied over a peak
- **THEN** what the brush layer adds is the same over both hills, and the height after any number of passes lies between the ring mean and the peak, never past the mean

#### Scenario: Tight bounds
- **WHEN** an item of 64 raise strokes on one line is applied over a field whose bounds are exact, and a ring is built at a pole
- **THEN** the point's height lies inside the bounds of every cap that holds it, the ring is finite, and a delta of exactly 0 leaves a height of -0.0 as it was

### Requirement: GEN-031 The wet floor
The generator SHALL compute for every vertex of the global bake its wet floor (ADR 0071): the minimum over the paths from the ocean to the vertex, on the graph of the 8 neighbours of the cube-sphere lattice (copies of one node on a shared face edge merged), of the maximum code on the path. The code of an ocean vertex SHALL be 0, that of a vertex of finite elevation `e` SHALL be `clamp(floor(2 e) + 24000, 1, 0xFFFE)` (an infinite elevation clamps, a NaN elevation gives 0xFFFF and is never crossed), and the floor of a vertex no path reaches SHALL be 0xFFFF. The code of a bound `b` in metres SHALL be `bound_code(b)`, the same expression rounded down and clamped, with 0 for a NaN bound, so that a vertex of elevation at most `b` has a code at most `bound_code(b)`. The tiled computation SHALL use three passes: per block a union-find that emits the edges at which components of the block merge (the block's border nodes and a virtual ocean node as terminals), one global pass over those edges in weight order that gives the floor of every border node, and per block a bucketed priority flood seeded from the block's ocean vertices and the border floors. The result SHALL equal the serial priority flood over the whole bake bit for bit, for every block size and thread count (CON-14). The channel SHALL be a function of the ocean bits and the elevations alone, with no dependence on the sea level or the ocean area threshold beyond the ocean bits themselves.

Verify: A
Status: active
Source: ADR 0071 point 3, SPIKE-21, GEN-021

#### Scenario: Equal to the serial flood
- **WHEN** random grids of 4 to 32 cells with NaN elevations and ocean vertices, and real bakes of 64 and 128 cells, are computed in blocks of every power of two from 1 and on 1 and 3 threads
- **THEN** every vertex's floor equals the serial reference's

#### Scenario: A ridge decides the floor
- **WHEN** a ridge of 90 m crosses a flat plain of 10 m with the ocean on one side
- **THEN** the vertices on the ocean's side have the code of 10 m, those on the ridge and beyond it the code of 90 m, and a bound of 100 m is above the far side's code, a bound of 64 m below it

#### Scenario: Lagoons, diagonals and pits
- **WHEN** a lagoon lies behind a 40 m barrier joined to the ocean only diagonally, and a pit is enclosed by a ring of NaN elevations
- **THEN** the lagoon's floor is the barrier's code, the pit and its surroundings inside the ring have 0xFFFF, and a NaN is never crossed

#### Scenario: Codes
- **WHEN** elevations of 0, 0.4, 0.5, -0.1, NaN and infinities and bounds from -740 to 740 m are coded
- **THEN** the codes round down, clamp inside 1 to 0xFFFE, keep the sentinels and are monotone, and a vertex at or below a bound has a code at or below the bound's

### Requirement: GEN-027 A stage with nothing to add is the identity
An authored stage SHALL say, for a tile, whether it passes the tile through (`HeightField::passes_through`); it MAY say yes only when its output for every sample of the tile, for the tile's climate and for the height bounds of a cap inside the tile is its source's (equal values; the samples bit for bit). A stamp stage (GEN-026) SHALL pass a tile through exactly when the footprint it declares for the tile (WDEF-007, with the stage's halo) is empty, , never for a root tile (the normal stencil of a coarse mesh reaches past the declared footprint there) and never for tile ids of another face mapping than the cell grid's, and a wrapper of a field SHALL forward the answer with the chain (a field that overrides the read set or the body does not forward it). A stage that changes its output where no item reaches SHALL NOT claim to pass any tile through.

Verify: A
Status: active
Source: ADR 0068, ADR 0066 points 1 and 4

#### Scenario: Identity
- **WHEN** a stamp stage has no item in reach of a tile, and a coarse tile away from the stamp, and another over it
- **THEN** the first two are passed through and their samples, bounds and climate equal the base's bit for bit, and the third is not passed through

### Requirement: GEN-032 The stage's field-wide bound is read once per item revision
A stamp stage's `max_abs_height_m` (the base's bound plus the sum of the layer's `max_delta_m`) SHALL be computed from the items once for each item revision (`ItemReader::revision`) and read from the stage afterwards. A plan asks for it per tile and per level; SPIKE-29 found the walk over every item was 99.8 % of a plan job at 1,000 items. The value SHALL equal the base's bound plus `ItemReader::max_delta_sum` at the call after items are added, removed, changed or moved between layers. The cache is per stage instance and safe for the plan job's threads. No output changes.

Verify: A
Status: active
Source: opus-planner (2026-10-22, SPIKE-29 fix 1), GEN-026, STRM-027

#### Scenario: The cache equals the walk
- **WHEN** items of the layer are added, one of another layer is added, one's `max_delta_m` is changed, items are moved into and out of the layer and one is removed, the stage's bound being asked after each
- **THEN** every answer, the first and a repeat from the cache, equals the base's bound plus the uncached sum over the items at that moment

### Requirement: GEN-033 The height fields follow the relief scale
The terrain and the eroded field SHALL read the bake's elevation multiplied by the body's relief scale (WDEF-017), rounded to `f32` once per lattice sample and passed through unchanged at 1 (`ScaledLattice`); continentalness, climate and the ocean channel are the bake's own. Their largest height, their height bounds over any cap, their slope bounds and their `inputs_hash` SHALL follow the scale: every height lies inside the bounds of every cap that holds its direction and inside `max_abs_height_m`, and each scale (and none) has its own key. A bake is not re-made for a changed scale.

Verify: A
Status: active
Source: owner (2026-10-22, via opus-planner), WDEF-017, CON-11, GEN-016, GEN-017

#### Scenario: The base elevation
- **WHEN** the terrain field at scale 2.5 and at 1 are asked the base elevation at 300 random directions
- **THEN** the first is 2.5 times the second within 5 mm and keeps its sign

#### Scenario: Bounds and keys
- **WHEN** both fields at no scale, 1.5 and 4 are asked the bounds of random caps and the heights inside them
- **THEN** every height lies in its cap's bounds and under the field's largest, the largest at 4 exceeds 36 km, the three keys differ and a world without the node keeps the default key

### Requirement: GEN-040 The global coupled run
`generators::coupled` SHALL run stream-power landscape evolution on the cube-sphere bake lattice (ADR 0077 point 1): per step a priority flood fills the depressions, each land cell takes the steepest receiver down the filled surface with a jitter `1 + j (2 h - 1)` (`h` a hash of seed, cell and direction), the drainage area is accumulated downstream, and the heights take the implicit update `z = (z + dt U + f z_r) / (1 + f)`. The run SHALL be single-threaded in a fixed order with `libm`, so its results are bit-identical across runs and platforms (CON-14); every receiver is lower on the filled surface; the outlets drain the land area.

Verify: A
Status: active
Source: opus-planner (2026-10-23, M8-1), ADR 0077, SPIKE-33, SPIKE-35

#### Scenario: Network, area and determinism
- **WHEN** a 12-cell lattice with a 60 % land world runs 30 steps twice, with jitter 0 and 0.8
- **THEN** no receiver drains uphill and no chain cycles, the outlets' area equals the land area, both runs agree bit for bit, the mean change per step falls, and the jitter changes the receivers

### Requirement: GEN-041 The coupled run's debug maps
`generators::coupled` SHALL draw the heights and the drainage area of a face of the coupled run as images: heights as the grey of the height debug view (sea at or below 0 in blue), the area on a log scale from the area of one cell (dark) to the largest area on the face (bright), so the river network reads as the bright lines. The maps are a pure function of the arrays.

Verify: A
Status: active
Source: opus-planner (2026-10-23, M8-1 part c), ADR 0077

#### Scenario: What the maps show
- **WHEN** the maps of a run on a small lattice are drawn
- **THEN** a sea cell is blue, a land cell is grey by height, the cell with the largest area is the brightest and a cell with one cell's area the darkest, and two draws are equal

### Requirement: GEN-034 Chunk scope and key
`Scope` SHALL have a `Chunk(ChunkId)` variant, distinct from `Global` and `Tile` in the key (its own scope word), where a `ChunkId` is a face and the (i, j) of a tile of the chunk grid's level. A chunk field's stage key (STRM-011) SHALL cover the grid level, the halo in metres and the step cap, so changing any of them re-keys every chunk of the field; a regional stage with `Chunk` scope SHALL fit, and one with `Global` scope SHALL not.

Verify: A
Status: active
Source: ADR 0077 points 2 and 4, ADR 0022, STRM-011, CON-08, CON-14

#### Scenario: Re-keying
- **WHEN** a chunk field's grid level, halo (bits) or step cap changes, or a tile and a chunk have the same raw numeric id
- **THEN** exactly the keys of that field's chunks change, and the tile and the chunk never share a key

### Requirement: GEN-035 Chunk grid and apply level
Chunks SHALL lie on a fixed grid of the tiles of level 11 (whole coarse cells, about 5 km), and the lattice of their cells SHALL state its raster cell size; its apply level SHALL be the coarsest tile level whose vertex spacing is at most twice that cell size (level 15 for 8 m cells, level 16 for 4 m), computed from the raster and never set by hand. The cells of a chunk SHALL be the cells of its tile, and the chunks a tile reads SHALL be listed own chunk first, then the neighbours its reads reach, in a fixed order.

Verify: A
Status: active
Source: ADR 0077 point 5, SPIKE-34 (conditions 1 and 3), STRM-029

#### Scenario: Apply level
- **WHEN** a chunk lattice has 8 m cells, then 4 m cells
- **THEN** its apply level is 15, then 16

#### Scenario: Cells and reads
- **WHEN** cells of chunks on the middle of a face, on a face edge and at a cube corner are placed, and the chunks read by a tile are listed
- **THEN** each cell lies in the tile of its chunk and holds its own centre, and the list starts with the tile's own chunk and follows in a fixed order

### Requirement: GEN-039 The chunk stage's position per layer
A layer SHALL have a `chunk_stage` setting, `Under` by default; `OnTop` SHALL stay representable and enter the definition hash (WDEF-018). The setting SHALL act on no build (ADR 0086): the stamps of a layer stack in the order of ADR 0007 whatever it says.

Verify: A
Status: active
Source: M8 plan D3 (owner, 2026-10-26), ADR 0077 point 7, m8-chunk-version, ADR 0086

#### Scenario: Default and refusal
- **WHEN** a world with no setting is built, and then with a layer set to `OnTop`
- **THEN** the layer is `Under` in the first, `OnTop` in the second (nothing is refused), and the layers stack in the order of ADR 0007 in both

### Requirement: GEN-044 The chunk horizon map
`generators` SHALL bake, for a raster of heights with its halo, the horizon map of the chunk: per texel and per azimuth `k` of `A` evenly spaced azimuths from north, the elevation angle of the highest terrain along that azimuth out to the range, found by marching with steps that grow 4.5 % plus 2 m. The bake SHALL be a pure function of the raster, the halo and the parameters, independent of the thread count (CON-14).

Verify: A
Status: active
Source: opus-planner (2026-10-24, M8-5), SPIKE-32 step 2, ADR 0077

Detail: The defaults are 4 m texels, `A` = 16, a range of 5 km and steps of 2 m plus 4.5 % of the distance; each is a parameter. Terrain at distance `d` SHALL count `d^2 / (2 R)` lower for a body of radius `R`. The angle is stored as a byte, 90 degrees over 255 steps, 0 at or below the horizon. Azimuths are in the raster's frame (`i` east, `j` north, azimuth 0 along `j`); the raster of a chunk on another cube face is rotated against its neighbour's, so GEN-046 maps the sun's azimuth into the chunk's frame and a texel shared across a face edge is compared after that mapping. A block with less than `ceil(range / texel) + 2` texels of raster on any side, a raster whose size does not match, and parameters that are not finite and positive SHALL be refused with the cause named. The bake SHALL be a pure function of the raster, the halo and the parameters, single-threaded per texel row set in a fixed order or independent of the thread count (CON-14), with `libm`, and texels shared by neighbouring chunks SHALL be identical. Stated limits: the march steps `texel_m` metres per texel along `i` and along `j`, but under the tangent warp a texel of a face-coordinate raster is up to 1.41 times as long along `i` as along `j` near the middle of a face edge (1.0 at the face centre), so the marched distances, and with them the horizon angle, are off by up to that factor along one axis there (a bias of a few degrees at the worst chunks; the direction of the lookup is exact, GEN-046); fixing it means marching in metres through the true tangent vectors. A map that the renderer reads (REND-038) SHALL have exactly 16 azimuths: the packers refuse any other count.

#### Scenario: Known horizons
- **WHEN** the map is baked on a flat raster with one ridge of known height and distance
- **THEN** texels looking toward the ridge have the angle `atan(height / distance)` within the step and texel error, texels looking away from it have horizon 0, the result is equal for every thread count, a block baked from a raster that holds its halo equals the same block of a larger raster, and a raster without the halo changes the edge texels

### Requirement: GEN-045 The coarse horizon from the global run
`generators::coarsehorizon` SHALL compute, from the stored heights of the coupled run (STRM-043), the coarse horizon of the cells of an observer lattice of `m` cells per face edge: per cell and per azimuth the elevation angle of the highest sample of the run along the great circle in that azimuth, out to the far range (default 50 km, 16 azimuths). The result SHALL be a pure function of the stored heights and the parameters, independent of the thread count, and stored as a global channel (STRM-045).

Verify: A
Status: active
Source: opus-planner (2026-10-24, M8-5), SPIKE-32 architecture finding 2

Detail: `generators::coarsehorizon` SHALL compute, from the stored heights of the coupled run (STRM-043), the coarse horizon of the cells of an observer lattice of `m` cells per face edge (a divisor of the run's): per cell and per azimuth the elevation angle (the chord above the observer's horizontal plane, on the sphere) of the highest sample of the run along the great circle in that azimuth, out to the far range (default 50 km, 16 azimuths, samples one cell of the run apart, at most 256 azimuths, a range of at most a quarter of the way round the body), where each sample is the run's height at the sample's direction (so a march crosses a cube face edge without face coordinates) and sea at or below 0 counts as 0; the observer stands at the lowest and at the highest of the run cells its cell covers, so a cell stores two horizons and its lowest and highest ground in steps of 40 m (8 bits; a cell is `2 a + 2` bytes for `a` azimuths, `record_len`), and a point's horizon is the blend of the two by its height between those heights (`blend_elevation`): a crest above the cell's mean ground is not shadowed by a plateau its own height clears (owner test 2026-10-27, frame-102263: the one horizon of the cell's mean ground blanked 20 to 30 km of lit crests under a sun below about 1.8 degrees). Stated limits of the blend: it lies at or above the exact horizon between the two heights (more shadow, never less: the exact horizon is convex in the observer's height; up to about 1.7 degrees in the plateau test), the heights are stored up to 10,200 m, and the shader blends after the bilinear filter of the four cells, not before. The angle is the byte of GEN-044. Azimuths are in the geographic frame (0 toward the pole axis, a quarter turn east), unlike GEN-044's raster frame; GEN-046 rotates the sun's azimuth into each. The result is independent of the thread count, and a wrong size, a bad `m` or parameters that are not finite and positive are refused with the cause named. The result SHALL be a pure function of the stored heights and the parameters and be stored as a global channel beside the others (STRM-045). Stated limit: each cell is baked in the geographic frame of its own centre while the lookup (GEN-046) uses the fragment's own geographic frame, so within about 5 coarse cells of a pole (about 100 km at 512 cells) the frames differ by up to the longitude difference and the horizon read at an azimuth can come from another bearing; the fix is a pole-free frame such as the face raster frame.

#### Scenario: A crest in a cell below a plateau
- **WHEN** a cell whose mean ground is below a plateau sunward has one crest of 1,500 m above the plateau, and the sun is 0.9 degrees up
- **THEN** the horizon from the cell's mean ground is over 1 degree, from its low ground over 1 degree, from its crest under 0.4 degrees, a point on the crest is lit and a point on the low ground is in shadow

#### Scenario: A far peak
- **WHEN** the coarse horizon is computed on a small body with one wide plateau on a cube edge, and on a lattice of varied heights with sea
- **THEN** cells within range see the plateau toward it at its elevation angle (between the angles of its far and near edges), cells on the other face see it across the edge, cells beyond the range see nothing, a flat body has no horizon, the result is the same for every thread count, and deeper sea changes nothing

### Requirement: GEN-046 The horizon of a point
`generators::horizon_lookup` SHALL be the CPU reference of the shader's shadow (CON-07). The horizon at an azimuth is read by linear interpolation between the two nearest stored azimuths (wrapping from the last to the first); the horizon of a point is the larger of the chunk map's and the coarse map's, a map that is not there (the chunk's has not landed) leaving the other alone and neither giving 0; the lit factor is 0 when the sun's elevation is 0.35 degrees or more below the horizon, 1 when 0.9 degrees or more above it, and a smoothstep between.

Verify: A
Status: active
Source: opus-planner (2026-10-24, M8-5), CON-07

Detail: The sun's azimuth SHALL be formed in each map's own frame: the geographic frame for the coarse map, the cube face's raster frame (`i` east, `j` north, which the warp shears by up to 30 degrees and of which `i` is up to 1.41 times as long as `j` near an edge) for the chunk's, where the sun's horizontal part is solved for its components along the two axes at their true lengths and the azimuth is taken in index space, the space the bake marches in. The shader SHALL equal this within the bounds stated in REND-038 (its numbers, at texel centres).

#### Scenario: Combination
- **WHEN** a point has a chunk horizon of 3 degrees and a coarse horizon of 5 degrees at an azimuth, and the sun is 4 degrees and then 6 degrees high there
- **THEN** the point is in shadow at 4 degrees and lit at 6 degrees, and with the coarse horizon absent the chunk map decides alone (and the coarse map alone before the chunk's lands), the ramp is monotone between its ends, the interpolation is exact at the stored azimuths and wraps, and the sun's azimuth is 0 toward north, a quarter turn toward east in both frames and differs between the two frames on a turned face

### Requirement: GEN-061 The fine creases follow the landform
The erosion field (`cpu-erosion-v1`) SHALL split its crease octaves at wavelength 1.6 km (octave 4 of 25 km spacing halving): the coarse octaves SHALL keep the amplitude `A(E) carve(slope)`, the fine octaves the amplitude `A(E) (carve + (1 - carve) L)` with `L` the landform driver in `[0, 1]` read from the landform lattice (GEN-062, the interpolant of `global::landform(seed, direction)`). With `L` 0 the detail SHALL be the detail of version 1; with `L` 1 only the fine creases differ, and on ground where `carve` is 1 nothing differs. The field's version SHALL be 2.

Verify: A
Status: active
Source: ADR 0080 point 2, owner decision 2026-10-25 (terrain relief into M8), GEN-064

#### Scenario: Plain and range zone
- **WHEN** the detail is evaluated at the same ground elevation and bake slope with `L` 0 and `L` 1
- **THEN** the coarse part is equal and the fine part changes by `A (1 - carve) L` times the fine crease sum

### Requirement: GEN-062 The landform is read from a fixed lattice and bounded over a cap
The erosion field SHALL read the landform from `global::LandformLattice`: the samples of `global::landform` (rounded to f32) at the face coordinates `2 i / 256 - 1` on each cube face, interpolated bilinearly, a pure function of `(seed, direction)` with the same bits in every tile and continuous across face edges. Its range over a cap SHALL be the least and greatest sample of the cells the cap touches, and `[0, 1]` for a cap over 0.05 rad, over 16 cells an axis or reaching a face edge; the field's height bounds SHALL take the landform in that range.

Verify: A
Status: active
Source: GEN-017, GEN-061, ADR 0074 (bounds must be sound)

#### Scenario: Random caps
- **WHEN** 20,000 random caps of radius 1e-6 to 0.01 rad, rims included, and cube edges and corners crossed are taken
- **THEN** the lattice value at the centre and at a point of the rim lie in the range of the cap, the lattice differs from `landform` by less than 0.03, and two points 1e-12 either side of a cube edge or corner differ by less than 1e-9

### Requirement: GEN-071 Driver channels of a tile and their blend
The driver block of a compact tile (GEN-074) SHALL hold the soil depth, the moisture and the insolation as three 8-bit codes per texel. A consumer SHALL read a driver as `neutral + w (value - neutral)` with `w` the weight of the block's value (1 in the fragment stage); the neutral values are soil 1 m, moisture 0.5 and the insolation of the latitude alone.

Verify: A
Status: active
Source: ADR 0076 (proposed, for M10), planner decision 2026-10-26, ADR 0086

#### Scenario: The range edge
- **WHEN** the weight goes from 0 to 1
- **THEN** the driver goes from the neutral value to the block's value, monotone, with no step

### Requirement: GEN-072 The materials read the drivers
`MaterialParams::weights` SHALL read the soil depth, the moisture and the insolation from the tile's driver block in its reserved inputs (and the fill depth and the erosion depth from the channel block in its two, GEN-126), by the same function and the same input vector as for the other inputs.

Verify: A
Status: active
Source: LOOK-008, ADR 0076 point 5 (proposed, for M10)

#### Scenario: A hollow
- **WHEN** a look gives soil a curve on the moisture input and the drivers describe a wet hollow
- **THEN** soil takes weight in the hollow and none on the dry flank

### Requirement: GEN-073 The default look ignores the drivers
The default look SHALL give no curve to the soil-depth, moisture, insolation, fill-depth and erosion-depth inputs, so its material weights and albedo SHALL be bit-identical for every driver value, and the images of every committed golden SHALL be unchanged with no candidate; the neutral values matter only once a look gives those inputs curves.

Verify: A, C
Status: active
Source: planner decision 2026-10-26, ADR 0017

#### Scenario: Today's goldens
- **WHEN** the default look's weights are evaluated for several driver vectors and the committed goldens are rendered
- **THEN** the weights are equal bit for bit and every image equals its golden

### Requirement: GEN-074 The tile driver block and the driver views
A compact tile SHALL carry a driver block of 9 x 9 words (GEN-025): at each climate texel the neutral soil depth, moisture and insolation codes, and the neutral insolation of the texel's latitude in the top byte (neutral unless the field reads baked channels, GEN-119). The fragment stage SHALL read the block bilinearly, blend it as `neutral + w (value - neutral)` with `w` 1 (GEN-071), and fill the reserved material inputs (GEN-072). The debug views `soil`, `moisture` and `insolation` (`ShadeView` indices 6 to 8, reached by J) SHALL show the blended drivers in false colour.

Verify: A, C
Status: active
Source: ADR 0076 point 5 (proposed, for M10), GEN-071, GEN-072, GEN-025, ADR 0086, GEN-119

#### Scenario: The neutral block
- **WHEN** compact tiles are built over a field
- **THEN** every texel of the block holds the neutral codes of its latitude

#### Scenario: The views
- **WHEN** a compact tile whose driver block is uniform, and one whose block is a ramp, are drawn in each driver view
- **THEN** every covered pixel has the colour the CPU mirror gives for those codes (within 0.003 for the uniform block), and a node with no fade plane reads the block's values at full weight

#### Scenario: Constants
- **WHEN** the block is decoded
- **THEN** the soil code uses the default `soil_max_m` of 8 m in the builder and the shader alike

### Requirement: GEN-079 A compact batch takes its footprint from a hint
A batch of directions that lies on one face at least `reach + 2` cells from its edges, in a box of at most 4,194,304 cells, evaluated by a field whose reads stay within `reach` cells of a direction's cell (the eroded field's `reach` is 8), SHALL take the cells to gather from the box of `reach` cells before and `reach + 1` after the cell of each direction, not from a pass that reads for every direction; any other batch SHALL take the exact footprint. The gathered cells are the source's own samples, so every value is bit for bit the single `height` at any thread count, with the tile's climate (GEN-021) joined.

Verify: A
Status: active
Source: opus-planner (2026-10-26), GEN-020, perf window 2026-10-26

#### Scenario: Bits and reads
- **WHEN** compact batches (across a block edge, inside a block, near a face edge, at a cube corner) are evaluated on 1 and 8 threads
- **THEN** every value equals the single `height`, no read fails, and a batch of about 12 cells reads fewer than 2,000 cells and decodes the four blocks round its centre once

### Requirement: GEN-043 The coupled run through the climate views
`generators::coupled` SHALL draw the stored run onto a tile's climate texture (9 x 9 texels, GEN-021) so the viewer's climate views show the global river network: with the height lens the temperature channel holds the run's height (sea at -30 C, land from the height grey of the height debug view up to 40 C) and the precipitation channel is 0; with the area lens the precipitation channel holds the drainage area on the log scale of the area map (0 mm at one cell's area, 3000 mm at the largest area of the run) and the temperature channel is -30 C.

Verify: A
Status: active
Source: opus-planner (2026-10-24, M8-1 part c), ADR 0077

#### Scenario: What a tile shows
- **WHEN** the lenses are applied to the tiles of a run on a small lattice, to the whole face as one tile and to a fine tile
- **THEN** the height lens holds sea at -30 C and land above it, the area lens holds the largest area of a texel's cells (the main stem on the wet half of the scale from the coarse tile), the other channel is flat, and two draws are equal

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

### Requirement: GEN-056 The coupled run's lattice is independent of the bake's
`generators::coupledinput::reduce_bake` SHALL give the run's starting heights on a lattice of `n` cells per face edge from a bake of `res` cells per face edge, `n` dividing `res` (anything else refused with both numbers). A bake cell holds the mean of its four corner vertices and a run cell the mean of the `(res / n)^2` bake cells it covers, summed in `f64` in a fixed order and rounded to `f32` once, so the result is bit-equal for any thread count and block structure of the source (CON-14). The run SHALL start from the reduced heights exactly as from the same heights given directly. The world's run SHALL use `min(res, 2048)` cells per face edge.

Verify: A
Status: active
Source: opus-planner (2026-10-24, M8-1 (c) rest, owner: solid software), ADR 0077, CON-14

#### Scenario: Reduction and run
- **WHEN** synthetic bakes of 16 to 64 cells are reduced to runs of 1 to 16 cells per face edge, with 1 to 64 threads and blocks of 0 to 64 cells, and a run of 8 cells is made from bakes of 32 and 64 and from the heights reduced by the definition
- **THEN** every run cell equals the definition's mean, a plane reduces to the plane at the cell centre, all thread counts agree bit for bit, the two runs agree bit for bit in heights, area and receivers, a run that does not divide the bake is refused and a missing vertex is named

### Requirement: GEN-042 Global coupled run time
The global coupled run (GEN-040) at 2048 cells per face edge and 100 steps SHALL take no more than ten minutes on the reference machine, measured by the performance harness through the architect and never in a test (CON-20). The `coupled` perf scene (`perf_coupled`) cites this requirement for spec-lint (TEST-001). The harness entry is `cargo xtask perf coupled` (ADR 0020 readiness gate, log `perf/logs/coupled.json` with wall time, steps, seconds per step and threads); the run is single-threaded, so `threads` is 1.

Verify: C
Status: active
Source: opus-planner (2026-10-24), M8 exit criterion 4

#### Scenario: Coupled run timing
- **WHEN** the coupled run of 2048 cells per face edge and 100 steps runs on the reference machine in a perf window
- **THEN** it finishes within ten minutes

### Requirement: GEN-088 The coupled run is timed from a stored bake
`cargo xtask perf coupled --store DIR --global-res N --remake-into OUT` SHALL time a fresh make of the coupled run from the bake stored in `DIR` (the viewer's make: the reduction of the bake, then the steps; any stored channel is ignored) against the ten minutes of GEN-042, and write `perf/logs/coupled-make.json`. `OUT` SHALL be created if missing, SHALL NOT be inside `DIR` and SHALL lie under a `target` directory (the store is only read).

Verify: A, C
Status: active
Source: opus-planner (2026-10-27), M8 exit criterion 4

#### Scenario: The output directory
- **WHEN** `OUT` is the store, a directory inside it, or a directory with no `target` component
- **THEN** the make is refused naming the store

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
- **THEN** its bits are the pinned ones (GLOBAL_VERSION 10, the version of the recorded answers)

### Requirement: GEN-198 The hill band's clamp, driver and version
The bake's elevation clamp and the field's `max_abs_height_m` SHALL stay as they are while the highest base and range (6200 m) plus `HILL_BAND_MAX_M` stay below the clamp. The hill band's mountain strength SHALL read the same driver. `GLOBAL_VERSION` SHALL be 10, the code's current value (6 was the continent stage, GEN-104; ADR 0006: the constant's own comment keeps the history of the bumps).

Verify: A
Status: active
Source: GEN-064 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: The clamp
- **WHEN** 40,000 directions spread over the sphere are sampled
- **THEN** the elevation never exceeds the clamp, and the highest base plus range plus the band is below it

### Requirement: GEN-063 The stationary uplift of the coupled run
`coupled::stationary_uplift` SHALL give each land cell the uplift `rho K A^m S` in m/year, `A` the drainage area and `S = (z - max(z_r, 0)) / distance` the slope to the receiver, both taken from the input heights `z` by the run's priority flood, jittered receivers and accumulation, so that the implicit update `z = (z + dt U + f z_r) / (1 + f)` leaves the input where it is at `rho` 1 (to a few f32 ulps; not the cells in a depression, which the flood raises, nor land cells under `min_height_m`, which the step lifts to it, nor the cells that drain to either, which read the moved height).

Verify: A
Status: active
Source: owner (2026-10-25, via opus-planner): plausible relief in M8; ADR 0080 point 4, `openspec/changes/m8-relief/proposal.md` items 5 and 6, GEN-040

#### Scenario: The input is kept
- **WHEN** a 24-cell world runs 20 steps on its stationary uplift at `rho` 1 and, from the same heights, on a constant uplift of 1e-3 m/year
- **THEN** the median height change over land is under a tenth of the constant run's and under 20 m, one step moves every land cell that is not in a depression, under the height floor or draining to such a cell by at most 4 f32 ulps (coastal cells included), the uplift is never negative, `rho` 0 gives zero everywhere and `rho` 2 gives exactly twice the field, and in a world without sea the outlets and the cells in pits get 0

### Requirement: GEN-196 The stationary uplift is zero at sea and outlets and part of the run's identity
Sea cells, outlets and cells whose drop to the receiver is not positive SHALL get 0, the result SHALL be linear in `rho` (a factor of zero or more) and a pure function of its arguments in the fixed order of the run (CON-14). The coupled run of a world SHALL, when it erodes (`CoupledParams::erode`, off for M8, GEN-065), take this field with `rho` `UPLIFT_RHO` (1) in place of a constant uplift; `rho` and `UPLIFT_FIELD_VERSION` SHALL be part of the declared identity of the run's inputs (STRM-043).

Verify: A
Status: active
Source: GEN-063 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: Sea and determinism
- **WHEN** the field is made twice on a 12-cell world
- **THEN** both agree bit for bit and every sea cell is 0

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

### Requirement: GEN-199 A world's run has erosion off
A world's run SHALL have it off (`coupledworld::COUPLED_ERODE`) and SHALL not make the stationary uplift of GEN-063 then. With it on, the stream-power steps of GEN-040 SHALL run as they did.

Verify: A
Status: active
Source: GEN-065 (split out of its Detail block, BUILD-027, lead 2026-11-29)

#### Scenario: A world's run
- **WHEN** the parameters of a world's run are read
- **THEN** `erode` is off, so the run keeps the relief of its input and makes no stationary uplift

### Requirement: GEN-085 The horizon march walks a step table
`generators::horizon::bake_horizon` SHALL make the distance of every step of the march and its curvature drop `d^2 / (2 R)` once per bake and walk that table for every texel and azimuth. The table's values and the march's arithmetic SHALL be the ones of a march that adds its steps as it goes, so the bytes of a map are those of GEN-044 before this requirement.

Verify: A
Status: active
Source: opus-planner (2026-10-26, criterion 6), GEN-044, CON-14

#### Scenario: Equal to the long form
- **WHEN** a rough raster is baked at three ranges, two growths and three body radii
- **THEN** every byte equals that of a march that forms each distance and drop as it goes

### Requirement: GEN-086 The horizon march has an AVX2 kernel with the bytes of the scalar one
`generators::horizon` SHALL march four azimuths of a texel at once on a CPU with AVX2, chosen at run time, and SHALL give for every raster, block, parameter set and thread count the bytes of the scalar march (GEN-085), which every other machine and every remainder azimuth runs.

Verify: A
Status: active
Source: opus-planner (2026-10-27, owner: no deferred optimisation), GEN-044, GEN-085, CON-14

Detail: The kernel SHALL do the scalar march's IEEE operations on each lane in the same order, with no fused multiply-add, and SHALL treat a sample outside the raster as the scalar march does (the lane stops). Both kernels SHALL be tested against each other on CI wherever AVX2 is present, with azimuth counts of 16, 7, 4 and 1, with texels whose rays leave the raster, and with a raster of NaN heights.

#### Scenario: Both kernels
- **WHEN** a rough raster is baked on the scalar kernel and on the AVX2 kernel
- **THEN** every byte is equal, for texels near the raster edge as well

### Requirement: GEN-089 Local terrain descriptors
`planet_generators::descriptors` SHALL compute, on a height raster of cell size `h` with marked no-data cells (NaN), the slope in degrees (`atan` of the central-difference gradient) and the profile and contour curvature in 1/m from the Evans-Young quadric fit over the 3x3 window. Profile curvature is taken along the gradient and contour curvature across it, both positive where the surface curves upward (a bowl). The profile is 0 where the gradient is under 1e-6 and the contour is uncounted where it is under 1e-3 (it would only report noise). A cell whose window touches the edge or a no-data cell SHALL be uncounted. The computation SHALL use f64 and `libm` and give the same bytes at any thread count (CON-14).

Verify: A
Status: active
Source: SPIKE-57 (scorecard, descriptors survey CGF 44(2) 2025), SPIKE-55, CON-14

#### Scenario: Definition
- **WHEN** the window is `z1 z2 z3 / z4 z5 z6 / z7 z8 z9` (row `j - 1` first, `i` along x, `j` along y)
- **THEN** the gradient is `p = (z3+z6+z9-z1-z4-z7)/6h` and `q = (z7+z8+z9-z1-z2-z3)/6h`, the slope uses `(z6-z4)/2h` and `(z8-z2)/2h`, and with `r = (z1+z3+z4+z6+z7+z9-2(z2+z5+z8))/3h^2`, `t = (z1+z2+z3+z7+z8+z9-2(z4+z5+z6))/3h^2` and `s = (z9+z1-z3-z7)/4h^2` the profile curvature is `(p^2 r + 2pq s + q^2 t) / ((p^2+q^2)(1+p^2+q^2)^(3/2))` and the contour curvature `(q^2 r - 2pq s + p^2 t) / (p^2+q^2)^(3/2)`

#### Scenario: Plane and quadrics
- **WHEN** the kernels run on a plane rising 10 degrees east, and on `z = a (x^2 + y^2)` and `z = a x^2` sampled at `(x0, 0)`
- **THEN** the slope is 10 degrees at every counted cell within 1e-9, the profile curvature is `2a / (1 + 4 a^2 x0^2)^(3/2)` on both within 1 %, and the contour curvature is `1 / x0` on the paraboloid and 0 on the trough, also off the axis at `(x0, y0)` with `1/rho` and `rho^2 = x0^2 + y0^2` within 1e-9

#### Scenario: Flat ground
- **WHEN** the kernels run on a plane with 1e-4 m of noise at 30 m cells
- **THEN** every contour curvature is uncounted and the profile curvature stays bounded

#### Scenario: Threads
- **WHEN** the kernels run on the same raster with 1 and 8 threads
- **THEN** the outputs are byte-identical

### Requirement: GEN-090 Relief and position descriptors
The descriptors module SHALL compute the local relief (max minus min) over non-overlapping square blocks of a given side, and the topographic position index (TPI): the height minus the mean over the square window of side `2r+1` cells, from summed-area tables accumulated in f64 in row order. A window that touches the edge or a no-data cell SHALL be uncounted. The results SHALL be thread-count independent (CON-14).

Verify: A
Status: active
Source: SPIKE-57, SPIKE-55 (relief by blocks), CON-14

#### Scenario: Edges
- **WHEN** blocks and windows meet the raster edge or a no-data cell
- **THEN** blocks start at the origin and a partial block at the east or south edge is dropped, a block holding a no-data cell has relief NaN, and the TPI is counted only at data cells at least `r` from the edge whose window holds no no-data cell (a second summed-area table counts the data cells; both tables are built on one thread by row prefix sums)

#### Scenario: Step and wave
- **WHEN** a raster holds a 100 m step through one block and a long sine wave
- **THEN** that block's relief is 100 m and a flat block's is 0, the TPI is positive on the crests and negative in the troughs, and the summed-area mean equals the direct mean within 1e-9

### Requirement: GEN-091 Geomorphons
The descriptors module SHALL classify each counted cell into one of ten landform classes (flat, peak, ridge, shoulder, spur, slope, hollow, footslope, valley, pit) after Jasiewicz and Stepinski (2013): in 8 directions out to a lookup distance, the zenith and nadir angles against a flatness threshold give a ternary pattern, and the counts of lower and higher directions select the class by the table of the reference implementation. Defaults are a lookup distance of 1 km (33 cells at 30 m) and a threshold of 1 degree. A cell closer than the lookup distance to the edge, or whose lines hold a no-data cell, SHALL be uncounted. The results SHALL be thread-count independent (CON-14).

Verify: A
Status: active
Source: SPIKE-57, CON-14

#### Scenario: The pattern
- **WHEN** a direction has the highest elevation angle (zenith) and the lowest (nadir) over the lookup cells, diagonal steps being `h sqrt(2)` long
- **THEN** after the rule `compare_multi` of GRASS `r.geomorphon` (`pattern.c`, mode anglev2), the direction is level (0) when neither angle's size exceeds the threshold, higher (+) when only the zenith's does, lower (-) when only the nadir's does, and when both do the larger size wins and an exact tie is higher; a 0.7 degree plane at a 1 degree threshold is level in every direction

#### Scenario: The class table
- **WHEN** `m` directions are lower and `p` are higher (`m + p <= 8`, 45 pairs)
- **THEN** the class is the entry `forms[m][p]` of `determine_form` in GRASS `r.geomorphon` (`geom.c`), listed by `m` (`p` from 0): 0: FL FL FL FS FS VL VL VL PT; 1: FL FL FS FS FS VL VL VL; 2: FL SH SL SL HL HL VL; 3: SH SH SL SL SL HL; 4: SH SH SP SL SL; 5: RI RI SP SP; 6: RI RI RI; 7: RI RI; 8: PK (FL flat, PK peak, RI ridge, SH shoulder, SP spur, SL slope, HL hollow, FS footslope, VL valley, PT pit)

#### Scenario: Forms
- **WHEN** the classifier runs on a cone, an inverted cone, a V valley, a ridge and a tilted plane
- **THEN** the apex is a peak, the inverted apex a pit, the valley axis a valley, the ridge axis a ridge, and the plane slope (flat below the threshold)

### Requirement: GEN-092 Drainage descriptors
The descriptors module SHALL fill depressions by a priority flood with an epsilon of 1e-3 m, ties broken by cell index. It SHALL then route D8 (steepest descent, ties by direction order), accumulate the drainage area in topological order, and give the drainage density: the length of the channel cells (area at least a threshold, default 1e5 m2) over the counted area, in km per km2. The results SHALL be thread-count independent (CON-14).

Verify: A
Status: active
Source: SPIKE-57, SPIKE-40 (drainage density target), SPIKE-47, CON-14

#### Scenario: Definition
- **WHEN** a raster is filled and routed
- **THEN** a filled cell is `max(z, filled parent + 1e-3)`, the raster edge and the cells next to a no-data cell are the outlets, D8 compares the fall over `h` or `h sqrt(2)` on the filled surface and keeps the first of equal falls in the order N, NE, E, SE, S, SW, W, NW (`j` grows southward), a cell with no lower neighbour has no receiver, the area (own cell included) accumulates in reverse flood order on one thread (topological, as a receiver is strictly lower), a channel cell adds `h` (`h sqrt(2)` for a diagonal receiver) to the length, an outlet adds none, and the counted area is that of all data cells

#### Scenario: A tilted V valley with a pit
- **WHEN** the drainage runs on a tilted V valley holding one pit
- **THEN** the pit is filled, the area grows downstream along the axis by one cell row each step, and the density equals the analytic channel length over the area within 1 %

### Requirement: GEN-108 The descent site of a world
A world definition MAY name the viewer's descent site, `[world] site = [latitude, longitude]` in degrees (finite; latitude within 90, longitude within 180), written canonically and otherwise refused naming `world.site`. The site SHALL enter no hash. The viewer SHALL open the descent over the first of: the `--site` option; the definition's site; 20 N 30 E where the field there is land; the land 1 km inland of the first shore `find_coast` finds from 20 N 30 E; 20 N 30 E.

Verify: A
Status: active
Source: Owner test 2026-11-03 (the default site is sea on m9r2), inbox #52, #53

#### Scenario: The definition's site
- **WHEN** a definition with `world.site` is parsed, written and parsed again, and hashed with and without the site
- **THEN** the site round-trips exactly, the text is canonical, and the hash and base hash are equal

#### Scenario: A bad site
- **WHEN** `world.site` has one or three numbers, a string, a latitude beyond 90 or a longitude beyond 180 degrees, or a NaN
- **THEN** loading is refused, naming `world.site`

#### Scenario: The order of the sources
- **WHEN** the descent site is asked with `--site`, with a definition site, and with neither on worlds where 20 N 30 E is sea
- **THEN** the option wins, then the definition's, and otherwise the result is land (the field above the sea level there) and the same on a second call

### Requirement: GEN-109 The crease band
`with_crease_band(CreaseBand)` MAY drop a field's crease octaves above the erosion layer's grid (ADR 0098):
- it works with or without the relief channels; without the call the field is today's, bit for bit;
- octaves of at most `near` cells (2) keep weight 1, `far` (4) or more drop to 0, smoothstep in log-cell between;
- above sea level it blends over `blend_m` (200 m), keeping creases unchanged below;
- in a world with relief recipes (GEN-230) the crease detail is weighted by `1 - f` (1 at/under sea, 0 from 2.5 m over it); worlds without recipes keep it everywhere.

Verify: A
Status: active
Source: ADR 0098 (owner, 2026-11-03), ADR 0088 points 2 and 5, GEN-099; the channels optional: planner 2026-11-04 (the layer sits on the lattice read at `k` 1); ADR 0144 point 1 (accepted, owner 2026-12-17: land replaced by the local relief where a world has recipes), GEN-230

Detail: - without relief channels `k` is 1 and `m` is not read; the bounds take the weighted octaves, and where a cap reaches the blend the extremes at the corners of the intervals of the share, the plain and the banded detail (a convex blend, for every cap, GEN-203);
- the band enters the keys and the implementation id, not the field version;
- the crease share `1 - f` multiplies the pinned detail (after GEN-187's pin), so the crease term is 0 at every layer cell centre more than two cells from a cube edge for any share; the bounds take the share's interval over the cap as they take the blend's (GEN-203).

#### Scenario: Off
- **WHEN** the field has the relief channels on or off and the call is not made, or the band keeps every octave, or its sea level is above every ground
- **THEN** every height equals today's field's to the bit, with and without the C1 base

#### Scenario: The weights
- **WHEN** the weight is read at 2 cells, 4 cells, their geometric mean and everything between and beyond
- **THEN** it is 1, 0 and 0.5, non-increasing, and the octaves of the Earth keep octaves 7 to 11, drop octaves 0 to 5 and weigh octave 6 below 0.02

#### Scenario: The sea floor, the land and the shore
- **WHEN** heights are read where the base is below the band's sea level, and along a line across a shore with a blend of 200 m and of 0
- **THEN** the first equal today's field's to the bit, most of the land's differ, and the largest step per half metre across the shore is a third of the hard step's or less, and under 3 m

#### Scenario: Bounds
- **WHEN** random caps, caps on cube edges and caps that reach the blend are bounded, and nested caps are compared
- **THEN** every height, also rounded to f32, lies within its bounds, the width of a cap on land of a world without recipes is no more than today's, and an inner cap's bounds lie within the outer cap's, on both bases

#### Scenario: Keys
- **WHEN** the band's cell, cells, sea level or blend change, or it is switched on with and without the relief channels, and the relief channels are asked for after the band
- **THEN** the inputs hash and the implementation id differ (`+band` without the channels), the late call is refused, and a batch and every thread count give the single reads' bits

#### Scenario: The crease share in a world with recipes
- **WHEN** a world with recipes is read where `B + L` is under the sea, inside the 2.5 m split and above it
- **THEN** the crease detail is today's under the sea, scaled by `1 - f` inside the split and 0 above it

### Requirement: GEN-119 The driver block from the baked channels
A field MAY give the tile builder baked channels at the 81 texels of a driver block (`HeightField::driver_channels`). The builder SHALL then write, at each texel that has them, the deposited depth as the soil code and the moisture as the moisture code; the insolation and a texel without a channel stay neutral. A field without channels gives the neutral block; every wrapper SHALL forward them. A field that reads channels SHALL fold `DRIVER_MAP_VERSION` and the channels' identity into its climate version word.

Verify: A, C
Status: active
Source: planner inbox #65 (2026-11-05), ground-channels-2b decision 1, STRM-075, GEN-074, ADR 0076 (proposed, for M10), ADR 0086; note (S-Erosion-8 E3): the legacy `LayerChannels` is retired; lead 2026-12-07 (S-GroundTex-1 E5): the reader of the kind 21 channels (STRM-075) gives the stored moisture, as ADR 0135's consequences name for GEN-119
Detail:
- the moisture code is the stored moisture where the source gives one (`ChannelSample::moisture`, the annual runoff over 3,000 mm, GEN-208), else the drainage area as a linear ramp of its log2 in cells (0 at 0 and 1 at 10); a sample with a moisture and an area takes the moisture;
- `DRIVER_MAP_VERSION` is 2 (the mapping changed: a stored moisture overrides the ramp; the pinned channel word changes with it);
- the mesh keys of a field with channels differ from those without and between channel identities; no other field's key changes, and no mesh version bump (GEN-018).

#### Scenario: Channels in the block
- **WHEN** compact tiles are built over a field that gives channels, over the same field without them, and over fields wrapping one, and the driver views of the tiles are drawn with the default look
- **THEN** each texel holds the soil and moisture codes of its channels with the insolation of the neutral block, the field without them has the neutral block and its old keys, the keys with channels differ from those without and between channel identities, every wrapper forwards both, the soil and moisture views show the channels, and the lit picture is the one it was

#### Scenario: A stored moisture
- **WHEN** a sample holds a moisture and an area
- **THEN** the moisture code is the code of the stored moisture, and a sample with an area alone keeps the ramp's code

### Requirement: GEN-116 The lithology field
An analytic lithology field SHALL give, at a direction and a height, the erodibility K a carve reads, a caprock flag and a soluble flag: CPU-canonical (`libm`, integer hashing), never stored, the same bits for any thread count, keyed by `LITHOLOGY_VERSION`. Its hardness SHALL be SPIKE-81's formula of the class source's plate-history terms, read from a lattice of the class lattice's geometry, plus noise. Its strata SHALL be bands 30 to 170 m thick with a hardness offset from the province's, tilted and folded by a smooth offset of the height; K SHALL be continuous in the height, a band above hardness 0.92 a caprock, and a carbonate band soluble where the province allows.

Verify: A
Status: active
Source: ADR 0102, SPIKE-102 F1, SPIKE-81

#### Scenario: The field
- **WHEN** the field is built on 1 and 8 threads and read at random points and heights, its hardness is compared with SPIKE-81's formula, a column is scanned over 1.5 km in steps of a quarter metre, and the lattice is read at its nodes and across a face edge
- **THEN** the bytes agree for any thread count and differ with the seed, H and K stay in their ranges, the bands are 30 to 170 m thick, K steps by under 0.11 between samples a quarter metre apart, the stack's offset varies over the planet, the caprock flag follows the hardness, and the lattice reads the class source's terms within one code

### Requirement: GEN-122 The lithology preview
`generate --lithology-preview DIR [--seed N | --world F] [--km N]` SHALL write, with no GPU, equirectangular maps of the hardness, of K at the surface (caprock black) and 200 m below it, and of the soluble flag, a vertical cross-section through a mountain belt into a basin (K, caprock, the surface on top), and `lithology.txt` with the shares, the section's place and the band thickness against the share of the drop to the receiver that a pass-1 step removes. The text and the run's line SHALL say the images show the lithology field, an input, not terrain; the bytes SHALL not depend on the thread count.

Verify: A
Status: active
Source: ADR 0102 point 4, SPIKE-102 F1

#### Scenario: The preview
- **WHEN** the preview is made on 1 and 4 threads, written to a folder, and the option is combined with another generate command, a definition named twice, and `--km` alone or out of range
- **THEN** the images and the text agree for any thread count, the six files exist, the text carries the label, the shares and the band thickness, and each refusal names the option

### Requirement: GEN-123 The uplift field
An analytic uplift field SHALL give, at a direction, the uplift of a carve step in units of `k_dt` (the ratio `U / K` at K 1): CPU-canonical (`libm`, integer hashing), never stored, the same bits for any thread count, keyed by `UPLIFT_VERSION`. It SHALL be the largest of 24 (1 - craton) + 2 craton, 70 core, 32 back-arc and 28 rift (start values), times 1 + 0.2 noise (frequency 3), so that belts and arc coasts are highest, the back-arc medium and the cratons about 0. The terms SHALL come from the province lattice of GEN-116, which carries the class source's back-arc term as a seventh. A consumer SHALL fold `UPLIFT_VERSION` into its keys.

Verify: A
Status: active
Source: owner 2026-11-05, ADR 0103, ADR 0102, GEN-116

#### Scenario: The field
- **WHEN** the field is built on 1 and 8 threads and read at random points, at the province terms of a belt, a back-arc, a craton and a flat, and across a face edge
- **THEN** the bytes agree for any thread count and differ with the seed, the value is highest in a belt and lowest on a craton, the back-arc lies between, it is continuous across a face edge and finite and not negative everywhere

### Requirement: GEN-125 The uplift preview
`generate --uplift-preview DIR [--seed N | --world F] [--km N]` SHALL write, with no GPU, equirectangular maps of the uplift and of the uplift over the lithology's K at the surface, a section through a belt over a back-arc to a craton (the uplift and the base elevation), and `uplift.txt` with the land mean and quantiles, and the shares and mean U by term. It SHALL take the options and refusals of GEN-122. The text and the run's line SHALL say the images show the uplift field, an input, not terrain; the bytes SHALL not depend on the thread count.

Verify: A
Status: active
Source: owner 2026-11-05 (planner inbox #72), GEN-122, GEN-123

#### Scenario: The preview
- **WHEN** the preview is made on 1 and 4 threads, written to a folder, and the option is combined with another generate command, a definition named twice, and `--km` alone or out of range
- **THEN** the images and the text agree for any thread count, the four files exist, the text carries the label, the mean and the shares, and each refusal names the option

### Requirement: GEN-126 The channel block of a compact tile
A compact tile SHALL carry a channel block of 81 words after its driver block, one word per texel of the 9 x 9 grid: bits 0-7 the fill depth code (GEN-213), bits 8-15 the erosion depth code, every other bit zero; a code is `round(255 sqrt(depth / 64 m))` and the neutral word 0. A field that reads baked channels SHALL give both depths per texel and the builder write them; a texel without a depth or with a failed read SHALL be 0, and a slot read back with a reserved bit set SHALL be refused. `CHANNEL_BLOCK_VERSION` and the depth scale SHALL enter the channel identity of a field's climate version word (GEN-119).

Verify: A, C
Status: active
Source: planner inbox #67 (owner, 2026-11-05, ADR 0101, STRM-076 (retired)), GEN-119, GEN-120 (retired), GEN-213; lead 2026-12-08 (S-GroundTex-2 E4), STRM-090
Detail:
- at levels 10 and coarser (`BOX_MAX_LEVEL`) each texel of the two depths, and of the soil code that holds the deposit (GEN-119), is the mean of the plane's values over the texel's footprint (the tile's edge over 8), taken at 8 x 8 points, the centres of an equal split of the footprint (`BOX_POINTS`); at finer levels the texel is the plane's value at its lattice point;
- the mean is of the present values in a fixed order; a texel with none has none; a footprint that leaves the face (a texel on a face edge) is its lattice point alone, so two faces share the border texel;
- `CHANNEL_BLOCK_VERSION` is 2, and `BOX_MAX_LEVEL` and `BOX_POINTS` enter the channel identity with it (ADR 0108: `BOX_MAX_LEVEL` 10 is the parent of the coarsest atlas level on the alpine commit, 82.4 m cells and 98,304 cells a face edge, source SPIKE-156 section 11);
- the node of the coarsest atlas level carries its parent's block texels (STRM-090), so it ends its morph band on what the parent shows, within the half step of the atlas code.

#### Scenario: The channel block
- **WHEN** a compact tile is built over a field that gives fill and erosion depths, over a field without channels, over fields wrapping one, with a failed read at a texel, and its slot is rebuilt from its bytes
- **THEN** each texel holds the square-root codes of its depths with every other bit zero, the field without channels has the zero block, every wrapper forwards the depths, a texel without a depth is 0, the slot round-trips and a set reserved bit is refused, and the keys with channels differ from those without

#### Scenario: The shader reads the block
- **WHEN** a tile holds a uniform channel block and the fill and erosion views are drawn, and a tile holds the neutral block
- **THEN** each view is the CPU mirror's false colour of the decoded depth within 0.003, and the neutral block shows 0 m

### Requirement: GEN-117 The orographic climate
A relief-aware climate SHALL give, at a direction, a wind vector for two seasons, the annual precipitation (the two seasons' rain summed, read per point), the aridity `P / PET` (`PET = 300 + 45 T`, at least 150 mm) and a seasonality value in `[0, 1]`. It SHALL be built from the base elevation alone, never from a class weight, by a fixed number of order-independent iterations (f64 forcing, f32 lattices), the same bits for any thread count, never stored, and keyed by `OROGRAPHY_VERSION` and its lattice size. Precipitation SHALL be higher on a windward flank than on its lee. A class-source world's precipitation channel SHALL be this value clamped to 0 to 4,500 mm, with `GLOBAL_VERSION` bumped.

Verify: A
Status: active
Source: owner 2026-11-05, ADR 0104, SPIKE-102 F2 and F3; the heat of the land: owner 2026-12-28, 2026-12-29
Detail:
- The monsoon term blows towards the land in the summer hemisphere and away from it in winter. Two land fields give its direction and strength (`MonsoonLand`); a product uses `MONSOON_LAND`, today `Lattice`. Changing it raises `OROGRAPHY_VERSION` and `GLOBAL_VERSION`; it also sets the foot of the mountain belts (GEN-094).

| | `Lattice` | `Heat` |
|---|---|---|
| Source | share of land: 17 points within 1,000 km of each node, 64 cells a face edge | heat: share of land of a cell (4 points) times `1 + height / 6,000 m`, at most 2.5 |
| Averaged | once | at 6 scales: radius `R` 100 km to 3,200 km by octaves, five cells of its own samples each (512 to 16 a face edge, joined two by two), weight `(1 - (c / R)^2)^3` of the chord `c` |
| Gradient | differences of the bilinear read 510 km to each side | the weight's own derivative, summed with the share `s^2 exp(-s^2 / (2 L^2))`, `s^2 = R^2 / 10`, `L` 600 km |
| Strength | linear, capped at 3 per radian | linear, 1 at a straight low coast |
| Zonal bands | distance `abs(x)` from the thermal equator | `x tanh(x / 4 degrees)`, without the kink at 0 |

- A limit of `Lattice`: its gradient has a kink at every line of its lattice, so the convergence of the wind jumps there: rain in blocks with straight edges.
- The numbers of `Heat` are named constants of `generators::orography` with Earth as the default, as the climate's others; they become parameters with those (ADR 0108).
- `Heat` SHALL show no trace of its lattice: around a round continent the divergence of the monsoon term stays within 20 % of the largest mean on a circle. Its convergence SHALL fall from 150 km to 1,200 km inland.
- A climate lattice coarser than 512 cells (tests) leaves out the scales with finer samples than its own.

#### Scenario: Windward and lee
- **WHEN** the field is built on 1 and 8 threads over a synthetic ridge across the wind and over the class source, and read across a face edge
- **THEN** the bytes agree for any thread count, the windward flank is wetter than the lee by a ratio above 1.5 on the ridge, more iterations change the annual precipitation by under 2 %, an interior far from the sea is drier than a coast at the same latitude, seasonality stays in `[0, 1]`, the aridity equals `P / PET`, and the value is continuous across a face edge

#### Scenario: The heat of the land
- **WHEN** the monsoon term of `Heat` is taken around a round continent of 2,500 km radius at a face's middle, off its axes and at a corner of the cube, and the climate of the ridge is built with it on 1 and 4 threads
- **THEN** its divergence on circles 1,800 to 3,200 km from the middle departs from the circle's mean by under 20 % of the largest mean (`Lattice`: by over 100 %), the convergence falls with every 150 km inland, land at 0, 6,000 and 12,000 m has the heat 1, 2 and 2.5, the bits agree for any thread count, the windward flank and the coast stay wetter, the monsoon blows onshore in summer and offshore in winter, and the rain is continuous across a face edge

### Requirement: GEN-130 The orographic climate preview
`generate --climate-preview DIR [--seed N | --world F] [--km N] [--fine-lattice N]` SHALL write, with no GPU, equirectangular maps of the annual precipitation with the annual wind alone and with two seasons, their difference, the aridity, the seasonality and the wind of both seasons with arrows, the material colour at four regions, and `orography.txt` with the land mean and quantiles of the precipitation, the land share by aridity class and by latitude band, and the windward over lee precipitation ratios across mountain belts (also on a lattice of `--fine-lattice` cells a face edge). The text and the run's line SHALL say the images show the climate, an input, not terrain; the bytes SHALL not depend on the thread count.

Verify: A
Status: active
Source: owner 2026-11-05, ADR 0104 point 5, planner inbox #75, GEN-117

#### Scenario: The preview
- **WHEN** the preview is made on 1 and 4 threads, written to a folder, and the option is combined with another generate command, a definition named twice, `--fine-lattice` alone or out of range
- **THEN** the images and the text agree for any thread count, the nine files exist, the text carries the label, the shares, the latitude bands and the ratios, and each refusal names the option

### Requirement: GEN-128 Arid class rules
The default class source SHALL give the badlands class a weight where the rock is soft, the climate semi-arid, the height moderate and the relief broken, and the sand-sea class a weight where the climate is arid, the height low and the sand supply high, from the aridity of GEN-117 and the hardness of GEN-116, by smooth ramps with every threshold a named field of a parameter set whose default is the Earth preset. The weights SHALL be capped, blended over the base class weights at read time, and read by the base elevation and the carve factor; the climate SHALL NOT read them. Keys SHALL fold `ARID_RULES_VERSION` and the climate's identity.

Verify: A
Status: active
Source: owner 2026-11-05, ADR 0104 point 4, planner inbox #73, #74, GEN-116, GEN-117

#### Scenario: The rules
- **WHEN** the weights are read on soft semi-arid broken ground, on arid low supplied ground, where each condition fails alone, and across a sweep of the aridity and the height
- **THEN** badlands is the product of the soft, semi-arid, moderate-height and broken-relief ramps and has weight only where all four hold; sand sea is the product of the arid, low and sand-supply ramps and has weight only where all three hold; each is capped at 0.8 and both together at 0.85 (scaled down together beyond it); the blend rescales the other classes in proportion, replaces any arid share of the base, and sums to 1; a weight moves by under 0.08 and the blended `k` by under 0.25 per 0.01 of aridity or 10 m

#### Scenario: Parameters and keys
- **WHEN** a parameter set other than the Earth preset is given, and the rules' version, the climate's version or its lattice size change
- **THEN** the weights follow the parameters with no other literal in the kernels, and the layer identity of a bake changes with each of the three

#### Scenario: The preview
- **WHEN** `generate --arid-preview DIR [--seed N | --world F] [--km N]` is run, and combined with another generate command or a definition named twice
- **THEN** it writes the class map before and with the rules, the two weights and `arid.txt` (the land share of every class against Earth's, the step of the blended `k` before and after, the class weights at the terrain scorecard's arid sites), labelled as an input, not terrain, and each refusal names the option

### Requirement: GEN-118 Shelf profile
The default class source SHALL give the ocean floor a continental shelf from the points of the field's coast (GEN-136): from every point the floor falls linearly to the shelf break, then down the continental slope to the deep floor, over widths that blend smoothly by the margin activity there and follow the land around it. The floor SHALL be the shallowest of these profiles and keep a minimum of water. Ground below sea level that no ocean reaches SHALL get a dry floor instead, above the lowest dry land of the body. Land SHALL be unchanged. Every depth, width and ramp SHALL be a validated field of `ShelfProfile`, by default the Earth preset below (ADR 0108); both versions change.

Verify: A
Status: active
Source: owner 2026-11-05 (planner inbox #83), SPIKE-102, ADR 0107, ADR 0108, planner inbox #84; the shelf by island size: owner 2026-12-30, its seams: owner 2026-12-31, ADR 0118; the dry floor: owner 2026-12-31, ADR 0041

Detail:
- Two sea floors (`SeaFloor`); a product uses `SEA_FLOOR`, `Points` since class source version 12. Changing it raises `CLASS_SOURCE_VERSION` and `GLOBAL_VERSION`.
- `Lattice`: one profile at the distance to the coast from the lattice (GEN-136), with a width by the margin alone; the floor fades in from the coast.
- `Points`: every coast point (GEN-136) carries its own profile, and the floor is the shallowest of them at the direction. No distance is stored on a lattice.
- `Points`, width: with `s` twice the share of land around the point (weight `(1 - (r / 150 km)^2)^2`; 1 at a long straight coast, near 0 at a small island), the shelf width is the margin's width times `sqrt(min(s, 1)) (1 + 0.4 max(s - 1, 0))`, at least 0.5 km, and the slope width the preset's times `0.35 + 0.65 sqrt(min(s, 1))`.
- `Points`, variation: the distance `x` km to a point counts as `x / f`. `f` is `sqrt(0.0038 u^(3/4) / depth)`, `depth` the sea's depth in the continent value and `u = sqrt(e^2 + 0.25)`, `e` the distance in km scaled to Earth's radius; it levels off towards 0.5 and 1.6 without a corner. Ground that nearly surfaces widens a shelf, deep ground narrows it.
- `Points`, basins: the floor beyond the slopes, and the end of every slope, is `1,500 + (abyssal - 1,500) smoothstep(0.02, 0.2, depth)` m deep: shallower between islands, the abyss in the open sea.
- `Points`, shoals: the floor does not lie under that depth times `smoothstep(0, 0.04, depth)`. This replaces the coast ramp; the minimum of water stays.
- `Points`, enclosed ground: a connected area below sea level under the ocean's least area (ADR 0041 point 2: 1 million km2 on Earth) lies dry. The areas are found on the samples of the coast points; no ground changes sides of the sea level. The least area is the body's (`body.<n>.sea.min_area_fraction`), and part of the store's key.
- `Points`, enclosed ground, known limit: the samples lie 2.4 km apart, the bake's vertices 0.6 km. A strait between the two can make an area dry here and ocean there, or the reverse. On seeds 1 and 14 no dry ground of the bake is missed, and 214 of 16 million reads are dry here only, none deeper than 173 m.
- `Points`, dry floor, after Earth's dry basins (Qattara, Turpan, Danakil, Lake Eyre): `least + (depth - least) x ramp x scarp x (1 - hills)`, `least` the least water of a sea at the place (5 m from a field depth of 0.01 on).
  - `depth`: per basin by the world's seed, evenly in the logarithm from 80 to 430 m, at most 3 m a km of the basin's width (the root of its area).
  - `ramp`: `1 - (1 - t)^2`, `t` the field's depth read off against the basin's low side, by 0.1 of its width and at most 50 km, over 0.7 of the basin's greatest field depth; at least 0.3 of the depth at the place, so that the ground falls where that read lies on land. One shore drops, the other rises slowly; the ground where `t` nears 1 is the pan.
  - on the ramp: rolling ground (wavelengths 70, 30, 13 and 6 km), and 5 benches where the ground is hard (places 110 km apart), from none in a basin 60 km wide to all of them at 160 km: in a smaller one their steps are narrower than the bake's lattice holds; hills in a part of the basins (90, 22 and 8 km).
  - no cut: with the Earth preset the ground of a basin is nowhere exactly level and has no edge. Two rules meet over a width (0.08 of `t`, 0.05 of the ramp); the rolling ground is `ramp x exp(rolling / (ramp + 0.15))`; a hill is `x^2 / (x^2 + 0.25^2)` of its noise above 0.42. An edge stored on the bake's lattice comes out as steps along the lattice.
  - `scarp`: `x^2 / (x^2 + h^2)`, `x` the field depth and `h` half of 0.012: 0 at the shore, towards 1 with the depth; times 0.35 to 1 by the same rule with `h` 0.015 at the place displaced by the coast's noise: bays and spurs.
  - an area too small for a sample: towards 20 m deep, half of it at a field depth of 0.01.
- `Points`, seams: a line where two shelves meet has no ruled course and no edge. The floor is read at a direction displaced by a noise (4 octaves from 48 km, each component at most 0.12 of the octave's wavelength, by the world's seed), as the mean of 12 reads of the formula within 4 km of it. Both fade to 0 at the coast by `depth / (depth + 0.01)`. The rounding stays under the finest wavelength of the continent value (31 km). No stored result is smoothed.

The Earth preset of `ShelfProfile`:

| Parameter | Earth default | Kind |
|---|---|---|
| break depth, abyssal depth | 130 m, 4,500 m | Earth state |
| active width, slope width | 30 km, 90 km | Earth state |
| passive width | 80 km | calibration (Earth's mean shelf width, about 80 km; tuned so that the share of the ocean under 200 m is of Earth's order on a coast longer than Earth's) |
| active within (distance), active convergence | 150 to 450 km, 0.05 to 0.35 | calibration |
| coast lattice cells, coast ramp (land depth) | 512, 0.01 | calibration |
| minimum water, its ramp | 5 m, 0.01 | calibration |
| land reach, least shelf, least slope share, bay widening (`Points`) | 150 km, 0.5 km, 0.35, 0.4 | calibration |
| typical depth at 1 km (`Points`) | 0.0038 | measured on the continent value of seeds 14 and 1 |
| variation, cone depth (`Points`) | 0.5 to 1.6, 0.04 | calibration |
| basin depth and its range (`Points`) | 1,500 m, 0.02 to 0.2 | calibration on ETOPO1: Bahamas, Bohol Sea, basins off California |
| dry floor: depth, least ocean | 80 to 430 m, 0.196 % of the sphere | Earth state (shore of the Dead Sea; ADR 0041) |
| dry floor: depth a km of width, shift, far side, pan, scarp, benches and their weight, rolling, hills | 3 m, 0.1 and at most 50 km, 0.3, 0.7, 0.012, 5 and 0.7, 1, 1 | calibration on GEBCO 2021: Qattara, Turpan, Danakil, Lake Eyre |
| dry floor: wavelengths of the rolling ground, the hills and the hard places | 70, 30, 13, 6 km; 90, 22, 8 km; 110 km | look |
| dry floor: ground too small for a sample, its ramp | 20 m, 0.02 | numerical |
| dry floor: widths of a basin between which the benches set in | 60 to 160 km | numerical |
| wandering, its share, rounding, their fade at the coast (`Points`) | 48 km, 0.12, 4 km, 0.01 | calibration |

#### Scenario: Profile
- **WHEN** the profile is read at 0 km, at the shelf width, at the foot of the slope and beyond, and along a walk of quarter-km steps
- **THEN** the floor is 0 at the coast, minus the break depth at the shelf width, minus the abyssal depth at the foot of the slope and beyond, never rises seaward, and has no step over 20 m in a quarter km

#### Scenario: Margin type
- **WHEN** the active weight is 0, 1 and between, far from any margin, and at a non-converging margin
- **THEN** the width is the passive value at 0 and the active value at 1 with a smooth blend and no switch, and a coast far from a margin or at a non-converging one is passive

#### Scenario: The field
- **WHEN** the field is sampled over the sphere
- **THEN** land is bit-identical to the field before the shelf (pinned points), the sea is between the abyssal depth and 0, the share of the ocean shallower than 200 m is of Earth's order, the abyss is reached, and at every coast of the field the floor meets the land within 5 m

#### Scenario: Parameters
- **WHEN** a parameter set has a non-positive or non-finite depth or width, a break not above the abyssal plain, a ramp with equal or reversed edges, or cells that are not a power of two
- **THEN** construction refuses it, and so it does for the `Points` parameters: a length, share or depth that is not positive and finite (the wandering share and the rounding may be 0: no wandering, no rounding), a slope share over 1, a negative bay widening, a variation whose limits do not lie on both sides of 1, a basin above the shelf break or under the abyssal plain, a basin range without two ordered edges, a wandering share under 0 or over 0.2, a negative rounding, or for the dry floor a length, depth, wavelength or number of benches that is not positive and finite, ground too small for a sample or a least water deeper than the deepest basin, a shallowest basin deeper than the deepest, bench widths that are not two ordered ones from 0 on, a share outside 0 to 1, or a rolling over 2

#### Scenario: The preview
- **WHEN** `generate --shelf-preview DIR [--seed N | --world F] [--km N]` is run, and combined with another generate command or with `--world` and `--seed`
- **THEN** it writes the bathymetry map, a passive and an active coast region at 2 km and 10 km and `shelf.txt` (the shelf share of the ocean, and by margin type the distance from the coast of the field to the shelf break p10, p50 and p90 and to the foot of the slope p50, against Earth's), and refuses the combinations, naming them

#### Scenario: Island size
- **WHEN** the floor of `Points` is read off the beach of a lone round island of 4, 10, 30 and 400 km radius
- **THEN** the shelf break lies farther out by a factor above 1.5 from each size to the next, under 10 km at 4 km, under 25 km at 10 km, and between 60 and 110 km at 400 km

#### Scenario: Margin and variation
- **WHEN** the shelf of an island of 60 km radius is read with `Points`, without wandering and rounding, at an active margin, over a shoal of 0.6 and over ground of 1.8 times the usual depth
- **THEN** the active shelf has the ratio of the active to the passive width, the shoal widens the shelf by over 20 % and the deep ground narrows it by over 20 %

#### Scenario: Bays, basins and other radii
- **WHEN** without wandering and rounding the shelf of a round sea of 120 km radius is read with and without the bay widening, the floor without a coast over the field's depth, and an island of 30 km radius on a planet of 3,000 km radius
- **THEN** the widening makes the shelf wider by 4 to 40 %, the floor falls from about 1,500 m to the abyss with the field and never rises, and the island's shelf is within 8 % of its width on Earth's radius

#### Scenario: Enclosed ground
- **WHEN** a sea of 500 km radius lies in a planet of land, with Earth's least ocean and with a smaller one, an area too small for a sample is read, a basin covers a cube corner with and without a channel to the ocean, and a noise's areas are compared with the bake's ocean rule (GEN-022) on the same samples
- **THEN** the sea is one dry basin above -430 m everywhere, or an ocean of over 4,000 m; the small area is at most 20 m deep; the basin is one area and the channel makes it ocean; and no sample below sea level differs from the bake's rule

#### Scenario: Dry floor
- **WHEN** 20 round basins of 150 km radius are cut in 12 directions without noise, 40 with it, the dry ground of the default source is read at pairs of places 9 m apart, and its bend over 120 m on the lines of the samples the basins are found on and half a cell beside them
- **THEN** along the low side the way from one shore to half the depth is over twice that from the other; the basins' depths range from under 130 to over 300 m; 32 to 72 % of the ground, as on Earth, is deeper than half the depth; the shore stays at 0; nothing reaches -430 m or rises above 0; no pair differs by 5 m; no km of the cuts is level, and no slope changes by 0.0003 within 1 m; the bend, counted up to 0.2 m a place, on the lines is 0.8 to 1.25 times that beside them; and in a basin wide enough to hold its axis the floor has no step there

#### Scenario: Seams
- **WHEN** the slopes of two islands meet, with and without the wandering and the rounding
- **THEN** the change of slope over 1 km across the line is under 0.4 of the unrounded one, the line's positions across its straight course spread over more than 1.5 km within 40 km, and another seed moves it by over 0.5 km somewhere

#### Scenario: The switch
- **WHEN** a source with `Points` is compared with the default source over the sphere
- **THEN** the default is `Points`, land is bit-identical, the sea is between the abyssal depth and 0, the share of the ocean shallower than 200 m is of Earth's order, the floor has no jump, and it meets the land within 5 m at a coast

### Requirement: GEN-134 Ice history
The glacial-maximum equilibrium line altitude SHALL be a field over the orographic climate: the sea-level temperature of the climate minus the cooling of the glacial maximum, less the temperature an equilibrium line needs at the rain there, over the climate's lapse rate. The needed temperature SHALL rise log-linearly with the rain, held to a range. Ground above the line SHALL carry ice by a smooth cover from the line to a ramp above it, and the sea none; where the line lies under the ground everywhere, the land is a continental sheet. Every value SHALL be a validated field of `IceParams` with Earth's values as default (ADR 0108); the field SHALL be deterministic and never stored.

Verify: A
Status: active
Source: owner 2026-11-05, ADR 0106 point 1, ADR 0108, planner inbox #76, #86, GEN-117

The Earth preset of `IceParams`:

| Parameter | Earth default | Kind |
|---|---|---|
| cooling | 6 C | Earth state |
| dry needed temperature, its rain | -10 C, 300 mm | Earth state |
| rise per decade of rain, range | 10 C, -12 to 2 C | calibration |
| cover ramp, land ramp | 200 m, 50 m | calibration |

#### Scenario: The line
- **WHEN** the needed temperature and the line are read over rain, sea-level temperature and lapse rate
- **THEN** the needed temperature is the dry value at the dry rain, near 0 C at 3,000 mm, monotone in the rain and held to its range; the line stands at the tropical sea-level temperature less the cooling over the lapse rate, lies under sea level where the sea level is cold, and falls with a colder sea level and with more rain

#### Scenario: The cover
- **WHEN** the cover is read below, at and above the line, at sea and over land under a line below sea level
- **THEN** it is 0 below the line and at sea, 1 from the ramp above the line over land, monotone and continuous between

#### Scenario: The field
- **WHEN** the field is read over a climate at 1 and 3 threads
- **THEN** the bits are the same, the cover is in `[0, 1]`, the line falls towards the poles, and the land under ice is of the glacial maximum's order

#### Scenario: Parameters
- **WHEN** a parameter is not finite, a rain or ramp is not positive, the cooling is negative or the range is reversed
- **THEN** construction refuses it

#### Scenario: The preview
- **WHEN** `generate --ice-preview DIR [--seed N | --world F] [--km N]` is run, and combined with another generate command or with `--world` and `--seed`
- **THEN** it writes the ice-extent map, the line map and `ice.txt` (the land share under ice against the glacial maximum of Earth, the line's quantiles, the mid-latitude highlands' share and the glaciated sites' cover), and refuses the combinations, naming them

### Requirement: GEN-136 Coast distance lattice
The class source SHALL find the coast of its own field as points: the sea-level crossings of the continent value between neighbouring samples. For `SeaFloor::Lattice` and the shelf preview it SHALL read the distance to the coast from a lattice over the cube faces: per node the signed distance to the nearest crossing on the lattice's cell edges (sea positive, land negative, at most a cap of the widest shelf plus the slope) and the margin activity there, by a bounded search; that read SHALL be bilinear and continuous across face edges. Both SHALL be built on the first read, with bytes that do not depend on the thread count. The distance SHALL not read the field's gradient.

Verify: A
Status: active
Source: planner inbox #84, #89, GEN-118, ADR 0107, ADR 0108

Detail:
- The samples: a cell of the lattice (GEN-118's cells) with a corner within 0.05 of sea level in the continent value, or with land and sea among its corners, is divided in quarters down to an eighth of its edge, its half and its quarter by the same rule within 0.025 and 0.0125, and every sign change on an edge between two samples is a coast point.
- An index over the lattice's cells lists the points that can decide the floor in a cell. It SHALL drop only points that never decide: a read has the bits of one over every point. It is built in blocks of 4 x 4 cells on their first read. It marks the cells no point reaches even from a displaced direction; there the floor is the open sea's.

#### Scenario: Exactness
- **WHEN** the field is a circular island and the lattice is read at points within the cap
- **THEN** the distance equals the arc to the island's edge within a quarter of a cell

#### Scenario: Sign, cap and no coast
- **WHEN** a point lies on land, in the sea, beyond the cap, or the world has no coast
- **THEN** the distance is negative, positive, the cap, or the cap with activity 0

#### Scenario: Continuity and threads
- **WHEN** the lattice is read at two directions 6 m apart across the sphere, and built on 1 and 5 threads
- **THEN** the read changes by under 0.01 and the bits are the same

#### Scenario: Parameters
- **WHEN** the cell count is not a power of two
- **THEN** construction refuses it

#### Scenario: Small islands
- **WHEN** an island of 4 km radius lies between the nodes of the lattice, and when a field nearly surfaces without a coast point
- **THEN** the floor of `Points` leaves the beach without a step over 60 m in 100 m and is shelf 2 km out, and without a point it meets sea level at depth 0 and leaves it gently

#### Scenario: The index of the points
- **WHEN** the floor of `Points` is read over islands of unlike size close together, and from a lone coast point beyond a cell's tip at every cube corner, through the index and over every point, over 200 points of random widths at a cube corner, an edge and elsewhere on four radii, a cell marked as open sea or just out of a point's reach is read with and without its mark, and a build on 1 and 5 threads is compared
- **THEN** the bits are the same, those of the mark to 1e-9 m

### Requirement: GEN-140 The band and crease noise can turn its lattice per octave
The noise of the hill band, the mountain band and the creases SHALL be switchable to a lattice turned by a fixed rotation per octave (axis and angle from `libm`, different for every octave), so no lattice plane of one octave is a plane of another or of the world axes.
- The switch SHALL be on by default (owner, 2026-11-19); off, every height SHALL be the axis lattice's. On, it SHALL change the bake inputs' identity words and the erosion field's climate word.
- The bounds of the turned noise SHALL be the bounds of the same cap in the turned frame and SHALL hold.

Verify: A
Status: active
Source: SPIKE-104 D-C, planner inbox #91 (owner, SPIKE-105 decision 1 = A conditional); the default on (owner, 2026-11-19, SPIKE-140)

#### Scenario: Planes
- **WHEN** the octaves of the untouched noise and of the turned noise are summed and their slope is measured across the world planes `x = k / f`
- **THEN** the untouched sum is flat across them and the turned sum is not

#### Scenario: Default and switch off
- **WHEN** a process starts
- **THEN** the switch is on and an identity word it folds is changed
- **WHEN** the switch is turned off
- **THEN** the identity words are unchanged and the turn is a rotation (lengths kept) that differs for every octave

### Requirement: GEN-157 The H0 re-route over an edit equals a fresh route of the edited heights
The edited heights SHALL be the base heights with the stamps added at the cell centres (`apply_stamps`), cells outside every item's reach keeping the base bits; the re-route SHALL be `GlobalGrid::route` on them with the sea as outlets, and SHALL equal bit for bit a route of the same heights made without the preview. The preview SHALL not depend on the thread count.

Verify: A
Status: active
Source: Architect order 2026-11-09 (inbox #95), A3 5.1 and 11.1, GEN-139

#### Scenario: Equality
- **WHEN** a height edit is previewed on a small planet and its heights are routed directly
- **THEN** the receivers, areas and outlets are equal, and cells outside the item's reach have the base's height bits

### Requirement: GEN-153 The memo caches of the edit path have a budget and eviction never changes a result
The memo caches of the edit path (`PartCache`, `RoundCache`) SHALL take an optional budget in bytes, a parameter with no machine count in the rule. Over it, after each round and at the end of a solve, a cache SHALL evict previous results (at the end only), tile floods and catchment rounds, each least recently used first (ties by key), and never data the running solve used; a count of what changed SHALL say when its previous result is gone. A solve after any eviction, an edit and its undo, and a replay SHALL equal the fresh build bit for bit (G-EQ). No budget SHALL evict nothing and `without_memory` SHALL keep nothing.

Verify: A
Status: active
Source: Owner 2026-11-09 (A3 6.6: cache eviction required), architect order inbox #99, GEN-143, GEN-146

#### Scenario: Eviction
- **WHEN** a four-round solve, an edit, its undo and replays run under budgets of a third of the unlimited size, of nothing and of one byte under it
- **THEN** every result equals the fresh build, the cache holds at most the budget after each solve, something was evicted, and an unlimited cache evicts nothing

### Requirement: GEN-161 The stage hooks only read
The stages of the new chain SHALL call the stage probe's `emit` at their boundaries with a closure that only borrows the stage's output: each round of the round solvers, and thermal, deposition and pit spreading of the sediment pass here; the landmass and H1 boundaries by the build that owns them, K7 after its own change. With no sink installed `emit` SHALL be one atomic load: the closure does not run and nothing is allocated. With a sink installed the hooks SHALL only read: the rounds and the sediment pass SHALL give the same output bits and reports with the probe on and off.

Verify: A
Status: active
Source: Architect order 2026-11-09 (inbox #100, owner decision: stage previews, briefing item 18), CON-14

#### Scenario: On and off
- **WHEN** the rounds and the sediment pass run on a compact landmass without a sink and with a sheet probe installed
- **THEN** every height bit, the round report and the sediment report are equal, and with the probe installed each stage has written its fields

### Requirement: GEN-163 The lake producer
The bake SHALL turn each kept basin of H1 into one lake record and SHALL produce the river segments without the channel cells under water, as a pure function of the hydrology and the surface in a fixed order (CON-14). A lake's bowl SHALL be the cells of its basin that are not water, listed by cell with the lake's index.

Verify: A
Status: planned
Source: Architect 2026-11-10, item 13 finding 2, briefing item 15; lead 2026-12-02 (S-Erosion-6 E5)
Detail:
- the record holds the level of the steady balance (A3 section 5.5), class, overflow flag, `q_in`, `q_out` and area at the level; a dry basin has its floor as level and no water surface
- the water of a lake is its basin's cells and the cells draining into them with `z` under the level; the bowl is the basin above the level, up to the spill rim (a bowl cell whose surface is under the level is wet, GEN-167)
- a basin nothing drains into (`q_in = 0`, a playa) has no water surface and no bowl; a ring cell is listed as ring only, so no cell is in two lists
- a segment under water ends before it and resumes at the first cell out, `Q_w` carrying `q_out` at an overflowing lake's spill

#### Scenario: Bowl with a river
- **WHEN** a bowl with a known sill and a channel through it is produced
- **THEN** the lake is full to the sill, no channel cell of any piece lies in the bowl, and a piece or a whole segment starts at the spill cell

#### Scenario: Gentle shore and endorheic lake
- **WHEN** a lake has a shelf 0.2 m under its level that H1 did not label, or an endorheic lake stands far below its sill
- **THEN** the river is not drawn over the shelf, and in the endorheic basin it is drawn down to the water's edge

#### Scenario: The bowl list
- **WHEN** a lake stands below its sill
- **THEN** every cell of its basin is water, ring or bowl, the bowl holds nothing outside the basin, and no water or ring cell is in it

### Requirement: GEN-165 One river width law
The width of a river SHALL be `w = a * Q_w^b` metres for a routed discharge `Q_w` in m3/s, one law for the burn-in and for the drawing, with `a` and `b` bake parameters in the key (standard `a = 7.2`, `b = 0.5`). K7's burn-in SHALL cut a trench of `max(1 cell, w)`: every cell whose centre lies within `w / 2` of the line, lowered to the line's level and never raised; a channel without discharges or narrower than a cell SHALL burn as the one-cell line, bit for bit.
- The width distribution of the channel cells of a region (p50, p95, maximum, the share wider than one cell) SHALL be reported.

Verify: A
Status: planned
Source: Architect 2026-11-10, item 15

#### Scenario: Trench widths
- **WHEN** a straight channel is burnt with `Q_w` of 100 m3/s into 10 m cells
- **THEN** the cells within 3.6 cells of the line are at the bed level, none farther is touched, and a smaller discharge burns a subset

#### Scenario: The width cap
- **WHEN** the law gives a width over 32 cells (`DISC_RADIUS_MAX` 16, GEN-168)
- **THEN** the burn-in and the drawing both use 32 cells, never the uncapped law (architect, 2026-11-11)

### Requirement: GEN-167 The lake water mask of a tile
The bake SHALL decide for each cell of a tile of L which lake's water it is, on `B + L`, as a pure function of the cell and its H1 parent (the zone rule) or of the cell set's stored surface (the bed, GEN-214), and store the runs and the lake's bowl in the record's water section. A cell is in one lake only; labels index the tile's lake list (255 at most, the bowl's lakes counted).

Verify: A
Status: planned
Source: Architect 2026-11-10, design section 13; lead 2026-12-02 (S-Erosion-6 E5), REND-065; lead 2026-12-04 (S-Erosion-7 E4), GEN-206; owner 2026-12-06 (S-Erosion-8 E4, option B), GEN-214
Detail:
- wet: the cell's H1 parent is a water cell, a ring cell (it drains into the lake) or a basin cell of the bowl of a lake, and its height is under the lake's level (GEN-206; a rule of the cell alone: before it a ring cell was wet only within 8 steps of the water and a bowl cell never); a bowl cell under the level is wet whether or not it connects to the water through cells under the level; or the cell is a cell of the lake's bed (GEN-214), which needs no zone: the water of a lake follows the surface where the zone ends
- bowl: every cell whose H1 parent is a water cell, a ring cell or a basin cell of the lake (the basin above the level, up to the spill rim), whatever the surface does there, and the lake's wet cells
- the dry shore: a cell within 8 cells (one H1 cell) of those whose height is at or above the lake's level (stored data: the water pass does not read the bowl since E5's follow-up, REND-065, GEN-204)
- a cell under the level beyond the label (a rim notch) is no bowl unless it is a cell of the lake's bed (GEN-214, wet) or lies in a pocket that the lake's bowl closes round (GEN-209)
- a cell whose H1 parent is a water, ring or basin cell keeps its own lake's label; the margin goes to the lowest id among the lakes within reach and is judged against that lake's level alone
- the bowl holds the wet cells with their label
- the window reaches 8 cells beyond the core for the bowl's shore, so tiles agree at their edges in any order on one stored surface (CON-14); the zone rule reads only the cell's H1 parent and its own height, the bowl's shore its H1 parent and its own height, the bed the stored surface of the cell set (GEN-214), and the bowl's pockets the stored surface of the tiles round the core (GEN-209)
- the section holds the lake list, the rows of the wet cells and, when the bowl is more than the water, the rows of the bowl; a tile with no lake cell has an empty section
- the zone rule does not make wet a zone cell the level stage left dry (a part of the lake's zone that drains, GEN-219), and a dropped lake has no zone: its cells are ordinary ground

#### Scenario: Bowl, valley and hollow
- **WHEN** a lake with a sill, a valley below the sill and another hollow under the level are masked
- **THEN** only the lake's own water, its ring, its bowl under the level and the bed that joins its water under the level are wet; a valley or a hollow under the level that does not join the water through cells under the level is dry

#### Scenario: The bowl under the level
- **WHEN** a lake's bowl has cells under its level and cells above it
- **THEN** the cells under it are wet and the cells above are dry ground in the bowl, in any tile partition of one stored surface

#### Scenario: The bowl
- **WHEN** a lake's water block, ring and basin cells above the level are masked
- **THEN** the bowl holds all three with the lake's label, the wet cells lie in it, a cell of another lake or of none is not in it, and the tiles of a partition of one stored surface give the whole grid's bowl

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

### Requirement: GEN-168 The burnt channel matches the width law
`burn_channels_wide` SHALL lower every cell of a channel's 8-connected line to the channel's level there, SHALL raise no cell, and SHALL burn a trench whose mean width across the line (burnt cells per cell of arc length, the line's ends left out) is within 0.5 cell of max(1, w) on a line off the cell rows and columns, within 0.71 cell on a diagonal or curved line, and within 1.05 cells on a line on a cell row or column; at every column across an axis-parallel line at least floor(max(1, w)) cells SHALL be burnt.

Verify: A
Status: active
Source: architect, 2026-11-11

#### Scenario: Lattice limit
- **WHEN** a symmetric burn is centred on a cell row
- **THEN** its cell count is odd, so an integer w can differ by one cell from w; the 1.05 adds 0.05 for the line's ends
- **AND** the carve that follows widens the valley around the burnt channel; that is not a burn defect

### Requirement: GEN-169 The channel profile is monotone
The burn SHALL target, at each cell of a channel's line, the lowest of its level and of the heights found within L line steps upstream along the channel tree (L the tile's halo in cells), lowering only. A final pass at the end of K7 SHALL lower every land cell of each line to the lowest height within L steps upstream, lowering path cells only, booking the removed volume as eroded and exported. Channels SHALL be listed upstream first, ties by segment id. K7 SHALL refuse a tile with channels whose halo is under the smallest carry, and a bake or reader a channel graph whose margin is too small; the pass-2 kernel version SHALL be bumped.

Verify: A
Status: active
Source: architect, 2026-11-11

#### Scenario: A hole under the profile
- **WHEN** a cell of the line already stands under its level
- **THEN** the cells downstream are lowered to at least that height, and none stands above the cell before it

#### Scenario: Details of the burn and the final pass
- **WHEN** the burn and the final pass run
- **THEN** a tributary is a channel whose last cell is this channel's first cell, and a channel inside one cell is nobody's tributary; the heights are those found before any burn, the disc of a wide river burns to the same target, and the final pass reads the surface as it finds it
- **AND** the removed volume is booked as eroded and exported, so G-SED closes; the final pass runs after incision, thermal, deposition and pit spreading, and the pass-2 kernel version bump is carried by the tile keys
- **AND** the final pass reports the largest lowering, the cells lowered by more than 1 m and the cells where the cutoff binds
- **AND** a trench is at most 32 cells wide (`DISC_RADIUS_MAX` 16) and, with a width law, the burn carries L - 16 steps so that the disc of a line cell in the halo does not break partition independence; the halo holds both, and K7 refuses a tile whose halo is under 16 + 8 cells, naming both numbers (architect, 2026-11-11)
- **AND** the stored channel graph carries its margin (H1 cells beyond a block) in its spec, its key and each block, equal to the H1 cells that hold the tile halo plus one; a bake refuses a graph whose margin is smaller than its tile halo needs, and a reader refuses a block whose margin is smaller than its commit's halo needs, each naming both numbers
- **AND** channels are listed upstream first by `channels_from_hydro` and by the feed

### Requirement: GEN-172 A window cut gives the breach no floor
When the caller marks the land outlets on the border of the grid as window cuts (`CarveParams::window_cut`), the breach SHALL NOT take their height as a base: a receiver chain that ends in such an outlet SHALL have no base, while a chain that ends in an interior land outlet (a basin's rim) keeps the base of GEN-162. A region bounded by the sea SHALL have no window-cut outlet, and a build without the flag SHALL be bit-identical to the build before this requirement. The catchment key SHALL hold the outlet kind, only when it is a window cut, and the layer key SHALL differ with the flag.

Verify: A
Status: active
Source: Architect, 2026-11-12 (SPIKE-107)

#### Scenario: Valley behind a window cut
- **WHEN** a bowl whose border cells are land outlets runs a round with the border as a window cut
- **THEN** the breach cuts the cells beside the border far below the border cells' height, and with the border as a basin rim it does not
- **AND** for a masked grid the border is the border of its rectangle; the caller sets the kind of an outlet (the flag), it is not inferred from heights

### Requirement: GEN-173 Flats are graded by distance to the pour points
The canonical flood SHALL grade a flat by the Euclidean distance to its lower rim, not by the chessboard count: the level is `base + epsilon d / sqrt 2`, `d` the distance in cells to the nearest rim cell, every cell kept above the neighbour it drains to. A graded level SHALL be at most the cell's chessboard level; where that bound binds, the cell keeps its chessboard parent as a lower neighbour. No cell SHALL stand above its chessboard count.

Verify: A
Status: active
Source: Architect, 2026-11-12 (SPIKE-108); the cap and its drain: lead, 2026-11-14 (K7 refusal on the L-eroded surface, spikes/erosion-at-l/results/k7-flat-refusal.md)

Detail: A flat whose Chebyshev diameter exceeds `halo - 1` cells, or that touches the border of the grid, keeps the chessboard grade. The grade SHALL be a function of the flat and its rim only, so the resident flood and the partitioned route give the same bits on any tiling.

#### Scenario: A square pit with one pour point
- **WHEN** a square pit drains through one outlet in its wall
- **THEN** the longest straight diagonal run of the receivers is under half that of the chessboard flood, and every cell has a lower neighbour

#### Scenario: A flat with a hump
- **WHEN** a flat holds a cell the fill lifted by less than its chessboard count, beside cells nearer the pour by count but farther from it by Euclidean distance, and a cell outside the flat drains into them
- **THEN** no graded cell stands above its chessboard level, every cell that is not an outlet has a lower neighbour, and the routing takes a receiver for every cell

#### Scenario: Details of the grade
- **WHEN** a flat is graded
- **THEN** the production profile's halo is 128 cells, so the bound is 127; a flat of exactly the bound across a tile corner gives the same bits resident and partitioned
- **AND** a flat is a connected set of cells the fill lifted with one pour level, and its lower rim is the cells next to it at or below that level
- **AND** the non-canonical flood and cube grids are unchanged
- **AND** no cell above a lower outlet beside it stands above one epsilon over it (GEN-159 and GEN-162 keep their intent; their exact values follow this grade)

### Requirement: GEN-176 K7 river beds stay on or above the sea level and the channel cells are fixed after the burn
K7 SHALL burn every land cell of a channel line to `max(bed, sea_level)`, after the 0.5 m code of the bed has rounded down. The channel cells of a window SHALL be fixed for every stage after the burn: the incising carve, thermal, the deposition sweep and pit spreading treat them as boundaries, and the material that would have entered them leaves the tile as counted, exported sediment. Only the final channel pass (GEN-169) MAY change a channel cell after the burn, downward. The reports SHALL count every cutoff bound, the burn's own included. A tile with no channel SHALL be bit-identical to the build before this requirement.

Verify: A
Status: active
Source: Architect, 2026-11-12 (G-PROFILE on production geometry: R1h tile (21, 2), 72 rises)

#### Scenario: A low coastal plain
- **WHEN** a channel crosses a plain from +20 m down to a sea outlet and its beds run to -10 m
- **THEN** no land cell of the line stands below the sea level and no cell is above its upstream neighbour

#### Scenario: Details of the fixed cells and the reports
- **WHEN** K7 runs after the burn
- **THEN** the channel cells of a window are the cells of its lines and the cells the burn lowered; the cells of a line's sea outlet are burnt to their bed
- **AND** the final channel pass is the only stage after the burn that changes a channel cell
- **THEN** the incising carve's breach does not lower a fixed cell and its sweeps do not move it; a fixed cell neither gives nor takes in thermal, the deposition sweep and pit spreading
- **AND** the material is counted as `thermal_exported_m3` and `deposit_exported_to_fixed_m3`, with `fixed_cells`, in the result and the MARK line; thermal's is a report only (the givers' loss is already the deposition sweep's eroded column), the sweep's own export to fixed cells is part of its ledger, so G-SED closes; a pit spreads from its free neighbours only, keeping the volume
- **AND** the final pass's `cutoff_binds` counts every path cell of the window, sub-sea cells included (on the cells' own heights), and the burn reports its own `burn_cutoff_binds` (the cells of the window whose floored target differs from the unbounded carry), both in the MARK line and the G-PROFILE ledger row with the distribution of what a cutoff costs, the bounded target minus the unbounded one in metres (p50, p99, max)
- **AND** G-PROFILE gates that no line step rises over 0.25 m and that no cutoff changes a height by more than 0.25 m; a cutoff above it comes to the architect with its tile and cell

### Requirement: GEN-166 The round surface is stored f32
When `CarveParams::round_f32` is set, the heights SHALL be narrowed to f32 (`f64::from(z as f32)`: round to nearest, ties to even) once at the end of every round and after the last round, and SHALL be read widened by every reader. The round SHALL compute in f64 and the breach is not narrowed separately; a height that does not fit an f32 SHALL be refused. The narrowing SHALL be idempotent, and every route to the round result SHALL give the same bits under the flag. The flag SHALL be part of every key that holds a round result; with it off every result and key SHALL be the bits of the build before this requirement.

Verify: A
Status: active
Source: A3 section 9, architect 2026-11-10 (D24 row 8)

#### Scenario: Round solver and carve under the flag
- **WHEN** a region is solved by the whole-region carve and by the round solver on 1, 3 and 8 threads with the flag set
- **THEN** every height is f32-representable and the results are bit-identical

#### Scenario: Details
- **WHEN** the flag is read
- **THEN** the layer key carries it by a byte and the catchment key by a bit, only when set
- **AND** the memoised solve refuses a run without the canonical flood, naming the reason, and pass 2 and K7 refuse the flag
- **AND** the flood's epsilon exceeds the f32 spacing at the largest height of the region (9.77e-4 m up to 16,384 m), above which carved epsilon chains collapse to equal heights

### Requirement: GEN-178 The plan stores the round surface f32 until the sediment pass
Under `round_f32` the resident plan SHALL hold the heights after the rounds as f32 (exact: the surface is f32-representable) and drop the f64 copy until the sediment pass, which SHALL read them widened. The flood, the weighted route, H1, the river pieces, the channel graph and the plan's drivers SHALL read heights through a trait with an f32 and an f64 form; every result and key SHALL be the bits of the plan on f64 heights. With f64 rounds the plan SHALL keep f64 heights. The saving SHALL be at least 200 MiB of the peak commit at k = 4, or the step is dropped.

Verify: A
Status: active
Source: Architect 2026-11-10 (GEN-166 row, the 200 MiB bar), inbox #125

#### Scenario: Same bits
- **WHEN** the plan runs with `round_f32` on a small compact cube
- **THEN** its H1 and sediment results equal the steps run by hand on f64 heights, and the allocation marks show the heights stored f32 after the rounds and widened before the sediment pass

### Requirement: GEN-189 The canonical river graph
The bake SHALL describe rivers as one canonical graph over two levels (`bake::river_graph`): nodes, reaches and basins, owned by domains, identified by hashes of their defining fields, serialised canonically, and checked by validators that report and never repair. The graph is data and checks only. The algorithms that build it (KS, KG, KV, KC) and the determinism, partition and edit tests of whole builds are later requirements; G0 checks them on the hand-built fixture graph (TEST-140).

Verify: A
Status: active
Source: Lead 2026-11-16, the river-graph plan's G0 contracts (agreed, owner 2026-11-16) sections 1 to 8 and their readings (lead, 2026-11-16), lead 2026-11-17 (the numerics review's signed-zero and residual-number items; a basin id holds its spill anchor; the L kept rule reads KS1 and a spill to the sea receives an `outlet_sea`; the numerics review's residual items), lead 2026-11-17 (a wanted fill per stage and a list of exceptions per reach; the divide buffer exempts the valley floor near graph lines; a marker id holds its reach, salted as the spikes lane's G1c); lead 2026-11-22 (a rise into a reach's down node excused by its budget_residual); lead 2026-11-23 (no orphan lake_inlet)
Detail:

| Item | Rule |
|---|---|
| Levels | H1 (814 m global cells: trunk reaches from 75 km2, H1 basins) and L (101.8 m global cells: trunk images, tributaries down to `A_crit`, L basins) |
| Domains | `landmass` (H1, every trunk reach at both levels, H1 basins and their L images) or `tile(face, ti, tj)` of K7's canonical grid (GEN-182); a region, window, store or halo is never a domain and never enters an id or a stored value |
| Node | `id`, `kind`, `level`, `anchor` (global cell id at its level), `parent` (the H1 node of an L trunk image), `owner`; a marker also has `on_reach` and `at_vertex`, and its anchor is that reach's vertex |
| Node kinds | `source`, `confluence`, `trib_junction` (marker), `exception` (marker), `tile_crossing`, `outlet_sea` (the first sea cell), `lake_inlet` (enters a basin), `lake_spill` |
| Reach | `id`, `level`, `up`, `down`, `vertices` (an 8-connected chain of global cell ids from `up`'s anchor to `down`'s, both included), `parent` (the H1 reach of an L trunk image), `owner`, per-vertex attributes, `exceptions` (a list of `(reason, value)`, empty for an ordinary reach, at most one per reason; reasons `rise_over_budget`, `unresolved_endpoint`, `budget_residual`, the last one's value the metres of the need not done); reported, never repaired |
| Trunk images | an L trunk node's anchor is the lowest L cell of `S0` within one H1 cell of its H1 anchor, ties by the global cell id (on `S0` only); an L `outlet_sea` image is the first sea cell of its L chain; `parent` the H1 node or reach; images are 1:1; an H1 basin has at most one L image, the L basin holding its floor cell, `parent` the H1 basin |
| Attributes | per vertex, f64: `a_geo` (geometric contributing area, m2), `a_ext` (area entering at a window-entry vertex from outside the tile window: H1's `A_d` of its H1 cell minus the window's own area draining there; zero elsewhere), `a_run` with and without `a_ext` (runoff-weighted area), `q` (potential discharge, m3/s), `q_w` (routed discharge, `q` with the basins' losses); `strahler` (changes only at nodes and `trib_junction` vertices by the standard rule; a reach's order is its last vertex's; every `source` is 1); `bed` (codes of 0.5 m, GEN-170); `width` is derived from `q_w` (GEN-165), never stored |
| Basin | `id`, `level`, `parent` (the larger basin it merges into at its spill), floor (cell, height), spill (cell, height (+inf for a basin with no spill cell; otherwise finite, as the floor), receiving node: a `trib_junction`, a `lake_inlet`, or an `outlet_sea` on the first sea cell of a spill path that reaches the sea before any reach), outlet `active` or `endorheic`, represented `protected_surface` (every kept basin) or `none` (reported depressions), `owner`; kept: H1's set with their L images, and the L basins of the conditioned surface KS1 from 0.25 km2 and 2 m (`S0`'s basins are a diagnostic); KS, KV and KC never change a cell of a protected basin (its ground stays `S0`) |
| Ids | node `hash(body, kind, level, anchor)`; a marker `hash(node hash, on_reach, 0x8A2E_0008)` (`marker_id`), so markers are unique per (reach, anchor) and a marker takes its reach's new id; reach `hash(body, level, up, down)` (the contract's order); basin `hash(body, level, floor anchor, spill anchor)` (the spill cell plus one; 0 only for a basin with no spill cell, an endorheic one hashes its spill cell too), the floor's ties by the global cell id; GEN-145's mixer; ownership never enters an id |
| Topology and attributes | a topology change adds or removes an id: a kind change on an anchor, a new `up` or `down`, a moved `trib_junction` cell, a confluence added (two new reaches) or removed (one); trunk reaches split only at H1 events; an attribute change keeps the ids |
| Uniqueness | one non-marker node per (level, anchor); markers of one kind once per (level, anchor, reach), and tributaries ending at one (level, anchor) end at one `trib_junction`, whatever reach it sits on; a `trib_junction` never sits on its reach's last vertex; a marker shares an anchor with a non-marker only as the `up` node of the reach it sits on, at vertex 0 (a tributary continuing above a trunk's head) |
| Degrees | every node but an outlet or a marker has exactly one outgoing reach; only a confluence has two or more incoming reaches; every chain ends in one outlet, followed through a marker along its reach; the graph is acyclic |
| Tile crossings | a tributary leaving a tile core is cut at a `tile_crossing` on its last vertex inside that core, so it lies in one core plus its first vertex; trunk reaches are never cut at tiles; a mismatch between two tiles' crossings is `unresolved_endpoint`; a reach across a cube-face edge is gated at H1 and reported at L |
| Bed | non-increasing on codes along a reach except at an `exception` marker's vertex, across a `lake_spill` (between reaches), and a rise into the reach's own `down` node (its last vertex) of at most its `budget_residual` value (the coded rise times 0.5 m, in metres); one value at a node, shared by the reaches there; a tributary ending at a `trib_junction` carries the trunk's bed at `at_vertex` |
| Conservation (graph) | `a_geo`, `a_run`, `q`, `q_w` never fall along a reach; at a node every reach carries one shared value; at a confluence it is at least the sum of the inflows one vertex upstream (1e-9 relative, inflows by id); the exact per-cell rule stays GEN-145's |
| Rasterisation (L) | a cell belongs to one reach: a junction cell (a reach's last vertex) to the downstream reach; otherwise the larger `q_w` (-0.0 and +0.0 equal), ties by the lower reach id; per cell `(reach id, vertex)` or none, derived, never authority |
| Budget | `relief_1km(c)`: the range of `S0` over the L cells within 5 (Chebyshev) of the 814 m cell `c`'s centre L cell; `relief10(x)`: the p50 of `relief_1km` over the 814 m cells within `R_relief` (25 km) of `x`'s parent; `budget(x) = min(50, max(10, 0.5 relief10(x)))` m against `S0` |
| Budget use | per stage in order KS (`S0 - KS1`; KS0 is reported, not a stage), KV, KC: the lowering `max(0, in - out)` within the remaining budget, an overrun never excused; KS never raises; the fills of KV and KC each at most `budget`, an overrun a residual; every stage states its wanted lowering and its wanted fill (finite, not negative; a stage that may not fill wants none); a lowering held under its wanted lowering (a clamp) or a fill held under its wanted fill (a fill clamp) writes a residual `(cell, stage, needed, available, feature)` with the stage's numbers (a clamp: the wanted lowering and the budget left before the stage; a fill overrun: the fill and the budget; a fill clamp: the wanted fill and the budget; within 1e-9 m), and the feature's exceptions hold `budget_residual`; residuals and events are one to one: each clamp, fill clamp and fill overrun of a cell and a stage that ran has its own residual, and each residual records one of them; a bed cut is at most `budget - KS_used`, a larger rise adds `rise_over_budget` to the reach's exceptions; checked on f64; the per-stage diagnostic field is u16 `floor(used / 0.1 m)`, never the gate |
| Divide buffer (KV) | KV's weight is zero within `d_buf` (200 m) of a divide cell only where that cell lies farther than `W_floor(q_w)/2 + d_buf` from every graph line (`W_floor` = 3 x GEN-165's width of the nearest vertex's `q_w`); nearer, the catchment boundary meets the river and is valley floor; G1f reports the share of divide cells exempted; not yet checked: KV is a later requirement and holds this row's test |
| Canonical form | nodes, reaches, basins sorted by id; fixed field order; a reach's exceptions sorted by the reason's name, then the value's bits, a signed zero written as +0.0 (`-` for none); header `river-graph 2`; hex as 16 lowercase digits; f64 as IEEE-754 bit patterns in hex; parsed back to the same graph; the parser refuses a value it never writes |
| Diff | ids added or removed (topology), apart from the same id with other fields (attribute); each named by (id, field) |
| Slices | a slice holds the items its domains own; an id it names but does not hold is `missing owner` (a store fact, reported, not a violation) |
| Validators | a cycle; a duplicate id; an id not the hash of its fields; two nodes on one anchor (markers of one kind: on one reach); an unresolved endpoint; a chain without an outlet; a confluence with one inflow, or two inflows elsewhere; a node with zero or two outgoing reaches; an invalid edge (`up` an outlet or a marker, `down` a source or an exception marker, ends at different levels, not an 8-connected chain from `up`'s anchor to `down`'s, attributes not one per vertex); a marker off its reach, or a junction on its reach's last vertex; a `lake_inlet` that no reach ends at and no basin spills to (not checked on an open slice); a tributary leaving its tile core; a bed rise outside the allowed nodes (a rise into a reach's `down` node larger than its `budget_residual`, or without one, is not allowed); a bed not shared; a conservation break; a value not finite (a reach attribute, an exception value, a basin's floor or a spill other than +inf); two reaches owning one cell; a budget overrun; a reason listed twice on one reach; a raise in a lowering stage; a clamp or a fill clamp without its residual; a residual whose numbers are not its stage's, that records nothing, that names no cell or stage that ran, or that is one more than its events; a residual whose feature is not flagged |

#### Scenario: Validators report, never repair
- **WHEN** a graph breaks one of the rules above
- **THEN** the validator returns that violation, names its id, and leaves the graph unchanged

#### Scenario: A rise into a down node within its residual
- **WHEN** a reach's bed rises into its own `down` node by no more than the value of its `budget_residual`
- **THEN** the validators report no bed rise there; a larger rise, a rise at another vertex, or a reach without `budget_residual` is a bed rise

#### Scenario: An orphan lake inlet
- **WHEN** a whole graph holds a `lake_inlet` that no reach ends at and no basin names as its spill node
- **THEN** the validators report it; a reach ending there or a basin spilling there makes it none, and an open slice does not check it

### Requirement: GEN-188 The erosion layer's runtime read is continuous across cell-centre lines and exact at the cell centres
The runtime read of the erosion layer (`ErosionLayer::change_at`) SHALL be a monotone C1 cubic per axis, rows first, then across them: the Hermite cubic through the two middle samples, with the slope `2ab/(a+b) * 2ab/(a²+b²)` where the neighbouring differences `a` and `b` share a sign, else 0. Away from the cube-edge blend the read SHALL stay within the four cells around the point without a clamp, step at most 1e-4 m across a cell-centre line, kink at most 5 m per cell inside a cell (scenario below), and equal the stored sample at a cell centre (`CENTRE_SNAP_CELLS`, 1e-9 cells). `ErosionLayer::change_at` stays this read; the field blends it with the smoothed read (GEN-205). `LAYER_READ_VERSION` 3 enters the field's keys.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E1: the version, GEN-205), lead 2026-11-13 (order #110, under P2 E1), the #108 diagnosis of F9 frame-13715 (the four-cell clamp stepped at cell-centre lines: 1.5 % of crossings over 0.1 m on R3a, up to 12.5 m), numerics review 2026-11-13 (a harmonic-mean slope kinked inside the cells), ADR 0122 (detail pinned to the stored samples)

#### Scenario: No step at a cell-centre line
- **WHEN** a layer with cell-scale noise of 25 m is read on both sides of a cell-centre row or column, 1e-7 cells apart, at 20,000 random crossings away from the cube edges
- **THEN** no pair differs by more than 1e-4 m

#### Scenario: No crease inside a cell
- **WHEN** the same layer is read along a 6-cell scan at 1e-4 cells, along x at a fixed fraction of a row and along y at a fixed fraction of a column, 60 scans
- **THEN** no second difference over the step exceeds 5 m per cell (the harmonic-mean slope alone gives about 15-20)

#### Scenario: The sample at a cell centre
- **WHEN** the layer is read at the direction made from a cell's indices, on a 256-cell face and on the production face of 98,304 cells
- **THEN** the read is the stored sample (f32 widened) bit for bit

#### Scenario: No overshoot
- **WHEN** the layer is read at random points away from the cube edges
- **THEN** every read lies within the range of the four cells around the point

### Requirement: GEN-187 Where the layer is read the fine detail is pinned to the stored samples
Where the erosion layer is read (GEN-112) the fine-detail term (ADR 0098) SHALL subtract its bilinear interpolant from the four surrounding layer cell centres (cross-faded within two cells of a cube edge), so it is 0 at centres and the drawn ground equals the base plus faded layer change bit for bit (GEN-205). Height bounds SHALL hold the pinned detail, batches SHALL match single reads, and the pinning version SHALL enter keys. With relief recipes (GEN-230) the pin applies to the crease share only; local relief is unpinned (ADR 0144 point 5), so centre equality holds where `F f R` is 0.

Verify: A
Status: active
Source: S-Erosion-7 E1 (GEN-205, ADR 0133 accepted), ADR 0122 point 1 (accepted, owner 2026-11-13), SPIKE-113, VIEW-072's probe (the drawn ground minus B + L on R3a: p50 -2.1 m, all of it the detail); ADR 0144 point 5 (accepted, owner 2026-12-17: the local relief unpinned on land; amends ADR 0122 point 1 and ADR 0133 point 1 for that term), GEN-230
Detail:
- in a world with a relief recipe table, `F f R` is 0 at and under the sea, on water and where the shore/river fade is 0.

#### Scenario: A cell centre
- **WHEN** the field with the layer, in a world without recipes, is read at the centre of a layer cell more than two cells from a cube edge
- **THEN** the height is the base elevation plus the coast-faded change there, bit for bit (the stored sample where the halo weighs 0, the smoothed read where it weighs 1, the blend between, GEN-205)

#### Scenario: A cell centre in a world with recipes
- **WHEN** a world with recipes is read at layer cell centres more than two cells from a cube edge, under the sea, on lake water and on land
- **THEN** under the sea and on water the height is the base plus the coast-faded change bit for bit, and on land it is that plus the faded relief `F f R` there

#### Scenario: A cube edge
- **WHEN** the field with a layer of zeros is read at pairs of points 0.13 mm apart across every cube edge and corner
- **THEN** no pair differs by a millimetre

#### Scenario: A batch over a blocked source
- **WHEN** sparse, dense, edge and cross-face batches are read over a source with blocks
- **THEN** every height is finite and equals the single read, and no error is recorded

#### Scenario: Between the centres
- **WHEN** it is read between centres
- **THEN** the detail is the unpinned detail minus its interpolant from the four centres, a batch reads as single reads, and the height lies within the bounds of every cap that holds the point

### Requirement: GEN-120 The bake keeps its pits and records how deep each lies below its spill level
The bake's carves SHALL keep the pits of the carved surface in the layer's change and SHALL record each pit's depth, so that the runtime shows the filled look until lake water and a pit-tolerance rule exist:

Verify: A
Status: deprecated
Source: Owner 2026-11-05 (SPIKE-102 D1: keep every pit that survives the breach, store the fill depth, the runtime adds it back); SPIKE-102 section 4.1 row 2 and section 6; planner inbox #67 (the post-pass); GEN-100, GEN-101, GEN-121; retired with the legacy chain (ADR 0135, S-Erosion-8 E3, change o9-legacy-removal): the pit depth recorded by the legacy pass-2 chain; the fill plane is GEN-213's, from the stored surface

Detail: - pass 1 (GEN-100): the route runs over the filled copy (the flood's receivers and area), but a cell that stands below its receiver is not raised to it; it gains its uplift only, so the donors above it carve toward its floor and the basin does not eat the carve's relief (SPIKE-102 run (b): the high mountains' 3 km relief p50 0.85 of Everest's against 0.62, the mountains' 0.94 of the Alps' against 0.86, and 0.85 and 0.94 on the filled surface too). The option is `keep_pits` (on); an incise-only carve (pass 2) never raises, so it ignores it;
- pass 2 keeps its pits (its local carve only incises) and leaves the tile's final heights as bake scratch (STRM-077); it computes no depth of its own: a window's flood cannot know a basin wider than its halo (the keep-pits preview: 152 m of disagreement across a tile seam);
- the depth of a core cell is how far the surface the runtime shows (the exact base plus the stored change) lies below the planet-wide spill level of the pass-2 surface (GEN-121), clamped at 0, `round(depth * FILL_STEPS_PER_M)` in a 16-bit code; only the cells that are pits of the pass-2 surface (the level above their final height) are given a depth, and a cell whose exact surface stands at or above the level (an outcrop inside the basin) keeps its height with depth 0; so the filled floor of a basin is flat against the bake's exact base (`BakeInputs::base`) to the code's step, the interpolation ripple of the pass-2 base being taken out; the runtime shows the stored bake's lattice read plus the crease detail and fades the change near the coast, so a floor at runtime differs from the bake's by the lattice read's error (docs/learnings.md 2026-11-04: 3.4 m rms on mountains) and the detail, which the depth does not touch (4 steps a metre, 0.25 m, owner 2026-11-05; the step is a parameter of the channel's key); a cell at or below the sea level, and a cell on a flat at its spill level, hold 0;
- the planes SHALL be the same bytes on any thread count (CON-14);
- a reader that shows the filled look SHALL add the depth back to the stored change (`TileResult::with_fill_added`); a tile without a fill plane is read as it is.

#### Scenario: A kept pit
- **WHEN** a plateau with a 20 m bowl and a channel to its edge at 60 m is carved with `keep_pits` and without, and the fill depth of the kept surface is taken
- **THEN** the kept pit stays at or under its 20 m while the filling carve raises it to over 59 m, the depth of the pit is its spill level minus its floor to 1 m, no outlet holds a depth, no depth is under 0.5 m, the same input gives the same bits, and an incise-only carve is the same bits with either setting

#### Scenario: Pass 2 keeps heights, not a depth
- **WHEN** one synthetic tile is run on 1 and on 8 threads
- **THEN** the final heights are the same bits on both, finite, within the base's range of the base plus the change, and the tile holds no depth plane

#### Scenario: The depth below the planet-wide level
- **WHEN** the final heights of the 16 tiles of a face with basins across tile edges and across a four-tile corner are post-passed, and compared with a global flood of the assembled face
- **THEN** every cell's code is the oracle's, and the runtime layer reads each cell as the stored change plus the depth

#### Scenario: A flat floor against the exact base
- **WHEN** a layer is baked from a smooth bowl terrain with the exact base given to the post-pass, and the basins of 20 cells or more are read as the exact base plus the stored change plus the depth
- **THEN** the cells of one connected basin hold one surface to within the code's step (0.25 m) of their median

### Requirement: GEN-121 The fill level is the planet-wide spill level of the final surface
The fill depth of GEN-213 SHALL be a function of the whole surface and not of a tile's window: the fill level of a cell is its planet-wide spill level `L(c)`, the lowest value of the highest height along a path from the cell to an outlet (the sea), and the depth is `L(c) - z(c)`. The level SHALL be computed in the form of Barnes et al.'s parallel priority-flood (2016), minimax, with no store and no base:

Verify: A
Status: active
Source: Owner and planner 2026-11-05 (inbox #67: the keep-pits preview's seam failure; option (a), the post-pass); SPIKE-102 section 6; GEN-120; Barnes, Lehman and Mulla 2016 (parallel priority-flood)

Detail: - stage 1, per tile: a priority flood from the tile's outlets and from every non-outlet cell of its border (each a seed with its own label, the index along the perimeter), in order of height with ties by the cell index; every cell takes the label of the seed that reaches it first and `level`, the highest height on its path from that seed; the tile returns the territories' adjacency, `(a, b, w)` with `w` the lowest `max(level, level)` over the neighbouring cell pairs of two territories (8 neighbours), sorted;
- stage 2: a graph whose nodes are the sea and the seeds of every tile; edges are the tiles' territory edges and the pairs of neighbouring border cells of two tiles with `w = max(z, z)`; the caller names the pairs, so a cube edge, a corner and a rotated gluing are pair lists like a planar seam; the planet-wide level `G` of a seed is the lowest highest-edge over the paths from the sea (Dijkstra with `max` for the sum; `+inf` where no path reaches);
- stage 3: the level of a cell is `max(level(c), G(label(c)))`, and `level(c)` for a cell reached from an outlet of its own tile;
- the result SHALL equal the minimax level of the whole surface bit for bit (the tests' oracle is a global flood over the same neighbour lists), and the same bits on every run (the kernels are single-threaded with a fixed order and no thread-count input, CON-14); heights that are not finite SHALL be refused.
The level does not change GEN-100's routing (a face does not route across its cube edges): the fill level is not a route, and the pairs the caller names are where basins join. GEN-121 replaced GEN-120's pass-2 tile rule (the depth below the window's flood); the depth of GEN-120 is taken against the exact base and clamped at 0, and the kernel's `L(c) - z(c)` is against the heights it is given. The code's cap and its step stay with the caller (GEN-213); the level has no epsilon and no minimum depth: a dent of any size is a pit.
The kernel holds no store, no tile geometry and no quantisation: The region bake's fill stage (GEN-213) feeds it the tiles' stored surfaces (f64).

#### Scenario: The tiled level equals the global flood
- **WHEN** 12 random terrains of 3 x 3 tiles of 10 cells with basins across tile edges and tile corners, a bowl of a flat 60 m floor across three tiles with a notch at 70 m to the sea, two tiles glued with a rotation (the east column of one against the top row of the other, 8-connected) with a bowl centred on the glued corner, nested basins on a plateau of equal heights, a tile of sea and a world with no outlet are levelled tile by tile and by one global flood
- **THEN** every cell's level is the same bits in both, the wide bowl's three tiles all read 70 m, a world with no outlet reads `+inf` at every cell, the same input gives the same bits and a height that is not finite is refused; a border cell that is an outlet is the sea through `seed_of`, an edge weight that is not finite is refused, and -0.0 and 0.0 are one height

#### Scenario: The perimeter
- **WHEN** the perimeter index of every border cell of tiles of 3 x 3 to 10 x 12 cells is taken and inverted
- **THEN** each border cell has one index, an inner cell has none, and the inverse returns the cell

### Requirement: GEN-191 The spill graph joins tiles across caller-supplied seams
`SpillGraph::connect_seams` SHALL join the tiles of GEN-121's stage 2 across a list of seams the caller supplies, each a pair of tiles, a seam kind, a tie key and the two rows of border cells along it (`a_cells[k]` faces `b_cells[k]`, each cell its seed and height), and SHALL give the same planet-wide levels as the caller naming the same cell pairs one by one.

Verify: A
Status: active
Source: Lead 2026-11-24 (owner O2 2026-11-23: planet primitives on main during G3, additive and output-neutral; the lead's review: a corner of three faces, and today's planar callers bit-identical), GEN-121, GEN-139, COORD-011
Detail:
| Kind | Pairs of a seam of `m` cells a side |
|---|---|
| `IntraFace` | cell `k` with cells `k - 1`, `k`, `k + 1` of the other side (8-connected; `3 m - 2` pairs) |
| `CubeEdge` | cell `k` with cell `k` only (axis-only, GEN-139; `m` pairs) |
| `Corner` | one cell a side, the diagonal contact of two tiles of one face |
- every pair's weight is `w = max(z, z)`; two outlet cells (both `SEA`) are not joined;
- refused before any edge is added (the graph unchanged): rows of different lengths, a corner seam of other than one cell a side, a height that is not finite (`max` would hide a NaN);
- the edges are added in the order of the tie key, ties by the seam's position in the list (two seams may share a key: the `GlobalCell` id of a first cell, COORD-011); the levels are a minimax and do not depend on that order;
- a cube corner has no diagonal: its three tiles on three faces are joined by the three cube-edge seams of the corner, whose end cells are the three corner cells, pairwise axis neighbours (COORD-011);
- additive: no caller changes; hashes, goldens and the determinism manifest stay bit-identical;
- inside a face the seams stand for the pairs today's caller names (`border_neighbours`); across a cube edge today's caller names nearest-cell pairs (up to 8, possibly one-sided), so a caller ported to `CubeEdge` seams changes levels near cube edges and declares that change.

#### Scenario: Today's planar layouts, bit for bit
- **WHEN** worlds of 3 x 3, 4 x 2 and 2 x 3 tiles of 10 to 12 cells are joined by intra-face seams between neighbouring tiles and corner seams where four tiles meet, once in key order and once with the keys reversed
- **THEN** the seams stand for exactly the caller's pairs (and, on one face, the pairs of `border_neighbours`), the engine adds one edge per pair that is not two outlet cells, and every cell's level is the same bits as the caller's own pair list and as the global flood

#### Scenario: A cube edge and a cube corner
- **WHEN** two tiles of two faces are glued rotated by one cube-edge seam, and the three faces of a cube corner (one tile a face, their pairs from `GlobalCell`'s fold) meet through three cube-edge seams, with pits at the corner cells that drain only through the corner cells' pairs
- **THEN** the levels equal the global flood over those axis pairs bit for bit, the basins fill to the rim or channel of the tile that holds the outlet and to the walls once the corner cells' pairs are removed, and a cube-edge seam adds `m` pairs where an intra-face seam adds `3 m - 2`

#### Scenario: A bad seam
- **WHEN** a seam with rows of different lengths, a NaN or infinite height, or a corner seam of two cells or none follows a good seam
- **THEN** the call is refused and the graph holds no edge of either

### Requirement: GEN-129 The carves read the runoff as discharge and the vegetation as a local erodibility factor
Both carves SHALL take an optional runoff weight per cell and a vegetation factor in their erodibility.
- The runoff of a place SHALL be `R = P - E` in mm a year, `E = P PET / (P^n + PET^n)^(1/n)`, `n` 2.6 (`BUDYKO_N`), `P` the annual precipitation and `PET` the potential evapotranspiration of the orographic climate (GEN-117); `R` SHALL be 0 for `P = 0`, increase with `P` and never exceed `P`.
- The weight of a cell SHALL be `w = clamp(R / RUNOFF_REF_MM, WEIGHT_MIN, WEIGHT_MAX)` with `RUNOFF_REF_MM` 300, `WEIGHT_MIN` 0.02, `WEIGHT_MAX` 8.

Verify: A
Status: active
Source: ADR 0104 point 3 (amended), ADR 0108, GEN-117, GEN-127, GEN-110; its bullet that the stored area channel holds Q is the legacy chain's and the one bake path's plane is the same quantity, coded by GEN-208

Detail: - A routing given weights SHALL start each cell with the area `w dx^2` and share it by the multiple flow direction as before: the area it returns is the discharge `Q = sum(w dA)`, equal to the area for weights of 1; the total at the outlets SHALL be the sum of the weighted areas.
- The carve's stream-power number SHALL be `k_dt K sqrt(Q) / dx`; a cell below a dry reach SHALL keep the discharge of the wet catchment above it. The area cap of pass 2 applies to `Q`. This amends GEN-110: the stored area channel of a bake with weights holds `round(8 log2(Q / cell area))`, an effective drainage area in cells of reference runoff; a cell whose `Q` is under one cell has code 0 (a desert cell reads as one cell) and a wet cell reads up to `log2(8)` = 3 steps of 8 (24 codes) above its area. Readers of the channel (the wetness driver of GEN-119, `drivers::AREA_LOG2_DRY` and `AREA_LOG2_WET`) read discharge; the channel is keyed through the `rock` byte, so no record of a bake without weights is read as one with them.
- The vegetation factor SHALL be `V_FLOOR + (V_PEAK - V_FLOOR) u e^(1-u)`, `u = P / VEG_PEAK_MM`, with `VEG_PEAK_MM` 300, `V_FLOOR` 0.5, `V_PEAK` 1.5: `V_PEAK` at `u = 1`, `V_FLOOR` at `P = 0` and for `P` much larger; `BakeInputs::climate_k` SHALL multiply the lithology's K by it.
- The `rock` key byte SHALL carry bit 2 (weights) and bit 3 (vegetation); `BakeInputs::id` SHALL fold `RUNOFF_VERSION` and a digest of the constants (`runoff::constants_identity`, pinned by a test). With no weights and no vegetation the carves SHALL be those of GEN-127 bit for bit.
- Every Earth-specific value of the runoff and the vegetation SHALL be a named constant of `generators::runoff` with Earth as the default (ADR 0108); the PET law is the orographic climate's (GEN-117), which `pet_mm` reads.

#### Scenario: The runoff in the carve
- **WHEN** the runoff, the weight and the vegetation factor are evaluated over a grid of `P` and `T`, a routing is run with weights of 1, with a wet catchment above a dry reach and with random weights, a cone is carved with wet and dry weights, with weights of 1 and with none, a face is carved with a halo and a tile with weights read at the cells' directions, the climate erodibility and weight of a bake are read on 1 and 8 threads, and a store written with other bits is run
- **THEN** the runoff has the limits above, the weighted area equals the unweighted for weights of 1 bit for bit and its outlet total is the weighted sum, the discharge below the dry reach is at least the wet catchment's, the dry ramp incises less than the wet one, the bytes agree for any thread count, and a mismatch of the key bits is refused

### Requirement: GEN-145 H1 derives the channel graph and the basins from a routing
H1 SHALL derive from a routing (clipped MFD area, GEN-141) the channel graph and the basins, kept apart from the diffuse field.
- A cell with `A_d >= T` (the runoff-weighted diffuse area, `T` a parameter, default 75 km^2) SHALL start a channel; every D8 receiver of a channel cell SHALL be a channel cell or an outlet, and its filled level SHALL be lower (a channel continues downstream and does not restart).

Verify: A
Status: active
Source: A3 sections 5.2 to 5.5 and 12.1 (G-CON), inbox #99, ADR 0111 (accepted for the prototype, owner 2026-11-11)

Detail: - The channel discharge `Q(c)` (the potential discharge, before the losses of basins; a basin's `q_out` is the discharge that continues below it) SHALL be the local term `a(c) r(c)` plus `Q` of every D8 donor (zero local term in an outlet cell); the sum of `Q` at the outlets SHALL equal the sum of the local terms over the land to a relative error of 1e-9, and `A_d` at the outlets SHALL equal the sum of the (weighted) true cell areas of the cells that drain to them to 1e-9, also across cube edges.
- A segment SHALL run from a head or a confluence to the next confluence or the mouth, its id the hash of the body, its downstream end cell and its upstream end cell; every channel cell except the mouths SHALL be in exactly one segment (counted per cell), and every segment SHALL reach a mouth through its downstream segments.
- A basin SHALL be a connected set of cells whose filled surface stands more than `pit_min_m` above the ground, with its floor, its spill point (the rim cell of the lowest filled level), a 16-step area and volume curve (parameters: `pit_min_m` 0.5 m; artefact below 4 cells and shallower than 2 m), its class (lake with an active outlet, endorheic without) and water level by the steady balance, and an id that is a function of its lowest cell (ties by the global cell id) only. A basin of fewer than `min_cells` cells (default 4) and shallower than `min_depth_m` SHALL be an artefact, counted and not kept; a component shallower than `pit_min_m` from floor to rim SHALL be a ramp of the flood's epsilon, counted and not kept; the inflow SHALL count each cell that drains into the basin once (superseded by the cascade of GEN-146, which also removes the flow an upstream basin lost); a basin that holds a flagged cell SHALL be of class intentional (GEN-146).
- The run on the prototype landmass (`examples/hydro_landmass`) is a measurement, not a gate; the gates are the tier-A tests.

#### Scenario: channels and basins
- **WHEN** lands of ridges and of terraces (with and without a runoff field), and a sphere of 24 cells a face edge with water crossing cube edges, are routed with the round rules and given to H1; and a land with a bowl is given strong and no net evaporation and edited
- **THEN** no segment is disconnected, no channel cell lacks a downhill channel receiver or an outlet, `Q` is conserved at confluences and at the outlets, a channel and a segment cross a cube edge, the bowl is one lake or one endorheic basin with its floor, spill level, curve and water level, its id moves only when its lowest cell does, and a one-cell dent is an artefact

### Requirement: GEN-138 The grids of the bake may carry the physical cell metric
A `Grid` over a window of a cube face SHALL be able to carry a physical metric: the area of each cell and the distance between neighbouring cell centres of the equiangular face (`TangentWarp`) in place of the uniform `dx^2`, `dx` and `sqrt 2 dx`.

Verify: A
Status: active
Source: SPIKE-105 §12 F5, inbox #97 (owner D1, 2026-11-08)

Detail: - The area of a cell SHALL be the exact spherical quad: the solid angle of the gnomonic patch between its edge tangents times the radius squared; the cells of a face SHALL sum to a sixth of the sphere (relative error under 1e-12 at 257 cells an edge) and the cells along opposite edges of a face SHALL be equal (the equiangular map is symmetric, so faces that meet at a cube edge agree on their edge cells).
- The distance SHALL be the great circle between the centre directions; at the face's centre it SHALL be `dx` on the axes and `sqrt 2 dx` on the diagonals, at a corner about 0.94 `dx` on the axes, and `d(a, b) = d(b, a)`.
- The routing SHALL take the receiver slope, the multiple-flow-direction slope and the starting area of a cell from the metric, so that the area returned at the outlets is the sum of the cell areas; the carve SHALL take the stream-power distance and the breach slope from it.
- `CarveParams.cell_metric` SHALL be false by default, and a grid without a metric SHALL give the uniform values bit for bit; a layer baked with the switch on SHALL carry it in the layer key and one baked with it off SHALL keep its key.

#### Scenario: The physical cell metric
- **WHEN** the cells of faces of 8, 64 and 257 cells are summed, the edge cells of opposite sides compared, the distances read at the centre and at a corner, a routing is run over a face with a halo and a carve twice with the metric and once without
- **THEN** the sums are a sixth of the sphere, the edge cells are equal, the distances are those above and symmetric, the outlets hold the total area, the two metric runs are the same bits and differ from the uniform run, and a grid without a metric gives `dx^2`, `dx` and `sqrt 2 dx` exactly

### Requirement: GEN-127 The carves read the erodibility and the uplift fields
Both carves SHALL take an optional rock: the erodibility `K(cell, z)` of GEN-116 with the lower edge of the layer the height lies in and, for pass 1, the uplift `U(cell)` of GEN-123. This amends GEN-100 and GEN-101: the class carve factor multiplies `K dt` (erodibility), and a given uplift is not scaled by it.
- In each step, before the sweep, the erodibility of every cell SHALL be evaluated at the cell's height at the start of the step (in parallel over rows, a value per cell: the same bits for any thread count) and SHALL multiply the class carve factor in that step's implicit update; it SHALL be finite and not negative.

Verify: A
Status: active
Source: ADR 0102, ADR 0103, GEN-100, GEN-101, GEN-116, GEN-123

Detail: - A step SHALL NOT lower a cell below the lower edge of its layer by more than `LAYER_SKIP_M` (0.01 m); the room above the edge is kept as a 16-bit count of 4 mm (rounded up, so a cell may end up to 4 mm further below), a room of 262 m or more is no edge; the rest of the lowering is carried to the next step, which reads the layer below. An edge SHALL be a number; an edge above the height SHALL NOT raise a cell.
- A given uplift SHALL replace `u_over_k`: a cell gains `k_dt * U * taper` in a step, the taper the smoothstep of the cell's starting height above the sea over `uplift_taper_m` as before; the uplift SHALL NOT be scaled by K or by the class carve factor (ADR 0103 point 3), and SHALL be finite and not negative. An erodibility without an uplift array SHALL NOT scale the uniform uplift.
- Pass 2's local carve (incise only, no uplift) SHALL read K and the layer edge.
- With no rock, or with `K = 1` and `U = u_over_k` (a value `f32` holds exactly, as 20) and a carve factor of 1 or none, the carve SHALL be bit for bit the carve without fields.
- `BakeInputs::rock_k` SHALL multiply the lithology's K by `ROCK_K_SCALE` = 1.16, a fixed constant of the default lithology (a softer or harder world erodes more or less): the `c` for which the land mean of `g(c K f)` equals that of `g(f)`, `g(f) = f / (1 + f)`, `f = k_dt sqrt(A) / dx` with `A` the drainage area in cells, `P(A > a) = a^-0.43` for 1 to 1e7 cells, K the raw erodibility at the surface of land; the geometric mean over 12 seeds of the per-seed `c` (0.88 to 1.78; derived by the `k_calib` example, removed with the legacy chain; the test is `bake_rock`). The carve then removes the mean incision of a unit rock on the same drainage in this model; relief and elevation still differ (design notes).
- The layer and tile keys SHALL carry the fields present (a `rock` byte: bit 0 the erodibility, bit 1 the uplift) and a run whose fields differ from the spec's SHALL be refused; `BakeInputs::id` SHALL fold `LITHOLOGY_VERSION`, `UPLIFT_VERSION` and the bits of `ROCK_K_SCALE` into the keys of every bake (a bake without fields is keyed like one with them).

#### Scenario: The fields in the carve
- **WHEN** a cone is carved with K = 1 and U = `u_over_k` (no factor and a factor of 1), with K 0.12, 1 and 1.8, with K 0 and the factor 1 and 5, with K and no uplift array, with a K that records its reads on 32 and on 130 rows, with a caprock over soft rock on a steep ramp with and without the edge over 1 and 3 steps, with an edge above the height and a NaN edge, on 1 and 8 threads, with a negative K and a negative U, and a face is carved with direction fields on 1 and 8 threads; the factor solver is run on a constant K, the lithology's lower edges are probed, and the id is built with other versions and another scale
- **THEN** the first equals the carve without fields bit for bit, a harder rock settles higher, a K of 0 lifts each cell by exactly `steps k_dt U taper` whatever the factor, K alone leaves the uniform uplift, step 2 reads the heights that step 1 left, every cell is read once at its own height, a caprock forms a step and holds the cell in the following steps, no cell is raised by an edge above its height, the bytes agree for any thread count, the NaN edge and the negative inputs are refused, the face's change differs from the one without fields, the solver reproduces the incision of a unit rock and the constant lies among the seeds' factors, a band's lower edge is where the band below begins, and the id differs with each version and with the scale

### Requirement: GEN-162 A breach does not cut below its chain exit
Under the local clip of the round rules (the round solver's rules) a breach SHALL NOT lower a cell below the base level of its chain exit: for a receiver chain that ends in an outlet above the sea level, the base of every cell of the chain is the outlet's height, and the target of a breach is at least that base. A chain that ends at or below the sea level SHALL have no base, and every other rule set (the default rules, K7's and the sediment pass's canonical flood without the clip) SHALL keep today's breach.

Verify: A
Status: active
Source: Architect, 2026-11-10

Detail: - A depression whose exit is fixed (A3 sections 5.3 and 6) SHALL NOT get deeper from round to round through the breach.
- A build whose outlets are all at or below the sea level SHALL be bit-identical to the build without the rule.

#### Scenario: Lake behind a cut outlet
- **WHEN** a closed bowl whose rim is its only outlet runs four rounds
- **THEN** its median depth under the fill grows by at most 10 % of the starting depth in round 1 (the incision of the sweeps; a bowl without the breach grows by 4.6 %) and by at most 0.25 m in any later round

#### Scenario: Outlet at the sea
- **WHEN** a bowl whose rim is at the sea level runs one round
- **THEN** no cell is more than 1 m under the fill

### Requirement: GEN-103 The default class source and the whole-planet preview
`planet-generators` SHALL provide the default class source of ADR 0089 decision 3 as CPU fields behind the class-weights interface of decision 1: the plate mask (GEN-094), the memberships (GEN-095) and the base elevation without the hill band (GEN-096) as pure functions of the seed and the direction, the class weights as `u8` on the lattice of GEN-093 (bilinear reads, continuous across face edges), the untapered blended `k` (GEN-097) and the hill band's amplitude from `k` (GEN-098). They SHALL use `libm` and integer hashing only and give the same bits for any thread count (CON-14). The source SHALL NOT change any stored field or `GLOBAL_VERSION`; wiring it into the bake is `m9-bake`'s.

Verify: A
Status: active
Source: opus-planner (2026-11-01, inbox #37), ADR 0089 decisions 1, 3 and 10, GEN-093 to GEN-098; SPIKE-77, SPIKE-79, SPIKE-80, SPIKE-91

Detail: `cargo xtask preview world --seed N [--out DIR]` SHALL write, from those functions and no store, equirectangular PNGs of at least 2048 x 1024 under `target/preview/world-seed-N` or `--out`, in under a minute on the reference machine:
- land and sea; the elevation with hillshade; today's elevation with hillshade; both side by side;
- the plate mask with the plate margins; the plateau field and the back-arc;
- the relief class by largest weight and by the blended weights; `k`.
Every image SHALL carry the seed, `GLOBAL_VERSION`, `MESH_VERSION`, the class list and class source versions, the preview version, and a legend; the command SHALL also write a report of the class shares, the share of land above 2 and 4 km, the highest land, the largest step of `k` between lattice points and the share of steps over 2.0, and the shape metrics S1 to S7 of SPIKE-91 beside their Earth references (computed on the preview grid; S8 is not measured).

#### Scenario: Same seed, same bytes
- **WHEN** the lattice and the preview images of seed 1 are built on 1 and on 8 threads, and again for seed 2
- **THEN** every lattice point's weights sum to 255, the bytes of the lattice and of every image are equal between the thread counts, and seed 2 differs from seed 1

#### Scenario: Memberships and the blended k
- **WHEN** a point has core 1 and base elevation 3500 m, another has no mask term and plateau field 1, and a third has weights 128 hills and 127 mountains
- **THEN** the first holds weight 255 in high mountains, the second 255 in plateau, and the third's untapered `k` is `(128 x 5 + 127 x 6) / 255`

### Requirement: GEN-104 The continent stage
The global stage's continentalness SHALL be the continent stage of `planet-generators`, a pure function of the seed and the unit direction, `GLOBAL_VERSION` 6. Its raw value is the sum of:
- the shape: an eight-octave fBm of base frequency 1.6 and gain 0.72 per octave (each octave its own layer), read at the direction plus 0.6 times a three-octave warp of frequency 1.3, times 1.7, times `0.65 + 0.35 * 4 w (1 - w)`;

Verify: A
Status: active
Source: SPIKE-92 round 3 (H2r3), planner (2026-11-02, inbox #41), ADR 0089 decision 10

Detail: - the craton bias `0.8 * sum` of the lobe weights `smoothstep(0, 0.25, z) exp(-(u^2 + v^2))`, `z` the cosine of the angle to the lobe's centre (the weight is 0 behind it, and fades over `z < 0.25` so that the bias is continuous across the great circle 90 degrees from the centre), `u` and `v` the tangent angles `atan2` of the direction's components along the lobe's major and minor axes and `z`, over its radii, read at the direction plus 0.3 times the warp, with `w = min(1, sum)`;
- the islands (GEN-106).
A craton is a chain of lobes; the cratons hold the land shares 0.50, 0.26, 0.10, 0.06, 0.03, 0.02, 0.01, 0.01 of 29 % of the sphere (a cap of half-angle `r` holds `2 pi (1 - cos r)`), the two largest (0.50 and 0.26, at least 20 % of the land) as 3 lobes, a craton of 4 to 20 % as 1 to 3 (drawn), the others one; a lobe has aspect `a` uniform in 1.5 to 2.5 (radii `r sqrt(a)` and `r / sqrt(a)`), lobe centres 0.6 times the sum of the two major radii apart on a spine that turns by up to 1.2 rad per lobe, and craton centres at least the two extents plus 0.1 rad apart (up to 200 draws). The per-seed offset is the `1 - 0.29` quantile of the raw value over 20,000 directions of a Fibonacci sphere; the continentalness is the raw value minus the offset plus the sea level. The octave series is normalised by its full weight sum, so that a value with fewer octaves is the full value without its detail terms. Two such values SHALL be exposed: the smooth value (the first 4 octaves, no islands) for the distances of the class source (GEN-094), and the coarse value (the first 3 octaves, no islands) for the landform driver. The landform driver and the hill band's strength read the coarse value (GEN-064, whose text this change edits in `openspec/specs`, synced here because `m9-bake` removes GEN-064 and its delta cannot also modify it). `GLOBAL_VERSION` is 6 (`m9-bake`'s GEN-096 makes it 7). Every term SHALL read the 3D direction (no latitude or longitude), use `libm` and integer hashing only, and give the same bits for any thread count (CON-14). The constants are start values (SPIKE-92); R7 tunes them.

#### Scenario: Pure and thread-independent
- **WHEN** the continentalness of seed 14 is evaluated on 1 and on 8 threads at 2000 directions, including the poles and cube edges
- **THEN** the bits are equal

### Requirement: GEN-105 The craton layout and plate draws are retried deterministically
The continent stage SHALL draw its craton layout from the seed, then from derived seeds (draw `t` = 1 to 11 uses `seed xor (0x53927e7e * (t + 1))`, 12 draws in all), until a coarse land map (2 degree cells, 29 % of the area by the raw value's quantile, 8-connected, longitude wrapping) has 4 to 7 masses of at least 1 Mkm2 and the largest holds 47 to 60 % of the land; else it SHALL keep the draw with the lowest cost `max(0, 4 - n) + max(0, n - 7) + 10 (max(0, 0.47 - s) + max(0, s - 0.60))`, the first on ties.

Verify: A
Status: active
Source: SPIKE-92 (the layout retry), planner (2026-11-02, inbox #41); belts on the continents (round 2)

Detail: The class source SHALL draw its plates by the same kind of retry (GEN-094): up to 64 draws, draw 0 from the seed and draw `t` = 1 to 63 from `splitmix(seed xor (t << 40) xor 0x71a7e500)`, the first draw with the highest score kept. The island term (GEN-106) is part of the layout score, so changing it, or any constant of the shape, is a layout change: the kept draw of seeds 1 to 5 is pinned (draws 2, 1, 1, 2, 3 for seeds 1 to 5 and 1 for seed 14, the reference world) and a swap needs a declared re-pin. Sorts SHALL use a total order with an index tie-break; the grids and the draw order are fixed (CON-14).

#### Scenario: A retry is a pure function of the seed
- **WHEN** the continentalness and the class weights of seed 2 are built twice, on different thread counts
- **THEN** the same draws are kept and the bits are identical

### Requirement: GEN-106 Islands lie off the craton margins on a smaller warp
The islands term SHALL be `1.3 * near * f`, with `near = exp(-((w - 0.2) / 0.15)^2)` (`w` the clamped lobe sum of GEN-104: islands lie just offshore of the craton margins) and `f` a four-octave fBm of base frequency 3.0 and gain 0.6, read at the direction plus 0.3 times the warp (half the shape's), so that the high-frequency noise is not stretched into parallel striations.

Verify: B
Status: active
Source: SPIKE-92 round 3 (island fields' striations), planner (2026-11-02, inbox #41)

#### Scenario: Islands
- **WHEN** the land mask of seeds 1 to 5 is scored on a 1440 x 720 grid
- **THEN** TEST-088's island band holds

### Requirement: GEN-094 The plate mask and the uplift fields
The default class source SHALL compute, as pure functions of the seed and the direction:

Verify: A
Status: active
Source: ADR 0089 decision 3, ADR 0088/0089 accepted 2026-11-01; SPIKE-79 (14 plates, warp 0.35), SPIKE-80 (width variety, flanks, back-arc), SPIKE-91 (belt width, segments, rings); planner critiques of the preview (2026-11-01 and 2026-11-02, inbox #39 and #40); numerics review of the preview (the jumps at plate bisectors); the rounded foot: owner 2026-12-29

Note: GEN-123's uplift field (ADR 0103) may overtake the uplift part (lead, 2026-11-14).

Detail: - **Plates:** 14 centres and Euler-pole rotation vectors (rates 0.3 to 1.0, dimensionless) from a hash of the seed and a draw index; up to 64 draws (draw 0 the seed itself, then derived seeds) are scored by the share of land (8192 points of a Fibonacci sphere) that lies near a convergent margin, `(1 - smoothstep(150, 450 km, d)) smoothstep(0.05, 0.35, convergence)` of its two nearest plates, and the first draw with the highest score is kept, so that the belts stand on the continents (GEN-105); the direction warped by 0.35 times a two-octave fBm of frequency 1.3. A plate's **land share** is the fraction of its area that is land, from 2048 points of a Fibonacci sphere assigned by the warped direction's nearest centre.
- **Pairs:** the pairs (nearest, second), (nearest, third) and (second, third) of the three nearest centres of the warped direction, with angles `a1` to `a4` for the four nearest. Every term below is the largest over the pairs, each pair's term weighted by the product of its two plates' weights, a plate of rank `r` (1 to 3) weighing `smoothstep(0, 0.05 rad, a4 - a_r)` (so a plate has weight 0 where it trades places with the fourth, and two plates that trade places keep their weights), and for (second, third) also by `1 - smoothstep(0, 0.04 rad, a2 - a1)`. Each pair's term is symmetric in its two plates, so the mask is continuous where the nearest plate changes. (The pair's signed distance below is positive on the side of the plate with the lower index, which is what keeps the term continuous where the nearest plate changes.)
- **Margin distance** `d` of a pair: half the angular difference of its two centres' angles, times the body's radius. The preview uses 6,371 km; the bake SHALL read the body's radius from the definition (CON-11).
- **Convergence** of a pair: the difference of the two plates' velocities (rotation vector cross direction) against the unit margin normal (from the first towards the second centre, in the tangent plane), positive where they move towards each other.
- **Distances to the coast and to the coastal line:** the signed `(land depth - 0.10) / |gradient|` (`d_c`, positive inland of the line) and `land depth / |gradient|` for the coast, both of the smooth land depth (the continent stage without its detail octaves and islands, GEN-104: the full value's gradient changes several times over one lattice cell), the gradient by central differences of 0.004 rad along the axes x, y and z with the radial part removed (a first-order estimate, valid near the line, the gradient floored at 1e-9).
- **Core:** the larger of a belt `smoothstep(0.05, 0.35, convergence) max(0, 1 - |u - b| / W_b)` and a coastal belt `a o near smoothstep(0.05, 0.35, convergence) max(0, 1 - |d_c - b| / (0.8 W_b))`, times the strike factor. Here `u` is the signed distance to the margin of the pair (positive on the side of the plate with the lower index, so that it is continuous where the nearest plate changes), `d_c` the signed distance to the line at land depth 0.10, and `b = 120 km` times a two-octave fBm of frequency 3.0 in `[-1, 1]` bends the trace of the belt sideways. `W = 200 + 220 n` km with `n` a two-octave fBm of frequency 2.5 in `[0, 1]`; `W_b = max(125 km, W (0.55 + 0.45 s) (0.9 + 0.2 h))`, so that a belt tapers in width as well as in height towards the ends of its segment, never under 125 km (the coastal belt's half-width 0.8 W_b is at least 100 km). `a = smoothstep(0.38, 0.56)` of a two-octave fBm of frequency 0.9 in `[0, 1]`; `o = c_x (1 - c_y) + c_y (1 - c_x)` is 1 where one plate of the pair is oceanic and the other not, with `c = smoothstep(0.15, 0.40, land share)`; `near = 1 - smoothstep(250, 500 km, d)`. The coastal belt thus lies only where a convergent margin with an oceanic side is within a few hundred km. The strike factor is `s (0.45 + 0.55 h)`, with `s = smoothstep(0.25, 0.55, g)`, `g` a two-octave fBm of frequency 2.8 in `[0, 1]` (gaps between segments where it is low), and `h` a two-octave fBm of frequency 5.0 in `[0, 1]` (the height and width along the strike).
- **Foot:** each `max(0, t)` of the core (`t = 1 - |...| / W_b`, and of the coastal belt) is read as `footed(t, f)`: `t` from `f` on, `(t + f)^2 / (4 f)` between `-f` and `f`, 0 below. The slope of the belt then starts at 0 at its foot; nothing is lowered, and each term from `f` on keeps its bits. `f` is `BELT_FOOT`: 0 (the hard foot) with `MonsoonLand::Lattice`, `BELT_FOOT_ROUNDED` 0.3 with `MonsoonLand::Heat` (GEN-117), so that one switch changes both. The flank keeps the hard foot. Changing the switch raises `CLASS_SOURCE_VERSION` and `GLOBAL_VERSION`.
- **Flank:** the same terms at three times `W_b` (bent the same way), also times the strike factor (the mask exposes it as `strike`). **Old margin:** `(1 - smoothstep(-0.05, 0.15, convergence)) max(0, 1 - d / 300 km)`.
- **Back-arc:** for the pairs with the nearest plate: `smoothstep(0.7, 0.95, convergence) (1 - smoothstep(450, 700 km, d)) smoothstep(0, 150 km, d) smoothstep(0, 150 km, d1) smoothstep(0.1, 0.5, inland) smoothstep(-0.08, 0.08, share_nearest - share_other)`, `d1` the distance to the nearest margin: it is 0 at a margin and prefers the plate with the larger land share smoothly.
- **Hilly country:** `smoothstep(0.50, 0.76, c_h) smoothstep(0.1, 0.4, smooth land depth)`, `c_h` a three-octave fBm of frequency 2.2 in `[0, 1]` (hills away from the belts; the smooth depth, because the rough `inland` changes several times over one lattice cell).
- **Plateau field:** `smoothstep(0.45, 0.70, c) smoothstep(0.2, 0.6, inland) (1 - smoothstep(0.2, 0.6, max(flank, back-arc)))`, `c` a three-octave fBm of frequency 1.6.
Core, flank and old margin SHALL be multiplied by the coast gate `smoothstep(50, 300 km, distance to the smooth coast) smoothstep(0, 0.3, smooth land depth) smoothstep(0, 0.2, land depth)`, 0 where the smooth or the full land depth is not positive (no belt in the sea or on land the smooth coast does not hold; no belt stops at the coast in a step), where land depth is the continentalness minus the sea level and `inland` is the bake's `smoothstep(0.02, 0.35, land depth)` (`global.rs` `terrain`). The mask SHALL replace the range zone as the mountain strength. No gate of the mask SHALL switch over less than 100 km. The numbers here are start values (SPIKE-79, SPIKE-80, round 1 of the preview iteration); R7 tunes them. The planet-wide check of the belts is TEST-082.

#### Scenario: Pure and continuous
- **WHEN** the mask is evaluated on 1 and 8 threads, at points 1e-12 either side of cube edges and corners, and at points 1e-9 rad either side of a plate bisector
- **THEN** both runs give identical bits, the points either side of a cube edge differ by under 1e-9 in every term, and those either side of a bisector by under 1e-6 in core, flank, old margin, back-arc, plateau field and `e0` in km

#### Scenario: The rounded foot
- **WHEN** seed 14's belt is read from its crest at 24.62 S, 80.2 E eastward to the plain with a foot of 0 and of 0.3
- **THEN** the crest has the same bits, no point is lower with the rounded foot, the flank has the same bits, the sharpest turn of the slope over 50 km from 100 km off the crest on is under half the hard foot's, and a foot of 0 gives the bits of `max(0, t)`

### Requirement: GEN-095 The default classes follow rules over the mask
The default class weights SHALL be memberships blended by smoothsteps, then normalised by GEN-093. Here `e_class` is the base elevation of GEN-096 without the hill band (GEN-098), which breaks the loop between the classes and the band, and with the ridge factor `0.5 + 0.5 r` replaced by 0.75, so that the weights do not follow the ridge noise's fine structure (GEN-097's limit on the step of `k`):
- mountains `mt = smoothstep(0, 0.4, max(core, flank))` (the membership rises over the belt's width and covers its flanks, so that the class weights change over the belt and not in one lattice step), of which high mountains `mt smoothstep(1000, 5500 m, e_class)` and mountains the rest;

Verify: A
Status: active
Source: ADR 0089 decision 3, ADR 0088/0089 accepted 2026-11-01; SPIKE-77, SPIKE-80; planner (2026-11-01): the plateau as the difference

Detail: - hills `(1 - mt) smoothstep(0.1, 0.35, max(flank, old margin, hilly))`;
- plateau `(1 - mt - hills) smoothstep(0.3, 0.6, max(plateau field, back-arc))`, so that the memberships partition 1 before the normalisation;
- the rest `1 - mt - hills - plateau`, rolling plain by `smoothstep(0.45, 0.6)` of a three-octave fBm of frequency 3.0, else plain.
Badlands and sand sea SHALL have weight 0 in the default source; class paint (ADR 0089 decision 8) or a derived source sets them. The thresholds are start values (SPIKE-80); R7 tunes them. The planet-wide check of the class shares is TEST-082.

#### Scenario: Memberships
- **WHEN** a lattice point has core 1, `e_class` 5500 m, and another has core 0, flank 0, old margin 0 and plateau field 1
- **THEN** the first holds weight 255 in high mountains and the second 255 in plateau

### Requirement: GEN-097 Amplitudes per class
Each class SHALL carry the relief driver `k`, the fine-crease floor, the carve factor (a factor on the carve's `K dt`, ADR 0089's `K t`) and the deposition's `kc`, blended by the class weights:
| Class | `k` | Crease floor | Carve factor | `kc` |
|---|---|---|---|---|
| plain | 1 | 0.2 | 1 | 1e5 |
| rolling plain | 1 | 0.35 | 1 | 1e5 |
| hills | 5 | 0 | 1 | 1e5 |
| mountains | 6 | 0 | 1 | 1e5 |
| high mountains | 7.5 | 0 | 1 | 1e5 |

Verify: A
Status: active
Source: ADR 0089 decisions 5 and 6, ADR 0088 point 1, ADR 0088/0089 accepted 2026-11-01; SPIKE-73, SPIKE-76, SPIKE-77, SPIKE-78, SPIKE-80, SPIKE-81

Detail: | plateau | 1 | 0 | 1 | 1e5 |
| badlands | 2 | 0 | 1 | 1e5 |
| sand sea | 0.35 | 0 | 0.5 | 1e5 |
- The blended `k` SHALL be tapered to 1 by `1 + smoothstep(0, 400 m, m) (k - 1)` towards the coast, with `m` the ring mean (GEN-099).
- The 99th percentile of the steps of the untapered blended `k` between neighbouring lattice points SHALL be at most 2.0 (owner, 2026-11-02: the limit applies to 99 % of the steps, not to every step); the largest step is reported, not gated. The limit is a parameter of the bake (`max_step`, default 2.0). A class paint item SHALL be feathered over at least `ceil(|delta k| / max_step)` lattice cells, so that it adds no step over `max_step`.
- The crease and detail amplitudes SHALL no longer depend on the landform driver or on the base elevation above 300 m. The erosion field's version SHALL become 3.
On seeds 1 to 5 the default source's p99 is 1.4 to 1.8 and its largest step 5.1 to 5.8 (0.4 % of the steps are over 2.0): a belt's flank changes by 0.2 to 0.3 of its core over one 40 km cell and the classes differ by 4 to 6 in `k`. Earth has 6.7 % of 40 km pairs over 2.0 (largest 5.4, p99 3.3), so the p99 form is the engine's own smoothness rule, not a realism target.
The table and the limit are start values (SPIKE-73, SPIKE-76 to SPIKE-81; `kc` from SPIKE-64); R7 tunes them on the scorecard. The planet-wide check of the step limit is TEST-082.

#### Scenario: Blended amplitudes
- **WHEN** a lattice point holds weights 128 hills and 127 mountains
- **THEN** its untapered `k` is `(128 x 5 + 127 x 6) / 255`, and at a ring mean of 0 m the tapered `k` is 1

### Requirement: GEN-098 The hill band follows the class
The hill band SHALL keep GEN-064's three octaves, weights, warped direction and coast ramp, and SHALL take the amplitude `30 + 145 smoothstep(1, 5, k) + 650 smoothstep(5, 7.5, k)` m from the untapered blended `k` (GEN-097) instead of the range zone's mountain strength. `HILL_BAND_MAX_M` SHALL become 825 m.

Verify: A
Status: active
Source: ADR 0089 decision 6, ADR 0088/0089 accepted 2026-11-01; SPIKE-80 (the hill landforms fail criterion 1 without the band), SPIKE-82

Detail: Where the class is mountains or high mountains the band SHALL be x4.5 as high (the factor is blended by the two classes' weight), its noise a ridged multifractal of five octaves (16, 8, 4, 2 and 1 km, each octave weighted by the previous one's ridge so that the ridges stay connected) in place of the three octaves, blended by the same weight, and centred (0.45 of the unit noise, its mean, is subtracted, so that the larger band does not lift the median elevation); land SHALL stay above the sea level where the base is (the shore of the continent stage is kept), not on a flat floor of 1 m (GEN-215: `land_elevation` with the band's reference depth, `CLASS_SOURCE_VERSION` 11). A cap's bounds SHALL carry the band's per-octave noise bounds at the cap: for the hill octaves as before (`HILL_BAND_MAX_M`), and where the mountain weights are not 0 the ridged octaves' bound in `[0, 1]` and the factor 4.5 (the band's maximum is `0.55 * 4.5 * 825` m, about 2.0 km, and its minimum `-0.45 * 4.5 * 825` m before the land floor), all inside the clamp of 9000 m. The curve and the factors are start values (SPIKE-80; SPIKE-101, SPIKE-102 run a: x4.5 ridged centred reaches 0.79 of Everest's 3 km relief on the base); R7 tunes them. `CLASS_SOURCE_VERSION` SHALL become 6.

#### Scenario: Band by class
- **WHEN** the band is evaluated at the same direction with `k` 1, 5 and 7.5
- **THEN** its amplitude is 30, 175 and 825 m, and its value lies in the bounds of every cap that holds the direction

#### Scenario: The mountain band
- **WHEN** the band is evaluated at 500 or more land points whose mountain and high-mountain weights sum to over 0.99
- **THEN** its value lies in `[-0.45, 0.55]` of `4.5` times the amplitude of GEN-098's curve, and its mean is within 0.05 of that amplitude of 0

### Requirement: GEN-099 The relief channels and the runtime base field
The bake SHALL compute two channels on the coupled lattice (2048 cells per face edge, about 4.9 km), as f32 with min and max per 32 x 32 block:
- the relief driver `k` (GEN-097, tapered);
- the ring mean `m`, the mean of the bake's elevation at the point and at the 8 compass points of a ring of 10 km radius (9 samples, a fixed order; the compass is east and north, east being the Z axis crossed with the direction (the Y axis at a pole), so the ring's orientation is continuous over every face edge and diagonal and a point shared by two faces has the same value on both).

Verify: A
Status: active
Source: ADR 0088 points 1 and 2, ADR 0088/0089 accepted 2026-11-01; m9-bake PR 1 computes `m` from the existing bake; SPIKE-66 (the 10 km ring; a runtime stencil breaks batch reads and bounds)

Detail: The tapered `k` is `1 + smoothstep(0, 400 m, m) (k - 1)` of the class weights' blended driver (GEN-097). The channels are computed from the direction alone (the bake's elevation and the class weights as inputs), f64 with `libm`, stored as f32, and the same bytes for any thread count. A block's range covers the points of its cells (including the shared row and column of the next block). `RELIEF_CHANNELS_VERSION` 1 (`relief_channels.rs`).
The runtime base field SHALL be `m + k (e - m)` plus `k` times the creases (above the erosion layer's grid only the octaves GEN-109's band keeps, where the layer read calls it), with `e` the bake, each term one read at the point. It is behind a switch (`ErosionField::with_relief`), off by default:
- off: `k` is 1 and `m` is not read, today's field bit for bit, its key and implementation id unchanged;
- on: the implementation id is `cpu-erosion-v1+relief`, and the inputs hash folds the channels' identity (a hash of their content), their resolution and the channels' version; the body's relief scale SHALL be 1 (the channels are of the bake as it is), else the switch returns an error naming the scale;
- the reader (`relief_lattice.rs`) interpolates the stored f32 points in f64, continuous across face edges, takes the channels' cells per face edge from the channels (a coarse planet pass and a full one read through the same code), and returns an error naming the face for a channel with a value that is not finite.

#### Scenario: One read per term
- **WHEN** the base field is evaluated for a batch of directions
- **THEN** each direction reads `e`, `k` and `m` once at its point, and the batch equals bit for bit the heights evaluated one by one (GEN-020)

### Requirement: GEN-100 Pass 1 carves each cube face on a coarse grid
The bake's first pass SHALL, per cube face:
- sample the base field (GEN-099) once per cell of 814 m (one point sample per cell);
- carve it with implicit stream power with uplift (`U / K` 20, `K dt` 0.05 times the carve factor of GEN-097), 20 steps, not to steady state; the uplift of a cell is tapered by its starting height `h` above the sea level, `smoothstep(0, 60 m, h)` of it (a coastal plain that barely erodes is not lifted by the whole 20 m: owner 2026-11-04, the coast diagnosis); the regional solve of a region bake takes its own taper, `EARTH_K5_UPLIFT_TAPER_M` (GEN-216);

Verify: A, B
Status: planned
Source: ADR 0088 point 4.1, ADR 0088/0089 accepted 2026-11-01; SPIKE-62, SPIKE-65, SPIKE-66, SPIKE-70, SPIKE-71

Note: a tier-B test is owed; the K7 chain (ADR 0119) overtook the bake plan (lead, 2026-11-14).

Detail: - breach after each route (the next fill sees the breached surface): from the leaves down, the receiver of a cell that stands higher than 0.1 % of the cell distance below it is lowered to that level, by at most `breach_max_m` for each donor that reaches it (500 m, SPIKE-101: with 50 m the carve fills the basins the hill band leaves and the layer halves the high mountains' relief; 0.62 of Everest's 3 km relief and 0.91 of the Alps' with 500 m), never an outlet (the sea and the face's border cells) and never below the sea level; an option `breach_height_scale_m` (off, 0) scales the limit from 50 m at the sea level to `breach_max_m` over that height of the receiver above it;
- keep the pits (the `keep_pits` kernel): the route runs over the filled copy, but a cell that stands below its receiver is not raised to the filled level, it only gains its uplift (`keep_pits`, on; an incise-only carve ignores it), and the face's own cells' depth below the flood of the carved heights is kept as the face's fill depth;
- keep land above the sea level (plus the flood's epsilon) whatever depth the sea outlets have;
- route with Barnes' improved priority flood (epsilon 1 mm), jittered D8 receivers (the jitter an integer hash of the GLOBAL cell and the direction, so a cell routes alike in every window that holds it) and the order from the receivers, and the drainage area by multiple flow direction (Freeman, exponent 1.1: a cell shares its area among its lower neighbours in proportion to the slope to the power 1.1, highest cells first, ties by the cell index; an outlet passes nothing on) which drives the carve while the receivers stay D8 (a D8 area imprints the grid's eight directions as staircase valleys: SPIKE-98 diagnosis, owner 2026-11-03), re-routing every 5th step; the carve factor multiplies `K dt` and the uplift (`U / K` stays 20); a height or factor that is not finite, a flood without an outlet or with an epsilon that is not positive SHALL be refused;
- not route across cube edges: each face is carved on its own grid extended by a halo of `ceil(cells / 128)` cells (at least 4) beyond each edge over the plane that continues the face, so the face's own border is an ordinary cell; the stored change keeps the halo; a reader SHALL cross-fade the faces within the halo's width of an edge (the face's own weight 1 and a neighbour's `1 - smoothstep(distance to the shared edge / halo)`, normalised; at a corner both neighbours count), so that the change is continuous across the edges and around the corners; a halo of half the face or more SHALL be refused.
The face's change is held in memory by the region bake (the face records of the legacy layer store, kind 12, are retired, ADR 0135). The constants are start values (SPIKE-62, SPIKE-65, SPIKE-66, SPIKE-70, SPIKE-71).

#### Scenario: The breach limit
- **WHEN** a basin ringed by a 400 m dam is carved for one step with the default breach and with a limit of 50 m, and with the height scaling at 2000 m
- **THEN** the dam is lowered further with the default than with 50 m, the scaled limit gives a dam between the two, and `breach_height_scale_m` is part of the layer key

#### Scenario: The uplift is tapered
- **WHEN** a plain at 3 m and a plateau at 500 m, each ringed by outlets, are carved with the taper of 40 m and without it
- **THEN** the plain is lifted by over 5 m without the taper and by under 1.5 m with it, the plateau's bits are the same with and without it, and a carve without uplift is the same with either setting

#### Scenario: The change over the shallow sea
- **WHEN** pass 1 runs on a face of a low plain beside a shallow sea, and the change is read at the cell centres and at 4 x 4 points a cell (as pass 2 reads it) wherever the base is at or below the sea level, with the taper of 40 m and without it
- **THEN** without the taper the uplift of the shore bleeds more than 2 m onto the sea points, with it the change over the sea is at most 0.01 m

#### Scenario: A small face
- **WHEN** pass 1 runs on a synthetic face of 64 x 64 cells uninterrupted on 1 thread (the reference), on 8 threads, and on 1 thread killed and resumed
- **THEN** the second and third runs equal the reference byte for byte

#### Scenario: The area is shared
- **WHEN** the routing runs on a plane falling along a diagonal, with two jitter streams
- **THEN** the receivers differ and the areas are the same bits; the area is mirror-symmetric about the diagonal, a cell off the diagonal holds more than its own cell, and the area leaving the outlets is the area of the grid

#### Scenario: One face timed (B)
- **WHEN** pass 1 runs on one face of the store at 814 m
- **THEN** its time and peak memory are reported, not bounded (SPIKE-71's about 3 min and 5.5 GB are superseded: SPIKE-98 measured about 17 to 23 minutes a face at 10 threads with the area by multiple flow direction)

### Requirement: GEN-101 Pass 2 works per tile of the layer's grid
The bake's second pass SHALL work per tile of the layer grid: 98,304 cells per face edge (101.8 m), tiles of the layout's size with the layout's halo; in the production layout (`RegionLayout::PRODUCTION`, WDEF-019) 768 x 768 core cells (128 a face edge) with a 64-cell halo (GEN-209's lake pockets). Per tile it SHALL take:

Verify: A, B
Status: active
Source: ADR 0088 points 4.2 and 6, ADR 0088/0089 accepted 2026-11-01; SPIKE-61, SPIKE-64, SPIKE-70, SPIKE-71, SPIKE-72, SPIKE-73

Detail: - the base field, evaluated on every 4th cell of the window and interpolated between by Catmull-Rom kept within the range of the four nodes around the point (the base is 86 % of a tile's cost; the stored change is taken against this interpolated window, so the interpolation error cancels in it: design.md), plus the face carve's change (read by Catmull-Rom (C1) in a face, kept within the range of the four cells around the point (a Catmull-Rom spline overshoots by up to 7.4 % of a step beside a sharp feature, which would read a one-cell channel as a levee and could put a coastal plain below the sea), since a bilinear read leaves a crease along every cell line of the pass-1 grid that the carve and the viewer would show; cross-faded within the halo of a cube edge: GEN-100);
- history: SPIKE-61 designed tiles of 3,072 x 3,072 core cells with a 128-cell halo; SPIKE-98 measured the same core as at 256 except near the edges; the production layout has the sizes above;
- a local carve of catchments up to 96 cells (1 km^2 at 101.8 m) that only incises: no fill, no breach, no uplift (the routing of GEN-100, the area by multiple flow direction);
- thermal at a critical slope of 33 degrees, perturbed by up to 25 % (an integer hash of the unordered pair of global cell ids), moving 1/8 of the excess per pass (a share over 1/8 SHALL be refused: a cell would overshoot), at most 300 passes, on active cells (the cells that moved and their neighbours: bit for bit the run over every cell); a pair over the critical difference by under 1 mm does not move (the excess would never reach 0), and a cell whose height rounding leaves unchanged wakes no neighbour; the sweep keeps a cell at or below the lowest final height of its donors; land above the sea level off the grid's border gives, any cell receives;
- one deposition sweep (on its own route, whose area is by multiple flow direction too) with `kc` (1e5 uniform while every class of GEN-097 has 1e5; per class when they differ) and `zeta` 0.5 on a route of its own on the carved and thermally settled window (the load of a cell is its donors' plus its eroded column; it fills the depression first (at most to the receiver's carved height plus half the filled drop: a closed bowl's route does not become a pillar of the bowl's fill), then `zeta` of the excess over the capacity `kc sqrt(A) S` settles, at most to the filled level plus half the drop to the receiver; what reaches an outlet leaves; eroded = deposited + exported).
- a pit spreading after the sweep (`pit_min_m` 0.5 m, at most `pit_passes` 32): a land cell whose 8 neighbours are inside the grid's border, none at or below the sea level, and all higher than it by more than `pit_min_m` rises by 0.8 of its depth below the lowest neighbour while its 8 neighbours each fall by an eighth of that rise, so the sum of the heights is unchanged; the pits are taken in cell order, the pass repeats until none is deeper than `pit_min_m` (the neighbours' fall can make a smaller one), and the border cells are never lowered; serial and deterministic.
It SHALL store the core's change against the base field (STRM-065) and checkpoint per tile, with per tile the cells that still gave in the last thermal pass (the unsettled slopes at the pass cap; the pass cap is the only bound on thermal: no wall-clock budget, which would make the result depend on the machine, CON-14). The tile grid, the halo and the tiles of a run (every land tile, or a region list) are parameters of the run; the local carve runs 10 steps without uplift, breach or fill, with the drainage area capped at 96 cells (1 km^2 at 101.8 m; the cap follows the cell size, so a coarse planet pass keeps the same number of cells), and a window's cells follow the global cell of the face's grid in the jitter and the thermal's pair hash. Every kernel SHALL be a Jacobi gather or a fixed topological sweep in f64 with `libm`. The constants are start values (SPIKE-61, SPIKE-64, SPIKE-70, SPIKE-72). The seam check is TEST-084.

#### Scenario: Thermal on active cells
- **WHEN** thermal runs on one synthetic tile of 3,584 cells a side (the kernel defaults of 100 passes of 1/16, 4 threads; the production setting is set in `Pass2Params::standard`), an upland and a steeper one
- **THEN** it keeps the mass, gives the bytes of the run over every cell, evaluates at most 5 % (upland) or 25 % (steeper) of the cells of the full run, and takes 5 s on the reference machine for the upland (the test bounds the time by ADR 0087's loaded margin; the cost grows steeply with relief: see the design)

#### Scenario: The base is sampled sparsely
- **WHEN** the base of a window is sampled every 4 cells and interpolated, on 1 and on 8 threads
- **THEN** the bytes are equal, the value at a node is the field's, and between the nodes it is within 5 m of a field of amplitude 550 m and wavelength over 20 cells and always within the range of the four nodes around the point (so a cliff does not put a coastal plain below the sea)

#### Scenario: The pass-1 change is read smoothly
- **WHEN** the pass-1 change is read at the centre of a cell and just before and after it, along each axis
- **THEN** the value at the centre is the cell's, and the slope before equals the slope after to 3 % (a bilinear read does not)

#### Scenario: The read stays in range
- **WHEN** the pass-1 change holds one cell of -100 m among zeros and is read at points around it
- **THEN** every read lies between -100 and 0 m

#### Scenario: Pits are spread
- **WHEN** a land with pits of 3 to 70 m (two adjacent, one beside the border, one beside the sea) is spread with a threshold of 0.5 m, and a tile of the synthetic planet is run
- **THEN** no pit over 0.5 m is left, the sum of the heights is unchanged to 1e-9, the border and the sea cells keep their bits, the same input gives the same bits, a pass count of 0 moves nothing, and no one-cell pit over 0.5 m is left in the tile's core

#### Scenario: A bowl's fill is not a pillar
- **WHEN** the deposition sweep runs on a closed bowl of 80 m in a plateau
- **THEN** what was eroded is deposited or exported to 1e-9 and no cell of the bowl rises by 60 m or more

#### Scenario: Incise only
- **WHEN** pass 2's local carve runs on a synthetic tile with a closed basin
- **THEN** no cell ends higher than its input, and the basin is not filled

### Requirement: GEN-110 Pass 1 keeps the drainage area of its final route
Pass 1 SHALL return, with the face's change, the drainage area of the face's own cells from the last route of its carve (by multiple flow direction, GEN-100) as one byte a cell: `round(8 log2(area / cell area))`, so 0 is a cell's own area, one step is a ninth more area, and 255 is 2^31.9 cells; a larger area is stored as 255. The face's change SHALL be the same bytes with and without the area, and the codes the same bytes on any thread count (CON-14). The area serves the viewer's ground materials and detail; it is not an input of pass 2.

Verify: A
Status: deprecated
Source: owner 2026-11-04 (planner inbox #58.3, M9 plan I5a(c)); GEN-100; legacy chain: retires with the one bake path (ADR 0135, accepted), whose channels are GEN-208's and STRM-088's; retired with the legacy chain (ADR 0135, S-Erosion-8 E3, change o9-legacy-removal): pass 1's area byte; the region bake's drainage plane is GEN-208's, the discharge Q

#### Scenario: The area codes
- **WHEN** pass 1 runs on a synthetic face on 1 and on 2 threads, with and without the area
- **THEN** the change is equal in both, the codes are equal on both thread counts, a cell with nothing above it has code 0, and some cell has at least 8 (an area of two cells)

### Requirement: GEN-111 Pass 2 keeps the deposited depth of its core
Pass 2 SHALL return, with the core's change, one byte plane over the core: the depth deposited as a square-root code, `round(12 sqrt(m))` of the depth in metres (0 to 451.6 m; the step is 0.10 m at 0.3 m, 0.12 m at 0.5 m, 0.17 m at 1 m and 0.53 m at 10 m, so the material thresholds of 0.3, 0.5 and 1 m are resolved; from 449.8 m on it is stored as 255, which decodes to 451.56 m; owner 2026-11-05, after the linear 1 m form of 2026-11-04):

Verify: A
Status: deprecated
Source: owner 2026-11-04 (planner inbox #58.3, M9 plan I5a(c); the one-plane, 1 m form chosen on the sizes); GEN-101; legacy chain: retires with the one bake path (ADR 0135, accepted), whose channels are GEN-208's and STRM-088's; retired with the legacy chain (ADR 0135, S-Erosion-8 E3, change o9-legacy-removal): pass 2's deposit plane; the region bake's is GEN-208's, K7's deposited depth

Detail: - deposited is the deposition sweep's rise plus thermal's gain, `max(0, z_final - z_thermal) + max(0, z_thermal - ref)`, `ref` the base plus the pass-1 change where it is positive (a raise by uplift or a filled pit is not a deposit);
- the depth removed is not stored: a reader derives it as `max(0, deposited - change)` with the layer's change at the cell (`removed_depth_m`); it is exact where pass 1 did not raise the cell, short by the raise where it did (15 % of mountain land and 35 % of hills in seed 14's samples), and clipped where the deposited depth is at the code's end (451.6 m); on a cell that only gained material the derived removal is at most half a step of the code plus half a step of the change (0.21 m at 1 m of deposit; the change is stored in steps of 0.25 m), so a rock or scree mask must threshold above that, not at `> 0`;
- the plane SHALL be the same bytes on any thread count.
It serves the viewer's ground materials (soil and scree where deposited, rock where the change is deep and little is deposited).

#### Scenario: The deposited depth and what is removed
- **WHEN** one synthetic tile is run with a face change of -30 m, of +10 m and with none
- **THEN** the plane holds deposits in places and none elsewhere, the codes are 0 for 0 m, 12 for 1 m, 255 from 449.8 m (decoding to 451.56 m), strictly increasing with a step of at most 0.11 m at 0.3 m, 0.12 m at 0.5 m, 0.18 m at 1 m and 0.56 m at 10 m, the round trip is within half a step in the square root, and the depth removed that is derived from a cell's deposited depth and change is never negative and is at most the pass-1 raise (zero where pass 1 did not raise) away from deposited minus change, within the code's step

### Requirement: GEN-102 Cap bounds read the layer's pyramid
The field's height bounds over a cap SHALL take the layer's part from the layer's min/max pyramid (STRM-066), narrowed over a small cap by GEN-203:
- the nodes the cap reaches, widened by 4 cells (2 for the stencil, 2 for the cross-fade at a cube edge), on every face it touches; a node wholly inside is taken whole;
- below the 32-cell blocks only for a cap of at most 8 cells' radius, down to nodes of 2 cells;
- a cap that reaches more than 36 tiles takes the layer's global range;
- the layer adds the product of that range and the coast fade's interval over the cap's base elevation (GEN-113).

Verify: A
Status: active
Source: ADR 0088 points 3 and 8, ADR 0088/0089 accepted 2026-11-01; SPIKE-82, SPIKE-83 (the steep classes plan to level 18 with no capped tile, 2.5-4 us per lookup)

Detail: With the relief channels on the bounds SHALL also take:
- the channels' range `[k_min, k_max, m_min, m_max]` over the cap: the union of the ranges of the blocks the cap touches, from a pyramid of the block ranges (a node wholly inside the cap is taken whole), and for a block the cap only touches the min and max of the lattice points of the nodes of 2 cells it touches;
- the base `m + k (e - m) + k detail` over the intervals of `e`, `m`, `k` and the detail (products of intervals, a sound bound that ignores the correlation of `e` and `m`);
- the planet-wide bound `max|1 - k| max|m| + k_max (max|e| + max|detail|)`, from `(1 - k) m + k (e + detail)`.
Because each pyramid level holds the range of the levels below and of the nodes, the bounds of nested caps SHALL nest (LOD-012). The plan check at production parameters is TEST-083.

#### Scenario: Sound and nested
- **WHEN** 20,000 random caps of radius 1e-6 to 0.01 rad over a synthetic layer are bounded, rims and face edges included, each with a nested cap inside it
- **THEN** every sampled height lies in its cap's bounds, and each inner cap's bounds lie within its outer cap's (within LOD-012's slack)

### Requirement: GEN-203 Cap bounds over a small cap are tight
Over an interior cap at most 4 cells wide, the eroded field's height bounds SHALL bound the base, layer change, and pinned detail (GEN-187) on fixed grids widened by their slope bounds (Detail), intersected with earlier ranges (GEN-016, GEN-102, GEN-187), taking every qualifying grid so bounds hold and nest (LOD-012). Wider caps keep earlier ranges, save the crease band's blend (Detail). In a world with relief recipes (GEN-230) every cap's bounds SHALL also bound the crease share and local relief by the proven per-term bounds (Detail), each term's range holding 0 over any cap the bounds use (ADR 0144 point 4).

Verify: A
Status: active
Source: S-Erosion-7 E1 (GEN-205), lead 2026-12-02 (S-Erosion-6 E4: tight LOD height bounds, owner 2026-12-02), ADR 0028 point 3, ADR 0074, GEN-102, GEN-187, LOD-008, LOD-012; ADR 0144 point 4 (accepted, owner 2026-12-17), `results/e1-step0b.md` section 2 (the proven bounds; 0 points over them in about 13 M evaluations), owner 2026-12-18 (B3: the stamp range from the pack's manifest), GEN-230, GEN-232, GEN-233

Detail:
- the box is the cap's face coordinates widened by 2 per radian (`FACE_LIPSCHITZ`) in cells; interior means 3.5 cells of the layer from the face's edge, and 3 lattice cells at the low edge and 4 at the high edge for the bake (no cross-fade, no ghost, no clamp);
- the grids are the multiples of a spacing in cells (not grids of the cap): the base 1/4, 1/8, 1/32, 1/128 and 1/512 (a box of at most 24 spacings), the layer 1/4, 1/8, 1/32 and 1/128 (the same), and for a box of at most 4 cells the range of the cells of the reads' 4 x 4 windows (the smoothed read lies within its window, not within the four cells around its point) (a tile of level 16 on a bake of 102 m cells has a box of 3.9 cells, of level 17 1.9, of level 19 0.5); the 4-cell limit is the layer's and the pin's, the base's own is its 24 spacings of the 1/4 grid, 6 lattice cells;
- the base read's slope is at most `C1_SLOPE_IN_FACE` (1.875: 1.5, the largest sum of the Catmull-Rom derivative's weights, times 1.25, the largest sum of the row weights) times the largest difference of adjacent samples along each axis in its window; only the C1 base (the eroded field's) takes the grids, the terrain field's bilinear base keeps its range;
- the field's change lies between the plain and the smoothed read (a weight in [0, 1]), the smoothed read's slope is at most the largest difference of two touching cells, so the extremes of both reads at the grid points, widened by `READ_SLOPE_FACTOR` times the spacing, hold the blend (no weight is read);
- the layer read's slope is at most `READ_SLOPE_FACTOR` (4) times the largest difference of two touching cells of its window: a monotone cubic's slope is at most 2 times its segment's difference, the harmonic slope's partials sum to at most 1.6 (peak 1.5908), and 2 + 2 (4 / 27) 4 1.6 = 3.9;
- the pinned term over a box that meets at most 2 x 2 layer cells and at most 8 squares of a grid of 1/8, 1/16, 1/32, 1/64 or 1/128 cell: per square the detail's range (the cap's amplitude intervals times the noise bounds over the cap that holds the square, radius `(pi / 4)(1 + w^2) sqrt(2) s / n`, `w` the tangent of the far corner's face angle) less the bilinear interpolant's extremes at the square's corners, the union over the squares, the grids' ranges intersected; the centre details are read as the field reads them (GEN-187); a box meeting more than 2 x 2 cells, up to 5 x 5 (6 x 6 centres), has no squares and takes the least and greatest centre of the cells it meets and the cells beyond them (`cap_hull`; a point's interpolant is the blend of the four centres round it);
- the crease band's blend `(1 - s) a + s b` takes the extremes at the corners of the intervals of its share, the plain and the banded detail, for every cap that reaches the blend (the share is nondecreasing in the base elevation);
- with a recipe table: the crease share `1 - f` times the pinned term takes the extremes at the corners of the share's interval over the cap (from the interval of `B + L`) and of the pinned term's range; the relief term `F f R` lies in the relief's range `[-neg, pos]` (both `>= 0`), since `F f` lies in `[0, 1]` and the range holds 0; the safety net's result lies between the drawn height and `h_pre`, both within the bounds;
- the relief's range over a cap is `[-N, P]`, `N` the largest `sum_i s_i neg_i` over `0 <= s_i <= s_max_i`, `sum_i s_i <= 1` (a fractional knapsack, exact: terms by descending `neg_i`, filled greedily), `P` likewise with `pos_i`; `s_max_i` is the upper bound of recipe `i`'s share over the cap from the cap's driver intervals (`CapDrivers`), `neg_i`, `pos_i` its response-scaled range over the cap (stamps: the exemplar cover of the cap's cells, `stamp_cap_bounds`; noise: the table below); never wider than `[-max_i neg_i, max_i pos_i]`; `LOCAL_RELIEF_BOUNDS_VERSION` enters the bounds' version (#2104, S-Erosion-10 E2); the sum runs over the recipes that can weigh in the cap; a recipe counts unless the cap's node-product ranges (from a pyramid of node ranges, as GEN-102's) prove its weight 0; with no proof every recipe counts; the test nests (LOD-012): an inner cap's set is a subset of the outer's; a cap where the upper bound of `B + L` is at or under the sea has `f = 0` and no relief;
- the per-term bounds at response 1, each range holding 0 (a band limit or a faded term only removes terms):

| term | bound `[-neg, pos]` |
|---|---|
| gradient noise | `[-N, N]`, `N = 1.9173` (1.85 x 1.036354, the maximum over the fraction and every corner's gradient choice, rounded up) |
| basis perlin | `[-N, N]` |
| basis billow `2 sqrt(n^2 + 0.01) - 0.9` | `[-0.7, 2 sqrt(N^2 + 0.01) - 0.9]` = `[-0.7, 2.9399]` (rounded up) |
| basis ridged | `[-(2 sqrt(N^2 + 0.01) - 0.9), 0.7]` = `[-2.9399, 0.7]` (rounded up) |
| fBm octaves with damping and warp | `A x 2 x sum_o a_o x inv_norm x [lo, hi]` of the basis (damping in (0, 1] scales a term toward 0; the warp moves the point only) |
| gullies of depth `G` | `[-0.6587 G, G]` (`2 sqrt(0.03 / 1.03) - 1`; the wave lies in [-1, 1], the share is at most 1) |
| stamps | at a point `sqrt 3 / sqrt(sum_f w_f^2) x A x [min e, max e]`, `[min e, max e]` the family's manifest range (GEN-233, holding 0), `w_f` GEN-230's face weights; over a cap the largest factor it reaches: `sqrt 3` inside a face, `sqrt 6` within the cross-fade band of a cube edge, 3 at a corner (a bilinear read lies within its texels; a face's `sum wt e / sqrt(sum wt^2)` over 3 taps with `sum wt = 1` is at most `sqrt 3` times the extreme; the faces' variance-preserving blend multiplies by `sum w_f / sqrt(sum w_f^2)`) |
| recipe blend | `sum_i s_i r_i [-neg_i, pos_i]`, `s_i >= 0`, `sum s_i <= 1`, `r_i` in [0, 1]: within `[-max_i neg_i, max_i pos_i]` |

- the point's `A_neg = sum_i s_i r_i neg_i` is the shore band's input (GEN-234);
- GEN-203's width scenarios below hold for a world without recipes; a world with recipes reports the widths of its caps (TEST-242).

#### Scenario: Small caps
- **WHEN** random caps of 1e-7 to 1e-3 rad, on face edges and at a cube corner too, are bounded over a synthetic bake and layer of a world without recipes, each with caps inside it
- **THEN** every sampled height lies in the bounds, the inner bounds lie in the outer's within `MONOTONE_SLACK_M`, and the median bound of a 6 m cap is under 5 m wide

#### Scenario: Caps a few cells wide
- **WHEN** caps of 0.35 to 1.9 layer cells (boxes of 1.1 to 6 cells) are bounded over a synthetic bake and layer of a world without recipes, with caps inside them, and the pin's hull is asked for boxes of up to 4 cells and beyond
- **THEN** the hull holds every centre a read in the cap blends and is refused beyond 4 cells, every sampled height lies in the bounds, the inner bounds lie in the outer's, and a cap of 0.6 to 1.27 cells is at most 0.8 of the width main had before

#### Scenario: The slope constants
- **WHEN** the partials of the harmonic slope are swept and the cubic read's slope is taken over adversarial 4 x 4 stencils
- **THEN** the partials sum to at most 1.6 and the slope is at most `READ_SLOPE_FACTOR` times the largest touching difference

#### Scenario: The relief's bounds
- **WHEN** random caps of 1e-7 to 1e-2 rad, at cube edges and corners too, are bounded over a synthetic bake and layer with noise and stamp recipes, each with caps inside it, and the relief is sampled at 10^6 points
- **THEN** every sampled height and every relief value lies in its bounds (0 points over), every term's range over every cap holds 0, and an inner cap's bounds lie in the outer's within `MONOTONE_SLACK_M`

### Requirement: GEN-204 The live flood of a lake over edited ground
`flood_edited` SHALL add to a lake the local cells of the mask grid that are under the lake's level on the live surface `B + L`, were touched by an edit (the live and the baked surface differ by more than 0.01 m), and are 4-connected to the lake's baked water through added cells, within the box of each edit's reach, across the edge of a cube face too. Ground no edit touched SHALL never be added, so sub-level rim notches stay dry. The flood SHALL be a pure function of its inputs in a fixed order (CON-14), and stop at 2^20 cells or 2^23 reads saying so (`FloodOverlay::truncated`, a warning of `refresh_flood`).

Verify: A
Status: active
Source: Lead 2026-12-03 (E5 follow-up, option A2), REND-065, GEN-167, CON-14
Detail:
- the surface below the stamp stages is `field_below_items` (the walk of `upstream` while `item_revision` is not 0); the live surface is the field with the items
- seeds are the baked wet cells with a dry 4-neighbour inside a box, walked in (face, row, column, lake) order; a cell takes the first lake that reaches it in that walk, and a lake that rejects a cell (above its level) does not keep another lake from taking it (a cell is visited once per lake)
- a step over the edge of a face goes to the neighbouring face's cell (the cell centre's direction, mapped back); a box is made on every face the disc reaches; the reads of the scan of the boxes and of the surfaces count against the cap
- `LiveLakes` serves the baked water, the flood and the commit's bowl whole (`bowl_at`, GEN-167) as one `LakeMaskSource`; replacing the flood drops it, so an undone edit dries the bay; the bowl cells above the level are no flooded cells: the water producer keeps a bowl cell wet only where the live surface is under the lake's level (REND-065)

#### Scenario: A bay and a notch
- **WHEN** a bay is dug beside a lake and an unedited sub-level notch lies next to it
- **THEN** the bay is flooded from the lake's edge, the notch stays dry, and a pit the lake does not reach through edited cells stays dry

### Requirement: GEN-205 The layer is read smoothed away from water
The erosion field SHALL read the layer's change as `plain + w (smoothed - plain)`: `plain` is GEN-188's read, `smoothed` the 4 x 4 cubic B-spline, both cross-faded across cube edges. The bilinear cell weight `w` SHALL be 0 on water and its 1-cell ring (within 3 centre distances of a wet cell), rising by smoothstep to 1 at 6. A cell is wet on baked lake water, bowl, or rim, or where sea ground reaches water (Detail). With relief recipes (GEN-230) the sea wet test SHALL read `h_pre` on the plain read, matching the zero-relief world's weights bit for bit.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E1), S-Erosion-6 D3 (owner, 2026-12-03: C+, e3p to main) and D1 bar 4, ADR 0133 (accepted, owner 2026-12-05; amends ADR 0122 point 1), SPIKE-149 (e3p, the bench windows), GEN-187, GEN-188, GEN-203, CON-14, CON-28 to CON-30; ADR 0144 point 6 and its consequences (accepted, owner 2026-12-17: GEN-205's wet test changes for the unpinned land term), `results/e1-step0.md` (a) (the drawn surface in the wet test moves 267-936 weights of 20,000 on the coast; `h_pre` moves none), GEN-230, GEN-234
Detail:
- `smoothed` is `kernel_read`: positive weights summing to 1 (it lies within the 16 cells' range and reproduces a plane), C2, a centre reads `1 4 1` of its row and column (not exact), its slope along an axis at most the largest difference of two touching cells (so `READ_SLOPE_FACTOR` bounds `w` blended reads); `ErosionLayer::change_pair` gives both reads from one stencil;
- the cell weights are made per block of 32 x 32 cells from the wet cells of the block and 6 cells around it: a smoothstep of the nearest wet cell's centre distance between 3 and 6, adjacent cells differing by at most 0.5;
- the weights are kept in a memo shared by the fields of one world (`WaterHalo`), stored as f32 so a read is the same whether the memo held it;
- a failed read stores nothing and gives NaN with the field's error;
- a cell is wet by the baked lake mask where the mask has water at its centre, a cell of a lake's bowl (the basin up to the spill, GEN-167) or a cell of the rim of a bowl (a cell with a bowl cell among its 8 neighbours, across a cube edge too): the cells GEN-206 floors (its zone is inside the bowl, and its rim is inside the bowl's 8-neighbours, so the wet set holds every cell the floor binds on); a source with no bowl answers the water for the bowl;
- the mask is the commit's (`LiveLakes::base`); the live flood is not read (GEN-204): the flood is decided on the drawn surface, so flood, tint and water read one surface, and a halo made from it would move heights beyond an edit's footprint (CON-29); `WaterHalo::new` refuses a source that holds the flood (`LakeMaskSource::holds_live_flood`);
- the mask and the layer share one grid: `with_water_halo` refuses a mask whose cell count is not the layer's, so no line of water falls between layer cell centres;
- a cell is a candidate at the sea where the lowest of the base plus the faded plain change at the cell's centre and its four corners (a read of the base and one of the layer a point, no surface; the corners of a block are read once) stands at or under the sea plus the margin: the estimate rules a cell out, it does not make it wet;
- a candidate is wet where the plain surface (the base, the pinned detail and the faded plain change, no halo weight) at one of its five points stands at or under the sea plus a quarter of the margin; the surface at the centre is the estimate (the pinned detail is 0 at a layer cell centre; within 3 cells of a cube edge, where the layer cross-fades, it is read) and a corner's is read only where that corner's estimate is within the margin;
- in a world with a recipe table the plain surface of the wet test is `h_pre` on the plain read: the base, the crease share's pinned detail and the faded plain change, without the relief; the relief never moves ground across the sea (GEN-234), so a direct read is wet exactly where `h_pre` is under the sea, and the falsifier count below cannot change; the margin's `fine_share` stays an over-estimate, since the crease share `1 - f` is at most 1;
- a block's weights are made from the wet flags of the cells of its own block and its eight neighbours, each block's flags tested once and kept in the halo's memo (a block at a face edge tests its whole window); the weights are the same bits either way, and a test that fails in a neighbour's cell fails the blocks that read that neighbour's flags;
- the quarter of the margin is the room for the detail between the five points, where a pixel can dip under the sea while the points do not; ground that stands more than that above the sea at its points is dry, however deep the stored change cuts below the base there (a trench of an alpine valley is not a shore);
- `margin = 1.5 * max(k, 1) * fine_share * amplitude_m(e_hi + (e_hi - e_lo), fine_carve(slope_factor, landform))`, where the factor 1.5 is the slack for the coarse octaves' residual under the pin and for a slope break the stencils do not see, and the margin is under 10 m on flat ground at the coast;
- `k` is the relief factor (GEN-099, 1 without the channels; the base is `m + k (e - m)` with the channels on), `fine_share` about 0.09 (the fine octaves' share of the crease amplitude: the term's extreme and the interpolant's together), `amplitude_m` the field's amplitude (ADR 0098), and `landform` the landform at the centre;
- `e_hi` and `e_lo` are the highest and lowest base of the five points (one more rise over the cell), and `slope_factor` is the larger of the factor of the base's rise over the cell and the factor of the bake's stencil at the centre of the block that holds the cell (kept in the halo's memo, at most 16,384 blocks);
- the margin is an estimate, not a bound, and a cell it rules out wrongly would draw smoothed ground under water (the second test cannot make a cell wet that the estimate rules out): TEST-189's falsifier counts pixels that are wet by a direct read and have a halo weight over 0, over the four bench regions and cliff coasts of 5 to 300 m, and the count is 0; the bound over a cap (GEN-017) takes the cap's highest base and steepest slope, reaches sea + 60 m on a coast and left the bench's coast window unsmoothed, the dead zone of the old rule;
- the weight is made only where it can matter: not where the coast fade is 0, nor where the two reads agree bit for bit (outside the layer's tiles);
- the height bounds hold the blend by holding both reads: the layer's range over a cap is the range of the cells the reads lie between, and the tight range takes the extremes of both reads at its grid points widened by the slope (GEN-203); no bound reads the halo;
- the keys carry the layer read version, the halo's version, and, where the layer is read smoothed, whether the halo has lakes and their identity (`LakeMaskSource::identity`, which every source answers: a commit's id); the plain read has one key whatever halo it was given and in whatever order of the calls; the halo's version is a version pin of the stage catalog (`water_halo`);
- a block the estimate certainly marks dry costs one bounds query, not its window's wet tests: no lake in the window (`LakeMaskSource::lake_free_box`, false for a source that cannot tell, so a certificate is never a guess) and the lowest of the base plus the faded change over a cap round the window above the sea by more than the largest margin a cell of the window can have (the amplitude at the cap's highest base and a rise more, at the steepest slope factor); it weighs 1 at every cell;
- a block within 7 cells of a face edge, one whose bounds cannot be read, and one over a lake source that does not certify (`LiveLakes` never does) are made in full;
- the halo's reads of the base, the layer and the lakes go straight to the field's own source, not to a batch's gathered footprint: a block is made once, whoever asks first, and kept (the same bits at any thread count);
- the baked lakes are read a block at a time: `LakeMaskSource::window_flags` returns the water and bowl flags of the window a block's wet tests read (the block, 6 cells round it and one more ring for the rim), and the wet tests read the flags; each answer is `lake_at` and `bowl_at` of that cell, bit for bit, so the weights do not change;
- a source that holds its lakes by tile (`CommitLakes`, `MultiLakes`) takes the lock of its mask cache once for each tile the window meets, and the default of the method reads the cells one by one;
- a cell the window does not hold (beyond the face's edge, or a window that failed to read) is read one by one, as before, and fails where its read fails;
- a cell beyond a face's edge is read where its centre lies on the neighbouring face, its face coordinate clamped to 1.5, half a face beyond the edge (only a face under 24 cells an edge, a test's, reaches it);
- the memo holds at most 32 shards of 512 blocks of 1,024 f32 (4 KB each: 16,384 blocks, about 67 MB), and the wet flags at most 2,048 blocks of 1,024 bytes a shard (65,536 blocks, about 67 MB more; about 135 MB in all when full), and starts a shard over (clears it whole) when it is full, so it never grows past that however long the flight; a block made again has the same bits; the size holds the blocks a pose reads at once (a pose of about 10,400 blocks makes each block once);
- a thread keeps its last block so that a tile takes the memo's lock once, not once a height;
- the cost of a cold shore place is measured in a perf window (CON-20), not stated here;
- rivers are out of scope (`--rivers on` is deprecated): the smoothed read draws river beds away from water as it draws every other ground; the bake's G-SURF gate (GEN-154) keeps measuring the plain read (GEN-188), the read the runtime draws on water;
- the tests read the plain surface through `ErosionSwitch::plain_read` and `WorldTerrain::with_erosion_switch` (hidden test hooks; no world sets either);
- `ErosionField::with_plain_read` reads GEN-188's read alone (no smoothing, no halo; its keys differ): the surface the tests of the stored samples are made on;
- the bench's bake and `ErosionSwitch` carry the halo; a world with lakes gives it the baked mask, any other the sea alone; the 6 m creases of SPIKE-149 are not ported;

#### Scenario: Away from water
- **WHEN** the field with a layer, in a world without recipes, is read away from any water, at random directions and at cell centres
- **THEN** the height is the band's height plus the faded smoothed change bit for bit, and at a cell centre the base plus the faded smoothed change

#### Scenario: At and beside water (S-Erosion-6 D1 bar 4)
- **WHEN** a field with the halo of a lake is read on the half-cell grid over and around the lake
- **THEN** on the water and its 1-cell ring the height equals the plain read's field bit for bit, from 8 cells out it equals the smoothed field's, and between them the difference to the plain read is the weight's ramp (reported by cell distance)

#### Scenario: No step and no overshoot
- **WHEN** the field is read at pairs of points 1e-7 cells apart across the ramp, a cell line and a cube edge, and over caps of a tenth of a cell to a few cells over the checkerboard layer of +-100 m cells
- **THEN** no pair differs by a millimetre, and every height lies in the cap's bounds

#### Scenario: Any order, any thread count
- **WHEN** a batch of heights beside a lake is read on 1 and on 8 threads
- **THEN** every height equals the single read, bit for bit

#### Scenario: The wet test in a world with recipes
- **WHEN** the halo weights of a world with recipes are made at coast and lake-zone cells, with the relief term on and with it 0, with the crease share's pin on
- **THEN** every weight is the same bits in both

### Requirement: GEN-206 K7 keeps the rim of a lake above its level
K7 SHALL keep the rim of each lake above its level: a cell in no lake's zone (an H1 cell that is a lake's water, ring or bowl) with a cell of lake l's zone among its 8 neighbours has the floor l's effective level (GEN-219) plus 0.376 m, except in the H1 cell of the spill of an overflowing l and except a cell of a lake's bed (GEN-214). At the end of the pass a rim cell under its floor is raised to it; every other cell is K7's result bit for bit.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E4: bowls and rims; the day-1 attribution put 66 % of the rim cells under their level in K7's carve), owner 2026-12-02 (deep cuts are a fault), GEN-167, GEN-176, TEST-183, TEST-190; lead 2026-12-04 22:55 (the freeze of version 1 left ledges up to 53 m high, the owner's flight, frame-1675: the floor binds after the pass); owner 2026-12-06 (S-Erosion-8 E4, option B), GEN-214
Detail:
- The floor is a function of the cell and the lakes alone; whether it binds on a cell is the bed's (GEN-214), a function of the cell set, so for one cell set and one K7 layout tiles agree (CON-30).
- After the 0.25 m rounding of the stored change no rim cell stands under its lake's level unless it is a cell of a bed.
- the floor is the level + 0.25 m (the epsilon of TEST-183) + 0.125 m (half the 0.25 m rounding of the stored change) + 1 mm (the f32 error and the tie of the rounding), so the stored surface is more than 0.25 m above the level; a cell beside two lakes takes the greater floor
- no floor on a cell of a zone: water, ring and bowl cells keep their surface, so a bowl is not lifted to its level (the flat-dry guard of TEST-190)
- a cell in another lake's bowl (its zone, or its dry shore margin) is no rim of the lake whose water lies beside it: the rim census (TEST-183, TEST-199) does not judge it against that lake, since GEN-206 floors the cells in no zone only (a cell of another lake's zone is no rim by the first sentence) and the two lakes of a cascade meet at a dam cell of one zone; the census reads the bowl label, which is broader than the zone: it also skips another lake's dry shore margin cells (coast, after GEN-214: 7 such cells in 2 lakes stand 0.31 and 1.33 m under the neighbour's level; before it the lakes did not touch)
- no floor on a cell of a lake's bed (GEN-214): the bed beside the zone is under the level and joined to the water, and a wall on it would hold the water at the zone edge (frame 34611); the writer restores such a cell to K7's value before the floors bind, and the floor stays on every cell the bed does not hold (a cell under the level that the guards of GEN-214 cut off)
- K7 carves the rim as it carves any cell; the floor binds after the pass (`max(K7's result, floor)` on a floored cell) and no stage reads it: a floor changes no cell but the cells it raises, and fixes none; the lift of a cell is the depth of K7's result under its floor and no more (version 1 of these rules froze a floored cell at its start surface and left a band of cells standing up to 53 m above their carved neighbours, frame-1675); `k7_tile_floored` takes the floor as a function of the face's local cell, `k7_tile` has none and gives the bits of before; a dry gully K7 carved through the rim under the floor becomes a closed pit just outside it (the stage's pit count reads the raised surface) and the lift is not booked in the sediment ledger
- K7 reports the pre-floor value of every core cell a floor raised (`K7Result::raised`), so the writer can restore a bed cell
- the zones and levels are the producer's (`lakes_from_hydro`); a tile whose window and the cells round it touch no zone has no floor; the L tile's key carries the version of these rules (`RIM_FLOORS_VERSION`, 5: version 3 added the holes of GEN-209 and the sea floor of GEN-210, version 4 the bed of GEN-214, version 5 the effective level of GEN-219), so a store made before them is refused
- rivers off; with rivers on a channel cell (a cell the burn lowered or a cell of a line) is not raised: it keeps the burn's cut (the river mouth of TEST-183's split)

#### Scenario: A rim cut by the carve
- **WHEN** a tile is baked whose surface has a valley cut past a lake's rim
- **THEN** the cells round the lake's zone stand at or above the level plus 0.25 m, except the cells of the lake's bed, which keep K7's value, and no cell of the zone is raised

#### Scenario: K7 with floors
- **WHEN** K7 runs on a tile with floors, with none, and in two tilings
- **THEN** a floored cell is its floor where K7's result is under it and K7's result otherwise, bit for bit; no floor, and a floor under K7's result everywhere, give `k7_tile`'s bits; and a smaller tile whose window holds the rim reads the same rule

### Requirement: GEN-209 A cell under the level that joins the lake's water or is closed in by its bowl is bowl
The bake SHALL make a cell wet of lake l when it is a cell of l's bed (GEN-214), and bowl of l when it lies in a piece of ground that no mask holds, that l's bowl alone closes round and that is at most `POCKET_MAX_CELLS` (55) cells across, for its cells under l's level. The lowest id takes a cell two lakes reach. A cell the pocket rule adds is not wet (GEN-167). Open pieces and cells above the level keep their status. Every read of a pocket lies within a halo of 64 cells, which the writer requires, so on one stored surface the mask windows and the threads agree (CON-30).

Verify: A
Status: active
Source: Lead 2026-12-05 (S-Erosion-8 E4: bowls without holes; the owner's frames 23074, a hole in a bowl at -37.2424, -162.442, and 34611) and 2026-12-06 (a flood from the bowl at the level, bounded by the halo; no third rule), GEN-167, GEN-163, TEST-199; owner 2026-12-06 (option B: the flood is the bed of GEN-214, set-wide and wet), GEN-214
Detail:
- cause: a cell under the level in no zone, past the 1-cell rim floor of GEN-206, was bowl nowhere, so the water pass drew no water there; the cells that joined the water under the level are now the bed of GEN-214 (wet, no reach limit beyond the cell set), which also covers the cells the 64-step flood added (every one of them joins the water)
- the pockets (`close_pockets`): the pieces of the window's unmasked ground (8 neighbours; the masks are the zone, the dry shore and the bed) are labelled; a piece is closed when it touches no edge of the window and every cell beside it is the bowl of one lake
- a closed piece is filled whole, for its cells under the level, when it is at most 55 cells across either way; a pocket under the level that no path under the level joins to the water (a depression behind a ridge that the bowl closes round) is such a piece
- a piece between the bowls of two lakes, a piece touching the edge of the window and a piece wider than 55 cells stay dry; cells at or above the level never change status, so the tint (REND-070) and the mask above the level are as before
- the writer needs a halo of 64 cells (`HOLE_HALO_CELLS`: the reach holds the pocket, its ring and their shore margin) and refuses a tile whose halo and `LBake::holes` disagree (on below 64, off at 64 or more); the halo is in the tile keys, so a holes-off bake never shares a key with a holes-on one
- `holes` is named, never derived: the production layout (`RegionLayout::holes`, halo 64) has it on; only a test layout or a fixture with a halo under 64 sets it off explicitly, and the writer refuses a halo under 64 with it on, so no layout loses the pockets silently
- the mask reads the stored surface: K7 runs on every tile first, then the effective levels and the floors' correction (GEN-219), then the bed is flooded over the stored pre-floor surface of the cell set, then each tile's mask is made on the stored (0.25 m) `B + L` of all the tiles
- a cell of no baked tile has no height and the pockets and the bed stop there
- so the bowl is a function of the stored data, as the census reads it
- the water section of a tile depends on the stored cores of the cell set (the bed) and of the tiles within 64 cells (the pockets); a bake writes the commit's tiles together (`bake_l` takes the commit's whole tile set; a partial list masks against missing cores), and for one K7 layout the bowl is the same at any thread count and schedule (a cell of a tile a bake leaves out has no height); a different K7 tile layout or halo is a different K7 world (ADR 0119) and gives a different surface and bowl
- a flood or a pocket stops at the edge of a cube face (the cells beyond hold no height): a bed or a pocket on a face's edge is not filled (a known limit; the bench regions lie inside a face)
- a flood or a pocket stops at the edge of the commit's cell set as well: a region edge cuts a bed and a pocket (ADR 0136 point 7); on the bench (the E3 build) the cuts shift the wet label in up to 1,912 cells and the bowl label in up to 742, as far as 137 cells from a cut, the stored core in up to 23 cells, and the effective levels of one or two lakes a cut by at most 0.027 m, with no change of a drop to a playa (TEST-208, `lanes/digest/sprints/S-Erosion-9/e5-bed-seam-gen219.md`), and a bed whose only zone lies across the edge is lost whole; the stitch across commits is GEN-218
- the bowl cells the pocket rule adds are dry in the mask (only a cell of the zone or the bed under the level is wet, GEN-167); the water pass draws water on them where the ground is under the level
- E1's halo (GEN-205) reads the bowl as wet: the bed's cells and the cells the pockets add, and a ring of one cell round them, are read plain, not smoothed (cells under the level only)
- GEN-207's connected bowl (parked on `spike/e5-bowl-connected`, a runtime rule over cells of the baked bowl) is not in the specs; the bed is its bake-side form
- the L tile's key carries the rules (`RIM_FLOORS_VERSION`, 5)

#### Scenario: A hole in a bowl
- **WHEN** a corridor under the level runs from a lake's water through the bowl and out past its edge for 100 cells, a chain joined to it through corners, a small and a tall pocket the bowl closes round, and a pocket outside the margin lie under the level
- **THEN** the corridor's cells and the chain are wet bed cells to their end; the small pocket is bowl and dry in the mask; the tall pocket (wider than 55 cells) and the pocket outside the margin are not bowl; and every mask-window halo of 64 or more on one stored surface gives the same bowl

### Requirement: GEN-210 K7 keeps land above the sea outside a lake's zone
K7 SHALL keep the land above the sea: a cell in no lake's zone whose base `B` is above the sea level has the floor sea level plus 0.376 m, except a cell of a lake's bed (GEN-214). At the end of the pass such a cell under its floor is raised to it (the greater of this floor and a rim floor binds); a channel cell keeps the burn's cut; every other cell is K7's result bit for bit.

Verify: A
Status: active
Source: Lead 2026-12-05 (S-Erosion-8 E4: dry inland cells with `z` at or under 0 on the bench; the attribution put families 1 and 2 on K7's rounding and carve of low land), GEN-206, TEST-200; owner 2026-12-06 (S-Erosion-8 E4, option B: the sea floor never lifts a lake's bed), GEN-214
Detail:
- The floor is a function of the cell, its `B` and the sea level alone; whether it binds on a cell is the bed's (GEN-214), a function of the cell set, so for one cell set and one K7 layout tiles agree (CON-30).
- With rivers off, after the 0.25 m rounding no stored such cell stands at or under the sea level unless it is a cell of a bed.
- the floor is the sea level + 0.25 m + 0.125 m + 1 mm, GEN-206's margin over the sea level, so the stored surface is more than 0.25 m above the sea
- land is `B` above the sea level; a cell with `B` at or under it keeps K7's result; water, ring and bowl cells of a zone keep their surface (a lake under the sea level is none); a cell of a lake's bed keeps K7's value (the pad the floor made at 34611 lifted a bed of -6.3 to -1 m to 0.38 m)
- K7 carves as before and no stage reads the floor; the floor changes no cell but the cells it raises and fixes none; `k7_tile_floored_sea` takes it as a function of the face's local cell, `k7_tile_floored` has none and gives the bits of before; the writer restores a bed cell to K7's pre-floor value (`K7Result::raised`, GEN-206)
- a pit of K7 inland that the floor fills leaves a flat hollow: the cells stand at the floor and the hollow's depth is its rim's height above the sea minus 0.376 m (deep alpine pits above the sea are GEN-120's keep-pits, not this rule's)
- the floor is not booked in the sediment ledger (as GEN-206's is not); it guarantees the stored surface `B + L`, the plain read: the runtime's smoothed read away from water (GEN-205) is not bounded by it
- the H1 cell of the spill of an overflowing lake is exempt as under GEN-206: the outlet stays as K7 makes it
- a tile no lake touches has the floor on every cell; a bake without the floors has none, and its key is marked as GEN-206's is

#### Scenario: Land under the sea
- **WHEN** K7 leaves land cells outside every zone at or under the sea level
- **THEN** each stands at the floor unless it is a cell of a lake's bed, a cell of `B` at or under the sea and a cell above the floor are K7's bits, a river's cell keeps its cut, and a smaller tile reads the same rule

### Requirement: GEN-211 K5's regional solve reads the climate and rock drivers
The region bake's regional solve (K5) SHALL read per regional cell the erodibility of the lithology and the vegetation raised to the preset exponent `K5_K_EXPONENT`, the uplift `U / K` at K 1 and the discharge weight of the climate, as the carve reads them (GEN-123, GEN-127, GEN-129). A spec says so (`k5_drivers`) and its identity carries it, so a commit with the drivers never reads as one without; the production bake always has them.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E1), owner 2026-12-05 (D1: hard bars on M1 and rims) and 2026-12-06 (q = 0.25, the basin bar at most 25.0 %; one global or preset constant, no per-region normalisation, CON-30; looks come from authoring drivers), SPIKE-153, GEN-123, GEN-129, WDEF-019
Detail:
- the exponent is one global preset constant (the Earth preset, in `runoff::constants_identity`, `RUNOFF_VERSION` 2); 0 is the uniform K of 1 bit for bit, 1 the full K of the legacy chain; no per-region value and no floor on the weight; the preset is 0.25 (the owner, 2026-12-06, option C: D1's M1 closed-basin bar relaxed from 23.97 % to at most 25.0 % with the p95 depth bar of 600 m kept, so the rock's hardness reads a contrast of about 1.8: K 0.19 to 2.04 reads 0.66 to 1.19)
- the weight enters as the discharge: `route_weighted` starts every cell with the area `w dx^2`, so the routed area is `Q = sum(w dA)` and the stream power reads `Q^m`: an arid cell erodes less by `w^m`, which is what the runoff of the climate says (SPIKE-153: the hills' 10 km relief p50 108.1 -> 60.4 m comes from the weight alone, K alone gave 135.1 m and the uplift alone 113.3 m)
- the uplift is not scaled by K when given (`Drivers::uplift`), so a wide K spread leaves the soft rock low and the hard rock high; K5 has no deposition to fill soft-rock lows (ADR 0112), and the M1 window's closed basins rise with the exponent (S0, seed 15: q 0 23.35 %, 0.05 23.57 %, 0.1 23.77 %, 0.15 23.91 %, 0.25 24.48 %, 0.5 25.97 %, 1 29.66 %; main 23.97 %): the bar of D1 (23.97 % at the sprint's start, 25.0 % since the owner's decision) reads a missing process, not a wrong K; the preset 0.25 reads 24.48 % and 533 m
- the uniform solve stays for a spec without the flag (the fixtures); a bake refuses a spec whose flag and rock disagree; stores baked before are `stale` (the identity word)

#### Scenario: Arid against humid
- **WHEN** the regional solve of one base runs with a discharge weight of 0.07 and with 2.0
- **THEN** the arid solve lowers the surface by under 0.7 of what the humid one does

#### Scenario: The exponent 0
- **WHEN** the solve runs at the exponent 0 with a varying K and at any exponent with K 1
- **THEN** the surfaces are equal bit for bit, at 1 and at 8 threads

### Requirement: GEN-112 The runtime read of the erosion layer
`ErosionField::with_layer(layer, sea_level)` MAY add the stored layer (STRM-065) to a relief field; without the call the field is today's, bit for bit:
- it switches the crease band of the bake on (GEN-109) and needs no relief channels (without them the base is the lattice read at `k` 1, `m` unread);
- the layer's change is the stored change with the fill plane of the commit's channel records added back (GEN-213, STRM-089), and the pyramid (GEN-102) and the commit's range hold that sum;
- the height is the base (the relief base with the channels) plus the layer's change (read as GEN-205 sets) times the coast fade (GEN-113), not scaled by `k`;

Verify: A
Status: active
Source: S-Erosion-7 E1 (GEN-205), ADR 0088 point 5 as amended by ADR 0100 (the runtime read is C1, with the coast fade and the cube-edge cross-fade; owner 2026-11-04), ADR 0098, ADR 0099; m9-bake PR 6

Detail: - the change is GEN-205's read of the cell centres: the monotone C1 read (GEN-188) on water and its shore (exact at a centre, within the four cells around the point), the smoothed read away from it (within the sixteen cells of its stencil), reading the neighbouring tiles' cells, clamped at a face edge and cross-faded over 2 cells with the neighbouring face's read; a tile the layer lacks is 0;
- the fine detail is pinned to the cell centres (GEN-187).

#### Scenario: Off and zeros
- **WHEN** the call is not made, or the layer holds only zeros
- **THEN** without the call every height equals the relief field's to the bit; with zeros it is the band's field with the pinned detail (GEN-187), on both bases

#### Scenario: The read
- **WHEN** the change is read at cell centres, at random points, along cell lines and across tile seams, and a tile of the layer is absent
- **THEN** on the plain read (and on water and its shore) a centre reads its stored value and every read lies within its four cells' range (the smoothed read: GEN-205); the one-sided slopes at a knot agree, a cell of an absent tile counts as 0, the stencil reads the neighbouring tile's cells, and a batch of heights equals the single reads' bits

#### Scenario: The cube edge
- **WHEN** a layer that is a smooth function of the direction is read within 1e-9 rad either side of every cube edge and around every corner
- **THEN** the reads differ by under a millimetre, where one face's clamped read alone steps by about a cell's change

### Requirement: GEN-113 The coast fade of the layer
The layer's change SHALL be multiplied by a smoothstep fade of the bake's elevation `e`: 0 at or below the sea level, 1 from 3 m above it. The sea level is the one `with_layer` is given (the definition's). The fade follows `e`, not the relief base `m + k (e - m)`, and the bounds take its interval over the cap's base elevation.

Verify: A
Status: active
Source: Owner 2026-11-04 (the coast remedy, I5c), ADR 0100; m9-bake PR 6

#### Scenario: Coast and order
- **WHEN** heights are read over land, over the first 3 m above the sea level and over the sea
- **THEN** land adds the change, a point at elevation `e` inside the first 3 m adds the fade's share of it, the sea adds none, and the change is not scaled by `k`

### Requirement: GEN-114 The keys of a layered field
A field with the layer on SHALL fold the layer's identity, the sea level, the fade's width and the read's version into its inputs hash, and its implementation id SHALL gain `+layer` over the band's. The field's version SHALL NOT change. `with_layer` SHALL be refused after the crease band, and the relief channels SHALL be refused after the layer; without the channels the id is `cpu-erosion-v1+band+layer` (v2 over the C1 base).

Verify: A
Status: active
Source: ADR 0098 consequence (the id and the hash change when the band is on), ADR 0100; m9-bake PR 6

#### Scenario: Keys
- **WHEN** the layer, its sea level or the call order changes
- **THEN** the inputs hash differs, the implementation id gains `+layer`, the version is unchanged, the ids differ with and without the channels, and the refusals name the problem

### Requirement: GEN-170 The channel graph as compact arrays
The bake SHALL keep the segments of H1 as compact arrays built before the discharges are released: per segment its first cell and vertex count, per vertex the direction of the step into it, the routed discharge `Q_w` as a `u16` on a log scale and the bed level as an `i16` count of 0.5 m.
- The `Q_w` code is 0 for none, else steps of equal ratio from 1e-4 to 1e7 m3/s; a read is within 1.94e-4 of the stored value and K7's burn reads the dequantised value, so the burn and the drawing use one width.

Verify: A
Status: active
Source: Architect 2026-11-10 and 2026-11-11, item 15 PR 7

Detail: - The bed level is the running minimum of the H1 surface along the segment, rounded down: the stored bed is never above the surface.
- Per segment, the vertex ranges under a lake's water are kept (the lake entry before a range, the spill cell at its end): the producer's pieces.
- An H1 cell one step outside a face resolves across the cube edge as the graph joins it; a corner quadrant has none.

#### Scenario: Chains and codes
- **WHEN** a hydrology's graph is built
- **THEN** every chain equals the routing's, every `Q_w` is within the step and every bed does not rise downstream

### Requirement: GEN-148 K7 runs on the base read, with the channels burned in
K7 SHALL start a tile from `B + C1(regional change)`, `B` read at every cell of the window (no stride) and the regional change read by a C1 read of the regional grid, burn the channels in, run the breach of pass 1 at the local grid, then the incising carve, thermal, the deposition sweep and the pit spreading, and report the change against `B`.
- The burn-in SHALL lower the cells of the 8-connected line along each segment to the segment's level profile, interpolated linearly, and SHALL NOT raise a cell.

Verify: A
Status: active
Source: A3 sections 3.1 to 3.3 and 12.1 (G-SURF), briefing item 11, inbox #104; the runtime read in the gate: lead, 2026-11-15 (external review F3)

Detail: - The pits (land cells with a fill depth of at least 0.5 m) SHALL be reported after each stage: the start, the burn-in, the breach alone, the incision, the whole pass.
- A dam across a channel SHALL be a pit before the burn-in and SHALL NOT be one after it.
- The result SHALL be the same bits on any thread count.
- The stored change SHALL read back at the centres of the cells as the bake's surface (before quantisation) and within half a step of `QUANT_STEP_M` after.
- The difference of the runtime's `B + R(L)` (`R` the plain read of the stored change, GEN-188's monotone cubic, the read the runtime draws on water, GEN-205) and the bake's `C1(z)` at the vertices of the store lattice SHALL be reported (maximum, 50th and 99th percentile, the nodes over 0.25 m, their positions, and the two other readings: `B` plus the retired clamped `C1(L)`, and the clamped read of the composed `B + L`). G-SURF is the gate at the centres of the local cells, where the bake defines its heights (owner, 2026-11-09): 0 before quantisation, at most half a step after. The vertices are the diagnostic G-SURF-I (GEN-154): 192 of 28,900 nodes (0.66 %) are over 0.25 m after quantisation on the prototype tile, maximum 2.55 m; reported, the clamp stays.
- The runs of `examples/k7_region` (the pit shares and the G-SURF numbers on a tile of the prototype region) are measurements, not gates; the gates are the tier-A tests.

#### Scenario: K7 on a tile
- **WHEN** a tile of a small planet with a valley, a dam across it and a channel along its axis is run through K7, with and without the channel, on 1 and 2 threads
- **THEN** the dam is a pit at the start and is not one after the burn-in, the channel's cells are at its profile, the bits do not depend on the thread count, and the stored change reads back at the cells' centres as the bake's surface

### Requirement: GEN-155 The sediment balance SHALL be the same under every partition the pass has
The deposition's balance per catchment SHALL be reported term by term, and the totals and the per-catchment terms SHALL not depend on how the region is partitioned.
- `catchment_terms` SHALL return for every catchment of the sweep's own route its outlet, cell count, eroded, raised and exported volumes and the relative residual of `eroded - raised - exported`; `catchment_balance` SHALL be the sum of those terms.
- The compact cube and the masked cube SHALL give the same catchments, the same terms (bit for bit, the residual included) and the same heights; the cells outside the landmass SHALL be left alone.

Verify: A
Status: active
Source: A3 section 6.7 G-SED, inbox #116

Detail: - The whole sediment pass SHALL give the same heights and report on any thread count, on a region that thermal cuts into more than two pieces.
- The sums of the terms SHALL match the eroded column read from the heights and the rise read from the volume change (relative 1e-9); the catchments, grouped by outlet, SHALL add up to the whole (1e-12) with the identity under 1e-9 in each group. This is the accounting of a cut along the divides, not a cut of the pass.
- The partition varied is stated in the test; a spatial cut of the pass is not built (open).

#### Scenario: a compact landmass under three partitions
- **WHEN** a corner-cap landmass of a sphere of 24 cells a face edge is carved for two rounds and the sediment pass runs on the compact and the masked cube, on 1, 3 and 8 threads, and its catchments are grouped by outlet id modulo 2, 3 and 5
- **THEN** the terms, the heights and the report are the same bits under the first two partitions, and under the third the groups' totals add up to the whole's with the identity at most 1e-9 in every group

### Requirement: GEN-160 K7 floods with the canonical flood by a parameter
K7 SHALL, with `canonical_flood` on, flood with the canonical flood (cells visited by level, then cell id; A3 section 6.4) in its pit statistics, its incising carve and its deposition sweep, and with it off SHALL give the bits of the plain-flood K7.
- The default pass 2 (`deposit_on_own_route`, `carve` with its default rules) SHALL be bit for bit as before.
- K7 SHALL give the same bits on any thread count with either setting.
- The change of the stored `L` against the plain flood SHALL be reported (cells changed, maximum, share over 0.25 m).

Verify: A
Status: active
Source: A3 section 6.4, inbox #114

#### Scenario: a tile with a chain beside two outlets
- **WHEN** the pit statistics and the deposition's surface are read on a flat chain between two sea cells, and K7 runs on a small tile with the plain and with the canonical flood
- **THEN** the plain statistics count the chain's lifted cells and the canonical ones none, the plain K7 equals the digest taken before this change, and the canonical K7 is the same bits on 1 and 2 threads

### Requirement: GEN-182 K7's tile layout is part of its definition
K7 SHALL be defined over a fixed tile grid of each cube face (ADR 0119): the face's `n x n` cell lattice cut into square tiles of `tile` cells an edge, tile `(ti, tj)` covering the cells `[ti x tile, (ti + 1) x tile) x [tj x tile, (tj + 1) x tile)` (the grid origin is the face's cell `(0, 0)`), each solved in a window of its core plus a halo of `halo` cells on every side. The layout SHALL be a pure function of the face lattice `n`, of `k` and of the profile, never of the request order, the region asked for, the thread count or the schedule:

Verify: B
Status: planned
Source: ADR 0119 (owner, 2026-11-12); architect D119 item 1

Detail: - `tile` divides `n`, is a multiple of the base stride (4) and is more than twice `halo`; `halo` is at most `n / 8` and, for a tile with channels, at least `DISC_RADIUS_MAX` plus the smallest profile carry (GEN-169), so that the halo holds the trench disc and the profile's carry; K7 SHALL refuse a layout that breaks any of these, naming the parameter;
- the layout's values (current value: `TileGrid` and `K7Params` as built; 128 halo cells at the decision) SHALL be inputs of K7's key, with the width law and the flood rules; a different layout is a different generator definition, a new key and no reuse of results; a change of tile size or halo is a generator change with a re-bake, never a free setting;
- for one layout, input set and version, K7's result SHALL be bit-identical under any thread count, schedule, order and worker assignment (CON-14, CON-30), and no tile's result SHALL depend on which other tiles were asked for. This is K7's result: a tile's change after pass one, floors included. What the region writer stores is not K7's result alone: the floors re-applied for the effective levels (GEN-219) and the bed's restored cells (GEN-214) in a tile's change and core, the lakes' effective levels and drop-to-playa status and the levels of the basin tables, and the water section of its record are functions of the stored data and of the commit's cell set (ADR 0136 point 4); a commit is a store directory of its own and the tile key carries no cell set.

At a region edge: a region SHALL be the union of whole tiles of the canonical grid, and K7's result for a tile SHALL be the result the same tile has in any other region or in the planet; a region edge adds no tile border, no halo of its own and no outlet. At a coast: cells at or below the sea level (a key input) are the outlets of a window, are neither lowered nor carry (GEN-169, GEN-176), and a window that holds sea runs the same rules as one that does not. At the window's border: the border is an outlet of the window's flood and the cells within `halo` of it are not part of the tile's result. At a cube-face edge: the halo past the face edge is the extended plane of the face (as built); how the tiles of two faces agree there is NOT yet defined and SHALL be settled with the face-seam work (REND-063) before any planet bake; the architect decides whether K7 results at face edges are canonical before then.

K7 is not validated against an unpartitioned reference (ADR 0119 point 4): CON-08's partition-invariance and border-agreement checks are replaced, for K7, by the tier B execution test (TEST-130) and the seam gate G-SEAM.

#### Scenario: One layout, many schedules
- **WHEN** K7 runs on one layout with 1, 3 and 8 threads and two schedules
- **THEN** every tile's result is the same bits

#### Scenario: A region
- **WHEN** a region is baked for a set of whole tiles and the same tiles are baked as part of a larger region
- **THEN** K7's results of the shared tiles are the same bits (the record's re-applied floors, restored bed cells, the lakes' effective levels and drops and its water section may differ where a bed, a pocket or a drain crosses the region's edge: GEN-209, GEN-218)

#### Scenario: A different layout
- **WHEN** the halo or the tile size changes
- **THEN** the key changes and no stored result of the other layout is reused

### Requirement: GEN-156 The stored change L of the K7 chain is measured as kind 13 records
The measurement SHALL encode the core of the local change L of every 1,024-cell tile of the prototype region, from K7 with the channels burned in, as kind 13 counts streams and report the bytes per land cell, the spread over tiles and the extrapolation to an Earth-sized body.
- A stream SHALL decode to every cell within half a quantisation step (0.125 m) of L.
- The extrapolation SHALL name its land-cell count and say that the region is one area, not a global figure.
- The measurement SHALL NOT decide a store format; gate G-STORE is not closed by it.

Verify: D
Review: the measurement table of `openspec/changes/l-store/design.md`, judged by the architect (A3 section 12.1 gives G-STORE as a numeric gate)
Status: planned
Source: A3 section 10 (G-STORE), inbox #106 step 2

#### Scenario: the prototype region
- **WHEN** `k7_region 200 8 store` is followed by `l_measure`
- **THEN** the report lists every tile with its bytes and land cells, the pooled, median and highest bytes per land cell, and the Earth-scale size at the pooled and at the highest rate, with a round-trip error of at most 0.125 m

### Requirement: GEN-154 G-SURF is gated at the cell centres and the vertices are reported as G-SURF-I on the stored change
The surface gate SHALL read the plain read's `B + L` (GEN-188, GEN-205) against the bake's surface at the centres of the local cells with `L` as the store keeps it, and SHALL report the lattice vertices as G-SURF-I without gating them.
- The gate at the centres SHALL hold: at most 1e-9 m before quantisation and half a quantisation step after.
- The stored change SHALL read back as the quantisation the gate uses (`round(L / step)` in `i16` counts times the step).

Verify: A
Status: active
Source: A3 section 12.1 (G-SURF, G-SURF-I), owner 2026-11-09, inbox #105 step 3; the runtime read in the gate: lead, 2026-11-15 (external review F3)

Detail: - G-SURF-I SHALL report the 50th, 95th and 99th percentile and the maximum of the difference at the vertices, the share over 0.25 m, the vertices and those over 0.25 m by the bake's local step height (up to 5 m, over 5 m up to 20 m, over 20 m), the largest quotient of the difference and the step height, the spatial concentration (the bins of 64 cells with vertices over 0.25 m against the bins with vertices, and the most in one bin).
- G-SURF-I SHALL also report the error against the local base slope (the difference over the largest rise of `B` across one cell, over the vertices whose rise is at least 1 m: 99th percentile and maximum, and their number) and the overshoot of the runtime read beyond the range of the four composed cells (maximum and the vertices over 0.25 m).
- The gate SHALL read `L` with the plain read (GEN-188), the read the runtime draws with on water (away from water it draws the smoothed read, GEN-205); the bake's own surface keeps the clamped C1 read as the reference.

#### Scenario: a smooth tile, with and without a burnt channel
- **WHEN** K7 runs on a small tile and the gate is read
- **THEN** the centres hold, every vertex is in one step class and one bin, the percentiles are ordered, and a core of change encoded as a kind 13 stream decodes to the gate's quantised values

### Requirement: GEN-164 H0 read from a stored bake equals the in-memory H0 at cube edges and corners
H0 read from a stored bake SHALL equal the in-memory H0 within the store's quantisation step at the cells of a cube edge and of a cube corner: the height of an H0 cell is the C1 read of the field at the cell's centre, the rainfall and temperature the bilinear read, with samples beyond a face edge taken from the face it meets.
- The production block codec is lossless, so the step is 0 and the two reads SHALL be equal bit for bit on every cell, every edge cell's stencil reaching over its face edge.
- A block the store does not hold SHALL make the read an error, never a placeholder.

Verify: A
Status: active
Source: Architect 2026-11-10 (item 3's stored-field read), GEN-139, GEN-107

#### Scenario: A stored bake across the cube edges
- **WHEN** a 16-cell bake in blocks of 4 is stored and the H0 cells of a 12-cell face edge are read from the store and from the in-memory bake
- **THEN** every height, rainfall and temperature of the 864 cells, 6 x 44 edge cells and 24 corner cells included, has equal bits, and a read from an empty store is an error

### Requirement: GEN-107 C1 read of the bake and the field cpu-erosion-v2
A reader of directions SHALL give the bake's elevation by a C1 interpolant (`read_elevation_c1`): the separable Catmull-Rom blend (tension 0.5, with the capped tangents of GEN-215 where they act) of the 4 x 4 lattice samples around the position, in `f64` on the stored `f32` elevations, rounded to `f32` once (a ghost node is the neighbour's `f32` read). A lattice point SHALL read as its own stored sample, with the weight-zero nodes not read. Nodes beyond a face edge SHALL be the bilinear read (`read_direction`) of the direction of the extended face coordinates, that is the neighbour face's own samples (the third face's at a cube corner).

Verify: A
Status: active
Source: Owner 2026-11-03 (pyramid blocks), inbox #50, E2b probe, ADR 0027, ADR 0028

Detail: The read SHALL be a pure function of the direction, so a point on a face edge or at a cube corner reads the same bits whichever adjacent face's coordinates it was given in, on any thread count and in any batch. Across a cell edge inside a face the slope SHALL be continuous (its jump far below the bilinear read's); across a face edge the jump SHALL be reduced, not removed. The reader's version (`READER_C1_VERSION`) and known answers SHALL be pinned. The blend takes capped tangents at steps near the datum (GEN-215, `READER_C1_VERSION` 2).

The field `cpu-erosion-v2` (`HeightFieldKind::ErodedC1`, selected by `world.height_field`) SHALL be the eroded field of GEN-017 with its base read by `read_elevation_c1` (also in the slope stencil), under its own implementation id and version (`EROSION_C1_VERSION`), with a key family apart from `cpu-erosion-v1`, which SHALL stay unchanged. Its `height_bounds` SHALL contain the height of every direction of the cap (also rounded to `f32`): the scanned window SHALL grow by the stencil and the neighbour ghosts, the sample range and the largest lattice step SHALL be taken over every scanned face together, the range widened by 0.28125 of itself on each side (the overshoot of the blend) and the step multiplied by 2.25 in the slope bound. The determinism manifest SHALL list the field's heights at every face's edges and corners.

#### Scenario: Lattice points
- **WHEN** lattice points on faces, edges and corners are read, with a stored -0.0 among them, and a bake of one cell is given
- **THEN** each reads the bits of its stored sample (the sign of a zero kept) and the one-cell bake is refused, naming the resolution

#### Scenario: Slope continuity
- **WHEN** the slope jump across cell edges inside faces and across face edges is measured for the C1 and the bilinear reads
- **THEN** the C1 mean jump inside a face is below 5 % of the bilinear's and across a face edge below 50 %

#### Scenario: Same bits from either face
- **WHEN** points on the 12 edges (including near the corners) and the 8 corners are read from the coordinates of each adjacent face
- **THEN** the directions with equal bits read equal heights, and the others differ by under a millimetre

#### Scenario: Bounds
- **WHEN** random caps, caps on edges and corners, caps in the last cell before a face edge over a lattice whose neighbour face is 7,000 m higher, and caps over a lattice with spikes and steps are bounded
- **THEN** every sampled height, also rounded to f32, lies within the bounds, and the blend's overshoot stays below 0.28125 of the sample range

#### Scenario: Determinism
- **WHEN** heights are read singly, as a gathered batch and on 1, 2, 4 and 7 threads
- **THEN** all bits are equal, and the known answers and the versions are the pinned values

### Requirement: GEN-115 The field bake can sample the class source
`global::class_sample(seed, d, inputs)` SHALL be the global-coarse sample at `d` whose elevation is the class source's (`BakeInputs::base`, GEN-096 and GEN-098), clamped to the legacy range:

Verify: A
Status: active
Source: owner 2026-11-04 (planner inbox, change `field-bake-class-source`); ADR 0088, ADR 0089; depends on GEN-096 and GEN-098 of the m9-bake change

Detail: - the continent value is the legacy sample's, bit for bit, and the shore (elevation above 0) is the legacy one;
- the temperature and the precipitation are the legacy climate formula over the class source's elevation;
- `bake_blocks_sampled` and `bake_block_sampled` bake any pointwise field into blocks; a block is the same bytes on any thread count and block size (CON-14); the legacy entry points are those functions over `sample(seed, d)` and give today's bytes;
- the class source's band is read through the class tables, so a change of its amplitude or shape is a parameter, not another code path;
- the read set of the legacy generator (GEN-013) is unchanged: a bake that takes the class source carries the source's identity in its key (STRM-073) beside the seed, and `GLOBAL_VERSION` and the implementation id stay the legacy generator's because the key tells the two apart.

#### Scenario: The class sample
- **WHEN** 1,500 directions over the sphere are sampled with the legacy and the class field
- **THEN** the continent values are equal bit for bit, the sign of the elevation (land or sea) is equal at every point, the class elevation is `BakeInputs::base` as f32 and differs from the legacy one by more than 1 m over most land, the temperature is the formula's at the class elevation and the rain within 1 mm

#### Scenario: Blocks
- **WHEN** the 24 blocks of level 1 (4 cells) are baked from the class field on 1 and on 4 threads
- **THEN** the bytes are equal and the legacy sample of a direction is unchanged

### Requirement: GEN-139 The coarse hydrology routes the whole planet as one graph across the cube edges
H0 SHALL route the six cube faces as one graph of cells: a cell inside a face has its 8 neighbours, a cell on a cube edge has the axis neighbour of the face it meets (the cells along a shared edge pairing 1:1 and the relation symmetric), and no diagonal crosses an edge or a corner.

Verify: A
Status: planned
Source: SPIKE-105 §12 F6, inbox #97 item 2 (owner D1, 2026-11-08), GEN-138

Detail: - The routing SHALL be one priority flood from the outlets over the whole graph (pop order by height then cell id), the receiver of each cell the steepest descent on the filled surface by great-circle distance, and the drainage area the true cell areas (GEN-138) summed along the receivers; the area at the outlets SHALL equal the area of the sphere (relative error under 1e-9) and every cell SHALL drain to an outlet.
- A catchment that reaches a cube edge SHALL continue on the face it meets as one catchment; the result SHALL be the same bits on every run and thread count (CON-14).

#### Scenario: H0 across the cube edges
- **WHEN** graphs of 4, 12 and 33 cells a face edge are walked and a planet that falls away from a sea cap is routed twice
- **THEN** the graph is connected and symmetric, exactly the cells on a cube edge have a neighbour on another face, the areas sum to the sphere, the outlets hold the whole area, no cell drains nowhere, the widest catchment spans at least four faces, and the two runs are the same bits

### Requirement: GEN-141 The round kernels make a catchment's round a function of its inputs
The routing SHALL offer two rules, off by default and a key byte only when on: the multiple-flow-direction area clipped to the D8 catchment (a cell shares its area among its own catchment's lower neighbours only, so the area at a catchment's outlet is the sum of its members' true areas), and a flood that visits cells by (level, cell id) with no FIFO queue.

Verify: A
Status: active
Source: A3 §6.2 to §6.4, inbox #98 step 1, ADR 0112 (accepted for the prototype, owner 2026-11-11)

Detail: - A carve SHALL be able to visit a round's cells one catchment after the other (either catchment order); the result SHALL be the same bits as the region-order carve (G-ROUND), with today's rules and with the round rules.
- With both rules off the routing and the carve SHALL be today's, bit for bit; pass 2 SHALL refuse the rules.
- A catchment routed alone is NOT required to equal its part of the region routing: a cell on a flat may be first reached from a neighbour in another catchment. Routing locality is gated as the tile-partitioned route against the whole-region route (G-PART).

#### Scenario: the round kernels
- **WHEN** lands of ridges and of terraces are routed with the clip and carved for 20 steps one catchment after the other in both orders
- **THEN** the outlet of every catchment holds the area of its members, the carve is the region-order carve bit for bit, the default rules give today's routing, and a land without flats routed catchment by catchment alone equals the region routing

### Requirement: GEN-142 The round solver runs a catchment's round from its key inputs
The round solver SHALL route the region once per round under the round rules (GEN-141) and then run the breach and the implicit sweeps of every catchment from that catchment's key inputs alone (its members, their receivers, `A_d`, distances, taper and surface), on any number of threads in any order.

Verify: A
Status: active
Source: A3 section 6.2, inbox #98 step 2, ADR 0112 (accepted for the prototype, owner 2026-11-11)

Detail: - The result SHALL be the bits of the whole-region carve with the same rules (G-ROUND), on any thread count (G-DET).
- A catchment's round SHALL be unchanged when the surface outside its members changes (G-LOCAL).
- A catchment's members SHALL be listed in the order of `Routing.order` restricted to the catchment (the depth-first walk of the donors from the outlet in cell-id order: the `cut` order), a function of the cell ids and the receivers. The catchment-round key SHALL hash the members in that order and every carve parameter the round reads (the round rules' local clip, GEN-162, included); a round run on the same members in another order, or under another such parameter, SHALL NOT be a key match (architect, 2026-11-10 and 2026-11-11).

#### Scenario: the round solver
- **WHEN** lands of ridges and of terraces, on the uniform and the physical cell metric, are solved for 4 rounds of 5 steps on 1, 3 and 8 threads, under the default parameters and the variants (pits filled, incise only, height-scaled breach, no taper, no uplift)
- **THEN** every cell equals the whole-region carve with the same rules bit for bit, and every catchment, run in reverse order from inputs gathered from a surface whose other catchments are replaced by garbage, gives the same bits as the region carve; the key of a catchment changes when any parameter the round reads is flipped and when its members are taken in another order

### Requirement: GEN-143 The partitioned route equals the resident route
The partitioned route SHALL cut the region into tiles and compute, under the round rules (GEN-141), the filled levels, the receivers and `A_d` such that they are the bits of the resident route (`route_rules`), for any tile size.

Verify: A
Status: active
Source: A3 sections 6.5 and 6.6, inbox #98 step 2, ADR 0112 (accepted for the prototype, owner 2026-11-11)

Detail: - A tile's flood SHALL be a function of the tile's heights and outlets and of the values its neighbours offer across the tile border; a tile evaluated with inputs seen before SHALL be answered by the memo.
- The area SHALL be the cell's own plus its donors' shares added in the order of the donors' (level descending, cell id), whatever order the cells are finished in.
- The partitioned route SHALL refuse the clip to the receiver, a tile under 3 cells and, on a cube grid, a tile that does not divide a face edge; it takes a mask (GEN-144); runoff weights and the area cap are not supported.
- An edited surface SHALL give the resident route of the edited surface (G-PART), and SHALL flood only the tiles whose inputs changed.

#### Scenario: the partitioned route
- **WHEN** lands of ridges and of terraces, on the uniform and the physical cell metric, are routed in tiles of 8, 13, 24, 72 and 100 cells, with the clip local and off
- **THEN** the filled levels, receivers, `A_d` and order equal the resident route bit for bit; routing the same surface again floods no tile; routing it after a raised ridge cell and a lowered pass floods fewer tiles than a fresh build and equals the resident route of the edited surface

### Requirement: GEN-144 The kernels route the six cube faces as one grid
The kernels SHALL run on `Grid::cube`: the six faces as one grid whose neighbours join across the cube edges as in H0 (GEN-139), with the sphere's areas and distances.

Verify: A
Status: active
Source: A3 sections 4.1, 6.1 and 6.2, inbox #98 step 2, GEN-139, ADR 0112 (accepted for the prototype, owner 2026-11-11)

Detail: - A catchment that crosses a cube edge SHALL be one catchment; with the clipped area the outlets SHALL hold the area of the sphere (relative error at most 1e-9).
- A cell SHALL have its four axis neighbours (across an edge when it leaves its face) and its diagonals only inside its face; the neighbour relation of the axis neighbours and their distances SHALL be symmetric.
- The partitioned route and the round solver SHALL equal the resident route and the whole-region carve bit for bit on the cube grid and on a landmass of it (a mask with the coast ring as outlets).
- The full-size run (`examples/landmass_region`, 3,072 cells a face edge) is a measurement, not a gate; the gates are the tier-A tests.

#### Scenario: a cube sphere
- **WHEN** a sphere of 24 cells a face edge with a land sloping to a sea cap across several faces is routed with the round rules, resident and in tiles of 6, 8 and 12 cells, and carved for 2 rounds
- **THEN** receivers cross cube edges, the outlets hold the area of the sphere, the partitioned route equals the resident route, the round solver equals the whole-region carve on 1 and 4 threads, and the same holds on the landmass with the open sea masked out (the outlets hold the area of the active cells)

### Requirement: GEN-146 A re-solve of an edit is the solve of the edited definition
The round solver SHALL take the drivers of the carve (a class carve factor, an uplift per cell, the runoff weights) and equal `carve_rock` with the same drivers bit for bit (G-ROUND).

Verify: A
Status: active
Source: A3 sections 5.4, 6.5 and 12.1 (G-EQ, G-INC, G-BASIN), inbox #100 step 3, ADR 0112 (accepted for the prototype, owner 2026-11-11)

Detail: - A memoised solve (the partitioned route with memoised tile floods, and a memo of catchment rounds keyed by the member cells and the key inputs) SHALL equal the solve of the same definition without a cache bit for bit (G-EQ), for an edit of the surface, of the runoff weights and of the drivers.
- A solve of an unchanged definition SHALL flood no tile and carve no catchment; an edit SHALL carve fewer catchments and flood fewer tiles than a fresh build, and a change of the runoff alone SHALL flood no tile in round 1 (G-INC).
- The routed discharge `Q_w` SHALL be the cascade over the cells in descending filled level (ties by the cell id; the filled surface is epsilon-strict, as the canonical flood makes it).
- In the cascade a cell SHALL pass its `Q_w` to its receiver, except an exit cell of a kept basin, whose flow is the inflow of the basin and stops there.
- The `q_out` of a basin SHALL enter at its spill cell, and a basin SHALL receive no flow that an upstream basin lost.
- The sum of `Q_w` at the outlets plus the sum over basins of `Q_in - q_out` SHALL equal the sum of the local terms (relative error at most 1e-9), also across cube edges.
- The open-water evaporation of a basin SHALL be the mean over its cells of `E_open = PET - (P - r)`, an input that SHALL be finite and not negative (a negative value is refused); the caller forms it so that rain on flooded cells is not counted twice.
- The result of an edit SHALL be complete (G-EQ on the whole result, f64 with f64; the canonical forms, K7 and the sampled surface are not built): the rounds SHALL equal the fresh solve, and the channels, `Q`, `Q_w`, the segments, the basins and their levels from the partitioned route SHALL equal those from the resident route, bit for bit.
- Joining two landmasses by a bridge across the sea SHALL give the solve of the joined surface, and taking the bridge away again SHALL give the first result bit for bit with no tile flooded and no catchment carved (E7).
- A basin SHALL keep its id across an edit while its lowest cell is the same.
- Two basins joined SHALL take the id of the lower floor (equal floors: the lower cell id), and a basin split SHALL give its parts the ids of their lowest cells.
- the continuity map SHALL list the new basins by shared cells; a basin that holds a flagged cell SHALL be intentional and kept whatever its size.
- The runs on the prototype region (`examples/edit_cases`) are measurements, not gates; the gates are the tier-A tests.

#### Scenario: edits
- **WHEN** lands are solved for 4 rounds with a cache, then re-solved after a raised block and a lowered pass, doubled runoff over a window, and a softer rock and doubled uplift over a block; and two bowls are joined by a trench, split again, and one dent is flagged
- **THEN** each re-solve equals the fresh solve bit for bit, `Q_w` closes with two basins in series (an endorheic upper basin and a lake below it) and on a sphere, two landmasses joined by a bridge give the fresh solve and separated again give the first result with no work, the edits carve fewer catchments and flood fewer tiles than the base solve, the runoff edit floods no tile in round 1, the joined bowls take the deeper floor's id and the split ones their own, the continuity map lists the parts by shared cells, and the flagged dent is intentional through a raise of the land

### Requirement: GEN-147 A landmass of the cube is a compact grid
A landmass of the cube sphere SHALL be usable as a compact grid: only its cells, indexed by their rank among the active cells in the order of the cube's cell ids.
- The neighbours, areas, distances and global ids of a cell SHALL be those of the cube grid.
- The routing and the rounds on the compact grid SHALL give, for every cell, the bits of the same solve on the masked cube grid.

Verify: A
Status: active
Source: A3 section 6.6, inbox #101, briefing item 9

Detail: - The runs of `examples/landmass_scale` (the memory and time of the landmass at 3,072, 6,144 and 12,288 cells) are measurements, not gates; the gate is the tier-A test.

#### Scenario: a compact landmass
- **WHEN** a landmass of a sphere of 24 cells a face edge is routed and carved for 2 rounds on the masked cube grid and on the compact grid
- **THEN** the neighbours, areas, distances, global ids, receivers, drainage areas and heights of every cell are the same bits

### Requirement: GEN-149 The partitioned route runs on a compact landmass
The partitioned route SHALL run on a compact cube grid and give, for every cell, the bits of the resident route on the same grid and of the partitioned route on the masked cube grid.
- A tile SHALL be a square of a cube face; cells outside the landmass SHALL be skipped.
- The memoised rounds on a compact grid SHALL give the bits of the rounds without a cache, and a second solve of the same surface SHALL flood no tile.
- A cache made without memory SHALL keep no flood memo, no previous result and no catchment memo between calls; the result SHALL be the same bits.

Verify: A
Status: active
Source: A3 section 6.6, inbox #104, briefing item 9

Detail: - The runs of `examples/landmass_scale part` (time and peak memory of the partitioned rounds; examples at 3,072, 6,144 and 12,288 cells a face edge) are measurements, not gates; the gate is the tier-A test.

#### Scenario: a compact landmass, partitioned
- **WHEN** a landmass of a sphere of 24 cells a face edge is routed in tiles of 4, 6, 8, 12 and 24 cells and carved for 2 rounds with the memoised solve
- **THEN** receivers and drainage areas are the same bits as the resident route on the compact grid and as the masked cube grid, the rounds are the same bits as without a cache, and a second solve floods no tile

### Requirement: GEN-150 Deposition, pit spreading and thermal run on a cube grid
The deposition sweep, the one-cell pit spreading and the thermal pass SHALL run on a cube grid (full, masked or compact) with the sphere's cell area and distance, keep the volume, and give on a compact grid the bits of the masked cube grid.

Verify: A
Status: active
Source: A3 section 6.7, inbox #104, briefing item 10

Detail: - The deposition SHALL satisfy eroded = deposited + exported to 1e-9 relative.
- The pit spreading and the thermal pass SHALL keep the sum of height times cell area to 1e-9 relative.
- The thermal pass over the active set SHALL give the bits of the pass over every cell, on any thread count.
- A plane grid SHALL give the bits it gave before (the existing plane tests of `bake_thermal` and the oracle tests are the check).
- Gate G-SED (per catchment and per round, on the prototype region) is not closed by this requirement; the tier-A test is a synthetic landmass.

#### Scenario: a cap of a small body
- **WHEN** a landmass over a cube corner (24 cells a face edge) is deposited on, has its pits spread, and is thermally stabilised, on the compact grid and the masked cube grid
- **THEN** the volumes are kept, the compact and masked heights are the same bits, and the active-set thermal pass equals the full pass

### Requirement: GEN-151 The sediment steps run after the rounds on a compact landmass
The sediment pass SHALL run thermal, the deposition on the surface's own route and the one-cell pit spreading on a compact landmass after the rounds, give the bits of the masked cube grid, satisfy eroded = deposited + exported to 1e-9 relative, and keep the volume over thermal and over the pit spreading to 1e-9 relative.

Verify: A
Status: active
Source: A3 section 6.7 (the order after K7's pass, A3 line 385), gate G-SED, inbox #104, briefing item 10

Detail: - The report SHALL give the pits before the steps and after each step.
- The deposition's change of the height volume SHALL equal the volume it reports as deposited to 1e-9 relative.
- `breach_lowered_m3` SHALL give the volume the breach alone lowers on the surface it is given, in cubic metres; the deposition counts it as eroded load when its original surface is the one before the breach (the departure of GEN-148). The share of the eroded column is a quotient of this volume and the sweep's, reported by the example.
- The run of `examples/landmass_scale sed` (the prototype landmass) is a measurement, not a gate; the gate is the tier-A test.
- Gate G-SED (per catchment and per round) is not closed by this requirement: the test and the run take the whole landmass once.

#### Scenario: a cap of a small body after two rounds
- **WHEN** a landmass over a cube corner (24 cells a face edge, a body of 4,000 m radius) is carved for 2 rounds and given the sediment pass, on the compact grid and the masked cube grid
- **THEN** the heights are the same bits, eroded equals deposited plus exported to 1e-9, the volumes over thermal and the pit spreading change by under 1e-9, and thermal moves volume

### Requirement: GEN-152 The deposition balances per catchment and per round
The deposition sweep run on a round's result SHALL balance, for every catchment of its own route, the eroded column against the rise of the heights plus the load exported at the catchment's outlet, to 1e-9 relative, and give the bits of the masked cube grid on a compact landmass.

Verify: A
Status: active
Source: A3 sections 6.7 and 12.1 (G-SED)

Detail: - The rise SHALL be read from the heights and the export from the sweep's carried load.
- The eroded column of round r SHALL be taken against the surface after round r - 1.
- The run of `examples/landmass_scale sedround` (the prototype landmass) is a measurement, not a gate; the gate is the tier-A test.
- The round solver's own carve has no sediment accounting; this requirement covers the deposition sweep run on a round's result.
- Gate G-SED is not closed by this requirement: sediment inside a round, the round's own catchments at its start, thermal and the pit spreading are not balanced.

#### Scenario: a cap of a small body after 1, 2 and 3 rounds
- **WHEN** a landmass over a cube corner (24 cells a face edge, a body of 4,000 m radius) is carved for 1, 2 and 3 rounds and the sweep runs on each result against the previous round's surface, on the compact grid and the masked cube grid
- **THEN** every catchment and the whole region balance to 1e-9 relative, with more than one catchment, and the compact and masked totals are the same bits

### Requirement: GEN-158 The resident build runs as one phase plan with the lifetimes of its buffers fixed
The build after the landmass SHALL run the rounds, H1 and the sediment pass in one process in that order, resident, and SHALL give the bits of the same steps run one after another.

Verify: A
Status: active
Source: A3 section 6.6 rule 1, inbox #109 and #116, G-SCALE

Detail: - The pre-carve surface SHALL be written to a spill file before the rounds and read back only for the sediment pass; the file SHALL be deleted after the read-back and its size reported.
- H1's weighted route SHALL return the filled surface it was made on, and H1 SHALL read that surface (one flood).
- H1's per-cell discharges (`Q`, `Q_w`) SHALL be checked against G-CON (`hydro::verify`) and then released before the sediment pass; the result SHALL keep the channel graph, the basins and the labels.
- Every allocation boundary of the plan SHALL be marked for a caller to read the process's memory.
- The stage probe SHALL be called at the landmass and at H1, and with it on no bit SHALL move.
- `verify_with_area` SHALL give the bits of `verify` when it is given the sum `weighted_cell_area` returned.
- The runs of `examples/landmass_scale plan` (the peak working set and commit, the per-phase seconds and the hashes) are measurements, not gates; the gates are the tier-A tests.
- G-SCALE's complete-build row stays open until two runs on this path read at most 11,444 MiB of peak commit.

#### Scenario: a compact landmass built in one plan
- **WHEN** a landmass of a sphere of 24 cells a face edge is built by the plan, by the steps run in order, and by the plan with a stage probe installed
- **THEN** the surface, the labels, the channel flags and the basins are the same bits in all three, the spill file does not exist after the plan, `Q` and `Q_w` are released, every conservation error is at most 1e-9, and the probe saw the landmass, each round, H1, thermal, the deposition and the pit spreading once and in order

### Requirement: GEN-159 The sediment pass floods with the canonical flood
The sediment pass SHALL fill with the canonical flood (cells visited by level, then cell id; A3 section 6.4) in its pit statistics, its route and its deposition sweep, so that its depressions are those H1 labels.
- A flat chain of cells that drains through one outlet SHALL NOT lift a cell beside a lower outlet to the end of its epsilon ramp.
- The pit count of the sediment pass SHALL equal the count of cells deeper than the pit limit on the canonical filled surface.

Verify: A
Status: active
Source: A3 section 6.4, inbox #111, #113

#### Scenario: a chain beside two outlets
- **WHEN** a chain of seven flat land cells lies between two sea cells and the cell next to the second sea cell is flooded
- **THEN** that cell stands at the flat grade of GEN-173 above the sea cell (epsilon d / sqrt 2, d the distance to it in cells; never above one epsilon, the chessboard count) and the sediment pass reports no pit

### Requirement: GEN-174 The closed basins of the start surface are breached at round 0, to the fixed point
The breach is OFF by default (architect, 2026-11-12, pending a redesign): the default plan, the bake profile and the examples SHALL NOT set `pre_breach`.

Verify: A
Status: active
Source: Architect, 2026-11-12 (SPIKE-108 follow-up: the start surface's closed basins; the per-cell cap of the breach)

Detail: The measured effect of the profile on the production path was worse than none (straight runs over 10 cells 3.30x to 8.0x the DEM on R1h, 6.19x to 9.4x on R3a, 1.83x to 3.8x on R3b; the cap of 8 passes reached on all three; R1h keeps 7.07 % of land in depressions deeper than 100 m), and the hypotheses to test in the redesign are (a) the cost per entered cell makes a diagonal step as cheap as an axial one, (b) path cells lowered exactly to the floor make a flat channel that the fill treats as a flat and the carve incises along, (c) each pass opens nested basins. The mechanism and its tests stay in the tree. When `CarveParams::pre_breach` is set, the carve, the round solver and the memoised solve SHALL, before the first round and before the taper is read, drain each closed basin of the start surface by constrained least-cost breaching, in passes that repeat until one drains no basin (the fixed point), at most `passes` (the profile's cap is 8; reaching it SHALL be reported in the build's MARK line and is an error in a tier A fixture). A basin is a flat of the canonical filled surface (GEN-173) lifted by at least `min_lift_m` (0.5 m, the pit limit of H1); its floor is its lowest cell by (height, id). From the floor the path SHALL run over the 8 neighbours by least cost, entering a cell costing `max(0, z - floor)`, never entering a cell more than `max_depth_m` (the profile's breach limit, 500 m) above the floor, with at most `halo - 1 - diameter` cells (`halo` the profile's halo, 128 cells; `diameter` the basin's Chebyshev diameter in cells), ending at the first cell outside the basin that drains for certain (a cell standing below the floor whose filled level on the pass's flood is also below it, or an outlet at or below the floor; an outlet is never entered otherwise); the path is the lexicographically least (cost, cells) label pruned at the length bound; ties break by id. Every path cell above the floor SHALL be lowered to the floor; the exit is not touched; nothing is raised. A basin that touches or lies beside the border of the grid, has no path length left, or has no path within the depth and the length SHALL stay filled (a lake) and untouched. Basins are processed in order of (floor height, floor id), each on the surface the earlier ones left. The breach of the rounds SHALL lower a cell, however many donors breach it in one round, by at most its limit (`breach_max_m`, or the height-scaled limit) at its height at the start of the round: the sum of the round's breach lowering at a cell is bounded, not each event (a declared change of results where two events met; R1 had a cell lowered by 794 m). The result SHALL be a function of the cells only: the same bits in the whole-region carve, the round solver on any thread count and the memoised solve on any tile size; a closed bowl with no lower cell (GEN-162) SHALL be unchanged. Planar grids only. With the flag off every result and key SHALL be the bits of the build before this requirement, except where the cap of the round's breach (above) binds; pass 2, K7 and a face-scale carve SHALL refuse the flag (the pass is region-wide, its arrays are the region's size and the tile key has no byte for it); the layer key SHALL hold the parameters (byte 0xC7) only when set.

#### Scenario: A noise basin and a deep basin
- **WHEN** a pit of 8 m on a slope and a pit deeper than the breach limit are breached
- **THEN** the first is drained by the two rim cells west of its floor and no closed basin is left, and the second is not touched

### Requirement: GEN-175 Per-world epsilon of the f32 rounds
The f32 rounds (GEN-166) SHALL store the heights as they are, in metres above the datum of the base (the sea level 0 by default), so the f32 spacing is finest at the datum (the default sea's coasts, outlets, lakes, K7 floor). The flood epsilon of the world SHALL be `epsilon_w = max(epsilon_profile, k x s(R) x (1 + m))` with `s(R)` the gap from `R` to the next f32 above it (infinite when `R` does not fit an f32), `R = max |h|` over the world's height bounds, `k = 1` and `m` a relative margin of 2^-20 above the f64 rounding of a height, fixed from the world's definition (never per window or tile, CON-30).

Verify: A
Status: active
Source: architect 2026-11-12 (GEN-166's limit, mountains of 40 km or more on other worlds; the sea level is the frame)

Detail: The bounds SHALL hold every height a round can produce (the base heights plus the profile's largest uplift). The rounds SHALL run in f32 unless `epsilon_w` exceeds the named parameter `epsilon_max` (or does not exist), and then in f64 with `epsilon_profile`; a span whose `epsilon_w` is at most `epsilon_max` SHALL stay f32. `epsilon_max` SHALL be at least `s(R)` of a 60 km span above the sea. The choice SHALL be part of the bake key through the epsilon and the f32 flag of the carve parameters, and `R` and `epsilon_w` part of the run's MARK line. With `epsilon_w = epsilon_profile` every result and key SHALL be the bits of the build before this requirement (Earth's span).
A plan made for known bounds SHALL flood with `epsilon_w` in the carve, H1's fill and the sediment pass (K7 through `apply_k7`), and SHALL refuse a landmass or a surface after the rounds with a height over `R`, naming the cell. Every f32 narrowing SHALL refuse a surface whose f32 spacing at its largest height is not under the epsilon of the round, naming the cell. A filled surface SHALL never be narrowed or stored as f32 (the surface gate refuses it), and a plan SHALL be made for the bounds of its world.
The carve is sensitive to the flood epsilon and to sub-millimetre perturbations of its start surface at large relief (cascades of breach and flat routes from the third round on). A difference between two runs at that scale is the carve's property, not a defect of the rounding: f32 against f64 at the same epsilon is judged after one round (at most 2 x `s(R)`) and, after several, against the noise floor of f64 under a second jitter seed (the start surface perturbed by 0.2 mm of noise). The measurements are in the learning of 2026-11-12.

#### Scenario: Earth and a 60 km span
- **WHEN** the precision of a world of -11 to +9 km and of one of -10 to +50 km is computed
- **THEN** Earth keeps `epsilon_w = epsilon_profile` and f32, and the 60 km world stays f32 with a strict descent of `epsilon_w` steps at the top of R's exponent bin, from a grid value and from a rounding tie

### Requirement: GEN-179 The band octaves are capped by what the base slope can drain
When the band rule is on (`BandRules::slope_cap_c` above 0), each octave of the class band SHALL have its height held to `c x slope(e0) x wavelength / 2`, with the slope of the base elevation `e0` taken from two forward differences of `e0` at the step `SLOPE_STEP_M`; an octave below its cap SHALL be unchanged. The mountain band's centre SHALL fall with the capped octaves, so the band stays zero-mean. A second rule (`BandRules::hill8_weight` below 1) SHALL weight the 8 km hill octave. With both rules off every elevation and every key SHALL be the bits of the build before this requirement; with a rule on, the inputs identity SHALL change with each rule and its value.

Verify: A
Status: active
Source: Architect, 2026-11-12 (SPIKE-109 verdict: the start-surface fix at the source, default off)

#### Scenario: A plain with a small slope
- **WHEN** the cap is on and the base slope under a hill band is small
- **THEN** the band's octaves are held to what that slope drains across half a wavelength, and a larger `c` never lowers the band

#### Scenario: Details of the rules
- **WHEN** the rules are read
- **THEN** the octave wavelengths are 16, 8, 4, 2 and 1 km (ridged) and 8, 4 and 2 km (hill) on a body of Earth's radius and scale with the radius
- **AND** the signals of the octaves are those of the band without a rule; a cap that never binds gives the same bits as no cap wherever the base has a slope; where the slope is exactly 0 (a saturated plain) any `c` leaves no band
- **AND** the slope is the length of the central differences of `e0` along two tangents, `SLOPE_STEP_M` either side, so the choice of the tangents is no seam
- **AND** the rules are process-wide switches like the turned lattices (GEN-140): a run sets them once at its start, before any field is read

### Requirement: GEN-192 Wave 1 runs on lean memory paths with the same bits
The region bake's wave 1 SHALL use the memory levers of the Detail's first table, each giving the bits of the path it replaces at any thread count (CON-14).

Verify: A
Status: active
Source: Lead 2026-11-26 (the RG park plan, step 3; the owner parked RG, 2026-11-26), GEN-143, GEN-147, CON-14
Detail:
| Lever | Where | What it frees |
|---|---|---|
| K5's in-flight cap | `RoundCache::with_inflight_cap` | the largest-first catchment queue runs in chunks of at most the cap's cells (a larger catchment alone), each chunk written back before the next gathers; a cache that keeps nothing drops a chunk's heights once written |
| the route's filled surface | `partitioned_route_weighted` | a second flood: the front takes the partitioned route's filled surface (GEN-143) |
| the weights | the region front | freed after the route |
| the initiation bits | `initiation_bits`, `hydrology_initiated` | the MFD area: hydrology's channel initiation is kept as one bit a cell |
| the cascade's order and flags | `hydrology` | freed before the basins and segments |

| B's region bake | Value |
|---|---|
| K5 | `solve_rounds_memo`, tile `REGION_TILE` (256), cap `INFLIGHT_SHARE` (0.06) of the cells that are not outlets, a cache that keeps nothing |
| the front | the partitioned route with the weights, its filled surface, the initiation bits, the area freed, `hydrology_initiated` |

Evidence (non-normative):

| Measured | Stages | Cells with the ring | Peak working set | Per cell |
|---|---|---|---|---|
| B, `landmass_scale 1 16 bwave1` under Earth's precision (2026-11-26) | K5, K6 | 9.409e6 | 681 MiB (peak commit 694 MiB) | 75.4 B above a fixed 4 MiB |
| RG's wave 1 on the spike, k = 4 (tag `archive/rg-parked-2026-11-26`, commit d9c320dd7) | base1, K5, K6 | 1.4934e8 (1.489e8 land) | 8,834 MiB = 9.26 GB | 61.0 B a cell plus 136 MiB (the k = 1, 2, 4 fit) |
- B's figure is a measurement at k = 1; it is not extrapolated to the landmass.
- Not on main: base1's parallel decide (base1 is an RG stage) and RG's K6 levers of the budget mode; both stay on the tag.

#### Scenario: K5 capped
- **WHEN** K5 runs 3 rounds on a compact landmass of the cube and on a plane, with and without runoff drivers, capped at 1 and 7 cells, a sixteenth and a third of the land, with a cache that keeps nothing and with the memo
- **THEN** the surface equals K5 uncapped on one thread bit for bit, at 1 and 8 threads; a second solve on the memoising capped cache hits the memo and gives the same bits

#### Scenario: Hydrology on the initiation bits
- **WHEN** hydrology runs on the compact landmass and the plane, with and without open-water evaporation, once on the MFD area and once on its initiation bits with the area freed
- **THEN** q, q_w, the channel cells, the basin labels, the segments, the basins and the counts are the same

#### Scenario: The route's filled surface across tiles
- **WHEN** a window of 72 x 60 cells of a cube face of 2,048 cells (an origin and the face's metric) is routed with runoff weights, resident and in tiles of 8, 13 and 25 cells
- **THEN** the partitioned route's filled surface is the canonical flood's, and its receivers, order and weighted area are the resident route's, bit for bit

#### Scenario: B's region front
- **WHEN** the region front runs on faces of 64 and 2,048 cells a face edge with a climate that varies over the region, at 1 and 3 threads
- **THEN** the solved surface (against the resident rounds on one thread), the hydrology's counts, the lakes, the channel graph and the segment ids equal the resident pipeline's (`solve_rounds_uniform`, `route_rules`, `priority_flood_with`, `hydrology`)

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

### Requirement: GEN-208 The region bake produces the tile's driver channels at fixed scales
K7 SHALL return the depth deposited on its core cells, and the region bake SHALL write for each L tile it bakes the deposited depth, the drainage area and the moisture as 8-bit codes at scales fixed by the format (STRM-088).

Verify: A
Status: active
Source: Owner 2026-12-05 (S-Erosion-8 D2: deposit, drainage_area, moisture; curvature none; lithology analytic at tile pack), ADR 0135 (accepted, owner 2026-12-06), GEN-110, GEN-111, GEN-129, GEN-177
Detail:
- the deposited depth of a core cell is the surface after thermal and the deposition sweep minus the surface the incising carve left, clamped at 0, f32 metres; it is read before the pit spreading, the final channel pass and the rim floors, so those stages are not deposit, and a cell they move afterwards keeps a deposit it no longer holds (the erosion depth overstates there); K7 keeps one more f64 window per tile in flight and returns `tile x tile` f32; its heights and stored change do not depend on it (the GEN-160 digests hold);
- the deposit code is `round(12 sqrt(m))`, 0 to 451.56 m, on the local grid;
- the drainage area code is `round(6 (log2(area in m2) - 10))` clamped to 0..255, of the area of the regional routing on the filled surface as the one weighted route returns it, the discharge `Q` in m2 of reference runoff that the channels and the lakes were made from (GEN-129; readers read discharge), one byte a regional cell; 0 is 1,024 m2 or less, a step is a sixth of an octave, and the floor is a format constant for any body (Earth's smallest regional cell is about 2^19 m2, code 56);
- the moisture code is `round(255 runoff / 3,000 mm a year)` clamped, of the runoff the region's hydrology ran with (the climate's m/s times `generators::runoff::SECONDS_PER_YEAR`), one byte a regional cell; 3,000 mm lies above the runoff at which the hydrology's weight saturates (`WEIGHT_MAX` x `RUNOFF_REF_MM`, 2,400 mm), and a wetter cell reads 255;
- the codes are constants of the format (`TILE_CHANNELS_VERSION`) and use `libm`; the planes are the same bytes on any thread count and tile baking order (CON-14, CON-30); the deposit shares K7's tile grid as part of its definition (GEN-182), while the area and moisture planes are functions of the region's window alone and do not depend on the L tiling;
- the erosion depth is not stored: it is STRM-075's `max(0, deposited - (change + pit))` from the deposit plane and the tile's decoded change (kind 13, before the coast fade and before overrides), with the pit the fill plane gives where the commit has one (GEN-213) and none where it has not (`erosion_depth_m`); curvature is not stored; lithology is analytic at tile pack.

#### Scenario: The codes
- **WHEN** an area, a runoff or a depth is coded and decoded
- **THEN** the codes are monotone, an octave of area is six steps, 3,000 mm a year is 255, a not finite value is 0, and the round trip is within half a step

### Requirement: GEN-212 The region bake reads its body, sea level and height bounds from its spec
The region bake SHALL take the body's id, the sea level and the height bounds from its spec (`body`, `sea_level_m`, `height_bounds`), and its base from the seed's class inputs.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E3 part 1, the K1-K8 wiring audit), GEN-175, GEN-177, ADR 0108
Detail:
- the body's id is the word of H1's identities (`HydroParams::earth_of_body`); the planet's is 0 and the only body baked: the commit spec records no body and the readers of the basin table and the channel graph rebuild their key with body 0, so another body is refused (`RegionSpec::check`) until the commit spec carries it (an owner question, CON-10);
- the sea level is that of the outlets of the rounds and of H1, of the rounds' carve (`region_carve_params`), of the land tests and of K7; the default is 0 m;
- the rounds' carve tapers the uplift over `EARTH_K5_UPLIFT_TAPER_M` (GEN-216), not over the global bake's first-pass taper (GEN-100);
- the entry takes the body and the sea from the definition (`RegionSpec::of_definition`); the height bounds are the Earth preset's (`EARTH_HEIGHT_BOUNDS`) until a definition names others, in metres above the datum of the base;
- the sea level is in K7's tile key and in the commit spec; in the basin table's and the graph's keys it is only through the definition's hash in `inputs_id` (named, not changed);
- the base is the seed's class inputs sampled on the layout's lattice; the definition's other nodes and its authored items enter the identity and change no value of the base;
- the default (planet, 0 m, Earth bounds) bakes the bytes it baked before these were fields; a commit baked from a definition with a sea other than 0 before this change read the sea as 0 and reads `ready` until rebaked.

#### Scenario: Another sea
- **WHEN** a region is baked with the sea at 150 m
- **THEN** the rounds' carve, K7 and the commit spec carry 150 m, the commit differs, and a region on another body is refused naming the commit spec

### Requirement: GEN-213 The region bake writes the fill plane of the stored surface, a lake's cells unfilled
The region bake SHALL write for each L tile it bakes a fill plane: how far each cell of the stored surface `B + L` lies below the spill level of its basin, as 16-bit codes of 0.25 m (`fill_code`), 0 on every cell a lake holds (water or bowl).

Verify: A
Status: active
Source: Owner 2026-12-06 (ADR 0135 accepted: fill option b, with three guards), lead 2026-12-06 (S-Erosion-8 E2 fill: order K7, mask, fill; the region border is no final rule), GEN-120, GEN-121, ADR 0101 points 2 and 3 (amended)
Detail:
- the level of a cell is its minimax spill level over the run, in GEN-121's three stages held in memory: a flood of every tile's core, a graph over the territory edges and the pairs of neighbouring border cells of two tiles (a tile edge, a cube edge, a corner), the final level per tile; the outlets are the cells at or below the spec's sea level (GEN-212) and the run's edge; a basin that crosses a tile edge or a cube edge is filled to one level;
- the run's edge: a tile that is not in the run is sea (the region's edge, and an interior tile without land), so a border cell beside it drains there at its own height. That is true only where a region ends (on the bench its edge), and it is not the final rule: at the planet's scale the regions stitch through GEN-121's stage 2 (O8), which takes the neighbouring region's tiles in place of the sea. Removing an outlet can only raise a level, so every depth of the run is a lower bound of its stitched depth, and the cells whose spill goes through the region border are the ones that can rise. Measured (a scratch probe, 2026-12-06, `lanes/digest/o9-probe/fill-border-count.txt`; not tested) on the four bench regions as one run each, the land cells filled by more than 0.125 m before the lake exclusion: alpine 39,415 of 241,449 (16.3 %), hills 7,869 of 65,044 (12.1 %), piedmont 81,273 of 334,154 (24.3 %), coast 1,166 of 60,202 (1.9 %);
- the depth is `level - z` on the surface as the records store it (`B` plus the stored core, f64), 0 where it is not above 0; a code is `round(4 m)` and a filled flat is level to within 0.125 m (`B` is not on the 0.25 m grid); a depth beyond 16,383.75 m (65,535 steps) is refused naming the tile, and so is a tile whose core plus fill leaves the layer's range of 8,191.75 m (STRM-083), at the bake and not at the first read;
- guard 1 (owner 2026-12-06): a cell the tile's mask holds as water or as bowl (the mask stage's output, GEN-209, including the dry shore of the bowl) is left at 0 and still counts in the flood with its height, so an underwater bed is never raised to the spill level and the other cells of the basin keep the level; the cells beside the bowl are filled like any cell of the basin, so a basin whose local spill level lies above its lake's level (a rim floor, GEN-206) raises its dry cells beyond the bowl to that level;
- the stages run in this order: K7 for every tile, the level stage and the refloor (GEN-219), the bed (GEN-214), the mask for every tile, the fill over the stored surfaces of all the tiles, then the channel records (STRM-088, STRM-089); the plane is a function of the stored surfaces and the masks of the run's tiles, the same bytes on any thread count and any order of the tiles (CON-14, CON-28 to CON-30);
- the legacy three-stage chain (`layer_fillpass`, kinds 17 and 18, GEN-120's channel) is retired (ADR 0135, S-Erosion-8 E3); the plane is 0.011 to 0.048 B a land cell on the four bench regions by the probe (0.16 to 0.68 GB at Earth's land); the pairs of border cells that `border_neighbours` maps across a cube edge to a cell off the other tile's border are dropped, as the legacy chain dropped them, and the report of the run does not leave the bake.

#### Scenario: A closed pit
- **WHEN** a pit of 90 m lies inside a wall of 110 m on a plain that rises from 100 m
- **THEN** its cells carry 20 m (80 steps) and the wall and the plain carry 0

#### Scenario: A lake in a pit
- **WHEN** some cells of a filled basin are marked as a lake's
- **THEN** they carry 0 and the other cells of the basin carry what they carried without the lake

### Requirement: GEN-215 The base keeps its land above the sea without a flat floor, and its C1 read does not overshoot at a step
A land point of the class source under a negative hill band SHALL stand at `land_elevation(e0, band, depth_ref)`: the band untouched where the base leaves it room for its deepest value, damped beyond that by a smooth, strictly increasing map that keeps its slope and never goes below `MIN_LAND_M + 0.1 (e0 - MIN_LAND_M)`, so that a valley floor follows the base and keeps the relief the band gives it. `read_elevation_c1` SHALL take capped tangents at a node on a step or an extremum at or under 400 m, so that its read beside a drop to a flat floor stays above the sea where the floor is above it.

Verify: A
Status: active
Source: Owner 2026-12-06 (S-Erosion-9 D1: a smooth floor, no flat 1.0 m shelf; GEN-022 as is), owner 2026-12-07 (revise E1: the valley floors keep their relief), lead 2026-12-06 (E1: a tangent cap, not a clamp), SPIKE-154 section 2, spikes' census section 5 (the 52 alpine pits are the read's overshoot), GEN-098, GEN-107, GEN-188
Detail:
- the floor: the room is `LAND_FLOOR_SHARE (0.9) (e0 - MIN_LAND_M)`; `depth_ref` is the deepest value of the band here, `MOUNTAIN_BAND_CENTRE x wm x amp` (GEN-098: the class amplitude, the mountain share `wm`), a smooth function of the class weights and not of the noise; where the room is at least `depth_ref` (or the band is not negative) the point is `e0 + band`; otherwise the depth `d = -band` is replaced by `h(d) = s' d + (1 - s') d w / (d + w)` with `w = LAND_DAMP_WIDTH (0.1) x depth_ref` and `s' = (r - q) / (1 - q)` for `r = room / depth_ref >= q = w / (depth_ref + w)`, and below it by `s' = 0` with `w = r depth_ref / (1 - r)`: `s'` is chosen so that `h(depth_ref) = room` (the deepest band stands at `e0 - room`); `h` has slope 1 at 0 (C1 across a band of 0), a slope never under `s'` or `w^2 / (d + w)^2`, so the point is strictly increasing in the band and a valley is never flat, never deeper than the room for a band within `depth_ref` (a depth beyond it, which the class source does not give, is held flat at `e0 - room`); strictly increasing in the f64 for a base of 5 m or more, and never under the old rule; a base at or under `MIN_LAND_M` and a band not negative read as before; `CLASS_SOURCE_VERSION` 11 (the class store is another key);
- the cap: a node's Catmull-Rom tangent is kept within `TANGENT_KNEE` (2) times the smaller adjacent difference on a monotone passage and within `EXTREMUM_KNEE` (0.25) times it at an extremum or beside a flat node, and beyond that bent smoothly to `TANGENT_LIMIT` (3) and `EXTREMUM_LIMIT` (0.5) times it; a flat neighbour gives tangent 0; the cap acts in full at nodes at or under `EARTH_C1_CAP_FULL_BELOW_M` (100 m above the datum) and fades by a smoothstep to nothing at `EARTH_C1_CAP_NONE_ABOVE_M` (400 m), so a mountain read is today's; the cap acts wherever a tangent exceeds the knee of the smaller adjacent difference (adjacent differences of one sign that differ by more than a factor of 3, an extremum whose larger difference is over 1.5 times the smaller, a node beside a flat one), sea floor included, so goldens of low ground move; the two heights are Earth values (ADR 0108: the proposal's table);
- an interval whose two tangents are uncapped reads as the Catmull-Rom weights always gave it, bit for bit; one with a capped tangent is the Hermite cubic with the capped tangents; the read is C1 across lattice lines, to within the rounding of the weights (both intervals of a node use its one tangent; about 1 micrometre beside a capped node, where a weight rounds to zero a hair before the line), a lattice point is its own sample, and inside a cell the slope of the column pass can jump where the cap changes regime (the smaller adjacent difference, the monotone and extremum limits and the height fade are not smooth in the row values), which is measured and not bounded; `READER_C1_VERSION` 2;
- `tight_c1_range` takes the value from the same blend (`blend_stencil`) and keeps the slope slack of GEN-107, derived for the linear blend: for the capped blend it is not proven but checked (TEST-205's bounds test over a capped lattice at the datum, in the fade and above it, and a randomized search of the numerics review found no read outside it); the overshoot of the capped blend over the range of its sixteen samples is checked, not derived, against `C1_OVERSHOOT` (the foot test and the bounds test of TEST-205);
- measured (a probe example, not in the repository) on the alpine box of the S-Erosion-7 bench, 9.4 M reads of the 101.8 m cells, seed 14, 2026-12-07: the old blend on the old lattice reads 7,824 cells at or under 0 m (lowest -16.8 m) and 30,463 at 0.9 to 1.1 m; the cap alone takes the first to 0 (lowest +0.825 m, so the undershoot of the 1.0 m floor is 0.175 m) and moves 5.7 % of the reads by more than 0.1 m, 0.65 % by more than 1 m; with the floor the old blend's lowest read on the new lattice is already +1.009 m (the flat floor was the step: the floor alone removes the pits) and the cap guards the steps the floor leaves; the shipped read moves 5.5 % of the reads by more than 0.1 m and 0.52 % by more than 1 m against the old blend. The guarantee against a read at or under 0 is empirical: the bench's count of land cells at or under 0 m is the gate.
- measured (the bench: `bl_dump` of the alpine region, seed 14, K5 and K7 on, 2026-12-07, a probe and not in the repository) against pre-E1 (`b02085a58`), the median relief of the cells the first form bent (128,999 cells; 9 x 9 and 33 x 33 cells of 101.8 m): the first form 0.64 and 0.63, this form 1.05 and 0.7986; the cells the old rule never floored (102,065): 0.58 and 0.63 against 0.91 and 0.79; land cells with B <= 0: 7,824 pre-E1, 0 now; K5 floor cells (s0 <= 0.25 m) 52,094 pre-E1, 12,738 first form, 12,507 now; K5 overshoot (s0 < -0.25 m) 21,053, 3,446 and 3,205; 9 x 9 base cells flatter than 0.1 m 17,326, 40 and 36; the bench's bar is a 9 x 9 and a 33 x 33 relief of the bent cells of at least 0.9 and 0.75 of pre-E1 (TEST-212; the owner's bar, 2026-12-07).

#### Scenario: The foot of a drop
- **WHEN** a lattice falls through nodes of 232.2 m and 2.2 m to a floor of exactly 1.0 m and is read on a fine grid
- **THEN** on this fixture the read never goes under 1.0 m (today's Catmull-Rom reads -16 m), has no step and no kink across a lattice line, and overshoots the range of its sixteen samples less than the Catmull-Rom does at the foot

#### Scenario: A valley floor
- **WHEN** a land point of base 450 m has bands of 0 to -1,670 m under the reference depth 1,670 m
- **THEN** its elevation falls with the band, to the last bit of the f64 (never equal for two bands 2 m apart), stays above 45 m, keeps a slope (100 m of band at -1,000 m move it by over 5 m), and a base of 650 m stands at least 15 m higher: the floor follows the base

### Requirement: GEN-218 Two commits whose edge cuts a lake's bed give the bed one commit gives
A world made of several commits SHALL give a lake whose bed, pocket or drain crosses a commit's edge the bed, the pocket and the effective level (GEN-219) that one commit holding both sides gives: the bed flood and the pocket search read the stored cores of the neighbouring commit across the edge, or the commit's cell set holds every tile the lake's zone touches and the halo of GEN-209. A planet bake SHALL NOT proceed while a bed, a pocket or an effective level is cut at a commit's edge.

Verify: A
Status: planned
Source: Owner 2026-12-06 (S-Erosion-8 E4, guardrail 2: the region-edge seam measured under B), lead 2026-12-06 (S-Erosion-9 E5), ADR 0136 point 7, GEN-209, GEN-214, GEN-182, GEN-219
Detail:
- the stitch covers the effective levels, the sea-drain connectivity and the inland hollows under the sea that an edge cuts, alongside beds and pockets (ADR 0136 point 7): a lake's effective level, its drop to a playa and its drains depend on the cell set (a sea or a sill beyond the commit's edge; today an inland depression under the sea that the edge cuts reads as sea, GEN-219): a whole lake, not a margin of cells
- written before any planet bake; until the stitch exists GEN-214 and GEN-209 describe the cut as a known limit and `docs/status.md` tracks it
- today a bed or pocket stops at the commit's edge; the bench (the E3 build) shifts the wet label in up to 1,912 cells and the bowl label in up to 742, as far as 137 cells from a cut, the stored core in up to 23 cells, and the effective levels of one or two lakes a cut by at most 0.027 m, with no change of a drop to a playa (TEST-208), and a bed whose only zone lies across the edge is lost whole
- its test is TEST-208's fixture (a tier-A test, like GEN-209's and GEN-214's): today the lost cells are measured, after the stitch the fixture baked as two commits equals the one commit
- the two-commit test includes a bed whose zone lies in one commit and whose low ground lies in the other: the fixture's zone spans all four tiles, so a second lake or a shifted zone is added when the stitch is implemented
- a cut at a cube-face edge stays GEN-209's known limit and is settled with the face-seam work (REND-063) before any planet bake

#### Scenario: Two commits across a bed
- **WHEN** a lake's bed crosses the edge between two commits and the zone lies in only one of them
- **THEN** the other commit holds the bed's cells on its side that one commit holding both holds, with the same labels and the same stored cores

### Requirement: GEN-219 A lake's level is capped by the fine sill through which it drains
The bake SHALL give each lake an effective level: its H1 level capped by the minimax sill, over the pre-floor stored surface of the commit's cell set, from the lake's water to the sea or to the water of a lake with a lower level. A lake none of whose water holds against that drain SHALL be dropped. The effective level is the level of the lake's water, bed, masks and basin table, and a dropped lake is stored dry (a playa) with its zone ordinary ground.

Verify: A
Status: active
Source: Owner 2026-12-06 (S-Erosion-8 E4 Q6: lake levels against fine sills; fix at the source stage), lead 2026-12-07 (S-Erosion-9 E3), GEN-214, GEN-206, GEN-210, GEN-167
Detail:
- cause: a lake's H1 level is the spill of its basin on the coarse cells (816 m); on the fine surface its water cannot stand above the lowest sill through which it drains. With the bed (GEN-214) a level above the fine sill floods the whole plain to the sea: at taper 40 the coast lake 8688821553475663783 (H1 level 3.39 m, fine sill to the sea -0.03 m) held 2,038,081 wet cells (22 % of the region box) and left 8,721 wet cells beside the sea at another level and 8,777 dry rim cells 3.42 m under its level (`lanes/digest/sprints/S-Erosion-9/e3-coast-attribution.md`)
- the region of a lake: the cells under its H1 level joined to its zone water (8 neighbours); a lake whose region touches no drain keeps its H1 level and costs no search
- a drain: the sea, a cell with `B` at or under the sea level in a connected set of such cells that reaches the edge of the cell set or of the face (an inland depression under the sea level is a wall, as for the bed), or the water of an earlier lake at its effective level (a cell of its zone above that level is ground the sill passes, counted at its own surface); D(c), the lowest level at which water at a cell reaches a drain, is the minimax of the cells' surface over the paths to it
- the level: if some seed of the lake lies in a closed part of its region the lake keeps its H1 level and the seeds of the parts that drain are not water; otherwise it is the highest min(H1 level, D(seed)) over the seeds with D above their own surface, and a lake with none is dropped, as is one whose level would be at or under the sea floor's height (GEN-210)
- order: the lakes are taken by ascending H1 level, then id, so a lower lake's effective level is the drain of a higher one: two lakes joined under both levels stand at the lower one, a sill between them above the lower lake caps the upper lake at the sill; a lake dropped or not yet taken is a wall
- the floors of pass one are made with the H1 level and a lower level only lowers them: the writer gives the cells a floor raised (K7's `raised`) their pre-floor value back or the lower floor, and the sea floor to the cells of a dropped lake's zone and to its spill H1 cell (ordinary ground once the lake is gone, no exemption); the H1 cell of the spill of a lake that stands keeps its exemption from the rim floor and the sea floor; a channel cell keeps K7's cut
- the levels are a function of the stored pre-floor surface of the cell set, the zones and the H1 levels, in a fixed order of the lakes: the same at any thread count (CON-14, CON-30), and a cell of no baked tile is a wall as for the bed
- the mask leaves the excluded seeds dry (`lake_mask_beds` takes the cells), and the refloor leaves K7's channel cells alone (`K7Result::channel`: the cells K7 holds fixed), as K7's own floors do
- known limits: an inland depression under the sea level that a region edge cuts is read as sea (the edge of the cell set is the sea's edge; the stitch of GEN-218 is the cure); the lakes of one face only (a lake with seeds on two faces takes the lower level and is dropped when either face drops it); the stored `area_m2` is the H1 lake's, not recomputed
- the stored level of a lake in the basin table is the effective one, so the water pass, the masks, the censuses and the editor read the level the water stands at; `PLANET_LAKE_LEVELS_LOG` prints the counts of a bake
- bench (taper 40, rivers off, seed 14): coast 22 of 44 lakes lowered and none dropped (22,404 draining seeds left dry), rim cells under their level 8,777 -> 0, wet cells beside the sea at another level 8,721 -> 0, wet cells beside another lake's water more than 0.25 m apart in level 1,864 -> 0, rim cells 107,489 -> 31,064, dry cells in another lake's bowl beside a lake's water 1,040 -> 763 (more than 0.25 m under that lake's level 88 -> 158: the draining seeds); alpine, hills and piedmont: no lake lowered or dropped, their censuses unchanged
- the L tile's key carries the rules (`RIM_FLOORS_VERSION`, 5)

#### Scenario: A lake on a plain that runs down to the sea
- **WHEN** a lake's zone lies on a plain that slopes to the sea with no pit and no ridge under its H1 level
- **THEN** the lake is dropped: no cell of it is water, it is stored dry, and no land cell of the plain ends at or under the sea

#### Scenario: A pit behind a sill
- **WHEN** a pit lies behind a sill under the lake's H1 level on the way to the sea or to a lower lake
- **THEN** the lake's level is the sill, and a lake joined to a lower lake under both levels stands at the lower level

### Requirement: GEN-216 K5's regional solve tapers the uplift over 40 m, so a valley floor keeps a gradient
The regional solve of a region bake (`region_carve_params`) SHALL taper the uplift of a cell of start height `h` above the sea level by `smoothstep(0, EARTH_K5_UPLIFT_TAPER_M, h)`, with `EARTH_K5_UPLIFT_TAPER_M` 40 m, an Earth-preset value (ADR 0108 point 1; it belongs in the world definition). The first pass of the global bake keeps the carve's default taper of 60 m (GEN-100), and `REGION_FRONT_VERSION` is 4.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-9 E2), SPIKE-154 section 1 (mechanism B: the 60 m taper removes the gradient of a floor near the sea), owner 2026-12-06 (D2), GEN-100, GEN-211
Detail:
- the matrix (`lanes/digest/o9-probe/e2-taper-matrix.md`, seed 14 on main with E1): alpine K5 floor cells (land, s0 <= 0.25 m) 16,357 at 60 m (25.6 % of the 63,826 of the sprint's reference), 12,738 at 40 m (20.0 %), 9,702 at 30 m, 6,625 at 20 m, 4,819 at 10 m, 3,739 at 5 m; D1's M1 closed basins 24.48 % and depth p95 533 m do not move with the taper (high ground), R1h stays within 9.6 to 10.2 %;
- the price: a smaller taper lifts a low plain; at 40 m a coastal plain under 10 m is untouched (p95 0.0 m, at most 3.4 m) and a plain at 10 to 60 m rises 6.3 m on average; at 20 m a plain under 10 m rises up to 13 m, at 10 m up to 28 m (SPIKE-99); K5's read overshoot (s0 < -0.25 m) falls from 3,852 to 3,446 cells in alpine and from 1,880 to 385 on the coast;
- the taper multiplies the uplift the drivers give (GEN-211: `U / K` per cell) as the carve's taper always did; a plateau above the taper gets the same bits, a carve without uplift is unchanged, the global bake's bits are unchanged (`GLOBAL_VERSION` and `BAKE_KERNEL_VERSION` stand);
- every region commit baked before is stale (the region front's version is in the region identity, WDEF-019).

#### Scenario: The regional solve's taper
- **WHEN** a plain at 45 m and a plain at 10 m, each ringed by outlets, are carved with the regional solve's taper and with 60 m, and a plateau at 500 m with both
- **THEN** the plain at 45 m keeps its whole uplift under 40 m and loses over a tenth of it under 60 m, the plain at 10 m keeps over 1.5 times the lift it kept under 60 m, the plateau's bits are the same, and the carve's default stays 60 m

### Requirement: GEN-214 A lake's water covers its bed
The bake SHALL make wet, for lake l, every cell of l's bed: a cell joined to a wet cell of l's zone (GEN-167) through cells whose pre-floor stored surface `B + L` is under l's effective level (GEN-219; 8 neighbours), to any distance in the commit's cell set, with these guards: no cell of another lake's zone; only cells whose `B` is above the sea level; a cell of no baked tile (the edge of the commit, of the cube face) stops the flood. A cell that two beds reach goes to the lowest id.

Verify: A
Status: active
Source: Owner 2026-12-06 (S-Erosion-8 E4, frame 34611: option B, the lake extent follows the fine surface), lead 2026-12-06 (the brief `e4-34611-brief-2026-12-06`), GEN-167, GEN-206, GEN-209, GEN-210, ADR 0119 (K7's tile layout; its reading of CON-30 is for K7 only), ADR 0136 (accepted), GEN-219
Detail:
- A bed cell is wet with its lake's label and is in the bowl.
- The floors of GEN-206 and GEN-210 SHALL NOT raise a bed cell: its stored value is K7's own.
- The bed is a function of the stored pre-floor surface of the cell set, the lakes and the sea level alone, so for one K7 layout and one cell set it is the same at any thread count and schedule (CON-14); a different tile layout or halo is a different K7 world (ADR 0119, GEN-182) and gives a different surface and so a different bed.
- cause: GEN-167's H1 zone squares clip a lake at the zone edge, GEN-210's sea floor lifts the clipped bed outside the zone to a pad at the sea plus 0.376 m, and GEN-206's rim floor stands a wall on the zone edge (frame 34611, the coast's walled ponds, 35 straight runs of the coast on H1 lines)
- the flood starts from the zone's wet cells of l (zone cell and surface under l's effective level, not a seed the level stage left dry, GEN-219); a zone cell at or above the level is dry ground inside the zone and does not pass the flood
- the surface is the pre-floor stored surface: `B` plus the change K7 gives a cell before the floors bind, rounded to the 0.25 m of the record. A floor only raises a cell and a bed cell is not raised, so the flood over the floored surface (the stored one) gives the same bed: there is no fixed point
- the sea guard reads `B`, not the surface: an inland bed lies under the sea level (alpine lakes 47 and 8: 209 and 452 cells at or under 0 m on the bench), and no bed cell has `B` at or under the sea on the bench; the guard keeps a lake whose level is above a coast's land from flooding the sea
- the H1 spill cell: the floors still leave it alone (K7's outlet); bench (coast, taper 40): the 32 overflowing lakes have 208 dry cells beside their water inside their spill H1 square, 37 of them under the lake's level and 81 under the level plus 0.377 m, scattered (about one a lake), so no square-shaped feature; the census (`lake_holes`) keeps its guard on that cell and does not see them: a record, not a gate; exempting only the fine outlet path instead of the H1 cell is not done
- no spill guard: the effective level (GEN-219) bounds the flood at the fine sill, so the flood does not walk down an outlet; the H1 cell of the spill keeps its exemption from the floors (GEN-206, GEN-210), read from `spill_id` as `(low half, high half modulo the H1 cells of a face)` for the plane grid and the compact grid alike (TEST-211)
- the flood is set-wide: its reach beyond the 64 steps of GEN-209 is needed (piedmont lake 24: 838 of 1,542 bed cells beyond 64 steps from the zone's water; coast lake 26 3,604 of 5,328, lake 33 2,509 of 3,503, lake 8 1,197 of 3,079), and a capped flood would end on a square of the grid
- the cell set is part of the result: a bed stops at a cell of no baked tile (the writer bakes the commit's whole tile set together, ADR 0136); a lake whose bed crosses the commit's edge is cut there, a known limit like the cube face's edge. This is the bench rule, not the final one: the stitch across commit edges is a requirement of the planet bake, before any planet bake (ADR 0136 point 7, `docs/status.md`); on the bench 20 bed cells of one coast lake lie next to a cell of no baked tile
- the writer holds K7's pre-floor value of every cell a floor raised (`K7Result::raised`, sparse) beside the stored cores; the base is read at the visited cells only
- GEN-182 is about K7's result and holds: K7's change of a tile is the same bits in any region. What the writer stores is not K7's result alone: the floors' lifts and, with this rule, the bed's restored cells (a tile's core and change) and the water section depend on the commit's cell set; two commits of different cell sets can store different bytes under one tile key (the key carries no cell set: every commit has a store directory of its own). ADR 0136 (accepted) carries this reading of CON-30 for the writer and the region-edge seam (the stitch across commit edges is tracked in `docs/status.md`, before any planet bake)
- the bed runs with the pocket switch of the writer (`LBake::holes`, a halo of 64 or more): a layout with it off (fixtures with a halo under 64) has no bed, and its floors bind as before
- the stage order of the bake is K7 on every tile, the level stage and the refloor (GEN-219), the bed, the basin tables, the masks, the fill plane (GEN-213 reads the writer's lake cells with the bed's cells in them and fills none of them)
- K7's tile stats (`LTileStats`) describe the pass's floored surface, as before; a bed cell's restored value is not in them
- two lakes' beds that meet: a cell both reach goes to the lowest id; a fine corridor under both levels sets both lakes at the lower of their levels (GEN-219), so the water surface does not step at the meeting; the census reports the lake pairs still more than 0.25 m apart in level (`lake_step_cells`, a record: coast at taper 40 0 cells after GEN-219, 1,864 before)
- a bed cell is in the lake's bowl (GEN-167) and in the cells the fill plane leaves unfilled (GEN-213)
- the L tile's key carries the rules (`RIM_FLOORS_VERSION`, 5)

#### Scenario: A bed beyond the zone and beyond 64 steps
- **WHEN** a lake's zone holds water, the ground past the zone's edge stays under the level for 100 cells (a plain), a ridge above the level closes it on the far side, and the tile layout has the plain across three tiles
- **THEN** every plain cell is wet with the lake's label, the cells above the level are not, the result is the same on one thread and on four, and no cell of the plain stands at a floor

#### Scenario: The guards
- **WHEN** a bed would join another lake's zone, a cell with `B` at or under the sea, and a cell of no baked tile
- **THEN** the flood stops at each, the cells beyond are dry, and a cell two beds reach goes to the lower id

### Requirement: GEN-220 The climate block stores the temperature at sea level and the fragment applies the lapse with its own height
The climate block's temperature SHALL be the temperature at sea level T0, and the temperature at a point at height `h` metres above the datum (the reference surface where the bake's sea level is 0, not the water level W) SHALL be `T0 - LAPSE_C_PER_KM * max(h, 0) / 1000` with the climate's own lapse rate (`global::LAPSE_C_PER_KM`, 6.5 K per km): the fragment and the CPU query (`ClimateTexture::sample_at`) apply it with the same constant (CON-28), the shader's copy of the constant formed from the Rust one.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E3, order #217), owner, 2026-12-08 (S-GroundTex-1: one atlas and the climate at sea level), SPIKE-156, GEN-021, CON-28, CON-14
Detail:
- T0 has no height term: a field without a bake takes it from its seed and the texel's direction (`temperature_c(seed, d, 0)`), so it does not depend on the field's heights; the precipitation is as before;
- a bake's lattice temperature was made with the bake's own elevation `e` (as the source gives it, the body's relief scale included, so the fragment's lapse at the scaled mesh height gives back the bake's own temperature, GEN-033): the reader's source converts each lattice sample to `T + LAPSE_C_PER_KM * max(e, 0) / 1000` before the integer reader reads it, so the block is the reader's value of T0 (interpolated in the lattice's own cells like every channel);
- the stored value is the f16 rounding of T0 (GEN-021's declared quantisation); the shader's decode is exact and its lapse is one f32 product, so the shader's temperature is within 0.01 K of the twin's (`sample_at` in f64 over the stored words) from 100 m below the datum to 9,000 m;
- `CLIMATE_VERSION` 2 and `HEIGHT_CLIMATE_VERSION` 2: the version words change, so every mesh key changes; the committed known answers of the climate content hashes are re-recorded;
- bound (S-GroundTex-2 E3): the iso-line of a temperature moves by less than 5 m from one level of the plan to the next on the knee fixture (a coast from which the ground rises 1 : 1 to 300 m, so its height crosses 100 to 300 m over 200 m of ground); the construction before this change moves it by up to 1,400 m, which the test shows. The block's f16 step (GEN-021) limits the bound to steep lapses: on the gentle `lod-step` ramp (0.4 K a km) the same rounding moves an iso-line by about 8 m per pair (measured once, not asserted), which is the block's declared quantisation; the bound is for the block with the point's true height, the mesh heights of the levels being the normals' business (E2);
- the coupled lens (VIEW-053) stores its lens colour plus the lapse of the lens's own height, so the fragment's lapse returns the lens value to within the sub-cell difference of the two heights.

#### Scenario: Sea level
- **WHEN** the climate of one tile is built from fields whose heights differ by hundreds of metres
- **THEN** the temperature texels are equal, and over a bake they are the reader's value of the lattice's temperature plus the lapse of its elevation

#### Scenario: The lapse is applied with the fragment's height
- **WHEN** the temperature is taken at heights below the datum, at it and 1,000 and 9,000 m above it
- **THEN** it is T0 below and at the datum, and T0 less 6.5 and 58.5 K above it, on the CPU and in the shader to 0.01 K

#### Scenario: The iso-line over the levels
- **WHEN** the iso-line of several temperatures is found on the knee fixture from the blocks of consecutive levels, 8 to 17, with the point's true height
- **THEN** it moves by less than 5 m per level pair

### Requirement: GEN-221 The surface material point query
The surface material at a direction `d` of a body SHALL be one pure CPU function (ADR 0138 points 6 to 8), f64 and bit-exact on any platform and thread count (CON-14), of the body's table (WDEF-021), its regions (WDEF-012) and the driver vector at `d`, read only from keyed sources at fixed cells (the Detail's table). No input SHALL depend on which tiles are resident, cached or planned, or on how the work is partitioned (CON-29, CON-30). The answer SHALL be the weight of every material of the table, each in `[0, 1]`, summing to 1 within 1e-12, the dominant material (the largest weight; the lower id on a tie), the driver vector and the identity of the query.

Verify: A
Status: active
Source: ADR 0138 points 3, 4, 6 to 9, 11 and 14, S-GroundTex-3 E2, CON-07, CON-14, CON-29, CON-30, GEN-019, GEN-071, GEN-126, GEN-220, WDEF-006
Detail:
- the sources: the authoritative surface (the world's height field), the field's climate block, the commit's channel planes (`ChannelSource`, bilinear in the planes' own grids) when the caller gives them, and the liquid source, which the caller always gives (the body's connected sea from its ocean mask, and lakes where the source holds them); a cache may memoise a read and nothing else, and the query holds no state, so an edit and its revert give the fresh answer;
- the identity: the surface material hash (WDEF-022, with `MATERIAL_FUNCTION_VERSION` 1 and the implementation id `surface-material-v1`) folded with the field's identity (its implementation id, version, seed and climate version word, which carries `CLIMATE_VERSION` and the lapse of GEN-220), the channel source's and the liquid source's identities, and the body's radius and sea level; it names the sources, so two sources that read the same planes (one commit, or the same planes split into two) may have different identities while the weights, the drivers and the dominant material are bit-identical;
- the driver vector (WDEF-021's channels), with what each reads and its value without a channel source:

| # | channel | value at `d` | without channels |
|---|---|---|---|
| 0 | `slope_cos` | `n . d`, `n` the bilinear of the lattice normals (GEN-019's vertex rule, ADR 0073, from the field's heights) at the four corners of `d`'s cell of the level-13 tile of 32 cells that holds `d`, normalised: the landform scale, a fixed cell of the body's lattice (level 13, 32 cells: `pi R / 2 / 2^18`, about 38 m on the Earth, 10 m on a body of 1,737 km; the preset's slope corners are tuned to the Earth's 38 m) | - |
| 1 | `height_m` | `h - W`: `h` the field's height at `d`, `W` the body's sea level (WDEF-006) | - |
| 2 | `liquid_depth_m` | the liquid source's depth at `d`: `max(W - h, 0)` where the body's ocean mask holds `d` (`ocean_at`, the connected sea), the depth under a lake where the source holds one, else 0; so dry ground below `W` away from the sea is not seabed | - |
| 3 | `temperature_c` | the climate block of the level-13 tile, bilinear at `d` in f64 over its stored values: `T0 - LAPSE_C_PER_KM max(h, 0) / 1000` (GEN-220) | - |
| 4 | `precipitation_mm` | the same block's precipitation | - |
| 5 | `soil_depth_m` | the deposited depth (GEN-119) | 1 (GEN-071's neutral) |
| 6 | `moisture` | the stored moisture, else the wetness of the drainage area (GEN-071) | 0.5 |
| 7 | `insolation` | the insolation of the latitude (GEN-071's neutral; no plane holds it) | - |
| 8 | `fill_depth_m` | the pit depth (GEN-120) | 0 |
| 9 | `erosion_depth_m` | the erosion depth (GEN-126) | 0 |
| 10 | `breakup` | GEN-222 at `d` | - |

- the tile of a read is `TileId::from_direction`'s, so a direction on a tile edge belongs to one tile; two tiles share the lattice directions and heights of their common vertices (the heights come from the field, never from a mesh), so the normal and the climate are continuous across a level-13 tile edge;
- the region: every region item of the body, in every layer, sorted by application order (the layer it is filed in, so a mode-2 region sorts by its mask layer, in the stack order of ADR 0007, then priority, then id); the last that holds `d` (WDEF-012's inside test, a point on an edge inside) sets the rule; its surface type's rule adds its bias to a channel before every response reads it and multiplies a material's suitability or coverage by its scale; no region, no rule;
- a response's value `r(x)` of the trapezoid `[a, b, c, d]` at `x = channel + bias + k (breakup - 0.5)`: 1 for `b <= x <= c`, `(x - a) / (b - a)` for `a < x < b`, `(d - x) / (d - c)` for `c < x < d`, 0 otherwise;
- substrates: the suitability `s_i` of a substrate is its scale times the product of its responses; `S` is their sum (the fallback has no responses and is not in it); a substrate's share is `s_i / max(S, 1)` and the fallback's share is `max(0, 1 - S)`: the shares sum to 1, are continuous in the inputs where no response has a step (WDEF-021), and give the fallback everything when no substrate responds;
- overlays: the coverage `c_k` of an overlay is its scale times the product of its responses, clamped to `[0, 1]`; from the topmost overlay down, an overlay's weight is `c_k` times what the overlays above it leave (`1` less their coverages, multiplied), and the substrates' shares are multiplied by what all overlays leave;
- the query refuses a body whose radius is above 6.0e7 m (GEN-222's cell range) and a direction that is not a finite non-zero vector, naming it;
- the query's cost (BUDG-003) is reported by a tier-A timing over 1,000 directions, not gated;
- the current lit path is unchanged: LOOK-008, GEN-072, REND-055 and REND-056 stay as they are until E3's switch amends them (ADR 0138 consequences); LOOK-008's surface-type input is fed 0 today and reads no region (audited in `openspec/changes/archive/2026-12-09-material-table/proposal.md`);
- not covered: driver paint (ADR 0076, no paint layer yet); lake shores (the shore entries read the height above the sea level; `liquid_depth_m` covers a lake where the liquid source holds one); a lake source over the store (the trait is given; the store's lakes are a later reader).

#### Scenario: Residency and partition
- **WHEN** the query runs at about 1,500 directions (cube face edges and corners, the poles, and level-13 tile edges and vertices included) on 1 and 8 threads, in two orders, with a memoising cache of the field's height reads evicted at random between queries, and with the channel planes split into two commits at a tile boundary against one commit holding both
- **THEN** every answer's weights, drivers and dominant material are bit-identical (and the identity too, except where the sources differ by name)

#### Scenario: Zero-sum
- **WHEN** no substrate responds at a direction (every suitability 0) and no overlay covers it
- **THEN** the fallback's weight is 1 and every other weight is 0

#### Scenario: A surface type is a driver
- **WHEN** a region of type `snow` covers a direction at 2 C, a region of type `rock` covers a gentle slope, and a mode-2 region of type `sand` lies over a mode-0 region of type `grass` of another layer, in both stack orders, with a direction on their common edge
- **THEN** the first moves weight to `snow` through the temperature bias, the second to `rock` through its scale, the third takes the rule of the region last in application order, no weight is set by a type, and no height key or footprint hash changes

#### Scenario: Edit and revert
- **WHEN** a region's surface type is changed and changed back, and the table is edited and restored
- **THEN** the answers after the revert equal the fresh answers bit for bit

### Requirement: GEN-222 The break-up noise on world cells
The break-up `b(d)` at a direction `d` of a body of radius `R` SHALL be integer-hash value noise on planet-fixed world cells, in `[0, 1]`, continuous over the whole sphere (ADR 0138 point 8): no plane is chosen from the direction alone, the three planes are blended by weights continuous in `d`, and the GPU (E3) forms the same cells from the node's integer anchor (CON-11). It SHALL be the same bits on every platform (CON-14) and carry a version (`BREAKUP_VERSION` 1) that the surface material hash folds (WDEF-022).

Verify: A
Status: active
Source: ADR 0138 point 8, CON-11, CON-14, REND-055, REND-076, S-GroundTex-3 E2
Detail:
- the position `p = R d` on the reference sphere in metres, in units of 1/32 m: `q = 32 p`; per axis the cell `c = floor(q)` and the fraction `f = q - floor(q)`; a caller with an integer anchor passes the anchor and its local offset, and the function moves the offset's whole part into the cell first, exactly, so both forms give the same bits; `R` at most 6.0e7 m, so `|c| < 1.92e9`, within the GPU anchors' 32-bit range with 10 % margin;
- the planes: `x` over `(y, z)`, `y` over `(z, x)`, `z` over `(x, y)` (`plane` 0, 1, 2); their weights `w_a = max(|d_a| - 1/2, 0)^2`, normalised to sum 1 (the sum is above 0.006): the blend is C1 where a plane comes in, so a gradient of `b` has no crease;
- two octaves, `(shift, salt, amplitude)` = `(10, 4, 0.65)` and `(8, 5, 0.35)` (cells of 32 m and 8 m): on a plane with in-plane axes `u, v`, the octave's cell `i = c_u >> shift` (floor), its position `t = ((c_u - (i << shift)) + f_u) / 2^shift`, the same for `v`; the corner values are `hash(i, j, plane, salt) / 2^32` and the octave's value is their bilinear blend with the weights `3t^2 - 2t^3`;
- the hash on 32-bit wrapping integers: `x = (i as u32) * 0x8da6_b343 ^ (j as u32) * 0xd816_3841 ^ (16 * plane + salt) * 0xcb1a_b31f`, then `x ^= x >> 16; x *= 0x7feb_352d; x ^= x >> 15; x *= 0x846c_a68b; x ^= x >> 16`;
- `b = sum over planes of w_a times the sum over octaves of amplitude times value`;
- the lengths (1/32 m, 32 m and 8 m) are ground-detail scales, not body parameters (ADR 0108 audit line);
- bound: for a body of radius 1e4 m to 6.0e7 m, two directions whose points `R d` are 1 cm apart, in any direction, differ in `b` by at most 2e-3 (the octaves' slopes `1.5 sqrt(2) 0.65 / 32 + 1.5 sqrt(2) 0.35 / 8`, 0.136 per metre, plus the weights' slope, of order `1 / R` per metre and negligible against 0.136 per metre over that range); continuity holds on any body.

#### Scenario: Continuous
- **WHEN** `b` is evaluated at points 1 cm apart along paths that cross the planes' blend zones, a cube face edge, a cube corner, an octave cell edge and the 1/32 m cell edge
- **THEN** no step exceeds 2e-3, and every value is in `[0, 1]`

#### Scenario: Anchored to the world
- **WHEN** `b` is evaluated at a point through its integer cell and fraction, and through an anchor cell plus a whole-cell offset and the same fraction
- **THEN** the two are bit-identical

### Requirement: GEN-223 The fixture base reads its climate channels bilinearly
The fixture base of the `--regions` world (`FixtureLattice`, VIEW-079) SHALL answer a lattice node between the coarse in-memory lattice's nodes with the bilinear blend of the four coarse nodes in the precipitation and in the temperature at sea level (GEN-220: each node's temperature plus the lapse of its own elevation), less the lapse of the node's own elevation; the elevation stays as it was (bilinear off the regions' rectangles, the exact base inside them). A coarse node off the rectangles SHALL read as the coarse lattice gives it.

Verify: A
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 side track S2; the owner's F9 frame 27989), GEN-220, GEN-177, VIEW-079
Detail:
- why: the fixture read the climate of the cell corner (`i / ratio`), constant over each coarse cell; the coarse in-memory lattice has 1,024 cells a face edge (about 9.8 km on Earth), its cells on the tile grid, so the surface material's precipitation responses drew one material per node: the 8 to 10 km squares of F9 27989;
- the blend runs in the order the elevation was always blended, so the elevation's bits are unchanged; the continent stays the cell corner's;
- the fixture lives in memory (sampled before the first frame of a run, no stored key), so no cache holds the old climate;
- the field's climate version word does not change with this rule: a persistent mesh cache over the `--regions` world would need it (or a fixture version folded in) to change;
- production stores read their bake with `read_lattice`, bilinear in every channel: only the `--regions` world changes.

#### Scenario: Between coarse nodes
- **WHEN** a lattice node lies between coarse nodes, inside a region's rectangle or outside it
- **THEN** its precipitation and its sea-level temperature are the bilinear blend of the four coarse nodes', and neighbouring nodes differ by the coarse step over the ratio, never by a coarse step

#### Scenario: On a coarse node
- **WHEN** a lattice node coincides with a coarse node off the rectangles
- **THEN** it reads the coarse node's values bit for bit

### Requirement: GEN-230 Where a world has relief recipes, the local relief replaces the crease band on land
Where the erosion layer is read (GEN-112) on a body with a sea level and a relief recipe table (GEN-232), the erosion field SHALL draw `h = h_pre + F f R` followed by GEN-234's safety net (terms defined in Detail): `f = smoothstep(sea, sea + 2.5 m, B + L)` on the stored base plus faded plain change, `h_pre` the halo-blended ground with pinned crease detail scaled by `1 - f`, `R` GEN-232's unscaled blended relief, and `F` GEN-234's shore and river fade. Worlds without a recipe table, and bodies without a sea level, SHALL draw today's field bit for bit with today's keys.

Verify: A
Status: active
Source: ADR 0144 points 1, 4, 5 and 9 (accepted, owner 2026-12-17), S-Erosion-10 E1, SPIKE-166 (`spike/local-relief`: `results/e1-step0b.md` section 4, the split `B + L` over 2.5 m), owner 2026-12-18 (crease share pinned per ADR 0122 point 1), ADR 0098, ADR 0122, GEN-099, GEN-109, GEN-187, GEN-205, CON-05, CON-14, CON-29, CON-30
Detail:
- `B + L`: the stored surface: the base composed as GEN-099 composes it, without detail, plus the faded plain change (GEN-188, GEN-113); no halo weight, no crease, no relief;
- `f = smoothstep(sea, sea + 2.5 m, B + L)`: the relief share; `1 - f`: the crease share;
- `h_pre`: the ground without the relief: the base plus GEN-205's faded change (the halo-blended read), with the crease detail of GEN-109, pinned as GEN-187 pins it, times `1 - f`, composed as GEN-099 composes the detail; where `h_pre` stands under the sea while `B + L` stands over it (GEN-205's ramp), `s_sea = 0` (GEN-234) and no relief is drawn;
- `R`: the blended relief of GEN-232, added after the composition (not scaled by the relief factor `k`); `F`: the shore and river fade of GEN-234;
- the split reads `B + L`, not `h_pre`: `h_pre` holds the crease share, so a split on it would read itself; it reads the plain change, not GEN-205's blended one, since the halo's wet test reads `h_pre` (GEN-205) and so `f`;
- `f` reads no halo weight, pin, crease or relief: `f` is a function of `B + L` alone (the same bits with the crease share's pin on or off) and C1, as the C1 base and the C1 plain read are;
- at and under the sea (`B + L <= sea`) `f` is 0, no relief is drawn and the height is `h_pre` with the whole crease detail, pinned (ADR 0098, ADR 0122 point 1);
- at every layer cell centre more than two cells from a cube edge the crease share's pinned detail is 0, so `h_pre` there is the base plus GEN-205's faded change (GEN-205's wet estimate reads it);
- `RELIEF_SPLIT_M` and the shore band's floor (GEN-234) are heights over a water level, not lengths tied to the body's radius (ADR 0108);

| constant | value | meaning |
|---|---|---|
| `RELIEF_SPLIT_M` | 2.5 m | the land split's width over the sea level |
| `LOCAL_RELIEF_VERSION` | 1 | the stage's version, in the field's keys |

- keys: `LOCAL_RELIEF_VERSION`, the hash of the recipe table's canonical text and the content hash of every stamp pack the table names (GEN-233) enter the field's inputs hash, and the implementation id carries `+localrelief` appended last (the relief channels' `+relief` is the earlier one); a world without a recipe table adds nothing;
- no process-global state: the recipes reach the field through the world definition alone; no environment variable, static or thread-local selects, scales or band-limits them; a memo is a pure cache (the same bits whether it held a value or not);
- cube edges and corners: `R`, the driver lattice (GEN-231) and the stamp tiling (GEN-232) cross every cube edge and corner without a step and without a calm band: the noise terms read the world point (no face); a face-plane term is cross-faded over the 2 layer cells next to the edge by face weights `w_f >= 0`, `sum w_f = 1`, each a smoothstep (C1) of the distance to the edge, one blend of the three faces at a corner (no nested pairs);
- the blend's form: the zero-mean relief terms of independent faces (the stamps' face results) take the variance-preserving `sum w_f x_f / sqrt(sum w_f^2)`, so the relief's variance is kept; correlated or non-zero-mean values (the driver lattice's node products, the node read's displacement) take the convex `sum w_f x_f`, so a weight stays in `[0, 1]` and the displacement within `NODE_JITTER`;
- the field stays a pure function of the direction, bit-exact on any thread count (CON-14); a batch equals single reads.

#### Scenario: A world without recipes
- **WHEN** a world without a recipe table, and a body with recipes but no sea level, are read at random directions, at cell centres and across cube edges
- **THEN** every height equals today's field bit for bit, and the inputs hash and implementation id are today's

#### Scenario: The split
- **WHEN** heights of a world with recipes are read where `B + L` runs from 1 m under the sea to 4 m over it, and at coast cells whose corner estimate lies within a quarter of GEN-205's margin of the sea
- **THEN** `f` equals `smoothstep(sea, sea + 2.5 m, B + L)` bit for bit, is 0 at and under the sea and 1 from 2.5 m over it, and every height where `B + L` is at or under the sea equals `h_pre` bit for bit

#### Scenario: Keys
- **WHEN** one recipe value, the recipe order, a stamp pack's content hash and the version change in turn, and two texts with the same canonical form are read
- **THEN** each change moves the inputs hash and the implementation id carries `+localrelief`, and the two equal canonical texts give one key

#### Scenario: Cube edges and corners
- **WHEN** a world with noise and stamp recipes is read at pairs of points 0.13 mm apart across every cube edge and at every corner, and the relief's RMS is taken in the 2-cell cross-fade band and in the band from 4 to 8 cells in, at constant node products of 1 and of 0.5 over 10^5 points each
- **THEN** no pair differs by a millimetre, every weight lies in `[0, 1]`, and the band's RMS is within 0.9 to 1.1 of the inner band's

### Requirement: GEN-231 The relief reads stage drivers at the point and on a fixed node lattice
A recipe's weight (GEN-232) SHALL read only the Detail's driver table. Point drivers SHALL read the C2 driver surface `B_s + L_s` (4 x 4 cubic B-spline base plus GEN-205's smoothed layer, analytic gradient and Laplacian), never the C1 base or plain read. Node drivers SHALL read a fixed layer-cell lattice as pure functions of the world definition and node, interpolated via a smooth noise-displaced kernel, independent of residency, partitioning, or order (CON-29, CON-30). The node reach SHALL be declared and SHALL widen edit invalidation footprints. The drawn surface material SHALL never be an input.

Verify: A, B
Status: active
Source: ADR 0144 points 2 and 3 (accepted, owner 2026-12-17), owner D4 and D5 (2026-12-17: keep the displaced B-spline read; the driver table with cube-edge cross-fade), SPIKE-166 round 2, `results/e1-step0.md` (b) (the plain read's C0 gradient draws face-axis fins; the smoothed read removes them), challenge review of ADR 0144 F7 (the reach), numerics review 2026-12-18 (the C1 base's Laplacian steps at bake lattice lines: drivers read `B_s`, a C2 read, with C2 cube-edge weights; not measured in the spike, which read the C1 base), GEN-119, GEN-205, GEN-220, GEN-221, WDEF-007, STRM-034, CON-29, CON-30
Detail:

| driver | read at | unit | source | without channels |
|---|---|---|---|---|
| `slope_deg` | point | degree | `atan` of the gradient of `B_s + L_s` | - |
| `curvature` | point | 1/m | the Laplacian of `B_s + L_s`, positive in a hollow | - |
| `height_over_sea_m` | node | m | `B + L` (GEN-230: base plus faded plain change) at the node minus the sea level | - |
| `temperature_c` | node | degree C | the climate block at the node with the lapse of GEN-220 | - |
| `precipitation_mm` | node | mm/yr | the climate block's precipitation | - |
| `hardness` | node | 0-1 | the seed lithology | - |
| `soil_depth_m` | node | m | the deposited depth (GEN-119) | 1 |
| `moisture` | node | 0-1 | the stored moisture (GEN-119) | 0.5 |
| `erosion_depth_m` | node | m | the erosion depth (STRM-075, GEN-126) | 0 |
| `fill_depth_m` | node | m | the pit depth (GEN-213) | 0 |
| `node_noise` | node | 0-1 | a noise of the node's direction | - |

| constant | value | meaning |
|---|---|---|
| `NODE_STRIDE_CELLS` | 2 | nodes at every 2nd layer cell centre of a face (about 203 m on the production layer) |
| `NODE_JITTER` | 0.6 | the largest displacement of the kernel's read point, in node spacings |
| `NODE_REACH_CELLS` | 7 | the declared reach of the relief's reads, in layer cells |

- the driver names are the relief's own set, distinct from WDEF-021's driver vector (`slope_cos`, `height_m`, GEN-221);
- the point drivers read `B_s + L_s` whatever GEN-205's halo weight is (also on water and its ring, where the drawn change is the plain read): the drivers have no gradient kink on the layer's or the bake's grid; `B_s` serves the drivers only, the drawn base stays GEN-099's, and no height bound (GEN-203) reads it;
- `B_s` is the cubic B-spline of the bake's samples: positive weights summing to 1 over the 4 x 4 stencil (within its range, reproducing a plane, C2), the bake's own `kernel_read`; across a cube edge each face's analytic slope and Laplacian of `B_s + L_s` are cross-faded by face weights that are C2 (the quintic `t^3 (6 t^2 - 15 t + 10)` of the distance over 2 cells; the driver values are blended, the weights' own derivatives do not enter), so the drivers have no step at the band's ends;
- no driver reads GEN-205's halo weight;
- the lattice read: per recipe the product of its node-driver trapezoids is formed at each node, and those products are read at the point by a quadratic B-spline over 3 x 3 nodes, at the point displaced in face coordinates by a smooth noise of its own lattice (per axis `NODE_JITTER (0.5 + 0.5 n_a / N) n_x / N`, `n_a`, `n_x` gradient noises and `N` their value bound: at most `NODE_JITTER` spacings); the point drivers' trapezoids multiply after the read (GEN-232);
- across a cube edge the faces' lattice reads, and their displacements, are cross-faded by the convex blend of GEN-230; a node beyond a face's edge is the neighbouring face's node at that direction;
- the reach: the kernel's support (1.5 nodes) plus the displacement (at most 0.6 nodes, also in a cross-fade) is 2.1 nodes, 4.2 cells; a node's `B + L` reads the plain read's 4 x 4 stencil, 2 cells more: 6.2 cells, declared as 7; the point drivers (2 cells of the layer, 2 of the bake's lattice) and the lake reach of GEN-234 (3 cells and the point's cell) lie within it; the displacement noise reads no data;
- the footprint: where the field has recipes, its read reach (the distance in layer cells within which a change of the stored data or of a node input can move a height, the quantity STRM-034's halo and the commit's invalidation widen by) is the larger of its reach without recipes (GEN-205's halo included), `NODE_REACH_CELLS`, and for stamp recipes `ceil(max_stamp_cell_m / cell_m) + 3` (STRM-034); a tile beyond it keeps its key, a tile within it is rebuilt, and either equals a fresh build (CON-29);
- the surface material table (WDEF-021) and the point query (GEN-221) are not read: material follows the final slope (ADR 0138), so reading it would close a cycle.

#### Scenario: The point drivers
- **WHEN** the slope and curvature drivers are read over a non-flat bake base along scans across layer cell lines, cell-centre lines and bake lattice lines, on water, on its ring and away from it, and at pairs 1e-7 cells apart across those lines and across both ends of a cube edge's cross-fade band
- **THEN** they equal the slope and Laplacian of `B_s + L_s` from the analytic gradients within 1e-9, and no pair's curvature differs by more than 1e-6 1/m

#### Scenario: Residency
- **WHEN** one point is read cold, after its neighbours' tiles, after other faces' tiles, and in batches of 1 and 8 threads
- **THEN** every driver, weight and height has the same bits

#### Scenario: The reach
- **WHEN** a commit changes `L` in one inland cell and in one coast cell whose change flips a sea wet flag, and tiles at the read reach and one cell beyond it are asked whether the change reaches them
- **THEN** the tiles within the reach are invalidated, the tile beyond it keeps its key, and every tile's heights equal a fresh build's

### Requirement: GEN-232 Relief recipes are world data and compile to one plan
The WorldDefinition SHALL hold per body an optional relief recipe table: recipes, each with a method (`noise` or `stamps`), its terms, its driver responses and a slope limit, one fallback recipe and the blend's power. Loading SHALL refuse a fault of the Detail naming the body, the recipe and the key. The table SHALL compile to one plan (`ReliefPlan`), a flat versioned buffer that the CPU evaluates and the oracle twin reads (GEN-235). The relief at a point SHALL be `R = sum_i s_i r_i v_i`, with no weight threshold: a recipe of weight 0 adds exactly 0.

Verify: A
Status: active
Source: ADR 0144 points 2 and 4 (accepted, owner 2026-12-17), owner D3 and D5 and the stamps-data note (2026-12-17: recipes from runtime data hashed into the field key, the plan to the twin as a buffer, a `Heightmap(stamp_id)` seam), S-Erosion-10 E1 (noise and stamps per recipe, a slope limit per recipe; owner flight 2026-12-17: tiles held back as too steep over stamps), SPIKE-166 round 2 (`recipes-r2.txt`), WDEF-021, GEN-221, CON-05, CON-06
Detail:
- weights: `w_i`, for each recipe but the fallback, is the lattice read of its node products (GEN-231) times its point-driver trapezoids; `S = sum w_i`; where `S > 1` each `w_i` is divided by `S`; the fallback's `w` is `max(0, 1 - S)` times its node product and its point-driver trapezoids (a fallback without any takes the node product alone); with `m = max_j w_j` the shares are `s_i = W (w_i / m)^p / sum_j (w_j / m)^p`, `W = min(1, sum_j w_j)`, `p` the table's blend power, an integer from 1 to 4 (1 linear), the power by repeated multiplication; every `s_i` is 0 where `m = 0`; so `sum s_i = W <= 1`;
- a trapezoid `[a, b, c, d]` is GEN-221's response: 1 on `[b, c]`, linear on `(a, b)` and `(c, d)`, 0 elsewhere;
- `r_i` in `[0, 1]`: the recipe's amplitude response, a trapezoid over `slope_deg` floored at the recipe's slope floor, times a trapezoid over `height_over_sea_m`;
- a recipe's bounds `[-neg_i, pos_i]` at response 1 are the sum of its method's rows of GEN-203's table (noise: the fBm row plus the gully row; stamps: the stamp row), computed from the plan; `A_neg` (GEN-234) and `R` use the same `s_i r_i` bits;
- `v_i`: the method's value at response 1: `noise`: the recipe's octaves of a basis (perlin, billow or ridged) times `2 a_o inv_norm A`, with derivative damping and a domain warp, plus fall-line gullies; `stamps`: a hex tiling of exemplars of one pack family (GEN-233), three taps blended by `sum wt e / sqrt(sum wt^2)` with `sum wt = 1`, each tap a bilinear read, turned and offset per hex vertex, times `A`;
- the method is per recipe: one table may hold noise and stamp recipes;
- the stamp-source seam: a stamp recipe names `stamp = Heightmap(<stamp_id>)`; the plan holds per stamp id a pack slot (the pack's content hash, its family and the manifest's `[min, max]`, GEN-233); a stamp id no pack supplies is refused;
- the slope limit is a guard (owner, 2026-12-18): each recipe has `slope_max_deg` (default 90, no limit); the compiler refuses a recipe whose proven slope bound `S_i` exceeds `tan(slope_max_deg)`, naming the recipe, `S_i` and the limit; there is no per-point cap; `S_i` bounds the slope of `v_i` at response 1 inside one face's tiling only, not the drawn slope (the gradients of `s_i`, `r_i`, `f`, `F` and the stamps' cube-edge face weights times their values add to it); `S_i` is computed from the compiled plan over every octave it holds, by the factors below (proofs: `spike/local-relief` at ca5e1c8c4, `results/e1-step0c.md` section 3):

| factor | bound |
|---|---|
| `G`, the gradient noise's gradient per lattice unit | `1.85 G_N`, `G_N <= 3.80` (proven by interval branch and bound; numeric maximum 3.75) |
| `H`, its Hessian per lattice unit squared | `1.85 x 101.844` (maximal row sum) |
| basis derivative `B` | 1 perlin; 2 billow and ridged |
| basis second derivative `B''` | 0 perlin; 20 billow and ridged (at `n = 0`) |
| basis value `N_B` | 1.9173 perlin; 2.9399 billow and ridged (GEN-203) |
| warp Jacobian `|J|` | `1 + W (sqrt 3 G / c_w + 2 sqrt 3 N / R)`, `R` the body radius |
| damping derivative | `|grad d_o| <= 0.6495 sqrt(k) |grad D_o|`, `|grad D_o| <= sum_{o' < o} A a_o' (B H / c_o'^2 + B'' (G / c_o')^2 + B G / c_o' |grad d_o'|)` |
| fBm | `2 A inv_norm sum_o a_o (B G / c_o + N_B |grad d_o|)` |
| gullies | `G_m inv_gully_norm sum_g a_g 2.8444 x 14.6634 / c_g` |
| noise recipe | `|J| (fBm + gullies)` |
| stamps | `A L_face (sqrt 3 |(D_u, D_v)| / texel + E 12 sqrt 3 / hh)`, `D_u`, `D_v` the family's largest adjacent differences, `E` its largest magnitude, `hh = cell sqrt 3 / 2`; `L_face = 1.5` and `12 sqrt 3` each taken with a stated margin of 1 % (a corner maximum and a centroid maximum) |

- the plan: per recipe its terms (cell in metres, weight, rotation index, salt), trapezoids, method, stamp slot and slope bound; its version and bytes are a pure function of the table and the packs' manifests; the CPU reads its terms from the plan, not from the text;
- faults loading refuses: a value that is not finite; an unknown section, key, driver, basis or method; more than 8 recipes (the plan's fixed slot count, SPIKE-166's `MAX_RECIPES`); no fallback or more than one; a trapezoid whose corners decrease; an amplitude, a cell or a texel at or under 0; a min wavelength above the wavelength; a gain at or under 0; a lacunarity at or under 1; a derivative damping, a warp or a gully depth under 0; a gully slope ramp whose first corner is at or under 0 degrees (the fall line is undefined on flat ground); a blend power outside the integers 1 to 4 (recipes-r2 uses 3; integer powers keep the CPU and the twin on exact multiplications, numerics review 2026-12-18); a stamp recipe without a stamp id; a slope limit outside (0, 90];
- the table enters no node hash (as WDEF-021's); it enters the field's inputs hash through GEN-230, so a table edit re-keys every tile of the body over the layer (CON-05, CON-06); its place in the definition file and canonical form are specified by WDEF-023.

#### Scenario: The table
- **WHEN** a table with a noise and a stamp recipe and a fallback is loaded, written and read back, and tables with each fault of the Detail are loaded
- **THEN** the first round-trips bit for bit and compiles to the same plan bytes twice, and each fault is refused naming the body, the recipe and the key

#### Scenario: The shares
- **WHEN** weights are read over random drivers, with `S` under 1, at 1 and over 1, with blend powers 1 and 3, with every weight 0 and with every weight 1e-120
- **THEN** every share is finite and lies in `[0, 1]`, the shares sum to `min(1, sum w)` within 1e-12, a recipe of weight 0 adds exactly 0, all-zero weights give all-zero shares, and the fallback's weight is `max(0, 1 - S)` times its node product and point trapezoids

#### Scenario: The slope limit
- **WHEN** a recipe is compiled with a limit above its slope bound and with one below it
- **THEN** the first compiles and the second is refused naming the recipe, its bound and the limit

### Requirement: GEN-233 A stamp pack's exemplars are soft-clipped and its manifest records their exact range
A stamp pack SHALL hold, per family, exemplars high-pass filtered and scaled to unit RMS, then soft-clipped by the smooth curve of the Detail to at most 3.5 RMS, and a manifest recording per family the exact `[min, max]` of the clipped values. Each range SHALL contain 0; a family whose range does not SHALL be refused. The manifest's values SHALL enter the pack's content hash, and the hash the field's keys (GEN-230).

Verify: A
Status: active
Source: owner 2026-12-18 (B3: soft clip at +-3.5 RMS, the manifest's per-family min and max in the pack's hash), `results/e1-step0b.md` section 2 (rock exemplars to -6.95 RMS; the clip halves the rock band: negative bound 36.1 m to about 18.2 m), ADR 0144 point 4, GEN-203, CON-05
Detail:
- the soft clip: `c(e) = e` for `|e| <= 2.5`; `c(e) = sign(e) (2.5 + tanh(|e| - 2.5))` beyond (`libm::tanh`, so the bytes and the hash are the same on every platform): monotone, C2 at the knee, `|c(e)| <= 3.5` (equal only where f32 rounds `tanh` to 1, beyond about 10.8 RMS);
- the range is taken over every texel of every exemplar of the family after the clip, in the values the reader reads (decoded, f32);
- the content hash: SHA-256 over the manifest (families, exemplar sizes, texel, each `min` and `max` as their f32 bits) and the exemplars' bytes in the manifest's order;
- E1's pack is the spike's generated exemplar family, made under this rule; heightmap packs from files are out of E1 (the seam only, GEN-232).

#### Scenario: The clip and the manifest
- **WHEN** a family with values from -7 to 3 RMS is packed, and its manifest is read
- **THEN** no value exceeds 3.5 in magnitude, values within 2.5 are unchanged bit for bit, the manifest's range equals the packed values' min and max exactly, and changing one texel changes the hash

### Requirement: GEN-234 The relief fades at every water level and is 0 on a river line
The relief SHALL be scaled by `F = s_sea s_lake s_river` in `[0, 1]` from `h_pre` (GEN-230): smoothstep fades over `band = max(0.5 m, 1.125 A_neg)` above sea and nearest baked lake bowl within 3 layer cells (reach weight `w_r`), plus 0 on river trenches rising over one cell (Detail). Afterwards the safety net SHALL raise `h` by `w max(0, min(h_pre, level) - h)` (`w = 1` sea, `w = w_r` lake). Over `>= 10^6` land points (TEST-241), pre-net binds SHALL number at most 5 per `10^6`, none deeper than 0.1 m, with 0 post-net cuts at sea or where `w_r = 1`.

Verify: A
Status: active
Source: ADR 0144 points 6 and 7 (accepted, owner 2026-12-17), `results/e1-step0.md` (a) and `results/e1-step0b.md` sections 2 and 3 (band 1.125 x the proven bound, lake reach rule 2), owner 2026-12-18 (net gate as two checks: post-net cuts 0, pre-net binds at most 5 per 10^6 land points and none deeper than 0.1 m, the values of `e1-step0b.md` section 3; bowl lift 0), numerics review 2026-12-18 (the net weighted by `w_r`, the stamps' point bound by face weights), challenge review of ADR 0144 F3 and F13, ADR 0122 point 2, GEN-165, GEN-167, GEN-206, GEN-219
Detail:
- `s_sea = phi(h_pre - sea)`, `s_lake = 1 - w_r (1 - phi(h_pre - level))`, `phi(x) = smoothstep(0, band, x)` (0 at and under the level); `band = max(0.5 m, 1.125 A_neg)` with `A_neg = sum_i s_i r_i neg_i` (GEN-203, continuous in the point); `level` is the baked level of the lake of the nearest bowl cell within 3 layer cells; `s_river` is 0 on a river line's trench and 1 a cell outside it; a bind is a point whose `h_pre` stands at or over a level and whose pre-net height lies under it; the net is continuous in `h_pre` and in the distance;
- the band: with `t = x / band`, `phi = t t (3 - 2 t)` (one evaluation form), and `x - phi A >= 0` on `[0, band]` exactly when `band >= max_t (3 t - 2 t^2) A = 1.125 A`; since `F f R >= -phi A_neg`, the drawn ground stands at or above the sea wherever `h_pre` does, and at or above a lake's level wherever `h_pre` does and `w_r = 1`; equality is touched at `t = 0.75`, so binds of an ulp are possible and are counted;
- the stamps' share of `A_neg` at a point takes `sqrt 3 A |min e| / sqrt(sum_f w_f^2)` with GEN-230's face weights (continuous; `sqrt 3` inside a face, at most `sqrt 6` at an edge and 3 at a corner), so the band has no step at a cross-fade band's edge;
- the lake reach: `d`, the distance in layer cells from the point to the square of the nearest bowl cell (GEN-167: the basin up to the spill) within 3 cells, searched over the 7 x 7 cells round the point's cell after GEN-205's lake-free box test (across a cube edge, the neighbouring face's cells, as GEN-205 reads a rim); `w_r = 1` for `d <= 2`, `1 - smoothstep(2, 3, d)` for `2 < d < 3`, 0 beyond and with no bowl cell; a tie of distance takes the lower level;
- cascades: the level is the nearest bowl cell's own lake's (GEN-219's effective level), not the highest level near the point;
- bowl lift: a point in a bowl cell has `d = 0`, so where `h_pre` is under the level `s_lake = 0` and the drawn ground stays at `h_pre`;
- the remaining binds lie where `w_r < 1`: the reach's fade lets the relief back in on ground still within the band (measured: 0-1 point of 400,000 a region, 0.04 m deep at most); there the net raises only by the share `w_r`, so a partial cut under the level is possible and is reported, and bounded by the bind gate, since every partial cut is a bind no deeper than its pre-net depth (TEST-241);
- below a lake's level and outside its bowl (`h_pre < level`, `w_r < 1`), the net lifts the ground toward `h_pre` by the share `w_r`: it removes a share of the relief's dip, never lifts above `h_pre`;
- the nearest-lake switch at a cascade (two lakes' bowls equally near) can step `s_lake`; TEST-241 reports the step;
- the river line: the trench cells of the commit's line placement (ADR 0122 point 2: the width law of GEN-165, the trench of `max(1 cell, w)`) have `s_river = 0`, rising by a smoothstep over the one cell outside the trench (ADR 0122 point 2); a commit without lines has `s_river = 1` (deferred per ADR 0122 Consequences and ADR 0129: no line placement reaches `ErosionField` today, so `s_river = 1` and TEST-241's `the_river_line_is_zero_on_the_trench` stays `#[ignore]` until line placement lands in the field);

| constant | value | meaning |
|---|---|---|
| `SHORE_BAND_MIN_M` | 0.5 m | the band's floor |
| `SHORE_BAND_FACTOR` | 1.125 | the band over `A_neg` (smoothstep's exact factor) |
| `LAKE_REACH_FULL_CELLS` | 2 | `w_r = 1` within this distance |
| `LAKE_REACH_CELLS` | 3 | `w_r = 0` from this distance |

#### Scenario: A bowl and its rim
- **WHEN** a world with recipes is read over lakes with steep rims (slope over 20 degrees) and with flat shores, on bowl points under the level and rim points over it
- **THEN** no bowl point is drawn above its level, and no rim point within 2 cells of a bowl cell is drawn under its level before the net

#### Scenario: The coast
- **WHEN** heights are read on cliff coasts and on flat coasts 0.05 to 2 m over the sea
- **THEN** no point whose `h_pre` stands at or over the sea is drawn under it before the net, and the relief at the waterline is 0

#### Scenario: Continuity
- **WHEN** heights are read at pairs 1e-7 cells apart across the reach's 2- and 3-cell distances, across `h_pre = level` inside the 2-3 cell ring with a forced bind, across the band's top, across a cross-fade band's edge on a coast at a cube edge and across a trench's fade
- **THEN** no pair differs by a millimetre

#### Scenario: A river line
- **WHEN** a commit with a line is read on the trench, one cell outside and two cells outside
- **THEN** the relief is 0 on the trench, partial in the fade and full beyond it

### Requirement: GEN-235 A WGSL twin of the compiled plan is the relief's test oracle
A WGSL compute twin SHALL evaluate the compiled plan (GEN-232's buffer, the same bytes the CPU reads) at points given in a buffer, and SHALL give `R` within 1 mm and each recipe's share within 1e-5 of the CPU's at every point, also within 2 layer cells of every cube edge and at every corner. The twin SHALL be a test oracle only: it builds no tile, takes no part in a frame, and no CPU system or field reads its output (CON-07, CON-28).

Verify: C
Status: active
Source: ADR 0144 point 9 (accepted, owner 2026-12-17), S-Erosion-10 E1 (owner at open: "reading the compiled plan from a buffer"; "cube edges and corners"), SPIKE-166 (twin 0.075-0.11 mm), CON-07, CON-11, CON-14, CON-28
Detail:
- the inputs per point: per lattice term an integer anchor and an f32 offset from it (CON-11: no planet-radius value in the shader), the face-plane point split the same way, the point drivers and the node products as the CPU read them;
- the bound is CON-14's height bound `max(1e-6 |v|, 1 mm)`, which for the relief's values is 1 mm; the shares' 1e-5 is the f32 room of the normalisation (the blend power by repeated multiplication, no `pow`);
- the shader is in a test target, not in the renderer's pipelines; the field's implementation id does not name it.

#### Scenario: The twin against the CPU
- **WHEN** the twin and the CPU evaluate one plan with noise and stamp recipes at 10^5 random points, at points within 2 cells of every cube edge and at the 8 corners
- **THEN** every `R` differs by at most 1 mm and every share by at most 1e-5, and the report lists the largest difference by region

### Requirement: GEN-236 Band-limited local relief for tiles with single-pass parent band
When building a tile of level `L` and `cells` cells on a body of radius `R` over a field with local relief (GEN-230), each relief term of scale `lambda` SHALL be weighted by `smoothstep(2 s, 4 s, lambda)` where `s = R (pi / 2) / (2^L cells)`: 0 at and under `2 s` (skipped) and 1 from `4 s`. The parent band (`2 s`) SHALL be accumulated in the same evaluation with no second pass and SHALL equal the parent tile's own band bit for bit. Levels where every term has weight 1 SHALL equal `height(dir)` bit for bit.

Verify: A
Status: active
Source: ADR 0144 point 8 (accepted, owner 2026-12-17), owner D1 guards (2026-12-17, `review/2026-12-17-e3-port-questions.md`), S-Erosion-10 E2 (`handoff-e2-2026-12-19.md`), GEN-230, GEN-232, CON-14, TEST-246
Detail:
- `band_weight(lambda, s)`: `0.0` for `lambda <= 2 s`, `1.0` for `lambda >= 4 s`, else `t^2 (3 - 2 t)` with `t = (lambda - 2 s) / (2 s)`;
- term scales: noise octaves and gully octaves use `t.cell_m`; stamp recipes use `lambda_stamp = 0.5 * cell_m`; domain warp runs once at its unmodified coordinates whenever at least one octave or gully of that recipe has `band_weight > 0`, shared by child and parent accumulators;
- coarse early-out: when every term of every recipe has `band_weight(lambda, s) == 0`, the erosion field skips driver reads, lattice reads, lake searches and relief evaluation and returns `(h_pre, h_pre)`;
- shore fade and safety net (GEN-234): `band` uses the unfiltered point bound `rel.a_neg` at every level, shared by child and parent in one pass so `h_parent` equals the parent tile's own height bit for bit even across coasts, lake rims and bowls;
- `h_origin` and `CompactTile::origin` stay the unfiltered `HeightField::height(centre)` matching `TerrainPlan`'s node origins bit for bit (`LOD-009`), while lattice and parent relative heights are `h_own - h_origin` and `h_parent - h_origin`;
- `LOCAL_RELIEF_BAND_LIMIT_VERSION: u32 = 1` enters `HeightField::band_limit_version()` when local relief is active (0 without recipes, preserving non-recipe height keys), and enters tile record keys (`cache_key_field` and persistent `PARAM_BAND_LIMIT` output parameter in `crates/cache/src/key.rs`), mesh/meshpack keys (`MESH_VERSION = 13`) and `determinism_manifest`;
- every `HeightField` wrapper (`Box`, `Bound`, `WaterBounded`, `StampStage`, `CoupledLensField`, `CancelGuarded`, `Timed`) forwards band-limited tile evaluation (`StampStage` applies its items independently to own and parent heights so state-dependent `Plateau` and `Flatten` items preserve parent parity and the 1-Lipschitz deviation bound).

#### Scenario: Smooth fade, single-pass parent parity and fine exactness
- **WHEN** a field with noise and stamp recipes is evaluated across levels 12 to 18 (including coasts, lakes, cube edges and corners)
- **THEN** terms with `lambda <= 2 s` weigh 0, terms with `lambda >= 4 s` weigh 1, intermediate terms follow `smoothstep(2 s, 4 s, lambda)`, every child's single-pass parent height equals the parent tile's own height bit for bit, and levels where every term weighs 1 equal `height(dir)` bit for bit

### Requirement: GEN-237 Filtered-tile deviation bound and conservative CPU callers
Every `HeightField` SHALL declare `tile_deviation_bound_m(tile, cells, radius_m) >= 0`, a proven upper bound on `|height(dir) - tile_height(dir, L)|` over the tile from the omitted octaves' and stamps' amplitude bounds (0 without band limiting and at fine levels where every term weighs 1). `GEN-203` tile and cap bounds SHALL stay conservative for every filtered level. `WaterBook`'s dry-tile `min_height` and `TileDriverRanges::from_compact_tile` SHALL widen by `deviation_bound_m`; `cache-verify` SHALL stay unchanged and self-consistent; `globalperf`'s child-vs-parent step diagnostic SHALL record its new baseline once.

Verify: A
Status: active
Source: ADR 0144 points 4 and 8, owner D1 guards (2026-12-17), lead CPU-caller decisions (`sprints/S-Erosion-10/cpu-callers.md`), S-Erosion-10 E2, GEN-203, GEN-236, CON-14, TEST-246
Detail:
- per-recipe deviation bound at spacing `s`:
  - noise recipe: let `k0` be the first octave with `w_o < 1`; sum `factor_o * a_o` where `factor_o = 1 - w_o` for `damping == 0` or `o == k0`, and `1.0` for `damping > 0` and `o > k0` (sound under derivative-damping differences), scaled by `2 * inv_norm * amplitude_m * max(-lo, hi)`, plus gully `gully_m * inv_gully_norm * sum_j (1 - w_j) * a_j`;
  - stamp recipe: `(1 - band_weight(0.5 * cell_m, s)) * max(neg_i, pos_i)` using the tile cap's `sw2_min` (`1.0` interior, `0.5` edge, `1/3` corner);
  - tile bound: `max_i dev_i(s)` (since shares sum to at most 1, response and shore fades lie in `[0, 1]` and the safety net is 1-Lipschitz);
- `CompactTile::min_height_m()` takes the minimum across own and `parent_heights` vertices; `CompactTile::conservative_min_height_m()` subtracts `deviation_bound_m + height_error_bound_m()` (rounded outward in `f32`, absorbing quantization slack) for `WaterBook::set_min_height` (`crates/app/src/worldfield.rs`);
- `TileDriverRanges::from_compact_tile` includes `parent_heights` and widens `height_m` by `[-deviation_bound_m, +deviation_bound_m]` (automatically widening `temp_c` through `lapse_c`).

#### Scenario: Deviation bound and conservative callers
- **WHEN** filtered tile heights are compared against `height(dir)` across levels 12 to 18 and passed through `WaterBook` and `TileDriverRanges`
- **THEN** every point satisfies `|height(dir) - tile_height| <= tile_deviation_bound_m`, `GEN-203` cap bounds enclose every filtered height, `conservative_min_height_m <= min(height(dir))` over the tile's vertices (including quantization slack), and `TileDriverRanges::height_m` encloses the unfiltered vertex heights

### Requirement: GEN-238 Default-world local-relief cutover
The default world (Earth preset, seed 14) SHALL carry the shipped `[relief]` recipe table replacing the crease band on land (ADR 0144 point 1), with per-recipe method settled by S-Erosion-10 decision D2 (default on silence: stamps for rock, noise for meadow). Old stores SHALL be refused by their keys without writing into or deleting them (CON-05). Moved goldens SHALL pass `cargo xtask golden-review` with lit, sky and water views escalated to the owner's `/bless`, and the cutover PR SHALL merge only after the owner's look on the 4-region `look-compare` sheet and flight.

Verify: A, C
Status: active
Source: ADR 0144 point 1, S-Erosion-10 E2 (`handoff-e2-2026-12-19.md`, D2), owner rules (2026-11-05 store keys, ADR 0017, ADR 0096), GEN-230, GEN-236, TEST-249
Detail:
- the default Earth world also holds the Earth cover kind table (WDEF-024), outside its hashes;
- shipped recipe table on the default Earth world: `rock` and `meadow` (fallback) recipes calibrated from SPIKE-166 `recipes-r2`, method per D2;
- look sheet (`cargo xtask look-compare` of main against the cutover build): 4 regions at 1.8 m, 30 m and 300 m, a low-sun oblique view, owner frames `f12418`, `f13341`, `f47911` and `f51129`, and a low-coast pose; checked by the `look-review` skill before owner review.

#### Scenario: Default world uses recipes and refuses stale keys
- **WHEN** the default Earth world (seed 14) builds its erosion field and opens an old store from before cutover
- **THEN** `local_relief_on()` is true, land replaces the crease band while the sea floor keeps it, and stale tile/meshpack keys miss cleanly without altering the store

### Requirement: GEN-239 Relief-edge break-up via GEN-222
Each recipe's `when` driver trapezoids and its amplitude responses (`response_slope_deg`, `response_height_over_sea_m`) SHALL accept an optional finite non-negative break-up gain `k >= 0` (`when_breakup = { <driver> = k }`, `response_slope_breakup`, `response_height_breakup`), perturbing the trapezoid input to `channel + k * (b(d) - 0.5)` where `b(d)` is `GEN-222`'s world-cell break-up noise at the same unit direction `d` (point direction for point drivers and responses, node direction for node drivers). Absent or zero gains SHALL leave every output and key bit-identical to before; non-zero gains SHALL enter the keys (Detail).

Verify: A, C
Status: active
Source: S-Erosion-10 E2 (`handoff-e2-tonight-2026-12-20.md`, owner 2026-12-20), GEN-222, GEN-231, GEN-232, GEN-235, GEN-203, GEN-237, CON-06, CON-14, CON-30, TEST-251
Detail:
- absent or zero gains: canonical TOML, `ReliefPlan` bytes, `LocalRelief::key()`, the `ErosionField::inputs` hash and evaluation results bit-identical (no schema bump, like `WDEF-023`); non-zero gains fold into canonical TOML, `ReliefPlan` slot words `486..512` and `LocalRelief::key()` (with `BREAKUP_VERSION`); `GEN-222` is evaluated at most once per height (any point gain `> 0`) and once per node (any node gain `> 0`);
- `k` validation: finite, `>= 0.0`, `-0.0` normalized to `0.0`; each key in `when_breakup` names a valid driver present in that recipe's `when` table; `response_slope_breakup > 0` requires `response_slope_deg`, `response_height_breakup > 0` requires `response_height_over_sea_m`; any non-zero break-up gain requires finite `radius_m <= MAX_BREAKUP_RADIUS_M` (`GEN-222`, `CON-11`);
- slot layout (`BREAKUP_SLOT_OFFSET = 486`, within `SLOT_WORDS = 512`, zero change to `HEADER_WORDS` or `SLOT_WORDS`, `PLAN_VERSION = 1` tail extension): 13 little-endian `f64` gains in canonical order — `when_breakup[0..11]` (point drivers `slope_deg`, `curvature`, then the 9 node drivers), `response_slope_breakup` (offset `508`), and `response_height_breakup` (offset `510`);
- absent or `0`: omitted from `ReliefTable::to_text`, slot words `486..512` remain `0u32`, `BREAKUP_VERSION` is not folded into `LocalRelief::key()`, and `surface_material::breakup` is never called;
- bounds: weights, shares and responses stay in `[0, 1]`, so per-recipe `(neg_i, pos_i)`, `A_neg`, `A_pos` and `GEN-237` `deviation_bound_m` are unchanged; because `b(d) - 0.5` lies in `[-0.5, +0.5]`, `GEN-203`'s `range_for_cap` widens `when[0]` (`slope_deg`) pruning, `response_height_over_sea_m` pruning, and monotone `response_slope_deg` upper-bound evaluation by `±0.5 * k`;
- determinism and purity (`CON-06`, `CON-14`, `CON-30`): reuses `surface_material::breakup` (`libm::floor`, integer hash, no global mutable state); identical across runs, thread counts, and cube edges;
- WGSL twin (`GEN-235`): evaluates `eval_breakup` (twin of `GEN-222` `breakup_from_cells`, precondition: fractional offsets pre-normalized in `[0, 1)`) from integer cell + fractional offset anchors (`CON-11`), reads point break-up gains from slot words `486`, `488`, `508`, `510`, and applies `channel + k * (b - 0.5)` once per point when any point gain is `> 0.0`.

#### Scenario: Zero parity, perturbed edges, sound bounds and WGSL twin
- **WHEN** a recipe sets `k = 0` or `k > 0` on point drivers, node drivers, or amplitude responses
- **THEN** `k = 0` is bit-identical to absent across TOML, plan bytes, keys, and heights; `k > 0` matches the CPU oracle, folds `BREAKUP_VERSION` into `LocalRelief::key()`, keeps `GEN-203` cap bounds sound, is bit-exact across 1 and 20 threads and cube edges, and agrees with the `GEN-235` WGSL twin within `1 mm` (`R`) and `1e-5` (shares)

### Requirement: GEN-240 The cover kind table and the kind's suitability
A body's cover kind table SHALL give each kind an id, a class, a sub-tier, a spacing, a footprint radius, a slope cutoff `slope_max_k`, a compatibility in `[0, 1]` per surface material, trapezoid responses over GEN-221's driver vector and the distribution terms of ADR 0147; a table with a fault SHALL be refused, naming it, and a body without a table SHALL place no cover and inherit none. A kind's suitability SHALL be `(sum of compat times the material weights) * (product of its responses) * its region scale / max(S_tier, 1)`, `S_tier` the sum over the kinds of its tier; the table's hash, which folds every field, SHALL enter a cell's key (ADR 0145 points 4, 5, 7).

Verify: A
Status: active
Source: ADR 0145 (accepted, owner 2026-12-22, slope option (d)), ADR 0147 (accepted, owner 2026-12-23), S-Instancing-2 X1, IC1, GEN-221, WDEF-021, WDEF-024, CON-14
Detail:
- the table is world data of the body (WDEF-024: file form, schema version 6, the Earth preset): `planet_world_def::cover::CoverKindTable`, which `planet_generators::cover` names; `WorldDefinition::cover(body)` is the barren table for a body without one;
- a tier is a class or a class's sub-tier (`Tier { class, sub }`); its rank order is `Ord`: rock above shrub above ground cover, within a class the smaller `sub` (the coarser) above a finer one; a tier's spacing is the finest of its kinds' (at least 0.1 m); a surface-type rule scales a kind by at most `MAX_REGION_KIND_SCALE` (4);
- responses read the driver vector after the material table's surface-type bias and the break-up (`channel + bias + k (breakup - 0.5)`), as GEN-221's materials do; the slope driver is channel 0 as given by the one slope read (GEN-242);
- a kind's distribution terms (`KindDist`, default neutral; ADR 0147 points 2 to 7):

| term | fields | values |
|---|---|---|
| gain | `g` | in `[0, 1]`; the kind's mask factor is `c = 1 - g + g m / phi` |
| mask source | none, own, group, complement | own: `scale_m`, `phi`, `salt`; group: an index into the table's group masks; complement: `m = (1 - m_group) m_own`, `phi = (1 - phi_group) phi_own` |
| group masks | `(name, scale_m, phi, salt)`, at most 8 | shared by kinds |
| affinity | `alpha`, `width_m`, `targets` | `alpha`, `width_m` finite and at least 0; targets a non-empty set of classes, each ranking above the kind's class |
| scale marks | `k_jitter`, `k_mask`, `k_ring`, `lo`, `hi` | finite, `0 < lo <= 1 <= hi`; none: all gains 0 and `lo = hi = 1` |

- the footprint of an instance is the kind's `footprint_m` times its scale; the footprint's mean square is `footprint_m^2` times the scale's, so the table has no footprint moment fields (the spike's `foot_r_*` are derived); a kind's reach is `footprint_m * hi` and at most `MAX_FOOTPRINT_M` (8 m);
- the refusals (each names the kind, mask or group): a non-finite gain, bound, `alpha`, width, scale or mask field; `g` outside `[0, 1]`; `phi` outside `(0, 0.9]`; an effective `phi` (complement products included) below 0.05 for a kind with `g > 0`; two masks of the table with one salt (complement products need independent masks); a mask whose Poisson count cap truncates with a probability above 1e-9; a group index that is not in the table; empty affinity targets, or a target not ranking above the kind's class; a reach or a ring width above 8 m (they bound the point evaluation's reach); a mask scale outside 0.1 m to 10 km, a salt above `i64::MAX` (a file holds signed integers) or a blob density that is not finite; the summed footprint share `F = 1 - exp(-sum_t max_{k in t} pi footprint_k^2 B_k / s_t^2)` over every higher tier `t`, above `F_max` 0.25 (`Var_c(m) = (1 - g) E[m^2] + g E[m^3] / phi - c_m^2`, `c_m = (1 - g) phi + g E[m^2] / phi`; `E[m^j]` of an own or group mask is `1 - ...` from the keep moments, of a complement `E[(1 - m_g)^j] E[m_o^j]`; `B_k = min(hi^2, 1 + kj^2/3 + km^2 Var_c(m) + delta_lo)` for a kind of the top tier without affinity, else `hi^2`; `delta_lo = lo^2 - max(s_min, 0)^2` when `s_min = 1 - abs(kj) - km c_m < lo`); the body's radius makes the last refusal: `M_tier` times the candidates of the largest cell of a tier's level above the table size or `MAX_CELL_CANDIDATES` (GEN-241);
- `content_hash` is stable under an empty rule and changes with any kind, response, compatibility, footprint, rule, group mask or distribution field (every number, the mask source and its salts, the affinity, the scale marks); the cell key folds it with the stencil's identity (GEN-241).

#### Scenario: A table and a barren body
- **WHEN** the barren table and a table with each fault (a compatibility above 1, an unknown material, a spacing of 0, a negative footprint, a cutoff above 90 degrees, unpaired open ends, a repeated id, a scale above 4, and each fault of the refusals above) are given
- **THEN** the barren table places nothing and has no tiers, each faulty table is refused naming its fault, and the hash follows the content

#### Scenario: A tier sums to one at most
- **WHEN** driver vectors sweep slope, temperature, precipitation and fill, with and without liquid, a 34-degree slope and a non-finite liquid depth
- **THEN** every `u_k` is in `[0, 1]`, a tier's total is at most 1, the shrub's 28-degree cutoff gates it out at 34 degrees, and liquid zeroes every kind

#### Scenario: Every distribution field re-keys a cell
- **WHEN** each distribution field of a kind or a group mask, the footprint and the placement seed are changed in turn
- **THEN** the table hash and the cell's key words change each time, and the words hold the stencil table's hash and the border factor

### Requirement: GEN-241 place(cell): the cover placement field
`place(cell)` SHALL be one pure CPU function, f64 with `libm`, bit-exact on any thread count, order and partitioning (CON-14, CON-30): a planet-fixed cell at the tier's level yields `M_tier` times an equal-area count of candidates (the cell's spherical area over the tier's spacing squared) from the tier's stencil, the committed rank-ordered blue-noise table; candidate `i` of rank `r` is kept iff `r` is below `S' / M_tier`, `S'` the density at its direction (the cell's shared-border lattice times the distribution factors, the exact liquid and slope gates), no higher-ranked instance's footprint holds it and the border rule does not drop it. Higher-ranked instances SHALL be point-evaluated by the same predicate, never read from built cells.

Verify: A
Status: active
Source: ADR 0145 points 1, 2, 3, 6 (accepted, owner 2026-12-22, slope option (d)), ADR 0147 (accepted, owner 2026-12-23), S-Instancing-2 X1 (`spike/instancing-patch` 848076396, `spike/cover-distribution` 886820900), IC2, IC9, CON-03, CON-05, CON-28, CON-29, CON-30, CON-11
Detail:
- the cell level is the one whose edge is nearest the class's target (rock 128 m, shrub 64 m, ground cover 32 m) on the body's radius; a cell of another level is refused naming it; the realised edge varies with the radius (38 m for the 32 m target on the Earth);
- the realised edge is within 0.71 to 1.41 times the target (the level rounds in log2), and the per-cell budgets hold at the upper end; a kind's reach is at most 8 m (GEN-240), which bounds the point evaluation's reach; a cell whose `M_tier` times area over the tier's spacing squared exceeds `MAX_CELL_CANDIDATES` (65,536, the table's size) is refused naming it, never capped or wrapped; the cap is tested on the largest cell of the tier's level (the face-centre cell), so the refusal is the same at every cell and on every terrain; a body radius that is not a positive finite number is refused whatever the table holds, an empty table included; `place` and `cover_density` refuse a table with a fault (GEN-240); a candidate whose height is not finite is not placed;
- the stencil (ADR 0147 point 8): the blue-noise table `blue_table_v2.bin` (65,536 points, two little-endian u16 `q` per point, coordinate `(q + 0.5) / 65536`, rank order is prefix order, 256 KB; FNV-1a 64 `0xeb547811795cef16` is the stencil identity), mapped per cell by a hash of (seed, cell, tier): a toroidal offset in `[0, 1)^2` and one of 8 square symmetries; the table is generated offline by weighted sample elimination (Yuksel 2015: 4x hashed points, alpha 8, beta 0.65, gamma 1.5, progressive halvings, each stage's eliminated points taking the upper ranks in reverse elimination order) and regenerates bit for bit; candidate `i` has rank `(i + 0.5) / N` and stores `rank / (S' / M_tier)` (quantised to 16 bits for distance thinning, `thin_keep`); the kind is picked in id order by cumulative weight over the tier's total;
- the tier's ceiling `M_tier` (ADR 0147 point 6): the largest peak factor of its kinds, at least 1, `(1 - g + g / phi) (1 + alpha) / (1 - F_max)` (the last factor for a tier with a higher tier); a tier without a higher tier and without a mask gain or an affinity has `M_tier = 1` and places ADR 0145's predicate bit for bit on the same stencil; `N` is `round(M_tier * area / spacing^2)`;
- the clump mask (ADR 0147 point 2): `K = (1 - rho^2)^2`, `rho = abs(p - c) / r`, `p = R d` (f64 metres), a union `m = 1 - prod_j (1 - K_j)`; blobs have radius uniform in `[0.5 L, 1.5 L]` (`E[r^3] = 1.25 L^3`), centres in planet-fixed 3D cubes of edge `1.5 L` (27 cubes per evaluation, in the order `dz, dy, dx`), a Poisson count with mean `lambda (1.5 L)^3` (inverse CDF, capped at 32), hashed from the mask salt, the placement seed, the cube and the blob slot; density `lambda = -ln(1 - phi) / E[V]`, `E[V] = 32 pi E[r^3] / 105`; moments `E[P^j] = exp(-lambda E[r^3] I_j)`, `P = 1 - m`, `I_1 = 32 pi/105`, `I_2 = 2 I_1 - 512 pi/3465`, `I_3 = 3 I_1 - 3 (512 pi/3465) + 4096 pi/45045`; no grid, plane or face seam, no world read;
- the factor per kind (ADR 0147 points 3 to 5): `c a` with `c = 1 - g + g m / phi` and `a = (1 + alpha q) / ((1 + alpha Q) (1 - F))`, `a = 0` inside the footprint of any higher-ranked instance, and every kind of a tier with a higher tier takes `(1 - F)`; `q = 1 - prod_j (1 - q_j)` over the target classes' instances in canonical index order, `q_j = 1 - (d - r_j) / w` for `r_j <= d < r_j + w`; `Q = 1 - e^(-A_1)`, `E[q^2] = 1 - 2 e^(-A_1) + e^(-(2 A_1 - A_2))`, `E[q^3] = 1 - 3 e^(-A_1) + 3 e^(-(2 A_1 - A_2)) - e^(-(3 A_1 - 3 A_2 + A_3))`, `A_1 = pi w (E[r] + w/3)`, `A_2 = pi w (2 E[r]/3 + w/6)`, `A_3 = pi w (E[r]/2 + w/10)` summed over the targets' kinds weighted by `lambda_k = u_k / s_t^2` (`u_k` the higher kind's lattice value at the candidate, no mask factor and no gate: the regional mean), `F = 1 - exp(-sum_k lambda_k pi E[r_k^2] E_w[s_k^2])` over every kind of every higher tier, `E_w[s^2] = min(hi^2, 1 + kj^2/3 + km^2 Var_c(m) + kq^2 Var_a(q))` with `Var_a(q) = (E[q^2] + alpha E[q^3]) / (1 + alpha Q) - c_q^2` from the kind's own targets' ring moments, top-down; a footprint share above `F_max` at run time is an error (the refusal bounds it), never clipped;
- the support of a candidate (CON-29): the higher tiers' largest footprint reach plus the widest ring `w` of the tier, plus one lattice interval of each higher tier's lattice (its `Q` and `F` reads), and transitively each higher tier's own reads;
- the marks (ADR 0147 point 7): each reads its own salted hash; `s = clamp(1 + kj (2h - 1) + km (m - c_m) + kq (q - c_q), lo, hi)`, `m` and `q` of the chosen kind, `c_m = (1 - g) phi + g E[m^2] / phi`, `c_q = (Q + alpha E[q^2]) / (1 + alpha Q)`; the instance carries `scale`, `mask_value` and `ring_q`, and its footprint is `footprint_m * s`;
- the border rule (ADR 0147 point 8): candidate `i` (count `n`, cell area `A`) is dropped iff a stencil point `j` of a neighbour cell (`neighbors8`, deduplicated, across faces) with `rank_j < rank_i`, or an equal rank and a lower cell id, lies within the chord `beta sqrt(A / (2 sqrt(3) (i + 1)))` of it, `beta = BORDER_BETA` 0.6 (distances on the sphere); the edge distance for the pre-test is the smallest `R abs(n . d)` over the cell's four edge planes with margin 1.1; the neighbour's points are listed per neighbour by a conservative pre-test in its unit square; it reads the neighbours' stencils only, never their density;
- border bound: no kept cross-border pair closer than the loser's radius; in units of the kept spacing `s_k = s / sqrt(M_tier k)` at keep fraction `k`, the density dip in a strip of one `s_k` along a border is at most 6 % and within one `s_k` of a four-cell corner or a cube corner at most 15 % (measured at `s_k` = 1 m and keep fraction 1: strip 4.0 %, four-cell corner 9.0 %, cube corner 6.0 % in the spike);
- window bound: the ensemble-mean ratio of a kind's count in a window to the neutral kind alone is within 0.05 of 1 (12 seeds with their salts, windows of 320 m at a spacing of 1 m and 960 m at 4 to 6 m, on uniform suitability; source: half the adult numerosity Weber fraction of about 0.11, Halberda and Feigenson 2008, so the shift is not seen side by side; the order of GEN-241's 4 % cross-site agreement); the production figures are in TEST-254's Detail; a non-Poisson higher tier leaves a residual (grass over evenly spaced rocks), stated there and not loosened;
- cross-class rank (ADR 0145 point 6): a candidate inside the footprint of an accepted higher-ranked instance (rock above shrub above ground cover; a coarser sub-tier above a finer) is dropped; the higher tiers are evaluated at the candidates within the region's reach and the footprint reach of each level, so an instance exists iff `place` of its own cell keeps it; a finer sub-tier changes no coarser tier;
- reads (`CoverInputs`): GEN-221's driver vector and surface type, the height, the lake-aware liquid depth and the slope, every one at a direction; `Gen221Inputs` is the production reader; no tile, camera or resident state is read; the cell-local f32 offset is from the cell anchor `centre * (R + h)` (CON-11);
- the shared-border lattice has `(LATTICE_INTERVALS + 1)^2` = 81 nodes of the cells' exact border directions, bit-identical along a shared edge, across a cube face too;
- a cell's key words (`placement_identity_words`): the kind table's hash (every distribution field), the stencil table's hash and `BORDER_BETA`, the surface material table's hash, the radius, the face mapping, the tier, the seed, `PLACE_VERSION` 2 and the implementation id `cover-place-v2`; the implementation constants (`F_MAX`, the effective-`phi` floor, the kernel, the blob cap, the border margin) fall under the version and the id; GEN-221's identity and the regions' hash are the caller's (ADR 0145 point 7(b), (c)); cell builds are not cached here (ADR 0145 point 8's runtime cache is X2's).

#### Scenario: Threads, partitions and face edges
- **WHEN** the cells of a patch are placed on 1 and 4 threads, in two orders, one at a time, for each class, with the full distribution terms
- **THEN** every instance is bit-identical, marks included; candidates per area at a face centre, an edge and a corner on three radii agree within 2 %; kept instances per area on uniform ground agree within 4 %

#### Scenario: Cross-class rank
- **WHEN** rocks, shrubs and ground cover are placed over a rock flank
- **THEN** no shrub stands in a rock footprint and no ground cover in a rock or shrub footprint (at the footprint of every instance, scale included), every ground-cover candidate outside the built footprints with a rank below its density over `M_tier` is kept unless the border rule drops it near an edge, and a neutral tier under a higher tier keeps its window mean within 5 % of the tier alone

#### Scenario: Lakes and ledges
- **WHEN** a curved lake crosses a cell and a 5 m ledge of more than 45 degrees crosses it, on bodies of 1,737 km, 6,371 km and 15,000 km, with GEN-221's coarse slope as the seam
- **THEN** no instance stands under liquid at its own direction and none stands above its kind's physical cutoff; with the cutoff off shrubs stand on the ledge; `cover_density` is 0 on the ledge with the cutoff and positive without

#### Scenario: The border rule
- **WHEN** a kind of suitability 1 is placed on uniform ground in the cells around a face centre, a face edge and a cube corner
- **THEN** no two kept instances of different cells are closer than the loser's radius, the density in a strip of one kept spacing along the borders is within 6 % of the interior and within one kept spacing of a four-cell corner within 15 %, and the 8 x 8 histogram of in-cell positions has a chi-square per degree of freedom below 1.5

#### Scenario: The clump mask
- **WHEN** a mask is sampled over the sphere and in local windows at a face centre, a face edge, a cube corner and a diagonal, with two seeds and two salts
- **THEN** its mean is `phi` within 4 standard errors, the variogram's largest to smallest direction is below 1.15, the local mean is within 0.05 of `phi`, and the seed and the salt each change the value at most directions

### Requirement: GEN-242 cover_density(d), the one suitability slope and the physical cutoff
`cover_density(d)` SHALL return the tier's density at `d` as the same f64 function `place` keeps a candidate by (the lattice interpolation times the per-kind distribution factor `c a`, the exact liquid gate, the physical slope cutoff, 0 inside a higher-ranked footprint), so the expected count over a cell equals the kept count within 12 %. The suitability's slope driver SHALL be read only through `CoverInputs::slope_cos` (production: GEN-221's channel 0, bit for bit). The candidate cutoff SHALL read the slope of the authoritative height over a central difference of 2 x `CUTOFF_BASELINE_M` (1.5 m, radius-independent) at the candidate's exact direction, against the kind's `slope_max_k`, never a tile or lattice sample.

Verify: A
Status: active
Source: ADR 0145 points 3, 5, 10 and r3 F1, F2 (accepted, owner 2026-12-22, slope option (d)), ADR 0147 (accepted, owner 2026-12-23), S-Instancing-2 X1, GEN-221, CON-14
Detail:
- ADR 0145 point 5, option (d) (owner, 2026-12-22): the suitability keeps GEN-221's slope (`CoverInputs::slope_cos`; `slope_cos_at` is channel 0 alone and shares its code with `driver_vector`); the cutoff is separate and physical: 4 height reads per candidate and per `cover_density` call, at `CUTOFF_BASELINE_M` along the local east and north, so a cell's key support widens by that baseline (point 7(d)); the `slope_cos` of an instance is that physical slope;
- GEN-221's slope (38 m on the Earth, 10 m on a body of 1,737 km) does not see a 5 m ledge; the cutoff does, at every radius (IC9);
- the material agreement (`material_agreement`): per class and range bin, the per mille of instances on a drawn material with compatibility 0 for their kind; recorded in the test log, never a gate;
- the result carries `total = min(sum of the kinds' weights, M_tier)` and `m_tier`: the expected kept instances per square of the tier's spacing, so a candidate of rank below `total / m_tier` is kept; an instance's `rank = thin_rank * total / m_tier` is a stencil rank `(i + 0.5) / N` to 1e-6 at every kept instance; inside the footprint of a higher-ranked instance the density of the lower tiers is exactly 0;
- `cover_density` runs the radius and table checks before anything else, an empty table included (the empty table then answers an empty list); at `d` it reads the liquid depth before the height, as `place` does at a candidate; a height that is not finite gives density 0 at `d`, as `place` places no instance there;
- the parity (ADR 0147 point 9, amending ADR 0145 point 3): the border rule's dip is not modelled by `cover_density`; its share of a cell's count is the strip's share (10 % of a 38 m cell) times the dip, 0.4 %, inside the 12 %; the factors `c a` are the ones `place` multiplies, so the same function holds with the full distribution terms (tested: kept candidates against `total / m_tier` on the flank, the ring and the suppression);
- the cold cost of a call (recorded in TEST-254's Detail, not a gate): the lattices of every tier at `d` (81 driver reads each) and the higher tiers' candidates within the largest reach plus the ring width, transitively, each with its masks and border rule;
- neutral terms: the factor of a tier without a higher tier and without mask gain or affinity is not evaluated (`u_k` is `u_k` bit for bit).

#### Scenario: Density and place are one function
- **WHEN** a rock cell and a ground-cover cell are placed on a flank and the density is evaluated at every kept instance and at every stencil direction
- **THEN** each kept instance's stored rank over its density total over `M_tier` is a stencil rank, the integral of the density over the stencil over `M_tier` is within 12 % of the kept count, and the ground cover's density is 0 at every rock's centre

#### Scenario: The seam and the cutoff
- **WHEN** the seam says 35 degrees while the driver vector says flat, flat while it says 35 degrees, or not a number, and the height is a 60-degree ramp or flat
- **THEN** scree follows the seam only, the ramp excludes every kind whatever the seam says, a flat height with a 60-degree seam keeps the boulder, and the production reader's slope is the driver vector's channel 0 bit for bit

### Requirement: GEN-243 The planet's rain map
A global bake SHALL have one rain map: the precipitation at the nodes of its lattice on at most 512 cells a face edge (the lattice of GEN-117), each node the f16 code a tile stores at that point (GEN-021). The map SHALL be a pure function of the bake, the same bits for any thread count, and SHALL carry a key, the hash of its values. A tile up to level 5 whose 81 stored rain codes differ from the map's nodes at its points SHALL be reported as built from other rain.

Verify: A
Status: active
Source: owner 2026-12-31, ADR 0148 (proposed), `spikes/far-tile-rain/results/results.md`, GEN-021, GEN-117, CON-07, CON-14
Detail:
- why: a tile's 9 x 9 points are 156, 78 and 39 km apart at levels 3, 4 and 5 on the Earth, the rain of a mountain range is 20 to 60 km wide; a far tile drew it as dots that changed with the level;
- cells a face edge: the bake's own when it has at most 512, else 512 where 512 divides the bake's; a bake of another size has no map (`map_cells`);
- the read between nodes is bilinear; the range over a tile is the least and the greatest node of the cells it touches;
- levels: 0 to 5 (`RAIN_MAP_MAX_LEVEL`); from level 6 on the points of a tile are as close as the map's nodes, and both reads agree at the border of levels 5 and 6;
- the check (`RainMap::agrees`): the hash of the tile's 81 codes against the hash of the map's 81 nodes; no answer for a finer tile or a map whose nodes miss the points;
- authored rain: whatever writes the rain writes it to the bake that the tiles and the map are both read from. The key changes with any node, and the check finds a tile or a map that was not made again; neither depends on a caller that remembers the map.

#### Scenario: The tiles' own values
- **WHEN** the map of a bake is made on 1, 3 and 8 threads and compared with the climate blocks of all its tiles of levels 0 to 3
- **THEN** codes and key are equal for any thread count, each of the 81 points of a tile is the tile's code, and every tile agrees with the map

#### Scenario: Rain that changes
- **WHEN** one node of the map changes
- **THEN** the key changes, and exactly the tiles that have a point on that node no longer agree

#### Scenario: Borders and ranges
- **WHEN** the map is read along borders of tiles of levels 4, 3 against 4, and 5 against 6, and densely over tiles of levels 0 to 5
- **THEN** both sides agree within 0.05 mm, and every read is inside the tile's range
