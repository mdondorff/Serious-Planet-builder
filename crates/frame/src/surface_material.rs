//! The surface material table of a frame's lit plan (REND-080): the body's table (WDEF-021) and each material's appearance (LOOK-015), packed on the CPU
//! for the shader's uniform, and the per-node surface-type rule word. The renderer uploads the bytes and decides nothing (CON-03).

pub use planet_generators::surface_material::MAX_BREAKUP_RADIUS_M;
pub use planet_world_def::surface_material::SurfaceMaterialTable;
use planet_world_def::surface_material::{Entry, DRIVER_CHANNELS, MAX_MATERIALS};

/// The GPU's room for a table: entries (substrates and overlays), responses, materials and surface-type rules (REND-080).
pub const GPU_ENTRIES: usize = 32;
pub const GPU_RESPONSES: usize = 128;
pub const GPU_MATERIALS: usize = MAX_MATERIALS;
pub const GPU_RULES: usize = 16;
/// The frame's distinct water levels W the uniform holds (four a vec4): a water node names its level by slot (REND-080).
pub const GPU_LEVELS: usize = 256;
/// The bytes of the packed table: a header vec4, a flags vec4 (x: the lit ground uses the weights), the entries, the responses' corners and channel words,
/// the appearances, the rules' biases (three vec4 a rule for the eleven channels), the rules' scales (sixteen vec4 a rule for sixty-four materials) and the
/// frame's water levels (sixty-four vec4), then (spike/sm-spillfree, S-GroundTex-4 E1) each response's trapezoid encoded for the branch- and division-free
/// form ([`trap_encode`], one vec4 a response), then (REND-091) per material slot `(f0, metallic, layer, flags)` and per texture set `(mean luminance,
/// mean roughness, period in 1/32 m, flags)` ([`put_sets`]).
pub const MATERIAL_TABLE_BYTES: usize = 16
    * (2 + GPU_ENTRIES
        + 2 * GPU_RESPONSES
        + GPU_MATERIALS
        + 3 * GPU_RULES
        + 16 * GPU_RULES
        + GPU_LEVELS / 4
        + GPU_RESPONSES
        + GPU_MATERIALS
        + crate::material_sets::MAX_LAYERS);
/// The first vec4 of the levels in the packed table.
const LEVELS_VEC4: usize = 2 + GPU_ENTRIES + 2 * GPU_RESPONSES + GPU_MATERIALS + 3 * GPU_RULES + 16 * GPU_RULES;
/// The first vec4 of the encoded trapezoids (after the levels).
const TRAP_VEC4: usize = LEVELS_VEC4 + GPU_LEVELS / 4;
/// The first vec4 of the per-slot `(f0, metallic, layer, flags)` (REND-091), after the trapezoids.
pub const SLOT_AUX_VEC4: usize = TRAP_VEC4 + GPU_RESPONSES;
/// The first vec4 of the per-set `(mean luminance, mean roughness, period in 1/32 m, flags: bit 0 bedded)` (REND-091), after the slots'.
pub const SET_AUX_VEC4: usize = SLOT_AUX_VEC4 + GPU_MATERIALS;
/// Bit 31 of a node's material word: the sea mark, a node the water plan draws as the sea (its liquid depth reads `max(W - h, 0)`, W the level in the slot
/// of bits 8 to 15, REND-080 and REND-092; a lake node takes [`NODE_LAKE_BIT`] instead); bits 0 to 7 the rule word.
pub const NODE_SEA_BIT: u32 = 1 << 31;
/// Bit 30 of a node's material word: the lake mark, a lake node of the water plan (REND-092): its level in the slot of bits 8 to 15, and in bits 16 to 29
/// the coverage atlas slot of its lake mask, written by the renderer when it uploads the mask ([`NODE_MASK_NONE`] until then, and for a node whose mask has
/// no slot).
pub const NODE_LAKE_BIT: u32 = 1 << 30;
/// The shift of the lake mask's atlas slot in a lake node's word, and the slot that means none.
pub const NODE_MASK_SHIFT: u32 = 16;
pub const NODE_MASK_NONE: u32 = 0x3fff;
/// The bits of the rule word and the shift of the level slot in a node's material word.
pub const NODE_RULE_MASK: u32 = 0xff;
pub const NODE_LEVEL_SHIFT: u32 = 8;

