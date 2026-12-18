// spec: TEST-241
//! Tier A, TEST-241 (S-Erosion-10 E1): the shore fade's water gates of GEN-234 over synthetic fixtures, counted as separate checks and printed.
//!
//! The world is a tiny planet (radius 16.3 km, so a layer cell and a bake cell are 100 m, the production cell) with a flat plateau of 300 m, a layer that carves lakes with steep and flat rims
//! and a cascade on face 0, and a base that carries a flat coast and a cliff coast at the cube edge of the +X and +Y faces. The lakes' masks are built from the field's own `B + L`
//! (a field without lakes), the sea lies at 0 m. The relief is read through `relief_sample_at` with the noise table and with a table whose rock recipe is a stamp recipe.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::hash::{hash_u64s, SplitMix64};
use planet_core::{Face, Vec3};
use planet_generators::bake::face::{fill_code, fill_m};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::erosion::{ErosionField, ErosionGenerator};
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::global::{GlobalSample, LatticeSource, ReadError};
use planet_generators::lake_water::{LakeCell, LakeMaskSource};
use planet_generators::local_relief::stamps::{Exemplar, StampPack};
use planet_generators::local_relief::{LAKE_REACH_CELLS, LAKE_REACH_FULL_CELLS};
use planet_generators::water_halo::WaterHalo;
use planet_world_def::{BodyId, GenContext, WorldDefinition};

const R: f64 = 16_297.0;
const SEED: u64 = 7;
const KEY: [u8; 16] = [9; 16];
const RES: usize = 256;
const TILE: usize = 64;
const SEA: f64 = 0.0;
/// The plateau's height, metres.
const PLATEAU: f64 = 300.0;
/// One layer cell in radians at a face's centre.
const CELL_RAD: f64 = core::f64::consts::FRAC_PI_2 / RES as f64;
/// The fixtures' pair distance: 1e-7 layer cells.
const PAIR: f64 = 1e-7;
/// One millimetre.
const MM: f64 = 1e-3;

// ---------------------------------------------------------------------------------------------------------------- the world

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A tangent basis at `c`.
fn basis(c: Vec3) -> (Vec3, Vec3) {
    let a = if c.x.abs() < 0.9 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
    let e1 = c.cross(a).normalized();
    (e1, c.cross(e1))
}

/// The point at angle `theta` from `c` towards azimuth `phi`.
fn offset(c: Vec3, theta: f64, phi: f64) -> Vec3 {
    let (e1, e2) = basis(c);
    (c * libm::cos(theta) + (e1 * libm::cos(phi) + e2 * libm::sin(phi)) * libm::sin(theta)).normalized()
}

fn flat_centre() -> Vec3 {
    Vec3::new(1.0, 1.0, 0.5).normalized()
}

fn cliff_centre() -> Vec3 {
    Vec3::new(1.0, 1.0, -0.5).normalized()
}

fn cells_from(d: Vec3, c: Vec3) -> f64 {
    libm::acos(d.dot(c).clamp(-1.0, 1.0)) / CELL_RAD
}

/// The bake's elevation at a direction: the plateau, a flat coast (a sea of 12 cells, then a shelf rising 0.1 m a cell from -0.5 m to 2.5 m) and a cliff coast (a sea of 12 cells and a
/// step of 5 to 300 m by azimuth over 2 cells), both centred on the cube edge of +X and +Y.
fn base_at(d: Vec3) -> f64 {
    let r = cells_from(d, flat_centre());
    let shelf = if r < 12.0 { -0.5 } else { (-0.5 + 0.1 * (r - 12.0)).min(2.5) };
    let m = smoothstep(55.0, 90.0, r);
    let e_flat = shelf * (1.0 - m) + PLATEAU * m;
    let c = cliff_centre();
    let r = cells_from(d, c);
    let (e1, e2) = basis(c);
    let phi = libm::atan2(d.dot(e2), d.dot(e1));
    let step = libm::exp(libm::log(5.0) + (libm::log(300.0) - libm::log(5.0)) * (0.5 + 0.5 * libm::sin(phi)));
    let cliff = -20.0 + (step + 20.0) * smoothstep(11.0, 13.0, r);
    let m = smoothstep(25.0, 60.0, r);
    let e_cliff = cliff * (1.0 - m) + PLATEAU * m;
    e_flat + e_cliff - PLATEAU
}

struct Base;

impl LatticeSource for Base {
    fn res(&self) -> u32 {
        RES as u32
    }
    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        let d = face_to_direction(&TangentWarp, face, 2.0 * f64::from(i) / RES as f64 - 1.0, 2.0 * f64::from(j) / RES as f64 - 1.0);
        let e = base_at(d);
        Ok(GlobalSample {
            continent: if e > SEA { 1.0 } else { -1.0 },
            elevation_m: e as f32,
            temperature_c: 10.0,
            precipitation_mm: 800.0,
        })
    }
}

// The lakes (centre cell, bowl radius in cells) on face 0.
const LAKE_A: (f64, f64) = (90.0, 90.0);
const LAKE_B: (f64, f64) = (90.0, 150.0);
const LAKE_C1: (f64, f64) = (150.0, 90.0);
const LAKE_C2: (f64, f64) = (165.0, 90.0);
/// The ledge lake's patch (cells `i0..=i0 + 2`, `j0..=j0 + 2`) beside a tilted ground.
const LEDGE: (i64, i64) = (150, 150);

fn dist(i: usize, j: usize, c: (f64, f64)) -> f64 {
    libm::hypot(i as f64 - c.0, j as f64 - c.1)
}

