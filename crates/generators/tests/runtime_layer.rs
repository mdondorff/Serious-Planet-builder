//! Tier A, GEN-112 and GEN-102 (m9-bake PR 6): the runtime read of the erosion layer. Off unless `with_layer` is called; on, the field is the relief base plus the layer's change (read C1,
//! faded at the coast), with the crease band of the bake; the bounds hold every height and nest; the keys follow the layer. A synthetic layer on small tiles; no store, no planet bake.

use std::sync::Arc;

use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::hash::{hash_u64s, SplitMix64};
use planet_core::{Face, Vec3};
use planet_generators::bake::face::{fill_code, fill_m};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::erosion::{ErosionField, ErosionGenerator, EROSION_C1_LAYER_IMPLEMENTATION_ID, EROSION_LAYER_IMPLEMENTATION_ID};
use planet_generators::erosion_layer::{
    coast_fade, kernel_read, monotone_read, ErosionLayer, LayerSource, LayerTile, COAST_FADE_M, HARMONIC_SLOPE_PARTIALS, MAX_CAP_TILES,
    READ_SLOPE_FACTOR,
};
use planet_generators::global::{bake, GlobalGrid, GlobalSample, GridSource, LatticeSource, ReadError};
use planet_generators::height::{HeightField, MONOTONE_SLACK_M};
use planet_generators::lake_water::{LakeCell, LakeMaskSource};
use planet_generators::relief_channels::ReliefChannels;
use planet_generators::relief_lattice::ReliefLattice;
use planet_generators::water_halo::WaterHalo;
use planet_world_def::{BodyId, GenContext, WorldDefinition};

const R: f64 = 6_371_000.0;
const SEED: u64 = 7;
const KEY: [u8; 16] = [9; 16];
const CELLS: usize = 64;
/// The layer's grid: 4 x 4 tiles of 64 cells a face.
const LAYER_CELLS: usize = 256;
const TILE: usize = 64;

fn grid() -> GlobalGrid {
    let def = WorldDefinition::single_planet(R, SEED);
    let seed = GenContext::new(&def).body_seed(BodyId::PLANET).unwrap();
    bake(seed, &TangentWarp, 256, 4).unwrap()
}

fn plain<'a>(src: &'a dyn LatticeSource, c1: bool) -> ErosionField<'a> {
    let def = WorldDefinition::single_planet(R, SEED);
    let g = ErosionGenerator;
    if c1 {
        g.field_c1(&GenContext::new(&def), BodyId::PLANET, src, KEY).unwrap()
    } else {
        g.field(&GenContext::new(&def), BodyId::PLANET, src, KEY).unwrap()
    }
}

fn channels() -> ReliefChannels {
    let (kf, mf): (&dyn Fn(Vec3) -> f64, &dyn Fn(Vec3) -> f64) =
        (&|d| 1.0 + 3.0 * (0.5 + 0.5 * libm::sin(3.0 * d.x + 1.0) * libm::cos(2.0 * d.y)), &|d| 400.0 * libm::sin(4.0 * d.z) + 150.0);
    let faces = (0..6u8)
        .map(|f| {
            let (mut k, mut m) = (Vec::new(), Vec::new());
            for j in 0..=CELLS {
                for i in 0..=CELLS {
                    let d =
                        face_to_direction(&TangentWarp, Face(f), 2.0 * i as f64 / CELLS as f64 - 1.0, 2.0 * j as f64 / CELLS as f64 - 1.0);
                    k.push(kf(d) as f32);
                    m.push(mf(d) as f32);
                }
            }
            (k, m)
        })
        .collect();
    ReliefChannels::from_planes(CELLS, faces).expect("channels of a synthetic lattice")
}

fn relief<'a>(src: &'a dyn LatticeSource, c1: bool) -> ErosionField<'a> {
    plain(src, c1).with_relief(Arc::new(ReliefLattice::new(channels()).unwrap())).unwrap()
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

/// The change of the synthetic layer at cell `(i, j)` of `face`: smooth swells and a hashed cell-scale noise, metres; the tiles with `(ti + tj).is_multiple_of(5)` on face 2 are absent (0).
fn synthetic(scale: f64, seed: u64, face: u8, i: usize, j: usize) -> f64 {
    if face == 2 && (i / TILE + j / TILE).is_multiple_of(5) {
        return 0.0;
    }
    let (x, y) = (i as f64 / LAYER_CELLS as f64, j as f64 / LAYER_CELLS as f64);
    let noise = (hash_u64s(seed, &[u64::from(face), i as u64, j as u64]) >> 11) as f64 / (1u64 << 53) as f64 - 0.5;
    scale * (40.0 * libm::sin(9.0 * x + f64::from(face)) * libm::cos(7.0 * y) + 25.0 * noise)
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

type Value = Arc<dyn Fn(u8, usize, usize) -> f64 + Send + Sync>;

/// A layer held in memory, built tile by tile on demand from a function of the cell; the noisy layer leaves some tiles of face 2 absent.
struct MemoryLayer {
    grid: TileGrid,
    value: Value,
    absent: bool,
    range: (f64, f64),
    id: u64,
    /// The fill depth in metres of a cell (GEN-213), added back before the tile's pyramid is built, as the commit layer does (STRM-089).
    fill: Option<Value>,
    held: std::sync::Mutex<std::collections::HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl MemoryLayer {
    fn of(value: Value, absent: bool, id: u64) -> MemoryLayer {
        let (mut lo, mut hi) = (0.0f64, 0.0f64);
        for f in 0..6u8 {
            for j in 0..LAYER_CELLS {
                for i in 0..LAYER_CELLS {
                    let v = f64::from(value(f, i, j) as f32);
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
        }
        MemoryLayer { grid: layer_grid(), value, absent, range: (lo, hi), id, fill: None, held: Default::default() }
    }

    /// A layer whose tiles hold `value` as the stored change and `fill` as the fill plane, added back (`TileResult::with_fill_added`); the range holds the added-back cells.
    fn with_fill(value: Value, fill: Value, id: u64) -> MemoryLayer {
        let (v2, f2) = (value.clone(), fill.clone());
        let added = move |f: u8, i: usize, j: usize| f64::from(v2(f, i, j) as f32 + fill_m(fill_code(f2(f, i, j))) as f32);
        let mut m = MemoryLayer::of(Arc::new(added), false, id);
        m.value = value;
        m.fill = Some(fill);
        m
    }

    fn new(scale: f64, seed: u64) -> MemoryLayer {
        MemoryLayer::of(Arc::new(move |f, i, j| synthetic(scale, seed, f, i, j)), true, hash_u64s(0x6d65_6d6c, &[scale.to_bits(), seed]))
    }
}

impl LayerSource for MemoryLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if self.absent && face.0 == 2 && (ti + tj).is_multiple_of(5) {
            return Ok(None);
        }
        if let Some(t) = self.held.lock().unwrap().get(&(face.0, ti, tj)) {
            return Ok(Some(t.clone()));
        }
        let core: Vec<f32> =
            (0..TILE * TILE).map(|k| (self.value)(face.0, ti as usize * TILE + k % TILE, tj as usize * TILE + k / TILE) as f32).collect();
        let fill: Vec<u16> = match &self.fill {
            Some(f) => {
                (0..TILE * TILE).map(|k| fill_code(f(face.0, ti as usize * TILE + k % TILE, tj as usize * TILE + k / TILE))).collect()
            }
            None => Vec::new(),
        };
        let result =
            TileResult { id: PassTile { face, ti, tj }, core, deposited: Vec::new(), fill, heights: Vec::new(), stats: zero_stats() };
        let tile = Arc::new(LayerTile::new(Arc::new(result.with_fill_added()), TILE)?);
        self.held.lock().unwrap().insert((face.0, ti, tj), tile.clone());
        Ok(Some(tile))
    }
    fn global_range(&self) -> (f64, f64) {
        self.range
    }
    fn id(&self) -> u64 {
        self.id
    }
}

/// A smooth layer: a function of the cell's direction, so it is continuous across the cube's edges (no noise, no absent tile).
fn smooth_value(face: u8, i: usize, j: usize) -> f64 {
    let d = layer_grid().direction(Face(face), i as i64, j as i64);
    80.0 * libm::sin(5.0 * d.x + 1.0) * libm::cos(4.0 * d.y) + 60.0 * libm::sin(3.0 * d.z + 0.5)
}

fn smooth_layer() -> Arc<ErosionLayer> {
    Arc::new(ErosionLayer::new(Arc::new(MemoryLayer::of(Arc::new(smooth_value), false, 77))).unwrap())
}

/// A layer of zeros with one cell of 1000 m.
fn spike_layer(face: u8, i: usize, j: usize) -> Arc<ErosionLayer> {
    let value: Value = Arc::new(move |f, a, b| if (f, a, b) == (face, i, j) { 1000.0 } else { 0.0 });
    Arc::new(ErosionLayer::new(Arc::new(MemoryLayer::of(value, false, 78))).unwrap())
}

/// The direction at fractional cell coordinates `(x, y)` of `face` (a cell's centre at its integer coordinates).
fn at_cell(face: u8, x: f64, y: f64) -> Vec3 {
    face_to_direction(&TangentWarp, Face(face), 2.0 * (x + 0.5) / LAYER_CELLS as f64 - 1.0, 2.0 * (y + 0.5) / LAYER_CELLS as f64 - 1.0)
}

fn layer(scale: f64, seed: u64) -> Arc<ErosionLayer> {
    Arc::new(ErosionLayer::new(Arc::new(MemoryLayer::new(scale, seed))).unwrap())
}

/// The face coordinates of the centre of cell `(i, j)`.
fn cell_dir(face: u8, i: usize, j: usize) -> Vec3 {
    face_to_direction(
        &TangentWarp,
        Face(face),
        2.0 * (i as f64 + 0.5) / LAYER_CELLS as f64 - 1.0,
        2.0 * (j as f64 + 0.5) / LAYER_CELLS as f64 - 1.0,
    )
}

// spec: GEN-112, GEN-188
#[test]
fn the_read_is_the_cell_value_at_a_cell_centre_and_within_the_four_cells_around_a_point() {
    let l = layer(1.0, 3);
    let mut rng = SplitMix64(1);
    for _ in 0..300 {
        let (f, i, j) = ((rng.next_f64() * 6.0) as u8, 3 + (rng.next_f64() * 250.0) as usize, 3 + (rng.next_f64() * 250.0) as usize);
        let v = l.change_at(cell_dir(f, i, j)).unwrap();
        let want = f64::from(synthetic(1.0, 3, f, i, j) as f32);
        assert!((v - want).abs() < 1e-6, "face {f} cell ({i}, {j}): read {v}, cell {want}");
    }
    for _ in 0..2000 {
        let d = random_dir(&mut rng);
        let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, d);
        let (x, y) = (
            ((s + 1.0) * 0.5 * LAYER_CELLS as f64 - 0.5).clamp(0.0, 254.999),
            ((t + 1.0) * 0.5 * LAYER_CELLS as f64 - 0.5).clamp(0.0, 254.999),
        );
        // Within two cells of a cube edge the read is cross-faded with the neighbouring face's: the blend is tested on its own.
        if x < 3.0 || y < 3.0 || x > 252.0 || y > 252.0 {
            continue;
        }
        let (i, j) = (x as usize, y as usize);
        let c = [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)].map(|(a, b)| f64::from(synthetic(1.0, 3, face.0, a, b) as f32));
        let (lo, hi) = (c.iter().cloned().fold(f64::INFINITY, f64::min), c.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
        let v = l.change_at(d).unwrap();
        assert!(v >= lo - 1e-9 && v <= hi + 1e-9, "read {v} outside the four cells [{lo}, {hi}] at {d:?}");
    }
}

// spec: GEN-112
#[test]
fn the_read_has_no_crease_across_a_cell_line_or_a_tile_seam() {
    // A smooth layer: the one-sided slopes at a cell centre (where the Catmull-Rom segments meet) agree, along both axes, at the cells around the seams of the tiles (cells 62 to 65 and
    // 126 to 129). A bilinear read or a stencil clamped at a tile seam leaves a kink of the layer's second difference (about 1 m per cell here).
    let l = smooth_layer();
    let h = 1e-4;
    let slope = |face: u8, x: f64, y: f64, axis: usize, side: f64| {
        let (dx, dy) = if axis == 0 { (side * h, 0.0) } else { (0.0, side * h) };
        (l.change_at(at_cell(face, x + dx, y + dy)).unwrap() - l.change_at(at_cell(face, x, y)).unwrap()) / h * side
    };
    let mut rng = SplitMix64(21);
    let mut tested = 0;
    for _ in 0..400 {
        let face = (rng.next_f64() * 6.0) as u8;
        let seam = [62.0, 63.0, 64.0, 65.0, 126.0, 127.0, 128.0, 129.0][(rng.next_f64() * 8.0) as usize];
        let along = 5.0 + (rng.next_f64() * 240.0).floor();
        let (x, y) = if rng.next_f64() < 0.5 { (seam, along) } else { (along, seam) };
        for axis in 0..2 {
            let (right, left) = (slope(face, x, y, axis, 1.0), slope(face, x, y, axis, -1.0));
            // At an extremum the read is clamped to its four cells and is C1 only otherwise.
            if right.abs().min(left.abs()) < 0.5 {
                continue;
            }
            tested += 1;
            assert!((right - left).abs() < 0.02, "face {face} cell ({x}, {y}) axis {axis}: slopes {left} and {right} m per cell");
        }
    }
    assert!(tested > 300, "enough knots away from an extremum ({tested})");
}

// spec: GEN-112
#[test]
fn the_read_is_continuous_across_every_cube_edge_and_around_every_corner() {
    // A layer that is a smooth function of the direction has no step at an edge once the two faces' reads are cross-faded; each face alone would step by about the cell-to-cell change.
    let l = smooth_layer();
    let eps = 1e-9;
    let mut rng = SplitMix64(22);
    let mut worst: f64 = 0.0;
    for _ in 0..600 {
        let face = (rng.next_f64() * 6.0) as u8;
        let along = rng.next_f64() * 2.0 - 1.0;
        let (sa, ta) = [(1.0, along), (-1.0, along), (along, 1.0), (along, -1.0)][(rng.next_f64() * 4.0) as usize];
        let inside = face_to_direction(&TangentWarp, Face(face), sa * (1.0 - eps), ta * (1.0 - eps));
        let outside = face_to_direction(&TangentWarp, Face(face), sa * (1.0 + eps), ta * (1.0 + eps));
        worst = worst.max((l.change_at(inside).unwrap() - l.change_at(outside).unwrap()).abs());
    }
    assert!(worst < 1e-3, "a step of {worst} m across a cube edge");
    for corner in [
        (1.0, 1.0, 1.0),
        (1.0, 1.0, -1.0),
        (1.0, -1.0, 1.0),
        (-1.0, 1.0, 1.0),
        (-1.0, -1.0, 1.0),
        (-1.0, 1.0, -1.0),
        (1.0, -1.0, -1.0),
        (-1.0, -1.0, -1.0),
    ] {
        let c = Vec3::new(corner.0, corner.1, corner.2).normalized();
        let reads: Vec<f64> = (0..12).map(|k| l.change_at(offset(c, 1e-9, f64::from(k) * std::f64::consts::FRAC_PI_6)).unwrap()).collect();
        let (lo, hi) = (reads.iter().cloned().fold(f64::INFINITY, f64::min), reads.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
        assert!(hi - lo < 1e-3, "around the corner {corner:?} the reads span {} m", hi - lo);
    }
}

// spec: GEN-112
#[test]
fn an_absent_tile_reads_as_zero_and_the_neighbours_stencil_sees_it() {
    let l = layer(1.0, 3);
    // Face 2 tile (0, 0) is absent: its cell centres read 0, a cell beside it reads its own value, and between the last cell of the absent tile and the first of the next the read lies
    // between 0 and that cell's value (the stencil reads the absent cells as 0).
    assert_eq!(l.change_at(cell_dir(2, 10, 10)).unwrap(), 0.0);
    let beside = l.change_at(cell_dir(2, 64 + 10, 10)).unwrap();
    assert!((beside - f64::from(synthetic(1.0, 3, 2, 74, 10) as f32)).abs() < 1e-6);
    let edge = f64::from(synthetic(1.0, 3, 2, 64, 10) as f32);
    assert!(edge.abs() > 1.0, "a cell with a change to compare");
    for x in [63.1, 63.5, 63.9] {
        let v = l.change_at(at_cell(2, x, 10.0)).unwrap();
        assert!(v.abs() <= edge.abs() + 1e-9 && v * edge >= -1e-9, "x {x}: read {v} not between 0 and {edge}");
        assert!(v != edge, "x {x}: the read ignores the absent tile");
    }
}

// spec: GEN-113
#[test]
fn the_coast_fade_is_zero_at_the_sea_and_one_three_metres_above_it() {
    assert_eq!(COAST_FADE_M, 3.0);
    assert_eq!((coast_fade(-5.0, 0.0), coast_fade(0.0, 0.0), coast_fade(3.0, 0.0), coast_fade(80.0, 0.0)), (0.0, 0.0, 1.0, 1.0));
    assert!((coast_fade(1.5, 0.0) - 0.5).abs() < 1e-12);
    assert_eq!(coast_fade(103.0, 100.0), 1.0, "the sea level of the definition, not 0");
    let mut prev = 0.0;
    for k in 0..=60 {
        let f = coast_fade(f64::from(k) * 0.1, 0.0);
        assert!(f >= prev && (0.0..=1.0).contains(&f));
        prev = f;
    }
}

fn layered<'a>(src: &'a dyn LatticeSource, c1: bool, scale: f64) -> ErosionField<'a> {
    relief(src, c1).with_layer(layer(scale, 3), 0.0).unwrap().with_plain_read()
}

// spec: GEN-112, GEN-187
#[test]
fn off_is_the_field_with_the_band_and_a_layer_of_zeros_changes_nothing_but_the_pinned_detail() {
    // ADR 0122 point 1 (GEN-187): where the layer is read the detail is pinned to the layer's samples, so a layer of zeros is the band's field with the detail minus
    // its interpolant from the four cell centres around the point; before GEN-187 it was the band's field bit for bit.
    let g = grid();
    let src = GridSource(&g);
    for c1 in [false, true] {
        let band = relief(&src, c1).with_crease_band(planet_generators::erosion::CreaseBand::of_the_bake(0.0)).unwrap();
        let zero_layer = layer(0.0, 3);
        let zero = relief(&src, c1).with_layer(zero_layer.clone(), 0.0).unwrap();
        let mut rng = SplitMix64(11);
        for _ in 0..300 {
            let d = random_dir(&mut rng);
            let stencil = zero_layer.centres_around(d);
            let interpolant: f64 = stencil.centres.iter().filter(|(_, w)| *w > 0.0).map(|(c, w)| w * band.detail_unpinned(*c)).sum();
            let k = relief_k(&src, d);
            let want = band.height(d) - k * interpolant;
            let got = zero.height(d);
            assert!(
                (got - want).abs() <= 1e-9 * (1.0 + want.abs()),
                "c1 {c1}: {got} against the band's height minus the pinned interpolant {want}"
            );
        }
        assert!(layered(&src, c1, 1.0).layer_on() && !relief(&src, c1).layer_on());
    }
}

/// The relief channel `k` at a direction (the factor on the detail with the relief channels on).
fn relief_k(_src: &dyn LatticeSource, d: Vec3) -> f64 {
    ReliefLattice::new(channels()).unwrap().at(d).0
}