/// The surface material part of a frame's plan (REND-080): the packed table (with the on flag and the appearances), the body's radius (the break-up's
/// anchor cells, GEN-222) and each node's word (the rule word, the level slot and the water bit), in the order of the plan's nodes. `None` in the plan draws
/// what the plan drew before the function existed.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceMaterialPart {
    pub radius_m: f64,
    pub table: Vec<u8>,
    pub node_words: Vec<u32>,
    /// The plan's diagnostic: water nodes past the uniform's [`GPU_LEVELS`] distinct levels, drawn with no liquid (never with another node's level).
    pub levels_dropped: u32,
    /// REND-091: per material slot (the table's order) its texture set's name, f0 and metallic (LOOK-016); the renderer resolves the names against
    /// its bound pack (REND-090) into the uniform's per-slot and per-set regions. Empty: no set for any slot.
    pub pbr: Vec<(Option<String>, f32, f32)>,
}

impl SurfaceMaterialPart {
    /// The lines of the part in the frame plan's text (no trailing newline): the radius and the table in hex, the dropped water nodes when there are any, then
    /// one line per node with a word that is not 0.
    pub fn to_text(&self) -> String {
        let hex: String = self.table.iter().map(|b| format!("{b:02x}")).collect();
        let mut s = format!("smat {:016x} {hex}\n", self.radius_m.to_bits());
        if self.levels_dropped > 0 {
            s += &format!("smatd {}\n", self.levels_dropped);
        }
        for (i, w) in self.node_words.iter().enumerate().filter(|(_, w)| **w != 0) {
            s += &format!("smatn {i} {w:08x}\n");
        }
        for (i, (name, f0, metallic)) in self.pbr.iter().enumerate() {
            s += &format!("smats {i} {:08x} {:08x} {}\n", f0.to_bits(), metallic.to_bits(), name.as_deref().unwrap_or("-"));
        }
        s.pop();
        s
    }

    /// Reads the lines [`to_text`](SurfaceMaterialPart::to_text) writes, for a plan of `nodes` nodes.
    pub fn from_lines(lines: &[Vec<&str>], nodes: usize) -> Result<SurfaceMaterialPart, String> {
        let mut part: Option<SurfaceMaterialPart> = None;
        for t in lines {
            match t.as_slice() {
                ["smat", radius, hex] => {
                    if hex.len() != 2 * MATERIAL_TABLE_BYTES {
                        return Err(format!("smat: {} hex digits, the table has {MATERIAL_TABLE_BYTES} bytes", hex.len()));
                    }
                    let table = (0..MATERIAL_TABLE_BYTES)
                        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|e| format!("smat: bad hex: {e}")))
                        .collect::<Result<Vec<u8>, String>>()?;
                    let bits = u64::from_str_radix(radius, 16).map_err(|e| format!("smat: bad radius '{radius}': {e}"))?;
                    part = Some(SurfaceMaterialPart {
                        radius_m: f64::from_bits(bits),
                        table,
                        node_words: vec![0; nodes],
                        levels_dropped: 0,
                        pbr: Vec::new(),
                    });
                }
                ["smatd", n] => {
                    let p = part.as_mut().ok_or("an smatd line before the smat line")?;
                    p.levels_dropped = n.parse().map_err(|e| format!("smatd: bad count '{n}': {e}"))?;
                }
                ["smatn", i, w] => {
                    let p = part.as_mut().ok_or("an smatn line before the smat line")?;
                    let i: usize = i.parse().map_err(|e| format!("smatn: bad node '{i}': {e}"))?;
                    let w = u32::from_str_radix(w, 16).map_err(|e| format!("smatn: bad word '{w}': {e}"))?;
                    *p.node_words.get_mut(i).ok_or(format!("smatn: node {i} of a plan of {nodes}"))? = w;
                }
                ["smats", i, f0, metallic, name] => {
                    let p = part.as_mut().ok_or("an smats line before the smat line")?;
                    let i: usize = i.parse().map_err(|e| format!("smats: bad slot '{i}': {e}"))?;
                    let bits = |v: &str| u32::from_str_radix(v, 16).map(f32::from_bits).map_err(|e| format!("smats: bad value '{v}': {e}"));
                    if p.pbr.len() <= i {
                        p.pbr.resize(i + 1, (None, 0.04, 0.0));
                    }
                    p.pbr[i] = (if *name == "-" { None } else { Some(name.to_string()) }, bits(f0)?, bits(metallic)?);
                }
                _ => return Err(format!("cannot parse surface material line '{}'", t.join(" "))),
            }
        }
        part.ok_or_else(|| "no smat line".into())
    }
}
const _: () = assert!(DRIVER_CHANNELS.len() <= 12, "three vec4 of biases a rule hold the driver vector");
const _: () = assert!(GPU_MATERIALS == 64, "sixteen vec4 of scales a rule hold the materials");
const _: () =
    assert!(GPU_RULES < NODE_RULE_MASK as usize && GPU_LEVELS <= 256, "the rule word and the level slot fit their bits of the node word");

