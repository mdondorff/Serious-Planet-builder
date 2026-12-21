//! The erosion layer read at runtime (GEN-112 to GEN-114, GEN-102; m9-bake PR 6): the stored change of pass 2 against the base, as a C1 height term and as a range over a cap.
//!
//! The layer is a grid of tiles, each the change of its core's cells (`TileGrid`, the cell centres being the samples), held by a [`LayerSource`] that decodes a tile once while it stays
//! cached (the cache crate implements it over the store, CON-02). A decoded tile ([`LayerTile`]) carries a min/max pyramid built when it is decoded: blocks of 32 cells, then 2 x 2
//! blocks up to the whole tile. [`ErosionLayer::change_at`] reads a monotone C1 cubic of the cells around the point, one per axis (GEN-188), which stays within the range of the four cells that surround it,
//! and [`ErosionLayer::range_over_cap`] the range of the cells a cap's reads can touch, from the pyramids of the tiles the cap reaches.

use crate::bake::tile::{TileGrid, TileId as PassTile, TileResult};
use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::hash::hash_u64s;
use planet_core::{smoothstep, Face, Vec3};
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_LAYER_INSTANCE: AtomicU64 = AtomicU64::new(1);

type SmoothedStencilKey = (u64, u8, i64, i64);
struct SmoothedStencilCache {
    next: usize,
    entries: [(SmoothedStencilKey, [[f64; 4]; 4]); 8],
}

impl SmoothedStencilCache {
    const fn empty() -> Self {
        Self { next: 0, entries: [((0, 0, i64::MIN, i64::MIN), [[0.0; 4]; 4]); 8] }
    }
    fn get(&self, key: SmoothedStencilKey) -> Option<[[f64; 4]; 4]> {
        for &(k, p) in &self.entries {
            if k == key {
                return Some(p);
            }
        }
        None
    }
    fn insert(&mut self, key: SmoothedStencilKey, p: [[f64; 4]; 4]) {
        self.entries[self.next] = (key, p);
        self.next = (self.next + 1) & 7;
    }
}

thread_local! {
    static SMOOTHED_STENCIL_MEMO: RefCell<SmoothedStencilCache> = const { RefCell::new(SmoothedStencilCache::empty()) };
}

/// Version of the runtime read (the C1 read, the fade and the range): part of the keys of a field that reads a layer.
pub const LAYER_READ_VERSION: u32 = 3;
/// The height above the sea level, in metres, within which the layer's change is faded to 0 (the owner's coast remedy: a coastal plain keeps its sea level).
pub const COAST_FADE_M: f64 = 3.0;
/// Cells a side of a block of the pyramid's finest level.
pub const BLOCK_CELLS: usize = 32;
/// The smallest node, in cells, a range is taken from below the blocks (2 cells).
const MIN_NODE_CELLS: usize = 2;
/// The width, in cells, over which a face's change is cross-faded with the neighbouring face's at a cube edge (the layer holds no halo: at the edge each face reads its own border cell, and the
/// blend makes the two reads meet).
pub const EDGE_BLEND_CELLS: f64 = 2.0;
/// A cap whose angular radius is at most this many cells takes its range from the cells below the blocks; a larger one from the blocks (its rim would be tens of thousands of nodes).
const FINE_CAP_CELLS: f64 = 8.0;
/// The most squares a side of a grid a cap's box may meet for [`ErosionLayer::cap_pieces`] (a square is 1 / this of the box's width at least).
const PIECE_SQUARES: f64 = 8.0;
/// The widest box of cell-centre coordinates, in cells, [`ErosionLayer::tight_range_over_cap`], [`ErosionLayer::cap_stencil`] and [`ErosionLayer::cap_hull`] take a cap for (a tile of level 16 on a bake of 102 m cells: 3.9).
const TIGHT_BOX_CELLS: f64 = 4.0;
/// The grid spacings, in cells, of the tight range: a box of at most [`TIGHT_GRID_POINTS`] spacings a side takes the grid of that spacing.
const TIGHT_SPACINGS: [f64; 4] = [1.0 / 4.0, 1.0 / 8.0, 1.0 / 32.0, 1.0 / 128.0];
/// The widest box, in spacings, a grid takes.
const TIGHT_GRID_POINTS: f64 = 24.0;
/// Face coordinates per radian (`terrain.rs`).
const FACE_LIPSCHITZ: f64 = 2.0;
/// The sum of the absolute partial derivatives of [`harmonic_slope`] `(a, b)` over `a`, `b` of one sign, at most: with `r = a / b` they are `|phi'(r)|` and `|phi(r) - r phi'(r)|` for
/// `phi(r) = 4 r^2 / ((r + 1)(r^2 + 1))`, whose sum peaks at 1.5908 (checked by a sweep in `tests/runtime_layer.rs`); rounded up.
pub const HARMONIC_SLOPE_PARTIALS: f64 = 1.6;
/// The largest slope of [`monotone_read`] per cell along an axis, in units of the largest difference of two touching cells of its stencils: `2 + 2 (4 / 27) 4 HARMONIC_SLOPE_PARTIALS` = 3.9, rounded up.
/// [`kernel_read`]'s is at most 1 (its derivative is a convex combination of the differences of touching cells), so this bounds the blend of the two too (GEN-205).
pub const READ_SLOPE_FACTOR: f64 = 4.0;
/// A cap that reaches more tiles than this takes the layer's global range (a coarse render tile; the pyramids of a hundred tiles are not read for it).
pub const MAX_CAP_TILES: usize = 36;

/// A cell coordinate within this many cells of a cell centre is the centre (GEN-188): a direction made from a cell's indices reads its stored sample bit for bit.
pub const CENTRE_SNAP_CELLS: f64 = 1e-9;

/// `x` moved onto the nearest cell centre (an integer) when it lies within [`CENTRE_SNAP_CELLS`] of it.
fn snap(x: f64) -> f64 {
    let r = libm::round(x);
    if (x - r).abs() <= CENTRE_SNAP_CELLS {
        r
    } else {
        x
    }
}

/// The slope at a sample between the differences `a` (before it) and `b` (after it) (GEN-188): when they have the same sign, their harmonic mean `2ab / (a + b)` times
/// `2ab / (a² + b²)` (1 when `a = b`, so a uniform slope is kept; tending to 0 as either difference does), else 0. It lies between 0 and twice the smaller difference, so the cubic
/// below stays monotone between its two samples. It vanishes to second order where one difference changes sign, so it is C1 there: the cross pass, whose differences move with the
/// position along the row, has no crease. The harmonic mean alone (Fritsch-Butland) kinks where a difference changes sign (a slope jump of up to 20 m per cell on a noisy layer).
fn harmonic_slope(a: f64, b: f64) -> f64 {
    let ab = a * b;
    if ab > 0.0 {
        // `ab > 0` makes `a + b` non-zero and `a² + b² >= 2ab > 0`.
        (2.0 * ab / (a + b)) * (2.0 * ab / (a * a + b * b))
    } else {
        0.0
    }
}

/// The monotone cubic (GEN-188) through `p[1]` (at 0) and `p[2]` (at 1) on unit spacing, evaluated at `t` in `[0, 1]`: the Hermite cubic with the slopes [`harmonic_slope`] at both
/// samples. It never leaves `[min(p1, p2), max(p1, p2)]` (no overshoot, so no clamp), is exactly `p[1]` at 0 and `p[2]` at 1, and joins its neighbouring segment with the same value and
/// slope (C1), so a read made of it has no step and no kink at a cell-centre line.
pub fn monotone_cubic(p: [f64; 4], t: f64) -> f64 {
    let (m1, m2) = (harmonic_slope(p[1] - p[0], p[2] - p[1]), harmonic_slope(p[2] - p[1], p[3] - p[2]));
    let (t2, t3) = (t * t, t * t * t);
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    h00 * p[1] + h10 * m1 + h01 * p[2] + h11 * m2
}

/// The runtime's read of a field on a grid of cell centres (GEN-188): the tensor product of [`monotone_cubic`] over the 4 x 4 stencil `p[row][column]` around the point, the rows first
/// (each at `fx`), then the column of their values (at `fy`). `p[1][1]` is the cell at the floor of the point, `fx` and `fy` the point's offsets from it in `[0, 1]`. The K11 read and G-SURF both call
/// it, so the gate measures the surface the runtime draws (GEN-148, GEN-154).
pub fn monotone_read(p: [[f64; 4]; 4], fx: f64, fy: f64) -> f64 {
    let mut rows = [0.0; 4];
    for (r, row) in rows.iter_mut().zip(p) {
        *r = monotone_cubic(row, fx);
    }
    monotone_cubic(rows, fy)
}

/// The cubic B-spline weights of the four samples around `t` in `[0, 1]` (between the second and the third sample).
fn bspline_weights(t: f64) -> [f64; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [(1.0 - t) * (1.0 - t) * (1.0 - t) / 6.0, (3.0 * t3 - 6.0 * t2 + 4.0) / 6.0, (-3.0 * t3 + 3.0 * t2 + 3.0 * t + 1.0) / 6.0, t3 / 6.0]
}

