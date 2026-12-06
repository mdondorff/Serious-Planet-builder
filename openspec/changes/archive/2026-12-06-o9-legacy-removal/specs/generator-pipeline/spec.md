## MODIFIED Requirements

### Requirement: GEN-100 Pass 1 carves each cube face on a coarse grid
The bake's first pass SHALL, per cube face:
- sample the base field (GEN-099) once per cell of 814 m (one point sample per cell);
- carve it with implicit stream power with uplift (`U / K` 20, `K dt` 0.05 times the carve factor of GEN-097), 20 steps, not to steady state; the uplift of a cell is tapered by its starting height `h` above the sea level, `smoothstep(0, 60 m, h)` of it (a coastal plain that barely erodes is not lifted by the whole 20 m: owner 2026-11-04, the coast diagnosis);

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

### Requirement: GEN-110 Pass 1 keeps the drainage area of its final route
Pass 1 SHALL return, with the face's change, the drainage area of the face's own cells from the last route of its carve (by multiple flow direction, GEN-100) as one byte a cell: `round(8 log2(area / cell area))`, so 0 is a cell's own area, one step is a ninth more area, and 255 is 2^31.9 cells; a larger area is stored as 255. The face's change SHALL be the same bytes with and without the area, and the codes the same bytes on any thread count (CON-14). The area serves the viewer's ground materials and detail; it is not an input of pass 2.

