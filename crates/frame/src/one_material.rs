//! Per-tile one-material flag (REND-094, CON-03): conservative CPU interval bounds over the 11 drivers of GEN-221 for each drawn tile,
//! setting `NODE_ONE_MATERIAL_BIT` (bit 29) and the 6-bit material slot in bits 16..21 of `tile_refs[node].w` when one material weighs
//! at least `1 - ONE_MATERIAL_EPS` everywhere on the tile.

use planet_core::cube::TangentWarp;
use planet_core::TileId;
use planet_generators::channel_atlas::texel_metres;
use planet_generators::compact::{oct_decode, unpack_normal, CompactTile};
use planet_generators::drivers::{
    decode_depth, decode_soil, decode_unit, unpack_channel_word, unpack_driver_word, DriverParams, DEPTH_MAX_M,
};
use planet_world_def::surface_material::{SurfaceMaterialTable, BREAKUP_CHANNEL};

use crate::surface_material::{
    node_sea_level, SurfaceMaterialPart, NODE_LAKE_BIT, NODE_ONE_MATERIAL_BIT, NODE_ONE_MATERIAL_MASK, NODE_ONE_MATERIAL_SHIFT,
    ONE_MATERIAL_EPS,
};
use crate::terrain::{TerrainPlan, TileState};

/// Margin in radians added to the spherical-cone slope bound for f32 normalization and interpolation rounding.
const CONE_EPS_RAD: f64 = 1e-4;

/// Closed interval `[0, 1]` = `[lo, hi]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Iv(pub f64, pub f64);

impl Iv {
    pub fn empty() -> Iv {
        Iv(f64::INFINITY, f64::NEG_INFINITY)
    }

    pub fn add(&mut self, x: f64) {
        self.0 = self.0.min(x);
        self.1 = self.1.max(x);
    }

    pub fn union(self, other: Iv) -> Iv {
        Iv(self.0.min(other.0), self.1.max(other.1))
    }

    pub fn is_empty(self) -> bool {
        self.0 > self.1
    }
}

/// Exact range of a GEN-221 trapezoid `at = [a, b, c, d]` over `x = [lo, hi]`: unimodal, so its maximum is 1 where `x` meets `[b, c]`,
/// else `max(t(lo), t(hi))`, and its minimum is `min(t(lo), t(hi))`.
pub fn trap_range(at: [f64; 4], x: Iv) -> Iv {
    let t = |v: f64| planet_generators::surface_material::trapezoid(at, v);
    let (lo_v, hi_v) = (t(x.0), t(x.1));
    let hi = if x.1 >= at[1] && x.0 <= at[2] { 1.0 } else { lo_v.max(hi_v) };
    Iv(lo_v.min(hi_v), hi)
}

/// Conservative interval evaluation of GEN-221's `material_weights` over driver intervals `v` and optional surface-type `rule`:
/// returns `[lo, hi]` per material in `table.materials` order.
pub fn weight_bounds(table: &SurfaceMaterialTable, v: &[Iv; 11], rule: Option<usize>) -> Vec<Iv> {
    let rule = rule.and_then(|t| table.rules.get(&t));
    let bias = |c: usize| rule.and_then(|r| r.bias.get(&c)).copied().unwrap_or(0.0);
    let scale = |m: u16| rule.and_then(|r| r.scale.get(&m)).copied().unwrap_or(1.0);
    let br = v[BREAKUP_CHANNEL];
    let product = |e: &planet_world_def::surface_material::Entry| -> Iv {
        let s = scale(e.material);
        let mut p = Iv(s, s);
        for r in &e.responses {
            let (k0, k1) = (r.breakup * (br.0 - 0.5), r.breakup * (br.1 - 0.5));
            let x = Iv(v[r.channel].0 + bias(r.channel) + k0.min(k1), v[r.channel].1 + bias(r.channel) + k0.max(k1));
            let t = trap_range(r.at, x);
            p = Iv(p.0 * t.0, p.1 * t.1);
        }
        p
    };
    let idx = |id: u16| table.materials.iter().position(|(m, _)| *m == id);
    let mut out = vec![Iv(0.0, 0.0); table.materials.len()];
    let mut put = |id: u16, w: Iv| {
        if let Some(i) = idx(id) {
            out[i] = Iv(out[i].0 + w.0, out[i].1 + w.1);
        }
    };
    let mut left = Iv(1.0, 1.0);
    for e in table.overlays.iter().rev() {
        let p = product(e);
        let c = Iv(p.0.clamp(0.0, 1.0), p.1.clamp(0.0, 1.0));
        put(e.material, Iv(c.0 * left.0, c.1 * left.1));
        left = Iv(left.0 * (1.0 - c.1), left.1 * (1.0 - c.0));
    }
    let suit: Vec<(u16, Iv)> = table.substrates.iter().map(|e| (e.material, product(e))).collect();
    let (s_lo, s_hi): (f64, f64) = suit.iter().fold((0.0, 0.0), |a, (_, p)| (a.0 + p.0, a.1 + p.1));
    for (id, p) in &suit {
        // x / max(x + other, 1) rises with x and falls with other
        let lo = p.0 / (p.0 + (s_hi - p.1)).max(1.0);
        let hi = p.1 / (p.1 + (s_lo - p.0)).max(1.0);
        put(*id, Iv(left.0 * lo, left.1 * hi));
    }
    put(table.fallback, Iv(left.0 * (1.0 - s_hi).max(0.0), left.1 * (1.0 - s_lo).max(0.0)));
    out
}

