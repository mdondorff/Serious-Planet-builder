## ADDED Requirements

### Requirement: REND-079 A fragment reads the fine-channel atlas once, and the quadrant only inside the morph band
Each lit fragment entry of the product terrain module SHALL make one atlas read (`atlas_cells`) and give it to the driver and the channel reads. Counted statically in the module, each call site once, a fragment SHALL reach at most 8 atlas texel loads for a node that blends its own cells with its parent's quadrant and 4 for every other node. A blending node SHALL read only its own cells at morph 0 and only the quadrant at morph 1. Everywhere else the read SHALL give bit for bit the values of the read of STRM-090 as first merged.

Verify: A, B
Status: active
Source: Lead 2026-12-09 (S-GroundTex-3 E1, order #226), S-GroundTex-2 close (atlas hygiene), STRM-090, REND-074
Detail:
- the count: every `textureLoad(atlas, ...)` site a fragment entry reaches, through each call site of the module's functions once; the own cells are four texels (`atlas_read`), the quadrant four (`atlas_quadrant`); the count without the quadrant's calls is the count of every node that does not blend; before this requirement the lit entries read the atlas twice (16 loads in the band, 8 elsewhere);
- "morph 1" is a factor from `MORPH_ONE` (1 - 2^-20) up: the interpolation of a varying that is 1 at every vertex may come out a rounding step less, and a threshold at exactly 1 would speckle a node between two branches; the presence of the read is the same over that range;
- at morph 1 a blending node shows the quadrant alone: where the read of STRM-090 as first merged read both, the value is the quadrant itself, which that read's `mix(fine, quadrant, m)` gives within `(1 - m)` of the channel's full scale plus one f32 step at it (WGSL's `mix` is `f (1 - t) + q t`, exact at 1, but an implementation may evaluate `f + t (q - f)`, which rounds `q - f`: WARP does); where the own cells had no value the node now shows the quadrant (the first form read the blocks); where the quadrant has no value with weight the node reads its blocks (the first form showed its own cells); both happen only at the commit's edge, where a texel has no value, and step there by the difference between the block and the plane;
- the reference of the bit-equality is the first form frozen in the probe module (`atlas_cells_e4`), run on the same adapter as the new read;
- the reference renderer has no atlas: its `atlas_cells` gives no read.

#### Scenario: The load count
- **WHEN** the product terrain module's fragment entries are counted
- **THEN** each that reads the atlas reaches 8 loads, and 4 without the quadrant's calls

#### Scenario: The values
- **WHEN** the new read and the frozen first form run from compute entries over the same atlas, at morph factors 0 to 1 and at texels without a value
- **THEN** every lane is bit-equal except at morph 1 of a blending node, where the value is the quadrant's read within the bound

## MODIFIED Requirements

### Requirement: REND-074 The ground shading's functions run from compute entries and agree with their f64 twins
The terrain shader's `material_weights` and the compact tile's driver and channel reads (`tile_drivers`, `tile_channels`) SHALL be callable from a compute entry of the product module and, on the software adapter and the discrete GPU, SHALL agree with their f64 twins within these bounds, declared before the oracle: the six material weights within 1e-5 absolute of `MaterialParams::weights` over the same f32 words, their sum 1 within 1e-5 or all 0; a driver or channel value within 1e-6 of its full scale (soil 8 m, moisture and insolation 1, fill and erosion 64 m) of `tile_drivers_at` and the channel decode, at every code from 0 to 255 and at bilinear positions.

Verify: B
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E1 order: driver decode exact to GEN-074's codes, material weights within a tolerance the spec delta sets before the test), owner 2026-12-07 (individually testable, P1 to P3), REND-025, GEN-074, GEN-126, LOOK-008; lead 2026-12-08 (S-GroundTex-2 E4: the fine-channel atlas), STRM-090; lead 2026-12-09 (S-GroundTex-3 E1), REND-079
Detail:
- bound for the weights: a response is `s s (3 - 2 s)` of an f32 quotient, each factor within 4e-7 of the f64 value; at most 10 factors multiply (about 4e-6) and the sum divides (up to about 8e-6 in all): 1e-5 absolute covers that worst case; the twin reads the f32 words of the table (`MaterialParams::as_f32`) and the inputs as f32, so only the arithmetic differs;
- bound for the reads: a code decodes as `f32(code) / 255` (soil: squared and times 8; the channels: squared and times 64), then a bilinear mix of four texels and a blend with the neutral value: a few f32 ulps of the full scale, which 1e-6 of it covers; one step of a linear code is 4e-3 of the full scale and of a square-root code at least 1.5e-5 (code 0), so a wrong code or a missed bit is over 15 times the bound;
- no case is excluded from the comparison of the weights: a product that underflows in f32 where the twin's does not is a fault of the shader;
- the probe layout: the module of `compact_terrain_shader(32)` plus compute entries, the Globals uniform (binding 0) for the table, one block slot and one tile reference (groups 1 and 2) for the reads; the entries call the shader's own functions, never a copy (the frozen first form of the atlas read, `atlas_cells_e4`, is the reference of REND-079, not a function under test);
- cases: the weights over random inputs of every input's range, over inputs on a curve's `lo` and `hi`, and, for a table with no interval (every pair equal), every weight exactly 0; the drivers over all 256 codes of each channel at a texel's centre and over bilinear positions of a 9 x 9 block whose words the test draws;
- not tested here: `ground_detail` (it needs a pixel footprint; its function oracle is a later requirement), the endpoint views, any picture.
- the atlas read (STRM-090, `probe_atlas`): `atlas_cells` (the plane's bilinear read of a node's slot, each texel decoded to metres before the mix, and the blend of the fine read and the parent's block quadrant by the morph factor) and `tile_channels` over it agree with the f64 twin within 1e-5 of the full scales (deposit 451.6 m, fill 256 m, erosion depth 1,024 m), at every code, at cell centres and between them, at morph factors 0, 0.25, 0.5 and 1 (at 1 the twin is the quadrant's read, REND-079); `tile_drivers` and `tile_channels` take the fragment's one atlas read (REND-079); `tile_channels` is the read's fill and erosion depth capped at 64 m (GEN-126);
- the atlas bound's derivation, declared before the cases: the codes decode exactly in f32, the mix adds a few roundings (6e-8 relative each), and the cell position `uv n - 0.5` of a node of up to 48 cells is f32, exact to about 4e-6 cells, which with a neighbouring cell a full scale away is 4e-6 of the full scale;
- the probe's group 0 also binds the atlas texture (binding 7) and the tile references carry a slot word per record.

#### Scenario: The weights
- **WHEN** a compute entry calls `material_weights` over random inputs and the f64 twin is evaluated over the same f32 words
- **THEN** every weight differs by at most 1e-5 and the weights sum to 1 within 1e-5, or are all 0

#### Scenario: The driver decode
- **WHEN** a compute entry reads a 9 x 9 block of driver words at every code and at bilinear positions
- **THEN** the values are within 1e-6 of their full scale of `tile_drivers_at`, and the channel values of a bilinear mix of `decode_depth` (the mix is the test's own twin)