/// The table packed for the shader's uniform, with each material's appearance `(albedo rgb, roughness)` in the table's material order and `on` (the lit
/// ground uses the weights, LOOK-015), and the surface type of each GPU rule slot (in the rules' order). A table beyond the GPU's room is refused naming the
/// counts.
pub fn pack_table(table: &SurfaceMaterialTable, appearance: &[[f32; 4]], on: bool) -> Result<(Vec<u8>, Vec<usize>), String> {
    let entries: Vec<(&Entry, u32)> = table.substrates.iter().map(|e| (e, 0u32)).chain(table.overlays.iter().map(|e| (e, 1u32))).collect();
    let responses: usize = entries.iter().map(|(e, _)| e.responses.len()).sum();
    if entries.len() > GPU_ENTRIES || responses > GPU_RESPONSES || table.materials.len() > GPU_MATERIALS || table.rules.len() > GPU_RULES {
        return Err(format!(
            "the surface material table has {} entries, {} responses, {} materials and {} rules: the GPU holds {GPU_ENTRIES}, {GPU_RESPONSES}, {GPU_MATERIALS} and {GPU_RULES} (REND-080)",
            entries.len(),
            responses,
            table.materials.len(),
            table.rules.len()
        ));
    }
    if appearance.len() != table.materials.len() {
        return Err(format!("{} appearances for {} materials", appearance.len(), table.materials.len()));
    }
    // spike/sm-spillfree (SPIKE-161): the shader's top two are exact only where each material has one entry and the fallback none; a table that breaks it is
    // refused naming the material, so the top two cannot drift without notice.
    for (id, _) in &table.materials {
        let n = entries.iter().filter(|(e, _)| e.material == *id).count() + usize::from(table.fallback == *id);
        if n > 1 {
            return Err(format!(
                "material {id} has {n} places (entries, or an entry and the fallback): the spill-free function's top two need one (SPIKE-161)"
            ));
        }
    }
    let slot = |id: u16| table.materials.iter().position(|(m, _)| *m == id).ok_or(format!("material {id} is not in the table"));
    let mut words = vec![0u32; MATERIAL_TABLE_BYTES / 4];
    let put = |words: &mut [u32], vec4: usize, lane: usize, w: u32| words[vec4 * 4 + lane] = w;
    // An open end as the largest f32 (a comparison with it is the same as with an infinity, and no shader compiler meets an infinity).
    let f = |x: f64| -> u32 { (if x.is_infinite() { f32::MAX.copysign(x as f32) } else { x as f32 }).to_bits() };
    put(&mut words, 0, 0, entries.len() as u32);
    put(&mut words, 0, 1, table.materials.len() as u32);
    put(&mut words, 0, 2, slot(table.fallback)? as u32);
    put(&mut words, 0, 3, table.rules.len() as u32);
    put(&mut words, 1, 0, u32::from(on));
    let entry0 = 2;
    let corners0 = entry0 + GPU_ENTRIES;
    let ck0 = corners0 + GPU_RESPONSES;
    let appear0 = ck0 + GPU_RESPONSES;
    let bias0 = appear0 + GPU_MATERIALS;
    let scale0 = bias0 + 3 * GPU_RULES;
    let mut r = 0usize;
    for (k, (e, kind)) in entries.iter().enumerate() {
        put(&mut words, entry0 + k, 0, slot(e.material)? as u32);
        put(&mut words, entry0 + k, 1, r as u32);
        put(&mut words, entry0 + k, 2, e.responses.len() as u32);
        put(&mut words, entry0 + k, 3, *kind);
        for resp in &e.responses {
            for (lane, x) in resp.at.iter().enumerate() {
                put(&mut words, corners0 + r, lane, f(*x));
            }
            put(&mut words, ck0 + r, 0, (resp.channel as f32).to_bits());
            put(&mut words, ck0 + r, 1, f(resp.breakup));
            for (lane, x) in trap_encode(resp.at).iter().enumerate() {
                put(&mut words, TRAP_VEC4 + r, lane, x.to_bits());
            }
            r += 1;
        }
    }
    for (m, a) in appearance.iter().enumerate() {
        for (lane, x) in a.iter().enumerate() {
            put(&mut words, appear0 + m, lane, x.to_bits());
        }
    }
    let mut rule_slots = Vec::with_capacity(table.rules.len());
    for (k, (surface_type, rule)) in table.rules.iter().enumerate() {
        rule_slots.push(*surface_type);
        for (ch, b) in &rule.bias {
            put(&mut words, bias0 + 3 * k + ch / 4, ch % 4, f(*b));
        }
        for m in 0..GPU_MATERIALS {
            put(&mut words, scale0 + 16 * k + m / 4, m % 4, 1.0f32.to_bits());
        }
        for (id, s) in &rule.scale {
            let m = slot(*id)?;
            put(&mut words, scale0 + 16 * k + m / 4, m % 4, f(*s));
        }
    }
    Ok((words.iter().flat_map(|w| w.to_le_bytes()).collect(), rule_slots))
}

