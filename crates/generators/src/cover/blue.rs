//! The committed rank-ordered toroidal blue-noise table (ADR 0147 point 8, SPIKE-168): the stencil of the cover placement. The data is constant of the placement
//! version (`blue_table_v2.bin`, never built at run time); the offline generator below regenerates it bit for bit (ignored test `blue_table_regenerates`).

use std::collections::{BinaryHeap, HashMap};

use planet_core::hash::hash_u64s;
use planet_core::TileId;

use super::kinds::Tier;

/// Points of the table: `MAX_CELL_CANDIDATES`, so the table never binds before the candidate cap (ADR 0147 point 8).
pub const BLUE_TABLE_SIZE: usize = 65_536;
/// The table: `BLUE_TABLE_SIZE` points, each two little-endian u16 `q` with coordinate `(q + 0.5) / 65536`, in rank order (every prefix is a blue-noise set).
pub static BLUE_TABLE_BYTES: &[u8] = include_bytes!("../../data/blue_table_v2.bin");
/// FNV-1a 64 of [`BLUE_TABLE_BYTES`]: the stencil identity (ADR 0145 point 7(a)).
pub const BLUE_TABLE_HASH: u64 = 0xeb54_7811_795c_ef16;

const TABLE_TAG: u64 = 0x7462_6c65;
const BLUE_TAG: u64 = 0x626c_7565;

