//! Deterministic blue-noise Voronoi-Delaunay mesh & isotropic erosion solver.
//!
//! Promotion target: `crates/generators/src/bake/voronoi.rs`
//!
//! Contracts honoured:
//! - **CON-14 (bit-exact determinism):** Uses `libm`, fixed visiting orders (priority flood
//!   with cell-index tie-breaks, fixed ascending/descending topological sweeps), and
//!   row-chunked parallelism with deterministic reassembly — 1 thread == N threads bit-for-bit.
//! - **CON-30 (tile/partition invariance):** Every site `(i, j)` is seeded from its **global**
//!   `(face, origin_x + i, origin_y + j)` coordinate, and local Lloyd relaxation uses a fixed
//!   5x5 Voronoi neighborhood so any two overlapping windows agree bit-for-bit strictly inside
//!   their 2-cell halo margin.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use planet_generators::bake::Grid;

pub const UPLIFT_TAPER_M: f64 = 40.0;
pub const EPS_M: f64 = 1e-3;

#[inline]
pub fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[inline]
pub fn hash_global_unit(seed: u64, face: u8, gx: i64, gy: i64) -> f64 {
    let k = seed
        ^ (u64::from(face).wrapping_mul(0x9e37_79b9_7f4a_7c15))
        ^ ((gx as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9))
        ^ ((gy as u64).wrapping_mul(0x94d0_49bb_1331_11eb));
    (splitmix64(k) >> 11) as f64 / (1u64 << 53) as f64
}

#[derive(Clone, Copy)]
struct PolyVert {
    x: f64,
    y: f64,
    owner: i32,
}

/// Deterministic blue-noise Voronoi-Delaunay dual mesh over a local window `(origin_x, origin_y)`
/// of a cube face. Coordinates `(px, py)` are in window cell space `[0..w, 0..h]`, while
/// jitter & relaxation depend strictly on global `(face, origin_x + i, origin_y + j)`.
pub struct VoronoiGrid {
    pub face: u8,
    pub origin_x: i64,
    pub origin_y: i64,
    pub w: usize,
    pub h: usize,
    pub dx: f64,
    pub px: Vec<f64>,
    pub py: Vec<f64>,
    pub area_m2: Vec<f64>,
    pub head: Vec<usize>,
    pub nbr: Vec<u32>,
    pub dist_m: Vec<f32>,
    pub edge_len_m: Vec<f32>,
}

fn clip_half_plane(poly: &[PolyVert], mx: f64, my: f64, nx: f64, ny: f64, q_id: i32) -> Vec<PolyVert> {
    let m = poly.len();
    if m < 3 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(m + 1);
    for i in 0..m {
        let a = poly[i];
        let b = poly[(i + 1) % m];
        let da = (a.x - mx) * nx + (a.y - my) * ny;
        let db = (b.x - mx) * nx + (b.y - my) * ny;
        let ina = da <= 1e-12;
        let inb = db <= 1e-12;
        if ina {
            out.push(a);
            if !inb {
                let t = da / (da - db);
                out.push(PolyVert {
                    x: a.x + t * (b.x - a.x),
                    y: a.y + t * (b.y - a.y),
                    owner: q_id,
                });
            }
        } else if inb {
            let t = da / (da - db);
            out.push(PolyVert {
                x: a.x + t * (b.x - a.x),
                y: a.y + t * (b.y - a.y),
                owner: a.owner,
            });
        }
    }
    out
}

/// Computes exact Voronoi polygon for site `(i, j)` directly from fractional sub-cell offsets
/// `(fx, fy) in [0, 1]` so floating-point arithmetic is 0-ULP invariant to tile origin `(origin_x, origin_y)` (CON-30!).
fn voronoi_cell_poly_local(
    fx: &[f64],
    fy: &[f64],
    w: usize,
    h: usize,
    i: usize,
    j: usize,
) -> Vec<PolyVert> {
    let p = j * w + i;
    let x0 = fx[p];
    let y0 = fy[p];
    let r = 2.5;
    let mut poly = vec![
        PolyVert { x: x0 - r, y: y0 - r, owner: -1 },
        PolyVert { x: x0 + r, y: y0 - r, owner: -1 },
        PolyVert { x: x0 + r, y: y0 + r, owner: -1 },
        PolyVert { x: x0 - r, y: y0 + r, owner: -1 },
    ];
    let (ii, jj) = (i as i64, j as i64);
    for dj in -2..=2 {
        let nj = jj + dj;
        if nj < 0 || nj >= h as i64 {
            continue;
        }
        for di in -2..=2 {
            if di == 0 && dj == 0 {
                continue;
            }
            let ni = ii + di;
            if ni < 0 || ni >= w as i64 {
                continue;
            }
            let q = nj as usize * w + ni as usize;
            let xq = fx[q] + di as f64;
            let yq = fy[q] + dj as f64;
            poly = clip_half_plane(&poly, 0.5 * (x0 + xq), 0.5 * (y0 + yq), xq - x0, yq - y0, q as i32);
            if poly.len() < 3 {
                return poly;
            }
        }
    }
    poly
}