// spec: GEN-113
#[test]
fn the_layer_is_added_after_the_relief_base_faded_at_the_coast_and_not_scaled_by_k() {
    let g = grid();
    let src = GridSource(&g);
    let l = layer(1.0, 3);
    let on = layered(&src, true, 1.0);
    // The reference is a layer of zeros over the same grid: the same pinned detail (GEN-187), no change.
    let band = relief(&src, true).with_layer(layer(0.0, 3), 0.0).unwrap();
    let mut rng = SplitMix64(12);
    let (mut high, mut coast, mut sea) = (0, 0, 0);
    for _ in 0..3000 {
        let d = random_dir(&mut rng);
        let e = on.base_elevation(d);
        let want = band.height(d) + coast_fade(e, 0.0) * l.change_at(d).unwrap();
        assert_eq!(on.height(d).to_bits(), want.to_bits());
        if e > 3.0 {
            high += 1;
        } else if e > 0.0 {
            coast += 1;
        } else {
            sea += 1;
            assert_eq!(on.height(d).to_bits(), band.height(d).to_bits(), "no change below the sea level");
        }
    }
    assert!(high > 100 && sea > 100, "the sample covers land and sea ({high} high, {coast} coast, {sea} sea)");
    // The first 3 m above the sea: directions whose bake elevation lies strictly inside the fade, read through the field. Where the layer has a change the coast adds the fade's share of it; where the
    // layer has no tile (it reads 0) the coast adds nothing and the height is the band's. Both kinds are asserted: which directions fall on the first 3 m moves with the base's read (GEN-215 lifts
    // the reads beside a step to the floor, so the first hits in this sequence now lie on absent tiles), and the test must not depend on which kind comes first.
    let (mut coast, mut absent, mut in_band, mut off_layer, mut first_off) = (Vec::new(), Vec::new(), 0, 0, 0);
    for _ in 0..400_000 {
        let d = random_dir(&mut rng);
        let e = on.base_elevation(d);
        if e > 0.1 && e < 2.9 {
            in_band += 1;
            let has_change = l.change_at(d).unwrap().abs() > 1e-3;
            off_layer += usize::from(!has_change);
            if in_band <= 5 {
                first_off += usize::from(!has_change);
            }
            if has_change {
                if coast.len() < 5 {
                    coast.push((d, e));
                }
            } else if absent.len() < 5 {
                absent.push((d, e));
            }
        }
    }
    eprintln!("directions on the first 3 m above the sea in 400,000 draws: {in_band}, {off_layer} of them on an absent tile; {first_off} of the first 5 in the sequence on an absent tile");
    assert!(coast.len() >= 3, "directions on the first 3 m above the sea with a layer change ({})", coast.len());
    assert!(absent.len() >= 3, "directions on the first 3 m above the sea on an absent tile ({})", absent.len());
    for (d, e) in coast {
        let fade = coast_fade(e, 0.0);
        let change = l.change_at(d).unwrap();
        assert!(fade > 0.0 && fade < 1.0 && change.abs() > 1e-3, "a coast point with a share of a change (fade {fade}, change {change})");
        assert_eq!(on.height(d).to_bits(), (band.height(d) + fade * change).to_bits(), "the coast adds the fade's share of the change");
    }
    for (d, _) in absent {
        assert_eq!(l.change_at(d).unwrap(), 0.0, "an absent tile reads no change");
        assert_eq!(on.height(d).to_bits(), band.height(d).to_bits(), "no layer, no addition at the coast");
    }
}

// spec: GEN-112
#[test]
fn a_batch_of_heights_is_the_single_reads_bit_for_bit() {
    let g = grid();
    let src = GridSource(&g);
    let f = layered(&src, true, 1.0);
    let mut rng = SplitMix64(13);
    let dirs: Vec<Vec3> = (0..400).map(|_| random_dir(&mut rng)).collect();
    let batch = f.heights(&dirs);
    for (d, h) in dirs.iter().zip(&batch) {
        assert_eq!(f.height(*d).to_bits(), h.to_bits());
    }
    assert!(f.error().is_none());
}

// spec: GEN-114
#[test]
fn the_keys_follow_the_layer_and_the_order_of_the_calls() {
    let g = grid();
    let src = GridSource(&g);
    let a = layered(&src, false, 1.0);
    let b = layered(&src, false, 2.0);
    let c = relief(&src, false).with_layer(layer(1.0, 3), 5.0).unwrap();
    let band = relief(&src, false).with_crease_band(planet_generators::erosion::CreaseBand::of_the_bake(0.0)).unwrap();
    assert_ne!(a.inputs_hash(), b.inputs_hash(), "another layer");
    assert_ne!(a.inputs_hash(), c.inputs_hash(), "another sea level");
    assert_ne!(a.inputs_hash(), band.inputs_hash(), "the layer is part of the key");
    assert_eq!(a.implementation_id(), EROSION_LAYER_IMPLEMENTATION_ID);
    assert_eq!(layered(&src, true, 1.0).implementation_id(), EROSION_C1_LAYER_IMPLEMENTATION_ID);
    assert_eq!(a.version(), band.version(), "the field version does not change");
    // Without the relief channels the layer still applies (`k` 1, `m` unread), under its own ids.
    let alone = plain(&src, false).with_layer(layer(1.0, 3), 0.0).unwrap();
    assert_eq!(alone.implementation_id(), planet_generators::erosion::EROSION_LAYER_ONLY_IMPLEMENTATION_ID);
    assert_eq!(
        plain(&src, true).with_layer(layer(1.0, 3), 0.0).unwrap().implementation_id(),
        planet_generators::erosion::EROSION_C1_LAYER_ONLY_IMPLEMENTATION_ID
    );
    assert_ne!(alone.inputs_hash(), a.inputs_hash(), "the channels are part of the key when on");
    let e = relief(&src, false)
        .with_crease_band(planet_generators::erosion::CreaseBand::of_the_bake(0.0))
        .unwrap()
        .with_layer(layer(1.0, 3), 0.0)
        .err()
        .unwrap();
    assert!(e.contains("crease band"), "{e}");
    let e = a.with_relief(Arc::new(ReliefLattice::new(channels()).unwrap())).err().unwrap();
    assert!(e.contains("before the crease band"), "{e}");
}

// spec: GEN-102
#[test]
fn the_range_over_a_cap_holds_every_read_in_it_and_nests() {
    let l = layer(1.0, 3);
    let mut rng = SplitMix64(14);
    let mut taken = 0;
    for n in 0..300 {
        let c = random_dir(&mut rng);
        let r = 1e-5 + rng.next_f64() * 0.04 * (f64::from(n % 3) + 0.2);
        let Some((lo, hi)) = l.range_over_cap(c, r).unwrap() else { continue };
        taken += 1;
        for _ in 0..40 {
            let d = offset(c, r * rng.next_f64().sqrt(), rng.next_f64() * std::f64::consts::TAU);
            let v = l.change_at(d).unwrap();
            assert!(v >= lo - 1e-6 && v <= hi + 1e-6, "read {v} outside [{lo}, {hi}] in a cap of {r} at {c:?}");
        }
        let (ir, ic) = (r * 0.3, offset(c, 0.6 * r, rng.next_f64() * std::f64::consts::TAU));
        let (ilo, ihi) = l.range_over_cap(ic, ir).unwrap().expect("an inner cap reaches no more tiles");
        assert!(ilo >= lo - 1e-9 && ihi <= hi + 1e-9, "inner [{ilo}, {ihi}] not within outer [{lo}, {hi}]");
    }
    assert!(taken > 150, "most caps read the pyramids ({taken})");
}

// spec: GEN-102
#[test]
fn a_cap_on_a_face_edge_or_a_cube_corner_reads_both_faces_and_a_wide_cap_takes_the_global_range() {
    let l = layer(1.0, 3);
    let mut rng = SplitMix64(15);
    for centre in [Vec3::new(1.0, 1.0, 1.0).normalized(), Vec3::new(1.0, 0.0, 1.0).normalized(), Vec3::new(0.0, -1.0, 1.0).normalized()] {
        let (lo, hi) = l.range_over_cap(centre, 0.01).unwrap().expect("a small cap");
        for _ in 0..400 {
            let d = offset(centre, 0.01 * rng.next_f64().sqrt(), rng.next_f64() * std::f64::consts::TAU);
            let v = l.change_at(d).unwrap();
            assert!(v >= lo - 1e-6 && v <= hi + 1e-6, "read {v} outside [{lo}, {hi}] on the edge at {centre:?}");
        }
    }
    assert!(
        l.range_over_cap(Vec3::new(0.3, 0.2, 0.9).normalized(), 1.6).unwrap().is_none(),
        "more than {MAX_CAP_TILES} tiles: the caller takes the global range"
    );
    let (glo, ghi) = l.global_range();
    assert!(glo < 0.0 && ghi > 0.0);
}

// spec: STRM-066
#[test]
fn the_pyramid_holds_every_cell_and_each_level_its_children() {
    let src = MemoryLayer::new(1.0, 3);
    let t = src.tile(Face(1), 1, 2).unwrap().expect("a tile");
    let [lo, hi] = t.range();
    for j in 0..TILE {
        for i in 0..TILE {
            let v = t.cell(i, j);
            assert!(v >= lo && v <= hi);
        }
    }
    let core_min = t.result().core.iter().cloned().fold(f32::INFINITY, f32::min);
    let core_max = t.result().core.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    assert_eq!((lo, hi), (core_min, core_max), "the top node is the tile's own range");
    // A damaged tile is refused, naming it.
    let mut core = t.result().core.clone();
    core[5] = f32::NAN;
    let bad = TileResult { id: t.result().id, core, deposited: Vec::new(), fill: Vec::new(), heights: Vec::new(), stats: zero_stats() };
    let e = LayerTile::new(Arc::new(bad), TILE).err().unwrap();
    assert!(e.contains("layer tile 1/1/2") && e.contains("not finite"), "{e}");
}

// spec: GEN-102
#[test]
fn bounds_hold_every_height_with_the_layer_on_and_nest_on_both_bases() {
    let g = grid();
    let src = GridSource(&g);
    for c1 in [false, true] {
        let f = layered(&src, c1, 1.0);
        let mut rng = SplitMix64(16);
        for n in 0..300 {
            let c = random_dir(&mut rng);
            let r = 1e-4 + rng.next_f64() * 0.02 * (f64::from(n % 4) + 0.3);
            let (lo, hi) = f.height_bounds(c, r);
            for _ in 0..30 {
                let d = offset(c, r * rng.next_f64().sqrt(), rng.next_f64() * std::f64::consts::TAU);
                let h = f.height(d);
                assert!(h >= lo - 1e-3 && h <= hi + 1e-3, "c1 {c1}: height {h} outside [{lo}, {hi}] (cap {r} at {c:?})");
                let h32 = f64::from(h as f32);
                assert!(h32 >= lo - 1e-3 && h32 <= hi + 1e-3, "c1 {c1}: f32 height {h32} outside [{lo}, {hi}]");
            }
            let (ir, ic) = (r * 0.3, offset(c, 0.6 * r, rng.next_f64() * std::f64::consts::TAU));
            let (ilo, ihi) = f.height_bounds(ic, ir);
            assert!(ilo >= lo - 1e-3 && ihi <= hi + 1e-3, "c1 {c1}: inner [{ilo}, {ihi}] not within outer [{lo}, {hi}]");
        }
        assert!(f.error().is_none());
        let global = f.max_abs_height_m();
        let (lo, hi) = f.height_bounds(Vec3::new(0.3, 0.2, 0.9).normalized(), 0.9);
        assert!(lo >= -global && hi <= global, "a wide cap stays inside the planet-wide bound");
    }
}

// spec: GEN-102
#[test]
fn a_spike_within_a_cell_of_a_cap_is_inside_the_cap_s_range_inside_a_face_on_an_edge_and_at_a_corner() {
    // A layer of zeros with one 1000 m cell: a cap of 1e-9 rad around a point within a cell of the spike (whose read the spike moves) must hold that read. A cap that missed the nodes
    // within a cell of it, or the neighbouring face's border cells near an edge, fails here.
    let cases: [(u8, usize, usize); 4] = [(0, 100, 100), (0, 0, 100), (0, 255, 255), (4, 0, 0)];
    for (face, i, j) in cases {
        let l = spike_layer(face, i, j);
        let (ci, cj) = (i as f64, j as f64);
        let mut tested = 0;
        for (dx, dy) in [
            (0.7, 0.0),
            (-0.7, 0.0),
            (0.0, 0.9),
            (0.0, -0.9),
            (0.6, 0.6),
            (-0.6, -0.6),
            (0.9, -0.2),
            (1.4, 0.0),
            (0.0, -1.4),
            (-0.3, 0.3),
            (-1.0, -1.0),
            (-2.5, 0.0),
            (0.0, 2.5),
        ] {
            for beyond in [false, true] {
                let (x, y) = (ci + dx, cj + dy);
                // Past a face edge the point is read on the neighbouring face's plane.
                let x = if beyond && i == 0 { -0.3 + dx.min(0.0) * 0.1 } else { x };
                let d = at_cell(face, x, y);
                let (lo, hi) = l.range_over_cap(d, 1e-9).unwrap().expect("a small cap");
                let v = l.change_at(d).unwrap();
                assert!(v >= lo - 1e-9 && v <= hi + 1e-9, "face {face} spike ({i}, {j}) read {v} at ({x}, {y}) outside [{lo}, {hi}]");
                tested += usize::from(v.abs() > 1.0);
            }
        }
        assert!(tested >= 3, "face {face} spike ({i}, {j}): the cases include reads the spike moves ({tested})");
    }
}

// spec: STRM-066
#[test]
fn the_pyramid_of_a_tile_of_odd_sizes_holds_exactly_its_nodes_at_every_level() {
    // 96 cells (3 blocks: 3, 2, 1 nodes a side) and 100 cells (4 blocks with a short last block), against the range of each node's cells taken directly.
    for cells in [96usize, 100, 40] {
        let core: Vec<f32> =
            (0..cells * cells).map(|k| ((hash_u64s(5, &[cells as u64, k as u64]) >> 40) as f32 / 1000.0) - 8000.0).collect();
        let result = Arc::new(TileResult {
            id: PassTile { face: Face(0), ti: 0, tj: 0 },
            core: core.clone(),
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: zero_stats(),
        });
        let t = LayerTile::new(result, cells).unwrap();
        let block = t.block_cells();
        let mut seen_levels = 0;
        for level in 0..t.levels() {
            let size = block << level;
            let side = cells.div_ceil(size);
            for y in 0..side {
                for x in 0..side {
                    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
                    for j in (y * size)..((y + 1) * size).min(cells) {
                        for i in (x * size)..((x + 1) * size).min(cells) {
                            lo = lo.min(core[j * cells + i]);
                            hi = hi.max(core[j * cells + i]);
                        }
                    }
                    assert_eq!(t.node_range(level, x, y), [lo, hi], "{cells} cells, level {level}, node ({x}, {y})");
                }
            }
            seen_levels += 1;
        }
        assert!(
            seen_levels >= 2 && t.node_range(t.levels() - 1, 0, 0) == t.range(),
            "{cells} cells: the last level is one node, the tile's range"
        );
    }
}

// spec: GEN-112
#[test]
fn without_the_relief_channels_the_layer_is_added_to_the_lattice_read_with_the_band_and_the_bounds_hold() {
    let g = grid();
    let src = GridSource(&g);
    let l = layer(1.0, 3);
    for c1 in [false, true] {
        let on = plain(&src, c1).with_layer(l.clone(), 0.0).unwrap().with_plain_read();
        // A layer of zeros on the same grid: the band's field with the same pinned detail (GEN-187), no change.
        let band = plain(&src, c1).with_layer(layer(0.0, 3), 0.0).unwrap();
        assert!(on.layer_on() && on.crease_band_on() && !on.relief_on());
        let mut rng = SplitMix64(31);
        for _ in 0..1500 {
            let d = random_dir(&mut rng);
            let want = band.height(d) + coast_fade(on.base_elevation(d), 0.0) * l.change_at(d).unwrap();
            assert_eq!(on.height(d).to_bits(), want.to_bits(), "c1 {c1}: k is 1, m unread: the band's height plus the faded change");
        }
        let dirs: Vec<Vec3> = (0..300).map(|_| random_dir(&mut rng)).collect();
        for (d, h) in dirs.iter().zip(on.heights(&dirs)) {
            assert_eq!(on.height(*d).to_bits(), h.to_bits());
        }
        for n in 0..200 {
            let c = random_dir(&mut rng);
            let r = 1e-4 + rng.next_f64() * 0.02 * (f64::from(n % 4) + 0.3);
            let (lo, hi) = on.height_bounds(c, r);
            for _ in 0..20 {
                let d = offset(c, r * rng.next_f64().sqrt(), rng.next_f64() * std::f64::consts::TAU);
                let h = on.height(d);
                assert!(h >= lo - 1e-3 && h <= hi + 1e-3, "c1 {c1}: height {h} outside [{lo}, {hi}]");
            }
            let (ilo, ihi) = on.height_bounds(offset(c, 0.6 * r, rng.next_f64() * std::f64::consts::TAU), r * 0.3);
            assert!(ilo >= lo - 1e-3 && ihi <= hi + 1e-3, "c1 {c1}: inner [{ilo}, {ihi}] not within outer [{lo}, {hi}]");
        }
        assert!(on.error().is_none());
    }
}

/// A channel source of made-up numbers: the deposited depth follows z, the area x, and it can fail at one direction.
struct FakeChannels(u64, bool);

impl planet_generators::channels::ChannelSource for FakeChannels {
    fn identity(&self) -> u64 {
        self.0
    }
    fn area_log2_cells(&self, d: Vec3) -> Result<Option<f32>, String> {
        if self.1 {
            return Err("the area of a face could not be read".into());
        }
        Ok(Some((2.0 + 6.0 * d.x.abs()) as f32))
    }
    fn deposited_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        Ok(if d.z < 0.0 { None } else { Some((0.5 + 3.0 * d.z) as f32) })
    }
    fn fill_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        Ok(if d.z < 0.0 { None } else { Some((0.2 + d.x.abs()) as f32) })
    }
    fn erosion_depth_m(&self, d: Vec3) -> Result<Option<f32>, String> {
        Ok(if d.z < 0.0 { None } else { Some((1.0 + d.y.abs()) as f32) })
    }
}

// spec: GEN-119, GEN-126
#[test]
fn the_eroded_field_reads_the_channels_for_the_driver_block_and_changes_nothing_else_but_its_version_word() {
    let grid = grid();
    let g = GridSource(&grid);
    let (off, on) = (layered(&g, true, 1.0), layered(&g, true, 1.0).with_channels(Arc::new(FakeChannels(5, false))));
    let dirs: Vec<Vec3> = (0..40)
        .map(|k| face_to_direction(&TangentWarp, Face((k % 6) as u8), -0.9 + 0.045 * f64::from(k), 0.3 - 0.03 * f64::from(k)))
        .collect();
    assert_eq!(off.driver_channels(&dirs), None, "a field without channels fills no driver block");
    let samples = on.driver_channels(&dirs).expect("channels");
    assert_eq!(samples.len(), dirs.len());
    for (d, s) in dirs.iter().zip(&samples) {
        assert_eq!(s.area_log2_cells, Some((2.0 + 6.0 * d.x.abs()) as f32));
        assert_eq!(s.soil_m.is_some(), d.z >= 0.0, "a point the store holds no depth for has none");
        // GEN-126: the fill depth and the erosion depth are read from their own channels, not swapped and not the deposit.
        let (fill, erosion) = (((0.2 + d.x.abs()) as f32), ((1.0 + d.y.abs()) as f32));
        assert_eq!((s.fill_m, s.erosion_m), if d.z >= 0.0 { (Some(fill), Some(erosion)) } else { (None, None) });
    }
    // The heights, their keys and the climate are the field's own; the version word (so every mesh key) and nothing else changes with the channels, and with their identity.
    assert_eq!(off.heights(&dirs), on.heights(&dirs));
    assert_eq!((off.inputs_hash(), off.implementation_id(), off.version()), (on.inputs_hash(), on.implementation_id(), on.version()));
    assert_ne!(off.climate_version_word(), on.climate_version_word());
    let other = layered(&g, true, 1.0).with_channels(Arc::new(FakeChannels(6, false)));
    assert_ne!(on.climate_version_word(), other.climate_version_word());
    // A failed read is recorded like a height's and leaves the texel without that channel.
    let broken = layered(&g, true, 1.0).with_channels(Arc::new(FakeChannels(5, true)));
    let s = broken.driver_channels(&dirs[..3]).unwrap();
    assert!(s.iter().all(|s| s.area_log2_cells.is_none()));
    assert!(broken.error().is_some_and(|e| e.contains("could not be read")), "{:?}", broken.error());
}