/// The layer's change on face 0 in metres.
fn layer_value(face: u8, i: usize, j: usize) -> f64 {
    if face != 0 {
        return 0.0;
    }
    let steep_a = -200.0 * (1.0 - smoothstep(4.0, 6.0, dist(i, j, LAKE_A)));
    let flat_b = -6.0 * (1.0 - smoothstep(0.0, 14.0, dist(i, j, LAKE_B)));
    let c1 = -100.0 * (1.0 - smoothstep(3.0, 5.0, dist(i, j, LAKE_C1)));
    let c2 = -60.0 * (1.0 - smoothstep(3.0, 5.0, dist(i, j, LAKE_C2)));
    let tilt = 0.3 * (i as f64 - 150.0).clamp(-3.0, 20.0) * (1.0 - smoothstep(4.0, 8.0, libm::fabs(j as f64 - 151.0)));
    steep_a + flat_b + c1 + c2 + tilt
}

const LAYER_ID: u64 = 0x7265_6c73;

struct ShoreLayer {
    grid: TileGrid,
    range: (f64, f64),
    held: Mutex<HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl ShoreLayer {
    fn new() -> ShoreLayer {
        let (mut lo, mut hi) = (0.0f64, 0.0f64);
        for j in 0..RES {
            for i in 0..RES {
                let v = layer_value(0, i, j);
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        ShoreLayer { grid: TileGrid { cells: RES, tile: TILE, halo: 8, radius_m: R }, range: (lo, hi), held: Mutex::default() }
    }
}

impl LayerSource for ShoreLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if let Some(t) = self.held.lock().unwrap().get(&(face.0, ti, tj)) {
            return Ok(Some(t.clone()));
        }
        let core: Vec<f32> =
            (0..TILE * TILE).map(|k| layer_value(face.0, ti as usize * TILE + k % TILE, tj as usize * TILE + k / TILE) as f32).collect();
        let stats = TileStats {
            land_cells: 0,
            thermal_passes: 0,
            thermal_moving_at_cap: 0,
            eroded_m3: 0.0,
            deposited_m3: 0.0,
            exported_m3: 0.0,
            clamped_cells: 0,
        };
        let _ = (fill_code, fill_m);
        let result =
            TileResult { id: PassTile { face, ti, tj }, core, deposited: Vec::new(), fill: Vec::new(), heights: Vec::new(), stats };
        let tile = Arc::new(LayerTile::new(Arc::new(result.with_fill_added()), TILE)?);
        self.held.lock().unwrap().insert((face.0, ti, tj), tile.clone());
        Ok(Some(tile))
    }
    fn global_range(&self) -> (f64, f64) {
        self.range
    }
    fn id(&self) -> u64 {
        LAYER_ID
    }
}

fn cell_dir(i: usize, j: usize) -> Vec3 {
    at_cell(i as f64, j as f64)
}

/// The direction at fractional cell coordinates of face 0 (a cell's centre at its integer coordinates).
fn at_cell(x: f64, y: f64) -> Vec3 {
    face_to_direction(&TangentWarp, Face(0), 2.0 * (x + 0.5) / RES as f64 - 1.0, 2.0 * (y + 0.5) / RES as f64 - 1.0)
}

/// The lakes' mask: bowl cells with their level, and which of them are wet.
struct Lakes {
    bowl: HashMap<(i64, i64), (bool, f64, u32)>,
}

impl LakeMaskSource for Lakes {
    fn cells(&self) -> usize {
        RES
    }
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        if face.0 != 0 {
            return Ok(None);
        }
        Ok(self.bowl.get(&(i, j)).filter(|c| c.0).map(|c| LakeCell { face, index: c.2, level_m: c.1 }))
    }
    fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        if face.0 != 0 {
            return Ok(None);
        }
        Ok(self.bowl.get(&(i, j)).map(|c| LakeCell { face, index: c.2, level_m: c.1 }))
    }
    fn identity(&self) -> u64 {
        hash_u64s(0x7368_6f72, &[self.bowl.len() as u64])
    }
}

// ---------------------------------------------------------------------------------------------------------------- the tables

fn exemplar(seed: u64, n: usize) -> Exemplar {
    // a bilinear read of a hashed 9 x 9 lattice plus a hashed texel noise, zero mean and unit RMS, the negative side scaled to -3.4 and the positive to 3
    let lat = |a: usize, b: usize| (hash_u64s(seed, &[a as u64, b as u64]) >> 11) as f64 / (1u64 << 53) as f64 - 0.5;
    let mut h = Vec::with_capacity(n * n);
    for j in 0..n {
        for i in 0..n {
            let (x, y) = (i as f64 * 8.0 / (n - 1) as f64, j as f64 * 8.0 / (n - 1) as f64);
            let (a, b) = (x.floor() as usize, y.floor() as usize);
            let (fx, fy) = (x - a as f64, y - b as f64);
            let v = lat(a, b) * (1.0 - fx) * (1.0 - fy)
                + lat(a + 1, b) * fx * (1.0 - fy)
                + lat(a, b + 1) * (1.0 - fx) * fy
                + lat(a + 1, b + 1) * fx * fy;
            h.push(v + 0.15 * (hash_u64s(seed ^ 0x55, &[i as u64, j as u64]) >> 11) as f64 / (1u64 << 53) as f64);
        }
    }
    let mean = h.iter().sum::<f64>() / h.len() as f64;
    let rms = libm::sqrt(h.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / h.len() as f64);
    let v: Vec<f64> = h.iter().map(|v| (v - mean) / rms).collect();
    let (lo, hi) = (v.iter().cloned().fold(f64::INFINITY, f64::min), v.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
    let out: Vec<f32> = v.iter().map(|x| if *x < 0.0 { (x * 3.4 / -lo) as f32 } else { (x * 3.0 / hi) as f32 }).collect();
    Exemplar { n, h: out }
}

fn pack() -> Arc<StampPack> {
    Arc::new(StampPack::new(vec![("rock".into(), 2.0, (0..3).map(|k| exemplar(0x5a + k, 64)).collect())]).expect("a valid pack"))
}

const NOISE_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_noise.toml");
const STAMPS_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_stamps.toml");

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Noise,
    Stamps,
}