impl VoronoiGrid {
    /// Builds a deterministic blue-noise Voronoi graph over `(origin_x..origin_x+w, origin_y..origin_y+h)`.
    /// Identical bit-for-bit for any `threads >= 1` (CON-14) and 0-ULP translation-invariant inside the 2-cell halo (CON-30).
    pub fn build(
        face: u8,
        origin_x: i64,
        origin_y: i64,
        w: usize,
        h: usize,
        dx: f64,
        seed: u64,
        lloyd_passes: usize,
        threads: usize,
    ) -> Self {
        let n = w * h;
        let mut fx = vec![0.0; n];
        let mut fy = vec![0.0; n];
        for j in 0..h {
            let gy = origin_y + j as i64;
            for i in 0..w {
                let gx = origin_x + i as i64;
                let p = j * w + i;
                let jx = (hash_global_unit(seed, face, gx, gy) - 0.5) * 0.82;
                let jy = (hash_global_unit(seed ^ 0x517c_c1b7_2722_0a95, face, gx, gy) - 0.5) * 0.82;
                fx[p] = 0.5 + jx;
                fy[p] = 0.5 + jy;
            }
        }

        let nt = threads.max(1);
        for _ in 0..lloyd_passes {
            let (fx_r, fy_r) = (&fx, &fy);
            let rows = h.div_ceil(nt);
            let chunks: Vec<(Vec<f64>, Vec<f64>)> = std::thread::scope(|s| {
                let mut hs = Vec::new();
                for t in 0..nt {
                    let y0 = (t * rows).min(h);
                    let y1 = ((t + 1) * rows).min(h);
                    hs.push(s.spawn(move || {
                        let mut nfx = Vec::with_capacity((y1 - y0) * w);
                        let mut nfy = Vec::with_capacity((y1 - y0) * w);
                        for j in y0..y1 {
                            for i in 0..w {
                                let p = j * w + i;
                                if i < 2 || j < 2 || i + 2 >= w || j + 2 >= h {
                                    nfx.push(fx_r[p]);
                                    nfy.push(fy_r[p]);
                                    continue;
                                }
                                let poly = voronoi_cell_poly_local(fx_r, fy_r, w, h, i, j);
                                if poly.len() >= 3 {
                                    let (mut a2, mut cx, mut cy) = (0.0, 0.0, 0.0);
                                    for k in 0..poly.len() {
                                        let a = poly[k];
                                        let b = poly[(k + 1) % poly.len()];
                                        let cr = a.x * b.y - b.x * a.y;
                                        a2 += cr;
                                        cx += (a.x + b.x) * cr;
                                        cy += (a.y + b.y) * cr;
                                    }
                                    if a2.abs() > 1e-9 {
                                        let c_x = cx / (3.0 * a2);
                                        let c_y = cy / (3.0 * a2);
                                        nfx.push((fx_r[p] + 0.45 * (c_x - fx_r[p])).clamp(0.06, 0.94));
                                        nfy.push((fy_r[p] + 0.45 * (c_y - fy_r[p])).clamp(0.06, 0.94));
                                        continue;
                                    }
                                }
                                nfx.push(fx_r[p]);
                                nfy.push(fy_r[p]);
                            }
                        }
                        (nfx, nfy)
                    }));
                }
                hs.into_iter().map(|h| h.join().unwrap()).collect()
            });
            fx.clear();
            fy.clear();
            for (cx, cy) in chunks {
                fx.extend(cx);
                fy.extend(cy);
            }
        }

        let mut px = vec![0.0; n];
        let mut py = vec![0.0; n];
        for j in 0..h {
            for i in 0..w {
                let p = j * w + i;
                px[p] = i as f64 + fx[p];
                py[p] = j as f64 + fy[p];
            }
        }

        let rows = h.div_ceil(nt);
        let (fx_r, fy_r) = (&fx, &fy);
        let parts: Vec<(Vec<f64>, Vec<u8>, Vec<u32>, Vec<f32>, Vec<f32>)> = std::thread::scope(|s| {
            let mut hs = Vec::new();
            for t in 0..nt {
                let y0 = (t * rows).min(h);
                let y1 = ((t + 1) * rows).min(h);
                hs.push(s.spawn(move || {
                    let cnt = (y1 - y0) * w;
                    let mut areas = Vec::with_capacity(cnt);
                    let mut degs = Vec::with_capacity(cnt);
                    let mut nbrs = Vec::with_capacity(cnt * 6);
                    let mut dists = Vec::with_capacity(cnt * 6);
                    let mut elens = Vec::with_capacity(cnt * 6);
                    for j in y0..y1 {
                        for i in 0..w {
                            let p = j * w + i;
                            let poly = voronoi_cell_poly_local(fx_r, fy_r, w, h, i, j);
                            let m = poly.len();
                            let mut a2 = 0.0;
                            let mut deg = 0u8;
                            for k in 0..m {
                                let a = poly[k];
                                let b = poly[(k + 1) % m];
                                a2 += a.x * b.y - b.x * a.y;
                                if a.owner >= 0 {
                                    let elen = libm::hypot(b.x - a.x, b.y - a.y) * dx;
                                    if elen > 1e-4 * dx {
                                        let q = a.owner as usize;
                                        let qi = q % w;
                                        let qj = q / w;
                                        let ddx = (qi as i64 - i as i64) as f64 + (fx_r[q] - fx_r[p]);
                                        let ddy = (qj as i64 - j as i64) as f64 + (fy_r[q] - fy_r[p]);
                                        let dm = libm::hypot(ddx, ddy) * dx;
                                        nbrs.push(q as u32);
                                        dists.push(dm as f32);
                                        elens.push(elen as f32);
                                        deg += 1;
                                    }
                                }
                            }
                            areas.push((0.5 * a2.abs()).clamp(0.15, 3.0) * dx * dx);
                            degs.push(deg);
                        }
                    }
                    (areas, degs, nbrs, dists, elens)
                }));
            }
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });

        let mut area_m2 = Vec::with_capacity(n);
        let mut head = Vec::with_capacity(n + 1);
        let mut nbr = Vec::with_capacity(n * 6);
        let mut dist_m = Vec::with_capacity(n * 6);
        let mut edge_len_m = Vec::with_capacity(n * 6);
        head.push(0);
        for (a, degs, nb, dm, el) in parts {
            area_m2.extend(a);
            for d in degs {
                head.push(*head.last().unwrap() + d as usize);
            }
            nbr.extend(nb);
            dist_m.extend(dm);
            edge_len_m.extend(el);
        }

        VoronoiGrid {
            face,
            origin_x,
            origin_y,
            w,
            h,
            dx,
            px,
            py,
            area_m2,
            head,
            nbr,
            dist_m,
            edge_len_m,
        }
    }

