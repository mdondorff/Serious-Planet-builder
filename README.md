# Serious Planet builder - Seriös Planet Bauer

A planet-scale generator, editor and real-time renderer, written in Rust with wgpu. One binary (`planet`) with three run modes; development is spec-first with OpenSpec and driven largely by AI agents under human review.

## Status

M0 to M8 are done (M8 accepted 2026-10-30, [report](docs/archive/M8/M8-report.md)); M9's groundwork and the prototype phases P1 to P3 followed (P3 closed 2026-11-27, [report](docs/archive/P3/P3-report.md)). Since 2026-11-28 work runs as one-week sprints under two epics ([docs/epics/](docs/epics/)): S-Region-Authoring, S-Erosion-1 to S-Erosion-9 (landform erosion: outcomes O1, O3, O5, O6, O7, O9 and O10 done, O2 and O4 dropped) and S-GroundTex-1 to S-GroundTex-8 (ground textures: O1 to O4 done; O5's four-region flight signed off 2026-12-17, the alpine cost lever still open). Sprint reports: `docs/archive/<sprint>/`. Next: S-Erosion-10 (draft), the local relief of ADR 0144 (proposed) on main, before O8's planet bake. Current work, open owner decisions and the queue are in [docs/status.md](docs/status.md).

What works today:
- A whole planet from a field bake of the class source (relief classes, plates, climate, rock and soil drivers) with an ocean connected through low ground; `cargo xtask preview world` draws it as maps.
- Region bakes (`cargo xtask bake-region` over a `regions.toml`): regional and local erosion (K5, K7), lakes and their bowls, and the tiles' driver channels in one bake path; the editor opens them with `--regions` or `--commit`.
- Real-time rendering from orbit down to a crouched eye at 0.5 m: height-aware CDLOD with morphing and streaming, a Hillaire atmosphere, HDR with adaptive exposure, Gerstner-wave water with shorelines and lakes, terrain shadows with a sun you can move ([ and ]), scale references of known size (F7).
- The ground: a surface material function that is world data (ADR 0138), shaded with a BC7/BC5 ground texture pack (`cargo xtask pack-assets`, `--ground-pack DIR`; the window binds the largest pack it finds), and a look file reloaded while the window runs (F8).
- Flights recorded with F9 replay headlessly (`test-render --scene flight-replay`) with a line per frame.
- An interactive editor: stamps (crater, hill, plateau), lines (ridge, channel), regions, a brush (raise, lower, smooth, flatten), handles, an inspector, layers, undo and redo, a globe overview, and a Problems tab for edits the engine cannot draw fully or that stack too heavily (Fly to, Reduce, Merge strokes, Delete).
- `cargo xtask store` builds the production store once and points the editor at it; `--relief-scale S` (1 to 4) builds an exaggerated world into its own store.
- A headless harness with golden images, repro bundles (also replayed from a stored bake), the no-degradation gate on the real store, and a performance harness with a readiness gate.

Not there yet: the planet bake with the final store schema (O8), local relief under 200 m on land (ADR 0144), cliffs, plants and rocks placed by the drivers, instancing, the lighting and GI epic, the generator editor, cities.

## Prerequisites

- Rust (stable) with `cargo`.
- The window needs a discrete GPU (integrated GPUs are refused). Tests run on the software adapter (WARP on Windows, lavapipe on Linux); `--real` and `--adapter hardware` use the discrete GPU.
- Development machine is Windows 11 (Git Bash); CI runs Windows and Linux.

## Running it

All modes are `cargo run --release -p planet -- <mode> [options]`; an unknown mode or option prints the full usage.

```sh
# The editor (a window); edits are stored as item files in the folder given
cargo run --release -p planet -- editor --edit --items target/my-items

# The viewer only (same window, no editing)
cargo run --release -p planet -- editor

# Generate one height tile (face,level,x,y) as a PNG; prints content hash and cache key
cargo run --release -p planet -- generate --tile 0,3,2,2 --out height.png

# Render headlessly from a scripted camera, with a debug view
cargo run --release -p planet -- test-render --scene terrain --view normals --out terrain.png
```

