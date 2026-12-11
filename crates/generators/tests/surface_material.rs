//! Tier A: the surface material point query (GEN-221) and the break-up (GEN-222), TEST-224. The oracles are the formulas of the spec written out
//! here (the hash, the octaves, the trapezoid, the shares); the residency, order and thread checks compare bits across runs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use planet_core::cube::TangentWarp;
use planet_core::{Face, TileId, Vec3};
use planet_generators::channels::ChannelSource;
use planet_generators::height::{HeightField, Reference};
use planet_generators::ocean::OceanGrid;
use planet_generators::stamp::{ItemReader, StampStage};
use planet_generators::surface_material::{
    breakup, breakup_from_cells, breakup_hash, material_weights, surface_material_at, surface_material_hash, trapezoid, LiquidSource,
    MaterialSources, SeaLiquid, MATERIAL_SLOPE_LEVEL,
};
use planet_world_def::footprint::angle_between;
use planet_world_def::stamp::{Stamp, StampKind};
use planet_world_def::surface_material::{Entry, Response, SurfaceMaterialTable, SurfaceTypeRule, DRIVER_CHANNELS};
use planet_world_def::{BodyId, ItemSpec, WorldDefinition};

const R: f64 = 6_371_000.0;
const NI: f64 = f64::NEG_INFINITY;
const PI: f64 = f64::INFINITY;

fn ch(name: &str) -> usize {
    DRIVER_CHANNELS.iter().position(|c| *c == name).unwrap()
}

