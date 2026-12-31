//! Spec v18 Rule 1 & Rule 33 — Analytical valleys cut last into the 102 m stored ground,
//! plus Gate G5 `W1` (network vs stored ground), `W10`, fitted-river `W8`, and A1 pre-valley
//! drop check verification on `08_final_bl`.

use planet_core::cube::face_to_direction;
use planet_core::{smoothstep, Face, TangentWarp};
use planet_generators::bake::inputs::BakeInputs;

use crate::lakes::{LakeRecord, LakeState};
use crate::params::Params;
use crate::rivers::{ReachEnd, ReachStart, RiverNetwork};
use crate::voronoi::CompactVoronoi;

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
    is_belt: bool,
}

/// Summary statistics of `cut_analytical_valleys_102`.
#[derive(Clone, Copy, Debug, Default)]
pub struct ValleyCutStats {
    pub cells_cut: usize,
    pub mean_cut_m: f64,
    pub p50_cut_m: f64,
    pub p90_cut_m: f64,
    pub p99_cut_m: f64,
    pub max_cut_m: f64,
}

/// Result of the G5-A1 check: share of river length lying > 5 m below the lowest stored ground
/// seen so far along the river BEFORE the analytical valley cut.
#[derive(Clone, Debug, Default)]
pub struct BelowMinGroundReport {
    pub total_len_all_km: f64,
    pub below_5m_all_pct: f64,
    pub total_len_200_km: f64,
    pub below_5m_200_pct: f64,
    pub max_below_m: f64,
    pub drop_events_5m: usize,
    pub drops_near_fill: usize,
    pub drops_join_ramp: usize,
    pub drops_lake_outlet: usize,
    pub drops_point_base: usize,
    pub drops_outside_entry: usize,
    pub drops_other: usize,
}

#[derive(Clone, Debug, Default)]
pub struct ValleyGateReport {
    pub cut: ValleyCutStats,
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
    pub w8_seg_over_20m_pct: f64,
    pub w8_seg_p99_m: f64,
    pub w8_seg_max_m: f64,
}