/// Tile-intrinsic conservative ranges of the fragment-read drivers computed once from a `CompactTile` (about 144 bytes).
/// Sea level, water datum, lake mask, preview state, and fine-channel atlas overrides are combined at plan time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileDriverRanges {
    pub slope_cos: Iv,
    /// Height above the planet datum (metres).
    pub height_m: Iv,
    /// Temperature after height lapse (Celsius).
    pub temp_c: Iv,
    pub prec_mm: Iv,
    pub soil_m: Iv,
    pub moisture: Iv,
    pub insolation: Iv,
    pub fill_m: Iv,
    pub erosion_m: Iv,
    /// The fingerprint of the rain a tile up to [`planet_generators::rain_map::RAIN_MAP_MAX_LEVEL`] stores (REND-097); 0 for a finer tile.
    pub rain: u64,
}

impl TileDriverRanges {
    /// Summarize all fine/parent normals, fine heights, climate, driver, and channel blocks of `t`.
    /// Uses a spherical-cone bound for `slope_cos` so bilinear interpolation, normalization, and parent morphing stay strictly enclosed.
    pub fn from_compact_tile(t: &CompactTile) -> TileDriverRanges {
        let map = &TangentWarp;
        let n = (t.cells + 1) as usize;
        let pn = (t.cells / 2 + 1) as usize;
        let up_c = t.id.center_direction(map);
        let mut height_m = Iv::empty();
        let mut normals: Vec<[f64; 3]> = Vec::with_capacity(n * n + pn * pn);
        let mut sum_n = [0.0f64; 3];
        let mut min_dir_dot = 1.0f64;
        for j in 0..n {
            for i in 0..n {
                let k = j * n + i;
                let d = t.id.sample_direction(map, t.cells, i as u32, j as u32);
                min_dir_dot = min_dir_dot.min(d.x * up_c.x + d.y * up_c.y + d.z * up_c.z);
                let nv = oct_decode(t.normal_components(k));
                let nf = [f64::from(nv[0]), f64::from(nv[1]), f64::from(nv[2])];
                sum_n[0] += nf[0];
                sum_n[1] += nf[1];
                sum_n[2] += nf[2];
                normals.push(nf);
                let h_origin = f64::from(t.h_origin);
                height_m.add(h_origin + f64::from(t.rel_height(i, j)));
                height_m.add(h_origin + (f64::from(t.hr_min) + f64::from(t.height_q(k)) * f64::from(t.hr_step)));
            }
        }
        for j in 0..pn {
            for i in 0..pn {
                let pk = j * pn + i;
                let nv = oct_decode(unpack_normal(t.parent_words[pk]));
                let nf = [f64::from(nv[0]), f64::from(nv[1]), f64::from(nv[2])];
                sum_n[0] += nf[0];
                sum_n[1] += nf[1];
                sum_n[2] += nf[2];
                normals.push(nf);
                let h_origin = f64::from(t.h_origin);
                height_m.add(h_origin + f64::from(t.parent_rel_height(i, j)));
                height_m.add(h_origin + (f64::from(t.hr_min) + f64::from(t.parent_heights[pk]) * f64::from(t.hr_step)));
            }
        }
        // GEN-237: widen height_m by the tile's band-limit deviation bound (and quantization / f32 origin slack) so TileDriverRanges encloses unfiltered heights and lapsed temperatures.
        let origin_slack = 0.5 * f64::from(t.h_origin.abs()).max(1.0) * f64::from(f32::EPSILON);
        let h_pad = t.deviation_bound_m + t.height_error_bound_m() + origin_slack;
        if h_pad > 0.0 {
            height_m = Iv(height_m.0 - h_pad, height_m.1 + h_pad);
        }
        let m_len = libm::sqrt(sum_n[0] * sum_n[0] + sum_n[1] * sum_n[1] + sum_n[2] * sum_n[2]);
        let slope_cos = if m_len <= 1e-12 {
            Iv(-1.0, 1.0)
        } else {
            let m = [sum_n[0] / m_len, sum_n[1] / m_len, sum_n[2] / m_len];
            let mut min_n_dot = 1.0f64;
            for nf in &normals {
                min_n_dot = min_n_dot.min(nf[0] * m[0] + nf[1] * m[1] + nf[2] * m[2]);
            }
            if min_n_dot <= 0.0 {
                Iv(-1.0, 1.0)
            } else {
                // Spherical triangle inequality: any normalized convex combination of normals stays inside the cone of half-angle `phi` around `m`,
                // and `up(p)` stays within `alpha` of `up_c`.
                let phi = libm::acos(min_n_dot.clamp(-1.0, 1.0));
                let alpha = libm::acos(min_dir_dot.clamp(-1.0, 1.0));
                let theta = libm::acos((m[0] * up_c.x + m[1] * up_c.y + m[2] * up_c.z).clamp(-1.0, 1.0));
                let lo_ang = (theta - phi - alpha - CONE_EPS_RAD).max(0.0);
                let hi_ang = (theta + phi + alpha + CONE_EPS_RAD).min(std::f64::consts::PI);
                Iv(libm::cos(hi_ang), libm::cos(lo_ang))
            }
        };
        let climate = t.climate();
        let (mut temp_t0, mut prec_mm) = (Iv::empty(), Iv::empty());
        for b in 0..9 {
            for a in 0..9 {
                let (tt, pp) = climate.texel(a, b);
                temp_t0.add(f64::from(tt));
                prec_mm.add(f64::from(pp));
            }
        }
        let lapse = |h: f64| planet_generators::global::lapse_c(h);
        let rain = if t.id.level() <= planet_generators::rain_map::RAIN_MAP_MAX_LEVEL {
            planet_generators::rain_map::rain_fingerprint(&climate.precipitation)
        } else {
            0
        };
        // `tile_climate` subtracts `lapse_c(max(in.height, 0))` (datum height, independent of water level).
        let temp_c = Iv(temp_t0.0 - lapse(height_m.1), temp_t0.1 - lapse(height_m.0));
        let params = DriverParams::default();
        let (mut soil_m, mut moisture, mut insolation, mut fill_m, mut erosion_m) =
            (Iv::empty(), Iv::empty(), Iv::empty(), Iv::empty(), Iv::empty());
        for k in 0..t.driver_words.len() {
            let (c, _) = unpack_driver_word(t.driver_words[k]);
            soil_m.add(decode_soil(c[0], &params));
            moisture.add(decode_unit(c[1]));
            insolation.add(decode_unit(c[2]));
            let ch = unpack_channel_word(t.channel_words[k]);
            fill_m.add(decode_depth(ch[0]));
            erosion_m.add(decode_depth(ch[1]));
        }
        TileDriverRanges { slope_cos, height_m, temp_c, prec_mm, soil_m, moisture, insolation, fill_m, erosion_m, rain }
    }
}

