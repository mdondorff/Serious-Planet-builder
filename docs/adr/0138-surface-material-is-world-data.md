# 0138 The surface material is world data, read by the renderer and the game alike
Status: accepted (owner, 2026-12-09, with Carbon: three one-line fixes folded in); drafted (design partner session, 2026-12-05; revised after the self-challenge F1-F12, Carbon's review 2026-12-05 and the Opus challenge 2026-12-08; slope source and region surface type: owner with Carbon, 2026-12-09). ID from the lead.
Maintained: 2026-12-09, erratum: point 5's polygon geometry leaves the height-tile content hash only where it does not cut heights (a mode-0 region); a mode-2 polygon cuts the layer's heights and stays in both hashes (explorer, E2 spec; `stamp.rs`).
Date: 2026-12-09
Source: the owner, 2026-12-05 (surface material for textures, physics, sounds and game effects; no current ground look is kept); the owner, 2026-12-08 (normals option 1b; deposit and fill read paths; ground share 2.0 ms); the owner, 2026-12-09 (slope from the blended normal; surface type as a driver bias); the owner, 2026-11-01 (cliffs need a separate layer); ADR 0035, 0039, 0042, 0076 (proposed), 0007, 0089, 0108, 0117 (proposed, pattern only), 0137 (proposed); REND-044, REND-078, BUDG-002, BUDG-003, WDEF-012; CON-05, CON-07, CON-10, CON-11, CON-14, CON-19, CON-28, CON-29, CON-30
Term: "surface material" (ADR 0089's relief class owns "class"); "surface type" stays WDEF-012's authored region parameter; "material weights" retires; `docs/domain.md` first.

## Context
- The ground's material weights (LOOK-008) and the climate albedo with the snow line and the beach height (LOOK-001 keys) are look data outside every key (LOOK-004); a look edit moves where snow lies.
- Instance placement, physics, sounds, game effects and paint need the same answer off the GPU, bit-exact on every machine and independent of what the renderer has loaded.
- The shader's inputs depend on the view: the normal is per LOD level (blended across levels, ADR 0137), the drivers are read through per-level paths, and the adapter rounds differently.
- Gameplay asks at foot scale (about 0.3 m) on the heightfield; cliffs and instanced geometry are a separate layer with their own material (owner, 2026-11-01).
- The owner keeps none of the current ground look; the material system is built anew.

## Decision
1. **A surface material layer** answers what the ground is on the heightfield: weights over named surface materials with stable ids, independent of look slots and look edits.
2. **The list and the rule table are world data** in the WorldDefinition, supplied per body by its preset (ADR 0108); shore entries follow every liquid surface, sea or lake; a body without one has no shore or seabed entries.
3. **Substrates** take trapezoid responses over a versioned driver vector and are normalised against each other; when none responds, the table's declared fallback substrate takes the substrate weight, on the CPU and the GPU alike.
4. **Overlays** take coverages in the table's order; each attenuates what lies below it, so the weights sum to 1. The spec states the driver vector's channels and size, the attenuation form and the preset's lists.
5. **The table has its own hash**, folded with the function's version and implementation id only by the stages that read surface materials (the ADR 0117 point 3 pattern).
   - A region's polygon geometry and its surface-type parameter (WDEF-012) fold into that hash (CON-29), not into the region's height-tile content hash; the whole-node hashes leave both out, so heights, `region_inputs_id` and authored items' base hashes do not move.
   - The hash enters every repro bundle (CON-19) and the point query's identity.
6. **A pure CPU function**, f64 canonical and bit-exact (CON-14), of keyed inputs: the production bake's drivers, the slope at the landform scale from the authoritative surface, the table, region biases and driver paint.
7. **Fixed reads:** the function reads keyed planes and the authoritative surface at fixed cells; caches only memoise, so no answer depends on which LOD tiles are resident (CON-29, CON-30).
8. **Break-up** is integer-hash noise on world cells, continuous over the sphere: no lattice plane is chosen from the direction alone, a plane switch is blended in the CPU function too, and the GPU's cells come from integer per-node anchors (CON-11).
9. **Authoring acts on drivers or on suitability** (ADR 0076 points 1 and 7): a region's surface type and paint bias drivers or scale a material's suitability; they never override a material.
10. **Function agreement:** the shader's function equals the CPU function on identical inputs within a weight bound, checked through a compute-entry oracle.
11. **Input agreement:** each input's GPU read error is bounded by that input's own spec; where the GPU's read of an input is not the plane's own read, the weights it gives are presentation.
    - Slope: the GPU reads the morph-blended normal (ADR 0137), matching the CPU at the landform scale and seamless across levels within REND-078's bound; no fixed-scale slope channel.
    - Deposit, fill and erosion depth: the read paths of STRM-090 (the atlas and the parent's block at its handover) and GEN-126 (the tile's channel block).
    - Temperature: T0 minus the lapse rate times the fragment's height; the lapse rate is one constant shared by the point query and the shader.
12. **Edges:** a break-up or driver-paint edge moves by at most the gameplay band in the look; a terrain-gated sharp edge belongs to the CPU function when its gate reads only the function's inputs, else it is presentation. The spec states each bound.
13. **The look holds appearance per surface material only** (texture sets, colours, roughness, detail), keyed by the stable material id with a deterministic fallback, never by position.
   - A surface-material debug view shows the dominant material and the weights (CON-18).
14. **Readers:** the ground shader evaluates the function as presentation (ADR 0035), per pixel or as a per-node weight product (the spec decides, against REND-044's ground share); placement, physics, sounds and effects read the CPU function through one point query (cost in BUDG-003). Dynamic surface state (rain, snow cover, tracks) is a separate runtime layer.
15. **Chain:** ADR 0039 point 3's albedo source is amended; ADR 0042 point 6 is amended in part (the rules leave the look, the colours stay); ADR 0076 points 4 and 5 are decided here for ground materials, points 1 and 7 bind as written, point 3's cap is not adopted, the cover part stays proposed.

## Consequences
- A look edit never changes gameplay or placement; a rule or surface-type edit re-keys only the surface material's readers.
- Migrations (CON-10): the WorldDefinition step adds the body's default list and table; the look step drops the rule and albedo keys and names each dropped key. No look value moves into world data.
- The spec delta replaces or amends LOOK-008, LOOK-011, LOOK-012, REND-025, REND-034, REND-055, REND-056, GEN-072, GEN-073, WDEF-012 (with the preset's surface-type-to-driver mapping) and TEST-213.
- The current ground shading is replaced, not preserved; it stays compiled until the new system is switched on; the switch moves every lit golden and needs REND-044 met at the ground baseline's poses.
- It needs the drivers and the channel kinds from the production bake; without them the function sees neutral inputs and the fallback substrate.
- Material on cliffs and instanced geometry is not answered here.
- Rejected: rules kept in the look and copied for placement (two rule sets drift); materials read back from the GPU (CON-28, adapter differences); a fixed-scale slope channel for the GPU (a store format for a presentation input); surface-type overrides of the table (against ADR 0076 points 1 and 7).

## Licences of adopted code or techniques
- None adopted: integer-hash noise, trapezoid responses and ordered overlays are written here (CON-27); texture sets and their licences are O4's (SPIKE-32's CC0 list).
