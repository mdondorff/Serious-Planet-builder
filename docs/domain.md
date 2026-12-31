# Domain glossary

The project's shared language: what each term means, its shape, who owns it and its status. Status: evergreen; maintained by the architect (owner, 2026-10-30), other sessions propose changes in their PRs. Facts and file references of the first version: `spikes/domain-glossary/results/facts.md` (SPIKE-39). Rules for keeping it current: section 7.

Status of a term:
| Status | Meaning |
|---|---|
| accepted | decided by an accepted ADR or spec; in the code or planned for it |
| proposed | named by a proposed ADR, a spike or an open change; not yet a decision |
| retiring | decided to leave (an accepted ADR or owner decision) but still in the code; new work does not use it |
| retired | gone from the code; listed only in section 8 (non-normative) |

## 1. The pictures
Dashed boxes are accepted but not built yet.

### 1a. Semantic model: what relates to what
```mermaid
flowchart LR
  WD["WorldDefinition"] -->|holds| N["nodes: named parameters, seed"]
  WD -->|holds| I["items"]
  I -->|kind| K["stamp / brush / line / region"]
  I -->|has| R["reach, max height change"]
  I -->|filed in| WC["world-def cell, about 40 km"]
  WC -->|hashed into| SN["summary nodes"]
  N -->|seed| GB["global bake: lattice on 6 faces"]
  GB -->|channels| CH["continent, elevation, climate, ocean, wet floor, water summary, rain map"]
  GB -->|stored as blocks in| ST["store and tile pack"]
  GC["global coupled run: drainage and river network on the bake lattice"] -->|stored beside| ST
  BF["base field: erosion field"] -->|reads| GB
  FC["field chain"] -->|1| BF
  FC -->|2| SS["stamp stages"]
  SS -->|reads| I
  FC -->|3| WB["water bound"]
  T["tile: face, level, path"] -->|sampled from| FC
  T -->|footprint: items whose reach touches it| I
  T -->|key includes| SN
  T -->|drawn as| CT["compact tile"]
  TD["TerrainDraw"] -->|draws| CT
```

### 1b. Generation pipeline, with edits
```mermaid
flowchart TB
  subgraph OFF["Offline, once per world version"]
    WD["WorldDefinition: seed"] --> GB["global bake"]
    GB --> ST["store"]
    GB --> GC["global coupled run"] --> ST
  end
  subgraph TILE["Per tile, on demand, on a streamer worker"]
    ST --> BF["base field"]
    BF --> SS["stamp stages: the items"]
    SS --> CT["compact tile"] --> PK["tile pack cache"]
  end
  subgraph EDIT["Editor only"]
    E["edit command"] --> IT["item added or changed in the definition"]
    IT --> KEY["keys of the tiles in its reach change"]
    E --> PV["preview stamp in the vertex stage, instant"]
  end
  IT --> SS
  KEY -->|those tiles regenerate| CT
```

### 1c. Runtime model: one frame
```mermaid
flowchart LR
  CAM["camera"] --> LOD["LOD selection: which tiles at which level"]
  LOD --> PLAN["TerrainPlan: one TerrainDraw per tile"]
  LOD --> RES["residency: drawn tiles, ancestors, margin"]
  RES --> STR["streamer"]
  STR -->|resident: the tile| PLAN
  STR -->|missing: nearest ancestor, never waits| PLAN
  STR -->|job| W["worker: field chain to compact tile"]
  W --> UP["pool and upload budget"]
  PLAN --> GPU["render: morph, light, materials, atmosphere, water"]
  UP --> GPU
  RES -.->|gather| HC["height clipmap"] -.->|shadow march| GPU
  LOOK["look file"] --> GPU
  ED["editor on: hover pick, preview, problems"] --> PLAN
  classDef planned stroke-dasharray: 5 5
  class HC planned
```
The editor changes items in the WorldDefinition; the keys of the tiles those items reach change, so those tiles are generated again. Until they arrive, the edit shows as a preview in the vertex stage (editor only). Shadows today come from horizon maps (retiring); ADR 0085 replaces them with the height clipmap march.