/// The break-up anchor of a node (REND-080, GEN-222): the cells `floor(32 R d0)` of each axis as i32 and their fractions, `d0` the direction of the node's
/// origin (planet-fixed, f64), and `rho = R / |origin|`; decided in f64 and rounded once. The shader forms a fragment's cells from them and a tile-local offset
/// (CON-11). A cell beyond the i32 range saturates (a body beyond GEN-222's range is refused by [`build_part`] and by the renderer's check of the part).
pub fn material_anchor(origin: [f64; 3], radius_m: f64) -> ([i32; 3], [f32; 3], f32) {
    let len = libm::sqrt(origin[0] * origin[0] + origin[1] * origin[1] + origin[2] * origin[2]);
    let q = origin.map(|v| v / len * radius_m * 32.0);
    (
        q.map(|v| libm::floor(v).clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32),
        q.map(|v| (v - libm::floor(v)) as f32),
        (radius_m / len) as f32,
    )
}

/// The precondition of REND-080's weight bound: every ramp of every response at least 1/64 of its larger corner's magnitude wide (`b - a >= max(|a|, |b|) /
/// 64`, open ends and steps aside). `None` when the table meets it, else the first ramp that does not, named. Not a refusal of the world table (its weights
/// are then presentation with a larger error); the presets are held to it by a test.
pub fn ramp_width_refusal(table: &SurfaceMaterialTable) -> Option<String> {
    for (kind, entries) in [("substrate", &table.substrates), ("overlay", &table.overlays)] {
        for e in entries.iter() {
            for (k, r) in e.responses.iter().enumerate() {
                for (lo, hi) in [(r.at[0], r.at[1]), (r.at[2], r.at[3])] {
                    if !(lo.is_finite() && hi.is_finite()) || lo == hi {
                        continue;
                    }
                    if hi - lo < lo.abs().max(hi.abs()) / 64.0 {
                        return Some(format!(
                            "{kind} of material {}, response {k} (channel {}): the ramp {lo} to {hi} is narrower than 1/64 of its corners",
                            e.material, r.channel
                        ));
                    }
                }
            }
        }
    }
    None
}

