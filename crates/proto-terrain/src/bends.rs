//! Spec v19 Step 7 — Rule 29 Bends of large rivers & curve hand-over to 204 m.
//!
//! Runs ONCE on the shared 814 m domain (Rule 45, never per tile) right after `smooth_courses`:
//! 1. Extracts Horton/trunk reaches for all `>= fixed_river_min_m2` (300 km^2) rivers from the
//!    smoothed 814 m course graph (`pos_smooth`), ordered downstream-to-upstream.
//! 2. Resamples and smooths each reach (`sigma = max(480 m, 3 * W)`), building the smooth
//!    reference valley centerline `C_0`.
//! 3. When `do_bends` (`--bends`) is enabled, evolves reaches `>= bend_min_width_m` (~12 m)
//!    with Howard–Knutson curvature-driven lateral migration (`bend_steps = 220`, upstream memory
//!    `1.4 * W`, rock softness input per Rule 38, slope & valley-wall ridge confinement, belt
//!    half-width cap `<= 5 * W` each side, and bank-to-bank neck cut-offs at `< 1.3 * W`).
//! 4. Moves tributaries attached to a migrated or cut-off parent vertex smoothly along the old
//!    course to reconnect to the active parent (Rule 31).
//! 5. Exports:
//!    - `HandedRiverReach` curves (in global 102 m coordinates) so the 204 m river network keeps
//!      the smooth/bent course instead of re-tracing on 204 m Voronoi cells (Watch #1),
//!    - `BeltSegment` swept meander-belt floor primitives (blended over `2 km` along the valley)
//!      for 204 m floor fixing (Rule 29) and 102 m stored-ground valley cutting (Rule 34),
//!    - Updated `RiverEdge204` segments along the final courses for 204 m fixed beds.

use planet_core::smoothstep;
use planet_generators::bake::inputs::BakeInputs;

use crate::lakes::PreErosionLakes814;
use crate::params::Params;
use crate::voronoi::CompactVoronoi;

/// One sample along a handed-over 814 m smooth/bent river reach (coordinates in global 102 m cells).
#[derive(Clone, Copy, Debug)]
pub struct HandedSample {
    /// Final course x in global 102 m cell-center coordinates (`x814 * 8.0 - 0.5`).
    pub x102: f64,
    /// Final course y in global 102 m cell-center coordinates (`y814 * 8.0 - 0.5`).
    pub y102: f64,
    /// Pre-bend smooth reference centerline x (global 102 m cells).
    pub ref_x102: f64,
    /// Pre-bend smooth reference centerline y (global 102 m cells).
    pub ref_y102: f64,
    /// Monotone 814 m bed elevation (m).
    pub bed_m: f64,
    /// Drainage area (m^2).
    pub area_m2: f64,
    /// Physical discharge (m^3/s).
    pub q_m3s: f64,
    /// Channel width `7.2 * sqrt(Q)` clamped to `[5, 2000]` m.
    pub width_m: f64,
    /// True if this sample sits within a cut-off neck transition (for tight-bend audit exclusion).
    pub near_cutoff: bool,
}

/// One smooth/bent fixed river reach handed from 814 m into 204 m and `rivers.rs`.
#[derive(Clone, Debug)]
pub struct HandedRiverReach {
    pub id: usize,
    /// Index of downstream parent reach in `Bends814Result::reaches`, if this reach joins another.
    pub parent_reach: Option<usize>,
    /// True if this reach migrated enough to carve a widened meander floor (Rule 29 / Rule 30).
    pub has_widened_floor: bool,
    /// Pre-bend smooth valley centerline length (m).
    pub valley_len_m: f64,
    /// Post-bend active river length (m).
    pub river_len_m: f64,
    /// Number of neck cut-offs performed on this reach.
    pub cutoffs: usize,
    /// Final active course samples ordered upstream -> downstream.
    pub pts: Vec<HandedSample>,
}

/// One swept meander-belt floor segment (in global 102 m cells) representing the widened valley
/// floor at bank height (Rule 29 & Rule 34).
#[derive(Clone, Copy, Debug)]
pub struct BeltSegment {
    pub reach_id: usize,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    /// Belt floor half-width at start / end (m).
    pub hw0_m: f64,
    pub hw1_m: f64,
    /// Initial 814 m bank elevation at start / end (m); updated from final `RiverNetwork` z_bank before valley cutting (Rule 2).
    pub zb0_m: f64,
    pub zb1_m: f64,
}

/// Summary diagnostics for Rule 29 bends.
#[derive(Clone, Debug, Default)]
pub struct BendsReport {
    pub reaches_total: usize,
    pub reaches_bent: usize,
    pub cutoffs_total: usize,
    pub belt_segments: usize,
    pub max_belt_hw_m: f64,
    pub mean_sinuosity_bent: f64,
    pub elapsed_s: f64,
}

/// Output of Step 7 bends & curve hand-over on the shared 814 m domain.
#[derive(Clone, Debug)]
pub struct Bends814Result {
    pub reaches: Vec<HandedRiverReach>,
    pub belt_segs: Vec<BeltSegment>,
    pub report: BendsReport,
}

#[inline]
fn width_from_q(q_m3s: f64) -> f64 {
    (7.2 * q_m3s.max(0.0).sqrt()).clamp(5.0, 2000.0)
}

#[inline]
fn bank_h_from_q(q_m3s: f64) -> f64 {
    let depth = (0.35 * q_m3s.max(0.05).powf(0.38)).clamp(1.0, 18.0);
    (0.25 * depth).clamp(0.5, 3.0)
}

#[derive(Clone, Copy)]
struct MigPt {
    x: f64, // meters in local face tangent-cell space (`x102 * cell_m`)
    y: f64,
    rx: f64, // reference centerline C_0 (meters)
    ry: f64,
    z_bed: f64,
    area: f64,
    q: f64,
    w: f64,
    slope: f64,
    rock: f64,
    s: f64,
    near_cutoff: bool,
}

fn recompute_s(pts: &mut [MigPt]) {
    if pts.is_empty() {
        return;
    }
    pts[0].s = 0.0;
    for i in 1..pts.len() {
        pts[i].s = pts[i - 1].s + libm::hypot(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y);
    }
}

/// Signed Menger curvature at interior vertex `i` (positive when bending toward left normal `(-ty, tx)`).
#[inline]
fn signed_curvature(pts: &[MigPt], i: usize) -> f64 {
    if i == 0 || i + 1 >= pts.len() {
        return 0.0;
    }
    let ax = pts[i].x - pts[i - 1].x;
    let ay = pts[i].y - pts[i - 1].y;
    let bx = pts[i + 1].x - pts[i].x;
    let by = pts[i + 1].y - pts[i].y;
    let cx = pts[i + 1].x - pts[i - 1].x;
    let cy = pts[i + 1].y - pts[i - 1].y;
    let la = libm::hypot(ax, ay);
    let lb = libm::hypot(bx, by);
    let lc = libm::hypot(cx, cy);
    let denom = la * lb * lc;
    if denom < 1.0e-6 {
        return 0.0;
    }
    2.0 * (ax * by - ay * bx) / denom
}