fn rng(seed: u64) -> impl FnMut() -> f64 {
    let mut s = seed;
    move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn unit(lat_deg: f64, lon_deg: f64) -> Vec3 {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    Vec3::new(libm::cos(la) * libm::cos(lo), libm::cos(la) * libm::sin(lo), libm::sin(la))
}

// ---- the break-up's oracle, written from GEN-222's Detail

fn oracle_hash(i: i64, j: i64, plane: u32, salt: u32) -> u32 {
    let mut x = (i as u32).wrapping_mul(0x8da6_b343) ^ (j as u32).wrapping_mul(0xd816_3841) ^ (16 * plane + salt).wrapping_mul(0xcb1a_b31f);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

fn oracle_breakup(d: Vec3, radius: f64) -> f64 {
    let p = [d.x * radius, d.y * radius, d.z * radius];
    let q = p.map(|x| x * 32.0);
    let c = q.map(|x| x.floor() as i64);
    let f = [q[0] - q[0].floor(), q[1] - q[1].floor(), q[2] - q[2].floor()];
    let w: Vec<f64> = [d.x, d.y, d.z]
        .iter()
        .map(|a| {
            let r = (a.abs() - 0.5).max(0.0);
            r * r
        })
        .collect();
    let sum: f64 = w.iter().sum();
    let planes = [(1, 2), (2, 0), (0, 1)];
    let mut b = 0.0;
    for (plane, (u, v)) in planes.iter().enumerate() {
        if w[plane] == 0.0 {
            continue;
        }
        let mut value = 0.0;
        for (shift, salt, amp, centred) in [(10u32, 4u32, 0.65, false), (8, 5, 0.35, false), (16, 6, 0.5, true), (14, 7, 0.3, true)] {
            let (i, j) = (c[*u].div_euclid(1 << shift), c[*v].div_euclid(1 << shift));
            let tu = ((c[*u] - i * (1 << shift)) as f64 + f[*u]) / f64::from(1u32 << shift);
            let tv = ((c[*v] - j * (1 << shift)) as f64 + f[*v]) / f64::from(1u32 << shift);
            let (su, sv) = (tu * tu * (3.0 - 2.0 * tu), tv * tv * (3.0 - 2.0 * tv));
            let val = |a: i64, bb: i64| f64::from(oracle_hash(a, bb, plane as u32, salt)) / 4_294_967_296.0;
            let lerp = |p: f64, q: f64, t: f64| p + (q - p) * t;
            let o = lerp(lerp(val(i, j), val(i + 1, j), su), lerp(val(i, j + 1), val(i + 1, j + 1), su), sv);
            value += amp * if centred { o - 0.5 } else { o };
        }
        b += w[plane] / sum * value;
    }
    b
}

// spec: GEN-222
#[test]
fn the_break_up_is_the_noise_of_the_spec_bit_for_bit_and_in_range() {
    let mut next = rng(3);
    for _ in 0..2_000 {
        let (i, j) = (((next() - 0.5) * 4e9) as i64, ((next() - 0.5) * 4e9) as i64);
        let (plane, salt) = ((next() * 3.0) as u32, (next() * 8.0) as u32);
        assert_eq!(breakup_hash(i, j, plane, salt), oracle_hash(i, j, plane, salt));
    }
    for _ in 0..5_000 {
        let d = Vec3::new(next() - 0.5, next() - 0.5, next() - 0.5).normalized();
        let b = breakup(d, R);
        assert_eq!(b.to_bits(), oracle_breakup(d, R).to_bits(), "at {d:?}");
        // version 2: the km octaves about their mean widen the range to [-0.4, 1.4] (GEN-222)
        assert!((-0.4..=1.4).contains(&b), "{b} at {d:?}");
    }
}

/// The largest step of `b` between points 1 cm apart along the great circle from `a` towards `towards`, over `metres`.
fn largest_step(a: Vec3, towards: Vec3, metres: f64) -> f64 {
    largest_step_r(a, towards, metres, R)
}

fn largest_step_r(a: Vec3, towards: Vec3, metres: f64, radius: f64) -> f64 {
    let t = (towards - a * a.dot(towards)).normalized();
    let step = 0.01 / radius;
    let n = (metres / 0.01) as usize;
    let at = |k: usize| (a * libm::cos(step * k as f64) + t * libm::sin(step * k as f64)).normalized();
    let mut prev = breakup(at(0), radius);
    let mut worst = 0.0f64;
    for k in 1..=n {
        let b = breakup(at(k), radius);
        worst = worst.max((b - prev).abs());
        prev = b;
    }
    worst
}

// spec: GEN-222
#[test]
fn the_break_up_is_continuous_across_the_plane_blend_a_face_edge_a_cube_corner_and_every_cell_edge() {
    let s = 1.0 / 3f64.sqrt();
    // A plane's weight switches on where |d_a| = 1/2: a point there, crossed in both directions.
    let blend = Vec3::new(0.5, (0.75f64).sqrt() * 0.6, (0.75f64).sqrt() * 0.8).normalized();
    let paths = [
        (blend, Vec3::new(1.0, 0.0, 0.0), "the x plane's blend"),
        (blend, Vec3::new(0.0, 1.0, 0.0), "away from the x plane"),
        (Vec3::new(1.0, 1.0, 0.3).normalized(), Vec3::new(1.0, -1.0, 0.0), "a cube face edge"),
        (Vec3::new(s, s, s), Vec3::new(1.0, -1.0, 0.5), "a cube corner"),
        (unit(20.0, 30.0), unit(20.0, 31.0), "octave and 1/32 m cell edges"),
    ];
    for (a, towards, what) in paths {
        let worst = largest_step(a, towards, 60.0);
        assert!(worst <= 2e-3, "{what}: a step of {worst} over 1 cm");
        assert!(worst > 0.0, "{what}: the noise moves");
    }
}

// spec: GEN-222
#[test]
fn the_break_up_from_a_node_anchor_plus_a_local_offset_is_the_same_bits() {
    let mut next = rng(9);
    for _ in 0..500 {
        let d = Vec3::new(next() - 0.5, next() - 0.5, next() - 0.5).normalized();
        // A node's integer anchor (CON-11) about 400 m away, and the point's offset from it in 1/32 m (exact in f64 at these sizes).
        let node = (d + Vec3::new(next() - 0.5, next() - 0.5, next() - 0.5) * 1e-4).normalized();
        let anchor = [node.x, node.y, node.z].map(|x| libm::floor(x * R * 32.0) as i64);
        let q = [d.x * R * 32.0, d.y * R * 32.0, d.z * R * 32.0];
        let local = [q[0] - anchor[0] as f64, q[1] - anchor[1] as f64, q[2] - anchor[2] as f64];
        let whole = local.map(libm::floor);
        let cells = [anchor[0] + whole[0] as i64, anchor[1] + whole[1] as i64, anchor[2] + whole[2] as i64];
        let frac = [local[0] - whole[0], local[1] - whole[1], local[2] - whole[2]];
        let want = breakup(d, R).to_bits();
        assert_eq!(breakup_from_cells(d, cells, frac).to_bits(), want, "the anchor plus the whole cells, the fraction");
        assert_eq!(breakup_from_cells(d, anchor, local).to_bits(), want, "the anchor and the raw offset: normalised inside");
    }
}

// spec: GEN-222
#[test]
fn the_break_up_bound_holds_on_a_moon_and_on_the_smallest_body_of_the_range() {
    for radius in [1_737_400.0, 10_000.0] {
        let worst = largest_step_r(Vec3::new(0.5, 0.6, 0.62).normalized(), Vec3::new(1.0, 0.0, 0.0), 60.0, radius);
        assert!(worst <= 2e-3, "radius {radius}: a step of {worst} over 1 cm");
    }
}

// ---- the weights

// spec: GEN-221
#[test]
fn the_trapezoid_rises_holds_and_falls_at_its_corners_with_open_ends_and_steps() {
    let t = [1.0, 2.0, 4.0, 8.0];
    for (x, want) in [(0.5, 0.0), (1.0, 0.0), (1.5, 0.5), (2.0, 1.0), (3.0, 1.0), (4.0, 1.0), (6.0, 0.5), (8.0, 0.0), (9.0, 0.0)] {
        assert_eq!(trapezoid(t, x), want, "at {x}");
    }
    assert_eq!(trapezoid([NI, NI, 0.0, 1.0], -1e300), 1.0, "an open low end holds to -inf");
    assert_eq!(trapezoid([0.0, 1.0, PI, PI], 1e300), 1.0, "an open high end holds to inf");
    // A step: a = b finite is 0 below, 1 at and above.
    assert_eq!((trapezoid([3.0, 3.0, PI, PI], 2.999), trapezoid([3.0, 3.0, PI, PI], 3.0)), (0.0, 1.0));
}

/// A table with substrates A (id 1) and B (id 2) each reading one channel, the fallback F (3), and overlays O1 (4), O2 (5) on two other channels.
fn hand_table() -> SurfaceMaterialTable {
    let resp = |c: usize| Response { channel: c, at: [0.0, 1.0, PI, PI], breakup: 0.0 };
    SurfaceMaterialTable {
        materials: vec![(1, "a".into()), (2, "b".into()), (3, "f".into()), (4, "o1".into()), (5, "o2".into())],
        substrates: vec![Entry { material: 1, responses: vec![resp(0)] }, Entry { material: 2, responses: vec![resp(1)] }],
        overlays: vec![Entry { material: 4, responses: vec![resp(2)] }, Entry { material: 5, responses: vec![resp(3)] }],
        fallback: 3,
        rules: Default::default(),
    }
}

/// The driver vector with the four hand channels set (the response of each is its value on [0, 1]).
fn hand(a: f64, b: f64, o1: f64, o2: f64) -> [f64; 11] {
    let mut v = [0.0; 11];
    v[0] = a;
    v[1] = b;
    v[2] = o1;
    v[3] = o2;
    v[10] = 0.5;
    v
}

fn weight(w: &[(u16, f64)], id: u16) -> f64 {
    w.iter().find(|(i, _)| *i == id).unwrap().1
}

// spec: GEN-221
#[test]
fn the_shares_and_the_overlays_are_the_formulas_of_the_spec() {
    let t = hand_table();
    // S below 1: the fallback fills; S = 1: no fallback; S above 1: normalised; S = 0: all fallback.
    for (a, b) in [(0.2, 0.3), (0.4, 0.6), (0.9, 0.7), (0.0, 0.0)] {
        let w = material_weights(&t, &hand(a, b, 0.0, 0.0), None);
        let s: f64 = a + b;
        assert!((weight(&w, 1) - a / s.max(1.0)).abs() < 1e-15);
        assert!((weight(&w, 2) - b / s.max(1.0)).abs() < 1e-15);
        assert!((weight(&w, 3) - (1.0 - s).max(0.0)).abs() < 1e-15);
    }
    // Overlays: O2 (topmost) takes its coverage, O1 what O2 leaves times its own, the substrates what both leave.
    let (c1, c2) = (0.5, 0.25);
    let w = material_weights(&t, &hand(0.3, 0.2, c1, c2), None);
    assert!((weight(&w, 5) - c2).abs() < 1e-15);
    assert!((weight(&w, 4) - c1 * (1.0 - c2)).abs() < 1e-15);
    let left = (1.0 - c1) * (1.0 - c2);
    assert!((weight(&w, 1) - left * 0.3).abs() < 1e-15 && (weight(&w, 3) - left * 0.5).abs() < 1e-15);
    let total: f64 = w.iter().map(|(_, x)| x).sum();
    assert!((total - 1.0).abs() < 1e-12);
}

// spec: GEN-221
#[test]
fn zero_sum_inputs_give_the_fallback_everything() {
    let w = material_weights(&hand_table(), &hand(0.0, 0.0, 0.0, 0.0), None);
    assert_eq!(weight(&w, 3), 1.0);
    assert!(w.iter().filter(|(i, _)| *i != 3).all(|(_, x)| *x == 0.0));
    // The Earth preset has no input where no substrate responds and no overlay covers (its grass and sand ramps meet at 250 to 350 mm and the
    // snow overlay covers where grass is too cold), so the scenario is the hand table's above.
}

// spec: GEN-221
#[test]
fn the_weights_sum_to_one_over_random_inputs_and_each_is_in_the_unit_interval() {
    let earth = SurfaceMaterialTable::earth();
    let mut next = rng(17);
    for k in 0..10_000 {
        let mut v = [0.0; 11];
        v[ch("slope_cos")] = next();
        v[ch("height_m")] = (next() - 0.3) * 50.0;
        v[ch("liquid_depth_m")] = if next() < 0.3 { next() * 3.0 } else { 0.0 };
        v[ch("temperature_c")] = (next() - 0.5) * 60.0;
        v[ch("precipitation_mm")] = next() * 2_000.0;
        v[ch("soil_depth_m")] = next() * 3.0;
        v[ch("moisture")] = next();
        v[ch("insolation")] = next();
        v[ch("fill_depth_m")] = next() * 5.0;
        v[ch("erosion_depth_m")] = next() * 5.0;
        v[ch("breakup")] = next();
        let rule = if k % 3 == 0 { Some(k % 9) } else { None };
        let w = material_weights(&earth, &v, rule);
        let total: f64 = w.iter().map(|(_, x)| x).sum();
        assert!((total - 1.0).abs() < 1e-12, "{total} at {v:?}");
        assert!(w.iter().all(|(_, x)| (0.0..=1.0).contains(x)), "{w:?}");
    }
}

// spec: GEN-221
#[test]
fn a_surface_type_biases_a_driver_and_scales_a_suitability_and_sets_no_weight() {
    let earth = SurfaceMaterialTable::earth();
    let ty = |n: &str| planet_world_def::region::surface_type_index(n).unwrap();
    // Snow at 2 C: no snow without a rule (the coverage starts under 0 C); the snow type's bias of -8 C covers it.
    let mut v = [0.0; 11];
    (v[ch("slope_cos")], v[ch("height_m")], v[ch("precipitation_mm")], v[ch("temperature_c")], v[ch("breakup")]) =
        (1.0, 100.0, 800.0, 2.0, 0.5);
    let plain = material_weights(&earth, &v, None);
    let snowy = material_weights(&earth, &v, Some(ty("snow")));
    assert_eq!(weight(&plain, 9), 0.0);
    assert_eq!(weight(&snowy, 9), 1.0, "-6 C is under snow's -4 C corner");
    // Rock on a gentle slope: rock's response at 0.78 is 0.2; the rock type scales it by 3.
    v[ch("slope_cos")] = 0.78;
    let plain = material_weights(&earth, &v, None);
    let rocky = material_weights(&earth, &v, Some(ty("rock")));
    assert!(weight(&rocky, 1) > weight(&plain, 1), "{plain:?} -> {rocky:?}");
    // A rule never sets a material: a type whose rule scales a material that does not respond leaves it at 0.
    v[ch("slope_cos")] = 1.0;
    let sandy = material_weights(&earth, &v, Some(ty("sand")));
    assert_eq!(weight(&sandy, 5), 0.0, "sand does not respond under 800 mm of rain, whatever its scale");
    let _ = SurfaceTypeRule::default();
}

// ---- the query over synthetic sources

/// Channels as smooth functions of the direction, with a deposited depth only on the northern half (absent elsewhere).
struct Synthetic;

impl ChannelSource for Synthetic {
    fn identity(&self) -> u64 {
        77
    }
    fn area_log2_cells(&self, d: Vec3) -> Result<Option<f32>, String> {
        Ok(Some((10.0 + 5.0 * d.x) as f32))
    }
    fn deposited_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        Ok((d.z > 0.0).then_some((1.5 + d.y) as f32))
    }
    fn fill_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        Ok(Some((0.2 + 0.1 * d.z).max(0.0) as f32))
    }
    fn erosion_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        Ok(Some((0.5 * d.x * d.x) as f32))
    }
}

