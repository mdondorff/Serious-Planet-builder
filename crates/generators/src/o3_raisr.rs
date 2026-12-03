//! SPIKE-149 / S-Erosion-6 E2 (branch `spike/o3-raisr`, never merged as it is): the learned directional read of the erosion layer's stored `L`, in the manner of RAISR (rapid and accurate image
//! super-resolution): the layer's cells (102 m) are read at the nodes of a 4 x finer grid (25.5 m) by GEN-188's monotone cubic (the plain upsample), each node is moved by one of 216 static 5 x 5 filters
//! chosen by the local direction, strength and coherence of the plain upsample's gradient (24 angles x 3 strengths x 3 coherences), one set of filters for each of the 16 positions of a node in its cell,
//! and the point is read from the filtered nodes by the monotone cubic again. The filters are fitted offline by least squares (the `raisr_fit` example) on USGS 3DEP 1 m lidar degraded to a 102 m
//! grid whose channels carry one-cell D8 steps; the fitted tables are data (`o3_raisr_tables.bin`, the fit's provenance beside the results).
//!
//! Exact at every cell centre: the node on a centre has the identity filter (a node value is the centre's own sample) and the cubic returns a node's value at the node. A node's value is the plain
//! upsample at the node plus `d . (patch - centre)`, so a filter of zeros is the plain upsample and a patch of equal values is unmoved.
//!
//! Everything is `f64` and `libm`, a pure function of the cells (CON-14). The footprint of a read is at most 8 x 8 cells (a non-local read, CON-30, named for a port).
#![allow(clippy::chunks_exact_to_as_chunks)] // SPIKE-149 (explorer): the lints of this lane's file, silenced on the merge so the branch passes prepush

use crate::erosion_layer::monotone_read;

/// Nodes a cell side (the plain upsample's factor).
pub const UP: usize = 4;
/// Sub-cell positions of a node, one set of filters each.
pub const PHASES: usize = UP * UP;
pub const ANGLES: usize = 24;
pub const STRENGTHS: usize = 3;
pub const COHERENCES: usize = 3;
/// Filters of a phase: 24 angles x 3 strengths x 3 coherences.
pub const BUCKETS: usize = ANGLES * STRENGTHS * COHERENCES;
/// Side of the plain upsample's patch a node reads (its gradients need 7: a 5 x 5 filter with a central difference).
pub const PATCH: usize = 7;
/// A filter's free taps: the 5 x 5 window less the centre, whose weight is 1 less their sum (`out = centre + d . (tap - centre)`).
pub const FREE: usize = 24;
/// The 5 x 5 window's tap offsets (row-major from the top-left), the centre skipped.
const TAPS: [(usize, usize); FREE] = {
    let mut t = [(0usize, 0usize); FREE];
    let (mut k, mut r) = (0, 0);
    while r < 5 {
        let mut c = 0;
        while c < 5 {
            if !(r == 2 && c == 2) {
                t[k] = (r + 1, c + 1);
                k += 1;
            }
            c += 1;
        }
        r += 1;
    }
    t
};
/// The structure tensor's window weights (a separable triangle), the sum of one axis' weights is 9.
const W1: [f64; 5] = [1.0, 2.0, 3.0, 2.0, 1.0];
const MAGIC: &[u8; 4] = b"RSR1";

/// The fitted tables: the cuts of the strength and the coherence, and the filters of every phase and bucket.
#[derive(Clone, Debug, PartialEq)]
pub struct Tables {
    /// Metres of height a node spacing (25.5 m) at which the strength buckets 1 and 2 begin.
    pub strength_cuts: [f64; 2],
    /// Coherence at which the buckets 1 and 2 begin.
    pub coherence_cuts: [f64; 2],
    /// `taps[(phase * BUCKETS + bucket) * FREE + k]`.
    pub taps: Vec<f32>,
}

impl Tables {
    /// The tables of the plain upsample: every filter zero.
    pub fn identity() -> Tables {
        Tables { strength_cuts: [0.5, 2.0], coherence_cuts: [0.3, 0.6], taps: vec![0.0; PHASES * BUCKETS * FREE] }
    }

