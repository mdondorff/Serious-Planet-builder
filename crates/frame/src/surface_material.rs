//! The surface material table of a frame's lit plan (REND-080): the body's table (WDEF-021) and each material's appearance (LOOK-015), packed on the CPU
//! for the shader's uniform, and the per-node surface-type rule word. The renderer uploads the bytes and decides nothing (CON-03).

pub use planet_world_def::surface_material::SurfaceMaterialTable;
use planet_world_def::surface_material::{Entry, DRIVER_CHANNELS, MAX_MATERIALS};

/// The GPU's room for a table: entries (substrates and overlays), responses, materials and surface-type rules (REND-080).
pub const GPU_ENTRIES: usize = 32;
pub const GPU_RESPONSES: usize = 128;
pub const GPU_MATERIALS: usize = MAX_MATERIALS;
pub const GPU_RULES: usize = 16;
/// The bytes of the packed table: a header vec4, the entries, the responses' corners and channel words, the appearances, the rules' biases (three vec4 a rule
/// for the eleven channels) and the rules' scales (sixteen vec4 a rule for sixty-four materials).
pub const MATERIAL_TABLE_BYTES: usize = 16 * (1 + GPU_ENTRIES + 2 * GPU_RESPONSES + GPU_MATERIALS + 3 * GPU_RULES + 16 * GPU_RULES);
const _: () = assert!(DRIVER_CHANNELS.len() <= 12, "three vec4 of biases a rule hold the driver vector");
const _: () = assert!(GPU_MATERIALS == 64, "sixteen vec4 of scales a rule hold the materials");

/// The table packed for the shader's uniform, with each material's appearance `(albedo rgb, roughness)` in the table's material order, and the surface
/// type of each GPU rule slot (in the rules' order). A table beyond the GPU's room is refused naming the counts.
pub fn pack_table(table: &SurfaceMaterialTable, appearance: &[[f32; 4]]) -> Result<(Vec<u8>, Vec<usize>), String> {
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
    let slot = |id: u16| table.materials.iter().position(|(m, _)| *m == id).ok_or(format!("material {id} is not in the table"));
    let mut words = vec![0u32; MATERIAL_TABLE_BYTES / 4];
    let put = |words: &mut [u32], vec4: usize, lane: usize, w: u32| words[vec4 * 4 + lane] = w;
    // An open end as the largest f32 (a comparison with it is the same as with an infinity, and no shader compiler meets an infinity).
    let f = |x: f64| -> u32 { (if x.is_infinite() { f32::MAX.copysign(x as f32) } else { x as f32 }).to_bits() };
    put(&mut words, 0, 0, entries.len() as u32);
    put(&mut words, 0, 1, table.materials.len() as u32);
    put(&mut words, 0, 2, slot(table.fallback)? as u32);
    put(&mut words, 0, 3, table.rules.len() as u32);
    let entry0 = 1;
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

/// The GPU rule word of a surface type (0 none, else the rule's slot + 1): `rule_slots` from [`pack_table`]; a surface type with no rule in the table is none.
pub fn rule_word(rule_slots: &[usize], surface_type: Option<usize>) -> u32 {
    surface_type.and_then(|t| rule_slots.iter().position(|s| *s == t)).map_or(0, |k| k as u32 + 1)
}
