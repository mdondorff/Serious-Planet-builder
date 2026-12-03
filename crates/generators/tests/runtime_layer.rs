//! Tier A, GEN-112 and GEN-102 (m9-bake PR 6): the runtime read of the erosion layer. Off unless `with_layer` is called; on, the field is the relief base plus the layer's change (read C1,
//! faded at the coast), with the crease band of the bake; the bounds hold every height and nest; the keys follow the layer. A synthetic layer on small tiles; no store, no planet bake.

use std::sync::Arc;

use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::hash::{hash_u64s, SplitMix64};
use planet_core::{Face, Vec3};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::erosion::{ErosionField, ErosionGenerator, EROSION_C1_LAYER_IMPLEMENTATION_ID, EROSION_LAYER_IMPLEMENTATION_ID};
use planet_generators::erosion_layer::{
    coast_fade, monotone_read, ErosionLayer, LayerSource, LayerTile, COAST_FADE_M, HARMONIC_SLOPE_PARTIALS, MAX_CAP_TILES,
    READ_SLOPE_FACTOR,
};
use planet_generators::global::{bake, GlobalGrid, GlobalSample, GridSource, LatticeSource, ReadError};
use planet_generators::height::{HeightField, MONOTONE_SLACK_M};
use planet_generators::relief_channels::ReliefChannels;
use planet_generators::relief_lattice::ReliefLattice;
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
        MemoryLayer { grid: layer_grid(), value, absent, range: (lo, hi), id, held: Default::default() }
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
        let result = Arc::new(TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: zero_stats(),
        });
        let tile = Arc::new(LayerTile::new(result, TILE)?);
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
    relief(src, c1).with_layer(layer(scale, 3), 0.0).unwrap()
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
    // The first 3 m above the sea: directions whose bake elevation lies strictly inside the fade, read through the field.
    let mut coast = Vec::new();
    for _ in 0..400_000 {
        let d = random_dir(&mut rng);
        let e = on.base_elevation(d);
        if e > 0.1 && e < 2.9 {
            coast.push((d, e));
            if coast.len() == 5 {
                break;
            }
        }
    }
    assert!(coast.len() >= 3, "directions on the first 3 m above the sea ({})", coast.len());
    for (d, e) in coast {
        let fade = coast_fade(e, 0.0);
        let change = l.change_at(d).unwrap();
        assert!(fade > 0.0 && fade < 1.0 && change.abs() > 1e-3, "a coast point with a share of a change (fade {fade}, change {change})");
        assert_eq!(on.height(d).to_bits(), (band.height(d) + fade * change).to_bits(), "the coast adds the fade's share of the change");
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
        let on = plain(&src, c1).with_layer(l.clone(), 0.0).unwrap();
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
        let on = plain(&src, c1).with_layer(l.clone(), 0.0).unwrap();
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

// ---------------------------------------------------------------------------------------------------------------------
// SPIKE-149 (S-Erosion-6 E1 and E3): the O3 runtime decode. Process-wide levers: nextest runs each test in its own process.

use planet_generators::o3::{
    crease_curvature_weight, crease_pattern, crease_slope_weight, icbi_read, kernel4_read, set_switches_for_tests, warp_direction,
    warp_offset_m, O3, WARP_MAX_M,
};

fn stencil(f: &dyn Fn(f64, f64) -> f64) -> [[f64; 4]; 4] {
    let mut p = [[0.0; 4]; 4];
    for (r, row) in p.iter_mut().enumerate() {
        for (c, v) in row.iter_mut().enumerate() {
            *v = f(c as f64 - 1.0, r as f64 - 1.0);
        }
    }
    p
}

// spec: none (SPIKE-149)
#[test]
fn the_4_cell_kernel_reproduces_a_constant_and_a_plane_smooths_a_spike_and_stays_in_the_range_of_the_cells() {
    let flat = stencil(&|_, _| 7.5);
    let ramp = stencil(&|x, y| 3.0 + 2.0 * x - 5.0 * y);
    let mut rng = SplitMix64(5);
    for _ in 0..200 {
        let (fx, fy) = (rng.next_f64(), rng.next_f64());
        assert!((kernel4_read(flat, fx, fy) - 7.5).abs() < 1e-12);
        let want = 3.0 + 2.0 * fx - 5.0 * fy;
        assert!((kernel4_read(ramp, fx, fy) - want).abs() < 1e-9, "a plane is reproduced: {} against {want}", kernel4_read(ramp, fx, fy));
    }
    // a spike of 36 at the cell (1, 1): its own centre reads 16 of the 36 ((1 4 1) x (1 4 1) / 36), so it is smoothed and not read bit for bit
    let mut spike = [[0.0; 4]; 4];
    spike[1][1] = 36.0;
    assert!((kernel4_read(spike, 0.0, 0.0) - 16.0).abs() < 1e-12, "{}", kernel4_read(spike, 0.0, 0.0));
    let noisy = stencil(&|x, y| libm::sin(17.0 * x + 3.0 * y) * 20.0);
    let (lo, hi) = noisy.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &v| (l.min(v), h.max(v)));
    for _ in 0..300 {
        let v = kernel4_read(noisy, rng.next_f64(), rng.next_f64());
        assert!(v >= lo - 1e-12 && v <= hi + 1e-12);
    }
}

