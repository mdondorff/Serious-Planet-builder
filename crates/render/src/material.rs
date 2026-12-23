//! The surface material function in the shader (REND-080): the break-up of GEN-222 on world cells and the weights of GEN-221 over a body's table,
//! as presentation data (ADR 0138 points 10, 11 and 14). The plan packs the table (`planet_frame::surface_material::pack_table`) into a uniform of its
//! own (group 0, binding 10); the CPU function (`planet_generators::surface_material`) is the authority, and the compute-entry oracle (`oracle_material`)
//! compares the two.

pub use planet_frame::surface_material::{
    GPU_ENTRIES, GPU_LEVELS, GPU_MATERIALS, GPU_RESPONSES, GPU_RULES, LAKE_MASK_WET, MATERIAL_TABLE_BYTES, NODE_LAKE_BIT, NODE_LEVEL_SHIFT,
    NODE_ONE_MATERIAL_BIT, NODE_ONE_MATERIAL_MASK, NODE_ONE_MATERIAL_SHIFT, NODE_RULE_MASK, NODE_SEA_BIT,
};

// The WGSL arrays below hold the frame's room: a change of one is a change of the other.
const _: () = assert!(
    GPU_ENTRIES == 32 && GPU_RESPONSES == 128 && GPU_MATERIALS == 64 && GPU_RULES == 16 && GPU_LEVELS == 256,
    "the WGSL table's arrays"
);
const _: () = assert!(NODE_RULE_MASK == 0xff && NODE_LEVEL_SHIFT == 8, "the WGSL node word's fields");
const _: () = assert!(
    NODE_SEA_BIT == 0x8000_0000
        && NODE_LAKE_BIT == 0x4000_0000
        && NODE_ONE_MATERIAL_BIT == 0x2000_0000
        && NODE_ONE_MATERIAL_SHIFT == 16
        && NODE_ONE_MATERIAL_MASK == 0x3f
        && LAKE_MASK_WET == 0.5,
    "the WGSL node word's marks and the wet mask"
);

// ---- SPIKE-161 (b): `sm_mean` generated from the body's packed table at pipeline creation (the entries unrolled, their words as constants).

/// The vec4 offsets of the packed table's sections (`planet_frame::surface_material::pack_table`'s order).
const SM_ENTRY0: usize = 2;
const SM_CORNERS0: usize = SM_ENTRY0 + GPU_ENTRIES;
const SM_CK0: usize = SM_CORNERS0 + GPU_RESPONSES;
const SM_APPEAR0: usize = SM_CK0 + GPU_RESPONSES;
const SM_LEVELS0: usize = SM_APPEAR0 + GPU_MATERIALS + 3 * GPU_RULES + 16 * GPU_RULES;
const SM_TRAP0: usize = SM_LEVELS0 + GPU_LEVELS / 4;
const SM_SLOT_AUX0: usize = SM_TRAP0 + GPU_RESPONSES;

fn sm_word(t: &[u8], vec4: usize, lane: usize) -> u32 {
    let at = 16 * vec4 + 4 * lane;
    u32::from_le_bytes([t[at], t[at + 1], t[at + 2], t[at + 3]])
}

