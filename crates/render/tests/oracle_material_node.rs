//! Tier B: the surface material function's node reads and its shade (REND-080, TEST-226) from compute entries of the product module, on the node records and
//! words the draw uploads (`terrain::node_record_bytes`, the plan's part): the fragment's offset from the node's anchor (`material_offset`), the break-up at a
//! fragment (`material_breakup`), the liquid depth and the rule from the node's word (`material_liquid`, `material_rule`), and the weights' mean appearance,
//! the three largest weights and the dominant material (`material_shade`). Class: presentation data (ADR 0035); the CPU function is the authority.
//!
//! Declared bounds (set before the cases; CON-31: a failure is a finding, never a looser bound):
//! - the offset in cells (the anchor's fraction plus `32 R (u - u0)`): within 1e-3 cells of f64 for offsets up to 20 m (a magnitude of 640 cells, where an
//!   f32 step is 6.1e-5, about five roundings: 3e-4) and within 2e-2 cells up to 2 km (TEST-226);
//! - the break-up at a fragment up to 20 m from its node's origin: within 8e-6 of the CPU's `breakup` at the exact direction: the 2e-6 of identical inputs
//!   plus the offset's error (2 x 1e-3 cells on a plane) times the break-up's slope (0.65 x 1.5 / 1024 + 0.35 x 1.5 / 256 = 3.0e-3 a cell), plus the plane
//!   weights' share of the f32 `up` (a rounding of about 3e-8 at a slope of up to about 6 near a cube corner: a few 1e-7 over the planes);
//! - the liquid depth: bit-exact against the CPU's `liquid_depth` (REND-092: `max(max(W - h, 0), fill)` on a sea node, the fill on another); the rule word:
//!   exact; the lake term (`material_lake_depth`, REND-092: `W - h` under the water pass's predicate): bit-exact against the CPU's `lake_liquid`;
//! - the shade: the mean albedo and roughness within 1e-3 of the CPU weights' mean (nine materials, each weight within 1e-4, appearances at most 1); the
//!   three largest weights within 1e-4; the dominant material the CPU's where its two largest weights differ by more than 2e-4.

use planet_core::{PlanetFixed, TileId, Vec3};
use planet_frame::look::file::LookParams;
use planet_frame::surface_material::{build_part, lake_liquid, liquid_depth, pack_table, SurfaceMaterialTable};
use planet_frame::terrain::{TerrainDraw, TileState};
use planet_frame::{Camera, TerrainPlan};
use planet_generators::surface_material::{breakup, material_weights};
use planet_render::ground_probe::{probe_material_node, probe_material_shade, probe_material_weights, MaterialNodeCase};
use planet_render::{AdapterPolicy, GpuContext};
use planet_world_def::surface_material::{Entry, Response};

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

fn node(k: u32, origin: Vec3) -> TerrainDraw {
    let tile = TileId::new(planet_core::Face(0), 14, k, 0).unwrap();
    TerrainDraw {
        tile,
        level: tile.level(),
        origin: PlanetFixed(origin),
        camera_relative_origin: [0.0; 3],
        morph: 0.0,
        morph_start_m: 0.0,
        morph_end_m: 0.0,
        color: [0; 4],
        mesh_key: 0,
        preview: false,
        transient_only: false,
        capped: false,
        stitch: 0,
        fine: 0,
        quadrants: 0b1111,
        state: TileState::Exact,
    }
}

