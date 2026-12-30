//! Spec v18 Rule 1 & Rule 33 — Analytical valleys cut last into the 102 m stored ground,
//! plus Gate G5 `W1` (network vs stored ground), `W10`, and fitted-river `W8` verification on `08_final_bl`.

use planet_core::smoothstep;

use crate::lakes::{LakeRecord, LakeState};
use crate::params::Params;
use crate::rivers::{ReachStart, RiverNetwork};

/// One river segment cached in global 102 m cell coordinates for fast Rule 1 / Rule 33 queries.
#[derive(Clone, Copy, Debug)]
struct ValleySeg {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    zb0: f64,
    zb1: f64,
    w0: f64,
    w1: f64,
    a0: f64,
    a1: f64,
    ds_m: f64,
    is_lake_outlet: bool,
    is_outlet_near_lake: bool,
    outlet_lake_idx: u32,
}

#[derive(Clone, Debug, Default)]
pub struct ValleyGateReport {
    pub cells_cut: usize,
    pub max_cut_m: f64,
    pub mean_cut_m: f64,
    pub w1_net_up_pct: f64,
    pub w1_net_max_exc_m: f64,
    pub w10_samples_12m: usize,
    pub w10_over_30m: usize,
    pub w10_gorge_exc: usize,
    pub w10_max_excess_m: f64,
    pub w8_len_km: f64,
    pub w8_over_20m_pct: f64,
    pub w8_p99_m: f64,
    pub w8_max_m: f64,
    pub w8_under_5m_pct: f64,
    pub w8_under_max_m: f64,
}

/// C^2 valley wall offset that starts cleanly at `d_m = hw` (Spec v18 line 251: "wall starts at half a width,
/// at least 35 m, rounded over 30 m to each side") with gentle bank slope `s_wall` near the river, then curves
/// smoothly steeper (`+ 0.0035 * lr^2`) so it tangentially meets steep 50-60 deg alpine cliffs without slicing
/// mountains or hitting a step discontinuity at `r_reach_m`.
#[inline]
fn smooth_wall_offset(d_m: f64, hw: f64, r_round: f64, s_wall: f64, _r_reach_m: f64) -> f64 {
    if d_m <= hw {
        return 0.0;
    }
    let u = d_m - hw;
    let lr = if u < 2.0 * r_round {
        (u * u) / (4.0 * r_round)
    } else {
        u - r_round
    };
    s_wall * lr + 0.0035 * lr * lr
}