// spec: none (SPIKE-149)
#[test]
fn the_edge_directed_read_is_the_monotone_read_on_the_cell_lines_exact_at_the_centres_reproduces_a_plane_and_turns_along_a_diagonal_edge() {
    let mut rng = SplitMix64(6);
    // exact at the centres, and the monotone cubic's value on the lines (no step beside them): the correction vanishes to second order there
    for _ in 0..200 {
        let jitter: Vec<f64> = (0..16).map(|_| (rng.next_f64() - 0.5) * 8.0).collect();
        let img = stencil(&|x, y| {
            30.0 * libm::sin(2.3 * x + 0.7 * y) + 12.0 * libm::cos(1.9 * y) + jitter[((x + 1.0) + 4.0 * (y + 1.0)) as usize]
        });
        for (fx, fy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            assert_eq!(icbi_read(img, fx, fy).to_bits(), monotone_read(img, fx, fy).to_bits());
        }
        let t = rng.next_f64();
        assert!((icbi_read(img, t, 0.0) - monotone_read(img, t, 0.0)).abs() < 1e-12, "on a cell-centre row");
        assert!((icbi_read(img, 0.0, t) - monotone_read(img, 0.0, t)).abs() < 1e-12, "on a cell-centre column");
        for e in [1e-4, 1e-3] {
            assert!((icbi_read(img, e, t) - icbi_read(img, 0.0, t)).abs() < 40.0 * 20.0 * e, "no step beside the line");
        }
        let (lo, hi) = img.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &v| (l.min(v), h.max(v)));
        let v = icbi_read(img, rng.next_f64(), rng.next_f64());
        assert!(v >= lo && v <= hi, "within the range of the 16 cells");
    }
    // a plane is reproduced
    let ramp = stencil(&|x, y| 3.0 + 2.0 * x - 5.0 * y);
    for _ in 0..100 {
        let (fx, fy) = (rng.next_f64(), rng.next_f64());
        assert!((icbi_read(ramp, fx, fy) - (3.0 + 2.0 * fx - 5.0 * fy)).abs() < 1e-9);
    }
    // a diagonal edge: along the contour x - y = 0.15 through the cell the directed read varies no more than the monotone cubic
    let edge = stencil(&|x, y| 50.0 * libm::tanh(1.6 * (x - y - 0.15)));
    let (mut dir_range, mut mono_range) = ((f64::INFINITY, f64::NEG_INFINITY), (f64::INFINITY, f64::NEG_INFINITY));
    for k in 1..40 {
        let s = k as f64 / 40.0;
        let (fx, fy) = (s, s - 0.15);
        if !(0.0..=1.0).contains(&fy) {
            continue;
        }
        let (d, m) = (icbi_read(edge, fx, fy), monotone_read(edge, fx, fy));
        dir_range = (dir_range.0.min(d), dir_range.1.max(d));
        mono_range = (mono_range.0.min(m), mono_range.1.max(m));
    }
    assert!(
        dir_range.1 - dir_range.0 <= mono_range.1 - mono_range.0 + 1e-12,
        "along the contour the directed read varies {} m, the monotone cubic {} m",
        dir_range.1 - dir_range.0,
        mono_range.1 - mono_range.0
    );
}

// spec: none (SPIKE-149)
#[test]
fn the_warp_is_a_tangent_displacement_below_70_m_continuous_across_cube_edges_and_zero_where_faded() {
    let mut rng = SplitMix64(7);
    let mut seen_max = 0.0f64;
    for _ in 0..500 {
        let d = random_dir(&mut rng);
        let off = warp_offset_m(d, R, 1.0);
        let len = off.length();
        assert!(len < WARP_MAX_M, "the offset {len} m is under the radius");
        assert!(off.dot(d).abs() < 1e-6 * len.max(1.0), "tangent to the sphere");
        seen_max = seen_max.max(len);
        assert_eq!(warp_offset_m(d, R, 1.0), off, "a pure function of the direction");
        let half = warp_offset_m(d, R, 0.5);
        assert!((half.length() - 0.5 * len).abs() < 1e-9, "the fade scales it");
        assert_eq!(warp_direction(d, R, 0.0), d, "no warp where faded");
        assert_eq!(warp_offset_m(d, R, 0.0).length(), 0.0);
        let moved = warp_direction(d, R, 1.0);
        assert!((moved.distance(d) * R - len).abs() < 1e-3 * len.max(1.0), "the lookup moves by the offset");
    }
    assert!(seen_max > 20.0, "the warp is felt: the largest of 500 is {seen_max} m");
    // continuity across every cube edge: two points a hair apart read nearly the same offset
    for face in 0..6u8 {
        for k in 0..64 {
            let (a, b) = (-1.0 + 2.0 * k as f64 / 63.0, 1.0);
            let p = face_to_direction(&TangentWarp, Face(face), a, b);
            let q = face_to_direction(&TangentWarp, Face(face), a, b + 1e-10);
            assert!((warp_offset_m(p, R, 1.0) - warp_offset_m(q, R, 1.0)).length() < 1e-3, "no step across the edge of face {face}");
        }
    }
}

// spec: none (SPIKE-149)
#[test]
fn the_crease_weights_are_zero_on_flat_floors_follow_the_curvature_and_the_pattern_is_bounded_and_continuous() {
    assert_eq!(crease_slope_weight(0.0), 0.0);
    assert_eq!(crease_slope_weight(0.10), 0.0);
    assert_eq!(crease_slope_weight(0.35), 1.0);
    assert!(crease_slope_weight(0.2) > 0.0 && crease_slope_weight(0.2) < 1.0);
    assert!(crease_curvature_weight(-5.0) < crease_curvature_weight(0.0) && crease_curvature_weight(0.0) < crease_curvature_weight(5.0));
    assert!((crease_curvature_weight(-50.0) - 0.25).abs() < 1e-6 && (crease_curvature_weight(50.0) - 1.0).abs() < 1e-6);
    let mut rng = SplitMix64(8);
    let along = Vec3::new(0.0, 0.0, 1.0);
    for _ in 0..300 {
        let d = random_dir(&mut rng);
        let a = d.cross(along).normalized();
        let v = crease_pattern(d, R, a);
        assert!((-1.0..=1.0).contains(&v));
        assert_eq!(crease_pattern(d, R, a).to_bits(), v.to_bits());
        let nearby = offset(d, 1e-9, 0.3);
        assert!((crease_pattern(nearby, R, a) - v).abs() < 1e-3, "continuous in the direction");
    }
}

