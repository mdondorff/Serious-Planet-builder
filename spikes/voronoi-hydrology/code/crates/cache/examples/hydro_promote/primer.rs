//! Continental River Primer specification, physics-aware saddle router, and watershed-scoped re-bake.
//!
//! Promotion targets:
//! - Data model + canonical hash: `crates/world-def/src/river_primer.rs` (WDEF-003 / WDEF-019)
//! - Routing & soft primer injection: `crates/generators/src/bake/river_primer.rs`

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use planet_core::hash::{hash_u64s, HASH_VERSION};
use planet_core::Vec3;

use crate::voronoi::{smoothstep, VoronoiGrid, EPS_M};

/// Role assigned to an existing continental watershed in the Basin Budget / Donor-Lock UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BasinRole {
    /// Unconstrained: river capture may freely draw drainage here if downhill physics prefers it.
    Free = 0,
    /// Preferred donor: router gets a mild preference to tap headwaters from this basin.
    Donor = 1,
    /// Protected: router strongly steers around this basin, and K5 re-bake locks it to M0 across a divide blend.
    Protected = 2,
}

/// Authored continental river primer item (aligns with `world_def::ItemSpec` canonical hashing).
#[derive(Clone, Debug, PartialEq)]
pub struct RiverPrimerSpec {
    pub id: u64,
    pub name: String,
    /// Ordered waypoints on the unit sphere (headwater -> intermediate controls -> target coast).
    pub waypoints_dir: Vec<Vec3>,
    /// Continental pixel coords (for 2D preview/grid evaluation; derived from `waypoints_dir` on Face).
    pub waypoints_xy: Vec<(f64, f64)>,
    /// Protected/donor roles keyed by baseline basin outlet index.
    pub basin_roles: Vec<(u32, BasinRole)>,
    /// Softness [0.0 = rigid hard canal (M2), 1.0 = broad erosion-guided valley seed (M3)].
    pub softness: f64,
    /// Physics weight for saddle/valley snapping (0.0 = naive straight line, ~2.2 = physics-snapped).
    pub physics_weight: f64,
}

impl RiverPrimerSpec {
    /// Platform-independent canonical content hash (WDEF-003) entering `RegionSpec::effective_inputs_id`.
    pub fn content_hash(&self) -> u64 {
        let mut words = Vec::with_capacity(8 + self.waypoints_dir.len() * 3 + self.basin_roles.len() * 2);
        words.push(u64::from(HASH_VERSION));
        words.push(self.id);
        words.push((self.softness + 0.0).to_bits());
        words.push((self.physics_weight + 0.0).to_bits());
        words.push(self.waypoints_dir.len() as u64);
        for d in &self.waypoints_dir {
            words.push((d.x + 0.0).to_bits());
            words.push((d.y + 0.0).to_bits());
            words.push((d.z + 0.0).to_bits());
        }
        let mut sorted_roles = self.basin_roles.clone();
        sorted_roles.sort_unstable();
        words.push(sorted_roles.len() as u64);
        for (outlet, role) in sorted_roles {
            words.push(u64::from(outlet));
            words.push(role as u64);
        }
        hash_u64s(0x7269_7670_7269_6d31, &words) // "rivprim1"
    }
}

pub fn nearest_site(vg: &VoronoiGrid, x: f64, y: f64) -> usize {
    let ci = (libm::round(x) as i64).clamp(0, vg.w as i64 - 1);
    let cj = (libm::round(y) as i64).clamp(0, vg.h as i64 - 1);
    let mut best = (cj as usize) * vg.w + (ci as usize);
    let mut best_d2 = f64::INFINITY;
    for dj in -3..=3 {
        let j = cj + dj;
        if j < 0 || j >= vg.h as i64 {
            continue;
        }
        for di in -3..=3 {
            let i = ci + di;
            if i < 0 || i >= vg.w as i64 {
                continue;
            }
            let p = j as usize * vg.w + i as usize;
            let d2 = (vg.px[p] - x).powi(2) + (vg.py[p] - y).powi(2);
            if d2 < best_d2 {
                best_d2 = d2;
                best = p;
            }
        }
    }
    best
}