Verify: A
Status: deprecated
Source: owner 2026-11-04 (planner inbox #58.3, M9 plan I5a(c)); GEN-100; legacy chain: retires with the one bake path (ADR 0135, proposed), whose channels are GEN-208's and STRM-088's; retired with the legacy chain (ADR 0135, S-Erosion-8 E3, change o9-legacy-removal): pass 1's area byte; the region bake's drainage plane is GEN-208's, the discharge Q

#### Scenario: The area codes
- **WHEN** pass 1 runs on a synthetic face on 1 and on 2 threads, with and without the area
- **THEN** the change is equal in both, the codes are equal on both thread counts, a cell with nothing above it has code 0, and some cell has at least 8 (an area of two cells)

### Requirement: GEN-111 Pass 2 keeps the deposited depth of its core
Pass 2 SHALL return, with the core's change, one byte plane over the core: the depth deposited as a square-root code, `round(12 sqrt(m))` of the depth in metres (0 to 451.6 m; the step is 0.10 m at 0.3 m, 0.12 m at 0.5 m, 0.17 m at 1 m and 0.53 m at 10 m, so the material thresholds of 0.3, 0.5 and 1 m are resolved; from 449.8 m on it is stored as 255, which decodes to 451.56 m; owner 2026-11-05, after the linear 1 m form of 2026-11-04):

Verify: A
Status: deprecated
Source: owner 2026-11-04 (planner inbox #58.3, M9 plan I5a(c); the one-plane, 1 m form chosen on the sizes); GEN-101; legacy chain: retires with the one bake path (ADR 0135, proposed), whose channels are GEN-208's and STRM-088's; retired with the legacy chain (ADR 0135, S-Erosion-8 E3, change o9-legacy-removal): pass 2's deposit plane; the region bake's is GEN-208's, K7's deposited depth

Detail: - deposited is the deposition sweep's rise plus thermal's gain, `max(0, z_final - z_thermal) + max(0, z_thermal - ref)`, `ref` the base plus the pass-1 change where it is positive (a raise by uplift or a filled pit is not a deposit);
- the depth removed is not stored: a reader derives it as `max(0, deposited - change)` with the layer's change at the cell (`removed_depth_m`); it is exact where pass 1 did not raise the cell, short by the raise where it did (15 % of mountain land and 35 % of hills in seed 14's samples), and clipped where the deposited depth is at the code's end (451.6 m); on a cell that only gained material the derived removal is at most half a step of the code plus half a step of the change (0.21 m at 1 m of deposit; the change is stored in steps of 0.25 m), so a rock or scree mask must threshold above that, not at `> 0`;
- the plane SHALL be the same bytes on any thread count.
It serves the viewer's ground materials (soil and scree where deposited, rock where the change is deep and little is deposited).

#### Scenario: The deposited depth and what is removed
- **WHEN** one synthetic tile is run with a face change of -30 m, of +10 m and with none
- **THEN** the plane holds deposits in places and none elsewhere, the codes are 0 for 0 m, 12 for 1 m, 255 from 449.8 m (decoding to 451.56 m), strictly increasing with a step of at most 0.11 m at 0.3 m, 0.12 m at 0.5 m, 0.18 m at 1 m and 0.56 m at 10 m, the round trip is within half a step in the square root, and the depth removed that is derived from a cell's deposited depth and change is never negative and is at most the pass-1 raise (zero where pass 1 did not raise) away from deposited minus change, within the code's step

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

### Requirement: GEN-119 The driver block from the baked channels
A field MAY give the tile builder baked channels at the 81 texels of a driver block (`HeightField::driver_channels`). The builder SHALL then write, at each texel that has them, the deposited depth as the soil code and the drainage area as the moisture code (a linear ramp of its log2 in cells, 0 at 0 and 1 at 10, `DRIVER_MAP_VERSION`); the insolation and a texel without a channel stay neutral. A field without channels gives the neutral block; every wrapper SHALL forward them. A field that reads channels SHALL fold `DRIVER_MAP_VERSION` and the channels' identity into its climate version word: its mesh keys differ from those without, no other field's key changes, and no mesh version bump (GEN-018).

Verify: A, C
Status: active
Source: planner inbox #65 (2026-11-05), ground-channels-2b decision 1, STRM-075, GEN-074, ADR 0076 (proposed, for M10), ADR 0086; note (S-Erosion-8 E3): the only source of baked channels, the legacy `LayerChannels`, is retired, so no production field gives channels until the reader of the kind 21 channels exists (STRM-075, ADR 0135)

#### Scenario: Channels in the block
- **WHEN** compact tiles are built over a field that gives channels, over the same field without them, and over fields wrapping one, and the driver views of the tiles are drawn with the default look
- **THEN** each texel holds the soil and moisture codes of its channels with the insolation of the neutral block, the field without them has the neutral block and its old keys, the keys with channels differ from those without and between channel identities, every wrapper forwards both, the soil and moisture views show the channels, and the lit picture is the one it was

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

### Requirement: GEN-126 The channel block of a compact tile
A compact tile SHALL carry a channel block of 81 words after its driver block, one word per texel of the 9 x 9 grid: bits 0-7 the fill depth code (GEN-213), bits 8-15 the erosion depth code, every other bit zero; a code is `round(255 sqrt(depth / 64 m))` and the neutral word 0. A field that reads baked channels SHALL give both depths per texel and the builder write them; a texel without a depth or with a failed read SHALL be 0, and a slot read back with a reserved bit set SHALL be refused. `CHANNEL_BLOCK_VERSION` and the depth scale SHALL enter the channel identity of a field's climate version word (GEN-119).

Verify: A, C
Status: active
Source: planner inbox #67 (owner, 2026-11-05, ADR 0101, STRM-076 (retired)), GEN-119, GEN-120 (retired), GEN-213

#### Scenario: The channel block
- **WHEN** a compact tile is built over a field that gives fill and erosion depths, over a field without channels, over fields wrapping one, with a failed read at a texel, and its slot is rebuilt from its bytes
- **THEN** each texel holds the square-root codes of its depths with every other bit zero, the field without channels has the zero block, every wrapper forwards the depths, a texel without a depth is 0, the slot round-trips and a set reserved bit is refused, and the keys with channels differ from those without

#### Scenario: The shader reads the block
- **WHEN** a tile holds a uniform channel block and the fill and erosion views are drawn, and a tile holds the neutral block
- **THEN** each view is the CPU mirror's false colour of the decoded depth within 0.003, and the neutral block shows 0 m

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

### Requirement: GEN-210 K7 keeps land above the sea outside a lake's zone
K7 SHALL keep the land above the sea: a cell in no lake's zone whose base `B` is above the sea level has the floor sea level plus 0.376 m. At the end of the pass such a cell under its floor is raised to it (the greater of this floor and a rim floor binds); a channel cell keeps the burn's cut; every other cell is K7's result bit for bit. The floor is a function of the cell, its `B` and the sea level alone, so tiles agree (CON-30). With rivers off, after the 0.25 m rounding no stored such cell stands at or under the sea level.

Verify: A
Status: active
Source: Lead 2026-12-05 (S-Erosion-8 E4: dry inland cells with `z` at or under 0 on the bench; the attribution put families 1 and 2 on K7's rounding and carve of low land), GEN-206, TEST-200
Detail:
- the floor is the sea level + 0.25 m + 0.125 m + 1 mm, GEN-206's margin over the sea level, so the stored surface is more than 0.25 m above the sea
- land is `B` above the sea level; a cell with `B` at or under it keeps K7's result; water, ring and bowl cells of a zone keep their surface (a lake under the sea level is none)
- K7 carves as before and no stage reads the floor; the floor changes no cell but the cells it raises and fixes none; `k7_tile_floored_sea` takes it as a function of the face's local cell, `k7_tile_floored` has none and gives the bits of before
- a pit of K7 inland that the floor fills leaves a flat hollow: the cells stand at the floor and the hollow's depth is its rim's height above the sea minus 0.376 m (deep alpine pits above the sea are GEN-100's keep-pits, not this rule's)
- the floor is not booked in the sediment ledger (as GEN-206's is not); it guarantees the stored surface `B + L`, the plain read: the runtime's smoothed read away from water (GEN-205) is not bounded by it
- the H1 cell of the spill of an overflowing lake is exempt as under GEN-206: the outlet stays as K7 makes it
- a tile no lake touches has the floor on every cell; a bake without the floors has none, and its key is marked as GEN-206's is

#### Scenario: Land under the sea
- **WHEN** K7 leaves land cells outside every zone at or under the sea level
- **THEN** each stands at the floor, a cell of `B` at or under the sea and a cell above the floor are K7's bits, a river's cell keeps its cut, and a smaller tile reads the same rule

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
- the stages run in this order: K7 for every tile, the mask for every tile, the fill over the stored surfaces of all the tiles, then the channel records (STRM-088, STRM-089); the plane is a function of the stored surfaces and the masks of the run's tiles, the same bytes on any thread count and any order of the tiles (CON-14, CON-28 to CON-30);
- the legacy three-stage chain (`layer_fillpass`, kinds 17 and 18, GEN-120's channel) is retired (ADR 0135, S-Erosion-8 E3); the plane is 0.011 to 0.048 B a land cell on the four bench regions by the probe (0.16 to 0.68 GB at Earth's land); the pairs of border cells that `border_neighbours` maps across a cube edge to a cell off the other tile's border are dropped, as the legacy chain dropped them, and the report of the run does not leave the bake.

#### Scenario: A closed pit
- **WHEN** a pit of 90 m lies inside a wall of 110 m on a plain that rises from 100 m
- **THEN** its cells carry 20 m (80 steps) and the wall and the plain carry 0

#### Scenario: A lake in a pit
- **WHEN** some cells of a filled basin are marked as a lake's
- **THEN** they carry 0 and the other cells of the basin carry what they carried without the lake