/// A memo of the field's and the channels' reads that forgets entries at random (a cache only memoises, GEN-221).
struct Memo<'a> {
    field: &'a dyn HeightField,
    heights: Mutex<HashMap<[u64; 3], f64>>,
    tick: Mutex<u64>,
}

impl HeightField for Memo<'_> {
    fn height(&self, dir: Vec3) -> f64 {
        let key = [dir.x.to_bits(), dir.y.to_bits(), dir.z.to_bits()];
        {
            let mut t = self.tick.lock().unwrap();
            *t = t.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            if (*t >> 60) == 0 {
                self.heights.lock().unwrap().clear();
            }
        }
        if let Some(h) = self.heights.lock().unwrap().get(&key) {
            return *h;
        }
        let h = self.field.height(dir);
        self.heights.lock().unwrap().insert(key, h);
        h
    }
    fn seed(&self) -> u64 {
        self.field.seed()
    }
    fn implementation_id(&self) -> &'static str {
        self.field.implementation_id()
    }
    fn version(&self) -> u32 {
        self.field.version()
    }
    fn max_abs_height_m(&self) -> f64 {
        self.field.max_abs_height_m()
    }
    fn climate(&self, map: &dyn planet_core::cube::FaceMapping, id: TileId) -> planet_generators::climate::ClimateTexture {
        self.field.climate(map, id)
    }
}

