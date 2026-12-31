//! Executes a `TerrainPlan` (CON-03): one indexed draw per planned node, camera-relative f32 positions, reversed-Z
//! `Depth32Float` with an infinite far plane (ADR 0002). The renderer makes no decisions: nodes, matrices, morph
//! intervals and colours all come from the plan. Shaders see only tile-local and camera-relative quantities (CON-11).

use crate::compact::{compact_terrain_shader, CompactGpu, REF_BYTES};
use crate::lit::LitPath;
use crate::water_gpu::{CompactLayouts, WaterGpu};
use crate::{read_rgba8, ExecError, GpuContext, RgbaFrame};
use planet_frame::draw::{buffer_of, build_draw_list_grouped, DRAW_RECORD_BYTES};
use planet_frame::{TerrainPlan, TerrainView};

// The depth complexity counter of the terrain pass (REND-089's oracle; measurement only, never on a product frame).
#[path = "overdraw.rs"]
pub mod overdraw;
pub use overdraw::DepthComplexity;
use planet_generators::compact::CompactTile;
use planet_generators::mesh::grid_indices;
use planet_streaming::{PoolConfig, PoolKind, SlotPools, SlotRef, Tier};
use std::collections::HashMap;

/// Grid line spacings of the relief view (metres): 1 cm to 1,000 km, one decade apart.
pub const GRID_SPACINGS_M: [f64; 9] = [0.01, 0.1, 1.0, 10.0, 100.0, 1.0e3, 1.0e4, 1.0e5, 1.0e6];

/// Bytes of one node record (origin, colour, morph interval, one grid phase per decade, up, the surface material's break-up anchor) in the storage buffer
/// the shader indexes with the instance index.
pub(crate) const NODE_BYTES: u64 = 48 + 16 * GRID_SPACINGS_M.len() as u64 + 16 + 16;
const _: () = assert!(NODE_BYTES == planet_frame::draw::NODE_RECORD_BYTES, "the frame crate counts the same record size");

/// The relief grid's anchors for a tile origin (planet-fixed, f64): for each decade the fractional part of
/// `origin / spacing`, per axis, in cells. The shader adds `local / spacing` to it, so the line coordinate stays a small
/// number (a tile-local offset in cells plus a fraction) at every decade: adding a planet-radius-sized or even a
/// 1,000 km phase in metres would round to centimetres in f32 and turn the coarse decades into wide plateau bands. Two
/// tiles agree on where a grid line is (CON-11: fractions, never planet-radius values).
pub fn grid_phases(origin: [f64; 3]) -> [[f32; 3]; 9] {
    GRID_SPACINGS_M.map(|s| {
        origin.map(|v| {
            // The f32 rounding of a fraction just under 1 can reach 1.0 (the same line, but a phase is a fraction in [0, 1)).
            let f = (v / s).rem_euclid(1.0) as f32;
            if f >= 1.0 {
                0.0
            } else {
                f
            }
        })
    })
}

/// A measurement build of the terrain shader (REND-044): what the lit pipelines with the atmosphere leave out, to time the pass without it.
/// `Product` is the product source byte for byte and is the default; the others exist only for `shadow-cost` and are never used by a viewer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MeasureVariant {
    #[default]
    Product,
    /// The ground detail is the neutral value (no weights, no derivative, no specular).
    NoMaterial,
}

/// The lit terrain shader with `variant` applied: `ground_detail` is replaced by a function returning the neutral detail (the original is
/// kept under another name, unused). `Product` returns `source` unchanged.
pub(crate) fn measure_source(source: String, variant: MeasureVariant) -> String {
    match variant {
        MeasureVariant::Product => return source,
        MeasureVariant::NoMaterial => {}
    }
    let mut out = source;
    out = out.replace("fn ground_detail(node_index: u32,", "fn ground_detail_full(node_index: u32,");
    out.push_str(
        "
fn ground_detail(node_index: u32, local: vec3<f32>, normal: vec3<f32>, up: vec3<f32>, t: f32, p: f32, h: f32, drv: vec3<f32>, chn: vec2<f32>) -> GroundDetail {
    var out: GroundDetail;
    out.mul = vec3<f32>(1.0);
    out.normal = normal;
    out.rough = -1.0;
    out.tone = vec3<f32>(0.0);
    return out;
}
",
    );
    out
}

/// REND-091 (TEST-232): the two lit sources of the material pipelines with the ground pack bound (the lit pass and the lit pass with the
/// atmosphere), and the two product sources, by name: for the validation oracle and the off path's static check.
pub fn ground_sets_sources(cells: u32) -> Vec<(&'static str, String, bool)> {
    let lit = compact_terrain_shader(cells);
    let atmo = format!("{}{}", compact_terrain_shader(cells), crate::atmosphere::terrain_atmosphere_source());
    vec![
        ("terrain-lit-ground-sets", ground_sets_source(lit.clone()), true),
        ("terrain-lit-atmosphere-ground-sets", ground_sets_source(atmo.clone()), true),
        ("terrain-lit", lit, false),
        ("terrain-lit-atmosphere", atmo, false),
    ]
}

/// REND-091: the lit source of a material pipeline with the ground pack bound: `m2.wgsl` appended, `material_lit` returning REND-091's composite in
/// place of REND-080's multiplier, and today's ground detail replaced by the neutral one in the lit views with the function on (a debug view, or the
/// function off, keeps it). Only these pipelines hold the code; the product pipelines' sources have none of it (TEST-232).
pub fn ground_sets_source(source: String) -> String {
    let ret = "    return MaterialLit(gd.mul * ms.acc.xyz / base, ms.acc.w, gd.normal, 1.0);\n";
    assert_eq!(source.matches(ret).count(), 1, "material_lit's REND-080 return");
    let mut out = source.replace(
        ret,
        "    // REND-091 (S-GroundTex-6 E2/E3): height-blended sets over the function's mean; `mul` carries the albedo ratio without diffuse darkening\n    // (ambient and albedo view take `mul`), and `diffuse` carries `gs.diffuse / max(gs.gnorm, 1e-3)` for direct sunlight.\n    let gs = ground_sets(in.node_index, in.local, normalize(tn), up, in.height - g.extra.x, m2_foot(in.local), ms.acc, ms.l0, ms.l1);\n    let gcs = clamp(dot(normalize(gs.normal), up), 0.0, 1.0);\n    let gbase = max(albedo_of(g.albedo, climate.x, climate.y, gcs, in.height - g.extra.x, shore_ramp_at(g.extra.z, camera_distance(nodes[in.node_index].origin_rel, in.local))), vec3<f32>(0.01));\n    return MaterialLit(gs.albedo / gbase, gs.rough, gs.normal, gs.diffuse / max(gs.gnorm, 1e-3));\n",
    );
    assert_eq!(out.matches("fn ground_detail(node_index: u32,").count(), 1, "today's ground detail");
    out = out.replace("fn ground_detail(node_index: u32,", "fn ground_detail_full(node_index: u32,");
    out.push_str(
        "
// REND-091: today's ground detail is not drawn in the lit views with the function on and the pack bound (the neutral detail; the specular takes M2's
// roughness and normal); a debug view, or the function off, keeps today's detail (both branch on uniforms).
fn ground_detail(node_index: u32, local: vec3<f32>, normal: vec3<f32>, up: vec3<f32>, t: f32, p: f32, h: f32, drv: vec3<f32>, chn: vec2<f32>) -> GroundDetail {
    if (g.mode.x > 1u || mtab.flags.x == 0u) {
        return ground_detail_full(node_index, local, normal, up, t, p, h, drv, chn);
    }
    var out: GroundDetail;
    out.mul = vec3<f32>(1.0);
    out.normal = normal;
    out.rough = 1.0;
    out.tone = vec3<f32>(0.0);
    out.w = vec4<f32>(0.0);
    out.w2 = vec2<f32>(0.0);
    out.foot = m2_foot(local);
    return out;
}
// The fragment's footprint in metres: the largest screen derivative of its local position (E5's `foot`).
fn m2_foot(local: vec3<f32>) -> f32 {
    return max(abs(fwidth(local.x)), max(abs(fwidth(local.y)), abs(fwidth(local.z))));
}
",
    );
    out.push_str(include_str!("m2.wgsl"));
    out
}

/// REND-091: the plan's material table with the per-slot `(f0, metallic, layer)` and the per-set constants of the bound pack (`put_sets`) and the
/// pack's size in `flags.y`: each slot's set name (LOOK-016, the plan part's `pbr`) resolved against the pack's sets; a name the pack lacks is refused.
pub fn ground_sets_table(
    part: &planet_frame::surface_material::SurfaceMaterialPart,
    pack: &(u32, Vec<crate::groundpack::PackSet>),
) -> Result<Vec<u8>, String> {
    use planet_frame::surface_material::{put_sets, SetConstants};
    let (size, sets) = pack;
    let slots = part
        .pbr
        .iter()
        .map(|(name, f0, metallic)| {
            let layer = match name {
                None => None,
                Some(n) => Some(sets.iter().position(|s| &s.name == n).ok_or_else(|| {
                    format!(
                        "the surface material names the texture set {n:?}, which the bound ground pack lacks (its sets: {})",
                        sets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ")
                    )
                })?),
            };
            Ok((*f0, *metallic, layer))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let consts: Vec<SetConstants> = sets
        .iter()
        .map(|s| SetConstants {
            mean_luminance: s.mean_luminance as f32,
            mean_roughness: s.mean_roughness as f32,
            period_u: s.period_u,
            bedded: s.bedded,
            mean_height: s.mean_height as f32,
            far_g: s.far_g as f32,
        })
        .collect();
    let mut table = part.table.clone();
    put_sets(&mut table, &slots, &consts)?;
    table[20..24].copy_from_slice(&size.to_le_bytes());
    Ok(table)
}

/// The product shader up to the vertex stage: the globals, the node record, the vertex output and the declarations the stages share.
/// The vertex stage itself is the compact tile's (`compact_terrain_shader`, REND-016) or the reference renderer's.
pub(crate) const SHADER_HEAD: &str = concat!(
    r#"
struct Globals {
    view_proj: mat4x4<f32>,
    range: vec4<f32>,
    mode: vec4<u32>,
    // Lit path only: x = the water level W in metres (ADR 0041); y = the debug overlay (VIEW-014: 0 none, 1 tiles, 2 mesh); z = the growth of
    // the shore ramp with the distance from the camera (REND-030, the plan's `shore_ramp_per_m`); w is reserved.
    extra: vec4<f32>,
    // Lit path only: the albedo table of the look (ADR 0039 point 3): eight colours with a threshold in the fourth lane, then
    // (snow_c_full, snow_c_none, snow_cos_none, snow_cos_full) and (beach_height, beach_fade, shore_blend, 0).
    albedo: array<vec4<f32>, 10>,
    // Lit path only: x = the strength of the ground detail (LOOK-009; 0 off), y = the base reflectance f0 of the specular term (LOOK-010); then the response curves of the ground materials (LOOK-008): per
    // material five vec4s of two (lo, hi) pairs each, one pair per input.
    detail: vec4<f32>,
    materials: array<vec4<f32>, 30>,
    // The specular term of the ground (LOOK-010): the roughness of the first four materials, of scree and wet ground (and two zeros), then two roughness modifiers (input, lo, hi, factor).
    gloss: array<vec4<f32>, 4>,
    // The coefficients of the detail octaves per material (LOOK-013): per octave (16 m, 2 m, 25 cm, 3 cm, then 64 m and 8 m, REND-057) the albedo of rock, sand, - and soil, the colour of grass, and the tilts of
    // rock, sand, grass and soil, and the albedo and tilt of scree and of wet ground (scree albedo, wet albedo, scree tilt, wet tilt); then, after the six octaves, the depth of the rock's cracks in x (index 24).
    coef: array<vec4<f32>, 25>,
    // The edit preview (REND-033), read only for a previewed node and only when extra.w (the count in the low 6 bits, at most 32, and 64 times the number of stamps of the delta above them) is above 0: per stamp two
    // entries, (anchor relative to the camera, reach in metres) and (amount in metres, kind 1 hill / 2 crater / 3 plateau, sign, bound).
    preview: array<vec4<f32>, 64>,
    // The region overlay (VIEW-030), read only when extra.y is 3: the count in the first entry's x, then per polygon 37 entries: five of
    // header (anchor relative to the camera and the point count; e1 and the red of the tint; e2 and the green; the unit up and the blue;
    // the square of the reach and the band), then 32 of points, two per entry (x, y metres in the anchor's tangent plane).
    regions: array<vec4<f32>, 297>,
};
struct Node {
    origin_rel: vec4<f32>,
    color: vec4<f32>,
    // x, y: vertex distances between which a vertex morphs to the parent grid; z: 1 for a previewed node (REND-033), else 0 (the shore ramp
    // follows the fragment's distance, REND-030, and is in the globals); w: the tile's level of detail (the wireframe overlay's colour, VIEW-014; the plan's node-level
    // `morph` is a diagnostic of the CPU selection and is not read by the shader).
    morph: vec4<f32>,
    // Per grid decade (1 cm .. 1,000 km) the fractional part of (planet-fixed tile origin / spacing), xyz, taken in f64 on
    // the CPU: they anchor the relief grid to the world instead of to this tile, so neighbouring tiles and LOD splits draw
    // the same lines, and keep the line coordinates small.
    // The fourth lanes of the first six phases carry the ground detail anchor (LOOK-009), so the record does not grow: lanes 0 to 2 the integer
    // cell of the tile origin at 1/32 m (floor of origin * 32, from f64 on the CPU) as bits of an i32, lanes 3 to 5 the fraction of origin * 32 in cells. The
    // noise octaves are anchored to the world by it; the cell is an exact integer used only for shifts and hashing, no planet-radius float is formed (CON-11).
    phase: array<vec4<f32>, 9>,
    // The unit up vector of the tile origin (planet-fixed axes) and the inverse of the origin's distance from the planet centre:
    // up at a point `local` metres from the origin is normalize(xyz + local * w), formed from tile-local numbers only (CON-11).
    up: vec4<f32>,
    // The surface material's break-up anchor (REND-080, GEN-222): xyz the fraction of `32 R d0` in cells (its integer cells, as i32 bits, are the fourth lanes of
    // phase[6..8]), w `rho = R / |origin|`; decided in f64 on the CPU from the plan's body radius, zeros without the plan's material part.
    mat: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;
// One record per planned node, read with the draw's instance index (`first_instance` = the node's index in the plan, REND-015).
@group(0) @binding(1) var<storage, read> nodes: array<Node>;
// The river coverage of the frame (REND-059, REND-061; bindings 2 and 3 are the water pass's): per node the slot of the coverage atlas it reads (`0xffffffff`: none), the array of 8-bit signed-distance codes, one layer a river
// node, and its sampler (clamped, bilinear). Only the lit fragment stages read them.
@group(0) @binding(4) var<storage, read> river_layers: array<u32>;
@group(0) @binding(5) var river_cov: texture_2d<f32>;
@group(0) @binding(6) var river_samp: sampler;

// The water pass's node records (REND-065), dense over the plan's nodes; written only in a frame with a water pass. The terrain pass reads a record only
// for the surface material's lake term (REND-092), on a node whose material word carries the lake mark; the tint never reads them (REND-070).
struct WaterNodeRec {
    // x: the water level W, y: the liquid slot (as a float), z: the tile's sample spacing in metres.
    a: vec3<f32>,
    // The lake mask word (REND-065): the slot of the coverage atlas in the low 16 bits, the samples a side in the top 8; 0xffffffff: no mask, the node is drawn
    // wherever W - h_morph > 0. A u32 of its own at byte 12 (a flag carried as float bits could meet a NaN-canonicalising backend).
    mask: u32,
    phases: vec4<f32>,
};
@group(0) @binding(2) var<storage, read> water_nodes: array<WaterNodeRec>;

// The lake mask of a node at its position `aux` (0 to 1 over the tile): a slot of the coverage atlas the rivers use (REND-061 layout, the slots after the rivers'), 1 wet, 0 dry.
fn lake_mask_at(word: u32, aux: vec2<f32>) -> f32 {
    let slot = word & 0xffffu;
    let size = max((word >> 24u) & 0xffu, 2u);
    let dims = textureDimensions(river_cov);
    let edge = f32(size - 1u);
    let stride = size + 2u;
    let cols = max(dims.x / stride, 1u);
    let origin = vec2<f32>(f32((slot % cols) * stride + 1u), f32((slot / cols) * stride + 1u));
    let uv = (origin + clamp(aux, vec2<f32>(0.0), vec2<f32>(1.0)) * edge + 0.5) / vec2<f32>(dims);
    return textureSampleLevel(river_cov, river_samp, uv, 0.0).r;
}

// A node's lake cover at `aux` (REND-065): its lake mask's read (`mask_word`), 1 for a node without a mask (drawn wherever it is below its level).
fn lake_cover(mask_word: u32, aux: vec2<f32>) -> f32 {
    if (mask_word == 0xffffffffu) {
        return 1.0;
    }
    return lake_mask_at(mask_word, aux);
}

// The water pass's draw predicate (REND-065): a node's water is drawn over ground `depth` = W - h below its level where its cover is wet, from one half.
// The water pass discards by it (`water_drawn`), and the surface material's lake term (REND-092) reads the lake only where it holds, so the term changes no
// pixel the water pass leaves dry. The CPU's `lake_liquid` is its twin.
fn water_wet(depth: f32, cover: f32) -> bool {
    return depth > 0.0 && cover >= 0.5;
}
fn water_drawn(mask_word: u32, depth: f32, aux: vec2<f32>) -> bool {
    return water_wet(depth, lake_cover(mask_word, aux));
}
"#,
    r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) height: f32,
    @location(2) morph: f32,
    // Morphed position relative to the tile origin: small, tile-local, and what the relief grid is anchored to.
    @location(3) local: vec3<f32>,
    @location(4) height_fine: f32,
    @location(5) @interpolate(flat) node_index: u32,
    // The tile coordinates (u, v) of the vertex, from which the fragment stage reads the tile's climate block (the reference renderer
    // writes zeros: it draws no lit view).
    @location(6) aux: vec2<f32>,
};
"#
);

/// The product shader after the vertex stage (the helpers, the debug fragment stage and the lit fragment stages), shared by the compact
/// vertex stage (`compact_terrain_shader`) and the test-only reference renderer.
pub(crate) const SHADER_TAIL: &str = r#"
// Distance in pixels to the nearest integer of `x`, so lines stay about one pixel wide at any scale.
fn line(x: f32, w: f32) -> f32 {
    let d = abs(fract(x + 0.5) - 0.5);
    return 1.0 - smoothstep(0.0, max(w, 1e-6) * 1.5, d);
}

// Lines at every multiple of `base` * 10^k (k < count) of x (metres). A decade fades out continuously once its lines would
// be closer than ~6 px, like the height contours (the width `wx` is taken by the caller in uniform control flow). `res` is
// the resolution of x itself (its f32 spacing): where x changes by less than that between pixels (`wx` under 4 `res`) it is a
// staircase of plateaus and every plateau at an integer crossing would draw as a wide band, so the lines fade out.
fn decades(x: f32, wx: f32, base: f32, count: i32, res: f32) -> f32 {
    var acc = 0.0;
    var s = base;
    for (var k = 0; k < count; k = k + 1) {
        let w = wx / s;
        let fade = clamp((log2(1.0 / max(w, 1e-6)) - 2.5) / 2.5, 0.0, 1.0) * smoothstep(res, 4.0 * res, wx);
        acc = max(acc, line(x / s, w) * fade);
        s = s * 10.0;
    }
    return acc;
}

// The same for the world-anchored grid along one axis: a line coordinate per decade is the tile-local offset in cells plus
// the node's f64-derived fractional phase of that decade, so it never carries a large magnitude. An f32 fraction is good
// to about 6e-8 cells, so a decade whose pixel is narrower than ~8e-7 cells (its line could be a fraction of a pixel off)
// fades out, fully off below 4e-7: distant 10 km .. 1,000 km lines vanish near the ground, and a decade at full strength
// keeps its place to under 0.15 px (up to ~0.3 px while it fades in).
fn grid_axis(lx: f32, wx: f32, axis: i32, ni: u32) -> f32 {
    var acc = 0.0;
    var s = 0.01;
    for (var k = 0; k < 9; k = k + 1) {
        let w = wx / s;
        let fade = clamp((log2(1.0 / max(w, 1e-6)) - 2.5) / 2.5, 0.0, 1.0) * smoothstep(4.0e-7, 8.0e-7, w);
        acc = max(acc, line(lx / s + nodes[ni].phase[k][axis], w) * fade);
        s = s * 10.0;
    }
    return acc;
}

// Relief: fixed-sun (wrapped) hillshade of the vertex normals on a height tint, a metric grid of the tile-local axes (each axis
// weighted by how square it cuts the surface) from 1 cm to 1,000 km, and height contours from 1 m to 10 km. Unlike the
// flat-colour views it keeps structure at any altitude, so a flight down to 1 m stays readable.
fn relief(in: VsOut) -> vec4<f32> {
    let n = normalize(in.normal);
    let t = clamp((in.height - g.range.x) / max(g.range.y - g.range.x, 1e-6), 0.0, 1.0);
    let low = mix(vec3<f32>(0.18, 0.36, 0.56), vec3<f32>(0.36, 0.56, 0.26), smoothstep(0.0, 0.35, t));
    let tint = mix(low, mix(vec3<f32>(0.66, 0.56, 0.38), vec3<f32>(0.95, 0.95, 0.95), smoothstep(0.7, 1.0, t)), smoothstep(0.35, 0.7, t));
    let sun = normalize(vec3<f32>(0.5, 0.6, 0.62));
    // Wrapped lighting: the night side keeps a gentle slope gradient instead of going flat.
    let wrap = 0.5 + 0.5 * dot(n, sun);
    let shade = 0.3 + 0.7 * wrap * wrap;
    let lx = in.local;
    let wgt = clamp(vec3<f32>(1.0) - abs(n) * 1.25, vec3<f32>(0.0), vec3<f32>(1.0));
    let grid = max(
        max(grid_axis(lx.x, fwidth(lx.x), 0, in.node_index) * wgt.x, grid_axis(lx.y, fwidth(lx.y), 1, in.node_index) * wgt.y),
        grid_axis(lx.z, fwidth(lx.z), 2, in.node_index) * wgt.z,
    );
    // Contours start at 1 m, and fade out wherever the f32 height (spacing about 2.4e-7 of its size) changes by less than
    // a few steps between pixels, which would otherwise draw plateaus of one height as wide bands.
    let contour = decades(in.height, fwidth(in.height), 1.0, 5, max(abs(in.height), 1.0) * 2.4e-7);
    var c = tint * shade;
    c = mix(c, vec3<f32>(0.36, 0.1, 0.05), 0.7 * contour);
    c = mix(c, vec3<f32>(0.04, 0.06, 0.14), 0.8 * grid);
    return vec4<f32>(c, 1.0);
}

// The fragment entries take the quadrant cut only in the pipelines made for nodes drawn over some quadrants (`CUT_QUADRANTS` is set to 1
// at their creation); the pipelines of whole nodes have it false, so their fragment stages hold no `discard` and keep early depth writes.
override CUT_QUADRANTS: bool = false;

// A node drawn over some quadrants of its tile only (STRM-016, SPIKE-18): its record's `origin_rel.w` holds the quadrants it leaves out as
// bits, bit k for child k of the tile's `children()` = 2 * (x half) + (y half), the halves of the tile coordinates (`aux` is the lattice
// position over the tile, i along x and j along y). A node drawn whole has 0 there and never takes the branch. The caller discards after
// its derivatives, in uniform control flow.
fn quadrant_cut_at(node_index: u32, aux: vec2<f32>) -> bool {
    let left_out = u32(nodes[node_index].origin_rel.w + 0.5);
    if (left_out == 0u) {
        return false;
    }
    let q = select(0u, 2u, aux.x >= 0.5) + select(0u, 1u, aux.y >= 0.5);
    return ((left_out >> q) & 1u) != 0u;
}

fn quadrant_cut(in: VsOut) -> bool {
    return quadrant_cut_at(in.node_index, in.aux);
}

@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    // The derivatives of the inner function come first; a node drawn over some quadrants discards the rest after them (STRM-016).
    let c = fs_view(in);
    if (CUT_QUADRANTS && quadrant_cut(in)) {
        discard;
    }
    return c;
}

fn fs_view(in: VsOut) -> vec4<f32> {
    let mode = g.mode.x;
    // Derivatives are taken before any branch (uniform control flow).
    // Contours every 10 m, 100 m, 1 km and 10 km. Each decade fades out continuously once its lines would be closer
    // than ~6 px, over a window of 2.5 octaves of spacing (no discrete switch, and a slope change of tens of percent between triangles moves a fade only a little).
    let h10 = in.height / 10.0;
    let w10 = fwidth(h10);
    var contour = 0.0;
    var scale = 1.0;
    for (var d = 0; d < 4; d = d + 1) {
        let w = w10 / scale;
        let fade = clamp((log2(1.0 / max(w, 1e-6)) - 2.5) / 2.5, 0.0, 1.0);
        contour = max(contour, line(h10 / scale, w) * fade);
        scale = scale * 10.0;
    }
    let band_z = log2(max(in.pos.z, 1e-30));
    let w_z = fwidth(band_z);
    if (mode <= 2u) {
        return vec4<f32>(nodes[in.node_index].color.rgb, 1.0);
    }
    if (mode == 3u) {
        // Blue = full detail, red = fully morphed onto the coarser grid; red stays the morph value.
        return vec4<f32>(in.morph, 0.0, 1.0 - in.morph, 1.0);
    }
    if (mode == 4u) {
        let t = clamp((in.height - g.range.x) / (g.range.y - g.range.x), 0.0, 1.0);
        let v = floor(t * 255.0 + 0.5) / 255.0;
        let k = 1.0 - 0.8 * contour;
        return vec4<f32>(v * k, v * k, v * k, 1.0);
    }
    if (mode == 5u) {
        let n = normalize(in.normal) * 0.5 + vec3<f32>(0.5, 0.5, 0.5);
        return vec4<f32>(n, 1.0);
    }
    if (mode == 7u) {
        return relief(in);
    }
    if (mode == 8u) {
        // The morphed minus the vertex's own height, over the plan's height range as the delta window.
        let t = clamp((in.height - in.height_fine - g.range.x) / max(g.range.y - g.range.x, 1e-6), 0.0, 1.0);
        let v = floor(t * 255.0 + 0.5) / 255.0;
        return vec4<f32>(v, v, v, 1.0);
    }
    let v = clamp(band_z / 40.0 + 1.0, 0.0, 1.0);
    let k = 1.0 - 0.8 * line(band_z, w_z);
    return vec4<f32>(v * k, v * k, v * k, 1.0);
}

// The ground detail of the lit path (M7 G2a, G2c, LOOK-009, SPIKE-27): six noise octaves (cells of 16 m, 2 m, 25 cm, 3 cm and the optional 64 m and 8 m) anchored to the world.
// The node record holds the integer cell of the tile origin at 1/32 m (from f64 on the CPU) and its fraction; an octave's cell is that integer
// shifted right by the octave's bits, 9, 6, 3 and 0 (11 and 8 for the optional two; an arithmetic shift is the floor), its remainder and the fraction are the offset inside the
// cell, so neighbouring tiles and levels of detail read the same noise and no planet-radius value reaches the shader (CON-11). The noise is planar
// value noise with analytic gradients on the plane of the lattice the surface normal lies closest to (two planes blended near their edge), the
// lattice of every other octave turned by 45 degrees. An octave fades out while a pixel covers 0.06 to 0.25 of its cell. Presentation only: heights,
// collision and picking are untouched (ADR 0028).
// The value of one lattice corner from its three products with the axis constants (and the octave's) xored: a short integer finaliser (two
// xorshifts around one multiplication; the products already mix the cell's coordinates), a number in [-1, 1).
fn gd_finish(x: u32) -> f32 {
    var h = x;
    h = h ^ (h >> 15u);
    h = h * 0x2c1b3c6du;
    h = h ^ (h >> 12u);
    return f32(h >> 8u) * 1.1920929e-7 - 1.0;
}