fn all_levers() -> O3 {
    O3 { icbi: true, warp: true, kernel4: false, nopin: true, crease_m: 5.0, ..O3::default() }
}

// spec: none (SPIKE-149)
#[test]
fn with_every_lever_on_a_batch_is_the_single_reads_the_bounds_hold_every_read_and_the_keys_move_only_when_a_lever_is_on() {
    let g = grid();
    let src = GridSource(&g);
    set_switches_for_tests(Some(O3::default()));
    let off_key = layered(&src, true, 1.0).inputs_hash();
    assert_eq!(O3::default().identity(), 0, "no lever, no identity");
    let base = layered(&src, true, 1.0);
    let mut rng = SplitMix64(21);
    let dirs: Vec<Vec3> = (0..300).map(|_| random_dir(&mut rng)).collect();
    let off_h: Vec<f64> = dirs.iter().map(|d| base.height(*d)).collect();
    set_switches_for_tests(Some(all_levers()));
    let f = layered(&src, true, 1.0);
    assert_ne!(f.inputs_hash(), off_key, "the levers are part of the key");
    let batch = f.heights(&dirs);
    for (d, h) in dirs.iter().zip(&batch) {
        assert_eq!(f.height(*d).to_bits(), h.to_bits(), "a batch reads as single reads");
        assert!(h.is_finite());
    }
    assert!(f.error().is_none());
    // the bounds hold every read of a cap (the warp widens the layer's cap, the creases add their amplitude)
    for n in 0..120 {
        let c = random_dir(&mut rng);
        let r = 2e-5 + rng.next_f64() * 0.02 * (f64::from(n % 3) + 0.3);
        let (lo, hi) = f.height_bounds(c, r);
        for _ in 0..25 {
            let d = offset(c, r * rng.next_f64().sqrt(), rng.next_f64() * std::f64::consts::TAU);
            let h = f.height(d);
            assert!(h >= lo - 1e-6 && h <= hi + 1e-6, "height {h} outside [{lo}, {hi}] in a cap of {r}");
        }
    }
    assert!(batch.iter().zip(&off_h).any(|(a, b)| a != b), "the levers change the heights");
    set_switches_for_tests(None);
}

// spec: none (SPIKE-149)
#[test]
fn with_every_lever_on_a_gathered_batch_over_a_blocked_source_reads_as_single_reads_and_records_no_error() {
    // The review's blocker: the crease lever and the water halo read the base beyond the pin's centres; they must be in the batch's footprint (sparse, dense, edge and two-face batches).
    set_switches_for_tests(Some(all_levers()));
    let g = grid();
    let plain_src = GridSource(&g);
    let src = Blocked(&plain_src);
    let l = layer(1.0, 3);
    let mut rng = SplitMix64(44);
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
    set_switches_for_tests(None);
}

// spec: none (SPIKE-149)
#[test]
fn with_the_pin_off_the_bounds_hold_every_read_of_small_caps() {
    set_switches_for_tests(Some(O3 { nopin: true, ..O3::default() }));
    let g = grid();
    let src = GridSource(&g);
    let f = layered(&src, true, 1.0);
    let mut rng = SplitMix64(45);
    for n in 0..200 {
        let c = random_dir(&mut rng);
        let r = 1e-7 + rng.next_f64() * 1e-4 * (f64::from(n % 4) + 0.2);
        let (lo, hi) = f.height_bounds(c, r);
        for _ in 0..20 {
            let d = offset(c, r * rng.next_f64().sqrt(), rng.next_f64() * std::f64::consts::TAU);
            let h = f.height(d);
            assert!(h >= lo - 1e-6 && h <= hi + 1e-6, "height {h} outside [{lo}, {hi}] in a cap of {r}");
        }
    }
    set_switches_for_tests(None);
}

// spec: none (SPIKE-149, D1 bar 3 on the tight bounds of E4)
#[test]
fn with_every_lever_on_the_bounds_of_small_caps_hold_every_read_and_nest() {
    // the warp radius, the kernel's reach and the crease margin are in the terms of `height_bounds` that the levers widen; the tight layer range is not taken while a read lever is on
    let g = grid();
    let src = GridSource(&g);
    for levers in [
        all_levers(),
        O3 { icbi: true, ..O3::default() },
        O3 { warp: true, ..O3::default() },
        O3 { kernel4: true, nopin: true, ..O3::default() },
        O3 { crease_m: 6.0, ..O3::default() },
    ] {
        set_switches_for_tests(Some(levers));
        let f = layered(&src, true, 1.0);
        let mut rng = SplitMix64(61);
        for n in 0..120 {
            let c = random_dir(&mut rng);
            let r = 1e-7 + rng.next_f64() * 1e-4 * (f64::from(n % 4) + 0.2);
            let (lo, hi) = f.height_bounds(c, r);
            for _ in 0..16 {
                let d = offset(c, r * rng.next_f64().sqrt(), rng.next_f64() * std::f64::consts::TAU);
                let h = f.height(d);
                assert!(h >= lo - 1e-6 && h <= hi + 1e-6, "height {h} outside [{lo}, {hi}] in a cap of {r}");
            }
            let (ir, ic) = (r * 0.4, offset(c, 0.5 * r, rng.next_f64() * std::f64::consts::TAU));
            let (ilo, ihi) = f.height_bounds(ic, ir);
            assert!(ilo >= lo - 1e-6 && ihi <= hi + 1e-6, "inner [{ilo}, {ihi}] not within outer [{lo}, {hi}] (cap {r})");
        }
    }
    set_switches_for_tests(None);
}

/// A lake mask of one disc of wet cells on a face of the synthetic layer's grid.
struct DiscLake {
    face: Face,
    ci: i64,
    cj: i64,
    r: i64,
}