/// The smoothed read of a field on a grid of cell centres (GEN-205): the tensor product of the cubic B-spline over the 4 x 4 stencil `p[row][column]`, laid out as [`monotone_read`]'s. The
/// kernel is four cells wide and does not interpolate (a centre reads `1 4 1` of its row and of its column), it is C2, its weights are positive and sum to 1, so it lies within the range of the
/// 16 cells, and its slope along an axis is at most the largest difference of two touching cells of the stencil.
pub fn kernel_read(p: [[f64; 4]; 4], fx: f64, fy: f64) -> f64 {
    let (wx, wy) = (bspline_weights(fx), bspline_weights(fy));
    let mut v = 0.0;
    for (row, wr) in p.iter().zip(wy) {
        for (c, wc) in row.iter().zip(wx) {
            v += wr * wc * c;
        }
    }
    v
}

/// The cubic B-spline over the 4 x 4 stencil `p[row][column]` at `(fx, fy)` with its derivatives in cell units: value, `d/dx`, `d/dy`, `d2/dx2`,
/// `d2/dy2`, `d2/dxdy` (GEN-231's driver surface; the value is [`kernel_read`]'s weights, summed in the same order).
pub fn bspline_value_gradient_lap(p: &[[f64; 4]; 4], fx: f64, fy: f64) -> (f64, f64, f64, f64, f64, f64) {
    let w1 = |t: f64| [-0.5 * (1.0 - t) * (1.0 - t), 1.5 * t * t - 2.0 * t, -1.5 * t * t + t + 0.5, 0.5 * t * t];
    let w2 = |t: f64| [1.0 - t, 3.0 * t - 2.0, 1.0 - 3.0 * t, t];
    let (wx, wy, dx, dy, ddx, ddy) = (bspline_weights(fx), bspline_weights(fy), w1(fx), w1(fy), w2(fx), w2(fy));
    let (mut v, mut gx, mut gy, mut lxx, mut lyy, mut lxy) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for r in 0..4 {
        for c in 0..4 {
            lxy += dy[r] * dx[c] * p[r][c];
            v += wy[r] * wx[c] * p[r][c];
            gx += wy[r] * dx[c] * p[r][c];
            gy += dy[r] * wx[c] * p[r][c];
            lxx += wy[r] * ddx[c] * p[r][c];
            lyy += ddy[r] * wx[c] * p[r][c];
        }
    }
    (v, gx, gy, lxx, lyy, lxy)
}

/// Signed interval bounds on a cubic B-spline's first and second derivatives over a grid rectangle (GEN-203, LOD-012).
#[derive(Clone, Copy, Debug)]
pub(crate) struct BsplineDerivBounds {
    pub gx: (f64, f64),
    pub gy: (f64, f64),
    pub lxx: (f64, f64),
    pub lyy: (f64, f64),
    pub lxy: (f64, f64),
}

/// Sound, algebraically monotone signed derivative and second-derivative bounds of the cubic B-spline over `[x_lo, x_hi] x [y_lo, y_hi]`
/// evaluated on the row-major grid `vals` of dimensions `w x h` anchored at integer coordinates `(i0, j0)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn bspline_grid_deriv_bounds(
    vals: &[f64],
    w: usize,
    h: usize,
    i0: i64,
    j0: i64,
    x_lo: f64,
    x_hi: f64,
    y_lo: f64,
    y_hi: f64,
) -> Option<BsplineDerivBounds> {
    if !(x_lo.is_finite() && x_hi.is_finite() && y_lo.is_finite() && y_hi.is_finite()) || x_lo > x_hi || y_lo > y_hi {
        return None;
    }
    let ci_lo = libm::floor(x_lo) as i64;
    let ci_hi = libm::floor(x_hi) as i64;
    let cj_lo = libm::floor(y_lo) as i64;
    let cj_hi = libm::floor(y_hi) as i64;
    if ci_lo - 1 < i0 || ci_hi + 2 >= i0 + w as i64 || cj_lo - 1 < j0 || cj_hi + 2 >= j0 + h as i64 {
        return None;
    }
    let mut out = BsplineDerivBounds {
        gx: (f64::INFINITY, f64::NEG_INFINITY),
        gy: (f64::INFINITY, f64::NEG_INFINITY),
        lxx: (f64::INFINITY, f64::NEG_INFINITY),
        lyy: (f64::INFINITY, f64::NEG_INFINITY),
        lxy: (f64::INFINITY, f64::NEG_INFINITY),
    };
    for cj in cj_lo..=cj_hi {
        let fy0 = (y_lo - cj as f64).clamp(0.0, 1.0);
        let fy1 = (y_hi - cj as f64).clamp(0.0, 1.0);
        if fy0 > fy1 {
            continue;
        }
        let fy_m = 0.5 * (fy0 + fy1);
        let hfy = 0.5 * (fy1 - fy0);
        for ci in ci_lo..=ci_hi {
            let fx0 = (x_lo - ci as f64).clamp(0.0, 1.0);
            let fx1 = (x_hi - ci as f64).clamp(0.0, 1.0);
            if fx0 > fx1 {
                continue;
            }
            let fx_m = 0.5 * (fx0 + fx1);
            let hfx = 0.5 * (fx1 - fx0);
            let mut p = [[0.0f64; 4]; 4];
            for (r, row) in p.iter_mut().enumerate() {
                let yr = (cj - 1 + r as i64 - j0) as usize * w;
                for (c, cell) in row.iter_mut().enumerate() {
                    *cell = vals[yr + (ci - 1 + c as i64 - i0) as usize];
                }
            }
            let (_, gx_m, gy_m, lxx_m, lyy_m, lxy_m) = bspline_value_gradient_lap(&p, fx_m, fy_m);
            let mut d2x = [[0.0f64; 2]; 4];
            let mut d2y = [[0.0f64; 4]; 2];
            let (mut m_xx, mut m_yy, mut m_xy) = (0.0f64, 0.0f64, 0.0f64);
            let (mut m_xxx, mut m_xxy, mut m_yyy, mut m_yyx) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            for r in 0..4 {
                for k in 0..2 {
                    let v = p[r][k + 2] - 2.0 * p[r][k + 1] + p[r][k];
                    d2x[r][k] = v;
                    m_xx = m_xx.max(v.abs());
                }
                m_xxx = m_xxx.max((d2x[r][1] - d2x[r][0]).abs());
            }
            for (k, row) in d2y.iter_mut().enumerate() {
                for (c, cell) in row.iter_mut().enumerate() {
                    let v = p[k + 2][c] - 2.0 * p[k + 1][c] + p[k][c];
                    *cell = v;
                    m_yy = m_yy.max(v.abs());
                }
            }
            for (&a, &b) in d2y[1].iter().zip(&d2y[0]) {
                m_yyy = m_yyy.max((a - b).abs());
            }
            for r in 0..3 {
                for c in 0..3 {
                    m_xy = m_xy.max((p[r + 1][c + 1] - p[r + 1][c] - p[r][c + 1] + p[r][c]).abs());
                }
                for (a, b) in d2x[r + 1].iter().zip(&d2x[r]) {
                    m_xxy = m_xxy.max((a - b).abs());
                }
            }
            for row in &d2y {
                for c in 0..3 {
                    m_yyx = m_yyx.max((row[c + 1] - row[c]).abs());
                }
            }
            let pad = |s: f64| s * (1.0 + 1e-9) + 1e-12;
            let sl_gx = pad(m_xx * hfx + m_xy * hfy);
            let sl_gy = pad(m_xy * hfx + m_yy * hfy);
            let sl_lxx = pad(m_xxx * hfx + m_xxy * hfy);
            let sl_lyy = pad(m_yyx * hfx + m_yyy * hfy);
            let sl_lxy = pad(m_xxy * hfx + m_yyx * hfy);
            out.gx = (out.gx.0.min(gx_m - sl_gx), out.gx.1.max(gx_m + sl_gx));
            out.gy = (out.gy.0.min(gy_m - sl_gy), out.gy.1.max(gy_m + sl_gy));
            out.lxx = (out.lxx.0.min(lxx_m - sl_lxx), out.lxx.1.max(lxx_m + sl_lxx));
            out.lyy = (out.lyy.0.min(lyy_m - sl_lyy), out.lyy.1.max(lyy_m + sl_lyy));
            out.lxy = (out.lxy.0.min(lxy_m - sl_lxy), out.lxy.1.max(lxy_m + sl_lxy));
        }
    }
    if out.gx.0 <= out.gx.1 && out.gx.0.is_finite() && out.gx.1.is_finite() {
        Some(out)
    } else {
        None
    }
}