/// The sea everywhere the mask says so: every vertex of a 64-cell mask with `x > 0` is ocean.
fn ocean() -> OceanGrid {
    let mut g = OceanGrid::zeros(64);
    for f in 0..6u8 {
        for j in 0..=64 {
            for i in 0..=64 {
                let d = planet_core::cube::face_to_direction(&TangentWarp, Face(f), f64::from(i) / 32.0 - 1.0, f64::from(j) / 32.0 - 1.0);
                if d.x > 0.0 {
                    g.set(Face(f), i, j);
                }
            }
        }
    }
    g
}

/// The test directions: random, the poles, the cube corners and face edges, and level-13 tile edges and vertices.
fn directions() -> Vec<Vec3> {
    let mut next = rng(41);
    let mut out: Vec<Vec3> = (0..1_500).map(|_| Vec3::new(next() - 0.5, next() - 0.5, next() - 0.5).normalized()).collect();
    out.extend([Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 0.0, -1.0)]);
    let s = 1.0 / 3f64.sqrt();
    for (x, y, z) in [(1.0, 1.0, 1.0), (-1.0, 1.0, 1.0), (1.0, -1.0, -1.0), (-1.0, -1.0, -1.0)] {
        out.push(Vec3::new(x * s, y * s, z * s));
    }
    for k in 0..40 {
        out.push(Vec3::new(1.0, 1.0, (f64::from(k) - 20.0) / 21.0).normalized());
    }
    // The corners and edge midpoints of level-13 tiles around a point.
    let tile = TileId::from_direction(&TangentWarp, unit(-40.0, 120.0), MATERIAL_SLOPE_LEVEL);
    for (i, j) in [(0u32, 0u32), (32, 0), (0, 32), (32, 32), (16, 0), (0, 16), (32, 16), (16, 32), (1, 31)] {
        out.push(tile.sample_direction(&TangentWarp, 32, i, j));
    }
    out
}