/// C^2 valley wall offset that starts cleanly at `d_m = hw` (Spec v18 line 251: "wall starts at half a width,
/// at least 35 m, rounded over 30 m to each side") with gentle bank slope `s_wall` near the river, then curves
/// smoothly steeper (`+ 0.0035 * lr^2`) so it tangentially meets steep 50-60 deg alpine cliffs without slicing
/// mountains or hitting a step discontinuity at `r_reach_m`.
///
/// NOTE (Rule 33 / G5 review B4): Step 8 close view MUST use this exact same wall formula (`s_wall * lr + 0.0035 * lr^2`).
#[inline]
pub fn smooth_wall_offset(d_m: f64, hw: f64, r_round: f64, s_wall: f64, _r_reach_m: f64) -> f64 {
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

/// Cuts Rule 33 analytical valleys from `net` into `z102_ground_in` (returns updated `z102_ground`, `z102_water`, `ValleyCutStats`).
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
) -> (Vec<f32>, Vec<f32>, ValleyCutStats) {
    let n = w * h;
    let mut z_ground = z102_ground_in.to_vec();
    let mut z_water = z102_water_in.to_vec();
    if net.reaches.is_empty() {
        return (z_ground, z_water, ValleyCutStats::default());
    }

    let max_belt_hw = net
        .belt_segs
        .iter()
        .map(|b| b.hw0_m.max(b.hw1_m))
        .fold(0.0f64, f64::max);
    let r_reach_m = params.valley_reach_m;
    let pad_c = libm::ceil((r_reach_m.max(950.0) + max_belt_hw) / cell_m) as f64 + 3.0;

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
                is_belt: false,
            });
        }
    }
    // Rule 29 & Rule 34: widened meander-belt valley floors live in the 102 m store at bank height
    for bs in &net.belt_segs {
        if bs.x0.max(bs.x1) < tx0
            || bs.x0.min(bs.x1) > tx1
            || bs.y0.max(bs.y1) < ty0
            || bs.y0.min(bs.y1) > ty1
        {
            continue;
        }
        let ds_m = (libm::hypot(bs.x1 - bs.x0, bs.y1 - bs.y0) * cell_m).max(1.0);
        segs.push(ValleySeg {
            x0: bs.x0,
            y0: bs.y0,
            x1: bs.x1,
            y1: bs.y1,
            zb0: bs.zb0_m,
            zb1: bs.zb1_m,
            w0: 2.0 * bs.hw0_m,
            w1: 2.0 * bs.hw1_m,
            a0: 0.0,
            a1: 0.0,
            ds_m,
            is_lake_outlet: false,
            is_outlet_near_lake: false,
            outlet_lake_idx: u32::MAX,
            is_belt: true,
        });
    }
    if segs.is_empty() {
        return (z_ground, z_water, ValleyCutStats::default());
    }

    // Build uniform spatial bin index (`bin_c = 6` cells = 612 m) over the padded tile.
    // Belt segments expand their own bin footprints by `hw_max / cell_m` so any pixel within
    // `hw_belt + r_reach_m` always sees them while keeping normal river queries compact.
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
        let hw_c = if sg.is_belt { 0.5 * sg.w0.max(sg.w1) / cell_m } else { 0.0 };
        let sx0 = (libm::floor((sg.x0.min(sg.x1) - hw_c) / bin_c) as isize - bx0).clamp(0, bw as isize - 1) as usize;
        let sx1 = (libm::floor((sg.x0.max(sg.x1) + hw_c) / bin_c) as isize - bx0).clamp(0, bw as isize - 1) as usize;
        let sy0 = (libm::floor((sg.y0.min(sg.y1) - hw_c) / bin_c) as isize - by0).clamp(0, bh as isize - 1) as usize;
        let sy1 = (libm::floor((sg.y0.max(sg.y1) + hw_c) / bin_c) as isize - by0).clamp(0, bh as isize - 1) as usize;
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
        let hw_c = if sg.is_belt { 0.5 * sg.w0.max(sg.w1) / cell_m } else { 0.0 };
        let sx0 = (libm::floor((sg.x0.min(sg.x1) - hw_c) / bin_c) as isize - bx0).clamp(0, bw as isize - 1) as usize;
        let sx1 = (libm::floor((sg.x0.max(sg.x1) + hw_c) / bin_c) as isize - bx0).clamp(0, bw as isize - 1) as usize;
        let sy0 = (libm::floor((sg.y0.min(sg.y1) - hw_c) / bin_c) as isize - by0).clamp(0, bh as isize - 1) as usize;
        let sy1 = (libm::floor((sg.y0.max(sg.y1) + hw_c) / bin_c) as isize - by0).clamp(0, bh as isize - 1) as usize;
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

    // Active bins within `r_reach_belt` of at least one river or belt segment
    let r_reach_belt_m = r_reach_m.max(950.0);
    let r_bins = libm::ceil((r_reach_belt_m / cell_m) / bin_c) as isize;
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
    let r_round = params.valley_foot_round_m; // 30.0 m (Spec v20)
    let s_belt = params.belt_wall_slope; // 0.10 (Spec v20 A4 broad-floor edge slope)
    let r_belt_round = params.belt_wall_round_m; // 150.0 m (Spec v20 A4 broad-floor edge rounding)
    let r_reach2_m = r_reach_m * r_reach_m;
    let r_prefilter2_m = (r_reach_m + 140.0) * (r_reach_m + 140.0);
    let inv_2500 = 1.0 / 2500.0;
    let min_area_full_foot = params.metric_river_min_m2; // 200 km^2 rivers get Spec v20 35 m foot even in arid regions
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

    // Exact Rule 1 + Rule 33 river-valley elevation at one point `(gx, gy)` (non-belt segments only)
    let eval_river_pt = |gx: f64, gy: f64, cand_riv: &[u32]| -> (f64, f64) {
        let mut sum_w = 0.0f64;
        let mut sum_zb = 0.0f64;
        let mut min_wall_offset = f64::INFINITY;
        let mut min_raw_valley = f64::INFINITY;
        let mut trib_guard_z = f64::NEG_INFINITY;

        for &si in cand_riv {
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
            let zb = sg.zb0 + t * (sg.zb1 - sg.zb0);
            let a_m2 = sg.a0 + t * (sg.a1 - sg.a0);

            // Rule 1 distance to bank (`e = 0` inside channel) and exact Spec v20 weight
            let e_m = (d_m - 0.5 * w_m).max(0.0);
            // Continuous 3% tributary protection envelope (prevents belts from undercutting higher tributaries)
            let g_z = zb - 0.5 - 0.03 * e_m;
            if g_z > trib_guard_z {
                trib_guard_z = g_z;
            }
            let f_reach = (1.0 - e_m * inv_2500).max(0.0);
            if f_reach > 0.0 {
                let denom = e_m * e_m + 144.0;
                let wt = sg.ds_m * (f_reach * f_reach) / (denom * denom);
                sum_w += wt;
                sum_zb += wt * zb;
            }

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

        let river_v = if min_wall_offset.is_finite() && sum_w > 0.0 {
            let z_bank_mean = sum_zb / sum_w;
            (z_bank_mean + min_wall_offset).min(min_raw_valley + 0.5)
        } else {
            f64::INFINITY
        };
        (river_v, trib_guard_z)
    };

    // Spec v20 Rule 33 / A4 broad meander-floor elevation at one point `(gx, gy)` with gentler edge
    // (`0.10` slope and `150 m` rounding) so the 102 m store holds it cleanly without cell-step dots.
    let eval_belt_pt = |gx: f64, gy: f64, cand_belt: &[u32], cand_riv: &[u32]| -> f64 {
        let mut min_belt_valley = f64::INFINITY;
        for &si in cand_belt {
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
            let w_m = sg.w0 + t * (sg.w1 - sg.w0);
            let hw_belt = 0.5 * w_m;
            let max_r = hw_belt + r_reach_belt_m;
            if d2_m >= max_r * max_r {
                continue;
            }
            let zb = sg.zb0 + t * (sg.zb1 - sg.zb0);
            let d_m = d2_m.sqrt();
            let wall_off = smooth_wall_offset(d_m, hw_belt, r_belt_round, s_belt, r_reach_belt_m);
            let bv = zb + wall_off;
            if bv < min_belt_valley {
                min_belt_valley = bv;
            }
        }
        if !min_belt_valley.is_finite() {
            return f64::INFINITY;
        }
        // Apply continuous 3% tributary guard so a broad floor never undercuts a higher tributary valley
        let mut trib_guard_z = f64::NEG_INFINITY;
        for &si in cand_riv {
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
            let zb = sg.zb0 + t * (sg.zb1 - sg.zb0);
            let e_m = (d_m - 0.5 * w_m).max(0.0);
            let g_z = zb - 0.5 - 0.03 * e_m;
            if g_z > trib_guard_z {
                trib_guard_z = g_z;
            }
        }
        if trib_guard_z.is_finite() {
            min_belt_valley.max(trib_guard_z)
        } else {
            min_belt_valley
        }
    };

    // Bilinear sampler for pre-valley 102 m ground so the 9x9 tent mean clips smoothly across cell borders
    let sample_bg_bilin = |fx: f64, fy: f64| -> f64 {
        let xc = fx.clamp(0.0, (w - 1) as f64);
        let yc = fy.clamp(0.0, (h - 1) as f64);
        let x0i = (xc.floor() as usize).min(w - 2);
        let y0i = (yc.floor() as usize).min(h - 2);
        let tx = (xc - x0i as f64).clamp(0.0, 1.0);
        let ty = (yc - y0i as f64).clamp(0.0, 1.0);
        let r0 = y0i * w;
        let r1 = (y0i + 1) * w;
        let z00 = f64::from(z102_ground_in[r0 + x0i]);
        let z10 = f64::from(z102_ground_in[r0 + x0i + 1]);
        let z01 = f64::from(z102_ground_in[r1 + x0i]);
        let z11 = f64::from(z102_ground_in[r1 + x0i + 1]);
        (z00 * (1.0 - tx) + z10 * tx) * (1.0 - ty) + (z01 * (1.0 - tx) + z11 * tx) * ty
    };

    // Precompute 1D quadrature nodes and weights:
    // - River valley: 9 points uniform over [-0.5, +0.5]
    // - Broad floor (A4): 9 points over [-1.0, +1.0] with bilinear tent weights `(1 - |d|)`
    let mut riv_offs = [0.0f64; 9];
    let mut belt_offs = [0.0f64; 9];
    let mut belt_wts = [0.0f64; 9];
    for k in 0..9 {
        riv_offs[k] = (k as f64 - 4.0) / 9.0;
        let o = -1.0 + (k as f64 + 0.5) * (2.0 / 9.0);
        belt_offs[k] = o;
        belt_wts[k] = (1.0 - o.abs()).max(0.0);
    }
    let belt_w_sum_1d: f64 = belt_wts.iter().sum();
    let inv_belt_w_sum_2d = 1.0 / (belt_w_sum_1d * belt_w_sum_1d);

    std::thread::scope(|s| {
        for (ti, (((zg_chunk, zw_chunk), (cc, cs)), cm)) in z_ground
            .chunks_mut(rows_t * w)
            .zip(z_water.chunks_mut(rows_t * w))
            .zip(cut_counts.iter_mut().zip(cut_sums.iter_mut()))
            .zip(cut_maxs.iter_mut())
            .enumerate()
        {
            let eval_riv_ref = &eval_river_pt;
            let eval_belt_ref = &eval_belt_pt;
            let sample_bg_ref = &sample_bg_bilin;
            s.spawn(move || {
                let y_start = ti * rows_t;
                let n_rows = zg_chunk.len() / w;
                let mut near_riv: Vec<u32> = Vec::with_capacity(64);
                let mut near_belt: Vec<u32> = Vec::with_capacity(32);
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

                        // Gather and pre-filter unique river & belt segments separately
                        near_riv.clear();
                        near_belt.clear();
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
                                        if sg.is_belt {
                                            let r_b = r_reach_belt_m + 0.5 * sg.w0.max(sg.w1) + 0.5 * sg.ds_m + 220.0;
                                            if dx_m * dx_m + dy_m * dy_m <= r_b * r_b {
                                                near_belt.push(si);
                                            }
                                        } else if dx_m * dx_m + dy_m * dy_m <= r_prefilter2_m {
                                            near_riv.push(si);
                                        }
                                    }
                                }
                            }
                        }
                        if near_riv.is_empty() && near_belt.is_empty() {
                            continue;
                        }

                        // 1. River valley (Rule 33 + A4): 9x9 cell mean over [-0.5, +0.5]^2, clamped >= center
                        let mut z_cut = z_orig;
                        if !near_riv.is_empty() {
                            let (z_rc, _) = eval_riv_ref(gx_c, gy_c, &near_riv);
                            if z_rc.is_finite() && z_rc < z_orig + 35.0 {
                                let mut sum_rv = 0.0f64;
                                for &oy in &riv_offs {
                                    let qy = gy_c + oy;
                                    for &ox in &riv_offs {
                                        let (v, _) = eval_riv_ref(gx_c + ox, qy, &near_riv);
                                        sum_rv += if v.is_finite() { v.min(z_orig) } else { z_orig };
                                    }
                                }
                                let z_riv = (sum_rv / 81.0).max(z_rc);
                                if z_riv < z_cut {
                                    z_cut = z_riv;
                                }
                            }
                        }

                        // 2. Broad meander floor (Rule 33 + A4): 9x9 tent-weighted mean over [-1, +1]^2,
                        //    NO clamp to center, gentler 0.10 slope / 150 m rounding -> zero cell-step dots!
                        if !near_belt.is_empty() {
                            let z_bc = eval_belt_ref(gx_c, gy_c, &near_belt, &near_riv);
                            if z_bc.is_finite() && z_bc < z_orig + 120.0 {
                                let mut sum_bv = 0.0f64;
                                for (iy, &oy) in belt_offs.iter().enumerate() {
                                    let qy = gy_c + oy;
                                    let wy = belt_wts[iy];
                                    let fy = ly as f64 + oy;
                                    for (ix, &ox) in belt_offs.iter().enumerate() {
                                        let wt = wy * belt_wts[ix];
                                        let z_bg = sample_bg_ref(lx as f64 + ox, fy);
                                        let bv = eval_belt_ref(gx_c + ox, qy, &near_belt, &near_riv);
                                        let val = if bv.is_finite() { bv.min(z_bg) } else { z_bg };
                                        sum_bv += wt * val;
                                    }
                                }
                                let z_belt = sum_bv * inv_belt_w_sum_2d;
                                if z_belt < z_cut {
                                    z_cut = z_belt;
                                }
                            }
                        }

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

    let mut cut_depths: Vec<f32> = Vec::with_capacity(total_cut);
    for i in 0..n {
        let dz = z102_ground_in[i] - z_ground[i];
        if dz > 0.0 {
            cut_depths.push(dz);
        }
    }
    cut_depths.sort_by(|a, b| a.total_cmp(b));
    let q_cut = |p: usize| -> f64 {
        if cut_depths.is_empty() {
            0.0
        } else {
            f64::from(cut_depths[((cut_depths.len() - 1) * p) / 100])
        }
    };
    let stats = ValleyCutStats {
        cells_cut: total_cut,
        mean_cut_m: mean_cut,
        p50_cut_m: q_cut(50),
        p90_cut_m: q_cut(90),
        p99_cut_m: q_cut(99),
        max_cut_m: max_cut,
    };
    (z_ground, z_water, stats)
}

#[inline]
fn sample_bilinear_grid(grid: &[f32], w: usize, h: usize, fx: f64, fy: f64) -> f64 {
    let x = fx.clamp(0.0, (w - 1) as f64);
    let y = fy.clamp(0.0, (h - 1) as f64);
    let ix = (x.floor() as usize).min(w - 2);
    let iy = (y.floor() as usize).min(h - 2);
    let tx = x - ix as f64;
    let ty = y - iy as f64;
    let z00 = f64::from(grid[iy * w + ix]);
    let z10 = f64::from(grid[iy * w + ix + 1]);
    let z01 = f64::from(grid[(iy + 1) * w + ix]);
    let z11 = f64::from(grid[(iy + 1) * w + ix + 1]);
    (z00 * (1.0 - tx) + z10 * tx) * (1.0 - ty) + (z01 * (1.0 - tx) + z11 * tx) * ty
}

/// Exact Spec v18 W8 evaluated by assigning every non-lake 102 m ground cell within 600 m
/// to its exact nearest point on the continuous `>= 200 km^2` river polyline (matching `evaluate_w8_bins`).
/// Returns `(over_20m_pct, p99_m, max_m)`.
fn eval_w8_exact_segments(
    net: &RiverNetwork,
    final_bl: &[f32],
    lake_mask: &[u8],
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    cell_m: f64,
    min_area_w8_m2: f64,
) -> (f64, f64, f64) {
    struct Seg {
        lx0: f64,
        ly0: f64,
        dlx: f64,
        dly: f64,
        len2: f64,
        z0: f64,
        z1: f64,
        bin_idx: usize,
    }
    struct Bin {
        len_m: f64,
        in_core: bool,
        max_exc: f64,
    }
    let rad_f = 600.0 / cell_m;
    let rad2 = rad_f * rad_f;
    let rim_f = 3000.0 / cell_m;
    let rim_l = libm::ceil(rim_f) as usize;
    let rad_l = libm::ceil(rad_f) as usize;
    let bsz = 8usize;
    let nb_x = w.div_ceil(bsz);
    let nb_y = h.div_ceil(bsz);

    let mut segs: Vec<Seg> = Vec::new();
    let mut bins: Vec<Bin> = Vec::new();
    let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); nb_x * nb_y];

    for r in &net.reaches {
        for i in 0..r.pts.len().saturating_sub(1) {
            let a = r.pts[i];
            let b = r.pts[i + 1];
            if 0.5 * (a.area_m2 + b.area_m2) < min_area_w8_m2 {
                continue;
            }
            let lx0 = a.x102 - x0 as f64;
            let ly0 = a.y102 - y0 as f64;
            let lx1 = b.x102 - x0 as f64;
            let ly1 = b.y102 - y0 as f64;
            let min_x = lx0.min(lx1) - rad_f;
            let max_x = lx0.max(lx1) + rad_f;
            let min_y = ly0.min(ly1) - rad_f;
            let max_y = ly0.max(ly1) + rad_f;
            if max_x < 0.0 || max_y < 0.0 || min_x >= w as f64 || min_y >= h as f64 {
                continue;
            }
            let dlx = lx1 - lx0;
            let dly = ly1 - ly0;
            let len2 = dlx * dlx + dly * dly;
            let len_m = len2.sqrt() * cell_m;
            if len_m < 1.0 {
                continue;
            }
            let mx = 0.5 * (lx0 + lx1);
            let my = 0.5 * (ly0 + ly1);
            let ix = libm::round(mx) as isize;
            let iy = libm::round(my) as isize;
            let in_lake = ix >= 0
                && iy >= 0
                && ix < w as isize
                && iy < h as isize
                && lake_mask[iy as usize * w + ix as usize] != 0;
            let in_core = !in_lake
                && mx >= rim_f
                && mx < w as f64 - rim_f
                && my >= rim_f
                && my < h as f64 - rim_f;
            let z_mid = 0.5 * (a.z_water + b.z_water);
            let under = if in_core {
                z_mid - sample_bilinear_grid(final_bl, w, h, mx, my)
            } else {
                f64::NEG_INFINITY
            };
            let bin_idx = bins.len();
            bins.push(Bin { len_m, in_core, max_exc: under });
            let si = segs.len() as u32;
            segs.push(Seg { lx0, ly0, dlx, dly, len2, z0: a.z_water, z1: b.z_water, bin_idx });

            let bx0 = (libm::floor(min_x / bsz as f64) as isize).clamp(0, nb_x as isize - 1) as usize;
            let bx1 = (libm::floor(max_x / bsz as f64) as isize).clamp(0, nb_x as isize - 1) as usize;
            let by0 = (libm::floor(min_y / bsz as f64) as isize).clamp(0, nb_y as isize - 1) as usize;
            let by1 = (libm::floor(max_y / bsz as f64) as isize).clamp(0, nb_y as isize - 1) as usize;
            for by in by0..=by1 {
                for bx in bx0..=bx1 {
                    buckets[by * nb_x + bx].push(si);
                }
            }
        }
    }

    let gx_lo = rim_l.saturating_sub(rad_l);
    let gy_lo = rim_l.saturating_sub(rad_l);
    let gx_hi = (w.saturating_sub(rim_l) + rad_l).min(w);
    let gy_hi = (h.saturating_sub(rim_l) + rad_l).min(h);
    for gy in gy_lo..gy_hi {
        let by = gy / bsz;
        let yf = gy as f64;
        for gx in gx_lo..gx_hi {
            if lake_mask[gy * w + gx] != 0 {
                continue;
            }
            let cand = &buckets[by * nb_x + gx / bsz];
            if cand.is_empty() {
                continue;
            }
            let xf = gx as f64;
            let mut best_d2 = f64::INFINITY;
            let mut best_si = u32::MAX;
            let mut best_t = 0.0f64;
            let mut best_px = 0.0f64;
            let mut best_py = 0.0f64;
            for &si in cand {
                let s = &segs[si as usize];
                let t = (((xf - s.lx0) * s.dlx + (yf - s.ly0) * s.dly) / s.len2).clamp(0.0, 1.0);
                let px = s.lx0 + t * s.dlx;
                let py = s.ly0 + t * s.dly;
                let d2 = (xf - px).powi(2) + (yf - py).powi(2);
                if d2 < best_d2 || (d2 == best_d2 && si < best_si) {
                    best_d2 = d2;
                    best_si = si;
                    best_t = t;
                    best_px = px;
                    best_py = py;
                }
            }
            if best_si == u32::MAX || best_d2 > rad2 {
                continue;
            }
            let s = &segs[best_si as usize];
            if !bins[s.bin_idx].in_core {
                continue;
            }
            let z_riv = s.z0 + best_t * (s.z1 - s.z0);
            let zg = f64::from(final_bl[gy * w + gx]);
            let exc = z_riv - zg;
            if exc <= bins[s.bin_idx].max_exc {
                continue;
            }
            let barrier = z_riv.max(zg) + 5.0;
            let steps = (libm::ceil(best_d2.sqrt() * 2.0) as usize).max(1);
            let mut blocked = false;
            for st in 1..steps {
                let u = st as f64 / steps as f64;
                let mx = best_px + u * (xf - best_px);
                let my = best_py + u * (yf - best_py);
                if sample_bilinear_grid(final_bl, w, h, mx, my) > barrier {
                    blocked = true;
                    break;
                }
            }
            if !blocked {
                bins[s.bin_idx].max_exc = exc;
            }
        }
    }

    let mut tot_m = 0.0f64;
    let mut ov20_m = 0.0f64;
    let mut vals: Vec<f64> = Vec::new();
    let mut vmax = f64::NEG_INFINITY;
    for b in &bins {
        if !b.in_core {
            continue;
        }
        tot_m += b.len_m;
        vals.push(b.max_exc);
        if b.max_exc > vmax {
            vmax = b.max_exc;
        }
        if b.max_exc > 20.0 {
            ov20_m += b.len_m;
        }
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let p99 = if vals.is_empty() { 0.0 } else { vals[((vals.len() - 1) * 99) / 100] };
    (
        if tot_m > 0.0 { 100.0 * ov20_m / tot_m } else { 0.0 },
        p99,
        if vmax.is_finite() { vmax } else { 0.0 },
    )
}