// spec: REND-080, REND-092, TEST-226, TEST-233
#[test]
fn the_shader_reads_the_anchor_offset_break_up_liquid_and_rule_of_its_node_record_and_word_like_the_cpu() {
    let ctx = ctx();
    let table = SurfaceMaterialTable::earth();
    let appearance = vec![[0.5f32, 0.4, 0.3, 0.8]; table.materials.len()];
    let (_, slots) = pack_table(&table, &appearance, false).unwrap();
    let mut worst = [0.0f64; 3];
    let mut small_cells = 0usize;
    for (seed, radius) in [(11u64, 1.737e6), (12, 6.371e6)] {
        let mut next = rng(seed);
        let n = 600usize;
        let mut nodes = Vec::with_capacity(n);
        let mut types = Vec::with_capacity(n);
        let mut levels = Vec::with_capacity(n);
        let mut cases = Vec::with_capacity(n);
        let mut exact = Vec::with_capacity(n);
        for k in 0..n {
            // Every sixth origin near the equator or a meridian of 0, 90, 180 or 270 degrees: an axis of |d| under 0.041 has anchor cells under 2^23 in
            // magnitude, whose bits in the f32 lanes of the record are NaN (negative) or subnormal (positive) patterns.
            let mut d = Vec3::new(next() * 2.0 - 1.0, next() * 2.0 - 1.0, next() * 2.0 - 1.0);
            if k % 6 == 5 {
                let small = (next() * 2.0 - 1.0) * 0.04;
                match (k / 6) % 3 {
                    0 => d.z = small,
                    1 => d.x = small,
                    _ => d.y = small,
                }
            }
            let d = d.normalized();
            let h0 = [-11_000.0, -40.0, 0.0, 350.0, 8_848.0][k % 5];
            if k % 6 == 5 {
                small_cells += [d.x, d.y, d.z].iter().filter(|v| (v.abs() * radius * 32.0) < 8_388_608.0).count();
            }
            let o = d * (radius + h0);
            nodes.push(node(k as u32, o));
            types.push(if k % 4 == 0 { None } else { Some(slots[k % slots.len()]) });
            levels.push(if k % 3 == 0 { Some([0.0f32, 12.5, -3.25, 410.0][k % 4]) } else { None });
            // Most fragments within 20 m of the origin; every tenth up to 2 km.
            let reach = if k % 10 == 9 { 2_000.0 } else { 20.0 };
            let l = Vec3::new((next() * 2.0 - 1.0) * reach, (next() * 2.0 - 1.0) * reach, (next() * 2.0 - 1.0) * reach);
            let l32 = [l.x as f32, l.y as f32, l.z as f32];
            let l = Vec3::new(f64::from(l32[0]), f64::from(l32[1]), f64::from(l32[2]));
            let p = o + l;
            let u = p.normalized();
            let height = (h0 + (next() * 2.0 - 1.0) * 30.0) as f32;
            // Half the fragments without a fill (dry ground or the sea alone), half with one of up to 40 m (a lake, or a lake bed under the sea).
            let fill = if k % 2 == 0 { 0.0 } else { (next() * 40.0) as f32 };
            // The lake term's inputs (REND-092): a level within 5 m of the ground (on it every seventh case) and a cover about the wet threshold.
            let lake_level = if k % 7 == 3 { height } else { height + ((next() * 2.0 - 1.0) * 5.0) as f32 };
            let cover = [0.0f32, 0.25, 0.4999, 0.5, 0.5001, 0.75, 1.0][k % 7];
            cases.push(MaterialNodeCase { l: l32, height, up: [u.x as f32, u.y as f32, u.z as f32], fill, lake: [lake_level, cover] });
            exact.push((o, u, reach));
        }
        let mut plan = planet_frame::viewer::lit_warm_plan(
            Camera::looking_at_centre(PlanetFixed(Vec3::new(0.0, 0.0, radius * 2.0)), Vec3::new(1.0, 0.0, 0.0), 1.0, 1.0, 1.0),
            (16, 16),
            16,
            planet_frame::viewer::viewer_lit_plan(&LookParams::default(), radius, 0.0, true, false).unwrap(),
        );
        plan.nodes = nodes;
        let (part, dropped) = build_part(&table, &appearance, true, radius, &types, &levels).unwrap();
        assert_eq!(dropped, 0);
        let words = part.node_words.clone();
        plan.surface_material = Some(part);
        let got = probe_material_node(&ctx, &plan as &TerrainPlan, &cases).unwrap();
        for (k, ((g, c), (o, u, reach))) in got.iter().zip(&cases).zip(&exact).enumerate() {
            let len = (o.x * o.x + o.y * o.y + o.z * o.z).sqrt();
            let d0 = [o.x / len, o.y / len, o.z / len];
            let uu = [u.x, u.y, u.z];
            for a in 0..3 {
                let q0 = d0[a] * radius * 32.0;
                let want = (q0 - q0.floor()) + (uu[a] - d0[a]) * radius * 32.0;
                let e = (f64::from(g.offset[a]) - want).abs();
                let bound = if *reach <= 20.0 { 1e-3 } else { 2e-2 };
                worst[if *reach <= 20.0 { 0 } else { 1 }] = worst[if *reach <= 20.0 { 0 } else { 1 }].max(e);
                assert!(e <= bound, "R {radius}, node {k} axis {a}: offset {} against {want} (|d| {e:e}, bound {bound:e})", g.offset[a]);
            }
            if *reach <= 20.0 {
                let want = breakup(*u, radius);
                let e = (f64::from(g.breakup) - want).abs();
                worst[2] = worst[2].max(e);
                assert!(e <= 8e-6, "R {radius}, node {k}: break-up {} against the CPU's {want} (|d| {e:e})", g.breakup);
            }
            let w = words[k];
            let want_liquid = liquid_depth(levels[k], c.height, c.fill);
            assert_eq!(
                g.liquid.to_bits(),
                want_liquid.to_bits(),
                "R {radius}, node {k}: liquid {} against {want_liquid} (word {w:08x})",
                g.liquid
            );
            assert_eq!(g.rule, w & 0xff, "R {radius}, node {k}: the rule word");
            // spec: REND-092, TEST-233 (the lake term's arithmetic under the water pass's predicate)
            let want_lake = lake_liquid(c.lake[0], c.lake[1], c.height);
            assert_eq!(
                g.lake.to_bits(),
                want_lake.to_bits(),
                "R {radius}, node {k}: lake term {} against {want_lake} ({:?}, h {})",
                g.lake,
                c.lake,
                c.height
            );
        }
    }
    assert!(small_cells >= 100, "only {small_cells} anchor cells under 2^23 were drawn");
    eprintln!("node reads ({small_cells} anchor cells with NaN or subnormal bit patterns): offset worst {:e} cells (20 m) and {:e} (2 km), break-up worst {:e}", worst[0], worst[1], worst[2]);
}