/// A trapezoid of GEN-221 `(a, b, c, d)` encoded for the shader's branch- and division-free form `clamp(min((x - a') r, (d' - x) f), 0, 1)` (spike/sm-spillfree,
/// S-GroundTex-4 E1): `(a', r, d', f)`.
/// - a ramp: `a' = a`, `r = 1 / (b - a)` from f64, rounded once; the falling side the same with `d` and `c`;
/// - a step (`a == b`): with `t` the first f32 at or above `a` (GEN-221's `b <= x`), `a'` the f32 below `t` and `r = 1 / (t - a')`, a power of two: 0 below `t`
///   and 1 from `t` on at every f32 input; the falling step the mirror (`x <= c`: the last f32 at or below `c`);
/// - an open end (infinite): `a' = -f32::MAX`, `r = 1` (the term is at least 1 at every finite input); the falling side the mirror.
pub fn trap_encode(at: [f64; 4]) -> [f32; 4] {
    let [a, b, c, d] = at;
    let first_at_or_above = |v: f64| -> f32 {
        let t = v as f32;
        if f64::from(t) < v {
            t.next_up()
        } else {
            t
        }
    };
    let last_at_or_below = |v: f64| -> f32 {
        let t = v as f32;
        if f64::from(t) > v {
            t.next_down()
        } else {
            t
        }
    };
    let (a1, r) = if !a.is_finite() {
        (-f32::MAX, 1.0)
    } else if b > a {
        (a as f32, (1.0 / (b - a)) as f32)
    } else {
        let t = first_at_or_above(b);
        let lo = t.next_down();
        if t - lo < f32::MIN_POSITIVE {
            // a step within 2^-125 of 0: the f32 below is a subnormal step away, whose reciprocal is infinite; a ramp 2^-126 wide below `t` instead
            // (finite, a power of two; inputs inside it are subnormal or within 2^-125 of 0)
            let lo = t - f32::MIN_POSITIVE;
            (lo, 1.0 / (t - lo))
        } else {
            (lo, 1.0 / (t - lo))
        }
    };
    let (d1, fall) = if !d.is_finite() {
        (f32::MAX, 1.0)
    } else if d > c {
        (d as f32, (1.0 / (d - c)) as f32)
    } else {
        let t = last_at_or_below(c);
        let hi = t.next_up();
        if hi - t < f32::MIN_POSITIVE {
            // the mirror of the rising step within 2^-125 of 0
            let hi = t + f32::MIN_POSITIVE;
            (hi, 1.0 / (hi - t))
        } else {
            (hi, 1.0 / (hi - t))
        }
    };
    [a1, r, d1, fall]
}

/// The shader's trapezoid (spike/sm-spillfree) in f32, the CPU twin of the WGSL: `clamp(min((x - a') r, (d' - x) f), 0, 1)` over [`trap_encode`]'s words.
pub fn trap_eval(t: [f32; 4], x: f32) -> f32 {
    ((x - t[0]) * t[1]).min((t[2] - x) * t[3]).clamp(0.0, 1.0)
}

/// The GPU rule word of a surface type (0 none, else the rule's slot + 1): `rule_slots` from [`pack_table`]; a surface type with no rule in the table is none.
pub fn rule_word(rule_slots: &[usize], surface_type: Option<usize>) -> u32 {
    surface_type.and_then(|t| rule_slots.iter().position(|s| *s == t)).map_or(0, |k| k as u32 + 1)
}

/// The frame's part (REND-080) from the body's table, the appearances in the table's order (LOOK-015), the on flag, the body's radius and per plan node the
/// surface type of the region at its origin (`None` outside every region) and the sea level W of a sea node ([`sea_levels`]; `None` for any other node).
/// The distinct levels take the uniform's slots in the order of the nodes; a node past [`GPU_LEVELS`] distinct levels draws no liquid and is counted (the
/// second value), never drawn with another node's level.
pub fn build_part(
    table: &SurfaceMaterialTable,
    appearance: &[[f32; 4]],
    on: bool,
    radius_m: f64,
    surface_types: &[Option<usize>],
    levels: &[Option<f32>],
) -> Result<(SurfaceMaterialPart, usize), String> {
    let liquid: Vec<NodeLiquid> = levels.iter().map(|l| l.map_or(NodeLiquid::None, NodeLiquid::Sea)).collect();
    build_part_liquid(table, appearance, on, radius_m, surface_types, &liquid)
}