/// The fade of the change at a point whose bake elevation is `e` over a sea at `sea_level_m`: 0 at the sea level and below, 1 from [`COAST_FADE_M`] above it, a smoothstep between.
pub fn coast_fade(e: f64, sea_level_m: f64) -> f64 {
    smoothstep(0.0, COAST_FADE_M, e - sea_level_m)
}

/// One decoded tile of the layer: its core's change in metres and the pyramid of its ranges.
pub struct LayerTile {
    result: Arc<TileResult>,
    cells: usize,
    block: usize,
    /// The ranges `[min, max]` per level, row-major: level 0 the blocks, each next level `2 x 2` of the level below (the last row and column of an odd side take what is left), up to one node.
    levels: Vec<(usize, Vec<[f32; 2]>)>,
}

impl LayerTile {
    /// The tile of `result` whose core holds `cells x cells` values: an error naming the tile when the core has another length or holds a value that is not finite.
    pub fn new(result: Arc<TileResult>, cells: usize) -> Result<LayerTile, String> {
        let id = result.id;
        let what = |why: String| format!("layer tile {}/{}/{}: {why}", id.face.0, id.ti, id.tj);
        if cells == 0 || result.core.len() != cells * cells {
            return Err(what(format!("a core of {} values is not {cells} x {cells}", result.core.len())));
        }
        if result.core.iter().any(|v| !v.is_finite()) {
            return Err(what("the change holds a value that is not finite".into()));
        }
        let block = BLOCK_CELLS.min(cells);
        let side = cells.div_ceil(block);
        let mut level0 = vec![[f32::INFINITY, f32::NEG_INFINITY]; side * side];
        for j in 0..cells {
            for i in 0..cells {
                let (v, b) = (result.core[j * cells + i], &mut level0[(j / block) * side + i / block]);
                b[0] = b[0].min(v);
                b[1] = b[1].max(v);
            }
        }
        let mut levels = vec![(side, level0)];
        while levels.last().expect("a level").0 > 1 {
            let (s, prev) = levels.last().expect("a level");
            let half = s.div_ceil(2);
            let mut next = vec![[f32::INFINITY, f32::NEG_INFINITY]; half * half];
            for y in 0..*s {
                for x in 0..*s {
                    let (a, b) = (prev[y * s + x], &mut next[(y / 2) * half + x / 2]);
                    b[0] = b[0].min(a[0]);
                    b[1] = b[1].max(a[1]);
                }
            }
            levels.push((half, next));
        }
        Ok(LayerTile { result, cells, block, levels })
    }

    /// The change at cell `(i, j)` of the core, in metres.
    pub fn cell(&self, i: usize, j: usize) -> f32 {
        self.result.core[j * self.cells + i]
    }

    /// The tile's result.
    pub fn result(&self) -> &TileResult {
        &self.result
    }

    /// The number of levels of the pyramid (the last holds one node).
    pub fn levels(&self) -> usize {
        self.levels.len()
    }

    /// The range of node `(x, y)` of `level` (level 0: the blocks of [`LayerTile::block_cells`] cells, each next level 2 x 2 of the one below).
    pub fn node_range(&self, level: usize, x: usize, y: usize) -> [f32; 2] {
        let (side, nodes) = &self.levels[level];
        nodes[y * side + x]
    }

    /// Cells a side of a block of level 0.
    pub fn block_cells(&self) -> usize {
        self.block
    }

    /// The range of the whole tile.
    pub fn range(&self) -> [f32; 2] {
        self.levels.last().expect("a level").1[0]
    }

    /// The range of the cells `[i0, i1) x [j0, j1)` of the core, from the cells themselves.
    fn cells_range(&self, i0: usize, j0: usize, i1: usize, j1: usize) -> [f32; 2] {
        let mut r = [f32::INFINITY, f32::NEG_INFINITY];
        for j in j0..j1.min(self.cells) {
            for i in i0..i1.min(self.cells) {
                let v = self.cell(i, j);
                r[0] = r[0].min(v);
                r[1] = r[1].max(v);
            }
        }
        r
    }
}

/// Where the tiles of a layer come from: a store with a cache of decoded tiles (the cache crate), or a synthetic layer in a test.
pub trait LayerSource: Send + Sync {
    /// The geometry of the layer's tiles.
    fn grid(&self) -> &TileGrid;
    /// The decoded tile `(face, ti, tj)`: `Ok(None)` when the layer holds none (a tile with no land: its change is 0), an error naming the tile when it cannot be read.
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String>;
    /// The range `(lowest, highest)` of the change over the whole planet, which a cap too wide for the pyramids takes.
    fn global_range(&self) -> (f64, f64);
    /// An identity of the layer's content (its key in the store, or a hash of a synthetic layer): the keys of a field that reads it follow it.
    fn id(&self) -> u64;
    /// Optional inclusive tile bounding box `(tx0, ty0, tx1, ty1)` of tiles present on `face`, or `None` when `face`
    /// holds no tile at all (change is identically 0 across the whole face). Default returns the full face range.
    fn face_tile_bounds(&self, _face: Face) -> Option<(u32, u32, u32, u32)> {
        Some((0, 0, u32::MAX, u32::MAX))
    }
}

/// The cell centres a cap's reads of the pinned term's interpolant lie between ([`ErosionLayer::cap_stencil`]).
#[derive(Clone, Debug, PartialEq)]
pub struct CapStencil {
    /// The cell `(face, i, j)` and direction of each centre.
    pub centres: Vec<((u8, u32, u32), Vec3)>,
    /// With a box inside one cell of the interpolant: the weights of the first four centres at each corner of the box.
    pub corners: Option<[[f64; 4]; 4]>,
}

/// A square of a fixed grid over a cap's box (see [`ErosionLayer::cap_pieces`]): the cap that holds it and the pin's interpolant weights at its corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CapPiece {
    pub centre: Vec3,
    pub radius: f64,
    /// The weights of the centres of [`CapStencil::centres`] (at most 9; the rest 0) at each corner of the square.
    pub corners: [[f64; 9]; 4],
}

/// The layer read at directions and over caps.
pub struct ErosionLayer {
    src: Arc<dyn LayerSource>,
    id: u64,
    instance_id: u64,
}

/// A cell centre: its direction, its weight and its cell `(face, i, j)`.
type FaceCentre = (Vec3, f64, (u8, u32, u32));

/// The cell centres around a direction with their weights ([`ErosionLayer::centres_around`], GEN-187).
#[derive(Clone, Debug, PartialEq)]
pub struct CentreStencil {
    /// The direction is a cell centre away from a cube edge: a pinned term is 0 there.
    pub at_centre: bool,
    /// The centres with their weights (the weights sum to 1): four on the own face, and four more of each neighbouring face within [`EDGE_BLEND_CELLS`] of a cube edge.
    pub centres: Vec<(Vec3, f64)>,
    /// The cell `(face, i, j)` of each centre, in the order of `centres`: a key a reader can memoise the centre's term by.
    pub cells: Vec<(u8, u32, u32)>,
}

/// A tile of a stencil, looked up once: its index in the face and the tile (`None`: the layer holds none).
type HeldTile = ((u32, u32), Option<Arc<LayerTile>>);

fn merge(acc: &mut [f64; 2], r: [f32; 2]) {
    acc[0] = acc[0].min(f64::from(r[0]));
    acc[1] = acc[1].max(f64::from(r[1]));
}

impl ErosionLayer {
    /// The layer of `src`: an error naming the problem when its geometry does not tile the face or its range is not finite.
    pub fn new(src: Arc<dyn LayerSource>) -> Result<ErosionLayer, String> {
        let g = src.grid();
        g.check().map_err(|e| format!("the erosion layer's tiles: {e}"))?;
        let (lo, hi) = src.global_range();
        if !(lo.is_finite() && hi.is_finite() && lo <= 0.0 && hi >= 0.0) {
            return Err(format!("the erosion layer's global range [{lo}, {hi}] must be finite and contain 0"));
        }
        let id = hash_u64s(0x6c61_7972, &[src.id(), g.cells as u64, g.tile as u64, g.radius_m.to_bits(), u64::from(LAYER_READ_VERSION)]);
        let instance_id = NEXT_LAYER_INSTANCE.fetch_add(1, Ordering::Relaxed);
        Ok(ErosionLayer { src, id, instance_id })
    }

    /// Cells a face edge of the layer's grid.
    pub fn cells(&self) -> usize {
        self.src.grid().cells
    }

    /// Cells a tile edge of the layer's grid.
    pub fn tile_cells(&self) -> usize {
        self.src.grid().tile
    }

    /// The identity of the layer as a field reads it.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The range of the change over the whole planet.
    pub fn global_range(&self) -> (f64, f64) {
        self.src.global_range()
    }