// spec: REND-080, TEST-226
#[test]
fn the_shaders_mean_appearance_top_weights_and_dominant_material_are_the_cpus() {
    let ctx = ctx();
    let table = SurfaceMaterialTable::earth();
    let appearance: Vec<[f32; 4]> =
        (0..table.materials.len()).map(|m| [0.1 * m as f32, 1.0 - 0.1 * m as f32, 0.05 * m as f32, 0.2 + 0.08 * m as f32]).collect();
    let mut next = rng(21);
    let rules: Vec<usize> = table.rules.keys().copied().collect();
    let mut cases = Vec::new();
    for k in 0..2_000 {
        let mut v = [0.0f32; 11];
        v[0] = next() as f32;
        v[1] = ((next() - 0.3) * 5_000.0) as f32;
        v[2] = if next() < 0.3 { (next() * 2.0) as f32 } else { 0.0 };
        v[3] = ((next() - 0.5) * 70.0) as f32;
        v[4] = (next() * 3_000.0) as f32;
        v[5] = (next() * 8.0) as f32;
        v[6] = next() as f32;
        v[7] = next() as f32;
        v[8] = (next() * 20.0) as f32;
        v[9] = (next() * 20.0) as f32;
        v[10] = next() as f32;
        cases.push((v, if k % 3 == 0 { None } else { Some(rules[k % rules.len()]) }));
    }
    let got = probe_material_shade(&ctx, &table, &appearance, &cases).unwrap();
    let (mut worst_mean, mut decided) = (0.0f64, 0usize);
    for (k, ((v, rule), g)) in cases.iter().zip(&got).enumerate() {
        let w = material_weights(&table, &v.map(f64::from), *rule);
        let mut mean = [0.0f64; 4];
        for (m, (_, x)) in w.iter().enumerate() {
            for (c, a) in appearance[m].iter().enumerate() {
                mean[c] += x * f64::from(*a);
            }
        }
        let got_mean = [g.albedo[0], g.albedo[1], g.albedo[2], g.rough];
        for c in 0..4 {
            let e = (f64::from(got_mean[c]) - mean[c]).abs();
            worst_mean = worst_mean.max(e);
            assert!(e <= 1e-3, "case {k}: lane {c} of the mean appearance {} against {} (|d| {e:e})", got_mean[c], mean[c]);
        }
        let mut sorted: Vec<f64> = w.iter().map(|(_, x)| *x).collect();
        sorted.sort_by(|a, b| b.total_cmp(a));
        for (t, (gt, st)) in g.top.iter().zip(&sorted).enumerate() {
            assert!((f64::from(*gt) - st).abs() <= 1e-4, "case {k}: weight {t} of the top three {gt} against {st}");
        }
        if sorted[0] - sorted[1] > 2e-4 {
            let dominant = w.iter().position(|(_, x)| *x == sorted[0]).unwrap() as u32;
            assert_eq!(g.dominant, dominant, "case {k}: the dominant slot");
            decided += 1;
        }
    }
    assert!(decided > 1_500, "only {decided} of {} cases have a clear dominant material", cases.len());
    eprintln!("shade: mean appearance worst {worst_mean:e}, {decided} dominant materials compared");
}