// spec: GEN-188
#[test]
fn the_read_has_no_step_across_a_cell_centre_line() {
    // The noisy layer (cell-scale noise of 25 m): a read clamped to the four cells around the point stepped where the set of four changes, at every cell-centre line where the
    // interpolant along the line overshoots on one side only (the #108 finding: 1.5 % of crossings over 0.1 m on R3a, up to 12.5 m).
    let l = layer(1.0, 3);
    let mut rng = SplitMix64(108);
    let e = 1e-7;
    let mut worst = (0.0f64, 0u8, 0.0f64, 0.0f64);
    for k in 0..20_000 {
        let face = (rng.next_f64() * 6.0) as u8;
        // Away from the cube edges (the cross-fade with the neighbouring face is tested on its own).
        let (x, y) = (4.0 + rng.next_f64() * 247.0, 4.0 + rng.next_f64() * 247.0);
        let jump = if k % 2 == 0 {
            let yi = libm::floor(y);
            (l.change_at(at_cell(face, x, yi + e)).unwrap() - l.change_at(at_cell(face, x, yi - e)).unwrap()).abs()
        } else {
            let xi = libm::floor(x);
            (l.change_at(at_cell(face, xi + e, y)).unwrap() - l.change_at(at_cell(face, xi - e, y)).unwrap()).abs()
        };
        if jump > worst.0 {
            worst = (jump, face, x, y);
        }
    }
    assert!(worst.0 <= 1e-4, "a jump of {} m across a cell-centre line on face {} near cell ({}, {})", worst.0, worst.1, worst.2, worst.3);
}

// spec: GEN-188
#[test]
fn the_read_at_a_cell_centre_is_the_stored_sample_bit_for_bit() {
    let l = layer(1.0, 3);
    let mut rng = SplitMix64(1880);
    for _ in 0..2000 {
        let (f, i, j) = ((rng.next_f64() * 6.0) as u8, 3 + (rng.next_f64() * 250.0) as usize, 3 + (rng.next_f64() * 250.0) as usize);
        let v = l.change_at(cell_dir(f, i, j)).unwrap();
        let want = f64::from(synthetic(1.0, 3, f, i, j) as f32);
        assert_eq!(v.to_bits(), want.to_bits(), "face {f} cell ({i}, {j}): read {v}, sample {want}");
    }
}

// spec: GEN-188
#[test]
fn the_read_has_no_crease_inside_a_cell_on_a_noisy_layer() {
    // A fine scan (1e-4 cells) along x at a fixed fraction of a cell row, and along y at a fixed fraction of a column: the second difference over the step is the slope jump at a
    // kink and about the curvature times the step elsewhere. A harmonic-mean slope in the cross pass kinks where two neighbouring rows' values cross (numerics review,
    // 2026-11-13: 19.9 m per cell here, straight creases through the cells); the C1 limiter measured 1.8 m per cell (curvature at this step).
    let l = layer(1.0, 3);
    let s = 1e-4;
    let mut rng = SplitMix64(1881);
    let mut worst = (0.0f64, 0u8, 0.0f64, 0.0f64, 0usize);
    for k in 0..60 {
        let (face, axis) = ((rng.next_f64() * 6.0) as u8, k % 2);
        let (start, across) = (4.0 + (rng.next_f64() * 230.0).floor(), 4.0 + rng.next_f64() * 247.0);
        let read = |t: f64| {
            let d = if axis == 0 { at_cell(face, t, across) } else { at_cell(face, across, t) };
            l.change_at(d).unwrap()
        };
        let n = (6.0 / s) as usize;
        let mut z: Vec<f64> = Vec::with_capacity(n + 1);
        for q in 0..=n {
            z.push(read(start + q as f64 * s));
        }
        for q in 1..n {
            let jump = (z[q + 1] - 2.0 * z[q] + z[q - 1]).abs() / s;
            if jump > worst.0 {
                worst = (jump, face, start + q as f64 * s, across, axis);
            }
        }
    }
    assert!(
        worst.0 < 5.0,
        "a slope jump of {} m per cell on face {} at {} (across {}) along axis {}",
        worst.0,
        worst.1,
        worst.2,
        worst.3,
        worst.4
    );
}

/// A layer at the production face geometry (98,304 cells a face edge; small tiles, which do not change the read): each tile made on demand from a hash of the cell, no range scan.
struct LazyLayer {
    grid: TileGrid,
}

impl LazyLayer {
    fn value(face: u8, i: usize, j: usize) -> f64 {
        let h = (hash_u64s(0x1a2b, &[u64::from(face), i as u64, j as u64]) >> 11) as f64 / (1u64 << 53) as f64;
        f64::from((300.0 * h - 150.0) as f32)
    }
}

impl LayerSource for LazyLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        let t = self.grid.tile;
        let core: Vec<f32> =
            (0..t * t).map(|k| LazyLayer::value(face.0, ti as usize * t + k % t, tj as usize * t + k / t) as f32).collect();
        let result = Arc::new(TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: zero_stats(),
        });
        Ok(Some(Arc::new(LayerTile::new(result, t)?)))
    }
    fn global_range(&self) -> (f64, f64) {
        (-150.0, 150.0)
    }
    fn id(&self) -> u64 {
        0x1a2b
    }
}

// spec: GEN-188
#[test]
fn the_read_at_a_cell_centre_is_the_sample_at_the_production_geometry() {
    // At 98,304 cells a face edge a direction made from a cell's indices round-trips to about 1.5e-11 cells off the centre (numerics review, 2026-11-13); the snap of 1e-9 cells
    // keeps the read on the sample there.
    let cells = 98_304usize;
    let l = ErosionLayer::new(Arc::new(LazyLayer { grid: TileGrid { cells, tile: 64, halo: 8, radius_m: R } })).unwrap();
    let mut rng = SplitMix64(98_304);
    for _ in 0..500 {
        let (f, i, j) = (
            (rng.next_f64() * 6.0) as u8,
            3 + (rng.next_f64() * (cells - 6) as f64) as usize,
            3 + (rng.next_f64() * (cells - 6) as f64) as usize,
        );
        let d = face_to_direction(
            &TangentWarp,
            Face(f),
            2.0 * (i as f64 + 0.5) / cells as f64 - 1.0,
            2.0 * (j as f64 + 0.5) / cells as f64 - 1.0,
        );
        let v = l.change_at(d).unwrap();
        let want = LazyLayer::value(f, i, j);
        assert_eq!(v.to_bits(), want.to_bits(), "face {f} cell ({i}, {j}): read {v}, sample {want}");
    }
}

// spec: GEN-187
#[test]
fn where_the_layer_is_read_the_ground_at_every_cell_centre_is_the_base_plus_the_change_and_the_detail_lives_between() {
    let g = grid();
    let src = GridSource(&g);
    let l = layer(1.0, 3);
    for c1 in [false, true] {
        // the plain read: the stored samples (the smoothed read's centres are `1 4 1` of them, GEN-205)
        let on = plain(&src, c1).with_layer(l.clone(), 0.0).unwrap().with_plain_read();
        let mut rng = SplitMix64(41);
        // At the centres the detail is pinned to 0: the drawn ground is the stored base plus the faded change, bit for bit.
        // Within 2 cells of a cube edge the pin is cross-faded with the neighbouring face's (so it meets itself across the edge), and a centre there is not pinned to 0.
        for _ in 0..400 {
            let inner = (LAYER_CELLS - 4) as u64;
            let (f, i, j) = ((rng.next_u64() % 6) as u8, 2 + (rng.next_u64() % inner) as usize, 2 + (rng.next_u64() % inner) as usize);
            let c = cell_dir(f, i, j);
            assert!(l.centres_around(c).at_centre, "cell ({f}, {i}, {j}) is a centre");
            let e = on.base_elevation(c);
            let want = e + coast_fade(e, 0.0) * l.change_at(c).unwrap();
            assert_eq!(on.height(c).to_bits(), want.to_bits(), "c1 {c1}: cell ({f}, {i}, {j})");
        }
        // Between the centres the pinned detail is the detail minus its interpolant: not 0 in general, and the same in a batch as in single reads.
        let (mut off, mut big) = (0, 0.0f64);
        let dirs: Vec<Vec3> =
            (0..400).map(|_| at_cell((rng.next_u64() % 6) as u8, 4.0 + rng.next_f64() * 240.0, 4.0 + rng.next_f64() * 240.0)).collect();
        for d in &dirs {
            let e = on.base_elevation(*d);
            let pinned = on.height(*d) - (e + coast_fade(e, 0.0) * l.change_at(*d).unwrap());
            let s = l.centres_around(*d);
            let interpolant: f64 = s.centres.iter().map(|(c, w)| w * on.detail_unpinned(*c)).sum();
            let want = on.detail_unpinned(*d) - interpolant;
            assert!((pinned - want).abs() <= 1e-9 * (1.0 + e.abs()), "c1 {c1}: pinned detail {pinned} against {want}");
            off += usize::from(pinned.abs() > 1e-3);
            big = big.max(pinned.abs());
        }
        assert!(off > 300 && big > 0.01, "c1 {c1}: the detail lives between the centres ({off} of 400 off zero, largest {big} m)");
        for (d, h) in dirs.iter().zip(on.heights(&dirs)) {
            assert_eq!(on.height(*d).to_bits(), h.to_bits(), "c1 {c1}: a batch reads as single reads");
        }
        assert!(on.error().is_none());
    }
}

/// A grid that reports blocks of 16 cells, so a batch takes the gathered and hinted footprint paths (a hint only; it never changes a value).
struct Blocked<'a>(&'a GridSource<'a>);

impl LatticeSource for Blocked<'_> {
    fn res(&self) -> u32 {
        self.0.res()
    }
    fn at(&self, f: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        self.0.at(f, i, j)
    }
    fn block_cells(&self) -> u32 {
        16
    }
}

// spec: GEN-187
#[test]
fn a_batch_over_a_blocked_source_reads_the_pins_centres_as_single_reads_do() {
    // A gathered batch reads its cells from the table of its footprint: the pin's centres must be in it, or the heights are NaN and the field records an error.
    let g = grid();
    let plain_src = GridSource(&g);
    let src = Blocked(&plain_src);
    let l = layer(1.0, 3);
    let mut rng = SplitMix64(43);
    // A sparse batch over the planet (the exact footprint), a dense one inside a face, one along a face edge and one across two faces.
    let sparse: Vec<Vec3> = (0..200).map(|_| random_dir(&mut rng)).collect();
    let dense: Vec<Vec3> = (0..200).map(|k| at_cell(2, 100.0 + (k % 20) as f64 * 0.37, 120.0 + (k / 20) as f64 * 0.41)).collect();
    let edge: Vec<Vec3> = (0..200).map(|k| at_cell(1, 0.2 + (k % 4) as f64 * 0.3, 20.0 + k as f64 * 1.07)).collect();
    let across: Vec<Vec3> = (0..200).map(|k| at_cell(3, -1.5 + (k % 10) as f64 * 0.31, 60.0 + (k / 10) as f64 * 0.5)).collect();
    for c1 in [false, true] {
        let on = plain(&src, c1).with_layer(l.clone(), 0.0).unwrap();
        for (name, dirs) in [("sparse", &sparse), ("dense", &dense), ("edge", &edge), ("across", &across)] {
            let batch = on.heights(dirs);
            for (d, h) in dirs.iter().zip(&batch) {
                assert!(h.is_finite(), "c1 {c1} {name}: a NaN height in the batch at {d:?}");
                assert_eq!(on.height(*d).to_bits(), h.to_bits(), "c1 {c1} {name}: a batch reads as single reads");
            }
            assert!(on.error().is_none(), "c1 {c1} {name}: {:?}", on.error());
        }
    }
}

// spec: GEN-187
#[test]
fn the_pinned_detail_meets_itself_across_every_cube_edge_and_corner() {
    // A layer of zeros: the height is the base plus the pinned detail, so a step across an edge would be the pin's. Each pair straddles an edge 2e-11 rad (0.13 mm) apart, so a slope adds well under a millimetre.
    let g = grid();
    let src = GridSource(&g);
    let on = plain(&src, true).with_layer(layer(0.0, 3), 0.0).unwrap();
    let mut worst = 0.0f64;
    let mut pairs = 0;
    for f in 0..6u8 {
        for k in 0..64 {
            let along = -0.99 + 1.98 * f64::from(k) / 63.0;
            for (s, t) in [(1.0, along), (-1.0, along), (along, 1.0), (along, -1.0), (1.0, 1.0), (-1.0, -1.0)] {
                let e = face_to_direction(&TangentWarp, Face(f), s, t);
                // A tangent across the edge: away from the face's centre.
                let inward = face_to_direction(&TangentWarp, Face(f), 0.0, 0.0);
                let across = (e - inward * e.dot(inward)).normalized();
                let tangent = (across - e * across.dot(e)).normalized();
                let (a, b) = ((e + tangent * 1e-11).normalized(), (e - tangent * 1e-11).normalized());
                let step = (on.height(a) - on.height(b)).abs();
                worst = worst.max(step);
                pairs += 1;
            }
        }
    }
    assert!(pairs > 2000);
    assert!(worst < 1e-3, "the pinned detail steps by {worst} m across a cube edge");
    assert!(on.error().is_none());
}

// spec: GEN-203, TEST-184
#[test]
fn the_slope_factors_of_the_cubic_read_hold_on_every_stencil() {
    // `HARMONIC_SLOPE_PARTIALS`: with `r = a / b`, the partial derivatives of `harmonic_slope` are `phi'(r)` and `phi(r) - r phi'(r)` for `phi(r) = 4 r^2 / ((r + 1)(r^2 + 1))`.
    let phi = |r: f64| 4.0 * r * r / ((r + 1.0) * (r * r + 1.0));
    // phi' = phi (2 / r - 1 / (r + 1) - 2 r / (r^2 + 1))
    let dphi = |r: f64| phi(r) * (2.0 / r - 1.0 / (r + 1.0) - 2.0 * r / (r * r + 1.0));
    let mut worst = 0.0f64;
    for k in 1..400_000 {
        let r = libm::exp((f64::from(k) / 400_000.0 - 0.5) * 60.0);
        worst = worst.max(dphi(r).abs() + (phi(r) - r * dphi(r)).abs());
    }
    assert!(
        worst <= HARMONIC_SLOPE_PARTIALS && worst > 1.5,
        "the partials of the harmonic slope sum to at most {worst}, the constant says {HARMONIC_SLOPE_PARTIALS}"
    );
    assert!(
        std::hint::black_box(READ_SLOPE_FACTOR) >= 2.0 + 2.0 * (4.0 / 27.0) * 4.0 * std::hint::black_box(HARMONIC_SLOPE_PARTIALS) - 1e-12,
        "READ_SLOPE_FACTOR follows from the partials"
    );
    // The read's slope against the largest difference of touching cells over 4 x 4 stencils of adversarial shapes: steps, ridges, alternating signs, random.
    let mut rng = SplitMix64(184);
    type Shape = dyn Fn(usize, usize, &mut SplitMix64) -> f64;
    let shapes: [&Shape; 6] = [
        &|_, _, r| r.next_f64() * 100.0,
        &|i, _, _| if i >= 2 { 100.0 } else { 0.0 },
        &|i, j, _| if (i + j) % 2 == 0 { 100.0 } else { 0.0 },
        &|i, j, _| if i == 1 && j == 1 { 100.0 } else { 0.0 },
        &|i, j, r| (i as f64 * 30.0 + j as f64 * 10.0) * (1.0 + 0.1 * r.next_f64()),
        &|i, _, r| if i == 1 || i == 2 { 0.0 } else { 50.0 * r.next_f64() },
    ];
    let mut worst_ratio = 0.0f64;
    for _ in 0..4000 {
        let shape = shapes[(rng.next_u64() % 6) as usize];
        let mut p = [[0.0; 4]; 4];
        for (j, row) in p.iter_mut().enumerate() {
            for (i, v) in row.iter_mut().enumerate() {
                *v = shape(i, j, &mut rng);
            }
        }
        let mut d = 0.0f64;
        for j in 0..4 {
            for i in 0..4 {
                if i < 3 {
                    d = d.max((p[j][i + 1] - p[j][i]).abs());
                }
                if j < 3 {
                    d = d.max((p[j + 1][i] - p[j][i]).abs());
                    if i < 3 {
                        d = d.max((p[j + 1][i + 1] - p[j][i]).abs());
                    }
                    if i > 0 {
                        d = d.max((p[j + 1][i - 1] - p[j][i]).abs());
                    }
                }
            }
        }
        if d == 0.0 {
            continue;
        }
        let (fx, fy, h) = (rng.next_f64(), rng.next_f64(), 1e-6);
        let f = monotone_read(p, fx, fy);
        let sx = (monotone_read(p, (fx + h).min(1.0), fy) - monotone_read(p, (fx - h).max(0.0), fy)).abs() / (2.0 * h);
        let sy = (monotone_read(p, fx, (fy + h).min(1.0)) - monotone_read(p, fx, (fy - h).max(0.0))).abs() / (2.0 * h);
        worst_ratio = worst_ratio.max(sx / d).max(sy / d);
        assert!(f.is_finite());
    }
    assert!(
        worst_ratio <= READ_SLOPE_FACTOR,
        "the read's slope reaches {worst_ratio} times the largest touching difference, the constant says {READ_SLOPE_FACTOR}"
    );
}