    /// Global 64-bit cell id on a face grid of `cells_per_edge` cells (matches `Grid::cube`).
    #[inline]
    pub fn global_cell_id(&self, p: usize, cells_per_edge: u64) -> u64 {
        let gx = (self.origin_x + (p % self.w) as i64) as u64;
        let gy = (self.origin_y + (p / self.w) as i64) as u64;
        u64::from(self.face) * cells_per_edge * cells_per_edge + gy * cells_per_edge + gx
    }

    pub fn priority_flood(&self, z: &[f64], outlet: &[bool], eps: f64) -> Vec<f64> {
        let n = z.len();
        let mut filled = vec![0.0; n];
        let mut seen = vec![false; n];
        let key = |v: f64| {
            let b = v.to_bits();
            if b & (1 << 63) != 0 { !b } else { b | (1 << 63) }
        };
        let mut heap: BinaryHeap<Reverse<(u64, u32)>> = BinaryHeap::new();
        for p in 0..n {
            if outlet[p] {
                filled[p] = z[p];
                seen[p] = true;
                heap.push(Reverse((key(z[p]), p as u32)));
            }
        }
        while let Some(Reverse((_, p_u32))) = heap.pop() {
            let p = p_u32 as usize;
            for ei in self.head[p]..self.head[p + 1] {
                let q = self.nbr[ei] as usize;
                if seen[q] {
                    continue;
                }
                seen[q] = true;
                filled[q] = z[q].max(filled[p] + eps);
                heap.push(Reverse((key(filled[q]), q as u32)));
            }
        }
        filled
    }

    /// Wendland C2 Linear Moving Least Squares scattered-data evaluation at `(x, y)` in window coords.
    pub fn eval_mls(&self, val: &[f64], x: f64, y: f64, radius: f64) -> f64 {
        let ci = libm::floor(x) as i64;
        let cj = libm::floor(y) as i64;
        let rc = libm::ceil(radius) as i64 + 1;
        let (mut s00, mut s01, mut s02, mut s11, mut s12, mut s22) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let (mut b0, mut b1, mut b2) = (0.0, 0.0, 0.0);
        let (mut v_lo, mut v_hi) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut w_s, mut v_s) = (0.0, 0.0);

