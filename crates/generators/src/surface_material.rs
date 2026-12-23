//! The surface material point query (GEN-221, ADR 0138): what the ground is made of at a direction, as the weights of the body's surface material table
//! (WDEF-021), one f64 function of keyed reads at fixed cells, never of resident tiles; and the break-up noise on world cells (GEN-222).
//!
//! The renderer's function (E3) is presentation and is checked against this one; placement, physics, sounds and effects read this one.

use planet_core::cube::{direction_to_face, FaceMapping, TangentWarp};
use planet_core::hash::hash_u64s;
use planet_core::{TileId, Vec3};
use planet_world_def::surface_material::{SurfaceMaterialTable, BREAKUP_CHANNEL, DRIVER_CHANNELS};
use planet_world_def::{BodyId, WorldDefinition};

use crate::channels::ChannelSource;
use crate::climate::CLIMATE_EDGE;
use crate::height::HeightField;
use crate::ocean::{ocean_at, OceanLattice};

/// Version of the point query's function (GEN-221): part of the surface material hash (WDEF-022).
pub const MATERIAL_FUNCTION_VERSION: u32 = 1;
/// The one implementation of the function (CON-07): the CPU canonical one.
pub const MATERIAL_IMPLEMENTATION_ID: &str = "surface-material-v1";
/// Version of the break-up noise (GEN-222): part of the surface material hash.
pub const BREAKUP_VERSION: u32 = 1;
/// The level and cells of the fixed tiles the slope and the climate are read from (GEN-221): the landform scale, about 38 m on the Earth.
pub const MATERIAL_SLOPE_LEVEL: u8 = 13;
pub const MATERIAL_SLOPE_CELLS: u32 = 32;
/// The largest body radius the break-up's cells cover (GEN-222): `32 R` stays under 2^31 with 10 % margin.
pub const MAX_BREAKUP_RADIUS_M: f64 = 6.0e7;
/// The break-up's octaves: `(shift, salt, amplitude)` in 1/32 m cells (GEN-222).
pub const BREAKUP_OCTAVES: [(u32, u32, f64); 2] = [(10, 4, 0.65), (8, 5, 0.35)];

/// The liquid over a direction (GEN-221): the depth of liquid at `d` over ground at height `h_m`. The caller always gives one: the body's connected sea
/// from its ocean mask, and lakes where it holds them.
pub trait LiquidSource: Sync {
    /// An identity of the source (its mask and level): equal sources give equal numbers.
    fn identity(&self) -> u64;
    /// The depth in metres at `d` over ground at height `h_m` above the datum, 0 where no liquid covers it.
    fn depth_m(&self, d: Vec3, h_m: f64) -> Result<f64, String>;
}

/// The body's connected sea (WDEF-006): `max(W - h, 0)` where the ocean mask holds `d` (`ocean_at`), else 0. No lake.
pub struct SeaLiquid<'a> {
    pub ocean: &'a dyn OceanLattice,
    /// An identity of the mask (the store's or the bake's), folded into the source's.
    pub ocean_identity: u64,
    pub level_m: f64,
}

impl LiquidSource for SeaLiquid<'_> {
    fn identity(&self) -> u64 {
        hash_u64s(0x7365_616c, &[self.ocean_identity, self.level_m.to_bits(), u64::from(self.ocean.res())])
    }
    fn depth_m(&self, d: Vec3, h_m: f64) -> Result<f64, String> {
        let wet = ocean_at(self.ocean, d).map_err(|e| format!("the ocean mask at {d:?}: {e:?}"))?;
        Ok(if wet { (self.level_m - h_m).max(0.0) } else { 0.0 })
    }
}