    /// The cell centres of the layer around the unit direction `d`, each with its weight, and whether `d` is a cell centre itself (GEN-187, ADR 0122): what a term pinned to the stored
    /// samples subtracts. On its own face these are the four centres around the point with their bilinear weights, at the coordinates of [`ErosionLayer::change_at`] (snapped to a centre
    /// within [`CENTRE_SNAP_CELLS`], clamped to the face's cells), so a direction made from a cell's indices is a centre. Within [`EDGE_BLEND_CELLS`] of a cube edge the stencil is
    /// cross-faded with the neighbouring face's, with the weights of `change_at`, so the pinned term meets itself across the edge; there a point is never a centre.
    pub fn centres_around(&self, d: Vec3) -> CentreStencil {
        let n = self.src.grid().cells as f64;
        let (face, s, t) = direction_to_face(&TangentWarp, d);
        let (own, at_centre) = self.face_centres(face, d);
        let (x, y) = ((s + 1.0) * 0.5 * n, (t + 1.0) * 0.5 * n);
        let beyond = 1.0 + 2.0 / n;
        let neighbour = |so: f64, to: f64| direction_to_face(&TangentWarp, face_to_direction(&TangentWarp, face, so, to)).0;
        let weight = |dist: f64| {
            let u = (dist / EDGE_BLEND_CELLS).min(1.0);
            1.0 - u * u * (3.0 - 2.0 * u)
        };
        let mut faces: Vec<([FaceCentre; 4], f64)> = vec![(own, 1.0)];
        let (dx, dy) = (x.min(n - x), y.min(n - y));
        if dx < EDGE_BLEND_CELLS {
            faces.push((self.face_centres(neighbour(if x < n - x { -beyond } else { beyond }, t), d).0, weight(dx)));
        }
        if dy < EDGE_BLEND_CELLS {
            faces.push((self.face_centres(neighbour(s, if y < n - y { -beyond } else { beyond }), d).0, weight(dy)));
        }
        let total: f64 = faces.iter().map(|f| f.1).sum();
        let centres = faces.iter().flat_map(|(c, wf)| c.iter().map(move |(dir, w, _)| (*dir, w * wf / total))).collect();
        let cells = faces.iter().flat_map(|(c, _)| c.iter().map(|(_, _, k)| *k)).collect();
        CentreStencil { at_centre: at_centre && faces.len() == 1, centres, cells }
    }

    /// The four centres of `face` around `d` read on the plane of that face (a direction of a neighbouring face at the plane's continuation, clamped to the face's cells), with their
    /// bilinear weights and cells, and whether `d` is a centre of that face.
    fn face_centres(&self, face: Face, d: Vec3) -> ([FaceCentre; 4], bool) {
        let n = self.src.grid().cells;
        let w = d.dot(face.normal());
        let plane = |u: f64| libm::atan(u) / core::f64::consts::FRAC_PI_4;
        let (s, t) = (plane(d.dot(face.u_axis()) / w), plane(d.dot(face.v_axis()) / w));
        let top = (n - 1) as f64;
        let (x, y) = (snap(((s + 1.0) * 0.5 * n as f64 - 0.5).clamp(0.0, top)), snap(((t + 1.0) * 0.5 * n as f64 - 0.5).clamp(0.0, top)));
        let (i, j) = ((x as usize).min(n - 2), (y as usize).min(n - 2));
        let (fx, fy) = (x - i as f64, y - j as f64);
        let whole = |f: f64| f == 0.0 || f == 1.0;
        let centre = |a: usize, b: usize, w: f64| -> FaceCentre {
            (
                face_to_direction(&TangentWarp, face, 2.0 * (a as f64 + 0.5) / n as f64 - 1.0, 2.0 * (b as f64 + 0.5) / n as f64 - 1.0),
                w,
                (face.0, a as u32, b as u32),
            )
        };
        (
            [
                centre(i, j, (1.0 - fx) * (1.0 - fy)),
                centre(i + 1, j, fx * (1.0 - fy)),
                centre(i, j + 1, (1.0 - fx) * fy),
                centre(i + 1, j + 1, fx * fy),
            ],
            whole(fx) && whole(fy),
        )
    }

    /// The layer's change at the unit direction `d`: the monotone C1 cubic of the cells around the point, first along each row, then across the rows (GEN-188; the cell centres being the
    /// samples, read bit for bit there). It stays within the range of the four cells that surround it without a clamp (a bilinear read leaves a crease along every cell line; Catmull-Rom
    /// overshoots beside a sharp feature, and a clamp to the four cells steps where the four change, at every cell-centre line). A cell of a tile the
    /// layer does not hold is 0; the stencil reads the neighbouring tile's cells and clamps at the edge of the face. Within [`EDGE_BLEND_CELLS`] of a cube edge the face's read is
    /// cross-faded with the neighbouring face's read of the same direction (weights as the bake's `change_at`: the own face 1, a neighbour `1 - smoothstep` of the distance to the edge, the
    /// sum normalised), so the two faces meet at the edge and around a corner.
    pub fn change_at(&self, d: Vec3) -> Result<f64, String> {
        self.change_pair(d).map(|(plain, _)| plain)
    }

    /// The smoothed change at `d` (GEN-205): [`kernel_read`] over the same stencils, cross-faded across a cube edge as [`ErosionLayer::change_at`] is.
    pub fn change_smoothed(&self, d: Vec3) -> Result<f64, String> {
        self.change_pair(d).map(|(_, smooth)| smooth)
    }

    /// The plain read of GEN-188 and the smoothed read of GEN-205 at `d`, from the same stencils (one lookup of the tiles).
    pub fn change_pair(&self, d: Vec3) -> Result<(f64, f64), String> {
        let n = self.src.grid().cells as f64;
        let (face, s, t) = direction_to_face(&TangentWarp, d);
        let own = self.read_face(face, d)?;
        let (x, y) = ((s + 1.0) * 0.5 * n, (t + 1.0) * 0.5 * n);
        let beyond = 1.0 + 2.0 / n;
        let neighbour = |so: f64, to: f64| direction_to_face(&TangentWarp, face_to_direction(&TangentWarp, face, so, to)).0;
        let weight = |dist: f64| {
            let u = (dist / EDGE_BLEND_CELLS).min(1.0);
            1.0 - u * u * (3.0 - 2.0 * u)
        };
        let (mut sum, mut total) = ((own.0, own.1), 1.0);
        let (dx, dy) = (x.min(n - x), y.min(n - y));
        if dx < EDGE_BLEND_CELLS {
            let w = weight(dx);
            let r = self.read_face(neighbour(if x < n - x { -beyond } else { beyond }, t), d)?;
            sum = (sum.0 + w * r.0, sum.1 + w * r.1);
            total += w;
        }
        if dy < EDGE_BLEND_CELLS {
            let w = weight(dy);
            let r = self.read_face(neighbour(s, if y < n - y { -beyond } else { beyond }), d)?;
            sum = (sum.0 + w * r.0, sum.1 + w * r.1);
            total += w;
        }
        Ok((sum.0 / total, sum.1 / total))
    }