/// The liquid a plan node carries into its material word (REND-092): none, the sea at its level, or a lake at its level (read under the lake's mask).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeLiquid {
    None,
    Sea(f32),
    Lake(f32),
}

/// [`build_part`] with each node's liquid ([`liquid_levels`]): a sea node takes the sea mark, a lake node the lake mark, each with its level's slot.
pub fn build_part_liquid(
    table: &SurfaceMaterialTable,
    appearance: &[[f32; 4]],
    on: bool,
    radius_m: f64,
    surface_types: &[Option<usize>],
    liquid: &[NodeLiquid],
) -> Result<(SurfaceMaterialPart, usize), String> {
    let levels: Vec<Option<f32>> = liquid
        .iter()
        .map(|l| match l {
            NodeLiquid::None => None,
            NodeLiquid::Sea(w) | NodeLiquid::Lake(w) => Some(*w),
        })
        .collect();
    if surface_types.len() != levels.len() {
        return Err(format!("{} surface types for {} water levels", surface_types.len(), levels.len()));
    }
    if !(radius_m.is_finite() && radius_m > 0.0 && radius_m <= MAX_BREAKUP_RADIUS_M) {
        return Err(format!(
            "the body radius {radius_m} m is not a positive length up to the break-up's range of {MAX_BREAKUP_RADIUS_M} m (GEN-222)"
        ));
    }
    if let Some(w) = levels.iter().flatten().find(|w| !w.is_finite()) {
        return Err(format!("a water level of {w} m is not a finite height"));
    }
    let (mut bytes, rule_slots) = pack_table(table, appearance, on)?;
    let mut slots: Vec<u32> = Vec::new();
    let mut dropped = 0usize;
    let mut node_words = Vec::with_capacity(levels.len());
    for ((t, w), l) in surface_types.iter().zip(&levels).zip(liquid) {
        let mut word = rule_word(&rule_slots, *t);
        let mark = if matches!(l, NodeLiquid::Lake(_)) { NODE_LAKE_BIT | (NODE_MASK_NONE << NODE_MASK_SHIFT) } else { NODE_SEA_BIT };
        if let Some(w) = w {
            // -0 and +0 are one level (one slot).
            let w = *w + 0.0;
            let k = match slots.iter().position(|b| *b == w.to_bits()) {
                Some(k) => Some(k),
                None if slots.len() < GPU_LEVELS => {
                    slots.push(w.to_bits());
                    Some(slots.len() - 1)
                }
                None => None,
            };
            match k {
                Some(k) => word |= mark | ((k as u32) << NODE_LEVEL_SHIFT),
                None => dropped += 1,
            }
        }
        node_words.push(word);
    }
    for (k, b) in slots.iter().enumerate() {
        let at = 16 * LEVELS_VEC4 + 4 * k;
        bytes[at..at + 4].copy_from_slice(&b.to_le_bytes());
    }
    Ok((SurfaceMaterialPart { radius_m, table: bytes, node_words, levels_dropped: dropped as u32, pbr: Vec::new() }, dropped))
}

/// A texture set of the material texture pack as REND-091 reads it: its layer's mean luminance (Rec. 709, linear) and mean roughness, its period in
/// 1/32 m (a multiple of 15: M2's hex row spacing is 13/15 of it) and whether it is bedded (no in-plane turn of its cells).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SetConstants {
    pub mean_luminance: f32,
    pub mean_roughness: f32,
    pub period_u: i32,
    pub bedded: bool,
}

/// The lowest mean luminance a set may have: the albedo is the function's mean times the texel's luminance over the set's mean (REND-091).
pub const MIN_SET_LUMINANCE: f32 = 0.01;
/// The layer lane of a material without a texture set (LOOK-016): past every layer, so it adds to no layer's sum (REND-091).
pub const NO_LAYER: f32 = 255.0;
/// The lowest mean roughness a set may have: the roughness is the function's mean times the texel's over the set's mean (REND-091).
pub const MIN_SET_ROUGHNESS: f32 = 0.02;