/// Evaluates Gate G5 checks on stored `08_final_bl`:
/// - `W1` (network vs stored ground: `%` of `>= 200 km^2` non-lake river length where `final_bl > z_water + 5 m`),
/// - `W10` (ground `> 30 m` across `>= 12 m` rivers in stored ground, outside lakes),
/// - `W8` (both original discrete-sample W8 and exact continuous-segment W8 on fitted `>= 200 km^2` rivers).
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
    cut: ValleyCutStats,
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

    let sample_bl = |fx: f64, fy: f64| -> f64 { sample_bilinear_grid(final_bl, w, h, fx, fy) };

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
                        if w8_over_20_m <= ds_m * 8.0 {
                            println!(
                                "    [W8 >20m LOC] rid={} pos=({:.1},{:.1}) w={:.1}m z_riv={:.1}m drop={:.1}m",
                                r.id, lx, ly, p.width_m, p.z_water, max_drop
                            );
                        }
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

    let (w8_seg_over_20m_pct, w8_seg_p99_m, w8_seg_max_m) =
        eval_w8_exact_segments(net, final_bl, lake_mask, x0, y0, w, h, cell_m, min_area_w8_m2);

    ValleyGateReport {
        cut,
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
        w8_seg_over_20m_pct,
        w8_seg_p99_m,
        w8_seg_max_m,
    }
}