fn region_spec(id: u128, layer: &str, surface: f64, mode: f64, corners: &[(f64, f64)]) -> ItemSpec {
    let dirs: Vec<Vec3> = corners.iter().map(|(la, lo)| unit(*la, *lo)).collect();
    let far = dirs.iter().map(|d| angle_between(dirs[0], *d) * R).fold(0.0f64, f64::max);
    // A fixed reach over every test polygon, so moving a point does not move the item record's reach.
    assert!(far < 9_000.0);
    ItemSpec { id, layer: layer.into(), priority: 0, dir: dirs[0], content_hash: 0, reach_m: 10_000.0, max_delta_m: 0.0, stamp: None }
        .with_stamp(Stamp::new(StampKind::Region, [surface, mode, 0.0]).with_points(&dirs))
}

fn square() -> Vec<(f64, f64)> {
    vec![(19.98, 29.98), (19.98, 30.02), (20.02, 30.02), (20.02, 29.98)]
}

fn world(items: &[ItemSpec]) -> WorldDefinition {
    let mut d = WorldDefinition::single_planet(R, 1);
    for i in items {
        d.put_item_spec(BodyId::PLANET, i.clone()).unwrap();
    }
    d
}

fn bits(a: &planet_generators::surface_material::MaterialAnswer) -> Vec<u64> {
    let mut v: Vec<u64> = a.weights.iter().flat_map(|(i, w)| [u64::from(*i), w.to_bits()]).collect();
    v.extend(a.drivers.iter().map(|x| x.to_bits()));
    v.extend([u64::from(a.dominant), a.identity, a.surface_type.map_or(99, |t| t as u64)]);
    v
}