impl planet_generators::lake_water::LakeMaskSource for DiscLake {
    fn cells(&self) -> usize {
        LAYER_CELLS
    }
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<planet_generators::lake_water::LakeCell>, ReadError> {
        let wet = face == self.face && (i - self.ci) * (i - self.ci) + (j - self.cj) * (j - self.cj) <= self.r * self.r;
        Ok(wet.then_some(planet_generators::lake_water::LakeCell { face: self.face, index: 0, level_m: 100.0 }))
    }
}

// spec: none (SPIKE-149)
#[test]
fn the_levers_fade_to_main_across_a_halo_of_four_cells_outside_a_lake_and_are_on_beyond_ten() {
    use planet_generators::o3::{cell_weight, HALO_CELLS};
    // the per-cell weight: 0 in and within 5.5 cells of a wet cell, rising to 1 at 9.5, monotone with the distance
    let wet_at = |x: i64| move |i: i64, j: i64| i <= x && (-100..=100).contains(&j);
    let mut last = 0.0;
    for i in 1..16i64 {
        let w = cell_weight(&mut wet_at(0), i, 0);
        assert!(w >= last - 1e-12, "monotone with the distance: {w} after {last} at {i}");
        if i as f64 <= 3.0 {
            assert_eq!(w, 0.0, "cell {i} is on the shore ring or beside it");
        }
        last = w;
    }
    assert_eq!(cell_weight(&mut wet_at(0), 15, 0), 1.0);
    assert!(cell_weight(&mut wet_at(0), 5, 0) > 0.0 && cell_weight(&mut wet_at(0), 5, 0) < 1.0, "the fade is under way at 5 cells");
    // the field: levers off is main; on, the heights equal main's within the halo of the lake and differ beyond it
    let g = grid();
    let src = GridSource(&g);
    set_switches_for_tests(Some(O3::default()));
    let main = layered(&src, true, 1.0);
    let (face, ci, cj) = (Face(0), 120i64, 130i64);
    let lake: std::sync::Arc<dyn planet_generators::lake_water::LakeMaskSource + Send + Sync> =
        std::sync::Arc::new(DiscLake { face, ci, cj, r: 3 });
    let cell_dir =
        |x: f64, y: f64| face_to_direction(&TangentWarp, face, 2.0 * x / LAYER_CELLS as f64 - 1.0, 2.0 * y / LAYER_CELLS as f64 - 1.0);
    let along: Vec<f64> = (0..60).map(|k| 3.0 + 0.25 * k as f64).collect();
    let main_h: Vec<f64> = along.iter().map(|a| main.height(cell_dir(ci as f64 + 0.5 + a, cj as f64 + 0.5))).collect();
    planet_generators::o3::set_lake_mask(Some(lake));
    set_switches_for_tests(Some(all_levers()));
    let on = layered(&src, true, 1.0);
    let mut inside_differs = 0;
    let mut beyond_differs = 0;
    for (a, mh) in along.iter().zip(&main_h) {
        let h = on.height(cell_dir(ci as f64 + 0.5 + a, cj as f64 + 0.5));
        let dist_cells = a - 3.0;
        if dist_cells <= HALO_CELLS + 0.5 {
            if h.to_bits() != mh.to_bits() {
                inside_differs += 1;
            }
        } else if dist_cells >= 7.0 && h != *mh {
            beyond_differs += 1;
        }
    }
    assert_eq!(
        inside_differs, 0,
        "on the lake and its {HALO_CELLS}-cell shore ring every lever is faded: the height is main's, bit for bit"
    );
    assert!(beyond_differs > 10, "beyond the halo the levers act ({beyond_differs} of the samples differ)");
    planet_generators::o3::set_lake_mask(None);
    set_switches_for_tests(None);
}