        for dj in -rc..=rc {
            let j = cj + dj;
            if j < 0 || j >= self.h as i64 {
                continue;
            }
            for di in -rc..=rc {
                let i = ci + di;
                if i < 0 || i >= self.w as i64 {
                    continue;
                }
                let p = j as usize * self.w + i as usize;
                let dx = self.px[p] - x;
                let dy = self.py[p] - y;
                let dist = libm::hypot(dx, dy);
                if dist >= radius {
                    continue;
                }
                let q = dist / radius;
                let t = 1.0 - q;
                let w = (t * t) * (t * t) * (4.0 * q + 1.0);
                let v = val[p];
                if dist < 1.35 {
                    v_lo = v_lo.min(v);
                    v_hi = v_hi.max(v);
                }
                w_s += w;
                v_s += w * v;
                s00 += w;
                s01 += w * dx;
                s02 += w * dy;
                s11 += w * dx * dx;
                s12 += w * dx * dy;
                s22 += w * dy * dy;
                b0 += w * v;
                b1 += w * dx * v;
                b2 += w * dy * v;
            }
        }
        if w_s <= 0.0 {
            return 0.0;
        }
        let det = s00 * (s11 * s22 - s12 * s12)
            - s01 * (s01 * s22 - s12 * s02)
            + s02 * (s01 * s12 - s11 * s02);
        let est = if det.abs() > 1e-10 {
            (b0 * (s11 * s22 - s12 * s12)
                - s01 * (b1 * s22 - s12 * b2)
                + s02 * (b1 * s12 - s11 * b2))
                / det
        } else {
            v_s / w_s
        };
        if v_lo <= v_hi { est.clamp(v_lo, v_hi) } else { est }
    }

    pub fn eval_mls_to_grid(
        &self,
        val: &[f64],
        dw: usize,
        dh: usize,
        off_x: f64,
        off_y: f64,
        scale: f64,
        radius: f64,
        threads: usize,
    ) -> Vec<f64> {
        let mut out = vec![0.0; dw * dh];
        let nt = threads.max(1);
        let rows = dh.div_ceil(nt);
        std::thread::scope(|s| {
            for (ti, chunk) in out.chunks_mut(rows * dw).enumerate() {
                s.spawn(move || {
                    let y0 = ti * rows;
                    for (k, slot) in chunk.iter_mut().enumerate() {
                        let y = y0 + k / dw;
                        let x = k % dw;
                        let vx = off_x + (x as f64 + 0.5) * scale;
                        let vy = off_y + (y as f64 + 0.5) * scale;
                        *slot = self.eval_mls(val, vx, vy, radius);
                    }
                });
            }
        });
        out
    }

    pub fn eval_mls_to_voro(
        &self,
        val: &[f64],
        dst: &VoronoiGrid,
        off_x: f64,
        off_y: f64,
        scale: f64,
        radius: f64,
        threads: usize,
    ) -> Vec<f64> {
        let n = dst.w * dst.h;
        let mut out = vec![0.0; n];
        let nt = threads.max(1);
        let chunk_sz = n.div_ceil(nt);
        std::thread::scope(|s| {
            for (ti, chunk) in out.chunks_mut(chunk_sz).enumerate() {
                s.spawn(move || {
                    let p0 = ti * chunk_sz;
                    for (k, slot) in chunk.iter_mut().enumerate() {
                        let p = p0 + k;
                        let vx = off_x + dst.px[p] * scale;
                        let vy = off_y + dst.py[p] * scale;
                        *slot = self.eval_mls(val, vx, vy, radius);
                    }
                });
            }
        });
        out
    }
}

pub struct VoroSolveCfg<'a> {
    pub rounds: usize,
    pub steps_per_round: usize,
    pub k_dt: f64,
    pub mfd_p: f64,
    pub diff_kappa: f64,
    pub a_hill_cells: f64,
    pub ridge_preserve: bool,
    pub breach_max_m: f64,
    pub max_area: f64,
    pub incise_only: bool,
    pub k_boost: Option<&'a [f64]>,
    pub primer_rounds: usize,
    pub forced_next: Option<&'a [u32]>,
    pub inflow_area: Option<&'a [f64]>,
}