// spec: GEN-221
#[test]
fn the_query_gives_the_same_bits_on_any_thread_count_in_any_order_and_under_a_cache_that_forgets() {
    let def = world(&[region_spec(3, "regions", 3.0, 0.0, &square())]);
    let field = Reference(5);
    let grid = ocean();
    let sea = SeaLiquid { ocean: &grid, ocean_identity: 1, level_m: 0.0 };
    let dirs = directions();
    let plain = MaterialSources { field: &field, channels: Some(&Synthetic), liquid: &sea };
    let run = |sources: &MaterialSources<'_>, threads: usize, order: &[usize]| -> Vec<Vec<u64>> {
        let answers = planet_core::par::map(&threads, order.len(), &|k| {
            bits(&surface_material_at(&def, BodyId::PLANET, sources, dirs[order[k]]).unwrap())
        });
        let mut out = vec![Vec::new(); dirs.len()];
        for (k, a) in order.iter().zip(answers) {
            out[*k] = a;
        }
        out
    };
    let forward: Vec<usize> = (0..dirs.len()).collect();
    let backward: Vec<usize> = forward.iter().rev().copied().collect();
    let start = std::time::Instant::now();
    let one = run(&plain, 1, &forward);
    let per = start.elapsed().as_secs_f64() / dirs.len() as f64;
    eprintln!(
        "the point query: {:.1} us a direction on one thread ({} directions, Reference field, BUDG-003 reported)",
        per * 1e6,
        dirs.len()
    );
    assert_eq!(run(&plain, 8, &forward), one, "8 threads");
    assert_eq!(run(&plain, 3, &backward), one, "another order");
    let memo = Memo { field: &field, heights: Mutex::new(HashMap::new()), tick: Mutex::new(7) };
    let cached = MaterialSources { field: &memo, channels: Some(&Synthetic), liquid: &sea };
    assert_eq!(run(&cached, 4, &forward), one, "a cache that forgets at random");
    // The answers are real: the sum is 1, the region's type applies inside it and nowhere else.
    for (k, d) in dirs.iter().enumerate() {
        let a = surface_material_at(&def, BodyId::PLANET, &plain, *d).unwrap();
        let total: f64 = a.weights.iter().map(|(_, w)| w).sum();
        assert!((total - 1.0).abs() < 1e-12, "{k}: {total}");
        assert_eq!(a.surface_type, None, "{k}: no test direction is inside the square");
    }
    let inside = surface_material_at(&def, BodyId::PLANET, &plain, unit(20.0, 30.0)).unwrap();
    assert_eq!(inside.surface_type, Some(3));
}

// spec: GEN-221, WDEF-012
#[test]
fn the_rule_comes_from_the_region_last_in_application_order_and_an_edge_point_is_inside() {
    let field = Reference(5);
    let grid = OceanGrid::zeros(64);
    let sea = SeaLiquid { ocean: &grid, ocean_identity: 1, level_m: 0.0 };
    let sources = MaterialSources { field: &field, channels: None, liquid: &sea };
    // A mode-0 grass label on `regions` and a mode-2 sand clip filed in `stamps`: `stamps` stacks above `regions`? `regions` is no stack name, so it
    // sorts after the stack's names: the label is last in either order of putting.
    let label = region_spec(1, "regions", 2.0, 0.0, &square());
    let clip = region_spec(2, "stamps", 1.0, 2.0, &square());
    let at = |items: &[ItemSpec], d: Vec3| surface_material_at(&world(items), BodyId::PLANET, &sources, d).unwrap().surface_type;
    let centre = unit(20.0, 30.0);
    assert_eq!(at(&[label.clone(), clip.clone()], centre), Some(2));
    assert_eq!(at(&[clip.clone(), label.clone()], centre), Some(2), "the order of putting does not matter");
    // Two labels on one layer: the higher priority is applied later and wins.
    let mut later = region_spec(4, "regions", 7.0, 0.0, &square());
    later.priority = 1;
    assert_eq!(at(&[later.clone(), label.clone()], centre), Some(7));
    // A point on the polygon (a vertex: WDEF-012's inside test counts the outline as inside) takes the rule.
    assert_eq!(at(std::slice::from_ref(&label), unit(19.98, 29.98)), Some(2));
    assert_eq!(at(&[label], unit(20.1, 30.0)), None, "outside");
}

// spec: GEN-221
#[test]
fn an_edit_and_its_revert_give_the_fresh_answers() {
    let field = Reference(5);
    let grid = ocean();
    let sea = SeaLiquid { ocean: &grid, ocean_identity: 1, level_m: 0.0 };
    let sources = MaterialSources { field: &field, channels: Some(&Synthetic), liquid: &sea };
    let fresh = world(&[region_spec(3, "regions", 3.0, 0.0, &square())]);
    let mut def = fresh.clone();
    let points = [unit(20.0, 30.0), unit(19.99, 30.01), unit(-30.0, 100.0)];
    let answers = |d: &WorldDefinition| -> Vec<Vec<u64>> {
        points.iter().map(|p| bits(&surface_material_at(d, BodyId::PLANET, &sources, *p).unwrap())).collect()
    };
    let before = answers(&fresh);
    def.put_item_spec(BodyId::PLANET, region_spec(3, "regions", 6.0, 0.0, &square())).unwrap();
    let mut t = SurfaceMaterialTable::earth();
    t.substrates[0].responses[0].at[2] = 0.5;
    def.set_surface_material(BodyId::PLANET, t).unwrap();
    assert_ne!(answers(&def), before, "the edit moves the answers");
    assert_ne!(surface_material_hash(&def, BodyId::PLANET), surface_material_hash(&fresh, BodyId::PLANET));
    def.put_item_spec(BodyId::PLANET, region_spec(3, "regions", 3.0, 0.0, &square())).unwrap();
    def.set_surface_material(BodyId::PLANET, SurfaceMaterialTable::earth()).unwrap();
    assert_eq!(answers(&def), before, "after the revert, the fresh answers");
}