/// The 32-bit integer hash of the break-up (GEN-222).
pub fn breakup_hash(i: i64, j: i64, plane: u32, salt: u32) -> u32 {
    let mut x = (i as u32).wrapping_mul(0x8da6_b343) ^ (j as u32).wrapping_mul(0xd816_3841) ^ (16 * plane + salt).wrapping_mul(0xcb1a_b31f);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// One octave's value on one plane at the cells `(cu, cv)` (1/32 m, integer) and fractions `(fu, fv)`: the bilinear blend of the four corner
/// values with the weights `3t^2 - 2t^3` (GEN-222). Public so that the GPU's oracle (E3) can form the same cells from a node's anchor.
pub fn breakup_octave(cu: i64, cv: i64, fu: f64, fv: f64, plane: u32, shift: u32, salt: u32) -> f64 {
    let (i, j) = (cu >> shift, cv >> shift);
    let scale = f64::from(1u32 << shift);
    let tu = ((cu - (i << shift)) as f64 + fu) / scale;
    let tv = ((cv - (j << shift)) as f64 + fv) / scale;
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let (su, sv) = (s(tu), s(tv));
    let v = |a: i64, b: i64| f64::from(breakup_hash(a, b, plane, salt)) / 4_294_967_296.0;
    let lerp = |p: f64, q: f64, t: f64| p + (q - p) * t;
    lerp(lerp(v(i, j), v(i + 1, j), su), lerp(v(i, j + 1), v(i + 1, j + 1), su), sv)
}

/// The break-up from the cells and fractions of the point's three axes (GEN-222): what [`breakup`] computes after forming them, so a caller with an
/// integer anchor (the GPU, CON-11) gives the same bits. A fraction outside `[0, 1)` (an anchor plus a local offset in 1/32 m) is first moved into
/// the cell by its whole part, exactly, so `(anchor, offset)` and `(anchor + floor(offset), offset - floor(offset))` give the same bits.
pub fn breakup_from_cells(d: Vec3, c: [i64; 3], f: [f64; 3]) -> f64 {
    let (mut c, mut f) = (c, f);
    for a in 0..3 {
        let k = libm::floor(f[a]);
        c[a] += k as i64;
        f[a] -= k;
    }
    // The plane weights: squared ramps, so the blend is C1 at `|d_a| = 1/2` where a plane comes in (no crease for a gradient of `b`).
    let w = [d.x.abs(), d.y.abs(), d.z.abs()].map(|a| {
        let r = (a - 0.5).max(0.0);
        r * r
    });
    let sum = w[0] + w[1] + w[2];
    // The planes: x over (y, z), y over (z, x), z over (x, y).
    let axes = [(1usize, 2usize), (2, 0), (0, 1)];
    let mut b = 0.0;
    for (plane, (u, v)) in axes.iter().enumerate() {
        if w[plane] == 0.0 {
            continue;
        }
        let mut value = 0.0;
        for (shift, salt, amp) in BREAKUP_OCTAVES {
            value += amp * breakup_octave(c[*u], c[*v], f[*u], f[*v], plane as u32, shift, salt);
        }
        b += w[plane] / sum * value;
    }
    b
}

/// The break-up at the unit direction `d` of a body of radius `radius_m` (GEN-222), in `[0, 1]`.
pub fn breakup(d: Vec3, radius_m: f64) -> f64 {
    debug_assert!(radius_m <= MAX_BREAKUP_RADIUS_M, "a body beyond the break-up's cell range (GEN-222)");
    let q = [d.x * radius_m * 32.0, d.y * radius_m * 32.0, d.z * radius_m * 32.0];
    let c = q.map(|x| libm::floor(x) as i64);
    let f = [q[0] - libm::floor(q[0]), q[1] - libm::floor(q[1]), q[2] - libm::floor(q[2])];
    breakup_from_cells(d, c, f)
}

/// A trapezoid's value at `x` (GEN-221): 1 on `[b, c]`, rising on `(a, b)`, falling on `(c, d)`, 0 outside `(a, d)`.
pub fn trapezoid(at: [f64; 4], x: f64) -> f64 {
    let [a, b, c, d] = at;
    if b <= x && x <= c {
        1.0
    } else if a < x && x < b {
        (x - a) / (b - a)
    } else if c < x && x < d {
        (d - x) / (d - c)
    } else {
        0.0
    }
}

/// The weights of the table's materials for the driver vector `v` under the surface-type rule `rule` (GEN-221), by material id in the table's order.
pub fn material_weights(table: &SurfaceMaterialTable, v: &[f64; 11], rule: Option<usize>) -> Vec<(u16, f64)> {
    debug_assert!(table.refusal().is_none(), "a table that is one (WDEF-021): {:?}", table.refusal());
    let rule = rule.and_then(|t| table.rules.get(&t));
    let bias = |c: usize| rule.and_then(|r| r.bias.get(&c)).copied().unwrap_or(0.0);
    let scale = |m: u16| rule.and_then(|r| r.scale.get(&m)).copied().unwrap_or(1.0);
    let product = |e: &planet_world_def::surface_material::Entry| -> f64 {
        let mut p = scale(e.material);
        for r in &e.responses {
            let x = v[r.channel] + bias(r.channel) + r.breakup * (v[BREAKUP_CHANNEL] - 0.5);
            p *= trapezoid(r.at, x);
        }
        p
    };
    let suit: Vec<(u16, f64)> = table.substrates.iter().map(|e| (e.material, product(e))).collect();
    let s: f64 = suit.iter().map(|(_, x)| *x).sum();
    let denom = s.max(1.0);
    // What the overlays leave for what lies below them, from the topmost down.
    let mut left = 1.0;
    let mut overlay_w: Vec<(u16, f64)> = Vec::with_capacity(table.overlays.len());
    for e in table.overlays.iter().rev() {
        let c = product(e).clamp(0.0, 1.0);
        overlay_w.push((e.material, c * left));
        left *= 1.0 - c;
    }
    let mut out: Vec<(u16, f64)> = table.materials.iter().map(|(id, _)| (*id, 0.0)).collect();
    let mut add = |id: u16, w: f64| {
        if let Some(slot) = out.iter_mut().find(|(i, _)| *i == id) {
            slot.1 += w;
        }
    };
    for (id, x) in suit {
        add(id, left * x / denom);
    }
    add(table.fallback, left * (1.0 - s).max(0.0));
    for (id, w) in overlay_w {
        add(id, w);
    }
    out
}

/// The answer of the point query (GEN-221).
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialAnswer {
    /// `(material id, weight)` in the order of the table's materials (by id).
    pub weights: Vec<(u16, f64)>,
    /// The material of the largest weight; the lower id on a tie.
    pub dominant: u16,
    /// The driver vector the weights were made from (WDEF-021's channels).
    pub drivers: [f64; 11],
    /// The surface type whose rule applied, if a region holds the direction.
    pub surface_type: Option<usize>,
    /// The identity of the query (GEN-221).
    pub identity: u64,
}

/// The surface material hash of `body` (WDEF-022): the definition's words folded with the readers' versions.
pub fn surface_material_hash(def: &WorldDefinition, body: BodyId) -> u64 {
    let mut v = vec![
        u64::from(MATERIAL_FUNCTION_VERSION),
        hash_u64s(3, &MATERIAL_IMPLEMENTATION_ID.bytes().map(u64::from).collect::<Vec<_>>()),
        u64::from(BREAKUP_VERSION),
    ];
    v.extend(def.surface_material_words(body));
    hash_u64s(0x0073_6d68, &v)
}

/// The sources the query reads (GEN-221): the authoritative surface, the commit's channel planes when there are any, and the liquid.
pub struct MaterialSources<'a> {
    pub field: &'a dyn HeightField,
    pub channels: Option<&'a dyn ChannelSource>,
    pub liquid: &'a dyn LiquidSource,
}