    /// The smoothed read `L_s` (GEN-205's cubic B-spline) of `face` at `d`, on the plane of that face with ghost cells across the
    /// face's edges (no outer half-cell clamp, GEN-231), with its analytic tangent gradient in metres per radian and its Laplacian
    /// in metres per radian squared (GEN-231's point drivers; the cube-edge cross-fade is the caller's).
    pub fn smoothed_on_face(&self, face: Face, d: Vec3) -> Result<(f64, Vec3, f64), String> {
        let g = self.src.grid();
        let w = d.dot(face.normal());
        if w <= 0.0 || !w.is_finite() {
            return Err(format!("direction {d:?} is not in front of face {}", face.0));
        }
        let plane = |u: f64| libm::atan(u) / core::f64::consts::FRAC_PI_4;
        let (s, t) = (plane(d.dot(face.u_axis()) / w), plane(d.dot(face.v_axis()) / w));
        let n = g.cells;
        let nf = n as f64;
        let ni = n as i64;
        let (x, y) = ((s + 1.0) * 0.5 * nf - 0.5, (t + 1.0) * 0.5 * nf - 0.5);
        let (ii, jj) = (libm::floor(x) as i64, libm::floor(y) as i64);
        let (fx, fy) = (x - ii as f64, y - jj as f64);
        let key = (self.instance_id, face.0, ii, jj);
        let p = match SMOOTHED_STENCIL_MEMO.with(|m| m.borrow().get(key)) {
            Some(cached) => cached,
            None => {
                type TileEntry = ((u8, u32, u32), Option<Arc<LayerTile>>);
                let mut held: Vec<TileEntry> = Vec::with_capacity(4);
                let mut cell = |a: i64, b: i64| -> Result<f64, String> {
                    let (f, ca, cb) = if (0..ni).contains(&a) && (0..ni).contains(&b) {
                        (face, a as usize, b as usize)
                    } else {
                        let gd =
                            face_to_direction(&TangentWarp, face, 2.0 * (a as f64 + 0.5) / nf - 1.0, 2.0 * (b as f64 + 0.5) / nf - 1.0);
                        let (f2, s2, t2) = direction_to_face(&TangentWarp, gd);
                        let at = |u: f64| (libm::floor((u + 1.0) * 0.5 * nf) as i64).clamp(0, ni - 1) as usize;
                        (f2, at(s2), at(t2))
                    };
                    let tkey = (f.0, (ca / g.tile) as u32, (cb / g.tile) as u32);
                    let pos = match held.iter().position(|(k, _)| *k == tkey) {
                        Some(p) => p,
                        None => {
                            held.push((tkey, self.src.tile(f, tkey.1, tkey.2)?));
                            held.len() - 1
                        }
                    };
                    Ok(held[pos].1.as_ref().map_or(0.0, |tile| f64::from(tile.cell(ca % g.tile, cb % g.tile))))
                };
                let mut filled = [[0.0; 4]; 4];
                for (row, dj) in filled.iter_mut().zip(-1..=2) {
                    *row = [cell(ii - 1, jj + dj)?, cell(ii, jj + dj)?, cell(ii + 1, jj + dj)?, cell(ii + 2, jj + dj)?];
                }
                SMOOTHED_STENCIL_MEMO.with(|m| m.borrow_mut().insert(key, filled));
                filled
            }
        };
        let (v, gx, gy, lxx, lyy, lxy) = bspline_value_gradient_lap(&p, fx, fy);
        // Exact analytic tangent vectors d(dir)/dx and d(dir)/dy for TangentWarp (radians per cell):
        // u = tan(s pi/4) = (d.eu)/w, v = tan(t pi/4) = (d.ev)/w, k = (pi/2)/n, du/dx = k (1 + u^2), dv/dy = k (1 + v^2).
        // Because TangentWarp's face coordinates (s, t) are harmonic on S^2, the Laplace-Beltrami operator has zero Christoffel drift.
        let (eu, ev) = (face.u_axis(), face.v_axis());
        let (du, dv) = (d.dot(eu), d.dot(ev));
        let (u, v_coord) = (du / w, dv / w);
        let k = core::f64::consts::FRAC_PI_2 / nf;
        let a = (eu - d * du) * (w * k * (1.0 + u * u));
        let b = (ev - d * dv) * (w * k * (1.0 + v_coord * v_coord));
        let (aa, ab, bb) = (a.dot(a), a.dot(b), b.dot(b));
        let det = aa * bb - ab * ab;
        let (al, be) = ((gx * bb - gy * ab) / det, (gy * aa - gx * ab) / det);
        Ok((v, a * al + b * be, (bb * lxx - 2.0 * ab * lxy + aa * lyy) / det))
    }

    /// Monotone signed derivative and second-derivative bounds of `L_s` in `(s, t)` face coordinates over `[s0, s1] x [t0, t1]`
    /// (GEN-203, LOD-012). Reads `self.src.tile` directly with no `SMOOTHED_STENCIL_MEMO` dependency.
    pub(crate) fn smoothed_deriv_bounds_on_face(
        &self,
        face: Face,
        s0: f64,
        s1: f64,
        t0: f64,
        t1: f64,
    ) -> Result<Option<BsplineDerivBounds>, String> {
        let g = self.src.grid();
        let n = g.cells;
        let nf = n as f64;
        let ni = n as i64;
        let x_lo = (s0 + 1.0) * 0.5 * nf - 0.5;
        let x_hi = (s1 + 1.0) * 0.5 * nf - 0.5;
        let y_lo = (t0 + 1.0) * 0.5 * nf - 0.5;
        let y_hi = (t1 + 1.0) * 0.5 * nf - 0.5;
        let i0 = libm::floor(x_lo) as i64 - 1;
        let i1 = libm::floor(x_hi) as i64 + 2;
        let j0 = libm::floor(y_lo) as i64 - 1;
        let j1 = libm::floor(y_hi) as i64 + 2;
        if i1 < i0 || j1 < j0 || (i1 - i0) > 7 || (j1 - j0) > 7 {
            return Ok(None);
        }
        type TileEntry = ((u8, u32, u32), Option<Arc<LayerTile>>);
        let mut held: Vec<TileEntry> = Vec::with_capacity(4);
        let mut cell = |a: i64, b: i64| -> Result<f64, String> {
            let (f, ca, cb) = if (0..ni).contains(&a) && (0..ni).contains(&b) {
                (face, a as usize, b as usize)
            } else {
                let gd = face_to_direction(&TangentWarp, face, 2.0 * (a as f64 + 0.5) / nf - 1.0, 2.0 * (b as f64 + 0.5) / nf - 1.0);
                let (f2, s2, t2) = direction_to_face(&TangentWarp, gd);
                let at = |u: f64| (libm::floor((u + 1.0) * 0.5 * nf) as i64).clamp(0, ni - 1) as usize;
                (f2, at(s2), at(t2))
            };
            let key = (f.0, (ca / g.tile) as u32, (cb / g.tile) as u32);
            let pos = match held.iter().position(|(k, _)| *k == key) {
                Some(p) => p,
                None => {
                    held.push((key, self.src.tile(f, key.1, key.2)?));
                    held.len() - 1
                }
            };
            Ok(held[pos].1.as_ref().map_or(0.0, |tile| f64::from(tile.cell(ca % g.tile, cb % g.tile))))
        };
        let w = (i1 - i0 + 1) as usize;
        let h = (j1 - j0 + 1) as usize;
        let mut vals = Vec::with_capacity(w * h);
        for b in j0..=j1 {
            for a in i0..=i1 {
                vals.push(cell(a, b)?);
            }
        }
        let Some(mut d) = bspline_grid_deriv_bounds(&vals, w, h, i0, j0, x_lo, x_hi, y_lo, y_hi) else {
            return Ok(None);
        };
        let sc = 0.5 * nf;
        let sc2 = sc * sc;
        d.gx = (d.gx.0 * sc, d.gx.1 * sc);
        d.gy = (d.gy.0 * sc, d.gy.1 * sc);
        d.lxx = (d.lxx.0 * sc2, d.lxx.1 * sc2);
        d.lyy = (d.lyy.0 * sc2, d.lyy.1 * sc2);
        d.lxy = (d.lxy.0 * sc2, d.lxy.1 * sc2);
        Ok(Some(d))
    }

    /// The change of one face read at a direction on the plane of that face (a direction of a neighbouring face reads at the plane's continuation, clamped to the face's cells).
    fn read_face(&self, face: Face, d: Vec3) -> Result<(f64, f64), String> {
        let g = self.src.grid();
        let w = d.dot(face.normal());
        if w <= 0.0 || !w.is_finite() {
            return Err(format!("direction {d:?} is not in front of face {}", face.0));
        }
        let plane = |u: f64| libm::atan(u) / core::f64::consts::FRAC_PI_4;
        let (s, t) = (plane(d.dot(face.u_axis()) / w), plane(d.dot(face.v_axis()) / w));
        let n = g.cells;
        let top = (n - 1) as f64;
        let (x, y) = (snap(((s + 1.0) * 0.5 * n as f64 - 0.5).clamp(0.0, top)), snap(((t + 1.0) * 0.5 * n as f64 - 0.5).clamp(0.0, top)));
        let (i, j) = ((x as usize).min(n - 2), (y as usize).min(n - 2));
        let (fx, fy) = (x - i as f64, y - j as f64);
        // The tiles of the 4 x 4 stencil, each looked up once.
        let mut held: Vec<HeldTile> = Vec::with_capacity(4);
        let mut cell = |a: i64, b: i64| -> Result<f64, String> {
            let (a, b) = (a.clamp(0, n as i64 - 1) as usize, b.clamp(0, n as i64 - 1) as usize);
            let key = ((a / g.tile) as u32, (b / g.tile) as u32);
            let pos = match held.iter().position(|(k, _)| *k == key) {
                Some(p) => p,
                None => {
                    held.push((key, self.src.tile(face, key.0, key.1)?));
                    held.len() - 1
                }
            };
            Ok(held[pos].1.as_ref().map_or(0.0, |tile| f64::from(tile.cell(a % g.tile, b % g.tile))))
        };
        let (ii, jj) = (i as i64, j as i64);
        let mut p = [[0.0; 4]; 4];
        for (row, dj) in p.iter_mut().zip(-1..=2) {
            *row = [cell(ii - 1, jj + dj)?, cell(ii, jj + dj)?, cell(ii + 1, jj + dj)?, cell(ii + 2, jj + dj)?];
        }
        Ok((monotone_read(p, fx, fy), kernel_read(p, fx, fy)))
    }

