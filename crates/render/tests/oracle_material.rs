//! Tier B: the terrain shader's surface material function runs from compute entries of the product module (REND-080, TEST-226) against the CPU point
//! query's f64 function (GEN-221, GEN-222; `planet_generators::surface_material`): the break-up's hash bit for bit, its octave's cells bit for bit and its
//! values within a declared bound, the whole break-up from a node's anchor cell and offset, and the material weights within 1e-4. Class: presentation data
//! (ADR 0035); the CPU function is the authority (ADR 0138 point 10), and every expected value here comes from it, over the f64 of the very f32 the GPU reads.
//!
//! Declared bounds (set before the cases; CON-31: a failure is a finding, never a looser bound):
//! - the hash: bit-exact (32-bit integer arithmetic, wrapping, the same on every adapter);
//! - an octave's cell `(cu >> shift, cv >> shift)`: bit-exact (arithmetic shifts of i32);
//! - an octave's value and the whole break-up: |GPU - CPU| <= `BREAKUP_BOUND` = 2e-6. Derivation: the octave position `t = ((c - (i << s)) + f) / 2^s`
//!   holds an integer under 2^s (exact in f32) plus a fraction; the sum is rounded once to f32 at a magnitude under 1,024, an error of at most 2^-14
//!   (6.1e-5) before the exact division by 2^s >= 256, so `t` is off by at most 2.4e-7; the weight `3t^2 - 2t^3` has a slope of at most 1.5, so it is
//!   off by at most 3.6e-7 plus three roundings of values under 1 (1.8e-7); a corner value `hash / 2^32` rounds once (6e-8); the bilinear blend of
//!   corners under 1 adds four roundings (2.4e-7) and the corners' and weights' errors (at most 2 x 3.6e-7 + 6e-8): about 1.1e-6 for an octave;
//!   the two octaves' amplitudes sum to 1 and the plane weights (`max(|d_a| - 1/2, 0)^2` over their sum of at least 0.006) are exact up to a few
//!   relative roundings (2e-7 absolute after the division), so the whole break-up is within about 1.4e-6; 2e-6 is that with margin;
//! - a material weight: |GPU - CPU| <= 1e-4 absolute, and the weights sum to 1 within 1e-4 (REND-080);
//! - a table the GPU cannot hold is refused (an `Err` naming it), never drawn wrong.
//!
//! The functions are the shader's own (`planet_render::ground_probe::{probe_breakup_hash, probe_breakup_octave, probe_breakup, probe_material_weights}`).

use planet_core::Vec3;
use planet_generators::surface_material::{breakup_from_cells, breakup_hash, breakup_octave, material_weights, BREAKUP_OCTAVES};
use planet_render::ground_probe::{
    probe_breakup, probe_breakup_hash, probe_breakup_octave, probe_material_weights, BreakupCase, BreakupOctaveCase,
};
use planet_render::{AdapterPolicy, GpuContext};
use planet_world_def::surface_material::{Entry, Response, SurfaceMaterialTable, DRIVER_CHANNELS};

/// The value bound of an octave and of the whole break-up (see the derivation above).
const BREAKUP_BOUND: f64 = 2e-6;
/// The weight bound of REND-080.
const WEIGHT_BOUND: f64 = 1e-4;
/// The largest cell the break-up covers: 32 cells a metre on a body of at most 6.0e7 m (GEN-222).
const MAX_CELL: i64 = 1_920_000_000;