// spec: GEN-203, TEST-184
#[test]
fn the_tight_range_over_a_small_cap_holds_every_read_nests_and_is_narrow() {
    // the noisy synthetic layer, and a checkerboard of +-100 m cells (the steepest the read can be asked)
    let checker: Value = Arc::new(|_, i, j| if (i + j) % 2 == 0 { 100.0 } else { -100.0 });
    let checker = Arc::new(ErosionLayer::new(Arc::new(MemoryLayer::of(checker, false, 79))).unwrap());
    for (k, l) in [layer(1.0, 3), checker].iter().enumerate() {
        let mut rng = SplitMix64(1840 + k as u64);
        let (mut taken, mut narrow, mut tiny) = (0, 0, 0);
        for n in 0..400 {
            let c = random_dir(&mut rng);
            // from a hundredth of a cell to a few cells (a cell is 0.006 rad)
            let r = 1e-6 * libm::pow(10.0, 4.5 * rng.next_f64()) * (1.0 + f64::from(n % 3));
            let Some((lo, hi)) = l.tight_range_over_cap(c, r).unwrap() else { continue };
            taken += 1;
            let (wlo, whi) = l.range_over_cap(c, r).unwrap().unwrap_or(l.global_range());
            assert!(
                lo >= wlo - 1e-6 && hi <= whi + 1e-6,
                "layer {k}: tight [{lo}, {hi}] not within the pyramid's [{wlo}, {whi}] (cap {r} at {c:?})"
            );
            for q in 0..80 {
                // inside the cap, and on its rim (where the box's and the half spacing's arguments are tightest)
                let theta = if q < 40 { r * rng.next_f64().sqrt() } else { r };
                let d = offset(c, theta, rng.next_f64() * std::f64::consts::TAU);
                // the field's change is the plain read and the smoothed one blended by a weight in [0, 1] (GEN-205): both lie in the range, so every blend does
                let v = l.change_at(d).unwrap();
                let w = l.change_smoothed(d).unwrap();
                assert!(v >= lo && v <= hi, "layer {k}: read {v} outside [{lo}, {hi}] in a cap of {r} at {c:?}");
                assert!(w >= lo && w <= hi, "layer {k}: smoothed read {w} outside [{lo}, {hi}] in a cap of {r} at {c:?}");
            }
            // an inner cap, anywhere in the outer one (the last touching its rim from inside), has a range inside the outer's (LOD-012)
            for q in 0..4 {
                let ir = r * rng.next_f64() * 0.5;
                let away = if q == 3 { (r - ir) * (1.0 - 1e-12) } else { r * 0.5 * rng.next_f64() };
                let ic = offset(c, away, rng.next_f64() * std::f64::consts::TAU);
                let (ilo, ihi) = l
                    .tight_range_over_cap(ic, ir)
                    .unwrap()
                    .unwrap_or_else(|| panic!("an inner cap of a taken cap is taken (cap {r} at {c:?})"));
                assert!(
                    ilo >= lo - 1e-9 && ihi <= hi + 1e-9,
                    "layer {k}: inner [{ilo}, {ihi}] not within outer [{lo}, {hi}] ({ir} in {r} at {c:?})"
                );
            }
            narrow += usize::from(hi - lo < 0.5 * (whi - wlo).max(1.0));
            if r < 2e-5 {
                tiny += 1;
                // a cap of a thirtieth of a cell: the change varies by the slope times its width, 25 m a cell on the noisy layer, 200 m on the checkerboard, and the range holds both reads
                // (the smoothed read of a 25 m cell noise differs from the plain one by some metres at a point)
                assert!(hi - lo < if k == 0 { 14.0 } else { 120.0 }, "layer {k}: a cap of {r} rad reads [{lo}, {hi}]: not narrow");
            }
        }
        assert!(taken > 200 && tiny > 20, "layer {k}: most caps are small enough for the tight range ({taken}, {tiny})");
        assert!(narrow * 2 > taken || k == 1, "layer {k}: the tight range is under half the pyramid's for most caps ({narrow} of {taken})");
    }
}

// spec: GEN-203, TEST-184
#[test]
fn bounds_over_small_caps_hold_every_height_nest_and_hug_the_ground_with_the_layer_on() {
    let g = grid();
    let src = GridSource(&g);
    for c1 in [false, true] {
        // the bench's field: the lattice's base with the band and the layer, no relief channels (their lattice's nodes are a cell wide)
        let f = plain(&src, c1).with_layer(layer(1.0, 3), 0.0).unwrap();
        let mut rng = SplitMix64(1841);
        let mut widths: Vec<f64> = Vec::new();
        for n in 0..250 {
            let c = random_dir(&mut rng);
            let r = 1e-7 * libm::pow(10.0, 4.0 * rng.next_f64()) * (1.0 + f64::from(n % 3));
            let (lo, hi) = f.height_bounds(c, r);
            for _ in 0..40 {
                let d = offset(c, r * rng.next_f64().sqrt(), rng.next_f64() * std::f64::consts::TAU);
                let h = f.height(d);
                let h32 = f64::from(h as f32);
                assert!(h >= lo && h <= hi && h32 >= lo && h32 <= hi, "c1 {c1}: height {h} outside [{lo}, {hi}] (cap {r} at {c:?})");
            }
            for _ in 0..3 {
                let (ir, ic) = (r * rng.next_f64() * 0.5, offset(c, r * 0.5 * rng.next_f64(), rng.next_f64() * std::f64::consts::TAU));
                let (ilo, ihi) = f.height_bounds(ic, ir);
                assert!(
                    ilo >= lo - MONOTONE_SLACK_M && ihi <= hi + MONOTONE_SLACK_M,
                    "c1 {c1}: inner [{ilo}, {ihi}] not within outer [{lo}, {hi}] ({ir} in {r} at {c:?})"
                );
            }
            if r < 1e-6 {
                widths.push(hi - lo);
            }
        }
        // caps on a face edge, at a cube corner and within a few cells of them (the cross-fade and the ghosts: no tight range there)
        for centre in [
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(0.0, -1.0, 1.0),
            Vec3::new(1.0, 0.3, 1.0),
            Vec3::new(1.0, 0.0, 0.97),
            Vec3::new(1.0, 0.02, 1.0),
        ] {
            let c = centre.normalized();
            for r in [1e-7, 3e-6, 1e-4, 2e-3] {
                let (lo, hi) = f.height_bounds(c, r);
                for _ in 0..60 {
                    let d = offset(c, r * rng.next_f64().sqrt(), rng.next_f64() * std::f64::consts::TAU);
                    let h = f.height(d);
                    assert!(h >= lo && h <= hi, "c1 {c1}: height {h} outside [{lo}, {hi}] (cap {r} at {c:?})");
                }
            }
        }
        // caps in the crease band's blend (the base a few metres above the sea): the share of the banded detail is between 0 and 1 over the cap
        let mut in_blend = 0;
        for _ in 0..40_000 {
            if in_blend >= 12 {
                break;
            }
            let c = random_dir(&mut rng);
            if !(0.05..20.0).contains(&f.base_elevation(c)) {
                continue;
            }
            in_blend += 1;
            // small caps (the tight regimes) and wide ones (the corners of the share's interval apply to every cap that reaches the blend)
            for r in [3e-7, 3e-6, 3e-5, 4e-4, 3e-3, 2e-2] {
                let (lo, hi) = f.height_bounds(c, r);
                for k in 0..60 {
                    let d = offset(c, if k < 30 { r * rng.next_f64().sqrt() } else { r }, rng.next_f64() * std::f64::consts::TAU);
                    let h = f.height(d);
                    assert!(h >= lo && h <= hi, "c1 {c1}: height {h} outside [{lo}, {hi}] in the blend (cap {r} at {c:?})");
                }
            }
        }
        assert!(in_blend >= 3, "c1 {c1}: the synthetic world has ground in the blend ({in_blend})");
        assert!(f.error().is_none());
        // a cap of 6 m: the bound's width is the ground's relief over it and the margins, tens of metres on this synthetic world at the worst (the pyramid's alone were hundreds)
        widths.sort_by(f64::total_cmp);
        let median = widths[widths.len() / 2];
        println!("c1 {c1}: tiny caps bounds: median {median} m wide of {}, p90 {}", widths.len(), widths[widths.len() * 9 / 10]);
        assert!(widths.len() > 20 && median < 5.0, "c1 {c1}: tiny caps' bounds are {median} m wide at the median");
    }
}

// spec: GEN-203, TEST-184
#[test]
fn the_squares_of_a_cap_hold_it_carry_the_interpolants_weights_and_nest_across_a_cell_line() {
    let l = layer(1.0, 3);
    let mut rng = SplitMix64(1843);
    // boxes that straddle a cell-centre line in x only, y only, both, and neither (a cell's centre is at its integer coordinates)
    let cases: [((f64, f64), usize); 4] = [((100.0, 100.3), 6), ((100.3, 100.0), 6), ((100.0, 100.0), 9), ((100.3, 100.3), 4)];
    for ((x, y), want) in cases {
        let c = at_cell(0, x, y);
        let r = 1.0e-3;
        let (pieces, stencil) = l.cap_pieces(c, r, 1.0 / 8.0).unwrap_or_else(|| panic!("squares for the cap at ({x}, {y})"));
        assert_eq!(stencil.centres.len(), want, "the centres of the box at ({x}, {y})");
        // every point of the cap is within some square's cap
        for _ in 0..400 {
            let p = offset(c, r * rng.next_f64().sqrt(), rng.next_f64() * std::f64::consts::TAU);
            assert!(pieces.iter().any(|q| q.centre.angle_to(p) <= q.radius), "a point of the cap at ({x}, {y}) lies in no square's cap");
        }
        // the weights at a square's corners are a blend (non-negative, summing to 1) of the stencil's centres, and their mean over the corners is the interpolant at its centre
        for q in &pieces {
            for w in &q.corners {
                assert!(w.iter().all(|&v| v >= 0.0) && (w.iter().sum::<f64>() - 1.0).abs() < 1e-12, "weights {w:?}");
                assert!(w[want..].iter().all(|&v| v == 0.0), "weights beyond the centres: {w:?}");
            }
            let at = l.centres_around(q.centre);
            for (k, (cell, _)) in stencil.centres.iter().enumerate() {
                let mean = q.corners.iter().map(|w| w[k]).sum::<f64>() / 4.0;
                let theirs: f64 = at.cells.iter().zip(&at.centres).filter(|(c2, _)| *c2 == cell).map(|(_, (_, w))| *w).sum();
                assert!((mean - theirs).abs() < 1e-9, "centre {cell:?} of the square at {:?}: {mean} against {theirs}", q.centre);
            }
        }
    }
    // an outer cap whose box straddles x = 100 and an inner cap wholly inside the cell: the inner bounds lie inside the outer's (LOD-012)
    let g = grid();
    let src = GridSource(&g);
    for c1 in [false, true] {
        let f = plain(&src, c1).with_layer(layer(1.0, 3), 0.0).unwrap();
        for dy in [0.0, 0.2, 0.45] {
            let (outer, inner) = ((at_cell(0, 100.0, 100.0 + dy), 1.9e-3), (at_cell(0, 100.2, 100.0 + dy), 5.0e-4));
            let ((olo, ohi), (ilo, ihi)) = (f.height_bounds(outer.0, outer.1), f.height_bounds(inner.0, inner.1));
            assert!(outer.0.angle_to(inner.0) + inner.1 <= outer.1, "the inner cap is inside the outer");
            assert!(
                ilo >= olo - MONOTONE_SLACK_M && ihi <= ohi + MONOTONE_SLACK_M,
                "c1 {c1}: inner [{ilo}, {ihi}] not within outer [{olo}, {ohi}] (dy {dy})"
            );
            for _ in 0..80 {
                let h = f.height(offset(inner.0, inner.1 * rng.next_f64().sqrt(), rng.next_f64() * std::f64::consts::TAU));
                assert!(h >= ilo && h <= ihi, "c1 {c1}: height {h} outside the inner [{ilo}, {ihi}]");
            }
        }
    }
}

// spec: GEN-203, TEST-184
#[test]
fn the_pins_hull_holds_every_centre_a_box_a_few_cells_wide_reads_and_stops_at_the_box_limit() {
    let l = layer(1.0, 3);
    let cell_angle = std::f64::consts::FRAC_PI_2 / LAYER_CELLS as f64;
    let mut rng = SplitMix64(1850);
    // a box is `pi x` cells wide for a cap of `x` cells of angle (box_width: `n * 2 * r`, `FACE_LIPSCHITZ` 2): 4 cells at x = 1.273
    for x in [0.2, 0.35, 0.6, 0.9, 1.2, 1.27] {
        let r = x * cell_angle;
        let (mut taken, mut max_centres) = (0, 0);
        for _ in 0..60 {
            let c = at_cell(0, 20.0 + 200.0 * rng.next_f64(), 20.0 + 200.0 * rng.next_f64());
            let Some(st) = l.cap_hull(c, r) else { continue };
            taken += 1;
            max_centres = max_centres.max(st.centres.len());
            for q in 0..120 {
                // inside the cap, and on its rim
                let p = offset(c, if q < 60 { r * rng.next_f64().sqrt() } else { r }, rng.next_f64() * std::f64::consts::TAU);
                let at = l.centres_around(p);
                for cell in &at.cells {
                    assert!(
                        st.centres.iter().any(|(k, _)| k == cell),
                        "cap {x} cells at {c:?}: the centre {cell:?} a read at {p:?} blends is not in the hull ({} centres)",
                        st.centres.len()
                    );
                }
            }
        }
        assert!(taken > 50, "a box of {:.1} cells is taken ({taken} of 60)", std::f64::consts::PI * x);
        println!("x {x}: box {:.2} cells, up to {max_centres} centres", std::f64::consts::PI * x);
    }
    // wider than the box limit: no hull, no tight range
    for x in [1.4, 2.0, 5.0] {
        let c = at_cell(0, 128.0, 128.0);
        assert!(l.cap_hull(c, x * cell_angle).is_none(), "a box of {:.1} cells is refused", std::f64::consts::PI * x);
        assert!(l.tight_range_over_cap(c, x * cell_angle).unwrap().is_none());
    }
}

// spec: GEN-203, TEST-184
#[test]
fn bounds_over_caps_a_few_cells_wide_hold_every_height_nest_and_stay_narrow_with_the_layer_on() {
    let g = grid();
    let src = GridSource(&g);
    let cell_angle = std::f64::consts::FRAC_PI_2 / LAYER_CELLS as f64;
    for c1 in [false, true] {
        let f = plain(&src, c1).with_layer(layer(1.0, 3), 0.0).unwrap();
        let mut rng = SplitMix64(1851);
        let global = 2.0 * f.max_abs_height_m();
        let mut widths: Vec<(f64, Vec<f64>)> = Vec::new();
        for x in [0.35, 0.6, 0.9, 1.27, 1.6, 1.9] {
            let r = x * cell_angle;
            let mut w = Vec::new();
            for _ in 0..60 {
                let c = at_cell(0, 20.0 + 200.0 * rng.next_f64(), 20.0 + 200.0 * rng.next_f64());
                let (lo, hi) = f.height_bounds(c, r);
                for q in 0..60 {
                    let d = offset(c, if q < 40 { r * rng.next_f64().sqrt() } else { r }, rng.next_f64() * std::f64::consts::TAU);
                    let h = f.height(d);
                    assert!(
                        h >= lo && h <= hi && f64::from(h as f32) >= lo && f64::from(h as f32) <= hi,
                        "c1 {c1}: height {h} outside [{lo}, {hi}] (cap {x} cells at {c:?})"
                    );
                }
                // an inner cap anywhere in the outer one has a range inside the outer's (LOD-012)
                for _ in 0..3 {
                    let ir = r * rng.next_f64() * 0.5;
                    let ic = offset(c, r * 0.5 * rng.next_f64(), rng.next_f64() * std::f64::consts::TAU);
                    let (ilo, ihi) = f.height_bounds(ic, ir);
                    assert!(
                        ilo >= lo - MONOTONE_SLACK_M && ihi <= hi + MONOTONE_SLACK_M,
                        "c1 {c1}: inner [{ilo}, {ihi}] not within outer [{lo}, {hi}] ({ir} in {r} at {c:?})"
                    );
                }
                w.push(hi - lo);
            }
            w.sort_by(f64::total_cmp);
            widths.push((x, w));
        }
        assert!(f.error().is_none());
        for (x, w) in &widths {
            let (median, p90) = (w[w.len() / 2], w[w.len() * 9 / 10]);
            println!("c1 {c1}: cap {x} cells: bound width median {median:.1} m, p90 {p90:.1} m, of the global {global:.0} m");
            assert!(median < 0.25 * global, "c1 {c1}: a cap of {x} cells bounds {median} m of {global} m at the median");
            // the pin takes the hull of its centres, the layer and the base the grids of 24 spacings: against the widths of main before them (f04338221, this world, 60 caps) a cap of 0.6 cells or more is at most 0.8 of it
            if let Some(before) = [(0.6, [931.2, 2139.2]), (0.9, [1279.8, 2520.9]), (1.27, [1353.0, 2771.6])].iter().find(|(bx, _)| bx == x)
            {
                let before = before.1[usize::from(c1)];
                assert!(
                    median <= 0.8 * before,
                    "c1 {c1}: a cap of {x} cells bounds {median} m at the median, main before the change {before} m"
                );
            }
        }
    }
}

// spec: GEN-205, TEST-189
#[test]
fn the_kernel_read_reproduces_a_plane_stays_in_range_is_continuous_across_cell_lines_and_has_the_slope_the_bounds_assume() {
    let mut rng = SplitMix64(205);
    for _ in 0..2000 {
        // a plane through the stencil is read as itself (the weights sum to 1 and have the mean of the point)
        let (a, b, c) = (rng.next_f64() * 100.0 - 50.0, rng.next_f64() * 20.0 - 10.0, rng.next_f64() * 20.0 - 10.0);
        let mut plane = [[0.0; 4]; 4];
        for (r, row) in plane.iter_mut().enumerate() {
            for (k, v) in row.iter_mut().enumerate() {
                *v = a + b * (k as f64 - 1.0) + c * (r as f64 - 1.0);
            }
        }
        let (fx, fy) = (rng.next_f64(), rng.next_f64());
        let got = kernel_read(plane, fx, fy);
        assert!((got - (a + b * fx + c * fy)).abs() < 1e-9, "a plane is read as itself: {got}");
        // no overshoot: the read lies within the range of the 16 cells
        let mut p = [[0.0; 4]; 4];
        for row in p.iter_mut() {
            for v in row.iter_mut() {
                *v = rng.next_f64() * 200.0 - 100.0;
            }
        }
        let (lo, hi) = p.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &v| (l.min(v), h.max(v)));
        let v = kernel_read(p, fx, fy);
        assert!(v >= lo - 1e-9 && v <= hi + 1e-9, "{v} outside {lo}..{hi}");
    }
    // continuous across a cell line: the stencil of the next cell is the same cells shifted by one, and the end of one cell is the start of the next
    for _ in 0..2000 {
        let mut wide = [[0.0; 5]; 4];
        for row in wide.iter_mut() {
            for v in row.iter_mut() {
                *v = rng.next_f64() * 100.0;
            }
        }
        let (mut left, mut right) = ([[0.0; 4]; 4], [[0.0; 4]; 4]);
        for r in 0..4 {
            for k in 0..4 {
                left[r][k] = wide[r][k];
                right[r][k] = wide[r][k + 1];
            }
        }
        let fy = rng.next_f64();
        let (a, b) = (kernel_read(left, 1.0, fy), kernel_read(right, 0.0, fy));
        assert!((a - b).abs() < 1e-9, "a step of {} across a cell line", (a - b).abs());
    }
    // a centre reads (1 4 1) / 6 of its row and then of its column: smoothing, not exact
    let mut spike = [[0.0; 4]; 4];
    spike[1][1] = 6.0;
    assert!((kernel_read(spike, 0.0, 0.0) - 6.0 * 4.0 / 6.0 * 4.0 / 6.0).abs() < 1e-12);
    // the slope along an axis is at most the largest difference of two touching cells (and so under READ_SLOPE_FACTOR)
    let mut worst = 0.0f64;
    for _ in 0..4000 {
        let mut p = [[0.0; 4]; 4];
        for row in p.iter_mut() {
            for v in row.iter_mut() {
                *v = if rng.next_f64() < 0.5 { 100.0 * rng.next_f64() } else { 100.0 * f64::from(rng.next_u64() as u8 % 2) };
            }
        }
        let mut d = 0.0f64;
        for j in 0..4 {
            for i in 0..4 {
                if i < 3 {
                    d = d.max((p[j][i + 1] - p[j][i]).abs());
                }
                if j < 3 {
                    d = d.max((p[j + 1][i] - p[j][i]).abs());
                }
            }
        }
        if d == 0.0 {
            continue;
        }
        let (fx, fy, h) = (rng.next_f64(), rng.next_f64(), 1e-6);
        let sx = (kernel_read(p, (fx + h).min(1.0), fy) - kernel_read(p, (fx - h).max(0.0), fy)).abs() / (2.0 * h);
        let sy = (kernel_read(p, fx, (fy + h).min(1.0)) - kernel_read(p, fx, (fy - h).max(0.0))).abs() / (2.0 * h);
        worst = worst.max(sx / d).max(sy / d);
    }
    assert!(worst <= 1.0 + 1e-6, "the kernel's slope reaches {worst} times the largest touching difference, the argument says 1");
    assert!(std::hint::black_box(READ_SLOPE_FACTOR) >= 1.0);
}

/// A lake of a square of the layer's cells on one face (the cells `i0..=i1` by `j0..=j1`), at level 0.
struct SquareLake {
    cells: usize,
    face: Face,
    i0: i64,
    j0: i64,
    i1: i64,
    j1: i64,
}