// The lattice of an octave in the plane: (a, b, c, d) of the integer matrix [a b; c d] the plane's cell and position go through. The even octaves
// use the lattice turned by 45 degrees (the matrix has determinant 2: squares of 1 / sqrt(2) of the side), the odd ones the plane's own, so
// neighbouring octaves do not line up their grids. An integer matrix maps a cell to a cell exactly, so the world anchoring stays exact.
fn gd_shear(k: u32) -> vec4<i32> {
    return select(vec4<i32>(1, 0, 0, 1), vec4<i32>(1, -1, 1, 1), (k & 1u) == 0u);
}

// Smoothstep value noise on a plane of the lattice (G2c): the cell and the position inside it are those of the two axes other than `axis` (2: x and
// y, 1: x and z, 0: y and z), the noise does not change along `axis`. xyz the gradient (0 along `axis`) with respect to the lattice units, w the value
// in [-1, 1]. The corner of cell (u, v) hashes u * A ^ v * B ^ the octave's and the axis' constant; the neighbour's product is the cell's plus the
// constant (wrapping), so the four corners need two multiplications.
fn gd_plane(base: vec3<i32>, q: vec3<f32>, k: u32, axis: u32) -> vec4<f32> {
    let cell0 = select(select(vec2<i32>(base.x, base.y), vec2<i32>(base.x, base.z), axis == 1u), vec2<i32>(base.y, base.z), axis == 0u);
    let q0 = select(select(vec2<f32>(q.x, q.y), vec2<f32>(q.x, q.z), axis == 1u), vec2<f32>(q.y, q.z), axis == 0u);
    // The lattice of an octave goes through an integer matrix (see `gd_shear`): the cell maps to an integer cell exactly, so the world anchoring stays
    // exact.
    let m = gd_shear(k);
    let uv_cell = vec2<i32>(m.x * cell0.x + m.y * cell0.y, m.z * cell0.x + m.w * cell0.y);
    let uv_q = vec2<f32>(f32(m.x) * q0.x + f32(m.y) * q0.y, f32(m.z) * q0.x + f32(m.w) * q0.y);
    let fl = floor(uv_q);
    let u = uv_q - fl;
    let c = bitcast<vec2<u32>>(uv_cell + vec2<i32>(fl));
    let t = u * u * (3.0 - 2.0 * u);
    let dt = 6.0 * u * (1.0 - u);
    let kx = ((k + 1u) * 0x9e3779b1u) ^ ((axis + 1u) * 0xcb1ab31fu);
    let pu0 = c.x * 0x8da6b343u;
    let pv0 = (c.y * 0xd8163841u) ^ kx;
    let pu1 = pu0 + 0x8da6b343u;
    let pv1 = ((c.y * 0xd8163841u) + 0xd8163841u) ^ kx;
    let c00 = gd_finish(pu0 ^ pv0);
    let c10 = gd_finish(pu1 ^ pv0);
    let c01 = gd_finish(pu0 ^ pv1);
    let c11 = gd_finish(pu1 ^ pv1);
    let value = mix(mix(c00, c10, t.x), mix(c01, c11, t.x), t.y);
    let gu = dt.x * mix(c10 - c00, c11 - c01, t.y);
    let gv = dt.y * mix(c01 - c00, c11 - c10, t.x);
    // The gradient in the axes of the lattice (the transpose of the shear).
    // (The turned lattice has determinant 2: the transpose is scaled back by 1 / sqrt(2) so the tilt per octave does not depend on the turn.)
    let go = select(1.0, 0.70710678, (k & 1u) == 0u) * vec2<f32>(f32(m.x) * gu + f32(m.z) * gv, f32(m.y) * gu + f32(m.w) * gv);
    let grad = select(select(vec3<f32>(go.x, go.y, 0.0), vec3<f32>(go.x, 0.0, go.y), axis == 1u), vec3<f32>(0.0, go.x, go.y), axis == 0u);
    return vec4<f32>(grad, value);
}

// The material weights (LOOK-008, `MaterialParams::weights`): the product over the ten inputs of the smoothstep response of each (lo, hi) pair of
// the look's curve table (`g.materials`: per material five vec4s of two pairs each), normalised to sum to 1; a pair with lo == hi leaves the input
// out, a material with no pair is off. The inputs are two vec4s and a vec2 (`ia`: slope cosine, height, temperature, precipitation; `ib`: surface type and the
// three driver slots; `ic`: the fill depth and the erosion depth of the channel block). The smoothstep is written out because a falling pair (lo > hi) is not defined for the built-in. Every index is a constant
// and the pairs go two at a time as vec2s, so no array is indexed by a loop counter (G2c: that was +1 ms of GPU time at 1440p).
fn material_weight(first: u32, ia: vec4<f32>, ib: vec4<f32>, ic: vec2<f32>) -> f32 {
    let v0 = g.materials[first];
    let v1 = g.materials[first + 1u];
    let v2 = g.materials[first + 2u];
    let v3 = g.materials[first + 3u];
    let v4 = g.materials[first + 4u];
    // A word with no interval in either pair is skipped (the table is a uniform: the branch costs nothing, and the default curves use few inputs).
    let on0 = any(v0.xz != v0.yw);
    let on1 = any(v1.xz != v1.yw);
    let on2 = any(v2.xz != v2.yw);
    let on3 = any(v3.xz != v3.yw);
    let on4 = any(v4.xz != v4.yw);
    if (!(on0 || on1 || on2 || on3 || on4)) {
        return 0.0;
    }
    var prod = 1.0;
    if (on0) {
        let r = pair_response(v0, ia.xy);
        prod = prod * r.x * r.y;
    }
    if (on1) {
        let r = pair_response(v1, ia.zw);
        prod = prod * r.x * r.y;
    }
    if (on2) {
        let r = pair_response(v2, ib.xy);
        prod = prod * r.x * r.y;
    }
    if (on3) {
        let r = pair_response(v3, ib.zw);
        prod = prod * r.x * r.y;
    }
    if (on4) {
        let r = pair_response(v4, ic);
        prod = prod * r.x * r.y;
    }
    return prod;
}

// The responses of two inputs `x` to the pairs (lo, hi, lo, hi) of `v`: 1 for a pair with lo == hi.
fn pair_response(v: vec4<f32>, x: vec2<f32>) -> vec2<f32> {
    let lo = v.xz;
    let hi = v.yw;
    let s = clamp((x - lo) / (hi - lo), vec2<f32>(0.0), vec2<f32>(1.0));
    return select(s * s * (vec2<f32>(3.0) - 2.0 * s), vec2<f32>(1.0), lo == hi);
}

// The weights of the six materials: rock, sand, grass and soil in `a`, scree and wet ground in `b`.
struct MaterialW {
    a: vec4<f32>,
    b: vec2<f32>,
};

fn material_weights(ia: vec4<f32>, ib: vec4<f32>, ic: vec2<f32>) -> MaterialW {
    let w = vec4<f32>(material_weight(0u, ia, ib, ic), material_weight(5u, ia, ib, ic), material_weight(10u, ia, ib, ic), material_weight(15u, ia, ib, ic));
    let w2 = vec2<f32>(material_weight(20u, ia, ib, ic), material_weight(25u, ia, ib, ic));
    let sum = w.x + w.y + w.z + w.w + w2.x + w2.y;
    if (sum > 0.0) {
        return MaterialW(w / sum, w2 / sum);
    }
    return MaterialW(vec4<f32>(0.0), vec2<f32>(0.0));
}

// One octave of the ground detail: the gradient in xyz and the value in w, both faded by the pixel footprint `foot` (an octave fades out while
// a pixel covers 0.06 to 0.25 of its cell, and is skipped once it is gone). The cell is 2^`shift` of 1/32 m (`k` salts the hash).
fn gd_octave(cell: vec3<i32>, frac: vec3<f32>, local: vec3<f32>, foot: f32, shift: u32, k: u32, ax: vec3<f32>) -> vec4<f32> {
    let inv = 32.0 / f32(1u << shift);
    // The turned lattice of the even octaves has cells smaller by the square root of 2: the fade takes that into account.
    let f = 1.0 - smoothstep(0.06, 0.25, foot * inv * select(1.0, 1.4142135, (k & 1u) == 0u));
    if (f <= 0.0) {
        return vec4<f32>(0.0);
    }
    let base = cell >> vec3<u32>(shift);
    let rem = cell - (base << vec3<u32>(shift));
    let q = (vec3<f32>(rem) + frac) * (1.0 / f32(1u << shift)) + local * inv;
    // The planes that weigh in (`ax`: the weight of the plane that drops axis 0, 1, 2; one of them 1 away from an edge between planes).
    var nz = vec4<f32>(0.0);
    if (ax.x > 0.0) {
        nz = nz + ax.x * gd_plane(base, q, k, 0u);
    }
    if (ax.y > 0.0) {
        nz = nz + ax.y * gd_plane(base, q, k, 1u);
    }
    if (ax.z > 0.0) {
        nz = nz + ax.z * gd_plane(base, q, k, 2u);
    }
    // The height of an octave is its amplitude times the cell size, so the slope is the lattice gradient times the amplitude.
    return vec4<f32>(nz.xyz * f, nz.w * f);
}

// The albedo coefficient of one octave summed over the materials: `a` holds the rock's, the sand's and the soil's scalar coefficients (x, y, w; z
// unused) times their tints, `grass` the grass's colour coefficient; `w` the material weights (summing to 1).
// `w2` the weights of scree and wet ground, `x2` their albedo coefficients (scree, wet).
fn gd_tint(w: vec4<f32>, w2: vec2<f32>, a: vec4<f32>, x2: vec2<f32>, grass: vec3<f32>) -> vec3<f32> {
    return (w.x * a.x) * vec3<f32>(1.0, 0.98, 0.95) + (w.y * a.y) * vec3<f32>(1.0, 1.0, 0.98) + w.z * grass + (w.w * a.w) * vec3<f32>(1.0, 0.95, 0.90)
        + (w2.x * x2.x) * vec3<f32>(1.0, 0.97, 0.94) + (w2.y * x2.y) * vec3<f32>(0.92, 0.92, 0.95);
}

struct GroundDetail {
    mul: vec3<f32>,
    normal: vec3<f32>,
    // The roughness of the specular term (LOOK-010), or -1 where there is none (the detail is off, or no material is there).
    rough: f32,
    // The weights' mean of the materials' own albedo (GT: each material has its colour and value of its own, not the climate's tinted), or 0 where
    // the detail is off.
    tone: vec3<f32>,
    // The material weights (rock, sand, grass, soil in `w`; scree and wet ground in `w2`) and the footprint of a pixel on the ground in metres: what the endpoint views show (REND-075). The weights are 0 where the
    // detail is off and the view is not one of them, or where no material is on.
    w: vec4<f32>,
    w2: vec2<f32>,
    foot: f32,
};

// The detail of a fragment: the albedo multiplier (mean near 1) and the shading normal. `t`, `p`, `h`, `cs` are the temperature, the precipitation,
// the height above the water and the cosine of the slope: the inputs of the weights (the fifth, the region's surface type, and the three reserved
// for driver maps read 0 until their sources exist). `g.detail.x` is the strength: 0 returns the inputs unchanged (the default).
//
// SEAM for the photo layer (owner, 2026-10-21): per material the procedural term below is one source of `mul` and the gradient `g`. A texture
// source for a material (CC0 sets from the asset cache, close range only) returns the same two things from the node's decade phases and is
// blended in by a distance weight before the weights combine them; neither the weights function nor the node record changes.
fn ground_detail(node_index: u32, local: vec3<f32>, normal: vec3<f32>, up: vec3<f32>, t: f32, p: f32, h: f32, drv: vec3<f32>, chn: vec2<f32>) -> GroundDetail {
    var out: GroundDetail;
    out.mul = vec3<f32>(1.0);
    // Off, the normal goes through as it came (not normalised again), so the picture is what it was bit for bit.
    out.normal = normal;
    out.rough = -1.0;
    out.tone = vec3<f32>(0.0);
    out.w = vec4<f32>(0.0);
    out.w2 = vec2<f32>(0.0);
    // The derivative first (uniform control flow): the footprint of a pixel in metres.
    let foot = max(abs(fwidth(local.x)), max(abs(fwidth(local.y)), abs(fwidth(local.z))));
    out.foot = foot;
    let strength = g.detail.x;
    // The endpoint views (modes 11 and up, REND-075) read the weights and the shading normal of the detail whatever its strength: the rest runs with the strength it has (0 leaves the albedo and the normal as they are).
    if (strength <= 0.0 && g.mode.x < 11u) {
        return out;
    }
    let n = normalize(normal);
    let cs = clamp(dot(n, up), 0.0, 1.0);
    let cell = vec3<i32>(bitcast<i32>(nodes[node_index].phase[0].w), bitcast<i32>(nodes[node_index].phase[1].w), bitcast<i32>(nodes[node_index].phase[2].w));
    let frac = vec3<f32>(nodes[node_index].phase[3].w, nodes[node_index].phase[4].w, nodes[node_index].phase[5].w);
    // The planes of the noise: the plane that drops the lattice axis the normal lies closest to is the main one (the noise is planar on the other two,
    // so it does not stretch on flat ground whatever the planet's axes are). A plane that drops an axis whose component of the normal is within 0.12
    // of the largest one weighs in too, by a weight that is continuous in the normal and 0 beyond the band, so no plane swaps in or out abruptly.
    let an = abs(n);
    let top = max(an.x, max(an.y, an.z));
    let axes0 = clamp((an - vec3<f32>(top - 0.12)) / 0.12, vec3<f32>(0.0), vec3<f32>(1.0));
    let axes = axes0 / (axes0.x + axes0.y + axes0.z);
    // The patch break-up of the material boundaries (REND-055; `g.detail.z`, the look's `ground.patch`, 0 off): two patch octaves, 32 m and 8 m, shift the slope input of the material
    // weights by up to that share of its cosine, so the rock / ground boundary breaks into irregular patches instead of one smooth line; they fade at twice the footprint of the
    // detail octaves (the fade starts at 0.12 and ends at 0.5 of a cell a pixel, so no patch octave is left above the Nyquist limit), which holds the 8 m octave out to a
    // footprint of about 1 m and the 32 m one (its lattice turned, sides of 22.6 m) to about 5 m. `steep` (0 on flat ground, 1 beyond about 60 degrees) grows the rock's tilt below.
    var cs_w = cs;
    var steep = 0.0;
    if (g.detail.z > 0.0) {
        let p32 = gd_octave(cell, frac, local, foot * 0.5, 10u, 4u, axes);
        let p8 = gd_octave(cell, frac, local, foot * 0.5, 8u, 5u, axes);
        cs_w = clamp(cs + g.detail.z * (0.65 * p32.w + 0.35 * p8.w), 0.0, 1.0);
        steep = 1.0 - smoothstep(0.5, 0.86, cs);
    }
    let ia = vec4<f32>(cs_w, h, t, p);
    // The surface type is 0 outside regions; the three driver slots (LOOK-008) are the tile's blended soil depth, moisture and insolation.
    let ib = vec4<f32>(0.0, drv.x, drv.y, drv.z);
    // The channel slots (the channel block, GEN-126): the fill depth and the erosion depth in metres, 0 where the tile has no bake.
    let mw = material_weights(ia, ib, chn);
    let w = mw.a;
    let w2 = mw.b;
    out.w = w;
    out.w2 = w2;
    if (w.x + w.y + w.z + w.w + w2.x + w2.y <= 0.0) {
        return out;
    }
    // The detail is a sum over the octaves of the materials' coefficients, weighted by the material weights: the albedo multiplier is linear in
    // the octaves' values and the shading tilt in their gradients, so each octave is added as soon as it is evaluated and none is kept (G2c: the
    // results kept for per-material mixes were most of the register pressure of the pass). The octaves are unrolled with constant arguments (a
    // loop over arrays indexed by its counter puts them in local memory). Four octaves, cells of 16 m, 2 m, 25 cm and 3 cm (then the optional two below).
    // `gd_tint(w, (rock, sand, -, soil), grass)` is the weighted albedo coefficient of one octave; `dot(w, (rock, sand, grass, soil))` the tilt's.
    let grass_mean = vec3<f32>(1.0);
    // The coefficients per octave are the look's (`g.coef`, LOOK-013; the Earth values are the constants this code had): four vec4s an octave, the albedo of rock, sand, - and soil, the
    // grass colour, the tilts and the scree and wet albedo and tilt. The rock's tilt grows with the steepness (the patch break-up) at 2 m and 25 cm.
    var mul = gd_tint(w, w2, vec4<f32>(1.0, 1.0, 0.0, 1.0), vec2<f32>(1.0), grass_mean);
    var slope = vec3<f32>(0.0);
    {
        // 16 m: the patches of the ground.
        let o = gd_octave(cell, frac, local, foot, 9u, 0u, axes);
        mul = mul + o.w * gd_tint(w, w2, g.coef[0], g.coef[3].xy, g.coef[1].xyz);
        slope = slope + (dot(w, g.coef[2]) + dot(w2, g.coef[3].zw)) * o.xyz;
    }
    {
        // 2 m: the mounds and the clumps.
        let o = gd_octave(cell, frac, local, foot, 6u, 1u, axes);
        mul = mul + o.w * gd_tint(w, w2, g.coef[4], g.coef[7].xy, g.coef[5].xyz);
        slope = slope + (dot(w, vec4<f32>(g.coef[6].x * (1.0 + 2.0 * steep), g.coef[6].y, g.coef[6].z, g.coef[6].w)) + dot(w2, g.coef[7].zw)) * o.xyz;
    }
    {
        // 25 cm: the stones, the tufts and the ripples.
        let o = gd_octave(cell, frac, local, foot, 3u, 2u, axes);
        // The rock's cracks: dark where the octave is near its crest.
        // (`o.w` is faded with the octave: the crest is judged on the unfaded value.)
        let fade3 = 1.0 - smoothstep(0.06, 0.25, foot * 4.0);
        let crack = smoothstep(0.80, 1.0, 1.0 - abs(o.w / max(fade3, 1.0e-3))) * fade3;
        mul = mul + o.w * gd_tint(w, w2, g.coef[8], g.coef[11].xy, g.coef[9].xyz) - (g.coef[24].x * crack * w.x) * vec3<f32>(1.0, 0.98, 0.95);
        slope = slope + (dot(w, vec4<f32>(g.coef[10].x * (1.0 + steep), g.coef[10].y, g.coef[10].z, g.coef[10].w)) + dot(w2, g.coef[11].zw)) * o.xyz;
    }
    {
        // 3 cm: the grain and the blades.
        let o = gd_octave(cell, frac, local, foot, 0u, 3u, axes);
        mul = mul + o.w * gd_tint(w, w2, g.coef[12], g.coef[15].xy, g.coef[13].xyz);
        slope = slope + (dot(w, g.coef[14]) + dot(w2, g.coef[15].zw)) * o.xyz;
    }
    // The two octaves of REND-057, 64 m (the patches of the ground) and 8 m (the mounds and the rock's faces), are 0 in the Earth default and then skipped (the table is a uniform: the branch costs nothing).
    if (any(g.coef[16] != vec4<f32>(0.0)) || any(g.coef[17] != vec4<f32>(0.0)) || any(g.coef[18] != vec4<f32>(0.0)) || any(g.coef[19] != vec4<f32>(0.0))) {
        let o = gd_octave(cell, frac, local, foot, 11u, 9u, axes);
        mul = mul + o.w * gd_tint(w, w2, g.coef[16], g.coef[19].xy, g.coef[17].xyz);
        slope = slope + (dot(w, g.coef[18]) + dot(w2, g.coef[19].zw)) * o.xyz;
    }
    if (any(g.coef[20] != vec4<f32>(0.0)) || any(g.coef[21] != vec4<f32>(0.0)) || any(g.coef[22] != vec4<f32>(0.0)) || any(g.coef[23] != vec4<f32>(0.0))) {
        let o = gd_octave(cell, frac, local, foot, 8u, 6u, axes);
        mul = mul + o.w * gd_tint(w, w2, g.coef[20], g.coef[23].xy, g.coef[21].xyz);
        slope = slope + (dot(w, g.coef[22]) + dot(w2, g.coef[23].zw)) * o.xyz;
    }
    mul = max(mul, vec3<f32>(0.2));
    // The roughness: the weights' mean of the materials', scaled by the modifiers (the wet and the icy ground are glossy).
    var rough = dot(w, g.gloss[0]) + dot(w2, g.gloss[1].xy);
    for (var j = 2u; j < 4u; j = j + 1u) {
        let m = g.gloss[j];
        if (m.y != m.z) {
            let c = u32(m.x);
            let x = select(select(ia[c & 3u], ib[c & 3u], c >= 4u), chn[c & 1u], c >= 8u);
            let s = clamp((x - m.y) / (m.z - m.y), 0.0, 1.0);
            rough = rough * mix(1.0, m.w, s * s * (3.0 - 2.0 * s));
        }
    }
    out.rough = rough;
    out.tone = w.x * vec3<f32>(0.285, 0.275, 0.265) + w.y * vec3<f32>(0.58, 0.50, 0.36) + w.z * vec3<f32>(0.10, 0.20, 0.045) + w.w * vec3<f32>(0.12, 0.08, 0.05) + w2.x * vec3<f32>(0.33, 0.31, 0.29) + w2.y * vec3<f32>(0.07, 0.06, 0.05);
    out.mul = mix(vec3<f32>(1.0), mul, strength);
    out.normal = normalize(n - strength * (slope - dot(slope, n) * n));
    return out;
}

// The sun's specular reflection off the ground (M7 G2b, LOOK-010): GGX with the Smith-Schlick visibility and a Schlick Fresnel, times the
// cosine, for the sun's illuminance of one unit (the diffuse term is `albedo * ndl / pi` in the same unit). `n` the shading normal, `v` the unit
// vector to the eye, `l` the unit vector to the sun.
fn ground_specular(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, rough: f32, f0: f32) -> f32 {
    let nn = normalize(n);
    let ndl = dot(nn, l);
    if (ndl <= 0.0) {
        return 0.0;
    }
    // A shading normal that faces away from the eye reflects nothing to it (and v = -l has no half vector).
    if (dot(nn, v) <= 0.0) {
        return 0.0;
    }
    let ndv = max(dot(nn, v), 1e-3);
    let hv = normalize(v + l);
    let ndh = max(dot(nn, hv), 0.0);
    let vdh = max(dot(v, hv), 0.0);
    let a = max(rough * rough, 0.02);
    let a2 = a * a;
    let dd = ndh * ndh * (a2 - 1.0) + 1.0;
    let d = a2 / (3.14159265 * dd * dd);
    let k = a * 0.5;
    let vis = 0.25 / ((ndl * (1.0 - k) + k) * (ndv * (1.0 - k) + k));
    let c = 1.0 - vdh;
    let c2 = c * c;
    let f = f0 + (1.0 - f0) * (c2 * c2 * c);
    return min(d * vis * f * ndl, 16.0);
}

// The specular term of a fragment's detail, scaled by the strength: 0 where there is none (no detail, no material, or not the lit view).
fn ground_gloss(node_index: u32, local: vec3<f32>, gd: GroundDetail, sun: vec3<f32>) -> f32 {
    if (gd.rough < 0.0 || g.mode.x != 0u) {
        return 0.0;
    }
    let v = normalize(-(nodes[node_index].origin_rel.xyz + local));
    return ground_specular(gd.normal, v, sun, gd.rough, g.detail.y) * g.detail.x;
}

// The albedo of the surface (ADR 0039 point 3, REND-026): ground from the climate (desert, grass, forest, tundra), bare rock on
// steep ground, snow by temperature and slope, a beach band above the water and the seabed below it. `t` is the temperature in
// degrees C, `p` the precipitation in mm, `cs` the cosine of the slope and `h` the height above the water level. The same function
// as `AlbedoParams::albedo_with_ramp` (the f64 reference in `planet_frame::look::shading`). `ramp_min` is the node's least ramp height
// (REND-030): the seabed-to-shore ramp is `max(shore_blend, ramp_min)` tall.
fn albedo_of(tab: array<vec4<f32>, 10>, t: f32, p: f32, cs: f32, h: f32, ramp_min: f32) -> vec3<f32> {
    let wet = smoothstep(tab[0].w, tab[1].w, p);
    let forest = smoothstep(tab[2].w, tab[3].w, p);
    let vegetation = mix(tab[2].xyz, tab[3].xyz, forest);
    var ground = mix(tab[4].xyz, vegetation, wet);
    let warm = smoothstep(tab[4].w, tab[5].w, t);
    ground = mix(tab[5].xyz, ground, warm);
    let rock_w = 1.0 - smoothstep(tab[6].w, tab[7].w, cs);
    let base = mix(ground, tab[0].xyz, rock_w);
    let cold = 1.0 - smoothstep(tab[8].x, tab[8].y, t);
    let sticks = smoothstep(tab[8].z, tab[8].w, cs);
    let snow_w = cold * sticks;
    let land = mix(base, tab[1].xyz, snow_w);
    let beach_w = (1.0 - smoothstep(tab[9].x, tab[9].x + tab[9].y, h)) * (1.0 - snow_w);
    let shore = mix(land, tab[6].xyz, beach_w);
    let land_w = smoothstep(-max(tab[9].z, ramp_min), 0.0, h);
    return mix(tab[7].xyz, shore, land_w);
}

// The albedo multiplier of the lit view (GT): the detail's `mul`, and where the ground is land (no snow, no beach, no seabed) the albedo of the
// materials there (`gd.tone`) in place of the climate's, by the detail strength. Off (strength 0, or the debug views) the multiplier is 1.
fn detail_mul(gd: GroundDetail, view: u32, tab: array<vec4<f32>, 10>, t: f32, cs: f32, h: f32, ramp_min: f32, base: vec3<f32>) -> vec3<f32> {
    if (view > 1u || g.detail.x <= 0.0 || gd.rough < 0.0) {
        return select(vec3<f32>(1.0), gd.mul, view <= 1u);
    }
    let snow_w = (1.0 - smoothstep(tab[8].x, tab[8].y, t)) * smoothstep(tab[8].z, tab[8].w, cs);
    let beach_w = (1.0 - smoothstep(tab[9].x, tab[9].x + tab[9].y, h)) * (1.0 - snow_w);
    let land_w = smoothstep(-max(tab[9].z, ramp_min), 0.0, h);
    let k = g.detail.x * land_w * (1.0 - snow_w) * (1.0 - beach_w);
    // SPIKE-161 (a): the climate albedo `base` (`max(albedo_of(...), 0.01)`) formed once by the entry, shared with the material function.
    return gd.mul * mix(vec3<f32>(1.0), gd.tone / base, k);
}

// The ramp height at a fragment `d` metres from the camera (REND-030, `planet_frame::lod::shore_ramp_at`): `per_m * d` capped at 8 m. It
// depends on the distance only, so a ground point has one ramp whichever level of tile is drawn there.
fn shore_ramp_at(per_m: f32, d: f32) -> f32 {
    return min(per_m * d, 8.0);
}

// The fragment's distance from the camera: the node's camera-relative origin plus the fragment's tile-local position (camera-relative f32,
// no planet-radius value, CON-11).
fn camera_distance(node_origin_rel: vec4<f32>, local: vec3<f32>) -> f32 {
    return length(node_origin_rel.xyz + local);
}

// The false colour of a climate channel (the debug views): temperature blue to red over -30..40 C, precipitation sand to blue over
// 0..3000 mm.
fn climate_colour(view: u32, t: f32, p: f32) -> vec3<f32> {
    if (view == 3u) {
        let x = clamp((t + 30.0) / 70.0, 0.0, 1.0);
        return mix(mix(vec3<f32>(0.05, 0.15, 0.85), vec3<f32>(0.95, 0.95, 0.85), smoothstep(0.0, 0.5, x)), vec3<f32>(0.90, 0.10, 0.05), smoothstep(0.5, 1.0, x));
    }
    let y = clamp(p / 3000.0, 0.0, 1.0);
    return mix(vec3<f32>(0.95, 0.92, 0.80), vec3<f32>(0.05, 0.15, 0.55), y);
}

