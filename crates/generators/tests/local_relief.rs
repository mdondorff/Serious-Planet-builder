// spec: TEST-240
//! Tier A, GEN-230 to GEN-233 and the additions to GEN-109, GEN-187 and GEN-205 (S-Erosion-10 E1): the local relief stage on a synthetic bake and
//! layer. A world without recipes is today's field; with recipes the split, the keys (including `LOCAL_RELIEF_VERSION`), the cube edges and cross-fade
//! RMS, the point drivers' 1e-9 analytic identity, residency, the shares, the slope limit, the plan, the packs, the centres (GEN-187) and the wet test
//! are asserted. A synthetic layer on small tiles; no store, no planet bake, no golden image.

use std::sync::{Arc, OnceLock};

use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::hash::{hash_u64s, SplitMix64};
use planet_core::{smoothstep, Face, Vec3};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::erosion::{ErosionField, ErosionGenerator};
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::global::{bake, GlobalGrid, GridSource, LatticeSource, ReadError};
use planet_generators::height::HeightField;
use planet_generators::height_fields::{build_field_erosion, ErosionSwitch, HeightFieldKind};
use planet_generators::lake_water::{LakeCell, LakeMaskSource};
use planet_generators::local_relief::plan::ReliefPlan;
use planet_generators::local_relief::stamps::{self, Exemplar, StampPack};
use planet_generators::local_relief::LocalRelief;
use planet_generators::water_halo::WaterHalo;
use planet_world_def::relief::{Method, ReliefTable};
use planet_world_def::surface_material::SurfaceMaterialTable;
use planet_world_def::{BodyId, GenContext, WorldDefinition};

const R: f64 = 6_371_000.0;
const SEED: u64 = 7;
const KEY: [u8; 16] = [9; 16];
const LAYER_CELLS: usize = 256;
const TILE: usize = 64;

const NOISE_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_noise.toml");
const STAMPS_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_stamps.toml");

// ----- the synthetic bake and layer (copied from runtime_layer.rs) -----

fn grid() -> &'static GlobalGrid {
    static GRID: OnceLock<GlobalGrid> = OnceLock::new();
    GRID.get_or_init(|| {
        let def = WorldDefinition::single_planet(R, SEED);
        let seed = GenContext::new(&def).body_seed(BodyId::PLANET).unwrap();
        bake(seed, &TangentWarp, 256, 4).unwrap()
    })
}

fn plain<'a>(src: &'a dyn LatticeSource) -> ErosionField<'a> {
    let def = WorldDefinition::single_planet(R, SEED);
    ErosionGenerator.field_c1(&GenContext::new(&def), BodyId::PLANET, src, KEY).unwrap()
}

fn random_dir(rng: &mut SplitMix64) -> Vec3 {
    Vec3::new(rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0).normalized()
}

fn offset(c: Vec3, theta: f64, phi: f64) -> Vec3 {
    let a = if c.x.abs() < 0.9 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
    let e1 = c.cross(a).normalized();
    let e2 = c.cross(e1);
    (c * libm::cos(theta) + (e1 * libm::cos(phi) + e2 * libm::sin(phi)) * libm::sin(theta)).normalized()
}

fn layer_grid() -> TileGrid {
    TileGrid { cells: LAYER_CELLS, tile: TILE, halo: 8, radius_m: R }
}

fn zero_stats() -> TileStats {
    TileStats {
        land_cells: 0,
        thermal_passes: 0,
        thermal_moving_at_cap: 0,
        eroded_m3: 0.0,
        deposited_m3: 0.0,
        exported_m3: 0.0,
        clamped_cells: 0,
    }
}

/// A smooth layer: a function of the cell's direction, so it is continuous across the cube's edges.
fn smooth_value(face: u8, i: usize, j: usize) -> f64 {
    let d = layer_grid().direction(Face(face), i as i64, j as i64);
    80.0 * libm::sin(5.0 * d.x + 1.0) * libm::cos(4.0 * d.y) + 60.0 * libm::sin(3.0 * d.z + 0.5)
}

/// A layer held in memory, built tile by tile on demand.
struct MemoryLayer {
    grid: TileGrid,
    range: (f64, f64),
    held: std::sync::Mutex<std::collections::HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl MemoryLayer {
    fn new() -> MemoryLayer {
        static RANGE: OnceLock<(f64, f64)> = OnceLock::new();
        let range = *RANGE.get_or_init(|| {
            let (mut lo, mut hi) = (0.0f64, 0.0f64);
            for f in 0..6u8 {
                for j in 0..LAYER_CELLS {
                    for i in 0..LAYER_CELLS {
                        let v = f64::from(smooth_value(f, i, j) as f32);
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                }
            }
            (lo, hi)
        });
        MemoryLayer { grid: layer_grid(), range, held: Default::default() }
    }
}

impl LayerSource for MemoryLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if let Some(t) = self.held.lock().unwrap().get(&(face.0, ti, tj)) {
            return Ok(Some(t.clone()));
        }
        let core: Vec<f32> =
            (0..TILE * TILE).map(|k| smooth_value(face.0, ti as usize * TILE + k % TILE, tj as usize * TILE + k / TILE) as f32).collect();
        let result = TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: zero_stats(),
        };
        let tile = Arc::new(LayerTile::new(Arc::new(result.with_fill_added()), TILE)?);
        self.held.lock().unwrap().insert((face.0, ti, tj), tile.clone());
        Ok(Some(tile))
    }
    fn global_range(&self) -> (f64, f64) {
        self.range
    }
    fn id(&self) -> u64 {
        77
    }
}

fn smooth_layer() -> Arc<ErosionLayer> {
    Arc::new(ErosionLayer::new(Arc::new(MemoryLayer::new())).unwrap())
}

/// The direction at fractional cell coordinates `(x, y)` of `face` (a cell's centre at its integer coordinates).
fn at_cell(face: u8, x: f64, y: f64) -> Vec3 {
    face_to_direction(&TangentWarp, Face(face), 2.0 * (x + 0.5) / LAYER_CELLS as f64 - 1.0, 2.0 * (y + 0.5) / LAYER_CELLS as f64 - 1.0)
}

/// A lake of a square of the layer's cells on one face, at the sea's level.
struct SquareLake {
    face: Face,
    i0: i64,
    j0: i64,
    i1: i64,
    j1: i64,
    level: f64,
}

impl LakeMaskSource for SquareLake {
    fn cells(&self) -> usize {
        LAYER_CELLS
    }
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        let inside = face == self.face && (self.i0..=self.i1).contains(&i) && (self.j0..=self.j1).contains(&j);
        Ok(inside.then_some(LakeCell { face, index: 0, level_m: self.level }))
    }
    fn identity(&self) -> u64 {
        hash_u64s(0x5141_4c4b, &[u64::from(self.face.0), self.i0 as u64, self.j0 as u64, self.i1 as u64, self.j1 as u64])
    }
}

// ----- tables, packs, fields -----

fn parse(text: &str) -> ReliefTable {
    planet_world_def::toml_io::parse_definition(text).expect("a fixture parses").relief(BodyId(0)).expect("a relief table").clone()
}

fn noise_table() -> ReliefTable {
    parse(NOISE_TOML)
}

fn stamps_table() -> ReliefTable {
    parse(STAMPS_TOML)
}

/// A small synthetic pack: family `rock`, three 64 x 64 exemplars of a hashed pattern holding both signs.
fn small_pack(changed_texel: Option<f32>) -> Arc<StampPack> {
    let exemplars: Vec<Exemplar> = (0..3u64)
        .map(|e| {
            let mut h: Vec<f32> =
                (0..64u64 * 64).map(|k| ((hash_u64s(99, &[e, k]) >> 11) as f64 / (1u64 << 53) as f64 - 0.5) as f32 * 4.0).collect();
            if let (0, Some(v)) = (e, changed_texel) {
                h[5] = v;
            }
            Exemplar { n: 64, h }
        })
        .collect();
    Arc::new(StampPack::new(vec![("rock".into(), 2.0, exemplars)]).unwrap())
}

/// The sea level: the median base elevation, so the synthetic bake has land and sea.
fn sea() -> f64 {
    static SEA: OnceLock<f64> = OnceLock::new();
    *SEA.get_or_init(|| {
        let src = GridSource(grid());
        let f = plain(&src);
        let mut rng = SplitMix64(5);
        let mut e: Vec<f64> = (0..1001).map(|_| f.base_elevation(random_dir(&mut rng))).collect();
        e.sort_by(|a, b| a.partial_cmp(b).unwrap());
        e[500]
    })
}

fn layered<'a>(src: &'a dyn LatticeSource, layer: &Arc<ErosionLayer>) -> ErosionField<'a> {
    plain(src).with_layer(layer.clone(), sea()).unwrap()
}