impl MaterialSources<'_> {
    /// The sources' part of the query's identity: the field's implementation id, version, seed and climate version word, the channels' and the liquid's.
    pub fn identity(&self) -> u64 {
        let f = self.field;
        hash_u64s(
            0x0073_7263,
            &[
                hash_u64s(3, &f.implementation_id().bytes().map(u64::from).collect::<Vec<_>>()),
                u64::from(f.version()),
                f.seed(),
                f.climate_version_word(),
                self.channels.map_or(0, |c| c.identity()),
                self.liquid.identity(),
            ],
        )
    }
}

/// GEN-221's `slope_cos` (channel 0): the lattice normals of the four corners of `d`'s cell of the level-13 tile of 32 cells (GEN-019's vertex rule),
/// bilinear at `(u, v)`, the place of `d` in `tile`, normalised, dotted with `d`.
fn lattice_slope_cos(field: &dyn HeightField, radius_m: f64, tile: TileId, u: f64, v: f64, d: Vec3) -> f64 {
    let map: &dyn FaceMapping = &TangentWarp;
    let cells = MATERIAL_SLOPE_CELLS;
    let (x, y) = (u * f64::from(cells), v * f64::from(cells));
    let (a, b) = ((x as u32).min(cells - 1), (y as u32).min(cells - 1));
    let (wx, wy) = (x - f64::from(a), y - f64::from(b));
    let points = crate::normals::block_points(cells, a, b, 1);
    let dirs = crate::normals::block_directions(map, tile, cells, &points);
    let heights: Vec<f64> = dirs.iter().map(|q| field.height(*q)).collect();
    let n4 = crate::normals::block_normals(tile, cells, radius_m, (a, b, 1), &dirs, &heights);
    let mix = |p: f64, q: f64, t: f64| p * (1.0 - t) + q * t;
    let comp = |k: usize| {
        let c = |i: usize| [n4[i].x, n4[i].y, n4[i].z][k];
        mix(mix(c(0), c(1), wx), mix(c(2), c(3), wx), wy)
    };
    let n = [comp(0), comp(1), comp(2)];
    let len = libm::sqrt(n[0] * n[0] + n[1] * n[1] + n[2] * n[2]);
    (n[0] * d.x + n[1] * d.y + n[2] * d.z) / len
}