// spec: GEN-221
#[test]
fn the_sea_is_seabed_where_the_mask_holds_it_and_dry_ground_below_the_sea_level_elsewhere_is_not() {
    let grid = ocean();
    let sea = SeaLiquid { ocean: &grid, ocean_identity: 1, level_m: 0.0 };
    // A field 30 m below the datum everywhere: under the sea where the mask is ocean (x > 0), dry ground elsewhere.
    struct Low;
    impl HeightField for Low {
        fn height(&self, _: Vec3) -> f64 {
            -30.0
        }
        fn seed(&self) -> u64 {
            0
        }
        fn implementation_id(&self) -> &'static str {
            "low"
        }
        fn version(&self) -> u32 {
            1
        }
        fn max_abs_height_m(&self) -> f64 {
            30.0
        }
    }
    let sources = MaterialSources { field: &Low, channels: None, liquid: &sea };
    let def = WorldDefinition::single_planet(R, 1);
    let wet = surface_material_at(&def, BodyId::PLANET, &sources, unit(10.0, 0.0)).unwrap();
    let dry = surface_material_at(&def, BodyId::PLANET, &sources, unit(10.0, 180.0)).unwrap();
    assert_eq!(wet.drivers[ch("liquid_depth_m")], 30.0);
    assert_eq!(wet.dominant, 7, "seabed under 30 m of sea: {wet:?}");
    assert_eq!(dry.drivers[ch("liquid_depth_m")], 0.0);
    assert_eq!(weight(&dry.weights, 7), 0.0, "no seabed on dry ground below the sea level");
    assert_eq!(sea.depth_m(unit(10.0, 0.0), 5.0).unwrap(), 0.0, "land above the level reads no depth");
}

// spec: GEN-221
#[test]
fn the_query_refuses_a_body_beyond_the_break_up_range_and_a_bad_direction() {
    let grid = OceanGrid::zeros(64);
    let sea = SeaLiquid { ocean: &grid, ocean_identity: 1, level_m: 0.0 };
    let field = Reference(5);
    let sources = MaterialSources { field: &field, channels: None, liquid: &sea };
    let big = WorldDefinition::single_planet(7.0e7, 1);
    let e = surface_material_at(&big, BodyId::PLANET, &sources, unit(0.0, 0.0)).unwrap_err();
    assert!(e.contains("break-up's range"), "{e}");
    let def = WorldDefinition::single_planet(R, 1);
    assert!(surface_material_at(&def, BodyId::PLANET, &sources, Vec3::new(0.0, 0.0, 0.0)).is_err());
    assert!(surface_material_at(&def, BodyId::PLANET, &sources, Vec3::new(f64::NAN, 0.0, 1.0)).is_err());
    // A huge and a tiny length normalise to the unit direction (no panic, no point inside the sphere).
    let unit_x = surface_material_at(&def, BodyId::PLANET, &sources, Vec3::new(1.0, 0.0, 0.0)).unwrap();
    for d in [Vec3::new(1e200, 0.0, 0.0), Vec3::new(1e-162, 0.0, 0.0)] {
        assert_eq!(surface_material_at(&def, BodyId::PLANET, &sources, d).unwrap(), unit_x, "{d:?}");
    }
}

