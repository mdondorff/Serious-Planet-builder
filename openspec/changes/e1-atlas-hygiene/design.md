## Decisions
- One read: the lit fragment entries call `atlas_cells(in)` once and pass the result to `tile_drivers(in, cells)` and `tile_channels(in, cells)`; the reference renderer defines an `atlas_cells` with no read. Each of `atlas_read` and `atlas_quadrant` has one call site in `atlas_cells`, so the static count is the bound itself.
- The morph skips: a blending node returns its own cells at morph 0 (E4's `mix(f, q, 0)` is `f` exactly) and the quadrant alone at morph 1 (E4's `mix(f, q, 1)` is `q` within one f32 step at the full scale). At morph 1 the node no longer looks at its own cells: a valueless own cell no longer sends it to the blocks, and a valueless quadrant does.
- The bit-equality reference is E4's `atlas_cells` frozen in the probe module (`atlas_cells_e4`), run on the same adapter: the comparison holds whatever the adapter's arithmetic, since both run the same operations.
- The build off the frame thread: `AtlasSlots::plan_with` takes the images from a source (`Built::Image` or `Built::Pending`); the window's source queues `Prefetch` jobs of the terrain share (as the river coverage does, REND-064) and hands the ready images to a later frame; the stills' source builds in the call. The source is asked only for a node that would get a slot, and a pending node holds no slot, so the atlas is never full of nodes that cannot draw.
- The plan's time: a settled frame is bounded at tier B (0.5 ms for 1,000 nodes; measured 0.003 ms); a building frame is the pool's, and the frame thread's p99 is the window's figure on the reference machine.
- The stills: `LitSetup::plan` makes the atlas part for every lit scene of a world with channels, so the stills scenes of `test-render` and any lit scene over a commit get it; a still builds all its slots on its first frame.

## Alternatives left out
- A mip of the own cells to replace the quadrant: the quadrant is the measured form (S-GroundTex-2 E4).
- Building on a thread of the atlas's own: the terrain share already orders the prefetch work and its priority (STRM-019's frame thread stays free).