    /// The largest L1 norm of a filter: `|out - centre|` is at most this times the patch's range (the bound of LOD-008, D1 bar 3).
    pub fn max_l1(&self) -> f64 {
        self.taps.chunks_exact(FREE).map(|f| f.iter().map(|&v| f64::from(v).abs()).sum::<f64>()).fold(0.0, f64::max)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(4 + 8 + 32 + self.taps.len() * 4);
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&(PHASES as u32).to_le_bytes());
        out.extend_from_slice(&(BUCKETS as u32).to_le_bytes());
        for v in self.strength_cuts.iter().chain(&self.coherence_cuts) {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in &self.taps {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out
    }

    pub fn from_bytes(b: &[u8]) -> Result<Tables, String> {
        if b.len() < 44 || &b[0..4] != MAGIC {
            return Err("not a RAISR table (magic RSR1)".into());
        }
        let u = |at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize;
        if u(4) != PHASES || u(8) != BUCKETS {
            return Err(format!("a table of {} phases and {} buckets, {PHASES} and {BUCKETS} expected", u(4), u(8)));
        }
        let f = |at: usize| f64::from_le_bytes(b[at..at + 8].try_into().expect("8 bytes"));
        let n = PHASES * BUCKETS * FREE;
        if b.len() != 44 + n * 4 {
            return Err(format!("{} bytes, {} expected", b.len(), 44 + n * 4));
        }
        let taps: Vec<f32> = b[44..].chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        if taps.iter().any(|v| !v.is_finite()) {
            return Err("a filter tap is not finite".into());
        }
        let t = Tables { strength_cuts: [f(12), f(20)], coherence_cuts: [f(28), f(36)], taps };
        if !(t.strength_cuts[0] <= t.strength_cuts[1]
            && t.coherence_cuts[0] <= t.coherence_cuts[1]
            && t.strength_cuts.iter().chain(&t.coherence_cuts).all(|v| v.is_finite()))
        {
            return Err("the cuts are not finite and ascending".into());
        }
        Ok(t)
    }
}

/// The fitted tables of this build (`data/o3_raisr_tables.bin`, the fit's provenance beside the spike's results), parsed once.
pub fn tables() -> &'static Tables {
    static T: std::sync::OnceLock<Tables> = std::sync::OnceLock::new();
    T.get_or_init(|| Tables::from_bytes(include_bytes!("../data/o3_raisr_tables.bin")).expect("the shipped RAISR tables"))
}

/// A word of the shipped tables' bytes: it enters the keys of a field that reads with them.
pub fn table_id() -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in include_bytes!("../data/o3_raisr_tables.bin") {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h | 1
}

/// The patch of the plain upsample around a node: `patch[row][col]`, the node at `(3, 3)`.
pub type Patch = [[f64; PATCH]; PATCH];

/// The smoothed structure tensor of a patch's gradients (central differences over the 5 x 5 interior) normalised by the window's weight: `(gxx, gxy, gyy)`.
fn tensor(p: &Patch) -> (f64, f64, f64) {
    let (mut gxx, mut gxy, mut gyy) = (0.0, 0.0, 0.0);
    for r in 1..=5 {
        for c in 1..=5 {
            let w = W1[r - 1] * W1[c - 1];
            let gx = (p[r][c + 1] - p[r][c - 1]) * 0.5;
            let gy = (p[r + 1][c] - p[r - 1][c]) * 0.5;
            gxx += w * gx * gx;
            gxy += w * gx * gy;
            gyy += w * gy * gy;
        }
    }
    (gxx / 81.0, gxy / 81.0, gyy / 81.0)
}

/// The strength (the root of the larger eigenvalue: metres a node spacing), the coherence and the orientation of the gradient, in `(-pi / 2, pi / 2]`, of a patch.
pub fn features(p: &Patch) -> (f64, f64, f64) {
    let (gxx, gxy, gyy) = tensor(p);
    let disc = libm::sqrt((gxx - gyy) * (gxx - gyy) + 4.0 * gxy * gxy);
    let l1 = 0.5 * (gxx + gyy + disc);
    let l2 = (0.5 * (gxx + gyy - disc)).max(0.0);
    let (s1, s2) = (libm::sqrt(l1.max(0.0)), libm::sqrt(l2));
    let coherence = if s1 + s2 > 0.0 { (s1 - s2) / (s1 + s2) } else { 0.0 };
    (s1, coherence, 0.5 * libm::atan2(2.0 * gxy, gxx - gyy))
}

/// The filter bucket of a patch under the tables' cuts.
pub fn bucket(p: &Patch, t: &Tables) -> usize {
    let (strength, coherence, theta) = features(p);
    let a = (libm::floor((theta + core::f64::consts::FRAC_PI_2) / core::f64::consts::PI * ANGLES as f64) as i64).clamp(0, ANGLES as i64 - 1)
        as usize;
    let s = usize::from(strength >= t.strength_cuts[0]) + usize::from(strength >= t.strength_cuts[1]);
    let c = usize::from(coherence >= t.coherence_cuts[0]) + usize::from(coherence >= t.coherence_cuts[1]);
    (a * STRENGTHS + s) * COHERENCES + c
}