// spec: none (SPIKE-149)
#[test]
fn with_every_lever_on_the_bounds_of_nested_caps_nest_and_the_surface_meets_itself_across_every_cube_edge_within_mains_gap_and_a_millimetre(
) {
    let g = grid();
    let src = GridSource(&g);
    // LOD-012: the bounds of a nested cap lie within the outer cap's
    set_switches_for_tests(Some(all_levers()));
    let f = layered(&src, true, 1.0);
    let mut rng = SplitMix64(51);
    for n in 0..150 {
        let c = random_dir(&mut rng);
        let r = 1e-5 + rng.next_f64() * 0.03 * (f64::from(n % 3) + 0.2);
        let (lo, hi) = f.height_bounds(c, r);
        let (ir, ic) = (r * 0.3, offset(c, 0.6 * r, rng.next_f64() * std::f64::consts::TAU));
        let (ilo, ihi) = f.height_bounds(ic, ir);
        assert!(ilo >= lo - 1e-6 && ihi <= hi + 1e-6, "inner [{ilo}, {ihi}] not within outer [{lo}, {hi}] (cap {r})");
    }
    // bar 2, the cube-face edge: a layer with non-zero L across it; pairs 0.13 mm apart across every edge and corner read within main's gap + 1 mm
    let gap = |f: &dyn HeightField| {
        let mut worst = 0.0f64;
        for face in 0..6u8 {
            for k in 0..48 {
                let along = -0.99 + 1.98 * f64::from(k) / 47.0;
                for (s, t) in [(1.0, along), (-1.0, along), (along, 1.0), (along, -1.0), (1.0, 1.0), (-1.0, -1.0)] {
                    let e = face_to_direction(&TangentWarp, Face(face), s, t);
                    let inward = face_to_direction(&TangentWarp, Face(face), 0.0, 0.0);
                    let across = (e - inward * e.dot(inward)).normalized();
                    let tangent = (across - e * across.dot(e)).normalized();
                    let (a, b) = ((e + tangent * 1e-11).normalized(), (e - tangent * 1e-11).normalized());
                    worst = worst.max((f.height(a) - f.height(b)).abs());
                }
            }
        }
        worst
    };
    let on_gap = gap(&f);
    set_switches_for_tests(Some(O3::default()));
    let main_gap = gap(&layered(&src, true, 1.0));
    assert!(on_gap <= main_gap + 1e-3, "across a cube edge the levers step {on_gap} m against main's {main_gap} m");
    set_switches_for_tests(None);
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
                let v = l.change_at(d).unwrap();
                assert!(v >= lo && v <= hi, "layer {k}: read {v} outside [{lo}, {hi}] in a cap of {r} at {c:?}");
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
                // a cap of a thirtieth of a cell: the change varies by the slope times its width, 25 m a cell on the noisy layer, 200 m on the checkerboard
                assert!(hi - lo < if k == 0 { 3.0 } else { 60.0 }, "layer {k}: a cap of {r} rad reads [{lo}, {hi}]: not narrow");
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

// ---------------------------------------------------------------------------------------------------------------------
// SPIKE-149 round 2: the second edge-directed read, the tighter kernel, the warp's wavelength and amplitude, the crease taps and the steering by the smoothed change.

// spec: none (SPIKE-149)
#[test]
fn a_mix_of_the_kernel_and_the_monotone_read_reproduces_a_plane_and_keeps_more_of_a_peak_the_less_kernel_it_has() {
    use planet_generators::o3::kmix_read;
    let mut rng = SplitMix64(71);
    for mix in [1.0, 0.7, 0.5, 0.3, 0.0] {
        for _ in 0..100 {
            let (fx, fy) = (rng.next_f64(), rng.next_f64());
            let flat = [[7.5; 4]; 4];
            assert!((kmix_read(flat, fx, fy, mix) - 7.5).abs() < 1e-12, "mix {mix}: a constant");
            let mut ramp = [[0.0; 4]; 4];
            for (r, row) in ramp.iter_mut().enumerate() {
                for (c, v) in row.iter_mut().enumerate() {
                    *v = 3.0 + 2.0 * (c as f64 - 1.0) - 5.0 * (r as f64 - 1.0);
                }
            }
            let want = 3.0 + 2.0 * fx - 5.0 * fy;
            assert!((kmix_read(ramp, fx, fy, mix) - want).abs() < 1e-9, "mix {mix}: a plane");
        }
    }
    let mut peak = [[0.0; 4]; 4];
    peak[1][1] = 16.0;
    let kept: Vec<f64> = [1.0, 0.7, 0.5, 0.3, 0.0].iter().map(|m| kmix_read(peak, 0.0, 0.0, *m)).collect();
    assert!(kept.windows(2).all(|w| w[1] > w[0]), "a peak is kept more the lower the mix: {kept:?}");
    assert_eq!(kmix_read(peak, 0.0, 0.0, 0.0).to_bits(), 16.0f64.to_bits(), "mix 0 is GEN-188, exact at the centre");
}

fn stencil6(f: &dyn Fn(f64, f64) -> f64, ii: i64, jj: i64) -> [[f64; 6]; 6] {
    let mut p = [[0.0; 6]; 6];
    for (r, row) in p.iter_mut().enumerate() {
        for (c, v) in row.iter_mut().enumerate() {
            *v = f((ii + c as i64 - 2) as f64, (jj + r as i64 - 2) as f64);
        }
    }
    p
}

// spec: none (SPIKE-149)
#[test]
fn the_second_edge_directed_read_is_continuous_across_every_cell_line_stays_in_range_and_reproduces_a_plane() {
    use planet_generators::o3::icbi2_read;
    let mut rng = SplitMix64(72);
    for _ in 0..60 {
        let jitter: Vec<f64> = (0..400).map(|_| (rng.next_f64() - 0.5) * 8.0).collect();
        let f = |x: f64, y: f64| {
            30.0 * libm::sin(0.9 * x + 0.4 * y)
                + 12.0 * libm::cos(0.7 * y)
                + jitter[(((x + 100.0) as i64).rem_euclid(20) + 20 * ((y + 100.0) as i64).rem_euclid(20)) as usize]
        };
        let (ii, jj) = ((rng.next_f64() * 5.0) as i64, (rng.next_f64() * 5.0) as i64);
        // across the line fx = 1 of the cell (ii, jj) and fx = 0 of the cell (ii + 1, jj): the same points
        for _ in 0..8 {
            let t = rng.next_f64();
            let left = icbi2_read(stencil6(&f, ii, jj), 1.0, t);
            let right = icbi2_read(stencil6(&f, ii + 1, jj), 0.0, t);
            assert!((left - right).abs() < 1e-9 * 40.0, "a step of {} across a column line", (left - right).abs());
            let below = icbi2_read(stencil6(&f, ii, jj), t, 1.0);
            let above = icbi2_read(stencil6(&f, ii, jj + 1), t, 0.0);
            assert!((below - above).abs() < 1e-9 * 40.0, "a step of {} across a row line", (below - above).abs());
        }
        // within the range of the 36 cells of the stencil
        let p = stencil6(&f, ii, jj);
        let (lo, hi) = p.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &v| (l.min(v), h.max(v)));
        let v = icbi2_read(p, rng.next_f64(), rng.next_f64());
        assert!(v >= lo && v <= hi, "within the range of the 36 cells");
    }
    // a plane is reproduced
    let ramp = |x: f64, y: f64| 3.0 + 2.0 * x - 5.0 * y;
    for _ in 0..100 {
        let (fx, fy) = (rng.next_f64(), rng.next_f64());
        assert!((icbi2_read(stencil6(&ramp, 4, 4), fx, fy) - (3.0 + 2.0 * (4.0 + fx) - 5.0 * (4.0 + fy))).abs() < 1e-8);
    }
}