// ---------------------------------------------------------------------------------------------------------------- the suite

struct Suite {
    field: ErosionField<'static>,
}

fn field_for(kind: Kind, lakes: Option<Arc<Lakes>>) -> ErosionField<'static> {
    static BASE: Base = Base;
    let def = WorldDefinition::single_planet(R, SEED);
    let g = ErosionGenerator;
    let plain = g.field_c1(&GenContext::new(&def), BodyId::PLANET, &BASE, KEY).unwrap();
    let layer = Arc::new(ErosionLayer::new(Arc::new(ShoreLayer::new())).unwrap());
    let mut f = plain.with_layer(layer, SEA).unwrap();
    if let Some(l) = lakes {
        f = f.with_water_halo(Arc::new(WaterHalo::new(Some(l)))).unwrap();
    }
    let (text, packs) = match kind {
        Kind::Noise => (NOISE_TOML, Vec::new()),
        Kind::Stamps => (STAMPS_TOML, vec![pack()]),
    };
    let wd = planet_world_def::toml_io::parse_definition(text).expect("the fixture table loads");
    let table = wd.relief(BodyId(0)).expect("a relief table");
    f.with_relief_table(table, &packs).unwrap()
}

fn build(kind: Kind) -> Suite {
    let f0 = field_for(kind, None);
    let bl = |i: usize, j: usize| f0.relief_sample_at(cell_dir(i, j)).bl;
    let mut bowl = HashMap::new();
    let mut add_disc = |c: (f64, f64), r: f64, level: f64, index: u32| {
        for j in 0..RES {
            for i in 0..RES {
                if dist(i, j, c) <= r {
                    let wet = bl(i, j) < level;
                    bowl.insert((i as i64, j as i64), (wet, level, index));
                }
            }
        }
    };
    add_disc(LAKE_A, 8.0, bl(90, 90) + 60.0, 0);
    add_disc(LAKE_B, 16.0, bl(90, 150) + 2.0, 1);
    add_disc(LAKE_C1, 6.0, bl(150, 90) + 40.0, 2);
    add_disc(LAKE_C2, 6.0, bl(165, 90) + 30.0, 3);
    // the ledge: a 3 x 3 patch whose level is the ground's two and a half cells east of it
    let level_d = f0.relief_sample_at(at_cell(LEDGE.0 as f64 + 4.5, 151.0)).h_pre;
    for j in LEDGE.1..LEDGE.1 + 3 {
        for i in LEDGE.0..LEDGE.0 + 3 {
            bowl.insert((i, j), (bl(i as usize, j as usize) < level_d, level_d, 4));
        }
    }
    let field = field_for(kind, Some(Arc::new(Lakes { bowl })));
    Suite { field }
}

fn suite(kind: Kind) -> &'static Suite {
    static NOISE: OnceLock<Suite> = OnceLock::new();
    static STAMPS: OnceLock<Suite> = OnceLock::new();
    match kind {
        Kind::Noise => NOISE.get_or_init(|| build(Kind::Noise)),
        Kind::Stamps => STAMPS.get_or_init(|| build(Kind::Stamps)),
    }
}

// ---------------------------------------------------------------------------------------------------------------- the counts

const CLASSES: [&str; 6] = ["steep lake", "flat lake", "cascade", "ledge lake", "flat coast", "cliff coast"];
/// Points a class (the random ones and the fine grid together), 6 classes a kind.
const PER_CLASS: usize = 220_000;

fn uniform(rng: &mut SplitMix64, a: f64, b: f64) -> f64 {
    a + (b - a) * rng.next_f64()
}

/// The sample points of each class: random points over the shaped region and a fine grid round it.
fn points() -> Vec<(usize, Vec<Vec3>)> {
    let mut sets = Vec::new();
    let boxes: [(usize, [f64; 4], f64); 4] = [
        (0, [76.0, 104.0, 76.0, 104.0], 0.1),
        (1, [66.0, 114.0, 126.0, 174.0], 0.15),
        (2, [140.0, 175.0, 80.0, 100.0], 0.1),
        (3, [144.0, 164.0, 146.0, 156.0], 0.08),
    ];
    for (class, [x0, x1, y0, y1], step) in boxes {
        let mut v = Vec::new();
        let mut y = y0;
        while y < y1 {
            let mut x = x0;
            while x < x1 {
                v.push(at_cell(x, y));
                x += step;
            }
            y += step;
        }
        let mut rng = SplitMix64(0x1000 + class as u64);
        while v.len() < PER_CLASS {
            v.push(at_cell(uniform(&mut rng, x0, x1), uniform(&mut rng, y0, y1)));
        }
        sets.push((class, v));
    }
    for (class, c) in [(4usize, flat_centre()), (5, cliff_centre())] {
        let mut v = Vec::new();
        let (nr, np) = (420usize, 420usize);
        for a in 0..nr {
            for b in 0..np {
                let r = 8.0 + 42.0 * (a as f64 + 0.5) / nr as f64;
                v.push(offset(c, r * CELL_RAD, core::f64::consts::TAU * (b as f64 + 0.37) / np as f64));
            }
        }
        let mut rng = SplitMix64(0x2000 + class as u64);
        while v.len() < PER_CLASS {
            // uniform in area over the annulus 8..50 cells
            let r = libm::sqrt(uniform(&mut rng, 64.0, 2500.0));
            v.push(offset(c, r * CELL_RAD, uniform(&mut rng, 0.0, core::f64::consts::TAU)));
        }
        sets.push((class, v));
    }
    sets
}