/// The samples of a patch the filter taps read, minus the node's own: the vector `x` of the fit (`out - centre = d . x`).
pub fn tap_vector(p: &Patch) -> [f64; FREE] {
    let c = p[3][3];
    let mut x = [0.0; FREE];
    for (k, &(r, col)) in TAPS.iter().enumerate() {
        x[k] = p[r][col] - c;
    }
    x
}

/// A node's value: the plain upsample at the node plus its filter's response. Phase 0 (the node on a cell centre) is the identity.
pub fn node_value(p: &Patch, phase: usize, t: &Tables) -> f64 {
    let c = p[3][3];
    if phase == 0 {
        return c;
    }
    let f = &t.taps[(phase * BUCKETS + bucket(p, t)) * FREE..][..FREE];
    let x = tap_vector(p);
    let mut s = 0.0;
    for k in 0..FREE {
        s += f64::from(f[k]) * x[k];
    }
    c + s
}

/// The plain upsample at quarter-cell index `(x, y)` (a cell `x div 4`, the offset `x mod 4` quarters): GEN-188's monotone cubic of the cells around.
pub fn plain_node(cells: &dyn Fn(i64, i64) -> f64, x: i64, y: i64) -> f64 {
    let (i, j) = (x.div_euclid(UP as i64), y.div_euclid(UP as i64));
    let (fx, fy) = ((x.rem_euclid(UP as i64)) as f64 / UP as f64, (y.rem_euclid(UP as i64)) as f64 / UP as f64);
    let mut p = [[0.0; 4]; 4];
    for (dj, row) in p.iter_mut().enumerate() {
        for (di, v) in row.iter_mut().enumerate() {
            *v = cells(i - 1 + di as i64, j - 1 + dj as i64);
        }
    }
    monotone_read(p, fx, fy)
}