pub fn nearest_coastal_outlet(vg: &VoronoiGrid, outlet: &[bool], x: f64, y: f64) -> usize {
    let mut best = 0;
    let mut best_d2 = f64::INFINITY;
    for p in 0..outlet.len() {
        if !outlet[p] {
            continue;
        }
        let touches_land = (vg.head[p]..vg.head[p + 1]).any(|ei| !outlet[vg.nbr[ei] as usize]);
        if !touches_land {
            continue;
        }
        let d2 = (vg.px[p] - x).powi(2) + (vg.py[p] - y).powi(2);
        if d2 < best_d2 {
            best_d2 = d2;
            best = p;
        }
    }
    best
}

pub fn point_seg_dist(x: f64, y: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dx = bx - ax;
    let dy = by - ay;
    let l2 = dx * dx + dy * dy;
    if l2 <= 1e-12 {
        return libm::hypot(x - ax, y - ay);
    }
    let t = (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0);
    libm::hypot(x - (ax + t * dx), y - (ay + t * dy))
}

fn dijkstra_leg(
    vg: &VoronoiGrid,
    outlet: &[bool],
    start: usize,
    goal: usize,
    allow_near_bay_exit: bool,
    z_ref: Option<&[f64]>,
    area_ref: Option<&[f64]>,
    k_site: Option<&[f64]>,
    role_per_site: Option<&[BasinRole]>,
    physics_weight: f64,
) -> Vec<usize> {
    let n = vg.w * vg.h;
    let mut dist = vec![f64::INFINITY; n];
    let mut prev = vec![u32::MAX; n];
    let key = |v: f64| {
        let b = v.to_bits();
        if b & (1 << 63) != 0 { !b } else { b | (1 << 63) }
    };
    let mut heap: BinaryHeap<Reverse<(u64, u32)>> = BinaryHeap::new();
    dist[start] = 0.0;
    heap.push(Reverse((key(0.0), start as u32)));

    let (ax, ay) = (vg.px[start], vg.py[start]);
    let (bx, by) = (vg.px[goal], vg.py[goal]);
    let seg_len = libm::hypot(bx - ax, by - ay).max(1.0);
    let z_start = z_ref.map_or(0.0, |z| z[start].max(0.0));
    let z_goal = z_ref.map_or(0.0, |z| z[goal].max(0.0));
    let cell_a = vg.dx * vg.dx;

    let is_valid_goal = |q: usize| -> bool {
        if q == goal {
            return true;
        }
        if allow_near_bay_exit && outlet[q] {
            let d = libm::hypot(vg.px[q] - bx, vg.py[q] - by);
            // Allow natural fjord/bay snap on the target coastline within 75 cells
            return d <= 75.0;
        }
        false
    };

    let mut reached_goal = goal;
    while let Some(Reverse((dk, p_u32))) = heap.pop() {
        let p = p_u32 as usize;
        if dk > key(dist[p]) {
            continue;
        }
        if is_valid_goal(p) {
            reached_goal = p;
            break;
        }
        for ei in vg.head[p]..vg.head[p + 1] {
            let q = vg.nbr[ei] as usize;
            if outlet[q] && !is_valid_goal(q) {
                continue;
            }
            let dm = f64::from(vg.dist_m[ei]) / vg.dx;
            let d_seg = point_seg_dist(vg.px[q], vg.py[q], ax, ay, bx, by);
            let mut cost = dm * (1.0 + 0.04 * (d_seg / (seg_len * 0.16)).powi(2));

            if physics_weight > 0.0 {
                if let Some(zr) = z_ref {
                    let t_leg = (((vg.px[q] - ax) * (bx - ax) + (vg.py[q] - ay) * (by - ay))
                        / (seg_len * seg_len))
                        .clamp(0.0, 1.0);
                    let z_ideal = z_start * (1.0 - t_leg) + z_goal * t_leg;
                    let zq = zr[q].max(0.0);
                    let excess_m = (zq - z_ideal).max(0.0);
                    let ridge_pen = libm::pow(excess_m / 550.0, 2.0);
                    let elev_pen = libm::pow(zq / 1350.0, 2.0);
                    let valley_bonus = if let Some(ar) = area_ref {
                        1.0 / (1.0 + 0.22 * libm::log((ar[q] / cell_a).max(1.0)))
                    } else {
                        1.0
                    };
                    let rock_pen = if let Some(ks) = k_site {
                        libm::pow(1.0 / ks[q].clamp(0.25, 3.0), 0.4)
                    } else {
                        1.0
                    };
                    let tether = 0.045 * (d_seg / 14.0).powi(2);
                    cost = dm
                        * (0.65 + physics_weight * (0.45 * ridge_pen + 0.65 * elev_pen))
                        * valley_bonus
                        * rock_pen
                        + dm * tether;
                }
            }
            if let Some(roles) = role_per_site {
                match roles[q] {
                    BasinRole::Protected => cost *= 22.0,
                    BasinRole::Donor => cost *= 0.82,
                    BasinRole::Free => {}
                }
            }
            let nd = dist[p] + cost;
            if nd < dist[q] {
                dist[q] = nd;
                prev[q] = p as u32;
                heap.push(Reverse((key(nd), q as u32)));
            }
        }
    }

    let mut path = Vec::new();
    let mut cur = reached_goal;
    while cur != start {
        path.push(cur);
        let pr = prev[cur];
        if pr == u32::MAX {
            break;
        }
        cur = pr as usize;
    }
    path.push(start);
    path.reverse();
    path
}