fn rng(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn ctx() -> GpuContext {
    GpuContext::new(AdapterPolicy::from_env()).expect("adapter")
}

fn ch(name: &str) -> usize {
    DRIVER_CHANNELS.iter().position(|c| *c == name).expect("a channel of the vector")
}

// spec: REND-080, TEST-226
#[test]
fn the_break_up_hash_of_the_shader_is_the_cpu_hash_bit_for_bit() {
    let mut next = rng(1);
    let mut cases: Vec<(i32, i32, u32, u32)> = Vec::new();
    // Random cells over the whole i32 range, the octaves' salts and every plane.
    for _ in 0..4_000 {
        let i = ((next() - 0.5) * 4.2e9) as i64 as i32;
        let j = ((next() - 0.5) * 4.2e9) as i64 as i32;
        cases.push((i, j, (next() * 3.0) as u32, (next() * 8.0) as u32));
    }
    // The edges: 0, -1, the limits of i32, the break-up's largest cells.
    for &i in &[0i32, -1, 1, i32::MAX, i32::MIN, MAX_CELL as i32, -(MAX_CELL as i32)] {
        for &j in &[0i32, -1, i32::MAX, i32::MIN] {
            for plane in 0..3 {
                for (_, salt, _, _) in BREAKUP_OCTAVES {
                    cases.push((i, j, plane, salt));
                }
            }
        }
    }
    let got = probe_breakup_hash(&ctx(), &cases);
    assert_eq!(got.len(), cases.len());
    for (k, (&(i, j, plane, salt), g)) in cases.iter().zip(&got).enumerate() {
        let want = breakup_hash(i64::from(i), i64::from(j), plane, salt);
        assert_eq!(*g, want, "case {k}: hash({i}, {j}, plane {plane}, salt {salt})");
    }
}

// spec: REND-080, TEST-226
#[test]
fn an_octave_of_the_shader_has_the_cpu_cells_bit_for_bit_and_its_value_within_the_bound() {
    let mut next = rng(2);
    let mut cases: Vec<BreakupOctaveCase> = Vec::new();
    let mut push = |cu: i64, cv: i64, fu: f32, fv: f32, plane: u32, shift: u32, salt: u32| {
        cases.push(BreakupOctaveCase { cu: cu as i32, cv: cv as i32, fu, fv, plane, shift, salt });
    };
    for _ in 0..3_000 {
        let (shift, salt, _, _) = BREAKUP_OCTAVES[(next() * BREAKUP_OCTAVES.len() as f64) as usize];
        let cu = ((next() - 0.5) * 2.0 * MAX_CELL as f64) as i64;
        let cv = ((next() - 0.5) * 2.0 * MAX_CELL as f64) as i64;
        push(cu, cv, next() as f32, next() as f32, (next() * 3.0) as u32, shift, salt);
    }
    // Negative cells, the cell edges of both octaves (t = 0 and t just under 1), and the largest cells.
    for (shift, salt, _, _) in BREAKUP_OCTAVES {
        let step = 1i64 << shift;
        for &c in &[0i64, -1, -step, -step - 1, step - 1, step, MAX_CELL, -MAX_CELL, MAX_CELL - 1] {
            for &f in &[0.0f32, 0.5, 0.999_999_9] {
                for plane in 0..3 {
                    push(c, -c, f, 1.0 - f.min(0.999_999_9), plane, shift, salt);
                }
            }
        }
    }
    let got = probe_breakup_octave(&ctx(), &cases);
    assert_eq!(got.len(), cases.len());
    let mut worst = 0.0f64;
    for (k, (c, (value, cell))) in cases.iter().zip(&got).enumerate() {
        assert_eq!(*cell, [c.cu >> c.shift, c.cv >> c.shift], "case {k}: the octave's cell of ({}, {}) at shift {}", c.cu, c.cv, c.shift);
        let want = breakup_octave(i64::from(c.cu), i64::from(c.cv), f64::from(c.fu), f64::from(c.fv), c.plane, c.shift, c.salt);
        let d = (f64::from(*value) - want).abs();
        worst = worst.max(d);
        assert!(
            d <= BREAKUP_BOUND,
            "case {k}: octave value {value} against {want} (|d| {d:e}) at {:?}",
            (c.cu, c.cv, c.fu, c.fv, c.plane, c.shift)
        );
    }
    eprintln!("an octave of the break-up: worst |GPU - CPU| {worst:e} against the bound {BREAKUP_BOUND:e}");
}

// spec: REND-080, TEST-226
#[test]
fn the_break_up_of_the_shader_from_an_anchor_and_an_offset_is_the_cpu_break_up_within_the_bound() {
    let mut next = rng(3);
    let mut cases: Vec<BreakupCase> = Vec::new();
    let mut push = |d: Vec3, cell: [i64; 3], frac: [f32; 3]| {
        cases.push(BreakupCase { d: [d.x as f32, d.y as f32, d.z as f32], cell: cell.map(|c| c as i32), frac });
    };
    // Random directions on the Earth, as an anchor cell and an offset in [0, 1).
    for _ in 0..3_000 {
        let d = Vec3::new(next() - 0.5, next() - 0.5, next() - 0.5).normalized();
        let q = [d.x * 6_371_000.0 * 32.0, d.y * 6_371_000.0 * 32.0, d.z * 6_371_000.0 * 32.0];
        push(d, q.map(|x| x.floor() as i64), [0, 1, 2].map(|a| (q[a] - q[a].floor()) as f32));
    }
    // Offsets outside [0, 1): the whole part is moved into the cell (GEN-222).
    for &f in &[-3.7f32, 5.2, -0.25, 1.0, 17.875] {
        let d = Vec3::new(0.3, -0.6, 0.74).normalized();
        push(d, [123_456_789, -987_654_321, 1_000], [f, -f, f * 0.5]);
    }
    // Directions on the planes' blend edges (|d_a| = 1/2, where a plane comes in) and on cube edges and corners, and the largest cells.
    let s3 = 1.0 / 3f64.sqrt();
    let rest = (0.75f64).sqrt();
    for d in [
        Vec3::new(0.5, rest * 0.6, rest * 0.8),
        Vec3::new(-0.5, rest * 0.8, -rest * 0.6),
        Vec3::new(rest * 0.6, 0.5, rest * 0.8),
        Vec3::new(1.0, 1.0, 0.3).normalized(),
        Vec3::new(0.0, -1.0, 1.0).normalized(),
        Vec3::new(s3, s3, s3),
        Vec3::new(-s3, s3, -s3),
    ] {
        for &cell in &[[0i64, 0, 0], [MAX_CELL, -MAX_CELL, MAX_CELL - 7], [-1, -1, -1]] {
            push(d, cell, [0.25, 0.75, 0.5]);
        }
    }
    let got = probe_breakup(&ctx(), &cases);
    assert_eq!(got.len(), cases.len());
    let mut worst = 0.0f64;
    for (k, (c, b)) in cases.iter().zip(&got).enumerate() {
        let d = Vec3::new(f64::from(c.d[0]), f64::from(c.d[1]), f64::from(c.d[2]));
        let want = breakup_from_cells(d, c.cell.map(i64::from), c.frac.map(f64::from));
        let e = (f64::from(*b) - want).abs();
        worst = worst.max(e);
        assert!(
            e <= BREAKUP_BOUND,
            "case {k}: break-up {b} against {want} (|d| {e:e}) at d {:?}, cell {:?}, offset {:?}",
            c.d,
            c.cell,
            c.frac
        );
        // GEN-222 version 2: the km octaves about their mean widen the range to [-0.4, 1.4]
        assert!((-0.4..=1.4).contains(b), "case {k}: {b} is outside [-0.4, 1.4]");
    }
    eprintln!("the whole break-up: worst |GPU - CPU| {worst:e} against the bound {BREAKUP_BOUND:e}");
}

/// A small table where nothing has to respond: substrates `a` and `b` on one channel each, the fallback `f`, overlays `o1` and `o2`.
fn hand_table() -> SurfaceMaterialTable {
    let resp = |c: usize| Response { channel: c, at: [0.0, 1.0, f64::INFINITY, f64::INFINITY], breakup: 0.0 };
    SurfaceMaterialTable {
        materials: vec![(1, "a".into()), (2, "b".into()), (3, "f".into()), (4, "o1".into()), (5, "o2".into())],
        substrates: vec![Entry { material: 1, responses: vec![resp(0)] }, Entry { material: 2, responses: vec![resp(1)] }],
        overlays: vec![Entry { material: 4, responses: vec![resp(2)] }, Entry { material: 5, responses: vec![resp(3)] }],
        fallback: 3,
        rules: Default::default(),
    }
}

/// A random driver vector over each channel's range (GEN-221's channels).
fn random_vector(next: &mut impl FnMut() -> f64) -> [f32; 11] {
    let mut v = [0.0f32; 11];
    v[ch("slope_cos")] = next() as f32;
    v[ch("height_m")] = ((next() - 0.3) * 5_000.0) as f32;
    v[ch("liquid_depth_m")] = if next() < 0.3 { (next() * 50.0) as f32 } else { 0.0 };
    v[ch("temperature_c")] = ((next() - 0.5) * 70.0) as f32;
    v[ch("precipitation_mm")] = (next() * 3_000.0) as f32;
    v[ch("soil_depth_m")] = (next() * 8.0) as f32;
    v[ch("moisture")] = next() as f32;
    v[ch("insolation")] = next() as f32;
    v[ch("fill_depth_m")] = (next() * 20.0) as f32;
    v[ch("erosion_depth_m")] = (next() * 20.0) as f32;
    v[ch("breakup")] = next() as f32;
    v
}

/// Check the GPU's weights of `table` at `cases` against the CPU's (REND-080's bound and the sum); returns the worst difference.
fn check_weights(ctx: &GpuContext, table: &SurfaceMaterialTable, cases: &[([f32; 11], Option<usize>)], what: &str) -> f64 {
    let got = probe_material_weights(ctx, table, cases).expect("a table the GPU holds");
    assert_eq!(got.len(), cases.len());
    let mut worst = 0.0f64;
    for (k, ((v, rule), g)) in cases.iter().zip(&got).enumerate() {
        let v64: [f64; 11] = v.map(f64::from);
        let want = material_weights(table, &v64, *rule);
        assert_eq!(
            g.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            want.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            "{what} {k}: the table's material order"
        );
        for ((id, gw), (_, ww)) in g.iter().zip(&want) {
            let d = (f64::from(*gw) - ww).abs();
            worst = worst.max(d);
            assert!(d <= WEIGHT_BOUND, "{what} {k}: material {id}: GPU {gw} against CPU {ww} (|d| {d:e}) at {v:?}, rule {rule:?}");
        }
        let sum: f64 = g.iter().map(|(_, w)| f64::from(*w)).sum();
        assert!((sum - 1.0).abs() <= WEIGHT_BOUND, "{what} {k}: the weights sum to {sum}");
    }
    worst
}

// spec: REND-080, TEST-226
#[test]
fn the_material_weights_of_the_shader_are_the_cpu_weights_within_the_bound_for_the_earth_preset_every_rule_and_none() {
    let ctx = ctx();
    let earth = SurfaceMaterialTable::earth();
    let mut next = rng(4);
    let mut cases: Vec<([f32; 11], Option<usize>)> = Vec::new();
    // Random vectors under no rule and under each of the preset's nine rules.
    for k in 0..2_000 {
        let rule = if k % 10 == 9 { None } else { Some(k % 10) }.filter(|r| *r < 9);
        cases.push((random_vector(&mut next), rule));
    }
    // Each response's corners exactly (the break-up at 0.5, so no shift), on a vector that is otherwise random.
    for e in earth.substrates.iter().chain(&earth.overlays) {
        for r in &e.responses {
            for &x in &r.at {
                let mut v = random_vector(&mut next);
                v[ch("breakup")] = 0.5;
                // An open end stands for a value far beyond the table's corners (an infinite input is not a driver: every channel is finite).
                v[r.channel] = if x.is_finite() { x as f32 } else { (x.signum() * 1e30) as f32 };
                cases.push((v, None));
                cases.push((v, Some(0)));
            }
        }
    }
    let worst = check_weights(&ctx, &earth, &cases, "earth case");
    eprintln!("material weights (the Earth preset, {} cases): worst |GPU - CPU| {worst:e} against the bound {WEIGHT_BOUND:e}", cases.len());
}

// spec: REND-080, TEST-226
#[test]
fn zero_sum_inputs_give_the_fallback_on_the_gpu_as_on_the_cpu() {
    let ctx = ctx();
    let table = hand_table();
    let mut zero = [0.0f32; 11];
    zero[ch("breakup")] = 0.5;
    let mut cases = vec![(zero, None)];
    // The shares around S = 1 and above it, and the overlays' attenuation.
    for (a, b, o1, o2) in
        [(0.2f32, 0.3f32, 0.0f32, 0.0f32), (0.4, 0.6, 0.0, 0.0), (0.9, 0.7, 0.0, 0.0), (0.3, 0.2, 0.5, 0.25), (1.0, 1.0, 1.0, 1.0)]
    {
        let mut v = zero;
        (v[0], v[1], v[2], v[3]) = (a, b, o1, o2);
        cases.push((v, None));
    }
    check_weights(&ctx, &table, &cases, "hand case");
    let got = probe_material_weights(&ctx, &table, &cases[..1]).unwrap();
    let fallback = got[0].iter().find(|(id, _)| *id == 3).unwrap().1;
    assert!((f64::from(fallback) - 1.0).abs() <= WEIGHT_BOUND, "the fallback takes everything where nothing responds: {:?}", got[0]);
}