fn with_table<'a>(
    src: &'a dyn LatticeSource,
    layer: &Arc<ErosionLayer>,
    table: &ReliefTable,
    packs: &[Arc<StampPack>],
) -> ErosionField<'a> {
    layered(src, layer).with_relief_table(table, packs).unwrap()
}

fn dirs(seed: u64, n: usize) -> Vec<Vec3> {
    let mut rng = SplitMix64(seed);
    (0..n).map(|_| random_dir(&mut rng)).collect()
}

fn bits(v: &[f64]) -> Vec<u64> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// `n` directions on every edge of the cube (the edge's centre direction is `(+-1, +-1, t)` and its permutations) with the unit tangent perpendicular
/// to the edge.
fn edge_points(n: usize) -> Vec<(Vec3, Vec3)> {
    let mut out = Vec::new();
    for axis in 0..3 {
        for (sa, sb) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            for k in 0..n {
                let t = -0.97 + 1.94 * k as f64 / (n - 1) as f64;
                let mut v = [0.0; 3];
                let others: Vec<usize> = (0..3).filter(|&a| a != axis).collect();
                v[axis] = t;
                v[others[0]] = sa;
                v[others[1]] = sb;
                let mut e = [0.0; 3];
                e[axis] = 1.0;
                let c = Vec3::new(v[0], v[1], v[2]).normalized();
                let u = c.cross(Vec3::new(e[0], e[1], e[2])).normalized();
                out.push((c, u));
            }
        }
    }
    out
}

// ----- tests -----

// spec: GEN-230, TEST-240
#[test]
fn a_world_without_recipes_is_todays_field() {
    let g = grid();
    let src = GridSource(g);
    let layer = smooth_layer();
    let halo = Arc::new(WaterHalo::new(None));
    let direct = layered(&src, &layer).with_water_halo(halo.clone()).unwrap();
    let def = WorldDefinition::single_planet(R, SEED);
    let switch =
        ErosionSwitch { relief: None, layer: layer.clone(), sea_level_m: sea(), channels: None, halo: halo.clone(), plain_read: false };
    let built = build_field_erosion(HeightFieldKind::ErodedC1, &GenContext::new(&def), BodyId::PLANET, &src, KEY, &switch).unwrap();
    assert!(!direct.local_relief_on());
    assert_eq!(direct.inputs_hash(), built.inputs_hash(), "a definition without a relief table keys as the layered field");
    assert_eq!(direct.implementation_id(), built.implementation_id());
    assert!(!built.implementation_id().ends_with("+localrelief"), "{}", built.implementation_id());
    let plain_layered = layered(&src, &layer);
    assert_eq!(plain_layered.implementation_id(), direct.implementation_id());

    let mut points = dirs(1, 2000);
    for f in 0..6u8 {
        for k in 0..40usize {
            points.push(at_cell(f, (k * 37 % LAYER_CELLS) as f64, (k * 91 % LAYER_CELLS) as f64));
        }
    }
    for (c, u) in edge_points(8) {
        points.push((c + u * 1e-8).normalized());
        points.push((c + u * -1e-8).normalized());
    }
    // a batch is bit for bit the heights one by one (GEN-020) and reads each lattice cell once: the one-by-one read is slow on a cold field
    let (hd, hb) = (direct.heights(&points), built.heights(&points));
    assert_eq!(bits(&hd), bits(&hb));
    for (k, &d) in points.iter().enumerate().step_by(23) {
        assert_eq!(direct.height(d).to_bits(), hd[k].to_bits(), "point {k}");
        assert_eq!(built.height(d).to_bits(), hb[k].to_bits(), "point {k}");
    }

    // the same world with a recipe table in its definition reads the table: the keys and heights of the field made directly
    let mut def2 = WorldDefinition::single_planet(R, SEED);
    def2.set_relief(BodyId(0), noise_table());
    let via_def = build_field_erosion(HeightFieldKind::ErodedC1, &GenContext::new(&def2), BodyId::PLANET, &src, KEY, &switch).unwrap();
    let via_table = layered(&src, &layer).with_water_halo(halo).unwrap().with_relief_table(&noise_table(), &[]).unwrap();
    assert_eq!(via_def.inputs_hash(), via_table.inputs_hash());
    assert!(via_def.implementation_id().ends_with("+localrelief"));
    assert_eq!(bits(&via_def.heights(&points[..800])), bits(&via_table.heights(&points[..800])));
}

// spec: GEN-230, TEST-240
#[test]
fn the_land_split_is_a_smoothstep_of_the_surface_over_the_sea() {
    let src = GridSource(grid());
    let layer = smooth_layer();
    let field = with_table(&src, &layer, &noise_table(), &[]);
    let sea = sea();
    let (mut under, mut mid, mut over) = (0, 0, 0);
    let points = dirs(2, 20_000);
    let heights = field.heights(&points);
    for (k, &d) in points.iter().enumerate() {
        let s = field.relief_sample_at(d);
        assert!(s.h.is_finite(), "point {k}");
        let want = smoothstep(sea, sea + 2.5, s.bl);
        assert_eq!(s.f.to_bits(), want.to_bits(), "point {k}: f {} against smoothstep {} at B+L {}", s.f, want, s.bl);
        assert_eq!(heights[k].to_bits(), s.h.to_bits(), "point {k}: the field's height is the sample's h");
        if k % 40 == 0 {
            assert_eq!(field.height(d).to_bits(), s.h.to_bits(), "point {k}: height() is the sample's h");
        }
        if s.bl <= sea {
            under += 1;
            assert_eq!(s.f, 0.0, "point {k}");
            assert_eq!(s.h.to_bits(), s.h_pre.to_bits(), "point {k}: under the sea the height is h_pre");
        } else if s.bl >= sea + 2.5 {
            over += 1;
            assert_eq!(s.f, 1.0, "point {k}");
        } else {
            mid += 1;
        }
    }
    println!("split: {under} under the sea, {mid} in the 2.5 m band, {over} over it");
    assert!(under > 1000 && over > 1000, "the bake has land and sea");
}

// spec: GEN-109, TEST-240
#[test]
fn under_the_sea_the_crease_share_is_todays() {
    let src = GridSource(grid());
    let layer = smooth_layer();
    let with = with_table(&src, &layer, &noise_table(), &[]);
    let without = layered(&src, &layer);
    let sea = sea();
    let (mut under, mut inside) = (0, 0);
    let points = dirs(3, 20_000);
    let today = without.heights(&points);
    for (k, &d) in points.iter().enumerate() {
        let s = with.relief_sample_at(d);
        if s.bl <= sea {
            under += 1;
            assert_eq!(
                s.h_pre.to_bits(),
                today[k].to_bits(),
                "point {k}: h_pre {} against the field without recipes {}",
                s.h_pre,
                today[k]
            );
        } else if s.f < 1.0 {
            // inside the split the crease detail is scaled by 1 - f: the ground differs from today's by at most the detail
            inside += 1;
            assert!(s.h_pre.is_finite());
        }
    }
    println!("crease share: {under} points under the sea compared, {inside} in the split band");
    assert!(under > 1000);
}

// spec: GEN-230, GEN-232, GEN-233, TEST-240
#[test]
fn the_keys_follow_the_table_the_order_and_the_pack() {
    let src = GridSource(grid());
    let layer = smooth_layer();
    let key = |t: &ReliefTable, packs: &[Arc<StampPack>]| with_table(&src, &layer, t, packs).inputs_hash();
    let base = noise_table();
    let k0 = key(&base, &[]);
    assert_eq!(k0, key(&base, &[]), "the key is a function of the table");
    let plain_layered = layered(&src, &layer);
    assert_ne!(k0, plain_layered.inputs_hash(), "a table moves the layered field's key");
    let with = with_table(&src, &layer, &base, &[]);
    assert!(with.implementation_id().ends_with("+localrelief"), "{}", with.implementation_id());
    assert_ne!(with.implementation_id(), plain_layered.implementation_id());

    // one recipe value
    let mut amp = base.clone();
    amp.recipes[0].amplitude_m = 3.5;
    assert_ne!(k0, key(&amp, &[]), "one amplitude");
    let mut wl = base.clone();
    if let Method::Noise(t) = &mut wl.recipes[1].method {
        t.wavelength_m = 49.0;
    }
    assert_ne!(k0, key(&wl, &[]), "one noise term");
    let mut bp = base.clone();
    bp.blend_power = 2;
    assert_ne!(k0, key(&bp, &[]), "the blend power");

    // the recipe order (the fallback flag stays on the meadow)
    let mut swapped = base.clone();
    swapped.recipes.swap(0, 1);
    assert_ne!(k0, key(&swapped, &[]), "the recipe order");

    // one changed texel of a pack
    let st = stamps_table();
    let (p0, p1) = (small_pack(None), small_pack(Some(1.0)));
    assert_ne!(p0.hash(), p1.hash());
    let (ks0, ks1) = (key(&st, std::slice::from_ref(&p0)), key(&st, &[p1]));
    assert_ne!(ks0, ks1, "a pack's content hash");
    assert_eq!(ks0, key(&st, &[small_pack(None)]), "the same pack made twice");
    assert_ne!(ks0, k0, "stamps against noise");

    // a text with the same canonical form: spaces, comments, blank lines, the `when` keys in another order, `3` for `3.0`
    let text2 = NOISE_TOML
        .replace("amplitude_m = 3.0", "amplitude_m    =  3   # the same value")
        .replace("[[relief.0.recipe]]", "\n\n[[relief.0.recipe]]   # next")
        .replace(
            "when = { slope_deg = [22, 34, 90, 91], curvature = [-1, -1, 0.0015, 0.006], hardness = [0.0, 0.3, 2, 3] }",
            "when = { hardness = [0, 0.3, 2.0, 3.0],   curvature = [-1.0, -1, 0.0015, 0.006], slope_deg = [22, 34.0, 90, 91] }",
        );
    assert_ne!(text2, NOISE_TOML);
    let reformatted = parse(&text2);
    assert_eq!(reformatted.canonical_bytes("0"), base.canonical_bytes("0"), "one canonical form");
    assert_eq!(k0, key(&reformatted, &[]), "texts with one canonical form give one key");
}