## Keys

### Viewer (always available)
| Key | What it does |
|---|---|
| W A S D, Q / E | free camera: move; down / up (down to a crouch at 0.5 m above the ground) |
| arrows | free camera: look |
| Shift | boost the movement |
| click in the world (viewer), right mouse held (editor) | capture the mouse to look around; Esc releases it |
| C | flight or free camera (does nothing while the editor is on) |
| P, Space | pause |
| R | restart the flight |
| G | globe overview: drag turns, wheel zooms, a click on a marker or the surface flies there and lands |
| L | lit path (atmosphere) or debug path |
| V | next debug view (debug path) |
| J | shade view: normal, shadow, soil, moisture, insolation (the sun's shadow, and the tile's soil depth, moisture and insolation; lit path; the drivers need a chunk stage) |
| [ / ] | the sun half an hour earlier / later in local solar time at the camera (the overlay shows the time) |
| `\` | back to the look's sun |
| H | editing light: a sun fixed over your shoulder, so no slope is black (off by default) |
| K | what the climate shows: the climate, the coupled run's heights, its drainage area (the global river network; lit path) |
| F2 | debug overlay: the variant label, build commit and branch, frame rate and times, altitude, stream status (on at the start; F9's picture carries it) |
| F3 | overlay: off, tiles, mesh, regions, stale tiles (lit path) |
| F4 | coarse LOD (error bound x4) |
| F6 | ground detail: natural, full, off (the procedural detail and gloss of the ground) |
| F7 | scale references: a chair 0.9 m, a house 8 m, a boat 10 m, a tower 291 m and a block of boxes 1 km across, dropped in front of you |
| F8 | ground look: default, or the look file's ground table |
| F9 | write the camera path of the last minute and a repro bundle to `target/review/` |
| T | vsync on / off |
| Esc | quit (viewer); step back (editor mode) |

### Editor mode (`--edit`)
| Key | What it does |
|---|---|
| Tab | editor on / off (the panels and the outlines of the edits; the pointer is free) |
| 1 | select |
| 2, 3, 4 | place a crater, hill, plateau (then click the planet) |
| 5, 6 | draw a ridge, a channel (click points, Enter finishes) |
| 7 | draw a region (click points, Enter finishes) |
| 8, 9, 0, - | brush: raise, lower, smooth, flatten (drag to paint a stroke; the release puts it, one undo takes it back) |
| mouse wheel, Shift + wheel | brush radius, brush strength (both also in the inspector) |
| click | add a point (line and region tools), else select the edit under the cursor (click again at the same spot for the next one under it, smallest first) |
| drag a handle | circle: move; square: radius; light circle: height; amber dots: the points of a line or region |
| Shift + click, Ctrl + click | add a point on the outline of the selected line or region, remove the point under the cursor |
| Enter | finish the line or region being drawn (in the inspector: keep the typed value) |
| Up / Down (inspector) | step the value (Shift: ten times) |
| Backspace | take the last point back while drawing |
| double-click in a list | fly to the edit |
| Delete | delete the selected edit |
| Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z | undo, redo (the keys labelled Z and Y, whatever the layout) |
| Esc | cancel the drag, the draft, the tool, the selection (does not quit) |
| right mouse held, W A S D Q E | look around and fly |
| F1, ? | list the keys |

The Problems tab lists edits that are too steep to draw fully or heavily stacked, with Fly to, Reduce, Merge strokes and Delete.

## Building, testing, checking

Everything goes through `cargo xtask`:

| Command | What it does |
|---|---|
| `cargo xtask test fast` | tier A (unit/property) for changed crates and the crates above them |
| `cargo xtask test` | tiers A + B on the software adapter |
| `cargo xtask test gpu [--real]` | tier C goldens and debug views, on the software adapter or the discrete GPU |
| `cargo xtask prepush` | before every push: check, test fast, and test gpu when the diff touches a golden-producing path |
| `cargo xtask check` | rustfmt, clippy `-D warnings`, crate layering |
| `cargo xtask layering` | crate layering and the GPU-free dependency check |
| `cargo xtask spec-lint` | requirement IDs, tiers, coverage, retired terms and the documentation size caps |
| `cargo xtask next-id <PREFIX\|ADR\|SPIKE>` | the next free requirement, ADR or spike number |
| `cargo xtask plan`, `lanes`, `gates` | the current milestone's exit items with their state; each lane's last commit, open PR and running processes; the gate ledger |
| `cargo xtask worktrees [--prune]` | every git worktree with its size, branch and merged PR; `--prune` removes the clean merged ones |
| `cargo xtask pr-body-check` | the pr-gate check: a PR with code names the commit the verifier passed, plus the numerics and spec-guardian reviews by path; a record names its research review and the owner's look; an active sprint needs `Sprint: <M>` (or `Sprint: companion` on `ag2/*`, BUILD-087) and passes `plan --pr` (BUILD-074, BUILD-086, BUILD-087) |
| `cargo xtask log [--since D] [--limit N]` | the project log, newest first |
| `cargo xtask archive-milestone <M> [--before D] [--dry-run]` | a finished milestone's log fragments, closed spike rows, and a closed sprint file with its report and records into `docs/archive/<M>/`, with the header pointers (housekeeping's archive steps) |
| `cargo xtask accept <milestone>` | milestone acceptance |
| `cargo xtask gate [--small] [--site frame-N] [--store DIR]` | the no-degradation gate: the editor window over the real store, a scripted hill and the owner test's camera paths (`--small`: a generated world on the software adapter) |
| `cargo xtask repro <bundle> [--real] [--store DIR]` | replay a repro bundle or an F9 path, also from a stored bake |
| `cargo xtask store [--res N] [--relief-scale S] [--link DIR]` | build the production store (default 16384 cells) and point the editor at it; `--relief-scale` makes an exaggerated world in its own store |
| `cargo xtask golden-review` | classify golden candidates (ADR 0017); everything it escalates waits for the owner's `/bless` |
| `cargo xtask bless` | list candidate goldens; the owner's `/bless` applies what the owner approved |
| `cargo xtask cache-verify <dir>`, `cache-compact <dir>` | check or compact a tile store |
| `cargo xtask det-diff <a> <b>` | compare two determinism manifests (Windows against Linux in CI) |
| `cargo xtask capture flights`, `capture stills --poses FILE` | the coastal flights as PNG sequences, or one still per pose, for the owner's look review |
| `cargo xtask package` | the owner package: the look-review stills and flights with a report, in `target/review/owner-package/<date>/` |
| `cargo xtask preview world [--seed N]` | the whole-planet preview of the class source (equirectangular PNGs and a report; CPU only) |
| `cargo xtask bake-region (--world F \| --seed N --regions FILE) [--name N] [--force]` | bake the boxes of a `regions.toml` file (WDEF-019, BUILD-078) and print the editor command to open ready regions |
| `cargo xtask terrain-score` | the terrain scorecard against nine GLO-30 tiles (report in `target/review/terrain-score/<date>/`) |
| `cargo xtask river-gate <window\|store\|grid> [options]`, `river-gate --table ...` | the river gate's numbers of a region, the measurement suite and the river-graph columns; `--table`: one row per run |
| `cargo xtask k7-layout` | K7's layout report (the fixture's tile layout against an alternative, compared with the baseline; prepush runs it when K7 files change) |
| `cargo xtask stages [--update]`, `stages --chain DIR` | the stage manifest check against the probe's fixture; the chain sheet of a chain directory |
| `cargo xtask transects --chain DIR` | the cross-section sheet: S0, the final surface and the matched GLO-30 valley per transect |
| `cargo xtask windows-draw` | the seeded stratified draw of G3-8's out-of-sample windows into `crates/cache/data/g3-windows.toml` |
| `cargo xtask look-sheet RUN [--against DEFAULTS] [--az A,B]` | a crop store's look sheets at one L cell a pixel under a fixed low sun; `--against`: beside the defaults run and their difference (`target/review/look/<run>/`) |
| `cargo xtask look-sheet RUN --steps [--az A,B]` | per crop, each pipeline stage of the run beside its difference to the previous stage (`<crop>-step-azNNN.png`, `steps.txt`) |
| `cargo xtask look-compare --poses FILE --variant NAME ...` | render poses across two or more variants into side-by-side comparison sheets and diff panels (`target/review/look-compare/<run>/`, BUILD-085) |
| `cargo xtask ci-stats` | CI job times against the budget |
| `cargo xtask cockpit [--help]` | offline HTML pipeline DAG, switch simulator, Global Authoring preview runner and pin/probe ledger (`target/review/cockpit/index.html`) |
| `cargo xtask heavy [--exclusive] <command>` | run a command under the machine-wide heavy-run lock (`--exclusive`: every slot, for timing and window runs) |
| `cargo xtask quiet on\|off\|status` | the owner's flag: while it is up every heavy command waits |
| `cargo xtask perf [stream\|lit\|preflight\|envelope\|coupled\|global-bake\|preview\|wallclock\|window\|reserve\|--ab]` | performance harness on the reference machine; it measures readiness and refuses otherwise; runs only in a window the lead authorizes |
| `cargo xtask fetch-assets [--set NAME]...` | fetch the pinned asset sets into `SeriousPlanetData/library/assets/` with a manifest of URLs, hashes and licences (BUILD-090, ADR 0139) |
| `cargo xtask pack-assets --sets A,B,...` | pack library sets into the ground's BC7/BC5 texture arrays with `pack.toml` (BUILD-092, ADR 0140) |
| `cargo xtask shader-stats FILE.wgsl...` | the Vulkan driver's registers, local memory, stack and binary size per entry point (BUILD-093, ADR 0142) |
| `cargo xtask slot <init\|status\|lease\|...>`, `ag2-mode` | the warm worktree slot pool (BUILD-091); the owner's per-clone harness mode (BUILD-062) |
| `cargo xtask agent-guard` | the Antigravity guardrail hook (reads a hook's JSON on stdin; BUILD-062) |

Measuring tools outside xtask: `cargo run --release -p planet-generators --example landmass_scale -- K THREADS MODE` runs the prototype landmass at `3072 K` cells a face edge (needs `target/landmass_base_3072.f32` from the `landmass_region` example). Modes include `plan` (the production phase plan), `h1`, `full`, `sed`, `part` and `bwave1` (B's wave 1 measured: peak heap, peak working set and commit per stage; `G36_WINDOW=1` adds the 16 GB start check and the 10.26 GB guard).

Failure output goes to `target/review/` (diff images, numeric deltas, crash reports).

## How the project is organised

```
crates/   core (coordinates, hashing, maths)   world-def   generators   cache   streaming
          frame (FramePlan, LOD selection)     render (only crate that touches wgpu)
          editor   app (the `planet` binary)   testkit   perf
xtask/    build, test, lint, acceptance tooling
openspec/ specs/ (current requirements per subsystem), changes/ (work in flight)
docs/     constitution.md, routing.md, status.md, parking.md, adr/, epics/, milestones/, design/, tools/, archive/, background/
tests/    goldens (small PNGs, per adapter)
spikes/   time-boxed experiments and their results
```

The renderer only executes a `FramePlan`; all decisions live in GPU-free crates. Positions are f64 on the CPU and tile-local or camera-relative f32 on the GPU.

## Where to read next

[docs/README.md](docs/README.md) maps every folder: where to find what.

1. [docs/constitution.md](docs/constitution.md): the non-negotiable rules.
2. [docs/adr/](docs/adr/README.md): accepted and proposed architecture decisions.
3. [openspec/specs/](openspec/specs/): requirements per subsystem; each test cites its requirement ID.
4. [docs/status.md](docs/status.md): what waits for the owner, the current queue, tracked items.
5. [docs/milestones/](docs/milestones/): the current sprint file; finished sprints and milestones with their reports are in [docs/archive/](docs/archive/README.md).
6. [CLAUDE.md](CLAUDE.md): the agent operating manual (workflow, git rules, when to stop).
7. [docs/background/](docs/background/): frozen research and setup documents; read only when an ADR or spec points at a section.