/// Routes a multi-waypoint primer polyline across the Voronoi graph.
pub fn route_primer_path(
    vg: &VoronoiGrid,
    outlet: &[bool],
    waypoints_xy: &[(f64, f64)],
    z_ref: Option<&[f64]>,
    area_ref: Option<&[f64]>,
    k_site: Option<&[f64]>,
    role_per_site: Option<&[BasinRole]>,
    physics_weight: f64,
) -> Vec<usize> {
    assert!(waypoints_xy.len() >= 2);
    let m = waypoints_xy.len();
    let mut sites = Vec::with_capacity(m);
    for (idx, &(x, y)) in waypoints_xy.iter().enumerate() {
        if idx + 1 == m {
            sites.push(nearest_coastal_outlet(vg, outlet, x, y));
        } else {
            sites.push(nearest_site(vg, x, y));
        }
    }
    let mut full = Vec::new();
    for leg in 0..m - 1 {
        let is_last = leg + 2 == m;
        let seg = dijkstra_leg(
            vg,
            outlet,
            sites[leg],
            sites[leg + 1],
            is_last && physics_weight > 0.0,
            z_ref,
            area_ref,
            k_site,
            role_per_site,
            physics_weight,
        );
        if full.is_empty() {
            full.extend(seg);
        } else if seg.len() > 1 {
            full.extend_from_slice(&seg[1..]);
        }
    }
    full
}

pub fn graded_bed_profile(vg: &VoronoiGrid, path: &[usize], z_ref: &[f64]) -> Vec<f64> {
    let m = path.len();
    let mut s_cum = vec![0.0; m];
    for i in 1..m {
        let a = path[i - 1];
        let b = path[i];
        s_cum[i] = s_cum[i - 1] + libm::hypot(vg.px[b] - vg.px[a], vg.py[b] - vg.py[a]) * vg.dx;
    }
    let total_l = s_cum[m - 1].max(1.0);
    let z_head = z_ref[path[0]].clamp(400.0, 2200.0);
    let mut bed = vec![0.0; m];
    for i in 0..m {
        let u = 1.0 - s_cum[i] / total_l;
        let z_conc = z_head * libm::pow(u.max(0.0), 1.45);
        let z_cap = if i + 1 == m { 0.0 } else { z_ref[path[i]].max(2.0) };
        bed[i] = z_conc.min(z_cap).max(if i + 1 == m { 0.0 } else { 1.0 });
    }
    for i in 1..m {
        let min_drop = 0.00018 * (s_cum[i] - s_cum[i - 1]);
        bed[i] = bed[i].min((bed[i - 1] - min_drop).max(if i + 1 == m { 0.0 } else { 0.5 }));
    }
    bed
}

