//! Spike only (S-GroundTex-6 E1 step 2, `spike/sgt6-e1`): the per-tile one-material flag, set by the plan on the CPU (CON-03), conservatively.
//! Per drawn node: the range of each of the 11 drivers over everything the fragment stage can read on that tile (the tile's own texel heights and normals,
//! its parent block's normals for the morph, its climate, driver and channel blocks, the sea word, the break-up's full range), then GEN-221's material
//! function in interval arithmetic. The flag is set when one material's weight is at least 1 - EPS everywhere on the tile: word bit 29, the material
//! slot in bits 16-21 (`tile_refs[node].w`; bits 0-15, 30 and 31 keep their meaning). `PLANET_SPIKE_E1_FLAG`, spike builds only.
use planet_core::cube::TangentWarp;
use planet_core::TileId;
use planet_generators::compact::{oct_decode, unpack_normal, CompactTile};
use planet_generators::drivers::{decode_depth, decode_soil, decode_unit, unpack_channel_word, unpack_driver_word, DriverParams};
use planet_world_def::surface_material::{SurfaceMaterialTable, BREAKUP_CHANNEL};
use planet_world_def::{BodyId, WorldDefinition};
use std::collections::HashMap;
use std::sync::Mutex;

pub const FLAG_BIT: u32 = 1 << 29;
pub const SLOT_SHIFT: u32 = 16;
pub const EPS: f64 = 0.005;
/// The slope range's margin for the normalised bilinear mix of texel normals (the fragment's up also turns across a texel).
const SLOPE_MARGIN: f64 = 0.02;

pub fn enabled() -> bool {
    planet_render::spike_flag(planet_render::SPIKE_FLAG_E1_FLAG) || std::env::var_os("PLANET_SPIKE_E1_FLAG").is_some()
}

#[derive(Clone, Copy)]
struct Iv(f64, f64);

impl Iv {
    fn empty() -> Iv {
        Iv(f64::INFINITY, f64::NEG_INFINITY)
    }
    fn add(&mut self, x: f64) {
        self.0 = self.0.min(x);
        self.1 = self.1.max(x);
    }
}

/// A trapezoid's exact range over `[x0, x1]` (it rises on (a, b), is 1 on [b, c], falls on (c, d)): unimodal, so the maximum is 1 where the interval
/// meets [b, c], else the larger end, and the minimum is the smaller end.
fn trap_range(at: [f64; 4], x: Iv) -> Iv {
    let t = |v: f64| planet_generators::surface_material::trapezoid(at, v);
    let (lo_v, hi_v) = (t(x.0), t(x.1));
    let hi = if x.1 >= at[1] && x.0 <= at[2] { 1.0 } else { lo_v.max(hi_v) };
    Iv(lo_v.min(hi_v), hi)
}