// spec: REND-080, TEST-226
#[test]
fn a_table_of_ramps_at_the_narrowest_width_of_the_bound_keeps_the_weights_within_1e_4() {
    // REND-080's table condition: every ramp at least 1/64 of its larger corner's magnitude wide. Two substrates of three responses each at that width, at
    // magnitudes of 0.7 (the slope) and 5,000 (a height), and an overlay; the drivers fall inside the ramps.
    let ctx = ctx();
    let inf = f64::INFINITY;
    // A rising ramp from `a` whose width is 1/64 of its larger corner: `a * 64 / 63` above a positive start, `|a| / 64` above a negative one.
    let up = |c: usize, a: f64| Response {
        channel: c,
        at: [a, if a > 0.0 { a * 64.0 / 63.0 } else { a + a.abs() / 64.0 }, inf, inf],
        breakup: 0.0,
    };
    let down = |c: usize, d: f64| Response { channel: c, at: [-inf, -inf, d - d.abs() / 64.0, d], breakup: 0.0 };
    let table = SurfaceMaterialTable {
        materials: vec![(1, "a".into()), (2, "b".into()), (3, "f".into()), (4, "o".into())],
        substrates: vec![
            Entry { material: 1, responses: vec![up(0, 0.7), up(1, 5_000.0), up(3, -20.0)] },
            Entry { material: 2, responses: vec![down(0, 0.72), down(1, 5_070.0), up(4, 900.0)] },
        ],
        overlays: vec![Entry { material: 4, responses: vec![up(6, 0.5)] }],
        fallback: 3,
        rules: Default::default(),
    };
    for e in table.substrates.iter().chain(&table.overlays) {
        for r in &e.responses {
            for w in [r.at[1] - r.at[0], r.at[3] - r.at[2]].into_iter().filter(|w| w.is_finite()) {
                let m = r.at.iter().filter(|x| x.is_finite()).fold(0.0f64, |m, x| m.max(x.abs()));
                assert!(w >= m / 64.0 * (1.0 - 1e-12), "a ramp of width {w} at magnitude {m}");
            }
        }
    }
    let mut next = rng(31);
    let mut cases = Vec::new();
    for _ in 0..3_000 {
        let mut v = [0.0f32; 11];
        v[0] = (0.69 + next() * 0.05) as f32;
        v[1] = (4_990.0 + next() * 160.0) as f32;
        v[3] = (-20.5 + next() * 1.0) as f32;
        v[4] = (880.0 + next() * 50.0) as f32;
        v[6] = (0.49 + next() * 0.03) as f32;
        v[10] = 0.5;
        cases.push((v, None));
    }
    let got = probe_material_weights(&ctx, &table, &cases).unwrap();
    let mut worst = 0.0f64;
    for (k, ((v, rule), g)) in cases.iter().zip(&got).enumerate() {
        let want = material_weights(&table, &v.map(f64::from), *rule);
        for ((id, gw), (_, ww)) in g.iter().zip(&want) {
            let d = (f64::from(*gw) - ww).abs();
            worst = worst.max(d);
            assert!(d <= 1e-4, "case {k}: material {id}: GPU {gw} against CPU {ww} (|d| {d:e}) at {v:?}");
        }
    }
    eprintln!("narrowest ramps: worst |GPU - CPU| {worst:e} against 1e-4");
}