/// GEN-221's `slope_cos` at `d` alone: channel 0 of [`driver_vector`], the same bits, for a reader that needs no other channel (ADR 0145 point 5).
pub fn slope_cos_at(field: &dyn HeightField, radius_m: f64, d: Vec3) -> f64 {
    let map: &dyn FaceMapping = &TangentWarp;
    let tile = TileId::from_direction(map, d, MATERIAL_SLOPE_LEVEL);
    let (_, s, t) = direction_to_face(map, d);
    let (s0, s1, t0, t1) = tile.bounds();
    let (u, v) = (((s - s0) / (s1 - s0)).clamp(0.0, 1.0), ((t - t0) / (t1 - t0)).clamp(0.0, 1.0));
    lattice_slope_cos(field, radius_m, tile, u, v, d)
}

/// The driver vector at `d` (GEN-221's table), from fixed reads only.
pub fn driver_vector(sources: &MaterialSources<'_>, radius_m: f64, sea_level_m: f64, d: Vec3) -> Result<[f64; 11], String> {
    let map: &dyn FaceMapping = &TangentWarp;
    let field = sources.field;
    let h = field.height(d);
    let tile = TileId::from_direction(map, d, MATERIAL_SLOPE_LEVEL);
    let (_, s, t) = direction_to_face(map, d);
    let (s0, s1, t0, t1) = tile.bounds();
    let (u, v) = (((s - s0) / (s1 - s0)).clamp(0.0, 1.0), ((t - t0) / (t1 - t0)).clamp(0.0, 1.0));
    let slope_cos = lattice_slope_cos(field, radius_m, tile, u, v, d);
    let mix = |p: f64, q: f64, t: f64| p * (1.0 - t) + q * t;
    // The climate block of the same tile, bilinear in f64 over its stored values.
    let climate = field.climate(map, tile);
    let e = (CLIMATE_EDGE - 1) as f64;
    let (cx, cy) = (u * e, v * e);
    let (ca, cb) = ((cx as usize).min(CLIMATE_EDGE - 2), (cy as usize).min(CLIMATE_EDGE - 2));
    let (cwx, cwy) = (cx - ca as f64, cy - cb as f64);
    let at = |i: usize, j: usize| {
        let (tt, pp) = climate.texel(i, j);
        (f64::from(tt), f64::from(pp))
    };
    let (c00, c10, c01, c11) = (at(ca, cb), at(ca + 1, cb), at(ca, cb + 1), at(ca + 1, cb + 1));
    let t0v = mix(mix(c00.0, c10.0, cwx), mix(c01.0, c11.0, cwx), cwy);
    let precipitation = mix(mix(c00.1, c10.1, cwx), mix(c01.1, c11.1, cwx), cwy);
    let temperature = t0v - crate::global::lapse_c(h);
    // The channel planes, neutral without them (GEN-071, GEN-126).
    let read = |r: Result<Option<f32>, String>| r.map(|o| o.filter(|x| x.is_finite()).map(f64::from));
    let (mut soil, mut moisture, mut fill, mut erosion) = (crate::drivers::NEUTRAL_SOIL_M, crate::drivers::NEUTRAL_MOISTURE, 0.0, 0.0);
    if let Some(ch) = sources.channels {
        if let Some(x) = read(ch.deposited_depth_m(d))? {
            soil = x;
        }
        if let Some(m) = read(ch.moisture(d))? {
            moisture = m;
        } else if let Some(a) = read(ch.area_log2_cells(d))? {
            moisture = crate::drivers::wetness_of_area_log2(a);
        }
        if let Some(x) = read(ch.fill_depth_m(d))? {
            fill = x;
        }
        if let Some(x) = read(ch.erosion_depth_m(d))? {
            erosion = x;
        }
    }
    let lat = libm::asin(d.z.clamp(-1.0, 1.0));
    let insolation = crate::drivers::neutral_insolation(lat);
    let liquid = sources.liquid.depth_m(d, h)?;
    let b = breakup(d, radius_m);
    debug_assert_eq!(DRIVER_CHANNELS.len(), 11);
    Ok([slope_cos, h - sea_level_m, liquid, temperature, precipitation, soil, moisture, insolation, fill, erosion, b])
}