// The false colour of a driver (the debug views of GEN-071, `ShadeView::SoilDepth` = 6, `Moisture` = 7, `Insolation` = 8): `driver_view_colour` of the CPU
// mirror. `drv` is the soil depth in metres, the moisture and the insolation.
fn driver_colour(view: u32, drv: vec3<f32>, chn: vec2<f32>) -> vec3<f32> {
    if (view == 9u) {
        return mix(vec3<f32>(0.90, 0.88, 0.80), vec3<f32>(0.05, 0.35, 0.45), sqrt(clamp(chn.x / 64.0, 0.0, 1.0)));
    }
    if (view == 10u) {
        return mix(vec3<f32>(0.90, 0.88, 0.80), vec3<f32>(0.45, 0.10, 0.05), sqrt(clamp(chn.y / 64.0, 0.0, 1.0)));
    }
    if (view == 6u) {
        return mix(vec3<f32>(0.85, 0.80, 0.70), vec3<f32>(0.25, 0.15, 0.08), sqrt(clamp(drv.x / 8.0, 0.0, 1.0)));
    }
    if (view == 7u) {
        return mix(vec3<f32>(0.95, 0.90, 0.75), vec3<f32>(0.05, 0.20, 0.60), clamp(drv.y, 0.0, 1.0));
    }
    return mix(vec3<f32>(0.10, 0.10, 0.35), vec3<f32>(1.00, 0.90, 0.40), clamp(drv.z, 0.0, 1.0));
}

// The false colour of the endpoint views of the ground shading (REND-075; `ShadeView::Material` = 11, `ShadingNormal` = 12, `Footprint` = 13): `endpoint_view_colour` of the CPU twin. The dominant material of the weights is the first of
// equal weights, black where none is positive; the normal as `n / 2 + 1 / 2`; the footprint in metres, 1 mm to 1 km on a logarithmic scale.
fn endpoint_colour(view: u32, w: vec4<f32>, w2: vec2<f32>, normal: vec3<f32>, foot: f32) -> vec3<f32> {
    if (view == 11u) {
        var best = 0u;
        var top = w.x;
        if (w.y > top) {
            best = 1u;
            top = w.y;
        }
        if (w.z > top) {
            best = 2u;
            top = w.z;
        }
        if (w.w > top) {
            best = 3u;
            top = w.w;
        }
        if (w2.x > top) {
            best = 4u;
            top = w2.x;
        }
        if (w2.y > top) {
            best = 5u;
            top = w2.y;
        }
        if (top <= 0.0) {
            return vec3<f32>(0.0);
        }
        if (best == 0u) {
            return vec3<f32>(0.50, 0.50, 0.55);
        }
        if (best == 1u) {
            return vec3<f32>(0.90, 0.80, 0.40);
        }
        if (best == 2u) {
            return vec3<f32>(0.20, 0.70, 0.20);
        }
        if (best == 3u) {
            return vec3<f32>(0.50, 0.30, 0.15);
        }
        if (best == 4u) {
            return vec3<f32>(0.80, 0.55, 0.45);
        }
        return vec3<f32>(0.10, 0.30, 0.80);
    }
    if (view == 12u) {
        return normalize(normal) * 0.5 + vec3<f32>(0.5);
    }
    let t = clamp((log2(max(foot, 1.0e-9)) + 9.965784) / 19.931569, 0.0, 1.0);
    return mix(vec3<f32>(0.05, 0.10, 0.45), vec3<f32>(0.95, 0.90, 0.20), t);
}

// The lit terrain's radiance before the pre-exposure (ADR 0039 point 4, REND-026): Lambert diffuse `albedo * max(n . sun, 0) / pi`
// for the sun's illuminance of one unit, in the view `view` (0 lit, 1 albedo, 2 lighting, 3 temperature, 4 precipitation, 5 shadow, 6 soil depth, 7 moisture, 8 insolation, 9 fill depth, 10 erosion depth). `up` is
// the unit up vector at the point; the climate comes from the tile's field. No ambient, no shadows, no specular.
fn terrain_radiance(view: u32, tab: array<vec4<f32>, 10>, normal: vec3<f32>, up: vec3<f32>, t: f32, p: f32, h: f32, ramp_min: f32, sun: vec3<f32>) -> vec3<f32> {
    let n = normalize(normal);
    let cs = clamp(dot(n, up), 0.0, 1.0);
    let ndl = max(dot(n, sun), 0.0);
    let inv_pi = 0.31830988618;
    if (view >= 3u) {
        return climate_colour(view, t, p) * inv_pi;
    }
    if (view == 2u) {
        return vec3<f32>(ndl * inv_pi);
    }
    let a = albedo_of(tab, t, p, cs, h, ramp_min);
    if (view == 1u) {
        return a * inv_pi;
    }
    return a * (ndl * inv_pi);
}

// Up at a fragment: the unit up vector of the tile origin plus the fragment's tile-local position times the inverse of the origin's
// distance from the planet centre, normalised (`node_up` is the node record's `up`). Tile-local arithmetic only (CON-11).
fn up_at(node_up: vec4<f32>, local: vec3<f32>) -> vec3<f32> {
    return normalize(node_up.xyz + local * node_up.w);
}

// What the lit path writes for a fragment (ADR 0038 point 1, REND-025/026): the radiance times the pre-exposure factor of the plan,
// clamped to 60,000 so the scene target does not hold inf in f16.
fn shade_lit(view: u32, tab: array<vec4<f32>, 10>, normal: vec3<f32>, up: vec3<f32>, t: f32, p: f32, h: f32, ramp_min: f32, sun: vec3<f32>, factor: f32) -> vec3<f32> {
    return clamp(terrain_radiance(view, tab, normal, up, t, p, h, ramp_min, sun) * factor, vec3<f32>(0.0), vec3<f32>(60000.0));
}

// The sun direction and the pre-exposure factor travel in the otherwise unused words of the globals (mode.yzw as bits, range.z), the
// view in mode.x and the water level in extra.x. The up vector is formed from the node's tile-local numbers and the fragment's
// tile-local position: no planet-radius value reaches this stage.
// The lit fragment's two outputs (REND-051): the scene target, and `sun-direct` with the direct-sun radiance the shadow applies to.
// The plain path puts the whole radiance of the lit views in `sun-direct` (it has no ambient); the other views write the scene only.
struct LitOut {
    @location(0) scene: vec4<f32>,
    @location(1) direct: vec4<f32>,
}

@fragment
fn fs_lit(in: VsOut) -> LitOut {
    let c = fs_lit_view(in);
    if (CUT_QUADRANTS && quadrant_cut(in)) {
        discard;
    }
    return c;
}

// The share of the fragment that is river water (REND-059): the coverage code of its node's layer, interpolated over the node's samples (the code is `128 + 32 d`, `d` the signed distance in cells to the river's edge, so water
// where it is at or under 128), with the edge smoothed over one code step of the screen (no cell staircase). The scale of the code is in cells, not metres (CON-11). Derivatives are taken in uniform control flow.
fn river_wet(node_index: u32, aux: vec2<f32>) -> f32 {
    // The node's word: the slot of the coverage atlas in the low 16 bits, the strength of its river in the next 8 (the plan's `fade`: the width in samples of the node between the minimum and full, REND-059) and the samples a side of a slot in the top 8; `0xffffffff`: none.
    // A slot is `(cells + 1)` texels a side inside a one-texel border that repeats the slot's edge texels, so the hardware's bilinear read never takes a texel of the next slot (REND-061).
    let word = river_layers[node_index];
    let slot = word & 0xffffu;
    let strength = f32((word >> 16u) & 0xffu) / 255.0;
    // A node with no river reads a harmless texel (the guards keep every division defined); its result is dropped by the select below.
    let size = max((word >> 24u) & 0xffu, 2u);
    let dims = textureDimensions(river_cov);
    let edge = f32(size - 1u);
    let stride = size + 2u;
    let cols = max(dims.x / stride, 1u);
    let origin = vec2<f32>(f32((slot % cols) * stride + 1u), f32((slot / cols) * stride + 1u));
    let uv = (origin + clamp(aux, vec2<f32>(0.0), vec2<f32>(1.0)) * edge + 0.5) / vec2<f32>(dims);
    let c = textureSampleLevel(river_cov, river_samp, uv, 0.0).r * 255.0;
    let w = max(fwidth(c), 1.0);
    let wet = 1.0 - smoothstep(128.0 - 0.5 * w, 128.0 + 0.5 * w, c);
    return select(0.0, wet * strength, word != 0xffffffffu);
}

// The look of river water until its own look values exist (REND-060): the lit colour darkened and tinted blue-green.
fn river_tint(rgb: vec3<f32>, wet: f32) -> vec3<f32> {
    return mix(rgb, rgb * vec3<f32>(0.18, 0.32, 0.38), wet);
}

fn fs_lit_view(in: VsOut) -> LitOut {
    let wet = river_wet(in.node_index, in.aux);
    let sun = vec3<f32>(bitcast<f32>(g.mode.y), bitcast<f32>(g.mode.z), bitcast<f32>(g.mode.w));
    let up = up_at(nodes[in.node_index].up, in.local);
    let climate = tile_climate(in);
    // The fragment's one read of the fine-channel atlas, shared by the drivers and the channels (REND-079).
    let cells = atlas_cells(in);
    let drv = tile_drivers(in, cells);
    let chn = tile_channels(in, cells);
    // REND-068: the lit paths shade with the cell's bilinear texel normal, so the triangulation does not show
    let tn = tile_normal(in);
    var gd = ground_detail(in.node_index, in.local, tn, up, climate.x, climate.y, in.height - g.extra.x, drv, chn);
    let ramp = shore_ramp_at(g.extra.z, camera_distance(nodes[in.node_index].origin_rel, in.local));
    let cs = clamp(dot(normalize(gd.normal), up), 0.0, 1.0);
    let base = max(albedo_of(g.albedo, climate.x, climate.y, cs, in.height - g.extra.x, ramp), vec3<f32>(0.01));
    // The surface material function (REND-080): off, the multiplier and the roughness come back as they were.
    let ml = material_lit(in, up, tn, climate, drv, chn, gd, detail_mul(gd, g.mode.x, g.albedo, climate.x, cs, in.height - g.extra.x, ramp, base), base);
    gd.rough = ml.rough;
    gd.normal = ml.normal;
    // The direct sun term is unshadowed here: the shadow of the march applies to `sun-direct` in the shadow-apply pass (REND-051).
    // REND-091 (S-GroundTex-6 E3): direct sunlight (mode 0) takes `ml.diffuse`; the albedo view (mode 1) takes `ml.mul` without it.
    let mul = select(ml.mul, ml.mul * ml.diffuse, g.mode.x == 0u);
    var rgb = shade_lit(g.mode.x, g.albedo, gd.normal, up, climate.x, climate.y, in.height - g.extra.x, shore_ramp_at(g.extra.z, camera_distance(nodes[in.node_index].origin_rel, in.local)), sun, g.range.z) * mul;
    // The sum is clamped like the rest of the lit radiance: the scene target is f16.
    rgb = min(rgb + vec3<f32>(ground_gloss(in.node_index, in.local, gd, sun) * g.range.z), vec3<f32>(60000.0));
    rgb = river_tint(rgb, wet);
    var sunlit = g.mode.x == 0u || g.mode.x == 2u;
    if (g.mode.x == 5u) {
        // J's shadow view: a lit grey; the march's visibility is drawn over it (VIEW-054).
        rgb = vec3<f32>(0.31830988618) * g.range.z;
        sunlit = false;
    }
    if (g.mode.x >= 6u) {
        rgb = clamp(driver_colour(g.mode.x, drv, chn) * 0.31830988618 * g.range.z, vec3<f32>(0.0), vec3<f32>(60000.0));
        sunlit = false;
    }
    if (g.mode.x >= 11u && g.mode.x < 14u) {
        rgb = clamp(endpoint_colour(g.mode.x, gd.w, gd.w2, gd.normal, gd.foot) * 0.31830988618 * g.range.z, vec3<f32>(0.0), vec3<f32>(60000.0));
        sunlit = false;
    }
    // The surface material views (REND-080): the dominant material and the three largest weights.
    if (MATERIAL_VIEWS && g.mode.x >= 14u) {
        rgb = clamp(material_view_colour(in, up, tn, climate, drv, chn) * 0.31830988618 * g.range.z, vec3<f32>(0.0), vec3<f32>(60000.0));
        sunlit = false;
    }
    if (g.extra.y > 3.5) {
        rgb = stale_tint(in, rgb, g.range.z);
        sunlit = false;
    } else if (g.extra.y > 2.5) {
        rgb = region_tint(nodes[in.node_index].origin_rel.xyz + in.local, rgb, g.range.z);
        sunlit = false;
    } else if (g.extra.y > 0.5) {
        rgb = overlay_wire(in, rgb, g.range.z, g.extra.y);
        sunlit = false;
    }
    if (sunlit) {
        return LitOut(vec4<f32>(0.0, 0.0, 0.0, 1.0), vec4<f32>(rgb, 1.0));
    }
    return LitOut(vec4<f32>(rgb, 1.0), vec4<f32>(0.0));
}

// The region tint (VIEW-030): the lit colour mixed with the tint of the nearest region polygon the fragment lies in. Plain arithmetic on
// the fragment's position relative to the camera; no derivative, no planet-radius value (CON-11).
// The even-odd test of the point `q` (metres in the anchor's plane) against the `n` points of the polygon whose points start at entry
// `first` of the globals' region table: a point on the polygon's boundary is decided by the crossing rule alone (a debug tint).
fn region_inside(first: u32, n: u32, q: vec2<f32>) -> bool {
    var inside = false;
    var j = n - 1u;
    for (var i = 0u; i < n; i = i + 1u) {
        let vi = g.regions[first + i / 2u];
        let vj = g.regions[first + j / 2u];
        let pi = select(vi.xy, vi.zw, (i & 1u) == 1u);
        let pj = select(vj.xy, vj.zw, (j & 1u) == 1u);
        if ((pi.y > q.y) != (pj.y > q.y)) && (q.x < (pj.x - pi.x) * (q.y - pi.y) / (pj.y - pi.y) + pi.x) {
            inside = !inside;
        }
        j = i;
    }
    return inside;
}

// `rel` is the fragment's position relative to the camera (the node's origin plus the tile-local position), `factor` the pre-exposure.
fn region_tint(rel: vec3<f32>, rgb: vec3<f32>, factor: f32) -> vec3<f32> {
    let count = min(u32(g.regions[0].x + 0.5), 8u);
    for (var k = 0u; k < count; k = k + 1u) {
        let base = 1u + k * 37u;
        let h0 = g.regions[base];
        let h1 = g.regions[base + 1u];
        let h2 = g.regions[base + 2u];
        let h3 = g.regions[base + 3u];
        let h4 = g.regions[base + 4u];
        let d = rel - h0.xyz;
        if (abs(dot(d, h3.xyz)) > h4.y) {
            continue;
        }
        let q = vec2<f32>(dot(d, h1.xyz), dot(d, h2.xyz));
        if (dot(q, q) > h4.x) {
            continue;
        }
        if (region_inside(base + 5u, min(u32(h0.w + 0.5), 64u), q)) {
            return mix(rgb, vec3<f32>(h1.w, h2.w, h3.w) * (0.8 * factor), 0.45);
        }
    }
    return rgb;
}
"#;

/// Depth target format and test: reversed-Z `Depth32Float` with the clear value 0 (CON-12, ADR 0002), for the debug and lit paths alike.
pub(crate) const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub(crate) const DEPTH_COMPARE: wgpu::CompareFunction = wgpu::CompareFunction::Greater;

pub(crate) fn view_index(v: TerrainView) -> u32 {
    TerrainView::ALL.iter().position(|x| *x == v).expect("known view") as u32
}

/// The node records of a plan, `NODE_BYTES` each (at least one record's worth, zero-filled when the plan has no nodes), as the shader
/// indexes them with the instance index.
pub(crate) fn node_record_bytes(plan: &TerrainPlan) -> Vec<u8> {
    let mut nodes = vec![0u8; NODE_BYTES as usize * plan.nodes.len().max(1)];
    for (i, d) in plan.nodes.iter().enumerate() {
        let r = d.camera_relative_origin;
        let c = d.color.map(|v| f32::from(v) / 255.0);
        let mut floats = vec![
            r[0],
            r[1],
            r[2],
            // The quadrants of the tile the node leaves out, as bits (STRM-016): 0 for a node drawn whole, so its record is what it was.
            f32::from(!d.quadrants & 0b1111),
            c[0],
            c[1],
            c[2],
            c[3],
            d.morph_start_m,
            d.morph_end_m,
            if d.preview && d.transient_only {
                2.0
            } else if d.preview {
                1.0
            } else {
                0.0
            },
            // The level, for the stale-tile overlay (VIEW-044) 32 times the node's state on top of it (the level is under 32), and 256 times the
            // edge masks (ADR 0074: the stitched edges in the low four bits, the fine edges above them; 0 for a node with none, so its record is
            // what it was). Exact in f32 (under 2^24).
            f32::from(d.level) + 32.0 * d.state.code() as f32 + 256.0 * f32::from(d.stitch | (d.fine << 4)),
        ];
        // The ground detail anchor (LOOK-009), decided in f64 and rounded once: the integer cell of the tile origin at 1/32 m and the fraction, in the
        // otherwise unused fourth lanes of the first six grid phases (the record does not grow).
        let scaled = [d.origin.0.x, d.origin.0.y, d.origin.0.z].map(|v| v * 32.0);
        // The cell range is +-6.7e7 m (2^31 cells of 1/32 m); beyond it the cell saturates (a body that large needs a wider cell).
        let cell = scaled.map(|v| v.floor().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32);
        let frac = scaled.map(|v| (v - v.floor()).min(0.999_999) as f32);
        let o = d.origin.0;
        let len = (o.x * o.x + o.y * o.y + o.z * o.z).sqrt();
        // The surface material's break-up anchor (REND-080): the cells of `32 R d0` on the reference sphere (GEN-222's cells) and their fraction, and
        // `rho = R / |origin|`, from the plan's body radius; zeros without the material part.
        let (mcell, mfrac, rho) = match &plan.surface_material {
            Some(m) => planet_frame::surface_material::material_anchor([o.x, o.y, o.z], m.radius_m),
            None => ([0; 3], [0.0; 3], 0.0),
        };
        for (k, p) in grid_phases([d.origin.0.x, d.origin.0.y, d.origin.0.z]).into_iter().enumerate() {
            let lane = match k {
                0..=2 => f32::from_bits(cell[k] as u32),
                3..=5 => frac[k - 3],
                6..=8 => f32::from_bits(mcell[k - 6] as u32),
                _ => 0.0,
            };
            floats.extend([p[0], p[1], p[2], lane]);
        }
        // The unit up vector of the tile origin and the inverse of its distance from the planet centre (decided in f64, rounded
        // once): the shader forms up at a fragment as normalize(up + local * inv_r), which is tile-local arithmetic (CON-11).
        floats.extend([(o.x / len) as f32, (o.y / len) as f32, (o.z / len) as f32, (1.0 / len) as f32]);
        floats.extend([mfrac[0], mfrac[1], mfrac[2], rho]);
        let b = f32_bytes(&floats);
        nodes[i * NODE_BYTES as usize..(i + 1) * NODE_BYTES as usize].copy_from_slice(&b);
    }
    nodes
}

/// Counts that are deterministic on every adapter (CON-20).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TerrainStats {
    /// Draws of the frame: one per planned node on either path.
    pub draw_calls: u32,
    pub triangles: u64,
    pub vertex_bytes: u64,
    /// Draw commands encoded: one per node on the per-draw path, one per run of consecutive nodes in one buffer on the indirect
    /// path (REND-015).
    pub encoded_draws: u32,
    /// Bytes of node records written this frame (both paths).
    pub node_record_bytes: u64,
    /// Bytes of draw argument records written this frame (indirect path only).
    pub argument_bytes: u64,
    /// Bytes of tile references written this frame (compact renderer only: 16 per node).
    pub tile_ref_bytes: u64,
    /// Draws of the water pass (one per water node, per-draw submission).
    pub water_draws: u32,
    /// Nodes of this frame that have a river layer, and the nodes with a river that the plan left without one because the array was full (REND-061; never silent).
    pub river_nodes: u32,
    pub river_dropped: u32,
    /// Lake masks of this frame in the coverage atlas, and lake nodes drawn without their mask because no slot was left (REND-065; never silent).
    pub lake_masks: u32,
    pub lake_masks_dropped: u32,
    /// The cover pass of the frame (REND-096): zero when the plan has no cover part.
    pub cover: crate::cover::CoverFrameStats,
}

/// How the renderer submits the planned draws (REND-015). Both draw the same plan in the same order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawMode {
    /// One `draw_indexed` per node with its own vertex-buffer binding: the reference path and the fallback.
    PerDraw,
    /// Argument records built on the CPU from the plan, one `multi_draw_indexed_indirect` per run of nodes in one buffer.
    Indirect,
}

impl DrawMode {
    pub fn name(self) -> &'static str {
        match self {
            DrawMode::PerDraw => "per-draw",
            DrawMode::Indirect => "indirect",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "per-draw" => Ok(DrawMode::PerDraw),
            "indirect" => Ok(DrawMode::Indirect),
            other => Err(format!("unknown draw mode '{other}' (per-draw or indirect)")),
        }
    }
}

/// Per-frame buffers in a ring of `MAX_FRAMES_IN_FLIGHT` sets (the pipelining rule of STRM-016). `queue.write_buffer` is already
/// ordered on the queue timeline, so the ring is a deliberate choice that makes the rule explicit, not a requirement.
const RING: usize = 2;

/// Bytes of the globals uniform (view-projection, height range, view mode, the shading extras and the albedo table).
pub(crate) const GLOBALS_BYTES: u64 =
    96 + 16 + 16 * planet_frame::look::shading::ALBEDO_VEC4S as u64 + DETAIL_BYTES + PREVIEW_BYTES + REGION_BYTES;

/// Bytes of the ground detail block of the globals after the albedo table: the strength (one vec4) and the material curve table (LOOK-008).
pub(crate) const DETAIL_BYTES: u64 = 16
    + 16 * (planet_frame::look::materials::MATERIAL_VEC4S
        + planet_frame::look::materials::GLOSS_VEC4S
        + planet_frame::look::materials::COEF_VEC4S) as u64;

/// Entries (vec4s) of one polygon of the region table (VIEW-030): five of header, then [`planet_frame::regions::MAX_REGION_POINTS`] points
/// two to an entry.
const REGION_ENTRIES: usize = 5 + planet_frame::regions::MAX_REGION_POINTS / 2;

/// Bytes of the region table at the very end of the globals: a count entry, then [`planet_frame::regions::MAX_REGIONS`] polygons.
pub(crate) const REGION_BYTES: u64 = 16 * (1 + (REGION_ENTRIES * planet_frame::regions::MAX_REGIONS) as u64);

/// The region table of the globals (VIEW-030) for `list`: zeros (count 0) when the list is empty. The layout is the one `Globals::regions`
/// of the shader documents.
pub(crate) fn region_table(list: &planet_frame::regions::RegionList) -> Vec<u8> {
    let mut rows: Vec<u8> = Vec::with_capacity(REGION_BYTES as usize);
    let polys = &list.polys[..list.polys.len().min(planet_frame::regions::MAX_REGIONS)];
    rows.extend(f32_bytes(&[polys.len() as f32, 0.0, 0.0, 0.0]));
    for p in polys {
        let n = p.points.len().min(planet_frame::regions::MAX_REGION_POINTS);
        rows.extend(f32_bytes(&[p.anchor[0], p.anchor[1], p.anchor[2], n as f32]));
        rows.extend(f32_bytes(&[p.e1[0], p.e1[1], p.e1[2], p.tint[0]]));
        rows.extend(f32_bytes(&[p.e2[0], p.e2[1], p.e2[2], p.tint[1]]));
        rows.extend(f32_bytes(&[p.up[0], p.up[1], p.up[2], p.tint[2]]));
        rows.extend(f32_bytes(&[p.reach_sq, p.band_m, 0.0, 0.0]));
        let start = rows.len();
        for q in &p.points[..n] {
            rows.extend(f32_bytes(q));
        }
        rows.resize(start + 16 * (REGION_ENTRIES - 5), 0);
    }
    rows.resize(REGION_BYTES as usize, 0);
    rows
}

/// Bytes of the preview table at the end of the globals: [`planet_frame::preview::MAX_PREVIEW_STAMPS`] stamps of two vec4s.
pub(crate) const PREVIEW_BYTES: u64 = 32 * planet_frame::preview::MAX_PREVIEW_STAMPS as u64;

/// The preview table of the globals (REND-033) for `stamps` seen from `camera`, `radius_m` the body's: per stamp its anchor on the
/// reference sphere relative to the camera (f64 on the CPU, rounded once), its reach, amount, kind, sign and bound. The count is the
/// caller's to put in `extra.w`.
pub(crate) fn preview_table(stamps: &[planet_frame::preview::PreviewStamp], camera: planet_core::Vec3, radius_m: f64) -> Vec<u8> {
    let mut rows = Vec::with_capacity(PREVIEW_BYTES as usize);
    for s in stamps.iter().take(planet_frame::preview::MAX_PREVIEW_STAMPS) {
        let c = s.dir * radius_m - camera;
        let kind = s.kind_code();
        rows.extend(f32_bytes(&[c.x as f32, c.y as f32, c.z as f32, s.reach_m as f32]));
        rows.extend(f32_bytes(&[s.amount_m as f32, kind, f32::from(s.sign), s.max_delta_m as f32]));
    }
    rows.resize(PREVIEW_BYTES as usize, 0);
    rows
}

struct FrameSet {
    globals: wgpu::Buffer,
    nodes: wgpu::Buffer,
    args: wgpu::Buffer,
    bind: wgpu::BindGroup,
    /// One tile reference per node, and the group-1 bind group that holds them.
    refs: wgpu::Buffer,
    frame_bind: wgpu::BindGroup,
    /// The water pass's per-node records and globals (bindings 2 and 3 of the group `bind`; written only by frames with water).
    water_nodes: wgpu::Buffer,
    water_globals: wgpu::Buffer,
    /// The river coverage (bindings 4 to 6 of `bind`, REND-059): the layer of each node (`u32::MAX`: none), the array of `(cells + 1)` square 8-bit layers and its view.
    river_layers: wgpu::Buffer,
    river_array: wgpu::Texture,
    /// Whether this set's layer buffer holds layers of an earlier frame (it is cleared by the next frame without rivers, so that a plan without rivers draws as before).
    rivers_live: std::cell::Cell<bool>,
}

/// Slots of the fine-channel atlas (STRM-090): a node at levels 11 to 13 with the plane's cells takes one (11 kB each: an estimate of the node counts of a view, not measured). A plan that names more nodes drops the farthest and counts them.
pub const ATLAS_SLOTS: u32 = 1024;

/// The columns and rows of the fine-channel atlas: [`ATLAS_SLOTS`] slots in a near-square grid.
pub(crate) fn atlas_grid() -> (u32, u32) {
    let cols = (f64::from(ATLAS_SLOTS)).sqrt().ceil() as u32;
    (cols, ATLAS_SLOTS.div_ceil(cols))
}

/// The atlas texture's size: a slot is `SLOT_W` by `SLOT_H` texels.
pub(crate) fn atlas_size() -> (u32, u32) {
    let (cols, rows) = atlas_grid();
    (cols * planet_generators::channel_atlas::SLOT_W as u32, rows * planet_generators::channel_atlas::SLOT_H as u32)
}

/// The columns and rows of the river coverage atlas: [`RIVER_SLOTS`] slots in a near-square grid.
pub(crate) fn river_atlas_grid() -> (u32, u32) {
    let cols = (f64::from(RIVER_SLOTS)).sqrt().ceil() as u32;
    (cols, RIVER_SLOTS.div_ceil(cols))
}

/// Whether the river atlas of nodes of `cells` cells fits a device whose largest 2D texture is `max_dim` texels, and the size of a slot fits the node's word (8 bits).
pub(crate) fn river_atlas_fits(cells: u32, max_dim: u32) -> Result<(), String> {
    if cells + 1 > 254 {
        return Err(format!(
            "the river coverage atlas packs a slot's samples a side ({}) in 8 bits of the node word: at most 254",
            cells + 1
        ));
    }
    let (w, h) = river_atlas_size(cells);
    if w > max_dim || h > max_dim {
        return Err(format!("the river coverage atlas of {RIVER_SLOTS} slots of {} texels is {w} x {h}, over the device's {max_dim} texel limit: fewer cells a node", cells + 3));
    }
    Ok(())
}