// spec: none (SPIKE-149)
#[test]
fn a_warp_of_a_short_wavelength_folds_nothing_and_stays_within_its_amplitude() {
    // the Jacobian of the displacement (metres of offset per metre) in the tangent plane: under 0.5 everywhere sampled means the warped lookup is one to one (no fold)
    const RM: f64 = 6.4e6;
    for (wl, amp) in [(1500.0, 70.0), (400.0, 32.0), (300.0, 26.0), (220.0, 18.0)] {
        set_switches_for_tests(Some(O3 { warp: true, warp_wl_m: wl, warp_amp_m: amp, ..O3::default() }));
        let mut rng = SplitMix64(73);
        let mut worst = 0.0f64;
        for _ in 0..400 {
            let d = random_dir(&mut rng);
            let (t1, t2) = d.tangent_basis();
            let h = 2.0 / RM; // 2 m each way
            let off = |v: Vec3| warp_offset_m((d + v * h).normalized(), RM, 1.0);
            let (dx1, dx2) = ((off(t1) - off(t1 * -1.0)) * (1.0 / 4.0), (off(t2) - off(t2 * -1.0)) * (1.0 / 4.0));
            let m = [[dx1.dot(t1), dx2.dot(t1)], [dx1.dot(t2), dx2.dot(t2)]];
            worst = worst.max(libm::sqrt(m[0][0] * m[0][0] + m[0][1] * m[0][1] + m[1][0] * m[1][0] + m[1][1] * m[1][1]));
            assert!(warp_offset_m(d, RM, 1.0).length() <= amp + 1e-9, "within the amplitude {amp}");
        }
        eprintln!("warp wavelength {wl} m, amplitude {amp} m: the largest Jacobian norm {worst:.3}");
        assert!(worst < 0.5, "wavelength {wl}, amplitude {amp}: the Jacobian norm {worst} folds");
    }
    set_switches_for_tests(None);
}

// spec: none (SPIKE-149)
#[test]
fn the_crease_taps_of_round_two_are_a_continuous_pure_function_in_range() {
    const RM: f64 = 6.4e6;
    set_switches_for_tests(Some(O3 { crease_m: 6.0, tap_m: 30.0, ..O3::default() }));
    let mut rng = SplitMix64(74);
    for _ in 0..200 {
        let d = random_dir(&mut rng);
        let a = offset(d, 1e-9, 0.3);
        let (t1, _) = d.tangent_basis();
        let along = (t1 - d * t1.dot(d)).normalized();
        let v = crease_pattern(d, RM, along);
        assert!((-1.0..=1.0).contains(&v));
        assert_eq!(crease_pattern(d, RM, along).to_bits(), v.to_bits());
        assert!((crease_pattern(a, RM, along) - v).abs() < 1e-3, "continuous in the direction");
    }
    set_switches_for_tests(None);
}

// spec: none (SPIKE-149)
#[test]
fn with_the_round_two_levers_batches_are_single_reads_and_the_bounds_hold_and_nest() {
    let g = grid();
    let plain_src = GridSource(&g);
    let src = Blocked(&plain_src);
    let rows = [
        O3 { icbi2: true, warp: true, warp_wl_m: 300.0, warp_amp_m: 20.0, ..O3::default() },
        O3 { kernel4: true, kmix: 0.5, crease_m: 6.0, tap_m: 30.0, steer_l: true, nopin: false, ..O3::default() },
        O3 { kernel4: true, kmix: 0.5, crease_m: 6.0, tap_m: 30.0, steer_l: true, steer_fast: true, nopin: false, ..O3::default() },
    ];
    let l = layer(1.0, 3);
    for levers in rows {
        set_switches_for_tests(Some(levers));
        let mut rng = SplitMix64(75);
        let sparse: Vec<Vec3> = (0..120).map(|_| random_dir(&mut rng)).collect();
        let dense: Vec<Vec3> = (0..120).map(|k| at_cell(2, 100.0 + (k % 20) as f64 * 0.37, 120.0 + (k / 20) as f64 * 0.41)).collect();
        let on = plain(&src, true).with_layer(l.clone(), 0.0).unwrap();
        for (name, dirs) in [("sparse", &sparse), ("dense", &dense)] {
            let batch = on.heights(dirs);
            for (d, h) in dirs.iter().zip(&batch) {
                assert!(h.is_finite(), "{levers:?} {name}: a NaN height in the batch at {d:?}");
                assert_eq!(on.height(*d).to_bits(), h.to_bits(), "{levers:?} {name}: a batch reads as single reads");
            }
            assert!(on.error().is_none(), "{levers:?} {name}: {:?}", on.error());
        }
        let gs = GridSource(&g);
        let f = layered(&gs, true, 1.0);
        for n in 0..80 {
            let c = random_dir(&mut rng);
            let r = 1e-7 + rng.next_f64() * 1e-4 * (f64::from(n % 4) + 0.2);
            let (lo, hi) = f.height_bounds(c, r);
            for _ in 0..12 {
                let d = offset(c, r * rng.next_f64().sqrt(), rng.next_f64() * std::f64::consts::TAU);
                let h = f.height(d);
                assert!(h >= lo - 1e-6 && h <= hi + 1e-6, "{levers:?}: height {h} outside [{lo}, {hi}] in a cap of {r}");
            }
            let (ir, ic) = (r * 0.4, offset(c, 0.5 * r, rng.next_f64() * std::f64::consts::TAU));
            let (ilo, ihi) = f.height_bounds(ic, ir);
            assert!(ilo >= lo - 1e-6 && ihi <= hi + 1e-6, "{levers:?}: inner [{ilo}, {ihi}] not within outer [{lo}, {hi}]");
        }
    }
    set_switches_for_tests(None);
}

// ---- SPIKE-149 E2: the learned directional read (`PLANET_SPIKE_O3_RAISR`) ----

/// The learned read alone, and with E1's warp, E3p's creases and the pin off.
fn raisr_only() -> O3 {
    O3 { raisr: true, ..O3::default() }
}

fn raisr_with_levers() -> O3 {
    O3 { raisr: true, warp: true, nopin: true, crease_m: 5.0, ..O3::default() }
}