#[derive(Clone, Copy, Default)]
struct Acc {
    n: u64,
    land: u64,
    /// points in a bowl cell under their level (`in_bowl`, `h_pre < level`), those drawn above it, and the highest `h - level` of them
    lift_n: u64,
    lift: u64,
    lift_max: f64,
    /// `h_pre >= sea` drawn under the sea, and the lowest `h - sea` of those points
    cut_sea: u64,
    cut_sea_min: f64,
    /// `h_pre > level`, `w_r = 1`, drawn under the level; the lowest `h - level`
    cut_lake: u64,
    cut_lake_min: f64,
    /// `0 < w_r < 1`, `h_pre >= level`, drawn under the level; the lowest `h - level`
    partial: u64,
    partial_min: f64,
    /// binds before the net: all, by kind (sea, lake with `w_r = 1`, lake in the fade) with the deepest of each
    binds: u64,
    bind_n: [u64; 3],
    bind_depth: [f64; 3],
    /// points within 2 cells of a bowl cell, steep (slope over 20 degrees) and not, with their binds
    rim_n: u64,
    rim_binds: u64,
    flat_n: u64,
    flat_binds: u64,
    /// points with a nonzero relief and the largest negative bound seen
    relief_n: u64,
    a_neg_max: f64,
}

impl Acc {
    fn new() -> Acc {
        Acc {
            lift_max: f64::NEG_INFINITY,
            cut_sea_min: f64::INFINITY,
            cut_lake_min: f64::INFINITY,
            partial_min: f64::INFINITY,
            ..Acc::default()
        }
    }
    fn merge(&mut self, o: &Acc) {
        self.n += o.n;
        self.land += o.land;
        self.lift_n += o.lift_n;
        self.lift += o.lift;
        self.lift_max = self.lift_max.max(o.lift_max);
        self.cut_sea += o.cut_sea;
        self.cut_sea_min = self.cut_sea_min.min(o.cut_sea_min);
        self.cut_lake += o.cut_lake;
        self.cut_lake_min = self.cut_lake_min.min(o.cut_lake_min);
        self.partial += o.partial;
        self.partial_min = self.partial_min.min(o.partial_min);
        self.binds += o.binds;
        for k in 0..3 {
            self.bind_n[k] += o.bind_n[k];
            self.bind_depth[k] = self.bind_depth[k].max(o.bind_depth[k]);
        }
        self.rim_n += o.rim_n;
        self.rim_binds += o.rim_binds;
        self.flat_n += o.flat_n;
        self.flat_binds += o.flat_binds;
        self.relief_n += o.relief_n;
        self.a_neg_max = self.a_neg_max.max(o.a_neg_max);
    }
}

fn read(field: &ErosionField, class: usize, d: Vec3, acc: &mut [Acc; 6]) {
    let a = &mut acc[class];
    let s = field.relief_sample_at(d);
    a.n += 1;
    if !(s.h.is_finite() && s.h_pre.is_finite()) {
        return;
    }
    if s.h_pre > SEA {
        a.land += 1;
    }
    if s.r != 0.0 {
        a.relief_n += 1;
        a.a_neg_max = a.a_neg_max.max(s.a_neg);
    }
    let lake = s.level.is_finite();
    // bowl lift
    if s.in_bowl && lake && s.h_pre < s.level {
        a.lift_n += 1;
        a.lift_max = a.lift_max.max(s.h - s.level);
        if s.h > s.level {
            a.lift += 1;
        }
    }
    // water-level cut after the net
    if s.h_pre >= SEA {
        a.cut_sea_min = a.cut_sea_min.min(s.h - SEA);
        if s.h < SEA {
            a.cut_sea += 1;
        }
    }
    if lake && s.h_pre > s.level && s.w_r == 1.0 {
        a.cut_lake_min = a.cut_lake_min.min(s.h - s.level);
        if s.h < s.level {
            a.cut_lake += 1;
        }
    }
    if lake && s.w_r > 0.0 && s.w_r < 1.0 && s.h_pre >= s.level && s.h < s.level {
        a.partial += 1;
        a.partial_min = a.partial_min.min(s.h - s.level);
    }
    // binds before the net, by the nearest bowl's distance
    let near = if lake { field.relief_nearest_bowl(d) } else { None };
    let bind = s.bind_sea || s.bind_lake;
    if s.h_pre > SEA && bind {
        a.binds += 1;
        if s.bind_sea {
            a.bind_n[0] += 1;
            a.bind_depth[0] = a.bind_depth[0].max(SEA - s.h_nonet);
        }
        if s.bind_lake {
            let k = if s.w_r >= 1.0 { 1 } else { 2 };
            a.bind_n[k] += 1;
            a.bind_depth[k] = a.bind_depth[k].max(s.level - s.h_nonet);
        }
    }
    // rims and flat shores within 2 cells of a bowl cell
    if let Some((_, _, dc, _)) = near {
        if dc <= LAKE_REACH_FULL_CELLS && s.h_pre > SEA {
            let slope = field.relief_point_drivers(d).map(|(g, _)| libm::atan(g.length()).to_degrees()).unwrap_or(0.0);
            if slope > 20.0 {
                a.rim_n += 1;
                a.rim_binds += u64::from(bind);
            } else {
                a.flat_n += 1;
                a.flat_binds += u64::from(bind);
            }
        }
    }
}