    /// The range `(lowest, highest)` that holds the change at every direction within `angular_radius` of `centre` (GEN-102): the union of the ranges of the pyramid nodes (and of the
    /// cells below the blocks) that the cap, widened by two cells, reaches, on every face it touches. `None` when the cap reaches more than [`MAX_CAP_TILES`] tiles: the caller takes the
    /// global range. The nodes taken only grow with the radius, so the ranges of nested caps nest (LOD-012).
    pub fn range_over_cap(&self, centre: Vec3, angular_radius: f64) -> Result<Option<(f64, f64)>, String> {
        let g = self.src.grid();
        let cell_angle = core::f64::consts::FRAC_PI_2 / g.cells as f64;
        // Two cells for the stencil, and the blend's width for a point near a cube edge that also reads the neighbouring face's border cells.
        let margin = (EDGE_BLEND_CELLS + 2.0) * cell_angle;
        let fine = angular_radius <= FINE_CAP_CELLS * cell_angle;
        let radius = angular_radius * (1.0 + 1e-9) + 1e-12 + margin;
        let mut tiles: Vec<(Face, u32, u32)> = Vec::with_capacity(MAX_CAP_TILES);
        let per_edge = g.tiles_per_edge();
        let mut had_empty = false;
        for f in 0..6u8 {
            let face = Face(f);
            if !self.face_reached(face, centre, radius) {
                continue;
            }
            let Some((bx0, by0, bx1, by1)) = self.src.face_tile_bounds(face) else {
                had_empty = true;
                continue;
            };
            let (x0, y0) = ((bx0 as usize).min(per_edge), (by0 as usize).min(per_edge));
            let (x1, y1) = ((bx1 as usize).saturating_add(1).min(per_edge), (by1 as usize).saturating_add(1).min(per_edge));
            if x0 >= x1 || y0 >= y1 {
                had_empty = true;
                continue;
            }
            if x0 > 0 || y0 > 0 || x1 < per_edge || y1 < per_edge {
                // Monotone containment test: whenever the cap may touch any tile outside the populated box,
                // include 0.0 (the absent-tile value) in the union without scanning empty tiles.
                let w = centre.dot(face.normal());
                let rw = FACE_LIPSCHITZ * radius;
                let inside = if w > 0.0 && rw <= 0.1 {
                    let s = libm::atan(centre.dot(face.u_axis()) / w) / core::f64::consts::FRAC_PI_4;
                    let t = libm::atan(centre.dot(face.v_axis()) / w) / core::f64::consts::FRAC_PI_4;
                    let to_face = |a: usize| -1.0 + 2.0 * a as f64 / per_edge as f64;
                    s - rw >= to_face(x0) && s + rw <= to_face(x1) && t - rw >= to_face(y0) && t + rw <= to_face(y1)
                } else {
                    false
                };
                if !inside {
                    had_empty = true;
                }
            }
            if !self.collect_tiles(face, (x0, y0, x1, y1), centre, radius, &mut tiles) {
                return Ok(None);
            }
        }
        let mut acc = if had_empty { [0.0, 0.0] } else { [f64::INFINITY, f64::NEG_INFINITY] };
        for (face, ti, tj) in tiles {
            match self.src.tile(face, ti, tj)? {
                None => {
                    acc[0] = acc[0].min(0.0);
                    acc[1] = acc[1].max(0.0);
                }
                Some(tile) => {
                    let top = tile.levels.len() - 1;
                    self.descend_tile(face, (ti as usize, tj as usize), &tile, top, (0, 0), centre, (radius, fine), &mut acc);
                }
            }
        }
        if acc[0] > acc[1] {
            return Ok(Some((0.0, 0.0)));
        }
        Ok(Some((acc[0], acc[1])))
    }

    /// The box of cell-centre coordinates `(face, x_lo, x_hi, y_lo, y_hi)` that holds every read of a cap (`x` and `y` count cells from the first cell centre of `face`: the cell
    /// `i` is at `x = i`), for a cap well inside one face (no cross-fade at a cube edge, no clamp at the face's border, at most [`TIGHT_BOX_CELLS`] cells a side). A face
    /// coordinate changes by at most `FACE_LIPSCHITZ` per radian (`terrain.rs`: the gradient of `(4 / pi) atan(x / z)` has magnitude `(4 / pi) / sqrt(1 - y^2)`, at most 1.8 in the face), so
    /// the box of a cap holds the box of a cap inside it.
    fn interior_box(&self, centre: Vec3, angular_radius: f64) -> Option<(Face, f64, f64, f64, f64)> {
        let n = self.src.grid().cells as f64;
        if !(angular_radius.is_finite() && angular_radius >= 0.0)
            || n < 8.0
            || !(centre.x.is_finite() && centre.y.is_finite() && centre.z.is_finite())
            || centre.length() == 0.0
        {
            return None;
        }
        let (face, s, t) = direction_to_face(&TangentWarp, centre);
        // One rate for every cap, so that the box of a cap holds the box of a cap inside it (LOD-012): `FACE_LIPSCHITZ` face coordinates a radian, `n / 2` cells a face coordinate.
        let rho = 0.5 * self.box_width(angular_radius);
        let (rho_x, rho_y) = (rho, rho);
        if self.box_width(angular_radius) > TIGHT_BOX_CELLS {
            return None;
        }
        let (xc, yc) = ((s + 1.0) * 0.5 * n - 0.5, (t + 1.0) * 0.5 * n - 0.5);
        let (x_lo, x_hi, y_lo, y_hi) = (xc - rho_x, xc + rho_x, yc - rho_y, yc + rho_y);
        // `x + 0.5` is the distance from the face's edge: past the cross-fade and the stencil's cells (one below, two above) inside the face.
        let edge = EDGE_BLEND_CELLS + 1.5;
        if x_lo + 0.5 < edge || y_lo + 0.5 < edge || x_hi + 0.5 > n - edge || y_hi + 0.5 > n - edge {
            return None;
        }
        Some((face, x_lo, x_hi, y_lo, y_hi))
    }

    /// The width of the box of a cap, in cells, from the cap alone (a difference of the box's computed edges would round with the centre's coordinates, and the grids a box is narrow enough for
    /// must follow the cap's size exactly, LOD-012).
    fn box_width(&self, angular_radius: f64) -> f64 {
        let n = self.src.grid().cells as f64;
        let r = angular_radius * (1.0 + 1e-9) + 1e-12;
        2.0 * (0.5 * n * FACE_LIPSCHITZ * r * (1.0 + 1e-9) + 1e-9)
    }

    /// The change of the cells `[i0, i1] x [j0, j1]` of `face` (row-major, `j` the row), a cell of a tile the layer does not hold being 0.
    fn cell_window(&self, face: Face, (i0, j0, i1, j1): (i64, i64, i64, i64)) -> Result<Vec<f64>, String> {
        let g = self.src.grid();
        let mut held: Vec<HeldTile> = Vec::with_capacity(4);
        let mut out = Vec::with_capacity(((i1 - i0 + 1) * (j1 - j0 + 1)) as usize);
        for j in j0..=j1 {
            for i in i0..=i1 {
                let (a, b) = (i as usize, j as usize);
                let key = ((a / g.tile) as u32, (b / g.tile) as u32);
                let pos = match held.iter().position(|(k, _)| *k == key) {
                    Some(p) => p,
                    None => {
                        held.push((key, self.src.tile(face, key.0, key.1)?));
                        held.len() - 1
                    }
                };
                out.push(held[pos].1.as_ref().map_or(0.0, |tile| f64::from(tile.cell(a % g.tile, b % g.tile))));
            }
        }
        Ok(out)
    }

