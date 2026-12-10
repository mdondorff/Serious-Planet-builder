# SPIKE-160 results: rock and grass methods (S-GroundTex-3 E5, ground-textures O4)

Opened: 2026-12-09
Exit: S-GroundTex-3 E5 (mode P; the lead's order #230, 2026-12-09; D2's bars, owner with Carbon, 2026-12-09), then S-GroundTex-4 E3 (M2's cost ladder; the lead's orders #236 and #237, 2026-12-09 and 10)
Question: which of two texture methods for rock and grass meets D2's bars on the library's five CC0 sets, and at what cost: (M1) a cell-local projection with plain tiling inside large cells, or (M2) the same projection with an anti-tiling hex fetch?
Hypothesis: the projection (per-cell local frames: an up plane and four vertical planes, a narrow plane band) meets REND-081 everywhere on the planet in both methods, because each cell projects along its own local up; M1 fails REND-082 (it repeats inside its cells) at one sample a map; M2 passes REND-082 at three taps and fits REND-088's 24 samples for two materials.
Constraints: spike code on `spike/e5-methods` (never merged); the library's sets read through the manifest (ADR 0139), at 1K, RGBA8 with box mips made on the CPU in linear light (BC7 is the product's format, not this spike's); the bench (REND-073) and `ground_reqs` (SPIKE-159) for every bar; the material weights of today's table (`MaterialParams::EARTH` extended to five materials in the spike) until E2's point query and E3's GPU function exist; no perf window unless the lead gives one (REND-088's ms on E3's replacement path, D2); time box 2 rows (M1, M2), then park with the record.
Out of scope: height and cavity blends (O5; the maps stay in the library); cliffs, plants, snow cover dynamics; the production loader and BC7 packing; a GPU picture of the far field above 30 km.
Evaluation (quantitative): (set on 2026-12-09 before any run) D2's bars on each method's CPU twin with `ground_reqs`: REND-081 slopes 0-30 deg at most 1.25, 0-90 deg worst active plane at most 1.75 and weighted mean at most 1.50; REND-082 at most 0.15 near and aerial; REND-083 (a) 3-8 deg, (b) excursion at least 2 m at 4-40 m correlation, the island-size distribution reported (no islands under 1-2 m), (c) reported; REND-084 zone max at most 1.2 x the flanks, share within the flanks' +1 point, contrast at least 0.85; REND-085 for a set declared bedded: coherence at least 0.4, angle p95 at most 5 deg; REND-086 twin within 1e-9, WGSL within the compute-entry bound below; REND-087 at most 2 % (also the break-up fade, #229); REND-088 at most 24 texture samples on the worst path (static count), the ms reported if a window is given: each method's own cost against the frame with the material function off (the product shading plus the method), and beside it on top of E3's path if measurable (lead, 2026-12-09: E3's function costs +14.6 to +36.6 ms on, a rewrite follows next sprint).
Evaluation (visual): the sheet `look/e5-methods.png` for the owner's look on 2026-12-16: the bench's poses (pad at 1.8 m and 30 m, cone oblique, ridge crest, ramp at 300 m) at a 30-degree and a 10-degree sun, today's detail beside M1 and M2, the same crops on every column.
Falsifier: M2's REND-082 peak over 0.15 at either range (hex fetch does not stop repetition on these sets), or the projection's REND-081 over its bars at a cube corner (per-cell frames do not remove the corner stretch), or a compute-entry oracle that cannot hold the bound below.
Code location: branch `spike/e5-methods` (throwaway).
Finding: both methods' projection removes the stretch (REND-081 flat 1.00, the cube diagonal included) and the cube-edge seam (REND-086); M2's hex fetch stops repetition (REND-082 at most 0.020) with no canon finding, M1 does not (0.22-0.62; its 64 m cells visible at a low sun); E3's ladder took M2 from 8.33 to 3.39 ms (mean, five bench poses; the distance fade, the frame once per fragment, no integer division or indexed arrays and UDN-like axes paid most), and at the 13 baseline poses M2 costs 2.52 to 5.98 ms (median 3.17) against REND-088's 1.0 ms with every look bar no worse than E5 except REND-084's max-over-flanks (5 of 24 against 3) and the rock drift at +1.94 % (the normal maps' mean tilt removed at import); two shader bugs found and fixed on the way (the macro slope lost on one-plane slopes; the up plane's normal map turned against its uv).
Decision: promote (owner, 2026-12-10, D1 of S-GroundTex-4): M2 at E3's level 11 (BC7 off) and E1's spill-free function into O5; M1 stays dropped; REND-088's 1.0 ms is not met (2.52-5.98 ms) and stands as the measured cost the promotion carries.
Research-Review: ready (research-review agent, 2026-12-10, 816303353)

## Changes to the definitions after the first run (2026-12-09, spikes lane; the old text stays above)
- The validator's normal rule: the library's 1K NormalGL maps are not unit length (median length Rock030 0.87, Gravel026 0.96, Snow006 0.96, Grass004 0.68, Ground037 0.92; p1 0.35 to 0.79): the downsampling to 1K averaged the vectors. The rule "length within 0.9 to 1.1 at p99" refused all five sets. Revised: each texel is renormalised and the length distribution recorded (a Toksvig roughness hint, not used here); a map is refused only when it points down (over 1 % of texels with z < 0, or a median z under 0.5). Rock030 has 0.16 % of texels with z < 0 (min z -0.11), kept.
- E5-O3's continuity: the header's "no step over 1e-6 for a normal turned by 1e-6 rad" (a Lipschitz constant of 1) is stricter than the weight rule allows; measured: largest step 1.22e-5 for 1e-6 rad (Lipschitz 12.2) over 20,000 normals. The oracle reads continuity as a Lipschitz bound of 50.
- After the first metric runs (2026-12-09, spikes lane): (1) the cube-edge cross-fade of the header is built (it was not in the first twin; the seam statistic showed 95 to 99 % of pairs over 2/255 at the edge); (2) the shading takes the blended normal's length (the mips' averaging) and its direction separately, and the source maps' own lengths are kept at mip 0, so the diffuse mean holds over the footprints (the first runs drifted -11 % from the normal maps alone); (3) the planes are blended with the variance-preserving rule like the hex taps (a two-plane mix lost about 1/sqrt 2 of the contrast on 45-degree flanks); (4) the break-up octaves are 24 m and 6 m (from 6 m and 1.5 m: 33 islands under 1 m at near range; 12 m and 4 m: 1; 24 m and 6 m: none under 1 m, two under 2 m).
- After E5-O5's first run (sonnet-explorer, 2026-12-09, `raw/o5.txt`): (F1) the in-plane turn applies to the up plane only; a vertical plane keeps its v on the height (offsets only), since M2's turn mixed the f32 height (4,000 m is 2,800 periods: an f32 step of 0.25 texel) into u (33/255 on the RTX); the f32 height itself stays a limit of the spike (a per-node height anchor is the production form); (F2) the cell turns are eight steps of 45 degrees from a table of constants on the CPU and the GPU, no transcendental (WARP's sin and cos times M1's lever of up to 34 m gave 5.8/255); (F3) E5-O5's normal bound is 2e-2 a component, derived (sqrt 3 x 3/512 x 2: 8-bit filter weights over neighbour steps of 1.6 to 2.0 on these maps), in place of the 2e-3 proposed without a derivation.
- After the second sheet (2026-12-09 evening, spikes lane): (R) the texture normal is reoriented on the surface: the plane's axes projected on the surface's tangent plane (Gram-Schmidt), z along the surface normal; the header's "turned into the plane's frame" kept the plane's normal as the base, so the macro slope was lost wherever one plane is active (a 30-degree slope on the up plane shaded as flat ground; twin and WGSL alike); (F) the loader flattens each albedo's low frequencies: the luminance divided by its periodic blur (three box passes of radius n/16), the set's mean kept, the hue kept (`e5lib::flatten_low`, one CPU function for the twin and the GPU; off with `PLANET_SPIKE_E5_FLAT=0`); (C) the mean colour is the world's material table (today's, terrain.rs), the set a luminance ratio to its own mean (off with `PLANET_SPIKE_E5_COLOUR=set`): the sheet compares like for like. E5-O5 is to be rerun on this WGSL.
- E5-O1's missing map: the refusal is the read error naming the file (the manifest still names it); the oracle reads "names the file".