fn count(kind: Kind) -> &'static [Acc; 6] {
    static NOISE: OnceLock<[Acc; 6]> = OnceLock::new();
    static STAMPS: OnceLock<[Acc; 6]> = OnceLock::new();
    let cell = if kind == Kind::Noise { &NOISE } else { &STAMPS };
    cell.get_or_init(|| {
        let s = suite(kind);
        let t0 = std::time::Instant::now();
        let all: Vec<(usize, Vec3)> = points().into_iter().flat_map(|(c, v)| v.into_iter().map(move |d| (c, d))).collect();
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(12);
        let chunk = all.len().div_ceil(threads);
        let parts: Vec<[Acc; 6]> = std::thread::scope(|sc| {
            let hs: Vec<_> = all
                .chunks(chunk)
                .map(|ch| {
                    let f = &s.field;
                    sc.spawn(move || {
                        let mut acc = [Acc::new(); 6];
                        for (c, d) in ch {
                            read(f, *c, *d, &mut acc);
                        }
                        acc
                    })
                })
                .collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let mut total = [Acc::new(); 6];
        for p in &parts {
            for k in 0..6 {
                total[k].merge(&p[k]);
            }
        }
        let sum = total.iter().fold(Acc::new(), |mut a, b| {
            a.merge(b);
            a
        });
        println!("[{kind:?}] {} points ({} land) in {:.1} s on {threads} threads", sum.n, sum.land, t0.elapsed().as_secs_f64());
        for (k, a) in total.iter().enumerate() {
            println!(
                "[{kind:?}] {:<11} n {:>7} land {:>7} relief!=0 {:>7} a_neg_max {:.3} | lift {}/{} (max h-level {:.4}) | cut sea {} (min h-sea {:.3e}) | cut lake {} (min {:.3e}) | partial {} (min {:.4}) | binds {} [sea {} d {:.4}, lake {} d {:.4}, fade {} d {:.4}] | rim {} binds {} | flat shore {} binds {}",
                CLASSES[k],
                a.n,
                a.land,
                a.relief_n,
                a.a_neg_max,
                a.lift,
                a.lift_n,
                a.lift_max,
                a.cut_sea,
                a.cut_sea_min,
                a.cut_lake,
                a.cut_lake_min,
                a.partial,
                a.partial_min,
                a.binds,
                a.bind_n[0],
                a.bind_depth[0],
                a.bind_n[1],
                a.bind_depth[1],
                a.bind_n[2],
                a.bind_depth[2],
                a.rim_n,
                a.rim_binds,
                a.flat_n,
                a.flat_binds
            );
        }
        total
    })
}

fn total(kind: Kind) -> Acc {
    count(kind).iter().fold(Acc::new(), |mut a, b| {
        a.merge(b);
        a
    })
}

fn bowl_lift(kind: Kind) {
    // spec: GEN-234, TEST-241
    let t = total(kind);
    println!(
        "[{kind:?}] bowl lift: {} of {} bowl points under their level drawn above it (highest h - level {:.4} m)",
        t.lift, t.lift_n, t.lift_max
    );
    assert!(t.lift_n > 1000, "the fixture has {} bowl points under their level", t.lift_n);
    assert_eq!(t.lift, 0, "bowl points drawn above their lake's level (highest h - level {} m)", t.lift_max);
}

fn cut_sea(kind: Kind) {
    // spec: GEN-234, TEST-241
    let t = total(kind);
    println!("[{kind:?}] sea cut after the net: {} (lowest h - sea {:.3e} m)", t.cut_sea, t.cut_sea_min);
    assert!(t.land > 100_000, "the fixture has {} land points", t.land);
    assert_eq!(t.cut_sea, 0, "points with h_pre >= sea drawn under the sea (lowest h - sea {} m)", t.cut_sea_min);
}

fn cut_lake(kind: Kind) {
    // spec: GEN-234, TEST-241
    let t = total(kind);
    println!(
        "[{kind:?}] lake cut after the net: {} (lowest h - level {:.3e} m); partial cuts (0 < w_r < 1): {} (lowest h - level {:.4} m)",
        t.cut_lake, t.cut_lake_min, t.partial, t.partial_min
    );
    assert_eq!(t.cut_lake, 0, "points over a level with w_r = 1 drawn under it (lowest h - level {} m)", t.cut_lake_min);
}

/// The totals without the ledge lake: its ground is built to cross a level inside the fade ring, so it is an adversary for the continuity checks, not a sample of land.
fn total_without_ledge(kind: Kind) -> Acc {
    count(kind).iter().enumerate().filter(|(k, _)| *k != 3).fold(Acc::new(), |mut a, (_, b)| {
        a.merge(b);
        a
    })
}

fn binds(kind: Kind) {
    // spec: GEN-234, TEST-241
    let (t, l) = (total_without_ledge(kind), &count(kind)[3]);
    let per_million = t.binds as f64 * 1e6 / t.land as f64;
    println!(
        "[{kind:?}] binds before the net: {} of {} land points = {per_million:.2} per 10^6 (ledge lake apart: {} of {} land points, deepest {:.5} m); sea {} (deepest {:.5} m), lake w_r = 1 {} (deepest {:.5} m), lake in the fade 2 < d < 3 {} (deepest {:.5} m)",
        t.binds, t.land, l.binds, l.land, l.bind_depth[2], t.bind_n[0], t.bind_depth[0], t.bind_n[1], t.bind_depth[1], t.bind_n[2], t.bind_depth[2]
    );
    assert!(t.land >= 1_000_000, "{} land points", t.land);
    assert!(per_million <= 5.0, "{} binds in {} land points = {per_million:.2} per 10^6, at most 5", t.binds, t.land);
}

fn bind_depth(kind: Kind) {
    // spec: GEN-234, TEST-241
    let t = total(kind);
    let deepest = t.bind_depth.iter().cloned().fold(0.0, f64::max);
    println!(
        "[{kind:?}] deepest bind {deepest:.5} m (sea {:.5}, lake d <= 2 {:.5}, lake 2 < d < 3 {:.5}); LAKE_REACH_CELLS {LAKE_REACH_CELLS}",
        t.bind_depth[0], t.bind_depth[1], t.bind_depth[2]
    );
    assert!(
        deepest <= 0.1,
        "a bind {deepest} m under its level (sea {}, lake d <= 2 {}, lake 2 < d < 3 {})",
        t.bind_depth[0],
        t.bind_depth[1],
        t.bind_depth[2]
    );
}

fn rims(kind: Kind) {
    // spec: GEN-234, TEST-241
    let t = total(kind);
    println!(
        "[{kind:?}] within 2 cells of a bowl cell: steep rim points (slope over 20 degrees) {} with {} binds; flat shore points {} with {} binds",
        t.rim_n, t.rim_binds, t.flat_n, t.flat_binds
    );
    assert!(t.rim_n > 1000, "the fixture has {} steep rim points", t.rim_n);
    assert_eq!(t.rim_binds, 0, "steep rim points within 2 cells of a bowl cell with a bind");
}

// spec: GEN-234, TEST-241
#[test]
fn noise_bowl_lift() {
    bowl_lift(Kind::Noise);
}

// spec: GEN-234, TEST-241
#[test]
fn noise_cut_sea() {
    cut_sea(Kind::Noise);
}

// spec: GEN-234, TEST-241
#[test]
fn noise_cut_lake() {
    cut_lake(Kind::Noise);
}

// spec: GEN-234, TEST-241
#[test]
fn noise_binds() {
    binds(Kind::Noise);
}

// spec: GEN-234, TEST-241
#[test]
fn noise_bind_depth() {
    bind_depth(Kind::Noise);
}

// spec: GEN-234, TEST-241
#[test]
fn noise_rims() {
    rims(Kind::Noise);
}

// spec: GEN-234, TEST-241
#[test]
fn stamps_bowl_lift() {
    bowl_lift(Kind::Stamps);
}

// spec: GEN-234, TEST-241
#[test]
fn stamps_cut_sea() {
    cut_sea(Kind::Stamps);
}

// spec: GEN-234, TEST-241
#[test]
fn stamps_cut_lake() {
    cut_lake(Kind::Stamps);
}

// spec: GEN-234, TEST-241
#[test]
fn stamps_binds() {
    binds(Kind::Stamps);
}

// spec: GEN-234, TEST-241
#[test]
fn stamps_bind_depth() {
    bind_depth(Kind::Stamps);
}

// spec: GEN-234, TEST-241
#[test]
fn stamps_rims() {
    rims(Kind::Stamps);
}

// ---------------------------------------------------------------------------------------------------------------- continuity

fn h(f: &ErosionField, d: Vec3) -> f64 {
    f.relief_sample_at(d).h
}

fn pair_step(f: &ErosionField, x: f64, y: f64) -> f64 {
    (h(f, at_cell(x - PAIR / 2.0, y)) - h(f, at_cell(x + PAIR / 2.0, y))).abs()
}

/// Bisection of the sign change of `g` on the segment from `a` to `b` of cell coordinates; the crossing's coordinates.
fn bisect(g: &dyn Fn(f64, f64) -> f64, a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    let ga = g(a.0, a.1);
    for _ in 0..60 {
        let m = 0.5 * (lo + hi);
        let gm = g(a.0 + (b.0 - a.0) * m, a.1 + (b.1 - a.1) * m);
        if (gm > 0.0) == (ga > 0.0) {
            lo = m;
        } else {
            hi = m;
        }
    }
    let m = 0.5 * (lo + hi);
    (a.0 + (b.0 - a.0) * m, a.1 + (b.1 - a.1) * m)
}

/// Pairs 1e-7 cells apart across the crossings of `g` (a function of cell coordinates), found along random short segments inside `region`; returns (crossings, worst step, binds at a crossing).
fn crossings(
    f: &ErosionField,
    region: [f64; 4],
    seed: u64,
    tries: usize,
    g: &dyn Fn(f64, f64) -> f64,
    bind_at: &dyn Fn(f64, f64) -> bool,
) -> (usize, f64, usize) {
    let mut rng = SplitMix64(seed);
    let (mut found, mut worst, mut binds) = (0usize, 0.0f64, 0usize);
    for _ in 0..tries {
        let a = (uniform(&mut rng, region[0], region[1]), uniform(&mut rng, region[2], region[3]));
        let ang = uniform(&mut rng, 0.0, core::f64::consts::TAU);
        let len = 0.6;
        let b = (a.0 + len * libm::cos(ang), a.1 + len * libm::sin(ang));
        let (ga, gb) = (g(a.0, a.1), g(b.0, b.1));
        if !(ga.is_finite() && gb.is_finite()) || (ga > 0.0) == (gb > 0.0) {
            continue;
        }
        let x = bisect(g, a, b);
        found += 1;
        // a pair across the crossing along the segment, and along both axes
        let (ux, uy) = (libm::cos(ang), libm::sin(ang));
        let p = (x.0 - ux * PAIR / 2.0, x.1 - uy * PAIR / 2.0);
        let q = (x.0 + ux * PAIR / 2.0, x.1 + uy * PAIR / 2.0);
        worst = worst.max((h(f, at_cell(p.0, p.1)) - h(f, at_cell(q.0, q.1))).abs());
        worst = worst.max(pair_step(f, x.0, x.1));
        binds += usize::from(bind_at(x.0, x.1));
    }
    let _ = f;
    (found, worst, binds)
}

fn distance_of(f: &ErosionField, x: f64, y: f64) -> f64 {
    f.relief_nearest_bowl(at_cell(x, y)).map_or(f64::NAN, |b| b.2)
}

fn reach_continuity(kind: Kind) {
    // spec: GEN-234, TEST-241
    let f = &suite(kind).field;
    let regions = [
        ("steep lake", [76.0, 104.0, 76.0, 104.0]),
        ("flat lake", [66.0, 114.0, 126.0, 174.0]),
        ("cascade", [140.0, 175.0, 80.0, 100.0]),
        ("ledge", [144.0, 164.0, 146.0, 156.0]),
    ];
    for target in [LAKE_REACH_FULL_CELLS, LAKE_REACH_CELLS] {
        let g = |x: f64, y: f64| {
            let d = distance_of(f, x, y);
            if d.is_nan() {
                // beyond the reach: the distance is at least the reach
                LAKE_REACH_CELLS - target + 1e-9
            } else {
                d - target
            }
        };
        let mut all = (0usize, 0.0f64);
        for (k, (name, region)) in regions.iter().enumerate() {
            let (n, worst, _) = crossings(f, *region, 0x300 + k as u64, 6000, &g, &|_, _| false);
            println!("[{kind:?}] continuity across d = {target} of the nearest bowl: {name}: {n} crossings, worst step {worst:.3e} m");
            all.0 += n;
            all.1 = all.1.max(worst);
        }
        assert!(all.0 > 100, "{} crossings of d = {target}", all.0);
        assert!(all.1 < MM, "a step of {} m across the reach's distance {target}", all.1);
    }
}

fn level_continuity(kind: Kind) {
    // spec: GEN-234, TEST-241
    let f = &suite(kind).field;
    let regions = [
        ("steep lake", [76.0, 104.0, 76.0, 104.0]),
        ("flat lake", [66.0, 114.0, 126.0, 174.0]),
        ("cascade", [140.0, 175.0, 80.0, 100.0]),
        ("ledge", [144.0, 164.0, 146.0, 156.0]),
    ];
    // h_pre - level in the fade ring 2 < d < 3
    let g = |x: f64, y: f64| {
        let s = f.relief_sample_at(at_cell(x, y));
        let d = distance_of(f, x, y);
        if s.level.is_finite() && d > LAKE_REACH_FULL_CELLS && d < LAKE_REACH_CELLS {
            s.h_pre - s.level
        } else {
            f64::NAN
        }
    };
    let bind_at = |x: f64, y: f64| {
        // a forced bind: some point within 0.02 cells of the crossing binds
        (-2..=2).any(|k| (-2..=2).any(|l| f.relief_sample_at(at_cell(x + 0.01 * k as f64, y + 0.01 * l as f64)).bind_lake))
    };
    let mut all = (0usize, 0.0f64, 0usize);
    for (k, (name, region)) in regions.iter().enumerate() {
        let (n, worst, binds) = crossings(f, *region, 0x400 + k as u64, 20_000, &g, &bind_at);
        println!("[{kind:?}] continuity across h_pre = level in the 2-3 cell ring: {name}: {n} crossings ({binds} with a bind within 0.02 cells), worst step {worst:.3e} m");
        all.0 += n;
        all.1 = all.1.max(worst);
        all.2 += binds;
    }
    println!("[{kind:?}] h_pre = level crossings: {}, with a forced bind {}", all.0, all.2);
    assert!(all.0 > 20, "{} crossings of h_pre = level in the ring", all.0);
    assert!(all.1 < MM, "a step of {} m across h_pre = level in the 2-3 cell ring", all.1);
}

fn band_continuity(kind: Kind) {
    // spec: GEN-234, TEST-241
    let f = &suite(kind).field;
    let c = flat_centre();
    // the band's top on the flat coast: h_pre - sea - band along random segments, in the polar fixture mapped to the cell plane of the coast's tangent
    let (e1, e2) = basis(c);
    let at = |x: f64, y: f64| {
        // coordinates in cells east and north of the coast's centre
        let r = libm::hypot(x, y) * CELL_RAD;
        let phi = libm::atan2(y, x);
        let _ = (e1, e2);
        offset(c, r, phi)
    };
    let g = |x: f64, y: f64| {
        let s = f.relief_sample_at(at(x, y));
        if s.f > 0.0 && s.h_pre > SEA && s.band > 0.0 && s.h_pre - SEA < 1.5 * s.band + 1.0 {
            s.h_pre - SEA - s.band
        } else {
            f64::NAN
        }
    };
    let mut rng = SplitMix64(0x500);
    let (mut found, mut worst) = (0usize, 0.0f64);
    for _ in 0..40_000 {
        let r = uniform(&mut rng, 12.0, 45.0);
        let phi = uniform(&mut rng, 0.0, core::f64::consts::TAU);
        let a = (r * libm::cos(phi), r * libm::sin(phi));
        let ang = uniform(&mut rng, 0.0, core::f64::consts::TAU);
        let b = (a.0 + 0.6 * libm::cos(ang), a.1 + 0.6 * libm::sin(ang));
        let (ga, gb) = (g(a.0, a.1), g(b.0, b.1));
        if !(ga.is_finite() && gb.is_finite()) || (ga > 0.0) == (gb > 0.0) {
            continue;
        }
        let x = bisect(&g, a, b);
        found += 1;
        let (ux, uy) = (libm::cos(ang), libm::sin(ang));
        let p = at(x.0 - ux * PAIR / 2.0, x.1 - uy * PAIR / 2.0);
        let q = at(x.0 + ux * PAIR / 2.0, x.1 + uy * PAIR / 2.0);
        worst = worst.max((h(f, p) - h(f, q)).abs());
    }
    println!(
        "[{kind:?}] continuity across the band's top (h_pre - sea = band) on the flat coast: {found} crossings, worst step {worst:.3e} m"
    );
    assert!(found > 20, "{found} crossings of the band's top");
    assert!(worst < MM, "a step of {worst} m across the band's top");
}

fn cube_edge_continuity(kind: Kind) {
    // spec: GEN-234, TEST-241
    let f = &suite(kind).field;
    let mut rng = SplitMix64(0x600);
    let mut report = Vec::new();
    for (name, c) in [("flat coast", flat_centre()), ("cliff coast", cliff_centre())] {
        // the cube edge x = y: points (a, a, z) within 50 cells of the coast's centre, pairs 1e-7 cells apart straddling the edge
        let (mut n, mut worst, mut land) = (0usize, 0.0f64, 0usize);
        while n < 6000 {
            let z = uniform(&mut rng, c.z / c.x - 0.5, c.z / c.x + 0.5);
            let p = Vec3::new(1.0, 1.0, z).normalized();
            if cells_from(p, c) > 50.0 {
                continue;
            }
            let t = Vec3::new(1.0, -1.0, 0.0) * (1.0 / core::f64::consts::SQRT_2);
            let (a, b) = ((p - t * (PAIR * CELL_RAD / 2.0)).normalized(), (p + t * (PAIR * CELL_RAD / 2.0)).normalized());
            let (fa, _, _) = direction_to_face(&TangentWarp, a);
            let (fb, _, _) = direction_to_face(&TangentWarp, b);
            if fa == fb {
                continue;
            }
            n += 1;
            let (sa, sb) = (f.relief_sample_at(a), f.relief_sample_at(b));
            if sa.h_pre > SEA && sa.f > 0.0 {
                land += 1;
            }
            worst = worst.max((sa.h - sb.h).abs());
        }
        report.push((name, n, land, worst));
    }
    for (name, n, land, worst) in &report {
        println!(
            "[{kind:?}] continuity across the cube edge on the {name}: {n} pairs ({land} on land with relief), worst step {worst:.3e} m"
        );
    }
    for (name, _, land, worst) in &report {
        assert!(*land > 100, "{name}: {land} edge pairs on land");
        assert!(*worst < MM, "{name}: a step of {worst} m across the cube edge");
    }
}

/// The largest step across the switch of the nearest lake between the two lakes of the cascade (reported).
fn cascade_switch(kind: Kind) {
    // spec: GEN-234, TEST-241
    let f = &suite(kind).field;
    let level_of = |x: f64, y: f64| f.relief_nearest_bowl(at_cell(x, y)).map_or(f64::NAN, |b| b.0);
    let (mut switches, mut worst) = (0usize, 0.0f64);
    let mut y = 83.0;
    while y <= 97.0 {
        let mut x = 156.0;
        while x < 159.0 {
            let (a, b) = (level_of(x, y), level_of(x + 0.002, y));
            if a.is_finite() && b.is_finite() && a != b {
                let g = |xx: f64, yy: f64| if level_of(xx, yy) == b { 1.0 } else { -1.0 };
                let m = bisect(&g, (x, y), (x + 0.002, y));
                let (p, q) = (at_cell(m.0 - 1e-9, m.1), at_cell(m.0 + 1e-9, m.1));
                let (sp, sq) = (f.relief_sample_at(p), f.relief_sample_at(q));
                worst = worst.max((sp.h - sq.h).abs());
                switches += 1;
            }
            x += 0.002;
        }
        y += 0.25;
    }
    println!(
        "[{kind:?}] cascade: {switches} switches of the nearest lake between the lakes, largest step of h across a switch {worst:.4e} m"
    );
    assert!(switches > 10, "{switches} switches found");
}

// spec: GEN-234, TEST-241
#[test]
fn noise_reach_continuity() {
    reach_continuity(Kind::Noise);
}

// spec: GEN-234, TEST-241
#[test]
fn noise_level_continuity() {
    level_continuity(Kind::Noise);
}

// spec: GEN-234, TEST-241
#[test]
fn noise_band_continuity() {
    band_continuity(Kind::Noise);
}

// spec: GEN-234, TEST-241
#[test]
fn noise_cube_edge_continuity() {
    cube_edge_continuity(Kind::Noise);
}

// spec: GEN-234, TEST-241
#[test]
fn noise_cascade_switch() {
    cascade_switch(Kind::Noise);
}

// spec: GEN-234, TEST-241
#[test]
fn stamps_reach_continuity() {
    reach_continuity(Kind::Stamps);
}

// spec: GEN-234, TEST-241
#[test]
fn stamps_level_continuity() {
    level_continuity(Kind::Stamps);
}

// spec: GEN-234, TEST-241
#[test]
fn stamps_band_continuity() {
    band_continuity(Kind::Stamps);
}

// spec: GEN-234, TEST-241
#[test]
fn stamps_cube_edge_continuity() {
    cube_edge_continuity(Kind::Stamps);
}

// spec: GEN-234, TEST-241
#[test]
fn stamps_cascade_switch() {
    cascade_switch(Kind::Stamps);
}

#[test]
#[ignore = "GEN-234 river line: no line placement in the field (PR 2b)"]
fn the_river_line_is_zero_on_the_trench() {
    // spec: GEN-234, TEST-241
    panic!("GEN-234 river line: `s_river` is always 1, no line placement in the field (PR 2b)");
}