impl LakeMaskSource for SquareLake {
    fn cells(&self) -> usize {
        self.cells
    }
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        let inside = face == self.face && (self.i0..=self.i1).contains(&i) && (self.j0..=self.j1).contains(&j);
        Ok(inside.then_some(LakeCell { face, index: 0, level_m: 0.0 }))
    }
    fn identity(&self) -> u64 {
        hash_u64s(0x5141_4c4b, &[u64::from(self.face.0), self.i0 as u64, self.j0 as u64, self.i1 as u64, self.j1 as u64])
    }
    fn lake_free_box(&self, face: Face, i0: i64, j0: i64, i1: i64, j1: i64) -> bool {
        // only a source that says so certifies (the trait's default is no)
        face != self.face || i1 < self.i0 || i0 > self.i1 || j1 < self.j0 || j0 > self.j1
    }
}

/// A source of the same lake that does not certify anything (the trait's default for `lake_free_box`).
struct UncertifiedLake(SquareLake);

impl LakeMaskSource for UncertifiedLake {
    fn cells(&self) -> usize {
        self.0.cells()
    }
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        self.0.lake_at(face, i, j)
    }
    fn identity(&self) -> u64 {
        self.0.identity()
    }
}

/// A lake mask that cannot be read.
struct BrokenLake;

impl LakeMaskSource for BrokenLake {
    fn identity(&self) -> u64 {
        0 // a source with no identity (a test source)
    }
    fn cells(&self) -> usize {
        LAYER_CELLS
    }
    fn lake_at(&self, _: Face, _: i64, _: i64) -> Result<Option<LakeCell>, ReadError> {
        Err(ReadError::Source("the lake mask is unreadable".into()))
    }
    // a bowl that answers where the water cannot: the water's own read error must fail the height, not pass for dry
    fn bowl_at(&self, _: Face, _: i64, _: i64) -> Result<Option<LakeCell>, ReadError> {
        Ok(None)
    }
}

/// A layer at the production face geometry (98,304 cells a face edge) of hashed cell noise of `amp` metres: the geometry the halo's cells and the sea's shore are made for.
struct NoisyProduction {
    grid: TileGrid,
    amp: f64,
    held: std::sync::Mutex<std::collections::HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl LayerSource for NoisyProduction {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if let Some(t) = self.held.lock().unwrap().get(&(face.0, ti, tj)) {
            return Ok(Some(Arc::clone(t)));
        }
        let t = self.grid.tile;
        let value = |i: usize, j: usize| {
            let h = (hash_u64s(0x0c0a, &[u64::from(face.0), i as u64, j as u64]) >> 11) as f64 / (1u64 << 53) as f64;
            ((2.0 * h - 1.0) * self.amp) as f32
        };
        let core: Vec<f32> = (0..t * t).map(|k| value(ti as usize * t + k % t, tj as usize * t + k / t)).collect();
        let result = Arc::new(TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: zero_stats(),
        });
        let made = Arc::new(LayerTile::new(result, t)?);
        self.held.lock().unwrap().insert((face.0, ti, tj), Arc::clone(&made));
        Ok(Some(made))
    }
    fn global_range(&self) -> (f64, f64) {
        (-self.amp, self.amp)
    }
    fn id(&self) -> u64 {
        0x0c0a
    }
}

/// The sea level of the tests that want no sea: below every ground the bake has.
const NO_SEA_M: f64 = -30_000.0;

// spec: GEN-205, TEST-189
#[test]
fn away_from_water_the_field_reads_the_smoothed_layer_and_at_a_cell_centre_the_ground_is_the_base_plus_the_smoothed_change() {
    let g = grid();
    let src = GridSource(&g);
    let l = layer(1.0, 3);
    for c1 in [false, true] {
        let on = plain(&src, c1).with_layer(l.clone(), NO_SEA_M).unwrap();
        // A layer of zeros on the same grid: the same band and pinned detail, no change.
        let band = plain(&src, c1).with_layer(layer(0.0, 3), NO_SEA_M).unwrap();
        let mut rng = SplitMix64(205);
        let mut differs = 0;
        for _ in 0..400 {
            let d = random_dir(&mut rng);
            let want = band.height(d) + coast_fade(on.base_elevation(d), NO_SEA_M) * l.change_smoothed(d).unwrap();
            assert_eq!(on.height(d).to_bits(), want.to_bits(), "c1 {c1}: the band's height plus the smoothed change");
            differs += usize::from((l.change_smoothed(d).unwrap() - l.change_at(d).unwrap()).abs() > 0.1);
        }
        assert!(differs > 100, "c1 {c1}: the two reads differ on the noisy layer ({differs} of 400 by more than 0.1 m)");
        // At a centre the detail is pinned to 0 (GEN-187): the base plus the smoothed change, which is not the stored sample (GEN-188's read is).
        let mut moved = 0;
        for _ in 0..200 {
            let inner = (LAYER_CELLS - 4) as u64;
            let (f, i, j) = ((rng.next_u64() % 6) as u8, 2 + (rng.next_u64() % inner) as usize, 2 + (rng.next_u64() % inner) as usize);
            let c = cell_dir(f, i, j);
            let e = on.base_elevation(c);
            let want = e + coast_fade(e, NO_SEA_M) * l.change_smoothed(c).unwrap();
            assert_eq!(on.height(c).to_bits(), want.to_bits(), "c1 {c1}: cell ({f}, {i}, {j})");
            moved += usize::from((l.change_smoothed(c).unwrap() - l.change_at(c).unwrap()).abs() > 0.1);
        }
        assert!(moved > 50, "c1 {c1}: the smoothed centre is not the stored sample ({moved} of 200)");
        assert!(on.error().is_none());
    }
}

// spec: GEN-205, TEST-189
#[test]
fn at_and_beside_a_lake_the_height_is_the_plain_reads_and_the_weight_ramps_to_the_smoothed_read_away_from_it() {
    let g = grid();
    let src = GridSource(&g);
    let l = layer(1.0, 3);
    let lake = Arc::new(SquareLake { cells: LAYER_CELLS, face: Face(1), i0: 100, j0: 100, i1: 109, j1: 109 });
    let halo = Arc::new(WaterHalo::new(Some(lake.clone())));
    let with = plain(&src, true).with_layer(l.clone(), NO_SEA_M).unwrap().with_water_halo(halo).unwrap();
    let raw = plain(&src, true).with_layer(l.clone(), NO_SEA_M).unwrap().with_plain_read();
    let smooth = plain(&src, true).with_layer(l.clone(), NO_SEA_M).unwrap();
    // the half-cell sample grid of the bars over cells 88..=122 of the lake's face, by the Chebyshev distance of the point's cell from the lake's (0: the water, 1: the shore ring)
    let mut worst = [0.0f64; 16];
    let mut counts = [0usize; 16];
    let (mut ramped, mut far_equal) = (0usize, 0usize);
    let mut y = 88.0;
    while y < 122.0 {
        let mut x = 88.0;
        while x < 122.0 {
            let d = at_cell(1, x, y);
            let (ci, cj) = (libm::floor(x + 0.5) as i64, libm::floor(y + 0.5) as i64);
            let r = ((lake.i0 - ci).max(ci - lake.i1)).max((lake.j0 - cj).max(cj - lake.j1)).max(0) as usize;
            let (h, hr, hs) = (with.height(d), raw.height(d), smooth.height(d));
            if r <= 1 {
                assert_eq!(
                    h.to_bits(),
                    hr.to_bits(),
                    "D1 bar 4: delta_h is 0 on the water and its 1-cell shore ring (cell distance {r} at ({x}, {y}))"
                );
            }
            if r < worst.len() {
                worst[r] = worst[r].max((h - hr).abs());
                counts[r] += 1;
            }
            if r >= 8 {
                assert_eq!(h.to_bits(), hs.to_bits(), "from 8 cells out the field reads the smoothed layer ({x}, {y})");
                far_equal += 1;
            } else if r >= 2 && (h - hr).abs() > 1e-9 {
                ramped += 1;
            }
            x += 0.5;
        }
        y += 0.5;
    }
    eprintln!(
        "GEN-205 bar-4 form, largest |height - plain read| by cell distance from the lake: {:?}",
        worst.iter().take(10).map(|v| (v * 1000.0).round() / 1000.0).collect::<Vec<_>>()
    );
    assert!(ramped > 50 && far_equal > 100, "the weight ramps between the shore and 8 cells out ({ramped}, {far_equal})");
    assert!(counts[0] > 100 && counts[1] > 100);
    // a batch reads as single reads, on one thread and on eight (CON-14)
    let dirs: Vec<Vec3> = (0..300).map(|k| at_cell(1, 90.0 + f64::from(k % 30) * 1.1, 90.0 + f64::from(k / 30) * 3.1)).collect();
    let singles: Vec<u64> = dirs.iter().map(|d| with.height(*d).to_bits()).collect();
    assert_eq!(with.heights(&dirs).iter().map(|h| h.to_bits()).collect::<Vec<_>>(), singles, "a batch is the single reads");
    for threads in [1usize, 8] {
        let got: Vec<u64> = with.heights_threaded(&dirs, &threads).iter().map(|h| h.to_bits()).collect();
        assert_eq!(got, singles, "{threads} threads");
    }
    assert!(with.error().is_none());
}

// spec: GEN-205, TEST-189
#[test]
fn the_height_has_no_step_across_the_weights_ramp_a_cell_line_or_a_cube_edge() {
    let g = grid();
    let src = GridSource(&g);
    let l = layer(1.0, 3);
    let lake = Arc::new(SquareLake { cells: LAYER_CELLS, face: Face(1), i0: 100, j0: 100, i1: 109, j1: 109 });
    let f = plain(&src, true).with_layer(l, NO_SEA_M).unwrap().with_water_halo(Arc::new(WaterHalo::new(Some(lake)))).unwrap();
    // along a row through the lake and out across the ramp, and along a row beside a cube edge: pairs 1e-7 cells apart
    for (face, y, from, to) in [(1u8, 104.5, 96.0, 124.0), (1, 140.5, 0.0, 6.0), (1, 140.5, 250.0, 256.0)] {
        let mut x = from;
        let mut worst = 0.0f64;
        while x < to {
            let (a, b) = (f.height(at_cell(face, x, y)), f.height(at_cell(face, x + 1e-7, y)));
            worst = worst.max((a - b).abs());
            x += 0.173;
        }
        assert!(worst < 1e-3, "face {face} row {y}: a step of {worst} m between points 1e-7 cells apart");
    }
}

// spec: GEN-205, GEN-203, TEST-189
#[test]
fn over_steep_ground_the_bounds_hold_every_height_of_the_smoothed_field_beside_a_lake() {
    // the checkerboard of +-100 m cells (the steepest ground the layer can have) and a lake in it: the plain read, the smoothed read and every weight between them
    let checker: Value = Arc::new(|_, i, j| if (i + j) % 2 == 0 { 100.0 } else { -100.0 });
    let l = Arc::new(ErosionLayer::new(Arc::new(MemoryLayer::of(checker, false, 79))).unwrap());
    let g = grid();
    let src = GridSource(&g);
    let lake = Arc::new(SquareLake { cells: LAYER_CELLS, face: Face(1), i0: 100, j0: 100, i1: 103, j1: 103 });
    let f = plain(&src, true).with_layer(l, NO_SEA_M).unwrap().with_water_halo(Arc::new(WaterHalo::new(Some(lake)))).unwrap();
    let mut rng = SplitMix64(2051);
    let mut taken = 0;
    for _ in 0..300 {
        // a cap of a tenth of a cell to a few cells, over and around the lake and its ramp
        let (cx, cy) = (92.0 + rng.next_f64() * 30.0, 92.0 + rng.next_f64() * 30.0);
        let c = at_cell(1, cx, cy);
        let r = 0.006 * (0.1 + rng.next_f64() * 2.5);
        let (lo, hi) = f.height_bounds(c, r);
        taken += 1;
        for q in 0..60 {
            let theta = if q < 30 { r * rng.next_f64().sqrt() } else { r };
            let d = offset(c, theta, rng.next_f64() * std::f64::consts::TAU);
            let h = f.height(d);
            assert!(h >= lo - 1e-6 && h <= hi + 1e-6, "height {h} outside [{lo}, {hi}] in a cap of {r} rad at ({cx}, {cy})");
        }
    }
    assert!(taken > 200);
    assert!(f.error().is_none());
}

// spec: GEN-205, TEST-189
#[test]
fn the_weight_is_exactly_1_away_from_water_and_exactly_0_on_the_shore_and_the_keys_follow_the_halo() {
    let g = grid();
    let src = GridSource(&g);
    let l = layer(1.0, 3);
    let lake = Arc::new(SquareLake { cells: LAYER_CELLS, face: Face(1), i0: 100, j0: 100, i1: 109, j1: 109 });
    let f =
        plain(&src, true).with_layer(l.clone(), NO_SEA_M).unwrap().with_water_halo(Arc::new(WaterHalo::new(Some(lake.clone())))).unwrap();
    let mut rng = SplitMix64(2059);
    let mut dry = 0;
    for _ in 0..20_000 {
        let d = random_dir(&mut rng);
        let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, d);
        let near = face == Face(1)
            && ((s + 1.0) * 0.5 * LAYER_CELLS as f64 - 105.0).abs() < 30.0
            && ((t + 1.0) * 0.5 * LAYER_CELLS as f64 - 105.0).abs() < 30.0;
        if !near {
            assert_eq!(f.halo_weight_at(d), 1.0, "a point away from every lake weighs 1 exactly");
            dry += 1;
        }
    }
    assert!(dry > 19_000);
    for k in 0..200 {
        let d = at_cell(1, 99.0 + f64::from(k % 20) * 0.55, 99.0 + f64::from(k / 20) * 1.1);
        assert_eq!(f.halo_weight_at(d), 0.0, "on the water and its ring the weight is 0 exactly ({k})");
    }
    // the keys: the layer's read version, the halo's lakes (their identity), the plain read and the sea alone each give another key; the sea alone is the default
    let key = |field: &ErosionField| field.inputs_hash();
    let default = plain(&src, true).with_layer(l.clone(), NO_SEA_M).unwrap();
    let sea_only = plain(&src, true).with_layer(l.clone(), NO_SEA_M).unwrap().with_water_halo(Arc::new(WaterHalo::sea_only())).unwrap();
    let other = Arc::new(SquareLake { cells: LAYER_CELLS, face: Face(1), i0: 100, j0: 100, i1: 110, j1: 109 });
    let with_other =
        plain(&src, true).with_layer(l.clone(), NO_SEA_M).unwrap().with_water_halo(Arc::new(WaterHalo::new(Some(other)))).unwrap();
    let raw = plain(&src, true).with_layer(l, NO_SEA_M).unwrap().with_plain_read();
    assert_eq!(key(&default), key(&sea_only), "the sea alone is the default");
    let keys = [key(&default), key(&f), key(&with_other), key(&raw)];
    for a in 0..4 {
        for b in a + 1..4 {
            assert_ne!(keys[a], keys[b], "keys {a} and {b} differ: the sea alone, two lakes, the plain read");
        }
    }
}

// spec: GEN-205, TEST-189
#[test]
fn on_the_sea_and_its_shore_the_height_is_the_plain_reads_at_the_production_geometry() {
    // the layer's cells are 102 m, the halo's rules are made for them: a quiet noise of 6 m, and the shore where the bench bake's ground crosses the sea (sea level 0)
    let g = grid();
    let src = GridSource(&g);
    let l = Arc::new(
        ErosionLayer::new(Arc::new(NoisyProduction {
            grid: TileGrid { cells: 98_304, tile: 64, halo: 8, radius_m: R },
            amp: 6.0,
            held: Default::default(),
        }))
        .unwrap(),
    );
    let smooth = plain(&src, true).with_layer(l.clone(), 0.0).unwrap();
    let raw = plain(&src, true).with_layer(l, 0.0).unwrap().with_plain_read();
    let mut rng = SplitMix64(2054);
    let (mut shores, mut wet, mut off, mut dry_moved) = (0, 0usize, 0usize, 0usize);
    let cell_m = core::f64::consts::FRAC_PI_2 * R / 98_304.0;
    for _ in 0..400_000 {
        let c = random_dir(&mut rng);
        let e = smooth.base_elevation(c);
        if e.abs() > 8.0 {
            continue;
        }
        shores += 1;
        // the half-cell grid over 12 cells round the shore point, on the tangent plane
        for a in -12..=12 {
            for b in -12..=12 {
                let d = offset(c, f64::from(a) * 0.5 * cell_m, f64::from(b) * 0.5 * cell_m);
                let (hs, hr) = (smooth.height(d), raw.height(d));
                if hr <= 0.0 {
                    wet += 1;
                    off += usize::from(hs.to_bits() != hr.to_bits());
                } else if hr > 120.0 {
                    dry_moved += usize::from((hs - hr).abs() > 1e-6);
                }
            }
        }
        if shores == 12 {
            break;
        }
    }
    eprintln!(
        "GEN-205 sea: {shores} shore places, {wet} wet samples, {off} of them off the plain read; {dry_moved} samples over 120 m moved"
    );
    assert!(shores >= 6 && wet > 500, "the bench has shores to read ({shores} places, {wet} wet samples)");
    assert_eq!(off, 0, "D1 bar 4: delta_h is 0 on wet ground at the sea ({off} of {wet} wet samples differ)");
    assert!(smooth.error().is_none());
}

// spec: GEN-205, TEST-189
#[test]
fn the_height_beside_a_lake_has_no_step_across_a_cube_edge_or_a_layer_tile_seam_and_a_batch_over_a_blocked_source_equals_single_reads() {
    let g = grid();
    let plain_src = GridSource(&g);
    let l = layer(1.0, 3);
    // a lake at a cube edge (face 1, cells 0..9) and one on a tile seam (tiles of 64 cells: the seam lies between cells 63 and 64)
    for lake in [
        SquareLake { cells: LAYER_CELLS, face: Face(1), i0: 0, j0: 100, i1: 9, j1: 109 },
        SquareLake { cells: LAYER_CELLS, face: Face(1), i0: 60, j0: 100, i1: 66, j1: 109 },
    ] {
        let f = plain(&plain_src, true)
            .with_layer(l.clone(), NO_SEA_M)
            .unwrap()
            .with_water_halo(Arc::new(WaterHalo::new(Some(Arc::new(lake)))))
            .unwrap();
        let mut worst = 0.0f64;
        let mut pairs = 0;
        for k in 0..400 {
            let t = 2.0 * (84.0 + f64::from(k) * 0.1) / LAYER_CELLS as f64 - 1.0;
            // across the cube edge s = -1 (the neighbour's cells are read on its own face), 2e-11 rad apart
            let e = face_to_direction(&TangentWarp, Face(1), -1.0, t);
            let inward = face_to_direction(&TangentWarp, Face(1), 0.0, 0.0);
            let across = (e - inward * e.dot(inward)).normalized();
            let tangent = (across - e * across.dot(e)).normalized();
            let (a, b) = ((e + tangent * 1e-11).normalized(), (e - tangent * 1e-11).normalized());
            worst = worst.max((f.height(a) - f.height(b)).abs());
            // across the tile seam
            let (c, d) = (at_cell(1, 63.5 - 1e-9, 84.0 + f64::from(k) * 0.1), at_cell(1, 63.5 + 1e-9, 84.0 + f64::from(k) * 0.1));
            worst = worst.max((f.height(c) - f.height(d)).abs());
            pairs += 2;
        }
        assert!(pairs == 800 && worst < 1e-3, "a step of {worst} m across a cube edge or a tile seam beside a lake");
        assert!(f.error().is_none());
    }
    // a gathered batch over a blocked source: the halo reads the lattice through the field's own source, not the batch's table
    let src = Blocked(&plain_src);
    let lake = Arc::new(SquareLake { cells: LAYER_CELLS, face: Face(1), i0: 100, j0: 100, i1: 109, j1: 109 });
    let f = plain(&src, true).with_layer(l, NO_SEA_M).unwrap().with_water_halo(Arc::new(WaterHalo::new(Some(lake)))).unwrap();
    let dirs: Vec<Vec3> = (0..300).map(|k| at_cell(1, 94.0 + f64::from(k % 30) * 0.5, 94.0 + f64::from(k / 30) * 1.7)).collect();
    let singles: Vec<u64> = dirs.iter().map(|d| f.height(*d).to_bits()).collect();
    assert!(dirs.iter().all(|d| f.height(*d).is_finite()));
    assert_eq!(f.heights(&dirs).iter().map(|h| h.to_bits()).collect::<Vec<_>>(), singles, "a gathered batch is the single reads");
    for threads in [1usize, 8] {
        assert_eq!(f.heights_threaded(&dirs, &threads).iter().map(|h| h.to_bits()).collect::<Vec<_>>(), singles, "{threads} threads");
    }
    assert!(f.error().is_none(), "{:?}", f.error());
}