## The two methods (definitions, before the code)
Shared by both:
- **Library:** per material a set (rock Rock030, scree Gravel026, snow Snow006, grass Grass004, soil Ground037), its world size (texture period, a multiple of 15/32 m so the GPU's integer anchors hold the lattice exactly: rock 2.8125 m, scree 1.875 m, snow 2.8125 m, grass 1.40625 m, soil 1.875 m) and a bedded flag (rock only); maps Color (sRGB), NormalGL, Roughness; packed as albedo RGBA8 sRGB and normal-roughness RGBA8 (x, y, roughness, 1), box mips in linear light to 1 texel.
- **Loader and validator:** reads `manifest.txt`, refuses a set whose licence is not CC0 1.0, a file whose sha256 or size differs, a map missing; decodes the PNGs (8 or 16 bit); refuses a normal map whose decoded vectors (2c - 1) have a length outside 0.9 to 1.1 at p99 or a z below 0 at more than 0.1 % of texels; reports the albedo mean per set (the fade target).
- **Cells and frames:** a world-anchored lattice on the face plane's two world coordinates (planet-fixed metres, the two axes orthogonal to the face's own axis: exact on the GPU through per-node integer anchors, CON-11); a random turn and offset per cell from an integer hash of the face and the cell's integer coordinates; the projection is along the fragment's local up: the tangent offset `d` from the cell's lattice point (its plane components the lattice difference, `d . up = 0`) on the cell's frame (the face plane's first axis projected on the tangent plane and turned); planes: the up plane `(d . e, d . n)` and four vertical planes at 45-degree steps `(d . h_k, height)`; plane weights `max(0, |n . a_k| - (max_j |n . a_j| - 0.10))^2`, normalised (only planes within 0.10 of the best take part); a bedded set's vertical planes keep the texture's v axis on the world up (no turn), offsets only.
- **Cube edges:** the lattice is the face's; a point belongs to one face (`direction_to_face`), so the pattern is a function of the world point (REND-086), but the lattice changes across a face edge; within two periods of a face edge both faces' lattices are evaluated and cross-faded by the distance to the edge, which doubles the samples in that band (REND-088 reports the band's worst path beside the main one).
- **Sampling (the C7 CPU reference):** trilinear, LOD `log2(footprint / texel_size)` clamped to the chain, the same in the CPU twin and the WGSL; the shading normal is the texture normal turned into the plane's frame and blended by the weights (reoriented normal mapping), then mixed with the geometric normal by the method's strength.
- **Macro tint and roughness:** `albedo x (1 + 0.12 (moisture - 0.5) - 0.08 (insolation - 0.5) + 0.06 b(p))` and `roughness x (1 - 0.3 moisture)`, with `b(p)` two world-anchored value-noise octaves (64 m, 16 m); deposit raises the soil and scree weights (the material table's own inputs).
- **Break-up of the material boundary (#229):** two value-noise octaves (6 m, 1.5 m) shift the slope input by up to 0.08 of its cosine; each octave fades with the footprint between 0.06 and 0.25 of its cell (today's fade rule), so a distant pixel shows the smooth boundary; REND-087's series covers it.
- **Fade with distance:** each map's last mip is its mean, so the texture fades to the set's mean with the footprint; no octave fade beyond the mips.

M1 (projection): cells of 64 m; inside a cell the texture tiles with its period; across a cell border a 4 m cross-fade to the neighbour (two cells, at a corner four); worst path per material: 4 cells x 2 planes x 2 maps = 16 samples (corners), 4 in a cell's interior (1 cell x 2 planes x 2 maps).

M2 (hex fetch): hex cells of one texture period on a triangle lattice whose row spacing is 13/15 of the period (0.8667 for sqrt(3)/2, an integer in 1/32 m); three taps per fragment (the three hex cells around it) with the histogram-preserving blend of Mikkelsen 2022 (weights `w_i^4` normalised, contrast restored on the albedo's luminance around the set's mean); worst path per material: 3 taps x 2 planes x 2 maps = 12 samples; two materials 24.

## Oracles (before the code)
| # | Oracle | Tier |
|---|---|---|
| E5-O1 | the loader refuses a set with a changed byte, a licence other than CC0 1.0, a missing map, and a normal map with flipped z; it accepts the five library sets | A |
| E5-O2 | the CPU sampler at texel centres of mip 0 returns the texel exactly; at LOD 1 the box mean of the four texels; the last mip is the map's mean within 1/255 | A |
| E5-O3 | the plane weights sum to 1, are continuous in the normal (no step over 1e-6 for a normal turned by 1e-6 rad) and give one plane at a pure up or pure vertical normal | A |
| E5-O4 | the cell hash is a function of the cell's integer coordinates only: the same pattern from two tiles' anchors (REND-086) | A |
| E5-O5 | the WGSL sampling and blend through a compute entry against the CPU twin on the same texels, LOD and weights: within 2/255 of each channel (f32 trilinear, 8-bit texels); the bound is set here before the probe runs | B |
| E5-O6 | M1 tiled at its period and M2 at a period give REND-082 controls (M1 must show the period's peak; M2 must not) | A |

Status: closed 2026-12-10

## Results so far (CPU twins, `raw/e5-*.txt`, after (R) and (F); the sheet: `images/e5-sheet-draft-2.jpg`)
| Bar (D2) | M1 (64 m cells) | M2 (hex fetch) | Today (SPIKE-159) |
|---|---|---|---|
| REND-081 stretch, 0-30 deg (at most 1.25) | 1.00 to 1.155 at every place, the cube diagonal included: pass | the same projection: pass | 1.73 flat at the diagonal: fail |
| REND-081, 0-90 deg worst active plane (at most 1.75) / weighted mean (at most 1.50) | 1.574 / 1.448: pass | pass | 1.92: fail |
| REND-082 repetition, near / aerial (at most 0.15) | 0.22-0.47 / 0.33-0.62: fail (the flattening does not help: the period repeats inside a cell) | 0.009-0.020 / 0.008-0.009: pass | 0.06-0.10 / 0.045: pass |
| REND-083 (a) band 3-8 deg | 12.6 deg: the table's band, not the method's | the same | the same |
| REND-083 (b) excursion / correlation; islands under 1 m, under 2 m | break-up 24 m + 6 m: 14.3 m / 11.8 m; 0 and 2 of 4 islands (near range) | the same (the break-up is shared) | patch 0: a straight contour |
| REND-084 crests (36 cases: share, max, contrast) | share within the flanks in every case; max over 1.2 x the flanks in 7 of 36 and contrast under 0.85 in 4 (mostly at 45-degree flanks): fail (7 of 36: max over 1.2x the flanks) | the same picture: fail (7 of 36: max over 1.2x the flanks) | pass |
| REND-085 bedding | Rock030 is not bedded (coherence 0.07-0.49, angles random): no library set can show the bar | the same | none |
| REND-086 continuity (cube edges) | after the cross-fade: 0.2-3.0 % of pairs over 2/255 at the edge against 0.8-2.2 % inside: pass | 1.2-3.0 % against 0.8-2.5 %: pass | pass |
| REND-087 drift (at most 2 %), slope 30 deg, the lead's patch of 1 km (40 cells of the 24 m octave), 30,000 points (noise about 0.3 %) | rock +2.74 %: fail; grass +0.88 %, scree +0.40 %, soil +0.52 %, snow +0.05 %; rock and grass mixed -0.33 %: pass | rock +2.01 %: on the bar; grass +0.99 %, scree +0.84 %, soil +0.59 %, snow -0.05 %; mixed -0.42 %: pass | rock -6.6 % (64 m patch) |
| REND-088 (a) samples, worst path (at most 24) | 32 at a cell corner, 64 in the cube-edge band: fail | 24, 48 in the cube-edge band (about 1e-6 of the surface): pass outside the band | 0 samples, 72 hashes |
| REND-088 (b) ms (the method's share at most 1.0 ms; crusader, RTX, 1440p, the five 30-degree poses, `raw/cost-ms.txt`) | +4.3 to +8.7 over the function-off frame, +3.2 to +6.8 over today: fail | +6.0 to +12.4 over off, +4.8 to +11.0 over today: fail | today's share 1.1 to 1.9 ms |

## Findings that changed the methods (dated in the header)
- A candidate cause of M2's rock drift (+2.01 % at 1 km, REND-087): Rock030's normal map has a mean tilt of 3.8 deg (Ground037 1.16, Grass004 0.7, Gravel026 0.05, Snow006 0.23; measured on the maps). The cell turns spread the tilt over all directions; the clamped cosine of a low sun then takes more from the cells tilted towards it than it loses on the others, near the texels only (the far field averages the tilt out). Not measured as a cause; S-GroundTex-4's draft E3 tests the import fix.
- The reorientation (R) is most of REND-087: rock's drift at 30 deg fell from +15.3 % to +4.4 % (M1) and from +11.6 % to +3.5 % (M2), scree's from +5.0 % to +0.5 %; the slope-0 and slope-30 runs were identical before it (the tell). A weaker normal strength (0.5, 0.25, the shader's rule) now drifts more (rock +4 to +6 %): not a lever.
- The mixed rock/grass drift of -7 to -9 % was mostly the metric's: it renormalised the blended normal, the shader does not. Length-preserving, the mix drifted -3.6 % with the break-up and +0.7 to +1.1 % without on the 64 m patch; the gap was that patch's own mean of the 24 m octave (the break-up at 2 m: mean -0.0104 on 64 m, half its rms; -0.0002 on 1 km), not the fade (#232, `raw/e5-fade.txt`).
- M2's swirl is the set's, not the lattice's: Grass004's dark streaks (about one per period) repeat under any lattice. Without the cell turns (`PLANET_SPIKE_E5_TURN=0`, `_ROT=0`) they read as rows; cells of 2 or 4 periods (`PLANET_SPIKE_E5_CELLS`) as larger arcs or rows; the flattening (F) removes them (`target/review/e5/swirl-3.jpg`). REND-082's autocorrelation never saw it.
- The library's 1K normal maps are shortened (median length 0.68 to 0.96): the validator renormalises nothing now and refuses only a map that points down.
- The cube-edge seam: without the cross-fade 95 to 99 % of the pairs at the edge jump over 2/255; with it the edge is at the interior floor.
- The drift is the normal maps', not the albedo's (albedo alone: at most 1.8 %). Normalised shading drifts -1 to -11 % (far brighter than near: the mips' averaged normals renormalised flat); length-preserving shading with the source lengths drifts +2 to +15 % (near brighter: the cosine's clamp at a 30-degree sun gives the tilted texels more than their linear mean). No linear prefilter keeps a clamped cosine's mean; the remaining levers are a weaker normal strength or a footprint fade of the normal (not run).
- The break-up's fade and Jensen's gap (#232, sonnet-explorer, 2026-12-09): a mean-keeping fade (the faded variance returned as the weights' expectation, a three-point Gauss-Hermite rule) changes the mixed drift by at most 0.04 points on either patch (64 m: -3.70 against -3.66 % for M1, -4.01 both for M2; 1 km: equal): the weight curve is near linear over the noise's range, so the shader keeps its fade to zero (`raw/e5-fade.txt`, `ground_reqs e5-fade`).
- A two-plane mix lost about 1/sqrt 2 of the contrast on 45-degree flanks; the planes now blend with the variance-preserving rule.

## What the first sheet shows (`images/e5-sheet-draft-1.jpg`; RTX, the bench, rock lowered to 18-28 deg of slope in all three columns so the bench shows rock at all)
- M1's 64 m cells read as a grid of squares on the cone at a low sun and as stripes of the tiled period on the pad at 30 m: the repetition REND-082 measures, plainly visible.
- M2 has no grid, but at 30 m a swirl of rotated cells: Grass004 has large dark streaks, and the random turn per hex cell (1.4 m) shows the cells as arcs; REND-082's autocorrelation does not see it (each cell's content differs, only its outline repeats). Candidates: no in-plane turn for streaky sets, cells of two periods, Mikkelsen's luminance-weighted blend.
- Rock030 is a dark set (mean albedo 0.08): the cone reads near black against today's climate rock; the library has no other rock.
- The colours differ from today's column because the methods take the sets' albedo where today takes the climate's (the bench's climate is dry: sand); the sheet is not a like-for-like colour comparison.

## The cost split (REND-088 (b); crusader, order #233, RTX window 19:21-20:55, `raw/cost-split.txt`; `PLANET_SPIKE_E5_SPLIT` masks)
Each mask is read against its own run's compiled-out frame; mean over the five 30-degree poses, ms over that frame; a saving is against mask 0 with the other parts on (the parts overlap: single savings do not add up to mask 63's).

| Part removed (mask) | M1 saving | M2 saving |
|---|---|---|
| the method (0) | 6.18 ms in all | 7.86 ms in all |
| the second set (4) | 2.15 | 2.29 |
| the normal map: its fetch and the reorientation (16) | 1.64 | 2.09 |
| all taps but one (1) | 1.78 (M1's own cell) | 0.03 (see below) |
| the break-up and the macro noise (8) | 0.25 | 0.23 |
| the vertical planes (2) | 0.15 | -0.01 |
| the sets' means as constants (32) | -0.12 | -0.42 |
| all six (63): what is left | 1.67 | 2.27 |

- M2's taps: the strongest tap differs from pixel to pixel inside a warp, so a warp still runs all three taps; mask 1 does not remove the taps' cost, it only moves it. The hex fetch's own cost is not measured (it needs a tap count uniform over a warp).
- The macro tint and the break-up cost 0.2-0.3 ms; the planes about nothing at these poses (my reading, not measured: one plane is active almost everywhere, so the warps skip the others).
- What is left with all six off (1.67 and 2.27 ms) is the projection itself per set and per tap: the position from the anchors, the cube-edge test, the five plane normals and weights, the cell frames, the tangent offsets and the hashes; for M2 three times (the taps still run).
- Mask 0 here is 1-5 % (M1) and 10-34 % (M2, the cone most) below #231's run on the same code; not explained (the split commit is bit-identical by the pixels). The split is read within this window only.

### The cheapest change towards 1.0 ms per method (from the split; none measured as a whole)
- S-GroundTex-4's draft E3 takes "the projection once per fragment for both sets" from this split (the lead, 2026-12-09).
- Neither method reaches 1.0 ms by removing measured parts: all six off still leaves 1.67 (M1) and 2.27 ms (M2).
- M1: one set per pixel (a dithered pick of the two strongest by their weights, -2.15) plus the own cell only outside the 4 m fade (-1.78 where the fade is not), then the projection's fixed part (about 1.7 ms) remains; 1.0 ms needs that part computed once per fragment for both sets (the lattice, frames and plane weights depend on the position and normal only, not the set) and is not measured.
- M2: one set per pixel (-2.29) and the normal map's reorientation simplified (part of -2.09); the three taps' projection (most of the 2.27 ms left) needs a warp-uniform tap rule or a shared frame per hex vertex; not measured. M2 is further from 1.0 ms than M1.

## The final sheet (crusader, `images/e5-final-sun30.jpg`, `e5-final-sun10.jpg`, index and readings beside them) and its look-review (`images/e5-final-look-review.md`)
- M1: four canon findings, all "grids must be invisible": the 64 m cells as squares at a 10-degree sun (ramp 300 m, pad 30 m; faint at 30 degrees) and tiling stripes at the pad eye. Probable mechanism: the cell's turn rotates each normal map's mean tilt (measured on the maps: Rock030 3.8 deg, Ground037 1.16 deg, Grass004 0.7 deg), about 12 % of shading at a 10-degree sun between cells. Fix at the source: remove the mean tilt at import; not built in E5 (the lead, 2026-12-09: M1 also fails REND-082 and is out of S-GroundTex-4, so the fix cannot rescue it now; S-GroundTex-4's draft E3 tests the import fix).
- M2: no canon finding.
- Both methods draw the cone darker than today (Rock030's short normals).
- The 64 m patch of the first drift runs showed a local offset (-3.6 % for the mix), not a drift: a look question for the sheet (the lead, 2026-12-09).

## What the second sheet shows (`images/e5-sheet-draft-2.jpg`; RTX, the same bench and poses, after (R), (F) and (C))
- Colours like for like: the methods take today's material colours, the sets give the detail.
- M2: no swirl, no grid; the pad reads as fine uniform detail (the bench's climate is uniform, so the macro tint has nothing to show).
- M1: the 64 m cells read as squares in the low-sun foreground and as a faint grid at 30 m: REND-082's fail, visible.
- The cone is darker in both methods than today's: Rock030's short normals (median length 0.87, p99 deviation 0.51) darken the length-preserving shading at every footprint; open below.
- Cube edge: no seam at this pose.

## Open list (closed 2026-12-09)
1. Done 2026-12-09: M2's swirl (the flattening, above) and the second sheet.
2. Done: the normal strength (not a lever). Rock's drift is recorded as measured at the 1 km patch (the lead, 2026-12-09; no `e5_cell` change). Done (#232, sonnet-explorer): the break-up fade is not a lever; the mixed drift was the 64 m patch's own mean (a metric correction).
3. Done: E5-O5 (sonnet-explorer, `spike/e5-oracle` 19d1ef8c2, `raw/o5.txt` there) passes on c25c17967 (after (R), (F), (C)): 0 judged cases over the bound on both adapters; judged maxima (albedo /255, normal):

   | adapter | low | flat | edge |
   |---|---|---|---|
   | WARP | 0.67, 5.8e-3 | 0.77, 5.0e-3 | 0.58, 6.6e-3 |
   | RTX | 1.49, 6.2e-3 | 0.80, 6.1e-3 | 1.18, 5.1e-3 |

   The limit pass is printed, not judged (worst M2 Ground037 18.1 /255 on WARP, M1 Ground037 18.6 on the RTX). The flattening shows on both sides (Gravel026's largest texel step 0.896 -> 0.887).
4. Done: REND-088 (b) (crusader, #231) and its split (#233), above.
5. Done: the proposed decision in the header; the lead and the owner decide after the owner's look.

## S-GroundTex-4 E3: M2's cost ladder (order #236, 2026-12-09; the bounds and oracles set before the code)
Switch: `PLANET_SPIKE_E5_LADDER=<n>` (cumulative levels, 0 = c2bbdb059's M2), so one binary measures every level in one window. M2 only.

| Level | Change | Kind | Bound | Oracle |
|---|---|---|---|---|
| F0 | the up plane's normal map turned with its uv (the in-plane turn rotated the uv by -r and the tangent axes by +r: found 2026-12-09) | fix, twin and WGSL | the twin's REND-081 to 086 within SPIKE-160's noise | E5-O5 on both adapters with the fixed twin |
| T0 | each normal map's mean tilt removed at import (the mean x and y subtracted before the mips; twin and loader one CPU function) | fix | REND-087 rock drift at the 1 km patch, 30,000 points, reported against M2's +2.01 % | E5-O5; `ground_reqs e5-drift` |
| 1 | the projection and frame once per fragment for both sets: the face position, the frame, the plane weights and gain, the reoriented tangent bases and the projection of the tap offset computed once; per tap only the hash, two madds per axis and the reads | refactor | the bench picture at most 2/255 a channel from the level below, at most 0.1 % of pixels over 1/255 | E5-O5 (its `e5_sample` runs the per-fragment path for one set); the bench diff |
| 2 | no indexed local arrays, no `e5_fdiv` | refactor | as 1 | as 1 |
| 3 | one `e5_sample_on` in the cube-edge band | change in the band | REND-086 no worse than SPIKE-160 | `ground_reqs e5-seam`; E5-O5 edge pass |
| 4 | a warp-coherent distance fade (beyond a footprint the method returns the set's mean and the geometric normal, faded over a band, decided per fragment from the footprint, which is smooth over a warp) | change in the far field | REND-087 at 1 km no worse than SPIKE-160 + 0.3 % | `ground_reqs e5-drift`; the bench sheet |
| 5 | the sets' means as constants (from the CPU, the top mip) | refactor | as 1 | as 1 |
| 6 | an up-plane fast path (only the up plane's reads where the vertical planes' weights are all zero), then biplanar if needed | refactor, then change | fast path: as 1; biplanar: REND-081 bars | as 1; `ground_reqs e5-stretch` |
| 7 | BC7 albedo and BC5 normal sets | change | E5-O5 against the twin on the decoded texels; REND-082 and 087 no worse than SPIKE-160 + 0.3 % | E5-O5; `ground_reqs` |
| 8 | per-pixel tap or weight pruning | change | REND-082 at most 0.15, REND-087 as 4 | `ground_reqs` |

Gate (E3): M2's share over the function-off frame at most 1.0 ms at the 13 baseline poses (median, RTX, REND-088); `ground_reqs` REND-081 to 086 no worse than SPIKE-160; a before/after sheet. Each level is measured at the five 30-degree poses; the 13 poses at the end. Park: 2 lane-days (to 2026-12-11 night), then a record.

### E3 results (2026-12-09 and 10, spikes lane; code and the raw files other than `raw/e3-cost.txt` on `spike/e5-methods` f1c21f5bc)
- F0 (a bug in E5's M1 and M2, twin and WGSL alike, so E5-O5 could not see it): on the up plane the uv turned by -r and the normal map's tangent axes by +r, so in 6 of the 8 in-plane turns (r = 1, 2, 3, 5, 6, 7) the normal map was turned against its albedo (at r = 2 and 6 by 180 degrees: the bumps lit from the wrong side). Every non-bedded set was affected (grass, scree, soil and sand, snow); Rock030 is bedded (no turn) and was not. The owner's E5 sheet (`images/e5-final-*`, `e5-sheet-draft-2.jpg`) carried it: the look verdict stands, the up-plane bumps of those sets were mis-lit on it (the lead, 2026-12-09). A fresh M2 sheet follows at E3's end. Fixed in both; E5-O5 passes (`raw/o5-f0t0.txt`).
- T0: the mean tilt removed at import; M2's rock drift at 1 km, 30,000 points: +2.01 % -> +1.82 % (`raw/e3-drift-f0-tiltkept.txt`, `raw/e3-drift-t0.txt`); F0 alone leaves it at +2.01 %.

| Level | Oracle result | ms (M2 over the off frame; pad-eye, pad-30m, cone-oblique, ridge-crest, ramp-300m at 30 degrees; `target/e3-ladder/L<n>.json`) |
|---|---|---|
| 0 | - | 6.41, 10.42, 8.28, 5.59, 10.94; mean 8.33 (00:18, #237) |
| 1 | bench within 1/255 at 16 poses; E5-O5 passes (`raw/o5-l1.txt`) | 5.64, 8.87, 6.79, 5.18, 9.28; mean 7.16 (00:25) |
| 2 | bench bit-identical to 1; E5-O5 passes (`raw/o5-l2.txt`) | 4.81, 8.02, 6.27, 4.54, 8.33; mean 6.39 (04:31) |
| 3 | bench bit-identical to 1 | 5.81, 8.91, 6.88, 5.34, 9.35; mean 7.26 (04:36): a regression, dropped (the lead, 2026-12-10); levels 4 to 6 restacked on 2 |
| 4 | bench: the far field moves, at most 11/255 on 43 pixels at a material silhouette; REND-087 identical to T0's at 1 km (`raw/e3-drift-l4.txt`) | on 2: 4.60, 6.85, 3.27, 3.30, 5.35; mean 4.67 (06:01) |
| 5 | bench within 1/255 of 4 | 4.99, 7.35, 3.45, 3.40, 5.76; mean 4.99 (06:04): a regression of 0.32, dropped (the lead, 2026-12-10) (a run-time `switch` on the set for the constants costs more than the last-mip read; the split's mask 32 showed the same) |
| 6 | bench bit-identical to 5; E5-O5 passes at 6 (`raw/o5-l6.txt`) | on 5: 5.03, 7.32, 3.72, 3.49, 6.22; mean 5.15 (06:10): no gain (one plane is active almost everywhere at these poses, so the skipped loop was already cheap); dropped |
| 7 (BC7, on 4) | E5-O5 passes against the twin on the BC7-decoded texels (`raw/o5-l7.txt`); REND-087 misses (rock -2.40 %, the mix -2.35 % at 1 km, `raw/e3-drift-l7.txt`): an artifact of the spike's own mode-6 encoder (four channels on one line change the normals' lengths at middle mips; near frames lose relief); the product form (BC5 normals plus a separate roughness, or a full BC7 encoder) is O5's (the lead, 2026-12-10) | 4.32, 6.76, 3.14, 3.21, 5.54; mean 4.60: texture bandwidth is not the limit |
| 8 (two warp-uniform taps, continuous weights) | E5-O5 passes (`raw/o5-l8.txt`); REND-082 near 0.009-0.018 (accepted); the aerial peaks are degenerate: the fields are flat (std under 1/255, `raw/e3-repeat-l*.txt`) | BC7 on: 4.35; off: 4.42 |
| 9 (the two-stage fade: taps -> 1 tap over lod 4-6, -> the far value over 6.5-8; owner, 2026-12-10) | E5-O5 passes (`raw/o5-l9.txt`); bench at most 8/255 from 8 (0.53 % of pixels over 1/255) | BC7 off: 4.01, 5.96, 3.06, 2.90, 4.47; mean 4.08 |
| 10 (UDN-like axes: projected, not normalised; owner) | E5-O5 passes (`raw/o5-l10.txt`, the twin's UDN for M2 only); bench bit-identical to 9 at these gentle poses | BC7 off: 3.42, 4.87, 2.55, 2.42, 3.68; mean 3.39 |
| 11 (the smooth second-set threshold, 0.06 -> 0.03; owner) | bench at most 7/255 from 10 (0.24 % over 1/255) | BC7 off: mean 3.46; on: 3.30, 4.84, 2.62, 2.33, 3.66, mean 3.35 |
- Unannounced runs (a fault, 2026-12-10): after the 04:41 CLOSED the ladder script's bash survived the stop and timed levels 4 and 5 at 04:43-04:48 (means 4.79 and 5.08, close to the window's) and tried level 6 twice inside crusader's window (refused at the gate); not used here.
- Where the ladder stands: the best is level 4, 4.67 ms mean (3.27 to 6.85 ms per pose) against REND-088's 1.0 ms; the measured savings: the frame once per fragment 1.17, no integer division or indexed arrays 0.77, the distance fade 1.72; the one-call-site loop (+0.87), the constant means (+0.32) and the up-plane fast path (0) did not help.

### The 13 baseline poses (level 11, BC7 off; `raw/e3-cost.txt`)
| Pose | today's share | M2 over the off frame | M2 over today |
|---|---|---|---|
| alpine-300m-midday | 1.95 | 3.75 | 1.80 |
| alpine-300m-sunset | 2.00 | 3.66 | 1.66 |
| alpine-30m-midday | 2.93 | 5.98 | 3.02 |
| hills-300m-midday | 1.40 | 3.17 | 1.78 |
| hills-300m-sunset | 1.52 | 3.14 | 1.58 |
| hills-30m-midday | 1.31 | 3.58 | 2.31 |
| piedmont-300m-midday | 1.44 | 2.84 | 1.40 |
| piedmont-300m-sunset | 1.45 | 2.72 | 1.28 |
| piedmont-30m-midday | 1.69 | 3.46 | 1.77 |
| coast-300m-midday | 1.39 | 2.73 | 1.38 |
| coast-300m-sunset | 1.25 | 2.52 | 1.29 |
| coast-30m-midday | 1.25 | 2.77 | 1.56 |
| coast-300m-west | 2.00 | 4.00 | 1.97 |

- REND-088: M2's share 2.52 to 5.98 ms (median 3.17) against 1.0 ms: fail at every pose. The ladder took the five bench poses from 8.33 to 3.39 ms (-59 %); what paid: the distance fade (-1.72), the frame once per fragment (-1.17), no integer division or indexed arrays (-0.77), the UDN axes (-0.69), the two-stage fade (-0.34), two taps (-0.25 with BC7); what did not: one call site (+0.87), constant means (+0.32), the up-plane fast path (0), BC7 (-0.07), the second-set threshold (0).

### The fresh M2 sheet (E3's end; `images/e3-final-sun30.jpg`, `e3-final-sun10.jpg`, `e3-final-index.md`; full sheets in `lanes/digest/sprints/S-GroundTex-4/e3-final/`)
- Drawn by `cargo xtask look-compare --scene material-bench --poses spikes/e5-methods/results/poses-e5.toml --size 2560x1440 --adapter hardware --run e3-final`, three variants: today; M2 as E5 left it with F0 and T0 (`PLANET_SPIKE_E5_LADDER=0`); M2 at level 11, BC7 off.
- My reading, not measured: level 11 reads as E5's M2 at every pose and both suns (the two diff panels against today nearly match); no grid, no swirl, no cell outlines; the far field of the pad and the ramp a touch flatter (the fades); the bumps on the up plane now lit from the sun's side (F0).

### The twin's bars at level 11 (BC7 off; `raw/e3-l11-*.txt`) against SPIKE-160
| Bar | Level 11 | SPIKE-160 (M2) | Result |
|---|---|---|---|
| REND-081 stretch | flat 1.00, worst plane 1.56, weighted mean 1.45 at every place | the same | pass, no worse |
| REND-082 repetition near | 0.009-0.018 | 0.009-0.020 | pass (the aerial fields are flat, std 0: the peaks are degenerate) |
| REND-083 edge | 14.3 m excursion, 11.8 m correlation; 0 islands under 1 m | the same (the break-up unchanged) | no worse |
| REND-084 crests (24 cases) | share over the flanks in 1; max over 1.2 x the flanks in 5; contrast under 0.85 in 0 | 1, 3, 0 | worse: the max count up from 3 to 5 |
| REND-086 seam | rock 0.8 % at the edge vs 0.8 % inside; grass 2.8 vs 3.5 % | 1.2 vs 0.8; 2.5 vs 3.0 | pass |
| REND-087 drift, 1 km, 30,000 points | rock +1.94 %, grass +1.01 %, scree +0.63 %, soil +0.63 %, snow +0.03 %; mixed -0.45 % | rock +2.01 %; mixed -0.42 % | pass (rock under 2 % with T0) |

- Verdict: no worse, except REND-084 max-over-flanks (5 of 24 against 3).
- Accepted for promotion (lead, 2026-12-10): REND-084 already failed in SPIKE-160 (7 of 36 for both methods); the rise from 3 to 5 of 24 is carried into S-GroundTex-5, where E4's gate rechecks REND-081 to 086.
