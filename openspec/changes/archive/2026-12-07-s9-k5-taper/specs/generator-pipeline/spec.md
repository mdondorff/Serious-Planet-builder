## ADDED Requirements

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

## MODIFIED Requirements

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