// spec: none (SPIKE-149)
#[test]
fn the_learned_read_is_main_at_every_cell_centre_a_batch_is_the_single_reads_and_the_bounds_hold_every_read_of_nested_caps() {
    let g = grid();
    let src = GridSource(&g);
    set_switches_for_tests(Some(O3::default()));
    let off_key = layered(&src, true, 1.0).inputs_hash();
    let l = layer(1.0, 3);
    // bar 1 and the pin's exactness: at a cell centre away from a cube edge the read is the stored sample, whatever the tables
    set_switches_for_tests(Some(raisr_only()));
    for (face, i, j) in [(0u8, 100usize, 120usize), (3, 64, 200), (5, 30, 30)] {
        let d = cell_dir(face, i, j);
        assert_eq!(l.change_at(d).unwrap().to_bits(), l.change_main(d).unwrap().to_bits(), "face {face} cell ({i}, {j})");
    }
    for levers in [raisr_only(), raisr_with_levers()] {
        set_switches_for_tests(Some(levers));
        let f = layered(&src, true, 1.0);
        assert_ne!(f.inputs_hash(), off_key, "the learned read is part of the field's key");
        let mut rng = SplitMix64(61);
        let dirs: Vec<Vec3> = (0..200).map(|_| random_dir(&mut rng)).collect();
        let batch = f.heights(&dirs);
        for (d, h) in dirs.iter().zip(&batch) {
            assert_eq!(f.height(*d).to_bits(), h.to_bits(), "a batch reads as single reads");
            assert!(h.is_finite());
        }
        // LOD-008 containment over every read of a cap (the cells' range widened by the filters' L1 overshoot) and LOD-012 nesting
        for n in 0..120 {
            let c = random_dir(&mut rng);
            let r = 2e-5 + rng.next_f64() * 0.02 * (f64::from(n % 3) + 0.3);
            let (lo, hi) = f.height_bounds(c, r);
            for _ in 0..25 {
                let d = offset(c, r * rng.next_f64().sqrt(), rng.next_f64() * std::f64::consts::TAU);
                let h = f.height(d);
                assert!(h >= lo - 1e-6 && h <= hi + 1e-6, "height {h} outside [{lo}, {hi}] in a cap of {r}");
            }
            let (ir, ic) = (r * 0.3, offset(c, 0.6 * r, rng.next_f64() * std::f64::consts::TAU));
            let (ilo, ihi) = f.height_bounds(ic, ir);
            assert!(ilo >= lo - 1e-6 && ihi <= hi + 1e-6, "inner [{ilo}, {ihi}] not within outer [{lo}, {hi}] (cap {r})");
        }
        assert!(f.error().is_none());
    }
    set_switches_for_tests(None);
}

// spec: none (SPIKE-149)
#[test]
fn the_learned_read_fades_to_main_on_a_lake_and_its_shore_ring_and_meets_itself_across_every_cube_edge() {
    use planet_generators::o3::HALO_CELLS;
    let g = grid();
    let src = GridSource(&g);
    set_switches_for_tests(Some(O3::default()));
    let main = layered(&src, true, 1.0);
    let (face, ci, cj) = (Face(0), 120i64, 130i64);
    let lake: std::sync::Arc<dyn planet_generators::lake_water::LakeMaskSource + Send + Sync> =
        std::sync::Arc::new(DiscLake { face, ci, cj, r: 3 });
    let cell_at =
        |x: f64, y: f64| face_to_direction(&TangentWarp, face, 2.0 * x / LAYER_CELLS as f64 - 1.0, 2.0 * y / LAYER_CELLS as f64 - 1.0);
    let along: Vec<f64> = (0..60).map(|k| 3.0 + 0.25 * k as f64).collect();
    let main_h: Vec<f64> = along.iter().map(|a| main.height(cell_at(ci as f64 + 0.5 + a, cj as f64 + 0.5))).collect();
    planet_generators::o3::set_lake_mask(Some(lake));
    set_switches_for_tests(Some(raisr_only()));
    let on = layered(&src, true, 1.0);
    let (mut inside_differs, mut beyond_differs) = (0, 0);
    for (a, mh) in along.iter().zip(&main_h) {
        let h = on.height(cell_at(ci as f64 + 0.5 + a, cj as f64 + 0.5));
        let dist_cells = a - 3.0;
        if dist_cells <= HALO_CELLS + 0.5 {
            inside_differs += usize::from(h.to_bits() != mh.to_bits());
        } else if dist_cells >= 7.0 && h != *mh {
            beyond_differs += 1;
        }
    }
    assert_eq!(
        inside_differs, 0,
        "on the lake and its {HALO_CELLS}-cell shore ring the learned read is faded to main's height, bit for bit"
    );
    assert!(beyond_differs > 10, "beyond the halo the learned read acts ({beyond_differs} of the samples differ)");
    planet_generators::o3::set_lake_mask(None);
    // bar 2, the cube-face edge: pairs 0.02 mm apart across every edge and corner read within main's gap + 1 mm
    let gap = |f: &dyn HeightField| {
        let mut worst = 0.0f64;
        for fc in 0..6u8 {
            for k in 0..48 {
                let along = -0.99 + 1.98 * f64::from(k) / 47.0;
                for (s, t) in [(1.0, along), (-1.0, along), (along, 1.0), (along, -1.0), (1.0, 1.0), (-1.0, -1.0)] {
                    let e = face_to_direction(&TangentWarp, Face(fc), s, t);
                    let inward = face_to_direction(&TangentWarp, Face(fc), 0.0, 0.0);
                    let across = (e - inward * e.dot(inward)).normalized();
                    let tangent = (across - e * across.dot(e)).normalized();
                    let (a, b) = ((e + tangent * 1e-11).normalized(), (e - tangent * 1e-11).normalized());
                    worst = worst.max((f.height(a) - f.height(b)).abs());
                }
            }
        }
        worst
    };
    let on_gap = gap(&on);
    set_switches_for_tests(Some(O3::default()));
    let main_gap = gap(&layered(&src, true, 1.0));
    assert!(on_gap <= main_gap + 1e-3, "across a cube edge the learned read steps {on_gap} m against main's {main_gap} m");
    set_switches_for_tests(None);
}

