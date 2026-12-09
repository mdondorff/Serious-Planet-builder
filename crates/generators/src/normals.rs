//! The normal of a vertex from the heights of its lattice neighbours (ADR 0073, GEN-019): the canonical normal of the CPU mesh and of the
//! compact tile.
//!
//! A tile evaluates one batch: its `(cells + 1)^2` lattice points, then the one-sample ring around them without the four ring corners
//! (`4 (cells + 1)` points: south row, north row, west column, east column), then whatever else the builder needs. The normal of the
//! vertex `(k, l)` is the cross product of the centred differences of the positions of its neighbours along the lattice axes,
//! `n = (q(k+1, l) - q(k-1, l)) x (q(k, l+1) - q(k, l-1))` normalised, `q = d (R + h)` in f64. Every face has `U x V` outward, so `n` is
//! outward without a flip; a flip is an assertion failure.
//!
//! Seams: two tiles sharing a vertex read the same lattice directions ([`TileId::ring_direction`]: inside a face the same integers,
//! beyond a face edge the neighbour tile's own lattice point one cell inside it), and form the same cross product of the same two
//! difference vectors up to the sign of each (negating both operands, or swapping them, negates the product exactly), so the normals are
//! bit-identical. At the eight cube corners the three tiles read the same three edge points and form `(p1 - p0) x (p2 - p0)` in the
//! canonical order of [`TileId::corner_stencil`], then orient the result outward.

use planet_core::cube::FaceMapping;
use planet_core::{TileId, Vec3};

/// The directions a tile evaluates for its normals: the lattice (row-major, `k` fastest), then the ring (see [`ring_index`]).
pub fn lattice_directions(map: &dyn FaceMapping, id: TileId, cells: u32) -> Vec<Vec3> {
    let w = cells as usize + 1;
    let mut dirs = Vec::with_capacity(w * w + 4 * w);
    for l in 0..=cells {
        for k in 0..=cells {
            dirs.push(id.sample_direction(map, cells, k, l));
        }
    }
    let n = i64::from(cells);
    for t in 0..=n {
        dirs.push(id.ring_direction(map, cells, t, -1));
    }
    for t in 0..=n {
        dirs.push(id.ring_direction(map, cells, t, n + 1));
    }
    for t in 0..=n {
        dirs.push(id.ring_direction(map, cells, -1, t));
    }
    for t in 0..=n {
        dirs.push(id.ring_direction(map, cells, n + 1, t));
    }
    dirs
}

/// How many directions [`lattice_directions`] gives for a tile of `cells` cells.
pub fn lattice_direction_count(cells: u32) -> usize {
    let w = cells as usize + 1;
    w * w + 4 * w
}

/// The index in [`lattice_directions`] of the point `(k, l)`, for `k`, `l` from -1 to `cells + 1` with one at most outside `0..=cells`.
pub fn ring_index(cells: u32, k: i64, l: i64) -> usize {
    let n = i64::from(cells);
    let w = cells as usize + 1;
    let inside = |a: i64| (0..=n).contains(&a);
    let base = w * w;
    if inside(k) && inside(l) {
        l as usize * w + k as usize
    } else if l == -1 && inside(k) {
        base + k as usize
    } else if l == n + 1 && inside(k) {
        base + w + k as usize
    } else if k == -1 && inside(l) {
        base + 2 * w + l as usize
    } else if k == n + 1 && inside(l) {
        base + 3 * w + l as usize
    } else {
        panic!("({k}, {l}) is no lattice or ring point of a {cells}-cell tile (the ring has no corners)")
    }
}

/// The unit normals of the `(cells + 1)^2` vertices of tile `id` (row-major, `k` fastest) from the directions `dirs` of
/// [`lattice_directions`] (at least that many; the rest is ignored) and their heights `heights` in metres.
pub fn lattice_normals(id: TileId, cells: u32, radius_m: f64, dirs: &[Vec3], heights: &[f64]) -> Vec<Vec3> {
    let w = cells as usize + 1;
    assert!(dirs.len() >= lattice_direction_count(cells) && heights.len() >= lattice_direction_count(cells), "one height per direction");
    let q = |idx: usize| dirs[idx] * (radius_m + heights[idx]);
    let mut out = Vec::with_capacity(w * w);
    for l in 0..=i64::from(cells) {
        for k in 0..=i64::from(cells) {
            let here = dirs[l as usize * w + k as usize];
            out.push(vertex_normal(id, cells, k, l, here, &|kk, ll| q(ring_index(cells, kk, ll))));
        }
    }
    out
}