/// Conservative ranges of `(soil, fill, erosion)` decoded from a fine-channel atlas slot's `Rgba8` texels (STRM-090, REND-079).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtlasCellRanges {
    pub soil_m: Iv,
    pub fill_m: Iv,
    pub erosion_m: Iv,
}

impl AtlasCellRanges {
    /// Scan all present (`a > 127`) texels of a slot image, capped to the shader's `8.0 m` soil and `DEPTH_MAX_M` channel limits.
    /// Returns `None` if no texel is present (the shader falls back to the tile's 9 x 9 blocks).
    pub fn from_atlas_texels(texels: &[u8]) -> Option<AtlasCellRanges> {
        let (mut soil_m, mut fill_m, mut erosion_m) = (Iv::empty(), Iv::empty(), Iv::empty());
        let cap = DEPTH_MAX_M;
        for &px in texels.as_chunks::<4>().0 {
            if px[3] > 127 {
                let [dep, fill, ero] = texel_metres(px);
                soil_m.add(dep.min(8.0));
                fill_m.add(fill.min(cap));
                erosion_m.add(ero.min(cap));
            }
        }
        if soil_m.is_empty() {
            None
        } else {
            Some(AtlasCellRanges { soil_m, fill_m, erosion_m })
        }
    }
}

/// Compute the one-material flag bits (`NODE_ONE_MATERIAL_BIT | (slot << NODE_ONE_MATERIAL_SHIFT)`, or `0`) for one tile (REND-094).
#[allow(clippy::too_many_arguments)]
pub fn one_material_bits(
    table: &SurfaceMaterialTable,
    ranges: &TileDriverRanges,
    atlas: Option<&AtlasCellRanges>,
    water_level_m: f64,
    sea: Option<f64>,
    lake: bool,
    previewed: bool,
    rule: Option<usize>,
) -> u32 {
    if lake || previewed {
        return 0;
    }
    let (soil, fill, erosion) = match atlas {
        Some(a) => (ranges.soil_m.union(a.soil_m), ranges.fill_m.union(a.fill_m), ranges.erosion_m.union(a.erosion_m)),
        None => (ranges.soil_m, ranges.fill_m, ranges.erosion_m),
    };
    let sea_depth = match sea {
        Some(w) => Iv((w - ranges.height_m.1).max(0.0), (w - ranges.height_m.0).max(0.0)),
        None => Iv(0.0, 0.0),
    };
    let liquid = Iv(sea_depth.0.max(fill.0), sea_depth.1.max(fill.1));
    let height_above_water = Iv(ranges.height_m.0 - water_level_m, ranges.height_m.1 - water_level_m);
    let v = [
        ranges.slope_cos,
        height_above_water,
        liquid,
        ranges.temp_c,
        ranges.prec_mm,
        soil,
        ranges.moisture,
        ranges.insolation,
        fill,
        erosion,
        Iv(0.0, 1.0),
    ];
    let w = weight_bounds(table, &v, rule);
    match w.iter().position(|b| b.0 >= 1.0 - ONE_MATERIAL_EPS) {
        Some(slot) if slot < 64 => NODE_ONE_MATERIAL_BIT | (((slot as u32) & NODE_ONE_MATERIAL_MASK) << NODE_ONE_MATERIAL_SHIFT),
        _ => 0,
    }
}