// spec: GEN-230, TEST-240
#[test]
fn across_cube_edges_and_corners_the_height_has_no_step() {
    let src = GridSource(grid());
    let layer = smooth_layer();
    let st = stamps_table();
    let packs = [small_pack(None)];
    let fields = [with_table(&src, &layer, &noise_table(), &[]), with_table(&src, &layer, &st, &packs)];
    let delta = 0.13e-3 / R;
    let mut pairs: Vec<(Vec3, Vec3)> = Vec::new();
    for (c, u) in edge_points(25) {
        pairs.push(((c + u * (delta / 2.0)).normalized(), (c + u * (-delta / 2.0)).normalized()));
    }
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for sz in [-1.0, 1.0] {
                let c = Vec3::new(sx, sy, sz).normalized();
                for k in 0..12 {
                    let phi = k as f64 * core::f64::consts::PI / 12.0;
                    pairs.push((offset(c, delta / 2.0, phi), offset(c, delta / 2.0, phi + core::f64::consts::PI)));
                }
            }
        }
    }
    for (n, f) in fields.iter().enumerate() {
        let mut worst = 0.0f64;
        for (k, &(a, b)) in pairs.iter().enumerate() {
            let (sa, sb) = (f.relief_sample_at(a), f.relief_sample_at(b));
            assert!(sa.h.is_finite() && sb.h.is_finite(), "field {n} pair {k}");
            for s in [sa, sb] {
                assert!((0.0..=1.0).contains(&s.f), "field {n} pair {k}: f {}", s.f);
                if s.f > 0.0 && s.h_pre > sea() {
                    assert!(s.a_neg.is_finite() && s.a_neg >= 0.0 && s.r.is_finite(), "field {n} pair {k}: R {} A_neg {}", s.r, s.a_neg);
                    assert!((0.0..=1.0).contains(&s.s_sea) && (0.0..=1.0).contains(&s.s_lake), "field {n} pair {k}");
                }
            }
            let dh = (sa.h - sb.h).abs();
            worst = worst.max(dh);
            assert!(dh < 1e-3, "field {n} pair {k} ({:?}): heights differ by {dh} m across 0.13 mm", a);
        }
        println!("cube edges and corners, field {n}: {} pairs, largest step {worst:.3e} m", pairs.len());
    }
}

// spec: GEN-231, TEST-240
#[test]
fn the_point_drivers_are_finite_and_their_curvature_has_no_jump_across_lattice_lines() {
    let src = GridSource(grid());
    let layer = smooth_layer();
    let field = with_table(&src, &layer, &noise_table(), &[]);
    for (k, d) in dirs(4, 2000).into_iter().enumerate() {
        let (g, lap) = field.relief_point_drivers(d).unwrap();
        assert!(g.x.is_finite() && g.y.is_finite() && g.z.is_finite() && lap.is_finite(), "point {k}");
    }
    for (c, u) in edge_points(6) {
        let (g, lap) = field.relief_point_drivers(c).unwrap();
        assert!(g.x.is_finite() && lap.is_finite(), "edge point {c:?} {u:?}");
    }
    let eps = 5e-8;
    let (mut worst_lap, mut worst_grad) = (0.0f64, 0.0f64);
    let mut count = 0;
    for face in 0..6u8 {
        for k in [3.0, 20.0, 63.0, 64.0, 97.0, 127.0, 128.0, 200.0, 250.0] {
            for y in [5.3, 77.7, 128.5, 190.2, 240.9] {
                // cell lines (x = k + 0.5) and cell centres (x = k), along both axes
                for line in [k + 0.5, k] {
                    for swap in [false, true] {
                        let at = |t: f64| if swap { at_cell(face, y, t) } else { at_cell(face, t, y) };
                        let ((g0, l0), (g1, l1)) =
                            (field.relief_point_drivers(at(line - eps)).unwrap(), field.relief_point_drivers(at(line + eps)).unwrap());
                        let dl = (l0 - l1).abs();
                        let dg = libm::sqrt((g0.x - g1.x) * (g0.x - g1.x) + (g0.y - g1.y) * (g0.y - g1.y) + (g0.z - g1.z) * (g0.z - g1.z));
                        worst_lap = worst_lap.max(dl);
                        worst_grad = worst_grad.max(dg);
                        count += 1;
                        assert!(dl <= 1e-6, "face {face} line {line} y {y} swap {swap}: curvature jumps by {dl} 1/m ({l0} to {l1})");
                        assert!(dg <= 1e-6, "face {face} line {line} y {y} swap {swap}: gradient jumps by {dg} ({g0:?} to {g1:?})");
                    }
                }
            }
        }
    }
    println!(
        "point drivers: {count} pairs 1e-7 cells apart, largest curvature jump {worst_lap:.3e} 1/m, largest gradient jump {worst_grad:.3e}"
    );
}

// spec: GEN-231, TEST-240
#[test]
fn a_read_gives_the_same_bits_cold_warm_batched_threaded_and_after_other_faces() {
    let src = GridSource(grid());
    let table = noise_table();
    let points = dirs(5, 800);
    // the layer's tiles are built once for every field here (a field's own reads are what is cold)
    let layer = smooth_layer();
    let make = || with_table(&src, &layer, &table, &[]);
    // one by one is slow on a cold field (nothing is cached across calls): the first 150 points
    let one_by_one = |f: &ErosionField| -> Vec<u64> { points[..150].iter().map(|&d| f.height(d).to_bits()).collect() };
    let want = bits(&make().heights_until(&points, &|| false));
    assert_eq!(want[..150], one_by_one(&make()), "a cold field, one by one");
    for threads in [1usize, 8] {
        assert_eq!(want, bits(&make().heights_threaded_until(&points, &|| false, &threads)), "{threads} threads");
    }
    // after other faces' tiles were read first, and warm (a second read of the same field)
    let f = make();
    let mut rng = SplitMix64(66);
    for _ in 0..600 {
        let face = (rng.next_u64() % 6) as u8;
        f.height(at_cell(face, rng.range(0.0, 255.0), rng.range(0.0, 255.0)));
    }
    assert_eq!(want[..150], one_by_one(&f), "after other faces");
    assert_eq!(want[..150], one_by_one(&f), "warm");
    assert_eq!(want, bits(&f.heights_until(&points, &|| false)), "warm, batched");
    // every driver, weight and height of the sample
    let (cold, warm) = (make(), make());
    for &d in points.iter().take(100) {
        warm.relief_sample_at(at_cell(1, 100.0, 100.0));
        let (a, b) = (cold.relief_sample_at(d), warm.relief_sample_at(d));
        for (n, (x, y)) in [
            (a.bl, b.bl),
            (a.f, b.f),
            (a.h_pre, b.h_pre),
            (a.r, b.r),
            (a.a_neg, b.a_neg),
            (a.band, b.band),
            (a.s_sea, b.s_sea),
            (a.s_lake, b.s_lake),
            (a.w_r, b.w_r),
            (a.h_nonet, b.h_nonet),
            (a.h, b.h),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(x.to_bits(), y.to_bits(), "sample member {n} at {d:?}");
        }
        let (da, db) = (cold.relief_point_drivers(d).unwrap(), warm.relief_point_drivers(d).unwrap());
        assert_eq!(
            (da.0.x.to_bits(), da.0.y.to_bits(), da.0.z.to_bits(), da.1.to_bits()),
            (db.0.x.to_bits(), db.0.y.to_bits(), db.0.z.to_bits(), db.1.to_bits())
        );
    }
}