/// G5 review B1: Plants the exact Spec v18 W8 fault (4.0% of `>= 200 km^2` in-core non-lake river length
/// raised by +40 m above local ground) on `net` and prints what BOTH `measure_w8_w10_on_store` (point W8)
/// and `eval_w8_exact_segments` (exact nearest-segment W8) report!
#[allow(clippy::too_many_arguments)]
pub fn prove_w8_store_planted_fault(
    region_name: &str,
    net: &RiverNetwork,
    final_bl: &[f32],
    lake_mask: &[u8],
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    cell_m: f64,
    min_area_w8_m2: f64,
) {
    let base_rep = measure_w8_w10_on_store(
        net,
        final_bl,
        lake_mask,
        x0,
        y0,
        w,
        h,
        cell_m,
        min_area_w8_m2,
        ValleyCutStats::default(),
    );
    let margin_px = (3000.0 / cell_m).ceil() as isize;
    let target_len_m = base_rep.w8_len_km * 1000.0 * 0.04;
    if target_len_m <= 1.0 {
        return;
    }

    let mut planted = net.clone();
    let mut planted_m = 0.0f64;
    for r in &mut planted.reaches {
        let n_pts = r.pts.len();
        for i in 0..n_pts {
            if planted_m >= target_len_m {
                break;
            }
            let area_m2 = r.pts[i].area_m2;
            if area_m2 < min_area_w8_m2 {
                continue;
            }
            let lx = r.pts[i].x102 - x0 as f64;
            let ly = r.pts[i].y102 - y0 as f64;
            let ix = libm::round(lx) as isize;
            let iy = libm::round(ly) as isize;
            if ix < margin_px || iy < margin_px || ix >= w as isize - margin_px || iy >= h as isize - margin_px {
                continue;
            }
            if lake_mask[iy as usize * w + ix as usize] != 0 {
                continue;
            }
            let ds = if i + 1 < n_pts {
                r.pts[i + 1].s_m - r.pts[i].s_m
            } else if i > 0 {
                r.pts[i].s_m - r.pts[i - 1].s_m
            } else {
                50.0
            };
            let z_here = sample_bilinear_grid(final_bl, w, h, lx, ly);
            r.pts[i].z_water = r.pts[i].z_water.max(z_here) + 40.0;
            planted_m += ds;
        }
    }
    let planted_pct = 100.0 * planted_m / (base_rep.w8_len_km * 1000.0);
    let after_rep = measure_w8_w10_on_store(
        &planted,
        final_bl,
        lake_mask,
        x0,
        y0,
        w,
        h,
        cell_m,
        min_area_w8_m2,
        ValleyCutStats::default(),
    );
    println!(
        "  [W8 PLANTED FAULT {}] planted={:.2}% (+40m) | point_W8: {:.2}% -> {:.2}% (delta={:+.2}%) | seg_W8: {:.2}% -> {:.2}% (delta={:+.2}%)",
        region_name,
        planted_pct,
        base_rep.w8_over_20m_pct,
        after_rep.w8_over_20m_pct,
        after_rep.w8_over_20m_pct - base_rep.w8_over_20m_pct,
        base_rep.w8_seg_over_20m_pct,
        after_rep.w8_seg_over_20m_pct,
        after_rep.w8_seg_over_20m_pct - base_rep.w8_seg_over_20m_pct,
    );
}