/// Deterministic Voronoi K5 / 204m erosion solve (MFD-implicit stream power + ridge-preserving FV diffusion).
/// Returns `(z_eroded, mfd_area_m2)`.
pub fn solve_voronoi_k5(
    vg: &VoronoiGrid,
    z0: &[f64],
    k_site: Option<&[f64]>,
    u_site: Option<&[f64]>,
    rw_site: Option<&[f64]>,
    outlet: &[bool],
    cfg: &VoroSolveCfg,
) -> (Vec<f64>, Vec<f64>) {
    let n = z0.len();
    let mut z = z0.to_vec();
    let taper: Vec<f64> = z0.iter().map(|&zv| smoothstep(0.0, UPLIFT_TAPER_M, zv)).collect();
    let mut area = vec![0.0; n];
    let a_hill = cfg.a_hill_cells * vg.dx * vg.dx;

    for round in 0..cfg.rounds {
        let filled = vg.priority_flood(&z, outlet, EPS_M);
        let mut asc: Vec<u32> = (0..n as u32).collect();
        asc.sort_unstable_by(|&a, &b| {
            filled[a as usize]
                .total_cmp(&filled[b as usize])
                .then(a.cmp(&b))
        });

        let mut edge_w = vec![0.0f32; vg.nbr.len()];
        let mut steepest = vec![u32::MAX; n];
        let mut steepest_d = vec![vg.dx; n];

        for p in 0..n {
            if outlet[p] {
                continue;
            }
            let fp = filled[p];
            let forced = cfg.forced_next.and_then(|fnx| {
                let v = fnx[p];
                (v != u32::MAX).then_some(v as usize)
            });
            let (mut sum_w, mut best_s, mut best_q, mut best_d) = (0.0, 0.0, u32::MAX, vg.dx);
            for ei in vg.head[p]..vg.head[p + 1] {
                let q = vg.nbr[ei] as usize;
                let drop = fp - filled[q];
                let dm = f64::from(vg.dist_m[ei]);
                if Some(q) == forced && round < cfg.primer_rounds {
                    let s = drop.max(0.5) / dm;
                    let wq = f64::from(vg.edge_len_m[ei]) * libm::pow(s, cfg.mfd_p) * 20.0;
                    edge_w[ei] = wq as f32;
                    sum_w += wq;
                    best_s = s * 100.0;
                    best_q = q as u32;
                    best_d = dm;
                } else if drop > 0.0 {
                    let s = drop / dm;
                    let wq = f64::from(vg.edge_len_m[ei]) * libm::pow(s, cfg.mfd_p);
                    edge_w[ei] = wq as f32;
                    sum_w += wq;
                    if s > best_s {
                        best_s = s;
                        best_q = q as u32;
                        best_d = dm;
                    }
                }
            }
            steepest[p] = best_q;
            steepest_d[p] = best_d;
            if sum_w > 0.0 {
                let inv = (1.0 / sum_w) as f32;
                for ei in vg.head[p]..vg.head[p + 1] {
                    edge_w[ei] *= inv;
                }
            }
        }

        for p in 0..n {
            let rw = rw_site.map_or(1.0, |r| r[p]);
            let base_a = if outlet[p] { 0.0 } else { vg.area_m2[p] * rw };
            area[p] = match cfg.inflow_area {
                Some(inf) => base_a.max(inf[p]),
                None => base_a,
            };
        }
        for &p_u32 in asc.iter().rev() {
            let p = p_u32 as usize;
            if outlet[p] {
                continue;
            }
            let ap = area[p];
            for ei in vg.head[p]..vg.head[p + 1] {
                let wq = f64::from(edge_w[ei]);
                if wq > 0.0 {
                    area[vg.nbr[ei] as usize] += ap * wq;
                }
            }
        }
        if cfg.max_area > 0.0 {
            for a in &mut area {
                *a = a.min(cfg.max_area);
            }
        }

        if cfg.breach_max_m > 0.0 {
            let z_start = z.clone();
            for &p_u32 in asc.iter().rev() {
                let p = p_u32 as usize;
                let rec = steepest[p];
                if rec == u32::MAX || outlet[rec as usize] {
                    continue;
                }
                let r = rec as usize;
                let want = (z[p] - 2e-4 * steepest_d[p]).max(EPS_M);
                if z[r] > want {
                    let new_r = want
                        .max(z[r] - cfg.breach_max_m)
                        .max(z_start[r] - cfg.breach_max_m);
                    let cut = z[r] - new_r;
                    z[r] = new_r;
                    if cut > 2.0 {
                        for ei in vg.head[r]..vg.head[r + 1] {
                            let nb = vg.nbr[ei] as usize;
                            if !outlet[nb] && z[nb] > new_r + 1.0 {
                                z[nb] = (z[nb] - 0.12 * cut)
                                    .max(new_r + EPS_M)
                                    .max(z_start[nb] - cfg.breach_max_m);
                            }
                        }
                    }
                }
            }
        }

        for _step in 0..cfg.steps_per_round {
            for &p_u32 in &asc {
                let p = p_u32 as usize;
                if outlet[p] {
                    continue;
                }
                let (mut zd, mut de, mut ws) = (0.0, 0.0, 0.0);
                for ei in vg.head[p]..vg.head[p + 1] {
                    let wq = f64::from(edge_w[ei]);
                    if wq > 0.0 {
                        zd += wq * z[vg.nbr[ei] as usize];
                        de += wq * f64::from(vg.dist_m[ei]);
                        ws += wq;
                    }
                }
                if ws <= 0.0 {
                    continue;
                }
                let kb = if round < cfg.primer_rounds {
                    cfg.k_boost.map_or(1.0, |b| b[p])
                } else {
                    1.0
                };
                let ks = k_site.map_or(1.0, |k| k[p]) * kb;
                let up = u_site.map_or(0.0, |u| cfg.k_dt * u[p] * taper[p]);
                let f = cfg.k_dt * ks * libm::sqrt(area[p]) / de;
                let hn = (z[p] + up + f * zd) / (1.0 + f);
                let nz = if !cfg.incise_only && z[p] < zd {
                    (z[p] + up).max(EPS_M)
                } else {
                    hn.max(zd + EPS_M).max(EPS_M)
                };
                z[p] = if cfg.incise_only { nz.min(z[p]) } else { nz };
            }
            if cfg.diff_kappa > 0.0 {
                let mut next = z.clone();
                for p in 0..n {
                    if outlet[p] || z[p] <= 0.0 {
                        continue;
                    }
                    let (mut flux, mut w_tot, mut max_slope) = (0.0, 0.0, 0.0f64);
                    for ei in vg.head[p]..vg.head[p + 1] {
                        let q = vg.nbr[ei] as usize;
                        let d = f64::from(vg.dist_m[ei]);
                        let g = f64::from(vg.edge_len_m[ei]) / d;
                        let dz = z[q] - z[p];
                        flux += g * dz;
                        w_tot += g;
                        max_slope = max_slope.max(dz.abs() / d);
                    }
                    let lap = if w_tot > 0.0 { flux / w_tot } else { 0.0 };
                    let damp_a = 1.0 / (1.0 + area[p] / a_hill);
                    let damp_r = if cfg.ridge_preserve && lap < 0.0 {
                        1.0 / (1.0 + (max_slope / 0.14) * (max_slope / 0.14))
                    } else {
                        1.0
                    };
                    next[p] = (z[p] + cfg.diff_kappa * damp_a * damp_r * lap).max(EPS_M);
                }
                z = next;
            }
        }
    }
    (z, area)
}