/// Apply the per-tile one-material flag (REND-094) to every node word of `plan.surface_material`, returning `(flagged, total)`.
/// - `rules`: surface type of each node in `plan.nodes` order (from `MaterialRules`).
/// - `tile_ranges`: lookup for a tile's [`TileDriverRanges`]; returning `None` leaves the node unflagged.
/// - `atlas_ranges`: lookup for an atlas node's [`AtlasCellRanges`]; an atlas node returning `None` is left unflagged conservatively.
pub fn apply_one_material_flags(
    table: &SurfaceMaterialTable,
    plan: &mut TerrainPlan,
    rules: &[Option<usize>],
    mut tile_ranges: impl FnMut(TileId) -> Option<TileDriverRanges>,
    mut atlas_ranges: impl FnMut(TileId) -> Option<AtlasCellRanges>,
) -> (usize, usize) {
    let water_level_m = plan.lit.as_ref().map(|l| f64::from(l.water_level_m)).unwrap_or(0.0);
    let n = plan.nodes.len();
    let mut is_lake = vec![false; n];
    if let Some(water) = plan.water.as_ref() {
        for wn in &water.nodes {
            let idx = wn.node as usize;
            if idx < n && wn.lake {
                is_lake[idx] = true;
            }
        }
    }
    let mut has_atlas = vec![false; n];
    if let Some(atlas) = plan.channel_atlas.as_ref() {
        for an in &atlas.nodes {
            let idx = an.node as usize;
            if idx < n {
                has_atlas[idx] = true;
            }
        }
    }
    let Some(part) = plan.surface_material.as_mut() else {
        return (0, 0);
    };
    let mut flagged = 0usize;
    let total = part.node_words.len().min(n);
    for k in 0..total {
        // Clear any prior one-material bits before writing fresh ones.
        part.node_words[k] &= !(NODE_ONE_MATERIAL_BIT | (NODE_ONE_MATERIAL_MASK << NODE_ONE_MATERIAL_SHIFT));
        let word = part.node_words[k];
        let node = &plan.nodes[k];
        if is_lake[k] || (word & NODE_LAKE_BIT) != 0 || node.preview || node.state == TileState::Previewed {
            continue;
        }
        let atlas = if has_atlas[k] {
            let Some(a) = atlas_ranges(node.tile) else {
                // Atlas node with unseen texels: leave unflagged conservatively.
                continue;
            };
            Some(a)
        } else {
            None
        };
        let Some(ranges) = tile_ranges(node.tile) else {
            continue;
        };
        // Decode sea level from `part.node_words[k]` + `part.table` (matching GPU `material.rs` / `node_liquid`, REND-092).
        let sea_level = node_sea_level(part, k).map(f64::from);
        let rule = rules.get(k).copied().flatten();
        let bits = one_material_bits(table, &ranges, atlas.as_ref(), water_level_m, sea_level, false, false, rule);
        if bits != 0 {
            part.node_words[k] |= bits;
            flagged += 1;
        }
    }
    (flagged, total)
}

/// Clear the one-material flag bits from every node word (used by TEST-238's flag-on vs flag-off parity check).
pub fn clear_one_material_flags(part: &mut SurfaceMaterialPart) {
    let mask = !(NODE_ONE_MATERIAL_BIT | (NODE_ONE_MATERIAL_MASK << NODE_ONE_MATERIAL_SHIFT));
    for w in &mut part.node_words {
        *w &= mask;
    }
}