/// Left-hand unit normal `(-ty, tx)` at vertex `i` for downstream tangent `(tx, ty)`.
#[inline]
fn left_normal(pts: &[MigPt], i: usize) -> (f64, f64) {
    let i0 = i.saturating_sub(1);
    let i1 = (i + 1).min(pts.len() - 1);
    let tx = pts[i1].x - pts[i0].x;
    let ty = pts[i1].y - pts[i0].y;
    let len = libm::hypot(tx, ty);
    if len > 1.0e-9 {
        (-ty / len, tx / len)
    } else {
        (0.0, 0.0)
    }
}

/// Resamples a `MigPt` polyline to uniform arc-length spacing `target_ds` (endpoints preserved).
fn resample_mig(pts: &[MigPt], target_ds: f64) -> Vec<MigPt> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    let total = pts.last().unwrap().s;
    if total < 1.0e-3 {
        return pts.to_vec();
    }
    let n_seg = (libm::ceil(total / target_ds.max(10.0)) as usize).max(2);
    let mut out = Vec::with_capacity(n_seg + 1);
    let mut src = 0usize;
    for k in 0..=n_seg {
        let s_q = (k as f64 / n_seg as f64) * total;
        while src + 2 < pts.len() && pts[src + 1].s < s_q {
            src += 1;
        }
        let a = pts[src];
        let b = pts[src + 1];
        let seg = (b.s - a.s).max(1.0e-9);
        let t = ((s_q - a.s) / seg).clamp(0.0, 1.0);
        out.push(MigPt {
            x: a.x + t * (b.x - a.x),
            y: a.y + t * (b.y - a.y),
            rx: a.rx + t * (b.rx - a.rx),
            ry: a.ry + t * (b.ry - a.ry),
            z_bed: a.z_bed + t * (b.z_bed - a.z_bed),
            area: a.area + t * (b.area - a.area),
            q: a.q + t * (b.q - a.q),
            w: a.w + t * (b.w - a.w),
            slope: a.slope + t * (b.slope - a.slope),
            rock: a.rock + t * (b.rock - a.rock),
            s: s_q,
            near_cutoff: a.near_cutoff || b.near_cutoff,
        });
    }
    out
}

/// Width-aware Gaussian smoothing along a polyline (endpoints pinned).
fn gaussian_smooth_mig(pts: &mut [MigPt], base_sigma_m: f64, width_mult: f64) {
    let n = pts.len();
    if n < 3 {
        return;
    }
    let orig_x: Vec<f64> = pts.iter().map(|p| p.x).collect();
    let orig_y: Vec<f64> = pts.iter().map(|p| p.y).collect();
    for i in 1..(n - 1) {
        let sig = base_sigma_m.max(width_mult * pts[i].w);
        let win = 2.5 * sig;
        let inv_2s2 = 0.5 / (sig * sig);
        let si = pts[i].s;
        let mut j = i;
        while j > 0 && si - pts[j - 1].s <= win {
            j -= 1;
        }
        let mut sw = 0.0;
        let mut ax = 0.0;
        let mut ay = 0.0;
        while j < n && pts[j].s - si <= win {
            let ds = pts[j].s - si;
            let w = libm::exp(-ds * ds * inv_2s2);
            sw += w;
            ax += w * orig_x[j];
            ay += w * orig_y[j];
            j += 1;
        }
        if sw > 0.0 {
            pts[i].x = ax / sw;
            pts[i].y = ay / sw;
        }
    }
    recompute_s(pts);
}

/// Relax any tight interior bend where `R < min_r_mult * W` (endpoints pinned), preserving larger bends.
fn relax_tight_bends_mig(pts: &mut [MigPt], min_r_mult: f64, passes: usize) {
    let n = pts.len();
    if n < 4 {
        return;
    }
    let mut nx = vec![0.0f64; n];
    let mut ny = vec![0.0f64; n];
    for _ in 0..passes {
        for i in 0..n {
            nx[i] = pts[i].x;
            ny[i] = pts[i].y;
        }
        let mut any = false;
        for i in 1..(n - 1) {
            let k = signed_curvature(pts, i).abs();
            let k_max = 1.0 / (min_r_mult * pts[i].w.max(10.0));
            if k > k_max {
                let blend = ((k - k_max) / k).clamp(0.0, 0.5);
                let mx = 0.5 * (pts[i - 1].x + pts[i + 1].x);
                let my = 0.5 * (pts[i - 1].y + pts[i + 1].y);
                nx[i] = pts[i].x + blend * (mx - pts[i].x);
                ny[i] = pts[i].y + blend * (my - pts[i].y);
                any = true;
            }
        }
        if !any {
            break;
        }
        for i in 1..(n - 1) {
            pts[i].x = nx[i];
            pts[i].y = ny[i];
        }
        recompute_s(pts);
    }
}