/// The key of a table's generated code: a hash of the words it bakes in (the header, the entries, the channels and break-up amplitudes, the trapezoids); the
/// appearances, the rules and the levels stay uniform reads and do not enter it.
pub fn sm_gen_key(t: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut fold = |a: usize, b: usize| {
        for byte in &t[16 * a..16 * b] {
            h = (h ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    fold(0, SM_CORNERS0);
    fold(SM_CK0, SM_APPEAR0);
    fold(SM_TRAP0, SM_TRAP0 + GPU_RESPONSES);
    // REND-091: the slots' layers are baked into the generated masks.
    fold(SM_SLOT_AUX0, SM_SLOT_AUX0 + GPU_MATERIALS);
    h
}

/// The WGSL `sm_mean` of one packed table: the same arithmetic as the loop's, in the same order, with each entry's material slot, responses, channels,
/// break-up amplitudes and encoded trapezoids written as constants (`bitcast<f32>` of their words, exact), and no loop over `mtab.entries`.
pub fn generated_sm_mean(t: &[u8]) -> String {
    let n = sm_word(t, 0, 0) as usize;
    let fallback = sm_word(t, 0, 2);
    let f = |w: u32| format!("bitcast<f32>(0x{w:08x}u)");
    let product = |e: usize| -> String {
        let slot = sm_word(t, SM_ENTRY0 + e, 0);
        let r0 = sm_word(t, SM_ENTRY0 + e, 1) as usize;
        let count = sm_word(t, SM_ENTRY0 + e, 2) as usize;
        let mut code = format!("        var p = material_scale(rule, {slot}u);\n");
        for r in r0..r0 + count {
            let ch = f32::from_bits(sm_word(t, SM_CK0 + r, 0)) as usize;
            let k = sm_word(t, SM_CK0 + r, 1);
            let x = format!("v{}.{}", ch / 4, ["x", "y", "z", "w"][ch % 4]);
            let x = if f32::from_bits(k) == 0.0 { x } else { format!("{x} + {} * (br - 0.5)", f(k)) };
            let tr: Vec<String> = (0..4).map(|l| f(sm_word(t, SM_TRAP0 + r, l))).collect();
            code += &format!("        p = p * sm_trap(vec4<f32>({}), {x});\n", tr.join(", "));
        }
        code
    };
    let mask = |slot: u32| -> (String, String) {
        let layer = f32::from_bits(sm_word(t, SM_SLOT_AUX0 + slot as usize, 2));
        let m = |base: f32| -> String {
            let v: Vec<&str> = (0..4).map(|i| if layer == base + i as f32 { "1.0" } else { "0.0" }).collect();
            format!("vec4<f32>({})", v.join(", "))
        };
        (m(0.0), m(4.0))
    };
    let mut out = String::from(
        "\n// SPIKE-161 (b): generated from the body's table at pipeline creation (`generated_sm_mean`); the loop's form is `sm_mean_loop`.\n\
fn sm_mean(d0: vec4<f32>, d1: vec4<f32>, d2: vec4<f32>, rule: u32) -> SmMean {\n    let br = d2.z;\n    let v0 = d0 + sm_bias(rule, 0u);\n    let v1 = d1 + sm_bias(rule, 1u);\n    let v2 = d2 + sm_bias(rule, 2u);\n    var acc = vec4<f32>(0.0);\n    var left = 1.0;\n    var to = sm_none();\n    var l0 = vec4<f32>(0.0);\n    var l1 = vec4<f32>(0.0);\n",
    );
    for e in (0..n).rev() {
        if sm_word(t, SM_ENTRY0 + e, 3) == 1 {
            let slot = sm_word(t, SM_ENTRY0 + e, 0);
            let (m0, m1) = mask(slot);
            out += &format!(
                "    {{\n{}        let c = clamp(p, 0.0, 1.0);\n        let w = c * left;\n        acc = acc + w * mtab.appearance[{slot}u];\n        to = sm_push(to, {slot}u, w);\n        l0 = l0 + w * {m0};\n        l1 = l1 + w * {m1};\n        left = left * (1.0 - c);\n    }}\n",
                product(e)
            );
        }
    }
    out += "    var acc_s = vec4<f32>(0.0);\n    var s = 0.0;\n    var ts = sm_none();\n    var sl0 = vec4<f32>(0.0);\n    var sl1 = vec4<f32>(0.0);\n";
    for e in 0..n {
        if sm_word(t, SM_ENTRY0 + e, 3) == 0 {
            let slot = sm_word(t, SM_ENTRY0 + e, 0);
            let (m0, m1) = mask(slot);
            out += &format!(
                "    {{\n{}        s = s + p;\n        acc_s = acc_s + p * mtab.appearance[{slot}u];\n        ts = sm_push(ts, {slot}u, p);\n        sl0 = sl0 + p * {m0};\n        sl1 = sl1 + p * {m1};\n    }}\n",
                product(e)
            );
        }
    }
    let (f0, f1) = mask(fallback);
    out += &format!(
        "    let ds = left / max(s, 1.0);\n    let fb = left * max(1.0 - s, 0.0);\n    var out = sm_none();\n    out = sm_merge(out, ts.id0, ts.w0 * ds);\n    out = sm_merge(out, ts.id1, ts.w1 * ds);\n    out = sm_merge(out, {fallback}u, fb);\n    out = sm_merge(out, to.id0, to.w0);\n    out = sm_merge(out, to.id1, to.w1);\n    out.acc = acc + acc_s * ds + fb * mtab.appearance[{fallback}u];\n    out.l0 = l0 + sl0 * ds + fb * {f0};\n    out.l1 = l1 + sl1 * ds + fb * {f1};\n    return out;\n}}\n"
    );
    out
}

/// A terrain source with `sm_mean` replaced by the one generated from `table` (the loop's form kept as `sm_mean_loop`).
pub fn with_generated_sm_mean(source: &str, table: &[u8]) -> String {
    assert!(source.contains("fn sm_mean(d0"), "the source holds the loop's sm_mean");
    source.replacen("fn sm_mean(d0", "fn sm_mean_loop(d0", 1) + &generated_sm_mean(table)
}

/// The WGSL of the function: the table's uniform and the functions, appended to the product terrain module.
pub(crate) const SURFACE_MATERIAL_WGSL: &str = r#"
// The surface material function (REND-080, GEN-221, GEN-222). Group 0 binding 10: the body's table (packed by `planet_frame::surface_material::pack_table`): head x the entries,
// y the materials, z the fallback's slot, w the rules; flags x 1 when the lit ground uses the weights; an entry x its material's slot, y its first response, z its responses, w 0 for a substrate and 1 for an
// overlay; a response's corners `(a, b, c, d)` (open ends as the largest f32) and `(channel, break-up amplitude, -, -)`; per material slot its appearance
// `(albedo rgb, roughness)`; per rule three vec4 of channel biases and sixteen of material scales (1 where the rule names none); the frame's sea levels W,
// four a vec4, by the slot in bits 8 to 15 of a sea node's word (lane w of its tile reference: bits 0 to 7 the rule word, bit 31 the sea mark, REND-092).
struct MaterialTable {
    head: vec4<u32>,
    flags: vec4<u32>,
    entries: array<vec4<u32>, 32>,
    corners: array<vec4<f32>, 128>,
    ck: array<vec4<f32>, 128>,
    appearance: array<vec4<f32>, 64>,
    bias: array<vec4<f32>, 48>,
    scale: array<vec4<f32>, 256>,
    levels: array<vec4<f32>, 64>,
    // spike/sm-spillfree (S-GroundTex-4 E1): per response its trapezoid as `(a', 1/rise, d', 1/fall)` (`planet_frame::surface_material::trap_encode`).
    trap: array<vec4<f32>, 128>,
    // REND-091: per material slot (f0, metallic, the texture set's layer, flags), per layer (mean luminance, mean roughness, period in 1/32 m,
    // flags: bit 0 bedded), and per layer (mean height, far_g, 0, 0) (BUILD-092 v2).
    slot_aux: array<vec4<f32>, 64>,
    set_aux: array<vec4<f32>, 8>,
    set_aux2: array<vec4<f32>, 8>,
};
@group(0) @binding(10) var<uniform> mtab: MaterialTable;
// The function is compiled into the material pipelines only (REND-080): the product pipelines keep this false, so a frame without the plan's part runs no
// line of it (the backend drops the code behind the constant, and with it the registers it would hold).
override SURFACE_MATERIAL: bool = false;
// SPIKE-161 (a): the material views (modes 14 and 15) are compiled into the pipelines of a plan that draws one only; the lit pipelines leave their branch out.
override MATERIAL_VIEWS: bool = false;

// The break-up's 32-bit integer hash (GEN-222): the CPU's `breakup_hash` on the same cells, bit for bit.
fn breakup_hash(i: i32, j: i32, plane: u32, salt: u32) -> u32 {
    var x = (bitcast<u32>(i) * 0x8da6b343u) ^ (bitcast<u32>(j) * 0xd8163841u) ^ ((16u * plane + salt) * 0xcb1ab31fu);
    x = x ^ (x >> 16u);
    x = x * 0x7feb352du;
    x = x ^ (x >> 15u);
    x = x * 0x846ca68bu;
    x = x ^ (x >> 16u);
    return x;
}

// One octave of the break-up on one plane (GEN-222): the octave's cell `(cu >> shift, cv >> shift)` (arithmetic shifts, floor) and the bilinear blend of its
// corners' hashes / 2^32 (an exact `ldexp`, no planet-scale literal: CON-11's scan) with the weights `3t^2 - 2t^3`. Returns the value in x and the cell's two integers, as bits, in y and z.
fn breakup_octave(cu: i32, cv: i32, fu: f32, fv: f32, plane: u32, shift: u32, salt: u32) -> vec3<f32> {
    let i = cu >> shift;
    let j = cv >> shift;
    let scale = f32(1u << shift);
    let tu = (f32(cu - (i << shift)) + fu) / scale;
    let tv = (f32(cv - (j << shift)) + fv) / scale;
    let su = tu * tu * (3.0 - 2.0 * tu);
    let sv = tv * tv * (3.0 - 2.0 * tv);
    let v00 = ldexp(f32(breakup_hash(i, j, plane, salt)), -32);
    let v10 = ldexp(f32(breakup_hash(i + 1, j, plane, salt)), -32);
    let v01 = ldexp(f32(breakup_hash(i, j + 1, plane, salt)), -32);
    let v11 = ldexp(f32(breakup_hash(i + 1, j + 1, plane, salt)), -32);
    let a = v00 + (v10 - v00) * su;
    let b = v01 + (v11 - v01) * su;
    return vec3<f32>(a + (b - a) * sv, bitcast<f32>(i), bitcast<f32>(j));
}

// The break-up from an anchor's cells `c` (1/32 m, integer) and an offset `f` in cells (GEN-222): the offset's whole part moves into the cell first, the three
// planes (x over (y, z), y over (z, x), z over (x, y)) are blended by `max(|d_a| - 1/2, 0)^2` normalised, two octaves (shift 10, salt 4, 0.65; shift 8, salt 5, 0.35).
fn breakup_from_cells(d: vec3<f32>, c0: vec3<i32>, f0: vec3<f32>) -> f32 {
    let k = floor(f0);
    let c = c0 + vec3<i32>(k);
    let f = f0 - k;
    let r = max(abs(d) - vec3<f32>(0.5), vec3<f32>(0.0));
    let w = r * r;
    let sum = w.x + w.y + w.z;
    var b = 0.0;
    if (w.x > 0.0) {
        b = b + w.x / sum * (0.65 * breakup_octave(c.y, c.z, f.y, f.z, 0u, 10u, 4u).x + 0.35 * breakup_octave(c.y, c.z, f.y, f.z, 0u, 8u, 5u).x);
    }
    if (w.y > 0.0) {
        b = b + w.y / sum * (0.65 * breakup_octave(c.z, c.x, f.z, f.x, 1u, 10u, 4u).x + 0.35 * breakup_octave(c.z, c.x, f.z, f.x, 1u, 8u, 5u).x);
    }
    if (w.z > 0.0) {
        b = b + w.z / sum * (0.65 * breakup_octave(c.x, c.y, f.x, f.y, 2u, 10u, 4u).x + 0.35 * breakup_octave(c.x, c.y, f.x, f.y, 2u, 8u, 5u).x);
    }
    return b;
}

// A trapezoid's value (GEN-221): 1 on `[b, c]`, rising on `(a, b)`, falling on `(c, d)`, 0 outside `(a, d)`.
fn material_trapezoid(at: vec4<f32>, x: f32) -> f32 {
    if (at.y <= x && x <= at.z) {
        return 1.0;
    }
    if (at.x < x && x < at.y) {
        return (x - at.x) / (at.y - at.x);
    }
    if (at.z < x && x < at.w) {
        return (at.w - x) / (at.w - at.z);
    }
    return 0.0;
}

// The bias the rule `rule` (0 none, else its slot + 1) adds to channel `ch`, and the scale it gives material slot `m`.
fn material_bias(rule: u32, ch: u32) -> f32 {
    if (rule == 0u) {
        return 0.0;
    }
    return mtab.bias[(rule - 1u) * 3u + ch / 4u][ch % 4u];
}
fn material_scale(rule: u32, m: u32) -> f32 {
    if (rule == 0u) {
        return 1.0;
    }
    return mtab.scale[(rule - 1u) * 16u + m / 4u][m % 4u];
}

// An entry's scale times the product of its responses at `channel + bias + k (breakup - 0.5)` (GEN-221).
fn material_product(e: u32, v: array<f32, 11>, rule: u32) -> f32 {
    let entry = mtab.entries[e];
    // A copy to index at run time (a value array is indexed by constants only on some targets).
    var vv = v;
    var p = material_scale(rule, entry.x);
    for (var r = entry.y; r < entry.y + entry.z; r = r + 1u) {
        let ch = u32(mtab.ck[r].x);
        let x = vv[ch] + material_bias(rule, ch) + mtab.ck[r].y * (vv[10] - 0.5);
        p = p * material_trapezoid(mtab.corners[r], x);
    }
    return p;
}

// The weights of the table's materials by slot (GEN-221): a substrate's share `s / max(S, 1)`, the fallback's `max(0, 1 - S)`, both times what the overlays leave;
// an overlay's weight its coverage (clamped to [0, 1]) times what the overlays above it leave, from the topmost down.
fn material_weights_of(v: array<f32, 11>, rule: u32) -> array<f32, 64> {
    var w: array<f32, 64>;
    let n = mtab.head.x;
    var s = 0.0;
    var left = 1.0;
    for (var e = 0u; e < n; e = e + 1u) {
        if (mtab.entries[e].w == 0u) {
            s = s + material_product(e, v, rule);
        }
    }
    for (var e = n; e > 0u; e = e - 1u) {
        if (mtab.entries[e - 1u].w == 1u) {
            let c = clamp(material_product(e - 1u, v, rule), 0.0, 1.0);
            w[mtab.entries[e - 1u].x] = w[mtab.entries[e - 1u].x] + c * left;
            left = left * (1.0 - c);
        }
    }
    let denom = max(s, 1.0);
    for (var e = 0u; e < n; e = e + 1u) {
        if (mtab.entries[e].w == 0u) {
            w[mtab.entries[e].x] = w[mtab.entries[e].x] + left * material_product(e, v, rule) / denom;
        }
    }
    w[mtab.head.z] = w[mtab.head.z] + left * max(1.0 - s, 0.0);
    return w;
}

// The fragment's offset from its node's break-up anchor in cells of 1/32 m, `32 R (u - u0)` with `u = normalize(up0 + l k)` (REND-080), formed without a
// planet-scale number (CON-11): `R (u - u0) = up0 R (1/|v| - 1) + l rho / |v|`, `R delta = 2 rho (l . up0) + rho k |l|^2`, `R (1/|v| - 1) = -R delta / (s (1 + s))`.
fn material_offset(node_index: u32, l: vec3<f32>) -> vec3<f32> {
    let up0 = nodes[node_index].up.xyz;
    let k = nodes[node_index].up.w;
    let rho = nodes[node_index].mat.w;
    let lu = dot(l, up0);
    let ll = dot(l, l);
    let s = sqrt(1.0 + 2.0 * k * lu + k * k * ll);
    let r_delta = 2.0 * rho * lu + rho * k * ll;
    let r_shift = up0 * (-r_delta / (s * (1.0 + s))) + l * (rho / s);
    return nodes[node_index].mat.xyz + 32.0 * r_shift;
}

// The break-up at a fragment (GEN-222) from its node's anchor cells (the fourth lanes of phase[6..8]) and offset; `up` the fragment's direction.
fn material_breakup(node_index: u32, l: vec3<f32>, up: vec3<f32>) -> f32 {
    let c = vec3<i32>(bitcast<i32>(nodes[node_index].phase[6].w), bitcast<i32>(nodes[node_index].phase[7].w), bitcast<i32>(nodes[node_index].phase[8].w));
    return breakup_from_cells(up, c, material_offset(node_index, l));
}

// A node's material word (lane w of its tile reference): its rule word (bits 0 to 7); over ground at `height` with the fill depth `fill` the liquid depth
// `max(sea, fill)`, `sea` = `max(W - h, 0)` with W the sea's level in the slot of bits 8 to 15 when the sea mark (31) is set, else 0 (REND-092; the CPU's
// `liquid_depth`, bit for bit).
fn material_rule(word: u32) -> u32 {
    return word & 0xffu;
}
fn material_liquid(word: u32, height: f32, fill: f32) -> f32 {
    let sea_node = (word & 0x80000000u) != 0u;
    let slot = (word >> 8u) & 0xffu;
    let sea = select(0.0, max(mtab.levels[slot >> 2u][slot & 3u] - height, 0.0), sea_node);
    return max(sea, fill);
}

// The lake term's arithmetic (REND-092, the CPU's `lake_liquid` bit for bit): `W - h` where the water pass's predicate holds (`water_wet`: below the level
// and the cover wet), else 0.
fn material_lake_depth(level: f32, height: f32, cover: f32) -> f32 {
    let d = level - height;
    return select(0.0, d, water_wet(d, cover));
}

// A node's lake term: on a node whose word carries the lake mark (30), `material_lake_depth` of its water record's level and its cover at `aux` (the water
// pass's `lake_cover`), else 0. Fragment stages only: it reads the water records and the coverage atlas; an unmarked node reads neither.
fn material_lake(node_index: u32, word: u32, height: f32, aux: vec2<f32>) -> f32 {
    if ((word & 0x40000000u) == 0u) {
        return 0.0;
    }
    let rec = water_nodes[node_index];
    return material_lake_depth(rec.a.x, height, lake_cover(rec.mask, aux));
}

// The driver vector of a fragment (WDEF-021's channels, REND-080): the slope from the morph-blended normal (never the detail's), the height above the water
// level, the liquid depth (the sea on a sea node, the lake under its wet mask on a lake node, the fill depth everywhere: REND-092), the climate, the
// drivers, the channels and the break-up.
fn material_drivers(in: VsOut, up: vec3<f32>, climate: vec2<f32>, drv: vec3<f32>, chn: vec2<f32>) -> array<f32, 11> {
    let n = normalize(tile_normal(in));
    let h = in.height - g.extra.x;
    let word = tile_refs[in.node_index].w;
    let liquid = max(material_liquid(word, in.height, chn.x), material_lake(in.node_index, word, in.height, in.aux));
    return array<f32, 11>(dot(n, up), h, liquid, climate.x, climate.y, drv.x, drv.y, drv.z, chn.x, chn.y, material_breakup(in.node_index, in.local, up));
}

// The weights' mean of the materials' appearance (LOOK-015), the dominant material (the largest weight, the lower slot on a tie: the table's materials are by
// id) and the three largest weights in the order of their size.
struct MaterialShade {
    albedo: vec3<f32>,
    rough: f32,
    dominant: u32,
    top: vec3<f32>,
};
fn material_shade(v: array<f32, 11>, rule: u32) -> MaterialShade {
    var w = material_weights_of(v, rule);
    var out: MaterialShade;
    out.albedo = vec3<f32>(0.0);
    out.rough = 0.0;
    out.dominant = 0u;
    out.top = vec3<f32>(0.0);
    var best = -1.0;
    for (var m = 0u; m < mtab.head.y; m = m + 1u) {
        let a = mtab.appearance[m];
        out.albedo = out.albedo + w[m] * a.xyz;
        out.rough = out.rough + w[m] * a.w;
        if (w[m] > best) {
            best = w[m];
            out.dominant = m;
        }
        if (w[m] > out.top.x) {
            out.top = vec3<f32>(w[m], out.top.x, out.top.y);
        } else if (w[m] > out.top.y) {
            out.top = vec3<f32>(out.top.x, w[m], out.top.y);
        } else if (w[m] > out.top.z) {
            out.top.z = w[m];
        }
    }
    return out;
}


// ---- spike/sm-spillfree (S-GroundTex-4 E1): the spill-free function (the package spikes/sm-spillfree/results/results.md). No indexed local array: the drivers
// in three vec4, one pass with the mean appearance accumulated, the top two (slot, weight) in scalars; trapezoids branch- and division-free.

// A trapezoid from its encoded words (SM-O1): `clamp(min((x - a') / rise, (d' - x) / fall), 0, 1)`, the divisions precomputed on the CPU.
fn sm_trap(t: vec4<f32>, x: f32) -> f32 {
    return clamp(min((x - t.x) * t.y, (t.z - x) * t.w), 0.0, 1.0);
}

// Channel `ch` of the driver vector held in three vec4 (WDEF-021's order): selects only, no array and no index at run time (the lead's check, SPIKE-161: a
// dynamic vector index may be lowered to a local array by a backend).
fn sm_channel(v0: vec4<f32>, v1: vec4<f32>, v2: vec4<f32>, ch: u32) -> f32 {
    let q = select(select(v0, v1, ch >= 4u), v2, ch >= 8u);
    let c = ch & 3u;
    return select(select(q.x, q.y, c == 1u), select(q.z, q.w, c == 3u), c >= 2u);
}

// The rule's biases of the four channels of vec4 `k` (0 none).
fn sm_bias(rule: u32, k: u32) -> vec4<f32> {
    if (rule == 0u) {
        return vec4<f32>(0.0);
    }
    return mtab.bias[(rule - 1u) * 3u + k];
}


// An entry's scale times its responses at `channel + bias + k (breakup - 0.5)` (GEN-221): `v0..v2` biased, `br` the unbiased break-up.
fn sm_product(e: u32, v0: vec4<f32>, v1: vec4<f32>, v2: vec4<f32>, br: f32, rule: u32) -> f32 {
    let entry = mtab.entries[e];
    var p = material_scale(rule, entry.x);
    for (var r = entry.y; r < entry.y + entry.z; r = r + 1u) {
        let ck = mtab.ck[r];
        let ch = u32(ck.x);
        p = p * sm_trap(mtab.trap[r], sm_channel(v0, v1, v2, ch) + ck.y * (br - 0.5));
    }
    return p;
}

// The mean appearance (albedo xyz, roughness w) and the top two (slot, weight); a slot of 0xffffffff is none.
struct SmMean {
    acc: vec4<f32>,
    id0: u32,
    w0: f32,
    id1: u32,
    w1: f32,
    // REND-091: the weights summed per texture set (layers 0 to 3, 4 to 7).
    l0: vec4<f32>,
    l1: vec4<f32>,
};

fn sm_none() -> SmMean {
    return SmMean(vec4<f32>(0.0), 0xffffffffu, -1.0, 0xffffffffu, -1.0, vec4<f32>(0.0), vec4<f32>(0.0));
}

// REND-091: the one-hot mask of a layer in the vec4 of layers `base` to `base + 3` (a component compare, no index).
fn sm_mask(layer: f32, base: f32) -> vec4<f32> {
    return select(vec4<f32>(0.0), vec4<f32>(1.0), vec4<f32>(base, base + 1.0, base + 2.0, base + 3.0) == vec4<f32>(layer));
}

// Insert `(id, w)` into the top two (a larger weight first).
fn sm_push(t: SmMean, id: u32, w: f32) -> SmMean {
    var o = t;
    if (w > o.w0) {
        o.id1 = o.id0;
        o.w1 = o.w0;
        o.id0 = id;
        o.w0 = w;
    } else if (w > o.w1) {
        o.id1 = id;
        o.w1 = w;
    }
    return o;
}

// Merge a candidate into the top two: a repeated slot adds its weight (no slot twice); none (the sentinel) is skipped.
fn sm_merge(t: SmMean, id: u32, w: f32) -> SmMean {
    var o = t;
    if (id == 0xffffffffu) {
        return o;
    }
    if (id == o.id0) {
        o.w0 = o.w0 + w;
        return o;
    }
    if (id == o.id1) {
        o.w1 = o.w1 + w;
        if (o.w1 > o.w0) {
            o = SmMean(o.acc, o.id1, o.w1, o.id0, o.w0, o.l0, o.l1);
        }
        return o;
    }
    return sm_push(o, id, w);
}

// The one pass (GEN-221's weights, never held): the overlays from the topmost down, then the substrates' sum, scaled at the end; the fallback's share last.
fn sm_mean(d0: vec4<f32>, d1: vec4<f32>, d2: vec4<f32>, rule: u32) -> SmMean {
    let br = d2.z;
    let v0 = d0 + sm_bias(rule, 0u);
    let v1 = d1 + sm_bias(rule, 1u);
    let v2 = d2 + sm_bias(rule, 2u);
    let n = mtab.head.x;
    var acc = vec4<f32>(0.0);
    var left = 1.0;
    var to = sm_none();
    var l0 = vec4<f32>(0.0);
    var l1 = vec4<f32>(0.0);
    for (var e = n; e > 0u; e = e - 1u) {
        let en = mtab.entries[e - 1u];
        if (en.w == 1u) {
            let c = clamp(sm_product(e - 1u, v0, v1, v2, br, rule), 0.0, 1.0);
            let w = c * left;
            acc = acc + w * mtab.appearance[en.x];
            to = sm_push(to, en.x, w);
            let lay = mtab.slot_aux[en.x].z;
            l0 = l0 + w * sm_mask(lay, 0.0);
            l1 = l1 + w * sm_mask(lay, 4.0);
            left = left * (1.0 - c);
        }
    }
    var acc_s = vec4<f32>(0.0);
    var s = 0.0;
    var ts = sm_none();
    var sl0 = vec4<f32>(0.0);
    var sl1 = vec4<f32>(0.0);
    for (var e = 0u; e < n; e = e + 1u) {
        let en = mtab.entries[e];
        if (en.w == 0u) {
            let q = sm_product(e, v0, v1, v2, br, rule);
            s = s + q;
            acc_s = acc_s + q * mtab.appearance[en.x];
            ts = sm_push(ts, en.x, q);
            let lay = mtab.slot_aux[en.x].z;
            sl0 = sl0 + q * sm_mask(lay, 0.0);
            sl1 = sl1 + q * sm_mask(lay, 4.0);
        }
    }
    let ds = left / max(s, 1.0);
    let fb = left * max(1.0 - s, 0.0);
    var out = sm_none();
    out = sm_merge(out, ts.id0, ts.w0 * ds);
    out = sm_merge(out, ts.id1, ts.w1 * ds);
    out = sm_merge(out, mtab.head.z, fb);
    out = sm_merge(out, to.id0, to.w0);
    out = sm_merge(out, to.id1, to.w1);
    out.acc = acc + acc_s * ds + fb * mtab.appearance[mtab.head.z];
    let fl = mtab.slot_aux[mtab.head.z].z;
    out.l0 = l0 + sl0 * ds + fb * sm_mask(fl, 0.0);
    out.l1 = l1 + sl1 * ds + fb * sm_mask(fl, 4.0);
    return out;
}

// REND-091's blend of the two largest sets over the third: with `D = s1 + s2 - 2 s3`, `w1 = (s1 - s3) / (D + 0.02)`, `w2 = (s2 - s3) / (D + 0.02)`,
// the second faded by `smoothstep(0.44, 0.54, r)` of its ratio to the first, `r = (s2 - s3) / max(s1 - s3, 1e-30)` (`planet_frame::material_sets::FADE_LO`,
// `FADE_HI`, `RATIO_FLOOR`; r = 1 where the first and second swap), the rest the flat share. Continuous in the sums everywhere (`planet_frame::material_sets`'s twin).
struct SmBlend {
    // the per-layer weights after the fade (layers 0 to 3, 4 to 7); the flat share is 1 less their sum
    w0: vec4<f32>,
    w1: vec4<f32>,
    first: u32,
    second: u32,
    wa: f32,
    wb: f32,
};
fn sm_layer_sum(l0: vec4<f32>, l1: vec4<f32>, k: u32) -> f32 {
    let q = select(l0, l1, k >= 4u);
    let c = k & 3u;
    return select(select(q.x, q.y, c == 1u), select(q.z, q.w, c == 3u), c >= 2u);
}
fn sm_set_blend(l0: vec4<f32>, l1: vec4<f32>) -> SmBlend {
    var s1 = -1.0;
    var s2 = -1.0;
    var s3 = -1.0;
    var i1 = 0u;
    var i2 = 0u;
    for (var k = 0u; k < 8u; k = k + 1u) {
        let v = sm_layer_sum(l0, l1, k);
        if (v > s1) {
            s3 = s2;
            s2 = s1;
            i2 = i1;
            s1 = v;
            i1 = k;
        } else if (v > s2) {
            s3 = s2;
            s2 = v;
            i2 = k;
        } else if (v > s3) {
            s3 = v;
        }
    }
    let den = s1 + s2 - 2.0 * s3 + 0.02;
    let wa0 = (s1 - s3) / den;
    let w2 = (s2 - s3) / den;
    // REND-091: scaled by the layers' total (the weight of the materials with a set; one without adds to no layer, LOOK-016)
    let tw = min(dot(l0, vec4<f32>(1.0)) + dot(l1, vec4<f32>(1.0)), 1.0);
    let wb = tw * smoothstep(0.44, 0.54, (s2 - s3) / max(s1 - s3, 1e-30)) * w2;
    let wa = tw * wa0;
    let f1 = f32(i1);
    let f2 = f32(i2);
    return SmBlend(wa * sm_mask(f1, 0.0) + wb * sm_mask(f2, 0.0), wa * sm_mask(f1, 4.0) + wb * sm_mask(f2, 4.0), i1, i2, wa, wb);
}

// The fragment's drivers in three vec4 (the channels of `material_drivers`, in WDEF-021's order).
struct SmDrivers {
    d0: vec4<f32>,
    d1: vec4<f32>,
    d2: vec4<f32>,
};
fn sm_drivers(in: VsOut, up: vec3<f32>, tn: vec3<f32>, climate: vec2<f32>, drv: vec3<f32>, chn: vec2<f32>) -> SmDrivers {
    // SPIKE-161 (a): the entry's own tile normal (REND-080's slope, never the detail's), not a second `tile_normal(in)`.
    let n = normalize(tn);
    let h = in.height - g.extra.x;
    let word = tile_refs[in.node_index].w;
    let liquid = max(material_liquid(word, in.height, chn.x), material_lake(in.node_index, word, in.height, in.aux));
    // SPIKE-169 (throwaway): the mesh slope less the recipe-carried material term times its gain (K = 0: main's slope).
    var sc = dot(n, up);
    if (SPIKE_MRT_K != 0.0) {
        sc = sc - SPIKE_MRT_K * spike_mrt(in);
    }
    return SmDrivers(
        vec4<f32>(sc, h, liquid, climate.x),
        vec4<f32>(climate.y, drv.x, drv.y, drv.z),
        vec4<f32>(chn.x, chn.y, material_breakup(in.node_index, in.local, up), 0.0),
    );
}

// The lit ground with the function on (REND-080): the albedo multiplier `dm` becomes the detail's `mul` times the materials' albedo over the climate albedo the
// lighting carries, and the roughness the materials'. Off (the table's flag, or a view other than the lit and the albedo view) both come back unchanged, so the
// frame is bit for bit what it was.
struct MaterialLit {
    mul: vec3<f32>,
    rough: f32,
    // REND-091: the shading normal (the detail's, or M2's with the pack bound)
    normal: vec3<f32>,
    // REND-091 (S-GroundTex-6 E3): direct-light diffuse normaliser (`gs.diffuse / max(gs.gnorm, 1e-3)` on pack path; 1.0 off pack path)
    diffuse: f32,
};
fn material_lit(in: VsOut, up: vec3<f32>, tn: vec3<f32>, climate: vec2<f32>, drv: vec3<f32>, chn: vec2<f32>, gd: GroundDetail, dm: vec3<f32>, base: vec3<f32>) -> MaterialLit {
    if (!SURFACE_MATERIAL) {
        return MaterialLit(dm, gd.rough, gd.normal, 1.0);
    }
    if (mtab.flags.x == 0u || g.mode.x > 1u) {
        return MaterialLit(dm, gd.rough, gd.normal, 1.0);
    }
    // REND-094: a node the plan flagged one-material (bit 29, slot in bits 16-21) skips sm_drivers and sm_mean.
    let mword = tile_refs[in.node_index].w;
    var ms: SmMean;
    if ((mword & 0x20000000u) != 0u) {
        let slot = (mword >> 16u) & 63u;
        ms = sm_none();
        ms.acc = mtab.appearance[slot];
        ms.id0 = slot;
        ms.w0 = 1.0;
        let layer = mtab.slot_aux[slot].z;
        ms.l0 = sm_mask(layer, 0.0);
        ms.l1 = sm_mask(layer, 4.0);
    } else {
        let dv = sm_drivers(in, up, tn, climate, drv, chn);
        ms = sm_mean(dv.d0, dv.d1, dv.d2, material_rule(mword));
    }
    // SPIKE-169 (throwaway): `PLANET_SPIKE_MRT_VIEW=1` draws the term as the albedo (red where it pushes to rock, blue where to grass).
    if (SPIKE_MRT_VIEW) {
        let u = clamp(spike_mrt(in), -1.0, 1.0);
        ms.acc = vec4<f32>(0.3 + 0.5 * max(u, 0.0), 0.3, 0.3 + 0.5 * max(-u, 0.0), ms.acc.w);
    }
    // SPIKE-161 (a): the climate albedo the entry already formed for the detail's multiplier (`base`), not a second `albedo_of`.
    return MaterialLit(gd.mul * ms.acc.xyz / base, ms.acc.w, gd.normal, 1.0);
}

// The two views of the function (REND-080), drawn whether or not the lit plan turns it on: 14 the dominant material's albedo, 15 the two largest weights as
// red and green (spike/sm-spillfree: the top two in scalars; #1964 drew three).
fn material_view_colour(in: VsOut, up: vec3<f32>, tn: vec3<f32>, climate: vec2<f32>, drv: vec3<f32>, chn: vec2<f32>) -> vec3<f32> {
    if (!SURFACE_MATERIAL) {
        return vec3<f32>(0.0);
    }
    let dv = sm_drivers(in, up, tn, climate, drv, chn);
    let ms = sm_mean(dv.d0, dv.d1, dv.d2, material_rule(tile_refs[in.node_index].w));
    if (g.mode.x == 14u) {
        return select(vec3<f32>(0.0), mtab.appearance[min(ms.id0, 63u)].xyz, ms.id0 != 0xffffffffu);
    }
    return vec3<f32>(max(ms.w0, 0.0), max(ms.w1, 0.0), 0.0);
}
"#;