// spec: GEN-205, GEN-204, CON-29, TEST-189
#[test]
#[should_panic(expected = "never the live flood")]
fn the_water_halo_refuses_the_live_flood_in_place_of_the_baked_lakes() {
    let base = Arc::new(SquareLake { cells: LAYER_CELLS, face: Face(1), i0: 100, j0: 100, i1: 109, j1: 109 });
    let live = planet_generators::lake_flood::LiveLakes::new(base.clone());
    // the base is welcome, the live lakes are not
    let _ = WaterHalo::new(Some(base));
    let _ = WaterHalo::new(Some(Arc::new(live)));
}

// spec: GEN-205, TEST-189
#[test]
fn a_lake_mask_that_cannot_be_read_gives_nan_and_the_fields_error_and_leaves_nothing_in_the_memo() {
    let g = grid();
    let src = GridSource(&g);
    let l = layer(1.0, 3);
    let halo = Arc::new(WaterHalo::new(Some(Arc::new(BrokenLake))));
    let f = plain(&src, true).with_layer(l, NO_SEA_M).unwrap().with_water_halo(halo).unwrap();
    let d = at_cell(1, 100.3, 100.7);
    assert!(f.height(d).is_nan(), "a failed mask read is a NaN height");
    assert!(f.error().is_some_and(|e| e.contains("unreadable")), "{:?}", f.error());
    assert!(f.height(d).is_nan(), "and the next read fails again: nothing of the failure was kept");
}

// spec: GEN-205, TEST-189
#[test]
fn a_cold_halo_block_at_the_shore_reads_the_same_on_one_thread_and_on_eight_and_its_cost_is_printed() {
    // Indicative (CON-20: no perf window; a loaded machine inflates it): the first weight read at a shore makes up to four blocks of 32 x 32 cells (the wet test of 44 x 44 cells each); the second read is the memo's.
    let g = grid();
    let src = GridSource(&g);
    let l = Arc::new(
        ErosionLayer::new(Arc::new(NoisyProduction {
            grid: TileGrid { cells: 98_304, tile: 64, halo: 8, radius_m: R },
            amp: 6.0,
            held: Default::default(),
        }))
        .unwrap(),
    );
    let make = || plain(&src, true).with_layer(l.clone(), 0.0).unwrap();
    let probe = make();
    let mut rng = SplitMix64(2056);
    let mut places: Vec<Vec3> = Vec::new();
    while places.len() < 16 {
        let c = random_dir(&mut rng);
        // far from the others (a block is 3.3 km) and a metre or so from the sea
        if probe.base_elevation(c).abs() < 8.0 && places.iter().all(|p| p.angle_to(c) * R > 20_000.0) {
            places.push(c);
        }
    }
    let places = &places[..8];
    // the layer's tiles are warm for both (they are the layer source's: a store caches them), the field and its halo are fresh: the cost is the halo's
    for c in places {
        let _ = l.change_pair(*c).unwrap();
    }
    let _ = make().height(places[0]);
    let one = make();
    let t = std::time::Instant::now();
    let w1: Vec<f64> = places.iter().map(|c| one.halo_weight_at(*c)).collect();
    let cold = t.elapsed().as_secs_f64();
    let t = std::time::Instant::now();
    let again: Vec<f64> = places.iter().map(|c| one.halo_weight_at(*c)).collect();
    let warm = t.elapsed().as_secs_f64();
    assert_eq!(
        w1.iter().map(|w| w.to_bits()).collect::<Vec<_>>(),
        again.iter().map(|w| w.to_bits()).collect::<Vec<_>>(),
        "the memo gives the bits the block made"
    );
    // the same places on eight threads through a batch of heights (a height at each asks for its blocks), on a fresh field and halo, and on one thread
    let eight = make();
    let dirs: Vec<Vec3> = places.to_vec();
    let t = std::time::Instant::now();
    let h8 = eight.heights_threaded(&dirs, &8);
    let par = t.elapsed().as_secs_f64();
    let serial = make();
    let t = std::time::Instant::now();
    let h1: Vec<f64> = dirs.iter().map(|d| serial.height(*d)).collect();
    let ser = t.elapsed().as_secs_f64();
    assert_eq!(
        h8.iter().map(|h| h.to_bits()).collect::<Vec<_>>(),
        h1.iter().map(|h| h.to_bits()).collect::<Vec<_>>(),
        "8 threads and 1 thread give the same bits"
    );
    eprintln!(
        "GEN-205 cold halo, layer tiles warm: 8 shore places on 1 thread {:.1} ms (about {:.1} ms a place, up to 4 blocks), the memo {:.3} ms; the heights of the same places on a fresh field: 1 thread {:.1} ms, 8 threads {:.1} ms; (the first height of a process builds the landform lattice, about 0.5 s, once)",
        cold * 1e3,
        cold * 1e3 / 8.0,
        warm * 1e3,
        ser * 1e3,
        par * 1e3
    );
    for threads in [1usize, 2, 4, 8] {
        let f = make();
        let t = std::time::Instant::now();
        let _ = f.heights_threaded(&dirs, &threads);
        let first = t.elapsed().as_secs_f64();
        let t = std::time::Instant::now();
        let _ = f.heights_threaded(&dirs, &threads);
        eprintln!(
            "GEN-205 cold halo: {threads} threads, fresh field: {:.1} ms, again {:.2} ms",
            first * 1e3,
            t.elapsed().as_secs_f64() * 1e3
        );
    }
    assert!(one.error().is_none() && eight.error().is_none());
}

// spec: GEN-205, TEST-189
#[test]
fn with_the_relief_channels_on_the_height_on_the_sea_is_still_the_plain_reads() {
    // the relief channels bend the base (`m + k (e - m)`, the detail times `k`): the shore is where the relief height crosses the sea, not the base, and the halo's wet test must follow it
    let g = grid();
    let src = GridSource(&g);
    let l = Arc::new(
        ErosionLayer::new(Arc::new(NoisyProduction {
            grid: TileGrid { cells: 98_304, tile: 64, halo: 8, radius_m: R },
            amp: 6.0,
            held: Default::default(),
        }))
        .unwrap(),
    );
    let smooth = relief(&src, true).with_layer(l.clone(), 0.0).unwrap();
    let raw = relief(&src, true).with_layer(l, 0.0).unwrap().with_plain_read();
    let mut rng = SplitMix64(2057);
    let (mut shores, mut wet, mut off) = (0, 0usize, 0usize);
    let cell_m = core::f64::consts::FRAC_PI_2 * R / 98_304.0;
    for _ in 0..400_000 {
        let c = random_dir(&mut rng);
        if raw.height(c).abs() > 8.0 {
            continue;
        }
        shores += 1;
        for a in -10..=10 {
            for b in -10..=10 {
                let d = offset(c, f64::from(a) * 0.5 * cell_m, f64::from(b) * 0.5 * cell_m);
                let (hs, hr) = (smooth.height(d), raw.height(d));
                if hr <= 0.0 {
                    wet += 1;
                    off += usize::from(hs.to_bits() != hr.to_bits());
                }
            }
        }
        if shores == 4 {
            break;
        }
    }
    eprintln!("GEN-205 sea with the relief channels: {shores} shore places, {wet} wet samples, {off} of them off the plain read");
    assert!(shores >= 3 && wet > 150, "the bench has shores to read ({shores} places, {wet} wet samples)");
    assert_eq!(off, 0, "delta_h is 0 on wet ground at the sea with the relief channels on ({off} of {wet} wet samples differ)");
    assert!(smooth.error().is_none());
}

/// A layer at the production face geometry of noise of `amp` metres.
fn production_layer(amp: f64) -> Arc<ErosionLayer> {
    Arc::new(
        ErosionLayer::new(Arc::new(NoisyProduction {
            grid: TileGrid { cells: 98_304, tile: 64, halo: 8, radius_m: R },
            amp,
            held: Default::default(),
        }))
        .unwrap(),
    )
}

/// The bench grid with every elevation set to one height: a plain (the base is smooth, its slope 0).
struct Plain<'a>(&'a GridSource<'a>, f32);

impl LatticeSource for Plain<'_> {
    fn res(&self) -> u32 {
        self.0.res()
    }
    fn at(&self, f: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        let mut s = self.0.at(f, i, j)?;
        s.elevation_m = self.1;
        Ok(s)
    }
}

// spec: GEN-205, TEST-189
#[test]
fn a_dry_coastal_plain_above_the_sea_weighs_1_whatever_the_sea_level_is() {
    // F1 of the review of #1822: the wet margin is the field's own pinned detail below the ground (about 10 m on flat ground at the coast), not the old terrain's 60 m over land, so a plain 30 m or more above the sea (where the landform lift is low, as at a coast)
    // is dry and smoothed, at a sea of 0 and at one of -200 m; a plain at the sea is wet (weight 0). The layer's cell noise (+-6 m) is not the ground's slope.
    let g = grid();
    let inner = GridSource(&g);
    let landform = planet_generators::global::landform_lattice(
        GenContext::new(&WorldDefinition::single_planet(R, SEED)).body_seed(BodyId::PLANET).unwrap(),
    );
    for sea in [0.0f64, -200.0] {
        for (above, want) in [(40.0f64, 1.0f64), (30.0, 1.0), (0.0, 0.0), (-20.0, 0.0)] {
            let src = Plain(&inner, (sea + above) as f32);
            let f = plain(&src, true).with_layer(production_layer(6.0), sea).unwrap();
            let mut rng = SplitMix64(2060);
            let mut places = 0;
            while places < 40 {
                let d = random_dir(&mut rng);
                // the fine detail is lifted by the landform (0 at a coast, up to 1 deep in a range): a coast is where it is low
                if landform.bounds(d, 0.001).1 > 0.05 {
                    continue;
                }
                places += 1;
                assert_eq!(f.halo_weight_at(d), want, "sea {sea}, a plain {above} m above it");
            }
            assert!(f.error().is_none());
        }
    }
}

// spec: GEN-205, TEST-189
#[test]
fn the_keys_of_a_plain_field_do_not_follow_the_halo_or_the_order_of_the_calls() {
    // F3 of the review of #1822: a plain field ignores the halo, so every order of the calls gives one key; a smoothed field's key follows the lakes
    let g = grid();
    let src = GridSource(&g);
    let l = layer(1.0, 3);
    let lake = Arc::new(SquareLake { cells: LAYER_CELLS, face: Face(1), i0: 100, j0: 100, i1: 109, j1: 109 });
    let halo = || Arc::new(WaterHalo::new(Some(lake.clone())));
    let base = || plain(&src, true).with_layer(l.clone(), NO_SEA_M).unwrap();
    let a = base().with_water_halo(halo()).unwrap().with_plain_read();
    let b = base().with_plain_read();
    let c = base().with_plain_read().with_water_halo(halo()).unwrap();
    assert_eq!(a.inputs_hash(), b.inputs_hash(), "halo then plain read is the plain read");
    assert_eq!(c.inputs_hash(), b.inputs_hash(), "plain read then halo is the plain read");
    let smooth_with = base().with_water_halo(halo()).unwrap();
    assert_ne!(smooth_with.inputs_hash(), b.inputs_hash(), "the smoothed read is not the plain read");
    assert_ne!(smooth_with.inputs_hash(), base().inputs_hash(), "the lakes are in the smoothed read's key");
    assert_eq!(
        base().inputs_hash(),
        base().with_water_halo(Arc::new(WaterHalo::sea_only())).unwrap().inputs_hash(),
        "the sea alone is the default"
    );
}

// spec: GEN-205, TEST-189
#[test]
fn a_block_far_above_the_sea_with_no_lake_is_settled_by_the_certificate_and_weighs_1_without_the_window_s_reads() {
    // F5 of the review of #1822: a cold block of highland used to cost the window's 44 x 44 wet tests (a base read and a layer read each); with no lake near and the ground well above the sea it costs one bounds query
    let g = grid();
    let src = GridSource(&g);
    let f = |lake: Option<Arc<dyn LakeMaskSource + Send + Sync>>| {
        let halo = Arc::new(WaterHalo::new(lake));
        let field = plain(&src, true).with_layer(production_layer(6.0), 0.0).unwrap().with_water_halo(halo.clone()).unwrap();
        (field, halo)
    };
    let far: Arc<dyn LakeMaskSource + Send + Sync> =
        Arc::new(SquareLake { cells: 98_304, face: Face(5), i0: 100, j0: 100, i1: 109, j1: 109 });
    let uncertified: Arc<dyn LakeMaskSource + Send + Sync> =
        Arc::new(UncertifiedLake(SquareLake { cells: 98_304, face: Face(5), i0: 100, j0: 100, i1: 109, j1: 109 }));
    let (certified, halo_c) = f(Some(far));
    let (blind, halo_b) = f(Some(uncertified));
    let (sea_only, halo_s) = f(None);
    let mut rng = SplitMix64(2061);
    let mut places = 0;
    for _ in 0..2_000_000 {
        let d = random_dir(&mut rng);
        let (face, _, _) = planet_core::cube::direction_to_face(&TangentWarp, d);
        if face == Face(5) || certified.base_elevation(d) < 600.0 {
            continue;
        }
        places += 1;
        let (a, b, c) = (certified.halo_weight_at(d), blind.halo_weight_at(d), sea_only.halo_weight_at(d));
        assert_eq!((a, b, c), (1.0, 1.0, 1.0), "a highland place far from water weighs 1 with and without the certificate");
        if places == 8 {
            break;
        }
    }
    assert!(places >= 4, "the bench has highland ({places} places)");
    assert_eq!(halo_c.wet_reads(), 0, "the certificate settles every block: no wet test ran");
    assert_eq!(halo_s.wet_reads(), 0, "the sea alone certifies too");
    assert!(halo_b.wet_reads() >= places * 40 * 40, "a source that cannot certify is read in full ({} wet tests)", halo_b.wet_reads());
    // a shore is never certified
    let mut rng = SplitMix64(2062);
    for _ in 0..400_000 {
        let d = random_dir(&mut rng);
        if sea_only.base_elevation(d).abs() < 8.0 {
            let before = halo_s.wet_reads();
            let _ = sea_only.halo_weight_at(d);
            assert!(halo_s.wet_reads() > before, "a shore block is made from the wet tests");
            break;
        }
    }
}

// spec: GEN-205, TEST-189
#[test]
fn the_certificate_never_changes_a_weight_over_plains_from_the_sea_to_far_above_it() {
    // the certificate may only say what the per-cell test would: over plains of every height round the threshold, with and without the relief channels, the weights with a source that certifies equal the weights
    // with one that cannot, bit for bit, at random places (the landform lifts the margin where the seed has it)
    let g = grid();
    let inner = GridSource(&g);
    let lake = || SquareLake { cells: 98_304, face: Face(5), i0: 100, j0: 100, i1: 109, j1: 109 };
    for above in [0.0f64, 20.0, 60.0, 120.0, 180.0, 240.0, 320.0, 600.0] {
        let src = Plain(&inner, above as f32);
        for relief_on in [false, true] {
            let make = |lakes: Arc<dyn LakeMaskSource + Send + Sync>| {
                let f = if relief_on { relief(&src, true) } else { plain(&src, true) };
                f.with_layer(production_layer(6.0), 0.0).unwrap().with_water_halo(Arc::new(WaterHalo::new(Some(lakes)))).unwrap()
            };
            let (certified, blind) = (make(Arc::new(lake())), make(Arc::new(UncertifiedLake(lake()))));
            let mut rng = SplitMix64(2063);
            let mut places = 0;
            while places < 30 {
                let d = random_dir(&mut rng);
                if planet_core::cube::direction_to_face(&TangentWarp, d).0 == Face(5) {
                    continue;
                }
                places += 1;
                let (a, b) = (certified.halo_weight_at(d), blind.halo_weight_at(d));
                assert_eq!(a.to_bits(), b.to_bits(), "a plain {above} m above the sea, relief {relief_on}: certified {a}, in full {b}");
            }
            assert!(certified.error().is_none() && blind.error().is_none());
        }
    }
}

/// A layer at the production face geometry that is a wall: on face 1 a change of `land_m` from cell column `wall_i` up and `sea_m` below it (the cells of one tile column a side hold the step), 0 elsewhere.
struct WallProduction {
    grid: TileGrid,
    wall_i: usize,
    land_m: f64,
    sea_m: f64,
    held: std::sync::Mutex<std::collections::HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl LayerSource for WallProduction {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if let Some(t) = self.held.lock().unwrap().get(&(face.0, ti, tj)) {
            return Ok(Some(Arc::clone(t)));
        }
        let t = self.grid.tile;
        let value = |i: usize| {
            if face.0 != 1 {
                0.0
            } else if i >= self.wall_i {
                self.land_m as f32
            } else {
                self.sea_m as f32
            }
        };
        let core: Vec<f32> = (0..t * t).map(|k| value(ti as usize * t + k % t)).collect();
        let result = Arc::new(TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: zero_stats(),
        });
        let made = Arc::new(LayerTile::new(result, t)?);
        self.held.lock().unwrap().insert((face.0, ti, tj), Arc::clone(&made));
        Ok(Some(made))
    }
    fn global_range(&self) -> (f64, f64) {
        (self.sea_m.min(0.0), self.land_m.max(0.0))
    }
    fn id(&self) -> u64 {
        0x0a11
    }
}

