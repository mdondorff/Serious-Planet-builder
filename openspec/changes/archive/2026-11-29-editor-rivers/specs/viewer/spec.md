## MODIFIED Requirements

### Requirement: VIEW-079 Every ready region of a regions file opens together
`planet editor` with `--regions FILE` (or a `regions.toml` beside `--world F`) and no `--store`, `--commit` or `--global-res` SHALL open every `ready` region of it over the class-source base in memory (VIEW-052): over each region's tiles its exact base, layer, lakes and rivers; elsewhere the coarse globe.
A `stale` or `unbaked` region SHALL not open; the log SHALL name it and its state, and each opened region's time.
The regions' layer tiles SHALL share one cache of `LAYER_CACHE_TILES`; their river and lake caches one commit's budget.
Regions sharing a tile SHALL be refused. The camera SHALL start over the first.
The open line SHALL be `cargo run --release -p planet -- editor --world F|--seed N [--items DIR] --regions FILE`.

Verify: A
Status: active
Source: owner 2026-11-28 (S-Region-Authoring D2: regions bake one at a time, the editor shows every ready one), lead 2026-11-28 (the 14:45 order), VIEW-052, VIEW-069, VIEW-077, WDEF-019

#### Scenario: Rivers mode
- **WHEN** the editor starts with `--rivers on` (the default) or `--rivers off` over commits baked with rivers, or with rivers off
- **THEN** only the commits of the named mode are `ready` and open (the others read `stale`), and the open line adds `--rivers <mode>` when the mode is not the default, as `bake-region` prints it

#### Scenario: Two regions baked one after the other
- **WHEN** two adjacent boxes of a file are baked one after the other and the file is opened
- **THEN** both open over one base, each region's ground is what it is when opened alone, the union of their tiles is the region, and the camera starts over the first

#### Scenario: An edit makes them stale
- **WHEN** an item is put into the world's items folder
- **THEN** both regions read `stale` and none opens until it is baked again

#### Scenario: The seam between adjacent regions
- **WHEN** two ready regions share an edge
- **THEN** each opens with its own ground; each commit is solved alone, so the shared edge may step (a known limit)

#### Scenario: Overlapping regions
- **WHEN** two commits hold one tile
- **THEN** opening them together is refused naming the tile