/// Write REND-091's regions into a packed table: per material slot (the table's order) its `(f0, metallic, layer)` (LOOK-016), per layer its
/// constants. Refused, naming the cause: more layers than the shader sums, a slot naming a layer the pack lacks, a set's mean luminance below
/// [`MIN_SET_LUMINANCE`] or mean roughness below [`MIN_SET_ROUGHNESS`], a period not a positive multiple of 15/32 m, more slots than the uniform holds.
pub fn put_sets(table: &mut [u8], slots: &[(f32, f32, Option<usize>)], sets: &[SetConstants]) -> Result<(), String> {
    use crate::material_sets::MAX_LAYERS;
    if table.len() != MATERIAL_TABLE_BYTES {
        return Err(format!("the packed table has {} bytes, not {MATERIAL_TABLE_BYTES}", table.len()));
    }
    if sets.len() > MAX_LAYERS {
        return Err(format!("the material texture pack has {} layers; the shader sums at most {MAX_LAYERS}", sets.len()));
    }
    if slots.len() > GPU_MATERIALS {
        return Err(format!("{} material slots; the uniform holds {GPU_MATERIALS}", slots.len()));
    }
    for (k, c) in sets.iter().enumerate() {
        if !c.mean_luminance.is_finite() || c.mean_luminance < MIN_SET_LUMINANCE {
            return Err(format!("texture set {k} has a mean luminance of {}, below {MIN_SET_LUMINANCE}", c.mean_luminance));
        }
        if !c.mean_roughness.is_finite() || c.mean_roughness < MIN_SET_ROUGHNESS {
            return Err(format!("texture set {k} has a mean roughness of {}, below {MIN_SET_ROUGHNESS}", c.mean_roughness));
        }
        if c.period_u <= 0 || c.period_u % 15 != 0 {
            return Err(format!("texture set {k} has a period of {}/32 m, not a positive multiple of 15/32 m", c.period_u));
        }
    }
    let mut put = |vec4: usize, v: [f32; 4]| {
        for (lane, x) in v.iter().enumerate() {
            let at = 16 * vec4 + 4 * lane;
            table[at..at + 4].copy_from_slice(&x.to_le_bytes());
        }
    };
    // every slot the list does not name has no set (numerics review S3): lane z NO_LAYER, so it adds to no layer
    for slot in slots.len()..GPU_MATERIALS {
        put(SLOT_AUX_VEC4 + slot, [0.04, 0.0, NO_LAYER, 0.0]);
    }
    for (slot, &(f0, metallic, layer)) in slots.iter().enumerate() {
        // a material without a set (LOOK-016) names layer NO_LAYER: the shader's masks hold no bit for it
        let lane = match layer {
            Some(l) if l >= sets.len() => {
                return Err(format!("material slot {slot} names layer {l}, but the pack has {} layers", sets.len()))
            }
            Some(l) => l as f32,
            None => NO_LAYER,
        };
        put(SLOT_AUX_VEC4 + slot, [f0, metallic, lane, 0.0]);
    }
    for (k, c) in sets.iter().enumerate() {
        put(SET_AUX_VEC4 + k, [c.mean_luminance, c.mean_roughness, c.period_u as f32, if c.bedded { 1.0 } else { 0.0 }]);
    }
    Ok(())
}

/// The sea level per plan node for [`build_part`] (REND-092): a water node that is not a lake (the sea) gives its level, a lake node and a node without
/// water give `None` (a lake's liquid is the fragment's fill depth). `nodes` the plan's node count; `water` the plan's water part.
pub fn sea_levels(water: Option<&crate::water::WaterPlan>, nodes: usize) -> Vec<Option<f32>> {
    let mut levels = vec![None; nodes];
    for n in water.map(|w| w.nodes.as_slice()).unwrap_or_default() {
        if let (Some(l), false) = (levels.get_mut(n.node as usize), n.lake) {
            *l = Some(n.level_m);
        }
    }
    levels
}