pub fn path_distance_field(vg: &VoronoiGrid, seeds: &[usize], max_cells: f64) -> (Vec<f64>, Vec<usize>) {
    let n = vg.w * vg.h;
    let mut dist = vec![f64::INFINITY; n];
    let mut near = vec![usize::MAX; n];
    let key = |v: f64| {
        let b = v.to_bits();
        if b & (1 << 63) != 0 { !b } else { b | (1 << 63) }
    };
    let mut heap: BinaryHeap<Reverse<(u64, u32)>> = BinaryHeap::new();
    for (idx, &p) in seeds.iter().enumerate() {
        dist[p] = 0.0;
        near[p] = idx;
        heap.push(Reverse((key(0.0), p as u32)));
    }
    while let Some(Reverse((dk, p_u32))) = heap.pop() {
        let p = p_u32 as usize;
        if dk > key(dist[p]) || dist[p] > max_cells {
            continue;
        }
        for ei in vg.head[p]..vg.head[p + 1] {
            let q = vg.nbr[ei] as usize;
            let nd = dist[p] + f64::from(vg.dist_m[ei]) / vg.dx;
            if nd < dist[q] && nd <= max_cells {
                dist[q] = nd;
                near[q] = near[p];
                heap.push(Reverse((key(nd), q as u32)));
            }
        }
    }
    (dist, near)
}

/// Prepares the soft-primed initial base `zb_primed`, erodibility boost `k_boost`, and
/// post-K5 watershed-lock blend mask `lock_blend` (0 = free active zone, 1 = locked to M0).
pub fn prepare_soft_primer_inputs(
    vg: &VoronoiGrid,
    zb: &[f64],
    outlet: &[bool],
    path: &[usize],
    role_per_site: &[BasinRole],
    any_protected: bool,
) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let n = zb.len();
    let mut zb_p = zb.to_vec();
    let mut k_boost = vec![1.0; n];
    let bed = graded_bed_profile(vg, path, zb);
    let (dist_p, near_p) = path_distance_field(vg, path, 14.0);

    let lock_blend = if any_protected {
        let mut active_seeds = Vec::new();
        for p in 0..n {
            if outlet[p] {
                continue;
            }
            let protected = role_per_site[p] == BasinRole::Protected;
            let donor_or_corr = role_per_site[p] == BasinRole::Donor || dist_p[p] <= 12.0;
            if !protected && donor_or_corr {
                active_seeds.push(p);
            }
        }
        if active_seeds.is_empty() {
            // Fallback: at least keep non-protected corridor cells active
            for p in 0..n {
                if !outlet[p] && dist_p[p] <= 12.0 && role_per_site[p] != BasinRole::Protected {
                    active_seeds.push(p);
                }
            }
        }
        let (dist_act, _) = path_distance_field(vg, &active_seeds, 8.0);
        dist_act.iter().map(|&d| smoothstep(0.5, 5.5, d)).collect()
    } else {
        vec![0.0; n]
    };

    for p in 0..n {
        if outlet[p] || dist_p[p] > 12.0 || role_per_site[p] == BasinRole::Protected {
            continue;
        }
        let l = lock_blend[p];
        let idx = near_p[p];
        let env = bed[idx] + 95.0 * libm::pow(dist_p[p].max(0.0), 1.18);
        let w = 0.88 * (1.0 - smoothstep(0.5, 11.0, dist_p[p])) * (1.0 - l);
        zb_p[p] = (zb_p[p] * (1.0 - w) + env.min(zb_p[p]) * w).max(EPS_M);
        k_boost[p] = 1.0 + 1.8 * (1.0 - smoothstep(0.0, 6.5, dist_p[p])) * (1.0 - l);
    }

    (zb_p, k_boost, lock_blend)
}