/// The atlas texture's size for nodes of `cells` cells: a slot is `cells + 3` texels a side (the node's `cells + 1` samples and a border of one).
pub(crate) fn river_atlas_size(cells: u32) -> (u32, u32) {
    let (cols, rows) = river_atlas_grid();
    (cols * (cells + 3), rows * (cells + 3))
}

/// `codes` (`size` x `size`, row-major) inside a border of one texel that repeats the edge texels.
pub(crate) fn pad_coverage(codes: &[u8], size: usize) -> Vec<u8> {
    let stride = size + 2;
    let mut out = vec![0u8; stride * stride];
    for y in 0..stride {
        let sy = y.saturating_sub(1).min(size - 1);
        for x in 0..stride {
            let sx = x.saturating_sub(1).min(size - 1);
            out[y * stride + x] = codes[sy * size + sx];
        }
    }
    out
}

/// Slots of the river coverage atlas (REND-061): a node with a river takes one; the plan's `max_layers` is this number, the plan never drops a river for want of a slot while its nodes fit (G-RT asserts none dropped).
pub const RIVER_SLOTS: u32 = 2048;

/// A resident tile: its mesh key, its pool slot, and its conservative driver ranges for the CPU one-material planner (REND-094).
#[derive(Clone, Copy, Debug)]
struct Resident {
    key: u64,
    slot: SlotRef,
    ranges: planet_frame::one_material::TileDriverRanges,
}

fn f32_bytes(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Keep the last of each run of entries with equal `key` in the sorted `v` (the greatest write index of a place, which sorts
/// last) and return how many are kept; `v` is truncated to them.
fn dedup_places<T: Copy, K: PartialEq>(v: &mut Vec<T>, key: impl Fn(&T) -> K) -> usize {
    let mut kept = 0;
    for k in 0..v.len() {
        if k + 1 < v.len() && key(&v[k + 1]) == key(&v[k]) {
            continue;
        }
        v[kept] = v[k];
        kept += 1;
    }
    v.truncate(kept);
    kept
}

/// How a frame's tile writes reach the queue (REND-016, STRM-006): `PerSlot` is the reference (one `write_buffer` or
/// `write_texture` call per compact slot), `Batched` collects the frame's compact tiles and writes each
/// run of adjacent slots with one call. Both leave identical pool contents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UploadMode {
    PerSlot,
    #[default]
    Batched,
}

impl UploadMode {
    pub fn name(self) -> &'static str {
        match self {
            UploadMode::PerSlot => "per-slot",
            UploadMode::Batched => "batched",
        }
    }

    pub fn parse(s: &str) -> Option<UploadMode> {
        match s {
            "per-slot" => Some(UploadMode::PerSlot),
            "batched" => Some(UploadMode::Batched),
            _ => None,
        }
    }
}

/// What the tile writes cost so far (cumulative; REND-016): queue calls (`write_buffer` and `write_texture`; each is one staging
/// allocation and one copy command) and the bytes handed to them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UploadCounters {
    pub write_calls: u64,
    pub staging_bytes: u64,
}

/// The frame thread's time in the tile writes so far (cumulative, recorded only: no decision reads it): `total` in
/// [`TerrainRenderer::upload_tiles_at`], of which `queue` in the queue calls (`write_buffer`, `write_texture`) and the rest staging
/// (conversion, sorting, packing). Where a frame's upload time goes, once the bytes are known not to be it (REND-018).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UploadTimes {
    pub total: std::time::Duration,
    pub queue: std::time::Duration,
}

/// The buffers a frame's tile writes are staged in (REND-018): kept by the renderer and reused, so that after the first frames
/// of a size a batch allocates nothing on the frame thread (a heap shared with the generation threads is where a frame's time
/// would vary with their load). Every vector is cleared, never freed, between batches; [`TerrainRenderer::batch_scratch_capacity`]
/// is what tests watch.
#[derive(Default)]
struct BatchScratch {
    /// Whether a batch is being collected (`upload_tiles_at`).
    open: bool,
    /// The slots of the batch's compact tiles (GEN-025), one after the other, `tile_bytes` each.
    texels: Vec<u8>,
    /// Per compact tile in collection order: its block, its slot within the block and the offset of its slot bytes in `texels`.
    tiles: Vec<(usize, u32, usize)>,
    /// The slot writes sorted by place (the index of the write in `tiles` last, so that the last write of a place is the last
    /// of its equals).
    texel_order: Vec<(usize, u32, u32)>,
    /// The bytes of one run of adjacent slots.
    run: Vec<u8>,
}

impl BatchScratch {
    fn capacity(&self) -> usize {
        self.texels.capacity() + self.tiles.capacity() + self.texel_order.capacity() + self.run.capacity()
    }
}

/// Where the CPU time of [`TerrainRenderer::render`] went, milliseconds (the frames log's phase columns): building the node records, writing them,
/// the tile references and the draw arguments, recording the passes, and submitting. The rest of `cpu_ms` (uniforms, pass preparation) is the remainder.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CpuPhases {
    pub node_build_ms: f64,
    pub node_write_ms: f64,
    pub refs_ms: f64,
    pub encode_ms: f64,
    pub submit_ms: f64,
}

/// Per-frame timings of [`TerrainRenderer::render`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameTiming {
    /// The phases of `cpu_ms`.
    pub cpu_phases: CpuPhases,
    /// CPU time to update uniforms, record and submit, milliseconds.
    pub cpu_ms: f64,
    /// Wall time from the start of the call until the GPU finished the frame, milliseconds.
    pub total_ms: f64,
    /// GPU time of the render pass from timestamp queries, when the device supports them.
    pub gpu_ms: Option<f64>,
    /// GPU time of the water pass (the scene copy is outside it), when the frame drew water and timestamps are supported.
    pub water_gpu_ms: Option<f64>,
    /// The GPU time of every pass the frame ran (REND-028): terrain, water, the atmosphere's products and composite, the exposure
    /// passes and the tone map, the scene copy, and the frame's GPU span.
    pub passes: crate::gpu_timing::PassTimes,
}
/// Terrain renderer with persistent resources: pipelines, uniform buffers, the pool of compact blocks and render targets are
/// created once, so a frame only writes a few small buffers and records the draws. `execute_terrain_tiles` is the one-shot wrapper.
pub struct TerrainRenderer {
    /// The preview stamps of the edit in flight and the body's radius (REND-033), written into the globals of each frame.
    preview: (Vec<planet_frame::preview::PreviewStamp>, f64),
    /// How many of the first stamps of `preview` are the delta of an edit in flight; the rest are the transient preview (VIEW-036).
    preview_delta_len: usize,
    /// The region polygons of the overlay (VIEW-030), written into the globals of the frames that show it.
    regions: planet_frame::regions::RegionList,
    /// The scale references of the frames (REND-036): drawn into the terrain pass of the lit frames, with the terrain's depth.
    scale_refs: Vec<planet_frame::scalerefs::RefBox>,
    size: (u32, u32),
    cells: u32,
    bgl: wgpu::BindGroupLayout,
    /// The per-frame buffers, used round robin: `ring[frame % RING]`.
    ring: Vec<FrameSet>,
    /// The fine-channel atlas (binding 7 of every ring set's group 0, STRM-090) and its view: the slots the plans wrote; a node's slot word is in its tile reference.
    atlas: wgpu::Texture,
    atlas_view: wgpu::TextureView,
    /// The planet's rain map (REND-097) and the key and the cells of the map it holds.
    rain: wgpu::Texture,
    rain_view: wgpu::TextureView,
    rain_resident: Option<(u64, u32)>,
    /// The surface material table (binding 10 of every ring set's group 0, REND-080) and the bytes last written to it (written when a plan's differ).
    material: wgpu::Buffer,
    material_bytes: Vec<u8>,
    /// The ground textures (bindings 8, 9, 11 and 12, REND-090): the pack given at creation (the app's `--ground-pack`), or 1 x 1 arrays.
    ground: crate::groundpack::GroundTex,
    /// The shadow pass (REND-050), once enabled, and the frame's data for it (set by the app).
    shadow: Option<crate::shadow_path::ShadowPath>,
    shadow_frame: Option<crate::shadow_path::ShadowFrame>,
    /// Tiles the shadow pass found not resident in its last frame.
    shadow_unresident: Vec<planet_core::TileId>,
    /// Tiles placed since the app last asked (kept only while the shadow pass is enabled): the clipmap plan refreshes them.
    placed_log: Vec<planet_core::TileId>,
    node_capacity: usize,
    draw_mode: DrawMode,
    indices: wgpu::Buffer,
    index_count: u32,
    /// Terrain tiles live in pooled fixed-size slots (STRM-006, ADR 0033 point 3): a few large storage-buffer blocks, one slot per
    /// tile. `pool` is the configuration whose `allocated_bytes` bound what this renderer allocates.
    pool: PoolConfig,
    /// Placement of `upload_tile`: slots handed out lowest first, reused after the frames in flight retire.
    pools: SlotPools,
    /// Resident tiles: mesh key and slot.
    tiles: HashMap<planet_core::TileId, Resident>,
    /// The compact pipeline, the blocks of the pool (allocated on first use) and their bind group layouts.
    compact: CompactGpu,
    /// The tile each occupied slot holds.
    owners: HashMap<SlotRef, planet_core::TileId>,
    /// Most nodes the node record buffer may hold.
    max_nodes: usize,
    /// Frames rendered; the clock of the slot retirement.
    frame: u64,
    color: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    timing: Option<TimingResources>,
    /// Bytes of tile slots uploaded so far.
    pub uploaded_bytes: u64,
    upload_mode: UploadMode,
    upload_counters: UploadCounters,
    upload_times: UploadTimes,
    /// The staging buffers of the tile writes, reused from frame to frame (REND-018).
    scratch: BatchScratch,
    /// Frames the GPU has finished, counted by the queue's completion callbacks (they run when the device is polled).
    retired: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// Submissions of the frames not yet seen finished, oldest first.
    in_flight: std::collections::VecDeque<wgpu::SubmissionIndex>,
    /// Long-lived GPU objects created so far (REND-013).
    init: InitCounts,
    /// Which parts of the renderer a submission has used so far (REND-017).
    used: UseMasks,
    /// The lit path (ADR 0042): None until [`enable_lit`](TerrainRenderer::enable_lit).
    lit: Option<LitGpu>,
    /// Pipelines and targets made by `enable_lit` (zero before it): fixed once enabled, so no lit frame creates one (REND-017).
    lit_objects: u32,
    /// The measurement build of the lit shader (REND-044); `Product` unless a measurement scene sets another.
    measure_variant: MeasureVariant,
    /// The water pass (ADR 0041, ADR 0042 point 2): None until [`enable_water`](TerrainRenderer::enable_water).
    water: Option<WaterGpu>,
    /// The cover pass (REND-096): None until [`enable_cover`](TerrainRenderer::enable_cover); resident placement cells by key.
    cover: Option<crate::cover::CoverRenderer>,
    /// The queue of resident-cell changes the app makes (REND-096): applied before the frame is recorded; the first change enables the cover pass.
    cover_inbox: crate::cover::CoverInbox,
    /// The body the atmosphere was enabled for: a resize makes the atmosphere path again over the new targets.
    atmosphere_body: Option<planet_frame::look::atmosphere::Atmosphere>,
}

/// The lit path's terrain pipelines (HDR target, `fs_lit`) and its post chain.
struct LitGpu {
    path: LitPath,
    pipeline: wgpu::RenderPipeline,
    /// The same for the nodes drawn over some quadrants (STRM-016): the cut is on.
    pipeline_cut: wgpu::RenderPipeline,
    /// The terrain pipeline of the frames that have an atmosphere (`fs_lit_atmo`, the tables in group 3).
    atmosphere_pipeline: Option<wgpu::RenderPipeline>,
    atmosphere_pipeline_cut: Option<wgpu::RenderPipeline>,
    /// The same pipelines with the surface material function compiled in (REND-080; whole, cut), made on the first frame whose plan carries the part: a
    /// default frame runs the pipelines above, which leave the function out.
    /// SPIKE-161 (a): with the views flag they were made with (a plan drawing a material view has its own pipelines).
    /// SPIKE-161 (b): and the key of the generated `sm_mean` (0 for the loop's).
    material: Option<(bool, u64, (wgpu::RenderPipeline, wgpu::RenderPipeline))>,
    atmosphere_material: Option<(bool, u64, (wgpu::RenderPipeline, wgpu::RenderPipeline))>,
    /// The scale references pass (REND-036).
    refs: crate::refs::RefPass,
}

/// The pipeline-overridable constants of the fragment stage of the pipelines made for nodes drawn over some quadrants.
const CUT_CONSTANTS: [(&str, f64); 1] = [("CUT_QUADRANTS", 1.0)];
/// The same for the lit pipelines with the surface material function compiled in (REND-080), whole and cut.
const MATERIAL_CONSTANTS: [(&str, f64); 1] = [("SURFACE_MATERIAL", 1.0)];
const MATERIAL_CUT_CONSTANTS: [(&str, f64); 2] = [("CUT_QUADRANTS", 1.0), ("SURFACE_MATERIAL", 1.0)];
/// SPIKE-161 (a): the material pipelines of a plan that draws a material view (modes 14 and 15) compile the views' branch in.
const MATERIAL_VIEW_CONSTANTS: [(&str, f64); 2] = [("SURFACE_MATERIAL", 1.0), ("MATERIAL_VIEWS", 1.0)];
const MATERIAL_VIEW_CUT_CONSTANTS: [(&str, f64); 3] = [("CUT_QUADRANTS", 1.0), ("SURFACE_MATERIAL", 1.0), ("MATERIAL_VIEWS", 1.0)];

fn fragment_options(cut: bool) -> wgpu::PipelineCompilationOptions<'static> {
    wgpu::PipelineCompilationOptions { constants: if cut { &CUT_CONSTANTS } else { &[] }, ..Default::default() }
}

/// The fragment options of a lit pipeline: the cut, and the surface material function compiled in or left out (REND-080).
fn lit_fragment_options(cut: bool, material: bool, views: bool) -> wgpu::PipelineCompilationOptions<'static> {
    let constants: &'static [(&'static str, f64)] = match (cut, material, views) {
        (false, false, _) => &[],
        (true, false, _) => &CUT_CONSTANTS,
        (false, true, false) => &MATERIAL_CONSTANTS,
        (true, true, false) => &MATERIAL_CUT_CONSTANTS,
        (false, true, true) => &MATERIAL_VIEW_CONSTANTS,
        (true, true, true) => &MATERIAL_VIEW_CUT_CONSTANTS,
    };
    wgpu::PipelineCompilationOptions { constants, ..Default::default() }
}

/// How often the renderer created its long-lived GPU objects (REND-013, REND-016): after construction and
/// [`warm_up`](TerrainRenderer::warm_up) a script whose first frames fit the warmed blocks and ring leaves every counter where it
/// was, so no frame pays for a one-time initialisation. Demand growth (a second block, a plan beyond the ring) counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InitCounts {
    /// Render pipelines created (1 for the vertex format, 2 with the compact format).
    pub pipelines: u32,
    /// Pool allocations: the vertex pool, blocks of the vertex-format main pool, compact blocks.
    pub pool_allocations: u32,
    /// Builds of the per-frame ring (the first one counts).
    pub ring_builds: u32,
}

/// Sets in the per-frame ring: the number of distinct sets of buffers and bind groups the first frames use (REND-017).
pub const RING_SETS: u32 = RING as u32;

/// Which parts of the renderer a submission has already drawn with, as masks.
#[derive(Clone, Copy, Debug, Default)]
struct UseMasks {
    ring: u8,
    pipelines: u8,
    timestamps: bool,
    modes: u8,
    /// Bit 0: a lit frame was recorded; bit 1: a lit frame with the atmosphere was.
    lit: u8,
    waited: u32,
}

/// How many distinct parts of the renderer have been used by a submission so far (REND-017): the lazy work of the driver and of
/// wgpu for each happens at its first use, so a part used for the first time inside a measured frame makes that frame wait on the
/// GPU. [`warm_up`](TerrainRenderer::warm_up) uses every part a scene's first frames use, in one waited submission, and later
/// frames add nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FirstUse {
    /// Sets of the per-frame ring a frame has been recorded with (of [`RING_SETS`]).
    pub ring_sets: u32,
    /// Pipelines that have drawn (1 for the vertex format, 2 with the compact format once both drew).
    pub pipelines: u32,
    /// 1 once a pass with timestamp queries has run (adapters that support them), else 0.
    pub timestamp_passes: u32,
    /// Draw modes used: per-draw and indirect each count once.
    pub draw_modes: u32,
    /// Lit variants recorded: a lit frame and a lit frame with the atmosphere each count once ([`warm_up_lit`](TerrainRenderer::warm_up_lit)).
    pub lit_variants: u32,
    /// Submissions the renderer waited for to completion by itself before returning (the warm-up's).
    pub waited_submissions: u32,
}

/// Nodes the ring holds after [`warm_up`](TerrainRenderer::warm_up) (capped by the share's node-record bytes): above the node
/// count of the dive's plans, about 1 MiB of buffers.
pub const WARM_NODES: usize = 2048;

struct TimingResources {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
}

impl TerrainRenderer {
    /// [`TerrainRenderer::set_preview`] for the preview of a frame's draw plan (REND-033): call before submitting it.
    pub fn set_preview_of(&mut self, draw: &planet_frame::pipeline::DrawPlan) {
        self.set_preview(&draw.preview, draw.preview_radius_m);
        self.preview_delta_len = draw.preview_delta_len.min(self.preview.0.len());
    }

    /// Set the preview stamps drawn on the nodes flagged `preview` (REND-033; `DrawPlan::preview`) and the radius of the body they lie on. An
    /// empty list ends the preview: the vertex stage is then not entered and the frame is the frame of a build without it.
    pub fn set_preview(&mut self, stamps: &[planet_frame::preview::PreviewStamp], radius_m: f64) {
        self.preview = (stamps.iter().copied().take(planet_frame::preview::MAX_PREVIEW_STAMPS).collect(), radius_m);
        // All of them are the delta's (no node is transient-only without a draw plan that says so).
        self.preview_delta_len = self.preview.0.len();
    }

    /// Set the region polygons the regions overlay tints the terrain with (VIEW-030; `planet_frame::regions::region_list`, decided by the
    /// app for this frame's camera). They are read only by a frame whose lit plan has the overlay `Regions`.
    pub fn set_regions(&mut self, regions: &planet_frame::regions::RegionList) {
        self.regions = regions.clone();
    }

    /// Set the scale references (REND-036; `planet_frame::scalerefs::drop_references`, decided by the app) the lit frames draw. An empty list
    /// draws none.
    pub fn set_scale_refs(&mut self, boxes: &[planet_frame::scalerefs::RefBox]) {
        if self.scale_refs != boxes {
            self.scale_refs = boxes.to_vec();
        }
    }

    /// Build the shadow pass (REND-050): the clipmap of `texels` per level edge and `levels` levels, the coarse cube and the resolve targets,
    /// for a body of radius `radius_m`. Lit frames with a shadow frame set then run it after the terrain pass.
    pub fn enable_shadow(&mut self, ctx: &GpuContext, texels: u32, levels: usize, radius_m: f64) {
        self.shadow = Some(crate::shadow_path::ShadowPath::new(ctx, texels, levels, self.cells, radius_m));
    }

    /// Give the next frame's shadow pass its data (the plan, the preview, the camera and the sun). The frame is used once: a lit frame
    /// drawn without a new one runs no shadow pass.
    pub fn set_shadow_frame(&mut self, frame: crate::shadow_path::ShadowFrame) {
        self.shadow_frame = Some(frame);
    }

    /// End the shadow pass: lit frames draw as before.
    pub fn clear_shadow_frame(&mut self) {
        self.shadow_frame = None;
    }

    /// The tiles placed (uploaded or replaced) since the last call, while the shadow pass is enabled: the app hands them to the clipmap
    /// planner as refreshed.
    pub fn take_placed_tiles(&mut self) -> Vec<planet_core::TileId> {
        std::mem::take(&mut self.placed_log)
    }

    /// The tiles the shadow pass found not resident in its last frame (the gather's blocks and the cube's floor tiles).
    pub fn shadow_unresident(&self) -> &[planet_core::TileId] {
        &self.shadow_unresident
    }

    /// Time the shadow passes with GPU timestamps from the next frame on (the REND-052 frame scene); false without the pass or the queries.
    pub fn enable_shadow_timing(&mut self, ctx: &GpuContext) -> bool {
        self.shadow.as_mut().is_some_and(|s| s.enable_timing(ctx))
    }

    /// The GPU milliseconds of each shadow resolve pass of the last frame that ran it ([`crate::resolve::RESOLVE_PASS_NAMES`] order).
    pub fn shadow_pass_ms(&self, ctx: &GpuContext) -> Option<[f64; 5]> {
        self.shadow.as_ref().and_then(|s| s.pass_ms(ctx))
    }

    /// How many frames the shadow pass has run (tests).
    pub fn shadow_frames_run(&self) -> u32 {
        self.shadow.as_ref().map_or(0, |s| s.frames_run())
    }

    /// How many half-resolution marches of the last shadow frame crossed a clipmap cell that changed this frame or the last (tests).
    pub fn shadow_changed_pixels(&self, ctx: &GpuContext) -> Option<usize> {
        self.shadow.as_ref().map(|s| s.changed_pixels(ctx))
    }

    /// The resolved shadow visibility of the last frame that ran the shadow pass, `width * height` values in [0, 1].
    pub fn read_shadow(&self, ctx: &GpuContext) -> Option<Vec<f32>> {
        self.shadow.as_ref().map(|s| s.read_visibility(ctx))
    }

    /// A renderer with the mid tier's terrain share (ADR 0033: 2 GiB, a ceiling counted in slots: 15 blocks, 183,555 slots at cells
    /// 32). Slots are reusable one frame after their release (the renderer finishes a frame before it returns).
    pub fn new(ctx: &GpuContext, size: (u32, u32), cells: u32) -> Self {
        Self::with_frames_in_flight(ctx, size, cells, 1)
    }

    /// [`new`](TerrainRenderer::new) for a loop that keeps up to `frames_in_flight` frames in flight (STRM-016): a released slot is
    /// reusable that many frames later, so no frame that may still read it is running.
    pub fn with_frames_in_flight(ctx: &GpuContext, size: (u32, u32), cells: u32, frames_in_flight: u64) -> Self {
        Self::with_frames_in_flight_and_ground(ctx, size, cells, frames_in_flight, None)
    }

    /// [`with_frames_in_flight`](TerrainRenderer::with_frames_in_flight) with the ground texture pack bound (REND-090, REND-091): the pack of
    /// the app's `--ground-pack`, fixed for the renderer's life; none binds the 1 x 1 arrays.
    pub fn with_frames_in_flight_and_ground(
        ctx: &GpuContext,
        size: (u32, u32),
        cells: u32,
        frames_in_flight: u64,
        ground: Option<&crate::groundpack::GroundPack>,
    ) -> Self {
        let pool = planet_frame::pool::tier_compact_pool(Tier::Mid, cells, frames_in_flight)
            .unwrap_or_else(|e| panic!("terrain pools for cells {cells}: {e}"));
        Self::with_pools_and_ground(ctx, size, cells, pool, ground)
    }

    /// A renderer whose pool follows `pool` (a tier's share, or a small one for tests): storage-buffer blocks of compact slots (header,
    /// climate block and texels, GEN-025; REND-016, ADR 0033). `pool` comes from `planet_frame::pool::compact_format_pool` (or a
    /// small one for tests): its slot is the slot of one tile and its block is one storage buffer.
    pub fn with_pools(ctx: &GpuContext, size: (u32, u32), cells: u32, pool: PoolConfig) -> Self {
        Self::with_pools_and_ground(ctx, size, cells, pool, None)
    }

    /// [`with_pools`](TerrainRenderer::with_pools) with the ground texture pack bound (REND-090, REND-091), fixed for the renderer's life.
    pub fn with_pools_and_ground(
        ctx: &GpuContext,
        size: (u32, u32),
        cells: u32,
        pool: PoolConfig,
        ground: Option<&crate::groundpack::GroundPack>,
    ) -> Self {
        assert_eq!(
            pool.slot_bytes,
            planet_generators::compact::slot_bytes(cells),
            "the pool slot is not the compact slot of {cells} cells"
        );
        if let Err(why) = river_atlas_fits(cells, ctx.device.limits().max_texture_dimension_2d) {
            panic!("{why}");
        }
        Self::build(ctx, size, cells, pool, ground)
    }