/// Single Howard–Knutson lateral migration step on `pts` with wall/ridge/belt/lake confinement.
/// `wall_eval(x_m, y_m, z_bed, w_m, dx_dir, dy_dir, rx_m, ry_m) -> f64` returns `[0, 1]` mobility
/// (0 when blocked by a valley wall, ridge, lake, or box border).
#[allow(clippy::too_many_arguments)]
fn howard_knutson_step<F, G>(
    pts: &mut [MigPt],
    upstream_fade_w: f64,
    max_belt_w: f64,
    min_w: f64,
    mig_rate: f64,
    wall_eval: &F,
    rock_bias_eval: &G,
) where
    F: Fn(f64, f64, f64, f64, f64, f64, f64, f64) -> f64,
    G: Fn(f64, f64, f64, f64, f64) -> f64,
{
    let n = pts.len();
    if n < 5 {
        return;
    }

    // 1. Dimensionless signed curvature `k_dim = W * kappa` with Hickin–Nanson saturation
    //    (peaks around R ~ 3.3 W, stalls for tight R < 2.3 W so bends stay broad rounded U-bends instead of coils/hairpins).
    let mut k_dim = vec![0.0f64; n];
    for i in 1..(n - 1) {
        let kr = (pts[i].w * signed_curvature(pts, i)).clamp(-0.65, 0.65);
        k_dim[i] = kr / (1.0 + (kr / 0.30).powi(2));
    }
    let mut k_tmp = vec![0.0f64; n];
    for _ in 0..3 {
        k_tmp[0] = 0.0;
        k_tmp[n - 1] = 0.0;
        for i in 1..(n - 1) {
            k_tmp[i] = 0.25 * k_dim[i - 1] + 0.5 * k_dim[i] + 0.25 * k_dim[i + 1];
        }
        std::mem::swap(&mut k_dim, &mut k_tmp);
    }

    // 2. Howard–Knutson upstream exponential convolution: `R1 = Omega * k + Gamma * conv_up(k, L_f ~ 1.4 * W)`
    //    With Omega = -1.0, Gamma = 2.5: short kinks (lambda < ~7 W) damp out; natural bends (lambda ~ 10-14 W)
    //    grow outward (along `-n * sign(R1)`) and translate smoothly downstream!
    //    Exact O(N) IIR recurrence: `num[i] = decay * num[i-1] + k_dim[i] * ds`, `den[i] = decay * den[i-1] + ds`.
    const OMEGA: f64 = -1.0;
    const GAMMA: f64 = 2.5;
    let total_s = pts[n - 1].s;

    let mut dx_step = vec![0.0f64; n];
    let mut dy_step = vec![0.0f64; n];
    let mut up_num = 0.0f64;
    let mut up_den = 0.0f64;

    for i in 1..(n - 1) {
        let p = pts[i];
        // Modulate upstream fade gently by local rock softness around `1.4 W` so wavelength varies naturally (Watch #2)
        let lf = (upstream_fade_w * p.w * (0.82 + 0.36 * p.rock.clamp(0.2, 1.8))).max(24.0);
        let ds_prev = (p.s - pts[i - 1].s).max(1.0);
        let decay = libm::exp(-ds_prev / lf);
        up_num = up_num * decay + k_dim[i] * ds_prev;
        up_den = up_den * decay + ds_prev;
        if p.w < min_w * 0.85 {
            continue;
        }
        let k_up = if up_den > 0.0 { up_num / up_den } else { k_dim[i] };
        let r1 = OMEGA * k_dim[i] + GAMMA * k_up;
        let (nx, ny) = left_normal(pts, i);
        // Physical cross-channel lithology softness drift (`rock(left) - rock(right)`):
        // gently nudges straight reaches toward softer ground so bends grow irregularly from real geology (Rule 38, Watch #2).
        let rock_nudge = 0.035 * p.w * rock_bias_eval(p.x, p.y, p.w, nx, ny);
        // Outward bank is `-n` for positive curvature (`R1 > 0` -> move along `-n`)
        let raw_dn = -mig_rate * p.w * r1 + rock_nudge;
        if raw_dn.abs() < 1.0e-5 {
            continue;
        }
        // Clamp per-step displacement for numerical stability
        let max_step = 0.13 * p.w;
        let dn_clamped = raw_dn.clamp(-max_step, max_step);
        let dir_sign = if dn_clamped >= 0.0 { 1.0 } else { -1.0 };
        let mx = dir_sign * nx;
        let my = dir_sign * ny;

        // Mobility factors (Rule 29 & Rule 38):
        // - Width eligibility: smooth onset around `bend_min_width_m` (12 m), calmer on very small streams (Watch #2)
        let w_fac = smoothstep(min_w * 0.9, min_w * 2.0, p.w)
            * (0.45 + 0.55 * smoothstep(min_w, 60.0, p.w));
        // - Slope / gorge suppression: strong meanders on flat/gentle plains (`S < 0.008`), calm in steep mountain gorges (`S > 0.02`)
        let slope_fac = 1.0 / (1.0 + (p.slope / 0.0085).powi(2));
        // - Endpoint pin fade over `max(600 m, 4 W)` so joins, sources, and lake shores stay smooth and connected
        let pin_len = (4.0 * p.w).max(600.0);
        let d_end = p.s.min((total_s - p.s).max(0.0));
        let pin_fac = smoothstep(0.0, pin_len, d_end);
        // - Belt-width cap (`<= max_belt_w * W` from reference centerline `C_0`)
        let off_x = p.x - p.rx;
        let off_y = p.y - p.ry;
        let d_lat = libm::hypot(off_x, off_y);
        let moving_outward_of_belt = off_x * mx + off_y * my > 0.0;
        let belt_cap = max_belt_w * p.w;
        let belt_fac = if moving_outward_of_belt {
            1.0 - smoothstep(0.72 * belt_cap, belt_cap, d_lat)
        } else {
            1.0
        };
        // - Valley wall / ridge / lake confinement (Watch #3)
        let wall_fac = wall_eval(p.x, p.y, p.z_bed, p.w, mx, my, p.rx, p.ry);

        let mob = w_fac * slope_fac * p.rock * pin_fac * belt_fac * wall_fac;
        let mut dn = dn_clamped * mob;

        // Hard belt clamp if stepping past `belt_cap`
        let cand_x = p.x + dn * nx;
        let cand_y = p.y + dn * ny;
        let cand_lat = libm::hypot(cand_x - p.rx, cand_y - p.ry);
        if cand_lat > belt_cap && moving_outward_of_belt {
            let allow = (belt_cap - d_lat).max(0.0);
            dn = dn.signum() * dn.abs().min(allow);
        }

        dx_step[i] = dn * nx;
        dy_step[i] = dn * ny;
    }

    for i in 1..(n - 1) {
        pts[i].x += dx_step[i];
        pts[i].y += dy_step[i];
    }
    recompute_s(pts);
}

/// Checks bank-to-bank self-contact (`d_center - 0.5*(W_i+W_j) < cutoff_bank_w * max(W_i, W_j)`)
/// using an O(N) spatial hash grid and cuts off narrow meander necks, returning removed oxbow loop
/// points (for the swept belt) and cutoff count.
fn apply_neck_cutoffs(pts: &mut Vec<MigPt>, cutoff_bank_w: f64) -> (Vec<(f64, f64, f64)>, usize) {
    let mut oxbow_pts = Vec::new();
    let mut cutoffs = 0usize;
    if pts.len() < 12 {
        return (oxbow_pts, 0);
    }
    let max_w = pts.iter().map(|p| p.w).fold(10.0f64, f64::max);
    let cell = ((cutoff_bank_w + 1.05) * max_w).max(80.0);
    let inv_cell = 1.0 / cell;

    // Loop until no more neck contacts remain (typically 0 or 1 cut-off per call)
    loop {
        let n = pts.len();
        if n < 12 {
            break;
        }
        let mut grid: std::collections::HashMap<(i32, i32), Vec<usize>> =
            std::collections::HashMap::with_capacity(n / 2 + 1);
        for (idx, p) in pts.iter().enumerate() {
            let gx = libm::floor(p.x * inv_cell) as i32;
            let gy = libm::floor(p.y * inv_cell) as i32;
            grid.entry((gx, gy)).or_default().push(idx);
        }
        let mut found: Option<(usize, usize)> = None;
        'outer: for i in 1..(n - 9) {
            let pi = pts[i];
            let gx = libm::floor(pi.x * inv_cell) as i32;
            let gy = libm::floor(pi.y * inv_cell) as i32;
            let mut best_j: Option<usize> = None;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if let Some(bucket) = grid.get(&(gx + dx, gy + dy)) {
                        for &j in bucket {
                            if j < i + 8 || j >= n - 1 {
                                continue;
                            }
                            if let Some(bj) = best_j {
                                if j >= bj {
                                    continue;
                                }
                            }
                            let w_max = pi.w.max(pts[j].w);
                            let arc = pts[j].s - pi.s;
                            if arc < 5.0 * w_max {
                                continue;
                            }
                            let d_center = libm::hypot(pts[j].x - pi.x, pts[j].y - pi.y);
                            let d_banks = d_center - 0.5 * (pi.w + pts[j].w);
                            if d_banks < cutoff_bank_w * w_max {
                                best_j = Some(j);
                            }
                        }
                    }
                }
            }
            if let Some(j) = best_j {
                found = Some((i, j));
                break 'outer;
            }
        }
        let Some((i, j)) = found else {
            break;
        };
        let wi = pts[i].w;
        for p in &pts[(i + 1)..j] {
            oxbow_pts.push((p.x, p.y, p.w));
        }
        pts.drain((i + 1)..j);
        recompute_s(pts);
        let s_cut = pts[i].s;
        let mark_r = (3.5 * wi).max(250.0);
        for p in pts.iter_mut() {
            if (p.s - s_cut).abs() <= mark_r {
                p.near_cutoff = true;
            }
        }
        for _ in 0..4 {
            let lo = i.saturating_sub(3).max(1);
            let hi = (i + 3).min(pts.len().saturating_sub(2));
            if lo <= hi {
                let prev_x: Vec<f64> = pts[lo - 1..=hi + 1].iter().map(|p| p.x).collect();
                let prev_y: Vec<f64> = pts[lo - 1..=hi + 1].iter().map(|p| p.y).collect();
                for k in lo..=hi {
                    let lk = k - (lo - 1);
                    pts[k].x = 0.25 * prev_x[lk - 1] + 0.5 * prev_x[lk] + 0.25 * prev_x[lk + 1];
                    pts[k].y = 0.25 * prev_y[lk - 1] + 0.5 * prev_y[lk] + 0.25 * prev_y[lk + 1];
                }
                recompute_s(pts);
            }
        }
        cutoffs += 1;
    }
    (oxbow_pts, cutoffs)
}