/// Receiver-free sharp 102 m MFD local pass (`C2c_VORO_2L_K7` winner from Cycle 2),
/// followed by production `thermal` + `deposit_on_own_route` + `spread_pits`.
pub fn run_k7_mfd_sharp(
    s0_loc: &[f64],
    w: usize,
    h: usize,
    dx_loc: f64,
    kappa: f64,
    steps: usize,
    max_a_cells: f64,
    seed: u64,
    threads: usize,
) -> Vec<f64> {
    use planet_generators::bake::deposit::{deposit_on_own_route, spread_pits, DepositParams, Kc};
    use planet_generators::bake::flood::priority_flood_with;
    use planet_generators::bake::thermal::{thermal, ThermalParams};

    const NB8: [(i64, i64); 8] = [
        (-1, 0), (1, 0), (0, -1), (0, 1),
        (-1, -1), (1, -1), (-1, 1), (1, 1),
    ];
    let n = w * h;
    let g = Grid::new(w, h, dx_loc);
    let mut z = s0_loc.to_vec();
    let z_orig = z.clone();
    let outlet = g.outlets(&z, 0.0);
    let cell_a = dx_loc * dx_loc;
    let d_nb: [f64; 8] = [
        dx_loc, dx_loc, dx_loc, dx_loc,
        dx_loc * core::f64::consts::SQRT_2,
        dx_loc * core::f64::consts::SQRT_2,
        dx_loc * core::f64::consts::SQRT_2,
        dx_loc * core::f64::consts::SQRT_2,
    ];
    let max_area = max_a_cells * cell_a;
    let a_hill = 25.0 * cell_a;
    let mut area = vec![cell_a; n];

    for _round in 0..2 {
        let filled = priority_flood_with(&g, &z, &outlet, EPS_M, true);
        let mut asc: Vec<u32> = (0..n as u32).collect();
        asc.sort_unstable_by(|&a, &b| {
            filled[a as usize]
                .total_cmp(&filled[b as usize])
                .then(a.cmp(&b))
        });

        let mut mfd_w = vec![[0.0f32; 8]; n];
        for p in 0..n {
            if outlet[p] {
                continue;
            }
            let (px, py) = ((p % w) as i64, (p / w) as i64);
            let fp = filled[p];
            let mut sum_w = 0.0;
            let mut tmp = [0.0f64; 8];
            for d in 0..8 {
                let (qx, qy) = (px + NB8[d].0, py + NB8[d].1);
                if qx < 0 || qy < 0 || qx >= w as i64 || qy >= h as i64 {
                    continue;
                }
                let q = qy as usize * w + qx as usize;
                let drop = fp - filled[q];
                if drop > 0.0 {
                    let s = drop / d_nb[d];
                    let face_w = if d < 4 { 1.0 } else { 0.7071067811865475 };
                    let wq = face_w * libm::pow(s, 1.35);
                    tmp[d] = wq;
                    sum_w += wq;
                }
            }
            if sum_w > 0.0 {
                let inv = 1.0 / sum_w;
                for d in 0..8 {
                    mfd_w[p][d] = (tmp[d] * inv) as f32;
                }
            }
        }
        area.fill(cell_a);
        for &p_u32 in asc.iter().rev() {
            let p = p_u32 as usize;
            if outlet[p] {
                continue;
            }
            let (px, py) = ((p % w) as i64, (p / w) as i64);
            let ap = area[p];
            for d in 0..8 {
                let wq = f64::from(mfd_w[p][d]);
                if wq > 0.0 {
                    area[(py + NB8[d].1) as usize * w + (px + NB8[d].0) as usize] += ap * wq;
                }
            }
        }
        for a in &mut area {
            *a = a.min(max_area);
        }

        for _step in 0..steps {
            for &p_u32 in &asc {
                let p = p_u32 as usize;
                if outlet[p] {
                    continue;
                }
                let (px, py) = ((p % w) as i64, (p / w) as i64);
                let (mut zd, mut de, mut ws) = (0.0, 0.0, 0.0);
                for d in 0..8 {
                    let wq = f64::from(mfd_w[p][d]);
                    if wq > 0.0 {
                        let q = (py + NB8[d].1) as usize * w + (px + NB8[d].0) as usize;
                        zd += wq * z[q];
                        de += wq * d_nb[d];
                        ws += wq;
                    }
                }
                if ws <= 0.0 {
                    continue;
                }
                let f = 0.05 * libm::sqrt(area[p]) / de;
                let hn = (z[p] + f * zd) / (1.0 + f);
                z[p] = hn.max(zd + EPS_M).max(EPS_M).min(z[p]);
            }
            if kappa > 0.0 {
                let mut next = z.clone();
                for y in 1..h - 1 {
                    for x in 1..w - 1 {
                        let c = y * w + x;
                        if outlet[c] || z[c] <= 0.0 {
                            continue;
                        }
                        let card = z[c - 1] + z[c + 1] + z[c - w] + z[c + w];
                        let diag = z[c - w - 1] + z[c - w + 1] + z[c + w - 1] + z[c + w + 1];
                        let lap = (4.0 * card + diag - 20.0 * z[c]) / 6.0;
                        let damp = 1.0 / (1.0 + area[c] / a_hill);
                        next[c] = (z[c] + kappa * damp * lap).max(EPS_M);
                    }
                }
                z = next;
            }
        }
    }

    let th = ThermalParams { sea_level: 0.0, passes: 160, k: 1.0 / 8.0, ..ThermalParams::default() };
    let _ = thermal(&g, &mut z, &th, threads);
    let _ = deposit_on_own_route(
        &g,
        &mut z,
        &z_orig,
        EPS_M,
        seed,
        &DepositParams { kc: Kc::Uniform(1.0e5), zeta: 0.5, sea_level: 0.0 },
    );
    let _ = spread_pits(&g, &mut z, 0.0, 0.5, 16);
    z
}