/// Each plan node's liquid for [`build_part_liquid`] (REND-092): the sea at its level on a water node that is not a lake, a lake at its level on a lake node,
/// none elsewhere. `nodes` the plan's node count; `water` the plan's water part.
pub fn liquid_levels(water: Option<&crate::water::WaterPlan>, nodes: usize) -> Vec<NodeLiquid> {
    let mut liquid = vec![NodeLiquid::None; nodes];
    for n in water.map(|w| w.nodes.as_slice()).unwrap_or_default() {
        if let Some(l) = liquid.get_mut(n.node as usize) {
            *l = if n.lake { NodeLiquid::Lake(n.level_m) } else { NodeLiquid::Sea(n.level_m) };
        }
    }
    liquid
}

/// A lake node's word with its lake mask's coverage atlas slot (the renderer's, when it uploads the mask); any other word as it is.
pub fn with_lake_mask_slot(word: u32, slot: u32) -> u32 {
    if word & NODE_LAKE_BIT == 0 || slot >= NODE_MASK_NONE {
        return word;
    }
    (word & !(NODE_MASK_NONE << NODE_MASK_SHIFT)) | (slot << NODE_MASK_SHIFT)
}

/// The mask value from which a lake mask is wet: the water pass draws the lake there (REND-065), and the material reads the lake's level there (REND-092).
pub const LAKE_MASK_WET: f32 = 0.5;

/// The lake's liquid at a fragment (REND-092): `max(W_lake - h, 0)` where its mask (the atlas's bilinear read, 0 dry to 1 wet) is wet, 0 where it is dry.
pub fn lake_liquid(lake_level: f32, mask: f32, height: f32) -> f32 {
    if mask >= LAKE_MASK_WET {
        ((lake_level + 0.0) - height).max(0.0)
    } else {
        0.0
    }
}

/// A fragment's liquid depth (REND-092), the authority the shader matches bit for bit: `max(sea, fill)` with `sea` = `max(W_sea - h, 0)` on a sea node
/// (`sea_level` its level, `None` on any other node) and `fill` the fragment's fill depth (0 where the tile has no bake). f32, as the shader computes it.
pub fn liquid_depth(sea_level: Option<f32>, height: f32, fill: f32) -> f32 {
    let sea = match sea_level {
        // -0 and +0 are one level, as `build_part` stores it (the shader reads +0).
        Some(w) => ((w + 0.0) - height).max(0.0),
        None => 0.0,
    };
    sea.max(fill)
}

/// [`liquid_depth`] of node `node` of `part` read as the shader reads it: the sea mark (bit 31) and the level slot of the node's word, the level from the
/// table's slots.
pub fn node_liquid(part: &SurfaceMaterialPart, node: usize, height: f32, fill: f32) -> f32 {
    let word = part.node_words[node];
    let sea = (word & NODE_SEA_BIT != 0).then(|| {
        let slot = ((word >> NODE_LEVEL_SHIFT) & 0xff) as usize;
        let at = 16 * LEVELS_VEC4 + 4 * slot;
        f32::from_le_bytes(part.table[at..at + 4].try_into().expect("four bytes"))
    });
    liquid_depth(sea, height, fill)
}

/// [`node_liquid`] with the lake term of a lake node whose mask reads `mask` at the fragment: `max(max(sea, fill), lake_liquid)`, as the
/// fragment stage forms it. A lake node without a mask slot reads the fill alone.
pub fn node_liquid_masked(part: &SurfaceMaterialPart, node: usize, height: f32, fill: f32, mask: f32) -> f32 {
    let word = part.node_words[node];
    let base = node_liquid(part, node, height, fill);
    if word & NODE_LAKE_BIT == 0 || (word >> NODE_MASK_SHIFT) & NODE_MASK_NONE == NODE_MASK_NONE {
        return base;
    }
    let slot = ((word >> NODE_LEVEL_SHIFT) & 0xff) as usize;
    let at = 16 * LEVELS_VEC4 + 4 * slot;
    let level = f32::from_le_bytes(part.table[at..at + 4].try_into().expect("four bytes"));
    base.max(lake_liquid(level, mask, height))
}