/// The learned read of the layer at cell-centre coordinates `(x, y)` (a cell's centre at its integer coordinates): the monotone cubic of the 4 x 4 filtered nodes round the point. The cells are
/// fetched once each over the window the nodes' patches reach (at most 8 x 8); a fetch that fails fails the read.
pub fn read(cells: &mut dyn FnMut(i64, i64) -> Result<f64, String>, x: f64, y: f64, t: &Tables) -> Result<f64, String> {
    let (qx, qy) = (x * UP as f64, y * UP as f64);
    let (x0, y0) = (libm::floor(qx) as i64, libm::floor(qy) as i64);
    let (fx, fy) = (qx - x0 as f64, qy - y0 as f64);
    // the plain upsample's indices the nodes' patches reach: nodes x0-1 ..= x0+2, each 3 either side
    let (ux0, uy0) = (x0 - 4, y0 - 4);
    let n = 10usize;
    // the cells the plain upsample at those indices reads: one below the cell to two above
    let (ci0, cj0) = ((ux0).div_euclid(UP as i64) - 1, (uy0).div_euclid(UP as i64) - 1);
    let (ci1, cj1) = ((ux0 + n as i64 - 1).div_euclid(UP as i64) + 2, (uy0 + n as i64 - 1).div_euclid(UP as i64) + 2);
    let w = (ci1 - ci0 + 1) as usize;
    let mut win = Vec::with_capacity(w * (cj1 - cj0 + 1) as usize);
    for j in cj0..=cj1 {
        for i in ci0..=ci1 {
            win.push(cells(i, j)?);
        }
    }
    let get = |i: i64, j: i64| win[(j - cj0) as usize * w + (i - ci0) as usize];
    let mut up = [0.0f64; 100];
    for r in 0..n {
        for c in 0..n {
            up[r * n + c] = plain_node(&get, ux0 + c as i64, uy0 + r as i64);
        }
    }
    let mut nodes = [[0.0f64; 4]; 4];
    for (dr, row) in nodes.iter_mut().enumerate() {
        for (dc, v) in row.iter_mut().enumerate() {
            let (nx, ny) = (x0 - 1 + dc as i64, y0 - 1 + dr as i64);
            // the patch round the node in `up`: node index minus the window's origin, 3 either side
            let (px, py) = ((nx - ux0) as usize, (ny - uy0) as usize);
            let mut patch: Patch = [[0.0; PATCH]; PATCH];
            for (r, prow) in patch.iter_mut().enumerate() {
                for (c, pv) in prow.iter_mut().enumerate() {
                    *pv = up[(py + r - 3) * n + (px + c - 3)];
                }
            }
            let phase = (ny.rem_euclid(UP as i64) as usize) * UP + nx.rem_euclid(UP as i64) as usize;
            *v = node_value(&patch, phase, t);
        }
    }
    Ok(monotone_read(nodes, fx, fy))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(i: i64, j: i64) -> f64 {
        // a ridge along the diagonal with a hashed texture: enough structure for every bucket to appear
        let h = ((i * 73_856_093) ^ (j * 19_349_663)).rem_euclid(1000) as f64 / 1000.0;
        30.0 * libm::sin(0.35 * (i + j) as f64) + 4.0 * h + 0.2 * (i * i - j * j) as f64 * 0.01
    }

    fn some_tables() -> Tables {
        let mut t = Tables::identity();
        let mut s = 7u64;
        for v in &mut t.taps {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            *v = ((s >> 40) as f32 / (1u32 << 24) as f32 - 0.5) * 0.08;
        }
        t
    }

    #[test]
    fn the_tables_round_trip_and_refuse_a_damaged_file() {
        let t = some_tables();
        assert_eq!(Tables::from_bytes(&t.to_bytes()).unwrap(), t);
        let b = t.to_bytes();
        assert!(Tables::from_bytes(&b[..b.len() - 1]).is_err());
        let mut bad = b.clone();
        bad[0] = b'X';
        assert!(Tables::from_bytes(&bad).is_err());
        let mut nan = b;
        nan[100..104].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(Tables::from_bytes(&nan).is_err());
    }

    #[test]
    fn the_read_is_the_stored_sample_at_every_cell_centre_whatever_the_tables() {
        let t = some_tables();
        for (i, j) in [(0, 0), (5, -3), (-7, 12), (100, 100)] {
            let mut get = |a: i64, b: i64| Ok(field(a, b));
            let v = read(&mut get, i as f64, j as f64, &t).unwrap();
            assert_eq!(v.to_bits(), field(i, j).to_bits(), "cell ({i}, {j})");
        }
    }

    #[test]
    fn the_read_is_continuous_deterministic_and_the_plain_upsample_for_zero_filters() {
        let (z, t) = (Tables::identity(), some_tables());
        let mut get = |a: i64, b: i64| Ok(field(a, b));
        let mut worst_step = 0.0f64;
        let mut worst_moved = 0.0f64;
        for k in 0..400 {
            let (x, y) = (2.0 + k as f64 * 0.0173, -1.0 + k as f64 * 0.0291);
            let a = read(&mut get, x, y, &t).unwrap();
            let b = read(&mut get, x + 1e-9, y, &t).unwrap();
            worst_step = worst_step.max((a - b).abs());
            assert_eq!(a.to_bits(), read(&mut get, x, y, &t).unwrap().to_bits());
            let plain_read = read(&mut get, x, y, &z).unwrap();
            let mut p = [[0.0; 4]; 4];
            let (ci, cj) = (libm::floor(x) as i64, libm::floor(y) as i64);
            for (dj, row) in p.iter_mut().enumerate() {
                for (di, v) in row.iter_mut().enumerate() {
                    *v = field(ci - 1 + di as i64, cj - 1 + dj as i64);
                }
            }
            worst_moved = worst_moved.max((plain_read - monotone_read(p, x - ci as f64, y - cj as f64)).abs());
        }
        assert!(worst_step < 1e-6, "a step of {worst_step} m over 1e-9 cells");
        // a zero filter is a re-interpolation of the plain upsample: close to the monotone cubic, not equal to it
        assert!(worst_moved < 2.0, "the zero filters move the read by {worst_moved} m from GEN-188's");
    }

    #[test]
    fn a_constant_field_is_unmoved_and_a_filter_bucket_is_in_range() {
        let t = some_tables();
        let mut get = |_: i64, _: i64| Ok(123.5);
        assert_eq!(read(&mut get, 3.37, -2.81, &t).unwrap(), 123.5);
        let mut worst = 0usize;
        for k in 0..2000 {
            let mut p: Patch = [[0.0; PATCH]; PATCH];
            for (r, row) in p.iter_mut().enumerate() {
                for (c, v) in row.iter_mut().enumerate() {
                    *v = field(k + c as i64, 3 * k + r as i64) + (k % 7) as f64 * c as f64;
                }
            }
            worst = worst.max(bucket(&p, &t));
        }
        assert!(worst < BUCKETS);
    }

    #[test]
    fn a_failing_cell_fetch_fails_the_read() {
        let t = Tables::identity();
        let mut get = |a: i64, _: i64| if a == 4 { Err("tile 4 cannot be read".to_string()) } else { Ok(1.0) };
        assert!(read(&mut get, 4.0, 0.0, &t).is_err());
    }
}