    fn build(ctx: &GpuContext, size: (u32, u32), cells: u32, pool: PoolConfig, ground: Option<&crate::groundpack::GroundPack>) -> Self {
        use wgpu::util::DeviceExt;
        let device = &ctx.device;
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let target = |label, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let color = target(
            "terrain-color",
            format,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        // The atmosphere's composite reads the depth (TEXTURE_BINDING); the debug path still discards it.
        let depth = target("terrain-depth", DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        let (color_view, depth_view) = (color.create_view(&Default::default()), depth.create_view(&Default::default()));
        // The share's node-record bytes bound the ring: per node a record, an argument record and a tile reference in each of the
        // RING sets.
        let per_node = NODE_BYTES + DRAW_RECORD_BYTES + REF_BYTES;
        let fixed = RING as u64 * GLOBALS_BYTES;
        let max_nodes = (pool.node_record_bytes.saturating_sub(fixed) / (RING as u64 * per_node)) as usize;
        let node_capacity = 256.min(max_nodes.max(1));
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("terrain-bgl"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, wgpu::BufferBindingType::Storage { read_only: true }),
                entry(2, wgpu::BufferBindingType::Storage { read_only: true }),
                entry(3, wgpu::BufferBindingType::Uniform),
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                // The fine-channel atlas (STRM-090): read with `textureLoad` only (no sampler, the shader mixes in metres), so the texture need not be filterable.
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // The surface material table (REND-080): a uniform the fragment stage reads (no new storage buffer).
                wgpu::BindGroupLayoutEntry {
                    binding: 10,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // The ground textures (REND-090): albedo + height, BC7 sRGB or Rgba8UnormSrgb, one layer per set.
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                // The normal's direction x, y (REND-090): BC5 or Rg8Unorm.
                wgpu::BindGroupLayoutEntry {
                    binding: 9,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                // The ground textures' sampler (REND-090): filtering, repeat, trilinear.
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                // The planet's rain map (REND-097): R16Float, one layer a cube face, read with `textureLoad` only.
                wgpu::BindGroupLayoutEntry {
                    binding: 16,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                // Roughness and L (REND-090): BC5 or Rg8Unorm.
                wgpu::BindGroupLayoutEntry {
                    binding: 12,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let compact_gpu = Self::make_compact(ctx, &bgl, format, cells, &pool);
        // The fine-channel atlas (STRM-090), one texture for the ring: a slot written by one frame is read by the next, and a queue write is ordered between the submits. `ATLAS_SLOTS` slots of `SLOT_W` by `SLOT_H` Rgba8 texels in a grid
        // of columns; zero (alpha 0: no value) until a plan writes a slot.
        let (atlas_w, atlas_h) = atlas_size();
        let atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("channel-atlas"),
            size: wgpu::Extent3d { width: atlas_w, height: atlas_h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let atlas_view = atlas.create_view(&wgpu::TextureViewDescriptor::default());
        // The surface material table (REND-080), one uniform for the ring like the atlas; zeros (no table, the function off) until a plan carries one.
        let material = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("surface-material"),
            size: crate::material::MATERIAL_TABLE_BYTES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ground = crate::groundpack::GroundTex::new(device, &ctx.queue, ground);
        // The rain map's texture (REND-097) is made once at its largest, so a map that arrives or changes is a write and no bind group is rebuilt.
        let rain_edge = planet_generators::rain_map::RAIN_MAP_CELLS + 1;
        let rain = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rain-map"),
            size: wgpu::Extent3d { width: rain_edge, height: rain_edge, depth_or_array_layers: 6 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let rain_view =
            rain.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let ring = Self::make_ring(device, &bgl, node_capacity, &compact_gpu, cells, &atlas_view, &rain_view, &material, &ground);
        let index_data = grid_indices(cells);
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("terrain-indices"),
            contents: &index_data.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>(),
            usage: wgpu::BufferUsages::INDEX,
        });
        let timing = ctx.timestamps_supported().then(|| TimingResources {
            queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("terrain-timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count: crate::gpu_timing::PASS_QUERIES,
            }),
            resolve: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("timestamp-resolve"),
                size: crate::gpu_timing::PASS_QUERY_BYTES,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            readback: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("timestamp-readback"),
                size: crate::gpu_timing::PASS_QUERY_BYTES,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
        });
        Self {
            preview: (Vec::new(), 0.0),
            preview_delta_len: 0,
            regions: planet_frame::regions::RegionList::default(),
            scale_refs: Vec::new(),
            size,
            cells,
            bgl,
            ring,
            atlas,
            atlas_view,
            rain,
            rain_view,
            rain_resident: None,
            material,
            material_bytes: Vec::new(),
            ground,
            shadow: None,
            shadow_frame: None,
            shadow_unresident: Vec::new(),
            placed_log: Vec::new(),
            node_capacity,
            draw_mode: ctx.default_draw_mode(),
            indices,
            index_count: index_data.len() as u32,
            pools: pool.slot_pools(),
            tiles: HashMap::new(),
            compact: compact_gpu,
            owners: HashMap::new(),
            max_nodes,
            frame: 0,
            pool,
            color,
            color_view,
            depth_view,
            timing,
            uploaded_bytes: 0,
            upload_mode: ctx.default_upload_mode(),
            upload_counters: UploadCounters::default(),
            upload_times: UploadTimes::default(),
            scratch: BatchScratch::default(),
            retired: Default::default(),
            in_flight: Default::default(),
            init: InitCounts { pipelines: 1, pool_allocations: 0, ring_builds: 1 },
            used: UseMasks::default(),
            lit: None,
            lit_objects: 0,
            measure_variant: MeasureVariant::Product,
            water: None,
            cover: None,
            cover_inbox: Default::default(),
            atmosphere_body: None,
        }
    }

    /// The compact pipeline and (empty) block table.
    fn make_compact(
        ctx: &GpuContext,
        bgl0: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        cells: u32,
        pool: &PoolConfig,
    ) -> CompactGpu {
        let device = &ctx.device;
        assert!(
            pool.block_slots > 0 && pool.slot_bytes * u64::from(pool.block_slots) <= planet_frame::pool::COMPACT_BLOCK_BYTES,
            "a block of {} slots of {} B is over the {} B a storage binding holds",
            pool.block_slots,
            pool.slot_bytes,
            planet_frame::pool::COMPACT_BLOCK_BYTES
        );
        let source = compact_terrain_shader(cells);
        crate::shaderdump::dump("terrain-compact", &source);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("terrain-compact"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        // The tile references and the block are read by the fragment stage too (the climate block of the slot, ADR 0039, GEN-025).
        let storage = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let bgl_frame =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("compact-frame-bgl"), entries: &[storage(0)] });
        let bgl_block =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("compact-block-bgl"), entries: &[storage(0)] });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("compact-layout"),
            bind_group_layouts: &[Some(bgl0), Some(&bgl_frame), Some(&bgl_block)],
            immediate_size: 0,
        });
        // The pipeline of the whole nodes, and the one of the nodes drawn over some quadrants (STRM-016): the same shader with the cut on.
        let make = |cut: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(if cut { "compact-pipeline-cut" } else { "compact-pipeline" }),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: fragment_options(cut),
                    targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                }),
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                // Reversed-Z (ADR 0002): near = 1, far = 0, so the test is Greater and the clear value 0.
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(DEPTH_COMPARE),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let (pipeline, pipeline_cut) = (make(false), make(true));
        CompactGpu {
            pipeline,
            pipeline_cut,
            bgl_frame,
            bgl_block,
            blocks: Vec::new(),
            block_bytes: pool.slot_bytes * u64::from(pool.block_slots),
        }
    }

    /// The bind group of the terrain pass (group 0) over a ring set's buffers.
    #[allow(clippy::too_many_arguments)]
    fn make_bind(
        device: &wgpu::Device,
        bgl: &wgpu::BindGroupLayout,
        buffers: [&wgpu::Buffer; 4],
        river: (&wgpu::Buffer, &wgpu::TextureView, &wgpu::Sampler),
        atlas_view: &wgpu::TextureView,
        rain_view: &wgpu::TextureView,
        material: &wgpu::Buffer,
        ground: &crate::groundpack::GroundTex,
    ) -> wgpu::BindGroup {
        let [globals, nodes, water_nodes, water_globals] = buffers;
        let (river_layers, river_view, river_sampler) = river;
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("terrain-bind"),
            layout: bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: nodes.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: water_nodes.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: water_globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: river_layers.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(river_view) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(river_sampler) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(atlas_view) },
                wgpu::BindGroupEntry { binding: 16, resource: wgpu::BindingResource::TextureView(rain_view) },
                wgpu::BindGroupEntry { binding: 10, resource: material.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&ground.views[0]) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&ground.views[1]) },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::Sampler(&ground.sampler) },
                wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(&ground.views[2]) },
            ],
        })
    }

    /// The ring of per-frame buffers for plans of up to `capacity` nodes.
    #[allow(clippy::too_many_arguments)]
    fn make_ring(
        device: &wgpu::Device,
        bgl: &wgpu::BindGroupLayout,
        capacity: usize,
        compact: &CompactGpu,
        cells: u32,
        atlas_view: &wgpu::TextureView,
        rain_view: &wgpu::TextureView,
        material: &wgpu::Buffer,
        ground: &crate::groundpack::GroundTex,
    ) -> Vec<FrameSet> {
        let river_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("river-sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        (0..RING)
            .map(|_| {
                let buffer = |label, size, usage| {
                    device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
                };
                let globals = buffer("globals", GLOBALS_BYTES, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
                let nodes = buffer("nodes", NODE_BYTES * capacity as u64, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST);
                let args =
                    buffer("draw-args", DRAW_RECORD_BYTES * capacity as u64, wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST);
                let water_nodes = buffer(
                    "water-nodes",
                    planet_frame::look::water::NODE_RECORD_BYTES * capacity as u64,
                    wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                );
                let water_globals = buffer(
                    "water-globals",
                    planet_frame::look::water::GLOBALS_BYTES,
                    wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                );
                // No node has a river until a plan says so: every layer index is `u32::MAX`.
                let river_layers = wgpu::util::DeviceExt::create_buffer_init(
                    device,
                    &wgpu::util::BufferInitDescriptor {
                        label: Some("river-layers"),
                        contents: &vec![0xffu8; 4 * capacity.max(1)],
                        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    },
                );
                // The coverage atlas (REND-061): `RIVER_SLOTS` slots of `(cells + 1)` texels a side, each inside a one-texel border, in a grid of columns.
                let (atlas_w, atlas_h) = river_atlas_size(cells);
                let river_array = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("river-coverage"),
                    size: wgpu::Extent3d { width: atlas_w, height: atlas_h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::R8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                let river_view = river_array.create_view(&wgpu::TextureViewDescriptor::default());
                let bind = Self::make_bind(
                    device,
                    bgl,
                    [&globals, &nodes, &water_nodes, &water_globals],
                    (&river_layers, &river_view, &river_sampler),
                    atlas_view,
                    rain_view,
                    material,
                    ground,
                );
                let refs = buffer("tile-refs", REF_BYTES * capacity as u64, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST);
                let frame_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("compact-frame-bind"),
                    layout: &compact.bgl_frame,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: refs.as_entire_binding() }],
                });
                FrameSet {
                    globals,
                    nodes,
                    args,
                    bind,
                    refs,
                    frame_bind,
                    water_nodes,
                    water_globals,
                    river_layers,
                    river_array,
                    rivers_live: std::cell::Cell::new(false),
                }
            })
            .collect()
    }

    /// Enable the lit path (ADR 0042 point 1): create the `Rgba16Float` scene target, the exposure buffers and compute pipelines,
    /// the tone-map pipeline and the terrain pipeline that writes the scene target. Call it before the frames that are measured
    /// (REND-017); a plan with a [`LitPlan`](planet_frame::look::LitPlan) then draws through it, and the debug path is untouched.
    pub fn enable_lit(&mut self, ctx: &GpuContext) {
        if self.lit.is_some() {
            return;
        }
        let (pipeline, pipeline_cut) = self.lit_terrain_pipelines(ctx, false, false, None);
        let path = LitPath::new(ctx, self.size);
        // The scene target, `sun-direct` and its apply pipeline, the exposure buffers, three post pipelines and the terrain pipelines (whole nodes, nodes over some quadrants).
        self.lit_objects = 1 + 1 + 3 + 2 + 1 + 2 + 1;
        let refs = crate::refs::RefPass::new(ctx);
        self.lit = Some(LitGpu {
            path,
            pipeline,
            pipeline_cut,
            atmosphere_pipeline: None,
            atmosphere_pipeline_cut: None,
            material: None,
            atmosphere_material: None,
            refs,
        });
    }

    /// The terrain's lit pipelines without the atmosphere (whole nodes, nodes over some quadrants), with the surface material function compiled in when
    /// `material` (REND-080) or left out.
    fn lit_terrain_pipelines(
        &self,
        ctx: &GpuContext,
        material: bool,
        views: bool,
        gen: Option<&[u8]>,
    ) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
        let device = &ctx.device;
        let hdr = crate::lit::HDR_FORMAT;
        let depth = wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(DEPTH_COMPARE),
            stencil: Default::default(),
            bias: Default::default(),
        };
        // The scene target and `sun-direct` (REND-051).
        let targets = [
            Some(wgpu::ColorTargetState { format: hdr, blend: None, write_mask: wgpu::ColorWrites::ALL }),
            Some(wgpu::ColorTargetState { format: hdr, blend: None, write_mask: wgpu::ColorWrites::ALL }),
        ];
        let c = &self.compact;
        let mut lit_source = compact_terrain_shader(self.cells);
        if let Some(t) = gen {
            lit_source = crate::material::with_generated_sm_mean(&lit_source, t);
        }
        if material && self.ground.pack.is_some() {
            lit_source = ground_sets_source(lit_source);
        }
        crate::shaderdump::dump("terrain-compact-lit", &lit_source);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("terrain-compact-lit"),
            source: wgpu::ShaderSource::Wgsl(lit_source.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("compact-lit-layout"),
            bind_group_layouts: &[Some(&self.bgl), Some(&c.bgl_frame), Some(&c.bgl_block)],
            immediate_size: 0,
        });
        let make = |cut: bool| {
            let label = match (cut, material) {
                (false, false) => "compact-lit-pipeline",
                (true, false) => "compact-lit-pipeline-cut",
                (false, true) => "compact-lit-material-pipeline",
                (true, true) => "compact-lit-material-pipeline-cut",
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_lit"),
                    compilation_options: lit_fragment_options(cut, material, views),
                    targets: &targets,
                }),
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(depth.clone()),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        (make(false), make(true))
    }

    /// The terrain's lit pipelines with the atmosphere (whole nodes, nodes over some quadrants), made from the terrain shader with the
    /// measurement variant of [`set_measure_variant`](TerrainRenderer::set_measure_variant) applied (none: the product source).
    fn atmosphere_terrain_pipelines(
        &self,
        ctx: &GpuContext,
        material: bool,
        views: bool,
        gen: Option<&[u8]>,
    ) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
        let device = &ctx.device;
        let atmo_bgl = self.lit.as_ref().and_then(|l| l.path.atmosphere()).expect("the atmosphere is enabled").terrain_layout();
        let depth = wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(DEPTH_COMPARE),
            stencil: Default::default(),
            bias: Default::default(),
        };
        let targets = [
            Some(wgpu::ColorTargetState { format: crate::lit::HDR_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
            Some(wgpu::ColorTargetState { format: crate::lit::HDR_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
        ];
        // The atmosphere's group is 3 (groups 1 and 2 are the tile references and the block), so one bind group set once per pass stays
        // bound for the whole pass.
        let c = &self.compact;
        let mut source = measure_source(
            format!("{}{}", compact_terrain_shader(self.cells), crate::atmosphere::terrain_atmosphere_source()),
            self.measure_variant,
        );
        if let Some(t) = gen {
            source = crate::material::with_generated_sm_mean(&source, t);
        }
        if material && self.ground.pack.is_some() {
            source = ground_sets_source(source);
        }
        crate::shaderdump::dump("terrain-compact-lit-atmosphere", &source);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("terrain-compact-lit-atmosphere"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("compact-lit-atmosphere-layout"),
            bind_group_layouts: &[Some(&self.bgl), Some(&c.bgl_frame), Some(&c.bgl_block), Some(atmo_bgl)],
            immediate_size: 0,
        });
        let make = |cut: bool| {
            let label = match (cut, material) {
                (false, false) => "compact-lit-atmosphere-pipeline",
                (true, false) => "compact-lit-atmosphere-pipeline-cut",
                (false, true) => "compact-lit-atmosphere-material-pipeline",
                (true, true) => "compact-lit-atmosphere-material-pipeline-cut",
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_lit_atmo"),
                    compilation_options: lit_fragment_options(cut, material, views),
                    targets: &targets,
                }),
                primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
                depth_stencil: Some(depth.clone()),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        (make(false), make(true))
    }

    /// A measurement build of the terrain shader (REND-044): the ground detail compiled out of the lit pipelines with the
    /// atmosphere, so the pass time without the feature has no branch left. `MeasureVariant::Product` (the default) is the product source,
    /// byte for byte. Only the pipelines with the atmosphere are rebuilt, so a renderer without them refuses a variant (an error, never a
    /// silent product frame that a measurement would take for the shader without the code).
    pub fn set_measure_variant(&mut self, ctx: &GpuContext, variant: MeasureVariant) -> Result<(), String> {
        if self.lit.as_ref().and_then(|l| l.atmosphere_pipeline.as_ref()).is_none() {
            return if variant == MeasureVariant::Product {
                self.measure_variant = variant;
                Ok(())
            } else {
                Err("a measurement variant of the terrain shader needs the lit path with the atmosphere (enable_lit and enable_atmosphere first)".into())
            };
        }
        self.measure_variant = variant;
        let (pipeline, pipeline_cut) = self.atmosphere_terrain_pipelines(ctx, false, false, None);
        if let Some(lit) = self.lit.as_mut() {
            lit.atmosphere_pipeline = Some(pipeline);
            lit.atmosphere_pipeline_cut = Some(pipeline_cut);
            // Made again from the variant's source on the next frame that needs them (a measurement variant never draws them: REND-044's share holds the
            // surface material function too).
            lit.atmosphere_material = None;
        }
        Ok(())
    }

    /// Enable the atmosphere (ADR 0040, ADR 0042 point 2) for the body `atmosphere`: its static tables are computed on the CPU in f64
    /// and uploaded, the products, the scene target, the composite and the terrain's atmosphere pipeline are created. Needs
    /// [`enable_lit`](TerrainRenderer::enable_lit); call it before the measured frames (REND-017). A plan whose atmosphere differs
    /// from this body's uploads the new body's tables on its first frame.
    pub fn enable_atmosphere(&mut self, ctx: &GpuContext, atmosphere: &planet_frame::look::atmosphere::Atmosphere) {
        let lit = self.lit.as_mut().expect("enable_lit before enable_atmosphere");
        if lit.path.atmosphere().is_some() {
            return;
        }
        lit.path.enable_atmosphere(ctx, &self.depth_view, atmosphere);
        self.atmosphere_body = Some(*atmosphere);
        let (pipeline, pipeline_cut) = self.atmosphere_terrain_pipelines(ctx, false, false, None);
        // Counted by declaration: the atmosphere path's scene target, two tables, two products, the uniform buffer and three
        // pipelines (sky view, aerial perspective, composite) beside the two terrain pipelines made here.
        const ATMOSPHERE_PATH_OBJECTS: u32 = 9;
        self.lit_objects += 2 + ATMOSPHERE_PATH_OBJECTS - 3;
        let device = &ctx.device;
        let lit = self.lit.as_mut().expect("enable_lit before enable_atmosphere");
        lit.atmosphere_pipeline = Some(pipeline);
        lit.atmosphere_pipeline_cut = Some(pipeline_cut);
        if let Some(w) = self.water.as_mut() {
            let layouts = CompactLayouts { frame: &self.compact.bgl_frame, block: &self.compact.bgl_block, cells: self.cells };
            let before = w.objects;
            w.add_atmosphere(device, &self.bgl, &layouts, lit.path.atmosphere().expect("just enabled"));
            self.lit_objects += w.objects - before;
        }
    }

    /// Enable the cover pass (REND-096): the cull and draw pipelines for the lit scene target, the procedural meshes and the alpha card. Needs the lit path; off
    /// until called, and a plan without the cover part draws nothing of it either way.
    pub fn enable_cover(&mut self, ctx: &GpuContext, library: &dyn planet_frame::instances::MeshLibrary) {
        assert!(self.lit.is_some(), "enable_lit before enable_cover");
        if self.cover.is_none() {
            self.cover = Some(crate::cover::CoverRenderer::new(ctx, library, crate::lit::HDR_FORMAT));
        }
    }

    /// A handle to the queue of resident-cell changes: the app uploads and evicts cells through it (REND-096).
    pub fn cover_inbox(&self) -> crate::cover::CoverInbox {
        self.cover_inbox.clone()
    }

    /// Apply the queued cell changes: the first one enables the cover pass (it needs the lit path; without it the changes wait).
    fn apply_cover_inbox(&mut self, ctx: &GpuContext) {
        if self.cover_inbox.pending() == 0 || self.lit.is_none() {
            return;
        }
        if self.cover.is_none() {
            self.enable_cover(ctx, &planet_frame::instances::ProceduralMeshLibrary::build());
        }
        for op in self.cover_inbox.drain() {
            match op {
                crate::cover::CoverOp::Upload(key, cell) => {
                    self.upload_cover_cell(ctx, key, &cell);
                }
                crate::cover::CoverOp::Evict(key) => {
                    self.evict_cover_cell(key);
                }
            }
        }
    }

    pub fn cover_enabled(&self) -> bool {
        self.cover.is_some()
    }

    /// Upload the instances of a placement cell under its key (replaces a resident cell of that key); returns the GPU bytes. Panics when the cover pass is not enabled.
    pub fn upload_cover_cell(&mut self, ctx: &GpuContext, key: u64, cell: &planet_frame::instances::InstanceCell) -> u64 {
        self.cover.as_mut().expect("enable_cover first").upload_cell(ctx, key, cell)
    }

    pub fn evict_cover_cell(&mut self, key: u64) -> bool {
        self.cover.as_mut().is_some_and(|c| c.evict_cell(key))
    }

    /// The resident cover cells, their instances and GPU bytes (REND-096).
    pub fn cover_resident(&self) -> crate::cover::CoverResident {
        self.cover.as_ref().map(crate::cover::CoverRenderer::resident).unwrap_or_default()
    }

    pub fn cover_resident_keys(&self) -> Vec<u64> {
        self.cover.as_ref().map(crate::cover::CoverRenderer::resident_keys).unwrap_or_default()
    }

    /// Enable the water pass (ADR 0041 points 4 to 6, ADR 0042 point 2): the copy of the scene target the water reads the seabed
    /// from, the group-3 bind group and the water pipeline (and, when the atmosphere is enabled, the one of its lighting). Needs
    /// [`enable_lit`](TerrainRenderer::enable_lit); call it before the measured frames (REND-017). A plan with a water part on a
    /// renderer without it is refused naming this call.
    pub fn enable_water(&mut self, ctx: &GpuContext) {
        assert!(self.lit.is_some(), "enable_lit before enable_water");
        if self.water.is_some() {
            return;
        }
        let device = &ctx.device;
        let layouts = CompactLayouts { frame: &self.compact.bgl_frame, block: &self.compact.bgl_block, cells: self.cells };
        let mut water = WaterGpu::new(device, self.size, &self.bgl, &layouts);
        if let Some(a) = self.lit.as_ref().and_then(|l| l.path.atmosphere()) {
            water.add_atmosphere(device, &self.bgl, &layouts, a);
        }
        self.lit_objects += water.objects;
        self.water = Some(water);
    }

    /// Draw at another size from the next frame on (a window resize): the colour and depth targets and, where enabled, the lit path's
    /// targets (scene target, exposure state, atmosphere products) and the water pass's copy are made again at `size`; pipelines, tiles and
    /// pools are kept. The adapted exposure starts over (the plan's reset flag snaps it). Frames in flight keep the targets they use.
    /// A plan of the old size is refused afterwards (`SizeMismatch`).
    pub fn resize(&mut self, ctx: &GpuContext, size: (u32, u32)) {
        assert!(size.0 > 0 && size.1 > 0, "a target needs a size");
        if size == self.size {
            return;
        }
        let device = &ctx.device;
        let target = |label, format, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        self.color = target(
            "terrain-color",
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let depth = target("terrain-depth", DEPTH_FORMAT, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);
        self.color_view = self.color.create_view(&Default::default());
        self.depth_view = depth.create_view(&Default::default());
        self.size = size;
        if let Some(lit) = self.lit.as_mut() {
            lit.path = LitPath::new(ctx, size);
            if let Some(body) = self.atmosphere_body {
                lit.path.enable_atmosphere(ctx, &self.depth_view, &body);
            }
        }
        if self.water.is_some() {
            let layouts = CompactLayouts { frame: &self.compact.bgl_frame, block: &self.compact.bgl_block, cells: self.cells };
            let mut water = WaterGpu::new(device, size, &self.bgl, &layouts);
            if let Some(a) = self.lit.as_ref().and_then(|l| l.path.atmosphere()) {
                water.add_atmosphere(device, &self.bgl, &layouts, a);
            }
            self.water = Some(water);
        }
    }

    /// Whether the water pass is enabled.
    pub fn water_enabled(&self) -> bool {
        self.water.is_some()
    }

    /// Long-lived GPU objects the lit path made (scene target, exposure buffers, the post pipelines and the terrain pipelines).
    pub fn lit_objects(&self) -> u32 {
        self.lit_objects
    }

    /// Whether the lit path is enabled.
    pub fn lit_enabled(&self) -> bool {
        self.lit.is_some()
    }

    /// The lit path's post chain (scene target, exposure state), for tests and tools.
    pub fn lit_path(&self) -> Option<&LitPath> {
        self.lit.as_ref().map(|l| &l.path)
    }

    /// Bytes of all frame targets the renderer holds for the lit path: the scene target, the depth target, the histogram and the
    /// exposure history. The frame-target share counts exactly these (REND-020).
    pub fn lit_frame_target_bytes(&self) -> Option<u64> {
        self.lit.as_ref().map(|l| {
            l.path.allocated_bytes()
                + u64::from(self.size.0) * u64::from(self.size.1) * crate::graph::DEPTH_BYTES_PER_PIXEL
                + self.water.as_ref().map_or(0, |w| w.copy_bytes)
        })
    }

    /// Long-lived GPU objects created so far (REND-013): the counters a test compares before and after a frame.
    pub fn init_counts(&self) -> InitCounts {
        self.init
    }

    /// Do the one-time work of the first frames now, outside any measured frame (REND-013, TEST-018): allocate the vertex pool and
    /// the first block of the main pool (block 0 of either format, with its bind group), grow the per-frame ring to [`WARM_NODES`]
    /// (within the share's node-record bytes), and submit one throwaway frame (every ring set, the timed pass where supported, a
    /// two-record multi-draw) that draws a zeroed tile through every pipeline
    /// the format has in the active draw mode (call `set_draw_mode` first), polled to completion, so the driver's lazy work (first-use initialisation of the
    /// buffers, pipeline state, shader JIT) is done before frame 0. No tile becomes resident and no counter of the
    /// frame clock moves. The bytes allocated are the pure model's for one block plus the vertex pool (STRM-006); the rest of the
    /// share stays on demand.
    pub fn warm_up(&mut self, ctx: &GpuContext) {
        let device = &ctx.device;
        let warm_nodes = WARM_NODES.min(self.max_nodes);
        if warm_nodes > self.node_capacity {
            self.node_capacity = warm_nodes;
            self.ring = Self::make_ring(
                device,
                &self.bgl,
                self.node_capacity,
                &self.compact,
                self.cells,
                &self.atlas_view,
                &self.rain_view,
                &self.material,
                &self.ground,
            );
            self.init.ring_builds += 1;
        }
        self.compact.block(device, 0, &mut self.init);
        let indirect = self.draw_mode == DrawMode::Indirect;
        // Two records in the indirect path so the multi-draw takes its count above one; one instance each, the rest zero.
        let records = if indirect { 2u32 } else { 1 };
        let mut record = [0u8; 2 * DRAW_RECORD_BYTES as usize];
        for k in 0..records as usize {
            let at = k * DRAW_RECORD_BYTES as usize;
            record[at..at + 4].copy_from_slice(&self.index_count.to_le_bytes());
            record[at + 4..at + 8].copy_from_slice(&1u32.to_le_bytes());
        }
        // Every set of the ring carries its own buffers and bind groups; each is written, bound and drawn from once.
        for set in &self.ring {
            ctx.queue.write_buffer(&set.globals, 0, &[0u8; GLOBALS_BYTES as usize]);
            ctx.queue.write_buffer(&set.nodes, 0, &[0u8; 2 * NODE_BYTES as usize]);
            ctx.queue.write_buffer(&set.args, 0, &record[..records as usize * DRAW_RECORD_BYTES as usize]);
            ctx.queue.write_buffer(&set.refs, 0, &[0u8; 2 * REF_BYTES as usize]);
        }
        let timing = self.timing.as_ref();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("terrain-warm-up") });
        // Mark the pool initialised on the GPU (wgpu zeroes a buffer lazily before its first use).
        if let Some(Some(block)) = self.compact.blocks.first() {
            encoder.clear_buffer(&block.buffer, 0, None);
        }
        for (k, set) in self.ring.iter().enumerate() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("terrain-warm-up-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                // The timed pass of `render(.., true)` runs once here too.
                timestamp_writes: timing.filter(|_| k == 0).map(|t| wgpu::RenderPassTimestampWrites {
                    query_set: &t.queries,
                    beginning_of_pass_write_index: Some(0),
                    end_of_pass_write_index: Some(1),
                }),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let draw = |pass: &mut wgpu::RenderPass| {
                if indirect {
                    pass.multi_draw_indexed_indirect(&set.args, 0, records);
                } else {
                    pass.draw_indexed(0..self.index_count, 0, 0..1);
                }
            };
            pass.set_pipeline(&self.compact.pipeline);
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(0, &set.bind, &[]);
            pass.set_bind_group(1, &set.frame_bind, &[]);
            pass.set_bind_group(2, &self.compact.blocks[0].as_ref().expect("block 0").bind, &[]);
            draw(&mut pass);
            self.used.ring |= 1 << k;
        }
        self.used.pipelines = 0b01;
        self.used.modes |= if indirect { 0b10 } else { 0b01 };
        if let Some(t) = timing {
            encoder.resolve_query_set(&t.queries, 0..2, &t.resolve, 0);
            encoder.copy_buffer_to_buffer(&t.resolve, 0, &t.readback, 0, 16);
        }
        ctx.queue.submit([encoder.finish()]);
        ctx.device.poll(wgpu::PollType::wait_indefinitely()).expect("device poll failed");
        if let Some(t) = timing {
            // The readback buffer's first map, as a timed frame does it.
            let slice = t.readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, |r| r.expect("timestamp map failed"));
            ctx.device.poll(wgpu::PollType::wait_indefinitely()).expect("device poll failed");
            drop(slice.get_mapped_range().expect("timestamp range"));
            t.readback.unmap();
            self.used.timestamps = true;
        }
        self.used.waited += 1;
    }

    /// Do the one-time work of the first lit frames now, outside any measured frame (REND-017): enable the lit path and, when the
    /// plan carries an atmosphere, the atmosphere (`enable_lit` is not part of [`warm_up`](TerrainRenderer::warm_up)), then draw
    /// `plan` (the lit frame the caller will draw first, with no node) once for every set of the per-frame ring, each waited to
    /// completion, so the compute and post pipelines, the graph compile, the table upload and the bind groups have been used
    /// before frame 0. No tile becomes resident. Call [`warm_up`](TerrainRenderer::warm_up) first.
    pub fn warm_up_lit(&mut self, ctx: &GpuContext, plan: &TerrainPlan) -> Result<(), ExecError> {
        let lit = plan.lit.as_ref().ok_or(ExecError::LitNotEnabled)?;
        self.enable_lit(ctx);
        if let Some(a) = &lit.atmosphere {
            self.enable_atmosphere(ctx, &a.atmosphere);
        }
        if plan.water.is_some() {
            self.enable_water(ctx);
        }
        // Like the debug warm-up, these frames do not count: the frame clock of the slot retirement and the retired total (which a
        // pipelined loop compares with its own submissions) are put back.
        let (frame, retired) = (self.frame, self.retired.load(std::sync::atomic::Ordering::SeqCst));
        for _ in 0..RING_SETS {
            self.render(ctx, plan, false)?;
            self.used.waited += 1;
        }
        let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
        self.frame = frame;
        self.retired.store(retired, std::sync::atomic::Ordering::SeqCst);
        self.in_flight.clear();
        Ok(())
    }

    /// What the submissions so far have used (REND-017): the counters a test compares after the warm-up and after frames.
    pub fn first_use(&self) -> FirstUse {
        FirstUse {
            ring_sets: self.used.ring.count_ones(),
            pipelines: self.used.pipelines.count_ones(),
            timestamp_passes: u32::from(self.used.timestamps),
            draw_modes: self.used.modes.count_ones(),
            lit_variants: self.used.lit.count_ones(),
            waited_submissions: self.used.waited,
        }
    }

    /// Choose how draws are submitted. Indirect needs adapter support (`GpuContext::indirect_draw_supported`); where it is
    /// missing the per-draw loop stays and the mode in effect is returned.
    pub fn set_draw_mode(&mut self, ctx: &GpuContext, mode: DrawMode) -> DrawMode {
        self.draw_mode = if mode == DrawMode::Indirect && !ctx.indirect { DrawMode::PerDraw } else { mode };
        self.draw_mode
    }

    /// The draw mode in effect.
    pub fn draw_mode(&self) -> DrawMode {
        self.draw_mode
    }

    /// Upload a compact tile once; later calls for the same tile do nothing. The renderer places the tile itself: the lowest free
    /// slot of the pool. A tile that comes back with another mesh key takes a new slot and its old one is released (reusable after
    /// the frames in flight retire).
    pub fn upload_tile(&mut self, ctx: &GpuContext, tile: &CompactTile) -> Result<(), ExecError> {
        self.place_tile(ctx, tile, None)
    }

    /// Upload a tile into the slot the residency manager chose (`Streamer::slot_of`): the renderer executes the placement and decides
    /// nothing. Whatever tile the slot held before is forgotten, and so is the old slot of this tile. Do not mix with
    /// [`upload_tile`](TerrainRenderer::upload_tile) on one renderer: that one hands out slots itself.
    pub fn upload_tile_at(&mut self, ctx: &GpuContext, tile: &CompactTile, slot: SlotRef) -> Result<(), ExecError> {
        self.place_tile(ctx, tile, Some(slot))
    }

    fn place_tile(&mut self, ctx: &GpuContext, tile: &CompactTile, at: Option<SlotRef>) -> Result<(), ExecError> {
        let (id, key, cells) = (tile.id, tile.key, tile.cells);
        if cells != self.cells {
            return Err(ExecError::BadResolution { id, res: cells });
        }
        if self.shadow.is_some() {
            self.placed_log.push(id);
        }
        // Resident with the same key: nothing to do for a tile the renderer places itself. A different key (other seed, radius,
        // mesh version) replaces it.
        if at.is_none() && self.tiles.get(&id).is_some_and(|r| r.key == key) {
            return Ok(());
        }
        if id.level() < planet_generators::compact::COMPACT_MIN_LEVEL {
            return Err(ExecError::CompactUnsupported { tile: id });
        }
        let slot = match at {
            Some(slot) => slot,
            None => self.pools.acquire(PoolKind::Main, self.frame).ok_or(ExecError::PoolFull { tile: id, pool: PoolKind::Main })?,
        };
        if at.is_some() {
            let capacity = self.pool.main_slots();
            if slot.index >= capacity {
                return Err(ExecError::BadSlot { tile: id, slot, capacity });
            }
        }
        // The old residency of this tile: a slot the renderer handed out is released (reusable after the frames in flight retire),
        // a slot the manager chose is the manager's.
        let old = self.tiles.get(&id).copied();
        self.write_compact_tile(ctx, tile, slot);
        if let (Some(old), true) = (old, at.is_none()) {
            self.pools.release(old.slot, self.frame);
        }
        if let Some(previous) = self.owners.insert(slot, id) {
            if previous != id {
                self.tiles.remove(&previous);
            }
        }
        let ranges = planet_frame::one_material::TileDriverRanges::from_compact_tile(tile);
        if let Some(old) = self.tiles.insert(id, Resident { key, slot, ranges }) {
            if old.slot != slot {
                self.owners.remove(&old.slot);
            }
        }
        Ok(())
    }

    fn write_compact_tile(&mut self, ctx: &GpuContext, tile: &CompactTile, slot: SlotRef) {
        let block_slots = self.pool.block_slots;
        let c = &mut self.compact;
        let (block, local) = ((slot.index / block_slots) as usize, slot.index % block_slots);
        let block_buffer = &c.block(&ctx.device, block, &mut self.init).buffer;
        let n = tile.resident_bytes();
        debug_assert_eq!(n, self.pool.slot_bytes, "a compact tile fills its slot exactly");
        self.uploaded_bytes += n;
        if self.scratch.open {
            // Held back: converted straight into the batch's slot buffer, written by the flush.
            let at = self.scratch.texels.len();
            tile.write_slot_into(&mut self.scratch.texels);
            debug_assert_eq!(&self.scratch.texels[at..], &tile.slot_data()[..]);
            self.scratch.tiles.push((block, local, at));
            return;
        }
        // One slot, one write (REND-016): header, climate block, driver block, channel block and texels are one contiguous range of the block.
        let mut bytes = Vec::with_capacity(n as usize);
        tile.write_slot_into(&mut bytes);
        debug_assert_eq!(bytes, tile.slot_data());
        self.upload_counters.write_calls += 1;
        self.upload_counters.staging_bytes += bytes.len() as u64;
        ctx.queue.write_buffer(block_buffer, u64::from(local) * n, &bytes);
    }

    /// How tile writes reach the queue (default [`UploadMode::Batched`]); the results are the same in both modes.
    pub fn set_upload_mode(&mut self, mode: UploadMode) {
        self.upload_mode = mode;
    }

    pub fn upload_mode(&self) -> UploadMode {
        self.upload_mode
    }

    /// The bytes of the compact pools as the GPU holds them (REND-016): every allocated block (`block_slots` slots of GEN-025, slot
    /// after slot, `None` for a block not yet allocated). A test aid: it submits copies and waits. Empty for a renderer without the
    /// compact format.
    pub fn read_compact_pools(&self, ctx: &GpuContext) -> Vec<Option<Vec<u8>>> {
        let c = &self.compact;
        let read_buffer = |buffer: &wgpu::Buffer, size: u64| -> Vec<u8> {
            let readback = ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pool-readback"),
                size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = ctx.device.create_command_encoder(&Default::default());
            encoder.copy_buffer_to_buffer(buffer, 0, &readback, 0, size);
            ctx.queue.submit([encoder.finish()]);
            readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("readback map failed"));
            ctx.device.poll(wgpu::PollType::wait_indefinitely()).expect("device poll failed");
            let data = readback.slice(..).get_mapped_range().expect("readback range").to_vec();
            readback.unmap();
            data
        };
        c.blocks.iter().map(|b| b.as_ref().map(|b| read_buffer(&b.buffer, b.buffer.size()))).collect()
    }

    /// Queue calls and staging bytes of the tile writes so far.
    pub fn upload_counters(&self) -> UploadCounters {
        self.upload_counters
    }

    /// The time of the tile writes so far, whole and in the queue calls.
    pub fn upload_times(&self) -> UploadTimes {
        self.upload_times
    }

    /// Place a frame's tiles, in order, each in the slot the manager chose ([`upload_tile_at`](TerrainRenderer::upload_tile_at) for
    /// each). In [`UploadMode::Batched`] the writes of compact tiles are held back and issued after the last tile: a slot written
    /// twice keeps the last tile, and each run of adjacent slots of one block is one call (header, climate block and texels, GEN-025),
    /// so a frame makes one call per run instead of one per slot. Vertex-format tiles are written at
    /// once, one call each (their 53,724 bytes dominate the call). The bookkeeping of every tile is as with single uploads. On an
    /// error the tiles placed before it are written and the error returned.
    pub fn upload_tiles_at(&mut self, ctx: &GpuContext, tiles: &[(&CompactTile, SlotRef)]) -> Result<(), ExecError> {
        let started = std::time::Instant::now();
        if self.upload_mode == UploadMode::PerSlot {
            for (tile, slot) in tiles {
                self.upload_tile_at(ctx, tile, *slot)?;
            }
            self.upload_times.total += started.elapsed();
            return Ok(());
        }
        self.scratch.open = true;
        let mut result = Ok(());
        for (tile, slot) in tiles {
            result = self.upload_tile_at(ctx, tile, *slot);
            if result.is_err() {
                break;
            }
        }
        self.flush_batch(ctx);
        self.upload_times.total += started.elapsed();
        result
    }

    /// The capacity, in elements, of the staging buffers of the batched tile writes: constant once the buffers have grown to the
    /// largest batch, which is what "no allocation per frame in the batched path" means to a test (REND-018).
    pub fn batch_scratch_capacity(&self) -> usize {
        self.scratch.capacity()
    }

    /// Issue the held-back writes: sorted by target and offset, a later write to the same place replacing an earlier one, each
    /// run of adjacent places one call. Everything is staged in the renderer's scratch buffers (cleared here, kept).
    fn flush_batch(&mut self, ctx: &GpuContext) {
        if !self.scratch.open {
            return;
        }
        let sc = &mut self.scratch;
        sc.open = false;
        let tile_bytes = planet_generators::compact::slot_bytes(self.cells) as usize;
        sc.texel_order.clear();
        sc.texel_order.extend(sc.tiles.iter().enumerate().map(|(i, &(block, local, _))| (block, local, i as u32)));
        sc.texel_order.sort_unstable();
        // Of several writes to one place the last (the greatest index, sorted last) is kept.
        let places = dedup_places(&mut sc.texel_order, |o| (o.0, o.1));
        // Compact slots: runs of adjacent slots of one block, one contiguous range of the buffer.
        if places > 0 {
            let mut k = 0;
            while k < places {
                let (block, first, _) = sc.texel_order[k];
                let mut n = 1;
                while k + n < places && (sc.texel_order[k + n].0, sc.texel_order[k + n].1) == (block, first + n as u32) {
                    n += 1;
                }
                sc.run.clear();
                sc.run.resize(n * tile_bytes, 0);
                for t in 0..n {
                    let at = sc.tiles[sc.texel_order[k + t].2 as usize].2;
                    let src = &sc.texels[at..at + tile_bytes];
                    sc.run[t * tile_bytes..(t + 1) * tile_bytes].copy_from_slice(src);
                }
                let block_buffer = &self.compact.blocks[block].as_ref().expect("block allocated").buffer;
                let trw = std::time::Instant::now();
                ctx.queue.write_buffer(block_buffer, u64::from(first) * tile_bytes as u64, &sc.run);
                self.upload_times.queue += trw.elapsed();
                self.upload_counters.write_calls += 1;
                self.upload_counters.staging_bytes += sc.run.len() as u64;
                k += n;
            }
        }
        sc.texels.clear();
        sc.tiles.clear();
    }

    /// Release the slot `upload_tile` gave to `tile` (reusable after the frames in flight retire) and forget the tile.
    pub fn evict(&mut self, tile: planet_core::TileId) -> bool {
        let Some(r) = self.tiles.remove(&tile) else { return false };
        self.owners.remove(&r.slot);
        self.pools.release(r.slot, self.frame);
        true
    }

    /// Forget `tile` without touching the pool: for a caller that places tiles with [`upload_tile_at`](TerrainRenderer::upload_tile_at).
    pub fn forget(&mut self, tile: planet_core::TileId) -> bool {
        let Some(r) = self.tiles.remove(&tile) else { return false };
        self.owners.remove(&r.slot);
        true
    }

    /// The slot a resident tile occupies.
    pub fn slot_of(&self, tile: planet_core::TileId) -> Option<SlotRef> {
        self.tiles.get(&tile).map(|r| r.slot)
    }

    /// Conservative CPU driver ranges of a resident tile for the surface material planner (REND-094).
    pub fn tile_driver_ranges(&self, tile: planet_core::TileId) -> Option<planet_frame::one_material::TileDriverRanges> {
        self.tiles.get(&tile).map(|r| r.ranges)
    }

    /// Where a resident tile's slot is for the clipmap gather (REND-047): its block, the block's buffer and the slot's first word in it.
    pub(crate) fn slot_words(&self, tile: planet_core::TileId) -> Option<(usize, &wgpu::Buffer, u32)> {
        let slot = self.slot_of(tile)?;
        let (block, local) = ((slot.index / self.pool.block_slots) as usize, slot.index % self.pool.block_slots);
        let buffer = &self.compact.blocks.get(block)?.as_ref()?.buffer;
        Some((block, buffer, local * (self.pool.slot_bytes / 4) as u32))
    }

    /// Cells per tile edge.
    pub(crate) fn compact_cells(&self) -> u32 {
        self.cells
    }

    /// The pool configuration whose `allocated_bytes` bound this renderer's allocations.
    pub fn pool_config(&self) -> &PoolConfig {
        &self.pool
    }

    /// Slots handed out by `upload_tile`, retiring and free in the pool: `(in use, retiring, free)`.
    pub fn main_slot_counts(&self) -> (u32, u32, u32) {
        (self.pools.main.in_use(), self.pools.main.retiring(), self.pools.main.free())
    }

    /// Bytes of the tile pool (the compact blocks), the index buffer and the node record buffers as allocated now (summed from the
    /// buffers' real sizes). The pool and the index buffer equal what `PoolConfig::allocated_bytes_with` says for the live blocks;
    /// the node records are as large as the largest plan so far, at most the configured buffer; the whole stays under the terrain
    /// share (STRM-006).
    pub fn pool_allocated_bytes(&self) -> u64 {
        let blocks: u64 = self.compact.blocks.iter().flatten().map(|b| b.buffer.size()).sum();
        blocks + self.indices.size() + self.node_buffer_bytes()
    }

    /// Bytes of the per-frame buffers (the ring of globals, node records, draw arguments and tile references) as allocated now (it grows with the largest plan, up to the configured maximum).
    pub fn node_buffer_bytes(&self) -> u64 {
        self.ring.iter().map(|s| s.globals.size() + s.nodes.size() + s.args.size() + s.refs.size()).sum()
    }

    /// Blocks of the pool allocated so far.
    pub fn live_blocks(&self) -> u32 {
        self.compact.blocks.iter().flatten().count() as u32
    }

    /// Whether `tile` is resident with exactly the mesh `key` (what a plan draw expects): the test for "needs an upload".
    pub fn has_mesh(&self, tile: planet_core::TileId, key: u64) -> bool {
        self.tile_key(tile) == Some(key)
    }

    /// Key of the resident mesh of `tile`, if any.
    pub fn tile_key(&self, tile: planet_core::TileId) -> Option<u64> {
        self.tiles.get(&tile).map(|r| r.key)
    }

    pub fn resident_tiles(&self) -> usize {
        self.tiles.len()
    }

    /// Draw the plan and wait until the GPU has finished it. Every planned tile must have been uploaded. With `timed`, GPU time is
    /// measured when supported.
    pub fn render(&mut self, ctx: &GpuContext, plan: &TerrainPlan, timed: bool) -> Result<(FrameTiming, TerrainStats), ExecError> {
        self.render_inner(ctx, plan, timed, true)
    }

    /// Draw the plan and return once it is submitted, without waiting for the GPU (STRM-016). The timing carries the CPU time of
    /// the call (`total_ms` equals it, there is no GPU time). Count finished frames with [`retired_frames`](TerrainRenderer::retired_frames).
    pub fn submit(&mut self, ctx: &GpuContext, plan: &TerrainPlan) -> Result<(FrameTiming, TerrainStats), ExecError> {
        self.render_inner(ctx, plan, false, false)
    }

    /// Frames the GPU has finished so far (polls the device without blocking).
    pub fn retired_frames(&mut self, ctx: &GpuContext) -> u64 {
        let _ = ctx.device.poll(wgpu::PollType::Poll);
        self.reap()
    }

    /// Block until the oldest submitted frame has finished; the one wait of a pipelined loop, taken only when the bound on frames
    /// in flight is reached. Returns the frames finished in total.
    pub fn wait_oldest(&mut self, ctx: &GpuContext) -> u64 {
        if let Some(idx) = self.in_flight.front().cloned() {
            ctx.device.poll(wgpu::PollType::Wait { submission_index: Some(idx), timeout: None }).expect("device poll failed");
        }
        self.reap()
    }

    fn reap(&mut self) -> u64 {
        let retired = self.retired.load(std::sync::atomic::Ordering::SeqCst);
        while self.in_flight.len() as u64 > self.frame.saturating_sub(retired) {
            self.in_flight.pop_front();
        }
        retired
    }

    fn render_inner(
        &mut self,
        ctx: &GpuContext,
        plan: &TerrainPlan,
        timed: bool,
        wait: bool,
    ) -> Result<(FrameTiming, TerrainStats), ExecError> {
        let started = std::time::Instant::now();
        self.apply_cover_inbox(ctx);
        if plan.size != self.size {
            return Err(ExecError::SizeMismatch { plan: plan.size, renderer: self.size });
        }
        if plan.cells != self.cells {
            return Err(ExecError::BadResolution { id: planet_core::TileId::from_raw(0).expect("root"), res: plan.cells });
        }
        if plan.nodes.len() > self.max_nodes {
            return Err(ExecError::TooManyNodes { planned: plan.nodes.len(), max: self.max_nodes });
        }
        for d in &plan.nodes {
            match self.tiles.get(&d.tile) {
                None => return Err(ExecError::MissingTile(d.tile)),
                Some(r) if r.key != d.mesh_key => return Err(ExecError::StaleMesh { tile: d.tile, resident: r.key, planned: d.mesh_key }),
                Some(_) => {}
            }
        }
        let [lo, hi] = plan.height_range;
        if !(lo.is_finite() && hi.is_finite() && lo < hi) {
            return Err(ExecError::BadHeightRange { lo, hi });
        }
        if let Some(l) = &plan.lit {
            l.validate().map_err(ExecError::BadLitPlan)?;
        }
        if plan.lit.is_some() && self.lit.is_none() {
            return Err(ExecError::LitNotEnabled);
        }
        if plan.lit.as_ref().is_some_and(|l| l.atmosphere.is_some()) && self.lit.as_ref().is_some_and(|l| l.path.atmosphere().is_none()) {
            return Err(ExecError::AtmosphereNotEnabled);
        }
        if let Some(w) = &plan.water {
            if plan.lit.is_none() {
                return Err(ExecError::BadWaterPlan(
                    "the plan carries water but no lit part: the water pass belongs to the lit path".into(),
                ));
            }
            w.validate().map_err(ExecError::BadWaterPlan)?;
            if self.water.is_none() {
                return Err(ExecError::WaterNotEnabled);
            }
            if let Some(n) = w.nodes.iter().find(|n| n.node as usize >= plan.nodes.len()) {
                return Err(ExecError::BadWaterPlan(format!(
                    "water node {} is not a node of the plan ({} nodes)",
                    n.node,
                    plan.nodes.len()
                )));
            }
        }
        if let Some(a) = &plan.channel_atlas {
            use planet_generators::channel_atlas::{unpack_slot_word, SLOT_BYTES};
            if a.nodes.len() > ATLAS_SLOTS as usize {
                return Err(ExecError::BadAtlasPlan(format!(
                    "the plan has {} atlas nodes, the atlas holds {ATLAS_SLOTS} slots",
                    a.nodes.len()
                )));
            }
            let (mut nodes, mut slots) = (std::collections::HashSet::new(), std::collections::HashSet::new());
            for n in &a.nodes {
                if n.node as usize >= plan.nodes.len() {
                    return Err(ExecError::BadAtlasPlan(format!(
                        "atlas node {} is not a node of the plan ({} nodes)",
                        n.node,
                        plan.nodes.len()
                    )));
                }
                if n.slot >= ATLAS_SLOTS || unpack_slot_word(n.word).map(|w| w.0) != Some(n.slot) {
                    return Err(ExecError::BadAtlasPlan(format!(
                        "atlas node {}: slot {} and word {:08x} do not name a slot of the {ATLAS_SLOTS} of the atlas",
                        n.node, n.slot, n.word
                    )));
                }
                if n.texels.as_ref().is_some_and(|t| t.len() != SLOT_BYTES) {
                    return Err(ExecError::BadAtlasPlan(format!(
                        "atlas node {}: texels of the wrong size (a slot is {SLOT_BYTES} bytes)",
                        n.node
                    )));
                }
                if !nodes.insert(n.node) || !slots.insert(n.slot) {
                    return Err(ExecError::BadAtlasPlan(format!("atlas node {} or its slot {} appears twice", n.node, n.slot)));
                }
            }
        }
        if let Some(r) = &plan.rivers {
            if plan.lit.is_none() {
                return Err(ExecError::BadRiverPlan(
                    "the plan carries rivers but no lit part: the river water belongs to the lit path".into(),
                ));
            }
            let size = self.cells + 1;
            if r.nodes.len() > RIVER_SLOTS as usize {
                return Err(ExecError::BadRiverPlan(format!(
                    "the plan has {} river nodes, the coverage atlas holds {RIVER_SLOTS} slots",
                    r.nodes.len()
                )));
            }
            let mut seen = std::collections::HashSet::new();
            for n in &r.nodes {
                if n.size != size || n.coverage.len() != (size * size) as usize {
                    return Err(ExecError::BadRiverPlan(format!(
                        "river node {}: {} codes, declared {}x{}, for layers of {size}x{size}",
                        n.node,
                        n.coverage.len(),
                        n.size,
                        n.size
                    )));
                }
                if n.node as usize >= plan.nodes.len() {
                    return Err(ExecError::BadRiverPlan(format!(
                        "river node {} is not a node of the plan ({} nodes)",
                        n.node,
                        plan.nodes.len()
                    )));
                }
                if !seen.insert(n.node) {
                    return Err(ExecError::BadRiverPlan(format!("river node {} appears twice", n.node)));
                }
            }
        }
        if let Some(m) = &plan.surface_material {
            if plan.lit.is_none() {
                return Err(ExecError::BadMaterialPlan(
                    "the plan carries a surface material part but no lit part: the function belongs to the lit path".into(),
                ));
            }
            if m.table.len() != crate::material::MATERIAL_TABLE_BYTES || m.node_words.len() != plan.nodes.len() {
                return Err(ExecError::BadMaterialPlan(format!(
                    "the surface material part has a table of {} bytes and {} node words; the uniform holds {} bytes and the plan has {} nodes",
                    m.table.len(),
                    m.node_words.len(),
                    crate::material::MATERIAL_TABLE_BYTES,
                    plan.nodes.len()
                )));
            }
            if !(m.radius_m.is_finite() && m.radius_m > 0.0 && m.radius_m <= planet_frame::surface_material::MAX_BREAKUP_RADIUS_M) {
                return Err(ExecError::BadMaterialPlan(format!(
                    "the surface material part's body radius {} m is not a positive length up to the break-up's range of {} m (GEN-222)",
                    m.radius_m,
                    planet_frame::surface_material::MAX_BREAKUP_RADIUS_M
                )));
            }
        }
        // A frame draws the water pass only when some node carries water.
        let water_frame = plan.lit.is_some() && plan.water.as_ref().is_some_and(|w| !w.nodes.is_empty());
        // The shadow pass reads the lit pass's depth after it: the depth is kept.
        let shadow_frame = plan.lit.is_some() && self.shadow.is_some() && self.shadow_frame.is_some();
        self.frame += 1;
        let device = &ctx.device;
        if plan.nodes.len() > self.node_capacity {
            self.node_capacity = plan.nodes.len().next_power_of_two().min(self.max_nodes);
            // Frames in flight keep the buffers they use alive; the new ring serves the frames from here on.
            self.ring = Self::make_ring(
                device,
                &self.bgl,
                self.node_capacity,
                &self.compact,
                self.cells,
                &self.atlas_view,
                &self.rain_view,
                &self.material,
                &self.ground,
            );
            self.init.ring_builds += 1;
            self.used.ring = 0;
        }
        let mut globals = f32_bytes(&plan.view_projection);
        match &plan.lit {
            // The lit path: the pre-exposure factor in range.z, the view in mode.x and the sun direction in mode.yzw (as bits), the
            // water level in extra.x and the albedo table of the look, all decided by the plan.
            Some(lit) => {
                let factor = planet_frame::look::pre_exposure_factor_with(&lit.units, f64::from(lit.exposure.pre_ev100())) as f32;
                globals.extend(f32_bytes(&[lo, hi, factor, 0.0]));
                globals.extend(
                    [lit.view.index(), lit.sun_dir[0].to_bits(), lit.sun_dir[1].to_bits(), lit.sun_dir[2].to_bits()]
                        .iter()
                        .flat_map(|v: &u32| v.to_le_bytes()),
                );
                globals.extend(f32_bytes(&[lit.water_level_m, lit.overlay.shader_code(), plan.shore_ramp_per_m, 0.0]));
                globals.extend(f32_bytes(&lit.albedo.to_words()));
                globals.extend(f32_bytes(&[lit.ground_detail as f32, lit.gloss.f0 as f32, lit.ground_patch as f32, 0.0]));
                globals.extend(f32_bytes(&lit.materials.to_words()));
                globals.extend(f32_bytes(&lit.gloss.to_words()));
                globals.extend(f32_bytes(&lit.coef.to_words()));
            }
            None => {
                globals.extend(f32_bytes(&[lo, hi, 0.0, 0.0]));
                globals.extend([view_index(plan.view), 0, 0, 0].iter().flat_map(|v: &u32| v.to_le_bytes()));
                globals.extend(vec![0u8; GLOBALS_BYTES as usize - PREVIEW_BYTES as usize - REGION_BYTES as usize - globals.len()]);
            }
        }
        // The preview table after the albedo table, its count in extra.w (REND-033); zeros when there is no preview.
        globals.resize(GLOBALS_BYTES as usize - PREVIEW_BYTES as usize - REGION_BYTES as usize, 0);
        if self.preview.0.is_empty() {
            globals.extend(vec![0u8; PREVIEW_BYTES as usize]);
        } else {
            globals.extend(preview_table(&self.preview.0, plan.camera.position.0, self.preview.1));
            // extra.w packs the active count (low 6 bits) and the number of the delta's stamps above it: a transient-only node starts after them.
            let packed = self.preview.0.len() + 64 * self.preview_delta_len;
            globals[108..112].copy_from_slice(&(packed as f32).to_le_bytes());
        }
        // The region table at the end, read by the fragment stage of the regions overlay only (VIEW-030): zeros unless the plan shows it.
        let show_regions = plan.lit.is_some_and(|l| l.overlay == planet_frame::look::Overlay::Regions);
        if show_regions {
            globals.extend(region_table(&self.regions));
        } else {
            globals.extend(vec![0u8; REGION_BYTES as usize]);
        }
        debug_assert_eq!(globals.len() as u64, GLOBALS_BYTES);
        // Each frame writes its own set of the ring, so a frame still in flight keeps the records it reads.
        let ring_index = (self.frame % RING as u64) as usize;
        self.used.ring |= 1 << ring_index;
        self.used.modes |= if self.draw_mode == DrawMode::Indirect { 0b10 } else { 0b01 };
        if let Some(l) = &plan.lit {
            self.used.lit |= if l.atmosphere.is_some() { 0b11 } else { 0b01 };
        }
        if !plan.nodes.is_empty() {
            self.used.pipelines |= 0b01;
        }
        let set = &self.ring[ring_index];
        ctx.queue.write_buffer(&set.globals, 0, &globals);
        // The lake masks (REND-065) take the coverage atlas's slots after the rivers' (REND-061 layout); a mask past the atlas gets no slot and its node draws without it (counted in the stats).
        let (mut lake_masks_dropped, mut lake_masks_uploaded) = (0u32, 0u32);
        // The lake nodes whose record this frame writes take the lake mark in their material word (REND-092); none without a water pass.
        let mut lake_marks: Vec<bool> = Vec::new();
        if let (Some(w), true) = (&plan.water, water_frame) {
            let base = plan.rivers.as_ref().map_or(0, |r| r.nodes.len() as u32);
            let (cols, _) = river_atlas_grid();
            let (words, dropped) = crate::water::lake_mask_words(base, &w.masks, self.cells, RIVER_SLOTS);
            lake_marks = crate::water::lake_marks(w, plan.nodes.len());
            lake_masks_dropped = dropped;
            lake_masks_uploaded = w.masks.len() as u32 - dropped;
            for (m, &word) in w.masks.iter().zip(&words) {
                if word == crate::water::NO_MASK {
                    continue;
                }
                let slot = word & 0xffff;
                let stride = m.size + 2;
                let padded = pad_coverage(&m.codes, m.size as usize);
                ctx.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &set.river_array,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x: (slot % cols) * stride, y: (slot / cols) * stride, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    &padded,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: Some(stride) },
                    wgpu::Extent3d { width: stride, height: stride, depth_or_array_layers: 1 },
                );
            }
            ctx.queue.write_buffer(&set.water_globals, 0, &crate::water::globals_bytes(w));
            ctx.queue.write_buffer(&set.water_nodes, 0, &crate::water::node_records(w, plan.nodes.len(), &words));
        }
        let phase = std::time::Instant::now();
        let nodes = node_record_bytes(plan);
        let node_build_ms = phase.elapsed().as_secs_f64() * 1000.0;
        let phase = std::time::Instant::now();
        ctx.queue.write_buffer(&set.nodes, 0, &nodes);
        let node_write_ms = phase.elapsed().as_secs_f64() * 1000.0;
        let refs_phase = std::time::Instant::now();
        let mut stats = TerrainStats { node_record_bytes: nodes.len() as u64, ..Default::default() };
        stats.lake_masks = lake_masks_uploaded;
        stats.lake_masks_dropped = lake_masks_dropped + plan.water.as_ref().filter(|_| water_frame).map_or(0, |w| w.mask_dropped);
        // The river coverage (REND-059, REND-061): the plan's layers into the array, each node's layer index into the buffer the lit fragment reads. A frame without rivers clears what an earlier frame of this set left.
        // Every entry of the buffer is written (the plan's node count is not the buffer's), so no layer of an earlier frame is left for a later plan with more nodes to read.
        match &plan.rivers {
            Some(r) => {
                let size = self.cells + 1;
                let mut layers = vec![0xffu8; 4 * self.node_capacity.max(1)];
                let stride = size + 2;
                let (cols, _) = river_atlas_grid();
                for (used, node) in r.nodes.iter().enumerate() {
                    layers[4 * node.node as usize..4 * node.node as usize + 4]
                        .copy_from_slice(&((used as u32) | (u32::from(node.fade) << 16) | (size << 24)).to_le_bytes());
                    // The slot with its border: the node's codes with the edge texels repeated, so the hardware's bilinear read at an edge sees what a clamped read of the node would.
                    let padded = pad_coverage(&node.coverage, size as usize);
                    ctx.queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &set.river_array,
                            mip_level: 0,
                            origin: wgpu::Origin3d { x: (used as u32 % cols) * stride, y: (used as u32 / cols) * stride, z: 0 },
                            aspect: wgpu::TextureAspect::All,
                        },
                        &padded,
                        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: Some(stride) },
                        wgpu::Extent3d { width: stride, height: stride, depth_or_array_layers: 1 },
                    );
                }
                ctx.queue.write_buffer(&set.river_layers, 0, &layers);
                set.rivers_live.set(!r.nodes.is_empty());
                stats.river_nodes = r.nodes.len() as u32;
                stats.river_dropped = r.dropped;
            }
            None if set.rivers_live.get() => {
                ctx.queue.write_buffer(&set.river_layers, 0, &vec![0xffu8; 4 * self.node_capacity.max(1)]);
                set.rivers_live.set(false);
            }
            None => {}
        }
        // The surface material table (REND-080): the plan's bytes when they differ from what the uniform holds; a plan without the part leaves zeros (no table,
        // the function off), so the frame is what it was before the function existed.
        let with_sets;
        let material_bytes: &[u8] = match (plan.surface_material.as_ref(), self.ground.pack.as_ref()) {
            (Some(m), Some(pack)) => {
                with_sets = ground_sets_table(m, pack).map_err(ExecError::BadMaterialPlan)?;
                with_sets.as_slice()
            }
            (Some(m), None) => m.table.as_slice(),
            (None, _) => &[][..],
        };
        if material_bytes != self.material_bytes.as_slice() {
            let zeros;
            let write: &[u8] = if material_bytes.is_empty() {
                zeros = vec![0u8; crate::material::MATERIAL_TABLE_BYTES];
                &zeros
            } else {
                material_bytes
            };
            ctx.queue.write_buffer(&self.material, 0, write);
            self.material_bytes = material_bytes.to_vec();
        }
        // The fine-channel atlas (STRM-090): the plan's slots that are written this frame go into the texture, and each node's slot word goes into lane y of its tile reference (0: the node reads the blocks).
        let mut atlas_words = vec![0u32; plan.nodes.len().max(1)];
        if let Some(a) = &plan.channel_atlas {
            use planet_generators::channel_atlas::{SLOT_H, SLOT_W};
            let (cols, _) = atlas_grid();
            for n in &a.nodes {
                atlas_words[n.node as usize] = n.word;
                if let Some(texels) = &n.texels {
                    ctx.queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &self.atlas,
                            mip_level: 0,
                            origin: wgpu::Origin3d { x: (n.slot % cols) * SLOT_W as u32, y: (n.slot / cols) * SLOT_H as u32, z: 0 },
                            aspect: wgpu::TextureAspect::All,
                        },
                        texels,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(4 * SLOT_W as u32),
                            rows_per_image: Some(SLOT_H as u32),
                        },
                        wgpu::Extent3d { width: SLOT_W as u32, height: SLOT_H as u32, depth_or_array_layers: 1 },
                    );
                }
            }
        }
        // The rain map (REND-097): written when the plan names another map than the texture holds, so a map whose rain changed is on the GPU with the first frame that carries it.
        if let Some(part) = plan.rain.as_ref().filter(|p| self.rain_resident.map(|r| r.0) != Some(p.key)) {
            let map = part.map.as_ref().ok_or(ExecError::MissingRainMap(part.key))?;
            let edge = map.cells() + 1;
            let bytes: Vec<u8> = map.codes().iter().flat_map(|c| c.to_le_bytes()).collect();
            ctx.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.rain,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &bytes,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(2 * edge), rows_per_image: Some(edge) },
                wgpu::Extent3d { width: edge, height: edge, depth_or_array_layers: 6 },
            );
            self.rain_resident = Some((part.key, map.cells()));
        }
        let rain_cells = self.rain_resident.map(|r| r.1);
        // The argument records come from the plan and the slots alone (CON-03: the GPU culls and decides nothing).
        let block_of = |r: &Resident| buffer_of(r.slot, self.pool.block_slots);
        {
            // One tile reference per node (the first word of its slot in its block, its atlas slot word, its rain word and its surface material word: the rule
            // word and the water bit, REND-080); unused entries stay zero.
            let slot_words = (planet_generators::compact::slot_bytes(self.cells) / 4) as u32;
            let mut bytes = vec![0u8; REF_BYTES as usize * plan.nodes.len().max(1)];
            for (i, d) in plan.nodes.iter().enumerate() {
                let r = &self.tiles[&d.tile];
                let local = r.slot.index % self.pool.block_slots;
                let material_word = plan.surface_material.as_ref().and_then(|m| m.node_words.get(i).copied()).unwrap_or(0);
                let material_word =
                    planet_frame::surface_material::with_lake_mark(material_word, lake_marks.get(i).copied().unwrap_or(false));
                let rain_word = match (&plan.rain, rain_cells) {
                    (Some(part), Some(cells)) => part.word(i as u32, d.tile, cells),
                    _ => 0,
                };
                let words = [local * slot_words, atlas_words[i], rain_word, material_word];
                for (k, v) in words.iter().enumerate() {
                    bytes[i * REF_BYTES as usize + 4 * k..i * REF_BYTES as usize + 4 * k + 4].copy_from_slice(&v.to_le_bytes());
                }
            }
            ctx.queue.write_buffer(&set.refs, 0, &bytes);
            stats.tile_ref_bytes = bytes.len() as u64;
        }
        // The pass's draws grouped by class (whole nodes, then the nodes drawn over some quadrants) and by block, the plan's order within
        // each (REND-015, REND-089): both modes draw in this order, so they draw the same picture even where two tiles tie in depth.
        let grouped = build_draw_list_grouped(
            &plan.nodes.iter().map(|d| (block_of(&self.tiles[&d.tile]), d.quadrants != planet_frame::ALL_QUADRANTS)).collect::<Vec<_>>(),
            self.index_count,
        );
        let indirect = (self.draw_mode == DrawMode::Indirect).then_some(&grouped);
        if let Some(list) = indirect {
            ctx.queue.write_buffer(&set.args, 0, &list.record_bytes());
            stats.argument_bytes = list.argument_bytes();
        }
        let refs_ms = refs_phase.elapsed().as_secs_f64() * 1000.0;

        let timing = if timed { self.timing.as_ref() } else { None };
        let stamps = timing.map(|t| crate::gpu_timing::Stamps::new(&t.queries));
        self.used.timestamps |= timing.is_some() && wait;
        let encode_phase = std::time::Instant::now();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("terrain") });
        // The lit path draws into its scene target with its own pipelines and clears to black without coverage; the debug path
        // is the plan's colour target as before.
        if let (Some(l), Some(lit)) = (self.lit.as_mut(), plan.lit.as_ref()) {
            // The compiled graph, the parameters and, with an atmosphere, the tables and the frame's block; then the passes that come
            // before the terrain (the sky-view table and the aerial-perspective volume).
            l.path.prepare(ctx, lit, &plan.camera, water_frame);
            l.path.record_pre(&mut encoder, stamps.as_ref());
        }
        let atmosphere_frame = plan.lit.as_ref().is_some_and(|l| l.atmosphere.is_some());
        // A frame with the cover part keeps the terrain's depth for the cover pass (REND-096).
        let cover_frame = self.cover.is_some() && plan.lit.is_some() && plan.cover.as_ref().is_some_and(|c| !c.draws.is_empty());
        // A plan that carries the surface material part draws through the pipelines with the function compiled in (REND-080), made on the first such frame;
        // a measurement variant never does (its share holds the function).
        let material_frame =
            plan.surface_material.is_some() && plan.lit.is_some() && self.lit.is_some() && self.measure_variant == MeasureVariant::Product;
        if material_frame {
            let views = plan.lit.as_ref().is_some_and(|l| l.view.index() >= 14);
            // The material pipelines take `sm_mean` generated from the plan's table (SPIKE-161 (b); made again when the table's baked words change).
            // REND-091: the uniform's bytes (with the pack bound, the slots' layers that the generated masks bake in), not the plan's raw table.
            let gen = (!material_bytes.is_empty()).then_some(material_bytes);
            let key = gen.map_or(0, crate::material::sm_gen_key);
            let l = self.lit.as_ref().expect("checked");
            if atmosphere_frame && l.atmosphere_material.as_ref().is_none_or(|(v, k, _)| *v != views || *k != key) {
                let made = self.atmosphere_terrain_pipelines(ctx, true, views, gen);
                self.lit.as_mut().expect("checked").atmosphere_material = Some((views, key, made));
                self.lit_objects += 2;
            } else if !atmosphere_frame && l.material.as_ref().is_none_or(|(v, k, _)| *v != views || *k != key) {
                let made = self.lit_terrain_pipelines(ctx, true, views, gen);
                self.lit.as_mut().expect("checked").material = Some((views, key, made));
                self.lit_objects += 2;
            }
        }
        let lit_gpu = plan.lit.as_ref().and(self.lit.as_ref());
        let (color_target, pipeline, pipeline_cut) = match (lit_gpu, plan.lit.as_ref()) {
            (Some(l), Some(lit)) if atmosphere_frame && material_frame => {
                let (_, _, (p, pc)) = l.atmosphere_material.as_ref().expect("made above");
                (l.path.terrain_target(lit), p, pc)
            }
            (Some(l), Some(lit)) if atmosphere_frame => (
                l.path.terrain_target(lit),
                l.atmosphere_pipeline.as_ref().expect("atmosphere enabled"),
                l.atmosphere_pipeline_cut.as_ref().expect("atmosphere enabled"),
            ),
            (Some(l), _) if material_frame => {
                let (_, _, (p, pc)) = l.material.as_ref().expect("made above");
                (l.path.hdr_view(), p, pc)
            }
            (Some(l), _) => (l.path.hdr_view(), &l.pipeline, &l.pipeline_cut),
            _ => (&self.color_view, &self.compact.pipeline, &self.compact.pipeline_cut),
        };
        // The nodes drawn over some quadrants (STRM-016) go in their own draws after the whole ones, through the pipeline with the cut on.
        let masked: Vec<bool> = plan.nodes.iter().map(|d| d.quadrants != planet_frame::ALL_QUADRANTS).collect();
        let any_masked = masked.iter().any(|m| *m);
        {
            let [r, g, b, a] = if lit_gpu.is_some() { [0.0; 4] } else { plan.clear_color.map(|v| f64::from(v) / 255.0) };
            // The lit pipelines write `sun-direct` (REND-051) as their second target; the debug path has one target.
            let attachments = [
                Some(wgpu::RenderPassColorAttachment {
                    view: color_target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }), store: wgpu::StoreOp::Store },
                }),
                lit_gpu.map(|l| wgpu::RenderPassColorAttachment {
                    view: l.path.sun_direct_view(),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                }),
            ];
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("terrain-pass"),
                color_attachments: &attachments[..if lit_gpu.is_some() { 2 } else { 1 }],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    // The composite and the water pass read the depth, so an atmosphere or water frame keeps it.
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: if atmosphere_frame || water_frame || shadow_frame || cover_frame {
                            wgpu::StoreOp::Store
                        } else {
                            wgpu::StoreOp::Discard
                        },
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: crate::gpu_timing::render_writes(stamps.as_ref(), crate::gpu_timing::GpuPass::Terrain),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipeline);
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(0, &set.bind, &[]);
            pass.set_bind_group(1, &set.frame_bind, &[]);
            if let Some(a) = lit_gpu.filter(|_| atmosphere_frame).and_then(|l| l.path.atmosphere()) {
                pass.set_bind_group(3, a.terrain_bind(), &[]);
            }
            // The block bound to group 2: a node of another block rebinds it (the lowest-slot-first free list keeps a settled view in
            // one or two blocks). One run per class and block (`grouped`): the whole nodes' runs, then the cut nodes' through the cut pipeline;
            // the layouts are the same, so the bind groups stay bound across the switch.
            let mut bound: Option<u32> = None;
            for class in [false, true] {
                if class {
                    if !any_masked {
                        break;
                    }
                    pass.set_pipeline(pipeline_cut);
                }
                for run in &grouped.runs {
                    if masked[grouped.records[run.first as usize].first_instance as usize] != class {
                        continue;
                    }
                    let b = run.buffer.0;
                    if bound != Some(b) {
                        pass.set_bind_group(2, &self.compact.blocks[b as usize].as_ref().expect("block of a resident tile").bind, &[]);
                        bound = Some(b);
                    }
                    if indirect.is_some() {
                        // One multi-draw per run; each record's first instance is its node's index.
                        pass.multi_draw_indexed_indirect(&set.args, u64::from(run.first) * DRAW_RECORD_BYTES, run.count);
                        stats.encoded_draws += 1;
                    } else {
                        for r in &grouped.records[run.first as usize..(run.first + run.count) as usize] {
                            pass.draw_indexed(0..self.index_count, 0, r.first_instance..r.first_instance + 1);
                            stats.encoded_draws += 1;
                        }
                    }
                }
            }
            stats.draw_calls = plan.nodes.len() as u32;
            stats.triangles = plan.nodes.len() as u64 * u64::from(self.index_count) / 3;
            // The scale references (REND-036), in the same pass: the terrain's depth decides what they hide and what hides them.
            if let (Some(l), Some(lit)) = (lit_gpu, plan.lit.as_ref()) {
                if !self.scale_refs.is_empty() {
                    let factor = planet_frame::look::pre_exposure_factor_with(&lit.units, f64::from(lit.exposure.pre_ev100())) as f32;
                    l.refs.upload(ctx, &plan.view_projection, lit.sun_dir, factor, plan.camera.position.0, &self.scale_refs);
                    l.refs.draw(&mut pass);
                    stats.draw_calls += 1;
                }
            }
        }
        // The shadow passes read the depth the terrain pass wrote, so the frame's commands are split here: the terrain pass goes first, then
        // the gather, march, upsample and temporal pass (their own submissions, in queue order), then the rest of the frame, which applies
        // the resolved visibility to `sun-direct` (REND-051). The path is taken out so it can read the renderer.
        let mut shadow_path: Option<crate::shadow_path::ShadowPath> = None;
        if shadow_frame {
            ctx.queue.submit([encoder.finish()]);
            let mut path = self.shadow.take().expect("shadow enabled");
            let frame = self.shadow_frame.take().expect("shadow frame set");
            let unresident = path.run(ctx, self, &frame, &self.depth_view, self.size);
            self.shadow_unresident = unresident;
            // The frame carries this frame's deltas (dirty rectangles, floor tiles, a cut): it is spent, the app sets the next.
            drop(frame);
            shadow_path = Some(path);
            encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("terrain-post") });
        }
        let visibility_view = shadow_path.as_ref().and_then(|p| p.visibility_view());
        // The shadow applies to the direct sun term before the water pass copies the scene (the seabed seen through the water is lit).
        if let (Some(l), Some(lit)) = (lit_gpu, plan.lit.as_ref()) {
            l.path.record_shadow_apply(ctx, &mut encoder, lit, visibility_view.as_ref());
        }
        // A plan that names cells while the pass does not exist (a replay on a fresh renderer) counts them missing, never silently.
        if let (None, Some(cp)) = (self.cover.as_ref(), plan.cover.as_ref()) {
            stats.cover.cells_missing = cp.draws.len() as u32;
        }
        // The cover pass (REND-096): the resident cells of the plan over the lit scene target, tested against the terrain's depth, before the water copies the scene.
        if let (Some(c), Some(cp), Some(_), Some(lit)) = (self.cover.as_ref(), plan.cover.as_ref(), lit_gpu, plan.lit.as_ref()) {
            stats.cover = c.record(ctx, &mut encoder, cp, lit, &plan.camera, plan.view_projection, color_target, &self.depth_view);
        }
        if let (true, Some(w), Some(wp), Some(l), Some(lit)) =
            (water_frame, self.water.as_ref(), plan.water.as_ref(), lit_gpu, plan.lit.as_ref())
        {
            // The scene target is copied (the water reads the seabed through itself, and a pass cannot sample what it draws into),
            // then the terrain grid is drawn again at the water level over the same target and depth.
            encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: l.path.terrain_texture(lit),
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyTextureInfo {
                    texture: &w.copy,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d { width: self.size.0, height: self.size.1, depth_or_array_layers: 1 },
            );
            let flavour = if atmosphere_frame { w.atmosphere.as_ref().expect("atmosphere water enabled") } else { &w.plain };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("water-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: if atmosphere_frame { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard },
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: crate::gpu_timing::render_writes(stamps.as_ref(), crate::gpu_timing::GpuPass::Water),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.set_pipeline(&flavour.compact);
            pass.set_bind_group(0, &set.bind, &[]);
            pass.set_bind_group(1, &set.frame_bind, &[]);
            // The water reads the same visibility for its sun terms (REND-051).
            let shadowed_bind = visibility_view
                .as_ref()
                .map(|v| w.bind_with_visibility(device, if atmosphere_frame { l.path.atmosphere() } else { None }, v));
            pass.set_bind_group(3, shadowed_bind.as_ref().unwrap_or(&flavour.bind), &[]);
            let mut bound: Option<u32> = None;
            for n in &wp.nodes {
                let i = n.node as usize;
                let b = block_of(&self.tiles[&plan.nodes[i].tile]).0;
                if bound != Some(b) {
                    pass.set_bind_group(2, &self.compact.blocks[b as usize].as_ref().expect("block of a resident tile").bind, &[]);
                    bound = Some(b);
                }
                pass.draw_indexed(0..self.index_count, 0, i as u32..i as u32 + 1);
                stats.water_draws += 1;
            }
        }
        if let Some(l) = self.lit.as_ref().filter(|_| plan.lit.is_some()) {
            l.path.record_post(&mut encoder, &self.color_view, stamps.as_ref());
        }
        // Every pass that took timestamps resolves its own pair (an unwritten query is never resolved), then the used range is copied.
        let written = stamps.as_ref().map_or(0, |s| s.written());
        if let Some(t) = timing {
            let mut top = 0u64;
            for p in crate::gpu_timing::GpuPass::ALL.into_iter().filter(|p| written & (1 << *p as u16) != 0) {
                let q = p.first_query();
                let at = (p as u64) * crate::gpu_timing::RESOLVE_STRIDE;
                encoder.resolve_query_set(&t.queries, q..q + 2, &t.resolve, at);
                top = top.max(at + 16);
            }
            if top > 0 {
                encoder.copy_buffer_to_buffer(&t.resolve, 0, &t.readback, 0, top);
            }
        }
        let command_buffer = encoder.finish();
        let encode_ms = encode_phase.elapsed().as_secs_f64() * 1000.0;
        let submit_phase = std::time::Instant::now();
        let index = ctx.queue.submit([command_buffer]);
        let submit_ms = submit_phase.elapsed().as_secs_f64() * 1000.0;
        let cpu_phases = CpuPhases { node_build_ms, node_write_ms, refs_ms, encode_ms, submit_ms };
        if let Some(mut path) = shadow_path {
            // J's shadow view (VIEW-054): the resolved visibility as grey over the picture.
            if plan.lit.as_ref().is_some_and(|l| l.view == planet_frame::look::shading::ShadeView::Shadow) {
                path.draw_visibility(ctx, &self.depth_view, &self.color_view);
            }
            self.shadow = Some(path);
        }
        let retired = std::sync::Arc::clone(&self.retired);
        ctx.queue.on_submitted_work_done(move || {
            retired.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        self.in_flight.push_back(index);
        let cpu_ms = started.elapsed().as_secs_f64() * 1000.0;
        if !wait {
            return Ok((FrameTiming { cpu_ms, total_ms: cpu_ms, cpu_phases, ..Default::default() }, stats));
        }
        ctx.device.poll(wgpu::PollType::wait_indefinitely()).expect("device poll failed");
        let total_ms = started.elapsed().as_secs_f64() * 1000.0;
        let passes = timing
            .filter(|_| written != 0)
            .map(|t| {
                let slice = t.readback.slice(..);
                slice.map_async(wgpu::MapMode::Read, |r| r.expect("timestamp map failed"));
                ctx.device.poll(wgpu::PollType::wait_indefinitely()).expect("device poll failed");
                let data = slice.get_mapped_range().expect("timestamp range");
                let tick = |k: usize| u64::from_le_bytes(data[k * 8..k * 8 + 8].try_into().expect("8 bytes"));
                let stride = (crate::gpu_timing::RESOLVE_STRIDE / 8) as usize;
                let ticks: Vec<u64> = (0..crate::gpu_timing::PASS_QUERIES as usize).map(|q| tick((q / 2) * stride + q % 2)).collect();
                // A zero or negative interval is a broken query, not a free frame: `from_ticks` reports nothing instead of 0 ms.
                let out = crate::gpu_timing::PassTimes::from_ticks(&ticks, written, f64::from(ctx.queue.get_timestamp_period()));
                drop(data);
                t.readback.unmap();
                out
            })
            .unwrap_or_default();
        let (gpu_ms, water_gpu_ms) = (passes.get(crate::gpu_timing::GpuPass::Terrain), passes.get(crate::gpu_timing::GpuPass::Water));
        self.reap();
        Ok((FrameTiming { cpu_ms, total_ms, gpu_ms, water_gpu_ms, passes, cpu_phases }, stats))
    }

    /// The colour target the terrain pass draws into, for the window's blit (`window.rs`).
    pub(crate) fn color_view(&self) -> &wgpu::TextureView {
        &self.color_view
    }

    /// The size of the colour target in pixels.
    pub fn target_size(&self) -> (u32, u32) {
        self.size
    }

    /// Read the last rendered frame back.
    pub fn read_color(&self, ctx: &GpuContext) -> RgbaFrame {
        read_rgba8(ctx, &self.color, self.size.0, self.size.1)
    }
}

/// The compact pools of a one-shot render of `nodes` nodes: blocks just large enough for the tiles (a block never over 128 MiB, so
/// a big plan spans several blocks).
fn one_shot_pool(nodes: usize, cells: u32) -> Result<PoolConfig, String> {
    let slot = planet_generators::compact::slot_bytes(cells);
    let nodes = u32::try_from(nodes.max(1)).map_err(|e| e.to_string())?;
    let block_slots = nodes.min(planet_frame::pool::block_slots_in(planet_frame::pool::COMPACT_BLOCK_BYTES, cells)).max(1);
    let blocks = u64::from(nodes.div_ceil(block_slots));
    let share = planet_streaming::budget::FIXED_RESERVE_BYTES + blocks * u64::from(block_slots) * slot;
    planet_frame::pool::compact_format_pool_with(share, cells, block_slots, 1)
}

/// Execute the plan on the GPU with the compact tiles of its nodes and read the frame back: the one-shot wrapper over
/// [`TerrainRenderer`]. The renderer's pools are sized to the plan (one block just large enough for its tiles).
pub fn execute_terrain_tiles(ctx: &GpuContext, plan: &TerrainPlan, tiles: &[&CompactTile]) -> Result<(RgbaFrame, TerrainStats), ExecError> {
    execute_terrain_tiles_preview(ctx, plan, tiles, &[], 0.0)
}

/// [`execute_terrain_tiles`] with the edit preview (REND-033): the nodes of the plan flagged `preview` show the delta of `stamps` on the
/// body of radius `radius_m`. An empty list is [`execute_terrain_tiles`] exactly.
pub fn execute_terrain_tiles_preview(
    ctx: &GpuContext,
    plan: &TerrainPlan,
    tiles: &[&CompactTile],
    stamps: &[planet_frame::preview::PreviewStamp],
    radius_m: f64,
) -> Result<(RgbaFrame, TerrainStats), ExecError> {
    execute_terrain_tiles_preview_split(ctx, plan, tiles, stamps, stamps.len(), radius_m)
}

/// [`execute_terrain_tiles_preview`] where only the first `delta_len` of `stamps` are the delta of an edit in flight and the rest are the
/// transient preview (VIEW-036): a node flagged `transient_only` applies only the latter.
pub fn execute_terrain_tiles_preview_split(
    ctx: &GpuContext,
    plan: &TerrainPlan,
    tiles: &[&CompactTile],
    stamps: &[planet_frame::preview::PreviewStamp],
    delta_len: usize,
    radius_m: f64,
) -> Result<(RgbaFrame, TerrainStats), ExecError> {
    let lookup: HashMap<_, _> = tiles.iter().map(|t| (t.id(), *t)).collect();
    let cells = plan.cells;
    let pool = one_shot_pool(plan.nodes.len(), cells).map_err(ExecError::BadPool)?;
    let mut renderer = TerrainRenderer::with_pools(ctx, plan.size, cells, pool);
    renderer.set_preview(stamps, radius_m);
    renderer.preview_delta_len = delta_len.min(renderer.preview.0.len());
    for d in &plan.nodes {
        let t = lookup.get(&d.tile).ok_or(ExecError::MissingTile(d.tile))?;
        renderer.upload_tile(ctx, t)?;
    }
    let (_, mut stats) = renderer.render(ctx, plan, false)?;
    stats.vertex_bytes = renderer.uploaded_bytes;
    Ok((renderer.read_color(ctx), stats))
}

#[cfg(test)]
mod one_shot_tests {
    use super::*;

    // spec: REND-070, REND-065, REND-030, CON-28, TEST-194
    #[test]
    fn the_lit_fragments_tint_by_the_sea_level_alone_and_read_no_water_record() {
        // Replaces the unit test of #1818 (`the_lit_fragments_tint_by_the_water_pass_records_...`, which required `tint_height` to read a lake node's record and mask): the tint of the ground is its height above
        // the sea's level in every lit fragment, whatever the water pass records, so no mask or record boundary (a node edge) cuts the tint (frames 55698, 7317).
        let tail = SHADER_TAIL;
        assert!(!tail.contains("tint_height"), "no tint function that reads the water pass's records");
        assert!(
            !tail.contains("water_nodes") && !tail.contains("lake_mask_at"),
            "the terrain shader reads neither the water records nor the lake mask"
        );
        let atmo = crate::atmosphere::terrain_atmosphere_source();
        assert!(!atmo.contains("tint_height"));
        // Both lighting paths take the height above the sea's level for the shading and the detail.
        assert!(tail.contains("climate.x, climate.y, in.height - g.extra.x"), "the lit fragment tints by the height above the sea's level");
        assert!(
            atmo.contains("climate.x, climate.y, in.height - g.extra.x"),
            "the atmosphere path tints by the height above the sea's level"
        );
        // The shared head declares the record and the lake mask read once (the water pass reads them, and the surface material's lake term, REND-092; never
        // the tint).
        let water = crate::water::water_compact_source(32, false);
        assert_eq!(water.matches("var<storage, read> water_nodes").count(), 1);
        assert_eq!(water.matches("struct WaterNodeRec").count(), 1);
        assert_eq!(water.matches("fn lake_mask_at(").count(), 1);
    }

    // spec: REND-070, REND-092, TEST-194, TEST-233
    #[test]
    fn the_tint_reads_no_water_record_and_only_the_lake_term_reads_one_under_the_water_pass_predicate() {
        // The body of the WGSL function `name` in `source` (to its closing brace at the line start).
        fn body<'a>(source: &'a str, name: &str) -> &'a str {
            let i = source.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("no fn {name}"));
            let j = source[i..].find("\n}\n").expect("the function's end") + i;
            &source[i..j]
        }
        // The tint paths (both lightings) name neither the record, the mask nor the draw predicate.
        for (path, src) in [("lit tail", SHADER_TAIL.to_string()), ("atmosphere", crate::atmosphere::terrain_atmosphere_source())] {
            for name in ["water_nodes", "lake_mask_at", "lake_cover", "water_wet", "water_drawn", "material_lake"] {
                assert!(!src.contains(name), "the {path} tint path reads `{name}`");
            }
        }
        // In the terrain shader the record is read once, by the lake term, and the term is gated by the water pass's own predicate.
        let terrain = crate::compact::compact_terrain_shader(32);
        assert_eq!(terrain.matches("water_nodes[").count(), 1, "one read of the water records");
        let lake = body(&terrain, "material_lake");
        assert!(lake.contains("water_nodes[node_index]"));
        assert!(
            lake.contains("material_lake_depth(rec.a.x, height, lake_cover(rec.mask, aux))"),
            "the lake term reads the water pass's cover"
        );
        assert!(body(&terrain, "material_lake_depth").contains("water_wet(d, cover)"), "the lake term uses the draw predicate");
        assert!(body(&terrain, "water_drawn").contains("water_wet(depth, lake_cover(mask_word, aux))"));
        for f in ["material_lake", "material_lake_depth"] {
            assert!(!body(&terrain, f).contains(">= 0.5") && !body(&terrain, f).contains("lake_mask_at"), "no second threshold in {f}");
        }
        // The lake term feeds only the surface material's drivers.
        assert_eq!(terrain.matches("material_lake(").count(), 3, "the definition and the two driver paths");
        assert!(body(&terrain, "material_drivers").contains("material_lake(in.node_index, word, in.height, in.aux)"));
        assert!(body(&terrain, "sm_drivers").contains("material_lake(in.node_index, word, in.height, in.aux)"));
        // The water pass discards by the same predicate and has no threshold of its own.
        let water = crate::water::water_compact_source(32, false);
        let fs = body(&water, "fs_water");
        assert!(fs.contains("!water_drawn(rec.mask, in.depth, in.aux)"));
        assert!(!fs.contains("lake_mask_at"));
        assert_eq!(water.matches("fn water_drawn(").count(), 1);
        assert_eq!(water.matches("fn water_wet(").count(), 1);
        // The constants are the frame's: the wet cover (the water pass's and the CPU's `lake_liquid`) and the lake mark.
        let wet_cover = format!("cover >= {:?}", planet_frame::surface_material::LAKE_MASK_WET);
        assert!(body(&terrain, "water_wet").contains(&wet_cover), "water_wet's threshold is not `{wet_cover}`");
        let mark = format!("(word & {:#x}u)", planet_frame::surface_material::NODE_LAKE_BIT);
        assert!(lake.contains(&mark), "material_lake does not test the lake mark as `{mark}`");
    }

    // spec: REND-057
    #[test]
    fn the_detail_octaves_of_neighbouring_scales_do_not_share_a_lattice_orientation_and_no_lattice_is_used_twice() {
        // The calls of the shader: `gd_octave(cell, frac, local, foot [* 0.5], SHIFT u, SALT u, axes)`. An odd salt is the axis-aligned lattice, an even one the lattice turned by 45 degrees
        // (`gd_shear`). The detail octaves have the footprint `foot`, the patch octaves of REND-055 `foot * 0.5`.
        let text = format!("{SHADER_HEAD}{SHADER_TAIL}");
        let mut calls: Vec<(u32, u32, bool)> = Vec::new();
        for call in text.split("gd_octave(cell, frac, local, ").skip(1) {
            let args: Vec<&str> = call.split(')').next().unwrap().split(',').map(str::trim).collect();
            let num = |s: &str| s.trim_end_matches('u').parse::<u32>().unwrap();
            let patch = args[0] != "foot";
            calls.push((num(args[args.len() - 3]), num(args[args.len() - 2]), patch));
        }
        assert_eq!(calls.len(), 8, "four detail octaves, the 64 m and 8 m ones and two patch octaves: {calls:?}");
        // No two octaves share a hash salt, and none shares both its cell size and its orientation (their lattices would coincide).
        let mut salts: Vec<u32> = calls.iter().map(|c| c.1).collect();
        salts.sort_unstable();
        salts.dedup();
        assert_eq!(salts.len(), calls.len(), "a hash salt is used twice: {calls:?}");
        for (i, a) in calls.iter().enumerate() {
            for b in &calls[i + 1..] {
                assert!(!(a.0 == b.0 && a.1 % 2 == b.1 % 2), "two octaves with the same cell size and orientation: {a:?} {b:?}");
            }
        }
        // The detail octaves within a factor of 4 in cell size (shifts at most 2 apart) differ in orientation: a nested lattice shows as a grid of lines where both gradients vanish. The one pair
        // that cannot: the 16 m and 8 m octaves are both turned (the 8 m one is turned so that it does not repeat the 2 m octave's axis-aligned lattice at a factor 4: the numerics review of
        // the 8 m lattice, #1186). A change of this pair is a decision, so the list of exceptions is pinned.
        let mut detail: Vec<(u32, u32)> = calls.iter().filter(|c| !c.2).map(|c| (c.0, c.1)).collect();
        detail.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
        let mut same: Vec<(u32, u32)> = Vec::new();
        for (i, a) in detail.iter().enumerate() {
            for b in &detail[i + 1..] {
                if a.0 - b.0 <= 2 && a.1 % 2 == b.1 % 2 {
                    same.push((a.0, b.0));
                }
            }
        }
        assert_eq!(same, [(9, 8)], "detail octaves of neighbouring scales with one orientation (shift pairs): {same:?}");
    }

    // spec: REND-033
    #[test]
    fn the_shaders_preview_table_holds_the_cap_of_stamps_and_the_globals_fit_the_uniform_limit() {
        let max = planet_frame::preview::MAX_PREVIEW_STAMPS;
        // Two vec4 per stamp: the WGSL array, the bytes of the table and the globals follow the one constant.
        assert!(SHADER_HEAD.contains(&format!("preview: array<vec4<f32>, {}>", 2 * max)), "the WGSL table is {} vec4s", 2 * max);
        assert_eq!(PREVIEW_BYTES, 32 * max as u64);
        // The count and the number of the delta's stamps share extra.w: 6 bits for the count, which the cap must fit.
        assert!(max < 64, "the active count must fit the low 6 bits of extra.w");
        const { assert!(GLOBALS_BYTES <= 65_536, "the globals fit the default uniform binding limit") };
    }

    // spec: REND-030
    #[test]
    fn the_shaders_ramp_function_is_the_references_with_the_same_cap() {
        let cap = format!("min(per_m * d, {:.1})", planet_frame::lod::SHORE_RAMP_MAX_M);
        assert!(
            SHADER_TAIL.contains("fn shore_ramp_at(per_m: f32, d: f32) -> f32") && SHADER_TAIL.contains(&cap),
            "the cap of the WGSL is the reference's"
        );
        assert!(
            SHADER_TAIL.contains("shore_ramp_at(g.extra.z, camera_distance(nodes[in.node_index].origin_rel, in.local))"),
            "the lit fragment ramps with its own distance from the camera"
        );
    }

    // spec: REND-033
    #[test]
    fn the_preview_profiles_of_the_vertex_stage_are_the_stamp_stages_and_a_frame_without_a_preview_never_enters_them() {
        let shader = crate::compact::compact_terrain_shader(16);
        // GEN-026: hill a (1 - x^2)^2; crater a (-bowl + 0.2 rim), bowl = 1 - s(min(x / 0.8, 1)), rim on 0.7..1 at (x - 0.85) / 0.15;
        // plateau w(x) clamp(target - h, -M, M), w = 1 - s(clamp((x - 0.7) / 0.3, 0, 1)).
        for needle in [
            "let q = 1.0 - x * x;",
            "1.0 - smooth01(min(x / 0.8, 1.0))",
            "if (x >= 0.7)",
            "let u = (x - 0.85) / 0.15;",
            "0.2 * rim",
            "1.0 - smooth01(clamp((x - 0.7) / 0.3, 0.0, 1.0))",
            "clamp(a - h, -m, m)",
            "t * t * (3.0 - 2.0 * t)",
        ] {
            assert!(shader.contains(needle), "the preview profile lost '{needle}'");
        }
        // The stage is entered only for a flagged node when the count is above 0, and the normal is touched only then.
        assert!(shader.contains("let previewed = g.extra.w > 0.5 && node.morph.z > 0.5;"));
        assert!(shader.contains("out.normal = normalize(mix(out.normal, vup, flat_w) - grad);"));
        // No planet-radius value in the preview code (CON-11): the distance is the tile-tangent plane's.
        let preview_code = &shader[shader.find("fn preview_profile").unwrap()..shader.find("fn terrain_vertex").unwrap()];
        let code: String = preview_code.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join(
            "
",
        );
        assert!(!code.contains("radius") && !code.contains("6371"));
    }

    // spec: REND-068
    #[test]
    fn the_lit_stages_shade_with_the_bilinear_texel_normal_and_the_debug_views_keep_the_vertex_normal() {
        let body = |shader: &str, f: &str| -> String {
            let at = shader.find(&format!("fn {f}(")).unwrap_or_else(|| panic!("{f} is in the shader"));
            let rest = &shader[at..];
            rest[..rest.find("\n}\n").map_or(rest.len(), |e| e + 3)].to_string()
        };
        let shader = crate::compact::compact_terrain_shader(16);
        let lit = body(&shader, "fs_lit_view");
        assert!(
            lit.contains("tile_normal(in)") && !lit.contains("in.local, in.normal, up"),
            "the lit stage reads the bilinear texel normal"
        );
        assert!(body(&shader, "relief").contains("let n = normalize(in.normal);"), "the relief view keeps the vertex normal");
        assert!(body(&shader, "fs_view").contains("let n = normalize(in.normal) * 0.5"), "the normals view keeps the vertex normal");
        let tile_normal = body(&shader, "tile_normal");
        assert!(
            tile_normal.contains("if (g.extra.w > 0.5 && nodes[in.node_index].morph.z > 0.5) {"),
            "a previewed node keeps the vertex normal"
        );
        // The bilinear blend of the cell's four texels is the tile's own normal (REND-068); the parent's is blended in by the morph factor (REND-078), read only where it is above 0.
        assert!(tile_normal.contains("blend_normal_at(tile_refs[in.node_index].x, in.aux, in.morph)"));
        assert!(body(&shader, "own_normal").contains("normalize(mix(mix(n00, n10, wx), mix(n01, n11, wx), wy))"));
        let blend = body(&shader, "blend_normal_at");
        assert!(
            blend.contains(
                "if (m <= 0.0) {
        return own_normal(slot, aux);"
            ),
            "no parent word is read at morph 0"
        );
        assert!(
            blend.contains(
                "if (m >= 1.0) {
        return parent;"
            ),
            "no own texel is read at morph 1 beyond the blend's"
        );
        assert!(body(&shader, "parent_normal").contains("PARENT_WORD"));
        // The ground detail and the shading take the blended normal (REND-078): the detail's input is `tile_normal(in)` and the lit colour is shaded with the detail's output.
        // SPIKE-161 (a): the entry binds `tile_normal(in)` once (`tn`), for the detail and the material function.
        assert!(
            lit.contains("let tn = tile_normal(in);") && lit.contains("ground_detail(in.node_index, in.local, tn, up,"),
            "the ground detail reads the blended normal"
        );
        assert!(lit.contains("shade_lit(g.mode.x, g.albedo, gd.normal, up,"), "the lit colour is shaded with the detail's normal");
        // The reference renderer has no lit path and keeps its `tile_normal`: the interpolated vertex normal, no blend, no parent read (REND-078).
        let reference = crate::reference::reference_shader();
        let reference_normal = body(&reference, "tile_normal");
        assert!(
            reference_normal.contains("return in.normal;")
                && !reference_normal.contains("blend_normal_at")
                && !reference.contains("PARENT_WORD")
        );
        let atmo: Vec<String> = crate::atmosphere::atmosphere_shaders()
            .into_iter()
            .filter(|(_, s)| s.contains("fn fs_lit_atmo_view("))
            .map(|(_, s)| body(&s, "fs_lit_atmo_view"))
            .collect();
        assert!(
            !atmo.is_empty() && atmo.iter().all(|b| b.contains("tile_normal(in)") && !b.contains("in.local, in.normal, up")),
            "the atmosphere stage reads it too"
        );
    }

    // spec: REND-030
    #[test]
    fn the_node_record_carries_no_ramp_so_the_same_ground_point_ramps_alike_under_a_tile_of_any_level() {
        use planet_core::{PlanetFixed, TileId, Vec3};
        let node = |tile: TileId| planet_frame::TerrainDraw {
            tile,
            level: tile.level(),
            origin: PlanetFixed(Vec3::new(1.0, 2.0, 3.0)),
            camera_relative_origin: [1.0, 2.0, 3.0],
            morph: 0.5,
            morph_start_m: 10.0,
            morph_end_m: 20.0,
            color: [1, 2, 3, 255],
            mesh_key: 7,
            preview: false,
            transient_only: false,
            capped: false,
            stitch: 0,
            fine: 0,
            quadrants: 0b1111,
            state: planet_frame::TileState::default(),
        };
        let (coarse, fine) = (TileId::new(planet_core::Face(0), 17, 1, 1).unwrap(), TileId::new(planet_core::Face(0), 20, 8, 8).unwrap());
        let mut plan = planet_frame::viewer::lit_warm_plan(
            planet_frame::camera::Camera::looking_at_centre(
                PlanetFixed(Vec3::new(0.0, 0.0, 7.0e6)),
                Vec3::new(0.0, 1.0, 0.0),
                1.0,
                1.0,
                1.0,
            ),
            (64, 64),
            32,
            planet_frame::look::LitPlan::fixed(0.0),
        );
        plan.shore_ramp_per_m = 0.01;
        plan.nodes = vec![node(coarse), node(fine)];
        let bytes = node_record_bytes(&plan);
        let word = |record: usize, w: usize| {
            let at = record * NODE_BYTES as usize + 4 * w;
            f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
        };
        for record in 0..2 {
            assert_eq!(word(record, 10), 0.0, "record {record}: word 10 is padding");
            assert_eq!(word(record, 11), [17.0, 20.0][record], "record {record}: word 11 is the tile's level (the overlay's)");
            assert_eq!((word(record, 8), word(record, 9)), (10.0, 20.0), "the morph interval is still there");
        }
    }

    // spec: REND-044
    #[test]
    fn the_measurement_variant_takes_out_the_ground_detail_and_the_product_source_is_untouched() {
        let src = format!("{}{}", crate::compact::compact_terrain_shader(16), crate::atmosphere::terrain_atmosphere_source());
        assert_eq!(src.matches("fn ground_detail(node_index: u32,").count(), 1);
        assert_eq!(measure_source(src.clone(), MeasureVariant::Product), src);
        let no_material = measure_source(src.clone(), MeasureVariant::NoMaterial);
        assert_eq!(no_material.matches("fn ground_detail(node_index: u32,").count(), 1);
        assert_eq!(no_material.matches("fn ground_detail_full(node_index: u32,").count(), 1);
    }

    // spec: REND-034
    #[test]
    fn the_ground_detail_anchor_of_a_node_is_the_cell_of_its_origin_at_a_thirty_second_of_a_metre_so_tiles_agree_on_every_octave() {
        use planet_core::{PlanetFixed, TileId, Vec3};
        let tile = TileId::new(planet_core::Face(0), 17, 1, 1).unwrap();
        let node = |o: Vec3| planet_frame::TerrainDraw {
            tile,
            level: tile.level(),
            origin: PlanetFixed(o),
            camera_relative_origin: [1.0, 2.0, 3.0],
            morph: 0.5,
            morph_start_m: 10.0,
            morph_end_m: 20.0,
            color: [1, 2, 3, 255],
            mesh_key: 7,
            preview: false,
            transient_only: false,
            capped: false,
            stitch: 0,
            fine: 0,
            quadrants: 0b1111,
            state: planet_frame::TileState::default(),
        };
        let mut plan = planet_frame::viewer::lit_warm_plan(
            planet_frame::camera::Camera::looking_at_centre(
                PlanetFixed(Vec3::new(0.0, 0.0, 7.0e6)),
                Vec3::new(0.0, 1.0, 0.0),
                1.0,
                1.0,
                1.0,
            ),
            (64, 64),
            32,
            planet_frame::look::LitPlan::fixed(0.0),
        );
        // Two origins 64 m apart on x (a whole cell of every octave up to 32 m), one of them negative, one at a planet's radius.
        let a = Vec3::new(-6_371_000.4, 0.09375, -3.0);
        let b = Vec3::new(a.x + 64.0, a.y, a.z);
        plan.nodes = vec![node(a), node(b)];
        let bytes = node_record_bytes(&plan);
        // The fourth lane of grid phase k (the record: 48 bytes, then 16 per phase).
        let lane = |record: usize, k: usize| -> [u8; 4] {
            let o = record * NODE_BYTES as usize + 48 + 16 * k + 12;
            bytes[o..o + 4].try_into().unwrap()
        };
        let cell = |record: usize| -> [i32; 3] { [0, 1, 2].map(|k| i32::from_le_bytes(lane(record, k))) };
        let frac = |record: usize| -> [f32; 3] { [3, 4, 5].map(|k| f32::from_le_bytes(lane(record, k))) };
        // The cell is floor(origin * 32) and the fraction the rest: the origin is recovered to f64 precision, 64 m is 2048 cells.
        for (record, o) in [a, b].into_iter().enumerate() {
            for (k, v) in [o.x, o.y, o.z].into_iter().enumerate() {
                let back = (f64::from(cell(record)[k]) + f64::from(frac(record)[k])) / 32.0;
                assert!((back - v).abs() < 1e-6, "record {record} axis {k}: {back} against {v}");
                assert!((0.0..1.0).contains(&frac(record)[k]));
            }
        }
        assert_eq!(cell(1)[0] - cell(0)[0], 2048);
        assert_eq!(frac(0), frac(1), "the fractions agree: the same ground reads the same noise in both tiles");
        // The shader takes an octave's cell as the arithmetic shift of the cell by the octave's bits: for 16 m, 2 m, 25 cm and 3 cm and the optional 64 m and 8 m.
        for shift in [9u32, 6, 3, 0, 11, 8] {
            assert_eq!((cell(1)[0] >> shift) - (cell(0)[0] >> shift), 2048 >> shift, "shift {shift}");
        }
    }

    // spec: REND-016
    #[test]
    fn the_edge_masks_ride_in_the_level_lane_above_the_level_and_the_state_and_a_node_without_masks_keeps_its_record() {
        use planet_core::{PlanetFixed, TileId, Vec3};
        let tile = TileId::new(planet_core::Face(0), 17, 1, 1).unwrap();
        let node = |stitch: u8, fine: u8, state: planet_frame::TileState| planet_frame::TerrainDraw {
            tile,
            level: tile.level(),
            origin: PlanetFixed(Vec3::new(1.0, 2.0, 3.0)),
            camera_relative_origin: [1.0, 2.0, 3.0],
            morph: 0.5,
            morph_start_m: 10.0,
            morph_end_m: 20.0,
            color: [1, 2, 3, 255],
            mesh_key: 7,
            preview: false,
            transient_only: false,
            capped: false,
            stitch,
            fine,
            quadrants: 0b1111,
            state,
        };
        let mut plan = planet_frame::viewer::lit_warm_plan(
            planet_frame::camera::Camera::looking_at_centre(
                PlanetFixed(Vec3::new(0.0, 0.0, 7.0e6)),
                Vec3::new(0.0, 1.0, 0.0),
                1.0,
                1.0,
                1.0,
            ),
            (64, 64),
            32,
            planet_frame::look::LitPlan::fixed(0.0),
        );
        use planet_frame::TileState;
        plan.nodes = vec![node(0, 0, TileState::Exact), node(0b0011, 0b0101, TileState::Stale), node(0b1111, 0b1111, TileState::Previewed)];
        let bytes = node_record_bytes(&plan);
        let lane = |record: usize| {
            let at = record * NODE_BYTES as usize + 4 * 11;
            f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
        };
        assert_eq!(lane(0), 17.0, "no masks, exact: the level alone, as before");
        let (stale, previewed) = (TileState::Stale.code() as f32, TileState::Previewed.code() as f32);
        assert_eq!(lane(1), 17.0 + 32.0 * stale + 256.0 * f32::from(0b0011u8 | (0b0101u8 << 4)));
        assert_eq!(lane(2), 17.0 + 32.0 * previewed + 256.0 * 255.0);
        // The shader's decode: the level modulo 32, the state above it modulo 8, the masks above 256 (stitch low, fine high).
        for record in 0..3 {
            let word = lane(record) as u32;
            assert_eq!(word % 32, 17);
            assert_eq!((word / 32) % 8, [0, stale as u32, previewed as u32][record]);
            assert_eq!(word >> 8, [0, 0b0011 | (0b0101 << 4), 255][record]);
        }
    }

    // spec: REND-016
    #[test]
    fn a_one_shot_plan_larger_than_a_block_spans_several_blocks_instead_of_failing() {
        for (nodes, cells) in [(1usize, 32u32), (100, 16), (14_639, 32), (14_640, 32), (32_768, 32), (4_000, 64)] {
            let pool = one_shot_pool(nodes, cells).unwrap_or_else(|e| panic!("{nodes} nodes at cells {cells}: {e}"));
            assert!(pool.main_slots() as usize >= nodes, "{nodes} nodes at cells {cells}: {} slots", pool.main_slots());
            assert!(pool.block_bytes() <= planet_frame::pool::COMPACT_BLOCK_BYTES);
        }
    }
}