/// A lattice source whose reads fail while `fail` is set.
struct FailingSource<'a> {
    inner: GridSource<'a>,
    fail: std::sync::atomic::AtomicBool,
}

impl LatticeSource for FailingSource<'_> {
    fn res(&self) -> u32 {
        self.inner.res()
    }
    fn at(&self, f: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        if self.fail.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(ReadError::Source("a read that fails (test)".into()));
        }
        self.inner.at(f, i, j)
    }
}

// spec: none (SPIKE-149, numerics review defect 1)
#[test]
fn a_failed_read_leaves_nothing_in_the_water_memo_for_later_reads() {
    let g = grid();
    // a point near the sea: where the halo's weight is not 1
    set_switches_for_tests(Some(O3::default()));
    let plain_src = GridSource(&g);
    let probe = layered(&plain_src, true, 1.0);
    let mut rng = SplitMix64(81);
    let near_sea: Vec<Vec3> = (0..20_000)
        .map(|_| random_dir(&mut rng))
        .filter(|d| {
            let h = probe.height(*d);
            h > 2.0 && h < 40.0
        })
        .take(6)
        .collect();
    assert!(!near_sea.is_empty(), "the synthetic world has a shore");
    set_switches_for_tests(Some(all_levers()));
    let src = FailingSource { inner: GridSource(&g), fail: std::sync::atomic::AtomicBool::new(false) };
    let l = layer(1.0, 3);
    for p in near_sea {
        let on = plain(&src, true).with_layer(l.clone(), 0.0).unwrap();
        // a cold memo, a read that fails: NaN, the error recorded, and nothing kept
        planet_generators::o3::set_lake_mask(None);
        src.fail.store(true, std::sync::atomic::Ordering::SeqCst);
        let broken = on.height(p);
        src.fail.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(broken.is_nan(), "a failed read is NaN, not a height made from a failure");
        assert!(on.error().is_some(), "and the field records the error");
        // the clean read after it, and the clean read on a fresh epoch (a fresh memo), are the same bits
        let after = plain(&src, true).with_layer(l.clone(), 0.0).unwrap().height(p);
        planet_generators::o3::set_lake_mask(None);
        let fresh = plain(&src, true).with_layer(l.clone(), 0.0).unwrap().height(p);
        assert!(after.is_finite());
        assert_eq!(after.to_bits(), fresh.to_bits(), "a read after a failure is the read of a fresh process");
    }
    set_switches_for_tests(None);
}

// spec: none (SPIKE-149, the water halo's block certificate)
#[test]
fn the_water_halos_block_certificate_changes_no_height() {
    let g = grid();
    let gs = GridSource(&g);
    set_switches_for_tests(Some(O3::default()));
    let probe = layered(&gs, true, 1.0);
    let mut rng = SplitMix64(91);
    let mut dirs: Vec<Vec3> = (0..1500).map(|_| random_dir(&mut rng)).collect();
    // points near the sea and around them, where the weight is not 1, and a dense run inside one block
    let near_sea: Vec<Vec3> = (0..30_000).map(|_| random_dir(&mut rng)).filter(|d| probe.height(*d) < 60.0).take(40).collect();
    for d in &near_sea {
        for k in 0..6 {
            dirs.push(offset(*d, 2e-5 * f64::from(k), 0.7 * f64::from(k)));
        }
    }
    dirs.extend((0..200).map(|k| at_cell(2, 100.0 + (k % 20) as f64 * 0.37, 120.0 + (k / 20) as f64 * 0.41)));
    for levers in [all_levers(), O3 { kernel4: true, kmix: 0.5, crease_m: 6.0, tap_m: 30.0, steer_l: true, ..O3::default() }] {
        set_switches_for_tests(Some(levers));
        let f = layered(&gs, true, 1.0);
        planet_generators::o3::set_lake_mask(None); // a new epoch: an empty memo
        planet_generators::o3::set_cert_off_for_tests(Some(true));
        let without: Vec<f64> = dirs.iter().map(|d| f.height(*d)).collect();
        planet_generators::o3::set_lake_mask(None);
        planet_generators::o3::set_cert_off_for_tests(Some(false));
        let with: Vec<f64> = dirs.iter().map(|d| f.height(*d)).collect();
        // a batch (the gathered path, with the memo cold again) too
        planet_generators::o3::set_lake_mask(None);
        let batch = f.heights(&dirs);
        for (k, d) in dirs.iter().enumerate() {
            assert!(without[k].is_finite());
            assert_eq!(with[k].to_bits(), without[k].to_bits(), "{levers:?}: the certificate changes the height at {d:?}");
            assert_eq!(batch[k].to_bits(), without[k].to_bits(), "{levers:?}: a batch with the certificate reads as the search");
        }
    }
    let (yes, no) = (
        planet_generators::o3::stats::CERT_YES.load(std::sync::atomic::Ordering::Relaxed),
        planet_generators::o3::stats::CERT_NO.load(std::sync::atomic::Ordering::Relaxed),
    );
    eprintln!("blocks certified dry {yes}, not {no}");
    // (the synthetic layer has 256 cells over the planet: a block of 32 is 800 km, its bounds never clear the sea; the real bench's cells are 102 m, and `o3_bars` compares the two on its decoded windows)
    assert!(no > 0, "the test reaches the search ({no} blocks not certified, {yes} certified)");
    planet_generators::o3::set_cert_off_for_tests(None);
    set_switches_for_tests(None);
}