// spec: GEN-205, TEST-189, TEST-196
#[test]
fn a_cliff_coast_never_draws_smoothed_ground_under_the_sea() {
    // the lead's falsifier of the wet estimate (2026-12-04): a wall of 300 m straight into the sea (a base of 150 m, the change +150 m on the land side and -200 m on the sea side, so the ground is 300 m and -50 m
    // with the sea at 0): every pixel that is under the sea by a direct read (the plain read) must have a halo weight of 0, i.e. draw the plain height. The count of wet pixels is printed; the count that
    // is not the plain height must be 0. Walls of 100 and 20 m and one with a land side only just above the sea are read too (a smaller step is the harder case for a margin).
    let g = grid();
    let inner = GridSource(&g);
    // the wall in the middle of a face, and 4 cells from a cube edge on either side (the layer's cross-fade there pins the detail differently: GEN-205's second test reads the centre's surface)
    for wall_i in [49_152usize, 4, 98_300] {
        for (land_m, sea_m) in [
            (150.0f64, -200.0f64),
            (-50.0, -200.0),
            (-120.0, -200.0),
            (-125.0, -200.0),
            (-130.0, -200.0),
            (-135.0, -200.0),
            (-138.0, -200.0),
            (-140.0, -200.0),
            (-145.0, -200.0),
        ] {
            // base 150 m, sea 0: ground 150 + land_m on the land side, 150 + sea_m on the sea side
            let src = Plain(&inner, 150.0);
            let layer = Arc::new(
                ErosionLayer::new(Arc::new(WallProduction {
                    grid: TileGrid { cells: 98_304, tile: 64, halo: 8, radius_m: R },
                    wall_i,
                    land_m,
                    sea_m,
                    held: Default::default(),
                }))
                .unwrap(),
            );
            let smooth = plain(&src, true).with_layer(layer.clone(), 0.0).unwrap();
            let raw = plain(&src, true).with_layer(layer, 0.0).unwrap().with_plain_read();
            let (mut wet, mut off) = (0usize, 0usize);
            for jj in [30_000i64, 30_017, 30_033] {
                for k in -48..=48 {
                    for sub in 0..8 {
                        // quarter-cell steps across the wall (a pixel every 25 m), on the layer's cell columns
                        let x = wall_i as f64 + f64::from(k) * 0.5 + f64::from(sub) * 0.0625 - 0.5;
                        if !(0.5..98_303.5).contains(&x) {
                            continue;
                        }
                        let d = face_to_direction(
                            &TangentWarp,
                            Face(1),
                            2.0 * (x + 0.5) / 98_304.0 - 1.0,
                            2.0 * (jj as f64 + 0.37 + 0.5) / 98_304.0 - 1.0,
                        );
                        let p = raw.height(d);
                        if p <= 0.0 {
                            wet += 1;
                            off += usize::from(smooth.height(d).to_bits() != p.to_bits());
                        }
                    }
                }
            }
            eprintln!("GEN-205 cliff coast, land {} m and sea side {} m above the base: {wet} wet pixels by a direct read, {off} with a halo weight over 0", 150.0 + land_m, 150.0 + sea_m);
            assert!(wet > 100, "the wall has water to read ({wet} wet pixels, land {land_m}, wall at {wall_i})");
            assert_eq!(off, 0, "wall at {wall_i}, land {land_m}, sea side {sea_m}: {off} of {wet} wet pixels draw smoothed ground");
            assert!(smooth.error().is_none());
        }
    }
}

/// A lake on face 1 whose water is the cells `i < water_i` and whose bowl (the basin up to the spill, GEN-167) is the cells `i < bowl_i`.
struct BowlLake {
    water_i: i64,
    bowl_i: i64,
}

impl LakeMaskSource for BowlLake {
    fn cells(&self) -> usize {
        LAYER_CELLS
    }
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        Ok((face == Face(1) && (0..LAYER_CELLS as i64).contains(&j) && (0..self.water_i).contains(&i)).then_some(LakeCell {
            face,
            index: 0,
            level_m: 0.0,
        }))
    }
    fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        Ok((face == Face(1) && (0..LAYER_CELLS as i64).contains(&j) && (0..self.bowl_i).contains(&i)).then_some(LakeCell {
            face,
            index: 0,
            level_m: 0.0,
        }))
    }
    fn identity(&self) -> u64 {
        hash_u64s(0xb041, &[self.water_i as u64, self.bowl_i as u64])
    }
}

// spec: GEN-205, GEN-206, TEST-189
#[test]
fn a_floored_rim_beyond_a_wide_bowl_is_drawn_at_or_above_its_lakes_level() {
    // the challenge review's F1 (ADR 0133, 2026-12-04): the water is the cells i < 8, the bowl i < 20, the rim i = 20 at level + 0.376 m (GEN-206's floor), the shelf of the bowl at level + 0.5 m and outside the rim
    // the ground falls 3 m a cell. The smoothed read alone (1 4 1 of the rim and its neighbours) would draw the rim 0.1 m under the level; the halo's wet set holds the bowl and its rim, so it draws the plain read.
    let g = grid();
    let src = GridSource(&g);
    let value: Value = Arc::new(|f, i, _| {
        if f != 1 {
            0.0
        } else if i < 20 {
            0.5
        } else {
            0.376 - 3.0 * (i as f64 - 20.0)
        }
    });
    let layer = Arc::new(ErosionLayer::new(Arc::new(MemoryLayer::of(value, false, 91))).unwrap());
    let bowl = Arc::new(BowlLake { water_i: 8, bowl_i: 20 });
    let field =
        plain(&src, true).with_layer(layer.clone(), NO_SEA_M).unwrap().with_water_halo(Arc::new(WaterHalo::new(Some(bowl)))).unwrap();
    let smooth_alone = plain(&src, true).with_layer(layer.clone(), NO_SEA_M).unwrap();
    let base = |d: Vec3| field.base_elevation(d);
    let mut worst = f64::INFINITY;
    for j in [60usize, 100, 140, 180] {
        let c = cell_dir(1, 20, j);
        let drawn = field.height(c) - base(c);
        worst = worst.min(drawn);
        // the smoothed read without the halo is the fault the review names
        assert!(
            smooth_alone.height(c) - base(c) < 0.0,
            "the unprotected smoothed read draws the rim under the level (it would be {})",
            smooth_alone.height(c) - base(c)
        );
    }
    assert!(worst >= 0.376 - 1e-6, "the rim is drawn at {worst} m over the base, the level is 0 m: the halo's weight at the rim is not 0");
    // the cells outside the rim up to 3 cells away keep the plain read (the zero zone round the rim)
    let out = cell_dir(1, 22, 100);
    assert_eq!(field.halo_weight_at(out), 0.0);
}

// spec: GEN-205, TEST-189
#[test]
fn the_water_halo_refuses_a_lake_mask_on_another_grid_than_the_layers() {
    // the challenge review's F3: a finer mask can hold a line of water that covers no layer cell centre
    struct Fine;
    impl LakeMaskSource for Fine {
        fn cells(&self) -> usize {
            2 * LAYER_CELLS
        }
        fn lake_at(&self, _: Face, _: i64, _: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok(None)
        }
        fn identity(&self) -> u64 {
            0
        }
    }
    let g = grid();
    let src = GridSource(&g);
    let f = plain(&src, true).with_layer(layer(1.0, 3), NO_SEA_M).unwrap();
    let err = f.with_water_halo(Arc::new(WaterHalo::new(Some(Arc::new(Fine))))).err().expect("a mask on another grid is refused");
    assert!(err.contains("512") && err.contains("256"), "{err}");
}

// spec: GEN-205, TEST-189
#[test]
fn a_block_within_7_cells_of_a_face_edge_is_made_in_full_and_the_weight_is_skipped_where_it_cannot_matter() {
    // the certificate needs the whole window inside the face (GEN-205): a highland block at a face edge costs its wet tests, a block in the middle of the face costs none
    let g = grid();
    let src = GridSource(&g);
    let n = 98_304i64;
    let centre_of = |face: u8, i: i64, j: i64| {
        face_to_direction(&TangentWarp, Face(face), 2.0 * (i as f64 + 0.5) / n as f64 - 1.0, 2.0 * (j as f64 + 0.5) / n as f64 - 1.0)
    };
    let field = |halo: Arc<WaterHalo>| plain(&src, true).with_layer(production_layer(6.0), 0.0).unwrap().with_water_halo(halo).unwrap();
    let (mut edge_checked, mut mid_checked) = (0, 0);
    'search: for face in 0..6u8 {
        for k in 0..400i64 {
            let j = 4_000 + k * 233;
            let (edge, mid) = (centre_of(face, 3, j), centre_of(face, n / 2, j));
            let probe = field(Arc::new(WaterHalo::sea_only()));
            if probe.base_elevation(edge) < 600.0 || probe.base_elevation(mid) < 600.0 {
                continue;
            }
            let halo = Arc::new(WaterHalo::sea_only());
            let f = field(halo.clone());
            assert_eq!(f.halo_weight_at(mid), 1.0, "highland weighs 1");
            assert_eq!(halo.wet_reads(), 0, "the middle of the face is certified: no wet test ran");
            mid_checked += 1;
            assert_eq!(f.halo_weight_at(edge), 1.0, "highland at the edge weighs 1 too");
            assert!(halo.wet_reads() >= 40 * 40, "a block within 7 cells of a face edge is made in full ({} wet tests)", halo.wet_reads());
            edge_checked += 1;
            break 'search;
        }
    }
    assert!(edge_checked == 1 && mid_checked == 1, "the bench has a highland place at a face edge and in the middle of a face");
    // where the coast fade is 0 (under the sea) and where the two reads agree bit for bit (a layer of zeros) the weight is not made
    let deep = field(Arc::new(WaterHalo::sea_only()));
    let mut rng = SplitMix64(4711);
    let (mut sea_place, mut flat_place) = (None, None);
    for _ in 0..400_000 {
        let d = random_dir(&mut rng);
        let e = deep.base_elevation(d);
        if sea_place.is_none() && e < -200.0 {
            sea_place = Some(d);
        }
        if flat_place.is_none() && e.abs() < 6.0 {
            flat_place = Some(d);
        }
        if sea_place.is_some() && flat_place.is_some() {
            break;
        }
    }
    let (sea_place, flat_place) = (sea_place.expect("the bench has deep sea"), flat_place.expect("the bench has a shore"));
    let halo = Arc::new(WaterHalo::sea_only());
    let f = field(halo.clone());
    assert!(f.height(sea_place).is_finite());
    assert_eq!(halo.wet_reads(), 0, "under the sea the fade is 0 and no weight is made");
    let halo = Arc::new(WaterHalo::sea_only());
    let zero = plain(&src, true).with_layer(layer(0.0, 3), 0.0).unwrap().with_water_halo(halo.clone()).unwrap();
    assert!(zero.height(flat_place).is_finite());
    assert_eq!(halo.wet_reads(), 0, "a layer whose two reads agree bit for bit makes no weight");
    let _ = zero.halo_weight_at(flat_place);
    assert!(halo.wet_reads() > 0, "the weight itself is made from the wet tests at a shore");
}

// spec: GEN-205, GEN-206, TEST-189
#[test]
fn the_rim_of_a_bowl_across_a_cube_edge_is_wet_so_the_zero_zone_reaches_3_cells_across_it() {
    let n = 98_304i64;
    let g = grid();
    let src = GridSource(&g);
    let centre_of = |face: Face, i: i64, j: i64| {
        face_to_direction(&TangentWarp, face, 2.0 * (i as f64 + 0.5) / n as f64 - 1.0, 2.0 * (j as f64 + 0.5) / n as f64 - 1.0)
    };
    let probe = plain(&src, true);
    // a bowl in the first columns of a face (its edge at s = -1); the cell across the edge, then three steps in along the neighbouring face
    let mut found = None;
    'search: for f in 0..6u8 {
        for k in 0..300i64 {
            let j = 5_000 + k * 311;
            let beyond = face_to_direction(&TangentWarp, Face(f), -1.0 - 1.0 / n as f64, 2.0 * (j as f64 + 0.5) / n as f64 - 1.0);
            let (other, s, t) = planet_core::cube::direction_to_face(&TangentWarp, beyond);
            let cell = |u: f64| (((u + 1.0) * 0.5 * n as f64) as i64).clamp(0, n - 1);
            let (ci, cj) = (cell(s), cell(t));
            let (step_i, step_j) = (i64::from(ci == 0) - i64::from(ci == n - 1), i64::from(cj == 0) - i64::from(cj == n - 1));
            if step_i == 0 && step_j == 0 {
                continue;
            }
            let (ti, tj) = (ci + 3 * step_i, cj + 3 * step_j);
            if (0..n).contains(&ti)
                && (0..n).contains(&tj)
                && (0..6i64).all(|m| probe.base_elevation(centre_of(other, ci + m * step_i, cj + m * step_j)) > 300.0)
                && (0..6i64).all(|m| probe.base_elevation(centre_of(Face(f), m, j)) > 300.0)
            {
                found = Some((f, j, other, ti, tj));
                break 'search;
            }
        }
    }
    let (f, j, other, ti, tj) = found.expect("the bench has highland at a cube edge");
    let lake: Arc<dyn LakeMaskSource + Send + Sync> = Arc::new(SquareLake { cells: 98_304, face: Face(f), i0: 0, j0: j, i1: 5, j1: j + 5 });
    let field =
        plain(&src, true).with_layer(production_layer(6.0), 0.0).unwrap().with_water_halo(Arc::new(WaterHalo::new(Some(lake)))).unwrap();
    let w = field.halo_weight_at(centre_of(other, ti, tj));
    assert_eq!(w, 0.0, "three cells in from the rim cell across the edge the weight is still 0 (it is {w})");
}

/// A lake source that counts the per-cell reads and the window reads the halo makes, and can refuse the window (then the halo reads the cells one by one).
struct CountingLake {
    inner: SquareLake,
    refuse_window: bool,
    cells_read: std::sync::atomic::AtomicU64,
    windows: std::sync::atomic::AtomicU64,
}

impl CountingLake {
    fn new(inner: SquareLake, refuse_window: bool) -> CountingLake {
        CountingLake { inner, refuse_window, cells_read: Default::default(), windows: Default::default() }
    }
}

impl LakeMaskSource for CountingLake {
    fn cells(&self) -> usize {
        self.inner.cells()
    }
    fn identity(&self) -> u64 {
        self.inner.identity()
    }
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        self.cells_read.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.inner.lake_at(face, i, j)
    }
    fn window_flags(&self, face: Face, i0: i64, j0: i64, w: usize, h: usize) -> Result<Vec<u8>, ReadError> {
        self.windows.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if self.refuse_window {
            return Err(ReadError::Source("this source answers cell by cell".into()));
        }
        self.inner.window_flags(face, i0, j0, w, h)
    }
}

// spec: GEN-205, TEST-195
#[test]
fn the_halo_reads_the_lakes_a_window_a_block_and_its_weights_equal_the_cell_by_cell_read() {
    let g = grid();
    let src = GridSource(&g);
    let n = 98_304i64;
    let centre_of = |face: u8, i: i64, j: i64| {
        face_to_direction(&TangentWarp, Face(face), 2.0 * (i as f64 + 0.5) / n as f64 - 1.0, 2.0 * (j as f64 + 0.5) / n as f64 - 1.0)
    };
    // a lake inside a face and one on its edge column; samples in and round each, over the ramp and beyond it
    for (face, i0, j0, i1, j1) in [(1u8, 5_000i64, 5_000i64, 5_009i64, 5_012i64), (1, 0, 7_000, 4, 7_006)] {
        let mk = |refuse: bool| Arc::new(CountingLake::new(SquareLake { cells: n as usize, face: Face(face), i0, j0, i1, j1 }, refuse));
        let (batched, cellwise) = (mk(false), mk(true));
        let field = |lakes: Arc<CountingLake>| {
            plain(&src, true)
                .with_layer(production_layer(6.0), 0.0)
                .unwrap()
                .with_water_halo(Arc::new(WaterHalo::new(Some(lakes))))
                .unwrap()
        };
        let (fb, fc) = (field(batched.clone()), field(cellwise.clone()));
        let mut rng = SplitMix64(9157);
        let mut checked = 0;
        for _ in 0..600 {
            let (i, j) = (i0 - 30 + (rng.next_u64() % 70) as i64, j0 - 30 + (rng.next_u64() % 75) as i64);
            if i < 0 || j < 0 {
                continue;
            }
            let d = centre_of(face, i, j);
            let (wb, wc) = (fb.halo_weight_at(d), fc.halo_weight_at(d));
            assert_eq!(wb.to_bits(), wc.to_bits(), "face {face} cell ({i}, {j}): the window read and the cell by cell read weigh alike");
            checked += 1;
        }
        assert!(checked > 300);
        let (blocks_b, cells_b, cells_c) = (
            batched.windows.load(std::sync::atomic::Ordering::Relaxed),
            batched.cells_read.load(std::sync::atomic::Ordering::Relaxed),
            cellwise.cells_read.load(std::sync::atomic::Ordering::Relaxed),
        );
        assert!(blocks_b >= 1, "the halo asks for windows");
        // inside a face a block's wet tests read the window, not the cells; at a face edge the cells beyond it (the next face's, stepped through the cube mapping) are still read one by one
        let factor = if i0 == 0 { 3 } else { 20 };
        assert!(cells_b * factor < cells_c, "a block's wet tests read the window, not the cells: {cells_b} cell reads against {cells_c} cell by cell (face {face}, lake at {i0})");
    }
}

// spec: GEN-205, TEST-195
#[test]
fn the_default_window_flags_read_the_cells_and_fail_where_a_cell_read_fails() {
    use planet_generators::lake_water::{FLAG_BOWL, FLAG_WATER};
    let n = 98_304usize;
    let lake = SquareLake { cells: n, face: Face(1), i0: 10, j0: 20, i1: 13, j1: 22 };
    // a window over and round the lake: water cells carry both flags (a source with no bowl answers the water for the bowl), every other cell is dry
    let flags = lake.window_flags(Face(1), 8, 18, 8, 7).unwrap();
    for j in 0..7i64 {
        for i in 0..8i64 {
            let (ci, cj) = (8 + i, 18 + j);
            let wet = lake.lake_at(Face(1), ci, cj).unwrap().is_some();
            let want = if wet { FLAG_WATER | FLAG_BOWL } else { 0 };
            assert_eq!(flags[(j * 8 + i) as usize], want, "cell ({ci}, {cj})");
        }
    }
    assert!(flags.iter().any(|f| *f != 0) && flags.contains(&0), "the window holds water and dry cells");
    // another face is dry
    assert!(lake.window_flags(Face(2), 8, 18, 8, 7).unwrap().iter().all(|f| *f == 0));
    // a source whose cell read fails fails the window
    assert!(BrokenLake.window_flags(Face(1), 0, 0, 2, 2).is_err());
}

/// A layer at the production geometry that cuts a deep trench: a change of `-depth` metres with ledges of `ledge` metres between blocks of 6 cells and a little noise (the alpine valleys of the owner's frame-11645: the
/// base stands 500 to 650 m, the stored change is about -400 m, the drawn ground 110 to 170 m over the sea, steep ledges between).
struct TrenchLayer {
    grid: TileGrid,
    depth: f64,
    ledge: f64,
    held: std::sync::Mutex<std::collections::HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl LayerSource for TrenchLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if let Some(t) = self.held.lock().unwrap().get(&(face.0, ti, tj)) {
            return Ok(Some(Arc::clone(t)));
        }
        let t = self.grid.tile;
        let value = |i: usize, j: usize| {
            let h = (hash_u64s(0x7e4c, &[u64::from(face.0), i as u64, j as u64]) >> 11) as f64 / (1u64 << 53) as f64;
            let step = if ((i / 6) + (j / 6)).is_multiple_of(3) { self.ledge } else { 0.0 };
            (-self.depth + step + (2.0 * h - 1.0) * 3.0) as f32
        };
        let core: Vec<f32> = (0..t * t).map(|k| value(ti as usize * t + k % t, tj as usize * t + k / t)).collect();
        let result = Arc::new(TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: zero_stats(),
        });
        let made = Arc::new(LayerTile::new(result, t)?);
        self.held.lock().unwrap().insert((face.0, ti, tj), Arc::clone(&made));
        Ok(Some(made))
    }
    fn global_range(&self) -> (f64, f64) {
        // the layer's own contract: the range holds 0
        (-self.depth - 3.0, 3.0)
    }
    fn id(&self) -> u64 {
        0x7e4c
    }
}