/// G5 review A1 check: along each river, track the lowest stored ground seen so far BEFORE the analytical
/// valley cut (`pre_valley_ground_102`), and report the share of river length lying > 5 m below that minimum,
/// plus a root-cause breakdown of all `> 5 m` drop events.
#[allow(clippy::too_many_arguments)]
pub fn measure_below_min_ground_pre_valley(
    region_name: &str,
    inputs: &BakeInputs,
    mesh204: &CompactVoronoi,
    z204_cut: &[f64],
    z204_after: &[f64],
    base_102: &[f32],
    net: &RiverNetwork,
    pre_valley_ground_102: &[f32],
    lake_mask: &[u8],
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    min_area_200_m2: f64,
    verbose_diag: bool,
) -> BelowMinGroundReport {
    let mut rep = BelowMinGroundReport::default();
    let mut tot_all_m = 0.0f64;
    let mut below_all_m = 0.0f64;
    let mut tot_200_m = 0.0f64;
    let mut below_200_m = 0.0f64;

    let is_filled_204: Vec<bool> = z204_after
        .iter()
        .zip(z204_cut)
        .map(|(&za, &zc)| za > zc + 0.05)
        .collect();
    let face = Face(mesh204.face);
    let nf_102 = (mesh204.face_cells * 2) as f64;
    let mut top_drops: Vec<(f64, f64, f64, &'static str, f64, f64, f64, f64)> = Vec::new();
    let mut drops_step_mls = 0usize;
    let mut drops_carried = 0usize;

    for r in &net.reaches {
        let m = r.pts.len();
        if m < 2 {
            continue;
        }
        let s_end = r.pts[m - 1].s_m;
        let has_end_target = !matches!(r.end, ReachEnd::SeaOrEdge);
        let is_lake_out = matches!(r.start, ReachStart::LakeOutlet { .. });

        let mut min_g_so_far = f64::INFINITY;
        let mut seen_inside = false;
        let mut prev_drop_above_5 = false;

        for i in 0..m {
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
            let g_pre = sample_bilinear_grid(pre_valley_ground_102, w, h, lx, ly);
            if g_pre < min_g_so_far {
                min_g_so_far = g_pre;
            }
            let ds = if i + 1 < m {
                (r.pts[i + 1].s_m - p.s_m).max(0.0)
            } else {
                (p.s_m - r.pts[i - 1].s_m).max(0.0)
            };
            tot_all_m += ds;
            if p.area_m2 >= min_area_200_m2 {
                tot_200_m += ds;
            }
            let below = min_g_so_far - p.z_water;
            if below > rep.max_below_m {
                rep.max_below_m = below;
            }
            if below > 5.0 {
                below_all_m += ds;
                if p.area_m2 >= min_area_200_m2 {
                    below_200_m += ds;
                }
                let local_drop = g_pre - p.z_water;
                if !prev_drop_above_5 {
                    rep.drop_events_5m += 1;
                    let qx204 = (p.x102 + 0.5) * 0.5;
                    let qy204 = (p.y102 + 0.5) * 0.5;
                    let near_fill = mesh204.nearest_site_5x5(qx204, qy204).is_some_and(|(u, _)| {
                        let mut nf = is_filled_204[u];
                        if !nf {
                            mesh204.for_each_neighbor(u, |v, _| {
                                if is_filled_204[v] {
                                    nf = true;
                                }
                            });
                        }
                        nf
                    });
                    let in_join_ramp = has_end_target && (s_end - p.s_m) <= 650.0;
                    let at_lake_out = is_lake_out && p.s_m <= 300.0;
                    let dir = face_to_direction(
                        &TangentWarp,
                        face,
                        2.0 * (p.x102 + 0.5) / nf_102 - 1.0,
                        2.0 * (p.y102 + 0.5) / nf_102 - 1.0,
                    );
                    let t_cb = std::time::Instant::now();
                    let pt_base = inputs.base(dir);
                    crate::cost_audit::add_ns(&crate::cost_audit::C1.base_checks_ns, t_cb);
                    crate::cost_audit::add_cnt(&crate::cost_audit::C1.base_checks_samples, 1);
                    let cell_base = sample_bilinear_grid(base_102, w, h, lx, ly);
                    let base_diff = cell_base - pt_base;
                    let prev_z_w = if i > 0 { r.pts[i - 1].z_water } else { p.z_water };
                    let zw_step = prev_z_w - p.z_water; // how much z_water dropped at this single 51m step
                    let ix0 = (lx.floor() as isize).clamp(0, w as isize - 2) as usize;
                    let iy0 = (ly.floor() as isize).clamp(0, h as isize - 2) as usize;
                    let min4 = f64::from(pre_valley_ground_102[iy0 * w + ix0])
                        .min(f64::from(pre_valley_ground_102[iy0 * w + ix0 + 1]))
                        .min(f64::from(pre_valley_ground_102[(iy0 + 1) * w + ix0]))
                        .min(f64::from(pre_valley_ground_102[(iy0 + 1) * w + ix0 + 1]));
                    let sag_4 = g_pre - min4; // bilinear sag above lowest corner of the 102 m cell

                    let cause = if !seen_inside && i > 0 && !at_lake_out {
                        rep.drops_outside_entry += 1;
                        "outside_entry"
                    } else if near_fill {
                        rep.drops_near_fill += 1;
                        "near_fill"
                    } else if in_join_ramp {
                        rep.drops_join_ramp += 1;
                        "join_ramp"
                    } else if at_lake_out {
                        rep.drops_lake_outlet += 1;
                        "lake_outlet"
                    } else if base_diff > 3.0 {
                        rep.drops_point_base += 1;
                        "pt_base<cell_base"
                    } else if sag_4 > 5.0 {
                        drops_step_mls += 1;
                        "bilinear_sag_102m"
                    } else if zw_step < 1.0 {
                        drops_carried += 1;
                        "carried_from_up"
                    } else {
                        rep.drops_other += 1;
                        "other"
                    };
                    if verbose_diag {
                        top_drops.push((below, lx, ly, cause, base_diff, sag_4, zw_step, local_drop));
                    }
                }
                prev_drop_above_5 = true;
            } else {
                prev_drop_above_5 = false;
            }
            seen_inside = true;
        }
    }

    rep.total_len_all_km = tot_all_m * 1.0e-3;
    rep.below_5m_all_pct = if tot_all_m > 0.0 { 100.0 * below_all_m / tot_all_m } else { 0.0 };
    rep.total_len_200_km = tot_200_m * 1.0e-3;
    rep.below_5m_200_pct = if tot_200_m > 0.0 { 100.0 * below_200_m / tot_200_m } else { 0.0 };

    println!(
        "  [A1 BELOW-MIN-PRE {}] all({:.0}km): >5m={:.2}% | >=200km2({:.0}km): >5m={:.2}% | max={:.1}m | events={} (fill={} ramp={} lake_out={} pt_base={} sag102={} carried={} outside={} other={})",
        region_name,
        rep.total_len_all_km,
        rep.below_5m_all_pct,
        rep.total_len_200_km,
        rep.below_5m_200_pct,
        rep.max_below_m,
        rep.drop_events_5m,
        rep.drops_near_fill,
        rep.drops_join_ramp,
        rep.drops_lake_outlet,
        rep.drops_point_base,
        drops_step_mls,
        drops_carried,
        rep.drops_outside_entry,
        rep.drops_other,
    );
    if verbose_diag && !top_drops.is_empty() {
        top_drops.sort_by(|a, b| b.0.total_cmp(&a.0));
        for &(below, lx, ly, cause, bdiff, sag4, zwstep, ldrop) in top_drops.iter().take(10) {
            println!(
                "    [A1 TOP DROP {}] ({:.0},{:.0}) below_min={:.1}m local_drop={:.1}m bdiff={:+.1}m sag4={:.1}m zw_step={:.1}m cause={}",
                region_name, lx, ly, below, ldrop, bdiff, sag4, zwstep, cause
            );
        }
    }
    rep
}

/// Spec v19 Check W2: share of land (outside kept lakes & dry basins) lying > `blocked_tol_m` (5 m)
/// below its lowest exit, with ALL kept lakes/dry basins acting as exits and river lines rasterized
/// without gaps onto the 102 m store grid.
#[allow(clippy::too_many_arguments)]
pub fn measure_w2_with_lakes_and_rivers(
    net: &RiverNetwork,
    z102_store: &[f32],
    lake_mask: &[u8],
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    blocked_tol_m: f64,
) -> (f64, f64) {
    use std::cmp::Ordering;
    use std::collections::BinaryHeap;

    #[derive(Clone, Copy)]
    struct Node {
        z: f64,
        idx: u32,
    }
    impl PartialEq for Node {
        fn eq(&self, other: &Self) -> bool {
            self.idx == other.idx && self.z.to_bits() == other.z.to_bits()
        }
    }
    impl Eq for Node {}
    impl PartialOrd for Node {
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }
    impl Ord for Node {
        fn cmp(&self, other: &Self) -> Ordering {
            other.z.total_cmp(&self.z).then_with(|| other.idx.cmp(&self.idx))
        }
    }

    let n = w * h;
    let mut z_eff: Vec<f64> = z102_store.iter().map(|&v| f64::from(v)).collect();

    // Rasterize all river segments without gaps (`<= 0.25` cell step) at `z_bank` so narrow rivers never snag on 102 m D8 steps
    for r in &net.reaches {
        for i in 0..r.pts.len().saturating_sub(1) {
            let a = r.pts[i];
            let b = r.pts[i + 1];
            let ax = a.x102 - x0 as f64;
            let ay = a.y102 - y0 as f64;
            let bx = b.x102 - x0 as f64;
            let by = b.y102 - y0 as f64;
            if ax.max(bx) < -1.0 || ax.min(bx) > w as f64 || ay.max(by) < -1.0 || ay.min(by) > h as f64 {
                continue;
            }
            let dist_c = libm::hypot(bx - ax, by - ay);
            let steps = (libm::ceil(dist_c * 4.0) as usize).max(1);
            for k in 0..=steps {
                let t = k as f64 / steps as f64;
                let ix = libm::floor(ax + t * (bx - ax) + 0.5) as isize;
                let iy = libm::floor(ay + t * (by - ay) + 0.5) as isize;
                if ix >= 0 && iy >= 0 && (ix as usize) < w && (iy as usize) < h {
                    let idx = iy as usize * w + ix as usize;
                    if lake_mask[idx] == 0 {
                        let zb = a.z_bank + t * (b.z_bank - a.z_bank);
                        if zb < z_eff[idx] {
                            z_eff[idx] = zb;
                        }
                    }
                }
            }
        }
    }

    // Connected ocean from box edges (`z <= 0`)
    let mut ocean = vec![false; n];
    let mut q = std::collections::VecDeque::new();
    for y in 0..h {
        for x in 0..w {
            if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                let i = y * w + x;
                if z_eff[i] <= 0.0 {
                    ocean[i] = true;
                    q.push_back(i);
                }
            }
        }
    }
    const DX8: [isize; 8] = [-1, 0, 1, -1, 1, -1, 0, 1];
    const DY8: [isize; 8] = [-1, -1, -1, 0, 0, 1, 1, 1];
    const DIST8: [f64; 8] = [
        std::f64::consts::SQRT_2,
        1.0,
        std::f64::consts::SQRT_2,
        1.0,
        1.0,
        std::f64::consts::SQRT_2,
        1.0,
        std::f64::consts::SQRT_2,
    ];
    while let Some(i) = q.pop_front() {
        let x = (i % w) as isize;
        let y = (i / w) as isize;
        for d in 0..8 {
            let nx = x + DX8[d];
            let ny = y + DY8[d];
            if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                let ni = ny as usize * w + nx as usize;
                if !ocean[ni] && z_eff[ni] <= 0.0 {
                    ocean[ni] = true;
                    q.push_back(ni);
                }
            }
        }
    }

    // Priority flood seeding box edges, sea (`z <= 0`), AND all kept lakes & dry basins (`lake_mask[i] != 0`)
    let mut filled = vec![0.0f64; n];
    let mut closed = vec![false; n];
    let mut heap = BinaryHeap::with_capacity(w * 2 + h * 2);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let on_edge = x == 0 || y == 0 || x + 1 == w || y + 1 == h;
            if on_edge || ocean[i] || z_eff[i] <= 0.0 || lake_mask[i] != 0 {
                closed[i] = true;
                filled[i] = z_eff[i];
                heap.push(Node { z: z_eff[i], idx: i as u32 });
            }
        }
    }
    let eps = 1.0e-4;
    while let Some(Node { z: cz, idx }) = heap.pop() {
        let i = idx as usize;
        let x = (i % w) as isize;
        let y = (i / w) as isize;
        for d in 0..8 {
            let nx = x + DX8[d];
            let ny = y + DY8[d];
            if nx < 0 || ny < 0 || (nx as usize) >= w || (ny as usize) >= h {
                continue;
            }
            let ni = ny as usize * w + nx as usize;
            if closed[ni] {
                continue;
            }
            closed[ni] = true;
            let nz = z_eff[ni].max(cz + eps * DIST8[d]);
            filled[ni] = nz;
            heap.push(Node { z: nz, idx: ni as u32 });
        }
    }

    let mut land_n = 0usize;
    let mut blocked_n = 0usize;
    let mut fill_sum = 0.0f64;
    let mut worst_depth = 0.0f64;
    let mut worst_info = (0usize, 0usize, 0.0f64, 0.0f64);
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let i = y * w + x;
            if !ocean[i] && z_eff[i] > 0.0 && lake_mask[i] == 0 {
                land_n += 1;
                let depth = (filled[i] - z_eff[i]).max(0.0);
                fill_sum += depth;
                if depth > blocked_tol_m {
                    blocked_n += 1;
                    if depth > worst_depth {
                        worst_depth = depth;
                        worst_info = (x, y, z_eff[i], filled[i]);
                    }
                }
            }
        }
    }
    let pct = if land_n > 0 { 100.0 * blocked_n as f64 / land_n as f64 } else { 0.0 };
    let mean_m = if land_n > 0 { fill_sum / land_n as f64 } else { 0.0 };
    if pct > 1.0 {
        println!(
            "    [W2 LAKES-EXIT DIAG] blk={:.2}% worst=({},{}) z={:.1}m filled={:.1}m depth={:.1}m",
            pct, worst_info.0, worst_info.1, worst_info.2, worst_info.3, worst_depth
        );
    }
    (pct, mean_m)
}