/// GEN-221's `material_weights` over driver intervals: per material in the table's order the weight's lower and upper bound.
fn weight_bounds(table: &SurfaceMaterialTable, v: &[Iv; 11], rule: Option<usize>) -> Vec<Iv> {
    let rule = rule.and_then(|t| table.rules.get(&t));
    let bias = |c: usize| rule.and_then(|r| r.bias.get(&c)).copied().unwrap_or(0.0);
    let scale = |m: u16| rule.and_then(|r| r.scale.get(&m)).copied().unwrap_or(1.0);
    let br = v[BREAKUP_CHANNEL];
    let product = |e: &planet_world_def::surface_material::Entry| -> Iv {
        let s = scale(e.material);
        let mut p = Iv(s, s);
        for r in &e.responses {
            // x = v + bias + k (br - 1/2): the sum of two intervals (the break-up shift's sign follows k)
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
        // x / max(s, 1) rises with x and falls with the others' sum
        let lo = p.0 / (p.0 + (s_hi - p.1)).max(1.0);
        let hi = p.1 / (p.1 + (s_lo - p.0)).max(1.0);
        put(*id, Iv(left.0 * lo, left.1 * hi));
    }
    put(table.fallback, Iv(left.0 * (1.0 - s_hi).max(0.0), left.1 * (1.0 - s_lo).max(0.0)));
    out
}

/// The 11 drivers' ranges over a drawn tile (what `material_drivers` can read on it), or `None` for a lake node (its liquid reads the water pass's mask).
fn tile_ranges(t: &CompactTile, sea_level_m: f64, sea: Option<f64>, lake: bool) -> Option<[Iv; 11]> {
    if lake {
        return None;
    }
    let map = &TangentWarp;
    let n = (t.cells + 1) as usize;
    let mut slope = Iv::empty();
    let mut height = Iv::empty();
    for j in 0..n {
        for i in 0..n {
            let k = j * n + i;
            let d = t.id.sample_direction(map, t.cells, i as u32, j as u32);
            let nv = oct_decode(t.normal_components(k));
            slope.add(f64::from(nv[0]) * d.x + f64::from(nv[1]) * d.y + f64::from(nv[2]) * d.z);
            height.add(f64::from(t.h_origin) + f64::from(t.rel_height(i, j)));
        }
    }
    let pn = (t.cells / 2 + 1) as usize;
    for j in 0..pn {
        for i in 0..pn {
            let d = t.id.sample_direction(map, t.cells, 2 * i as u32, 2 * j as u32);
            let nv = oct_decode(unpack_normal(t.parent_words[j * pn + i]));
            slope.add(f64::from(nv[0]) * d.x + f64::from(nv[1]) * d.y + f64::from(nv[2]) * d.z);
        }
    }
    slope = Iv(slope.0 - SLOPE_MARGIN, slope.1 + SLOPE_MARGIN);
    let climate = t.climate();
    let (mut temp, mut prec) = (Iv::empty(), Iv::empty());
    for b in 0..9 {
        for a in 0..9 {
            let (tt, pp) = climate.texel(a, b);
            temp.add(f64::from(tt));
            prec.add(f64::from(pp));
        }
    }
    let lapse = |h: f64| planet_generators::global::lapse_c(h);
    let temp = Iv(temp.0 - lapse(height.1), temp.1 - lapse(height.0));
    let params = DriverParams::default();
    let (mut soil, mut moist, mut insol, mut fill, mut erosion) = (Iv::empty(), Iv::empty(), Iv::empty(), Iv::empty(), Iv::empty());
    for k in 0..t.driver_words.len() {
        let (c, _) = unpack_driver_word(t.driver_words[k]);
        soil.add(decode_soil(c[0], &params));
        moist.add(decode_unit(c[1]));
        insol.add(decode_unit(c[2]));
        let ch = unpack_channel_word(t.channel_words[k]);
        fill.add(decode_depth(ch[0]));
        erosion.add(decode_depth(ch[1]));
    }
    let sea_depth = match sea {
        Some(w) => Iv((w - height.1).max(0.0), (w - height.0).max(0.0)),
        None => Iv(0.0, 0.0),
    };
    let liquid = Iv(sea_depth.0.max(fill.0), sea_depth.1.max(fill.1));
    Some([slope, Iv(height.0 - sea_level_m, height.1 - sea_level_m), liquid, temp, prec, soil, moist, insol, fill, erosion, Iv(0.0, 1.0)])
}

/// The flag bits of a drawn tile: `FLAG_BIT | slot << SLOT_SHIFT` when one material holds at least 1 - EPS everywhere on it, else 0.
pub fn tile_bits(def: &WorldDefinition, t: &CompactTile, sea_level_m: f64, sea: Option<f64>, lake: bool) -> u32 {
    let Some(v) = tile_ranges(t, sea_level_m, sea, lake) else { return 0 };
    let table = def.surface_material(BodyId::PLANET);
    let origin = t.id.center_direction(&TangentWarp);
    let Ok(rule) = def.region_surface_type_at(BodyId::PLANET, origin) else { return 0 };
    let w = weight_bounds(&table, &v, rule);
    match w.iter().position(|b| b.0 >= 1.0 - EPS) {
        Some(slot) if slot < 64 => FLAG_BIT | ((slot as u32) << SLOT_SHIFT),
        _ => 0,
    }
}

/// Flag bits by (tile, cells, the word's sea and lake bits).
type FlagCache = HashMap<(TileId, u32, u32), u32>;
static CACHE: Mutex<Option<FlagCache>> = Mutex::new(None);

/// Sets the flag bits of every node word of the plan's surface material part (the plan's nodes in order), building each tile on the CPU once (cached).
pub fn apply(
    def: &WorldDefinition,
    field: &dyn planet_generators::height::HeightField,
    plan: &mut planet_frame::TerrainPlan,
    radius_m: f64,
) {
    let sea_level_m = def.sea(BodyId::PLANET).map(|s| s.level_m).unwrap_or(0.0);
    let cells = plan.cells;
    let Some(part) = plan.surface_material.as_mut() else { return };
    let mut guard = CACHE.lock().unwrap();
    let cache = guard.get_or_insert_with(HashMap::new);
    if cache.len() > 65_536 {
        cache.clear();
    }
    for (k, node) in plan.nodes.iter().enumerate() {
        let Some(word) = part.node_words.get_mut(k) else { break };
        let sea = (*word & planet_frame::surface_material::NODE_SEA_BIT != 0).then_some(sea_level_m);
        let lake = *word & planet_frame::surface_material::NODE_LAKE_BIT != 0;
        let key = (node.tile, cells, *word & 0xc000_ff00);
        let bits = *cache.entry(key).or_insert_with(|| {
            let t = planet_generators::compact::compact_tile_field(field, &TangentWarp, node.tile, cells, radius_m);
            tile_bits(def, &t, sea_level_m, sea, lake)
        });
        *word |= bits;
    }
    let flagged = part.node_words.iter().filter(|w| **w & FLAG_BIT != 0).count();
    eprintln!("one-material flag: {flagged} of {} nodes flagged", part.node_words.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trapezoids_range_over_an_interval_is_exact_at_its_ends_and_plateau() {
        let at = [0.0, 1.0, 2.0, 3.0];
        let r = trap_range(at, Iv(0.5, 2.5));
        assert_eq!((r.0, r.1), (0.5, 1.0));
        let r = trap_range(at, Iv(2.2, 2.8));
        assert!((r.0 - 0.2).abs() < 1e-12 && (r.1 - 0.8).abs() < 1e-12);
        let r = trap_range(at, Iv(4.0, 5.0));
        assert_eq!((r.0, r.1), (0.0, 0.0));
    }

    #[test]
    fn the_interval_weights_hold_the_point_weights() {
        // the Earth table: at a point interval the bounds equal GEN-221's weights; widened, they hold them
        let table = SurfaceMaterialTable::earth();
        let v = [0.95, 300.0, 0.0, 8.0, 900.0, 1.0, 0.5, 0.5, 0.0, 0.0, 0.4];
        let point: [Iv; 11] = v.map(|x| Iv(x, x));
        let b = weight_bounds(&table, &point, None);
        let w = planet_generators::surface_material::material_weights(&table, &v, None);
        for (bi, (_, wi)) in b.iter().zip(&w) {
            assert!((bi.0 - wi).abs() < 1e-9 && (bi.1 - wi).abs() < 1e-9, "{} {} {}", bi.0, bi.1, wi);
        }
        let wide: [Iv; 11] = v.map(|x| Iv(x - 0.01 * x.abs() - 0.01, x + 0.01 * x.abs() + 0.01));
        let b = weight_bounds(&table, &wide, None);
        for (bi, (_, wi)) in b.iter().zip(&w) {
            assert!(bi.0 <= wi + 1e-12 && *wi <= bi.1 + 1e-12);
        }
    }
}