## 2. The grids (the most common confusion)
| Grid | What it is | Size | Fixed or by LOD | Status |
|---|---|---|---|---|
| Cube-sphere face | one of six faces; a point is `(face, s, t)` | face edge 10,008 km on Earth | fixed | accepted |
| Tile | a square of the quadtree on a face, addressed by `TileId` (face, level, path) | edge 10,008 km / 2^level; 32 cells, 33 x 33 samples; level 3 = 1,251 km, level 22 = 2.4 m | **by LOD**: the plan picks the level per view | accepted |
| Bake lattice cell | one interval of the global bake's grid | `res` cells per face edge: 16,384 in the store (611 m), at most 1,024 in memory | fixed per world | accepted |
| Bake storage block | a tile-shaped piece of the bake lattice, the unit the store reads and writes | up to 1,024 cells per edge | fixed | accepted |
| World-def cell | a tile at one fixed level (8 on Earth) used to index items | about 40 km | fixed | accepted |
| Placement cell | the unit of cover placement: a planet-fixed quadtree tile at one level per placement tier, the level whose edge is nearest the tier's target; keyed by the regions whose reach touches its widened read support (ADR 0145) | target edge and realised-edge range per tier in the spec | fixed per body: never by LOD | proposed |
| Height clipmap level | a camera-centred square raster of terrain heights, curvature applied on the CPU, with max mips; 10 to 12 levels, each twice the extent of the last (ADR 0085) | 1024 x 1024 texels per level | by camera position, not by LOD | accepted, not built |
| Chunk | a fixed square of whole bake cells (the area of a level-11 tile, about 5 km); the A-net erosion stage that ran on it is removed after M8 (owner, 2026-10-29); the lattice stays only as the horizon maps' key until ADR 0085's build | 5 km | fixed: never by LOD | retiring |