/// Result of Spec v20 Check A4 along broad meander-floor edges read at 10 m with GEN-205's cubic B-spline kernel.
#[derive(Clone, Copy, Debug, Default)]
pub struct A4BroadFloorReport {
    /// Number of 102 m cells lying along broad-floor edges inside the region box.
    pub edge_cells: usize,
    /// Mean cell-to-cell NW hillshade brightness modulation (0..255 scale) across broad-floor edge cells
    /// (`rms` of high-frequency sub-cell variation along the edge; FootW lab baseline: 4.0 -> 0.9).
    pub dot_strength_mean: f64,
    /// 95th-percentile per-cell NW hillshade dot strength along broad-floor edges.
    pub dot_strength_p95: f64,
    /// Worst 16x16-cell patch mean dot strength (for locating the worst place to photograph).
    pub worst_patch_strength: f64,
    /// Local 102 m coordinates `(x, y)` of the worst broad-floor edge patch.
    pub worst_x: usize,
    pub worst_y: usize,
}

/// Spec v20 Check A4: along every broad-floor edge, reads stored ground at 10 m using GEN-205's
/// cubic B-spline kernel on prefiltered coefficients and measures how strongly NW hillshade
/// brightness varies from cell to cell (beads/dots at cell period).
#[allow(clippy::too_many_arguments)]
pub fn measure_a4_broad_floor_dots_10m(
    net: &RiverNetwork,
    bspline: &crate::spline::BsplineGrid2D,
    z102_pre_valley: &[f32],
    final_bl: &[f32],
    lake_mask: &[u8],
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    cell_m: f64,
) -> A4BroadFloorReport {
    if net.belt_segs.is_empty() || w < 16 || h < 16 {
        return A4BroadFloorReport::default();
    }

    // Identify broad-floor edge cells: within [-20 m, +240 m] of a belt outer edge (`hw_belt`)
    // AND actively cut by the broad floor (`z_pre - z_final > 0.5 m` at cell or 3x3 neighbor).
    let mut is_edge = vec![false; w * h];
    let x0f = x0 as f64;
    let y0f = y0 as f64;
    for bs in &net.belt_segs {
        let bx0 = bs.x0 - x0f;
        let by0 = bs.y0 - y0f;
        let bx1 = bs.x1 - x0f;
        let by1 = bs.y1 - y0f;
        let hw_max_c = (bs.hw0_m.max(bs.hw1_m) + 260.0) / cell_m;
        let lx_lo = (bx0.min(bx1) - hw_max_c).floor().max(6.0) as usize;
        let lx_hi = (bx0.max(bx1) + hw_max_c).ceil().min((w - 7) as f64) as isize;
        let ly_lo = (by0.min(by1) - hw_max_c).floor().max(6.0) as usize;
        let ly_hi = (by0.max(by1) + hw_max_c).ceil().min((h - 7) as f64) as isize;
        if lx_hi < lx_lo as isize || ly_hi < ly_lo as isize {
            continue;
        }
        let vx = bx1 - bx0;
        let vy = by1 - by0;
        let len2 = vx * vx + vy * vy;
        for ly in ly_lo..=(ly_hi as usize) {
            let fy = ly as f64;
            for lx in lx_lo..=(lx_hi as usize) {
                let p = ly * w + lx;
                if lake_mask[p] != 0 || is_edge[p] {
                    continue;
                }
                let fx = lx as f64;
                let t = if len2 > 1e-12 {
                    (((fx - bx0) * vx + (fy - by0) * vy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let d_m = libm::hypot(fx - (bx0 + t * vx), fy - (by0 + t * vy)) * cell_m;
                let hw_m = bs.hw0_m + t * (bs.hw1_m - bs.hw0_m);
                let u = d_m - hw_m;
                if (-20.0..=240.0).contains(&u) {
                    let mut cut_here = f64::from(z102_pre_valley[p] - final_bl[p]) > 0.5;
                    if !cut_here {
                        for oy in -1isize..=1 {
                            for ox in -1isize..=1 {
                                let np = (ly as isize + oy) as usize * w + (lx as isize + ox) as usize;
                                if f64::from(z102_pre_valley[np] - final_bl[np]) > 1.5 {
                                    cut_here = true;
                                }
                            }
                        }
                    }
                    if cut_here {
                        is_edge[p] = true;
                    }
                }
            }
        }
    }

    // NW sun vector `(-1, -1, 1.2)` normalized (matches renderer hillshade)
    let sun_norm = libm::sqrt(1.0 + 1.0 + 1.2 * 1.2);
    let sx = -1.0 / sun_norm;
    let sy = -1.0 / sun_norm;
    let sz = 1.2 / sun_norm;
    let inv_cell = 1.0 / cell_m;

    let eval_hs_255 = |x: f64, y: f64| -> f64 {
        let (_, gx_c, gy_c) = bspline.eval_val_grad(x, y);
        let dzdx = gx_c * inv_cell;
        let dzdy = gy_c * inv_cell;
        let nx = -dzdx;
        let ny = -dzdy;
        let nz = 1.0;
        let nlen = libm::sqrt(nx * nx + ny * ny + 1.0);
        let dot = ((nx * sx + ny * sy + nz * sz) / nlen).clamp(0.0, 1.0);
        255.0 * dot
    };

    // For every edge cell `(lx, ly)`, evaluate 10 m NW hillshade at 10 sub-samples across the cell
    // (`0.05..0.95` step `0.10`), and compare each sub-sample against the smooth linear trend between
    // `(lx-0.5)` and `(lx+0.5)` / `(ly-0.5)` and `(ly+0.5)` — measuring pure cell-period bead/dot amplitude!
    let mut cell_scores: Vec<f64> = Vec::new();
    let patch_sz = 16usize;
    let pw = w.div_ceil(patch_sz);
    let ph = h.div_ceil(patch_sz);
    let mut patch_sum = vec![0.0f64; pw * ph];
    let mut patch_cnt = vec![0usize; pw * ph];

    for ly in 6..(h - 6) {
        let row = ly * w;
        for lx in 6..(w - 6) {
            if !is_edge[row + lx] {
                continue;
            }
            // Measure cell-period hillshade oscillation along both x and y at 10 m (`step = 0.1` cell)
            // using the residual from a cell-wide 10-point moving average (i.e., exact cell-harmonic energy).
            let mut hs_x = [0.0f64; 10];
            let mut hs_y = [0.0f64; 10];
            for k in 0..10 {
                let f = -0.45 + 0.1 * k as f64;
                hs_x[k] = eval_hs_255(lx as f64 + f, ly as f64);
                hs_y[k] = eval_hs_255(lx as f64, ly as f64 + f);
            }
            // Fit linear slope across the cell so true smooth hill curvature/ramp is not counted as dots;
            // only periodic cell-step beads/ripples contribute!
            let detrend_rms = |arr: &[f64; 10]| -> f64 {
                let mean = arr.iter().sum::<f64>() * 0.1;
                let mut num = 0.0;
                let mut den = 0.0;
                for (k, &v) in arr.iter().enumerate() {
                    let t = k as f64 - 4.5;
                    num += t * (v - mean);
                    den += t * t;
                }
                let slope = num / den;
                let mut ss = 0.0;
                for (k, &v) in arr.iter().enumerate() {
                    let t = k as f64 - 4.5;
                    let r = (v - mean) - slope * t;
                    ss += r * r;
                }
                (ss * 0.1).sqrt()
            };
            let score = detrend_rms(&hs_x).max(detrend_rms(&hs_y));
            cell_scores.push(score);
            let pi = (ly / patch_sz) * pw + (lx / patch_sz);
            patch_sum[pi] += score;
            patch_cnt[pi] += 1;
        }
    }

    if cell_scores.is_empty() {
        return A4BroadFloorReport::default();
    }
    let edge_cells = cell_scores.len();
    let dot_strength_mean = cell_scores.iter().sum::<f64>() / edge_cells as f64;
    cell_scores.sort_by(|a, b| a.total_cmp(b));
    let dot_strength_p95 = cell_scores[((edge_cells - 1) as f64 * 0.95) as usize];

    let mut worst_patch_strength = 0.0f64;
    let mut worst_x = w / 2;
    let mut worst_y = h / 2;
    for py in 0..ph {
        for px in 0..pw {
            let pi = py * pw + px;
            if patch_cnt[pi] >= 8 {
                let m = patch_sum[pi] / patch_cnt[pi] as f64;
                if m > worst_patch_strength {
                    worst_patch_strength = m;
                    worst_x = (px * patch_sz + patch_sz / 2).min(w - 1);
                    worst_y = (py * patch_sz + patch_sz / 2).min(h - 1);
                }
            }
        }
    }

    A4BroadFloorReport {
        edge_cells,
        dot_strength_mean,
        dot_strength_p95,
        worst_patch_strength,
        worst_x,
        worst_y,
    }
}