/// The normal of lattice vertex `(k, l)` of tile `id` at `here`, from the positions `point(k', l')` of its four stencil neighbours: the
/// one rule of [`lattice_normals`] and [`block_normals`], so a block of a tile's vertices is the tile's own words bit for bit.
fn vertex_normal(id: TileId, cells: u32, k: i64, l: i64, here: Vec3, point: &dyn Fn(i64, i64) -> Vec3) -> Vec3 {
    let slot = |s: u8| match s {
        0 => point(k + 1, l),
        1 => point(k - 1, l),
        2 => point(k, l + 1),
        _ => point(k, l - 1),
    };
    match id.corner_stencil(cells, k as u32, l as u32) {
        Some([a, b, c]) => {
            // A cube corner: the three tiles form the same cross product of the same three points in the same order, then orient
            // it outward (the one place the orientation is decided by the sign of a dot product).
            let (p0, p1, p2) = (slot(a), slot(b), slot(c));
            let n = (p1 - p0).cross(p2 - p0).normalized();
            if n.dot(here) < 0.0 {
                -n
            } else {
                n
            }
        }
        None => {
            let n = (slot(0) - slot(1)).cross(slot(2) - slot(3)).normalized();
            assert!(
                n.dot(here) > 0.0,
                "the lattice normal of vertex ({k}, {l}) of {id:?} points inward: a face frame is not U x V = outward"
            );
            n
        }
    }
}

/// The lattice points whose heights the normals of the `(span + 1)^2` vertices from `(k0, l0)` of a tile of `cells` cells need: the vertices
/// and their four stencil neighbours (the block's own bounding box without its four corners, one more row and column each side),
/// row-major. For the parent block of a child tile (GEN-025): the child's quadrant of its parent's lattice.
pub fn block_points(cells: u32, k0: u32, l0: u32, span: u32) -> Vec<(i64, i64)> {
    let (k0, l0, s) = (i64::from(k0), i64::from(l0), i64::from(span));
    assert!(k0 >= 0 && l0 >= 0 && k0 + s <= i64::from(cells) && l0 + s <= i64::from(cells), "the block lies inside the lattice");
    let mut out = Vec::with_capacity(((s + 3) * (s + 3) - 4) as usize);
    for l in l0 - 1..=l0 + s + 1 {
        for k in k0 - 1..=k0 + s + 1 {
            let corner = (k == k0 - 1 || k == k0 + s + 1) && (l == l0 - 1 || l == l0 + s + 1);
            if !corner {
                out.push((k, l));
            }
        }
    }
    out
}

/// The directions of [`block_points`] of tile `id` (the lattice point itself inside the tile, the ring beyond it, as [`lattice_directions`]).
pub fn block_directions(map: &dyn FaceMapping, id: TileId, cells: u32, points: &[(i64, i64)]) -> Vec<Vec3> {
    let n = i64::from(cells);
    points
        .iter()
        .map(|&(k, l)| {
            if (0..=n).contains(&k) && (0..=n).contains(&l) {
                id.sample_direction(map, cells, k as u32, l as u32)
            } else {
                id.ring_direction(map, cells, k, l)
            }
        })
        .collect()
}

/// The unit normals of the `(span + 1)^2` vertices from `(k0, l0)` of tile `id` (row-major), from the `dirs` of [`block_directions`] and
/// their `heights`: bit for bit the vertices' normals in [`lattice_normals`] of the same tile (the same rule, the same directions and heights).
pub fn block_normals(id: TileId, cells: u32, radius_m: f64, block: (u32, u32, u32), dirs: &[Vec3], heights: &[f64]) -> Vec<Vec3> {
    let (k0, l0, span) = block;
    let points = block_points(cells, k0, l0, span);
    assert!(dirs.len() >= points.len() && heights.len() >= points.len(), "one height per direction");
    // The index of a point in `points`: the rows of the bounding box, the first and the last without their corners.
    let s = i64::from(span);
    let (k0i, l0i) = (i64::from(k0), i64::from(l0));
    let index = |k: i64, l: i64| -> usize {
        let (r, c) = (l - (l0i - 1), k - (k0i - 1));
        assert!((0..=s + 2).contains(&r) && (0..=s + 2).contains(&c), "({k}, {l}) is no stencil point of the block");
        let at = if r == 0 {
            c - 1
        } else if r == s + 2 {
            (s + 1) + (s + 1) * (s + 3) + (c - 1)
        } else {
            (s + 1) + (r - 1) * (s + 3) + c
        };
        let i = at as usize;
        debug_assert_eq!(points[i], (k, l));
        i
    };
    let q = |k: i64, l: i64| {
        let i = index(k, l);
        dirs[i] * (radius_m + heights[i])
    };
    let mut out = Vec::with_capacity(((span + 1) * (span + 1)) as usize);
    for l in i64::from(l0)..=i64::from(l0 + span) {
        for k in i64::from(k0)..=i64::from(k0 + span) {
            out.push(vertex_normal(id, cells, k, l, dirs[index(k, l)], &q));
        }
    }
    out
}