/// Builds smooth/bent fixed river reaches (`>= fixed_river_min_m2`) and swept meander-belt floor
/// primitives on the shared 814 m domain (Spec v19 Rules 29, 31, 34, 38, 45).
#[allow(clippy::too_many_arguments)]
pub fn build_bends_814(
    mesh: &CompactVoronoi,
    inputs: &BakeInputs,
    z_814: &[f64],
    bed_814: &[f64],
    recv: &[i32],
    geo_area: &[f64],
    q_m3s: &[f64],
    outlet: &[bool],
    pre_lakes: Option<&PreErosionLakes814>,
    pos_smooth: &[(f64, f64)],
    cell_m_102: f64,
    params: &Params,
    do_bends: bool,
) -> Bends814Result {
    let t0 = std::time::Instant::now();
    let n = mesh.len();
    let is_lake = |u: usize| pre_lakes.is_some_and(|pl| pl.is_any_lake_cell[u]);
    let min_area = params.fixed_river_min_m2;

    // 1. Identify active `>= 300 km^2` river sites and Horton/trunk main upstream donor
    let mut is_riv = vec![false; n];
    for u in 0..n {
        if !outlet[u] && geo_area[u] >= min_area && !is_lake(u) && recv[u] >= 0 {
            let rv = recv[u] as usize;
            if !is_lake(rv) {
                is_riv[u] = true;
            }
        }
    }
    let mut main_up: Vec<Option<usize>> = vec![None; n];
    for u in 0..n {
        if !is_riv[u] {
            continue;
        }
        let rv = recv[u] as usize;
        if !is_riv[rv] {
            continue;
        }
        let replace = match main_up[rv] {
            None => true,
            Some(prev) => geo_area[u] > geo_area[prev] || (geo_area[u] == geo_area[prev] && u < prev),
        };
        if replace {
            main_up[rv] = Some(u);
        }
    }

    // Trace raw 814 m reaches from headwaters/edge inflows down to mouth, lake, or parent join
    struct Raw814 {
        nodes: Vec<usize>,
        end_node: usize,
        max_area: f64,
    }
    let mut raw: Vec<Raw814> = Vec::new();
    let mut node_to_raw: Vec<Option<(usize, usize)>> = vec![None; n];
    for u in 0..n {
        if !is_riv[u] || main_up[u].is_some() {
            continue;
        }
        let mut nodes = Vec::new();
        let mut cur = u;
        let mut max_a = geo_area[u];
        let rid = raw.len();
        let mut guard = 0usize;
        let end_node;
        loop {
            guard += 1;
            if guard > n {
                end_node = cur;
                break;
            }
            node_to_raw[cur] = Some((rid, nodes.len()));
            nodes.push(cur);
            if geo_area[cur] > max_a {
                max_a = geo_area[cur];
            }
            let r = recv[cur];
            if r < 0 {
                end_node = cur;
                break;
            }
            let rv = r as usize;
            if is_lake(rv) || outlet[rv] || !is_riv[rv] || main_up[rv] != Some(cur) {
                nodes.push(rv);
                end_node = rv;
                break;
            }
            cur = rv;
        }
        if nodes.len() >= 2 {
            raw.push(Raw814 { nodes, end_node, max_area: max_a });
        }
    }

    // Parent links & downstream-to-upstream topological ordering
    let nr = raw.len();
    let mut parent_raw: Vec<Option<usize>> = vec![None; nr];
    for (ri, rr) in raw.iter().enumerate() {
        if let Some((pri, _)) = node_to_raw[rr.end_node] {
            if pri != ri {
                parent_raw[ri] = Some(pri);
            }
        }
    }
    let mut depth = vec![0usize; nr];
    for ri in 0..nr {
        let mut d = 0usize;
        let mut c = parent_raw[ri];
        while let Some(p) = c {
            d += 1;
            if d > nr {
                break;
            }
            c = parent_raw[p];
        }
        depth[ri] = d;
    }
    let mut order: Vec<usize> = (0..nr).collect();
    order.sort_by(|&a, &b| {
        depth[a]
            .cmp(&depth[b])
            .then_with(|| raw[b].max_area.total_cmp(&raw[a].max_area))
            .then_with(|| a.cmp(&b))
    });

    // Pre-sample 814 m terrain height & lake mask onto a fast regular 814 m grid ONCE
    // so `wall_eval` does O(1) bilinear reads instead of 4x MLS solves per point per step!
    let gw = mesh.w;
    let gh = mesh.h;
    let gi0 = mesh.i0 as f64;
    let gj0 = mesh.j0 as f64;
    let mut z814_grid = vec![0.0f32; gw * gh];
    let mut rock_grid = vec![1.0f32; gw * gh];
    let mut lake_grid = vec![0u8; gw * gh];
    let litho = inputs.lithology();
    let rock_strength = params.bend_rock_strength;
    let eval_rock_fac = |u: usize| -> f64 {
        if rock_strength <= 0.0 {
            return 1.0;
        }
        let d = mesh.site_dir(u);
        let hard = litho.hardness(d).clamp(0.0, 1.0);
        let cf = inputs.carve_factor(d).clamp(0.3, 2.5);
        let softness = (1.50 - 0.95 * hard) * (0.65 + 0.35 * cf);
        (1.0 + rock_strength * (softness - 1.0)).clamp(0.20, 1.80)
    };
    let threads = params.threads.max(1);
    if do_bends {
        let z814_f32: Vec<f32> = z_814.iter().map(|&v| v as f32).collect();
        let rows_t = gh.div_ceil(threads).max(1);
        std::thread::scope(|s| {
            for (ci, ((zc, rc), lc)) in z814_grid
                .chunks_mut(rows_t * gw)
                .zip(rock_grid.chunks_mut(rows_t * gw))
                .zip(lake_grid.chunks_mut(rows_t * gw))
                .enumerate()
            {
                let z814_ref = &z814_f32;
                let rock_fn = &eval_rock_fac;
                s.spawn(move || {
                    let y_start = ci * rows_t;
                    let n_rows = zc.len() / gw;
                    for ly in 0..n_rows {
                        let y = y_start + ly;
                        let qy = gj0 + y as f64 + 0.5;
                        let lrow = ly * gw;
                        let grow = y * gw;
                        for x in 0..gw {
                            let qx = gi0 + x as f64 + 0.5;
                            zc[lrow + x] = mesh.eval_mls(z814_ref, qx, qy, 2.4) as f32;
                            rc[lrow + x] = rock_fn(grow + x) as f32;
                            if let Some(pl) = pre_lakes {
                                if pl.is_any_lake_cell[grow + x] {
                                    lc[lrow + x] = 1;
                                }
                            }
                        }
                    }
                });
            }
        });
    }
    let sample_grid_bilin = |grid: &[f32], qx: f64, qy: f64| -> f64 {
        let fx = (qx - gi0 - 0.5).clamp(0.0, (gw - 1) as f64);
        let fy = (qy - gj0 - 0.5).clamp(0.0, (gh - 1) as f64);
        let x0 = (fx.floor() as usize).min(gw - 2);
        let y0 = (fy.floor() as usize).min(gh - 2);
        let tx = (fx - x0 as f64).clamp(0.0, 1.0);
        let ty = (fy - y0 as f64).clamp(0.0, 1.0);
        let z00 = f64::from(grid[y0 * gw + x0]);
        let z10 = f64::from(grid[y0 * gw + x0 + 1]);
        let z01 = f64::from(grid[(y0 + 1) * gw + x0]);
        let z11 = f64::from(grid[(y0 + 1) * gw + x0 + 1]);
        (z00 * (1.0 - tx) + z10 * tx) * (1.0 - ty) + (z01 * (1.0 - tx) + z11 * tx) * ty
    };
    let sample_z814_bilin = |qx: f64, qy: f64| -> f64 { sample_grid_bilin(&z814_grid, qx, qy) };
    let sample_rock_bilin = |qx: f64, qy: f64| -> f64 { sample_grid_bilin(&rock_grid, qx, qy) };
    let sample_lake814 = |qx: f64, qy: f64| -> bool {
        let ix = ((qx - gi0).floor() as isize).clamp(0, gw as isize - 1) as usize;
        let iy = ((qy - gj0).floor() as isize).clamp(0, gh as isize - 1) as usize;
        lake_grid[iy * gw + ix] != 0
    };

    let inv_cell_m = 1.0 / cell_m_102;
    let bx0_m = (mesh.i0 as f64 + 3.0) * 8.0 * cell_m_102;
    let by0_m = (mesh.j0 as f64 + 3.0) * 8.0 * cell_m_102;
    let bx1_m = ((mesh.i0 + mesh.w) as f64 - 3.0) * 8.0 * cell_m_102;
    let by1_m = ((mesh.j0 + mesh.h) as f64 - 3.0) * 8.0 * cell_m_102;

    let rock_bias_eval = |x_m: f64, y_m: f64, w_m: f64, nx: f64, ny: f64| -> f64 {
        if rock_strength <= 0.0 {
            return 0.0;
        }
        let probe = (4.0 * w_m).max(600.0);
        let qxl = ((x_m + probe * nx) * inv_cell_m + 0.5) / 8.0;
        let qyl = ((y_m + probe * ny) * inv_cell_m + 0.5) / 8.0;
        let qxr = ((x_m - probe * nx) * inv_cell_m + 0.5) / 8.0;
        let qyr = ((y_m - probe * ny) * inv_cell_m + 0.5) / 8.0;
        (sample_rock_bilin(qxl, qyl) - sample_rock_bilin(qxr, qyr)).clamp(-1.0, 1.0)
    };

    let wall_eval = |x_m: f64, y_m: f64, z_bed: f64, w_m: f64, mx: f64, my: f64, rx_m: f64, ry_m: f64| -> f64 {
        let d1 = (1.8 * w_m).max(240.0);
        let d2 = (3.5 * w_m).max(480.0);
        let px1 = x_m + d1 * mx;
        let py1 = y_m + d1 * my;
        let px2 = x_m + d2 * mx;
        let py2 = y_m + d2 * my;
        if px1 < bx0_m || px1 > bx1_m || py1 < by0_m || py1 > by1_m {
            return 0.0;
        }
        let to_814 = |xm: f64, ym: f64| -> (f64, f64) {
            let x102 = xm * inv_cell_m;
            let y102 = ym * inv_cell_m;
            ((x102 + 0.5) / 8.0, (y102 + 0.5) / 8.0)
        };
        let (qx0, qy0) = to_814(x_m, y_m);
        let (qx1, qy1) = to_814(px1, py1);
        let (qx2, qy2) = to_814(px2, py2);
        // Never bend into a pre-erosion lake
        if sample_lake814(qx0, qy0) || sample_lake814(qx1, qy1) || sample_lake814(qx2, qy2) {
            return 0.0;
        }
        let (qxr, qyr) = to_814(rx_m, ry_m);
        // Bound reference valley height near the actual river bed `z_bed` so incised canyons
        // (where 814 m MLS sits 30-80 m above the bed) never treat surrounding rims as flat floodplains.
        let z_ref = sample_z814_bilin(qxr, qyr).min(z_bed + 10.0).max(z_bed);
        let z0 = sample_z814_bilin(qx0, qy0);
        let z1 = sample_z814_bilin(qx1, qy1);
        let z2 = sample_z814_bilin(qx2, qy2);
        // Ridge guard along midpoint from reference valley `C_0` to current point
        let (qxm, qym) = to_814(0.5 * (rx_m + px1), 0.5 * (ry_m + py1));
        let zm = sample_z814_bilin(qxm, qym);

        // Measure valley wall height above `z_ref` (and block perched reaches from jumping sideways
        // off a basin rim down into a deep lower depression).
        let h_scale = 8.0 + 0.04 * w_m;
        let h_drop = (z_bed - z0).max(z_bed - z1).max(0.0);
        let h_wall = (z0 - z_ref)
            .max(0.90 * (z1 - z_ref))
            .max(0.55 * (z2 - z_ref))
            .max(0.95 * (zm - z_ref))
            .max(h_drop);
        if h_wall >= 2.2 * h_scale {
            return 0.0;
        }
        let pos = h_wall.max(0.0);
        1.0 / (1.0 + (pos / h_scale).powi(2))
    };

    let mut reaches: Vec<HandedRiverReach> = Vec::with_capacity(nr);
    let mut belt_segs: Vec<BeltSegment> = Vec::new();
    let mut old_to_new: Vec<Option<usize>> = vec![None; nr];
    let mut reaches_bent = 0usize;
    let mut cutoffs_total = 0usize;
    let mut max_belt_hw_m = 0.0f64;
    let mut sinuosity_sum = 0.0f64;

    // Group ordered reaches by topological depth so reaches within the same depth level run in parallel
    // with zero data races and 100% deterministic `1t == 4t` output order.
    let max_depth = depth.iter().copied().max().unwrap_or(0);
    let mut by_depth: Vec<Vec<usize>> = vec![Vec::new(); max_depth + 1];
    for &ri in &order {
        by_depth[depth[ri]].push(ri);
    }

    struct ReachOut {
        ri: usize,
        parent_new: Option<usize>,
        has_widened_floor: bool,
        valley_len_m: f64,
        river_len_m: f64,
        cutoffs: usize,
        max_hw_m: f64,
        pts: Vec<HandedSample>,
        belts: Vec<BeltSegment>,
    }

    for level_ris in &by_depth {
        if level_ris.is_empty() {
            continue;
        }
        let n_lvl = level_ris.len();
        let next_idx = std::sync::atomic::AtomicUsize::new(0);
        let mut results: Vec<Option<ReachOut>> = (0..n_lvl).map(|_| None).collect();
        let reaches_ref = &reaches;
        let old_to_new_ref = &old_to_new;
        let raw_ref = &raw;
        let parent_raw_ref = &parent_raw;
        let wall_ref = &wall_eval;
        let rock_ref = &eval_rock_fac;
        let rock_bias_ref = &rock_bias_eval;

        let process_one = |ri: usize| -> Option<ReachOut> {
            let rr = &raw_ref[ri];
            let mut pts_raw: Vec<MigPt> = Vec::with_capacity(rr.nodes.len());
            let mut max_w = 0.0f64;
            for &u in &rr.nodes {
                let (x8, y8) = pos_smooth[u];
                let x102 = x8 * 8.0 - 0.5;
                let y102 = y8 * 8.0 - 0.5;
                let xm = x102 * cell_m_102;
                let ym = y102 * cell_m_102;
                let q = q_m3s.get(u).copied().unwrap_or(0.0);
                let w = width_from_q(q);
                if w > max_w {
                    max_w = w;
                }
                pts_raw.push(MigPt {
                    x: xm,
                    y: ym,
                    rx: xm,
                    ry: ym,
                    z_bed: bed_814[u],
                    area: geo_area[u],
                    q,
                    w,
                    slope: 0.0,
                    rock: rock_ref(u),
                    s: 0.0,
                    near_cutoff: false,
                });
            }
            recompute_s(&mut pts_raw);

            // Compute smoothed along-valley slope over ~3 km window
            for i in 0..pts_raw.len() {
                let si = pts_raw[i].s;
                let mut i0 = i;
                while i0 > 0 && si - pts_raw[i0].s < 1500.0 {
                    i0 -= 1;
                }
                let mut i1 = i;
                while i1 + 1 < pts_raw.len() && pts_raw[i1].s - si < 1500.0 {
                    i1 += 1;
                }
                let ds = (pts_raw[i1].s - pts_raw[i0].s).max(1.0);
                let dz = (pts_raw[i0].z_bed - pts_raw[i1].z_bed).max(0.0);
                pts_raw[i].slope = dz / ds;
            }

            // If joining an already-processed (possibly bent!) parent reach, connect tail cleanly to the parent's closest point
            // (Rule 31: a stream that joined a moved or cut-off stretch follows the old stretch to the active river).
            let mut parent_new_idx: Option<usize> = None;
            if let Some(pri_old) = parent_raw_ref[ri] {
                if let Some(pri_new) = old_to_new_ref[pri_old] {
                    parent_new_idx = Some(pri_new);
                    let p_pts = &reaches_ref[pri_new].pts;
                    let tail = *pts_raw.last().unwrap();
                    let mut best_j = 0usize;
                    let mut best_d2 = f64::INFINITY;
                    for (j, ps) in p_pts.iter().enumerate() {
                        let px = ps.x102 * cell_m_102;
                        let py = ps.y102 * cell_m_102;
                        let d2 = (px - tail.x).powi(2) + (py - tail.y).powi(2);
                        if d2 < best_d2 {
                            best_d2 = d2;
                            best_j = j;
                        }
                    }
                    let jp = p_pts[best_j];
                    let jx = jp.x102 * cell_m_102;
                    let jy = jp.y102 * cell_m_102;
                    if let Some(last) = pts_raw.last_mut() {
                        let dist = libm::hypot(jx - last.x, jy - last.y);
                        if dist > 40.0 {
                            let mut ext = *last;
                            ext.x = jx;
                            ext.y = jy;
                            ext.rx = jx;
                            ext.ry = jy;
                            ext.z_bed = ext.z_bed.min(jp.bed_m);
                            pts_raw.push(ext);
                        } else {
                            last.x = jx;
                            last.y = jy;
                            last.rx = jx;
                            last.ry = jy;
                        }
                    }
                    recompute_s(&mut pts_raw);
                }
            }

            // Resample to width-appropriate spacing (`ds in [32, 110] m`; exact IIR upstream fade stays accurate at any ds/L_f)
            let med_w = pts_raw[pts_raw.len() / 2].w;
            let ds_m = (0.75 * med_w).clamp(32.0, 110.0);
            let mut pts = resample_mig(&pts_raw, ds_m);
            if pts.len() < 3 {
                return None;
            }

            // Spec v19 starting value: smooth initial course over `max(480 m, 3.5 * W)` -> reference valley centerline `C_0`
            // (removes 814 m Voronoi vertex jitter while keeping real valley curves).
            gaussian_smooth_mig(&mut pts, params.bend_smooth_m, 3.5);
            relax_tight_bends_mig(&mut pts, 2.35, 8);
            for p in &mut pts {
                p.rx = p.x;
                p.ry = p.y;
            }
            let valley_len_m = pts.last().unwrap().s;
            let c0: Vec<(f64, f64, f64, f64, f64)> = pts
                .iter()
                .map(|p| (p.x, p.y, p.w, p.z_bed + bank_h_from_q(p.q), p.s))
                .collect();
            let nc0 = c0.len();
            let mut c0_nx = vec![0.0f64; nc0];
            let mut c0_ny = vec![0.0f64; nc0];
            for k in 0..nc0 {
                let (nx, ny) = left_normal(&pts, k);
                c0_nx[k] = nx;
                c0_ny[k] = ny;
            }

            let mut belt_left = vec![0.0f64; nc0];
            let mut belt_right = vec![0.0f64; nc0];
            let mut reach_cutoffs = 0usize;
            let mut max_excursion_ratio = 0.0f64;

            let record_belt = |samples: &[(f64, f64, f64)], belt_l: &mut [f64], belt_r: &mut [f64]| {
                if nc0 < 2 {
                    return;
                }
                let mut hint = 0usize;
                for &(sx, sy, sw) in samples {
                    let lo = hint.saturating_sub(64);
                    let hi = (hint + 64).min(nc0 - 1);
                    let mut best_k = hint;
                    let mut best_d2 = f64::INFINITY;
                    for k in lo..=hi {
                        let (cx, cy, _, _, _) = c0[k];
                        let d2 = (sx - cx).powi(2) + (sy - cy).powi(2);
                        if d2 < best_d2 {
                            best_d2 = d2;
                            best_k = k;
                        }
                    }
                    let thresh2 = (params.bend_max_belt_w * sw.max(50.0) * 1.5).powi(2);
                    if best_d2 > thresh2 {
                        for (k, &(cx, cy, _, _, _)) in c0.iter().enumerate() {
                            let d2 = (sx - cx).powi(2) + (sy - cy).powi(2);
                            if d2 < best_d2 {
                                best_d2 = d2;
                                best_k = k;
                            }
                        }
                    }
                    hint = best_k;
                    let (cx, cy, cw, _, _) = c0[best_k];
                    let cap = params.bend_max_belt_w * cw.max(sw);
                    if best_d2 > (cap * 1.15).powi(2) {
                        continue;
                    }
                    let signed_lat = (sx - cx) * c0_nx[best_k] + (sy - cy) * c0_ny[best_k];
                    if signed_lat > 0.0 {
                        let v = signed_lat.min(cap);
                        if v > belt_l[best_k] {
                            belt_l[best_k] = v;
                        }
                    } else {
                        let v = (-signed_lat).min(cap);
                        if v > belt_r[best_k] {
                            belt_r[best_k] = v;
                        }
                    }
                }
            };

            if do_bends && max_w >= params.bend_min_width_m && pts.len() >= 10 {
                let n_steps = params.bend_steps;
                let mut active_buf: Vec<(f64, f64, f64)> = Vec::with_capacity(pts.len());
                for step in 0..n_steps {
                    howard_knutson_step(
                        &mut pts,
                        params.bend_upstream_fade_w,
                        params.bend_max_belt_w,
                        params.bend_min_width_m,
                        params.bend_mig_rate,
                        wall_ref,
                        rock_bias_ref,
                    );
                    if step % 6 == 5 || step + 1 == n_steps {
                        let (oxbows, cuts) = apply_neck_cutoffs(&mut pts, params.bend_cutoff_bank_w);
                        if cuts > 0 {
                            reach_cutoffs += cuts;
                            record_belt(&oxbows, &mut belt_left, &mut belt_right);
                        }
                    }
                    if step % 20 == 19 || step + 1 == n_steps {
                        active_buf.clear();
                        for p in &pts {
                            active_buf.push((p.x, p.y, p.w));
                        }
                        record_belt(&active_buf, &mut belt_left, &mut belt_right);
                        pts = resample_mig(&pts, ds_m);
                        if pts.len() < 5 {
                            break;
                        }
                        relax_tight_bends_mig(&mut pts, 2.25, 4);
                    }
                }
                relax_tight_bends_mig(&mut pts, 2.35, 16);
                for p in &pts {
                    let lat = libm::hypot(p.x - p.rx, p.y - p.ry);
                    let r = lat / p.w.max(1.0);
                    if r > max_excursion_ratio {
                        max_excursion_ratio = r;
                    }
                }
            }

            let river_len_m = pts.last().map_or(0.0, |p| p.s);
            let has_widened_floor = do_bends && (max_excursion_ratio > 0.65 || reach_cutoffs > 0);
            let mut local_belts = Vec::new();
            let mut local_max_hw = 0.0f64;

            if has_widened_floor && nc0 >= 3 {
                let blend_sig = 0.45 * params.bend_bank_blend_m;
                let blend_win = params.bend_bank_blend_m;
                let inv_2b2 = 0.5 / (blend_sig * blend_sig);
                let mut bl_s = vec![0.0f64; nc0];
                let mut br_s = vec![0.0f64; nc0];
                for k in 0..nc0 {
                    let sk = c0[k].4;
                    let mut j = k;
                    while j > 0 && sk - c0[j - 1].4 <= blend_win {
                        j -= 1;
                    }
                    let mut sw = 0.0;
                    let mut al = 0.0;
                    let mut ar = 0.0;
                    while j < nc0 && c0[j].4 - sk <= blend_win {
                        let ds = c0[j].4 - sk;
                        let wt = libm::exp(-ds * ds * inv_2b2);
                        sw += wt;
                        al += wt * belt_left[j];
                        ar += wt * belt_right[j];
                        j += 1;
                    }
                    let end_fade = smoothstep(0.0, params.bend_bank_blend_m * 0.5, sk.min(valley_len_m - sk));
                    if sw > 0.0 {
                        let mut vl = (al / sw) * end_fade;
                        let mut vr = (ar / sw) * end_fade;
                        // Taper widened belt cleanly where valley walls rise sharply above `z_ref`
                        // (probing both the belt outer edge `vl + 0.5*cw` and 350 m past it) so a broad
                        // floodplain never punches into an adjacent mountain wall or steep canyon flank.
                        let (cx, cy, cw, zb, _) = c0[k];
                        let qxr = (cx * inv_cell_m + 0.5) / 8.0;
                        let qyr = (cy * inv_cell_m + 0.5) / 8.0;
                        let z_ref = sample_z814_bilin(qxr, qyr).min(zb + 8.0).max(zb);
                        let h_lim = 12.0 + 0.05 * cw;
                        if vl > 0.25 * cw {
                            let d1 = vl + 0.5 * cw;
                            let d2 = d1 + 350.0;
                            let dh1 = (sample_z814_bilin(
                                ((cx + d1 * c0_nx[k]) * inv_cell_m + 0.5) / 8.0,
                                ((cy + d1 * c0_ny[k]) * inv_cell_m + 0.5) / 8.0,
                            ) - z_ref)
                                .max(0.0);
                            let dh2 = (sample_z814_bilin(
                                ((cx + d2 * c0_nx[k]) * inv_cell_m + 0.5) / 8.0,
                                ((cy + d2 * c0_ny[k]) * inv_cell_m + 0.5) / 8.0,
                            ) - z_ref)
                                .max(0.0);
                            let dh = dh1.max(0.55 * dh2);
                            vl *= 1.0 - smoothstep(0.6 * h_lim, 1.5 * h_lim, dh);
                        }
                        if vr > 0.25 * cw {
                            let d1 = vr + 0.5 * cw;
                            let d2 = d1 + 350.0;
                            let dh1 = (sample_z814_bilin(
                                ((cx - d1 * c0_nx[k]) * inv_cell_m + 0.5) / 8.0,
                                ((cy - d1 * c0_ny[k]) * inv_cell_m + 0.5) / 8.0,
                            ) - z_ref)
                                .max(0.0);
                            let dh2 = (sample_z814_bilin(
                                ((cx - d2 * c0_nx[k]) * inv_cell_m + 0.5) / 8.0,
                                ((cy - d2 * c0_ny[k]) * inv_cell_m + 0.5) / 8.0,
                            ) - z_ref)
                                .max(0.0);
                            let dh = dh1.max(0.55 * dh2);
                            vr *= 1.0 - smoothstep(0.6 * h_lim, 1.5 * h_lim, dh);
                        }
                        bl_s[k] = vl;
                        br_s[k] = vr;
                    }
                }
                for k in 0..(nc0 - 1) {
                    let (cx0, cy0, cw0, zb0, _) = c0[k];
                    let (cx1, cy1, cw1, zb1, _) = c0[k + 1];
                    let exc0 = bl_s[k] + br_s[k];
                    let exc1 = bl_s[k + 1] + br_s[k + 1];
                    if exc0 < 0.25 * cw0 && exc1 < 0.25 * cw1 {
                        continue;
                    }
                    let off0 = 0.5 * (bl_s[k] - br_s[k]);
                    let off1 = 0.5 * (bl_s[k + 1] - br_s[k + 1]);
                    let bx0 = (cx0 + off0 * c0_nx[k]) * inv_cell_m;
                    let by0 = (cy0 + off0 * c0_ny[k]) * inv_cell_m;
                    let bx1 = (cx1 + off1 * c0_nx[k + 1]) * inv_cell_m;
                    let by1 = (cy1 + off1 * c0_ny[k + 1]) * inv_cell_m;
                    let hw0 = (0.5 * exc0 + 0.5 * cw0).min((params.bend_max_belt_w + 0.5) * cw0);
                    let hw1 = (0.5 * exc1 + 0.5 * cw1).min((params.bend_max_belt_w + 0.5) * cw1);
                    if hw0 > local_max_hw {
                        local_max_hw = hw0;
                    }
                    if hw1 > local_max_hw {
                        local_max_hw = hw1;
                    }
                    local_belts.push(BeltSegment {
                        reach_id: 0, // assigned deterministically on merge
                        x0: bx0,
                        y0: by0,
                        x1: bx1,
                        y1: by1,
                        hw0_m: hw0,
                        hw1_m: hw1,
                        zb0_m: zb0,
                        zb1_m: zb1,
                    });
                }
            }

            let handed_pts: Vec<HandedSample> = pts
                .iter()
                .map(|p| HandedSample {
                    x102: p.x * inv_cell_m,
                    y102: p.y * inv_cell_m,
                    ref_x102: p.rx * inv_cell_m,
                    ref_y102: p.ry * inv_cell_m,
                    bed_m: p.z_bed,
                    area_m2: p.area,
                    q_m3s: p.q,
                    width_m: p.w,
                    near_cutoff: p.near_cutoff,
                })
                .collect();

            Some(ReachOut {
                ri,
                parent_new: parent_new_idx,
                has_widened_floor,
                valley_len_m,
                river_len_m,
                cutoffs: reach_cutoffs,
                max_hw_m: local_max_hw,
                pts: handed_pts,
                belts: local_belts,
            })
        };

        if threads <= 1 || n_lvl <= 1 {
            for (slot, &ri) in results.iter_mut().zip(level_ris.iter()) {
                *slot = process_one(ri);
            }
        } else {
            let n_workers = threads.min(n_lvl);
            let res_mutex: Vec<std::sync::Mutex<Option<ReachOut>>> =
                (0..n_lvl).map(|_| std::sync::Mutex::new(None)).collect();
            let res_ref = &res_mutex;
            let next_ref = &next_idx;
            std::thread::scope(|s| {
                for _ in 0..n_workers {
                    s.spawn(move || loop {
                        let k = next_ref.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if k >= n_lvl {
                            break;
                        }
                        let out = process_one(level_ris[k]);
                        *res_ref[k].lock().unwrap() = out;
                    });
                }
            });
            for (k, m) in res_mutex.into_iter().enumerate() {
                results[k] = m.into_inner().unwrap();
            }
        }

        for maybe_out in results {
            let Some(out) = maybe_out else {
                continue;
            };
            let new_rid = reaches.len();
            if out.has_widened_floor {
                reaches_bent += 1;
                cutoffs_total += out.cutoffs;
                sinuosity_sum += out.river_len_m / out.valley_len_m.max(1.0);
                if out.max_hw_m > max_belt_hw_m {
                    max_belt_hw_m = out.max_hw_m;
                }
                for mut seg in out.belts {
                    seg.reach_id = new_rid;
                    belt_segs.push(seg);
                }
            }
            old_to_new[out.ri] = Some(new_rid);
            reaches.push(HandedRiverReach {
                id: new_rid,
                parent_reach: out.parent_new,
                has_widened_floor: out.has_widened_floor,
                valley_len_m: out.valley_len_m,
                river_len_m: out.river_len_m,
                cutoffs: out.cutoffs,
                pts: out.pts,
            });
        }
    }

    let report = BendsReport {
        reaches_total: reaches.len(),
        reaches_bent,
        cutoffs_total,
        belt_segments: belt_segs.len(),
        max_belt_hw_m,
        mean_sinuosity_bent: if reaches_bent > 0 {
            sinuosity_sum / reaches_bent as f64
        } else {
            1.0
        },
        elapsed_s: t0.elapsed().as_secs_f64(),
    };

    Bends814Result { reaches, belt_segs, report }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_sine_reach(n: usize, ds: f64, w: f64, amp: f64, wavelength: f64) -> Vec<MigPt> {
        let mut pts = Vec::with_capacity(n);
        for i in 0..n {
            let x = i as f64 * ds;
            let y = amp * libm::sin(2.0 * std::f64::consts::PI * x / wavelength);
            pts.push(MigPt {
                x,
                y,
                rx: x,
                ry: 0.0,
                z_bed: 100.0 - 0.0005 * x,
                area: 2.0e9,
                q: (w / 7.2).powi(2),
                w,
                slope: 0.0005,
                rock: 1.0,
                s: 0.0,
                near_cutoff: false,
            });
        }
        recompute_s(&mut pts);
        pts
    }

    #[test]
    fn howard_knutson_grows_natural_bend_and_caps_belt() {
        let w = 80.0;
        let mut pts = make_sine_reach(180, 50.0, w, 60.0, 11.0 * w);
        let init_max_y = pts.iter().map(|p| p.y.abs()).fold(0.0f64, f64::max);
        let open_wall = |_: f64, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64| 1.0;
        let zero_bias = |_: f64, _: f64, _: f64, _: f64, _: f64| 0.0;

        for step in 0..120 {
            howard_knutson_step(&mut pts, 1.4, 5.0, 12.0, 0.145, &open_wall, &zero_bias);
            let _ = apply_neck_cutoffs(&mut pts, 1.3);
            if step % 12 == 11 {
                pts = resample_mig(&pts, 50.0);
            }
        }
        let final_max_y = pts.iter().map(|p| p.y.abs()).fold(0.0f64, f64::max);
        assert!(final_max_y > init_max_y * 1.4, "bend did not grow: {init_max_y} -> {final_max_y}");
        assert!(final_max_y <= 5.0 * w + 1.0, "belt cap exceeded: {final_max_y} > {}", 5.0 * w);
    }

    #[test]
    fn hard_wall_blocks_migration_completely() {
        let w = 80.0;
        let mut pts = make_sine_reach(120, 50.0, w, 60.0, 11.0 * w);
        let init_max_y = pts.iter().map(|p| p.y.abs()).fold(0.0f64, f64::max);
        let wall_zero = |_: f64, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64| 0.0;
        let zero_bias = |_: f64, _: f64, _: f64, _: f64, _: f64| 0.0;
        for _ in 0..50 {
            howard_knutson_step(&mut pts, 1.4, 5.0, 12.0, 0.145, &wall_zero, &zero_bias);
        }
        let final_max_y = pts.iter().map(|p| p.y.abs()).fold(0.0f64, f64::max);
        assert!(final_max_y <= init_max_y + 1.0e-6, "migrated through hard wall: {init_max_y} -> {final_max_y}");
    }

    #[test]
    fn neck_cutoff_removes_narrow_loop() {
        let w = 60.0;
        // Build an omega-shaped loop whose neck is 1.5 W center-to-center (`0.5 W < 1.3 W` bank-to-bank)
        let mut pts = Vec::new();
        for i in 0..=40 {
            let t = i as f64 / 40.0;
            let (x, y) = if i < 10 {
                (i as f64 * 40.0, 0.0)
            } else if i <= 30 {
                let ang = -0.45 * std::f64::consts::PI + (i - 10) as f64 / 20.0 * (1.9 * std::f64::consts::PI);
                (400.0 + 260.0 * libm::cos(ang), 280.0 + 260.0 * libm::sin(ang))
            } else {
                (400.0 + (i - 30) as f64 * 40.0, 0.0)
            };
            let _ = t;
            pts.push(MigPt {
                x,
                y,
                rx: x,
                ry: 0.0,
                z_bed: 50.0,
                area: 2.0e9,
                q: (w / 7.2f64).powi(2),
                w,
                slope: 0.0005,
                rock: 1.0,
                s: 0.0,
                near_cutoff: false,
            });
        }
        recompute_s(&mut pts);
        let orig_len = pts.len();
        let (oxbow, cuts) = apply_neck_cutoffs(&mut pts, 1.3);
        assert!(cuts >= 1, "expected neck cutoff");
        assert!(!oxbow.is_empty(), "expected saved oxbow belt points");
        assert!(pts.len() < orig_len, "expected loop removed");
    }
}