// spec: GEN-230, TEST-240
#[test]
fn two_tables_read_interleaved_on_threads_give_what_each_gives_alone() {
    let src = GridSource(grid());
    let (ta, mut tb) = (noise_table(), noise_table());
    tb.recipes[1].amplitude_m = 5.0; // the synthetic bake is too gentle for the rock (slope over 22 degrees): the meadow carries the relief
    let points = dirs(6, 2000);
    let layer = smooth_layer();
    let make = |t: &ReliefTable| with_table(&src, &layer, t, &[]);
    let alone = |t: &ReliefTable| -> Vec<u64> { bits(&make(t).heights(&points)) };
    let (want_a, want_b) = (alone(&ta), alone(&tb));
    assert_ne!(want_a, want_b, "the two tables draw different ground");
    let (fa, fb) = (make(&ta), make(&tb));
    let merged: Vec<(usize, u64, u64)> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..8usize)
            .map(|t| {
                let (fa, fb, points) = (&fa, &fb, &points);
                s.spawn(move || {
                    // a thread reads its slice of the points, alternating the two worlds, one batch of 25 at a time; the two fields are read at once
                    let mine: Vec<usize> = (t..points.len()).step_by(8).collect();
                    let mut out = Vec::new();
                    for chunk in mine.chunks(25) {
                        let ds: Vec<Vec3> = chunk.iter().map(|&k| points[k]).collect();
                        let (a, b) = if t % 2 == 0 {
                            (fa.heights(&ds), fb.heights(&ds))
                        } else {
                            (fa.heights_threaded(&ds, &2usize), fb.heights(&ds))
                        };
                        out.extend(chunk.iter().enumerate().map(|(i, &k)| (k, a[i].to_bits(), b[i].to_bits())));
                    }
                    out
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    assert_eq!(merged.len(), points.len());
    for (k, a, b) in merged {
        assert_eq!(a, want_a[k], "table A at point {k}");
        assert_eq!(b, want_b[k], "table B at point {k}");
    }
}

// spec: GEN-230, TEST-240
#[test]
fn the_surface_material_table_is_no_input() {
    let src = GridSource(grid());
    let layer = smooth_layer();
    let table = noise_table();
    let build = |def: &WorldDefinition| {
        ErosionGenerator.field_c1(&GenContext::new(def), BodyId::PLANET, &src, KEY).unwrap().with_layer(layer.clone(), sea()).unwrap()
    };
    let base_def = WorldDefinition::single_planet(R, SEED);
    let mut renamed = SurfaceMaterialTable::earth();
    renamed.materials[0].1 = "another-name".into();
    let mut other = WorldDefinition::single_planet(R, SEED);
    other.set_surface_material(BodyId::PLANET, renamed).unwrap();
    let mut v3 = WorldDefinition::single_planet(R, SEED);
    v3.set_surface_material(BodyId::PLANET, SurfaceMaterialTable::earth_v3()).unwrap();
    let a = build(&base_def).with_relief_table(&table, &[]).unwrap();
    let points = dirs(7, 2000);
    let want = bits(&a.heights(&points));
    for (name, def) in [("renamed", &other), ("earth_v3", &v3)] {
        let b = build(def).with_relief_table(&table, &[]).unwrap();
        assert_eq!(a.inputs_hash(), b.inputs_hash(), "{name}: the field key");
        let got = bits(&b.heights(&points));
        assert_eq!(want, got, "{name}: the heights");
    }
}

// spec: GEN-232, TEST-240
#[test]
fn the_plan_is_deterministic_round_trips_and_a_missing_stamp_is_refused() {
    let table = noise_table();
    let a = LocalRelief::compile(&table, "0", 14, R, &[]).unwrap();
    let b = LocalRelief::compile(&table, "0", 14, R, &[]).unwrap();
    assert_eq!(a.plan().bytes(), b.plan().bytes());
    assert_eq!(a.key(), b.key());
    let plan = a.plan();
    let back = ReliefPlan::from_words(plan.words().to_vec()).unwrap();
    assert_eq!(&back, plan, "the plan decodes from its words");
    assert_eq!(back.bytes(), plan.bytes());
    // another seed draws other noise terms: another plan
    let other = LocalRelief::compile(&table, "0", 15, R, &[]).unwrap();
    assert_ne!(other.plan().bytes(), plan.bytes());

    let pack = small_pack(None);
    let stamps = LocalRelief::compile(&stamps_table(), "0", 14, R, std::slice::from_ref(&pack)).unwrap();
    assert!(stamps.has_stamps() && !a.has_stamps());
    let mut missing = stamps_table();
    if let Method::Stamps(t) = &mut missing.recipes[0].method {
        t.stamp = "granite".into();
    }
    let msg = LocalRelief::compile(&missing, "0", 14, R, &[pack]).err().expect("a stamp no pack supplies is refused");
    assert!(msg.contains("rock") && msg.contains("granite") && msg.contains("relief.0"), "{msg}");
    let none = LocalRelief::compile(&stamps_table(), "0", 14, R, &[]).err().expect("no pack at all is refused");
    assert!(none.contains("rock"), "{none}");
}

fn tr(t: Option<[f64; 4]>, x: f64) -> f64 {
    match t {
        None => 1.0,
        Some([a, b, c, d]) => {
            if x >= b && x <= c {
                1.0
            } else if x <= a || x >= d {
                0.0
            } else if x < b {
                (x - a) / (b - a)
            } else {
                (d - x) / (d - c)
            }
        }
    }
}

/// The rock table with a `hill` recipe between rock and meadow.
fn three_recipes(power: u32) -> ReliefTable {
    let mut t = noise_table();
    let mut hill = t.recipes[0].clone();
    hill.name = "hill".into();
    hill.when = vec![("slope_deg", [5.0, 10.0, 30.0, 40.0])];
    t.recipes.insert(1, hill);
    t.blend_power = power;
    t
}

fn check_shares(lr: &LocalRelief, lattice: [f64; 8], slope: f64, curv: f64, label: &str) {
    let plan = lr.plan();
    let n = plan.recipes().len();
    let fb = plan.fallback();
    let w = lr.weights(&lattice, slope, curv);
    let s = lr.shares(&w);
    let raw: Vec<f64> = plan.recipes().iter().enumerate().map(|(i, r)| lattice[i] * tr(r.when[0], slope) * tr(r.when[1], curv)).collect();
    let big_s: f64 = (0..n).filter(|&i| i != fb).map(|i| raw[i]).sum();
    // the weights (GEN-232): the non-fallback ones divided by S over 1, the fallback's `max(0, 1 - S)` times its own
    for i in 0..n {
        let want = if i == fb {
            raw[i] * (1.0 - big_s).max(0.0)
        } else if big_s > 1.0 {
            raw[i] / big_s
        } else {
            raw[i]
        };
        assert!((w[i] - want).abs() <= 1e-12 * want.abs() + 1e-300, "{label}: weight {i} {} against {want}", w[i]);
    }
    let sum_w: f64 = w[..n].iter().sum();
    let total: f64 = s[..n].iter().sum();
    assert!(s.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)), "{label}: shares {s:?}");
    assert!((total - sum_w.min(1.0)).abs() <= 1e-12, "{label}: shares sum to {total}, min(1, sum w) = {}", sum_w.min(1.0));
    for i in 0..8 {
        if i >= n || w[i] == 0.0 {
            assert_eq!(s[i], 0.0, "{label}: a recipe of weight 0 has share exactly 0");
        }
    }
    if w[..n].iter().all(|&v| v == 0.0) {
        assert!(s.iter().all(|&v| v == 0.0), "{label}: all-zero weights give all-zero shares");
    }
}

// spec: GEN-232, TEST-240
#[test]
fn the_shares_are_finite_in_range_and_sum_to_the_capped_weight() {
    let mut rng = SplitMix64(11);
    for power in 1..=4u32 {
        let table = three_recipes(power);
        let lr = LocalRelief::compile(&table, "0", 14, R, &[]).unwrap();
        assert_eq!(lr.plan().blend_power(), power);
        // random lattice products in [0, 1] (a fifth exactly 0, a fifth exactly 1), slopes and curvatures over and past the trapezoids
        for k in 0..10_000 {
            let mut lattice = [0.0; 8];
            for v in lattice.iter_mut().take(3) {
                *v = match rng.next_u64() % 5 {
                    0 => 0.0,
                    1 => 1.0,
                    _ => rng.next_f64(),
                };
            }
            check_shares(&lr, lattice, rng.range(-5.0, 95.0), rng.range(-0.01, 0.01), &format!("power {power} random {k}"));
        }
        // S under, at and over 1 (the hill and the rock share a slope of 26: hill 1, rock 1/3), fallback weight `max(0, 1 - S) lattice`
        for (name, l) in
            [("S under", [0.3, 0.4, 0.7]), ("S at 1", [0.0, 1.0, 0.8]), ("S over", [1.0, 1.0, 0.9]), ("S far over", [1.0, 1.0, 1.0])]
        {
            let mut lattice = [0.0; 8];
            lattice[..3].copy_from_slice(&l);
            let w = lr.weights(&lattice, 26.0, -0.5);
            check_shares(&lr, lattice, 26.0, -0.5, &format!("power {power} {name}"));
            let fb = lr.plan().fallback();
            let big_s = l[0] / 3.0 + l[1];
            let want = (1.0 - big_s).max(0.0) * l[fb];
            assert!((w[fb] - want).abs() <= 1e-12, "power {power} {name}: fallback weight {} against {want}", w[fb]);
        }
        // all-zero weights and weights of 1e-120
        check_shares(&lr, [0.0; 8], 40.0, 0.0, "all zero");
        let mut tiny = [0.0; 8];
        tiny[..3].fill(1e-120);
        check_shares(&lr, tiny, 26.0, -0.5, &format!("power {power} 1e-120"));
        let s = lr.shares(&lr.weights(&tiny, 26.0, -0.5));
        assert!(s.iter().all(|v| v.is_finite()), "power {power}: 1e-120 shares {s:?}");
        let direct = lr.shares(&[1e-120, 1e-120, 1e-120, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert!(direct.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0), "{direct:?}");
        assert_eq!(lr.shares(&[0.0; 8]), [0.0; 8]);
    }
}

// spec: GEN-232, TEST-240
#[test]
fn a_recipe_over_its_slope_limit_is_refused_naming_it_and_one_under_compiles() {
    let table = noise_table();
    let packs = [small_pack(None)];
    for (name, t, p) in [("noise", noise_table(), Vec::new()), ("stamps", stamps_table(), packs.to_vec())] {
        let lr = LocalRelief::compile(&t, "0", 14, R, &p).unwrap();
        for (r, c) in t.recipes.iter().zip(lr.plan().recipes()) {
            println!(
                "slope bound S_i, {name} fixture, {}: {:.4} ({:.2} deg)",
                r.name,
                c.slope_bound,
                libm::atan(c.slope_bound).to_degrees()
            );
            assert!(c.slope_bound.is_finite() && c.slope_bound > 0.0);
        }
    }
    let rock = LocalRelief::compile(&table, "0", 14, R, &[]).unwrap().plan().recipes()[0].slope_bound;
    assert!((19.0..19.8).contains(&rock), "the rock's S_i is about 19.39: {rock}");
    let mut ok = table.clone();
    ok.recipes[0].slope_max_deg = 89.0;
    LocalRelief::compile(&ok, "0", 14, R, &[]).unwrap_or_else(|e| panic!("S_i {rock} is under tan 89 = 57.3: {e}"));
    let mut bad = table.clone();
    bad.recipes[0].slope_max_deg = 80.0;
    let msg = LocalRelief::compile(&bad, "0", 14, R, &[]).err().expect("S_i 19.39 is over tan 80 = 5.67");
    assert!(msg.contains("rock") && msg.contains("S_i") && msg.contains("80"), "{msg}");
    println!("refusal: {msg}");
    // the meadow's own limit, tight and loose
    let mut meadow = table.clone();
    meadow.recipes[1].slope_max_deg = 60.0;
    LocalRelief::compile(&meadow, "0", 14, R, &[]).expect("the meadow's S_i is about 1.06");
    meadow.recipes[1].slope_max_deg = 40.0;
    let msg = LocalRelief::compile(&meadow, "0", 14, R, &[]).err().expect("tan 40 = 0.84 is under the meadow's S_i");
    assert!(msg.contains("meadow"), "{msg}");
}

// spec: GEN-233, TEST-240
#[test]
#[ignore = "slow: makes the built-in pack (about 20 s); run with --ignored"]
fn the_built_in_pack_holds_zero_is_clipped_and_hashes_stably() {
    let pack = stamps::builtin();
    assert_eq!(pack.families().len(), 2);
    for fam in pack.families() {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for e in &fam.exemplars {
            assert_eq!(e.h.len(), e.n * e.n);
            for &v in &e.h {
                assert!(v.is_finite() && f64::from(v).abs() <= stamps::SOFT_CLIP_MAX, "family {}: {v}", fam.name);
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        assert_eq!((lo, hi), (fam.min, fam.max), "family {}: the manifest's range is the texels' min and max", fam.name);
        assert!(fam.min <= 0.0 && fam.max >= 0.0, "family {}: range [{}, {}] holds 0", fam.name, fam.min, fam.max);
        assert!(f64::from(fam.min) >= -3.5 && f64::from(fam.max) <= 3.5);
        println!("built-in family {}: range [{}, {}]", fam.name, fam.min, fam.max);
    }
    let again = stamps::builtin();
    assert!(Arc::ptr_eq(&pack, &again));
    assert_eq!(pack.hash(), again.hash());
    // the stamp fixture compiles against it
    let lr = LocalRelief::compile(&stamps_table(), "0", 14, R, &[pack]).unwrap();
    println!("slope bound S_i, stamps fixture with the built-in pack, rock: {:.4}", lr.plan().recipes()[0].slope_bound);
}

// spec: GEN-205, TEST-240
#[test]
fn the_wet_test_the_halo_weights_and_the_ground_without_relief_do_not_depend_on_the_relief() {
    let src = GridSource(grid());
    let layer = smooth_layer();
    let make = |table: &ReliefTable, packs: &[Arc<StampPack>]| {
        let lake = Arc::new(SquareLake { face: Face(1), i0: 100, j0: 100, i1: 109, j1: 109, level: sea() });
        layered(&src, &layer).with_water_halo(Arc::new(WaterHalo::new(Some(lake)))).unwrap().with_relief_table(table, packs).unwrap()
    };
    // the rock needs a slope over 22 degrees, which the gentle synthetic bake lacks: the two tables differ in the meadow's amplitude too
    let mut st = stamps_table();
    st.recipes[1].amplitude_m = 0.9;
    let (a, b) = (make(&noise_table(), &[]), make(&st, &[small_pack(None)]));
    let sea = sea();
    let mut points: Vec<Vec3> = Vec::new();
    // the lake zone of face 1: the half-cell grid around the lake
    let mut y = 88.0;
    while y < 122.0 {
        let mut x = 88.0;
        while x < 122.0 {
            points.push(at_cell(1, x, y));
            x += 0.5;
        }
        y += 0.5;
    }
    let zone = points.len();
    // the coast: points whose surface is within 10 m of the sea
    for d in dirs(8, 20_000) {
        if (a.base_elevation(d) - sea).abs() < 60.0 && (a.relief_sample_at(d).bl - sea).abs() < 10.0 {
            points.push(d);
        }
    }
    println!("wet test: {zone} lake-zone points, {} coast points", points.len() - zone);
    assert!(points.len() - zone > 20, "the bake has coast points");
    let mut differ = 0;
    for (k, &d) in points.iter().enumerate() {
        assert_eq!(a.halo_weight_at(d).to_bits(), b.halo_weight_at(d).to_bits(), "point {k}: halo weight");
        let (sa, sb) = (a.relief_sample_at(d), b.relief_sample_at(d));
        assert_eq!(sa.bl.to_bits(), sb.bl.to_bits(), "point {k}: B + L");
        assert_eq!(sa.f.to_bits(), sb.f.to_bits(), "point {k}: the split");
        assert_eq!(sa.h_pre.to_bits(), sb.h_pre.to_bits(), "point {k}: the ground without the relief");
        differ += usize::from(sa.h.to_bits() != sb.h.to_bits());
    }
    println!("wet test: the relief differs between the two tables at {differ} of {} points", points.len());
    assert!(differ > 0, "the two tables draw different relief");
}

// spec: GEN-230, TEST-240
#[test]
fn local_relief_version_moves_the_relief_key() {
    let table = noise_table();
    let plan = ReliefPlan::compile(&table, "0", SEED, R, &[]).unwrap();
    let k0 = LocalRelief::key_for_version(planet_generators::local_relief::LOCAL_RELIEF_VERSION, &table, "0", &plan);
    let k1 = LocalRelief::key_for_version(planet_generators::local_relief::LOCAL_RELIEF_VERSION + 1, &table, "0", &plan);
    assert_ne!(k0, k1, "bumping LOCAL_RELIEF_VERSION must change the relief key");
    assert_eq!(k0, LocalRelief::compile(&table, "0", SEED, R, &[]).unwrap().key());
}

// spec: GEN-187, GEN-230, TEST-240
#[test]
fn centres_in_a_world_with_recipes_match_base_plus_change_on_water_and_add_f_r_on_land() {
    let src = GridSource(grid());
    let layer = smooth_layer();
    let sea = sea();
    // Pick a 10x10 cell patch on land (> sea + 50 m) so the lake bowl sits strictly above sea level (`f = 1`) and below `lake_level`.
    let plain_field = layered(&src, &layer);
    let mut patch = None;
    'find_patch: for f in 0..6u8 {
        for j0 in (20..220usize).step_by(20) {
            for i0 in (20..220usize).step_by(20) {
                let mut min_h = f64::INFINITY;
                let mut max_h = f64::NEG_INFINITY;
                for j in j0..j0 + 10 {
                    for i in i0..i0 + 10 {
                        let c = at_cell(f, i as f64, j as f64);
                        let e = plain_field.base_elevation(c);
                        let ch = layer.change_at(c).unwrap();
                        let h = e + planet_generators::erosion_layer::coast_fade(e, sea) * ch;
                        min_h = min_h.min(h);
                        max_h = max_h.max(h);
                    }
                }
                if min_h > sea + 50.0 {
                    patch = Some((f, i0 as i64, j0 as i64, max_h + 50.0));
                    break 'find_patch;
                }
            }
        }
    }
    let (lf, li0, lj0, lake_level) = patch.expect("synthetic world has a 10x10 land patch");
    let lake = Arc::new(SquareLake { face: Face(lf), i0: li0, j0: lj0, i1: li0 + 9, j1: lj0 + 9, level: lake_level });
    let field = layered(&src, &layer)
        .with_water_halo(Arc::new(WaterHalo::new(Some(lake))))
        .unwrap()
        .with_relief_table(&noise_table(), &[])
        .unwrap();
    let mut rng = SplitMix64(0x0187_0240);
    let (mut n_sea, mut n_lake, mut n_land) = (0usize, 0usize, 0usize);
    // Lake bowl centres (above sea, under lake level)
    for j in (lj0 + 1)..=(lj0 + 8) {
        for i in (li0 + 1)..=(li0 + 8) {
            let c = at_cell(lf, i as f64, j as f64);
            let s = field.relief_sample_at(c);
            let e = field.base_elevation(c);
            let (plain_c, smooth_c) = layer.change_pair(c).unwrap();
            let fade = planet_generators::erosion_layer::coast_fade(e, sea);
            let w = field.halo_weight_at(c);
            let blended = if w <= 0.0 {
                plain_c
            } else if w >= 1.0 {
                smooth_c
            } else {
                plain_c + w * (smooth_c - plain_c)
            };
            let want_pre = e + fade * blended;
            assert_eq!(s.h_pre.to_bits(), want_pre.to_bits(), "lake centre ({i},{j}): h_pre");
            if s.in_bowl && s.h_pre <= lake_level {
                assert_eq!(s.h.to_bits(), want_pre.to_bits(), "lake centre ({i},{j}): bowl water bit-exact");
                n_lake += 1;
            }
        }
    }
    // Random interior centres (> 2 cells from every cube edge) across all 6 faces
    for _ in 0..800 {
        let f = (rng.next_u64() % 6) as u8;
        let i = 3 + (rng.next_u64() % (LAYER_CELLS as u64 - 6)) as usize;
        let j = 3 + (rng.next_u64() % (LAYER_CELLS as u64 - 6)) as usize;
        let c = at_cell(f, i as f64, j as f64);
        let s = field.relief_sample_at(c);
        let e = field.base_elevation(c);
        let (plain_c, smooth_c) = layer.change_pair(c).unwrap();
        let fade = planet_generators::erosion_layer::coast_fade(e, sea);
        let w = field.halo_weight_at(c);
        let blended = if w <= 0.0 {
            plain_c
        } else if w >= 1.0 {
            smooth_c
        } else {
            plain_c + w * (smooth_c - plain_c)
        };
        let want_pre = e + fade * blended;
        assert_eq!(s.h_pre.to_bits(), want_pre.to_bits(), "centre ({f},{i},{j}): h_pre = B + faded change");
        if s.bl <= sea {
            assert_eq!(s.h.to_bits(), want_pre.to_bits(), "sea centre ({f},{i},{j}): bit-exact");
            n_sea += 1;
        } else if s.f > 0.0 && s.s_sea > 0.0 && s.s_lake > 0.0 {
            let want_nonet = want_pre + (s.s_sea * s.s_lake) * s.f * s.r;
            assert_eq!(s.h_nonet.to_bits(), want_nonet.to_bits(), "land centre ({f},{i},{j}): B + faded change + F f R");
            n_land += 1;
        }
    }
    println!("GEN-187 centres with recipes: sea {n_sea}, lake {n_lake}, land {n_land}");
    assert!(n_sea > 50 && n_lake > 10 && n_land > 100);
}

// spec: GEN-231, TEST-240
#[test]
fn point_drivers_match_analytic_gradient_and_laplacian_of_driver_surface_within_1e_9() {
    let src = GridSource(grid());
    let layer = smooth_layer();
    let lake = Arc::new(SquareLake { face: Face(1), i0: 100, j0: 100, i1: 109, j1: 109, level: sea() });
    let field = layered(&src, &layer).with_water_halo(Arc::new(WaterHalo::new(Some(lake)))).unwrap();
    // Sample points on water (lake interior), in the 2-3 cell ring, away from water, at a cube corner (ab != 0), and in the outer half-cell (L5).
    let samples = [
        (Face(1), at_cell(1, 104.37, 105.62), "water"),
        (Face(1), at_cell(1, 111.73, 104.29), "lake ring"),
        (Face(0), at_cell(0, 82.41, 173.18), "away face 0"),
        (Face(2), at_cell(2, 140.83, 61.27), "away face 2"),
        (Face(4), at_cell(4, 2.35, 2.65), "cube corner ab!=0"),
        (Face(3), at_cell(3, 0.22, 128.44), "outer half-cell L5"),
    ];
    let h = 1.0e-5_f64;
    let h2 = 0.5 * h;
    let mut worst_g = 0.0f64;
    let mut worst_l = 0.0f64;
    for (face, d, label) in samples {
        let (v0, grad, lap) = field.relief_driver_surface_on_face(face, d).unwrap();
        let ref_v = if d.x.abs() < 0.9 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
        let e1 = d.cross(ref_v).normalized();
        let e2 = d.cross(e1);
        let at = |u: f64, v: f64| (d + e1 * u + e2 * v).normalized();
        let val = |u: f64, v: f64| field.relief_driver_surface_on_face(face, at(u, v)).unwrap().0;
        // 4th-order Richardson extrapolation for spherical first derivatives along orthonormal tangent axes (m/rad -> / R = m/m).
        let d1 = |step: f64, axis: usize| {
            let (vp, vm) = if axis == 0 { (val(step, 0.0), val(-step, 0.0)) } else { (val(0.0, step), val(0.0, -step)) };
            (vp - vm) / (2.0 * step)
        };
        let gx_num = ((4.0 * d1(h2, 0) - d1(h, 0)) / 3.0) / R;
        let gy_num = ((4.0 * d1(h2, 1) - d1(h, 1)) / 3.0) / R;
        let (dgx, dgy) = (grad.dot(e1) - gx_num, grad.dot(e2) - gy_num);
        let g_err = libm::sqrt(dgx * dgx + dgy * dgy);
        // Second derivative along two orthogonal great circles through `d` (spherical Laplacian = d^2/du^2 + d^2/dv^2 in normal coords).
        let d2 = |step: f64| (val(step, 0.0) + val(-step, 0.0) + val(0.0, step) + val(0.0, -step) - 4.0 * v0) / (step * step);
        let lap_num = ((4.0 * d2(h2) - d2(h)) / 3.0) / (R * R);
        let l_err = (lap - lap_num).abs();
        worst_g = worst_g.max(g_err);
        worst_l = worst_l.max(l_err);
        assert!(g_err < 1e-9, "{label}: gradient diff {g_err:.3e} >= 1e-9");
        assert!(l_err < 1e-9, "{label}: Laplacian diff {l_err:.3e} >= 1e-9");
        // Away from cube edges (> 2 cells), `relief_point_drivers` equals the single face's values directly.
        if label != "outer half-cell L5" {
            let (pg, pl) = field.relief_point_drivers(d).unwrap();
            assert!((pg - grad).length() < 1e-12, "{label}: point driver grad mismatch");
            assert!((pl - lap).abs() < 1e-12, "{label}: point driver lap mismatch");
        }
    }
    // Verify L5: the outer half-cell [0, 0.5) is not frozen (gradient changes across x = 0.1 vs 0.4).
    let g_a = field.relief_driver_surface_on_face(Face(3), at_cell(3, 0.1, 128.4)).unwrap().1;
    let g_b = field.relief_driver_surface_on_face(Face(3), at_cell(3, 0.4, 128.4)).unwrap().1;
    assert!((g_a - g_b).length() > 1e-10, "L5: outer half-cell gradient must not freeze");
    // Verify L6: active relief_channels (k = 2.0, m = 0.0) scale B_s in relief_bspline_base while keeping < 1e-9 analytic identity.
    let rc_faces: Vec<(Vec<f32>, Vec<f32>)> = (0..6).map(|_| (vec![2.0f32; 33 * 33], vec![0.0f32; 33 * 33])).collect();
    let rc = Arc::new(
        planet_generators::relief_lattice::ReliefLattice::new(
            planet_generators::relief_channels::ReliefChannels::from_planes(32, rc_faces).unwrap(),
        )
        .unwrap(),
    );
    let field_rc = plain(&src).with_relief(rc).unwrap().with_layer(layer.clone(), sea()).unwrap();
    let d_rc = at_cell(0, 82.41, 173.18);
    let (v_rc, g_rc, _) = field_rc.relief_driver_surface_on_face(Face(0), d_rc).unwrap();
    let (v_plain, g_plain, _) = field.relief_driver_surface_on_face(Face(0), d_rc).unwrap();
    assert!((v_rc - v_plain).abs() > 1.0 && (g_rc - g_plain).length() > 1e-6, "L6: active relief_channels must affect B_s");
    println!("point drivers analytic identity: worst grad {worst_g:.3e}, worst lap {worst_l:.3e}");
}

// spec: GEN-230, TEST-240
#[test]
fn cube_edge_cross_fade_band_keeps_rms_within_ten_percent_for_noise_and_stamps() {
    let src = GridSource(grid());
    let layer = smooth_layer();
    let pack = small_pack(None);
    // Very low sea so every sampled point is cleanly on land (`f = 1`, `s_sea = 1`).
    let low_sea = -20_000.0;
    let make_const_table = |stamps: bool, half: bool| -> ReliefTable {
        let mut t = if stamps { stamps_table() } else { noise_table() };
        // Single active recipe so node product is constant 1.0 (no node drivers) or constant 0.5 (wide linear ramp at 0).
        t.recipes.truncate(1);
        t.recipes[0].name = "only".into();
        t.recipes[0].fallback = true;
        t.recipes[0].when.clear();
        t.recipes[0].response_slope_deg = None;
        t.recipes[0].response_height_over_sea_m = None;
        if half {
            t.recipes[0].when.push(("height_over_sea_m", [-1.0e12, 1.0e12, 2.0e12, 3.0e12]));
        }
        t
    };
    const N_PTS: usize = 100_000;
    for (label, stamps, half) in [
        ("noise node=1.0", false, false),
        ("noise node=0.5", false, true),
        ("stamps node=1.0", true, false),
        ("stamps node=0.5", true, true),
    ] {
        let table = make_const_table(stamps, half);
        let packs: Vec<Arc<StampPack>> = if stamps { vec![Arc::clone(&pack)] } else { Vec::new() };
        let field = plain(&src).with_layer(layer.clone(), low_sea).unwrap().with_relief_table(&table, &packs).unwrap();
        let mut rng = SplitMix64(0x0c0e_0001 ^ (u64::from(stamps) << 8) ^ u64::from(half));
        let (mut sum_band, mut sum_inner) = (0.0f64, 0.0f64);
        for _ in 0..N_PTS {
            let f = (rng.next_u64() % 6) as u8;
            let u = 8.0 + rng.next_f64() * (LAYER_CELLS as f64 - 16.0);
            let d_edge = rng.next_f64() * 2.0;
            let d_in = 4.0 + rng.next_f64() * 4.0;
            // Subtract 0.5 because at_cell shifts by +0.5; d_edge in [0, 2) spans exact [0, 2) layer cells from the cube edge.
            let p_band = at_cell(f, d_edge - 0.5, u);
            let p_in = at_cell(f, d_in - 0.5, u);
            let sb = field.relief_sample_at(p_band);
            let si = field.relief_sample_at(p_in);
            sum_band += sb.r * sb.r;
            sum_inner += si.r * si.r;
        }
        let rms_band = libm::sqrt(sum_band / N_PTS as f64);
        let rms_inner = libm::sqrt(sum_inner / N_PTS as f64);
        let ratio = rms_band / rms_inner;
        println!("cross-fade RMS [{label}]: band {rms_band:.4} m, inner {rms_inner:.4} m, ratio {ratio:.4}");
        assert!(
            (0.9..=1.1).contains(&ratio),
            "[{label}] cross-fade band RMS ratio {ratio:.4} outside [0.9, 1.1] (band {rms_band:.4}, inner {rms_inner:.4})"
        );
    }
}

// spec: GEN-239, TEST-251
#[test]
fn relief_edge_breakup_zero_parity_keys_oracle_bounds_threads_and_cube_edge() {
    use planet_generators::local_relief::plan::BREAKUP_SLOT_OFFSET;
    use planet_generators::local_relief::LocalRelief;
    use planet_generators::surface_material::{breakup, trapezoid, BREAKUP_VERSION};

    let src = GridSource(grid());
    let layer = smooth_layer();
    let base_table = noise_table();
    let base_lr = LocalRelief::compile(&base_table, "0", SEED, R, &[]).expect("base compiles");
    assert!(!base_lr.plan().has_breakup());
    for slot in 0..base_table.recipes.len() {
        let off = planet_generators::local_relief::plan::HEADER_WORDS
            + slot * planet_generators::local_relief::plan::SLOT_WORDS
            + BREAKUP_SLOT_OFFSET;
        assert!(base_lr.plan().words()[off..off + 26].iter().all(|&w| w == 0), "absent tail words must stay 0");
    }

    // 1. Explicit k = 0 / -0.0 is bit-identical to absent in plan bytes, keys, inputs hash, height, and tile_heights_filtered.
    let mut zero_table = base_table.clone();
    zero_table.recipes[0].when_breakup = vec![("slope_deg", 0.0), ("curvature", -0.0)];
    zero_table.recipes[0].response_slope_breakup = -0.0;
    zero_table.recipes[0].response_height_breakup = 0.0;
    let zero_lr = LocalRelief::compile(&zero_table, "0", SEED, R, &[]).expect("zero compiles");
    assert!(!zero_lr.plan().has_breakup());
    assert_eq!(zero_lr.plan().bytes(), base_lr.plan().bytes());
    assert_eq!(zero_lr.key(), base_lr.key());
    let f_base = with_table(&src, &layer, &base_table, &[]);
    let f_zero = with_table(&src, &layer, &zero_table, &[]);
    assert_eq!(f_base.inputs_hash(), f_zero.inputs_hash());
    let pts = dirs(0x2510, 64);
    assert_eq!(bits(&f_base.heights(&pts)), bits(&f_zero.heights(&pts)));
    let tile_id = planet_core::TileId::new(Face(0), 14, 4096, 4096).expect("tile id");
    assert_eq!(
        bits(&f_base.tile_heights_filtered(&TangentWarp, tile_id, 16)),
        bits(&f_zero.tile_heights_filtered(&TangentWarp, tile_id, 16)),
        "k = 0 tile_heights_filtered must match absent bit for bit"
    );

    // 2. Non-zero gains change plan bytes, key, and independently fold BREAKUP_VERSION.
    let mut active_table = base_table.clone();
    active_table.recipes[0].when =
        vec![("slope_deg", [1.0, 6.0, 90.0, 91.0]), ("curvature", [-1.0, -1.0, 0.002, 0.006]), ("hardness", [0.0, 0.5, 2.0, 3.0])];
    active_table.recipes[0].when_breakup = vec![("slope_deg", 8.0), ("curvature", 0.002), ("hardness", 0.3)];
    active_table.recipes[0].response_slope_deg = Some([0.0, 12.0, 90.0, 91.0]);
    active_table.recipes[0].response_height_over_sea_m = Some([0.0, 800.0, 9000.0, 10000.0]);
    active_table.recipes[0].response_slope_breakup = 6.0;
    active_table.recipes[0].response_height_breakup = 200.0;
    let active_lr = LocalRelief::compile(&active_table, "0", SEED, R, &[]).expect("active compiles");
    assert!(active_lr.plan().has_point_breakup());
    assert!(active_lr.plan().has_node_breakup());
    assert_ne!(active_lr.plan().bytes(), base_lr.plan().bytes());
    assert_ne!(active_lr.key(), base_lr.key());
    let h8 = |b: &[u8]| {
        let h = planet_generators::local_relief::sha256::sha256(b);
        u64::from_le_bytes([h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]])
    };
    let ver = u64::from(planet_generators::local_relief::LOCAL_RELIEF_VERSION);
    let canon_h = h8(&active_table.canonical_bytes("0"));
    let plan_h = h8(&active_lr.plan().bytes());
    let key_with_bu = hash_u64s(0x6c72_6c66, &[ver, canon_h, plan_h, u64::from(BREAKUP_VERSION)]);
    let key_without_bu = hash_u64s(0x6c72_6c66, &[ver, canon_h, plan_h]);
    assert_eq!(active_lr.key(), key_with_bu, "key must fold BREAKUP_VERSION when has_breakup()");
    assert_ne!(active_lr.key(), key_without_bu, "key must differ from key omitting BREAKUP_VERSION");

    // 2b. MAX_BREAKUP_RADIUS_M guard: active break-up refused above limit, zero break-up still allowed.
    let big_r = planet_generators::surface_material::MAX_BREAKUP_RADIUS_M + 1.0e7;
    assert!(
        LocalRelief::compile(&active_table, "0", SEED, big_r, &[]).is_err(),
        "active break-up must refuse radius > MAX_BREAKUP_RADIUS_M"
    );
    assert!(LocalRelief::compile(&zero_table, "0", SEED, big_r, &[]).is_ok(), "zero break-up must stay allowed above MAX_BREAKUP_RADIUS_M");

    // 2c. Dead response_*_breakup without trapezoid refused at compile time.
    let mut dead_rs = active_table.clone();
    dead_rs.recipes[0].response_slope_deg = None;
    assert!(LocalRelief::compile(&dead_rs, "0", SEED, R, &[]).is_err());
    let mut dead_rh = active_table.clone();
    dead_rh.recipes[0].response_height_over_sea_m = None;
    assert!(LocalRelief::compile(&dead_rh, "0", SEED, R, &[]).is_err());

    // 3. CPU oracle parity on slope_deg, curvature, node driver hardness, response_slope_deg, response_height_over_sea_m.
    for d in pts.iter().take(16) {
        let b = breakup(*d, R);
        let lat = [1.0; 8];
        let (slp, curv, h_m) = (3.5, 0.004, 400.0);
        let w = active_lr.weights_with_breakup(&lat, slp, curv, b);
        let want_s = trapezoid([1.0, 6.0, 90.0, 91.0], slp + 8.0 * (b - 0.5));
        let want_c = trapezoid([-1.0, -1.0, 0.002, 0.006], curv + 0.002 * (b - 0.5));
        assert!((w[0] - want_s * want_c).abs() <= 1e-12, "weights oracle mismatch: {} vs {}", w[0], want_s * want_c);
        let resp = active_lr.response_with_breakup(0, slp, h_m, b);
        let sf = active_lr.plan().recipes()[0].slope_floor;
        let want_rs = sf + (1.0 - sf) * trapezoid([0.0, 12.0, 90.0, 91.0], slp + 6.0 * (b - 0.5));
        let want_rh = trapezoid([0.0, 800.0, 9000.0, 10000.0], h_m + 200.0 * (b - 0.5));
        assert!((resp - want_rs * want_rh).abs() <= 1e-12, "response oracle mismatch: {resp} vs {}", want_rs * want_rh);
        let mut nd = [0.0f64; 11];
        nd[5] = 0.25; // hardness
        let np = active_lr.node_products_with(&nd, b);
        let want_h = trapezoid([0.0, 0.5, 2.0, 3.0], nd[5] + 0.3 * (b - 0.5));
        assert!((np[0] - want_h).abs() <= 1e-12, "node oracle mismatch: {} vs {want_h}", np[0]);
    }

    // 4. GEN-203 range_for_cap soundness when break-up pushes across tr[0], tr[3], or monotone response_slope_deg.
    let mut cap_table = active_table.clone();
    cap_table.recipes[0].when = vec![("slope_deg", [20.0, 30.0, 90.0, 91.0])];
    cap_table.recipes[0].when_breakup = vec![("slope_deg", 12.0)]; // +/- 6 deg
    cap_table.recipes[0].response_slope_deg = Some([20.0, 40.0, 90.0, 91.0]);
    cap_table.recipes[0].response_slope_breakup = 10.0; // +/- 5 deg
    cap_table.recipes[0].response_height_over_sea_m = Some([500.0, 600.0, 800.0, 900.0]);
    cap_table.recipes[0].response_height_breakup = 400.0; // +/- 200 m
    cap_table.recipes[1].amplitude_m = 0.01;
    let cap_lr = LocalRelief::compile(&cap_table, "0", SEED, R, &[]).expect("cap compiles");
    // Lower edge: slope_max_deg = 16 < 20 (+6 -> 22); height_hi = 350 < 500 (+200 -> 550).
    let (neg, pos) = cap_lr.range_for_cap(0b01, 1.0, Some((100.0, 350.0)), Some(16.0), None);
    assert!(neg > 0.0 || pos > 0.0, "range_for_cap must NOT prune recipe 0 when break-up reaches tr[0]");
    // Upper edge: height_lo = 1050 > 900 (-200 -> 850 < 900) stays active; 1150 (-200 -> 950 > 900) prunes.
    let (neg_hi, pos_hi) = cap_lr.range_for_cap(0b01, 1.0, Some((1050.0, 1200.0)), Some(35.0), None);
    assert!(neg_hi > 0.0 || pos_hi > 0.0, "range_for_cap must NOT prune when hlo - 0.5*k <= tr[3]");
    let (neg_hp, pos_hp) = cap_lr.range_for_cap(0b01, 1.0, Some((1150.0, 1200.0)), Some(35.0), None);
    assert_eq!((neg_hp, pos_hp), (0.0, 0.0), "range_for_cap must prune when hlo - 0.5*k > tr[3]");
    // Monotone slope response upper bound: at smax = 25, widened slope = 30 -> r_max = sf + (1 - sf) * 0.5.
    let (neg_r, pos_r) = cap_lr.range_for_cap(0b01, 1.0, Some((650.0, 750.0)), Some(25.0), None);
    let (raw_n, raw_p) = cap_lr.bounds_at(0, 1.0);
    let sf = cap_lr.plan().recipes()[0].slope_floor;
    let r_expected = sf + (1.0 - sf) * trapezoid([20.0, 40.0, 90.0, 91.0], 25.0 + 5.0);
    assert!((neg_r - r_expected * raw_n).abs() <= 1e-12);
    assert!((pos_r - r_expected * raw_p).abs() <= 1e-12);
    // Beyond reach (slope_max = 13 -> 13 + 6 = 19 < 20) it prunes safely to (0, 0).
    let (neg_p, pos_p) = cap_lr.range_for_cap(0b01, 1.0, Some((100.0, 350.0)), Some(13.0), None);
    assert_eq!((neg_p, pos_p), (0.0, 0.0));

    // 5. 1 vs 20 threads bit-exactness (CON-14) and cross-face cube-edge parity.
    let f_active = with_table(&src, &layer, &active_table, &[]);
    let mut edge_pts = dirs(0x2511, 200);
    for u in [10.0, 60.0, 128.0, 200.0] {
        edge_pts.push(at_cell(0, 0.0, u));
        edge_pts.push(at_cell(0, 255.0, u));
        edge_pts.push(at_cell(2, u, 0.0));
    }
    let t1 = bits(&f_active.heights_threaded_until(&edge_pts, &|| false, &1));
    let t20 = bits(&f_active.heights_threaded_until(&edge_pts, &|| false, &20));
    assert_eq!(t1, t20, "1 vs 20 threads must be bit-exact with break-up enabled");
    // Cross-face cube-edge parity: exact shared edge direction approached from face 0 (+x edge) and its neighbour.
    for v_t in [-0.6, -0.1, 0.25, 0.7] {
        let on_edge = face_to_direction(&TangentWarp, Face(0), 1.0, v_t);
        let (nf, ns, nt) = planet_core::cube::direction_to_face(&TangentWarp, on_edge);
        let on_edge_nbr = face_to_direction(&TangentWarp, nf, ns, nt);
        assert_eq!(
            f_active.height(on_edge).to_bits(),
            f_active.height(on_edge_nbr).to_bits(),
            "shared cube-edge direction must match bit-for-bit"
        );
        let eps = 1e-7;
        let a = f_active.height(face_to_direction(&TangentWarp, Face(0), 1.0 - eps, v_t));
        let b = f_active.height(face_to_direction(&TangentWarp, Face(0), 1.0 + eps, v_t));
        assert!((a - b).abs() <= 1e-2, "cube-edge continuity jump too large at t={v_t}: {a} vs {b}");
    }
    // Ensure break-up actually shifts evaluated relief on at least one point.
    let f_no_bu = {
        let mut t = active_table.clone();
        t.recipes[0].when_breakup.clear();
        t.recipes[0].response_slope_breakup = 0.0;
        t.recipes[0].response_height_breakup = 0.0;
        with_table(&src, &layer, &t, &[])
    };
    let h_no_bu = bits(&f_no_bu.heights(&edge_pts));
    assert_ne!(t1, h_no_bu, "break-up must change evaluated heights when active");
}