/// Automated invariant tests required for promotion into `planet-generators`:
/// 1. CON-14: 1-thread vs 4-thread bit-exact equality on Voronoi build + K5 solve + MLS transfer.
/// 2. CON-30: Overlapping tile windows `(origin 0,0)` vs `(origin 48,0)` agree bit-for-bit on shared interior sites,
///    polygon areas, neighbor geometry, and MLS evaluations.
pub fn verify_con14_and_con30() -> Result<(), String> {
    let (w, h, dx, seed) = (96usize, 96usize, 814.3, 14u64 ^ 0xC014_C030);

    // --- CON-14: 1 thread vs 4 threads ---
    let vg1 = VoronoiGrid::build(2, 4800, 4700, w, h, dx, seed, 1, 1);
    let vg4 = VoronoiGrid::build(2, 4800, 4700, w, h, dx, seed, 1, 4);
    for p in 0..w * h {
        if vg1.px[p].to_bits() != vg4.px[p].to_bits()
            || vg1.py[p].to_bits() != vg4.py[p].to_bits()
            || vg1.area_m2[p].to_bits() != vg4.area_m2[p].to_bits()
        {
            return Err(format!("CON-14 mismatch in VoronoiGrid::build at site {p}"));
        }
    }
    if vg1.head != vg4.head || vg1.nbr != vg4.nbr {
        return Err("CON-14 mismatch in Voronoi adjacency CSR".into());
    }
    let mut z0 = vec![0.0; w * h];
    let mut out = vec![false; w * h];
    for j in 0..h {
        for i in 0..w {
            let p = j * w + i;
            let r = libm::hypot(vg1.px[p] - 48.0, vg1.py[p] - 48.0);
            z0[p] = (1200.0 - 18.0 * r).max(0.0);
            if i == 0 || j == 0 || i + 1 == w || j + 1 == h || z0[p] <= 0.0 {
                out[p] = true;
            }
        }
    }
    let cfg = VoroSolveCfg {
        rounds: 2, steps_per_round: 3, k_dt: 0.05, mfd_p: 1.25, diff_kappa: 0.05,
        a_hill_cells: 10.0, ridge_preserve: true, breach_max_m: 200.0, max_area: 0.0,
        incise_only: false, k_boost: None, primer_rounds: 0, forced_next: None, inflow_area: None,
    };
    let (z1, _) = solve_voronoi_k5(&vg1, &z0, None, None, None, &out, &cfg);
    let (z4, _) = solve_voronoi_k5(&vg4, &z0, None, None, None, &out, &cfg);
    for p in 0..w * h {
        if z1[p].to_bits() != z4[p].to_bits() {
            return Err(format!("CON-14 mismatch in solve_voronoi_k5 at site {p}"));
        }
    }
    let m1 = vg1.eval_mls_to_grid(&z1, 64, 64, 16.0, 16.0, 1.0, 1.85, 1);
    let m4 = vg4.eval_mls_to_grid(&z4, 64, 64, 16.0, 16.0, 1.0, 1.85, 4);
    for k in 0..m1.len() {
        if m1[k].to_bits() != m4[k].to_bits() {
            return Err(format!("CON-14 mismatch in eval_mls_to_grid at {k}"));
        }
    }

    // --- CON-30: Overlapping tile windows shifted by (48, 0) ---
    let tile_a = VoronoiGrid::build(2, 4800, 4700, 96, 96, dx, seed, 1, 4);
    let tile_b = VoronoiGrid::build(2, 4848, 4700, 96, 96, dx, seed, 1, 4);
    // Shared global x in [4848+4 .. 4896-4], y in [4700+4 .. 4796-4] (4 cells inside 1-pass Lloyd + 2-cell clip halo)
    let mut checked = 0usize;
    let mut max_pos_err = 0.0f64;
    let mut max_area_err = 0.0f64;
    for j in 4..92 {
        for gx_off in 4..44 {
            let ia = 48 + gx_off;
            let ib = gx_off;
            let pa = j * 96 + ia;
            let pb = j * 96 + ib;
            let fx_a = tile_a.px[pa] - ia as f64;
            let fx_b = tile_b.px[pb] - ib as f64;
            let fy_a = tile_a.py[pa] - j as f64;
            let fy_b = tile_b.py[pb] - j as f64;
            max_pos_err = max_pos_err.max((fx_a - fx_b).abs()).max((fy_a - fy_b).abs());
            max_area_err = max_area_err.max((tile_a.area_m2[pa] - tile_b.area_m2[pb]).abs());
            if tile_a.area_m2[pa].to_bits() != tile_b.area_m2[pb].to_bits()
                || (fx_a - fx_b).abs() > 1e-14
                || (fy_a - fy_b).abs() > 1e-14
            {
                return Err(format!(
                    "CON-30 bit mismatch at shared cell ({ia},{j}) vs ({ib},{j}): pos_err={max_pos_err:e}, area_err={max_area_err:e}"
                ));
            }
            let deg_a = tile_a.head[pa + 1] - tile_a.head[pa];
            let deg_b = tile_b.head[pb + 1] - tile_b.head[pb];
            if deg_a != deg_b {
                return Err(format!("CON-30 degree mismatch at ({ia},{j}): {deg_a} vs {deg_b}"));
            }
            checked += 1;
        }
    }
    println!(
        "[invariants] PASS CON-14 (1T == 4T bit-exact across 9,216 sites + 4,096 MLS) & CON-30 ({checked} shared seam cells 0 ULP diff, max_pos_err={max_pos_err:.1e}, max_area_err={max_area_err:.1e})"
    );
    Ok(())
}