A tile is what the camera sees and changes with distance; a fixed grid (CON-08's "chunk of a fixed grid") is a piece of the world generated once with its surroundings. CON-08 keeps the generic notion; no regional stage uses it after the chunk stage is removed. "Parcel" is reserved for later concepts (cities).

## 3. Terms
| Term | Meaning | Owner | Status |
|---|---|---|---|
| WorldDefinition | the single source of truth (CON-05): seed, parameters as named nodes, authored items | world-def | accepted |
| node (definition) | one named parameter of the definition, e.g. `body.0.radius_m` | world-def | accepted |
| item | one authored edit: a stamp, brush, line or region, anchored at lat, lon, with a reach and a maximum height change | world-def | accepted |
| stamp | an item with a shape (hill, crater, plateau, ridge, channel, region) and up to three size parameters | world-def | accepted |
| brush | a stamp made of strokes (raise, lower, smooth, flatten) | world-def, editor | accepted |
| line | a ridge or channel stamp along 2 to 64 points | world-def | accepted |
| region | a closed polygon with a surface type; no height of its own; can mask other layers | world-def | accepted |
| reach | the distance beyond which an item changes nothing | world-def | accepted |
| footprint | the items whose reach touches a tile | world-def | accepted |
| summary node | a hash over the items in a quadtree cell; makes coarse tiles' keys change when an item inside changes | world-def | accepted |
| world build | the whole offline run from a WorldDefinition to a store; within a day, in shares (ADR 0097, BUDG-014) | generators, cache | accepted |
| field bake | the planet-wide coarse lattice, a pure function of the seed (channels in section 1); the first stage of the world build | generators, cache | accepted |
| global bake | former name of the field bake (ADR 0097 point 6); identifiers are renamed when touched | generators, cache | retiring |
| erosion bake | passes 1 and 2 of M9's offline erosion (ADR 0088); writes the erosion layer | generators | accepted |
| pre-fill | the world-build stage that writes coarse tiles into the store before the first flight | cache | accepted |
| wet floor | per lattice vertex, the lowest level the ocean reaches it at over any path (GEN-031) | generators | accepted |
| rain map | the bake's precipitation on at most 512 cells a face edge, read by the shader for tiles of levels 0 to 5 (GEN-243) | generators | proposed |
| global coupled run | drainage and the river network over time on the bake lattice, stored beside the bake (ADR 0077) | generators | accepted |
| hill band | a ridged three-octave band (8, 4 and 2 km wavelengths) the bake adds to land elevation, 0 at the coast, at most 1,000 m (GEN-064) | generators | accepted |
| landform driver | a 0..1 value per bake direction that sets how much fine relief the hill band and the detail octaves get (GEN-062, GEN-064) | generators | accepted |
| store | the result of the world build: a directory holding the field bake, its channels, the coupled run, the erosion layer and pre-filled coarse tiles; versioned by generator round (`global16384-m9r2`) | cache | accepted |
| tile pack | append-only file of cached records (tiles, bake blocks) keyed by cache key | cache | accepted |
| cache key | a hash of everything a result depends on: field, version, implementation, read set, upstream keys | cache, generators | accepted |
| field | a pure function from a direction on the sphere to a value (height in metres for `HeightField`) | generators | accepted |
| HeightField | the interface every height function implements: value, key parts, bounds | generators | accepted |
| erosion field | the default base field: bake elevation plus the erosion layer; on land, local relief (ADR 0144) where the world has relief recipes, else ridged creases | generators | accepted |
| local relief | the field's 12-200 m relief on land after the bake, a sum of recipes weighted by driver responses (ADR 0144) | generators | accepted |
| relief recipe | one form of local relief (noise or stamps) with its driver responses and slope limit; a body's recipe table is world data (GEN-232) | generators, world-def | accepted |
| driver node | a point of the fixed lattice (every 2nd layer cell centre) where the relief's node drivers are read (GEN-231) | generators | accepted |
| stamp pack | exemplar heightmaps of one or more families with a manifest of their exact range and a content hash; a recipe names one by `Heightmap(stamp_id)` (GEN-233) | generators | accepted |
| shore fade | the relief's scale by height over a water level, 0 at and under it (GEN-234) | generators | accepted |
| coupled lens | the K view: shows the global coupled run's channels (heights, drainage area) instead of the shaded terrain | app, frame | accepted |
| stamp stage | adds one layer's items to a base field, stamps then lines | generators | accepted |
| field chain | base field, then stamp stages per layer, then the water bound; assembled in `app` today (SPIKE-37) | generators, app | accepted |
| stage | global-coarse, regional or local (CON-08); in production only the global-coarse graph is registered | generators | accepted |
| water halo (not the stage's tile halo) | the weight that blends the layer's plain read on and beside baked water into its smoothed read away from it; reads baked water and the sea only (GEN-205, ADR 0133) | generators | accepted |
| shore ring | the cells that touch a wet cell of the water halo (the lake's water, bowl or rim, or the sea's wet cells): the first of the halo's zero zone (GEN-205) | generators | accepted |
| scope, halo | where a stage output lives (global or per tile) and how far beyond the tile it computes | generators | accepted |
| implementation id | the name of the one implementation of a field layer (CON-07), part of every key | generators | accepted |
| compact tile | the drawn form of a tile: quantised heights, normals, nine control points, a 9 x 9 climate block | generators, cache | accepted |
| parent block | the parent tile's own normal words of a compact tile's quadrant, held in its slot; the lit fragment blends the tile's normal with it by the morph factor (GEN-025, REND-078, ADR 0137) | generators, renderer | accepted |
| LOD selection | picks the tiles to draw so that sample spacing stays under a pixel bound; neighbours differ by at most one level | frame | accepted |
| morph | the blend of a tile's vertices towards its parent's grid with distance, so levels change without pops | frame, render | accepted |
| TerrainPlan, TerrainDraw | the production frame plan and its per-tile record (CON-03). `FramePlan` and `TileDraw` are the M1 debug plan | frame | accepted |
| residency | the tiles that should be loaded: the drawn set, their ancestors and a margin; independent of the view direction | frame | accepted |
| streamer | fetches or generates tiles, parent first, and answers with the nearest resident ancestor until a tile arrives (CON-22) | streaming | accepted |
| pool, upload | GPU slots for compact tiles; a per-frame byte budget for uploads | streaming, frame | accepted |
| preview stamp | an edit being dragged, drawn in the vertex stage on stale tiles until they regenerate (REND-033); a stale tile takes the delta only while it still holds the state it had when the preview began (REND-045) | frame, render | accepted |
| look file | presentation parameters per body (exposure, materials' curves); outside the definition and every key | frame | accepted |
| presentation data | what the GPU derives only for display (shading, atmosphere, water surface); no CPU twin (CON-14) | render | accepted |
| material weights | per pixel shares of rock, sand, grass and soil from slope, height, climate and surface type | frame (reference), render | retiring (ADR 0138: the surface material replaces it at E3's switch) |
| surface material | what the ground is on the heightfield: weights over the named materials of the body's table (stable ids), one CPU answer at a direction (GEN-221) that placement, physics, sounds and effects read; the renderer's function is presentation, checked against it; not the look's appearance | world-def, generators | accepted (ADR 0138, WDEF-021) |
| substrate, overlay, fallback | the table's entries: substrates share the ground by trapezoid responses over the driver vector; overlays cover what lies below them in order; the fallback takes what no substrate claims | world-def, generators | accepted (WDEF-021, GEN-221) |
| surface material hash | the hash of a body's table, its regions and the readers' versions; outside the definition hash and every height key (WDEF-022) | world-def, generators | accepted (WDEF-022) |
| break-up | integer-hash value noise on world cells at 1/32 m that shifts the material responses, continuous over the sphere (GEN-222) | generators | accepted (GEN-222) |
| cover | instanced rocks, low ground cover and shrubs placed on the ground; no trees; a CPU field (CON-07), drawn by the GPU (ADR 0145) | generators, render | accepted (ADR 0145) |
| kind (cover) | one cover archetype in the body's kind table (world data): stable id, class (rock, shrub, ground cover), sub-tier, spacing, cover footprint radius, driver responses, compatibility per surface material (ADR 0145) | world-def, generators | accepted (ADR 0145) |
| placement cell | see section 2; what "per tile" meant in the owner's 2026-12-05 scope (owner, 2026-12-18) | generators | accepted (ADR 0145) |
| placement tier | the size and spacing class of a cover class or sub-tier: one planet-fixed quadtree level derived from `body.radius_m`, never a camera distance ring (ADR 0145 point 2) | generators | accepted (ADR 0145) |
| suitability (cover) | a kind's share at a direction: compatibility-weighted surface material times its driver responses, divided by `max(S_tier, 1)` over the kinds of its stencil (class or sub-tier); read on GEN-221's slope (ADR 0145 point 5) | generators | accepted (ADR 0145) |
| cover footprint | the ground disc a cover instance claims (radius per kind); a lower-ranked class places nothing inside a higher-ranked instance's cover footprint (ADR 0145 point 6); not an item's footprint | generators | accepted (ADR 0145) |
| class rank (cover) | the order rock > shrub > ground cover, and coarser sub-tier above finer within a class, by which cover footprints suppress candidates (ADR 0145 point 6) | generators | accepted (ADR 0145) |
| clump mask | a per-kind density factor from smooth compact bumps in planet-fixed 3D (own, group or complement times own), mean-preserving; makes clumps and gaps (ADR 0147) | generators | accepted (ADR 0147) |
| affinity ring | a rise of a kind's density within a width beyond the footprints of named higher-ranked classes (grass at rock bases), with a normaliser that keeps the mean (ADR 0147) | generators | accepted (ADR 0147) |
| cover mark | a per-instance attribute (scale today) from its own salted hash plus centred mask and ring terms (ADR 0147) | generators | accepted (ADR 0147) |
| horizon map | per-chunk tables of the horizon angle used for terrain shadows, with a coarse horizon from the coupled run for far terrain (GEN-044/045, REND-038) | generators, streaming, render | retiring (ADR 0085) |
| shadow march | per-pixel ray march toward the sun over the height clipmap, at half resolution, with a penumbra from the closest approach to the sun's disc (ADR 0085 layer 1) | render, frame | accepted, not built |
| cascaded shadow maps | shadows cast by objects, near the camera (ADR 0085 layer 2) | render | accepted, not built |
| compute share, reserve | a subsystem's budget of main-thread time, GPU time, cores and memory per frame; a reserve is a share held for a subsystem not built yet; core shares are fractions of the machine's P-thread capacity, detected from the CPU topology (ADR 0083, ADR 0092, BUDG-001 to BUDG-007, BUDG-013) | perf, frame, streaming | accepted; core shares built (ADR 0092), reserves not built |
| job system | the one worker pool with priority classes that every background job runs on (ADR 0083, BUDG-004) | streaming | accepted |
| P-thread capacity | the machine's logical threads on performance cores, detected from the CPU topology (BUDG-013); core shares are fractions of it (ADR 0092, BUDG-003) | streaming, perf | accepted |
| perf window | a measurement on Rasierklinge with the other lanes stopped, authorised by the architect (ADR 0020) | perf | accepted |
| heavy lock, quiet flag | one machine-wide lock that heavy xtask commands (test, prepush, perf, capture, accept, store) queue on; the owner's quiet flag file holds them until it is removed (BUILD-026, BUILD-083) | xtask | accepted |
| no-degradation gate | `cargo xtask gate`: counters on the real store (frames over 100 ms, held-back tiles, steps between levels, panics), `gate --small` in CI (TEST-061 to TEST-063) | xtask, app | accepted |
| loaded pass | a perf verdict taken while other work runs, valid only as a pass with margin (SPIKE-58) | perf | proposed |
| driver map | a physical field (soil depth, wetness, drainage) that materials and plants read through suitability rules (ADR 0076); the chunk stage's driver channels leave with it, M9 re-adds drivers from the stored bake | generators, render | proposed |
| tile channels | the deposit, the drainage area (the discharge Q of the weighted route), the moisture and the fill depth of an L tile as planes in one record (kind 21), named by the commit beside the tile (ADR 0135; GEN-208, GEN-213, STRM-088, STRM-089); the erosion depth is derived from them and the change; the read adds the fill back | generators, cache | accepted |
| coarse valley carve | a valley cut into the base field along the coupled run's network (ADR 0084) | generators | proposed |
| terrain descriptor, scorecard | measures of a terrain's form (slope, curvatures, relief, TPI, geomorphons, drainage density) compared against real elevation data (SPIKE-57) | tools | proposed |
| river graph | the canonical graph of rivers and basins at H1 (814 m) and L (101.8 m); its slices are stored, a slice never defines a feature (GEN-189; G0 contracts, owner 2026-11-16) | generators | proposed |
| river node | a node of the river graph: source, confluence, outlet to the sea, lake inlet, lake spill, tile crossing, or a marker (tributary junction, exception); id from its kind, level and anchor cell (GEN-189) | generators | proposed |
| river reach | a directed piece of the river graph between two river nodes, with its cells, areas, discharges, order and bed (GEN-189) | generators | proposed |
| tributary junction | a marker on a trunk reach where a tributary ends; it does not split the trunk (GEN-189) | generators | proposed |
| exception marker | a marker where a reach cannot be realised: a rise over the lowering budget, an unresolved endpoint or a budget residual; reported, never repaired silently (GEN-189) | generators | proposed |
| tile crossing | the river node where an L chain leaves a tile core; tributaries are cut there, trunks never (GEN-189) | generators | proposed |
| graph domain | where a river feature is computed and stored: the landmass or one canonical K7 tile; regions, windows and halos never are (GEN-189) | generators | proposed |
| open slice, missing owner | a stored graph slice whose downstream owner is not in the store; a store fact, not a node kind (GEN-189) | generators, cache | proposed |
| protected surface | a kept basin whose ground every terrain stage leaves at the start surface; its flat water level is water, not ground (GEN-189) | generators | proposed |
| lowering budget, residual | the per-cell limit on lowering against the start surface `S0`, shared by KS, KV, KC in order; a residual records where a stage needed more than was left (GEN-189) | generators | proposed |
| stored core | a tile's change as the L record stores it: K7's floored change with the bed's cells restored to their pre-floor values (GEN-214), quantised and decoded again; the surface a reader sees, held by the region writer between its passes (ADR 0136) | generators, cache | accepted |
| cell set | the tiles one commit bakes: the domain of the lake stage's bed and pockets; it is part of the commit, not of a tile's key (ADR 0136) | generators, cache | accepted |
| draw order | the order in which the plan lists its terrain nodes for the pass: nearest first by the distance to each node's volume, equal distances by TileId (REND-089); the selection and the streaming wants keep the tile order | frame, render | accepted |
| depth complexity | per covered pixel, the terrain fragments the pass shades (passing the depth test) or rasterizes, counted by the counter view of TEST-230 | render | accepted |
| sea node | a water node of the plan whose body is not a lake (`WaterNode.lake` false, REND-065); its material word carries the sea mark | frame, render | accepted |
| lake node | a water node of the plan whose body is a lake (`WaterNode.lake` true); it carries no level in its material word; its liquid is the larger of the fill depth and, under the lake mark, the lake's depth where the water pass draws its water (REND-092) | frame, render | accepted |
| sea mark | bit 31 of a node's surface material word: the node is a sea node, and bits 8 to 15 hold the slot of the sea's level (REND-080, REND-092) | frame, render | accepted |
| lake mark | bit 30 of a node's surface material word, set by the renderer on every lake node in a frame that writes the water records; the liquid term then reads the node's water record (REND-092) | frame, render | accepted |
| worktree slot | a persistent gitignored git worktree under `.agents/worktrees/` (`slot-a`, `slot-b`, `slot-rd`) that preserves Cargo `target/` across branch switches and is leased to one worker conversation at a time (BUILD-091) | xtask | accepted |
| companion mode, lead mode | the per-clone operating mode stored in harness state under `<git-common-dir>/planet-harness/` (`companion` default on fresh clones; `lead` enables Sprint & Epic Lead authority with Lead, leased worker, and unbound conversation roles; BUILD-062, `docs/routing.md` rule 21) | xtask | accepted |

## 4. Same word, different things
| Word | Meanings |
|---|---|
| reach | an item's distance of effect (section 3); a river reach (section 3) |
| block | the bake's storage unit; a former name of the chunk (section 8) |
| cell | a bake lattice interval; a world-def index cell (about 40 km); a tile has 32 cells per edge; a placement cell (cover, fixed per placement tier) |
| kind | an item's kind (stamp, brush, line, region); a cover kind (section 3) |
| footprint | the items whose reach touches a tile; a cover footprint, the disc a cover instance claims (section 3) |
| chunk | CON-08's generic fixed-grid unit; the 5 km lattice that keys horizon maps (retiring); in old ADRs and logs, the A-net erosion unit (retired, section 8) |
| node | a definition parameter; a summary hash node; a selected LOD node (a drawn tile); a river node (section 3) |
| summary | the item hash tree; the bake's water summary channel; the editor's health summary |
| plan | `TerrainPlan` (production); `FramePlan` (M1 debug views) |
| window | the editor or viewer window; a perf window (section 3) |
| gate | the no-degradation gate (section 3); a perf readiness gate (ADR 0020) |
| slot | a GPU tile-pool slot (section 3, `pool`); a BUILD-026 heavy-run lock slot; a BUILD-091 persistent worktree slot (prefer `worktree slot` for the last) |

## 5. What runs where
| When | What | Editor-off viewer |
|---|---|---|
| Offline, once per world (the world build) | field bake and its channels, erosion bake, the global coupled run, pre-fill, written to the store | reads the results |
| Per tile, on demand | the field chain sampled into a compact tile | yes |
| Per frame, CPU | LOD selection, plan, residency, streaming, water selection | yes |
| Per frame, GPU | morph, lighting, materials, ground detail, atmosphere, water, shadows | yes |
| Editor only | commands and undo, preview stamps, hover and drag picking, problems list, regions overlay, edit markers | no |

## 6. Edits and erosion
No erosion runs after the edits today: the chunk stage that did is removed (owner, 2026-10-29). Edits are stamped on the base field. Where an edit should sit relative to erosion (decision D3, owner 2026-10-26: edits under the erosion by default) is on M9's deferred list and is decided again with M9's erosion design.

## 7. Keeping it current
- The architect keeps this file current (owner, 2026-10-30). An ADR, spec or change that adds, renames or retires a term updates this file in the same PR; the architect checks it at each milestone (housekeeping skill).
- A new term enters as **proposed** with its source (ADR, spike, change) and becomes **accepted** with the ADR or spec that decides it.
- A term decided to leave becomes **retiring**, naming the decision. When its code is gone it moves to section 8 as **retired**, and the code, specs and active docs stop using it: identifiers, file names, flags and comments are renamed in the removal PRs (e.g. the horizon code's "chunk" names).
- One meaning per new term; a homonym goes into section 4 until it is renamed.
- A rename lists the former name in section 8; ADRs follow it under ADR 0078.
- `Owner` names crates.

## 8. Former terms (non-normative)
History for reading old ADRs, logs and spike results. Nothing here describes the current system; never use these terms in new specs or code. Rows marked *code removal pending*: the chunk-stage removal (B6, the archived change `2026-10-31-remove-chunk-stage` (in git history at commit d9de674fa, before the change archive was deleted (owner, 2026-11-27, D3))) landed 2026-10-31; the remaining mentions are history comments and the definition's chunk-stage setting kept for hash stability (ADR 0086 decision 3). No new work may use them.
| Former term | What it was | Left | Now |
|---|---|---|---|
| chunk stage, A-net erosion | fine erosion and river routing per 5 km chunk on a 4 to 10 m raster, on top of the base field (ADR 0077 points on regional stages, GEN-036 to GEN-078) | off by default 2026-10-28; removed after M8 (owner, 2026-10-29); *code removal pending* | M9's erosion design (bake-side erosion; SPIKE-57) |
| chunk erosion order (D3: `Under`, `OnTop`) | where the chunk stage ran relative to the edits | with the chunk stage; *code removal pending* | section 6 |
| chunk re-solve | re-running the chunks an edit touched (STRM-056, GEN-081, GEN-082, GEN-087) | with the chunk stage; *code removal pending* | none; M9 deferred list |
| chunk fade, stand-in share | the 1.5 s fade of a landing chunk's change and the plan's share of stand-in tiles (REND-039, STRM-052) | with the chunk stage; removed in B6 PR 3 (2026-10-30) | none |
| block (regional square) | the first name of the chunk (SPIKE-34) | renamed 2026-10-23 | chunk, then retired |
| hydrology chunks | informal name for the chunk stage's river and erosion work | with the chunk stage; *code removal pending* | the global coupled run's network; M9 channels |