// spec: GEN-205, TEST-196
#[test]
fn ground_high_over_the_sea_in_a_trench_the_layer_cuts_deep_is_not_wet_and_a_centre_under_the_sea_is() {
    let g = grid();
    let src = GridSource(&g);
    let n = 98_304i64;
    let centre_of = |face: u8, i: i64, j: i64| {
        face_to_direction(&TangentWarp, Face(face), 2.0 * (i as f64 + 0.5) / n as f64 - 1.0, 2.0 * (j as f64 + 0.5) / n as f64 - 1.0)
    };
    let trench = || {
        Arc::new(
            ErosionLayer::new(Arc::new(TrenchLayer {
                grid: TileGrid { cells: 98_304, tile: 64, halo: 8, radius_m: R },
                depth: 520.0,
                ledge: 40.0,
                held: Default::default(),
            }))
            .unwrap(),
        )
    };
    let weighted = plain(&src, true).with_layer(trench(), 0.0).unwrap().with_water_halo(Arc::new(WaterHalo::sea_only())).unwrap();
    let direct = plain(&src, true).with_layer(trench(), 0.0).unwrap().with_plain_read();
    // places where the base stands 560 to 640 m: the drawn ground stands 40 to 120 m over the sea, within the margin of the estimate on a steep ledge (up to 133 m), so the estimate alone would call it wet
    let mut rng = SplitMix64(31337);
    let (mut checked, mut ledges) = (0, 0);
    for _ in 0..400_000 {
        let (face, i, j) = (
            (rng.next_u64() % 6) as u8,
            200 + (rng.next_u64() % (n as u64 - 400)) as i64,
            200 + (rng.next_u64() % (n as u64 - 400)) as i64,
        );
        let d = centre_of(face, i, j);
        let e0 = weighted.base_elevation(d);
        if !(560.0..640.0).contains(&e0) {
            continue;
        }
        // the ground 8 cells round the place stands 40 m or more over the sea, read as the field draws it on water (the plain read)
        let mut lowest = f64::INFINITY;
        for (dj, di) in (-8..=8i64).step_by(2).flat_map(|a| (-8..=8i64).step_by(2).map(move |b| (a, b))) {
            lowest = lowest.min(direct.height(centre_of(face, i + di, j + dj)));
        }
        if lowest < 40.0 {
            continue;
        }
        assert_eq!(weighted.halo_weight_at(d), 1.0, "face {face} cell ({i}, {j}): ground at {lowest:.0} m or more over the sea is not wet");
        checked += 1;
        ledges += usize::from((i / 6 + j / 6) % 3 == 0);
        if checked >= 40 {
            break;
        }
    }
    assert!(checked >= 20 && ledges >= 4, "the bench has high ground to cut a trench in ({checked} places, {ledges} on a ledge)");
    // a cell whose centre surface stands at or under the sea is wet: the coast of the plain layer
    let coast_layer = production_layer(6.0);
    let on_coast =
        plain(&src, true).with_layer(coast_layer.clone(), 0.0).unwrap().with_water_halo(Arc::new(WaterHalo::sea_only())).unwrap();
    let coast_direct = plain(&src, true).with_layer(coast_layer, 0.0).unwrap().with_plain_read();
    let mut rng = SplitMix64(4242);
    let mut wet_cells = 0;
    for _ in 0..600_000 {
        let probe = random_dir(&mut rng);
        if on_coast.base_elevation(probe).abs() > 30.0 {
            continue;
        }
        let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, probe);
        let cell = |u: f64| (((u + 1.0) * 0.5 * n as f64) as i64).clamp(0, n - 1);
        let d = centre_of(face.0, cell(s), cell(t));
        if coast_direct.height(d) <= 0.0 {
            assert_eq!(on_coast.halo_weight_at(d), 0.0, "a layer cell whose centre surface is under the sea is wet");
            wet_cells += 1;
            if wet_cells >= 30 {
                break;
            }
        }
    }
    assert!(wet_cells >= 10, "the bench has coast cells under the sea ({wet_cells})");
}

// spec: GEN-205, TEST-196
#[test]
fn a_block_that_reads_its_neighbours_wet_flags_from_the_memo_weighs_as_one_that_tests_its_whole_window() {
    let g = grid();
    let src = GridSource(&g);
    let n = 98_304i64;
    let centre_of = |face: u8, i: i64, j: i64| {
        face_to_direction(&TangentWarp, Face(face), 2.0 * (i as f64 + 0.5) / n as f64 - 1.0, 2.0 * (j as f64 + 0.5) / n as f64 - 1.0)
    };
    // a lake in the middle of a block row, the plain layer's coast, and the lake at a block corner: the weights round them over the ramp and beyond
    let lake = || -> Arc<dyn LakeMaskSource + Send + Sync> {
        Arc::new(SquareLake { cells: n as usize, face: Face(1), i0: 5_000, j0: 5_000, i1: 5_009, j1: 5_012 })
    };
    let field =
        |halo: WaterHalo| plain(&src, true).with_layer(production_layer(6.0), 0.0).unwrap().with_water_halo(Arc::new(halo)).unwrap();
    let (memo, whole) = (field(WaterHalo::new(Some(lake()))), field(WaterHalo::new(Some(lake())).without_core_memo()));
    let mut rng = SplitMix64(2718);
    let mut checked = 0;
    for _ in 0..600 {
        let (i, j) = (4_960 + (rng.next_u64() % 110) as i64, 4_960 + (rng.next_u64() % 110) as i64);
        let d = centre_of(1, i, j);
        let (a, b) = (memo.halo_weight_at(d), whole.halo_weight_at(d));
        assert_eq!(a.to_bits(), b.to_bits(), "cell ({i}, {j}): the memo and the whole window weigh alike");
        checked += 1;
    }
    assert!(checked == 600);
    // the sea's coast: random places where the base stands within 30 m of the sea
    let (memo, whole) = (field(WaterHalo::sea_only()), field(WaterHalo::sea_only().without_core_memo()));
    let mut rng = SplitMix64(99);
    let mut coast = 0;
    for _ in 0..800_000 {
        let probe = random_dir(&mut rng);
        if memo.base_elevation(probe).abs() > 30.0 {
            continue;
        }
        let (a, b) = (memo.halo_weight_at(probe), whole.halo_weight_at(probe));
        assert_eq!(a.to_bits(), b.to_bits(), "the memo and the whole window weigh alike at {probe:?}");
        coast += 1;
        if coast >= 300 {
            break;
        }
    }
    assert!(coast >= 100, "the bench has a coast ({coast} places)");
}

/// The fill of the test below: pits of 3 to 10.5 m on cells at least 2 cells from the square lake of [`SquareLake`] (cells 100..=109 of face 1) and 0 on the lake, its ring and the cell beside it (GEN-213, guard 1).
fn pit_fill(face: u8, i: usize, j: usize) -> f64 {
    let (di, dj) = ((100i64 - i as i64).max(i as i64 - 109).max(0), (100i64 - j as i64).max(j as i64 - 109).max(0));
    let dist = if face == 1 { di.max(dj) } else { 99 };
    if dist >= 2 && (i * 7 + j * 3).is_multiple_of(5) {
        3.0 + (i % 4) as f64 * 2.5
    } else {
        0.0
    }
}

// spec: GEN-205, GEN-203, GEN-213, TEST-202
#[test]
fn with_the_fill_added_back_the_smoothed_read_the_halo_and_the_bounds_read_the_filled_surface_and_the_lake_stays_as_it_was() {
    let core: Value = Arc::new(|f, i, j| synthetic(1.0, 3, f, i, j));
    let c2 = core.clone();
    let summed: Value = Arc::new(move |f, i, j| f64::from(c2(f, i, j) as f32 + fill_m(fill_code(pit_fill(f, i, j))) as f32));
    let filled = Arc::new(ErosionLayer::new(Arc::new(MemoryLayer::with_fill(core.clone(), Arc::new(pit_fill), 80))).unwrap());
    let reference = Arc::new(ErosionLayer::new(Arc::new(MemoryLayer::of(summed, false, 81))).unwrap());
    let unfilled = Arc::new(ErosionLayer::new(Arc::new(MemoryLayer::of(core, false, 82))).unwrap());
    let g = grid();
    let src = GridSource(&g);
    let lake = Arc::new(SquareLake { cells: LAYER_CELLS, face: Face(1), i0: 100, j0: 100, i1: 109, j1: 109 });
    let field = |l: &Arc<ErosionLayer>| {
        plain(&src, true).with_layer(l.clone(), NO_SEA_M).unwrap().with_water_halo(Arc::new(WaterHalo::new(Some(lake.clone())))).unwrap()
    };
    let (with, sum, without) = (field(&filled), field(&reference), field(&unfilled));
    let (mut far, mut shore, mut raised) = (0usize, 0usize, 0usize);
    let mut y = 88.0;
    while y < 122.0 {
        let mut x = 88.0;
        while x < 122.0 {
            let d = at_cell(1, x, y);
            let (ci, cj) = (libm::floor(x + 0.5) as i64, libm::floor(y + 0.5) as i64);
            let r = ((lake.i0 - ci).max(ci - lake.i1)).max((lake.j0 - cj).max(cj - lake.j1)).max(0);
            assert_eq!(with.height(d).to_bits(), sum.height(d).to_bits(), "the field reads the stored change plus the fill ({x}, {y})");
            assert_eq!(
                with.halo_weight_at(d).to_bits(),
                without.halo_weight_at(d).to_bits(),
                "the fill does not move the halo's weight ({x}, {y})"
            );
            if r >= 8 {
                assert_eq!(with.halo_weight_at(d), 1.0, "away from the water the weight is 1 ({x}, {y})");
                far += 1;
                raised += usize::from((with.height(d) - without.height(d)).abs() > 1.0);
            }
            // the 4 x 4 stencil of the plain read (the cells from one before the point's cell to two after) holds only the lake's cells, its ring and the cell beside it: none is filled (GEN-213, guard 1), so the
            // lake bed is as it was without the fill. Nearer the edge the stencil reaches a pit two cells out, which only bends the slope of a bed read between unfilled cells.
            let (fx, fy) = (libm::floor(x), libm::floor(y));
            if fx - 1.0 >= 99.0 && fx + 2.0 <= 110.0 && fy - 1.0 >= 99.0 && fy + 2.0 <= 110.0 {
                assert_eq!(with.height(d).to_bits(), without.height(d).to_bits(), "the lake and its ring are not raised ({x}, {y})");
                shore += 1;
            }
            x += 0.5;
        }
        y += 0.5;
    }
    assert!(far > 100 && shore > 100, "the places were reached ({far} far, {shore} on the lake)");
    assert!(raised > 20, "away from the lake the fill raises the ground by more than a metre at {raised} places");
    assert!(with.error().is_none() && sum.error().is_none());
    // GEN-203: the tight bounds over a cap hold every height of the filled field, and over the pits they lie above the unfilled field's
    let mut rng = SplitMix64(2132);
    let (mut higher, mut caps) = (0usize, 0usize);
    for _ in 0..200 {
        let (cx, cy) = (88.0 + rng.next_f64() * 34.0, 88.0 + rng.next_f64() * 34.0);
        let c = at_cell(1, cx, cy);
        let rad = 0.006 * (0.1 + rng.next_f64() * 2.0);
        let (lo, hi) = with.height_bounds(c, rad);
        let (_, hi_without) = without.height_bounds(c, rad);
        caps += 1;
        higher += usize::from(hi > hi_without + 1.0);
        for q in 0..40 {
            let theta = if q < 20 { rad * rng.next_f64().sqrt() } else { rad };
            let h = with.height(offset(c, theta, rng.next_f64() * std::f64::consts::TAU));
            assert!(h >= lo - 1e-6 && h <= hi + 1e-6, "height {h} outside [{lo}, {hi}] in a cap of {rad} rad at ({cx}, {cy})");
        }
    }
    assert!(caps == 200 && higher > 20, "the bounds took the added-back pits into account ({higher} caps above the unfilled bound)");
}

// spec: GEN-102, LOD-012
#[test]
fn a_cap_reaching_past_max_cap_tiles_returns_none_without_decoding_any_tile() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct CountingSource {
        grid: TileGrid,
        calls: AtomicUsize,
    }
    impl LayerSource for CountingSource {
        fn grid(&self) -> &TileGrid {
            &self.grid
        }
        fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let t = self.grid.tile;
            let result = Arc::new(TileResult {
                id: PassTile { face, ti, tj },
                core: vec![1.0f32; t * t],
                deposited: Vec::new(),
                fill: Vec::new(),
                heights: Vec::new(),
                stats: zero_stats(),
            });
            Ok(Some(Arc::new(LayerTile::new(result, t)?)))
        }
        fn global_range(&self) -> (f64, f64) {
            (-10.0, 10.0)
        }
        fn id(&self) -> u64 {
            0x0c0b
        }
    }
    let src = Arc::new(CountingSource {
        grid: TileGrid { cells: 128 * 32, tile: 32, halo: 2, radius_m: 6_371_000.0 },
        calls: AtomicUsize::new(0),
    });
    let layer = ErosionLayer::new(src.clone()).unwrap();
    // Wide cap reaching far more than MAX_CAP_TILES (36) tiles: returns None with 0 tile decodes.
    assert_eq!(layer.range_over_cap(Face(0).normal(), 0.25).unwrap(), None);
    assert_eq!(src.calls.load(Ordering::SeqCst), 0, "oversized cap must not decode any tile before returning None");
    // Narrow cap reaching <= 4 tiles: decodes only those tiles and returns their range.
    let small = layer.range_over_cap(Face(0).normal(), 0.001).unwrap();
    assert_eq!(small, Some((1.0, 1.0)));
    let calls = src.calls.load(Ordering::SeqCst);
    assert!(calls > 0 && calls <= 4, "small cap decoded {calls} tiles");
}

// spec: GEN-102, LOD-012
#[test]
fn face_tile_bounds_prunes_empty_faces_and_stays_sound_and_monotone() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct SparseSource {
        grid: TileGrid,
        bounded: bool,
        calls: AtomicUsize,
    }
    impl LayerSource for SparseSource {
        fn grid(&self) -> &TileGrid {
            &self.grid
        }
        fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if face != Face(1) || !(10..=11).contains(&ti) || !(10..=11).contains(&tj) {
                return Ok(None);
            }
            let t = self.grid.tile;
            let result = Arc::new(TileResult {
                id: PassTile { face, ti, tj },
                core: vec![25.0f32; t * t],
                deposited: Vec::new(),
                fill: Vec::new(),
                heights: Vec::new(),
                stats: zero_stats(),
            });
            Ok(Some(Arc::new(LayerTile::new(result, t)?)))
        }
        fn global_range(&self) -> (f64, f64) {
            (-100.0, 100.0)
        }
        fn id(&self) -> u64 {
            0x0c0c
        }
        fn face_tile_bounds(&self, face: Face) -> Option<(u32, u32, u32, u32)> {
            if !self.bounded {
                return Some((0, 0, u32::MAX, u32::MAX));
            }
            (face == Face(1)).then_some((10, 10, 11, 11))
        }
    }
    let grid = TileGrid { cells: 64 * 32, tile: 32, halo: 2, radius_m: 6_371_000.0 };
    let bounded_src = Arc::new(SparseSource { grid, bounded: true, calls: AtomicUsize::new(0) });
    let unbounded_src = Arc::new(SparseSource { grid, bounded: false, calls: AtomicUsize::new(0) });
    let bounded = ErosionLayer::new(bounded_src.clone()).unwrap();
    let unbounded = ErosionLayer::new(unbounded_src.clone()).unwrap();
    // On an empty face, bounded returns (0.0, 0.0) with 0 tile calls.
    assert_eq!(bounded.range_over_cap(Face(0).normal(), 0.2).unwrap(), Some((0.0, 0.0)));
    assert_eq!(bounded_src.calls.load(Ordering::SeqCst), 0);
    // Inside the populated box on face 1: matches unbounded bit-for-bit, and wider caps nest monotonically.
    let s = -1.0 + 2.0 * 11.0 / 64.0;
    let c = face_to_direction(&TangentWarp, Face(1), s, s);
    let r_small = bounded.range_over_cap(c, 0.002).unwrap().unwrap();
    let r_unbounded = unbounded.range_over_cap(c, 0.002).unwrap().unwrap();
    assert_eq!(r_small, r_unbounded);
    assert_eq!(r_small, (25.0, 25.0));
    let r_cross = bounded.range_over_cap(c, 0.08).unwrap().unwrap();
    assert!(r_cross.0 <= r_small.0 && r_cross.1 >= r_small.1, "outer {r_cross:?} must contain inner {r_small:?}");
    assert_eq!(r_cross, (0.0, 25.0), "cap crossing outside populated box includes absent-tile 0.0");
}

// spec: GEN-109, GEN-187, GEN-203, TEST-240
#[test]
fn with_recipes_centres_fade_crease_share_and_bounds_hold_beside_unchanged_world_without_recipes() {
    let g = grid();
    let src = GridSource(&g);
    let l = layer(1.0, 3);
    let sea_m = 0.0;
    let without = plain(&src, true).with_layer(l.clone(), sea_m).unwrap();
    let without_plain = plain(&src, true).with_layer(l.clone(), sea_m).unwrap().with_plain_read();
    let table = planet_world_def::toml_io::parse_definition(include_str!("../../world-def/tests/fixtures/relief_r2_noise.toml"))
        .expect("fixture parses")
        .relief(BodyId(0))
        .expect("relief table")
        .clone();
    let with = plain(&src, true).with_layer(l.clone(), sea_m).unwrap().with_relief_table(&table, &[]).unwrap();
    let with_plain = plain(&src, true).with_layer(l.clone(), sea_m).unwrap().with_plain_read().with_relief_table(&table, &[]).unwrap();
    let mut rng = SplitMix64(0x0550_0187);
    let (mut sea_centres, mut land_centres) = (0usize, 0usize);
    for _ in 0..400 {
        let f = (rng.next_u64() % 6) as u8;
        let i = 3 + (rng.next_u64() % (LAYER_CELLS as u64 - 6)) as usize;
        let j = 3 + (rng.next_u64() % (LAYER_CELLS as u64 - 6)) as usize;
        let c = cell_dir(f, i, j);
        let h_wo = without.height(c);
        let h_wo_plain = without_plain.height(c);
        let s = with.relief_sample_at(c);
        let sp = with_plain.relief_sample_at(c);
        assert_eq!(with.height(c).to_bits(), s.h.to_bits());
        assert_eq!(with_plain.height(c).to_bits(), sp.h.to_bits());
        // On plain read, h_pre at every cell centre equals base + faded plain change = without_plain bit for bit.
        assert_eq!(sp.h_pre.to_bits(), h_wo_plain.to_bits(), "plain-read centre ({f},{i},{j}) h_pre");
        // On smooth read, h_pre at every cell centre equals base + faded blended change with the field's own halo weight.
        let e = with.base_elevation(c);
        let (p_ch, s_ch) = l.change_pair(c).unwrap();
        let fade = coast_fade(e, sea_m);
        let w = with.halo_weight_at(c);
        let ch = if fade <= 0.0 || s_ch.to_bits() == p_ch.to_bits() || w <= 0.0 {
            p_ch
        } else if w >= 1.0 {
            s_ch
        } else {
            p_ch + w * (s_ch - p_ch)
        };
        assert_eq!(s.h_pre.to_bits(), (e + fade * ch).to_bits(), "smooth-read centre ({f},{i},{j}) h_pre");
        if s.bl <= sea_m {
            // Under the sea: world with recipes equals world without recipes at every centre bit for bit.
            assert_eq!(sp.h.to_bits(), h_wo_plain.to_bits(), "sea centre ({f},{i},{j}) plain");
            if e <= sea_m {
                assert_eq!(s.h.to_bits(), h_wo.to_bits(), "sea centre ({f},{i},{j}) smooth");
            }
            sea_centres += 1;
        } else {
            // On land: unpinned relief adds F f R over h_pre = B + faded change.
            if s.f > 0.0 && s.s_sea > 0.0 {
                let want_nonet = s.h_pre + (s.s_sea * s.s_lake) * s.f * s.r;
                assert_eq!(s.h_nonet.to_bits(), want_nonet.to_bits(), "land centre ({f},{i},{j}) h_nonet");
            }
            land_centres += 1;
        }
        // Cap bounds hold at the centre for both fields.
        let (lo, hi) = with.height_bounds(c, 1e-4);
        assert!(s.h >= lo && s.h <= hi, "centre ({f},{i},{j}) h {} outside [{lo}, {hi}]", s.h);
    }
    assert!(sea_centres > 20 && land_centres > 50, "sea {sea_centres}, land {land_centres}");
}