/// Cuts Rule 33 analytical valleys from `net` into `z102_ground_in` (returns updated `z102_ground`, `z102_water`, `cells_cut`, `max_cut`, `mean_cut`).
/// - Floor lies at bank height `z_bank` (Rule 33).
/// - Uses Rule 1 distance-to-bank weighted river mean (`(1 - e/2500)^2 / (e^2 + 12^2)^2`).
/// - Evaluates exact `3 x 3` sub-cell mean clamped `>= exact_center` (Rule 33: cell mean, never below exact valley).
/// - Never alters kept lake water surfaces and never cuts non-outlet lake shores open (Rule 33 + 120 m shore guard).
#[allow(clippy::too_many_arguments)]
pub fn cut_analytical_valleys_102(
    net: &RiverNetwork,
    lakes: &[LakeRecord],
    z102_ground_in: &[f32],
    z102_water_in: &[f32],
    lake_mask: &[u8],
    lake_owner: &[u32],
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    cell_m: f64,
    params: &Params,
) -> (Vec<f32>, Vec<f32>, usize, f64, f64) {
    let n = w * h;
    let mut z_ground = z102_ground_in.to_vec();
    let mut z_water = z102_water_in.to_vec();
    if net.reaches.is_empty() {
        return (z_ground, z_water, 0, 0.0, 0.0);
    }

    let r_reach_m = params.valley_reach_m; // 800 m (C^2 quadratic wall climbs smoothly above alpine cliffs)
    let r_reach_c = r_reach_m / cell_m;
    let pad_c = libm::ceil(r_reach_c) as f64 + 2.0;

    // Collect river segments overlapping this tile's padded bounding box
    let tx0 = x0 as f64 - pad_c;
    let ty0 = y0 as f64 - pad_c;
    let tx1 = (x0 + w) as f64 + pad_c;
    let ty1 = (y0 + h) as f64 + pad_c;

    let mut segs: Vec<ValleySeg> = Vec::new();
    for r in &net.reaches {
        let outlet_li = match r.start {
            ReachStart::LakeOutlet { lake_idx, .. } => lake_idx as u32,
            _ => u32::MAX,
        };
        let is_outlet_reach = outlet_li != u32::MAX;
        for i in 0..r.pts.len().saturating_sub(1) {
            let a = r.pts[i];
            let b = r.pts[i + 1];
            if a.x102.max(b.x102) < tx0
                || a.x102.min(b.x102) > tx1
                || a.y102.max(b.y102) < ty0
                || a.y102.min(b.y102) > ty1
            {
                continue;
            }
            let ds_m = (b.s_m - a.s_m).max(1.0);
            segs.push(ValleySeg {
                x0: a.x102,
                y0: a.y102,
                x1: b.x102,
                y1: b.y102,
                zb0: a.z_bank,
                zb1: b.z_bank,
                w0: a.width_m,
                w1: b.width_m,
                a0: a.area_m2,
                a1: b.area_m2,
                ds_m,
                is_lake_outlet: is_outlet_reach,
                is_outlet_near_lake: is_outlet_reach && a.s_m < 500.0,
                outlet_lake_idx: outlet_li,
            });
        }
    }
    if segs.is_empty() {
        return (z_ground, z_water, 0, 0.0, 0.0);
    }

    // Build uniform spatial bin index (`bin_c = 6` cells = 612 m) over the padded tile
    let bin_c = 6.0_f64;
    let bx0 = libm::floor(tx0 / bin_c) as isize;
    let by0 = libm::floor(ty0 / bin_c) as isize;
    let bx1 = libm::floor(tx1 / bin_c) as isize;
    let by1 = libm::floor(ty1 / bin_c) as isize;
    let bw = (bx1 - bx0 + 1).max(1) as usize;
    let bh = (by1 - by0 + 1).max(1) as usize;
    let nbins = bw * bh;

    let mut cnt = vec![0u32; nbins];
    for sg in &segs {
        let sx0 = (libm::floor(sg.x0.min(sg.x1) / bin_c) as isize - bx0).clamp(0, bw as isize - 1) as usize;
        let sx1 = (libm::floor(sg.x0.max(sg.x1) / bin_c) as isize - bx0).clamp(0, bw as isize - 1) as usize;
        let sy0 = (libm::floor(sg.y0.min(sg.y1) / bin_c) as isize - by0).clamp(0, bh as isize - 1) as usize;
        let sy1 = (libm::floor(sg.y0.max(sg.y1) / bin_c) as isize - by0).clamp(0, bh as isize - 1) as usize;
        for by in sy0..=sy1 {
            for bx in sx0..=sx1 {
                cnt[by * bw + bx] += 1;
            }
        }
    }
    let mut bin_off = vec![0u32; nbins + 1];
    for b in 0..nbins {
        bin_off[b + 1] = bin_off[b] + cnt[b];
    }
    let mut bin_idx = vec![0u32; bin_off[nbins] as usize];
    let mut cur = bin_off[..nbins].to_vec();
    for (i, sg) in segs.iter().enumerate() {
        let sx0 = (libm::floor(sg.x0.min(sg.x1) / bin_c) as isize - bx0).clamp(0, bw as isize - 1) as usize;
        let sx1 = (libm::floor(sg.x0.max(sg.x1) / bin_c) as isize - bx0).clamp(0, bw as isize - 1) as usize;
        let sy0 = (libm::floor(sg.y0.min(sg.y1) / bin_c) as isize - by0).clamp(0, bh as isize - 1) as usize;
        let sy1 = (libm::floor(sg.y0.max(sg.y1) / bin_c) as isize - by0).clamp(0, bh as isize - 1) as usize;
        for by in sy0..=sy1 {
            for bx in sx0..=sx1 {
                let b = by * bw + bx;
                bin_idx[cur[b] as usize] = i as u32;
                cur[b] += 1;
            }
        }
    }

    // Build per-pixel non-outlet lake shore protection (`Rule 33: shores are not cut open`; Spec v18 line 254: 120 m shore)
    let mut shore_floor_m = vec![f64::NEG_INFINITY; n];
    let mut shore_owner = vec![u32::MAX; n];
    if !lakes.is_empty() {
        for p in 0..n {
            if lake_mask[p] == 0 || lake_owner[p] == u32::MAX {
                continue;
            }
            let li = lake_owner[p] as usize;
            if li >= lakes.len() || lakes[li].state == LakeState::Dry {
                continue;
            }
            let lvl = lakes[li].level_m;
            let spx = lakes[li].spill_pos.0 * 2.0 - 0.5 - x0 as f64;
            let spy = lakes[li].spill_pos.1 * 2.0 - 0.5 - y0 as f64;
            let x = p % w;
            let y = p / w;
            for oy in -2isize..=2 {
                let ny = y as isize + oy;
                if ny < 0 || ny >= h as isize {
                    continue;
                }
                for ox in -2isize..=2 {
                    let nx = x as isize + ox;
                    if nx < 0 || nx >= w as isize {
                        continue;
                    }
                    let np = ny as usize * w + nx as usize;
                    if lake_mask[np] != 0 {
                        continue;
                    }
                    if lakes[li].state == LakeState::Open && libm::hypot(nx as f64 - spx, ny as f64 - spy) <= 4.0 {
                        continue;
                    }
                    if lvl + 0.15 > shore_floor_m[np] {
                        shore_floor_m[np] = lvl + 0.15;
                        shore_owner[np] = li as u32;
                    }
                }
            }
        }
        // Explicitly keep every open-lake outlet channel corridor (`s_m < 500 m`) unblocked strictly for its own lake
        for sg in &segs {
            if !sg.is_outlet_near_lake || (sg.outlet_lake_idx as usize) >= lakes.len() {
                continue;
            }
            let lk = &lakes[sg.outlet_lake_idx as usize];
            let spx = lk.spill_pos.0 * 2.0 - 0.5 - x0 as f64;
            let spy = lk.spill_pos.1 * 2.0 - 0.5 - y0 as f64;
            let lx0 = (sg.x0.min(sg.x1) - x0 as f64 - 2.0).floor() as isize;
            let lx1 = (sg.x0.max(sg.x1) - x0 as f64 + 2.0).ceil() as isize;
            let ly0 = (sg.y0.min(sg.y1) - y0 as f64 - 2.0).floor() as isize;
            let ly1 = (sg.y0.max(sg.y1) - y0 as f64 + 2.0).ceil() as isize;
            for ly in ly0.max(0)..=ly1.min(h as isize - 1) {
                for lx in lx0.max(0)..=lx1.min(w as isize - 1) {
                    let np = ly as usize * w + lx as usize;
                    if shore_owner[np] != sg.outlet_lake_idx {
                        continue;
                    }
                    if libm::hypot(lx as f64 - spx, ly as f64 - spy) > 4.5 {
                        continue;
                    }
                    let gx = (x0 + lx as usize) as f64;
                    let gy = (y0 + ly as usize) as f64;
                    let vx = sg.x1 - sg.x0;
                    let vy = sg.y1 - sg.y0;
                    let len2 = vx * vx + vy * vy;
                    let t = if len2 > 1e-12 {
                        (((gx - sg.x0) * vx + (gy - sg.y0) * vy) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let d_c = libm::hypot(gx - (sg.x0 + t * vx), gy - (sg.y0 + t * vy));
                    if d_c <= 2.0 {
                        shore_floor_m[np] = f64::NEG_INFINITY;
                    }
                }
            }
        }
    }

    // Active bins within `r_reach` of at least one river segment
    let r_bins = libm::ceil(r_reach_c / bin_c) as isize;
    let mut active_bin = vec![false; nbins];
    for by in 0..bh {
        for bx in 0..bw {
            if cnt[by * bw + bx] > 0 {
                let y_lo = (by as isize - r_bins).max(0) as usize;
                let y_hi = (by as isize + r_bins).min(bh as isize - 1) as usize;
                let x_lo = (bx as isize - r_bins).max(0) as usize;
                let x_hi = (bx as isize + r_bins).min(bw as isize - 1) as usize;
                for ay in y_lo..=y_hi {
                    for ax in x_lo..=x_hi {
                        active_bin[ay * bw + ax] = true;
                    }
                }
            }
        }
    }

    let s_wall = params.valley_wall_slope; // 0.45 (~24 deg lower bank, steepening quadratically)
    let r_round = params.valley_foot_round_m; // 30.0 m (Spec v18 line 251)
    let r_reach2_m = r_reach_m * r_reach_m;
    let r_prefilter2_m = (r_reach_m + 120.0) * (r_reach_m + 120.0);
    let inv_2500 = 1.0 / 2500.0;
    let min_area_full_foot = params.metric_river_min_m2; // 200 km^2 rivers get Spec v18 35 m foot even in arid regions
    let threads = params.threads.max(1);
    let rows_t = h.div_ceil(threads).max(1);

    let segs_ref = &segs;
    let bin_off_ref = &bin_off;
    let bin_idx_ref = &bin_idx;
    let active_bin_ref = &active_bin;
    let shore_ref = &shore_floor_m;

    let mut cut_counts = vec![0usize; threads];
    let mut cut_sums = vec![0.0f64; threads];
    let mut cut_maxs = vec![0.0f64; threads];

    // Exact Rule 1 + Rule 33 valley elevation at one point `(gx, gy)` in global 102 m cell coordinates
    let eval_valley_pt = |gx: f64, gy: f64, cand: &[u32]| -> f64 {
        let mut sum_w = 0.0f64;
        let mut sum_zb = 0.0f64;
        let mut min_wall_offset = f64::INFINITY;
        let mut min_raw_valley = f64::INFINITY;

        for &si in cand {
            let sg = &segs_ref[si as usize];
            let vx = sg.x1 - sg.x0;
            let vy = sg.y1 - sg.y0;
            let len2 = vx * vx + vy * vy;
            let t = if len2 > 1e-12 {
                (((gx - sg.x0) * vx + (gy - sg.y0) * vy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let dx_m = (gx - (sg.x0 + t * vx)) * cell_m;
            let dy_m = (gy - (sg.y0 + t * vy)) * cell_m;
            let d2_m = dx_m * dx_m + dy_m * dy_m;
            if d2_m >= r_reach2_m {
                continue;
            }
            let d_m = d2_m.sqrt();
            let w_m = sg.w0 + t * (sg.w1 - sg.w0);
            let a_m2 = sg.a0 + t * (sg.a1 - sg.a0);
            let zb = sg.zb0 + t * (sg.zb1 - sg.zb0);

            // Rule 1 distance to bank (`e = 0` inside channel) and exact Spec v18 line 250 weight
            let e_m = (d_m - 0.5 * w_m).max(0.0);
            let f_reach = (1.0 - e_m * inv_2500).max(0.0);
            if f_reach > 0.0 {
                let denom = e_m * e_m + 144.0;
                let wt = sg.ds_m * (f_reach * f_reach) / (denom * denom);
                sum_w += wt;
                sum_zb += wt * zb;
            }

            // Spec v18 line 251: wall starts at half a width, at least 35 m for >= 12 m rivers, >= 200 km^2 rivers,
            // and open lake outlets; scales cleanly down to 16 m for small steep headwater streams (no ledge).
            let min_foot = if sg.is_lake_outlet || a_m2 >= min_area_full_foot {
                35.0
            } else {
                16.0 + 19.0 * smoothstep(5.0, 12.0, w_m)
            };
            let hw = (0.5 * w_m).max(min_foot);
            let wall_off = smooth_wall_offset(d_m, hw, r_round, s_wall, r_reach_m);
            if wall_off < min_wall_offset {
                min_wall_offset = wall_off;
            }
            let raw_v = zb + wall_off;
            if raw_v < min_raw_valley {
                min_raw_valley = raw_v;
            }
        }

        if !min_wall_offset.is_finite() || sum_w <= 0.0 {
            return f64::INFINITY;
        }
        let z_bank_mean = sum_zb / sum_w;
        (z_bank_mean + min_wall_offset).min(min_raw_valley + 0.5)
    };

    std::thread::scope(|s| {
        for (ti, (((zg_chunk, zw_chunk), (cc, cs)), cm)) in z_ground
            .chunks_mut(rows_t * w)
            .zip(z_water.chunks_mut(rows_t * w))
            .zip(cut_counts.iter_mut().zip(cut_sums.iter_mut()))
            .zip(cut_maxs.iter_mut())
            .enumerate()
        {
            let eval_ref = &eval_valley_pt;
            s.spawn(move || {
                let y_start = ti * rows_t;
                let n_rows = zg_chunk.len() / w;
                let mut near_cand: Vec<u32> = Vec::with_capacity(64);
                let mut seen_mark: Vec<u32> = vec![0u32; segs_ref.len()];
                let mut stamp: u32 = 0;

                for dy in 0..n_rows {
                    let ly = y_start + dy;
                    let gy_c = (y0 + ly) as f64;
                    let by_c = (libm::floor(gy_c / bin_c) as isize - by0).clamp(0, bh as isize - 1) as usize;
                    let row = dy * w;
                    let global_row = ly * w;

                    for lx in 0..w {
                        let p_glob = global_row + lx;
                        if lake_mask[p_glob] != 0 {
                            continue;
                        }
                        let gx_c = (x0 + lx) as f64;
                        let bx_c = (libm::floor(gx_c / bin_c) as isize - bx0).clamp(0, bw as isize - 1) as usize;
                        if !active_bin_ref[by_c * bw + bx_c] {
                            continue;
                        }

                        let z_orig = f64::from(zg_chunk[row + lx]);

                        // Gather and pre-filter unique segments within `r_reach + 120 m` of cell center
                        near_cand.clear();
                        stamp = stamp.wrapping_add(1);
                        if stamp == 0 {
                            seen_mark.fill(0);
                            stamp = 1;
                        }
                        let y_lo = (by_c as isize - r_bins).max(0) as usize;
                        let y_hi = (by_c as isize + r_bins).min(bh as isize - 1) as usize;
                        let x_lo = (bx_c as isize - r_bins).max(0) as usize;
                        let x_hi = (bx_c as isize + r_bins).min(bw as isize - 1) as usize;
                        for ay in y_lo..=y_hi {
                            let arow = ay * bw;
                            for ax in x_lo..=x_hi {
                                let b = arow + ax;
                                let s0 = bin_off_ref[b] as usize;
                                let s1 = bin_off_ref[b + 1] as usize;
                                for &si in &bin_idx_ref[s0..s1] {
                                    if seen_mark[si as usize] != stamp {
                                        seen_mark[si as usize] = stamp;
                                        let sg = &segs_ref[si as usize];
                                        let mx = 0.5 * (sg.x0 + sg.x1);
                                        let my = 0.5 * (sg.y0 + sg.y1);
                                        let dx_m = (gx_c - mx) * cell_m;
                                        let dy_m = (gy_c - my) * cell_m;
                                        if dx_m * dx_m + dy_m * dy_m <= r_prefilter2_m {
                                            near_cand.push(si);
                                        }
                                    }
                                }
                            }
                        }
                        if near_cand.is_empty() {
                            continue;
                        }

                        // Quick center check before 3x3 quadrature
                        let z_center = eval_ref(gx_c, gy_c, &near_cand);
                        if !z_center.is_finite() || z_center > z_orig + 35.0 {
                            continue;
                        }

                        // Rule 33: 3x3 sub-cell mean, clamped never below exact valley at center
                        let mut sum_v = 0.0f64;
                        for sy in 0..3 {
                            let qy = gy_c + (sy as f64 - 1.0) / 3.0;
                            for sx in 0..3 {
                                let qx = gx_c + (sx as f64 - 1.0) / 3.0;
                                let v = eval_ref(qx, qy, &near_cand);
                                if v.is_finite() {
                                    sum_v += v.min(z_orig);
                                } else {
                                    sum_v += z_orig;
                                }
                            }
                        }
                        let mut z_cut = (sum_v / 9.0).max(z_center);

                        // Rule 33: never cut non-outlet lake shores open!
                        let s_fl = shore_ref[p_glob];
                        if s_fl.is_finite() && z_cut < s_fl {
                            z_cut = s_fl;
                        }
                        if z_cut < 0.01 && z_orig > 0.0 {
                            z_cut = 0.01;
                        }

                        if z_cut < z_orig {
                            let dz = z_orig - z_cut;
                            zg_chunk[row + lx] = z_cut as f32;
                            zw_chunk[row + lx] = z_cut as f32;
                            *cc += 1;
                            *cs += dz;
                            if dz > *cm {
                                *cm = dz;
                            }
                        }
                    }
                }
            });
        }
    });

    let total_cut: usize = cut_counts.iter().sum();
    let sum_cut: f64 = cut_sums.iter().sum();
    let max_cut: f64 = cut_maxs.into_iter().fold(0.0, f64::max);
    let mean_cut = if total_cut > 0 { sum_cut / total_cut as f64 } else { 0.0 };
    (z_ground, z_water, total_cut, max_cut, mean_cut)
}

/// Evaluates Gate G5 checks on stored `08_final_bl`:
/// - `W1` (network vs stored ground: `%` of `>= 200 km^2` non-lake river length where `final_bl > z_water + 5 m`),
/// - `W10` (ground `> 30 m` across `>= 12 m` rivers in stored ground, outside lakes),
/// - `W8` (fitted `>= 200 km^2` rivers `> 20 m` above low ground within `600 m` nearest to that sample without `5 m` barrier, `3 km` edge excluded).
#[allow(clippy::too_many_arguments)]
pub fn measure_w8_w10_on_store(
    net: &RiverNetwork,
    final_bl: &[f32],
    lake_mask: &[u8],
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    cell_m: f64,
    min_area_w8_m2: f64,
    cells_cut: usize,
    max_cut_m: f64,
    mean_cut_m: f64,
) -> ValleyGateReport {
    let margin_px = (3000.0 / cell_m).ceil() as isize; // 3 km box border excluded (W8)
    let r_w8_px = (600.0 / cell_m).ceil() as isize; // 600 m search radius (W8)

    // W1 on fitted river network (>= 200 km^2)
    let mut w1_total_m = 0.0f64;
    let mut w1_up_m = 0.0f64;
    let mut w1_max_exc = 0.0f64;

    // W10: >= 12 m wide rivers in stored ground outside lakes
    let mut w10_samples = 0usize;
    let mut w10_over_30m = 0usize;
    let mut w10_gorge_exc = 0usize;
    let mut w10_max_exc = 0.0f64;

    // W8: >= 200 km^2 rivers
    let mut w8_total_m = 0.0f64;
    let mut w8_over_20_m = 0.0f64;
    let mut w8_under_5_m = 0.0f64;
    let mut w8_vals: Vec<f64> = Vec::new();
    let mut w8_max_m = f64::NEG_INFINITY;
    let mut w8_under_max = f64::NEG_INFINITY;

    let sample_bl = |fx: f64, fy: f64| -> f64 {
        let x = fx.clamp(0.0, (w - 1) as f64);
        let y = fy.clamp(0.0, (h - 1) as f64);
        let ix = (x.floor() as usize).min(w - 2);
        let iy = (y.floor() as usize).min(h - 2);
        let tx = x - ix as f64;
        let ty = y - iy as f64;
        let z00 = f64::from(final_bl[iy * w + ix]);
        let z10 = f64::from(final_bl[iy * w + ix + 1]);
        let z01 = f64::from(final_bl[(iy + 1) * w + ix]);
        let z11 = f64::from(final_bl[(iy + 1) * w + ix + 1]);
        (z00 * (1.0 - tx) + z10 * tx) * (1.0 - ty) + (z01 * (1.0 - tx) + z11 * tx) * ty
    };

    // Spatial bin grid of ALL >= 200 km^2 river samples `(lx, ly, ri, sample_i)` for exact O(1) W8 nearest-river check
    let w8_bin = 8usize;
    let gw = w.div_ceil(w8_bin);
    let gh = h.div_ceil(w8_bin);
    let mut r_grid: Vec<Vec<(f64, f64, usize, usize)>> = vec![Vec::new(); gw * gh];
    for (ri, r) in net.reaches.iter().enumerate() {
        for (si, p) in r.pts.iter().enumerate() {
            if p.area_m2 >= min_area_w8_m2 {
                let lx = p.x102 - x0 as f64;
                let ly = p.y102 - y0 as f64;
                if lx >= 0.0 && ly >= 0.0 && lx < w as f64 && ly < h as f64 {
                    let bx = ((lx as usize) / w8_bin).min(gw - 1);
                    let by = ((ly as usize) / w8_bin).min(gh - 1);
                    r_grid[by * gw + bx].push((lx, ly, ri, si));
                }
            }
        }
    }

    for (ri, r) in net.reaches.iter().enumerate() {
        for i in 0..r.pts.len() {
            let p = r.pts[i];
            let lx = p.x102 - x0 as f64;
            let ly = p.y102 - y0 as f64;
            let ix = libm::round(lx) as isize;
            let iy = libm::round(ly) as isize;
            if ix < 0 || iy < 0 || ix >= w as isize || iy >= h as isize {
                continue;
            }
            let pidx = iy as usize * w + ix as usize;
            if lake_mask[pidx] != 0 {
                continue;
            }
            let z_here = sample_bl(lx, ly);

            // W1 (network vs stored ground, 5 m tol) on all >= 200 km^2 rivers inside tile
            if p.area_m2 >= min_area_w8_m2 {
                let ds_m = if i + 1 < r.pts.len() {
                    r.pts[i + 1].s_m - p.s_m
                } else if i > 0 {
                    p.s_m - r.pts[i - 1].s_m
                } else {
                    50.0
                };
                w1_total_m += ds_m;
                let exc = z_here - p.z_water;
                if exc > w1_max_exc {
                    w1_max_exc = exc;
                }
                if exc > 5.0 {
                    w1_up_m += ds_m;
                }
            }

            if ix < margin_px || iy < margin_px || ix >= w as isize - margin_px || iy >= h as isize - margin_px {
                continue;
            }

            // W10 check
            if p.width_m >= 12.0 {
                w10_samples += 1;
                let exc = z_here - p.z_water;
                if exc > w10_max_exc {
                    w10_max_exc = exc;
                }
                if exc > 30.0 {
                    let z_l = f64::from(final_bl[iy as usize * w + (ix as usize).saturating_sub(1)]);
                    let z_r = f64::from(final_bl[iy as usize * w + (ix as usize + 1).min(w - 1)]);
                    let z_u = f64::from(final_bl[(iy as usize).saturating_sub(1) * w + ix as usize]);
                    let z_d = f64::from(final_bl[(iy as usize + 1).min(h - 1) * w + ix as usize]);
                    let wall_grad = ((z_l - z_here)
                        .abs()
                        .max((z_r - z_here).abs())
                        .max((z_u - z_here).abs())
                        .max((z_d - z_here).abs()))
                        / cell_m;
                    if wall_grad > 0.6 {
                        w10_gorge_exc += 1;
                    } else {
                        w10_over_30m += 1;
                    }
                }
            }

            // W8 check on >= 200 km^2 rivers (sample every ~2 points = ~100 m)
            if p.area_m2 >= min_area_w8_m2 && i % 2 == 0 {
                let ds_m = if i + 1 < r.pts.len() {
                    (r.pts[i + 1].s_m - p.s_m) * 2.0
                } else if i > 0 {
                    (p.s_m - r.pts[i - 1].s_m) * 2.0
                } else {
                    100.0
                };
                w8_total_m += ds_m;
                let under = p.z_water - z_here;
                if under > w8_under_max {
                    w8_under_max = under;
                }
                if under > 5.0 {
                    w8_under_5_m += ds_m;
                }

                // Scan within 600 m for lowest ground nearest to THIS river sample without a 5 m barrier
                let mut max_drop = f64::NEG_INFINITY;
                for oy in -r_w8_px..=r_w8_px {
                    let ny = iy + oy;
                    if ny < 0 || ny >= h as isize {
                        continue;
                    }
                    for ox in -r_w8_px..=r_w8_px {
                        let nx = ix + ox;
                        if nx < 0 || nx >= w as isize {
                            continue;
                        }
                        let dist_m = libm::hypot(ox as f64, oy as f64) * cell_m;
                        if dist_m > 600.0 {
                            continue;
                        }
                        let np = ny as usize * w + nx as usize;
                        if lake_mask[np] != 0 {
                            continue;
                        }
                        let zn = f64::from(final_bl[np]);
                        let drop = p.z_water - zn;
                        if drop <= max_drop {
                            continue;
                        }
                        // Check straight ray from (ix, iy) to (nx, ny) for a 5 m barrier above p.z_water
                        let steps = ox.abs().max(oy.abs()).max(1);
                        let mut blocked = false;
                        for st in 1..steps {
                            let sx = (ix as f64 + ox as f64 * st as f64 / steps as f64).round() as usize;
                            let sy = (iy as f64 + oy as f64 * st as f64 / steps as f64).round() as usize;
                            if f64::from(final_bl[sy * w + sx]) > p.z_water + 5.0 {
                                blocked = true;
                                break;
                            }
                        }
                        if blocked {
                            continue;
                        }
                        // Exact W8 nearest-sample check: reject if `(nx, ny)` is strictly closer to
                        // another river reach OR a downstream/upstream sample (`|j - i| > 2`) of this same river!
                        let closer_other = if drop > 5.0 {
                            let d_self2 = (nx as f64 - lx).powi(2) + (ny as f64 - ly).powi(2);
                            let cbx = ((nx as usize) / w8_bin).min(gw - 1);
                            let cby = ((ny as usize) / w8_bin).min(gh - 1);
                            let mut found = false;
                            'nbr: for bby in cby.saturating_sub(1)..=(cby + 1).min(gh - 1) {
                                for bbx in cbx.saturating_sub(1)..=(cbx + 1).min(gw - 1) {
                                    for &(rx, ry, rj, sj) in &r_grid[bby * gw + bbx] {
                                        if rj == ri && sj.abs_diff(i) <= 2 {
                                            continue;
                                        }
                                        let d2 = (nx as f64 - rx).powi(2) + (ny as f64 - ry).powi(2);
                                        if d2 + 0.1 < d_self2 {
                                            found = true;
                                            break 'nbr;
                                        }
                                    }
                                }
                            }
                            found
                        } else {
                            false
                        };
                        if !closer_other {
                            max_drop = drop;
                        }
                    }
                }
                if max_drop.is_finite() {
                    w8_vals.push(max_drop);
                    if max_drop > w8_max_m {
                        w8_max_m = max_drop;
                    }
                    if max_drop > 20.0 {
                        w8_over_20_m += ds_m;
                    }
                }
            }
        }
    }

    w8_vals.sort_by(|a, b| a.total_cmp(b));
    let w8_p99_m = if w8_vals.is_empty() {
        0.0
    } else {
        w8_vals[((w8_vals.len() - 1) * 99) / 100]
    };

    ValleyGateReport {
        cells_cut,
        max_cut_m,
        mean_cut_m,
        w1_net_up_pct: if w1_total_m > 0.0 { w1_up_m / w1_total_m * 100.0 } else { 0.0 },
        w1_net_max_exc_m: w1_max_exc.max(0.0),
        w10_samples_12m: w10_samples,
        w10_over_30m,
        w10_gorge_exc,
        w10_max_excess_m: w10_max_exc.max(0.0),
        w8_len_km: w8_total_m * 1.0e-3,
        w8_over_20m_pct: if w8_total_m > 0.0 { w8_over_20_m / w8_total_m * 100.0 } else { 0.0 },
        w8_p99_m,
        w8_max_m: if w8_max_m.is_finite() { w8_max_m } else { 0.0 },
        w8_under_5m_pct: if w8_total_m > 0.0 { w8_under_5_m / w8_total_m * 100.0 } else { 0.0 },
        w8_under_max_m: if w8_under_max.is_finite() { w8_under_max } else { 0.0 },
    }
}