    /// The range that holds the change at every direction within `angular_radius` of `centre`, tighter than [`ErosionLayer::range_over_cap`] for a cap that lies well inside a face and
    /// spans few cells (`None` otherwise: the caller takes `range_over_cap`). Two bounds, the narrower of them:
    /// - the range of the cells the cap's reads lie between (the plain read stays within the four cells that surround its point, the smoothed one within its 4 x 4 window), no cells beyond them;
    /// - the read taken at a grid over the cap's box, plus and minus the read's slope times the grid's half spacing. Along an axis the read is a monotone cubic of the rows' monotone
    ///   cubics ([`monotone_read`]). A segment's cubic has the slopes `m1`, `m2` of [`harmonic_slope`], each between 0 and `2 d` for the segment's difference `d` and of its sign, so its
    ///   derivative, affine in `(m1, m2)`, is at most `2 |d|` (its corners: `6 t (1 - t) d`, `2 (1 - t) d`, `2 t d`, `(6 t^2 - 6 t + 2) d`). The slope across the rows is then at most `2 D`, `D`
    ///   the largest difference between two cells that touch (also at a corner). Along the rows the rows' own slopes are at most `2 D`, a slope's change at most `4 D` of the two it
    ///   takes the difference of, the slope function's partial derivatives sum to at most [`HARMONIC_SLOPE_PARTIALS`], and the Hermite weights of a slope are at most `4 / 27`: in all
    ///   `2 D + 2 (4 / 27) 4 D HARMONIC_SLOPE_PARTIALS`, at most [`READ_SLOPE_FACTOR`] `D` (the face's edge blend is not in the box). The smoothed read of GEN-205 has a slope of at most `D`, and the
    ///   field's change lies between the two reads, so the grid's extremes of both, widened the same way, hold the blend.
    pub fn tight_range_over_cap(&self, centre: Vec3, angular_radius: f64) -> Result<Option<(f64, f64)>, String> {
        let Some((face, x_lo, x_hi, y_lo, y_hi)) = self.interior_box(centre, angular_radius) else {
            return Ok(None);
        };
        let (ia, ib, ja, jb) = (libm::floor(x_lo) as i64, libm::floor(x_hi) as i64, libm::floor(y_lo) as i64, libm::floor(y_hi) as i64);
        // The stencil of a point reaches one cell below its cell and two above, and a grid point just outside the box can lie one cell beyond it.
        let width = self.box_width(angular_radius);
        let (w0i, w0j, w1i, w1j) = (ia - 2, ja - 2, ib + 3, jb + 3);
        let ww = (w1i - w0i + 1) as usize;
        let vals = self.cell_window(face, (w0i, w0j, w1i, w1j))?;
        let at = |i: i64, j: i64| vals[(j - w0j) as usize * ww + (i - w0i) as usize];
        // The cells the reads lie between: the plain read stays within the four cells around its point, the smoothed one (GEN-205) within the 4 x 4 cells of its window (one cell below the
        // point's and two above), and the field's blend of the two within the union of both.
        let (mut hull_lo, mut hull_hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for j in ja - 1..=jb + 2 {
            for i in ia - 1..=ib + 2 {
                hull_lo = hull_lo.min(at(i, j));
                hull_hi = hull_hi.max(at(i, j));
            }
        }
        // The largest difference between two cells that touch, over every cell of the stencils.
        let mut d = 0.0f64;
        for j in w0j..=w1j {
            for i in w0i..=w1i {
                let v = at(i, j);
                if i < w1i {
                    d = d.max((at(i + 1, j) - v).abs());
                }
                if j < w1j {
                    d = d.max((at(i, j + 1) - v).abs());
                    if i < w1i {
                        d = d.max((at(i + 1, j + 1) - v).abs());
                    }
                    if i > w0i {
                        d = d.max((at(i - 1, j + 1) - v).abs());
                    }
                }
            }
        }
        let scale = vals.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let pad = 1e-9 + 1e-9 * scale;
        // Each grid whose spacing the box is narrow enough for, and the cells' own range: every one is sound and nests with the cap (LOD-012), so their intersection does. The grids are the
        // multiples of the spacing (the cells' lattice refined), not grids of the cap: the points of a cap are among those of a cap that holds it.
        let (mut lo, mut hi) = (hull_lo - pad, hull_hi + pad);
        for h in TIGHT_SPACINGS {
            if width > TIGHT_GRID_POINTS * h {
                continue;
            }
            let (kx0, kx1, ky0, ky1) =
                (libm::floor(x_lo / h) as i64, libm::ceil(x_hi / h) as i64, libm::floor(y_lo / h) as i64, libm::ceil(y_hi / h) as i64);
            let (mut g_lo, mut g_hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for ky in ky0..=ky1 {
                let y = ky as f64 * h;
                let j = libm::floor(y) as i64;
                for kx in kx0..=kx1 {
                    let x = kx as f64 * h;
                    let i = libm::floor(x) as i64;
                    let mut p = [[0.0; 4]; 4];
                    for (dj, row) in p.iter_mut().enumerate() {
                        for (di, v) in row.iter_mut().enumerate() {
                            *v = at(i - 1 + di as i64, j - 1 + dj as i64);
                        }
                    }
                    // the field's change is the plain read and the smoothed one blended by a weight in [0, 1] (GEN-205): at every point it lies between the two, and the slope of both is at most the
                    // factor, so the grid's extremes of the two, widened by the slack, bound it
                    let f = monotone_read(p, x - i as f64, y - j as f64);
                    let k = kernel_read(p, x - i as f64, y - j as f64);
                    g_lo = g_lo.min(f).min(k);
                    g_hi = g_hi.max(f).max(k);
                }
            }
            // Every point of the box has a grid point within half a spacing along each axis.
            let slack = READ_SLOPE_FACTOR * d * h * (1.0 + 1e-9);
            lo = lo.max(g_lo - slack - pad);
            hi = hi.min(g_hi + slack + pad);
        }
        Ok(Some((lo, hi)))
    }

    /// The cell centres a cap's reads of the stencil's bilinear interpolant lie between (GEN-187, the pinned term's `I`), for a cap well inside a face spanning few cells; `None` otherwise.
    /// `corners` is the weights of the four centres `(i, j)`, `(i + 1, j)`, `(i, j + 1)`, `(i + 1, j + 1)` at each corner of the cap's box when the box lies in one cell of the interpolant
    /// (a bilinear function takes its extremes over a box at the box's corners); without it the interpolant lies between the least and the greatest of the centres.
    pub fn cap_stencil(&self, centre: Vec3, angular_radius: f64) -> Option<CapStencil> {
        self.stencil_of(centre, angular_radius, 1)
    }

    /// The centres of [`ErosionLayer::cap_stencil`] for any box [`TIGHT_BOX_CELLS`] takes, not only one that meets 3 x 3 centres (GEN-203): the interpolant of a point is a convex blend of the four centres around it,
    /// so over a box it lies between the least and the greatest of the centres of the cells the box meets and the cells beyond them (`corners` is `None` where the box meets more than one cell).
    pub fn cap_hull(&self, centre: Vec3, angular_radius: f64) -> Option<CapStencil> {
        self.stencil_of(centre, angular_radius, i64::MAX)
    }

    fn stencil_of(&self, centre: Vec3, angular_radius: f64, span: i64) -> Option<CapStencil> {
        let (face, x_lo, x_hi, y_lo, y_hi) = self.interior_box(centre, angular_radius)?;
        let n = self.src.grid().cells as f64;
        let (ia, ib, ja, jb) = (libm::floor(x_lo) as i64, libm::floor(x_hi) as i64, libm::floor(y_lo) as i64, libm::floor(y_hi) as i64);
        if ib - ia > span || jb - ja > span {
            return None;
        }
        let one_cell = ia == ib && ja == jb;
        let (i1, j1) = if one_cell { (ia + 1, ja + 1) } else { (ib + 1, jb + 1) };
        let centres: Vec<((u8, u32, u32), Vec3)> = (ja..=j1)
            .flat_map(|j| (ia..=i1).map(move |i| (i, j)))
            .map(|(i, j)| {
                let dir = face_to_direction(&TangentWarp, face, 2.0 * (i as f64 + 0.5) / n - 1.0, 2.0 * (j as f64 + 0.5) / n - 1.0);
                ((face.0, i as u32, j as u32), dir)
            })
            .collect();
        let corners = one_cell.then(|| {
            let mut w = [[0.0; 4]; 4];
            for (c, (x, y)) in [(x_lo, y_lo), (x_hi, y_lo), (x_lo, y_hi), (x_hi, y_hi)].into_iter().enumerate() {
                let (fx, fy) = (x - ia as f64, y - ja as f64);
                w[c] = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
            }
            w
        });
        Some(CapStencil { centres, corners })
    }

    /// The squares of side `spacing` cells of the grid of multiples of `spacing` (a power of two at most 1, so no square crosses a cell line) that a cap's box meets, each as the cap that holds
    /// it and the weights of the pin's centres at its corners, for a box of at most `PIECE_SQUARES` squares wide that meets at most 2 x 2 cells of the interpolant; `None` otherwise. The cap of a square
    /// holds it: a point of the square is within half its diagonal, in face coordinates, of its centre, and an angle is at most `(pi / 4) (1 + w^2)` times a displacement of face coordinates,
    /// `w` the larger of `tan (pi s / 4)` and `tan (pi t / 4)` at the square's far corner (the gnomonic map's two singular values are at most 1, and `d tan(pi s / 4) / ds = (pi / 4)(1 + tan^2)`).
    pub fn cap_pieces(&self, centre: Vec3, angular_radius: f64, spacing: f64) -> Option<(Vec<CapPiece>, CapStencil)> {
        if self.box_width(angular_radius) > PIECE_SQUARES * spacing {
            return None;
        }
        let stencil = self.cap_stencil(centre, angular_radius)?;
        let (face, x_lo, x_hi, y_lo, y_hi) = self.interior_box(centre, angular_radius)?;
        let n = self.src.grid().cells as f64;
        let (ia, ja) = (libm::floor(x_lo), libm::floor(y_lo));
        // the centres are the block of cells from `(ia, ja)`, a row at a time
        let width = libm::floor(x_hi) - ia + 2.0;
        let (kx0, kx1) = (libm::floor(x_lo / spacing) as i64, libm::floor(x_hi / spacing) as i64);
        let (ky0, ky1) = (libm::floor(y_lo / spacing) as i64, libm::floor(y_hi / spacing) as i64);
        let to_face = |x: f64| 2.0 * (x + 0.5) / n - 1.0;
        let mut pieces = Vec::with_capacity(((kx1 - kx0 + 1) * (ky1 - ky0 + 1)) as usize);
        for ky in ky0..=ky1 {
            for kx in kx0..=kx1 {
                let (xa, xb, ya, yb) = (kx as f64 * spacing, (kx + 1) as f64 * spacing, ky as f64 * spacing, (ky + 1) as f64 * spacing);
                let (xc, yc) = (0.5 * (xa + xb), 0.5 * (ya + yb));
                let dir = face_to_direction(&TangentWarp, face, to_face(xc), to_face(yc));
                let far = |a: f64, b: f64| to_face(a).abs().max(to_face(b).abs());
                let w = libm::tan(core::f64::consts::FRAC_PI_4 * far(xa, xb).max(far(ya, yb)).min(1.0));
                let radius =
                    core::f64::consts::FRAC_PI_4 * (1.0 + w * w) * (core::f64::consts::SQRT_2 * spacing / n) * (1.0 + 1e-9) + 1e-12;
                // the square lies in the cell of its lower corner (a square does not cross a cell line)
                let (ci, cj) = (libm::floor(xa) - ia, libm::floor(ya) - ja);
                let at = (cj * width + ci) as usize;
                let mut corners = [[0.0; 9]; 4];
                for (c, (x, y)) in [(xa, ya), (xb, ya), (xa, yb), (xb, yb)].into_iter().enumerate() {
                    let (fx, fy) = (x - ia - ci, y - ja - cj);
                    let w = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
                    for (k, off) in [0, 1, width as usize, width as usize + 1].into_iter().enumerate() {
                        corners[c][at + off] = w[k];
                    }
                }
                pieces.push(CapPiece { centre: dir, radius, corners });
            }
        }
        Some((pieces, stencil))
    }

    /// Whether a cap of `radius` around `centre` can reach face `face` (the face's corners are 54.74 degrees from its normal).
    fn face_reached(&self, face: Face, centre: Vec3, radius: f64) -> bool {
        centre.angle_to(face.normal()) <= 0.9553166181245093 + radius + 1e-9
    }

    fn dir(face: Face, s: f64, t: f64) -> Vec3 {
        face_to_direction(&TangentWarp, face, s.clamp(-1.0, 1.0), t.clamp(-1.0, 1.0))
    }

    /// The angular distance of the centre of the square `[s0, s1] x [t0, t1]` of `face` from `centre`, and the radius of the cap around that centre that holds the square.
    fn square_against(face: Face, (s0, t0, s1, t1): (f64, f64, f64, f64), centre: Vec3) -> (f64, f64) {
        let c = Self::dir(face, 0.5 * (s0 + s1), 0.5 * (t0 + t1));
        let corner_radius =
            [(s0, t0), (s1, t0), (s0, t1), (s1, t1)].iter().map(|&(s, t)| c.angle_to(Self::dir(face, s, t))).fold(0.0, f64::max)
                * (1.0 + 1e-9)
                + 1e-12;
        (c.angle_to(centre), corner_radius)
    }

    /// The tiles `[x0, x1) x [y0, y1)` of `face` against the cap, halved until one tile is left; returns `false` before decoding any tile when the cap reaches more than [`MAX_CAP_TILES`].
    fn collect_tiles(
        &self,
        face: Face,
        rect: (usize, usize, usize, usize),
        centre: Vec3,
        radius: f64,
        tiles: &mut Vec<(Face, u32, u32)>,
    ) -> bool {
        let g = self.src.grid();
        let (x0, y0, x1, y1) = rect;
        let per_edge = g.tiles_per_edge() as f64;
        let to_face = |a: usize| -1.0 + 2.0 * a as f64 / per_edge;
        let (apart, corner_radius) = Self::square_against(face, (to_face(x0), to_face(y0), to_face(x1), to_face(y1)), centre);
        if apart > radius + corner_radius {
            return true;
        }
        if x1 - x0 == 1 && y1 - y0 == 1 {
            if tiles.len() >= MAX_CAP_TILES {
                return false;
            }
            tiles.push((face, x0 as u32, y0 as u32));
            return true;
        }
        let (mx, my) = (x0 + (x1 - x0).div_ceil(2), y0 + (y1 - y0).div_ceil(2));
        let (xs, xn) = if x1 - x0 == 1 { ([(x0, x1), (0, 0)], 1) } else { ([(x0, mx), (mx, x1)], 2) };
        let (ys, yn) = if y1 - y0 == 1 { ([(y0, y1), (0, 0)], 1) } else { ([(y0, my), (my, y1)], 2) };
        for &(a, b) in &xs[..xn] {
            for &(c, d) in &ys[..yn] {
                if !self.collect_tiles(face, (a, c, b, d), centre, radius, tiles) {
                    return false;
                }
            }
        }
        true
    }

    /// The node `(x, y)` of level `level` of `tile` against the cap: skipped when apart, taken whole when inside, split down to the blocks and then to nodes of [`MIN_NODE_CELLS`] cells.
    #[allow(clippy::too_many_arguments)]
    fn descend_tile(
        &self,
        face: Face,
        origin: (usize, usize),
        tile: &LayerTile,
        level: usize,
        node: (usize, usize),
        centre: Vec3,
        cap: (f64, bool),
        acc: &mut [f64; 2],
    ) {
        let nr = tile.levels[level].1[node.1 * tile.levels[level].0 + node.0];
        if f64::from(nr[0]) >= acc[0] && f64::from(nr[1]) <= acc[1] {
            return;
        }
        let (radius, fine) = cap;
        let g = self.src.grid();
        let size = tile.block << level;
        let (c0, r0) = (node.0 * size, node.1 * size);
        let (c1, r1) = ((c0 + size).min(tile.cells), (r0 + size).min(tile.cells));
        let n = g.cells as f64;
        let (oi, oj) = (origin.0 * g.tile, origin.1 * g.tile);
        let to_face = |a: usize| -1.0 + 2.0 * a as f64 / n;
        let (apart, corner_radius) =
            Self::square_against(face, (to_face(oi + c0), to_face(oj + r0), to_face(oi + c1), to_face(oj + r1)), centre);
        if apart > radius + corner_radius {
            return;
        }
        if apart + corner_radius <= radius {
            merge(acc, tile.levels[level].1[node.1 * tile.levels[level].0 + node.0]);
            return;
        }
        if level == 0 && !fine {
            // A cap of more than a few cells takes the whole block it reaches: its rim would be tens of thousands of small nodes (a coarser range, nested all the same).
            merge(acc, tile.levels[0].1[node.1 * tile.levels[0].0 + node.0]);
            return;
        }
        if level == 0 {
            self.descend_cells(face, origin, tile, (c0, r0, c1, r1), centre, radius, acc);
            return;
        }
        let below = tile.levels[level - 1].0;
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (x, y) = (2 * node.0 + dx, 2 * node.1 + dy);
            if x < below && y < below {
                self.descend_tile(face, origin, tile, level - 1, (x, y), centre, cap, acc);
            }
        }
    }

    /// The cells `[c0, c1) x [r0, r1)` of `tile` against the cap, halved down to [`MIN_NODE_CELLS`]: the range of the cells of a node it reaches.
    #[allow(clippy::too_many_arguments)]
    fn descend_cells(
        &self,
        face: Face,
        origin: (usize, usize),
        tile: &LayerTile,
        rect: (usize, usize, usize, usize),
        centre: Vec3,
        radius: f64,
        acc: &mut [f64; 2],
    ) {
        let g = self.src.grid();
        let (c0, r0, c1, r1) = rect;
        let n = g.cells as f64;
        let (oi, oj) = (origin.0 * g.tile, origin.1 * g.tile);
        let to_face = |a: usize| -1.0 + 2.0 * a as f64 / n;
        let (apart, corner_radius) =
            Self::square_against(face, (to_face(oi + c0), to_face(oj + r0), to_face(oi + c1), to_face(oj + r1)), centre);
        if apart > radius + corner_radius {
            return;
        }
        if apart + corner_radius <= radius || (c1 - c0 <= MIN_NODE_CELLS && r1 - r0 <= MIN_NODE_CELLS) {
            merge(acc, tile.cells_range(c0, r0, c1, r1));
            return;
        }
        let (mc, mr) = (c0 + (c1 - c0).div_ceil(2), r0 + (r1 - r0).div_ceil(2));
        let cols = if c1 - c0 <= 1 { vec![(c0, c1)] } else { vec![(c0, mc), (mc, c1)] };
        let rows = if r1 - r0 <= 1 { vec![(r0, r1)] } else { vec![(r0, mr), (mr, r1)] };
        for &(a, b) in &cols {
            for &(c, d) in &rows {
                self.descend_cells(face, origin, tile, (a, c, b, d), centre, radius, acc);
            }
        }
    }
}

/// The tile of a layer as the generators name it, for sources that map a record to a tile.
pub type LayerTileId = PassTile;
