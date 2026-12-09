## Decisions
- The function runs in the shader (per pixel), not as a per-node weight product: the inputs that vary inside a node (the slope, the channels, the break-up) are the point of the function; REND-044's cost is reported to decide later whether it stays per pixel.
- The table is its own uniform (binding 10), not part of `Globals`: every terrain module reads `Globals`, and the table (up to about 12 kB) is uploaded on a change only.
- The anchor is on the reference sphere (`R d0`), as GEN-222 defines the cells, so on identical inputs the GPU's cells equal the CPU's; the fragment's offset from it is a tile-local formula without a planet-scale number (CON-11).
- One rule per node from the CPU (the lead, 2026-12-09): a point-in-polygon test per fragment is not worth it for presentation; a node straddling a region's edge draws one rule.
- The liquid depth reads the water plan's per-node mark, not the ocean mask (the lead): presentation where they differ. W is the node's own level (a lake's is not the sea's): the frame's distinct levels sit in the table's uniform (256 slots) and a water node's word names its slot; the record has no free lane for a per-node f32.
- The plan carries the part only when the look turns the function on or the view is one of its two: a default frame's plan, text and uploads are what they were.
- The function is compiled only into material pipelines (`override SURFACE_MATERIAL`), made on the first frame whose plan carries the part (that frame pays the compile): compiled in but unexecuted it cost the terrain pass 0.9 to 1.5 ms (RTX, alpine, 2026-12-09).
- The plan counts the water nodes past the 256 level slots (`levels_dropped`, text `smatd`); the 1e-4 weight bound holds on ramps at least 1/64 of their corners wide, and the presets are held to it by a test.
- The oracle is explorer's, written first against an agreed probe API (`probe_breakup_hash`, `probe_breakup_octave`, `probe_breakup`, `probe_material_weights`).

## Alternatives left out
- A per-node weight product: it cannot show the break-up or the slope inside a node.
- A storage buffer for the table: no fragment storage buffer is added (VIEW-001's count); a uniform holds it.