/// The surface material at the direction `d` of `body` (GEN-221): the weights of its table from the driver vector of fixed reads and the rule of the
/// region last in application order that holds `d`.
pub fn surface_material_at(def: &WorldDefinition, body: BodyId, sources: &MaterialSources<'_>, d: Vec3) -> Result<MaterialAnswer, String> {
    // Scaled by its largest component first, so a direction of huge or tiny length normalises to a unit vector instead of overflowing.
    let m = d.x.abs().max(d.y.abs()).max(d.z.abs());
    if !(d.x.is_finite() && d.y.is_finite() && d.z.is_finite() && m > 0.0) {
        return Err(format!("the direction {d:?} is not a finite non-zero vector"));
    }
    let d = (d * (1.0 / m)).normalized();
    let radius = def.body_radius(body).map_err(|e| e.to_string())?;
    if radius > MAX_BREAKUP_RADIUS_M {
        return Err(format!(
            "the radius {radius} m of body {} is above the break-up's range of {MAX_BREAKUP_RADIUS_M} m (GEN-222)",
            body.0
        ));
    }
    let sea = def.sea(body).map_err(|e| e.to_string())?;
    let drivers = driver_vector(sources, radius, sea.level_m, d)?;
    let surface_type = def.region_surface_type_at(body, d).map_err(|e| e.to_string())?;
    let table = def.surface_material(body);
    let weights = material_weights(&table, &drivers, surface_type);
    let mut dominant = weights[0];
    for w in &weights[1..] {
        if w.1 > dominant.1 {
            dominant = *w;
        }
    }
    // The body's radius (the slope's lattice, the break-up's cells) and sea level (`height_m`) are inputs too.
    let identity = hash_u64s(0x0071_7279, &[surface_material_hash(def, body), sources.identity(), radius.to_bits(), sea.level_m.to_bits()]);
    Ok(MaterialAnswer { weights, dominant: dominant.0, drivers, surface_type, identity })
}