// spec: GEN-221
#[test]
fn the_slope_and_the_climate_are_continuous_across_a_level_13_tile_edge_a_face_edge_and_next_to_a_cube_corner() {
    use planet_generators::surface_material::driver_vector;
    let field = Reference(5);
    let grid = OceanGrid::zeros(64);
    let sea = SeaLiquid { ocean: &grid, ocean_identity: 1, level_m: 0.0 };
    let sources = MaterialSources { field: &field, channels: None, liquid: &sea };
    let v = |d: Vec3| driver_vector(&sources, R, 0.0, d).unwrap();
    let tile = TileId::from_direction(&TangentWarp, unit(-40.0, 120.0), MATERIAL_SLOPE_LEVEL);
    let s = 1.0 / 3f64.sqrt();
    // Points on a level-13 tile edge inside a face, on a cube face edge, and near a cube corner, with the direction across the edge.
    let cases = [
        (tile.sample_direction(&TangentWarp, 32, 0, 13), tile.sample_direction(&TangentWarp, 32, 1, 13), "a tile edge inside a face"),
        (Vec3::new(1.0, 1.0, 0.2).normalized(), Vec3::new(1.0, -1.0, 0.0), "a cube face edge"),
        (Vec3::new(s, s, s * (1.0 - 1e-6)).normalized(), Vec3::new(1.0, -1.0, 0.0), "next to a cube corner"),
    ];
    for (edge, towards, what) in cases {
        let t = (towards - edge * edge.dot(towards)).normalized();
        let at = |a: f64| (edge * libm::cos(a) + t * libm::sin(a)).normalized();
        let (left, right) = (at(-1e-10), at(1e-10));
        let tl = TileId::from_direction(&TangentWarp, left, MATERIAL_SLOPE_LEVEL);
        let tr = TileId::from_direction(&TangentWarp, right, MATERIAL_SLOPE_LEVEL);
        assert_ne!(tl, tr, "{what}: the two sides read different tiles");
        // The step across the edge against the step over the same 1.3 mm inside one tile (on the right side): continuous, not a jump.
        let (a, b) = (v(left), v(right));
        let (c, e) = (v(at(2e-10)), v(at(4e-10)));
        for (k, name) in [(0usize, "slope_cos"), (3, "temperature_c"), (4, "precipitation_mm")] {
            let across = (a[k] - b[k]).abs();
            let inside = (c[k] - e[k]).abs();
            assert!(across <= 10.0 * inside + 1e-9, "{what}, {name}: {across} across the edge against {inside} inside a tile");
        }
    }
}

// spec: WDEF-022, WDEF-012
#[test]
fn the_heights_over_a_label_are_the_same_bits_when_a_point_other_than_its_anchor_moves() {
    let hill = ItemSpec {
        id: 1,
        layer: "regions".into(),
        priority: 0,
        dir: unit(20.0, 30.0),
        content_hash: 0,
        reach_m: 6_000.0,
        max_delta_m: 50.0,
        stamp: None,
    }
    .with_stamp(Stamp::new(StampKind::Hill, [50.0, 0.0, 0.0]));
    let mut moved = square();
    moved[2].1 = 30.03;
    let a = Arc::new(world(&[hill.clone(), region_spec(2, "regions", 2.0, 0.0, &square())]));
    let b = Arc::new(world(&[hill, region_spec(2, "regions", 2.0, 0.0, &moved)]));
    assert_eq!((a.hash(), a.base_hash()), (b.hash(), b.base_hash()), "the label's points are no height key");
    let stage = |d: &Arc<WorldDefinition>| {
        StampStage::new(Arc::new(Reference(1)), Arc::clone(d) as Arc<dyn ItemReader>, BodyId::PLANET, "regions", 0, 3).unwrap()
    };
    let (sa, sb) = (stage(&a), stage(&b));
    for i in -10..=10 {
        for j in -10..=10 {
            let d = unit(20.0 + 0.004 * f64::from(i), 30.0 + 0.004 * f64::from(j));
            assert_eq!(sa.height(d).to_bits(), sb.height(d).to_bits(), "at {i}, {j}");
        }
    }
}

// spec: WDEF-022
#[test]
fn the_material_hash_is_the_documented_encoding_of_the_readers_versions_and_the_definition_s_words() {
    use planet_core::hash::hash_u64s;
    let def = world(&[region_spec(3, "regions", 3.0, 0.0, &square())]);
    // The encoding of WDEF-022 written out: the function's version 1, the implementation id's word, the break-up's version 2 (GEN-222 v2), then the words.
    let id_word = hash_u64s(3, &"surface-material-v1".bytes().map(u64::from).collect::<Vec<_>>());
    let encode = |versions: [u64; 3], words: &[u64]| {
        let mut v = versions.to_vec();
        v.extend_from_slice(words);
        hash_u64s(0x0073_6d68, &v)
    };
    let words = def.surface_material_words(BodyId::PLANET);
    let want = encode([1, id_word, 2], &words);
    assert_eq!(surface_material_hash(&def, BodyId::PLANET), want);
    // Each reader version word is in it: another value of any one gives another hash.
    for k in 0..3 {
        let mut versions = [1, id_word, 2];
        versions[k] = versions[k].wrapping_add(1);
        assert_ne!(encode(versions, &words), want, "version word {k}");
    }
}