fn unit(h: u64) -> f64 {
    ((h >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
}

/// Point `index` of the committed table, `(q + 0.5) / 65536` per coordinate. An index beyond the table is a fault of the caller (no wrap).
pub fn blue_point(index: usize) -> (f64, f64) {
    assert!(index < BLUE_TABLE_SIZE, "table index {index} beyond the table size {BLUE_TABLE_SIZE}");
    let b = &BLUE_TABLE_BYTES[4 * index..4 * index + 4];
    let d = |lo: u8, hi: u8| (f64::from(u16::from_le_bytes([lo, hi])) + 0.5) / 65_536.0;
    (d(b[0], b[1]), d(b[2], b[3]))
}

/// The table stencil's per-cell map: a hashed toroidal offset and one of the 8 square symmetries.
#[derive(Clone, Copy, Debug)]
pub struct TableMap {
    h: u64,
    ox: f64,
    oy: f64,
}

impl TableMap {
    pub fn new(cell: TileId, tier: Tier, seed: u64) -> Self {
        let key = [seed, cell.raw(), tier.class.tag(), u64::from(tier.sub)];
        Self {
            h: hash_u64s(TABLE_TAG, &[key[0], key[1], key[2], key[3]]),
            ox: unit(hash_u64s(TABLE_TAG, &[key[0], key[1], key[2], key[3], 1])),
            oy: unit(hash_u64s(TABLE_TAG, &[key[0], key[1], key[2], key[3], 2])),
        }
    }

    /// Point `index` of the stencil in the cell's unit square.
    pub fn uv(&self, index: usize) -> (f64, f64) {
        let (mut u, mut v) = blue_point(index);
        u += self.ox;
        v += self.oy;
        u -= libm::floor(u);
        v -= libm::floor(v);
        if (self.h >> 2) & 1 == 1 {
            core::mem::swap(&mut u, &mut v);
        }
        match self.h & 3 {
            0 => (u, v),
            1 => (1.0 - v, u),
            2 => (1.0 - u, 1.0 - v),
            _ => (v, 1.0 - u),
        }
    }
}

/// FNV-1a 64 over bytes (the table's identity hash).
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

// ---------------------------------------------------------------------------------------------------------------------------
// The offline generator: weighted sample elimination (Yuksel 2015), progressive.
// ---------------------------------------------------------------------------------------------------------------------------

fn torus_d2(a: (f64, f64), b: (f64, f64)) -> f64 {
    let mut dx = (a.0 - b.0).abs();
    let mut dy = (a.1 - b.1).abs();
    if dx > 0.5 {
        dx = 1.0 - dx;
    }
    if dy > 0.5 {
        dy = 1.0 - dy;
    }
    dx * dx + dy * dy
}

#[derive(PartialEq)]
struct HeapItem(f64, usize, u32);
impl Eq for HeapItem {}
impl PartialOrd for HeapItem {
    fn partial_cmp(&self, o: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for HeapItem {
    fn cmp(&self, o: &Self) -> core::cmp::Ordering {
        // Max weight first; ties: lower index first (deterministic).
        self.0.total_cmp(&o.0).then_with(|| o.1.cmp(&self.1))
    }
}

/// Eliminates `pts[alive]` down to `target` points with Yuksel's weights for `target` points on the unit torus; returns the
/// eliminated indices in elimination order. `first` applies the `r_min` lower bound (beta 0.65, gamma 1.5).
fn eliminate(pts: &[(f64, f64)], alive: &mut Vec<usize>, target: usize, first: bool) -> Vec<usize> {
    let m = alive.len();
    let r_max = libm::sqrt(1.0 / (2.0 * libm::sqrt(3.0) * target as f64));
    let r_min = if first { r_max * (1.0 - libm::pow(target as f64 / m as f64, 1.5)) * 0.65 } else { 0.0 };
    let reach = 2.0 * r_max;
    let g = (libm::floor(1.0 / reach) as usize).max(1);
    let cell = |p: (f64, f64)| (((p.0 * g as f64) as usize).min(g - 1), ((p.1 * g as f64) as usize).min(g - 1));
    let mut grid: Vec<Vec<usize>> = vec![Vec::new(); g * g];
    for &i in alive.iter() {
        let (cx, cy) = cell(pts[i]);
        grid[cy * g + cx].push(i);
    }
    let weight = |d2: f64| {
        let d = libm::sqrt(d2).max(r_min);
        let t = 1.0 - d / reach;
        let t2 = t * t;
        let t4 = t2 * t2;
        t4 * t4
    };
    let neighbours = |i: usize, grid: &Vec<Vec<usize>>| -> Vec<usize> {
        let (cx, cy) = cell(pts[i]);
        let mut v = Vec::new();
        let span = if g < 3 { 0..g as i64 } else { -1..2 };
        for dy in span.clone() {
            for dx in span.clone() {
                let (x, y) = if g < 3 {
                    (dx as usize, dy as usize)
                } else {
                    (((cx as i64 + dx).rem_euclid(g as i64)) as usize, ((cy as i64 + dy).rem_euclid(g as i64)) as usize)
                };
                for &j in &grid[y * g + x] {
                    if j != i && torus_d2(pts[i], pts[j]) < reach * reach {
                        v.push(j);
                    }
                }
            }
        }
        v.sort_unstable();
        v.dedup();
        v
    };
    let n = pts.len();
    let mut w = vec![0.0f64; n];
    let mut ver = vec![0u32; n];
    let mut dead = vec![true; n];
    for &i in alive.iter() {
        dead[i] = false;
    }
    let mut nb: HashMap<usize, Vec<usize>> = HashMap::new();
    for &i in alive.iter() {
        let v = neighbours(i, &grid);
        let mut s = 0.0;
        for &j in &v {
            s += weight(torus_d2(pts[i], pts[j]));
        }
        w[i] = s;
        nb.insert(i, v);
    }
    let mut heap: BinaryHeap<HeapItem> = alive.iter().map(|&i| HeapItem(w[i], i, 0)).collect();
    let mut out = Vec::with_capacity(m - target);
    let mut left = m;
    while left > target {
        let HeapItem(_, i, v) = heap.pop().expect("heap");
        if dead[i] || v != ver[i] {
            continue;
        }
        dead[i] = true;
        left -= 1;
        out.push(i);
        for &j in &nb[&i] {
            if !dead[j] {
                w[j] -= weight(torus_d2(pts[i], pts[j]));
                ver[j] += 1;
                heap.push(HeapItem(w[j], j, ver[j]));
            }
        }
    }
    alive.retain(|&i| !dead[i]);
    out
}

/// Generates the rank-ordered toroidal blue-noise table: `BLUE_TABLE_SIZE` points in `[0, 1)^2`; every prefix is a blue-noise
/// set. 4x random points (integer hash), weighted sample elimination to the size, then progressive halvings (each stage's
/// eliminated points take the upper ranks in reverse elimination order). Offline only: its quantised output is committed as
/// [`BLUE_TABLE_BYTES`] (regenerate with the ignored test `p2_blue_table_regenerates`).
pub fn generate_blue_table() -> Vec<(f64, f64)> {
    {
        let n0 = 4 * BLUE_TABLE_SIZE;
        let pts: Vec<(f64, f64)> =
            (0..n0 as u64).map(|i| (unit(hash_u64s(BLUE_TAG, &[i, 0])), unit(hash_u64s(BLUE_TAG, &[i, 1])))).collect();
        let mut alive: Vec<usize> = (0..n0).collect();
        eliminate(&pts, &mut alive, BLUE_TABLE_SIZE, true);
        let mut ranks: Vec<usize> = vec![usize::MAX; n0];
        let mut size = BLUE_TABLE_SIZE;
        while size > 1 {
            let target = size / 2;
            let gone = eliminate(&pts, &mut alive, target, false);
            // gone.len() == size - target; the last eliminated gets rank `target`.
            for (k, &i) in gone.iter().enumerate() {
                ranks[i] = size - 1 - k;
            }
            size = target;
        }
        ranks[alive[0]] = 0;
        let mut table = vec![(0.0, 0.0); BLUE_TABLE_SIZE];
        for (i, &r) in ranks.iter().enumerate() {
            if r != usize::MAX {
                table[r] = pts[i];
            }
        }
        table
    }
}

/// Quantises a table to the committed format: per point two little-endian u16 `floor(x * 65536)`.
pub fn quantise_blue_table(t: &[(f64, f64)]) -> Vec<u8> {
    let q = |x: f64| (libm::floor(x * 65_536.0).clamp(0.0, 65_535.0)) as u16;
    t.iter().flat_map(|&(u, v)| q(u).to_le_bytes().into_iter().chain(q(v).to_le_bytes())).collect()
}