#[cfg(test)]
mod river_atlas_tests {
    use super::*;

    // spec: REND-061
    #[test]
    fn the_atlas_holds_every_slot_with_its_border_and_a_padded_slot_repeats_its_edges() {
        let (cols, rows) = river_atlas_grid();
        assert!(cols * rows >= RIVER_SLOTS && (cols - 1) * rows < RIVER_SLOTS, "{cols} x {rows} for {RIVER_SLOTS} slots");
        let (w, h) = river_atlas_size(32);
        assert_eq!((w, h), (cols * 35, rows * 35));
        assert!(w <= 8192 && h <= 8192, "the atlas fits the portable texture size: {w} x {h}");
        // The slot index and the size fit the node's word: 16 bits of slot, 8 of strength, 8 of size.
        const { assert!(RIVER_SLOTS <= 0xffff) };
        // A 3 x 3 slot padded by one texel: the corners repeat the corner codes, the edges the edge codes.
        let codes: Vec<u8> = (1..=9).collect();
        let p = pad_coverage(&codes, 3);
        assert_eq!(p.len(), 25);
        let row = |y: usize| p[y * 5..y * 5 + 5].to_vec();
        assert_eq!(row(0), vec![1, 1, 2, 3, 3]);
        assert_eq!(row(1), vec![1, 1, 2, 3, 3]);
        assert_eq!(row(2), vec![4, 4, 5, 6, 6]);
        assert_eq!(row(3), vec![7, 7, 8, 9, 9]);
        assert_eq!(row(4), vec![7, 7, 8, 9, 9]);
    }
    // spec: REND-061
    #[test]
    fn every_slot_with_its_border_lies_inside_the_atlas_for_the_cells_a_device_takes_and_the_others_are_refused() {
        for cells in [16u32, 32, 64, 128] {
            river_atlas_fits(cells, 8192).unwrap_or_else(|e| panic!("cells {cells}: {e}"));
            let (w, h) = river_atlas_size(cells);
            let (cols, rows) = river_atlas_grid();
            let (size, stride) = (cells + 1, cells + 3);
            for slot in 0..RIVER_SLOTS {
                // The shader's origin of a slot's first sample, and its last: inside the slot's border, inside the atlas.
                let (ox, oy) = ((slot % cols) * stride + 1, (slot / cols) * stride + 1);
                assert!(
                    slot / cols < rows && ox + size < w && oy + size < h,
                    "cells {cells}, slot {slot}: ({ox}, {oy}) + {size} in {w} x {h}"
                );
            }
        }
        let e = river_atlas_fits(256, 8192).expect_err("an atlas of 256-cell nodes is over the portable limit");
        assert!(e.contains("limit") || e.contains("8 bits"), "{e}");
        assert!(river_atlas_fits(16, 1024).is_ok() && river_atlas_fits(128, 4096).is_err());
    }

    // spec: REND-080
    #[test]
    fn the_product_pipelines_compile_the_surface_material_function_out_and_only_the_material_pipelines_turn_it_on() {
        // The constant: false unless a pipeline sets it, and only the material pipelines do.
        let set = |cut: bool, material: bool| -> Vec<(&str, f64)> { lit_fragment_options(cut, material, false).constants.to_vec() };
        assert_eq!(set(false, false), Vec::<(&str, f64)>::new());
        assert_eq!(set(true, false), vec![("CUT_QUADRANTS", 1.0)]);
        assert!(set(false, true).contains(&("SURFACE_MATERIAL", 1.0)) && set(true, true).contains(&("SURFACE_MATERIAL", 1.0)));
        assert!(set(true, true).contains(&("CUT_QUADRANTS", 1.0)));
        let shader = crate::compact::compact_terrain_shader(16);
        assert!(shader.contains("override SURFACE_MATERIAL: bool = false;"), "the default leaves the function out");
        // Both entries into the function return before any of it when the constant is false: the backend drops the rest.
        for f in ["material_lit", "material_view_colour"] {
            let at = shader.find(&format!("fn {f}(")).unwrap_or_else(|| panic!("{f} is in the shader"));
            let first = shader[at..].lines().nth(1).unwrap_or("").trim();
            assert_eq!(first, "if (!SURFACE_MATERIAL) {", "{f} starts with the constant's early return");
        }
        // The lit stages reach the function only through those two.
        for (src, stage) in [(shader.clone(), "fs_lit_view"), (crate::atmosphere::terrain_atmosphere_source(), "fs_lit_atmo_view")] {
            let at = src.find(&format!("fn {stage}(")).unwrap();
            let rest = &src[at..];
            let body = &rest[..rest.find("\n}\n").map_or(rest.len(), |e| e + 3)];
            for inner in ["material_shade(", "material_weights_of(", "material_drivers(", "material_breakup("] {
                assert!(!body.contains(inner), "{stage} calls {inner} directly");
            }
        }
    }
}
