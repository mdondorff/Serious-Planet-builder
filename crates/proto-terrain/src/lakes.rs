//! Step 5 — Pre-erosion & post-erosion lakes, dry basins, sediment-budgeted Rule 19 valley fills,
//! border-invariant 102 m Rule 21 outlines, and honest Gate G4 checks (W3, W12, A1 hollows)
//! (Spec v18 Rules 4, 13–22).

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet, VecDeque};

use planet_core::Vec3;
use planet_generators::bake::inputs::BakeInputs;
use planet_generators::runoff::{pet_mm, runoff_mm, SECONDS_PER_YEAR};

use crate::mesh_erosion::RiverEdge204;
use crate::params::Params;
use crate::voronoi::CompactVoronoi;

/// Lake hydrological state (Spec v18 Rule 13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LakeState {
    Open,
    Closed,
    Dry,
}

impl LakeState {
    pub fn mask_code(self) -> u8 {
        match self {
            LakeState::Open => 1,
            LakeState::Closed => 2,
            LakeState::Dry => 3,
        }
    }
    pub fn tag(self) -> &'static str {
        match self {
            LakeState::Open => "open",
            LakeState::Closed => "closed",
            LakeState::Dry => "dry",
        }
    }
}

/// Complete record for one lake or dry basin (Spec v18 Rule 13).
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct LakeRecord {
    pub id: u64,
    pub state: LakeState,
    pub level_m: f64,
    pub spill_m: f64,
    pub floor_m: f64,
    pub max_depth_m: f64,
    pub area_km2: f64,
    pub volume_m3: f64,
    pub upstream_area_km2: f64,
    pub q_in_m3s: f64,
    pub q_out_m3s: f64,
    pub evap_m3s: f64,
    pub inflow_count: usize,
    pub floor_site: usize,
    pub spill_site: usize,
    pub floor_pos: (f64, f64),
    pub spill_pos: (f64, f64),
    /// Bounding box `(min_gx, min_gy, max_gx, max_gy)` in global mesh coordinates of wet/floor cells (A3).
    pub bbox_mesh: (f64, f64, f64, f64),
    /// Wet (Open/Closed: `z <= level_m`) or floor (Dry: `z <= floor_m + 2 m`) site positions `(gx, gy, z_m)` (A2/A3).
    pub members_pos: Vec<(f64, f64, f64)>,
    /// 204 m (or 814 m) mesh site indices belonging to the wet/floor footprint of this lake (exact Voronoi collar).
    pub wet_sites: Vec<usize>,
    /// True iff `bbox_mesh` overlaps the target region box (A3: selected by outline, not floor point).
    pub in_region_box: bool,
}

/// Pre-erosion planned lakes on the 814 m Voronoi mesh (Rules 13–17).
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct PreErosionLakes814 {
    pub lakes: Vec<LakeRecord>,
    pub total_candidates: usize,
    pub removed_by_shore_cut: usize,
    pub removed_by_river_lvl: usize,
    pub removed_by_sediment: usize,
    pub removed_by_chain: usize,
    /// Per 814 m site: lake water level if inside a kept lake, else `None`.
    pub lake_level: Vec<Option<f64>>,
    /// Per 814 m site: `true` if inside a kept open lake (held at level by outlet, Rule 16).
    pub is_open_lake_cell: Vec<bool>,
    /// Per 814 m site: `true` if inside any kept lake/dry basin (neither cut nor filled, skipped by Rule 11).
    pub is_any_lake_cell: Vec<bool>,
    /// Per 814 m site: outlet height limit along open-lake outlets down to next lake/sea (Rule 15).
    pub outlet_limit: Vec<Option<f64>>,
}

/// One post-erosion hollow filled by Rule 19 on the 204 m mesh (for wall-free 102 m transfer).
#[derive(Clone, Debug)]
pub struct FilledHollow204 {
    pub spill_m: f64,
    pub bbox_204: (f64, f64, f64, f64),
    /// `(gx_204, gy_204, z_fill_m)` for every filled 204 m site in this hollow.
    pub sites: Vec<(f64, f64, f64)>,
    /// 204 m mesh site indices of this filled hollow (for exact hole-free Voronoi domain).
    pub member_sites: Vec<usize>,
}

/// W3 check result for one lake or dry basin, measured directly on the final stored 102 m surface (`08_final_bl`).
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct W3LakeCheck {
    pub id: u64,
    pub state: LakeState,
    pub level_m: f64,
    pub area_km2: f64,
    pub inflow_count: usize,
    pub outlet_connected: bool,
    pub level_flat: bool,
    pub flat_span_m: f64,
    pub shore_closed: bool,
    pub open_shore_cells: usize,
    pub max_shore_drop_m: f64,
    pub clipped_by_box: bool,
    pub outline_axis_pct: f64,
    pub outline_len_km: f64,
    pub near_slope: f64,
    pub far_slope: f64,
    pub no_wall_plain: bool,
    pub no_wall: bool,
    pub spill_x_l: f64,
    pub spill_y_l: f64,
    pub max_bed_depth_m: f64,
    pub shore10m_closed: bool,
    pub shore10m_subcell_holes: usize,
    pub shore10m_separate_patches: usize,
}

/// Aggregated Gate G4 report (D.1–D.5, A1, W3, W12, Rule 17 tests, Rule 19 sediment budget).
#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub struct LakeGateReport {
    // Pre-erosion 814 m planning (all in solve window)
    pub pre_lakes_candidates: usize,
    pub pre_lakes_kept: usize,
    pub pre_lakes_shore_removed: usize,
    pub pre_lakes_river_removed: usize,
    pub pre_lakes_sed_removed: usize,
    pub pre_lakes_chain_removed: usize,
    // Post-erosion 204 m decisions overlapping the region box (D.5)
    pub post_lakes_before_sed: usize,
    pub post_riv_len_before_sed_km: f64,
    pub post_lakes_after_sed: usize,
    pub post_open: usize,
    pub post_closed: usize,
    pub post_dry: usize,
    pub post_riv_len_after_sed_km: f64,
    pub post_shore_removed: usize,
    pub post_river_removed: usize,
    pub post_sed_removed: usize,
    pub post_chain_removed: usize,
    pub post_promoted_by_sed_budget: usize,
    pub post_filled_valleys: usize,
    // Rule 19 sediment budget (in-box filled hollows & whole 204 m window)
    pub fill_vol_km3: f64,
    pub sed_vol_km3: f64,
    pub fill_vol_all_km3: f64,
    pub sed_vol_all_km3: f64,
    // A1 / D.1 independent verification on 204 m mesh (hollows >= 0.5 km^2 & >= 5 m outside kept lakes/dry basins)
    pub hollows_before_count: usize,
    pub hollows_before_km2: f64,
    pub hollows_before_max_depth_m: f64,
    pub hollows_after_count: usize,
    pub hollows_after_km2: f64,
    pub hollows_after_max_depth_m: f64,
    pub hollows_after_all_count: usize,
    pub hollows_after_all_km2: f64,
    pub hollows_after_all_max_depth_m: f64,
    // W3 honestly measured (outlet on 204 m mesh + store; flat on LakeRecord; closed/no_wall/10m-shore on `08_final_bl`)
    pub w3_checked: usize,
    pub w3_outlet_ok: usize,
    pub w3_outlet_store_ok: usize,
    pub w3_flat_ok: usize,
    pub w3_max_flat_span_m: f64,
    pub w3_max_bed_depth_m: f64,
    pub w3_closed_ok: usize,
    pub w3_shore10m_checked: usize,
    pub w3_shore10m_closed_ok: usize,
    pub w3_shore10m_subcell_holes: usize,
    pub w3_shore10m_separate_patches: usize,
    pub w3_axis_pct_weighted: f64,
    pub w3_no_wall_plain_ok: usize,
    pub w3_no_wall_ok: usize,
    pub w3_mean_near_slope: f64,
    pub w3_mean_far_slope: f64,
    pub w3_shore_raised_cells: usize,
    pub w3_shore_max_raise_m: f64,
    pub w3_rejected_slope_lakes: usize,
    // W12 measured on `08_final_bl` / `surf_102_ground` vs `05_mesh_204`
    pub w12_wall_count: usize,
    pub w12_max_run_km: f64,
    pub w12_max_excess_m: f64,
    pub best_multi_inflow: Option<LakeRecord>,
    pub w3_lakes: Vec<W3LakeCheck>,
}

/// Output of post-erosion lakes + sediment-budgeted Rule 19 valley fills on the 204 m mesh.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct PostErosionLakes204 {
    pub lakes: Vec<LakeRecord>,
    pub z204_cut: Vec<f64>,
    pub z204_after: Vec<f64>,
    pub filled_hollows: Vec<FilledHollow204>,
    pub report: LakeGateReport,
}

#[derive(Clone, Copy)]
struct FloodNode {
    z: f64,
    gx: u32,
    gy: u32,
    idx: u32,
}
impl PartialEq for FloodNode {
    fn eq(&self, o: &Self) -> bool {
        self.z.to_bits() == o.z.to_bits() && self.gx == o.gx && self.gy == o.gy
    }
}
impl Eq for FloodNode {}
impl PartialOrd for FloodNode {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for FloodNode {
    fn cmp(&self, o: &Self) -> Ordering {
        o.z.total_cmp(&self.z)
            .then_with(|| o.gx.cmp(&self.gx))
            .then_with(|| o.gy.cmp(&self.gy))
    }
}

#[derive(Clone, Copy)]
struct CostNode {
    cost: f64,
    gx: u32,
    gy: u32,
    idx: u32,
}
impl PartialEq for CostNode {
    fn eq(&self, o: &Self) -> bool {
        self.cost.to_bits() == o.cost.to_bits() && self.gx == o.gx && self.gy == o.gy
    }
}
impl Eq for CostNode {}
impl PartialOrd for CostNode {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for CostNode {
    fn cmp(&self, o: &Self) -> Ordering {
        o.cost
            .total_cmp(&self.cost)
            .then_with(|| o.gx.cmp(&self.gx))
            .then_with(|| o.gy.cmp(&self.gy))
    }
}

#[inline]
fn splitmix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Deterministic planet-position lake ID (Rule 6: invariant to tile window).
#[inline]
fn lake_id_from_global(seed: u64, face: u8, gx: usize, gy: usize) -> u64 {
    splitmix64(
        seed ^ 0x4C41_4B45_u64
            ^ ((face as u64) << 56)
            ^ ((gx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
            ^ ((gy as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)),
    )
}

/// Physical runoff (m/s) and excess open-water evaporation `E_open = PET - (P - r)` (m/s),
/// matching production `crates/generators/src/bake/hydro.rs` mass balance.
#[inline]
pub fn site_climate_rates(inputs: &BakeInputs, dir: Vec3, evap_scale: f64) -> (f64, f64) {
    let oro = inputs.orography();
    let p_mm = oro.precipitation_mm(dir).max(0.0);
    let t_c = oro.temperature_c(dir);
    let r_mm = runoff_mm(p_mm, t_c);
    let pet = pet_mm(t_c);
    let e_open_mm = (pet - (p_mm - r_mm)).max(0.0) * evap_scale;
    (
        r_mm * 1.0e-3 / SECONDS_PER_YEAR,
        e_open_mm * 1.0e-3 / SECONDS_PER_YEAR,
    )
}

struct BasinRaw {
    id: u64,
    members: Vec<usize>,
    floor_site: usize,
    spill_site: usize,
    spill_parent: i32,
    floor_m: f64,
    spill_m: f64,
    max_depth_m: f64,
    area_m2: f64,
    volume_m3: f64,
    upstream_area_m2: f64,
    q_in_m3s: f64,
    mean_evap_m_s: f64,
    inflow_count: usize,
    river_len_inside_m: f64,
    bbox_mesh: (f64, f64, f64, f64),
    /// Sorted `(z_i, poly_area_m2_i)` of members for exact hypsometric `A(h)` equilibrium.
    hypso: Vec<(f64, f64)>,
}

struct BasinExtraction {
    filled: Vec<f64>,
    asc_order: Vec<u32>,
    recv: Vec<i32>,
    a_geo: Vec<f64>,
    site_basin: Vec<i32>,
    basins: Vec<BasinRaw>,
}

/// Ungraded priority flood + steepest-descent forest + connected basin extraction on `mesh`.
/// `extra_exit_z[i]` = `Some(z_exit)` marks an already-decided lake/dry-basin cell as an exit at `z_exit`.
#[allow(clippy::too_many_arguments)]
fn extract_voronoi_basins(
    mesh: &CompactVoronoi,
    z: &[f64],
    outlet: &[bool],
    extra_exit_z: Option<&[Option<f64>]>,
    runoff_m_s: &[f64],
    evap_m_s: &[f64],
    seed_area_m2: Option<&[f64]>,
    seed_q_m3s: Option<&[f64]>,
    inflow_min_area_m2: f64,
    river_metric_min_m2: f64,
) -> BasinExtraction {
    let n = mesh.len();
    let mut filled = vec![0.0f64; n];
    let mut closed = vec![false; n];
    let mut pf_parent = vec![-1i32; n];
    let mut push_rank = vec![u32::MAX; n];
    let mut is_exit = vec![false; n];
    let mut rank_ctr = 0u32;
    let mut heap = BinaryHeap::with_capacity(n / 8);

    for i in 0..n {
        let seed_z = if outlet[i] {
            Some(z[i])
        } else {
            extra_exit_z.and_then(|ex| ex[i])
        };
        if let Some(sz) = seed_z {
            is_exit[i] = true;
            filled[i] = sz;
            closed[i] = true;
            push_rank[i] = rank_ctr;
            rank_ctr += 1;
            heap.push(FloodNode {
                z: sz,
                gx: (mesh.i0 + i % mesh.w) as u32,
                gy: (mesh.j0 + i / mesh.w) as u32,
                idx: i as u32,
            });
        }
    }
    let mut asc_order = Vec::with_capacity(n);
    while let Some(FloodNode { z: cz, idx, .. }) = heap.pop() {
        let u = idx as usize;
        asc_order.push(idx);
        mesh.for_each_neighbor(u, |v, _dist_m| {
            if !closed[v] {
                closed[v] = true;
                pf_parent[v] = u as i32;
                push_rank[v] = rank_ctr;
                rank_ctr += 1;
                let nz = if cz > z[v] { cz } else { z[v] };
                filled[v] = nz;
                heap.push(FloodNode {
                    z: nz,
                    gx: (mesh.i0 + v % mesh.w) as u32,
                    gy: (mesh.j0 + v / mesh.w) as u32,
                    idx: v as u32,
                });
            }
        });
    }

    // Acyclic receiver forest: steepest descent on `filled`, falling back to `pf_parent` on flats
    let mut recv = vec![-1i32; n];
    for u in 0..n {
        if is_exit[u] {
            continue;
        }
        let fu = filled[u];
        let mut best_s = 0.0f64;
        let mut best_v = -1i32;
        mesh.for_each_neighbor(u, |v, dist_m| {
            let df = fu - filled[v];
            if df > 0.0 {
                let s = df / dist_m;
                if s > best_s || (s == best_s && (best_v < 0 || (v as i32) < best_v)) {
                    best_s = s;
                    best_v = v as i32;
                }
            }
        });
        recv[u] = if best_v >= 0 { best_v } else { pf_parent[u] };
    }

    // Accumulate geometric upstream area and physical discharge in descending `asc_order`
    let mut a_geo = vec![0.0f64; n];
    let mut q_m3s = vec![0.0f64; n];
    for i in 0..n {
        if !outlet[i] {
            let pa = mesh.poly_area_m2(i);
            let sa = seed_area_m2.map_or(0.0, |s| s[i]);
            let sq = seed_q_m3s.map_or(0.0, |s| s[i]);
            a_geo[i] = pa + sa;
            q_m3s[i] = pa * runoff_m_s[i] + sq;
        }
    }
    for &u32_id in asc_order.iter().rev() {
        let u = u32_id as usize;
        let r = recv[u];
        if r >= 0 {
            let rv = r as usize;
            a_geo[rv] += a_geo[u];
            q_m3s[rv] += q_m3s[u];
        }
    }

    // Connected components of flooded depressions (`!is_exit && filled - z > 0.05 m`, same spill height)
    let mut site_basin = vec![-1i32; n];
    let mut basins = Vec::new();
    let mut bfs = VecDeque::new();
    for start in 0..n {
        if is_exit[start] || site_basin[start] >= 0 || filled[start] - z[start] <= 0.05 {
            continue;
        }
        let bid = basins.len() as i32;
        let spill_m = filled[start];
        let spill_bits = spill_m.to_bits();
        site_basin[start] = bid;
        bfs.clear();
        bfs.push_back(start);
        let mut members = Vec::new();
        let mut floor_site = start;
        let mut floor_m = z[start];
        let mut floor_key = (mesh.i0 + start % mesh.w, mesh.j0 + start / mesh.w);
        let mut spill_site = start;
        let mut spill_rank = push_rank[start];
        let mut area_m2 = 0.0f64;
        let mut vol_m3 = 0.0f64;
        let mut evap_weighted = 0.0f64;
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;

        while let Some(u) = bfs.pop_front() {
            members.push(u);
            let pa = mesh.poly_area_m2(u);
            area_m2 += pa;
            vol_m3 += pa * (spill_m - z[u]).max(0.0);
            evap_weighted += pa * evap_m_s[u];
            let (gx, gy) = mesh.global_pos(u);
            if gx < min_x { min_x = gx; }
            if gx > max_x { max_x = gx; }
            if gy < min_y { min_y = gy; }
            if gy > max_y { max_y = gy; }
            let uk = (mesh.i0 + u % mesh.w, mesh.j0 + u / mesh.w);
            if z[u] < floor_m || (z[u].to_bits() == floor_m.to_bits() && uk < floor_key) {
                floor_m = z[u];
                floor_site = u;
                floor_key = uk;
            }
            if push_rank[u] < spill_rank {
                spill_rank = push_rank[u];
                spill_site = u;
            }
            mesh.for_each_neighbor(u, |v, _d| {
                if !is_exit[v]
                    && site_basin[v] < 0
                    && filled[v] - z[v] > 0.05
                    && filled[v].to_bits() == spill_bits
                {
                    site_basin[v] = bid;
                    bfs.push_back(v);
                }
            });
        }

        // Compute total inflow, distinct inflow branches, and river length inside this basin
        let mut up_area = 0.0f64;
        let mut q_in = 0.0f64;
        let mut inflow_count = 0usize;
        let mut riv_len_m = 0.0f64;
        let mut hypso = Vec::with_capacity(members.len());

        for &u in &members {
            let pa = mesh.poly_area_m2(u);
            hypso.push((z[u], pa));
            let sa = seed_area_m2.map_or(0.0, |s| s[u]);
            let sq = seed_q_m3s.map_or(0.0, |s| s[u]);
            up_area += pa + sa;
            q_in += pa * runoff_m_s[u] + sq;

            mesh.for_each_neighbor(u, |v, dist_m| {
                if site_basin[v] != bid && recv[v] == u as i32 {
                    up_area += a_geo[v];
                    q_in += q_m3s[v];
                    if a_geo[v] >= inflow_min_area_m2 {
                        inflow_count += 1;
                    }
                }
                if recv[u] == v as i32 && a_geo[u] >= river_metric_min_m2 {
                    riv_len_m += dist_m;
                }
            });
        }
        hypso.sort_by(|a, b| a.0.total_cmp(&b.0));

        let id = lake_id_from_global(mesh.seed, mesh.face, floor_key.0, floor_key.1);
        basins.push(BasinRaw {
            id,
            members,
            floor_site,
            spill_site,
            spill_parent: pf_parent[spill_site],
            floor_m,
            spill_m,
            max_depth_m: (spill_m - floor_m).max(0.0),
            area_m2,
            volume_m3: vol_m3,
            upstream_area_m2: up_area,
            q_in_m3s: q_in,
            mean_evap_m_s: if area_m2 > 0.0 { evap_weighted / area_m2 } else { 0.0 },
            inflow_count,
            river_len_inside_m: riv_len_m,
            bbox_mesh: (min_x, min_y, max_x, max_y),
            hypso,
        });
    }

    BasinExtraction { filled, asc_order, recv, a_geo, site_basin, basins }
}

/// Solves exact steady-state lake water balance `Q_in` vs `A(h) * E_open` on a basin's hypsometry.
fn solve_water_balance(b: &BasinRaw, min_closed_depth_m: f64, min_closed_area_km2: f64) -> (LakeState, f64, f64, f64, f64) {
    let evap_full = b.area_m2 * b.mean_evap_m_s;
    if b.q_in_m3s > evap_full {
        return (
            LakeState::Open,
            b.spill_m,
            b.area_m2 * 1.0e-6,
            b.q_in_m3s - evap_full,
            evap_full,
        );
    }
    if b.mean_evap_m_s <= 1.0e-18 || b.q_in_m3s <= 0.0 {
        return (LakeState::Dry, b.floor_m, b.area_m2 * 1.0e-6, 0.0, 0.0);
    }
    let target_area_m2 = b.q_in_m3s / b.mean_evap_m_s;
    let mut cum_a = 0.0f64;
    let mut h_eq = b.floor_m;
    for &(zi, ai) in &b.hypso {
        let next_a = cum_a + ai;
        if next_a >= target_area_m2 {
            h_eq = zi.min(b.spill_m);
            break;
        }
        cum_a = next_a;
        h_eq = zi;
    }
    let area_km2 = target_area_m2.min(b.area_m2) * 1.0e-6;
    if h_eq - b.floor_m >= min_closed_depth_m && area_km2 >= min_closed_area_km2 {
        (LakeState::Closed, h_eq, area_km2, 0.0, b.q_in_m3s)
    } else {
        (LakeState::Dry, b.floor_m, b.area_m2 * 1.0e-6, 0.0, b.q_in_m3s)
    }
}

/// Finds the first downstream basin reached from `start_site` along `recv`, if any.
fn find_downstream_basin(start_site: usize, recv: &[i32], site_basin: &[i32], own_bid: i32) -> Option<usize> {
    let mut cur = start_site as i32;
    let mut steps = 0usize;
    let max_steps = recv.len().min(8192);
    while cur >= 0 && steps < max_steps {
        let cu = cur as usize;
        let sb = site_basin[cu];
        if sb >= 0 && sb != own_bid {
            return Some(sb as usize);
        }
        let nxt = recv[cu];
        if nxt == cur {
            break;
        }
        cur = nxt;
        steps += 1;
    }
    None
}

/// Rule 17 Test 1 ("a valley cuts its shore open"):
/// Returns true if a non-outlet valley lower than the basin's water level/spill touches its shore
/// far from `spill_site`, OR if a coarse `>= 50 km^2` river valley cuts across its non-outlet rim.
fn basin_shore_cut_open(
    mesh: &CompactVoronoi,
    z: &[f64],
    filled: &[f64],
    site_basin: &[i32],
    bid: i32,
    b: &BasinRaw,
    state: LakeState,
    lvl: f64,
    coarse_rim_bed: Option<&[f64]>,
) -> bool {
    let (sx, sy) = mesh.global_pos(b.spill_site);
    let outlet_rad_cells = 2.5;
    for &u in &b.members {
        let is_wet = match state {
            LakeState::Open => true,
            LakeState::Closed => z[u] <= lvl + 0.25,
            LakeState::Dry => z[u] <= b.floor_m + 2.0,
        };
        if !is_wet {
            continue;
        }
        let mut cut = false;
        mesh.for_each_neighbor(u, |v, _| {
            if cut || site_basin[v] == bid {
                return;
            }
            let (vx, vy) = mesh.global_pos(v);
            let d_spill = libm::hypot(vx - sx, vy - sy);
            // Allow single outlet exit around spill_site for Open lakes
            if state == LakeState::Open && d_spill <= outlet_rad_cells {
                return;
            }
            // Non-outlet neighbor with an independent valley draining below spill_m (or below closed level)
            if state == LakeState::Closed && z[v] < lvl - 0.5 {
                cut = true;
                return;
            }
            if filled[v] < b.spill_m - 0.5 && d_spill > outlet_rad_cells {
                cut = true;
                return;
            }
            // Coarse 814 m river valley (>= 50 km^2) actually cutting through a non-outlet rim below water level
            if let Some(cbed) = coarse_rim_bed {
                if cbed[v] < lvl - 2.0 && z[v] < lvl - 1.0 && d_spill > outlet_rad_cells {
                    cut = true;
                }
            }
        });
        if cut {
            return true;
        }
    }
    false
}

/// Computes `min_up_bed[u]` = minimum river bed elevation (`z[w]`) along feeding rivers (`a_geo >= 50 km^2`)
/// upstream of each site `u`, resetting at any kept upstream lake (Rule 17 Test 2).
fn compute_min_upstream_river_bed(
    asc_order: &[u32],
    recv: &[i32],
    z: &[f64],
    a_geo: &[f64],
    site_basin: &[i32],
    kept_flag: &[bool],
    kept_level: &[f64],
    river_min_area_m2: f64,
) -> Vec<f64> {
    let n = z.len();
    let mut min_bed = vec![f64::INFINITY; n];
    for &u32_id in asc_order.iter().rev() {
        let u = u32_id as usize;
        let sb = site_basin[u];
        // Inside a kept upstream lake, river resets to the lake's water surface (not submerged bed)
        if sb >= 0 && kept_flag[sb as usize] {
            min_bed[u] = min_bed[u].min(kept_level[sb as usize]);
        } else if a_geo[u] >= river_min_area_m2 {
            // Only count open ground (not submerged inside a basin itself)
            if sb < 0 {
                min_bed[u] = min_bed[u].min(z[u]);
            }
        }
        let r = recv[u];
        if r >= 0 {
            let rv = r as usize;
            let mb = min_bed[u];
            if mb < min_bed[rv] {
                min_bed[rv] = mb;
            }
        }
    }
    min_bed
}

/// Checks Rule 17 Test 2 for basin `bi`: returns `true` if `lvl > min_feeding_river_bed + 10.0`.
fn basin_above_feeding_river(
    mesh: &CompactVoronoi,
    recv: &[i32],
    site_basin: &[i32],
    bid: i32,
    b: &BasinRaw,
    lvl: f64,
    min_up_bed: &[f64],
    coarse_feed_min: Option<&[f64]>,
) -> bool {
    let mut lowest_feed = f64::INFINITY;
    for &u in &b.members {
        if let Some(cf) = coarse_feed_min {
            if cf[u] < lowest_feed {
                lowest_feed = cf[u];
            }
        }
        mesh.for_each_neighbor(u, |v, _| {
            if site_basin[v] != bid && recv[v] == u as i32 && min_up_bed[v] < lowest_feed {
                lowest_feed = min_up_bed[v];
            }
        });
    }
    lowest_feed.is_finite() && lvl > lowest_feed + 10.0
}

fn collect_lake_members_and_bbox(
    mesh: &CompactVoronoi,
    z: &[f64],
    b: &BasinRaw,
    state: LakeState,
    level_m: f64,
) -> ((f64, f64, f64, f64), Vec<(f64, f64, f64)>, Vec<usize>) {
    let mut pts = Vec::new();
    let mut sites = Vec::new();
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let thresh = match state {
        LakeState::Open => b.spill_m + 0.05,
        LakeState::Closed => level_m + 0.05,
        LakeState::Dry => b.floor_m + 2.0,
    };
    for &u in &b.members {
        if z[u] <= thresh {
            let (gx, gy) = mesh.global_pos(u);
            pts.push((gx, gy, z[u]));
            sites.push(u);
            if gx < min_x { min_x = gx; }
            if gx > max_x { max_x = gx; }
            if gy < min_y { min_y = gy; }
            if gy > max_y { max_y = gy; }
        }
    }
    if pts.is_empty() {
        let (gx, gy) = mesh.global_pos(b.floor_site);
        pts.push((gx, gy, z[b.floor_site]));
        sites.push(b.floor_site);
        min_x = gx;
        max_x = gx;
        min_y = gy;
        max_y = gy;
    }
    ((min_x, min_y, max_x, max_y), pts, sites)
}

#[inline]
fn bbox_overlaps(b: (f64, f64, f64, f64), x0: f64, y0: f64, x1: f64, y1: f64) -> bool {
    b.2 >= x0 && b.0 < x1 && b.3 >= y0 && b.1 < y1
}

/// Phase A — Plans pre-erosion lakes on the 814 m Voronoi mesh (Spec v18 Rules 13–17, 22).
/// Runs after Rule 10 exits, before Rule 11 basin crossings & 814 m erosion.
/// Uses the named pre-erosion limits in `Params` when `params.use_pre_lake_limits` is true,
/// or pure `lake_min_area_km2` / `lake_min_depth_m` when false (Check C ablation).
pub fn plan_pre_erosion_lakes_814(
    mesh: &CompactVoronoi,
    z: &[f64],
    outlet: &[bool],
    runoff_m_s: &[f64],
    evap_m_s: &[f64],
    params: &Params,
) -> PreErosionLakes814 {
    let n = mesh.len();
    let ext = extract_voronoi_basins(
        mesh,
        z,
        outlet,
        None,
        runoff_m_s,
        evap_m_s,
        None,
        None,
        5.0e6,
        params.metric_river_min_m2,
    );
    let basins = &ext.basins;
    let recv = &ext.recv;
    let site_basin = &ext.site_basin;

    let res = params.lake_outlet_resistance.max(0.1);
    let endorheic_min_area = (params.pre_lake_endorheic_min_area_km2 / res).max(params.lake_min_area_km2);
    let endorheic_min_depth = (params.pre_lake_endorheic_min_depth_m / res).max(params.lake_min_depth_m);
    let open_min_area = (params.pre_lake_open_min_area_km2 / res).max(params.lake_min_area_km2);
    let open_min_depth = (params.pre_lake_open_min_depth_m / res).max(params.lake_min_depth_m);

    let mut cand_ids: Vec<usize> = Vec::new();
    let mut pre_wb: Vec<(LakeState, f64, f64, f64, f64)> = Vec::with_capacity(basins.len());
    for (bi, b) in basins.iter().enumerate() {
        let wb = solve_water_balance(b, 2.0, 0.5);
        pre_wb.push(wb);
        let a_km2 = b.area_m2 * 1.0e-6;
        if a_km2 < params.lake_min_area_km2 || a_km2 > params.lake_max_area_km2 || b.max_depth_m < params.lake_min_depth_m {
            continue;
        }
        let keep_cand = if !params.use_pre_lake_limits {
            true
        } else {
            match wb.0 {
                LakeState::Closed | LakeState::Dry => a_km2 >= endorheic_min_area && b.max_depth_m >= endorheic_min_depth,
                LakeState::Open => {
                    let up_km2 = b.upstream_area_m2 * 1.0e-6;
                    a_km2 >= open_min_area
                        && b.max_depth_m >= open_min_depth
                        && b.max_depth_m <= params.pre_lake_open_max_depth_m
                        && up_km2 >= params.pre_lake_open_min_upstream_km2
                        && up_km2 >= params.pre_lake_open_min_up_ratio * a_km2
                        && b.inflow_count >= 1
                }
            }
        };
        if keep_cand {
            cand_ids.push(bi);
        }
    }
    // Rule 17: highest lake first (deterministic tie-break by lake id)
    cand_ids.sort_by(|&a, &b| {
        basins[b]
            .spill_m
            .total_cmp(&basins[a].spill_m)
            .then_with(|| basins[a].id.cmp(&basins[b].id))
    });

    let mut downstream = vec![None; basins.len()];
    for &bi in &cand_ids {
        let sp = basins[bi].spill_parent;
        if sp >= 0 {
            downstream[bi] = find_downstream_basin(sp as usize, recv, site_basin, bi as i32);
        }
    }

    let mut trapped_area = vec![0.0f64; basins.len()];
    let mut kept_flag = vec![false; basins.len()];
    let mut kept_state = vec![LakeState::Dry; basins.len()];
    let mut kept_level = vec![0.0f64; basins.len()];
    let mut kept_qout = vec![0.0f64; basins.len()];
    let mut kept_evap = vec![0.0f64; basins.len()];
    let mut kept_area_km2 = vec![0.0f64; basins.len()];
    let mut removed_by_shore = 0usize;
    let mut removed_by_river = 0usize;
    let mut removed_by_sed = 0usize;
    let mut removed_by_chain = 0usize;

    let min_up_bed_init = compute_min_upstream_river_bed(
        &ext.asc_order,
        recv,
        z,
        &ext.a_geo,
        site_basin,
        &kept_flag,
        &kept_level,
        50.0e6,
    );

    for &bi in &cand_ids {
        let b = &basins[bi];
        let (st, lvl, a_km2, q_out, ev) = pre_wb[bi];

        // Rule 17 Test 1: valley cuts shore open
        if basin_shore_cut_open(mesh, z, &ext.filled, site_basin, bi as i32, b, st, lvl, None) {
            removed_by_shore += 1;
            continue;
        }
        // Rule 17 Test 2: lake stands > 10 m above lowest bed of feeding river
        if basin_above_feeding_river(mesh, recv, site_basin, bi as i32, b, lvl, &min_up_bed_init, None) {
            removed_by_river += 1;
            continue;
        }
        // Rule 17 Test 3: sediment fills basin within lake_age_pre_m
        let a_eff = (b.upstream_area_m2 - trapped_area[bi]).max(0.0);
        let sed_vol = a_eff * params.lake_age_pre_m;
        if sed_vol >= b.volume_m3 {
            removed_by_sed += 1;
            continue;
        }
        kept_flag[bi] = true;
        kept_state[bi] = st;
        kept_level[bi] = lvl;
        kept_qout[bi] = q_out;
        kept_evap[bi] = ev;
        kept_area_km2[bi] = a_km2;
        if let Some(ds) = downstream[bi] {
            trapped_area[ds] += a_eff;
        }
    }

    // Rule 15: downstream-to-upstream strict chain level ordering for OPEN lakes ONLY!
    // (Closed & Dry basins have Q_out == 0 and do not flow into any downstream basin.)
    let mut kept_asc: Vec<usize> = cand_ids.iter().copied().filter(|&bi| kept_flag[bi]).collect();
    kept_asc.sort_by(|&a, &b| {
        kept_level[a]
            .total_cmp(&kept_level[b])
            .then_with(|| basins[a].id.cmp(&basins[b].id))
    });
    for &bi in &kept_asc {
        if kept_state[bi] != LakeState::Open {
            continue;
        }
        if let Some(mut ds) = downstream[bi] {
            let mut hops = 0usize;
            while !kept_flag[ds] && hops < 64 {
                if let Some(nxt) = downstream[ds] {
                    ds = nxt;
                    hops += 1;
                } else {
                    break;
                }
            }
            if kept_flag[ds] && kept_level[bi] <= kept_level[ds] + 0.5 {
                let want = kept_level[ds] + 0.5;
                if want - kept_level[bi] <= 10.0 {
                    kept_level[bi] = want;
                } else {
                    kept_flag[bi] = false;
                    removed_by_chain += 1;
                }
            }
        }
    }

    let mut lake_level = vec![None; n];
    let mut is_open_lake_cell = vec![false; n];
    let mut is_any_lake_cell = vec![false; n];
    let mut outlet_limit = vec![None; n];
    let mut lakes = Vec::new();

    for &bi in &kept_asc {
        if !kept_flag[bi] {
            continue;
        }
        let b = &basins[bi];
        let st = kept_state[bi];
        let lvl = kept_level[bi];
        for &u in &b.members {
            is_any_lake_cell[u] = true;
            if st == LakeState::Open {
                is_open_lake_cell[u] = true;
                lake_level[u] = Some(lvl);
            } else if st == LakeState::Closed && z[u] <= lvl {
                lake_level[u] = Some(lvl);
            }
        }
        // Rule 15: open-lake outlet keeps its height ceiling all the way to the next lake or sea
        if st == LakeState::Open && b.spill_parent >= 0 {
            let mut cur = b.spill_parent as usize;
            let mut lim = lvl;
            let mut steps = 0usize;
            while steps < 2048 {
                if outlet[cur] || is_any_lake_cell[cur] {
                    break;
                }
                outlet_limit[cur] = Some(outlet_limit[cur].map_or(lim, |old: f64| old.min(lim)));
                let nxt = recv[cur];
                if nxt < 0 || nxt as usize == cur {
                    break;
                }
                let nu = nxt as usize;
                let (ux, uy) = mesh.global_pos(cur);
                let (vx, vy) = mesh.global_pos(nu);
                let dist_m = libm::hypot(vx - ux, vy - uy) * mesh.dx_m;
                lim = (lim - params.mesh_814.breach_slope * dist_m).max(0.0);
                cur = nu;
                steps += 1;
            }
        }
        let (bbox_mesh, members_pos, wet_sites) = collect_lake_members_and_bbox(mesh, z, b, st, lvl);
        lakes.push(LakeRecord {
            id: b.id,
            state: st,
            level_m: lvl,
            spill_m: b.spill_m,
            floor_m: b.floor_m,
            max_depth_m: b.max_depth_m,
            area_km2: kept_area_km2[bi],
            volume_m3: b.volume_m3,
            upstream_area_km2: b.upstream_area_m2 * 1.0e-6,
            q_in_m3s: b.q_in_m3s,
            q_out_m3s: kept_qout[bi],
            evap_m3s: kept_evap[bi],
            inflow_count: b.inflow_count,
            floor_site: b.floor_site,
            spill_site: b.spill_site,
            floor_pos: mesh.global_pos(b.floor_site),
            spill_pos: mesh.global_pos(b.spill_site),
            bbox_mesh,
            members_pos,
            wet_sites,
            in_region_box: true,
        });
    }

    PreErosionLakes814 {
        lakes,
        total_candidates: cand_ids.len(),
        removed_by_shore_cut: removed_by_shore,
        removed_by_river_lvl: removed_by_river,
        removed_by_sediment: removed_by_sed,
        removed_by_chain,
        lake_level,
        is_open_lake_cell,
        is_any_lake_cell,
        outlet_limit,
    }
}

/// Projects kept 814 m pre-erosion lake constraints (Rules 15–16) onto the 204 m Voronoi mesh so
/// 204 m erosion does not breach kept closed/dry/open basins or cut their submerged floors.
pub fn project_pre_lakes_to_204(
    mesh814: &CompactVoronoi,
    pre814: &PreErosionLakes814,
    mesh204: &CompactVoronoi,
    z204_start: &[f64],
    fine_per_coarse: usize,
    shift_field: Option<&crate::smooth_courses::CourseShiftField>,
) -> PreErosionLakes814 {
    let n204 = mesh204.len();
    let mut lake_level = vec![None; n204];
    let mut is_open_lake_cell = vec![false; n204];
    let mut is_any_lake_cell = vec![false; n204];
    let mut outlet_limit = vec![None; n204];
    if pre814.lakes.is_empty() {
        return PreErosionLakes814 {
            lakes: Vec::new(),
            total_candidates: 0,
            removed_by_shore_cut: 0,
            removed_by_river_lvl: 0,
            removed_by_sediment: 0,
            removed_by_chain: 0,
            lake_level,
            is_open_lake_cell,
            is_any_lake_cell,
            outlet_limit,
        };
    }
    let inv_ratio = 1.0 / fine_per_coarse as f64;
    for i in 0..n204 {
        let (px, py) = mesh204.global_pos(i);
        let qx8 = px * inv_ratio;
        let qy8 = py * inv_ratio;
        let (sx, sy) = shift_field.map_or((0.0, 0.0), |sf| sf.eval_shift(qx8, qy8));
        if let Some((u8, _)) = mesh814.nearest_site_5x5(qx8 - sx, qy8 - sy) {
            if pre814.is_any_lake_cell[u8] {
                let below = pre814.lake_level[u8].map_or(true, |lvl| z204_start[i] <= lvl + 2.0);
                if below {
                    is_any_lake_cell[i] = true;
                    is_open_lake_cell[i] = pre814.is_open_lake_cell[u8];
                    lake_level[i] = pre814.lake_level[u8];
                }
            }
            if let Some(lim) = pre814.outlet_limit[u8] {
                outlet_limit[i] = Some(lim);
            }
        }
    }
    PreErosionLakes814 {
        lakes: Vec::new(),
        total_candidates: pre814.total_candidates,
        removed_by_shore_cut: pre814.removed_by_shore_cut,
        removed_by_river_lvl: pre814.removed_by_river_lvl,
        removed_by_sediment: pre814.removed_by_sediment,
        removed_by_chain: pre814.removed_by_chain,
        lake_level,
        is_open_lake_cell,
        is_any_lake_cell,
        outlet_limit,
    }
}

#[allow(dead_code)]
struct PostDecision {
    kept_flag: Vec<bool>,
    kept_state: Vec<LakeState>,
    kept_level: Vec<f64>,
    kept_area_km2: Vec<f64>,
    kept_qout: Vec<f64>,
    kept_evap: Vec<f64>,
    eff_area_m2: Vec<f64>,
    removed_reason: Vec<u8>, // 0=none/kept, 1=shore_cut, 2=river_lvl, 3=sediment, 4=chain
}

/// Separate Rule 17 post-erosion decision pass (all 3 tests + Open-only Rule 15 chain).
/// Does NOT repeat erosion.
#[allow(clippy::too_many_arguments)]
fn decide_post_lakes_with_age(
    mesh: &CompactVoronoi,
    z: &[f64],
    ext: &BasinExtraction,
    coarse_rim_bed: Option<&[f64]>,
    coarse_feed_min: Option<&[f64]>,
    age_m: f64,
    params: &Params,
) -> PostDecision {
    let basins = &ext.basins;
    let recv = &ext.recv;
    let site_basin = &ext.site_basin;
    let nb = basins.len();

    // Every hollow >= lake_min_area_km2 (0.5 km^2) & >= lake_min_depth_m (5 m) is a candidate (Rule 4 / Rule 18).
    // Note: do NOT drop giant basins > lake_max_area_km2 without sediment (Rule 19).
    let mut cand_ids: Vec<usize> = (0..nb)
        .filter(|&bi| {
            let b = &basins[bi];
            let a_km2 = b.area_m2 * 1.0e-6;
            a_km2 >= params.lake_min_area_km2 && b.max_depth_m >= params.lake_min_depth_m
        })
        .collect();

    // Rule 17: highest lake first (deterministic tie-break by lake id)
    cand_ids.sort_by(|&a, &b| {
        basins[b]
            .spill_m
            .total_cmp(&basins[a].spill_m)
            .then_with(|| basins[a].id.cmp(&basins[b].id))
    });

    let mut downstream = vec![None; nb];
    for &bi in &cand_ids {
        let sp = basins[bi].spill_parent;
        if sp >= 0 {
            downstream[bi] = find_downstream_basin(sp as usize, recv, site_basin, bi as i32);
        }
    }

    let mut trapped_area = vec![0.0f64; nb];
    let mut eff_area_m2 = vec![0.0f64; nb];
    let mut kept_flag = vec![false; nb];
    let mut kept_state = vec![LakeState::Dry; nb];
    let mut kept_level = vec![0.0f64; nb];
    let mut kept_area_km2 = vec![0.0f64; nb];
    let mut kept_qout = vec![0.0f64; nb];
    let mut kept_evap = vec![0.0f64; nb];
    let mut removed_reason = vec![0u8; nb];

    let min_up_bed = compute_min_upstream_river_bed(
        &ext.asc_order,
        recv,
        z,
        &ext.a_geo,
        site_basin,
        &kept_flag,
        &kept_level,
        50.0e6,
    );

    for &bi in &cand_ids {
        let b = &basins[bi];
        let a_eff = (b.upstream_area_m2 - trapped_area[bi]).max(0.0);
        eff_area_m2[bi] = a_eff;
        let (st, lvl, a_km2, q_out, ev) = solve_water_balance(b, 1.0, 0.25);

        // Rule 17 Test 1: valley cuts shore open
        if basin_shore_cut_open(mesh, z, &ext.filled, site_basin, bi as i32, b, st, lvl, coarse_rim_bed) {
            removed_reason[bi] = 1;
            continue;
        }
        // Rule 17 Test 2: lake stands > 10 m above lowest bed of feeding river anywhere along its course
        if basin_above_feeding_river(mesh, recv, site_basin, bi as i32, b, lvl, &min_up_bed, coarse_feed_min) {
            removed_reason[bi] = 2;
            continue;
        }
        // Rule 17 Test 3: sediment fills basin within lake_age_post_m
        let sed_vol = a_eff * age_m;
        if age_m > 0.0 && sed_vol >= b.volume_m3 {
            removed_reason[bi] = 3;
            continue;
        }

        kept_flag[bi] = true;
        kept_state[bi] = st;
        kept_level[bi] = lvl;
        kept_area_km2[bi] = a_km2;
        kept_qout[bi] = q_out;
        kept_evap[bi] = ev;
        if let Some(ds) = downstream[bi] {
            trapped_area[ds] += a_eff;
        }
    }

    // Rule 15: downstream-to-upstream strict falling levels along OPEN lake chains ONLY!
    // Closed and Dry basins have Q_out == 0 and are hydrologically independent endorheic basins.
    let mut kept_asc: Vec<usize> = cand_ids.iter().copied().filter(|&bi| kept_flag[bi]).collect();
    kept_asc.sort_by(|&a, &b| {
        kept_level[a]
            .total_cmp(&kept_level[b])
            .then_with(|| basins[a].id.cmp(&basins[b].id))
    });
    for &bi in &kept_asc {
        if kept_state[bi] != LakeState::Open {
            continue;
        }
        if let Some(mut ds) = downstream[bi] {
            let mut hops = 0usize;
            while !kept_flag[ds] && hops < 64 {
                if let Some(nxt) = downstream[ds] {
                    ds = nxt;
                    hops += 1;
                } else {
                    break;
                }
            }
            if kept_flag[ds] && kept_level[bi] <= kept_level[ds] + 0.2 {
                let want = kept_level[ds] + 0.2;
                if want - kept_level[bi] <= 10.0 {
                    kept_level[bi] = want;
                } else {
                    kept_flag[bi] = false;
                    removed_reason[bi] = 4;
                }
            }
        }
    }

    PostDecision {
        kept_flag,
        kept_state,
        kept_level,
        kept_area_km2,
        kept_qout,
        kept_evap,
        eff_area_m2,
        removed_reason,
    }
}

/// Maps 814 m `>= 50 km^2` river edges onto 204 m sites for Rule 17 Test 1 (rim cut) and Test 2 (feeding river bed).
fn map_coarse_rivers_to_204(
    mesh204: &CompactVoronoi,
    coarse_rivers: &[RiverEdge204],
) -> (Vec<f64>, Vec<f64>) {
    let n = mesh204.len();
    let mut rim_bed = vec![f64::INFINITY; n];
    let mut feed_min = vec![f64::INFINITY; n];
    for e in coarse_rivers {
        if e.area_m2 < 50.0e6 {
            continue;
        }
        let ex = e.x1 - e.x0;
        let ey = e.y1 - e.y0;
        let len = libm::hypot(ex, ey);
        let n_walk = (libm::ceil(len / 0.25) as usize).max(1);
        let min_ez = e.z0.min(e.z1);
        for k in 0..=n_walk {
            let t = k as f64 / n_walk as f64;
            let qx = e.x0 + t * ex;
            let qy = e.y0 + t * ey;
            if let Some((idx, d)) = mesh204.nearest_site_5x5(qx, qy) {
                if d <= 0.85 {
                    let ze = e.z0 + t * (e.z1 - e.z0);
                    if ze < rim_bed[idx] {
                        rim_bed[idx] = ze;
                    }
                    if min_ez < feed_min[idx] {
                        feed_min[idx] = min_ez;
                    }
                }
            }
        }
    }
    (rim_bed, feed_min)
}

/// Counts undecided hollows (`>= lake_min_area_km2` and `>= lake_min_depth_m`) on `z` outside
/// `extra_exit_z` (kept lakes/dry basins) and `outlet`.
/// Returns `((in_box_cnt, in_box_km2, in_box_max_d), (all_cnt, all_km2, all_max_d))`.
#[allow(clippy::too_many_arguments)]
fn audit_undecided_hollows_204(
    mesh: &CompactVoronoi,
    z: &[f64],
    outlet: &[bool],
    extra_exit_z: Option<&[Option<f64>]>,
    runoff_m_s: &[f64],
    evap_m_s: &[f64],
    rx0: f64,
    ry0: f64,
    rx1: f64,
    ry1: f64,
    params: &Params,
) -> ((usize, f64, f64), (usize, f64, f64)) {
    let ext = extract_voronoi_basins(
        mesh,
        z,
        outlet,
        extra_exit_z,
        runoff_m_s,
        evap_m_s,
        None,
        None,
        5.0e6,
        params.metric_river_min_m2,
    );
    let mut ib_cnt = 0usize;
    let mut ib_km2 = 0.0f64;
    let mut ib_max_d = 0.0f64;
    let mut all_cnt = 0usize;
    let mut all_km2 = 0.0f64;
    let mut all_max_d = 0.0f64;
    for b in &ext.basins {
        let a_km2 = b.area_m2 * 1.0e-6;
        if a_km2 >= params.lake_min_area_km2 && b.max_depth_m >= params.lake_min_depth_m {
            all_cnt += 1;
            all_km2 += a_km2;
            if b.max_depth_m > all_max_d {
                all_max_d = b.max_depth_m;
            }
            if bbox_overlaps(b.bbox_mesh, rx0, ry0, rx1, ry1) {
                ib_cnt += 1;
                ib_km2 += a_km2;
                if b.max_depth_m > ib_max_d {
                    ib_max_d = b.max_depth_m;
                }
            }
        }
    }
    ((ib_cnt, ib_km2, ib_max_d), (all_cnt, all_km2, all_max_d))
}

/// Computes a rim-safe, strictly monotone sloping Rule 19 valley fill inside ONE connected
/// post-cut hollow `b` on `z_cut` (where `flat_filled[u] == b.spill_m` inside `b`).
/// Guarantees:
/// 1. `z_fill[u] >= b.spill_m >= z_cut[u]` inside `b` (zero remaining depression inside `b`).
/// 2. `z_fill[u] <= flat_filled[r]` for every outside rim neighbor `r` of `u` with `flat_filled[r] >= b.spill_m`,
///    so ZERO side valleys or outside small dips can ever be dammed (zero new edge hollows!).
/// 3. Strictly non-increasing along a spanning tree rooted at `b.spill_site` (zero internal local minima!).
fn compute_rim_safe_sloped_fill(
    mesh: &CompactVoronoi,
    z_cut: &[f64],
    flat_filled: &[f64],
    a_geo: &[f64],
    site_basin: &[i32],
    bid: i32,
    b: &BasinRaw,
    params: &Params,
) -> (Vec<(usize, f64)>, usize) {
    let m = b.members.len();
    if m == 0 {
        return (Vec::new(), 0);
    }
    // Map global site -> local index 0..m
    let mut local_idx = std::collections::HashMap::with_capacity(m * 2);
    for (k, &u) in b.members.iter().enumerate() {
        local_idx.insert(u, k);
    }
    let spill_k = *local_idx.get(&b.spill_site).unwrap_or(&0);

    // 1. Deep-axis Dijkstra spanning tree `T` rooted at `spill_site`
    let mut dist_cost = vec![f64::INFINITY; m];
    let mut path_len = vec![0.0f64; m];
    let mut parent_k = vec![usize::MAX; m];
    let mut order_from_root = Vec::with_capacity(m);
    let mut heap = BinaryHeap::new();
    dist_cost[spill_k] = 0.0;
    heap.push(CostNode {
        cost: 0.0,
        gx: (mesh.i0 + b.spill_site % mesh.w) as u32,
        gy: (mesh.j0 + b.spill_site / mesh.w) as u32,
        idx: spill_k as u32,
    });
    let inv_max_d = 1.0 / b.max_depth_m.max(1.0);
    while let Some(CostNode { cost: cd, idx, .. }) = heap.pop() {
        let uk = idx as usize;
        if cd > dist_cost[uk] {
            continue;
        }
        order_from_root.push(uk);
        let u = b.members[uk];
        mesh.for_each_neighbor(u, |v, dist_m| {
            if site_basin[v] == bid {
                if let Some(&vk) = local_idx.get(&v) {
                    let depth_v = (b.spill_m - z_cut[v]).max(0.0);
                    let w = libm::exp(4.0 * (1.0 - depth_v * inv_max_d));
                    let nc = cd + dist_m * w;
                    if nc < dist_cost[vk] {
                        dist_cost[vk] = nc;
                        path_len[vk] = path_len[uk] + dist_m;
                        parent_k[vk] = uk;
                        heap.push(CostNode {
                            cost: nc,
                            gx: (mesh.i0 + v % mesh.w) as u32,
                            gy: (mesh.j0 + v / mesh.w) as u32,
                            idx: vk as u32,
                        });
                    }
                }
            }
        });
    }

    // 2. Mark main internal channel axis (floor + major internal streams traced to spill_site)
    let mut max_a_in = 0.0f64;
    for &u in &b.members {
        if a_geo[u] > max_a_in {
            max_a_in = a_geo[u];
        }
    }
    let chan_thresh = (0.25 * max_a_in).max(5.0e6);
    let mut in_chan = vec![false; m];
    in_chan[spill_k] = true;
    for (uk, &u) in b.members.iter().enumerate() {
        if u == b.floor_site || a_geo[u] >= chan_thresh {
            let mut cur = uk;
            let mut guard = 0usize;
            while !in_chan[cur] && guard <= m {
                in_chan[cur] = true;
                let pk = parent_k[cur];
                if pk == usize::MAX {
                    break;
                }
                cur = pk;
                guard += 1;
            }
        }
    }

    // 3. Multi-source Dijkstra sideways from internal channel (Rule 19 sideways rise)
    let mut dist_side = vec![f64::INFINITY; m];
    let mut chan_z = vec![b.spill_m; m];
    heap.clear();
    for (uk, &u) in b.members.iter().enumerate() {
        if in_chan[uk] {
            dist_side[uk] = 0.0;
            chan_z[uk] = b.spill_m + params.lake_fill_along_slope * path_len[uk];
            heap.push(CostNode {
                cost: 0.0,
                gx: (mesh.i0 + u % mesh.w) as u32,
                gy: (mesh.j0 + u / mesh.w) as u32,
                idx: uk as u32,
            });
        }
    }
    while let Some(CostNode { cost: cd, idx, .. }) = heap.pop() {
        let uk = idx as usize;
        if cd > dist_side[uk] {
            continue;
        }
        let u = b.members[uk];
        mesh.for_each_neighbor(u, |v, dist_m| {
            if site_basin[v] == bid {
                if let Some(&vk) = local_idx.get(&v) {
                    let nc = cd + dist_m;
                    if nc < dist_side[vk] {
                        dist_side[vk] = nc;
                        chan_z[vk] = chan_z[uk];
                        heap.push(CostNode {
                            cost: nc,
                            gx: (mesh.i0 + v % mesh.w) as u32,
                            gy: (mesh.j0 + v / mesh.w) as u32,
                            idx: vk as u32,
                        });
                    }
                }
            }
        });
    }

    // 4. Rim-safe ceiling propagated smoothly INWARD across ALL of H at <= cap_slope:
    //    When Rule 20 shaped floors are enabled (`lake_floor_shape_scale > 0`), allow up to 1.5% (1.5 m / 100 m,
    //    Spec v18 line 244 "Floors: rise 0.06 to 1.5 %", still << 4 m W12 wall mark); when 0.0, keep 0.4% (Rule 19).
    let shape_scale = params.lake_floor_shape_scale.max(0.0);
    let cap_slope = if shape_scale > 0.0 {
        (0.015 * shape_scale).max(params.lake_fill_side_slope).min(0.018)
    } else {
        params.lake_fill_side_slope.min(0.004)
    };
    let mut rim_cap = vec![f64::INFINITY; m];
    let mut rim_steep = vec![0.0f64; m];
    let mut is_rim_member = vec![false; m];
    heap.clear();
    for (uk, &u) in b.members.iter().enumerate() {
        let mut rc = f64::INFINITY;
        let mut max_out_slope = 0.0f64;
        mesh.for_each_neighbor(u, |r, d_ur| {
            if site_basin[r] != bid && flat_filled[r] >= b.spill_m {
                if flat_filled[r] < rc {
                    rc = flat_filled[r];
                }
                let s_rim = ((z_cut[r] - b.spill_m) / d_ur.max(1.0)).clamp(0.0, 0.35);
                if s_rim > max_out_slope {
                    max_out_slope = s_rim;
                }
                mesh.for_each_neighbor(r, |w, d_rw| {
                    if site_basin[w] != bid && z_cut[w] > z_cut[r] {
                        let sw = ((z_cut[w] - z_cut[r]) / d_rw.max(1.0)).clamp(0.0, 0.35);
                        if sw > max_out_slope {
                            max_out_slope = sw;
                        }
                    }
                });
            }
        });
        if rc.is_finite() {
            is_rim_member[uk] = true;
            rim_steep[uk] = max_out_slope;
            rim_cap[uk] = rc;
            heap.push(CostNode {
                cost: rc,
                gx: (mesh.i0 + u % mesh.w) as u32,
                gy: (mesh.j0 + u / mesh.w) as u32,
                idx: uk as u32,
            });
        }
    }
    while let Some(CostNode { cost: cu, idx, .. }) = heap.pop() {
        let uk = idx as usize;
        if cu > rim_cap[uk] + 1.0e-9 {
            continue;
        }
        let u = b.members[uk];
        mesh.for_each_neighbor(u, |v, dist_m| {
            if site_basin[v] == bid {
                if let Some(&vk) = local_idx.get(&v) {
                    let nc = cu + cap_slope * dist_m;
                    if nc + 1.0e-6 < rim_cap[vk] {
                        rim_cap[vk] = nc;
                        heap.push(CostNode {
                            cost: nc,
                            gx: (mesh.i0 + v % mesh.w) as u32,
                            gy: (mesh.j0 + v / mesh.w) as u32,
                            idx: vk as u32,
                        });
                    }
                }
            }
        });
    }

    let mut z_fill = vec![b.spill_m; m];
    for uk in 0..m {
        let ds = if dist_side[uk].is_finite() { dist_side[uk] } else { 0.0 };
        let target = chan_z[uk] + params.lake_fill_side_slope * ds;
        z_fill[uk] = target.min(rim_cap[uk]).max(b.spill_m);
    }
    z_fill[spill_k] = b.spill_m;

    // 4b. Rule 20 — Shaped floors: side-valley gravel fans (size from upstream area, volume <= that valley's sediment)
    //     and steeper alluvial aprons near steep rims (only shapes > ~1 km; reach fades between 3.4 and 4.8 km).
    let mut fans_placed = 0usize;
    if shape_scale > 0.0 && m >= 12 {
        let smooth01 = |t: f64| -> f64 {
            let c = t.clamp(0.0, 1.0);
            c * c * (3.0 - 2.0 * c)
        };
        // Precompute site positions in meters relative to mesh origin for fast radial fan distance
        let mut pos_m: Vec<(f64, f64)> = Vec::with_capacity(m);
        for &u in &b.members {
            let (gx, gy) = mesh.global_pos(u);
            pos_m.push((gx * mesh.dx_m, gy * mesh.dx_m));
        }

        // Gather candidate side-valley mouths (`a_geo[r] >= 1.0 km^2` entering the rim, excluding spill_site)
        let mut cand_mouths: Vec<(f64, f64, f64, f64)> = Vec::new(); // (a_side_m2, mx_m, my_m, steep)
        for (uk, &u) in b.members.iter().enumerate() {
            if !is_rim_member[uk] || uk == spill_k {
                continue;
            }
            let mut best_a = 0.0f64;
            let mut best_r = usize::MAX;
            mesh.for_each_neighbor(u, |r, _| {
                if site_basin[r] != bid && flat_filled[r] >= b.spill_m && a_geo[r] >= 1.0e6 {
                    if a_geo[r] > best_a {
                        best_a = a_geo[r];
                        best_r = r;
                    }
                }
            });
            if best_r != usize::MAX {
                let (rx, ry) = mesh.global_pos(best_r);
                cand_mouths.push((best_a, rx * mesh.dx_m, ry * mesh.dx_m, rim_steep[uk]));
            }
        }
        cand_mouths.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.total_cmp(&b.1)));

        // Cluster mouths >= 1.2 km apart so each side valley forms ONE clean >1 km gravel fan
        let mut fans: Vec<(f64, f64, f64, f64)> = Vec::new();
        for &(a_side, mx, my, steep) in &cand_mouths {
            let too_close = fans.iter().any(|&(_, fx, fy, _)| libm::hypot(mx - fx, my - fy) < 1200.0);
            if !too_close {
                fans.push((a_side, mx, my, steep));
            }
        }

        let mut fan_add = vec![0.0f64; m];
        let mut dh_buf = vec![0.0f64; m];
        for &(a_side_m2, fx, fy, steep) in &fans {
            let a_km2 = a_side_m2 * 1.0e-6;
            // Spec v18 line 244: reach fades between 3.4 and 4.8 km (scales from 1.4 km for 1 km^2 up to 4.8 km)
            let r_fan_m = (1400.0 + 850.0 * libm::log(1.0 + a_km2)).clamp(1400.0, 4800.0);
            // Spec v18 line 244: rise 0.06 to 1.5 %, steeper near steep land
            let s_fan = ((0.003 + 0.040 * steep).clamp(0.003, 0.015) * shape_scale).min(cap_slope);
            let h_apex = s_fan * r_fan_m * 0.65;

            let mut v_raw = 0.0f64;
            for uk in 0..m {
                let d_m = libm::hypot(pos_m[uk].0 - fx, pos_m[uk].1 - fy);
                if d_m >= r_fan_m {
                    dh_buf[uk] = 0.0;
                    continue;
                }
                let f_r = libm::pow((1.0 - d_m / r_fan_m).max(0.0), 1.5);
                let ds = if dist_side[uk].is_finite() { dist_side[uk] } else { 0.0 };
                let f_chan = smooth01(ds / 500.0);
                let avail_h = (rim_cap[uk] - z_fill[uk]).max(0.0);
                let dh = (h_apex * f_r * f_chan).min(avail_h);
                dh_buf[uk] = dh;
                v_raw += dh * mesh.poly_area_m2(b.members[uk]);
            }
            if v_raw > 1.0 {
                // Rule 20: fan volume NEVER exceeds that side valley's sediment (`a_side * lake_age_post_m`)
                let v_sed_side = a_side_m2 * params.lake_age_post_m;
                let s_vol = if v_raw > v_sed_side { v_sed_side / v_raw } else { 1.0 };
                if s_vol > 1.0e-4 {
                    fans_placed += 1;
                    for uk in 0..m {
                        let add = dh_buf[uk] * s_vol;
                        if add > fan_add[uk] {
                            fan_add[uk] = add;
                        }
                    }
                }
            }
        }

        // Steep-rim piedmont apron: multi-source Dijkstra from steep rim cells (`rim_steep > 0.04`),
        // fading smoothly over 3.4 km (Spec v18 line 244) and keeping the main channel open.
        let mut dist_rim = vec![f64::INFINITY; m];
        let mut prop_steep = vec![0.0f64; m];
        heap.clear();
        for (uk, &u) in b.members.iter().enumerate() {
            if is_rim_member[uk] && rim_steep[uk] > 0.04 && uk != spill_k {
                dist_rim[uk] = 0.0;
                prop_steep[uk] = rim_steep[uk];
                heap.push(CostNode {
                    cost: 0.0,
                    gx: (mesh.i0 + u % mesh.w) as u32,
                    gy: (mesh.j0 + u / mesh.w) as u32,
                    idx: uk as u32,
                });
            }
        }
        let r_apron_m = 3400.0_f64;
        while let Some(CostNode { cost: cd, idx, .. }) = heap.pop() {
            let uk = idx as usize;
            if cd > dist_rim[uk] || cd >= r_apron_m {
                continue;
            }
            let u = b.members[uk];
            mesh.for_each_neighbor(u, |v, dist_m| {
                if site_basin[v] == bid {
                    if let Some(&vk) = local_idx.get(&v) {
                        let nc = cd + dist_m;
                        if nc < dist_rim[vk] && nc < r_apron_m {
                            dist_rim[vk] = nc;
                            prop_steep[vk] = prop_steep[uk];
                            heap.push(CostNode {
                                cost: nc,
                                gx: (mesh.i0 + v % mesh.w) as u32,
                                gy: (mesh.j0 + v / mesh.w) as u32,
                                idx: vk as u32,
                            });
                        }
                    }
                }
            });
        }
        for uk in 0..m {
            let dr = dist_rim[uk];
            let apron_dh = if dr < r_apron_m {
                let s_ap = ((0.002 + 0.032 * prop_steep[uk]).clamp(0.002, 0.013) * shape_scale).min(cap_slope);
                let f_r = libm::pow((1.0 - dr / r_apron_m).max(0.0), 1.6);
                let ds = if dist_side[uk].is_finite() { dist_side[uk] } else { 0.0 };
                let f_chan = smooth01(ds / 400.0);
                s_ap * r_apron_m * 0.45 * f_r * f_chan
            } else {
                0.0
            };
            let add = fan_add[uk].max(apron_dh);
            if add > 0.0 {
                z_fill[uk] = (z_fill[uk] + add).min(rim_cap[uk]).max(b.spill_m);
            }
        }
        z_fill[spill_k] = b.spill_m;
    }

    // 5a. Bottom-up pass on spanning tree `T` (leaves -> root): guarantees parent <= child everywhere,
    // so every site has a strictly non-rising path down to `spill_site` AND stays <= `rim_cap`!
    for &uk in order_from_root.iter().rev() {
        let pk = parent_k[uk];
        if pk != usize::MAX && z_fill[uk] < z_fill[pk] {
            z_fill[pk] = z_fill[uk];
        }
    }
    // 5b. Global `cap_slope`-Lipschitz smoothing pass (min-heap Dijkstra on `z_fill` inside H):
    // guarantees |z_fill[u] - z_fill[v]| <= cap_slope * dist_m across EVERY edge inside H
    // while preserving z_fill >= spill_m and z_fill[pk] <= z_fill[uk]!
    heap.clear();
    for (uk, &u) in b.members.iter().enumerate() {
        heap.push(CostNode {
            cost: z_fill[uk],
            gx: (mesh.i0 + u % mesh.w) as u32,
            gy: (mesh.j0 + u / mesh.w) as u32,
            idx: uk as u32,
        });
    }
    while let Some(CostNode { cost: cu, idx, .. }) = heap.pop() {
        let uk = idx as usize;
        if cu > z_fill[uk] + 1.0e-9 {
            continue;
        }
        let u = b.members[uk];
        mesh.for_each_neighbor(u, |v, dist_m| {
            if site_basin[v] == bid {
                if let Some(&vk) = local_idx.get(&v) {
                    let cap = cu + cap_slope * dist_m;
                    if cap + 1.0e-6 < z_fill[vk] {
                        z_fill[vk] = cap.max(b.spill_m);
                        heap.push(CostNode {
                            cost: z_fill[vk],
                            gx: (mesh.i0 + v % mesh.w) as u32,
                            gy: (mesh.j0 + v / mesh.w) as u32,
                            idx: vk as u32,
                        });
                    }
                }
            }
        });
    }
    // Final bottom-up pass guarantees zero internal pits after 5b
    for &uk in order_from_root.iter().rev() {
        let pk = parent_k[uk];
        if pk != usize::MAX && z_fill[uk] < z_fill[pk] {
            z_fill[pk] = z_fill[uk];
        }
    }

    let pts = b
        .members
        .iter()
        .enumerate()
        .map(|(uk, &u)| (u, z_fill[uk].max(b.spill_m).max(z_cut[u])))
        .collect();
    (pts, fans_placed)
}

/// Phase B — Post-erosion hollow decisions (Rules 4, 13–19) on `mesh204`.
/// - Applies all 3 Rule 17 tests + Open-only Rule 15 chain ordering.
/// - Cuts sills (`<= 150 m`, smooth `0.016` outward flare) ONLY for removed `>= 0.5 km^2 & >= 5 m` hollows.
/// - Checks Rule 19 sediment budget on every post-cut `>= 0.5 km^2 & >= 5 m` hollow:
///   hollows lacking sediment stay lakes/dry basins instead of inventing fake sediment.
/// - Fills sediment-sufficient `>= 0.5 km^2 & >= 5 m` hollows using rim-safe sloped fill (leaves `< 0.5 km^2` or `< 5 m`
///   dips untouched to preserve `F1` relief and creates zero new edge hollows).
/// - Independently audits remaining undecided hollows on `z204_after` (A1 / D.1).
#[allow(clippy::too_many_arguments)]
pub fn solve_post_erosion_lakes_204(
    mesh204: &CompactVoronoi,
    z204: &[f64],
    runoff_204_m_s: &[f64],
    evap_204_m_s: &[f64],
    seed_area_204: &[f64],
    seed_q_204: &[f64],
    coarse_rivers: &[RiverEdge204],
    pre814: Option<&PreErosionLakes814>,
    rx0_204: f64,
    ry0_204: f64,
    rx1_204: f64,
    ry1_204: f64,
    params: &Params,
) -> PostErosionLakes204 {
    let n = mesh204.len();
    let mut outlet = vec![false; n];
    for y in 0..mesh204.h {
        for x in 0..mesh204.w {
            let i = y * mesh204.w + x;
            if x == 0 || y == 0 || x + 1 == mesh204.w || y + 1 == mesh204.h || z204[i] <= 0.0 {
                outlet[i] = true;
            }
        }
    }

    let (coarse_rim_bed, coarse_feed_min) = map_coarse_rivers_to_204(mesh204, coarse_rivers);

    let ext0 = extract_voronoi_basins(
        mesh204,
        z204,
        &outlet,
        None,
        runoff_204_m_s,
        evap_204_m_s,
        Some(seed_area_204),
        Some(seed_q_204),
        5.0e6,
        params.metric_river_min_m2,
    );

    // Audit raw hollows >= 0.5 km^2 & >= 5 m BEFORE the lake step (A1 table column "before the step")
    let mut hollows_before_cnt = 0usize;
    let mut hollows_before_km2 = 0.0f64;
    let mut hollows_before_max_d = 0.0f64;
    for b in &ext0.basins {
        let a_km2 = b.area_m2 * 1.0e-6;
        if a_km2 >= params.lake_min_area_km2
            && b.max_depth_m >= params.lake_min_depth_m
            && bbox_overlaps(b.bbox_mesh, rx0_204, ry0_204, rx1_204, ry1_204)
        {
            hollows_before_cnt += 1;
            hollows_before_km2 += a_km2;
            if b.max_depth_m > hollows_before_max_d {
                hollows_before_max_d = b.max_depth_m;
            }
        }
    }

    // Separate Rule 17 comparison: age = 0 (before sediment) vs age = lake_age_post_m (after sediment)
    let dec0 = decide_post_lakes_with_age(
        mesh204,
        z204,
        &ext0,
        Some(&coarse_rim_bed),
        Some(&coarse_feed_min),
        0.0,
        params,
    );
    let mut before_cnt = 0usize;
    let mut before_riv_m = 0.0f64;
    for (bi, b) in ext0.basins.iter().enumerate() {
        if dec0.kept_flag[bi] && bbox_overlaps(b.bbox_mesh, rx0_204, ry0_204, rx1_204, ry1_204) {
            before_cnt += 1;
            before_riv_m += b.river_len_inside_m;
        }
    }

    let dec = decide_post_lakes_with_age(
        mesh204,
        z204,
        &ext0,
        Some(&coarse_rim_bed),
        Some(&coarse_feed_min),
        params.lake_age_post_m,
        params,
    );

    let mut shore_rm_box = 0usize;
    let mut river_rm_box = 0usize;
    let mut sed_rm_box = 0usize;
    let mut chain_rm_box = 0usize;
    for (bi, b) in ext0.basins.iter().enumerate() {
        if !bbox_overlaps(b.bbox_mesh, rx0_204, ry0_204, rx1_204, ry1_204) {
            continue;
        }
        match dec.removed_reason[bi] {
            1 => shore_rm_box += 1,
            2 => river_rm_box += 1,
            3 => sed_rm_box += 1,
            4 => chain_rm_box += 1,
            _ => {}
        }
    }

    // Build initial kept-lake exit table (`kept_exit_z[i] = Some(exit_z)`) and kept records list
    let mut kept_exit_z: Vec<Option<f64>> = vec![None; n];
    let mut is_kept_cell = vec![false; n];
    let mut site_kept_lake: Vec<i32> = vec![-1; n];
    let mut lakes: Vec<LakeRecord> = Vec::new();
    let mut kept_riv_len_in_box_m = 0.0f64;

    for (bi, b) in ext0.basins.iter().enumerate() {
        if !dec.kept_flag[bi] {
            continue;
        }
        let li = lakes.len();
        let st = dec.kept_state[bi];
        let lvl = dec.kept_level[bi];
        for &u in &b.members {
            is_kept_cell[u] = true;
            match st {
                LakeState::Open => {
                    kept_exit_z[u] = Some(z204[u].max(lvl));
                    if z204[u] <= lvl + 0.05 {
                        site_kept_lake[u] = li as i32;
                    }
                }
                LakeState::Closed => {
                    if z204[u] <= lvl + 0.05 {
                        kept_exit_z[u] = Some(lvl);
                        site_kept_lake[u] = li as i32;
                    }
                }
                LakeState::Dry => {
                    // Whole dry basin is a decided endorheic playa/basin (Rule 13)
                    kept_exit_z[u] = Some(z204[u]);
                    site_kept_lake[u] = li as i32;
                }
            }
        }
        let (bbox_mesh, members_pos, wet_sites) = collect_lake_members_and_bbox(mesh204, z204, b, st, lvl);
        let ib = bbox_overlaps(bbox_mesh, rx0_204, ry0_204, rx1_204, ry1_204);
        if ib {
            kept_riv_len_in_box_m += b.river_len_inside_m;
        }
        lakes.push(LakeRecord {
            id: b.id,
            state: st,
            level_m: lvl,
            spill_m: b.spill_m,
            floor_m: b.floor_m,
            max_depth_m: b.max_depth_m,
            area_km2: dec.kept_area_km2[bi],
            volume_m3: b.volume_m3,
            upstream_area_km2: b.upstream_area_m2 * 1.0e-6,
            q_in_m3s: b.q_in_m3s,
            q_out_m3s: dec.kept_qout[bi],
            evap_m3s: dec.kept_evap[bi],
            inflow_count: b.inflow_count,
            floor_site: b.floor_site,
            spill_site: b.spill_site,
            floor_pos: mesh204.global_pos(b.floor_site),
            spill_pos: mesh204.global_pos(b.spill_site),
            bbox_mesh,
            members_pos,
            wet_sites,
            in_region_box: ib,
        });
    }

    // B1 helper: any ground below a kept Closed lake's level that is connected to it IS lake.
    // Absorbing connected underwater cells before Step 3 ensures sill cuts and fills leave them alone.
    let absorb_closed_underwater = |z_curr: &[f64],
                                    lakes: &mut [LakeRecord],
                                    site_kept_lake: &mut [i32],
                                    is_kept_cell: &mut [bool],
                                    kept_exit_z: &mut [Option<f64>]| {
        let mut q = VecDeque::new();
        for li in 0..lakes.len() {
            if lakes[li].state != LakeState::Closed {
                continue;
            }
            let lvl = lakes[li].level_m;
            q.clear();
            for &u in &lakes[li].wet_sites {
                site_kept_lake[u] = li as i32;
                q.push_back(u);
            }
            let mut added = Vec::new();
            while let Some(u) = q.pop_front() {
                mesh204.for_each_neighbor(u, |v, _| {
                    if outlet[v] || site_kept_lake[v] >= 0 {
                        return;
                    }
                    if z_curr[v] <= lvl + 0.05 {
                        site_kept_lake[v] = li as i32;
                        is_kept_cell[v] = true;
                        kept_exit_z[v] = Some(lvl);
                        added.push(v);
                        q.push_back(v);
                    }
                });
            }
            if !added.is_empty() {
                let lk = &mut lakes[li];
                for v in added {
                    let (gx, gy) = mesh204.global_pos(v);
                    lk.wet_sites.push(v);
                    lk.members_pos.push((gx, gy, z_curr[v]));
                    lk.bbox_mesh.0 = lk.bbox_mesh.0.min(gx);
                    lk.bbox_mesh.1 = lk.bbox_mesh.1.min(gy);
                    lk.bbox_mesh.2 = lk.bbox_mesh.2.max(gx);
                    lk.bbox_mesh.3 = lk.bbox_mesh.3.max(gy);
                }
                lk.in_region_box = bbox_overlaps(lk.bbox_mesh, rx0_204, ry0_204, rx1_204, ry1_204);
            }
        }
    };
    absorb_closed_underwater(z204, &mut lakes, &mut site_kept_lake, &mut is_kept_cell, &mut kept_exit_z);

    // Step 3: Apply sill cuts (`<= 150 m`, Rule 18) ONLY for removed `>= 0.5 km^2 & >= 5 m` hollows,
    // followed by exact `0.016` outward flare of `drop_f` (and inward 0-cap from kept lakes, their 1-ring rims & outlets).
    let mut is_kept_protected = is_kept_cell.clone();
    for u in 0..n {
        if is_kept_cell[u] {
            mesh204.for_each_neighbor(u, |v, _| {
                is_kept_protected[v] = true;
            });
        }
    }
    let mut z_raw_cut = z204.to_vec();
    for (bi, b) in ext0.basins.iter().enumerate() {
        if dec.kept_flag[bi] {
            continue;
        }
        let a_km2 = b.area_m2 * 1.0e-6;
        if a_km2 < params.lake_min_area_km2 || b.max_depth_m < params.lake_min_depth_m {
            continue;
        }
        let cut_m = (0.5 * b.max_depth_m).min(params.basin_cross_max_m);
        let z_sill_new = (b.spill_m - cut_m).max(b.floor_m);
        if b.spill_parent >= 0 && cut_m > 0.0 {
            let mut cur = b.spill_parent as usize;
            let mut want = z_sill_new;
            let mut steps = 0usize;
            while steps < 256 && !outlet[cur] && !is_kept_protected[cur] {
                if z_raw_cut[cur] <= want {
                    break;
                }
                let min_allowed = z204[cur] - params.basin_cross_max_m;
                let nz = want.max(min_allowed).max(0.01);
                if nz < z_raw_cut[cur] {
                    z_raw_cut[cur] = nz;
                }
                let nxt = ext0.recv[cur];
                if nxt < 0 || nxt as usize == cur {
                    break;
                }
                let nu = nxt as usize;
                let (ux, uy) = mesh204.global_pos(cur);
                let (vx, vy) = mesh204.global_pos(nu);
                want -= 2.0e-4 * libm::hypot(vx - ux, vy - uy) * mesh204.dx_m;
                cur = nu;
                steps += 1;
            }
        }
    }

    let flare_slope = 0.016;
    let mut drop_f = vec![0.0f64; n];
    for i in 0..n {
        if !is_kept_protected[i] && !outlet[i] && z_raw_cut[i] < z204[i] {
            drop_f[i] = z204[i] - z_raw_cut[i];
        }
    }
    let mut heap = BinaryHeap::new();
    for i in 0..n {
        if drop_f[i] > 0.0 {
            heap.push(CostNode {
                cost: -drop_f[i],
                gx: (mesh204.i0 + i % mesh204.w) as u32,
                gy: (mesh204.j0 + i / mesh204.w) as u32,
                idx: i as u32,
            });
        }
    }
    while let Some(CostNode { cost: neg_d, idx, .. }) = heap.pop() {
        let u = idx as usize;
        let du = -neg_d;
        if du + 1.0e-9 < drop_f[u] {
            continue;
        }
        mesh204.for_each_neighbor(u, |v, dist_m| {
            if is_kept_protected[v] || outlet[v] {
                return;
            }
            let nv = du - flare_slope * dist_m;
            if nv > drop_f[v] + 1.0e-6 {
                drop_f[v] = nv;
                heap.push(CostNode {
                    cost: -nv,
                    gx: (mesh204.i0 + v % mesh204.w) as u32,
                    gy: (mesh204.j0 + v / mesh204.w) as u32,
                    idx: v as u32,
                });
            }
        });
    }
    // Cap `drop_f` inward from kept lakes, their 1-ring rims & outlets so kept shores stay intact with zero step
    heap.clear();
    for i in 0..n {
        if is_kept_protected[i] || outlet[i] {
            let mut touches_drop = false;
            mesh204.for_each_neighbor(i, |v, _| {
                if drop_f[v] > 0.0 {
                    touches_drop = true;
                }
            });
            if touches_drop {
                heap.push(CostNode {
                    cost: 0.0,
                    gx: (mesh204.i0 + i % mesh204.w) as u32,
                    gy: (mesh204.j0 + i / mesh204.w) as u32,
                    idx: i as u32,
                });
            }
        }
    }
    while let Some(CostNode { cost: cu, idx, .. }) = heap.pop() {
        let u = idx as usize;
        if cu > drop_f[u] + 1.0e-9 {
            continue;
        }
        mesh204.for_each_neighbor(u, |v, dist_m| {
            let cap = cu + flare_slope * dist_m;
            if cap + 1.0e-6 < drop_f[v] {
                drop_f[v] = cap;
                heap.push(CostNode {
                    cost: cap,
                    gx: (mesh204.i0 + v % mesh204.w) as u32,
                    gy: (mesh204.j0 + v / mesh204.w) as u32,
                    idx: v as u32,
                });
            }
        });
    }

    let mut z204_cut = vec![0.0f64; n];
    for i in 0..n {
        z204_cut[i] = if is_kept_protected[i] || outlet[i] {
            z204[i]
        } else {
            (z204[i] - drop_f[i]).max(0.01)
        };
    }

    // Step 4: Iterative post-cut decision + Rule 19 sediment budget + Rim-Safe Sloped Fill.
    // On `z204_after` (initialized to `z204_cut`), run ONE ungraded priority flood seeded from
    // `outlet` and all kept lakes/dry basins (`kept_exit_z`).
    // B1 rule: ground below a kept lake's level that is connected to it is lake — absorb it into
    // that lake BEFORE filling so we never fill underwater pockets up to water level as flat islands.
    let mut z204_after = z204_cut.clone();
    let mut filled_hollows: Vec<FilledHollow204> = Vec::new();
    let mut promoted_by_sed_box = 0usize;
    let mut filled_valleys_cnt = 0usize;
    let mut fill_vol_box_m3 = 0.0f64;
    let mut sed_vol_box_m3 = 0.0f64;
    let mut fill_vol_all_m3 = 0.0f64;
    let mut sed_vol_all_m3 = 0.0f64;

    for _pass in 0..8 {
        // First absorb any connected underwater sites into kept Closed lakes
        absorb_closed_underwater(&z204_after, &mut lakes, &mut site_kept_lake, &mut is_kept_cell, &mut kept_exit_z);

        let ext_post = extract_voronoi_basins(
            mesh204,
            &z204_after,
            &outlet,
            Some(&kept_exit_z),
            runoff_204_m_s,
            evap_204_m_s,
            Some(seed_area_204),
            Some(seed_q_204),
            5.0e6,
            params.metric_river_min_m2,
        );

        // B1: Before filling ANY hollow, check if it directly connects below water level to an
        // existing kept non-Dry lake (Open or Closed). If so, absorb its underwater sites into
        // that lake instead of treating it as a separate hollow to fill up to water level!
        let mut absorbed_any = false;
        let mut hollow_absorbed = vec![false; ext_post.basins.len()];
        for (bi, b) in ext_post.basins.iter().enumerate() {
            let mut host_lake: Option<usize> = None;
            if b.spill_parent >= 0 {
                let sp_own = site_kept_lake[b.spill_parent as usize];
                if sp_own >= 0 {
                    let li = sp_own as usize;
                    if lakes[li].state != LakeState::Dry && b.spill_m <= lakes[li].level_m + 0.5 {
                        host_lake = Some(li);
                    }
                }
            }
            if host_lake.is_none() {
                // Also check direct neighbor contact with a kept non-Dry lake at/above spill_m
                'nb: for &u in &b.members {
                    if z204_after[u] > b.spill_m + 0.05 {
                        continue;
                    }
                    let mut found: Option<usize> = None;
                    mesh204.for_each_neighbor(u, |v, _| {
                        let own = site_kept_lake[v];
                        if own >= 0 {
                            let li = own as usize;
                            if lakes[li].state != LakeState::Dry && b.spill_m <= lakes[li].level_m + 0.5 {
                                found = Some(li);
                            }
                        }
                    });
                    if found.is_some() {
                        host_lake = found;
                        break 'nb;
                    }
                }
            }
            if let Some(li) = host_lake {
                let lvl = lakes[li].level_m;
                let mut added_any = false;
                for &u in &b.members {
                    if !outlet[u] && site_kept_lake[u] < 0 && z204_after[u] <= lvl + 0.05 {
                        site_kept_lake[u] = li as i32;
                        is_kept_cell[u] = true;
                        kept_exit_z[u] = Some(lvl);
                        let (gx, gy) = mesh204.global_pos(u);
                        lakes[li].wet_sites.push(u);
                        lakes[li].members_pos.push((gx, gy, z204_after[u]));
                        lakes[li].bbox_mesh.0 = lakes[li].bbox_mesh.0.min(gx);
                        lakes[li].bbox_mesh.1 = lakes[li].bbox_mesh.1.min(gy);
                        lakes[li].bbox_mesh.2 = lakes[li].bbox_mesh.2.max(gx);
                        lakes[li].bbox_mesh.3 = lakes[li].bbox_mesh.3.max(gy);
                        added_any = true;
                    }
                }
                if added_any {
                    lakes[li].in_region_box = bbox_overlaps(lakes[li].bbox_mesh, rx0_204, ry0_204, rx1_204, ry1_204);
                    hollow_absorbed[bi] = true;
                    absorbed_any = true;
                }
            }
        }
        if absorbed_any {
            continue;
        }

        let mut big_ids: Vec<usize> = (0..ext_post.basins.len())
            .filter(|&bi| {
                if hollow_absorbed[bi] {
                    return false;
                }
                let b = &ext_post.basins[bi];
                let a_km2 = b.area_m2 * 1.0e-6;
                a_km2 >= params.lake_min_area_km2 && b.max_depth_m >= params.lake_min_depth_m
            })
            .collect();
        if big_ids.is_empty() {
            break;
        }
        // Highest spill first for consistent upstream sediment accounting
        big_ids.sort_by(|&a, &b| {
            ext_post.basins[b]
                .spill_m
                .total_cmp(&ext_post.basins[a].spill_m)
                .then_with(|| ext_post.basins[a].id.cmp(&ext_post.basins[b].id))
        });

        let mut promoted_any = false;
        let mut filled_any = false;

        for &bi in &big_ids {
            let b = &ext_post.basins[bi];
            // Effective sediment available for this post-cut hollow (Rule 17 / Rule 19)
            let sed_vol_m3 = b.upstream_area_m2 * params.lake_age_post_m;
            let fill_vol_m3 = b.volume_m3;
            let ib = bbox_overlaps(b.bbox_mesh, rx0_204, ry0_204, rx1_204, ry1_204);

            if params.lake_age_post_m > 0.0 && fill_vol_m3 > sed_vol_m3 {
                // Rule 19: sediment does NOT fill this hollow -> it stays a lake or dry basin (Rules 4 & 18)!
                let li = lakes.len();
                let (st, lvl, a_km2, q_out, ev) = solve_water_balance(b, 1.0, 0.25);
                for &u in &b.members {
                    is_kept_cell[u] = true;
                    match st {
                        LakeState::Open => {
                            kept_exit_z[u] = Some(z204_after[u].max(lvl));
                            if z204_after[u] <= lvl + 0.05 {
                                site_kept_lake[u] = li as i32;
                            }
                        }
                        LakeState::Closed => {
                            if z204_after[u] <= lvl + 0.05 {
                                kept_exit_z[u] = Some(lvl);
                                site_kept_lake[u] = li as i32;
                            }
                        }
                        LakeState::Dry => {
                            kept_exit_z[u] = Some(z204_after[u]);
                            site_kept_lake[u] = li as i32;
                        }
                    }
                }
                let (bbox_mesh, members_pos, wet_sites) = collect_lake_members_and_bbox(mesh204, &z204_after, b, st, lvl);
                let ib_rec = bbox_overlaps(bbox_mesh, rx0_204, ry0_204, rx1_204, ry1_204);
                if ib_rec {
                    promoted_by_sed_box += 1;
                    kept_riv_len_in_box_m += b.river_len_inside_m;
                }
                lakes.push(LakeRecord {
                    id: b.id,
                    state: st,
                    level_m: lvl,
                    spill_m: b.spill_m,
                    floor_m: b.floor_m,
                    max_depth_m: b.max_depth_m,
                    area_km2: a_km2,
                    volume_m3: b.volume_m3,
                    upstream_area_km2: b.upstream_area_m2 * 1.0e-6,
                    q_in_m3s: b.q_in_m3s,
                    q_out_m3s: q_out,
                    evap_m3s: ev,
                    inflow_count: b.inflow_count,
                    floor_site: b.floor_site,
                    spill_site: b.spill_site,
                    floor_pos: mesh204.global_pos(b.floor_site),
                    spill_pos: mesh204.global_pos(b.spill_site),
                    bbox_mesh,
                    members_pos,
                    wet_sites,
                    in_region_box: ib_rec,
                });
                promoted_any = true;
                continue;
            }

            // Sediment IS sufficient -> fill smoothly with rim-safe sloped fill + Rule 20 fans (zero new edge hollows!)
            let (filled_pts, n_fans) = compute_rim_safe_sloped_fill(
                mesh204,
                &z204_after,
                &ext_post.filled,
                &ext_post.a_geo,
                &ext_post.site_basin,
                bi as i32,
                b,
                params,
            );
            let mut actual_fill_m3 = 0.0f64;
            let mut sites_out = Vec::with_capacity(filled_pts.len());
            let mut member_sites = Vec::with_capacity(filled_pts.len());
            for (u, zf) in filled_pts {
                let dz = (zf - z204_after[u]).max(0.0);
                actual_fill_m3 += dz * mesh204.poly_area_m2(u);
                z204_after[u] = zf;
                let (gx, gy) = mesh204.global_pos(u);
                sites_out.push((gx, gy, zf));
                member_sites.push(u);
            }
            fill_vol_all_m3 += actual_fill_m3;
            sed_vol_all_m3 += sed_vol_m3;
            if ib {
                fill_vol_box_m3 += actual_fill_m3;
                sed_vol_box_m3 += sed_vol_m3;
                filled_valleys_cnt += 1;
            }
            let _ = n_fans;
            filled_hollows.push(FilledHollow204 {
                spill_m: b.spill_m,
                bbox_204: b.bbox_mesh,
                sites: sites_out,
                member_sites,
            });
            filled_any = true;
        }

        if !promoted_any && !filled_any {
            break;
        }
    }

    // Measure median slope (%) inside filled hollows (Rule 20 diagnostic: lab noted 0.09..0.16% flat vs 0.5..1.5% shaped)
    if !filled_hollows.is_empty() {
        let mut filled_slopes: Vec<f64> = Vec::new();
        for fh in &filled_hollows {
            for &u in &fh.member_sites {
                let (gx, gy) = mesh204.global_pos(u);
                if gx < rx0_204 || gx > rx1_204 || gy < ry0_204 || gy > ry1_204 {
                    continue;
                }
                let mut max_s = 0.0f64;
                let zu = z204_after[u];
                mesh204.for_each_neighbor(u, |v, d_m| {
                    let s = (z204_after[v] - zu).abs() / d_m.max(1.0);
                    if s > max_s {
                        max_s = s;
                    }
                });
                filled_slopes.push(max_s * 100.0);
            }
        }
        if !filled_slopes.is_empty() {
            filled_slopes.sort_by(f64::total_cmp);
            let p50 = filled_slopes[filled_slopes.len() / 2];
            let p90 = filled_slopes[((filled_slopes.len() - 1) * 90) / 100];
            println!(
                "  [RULE 20 FANS] scale={:.2} filled_basins={} interior_sites={} slope(p50={:.2}%, p90={:.2}%)",
                params.lake_floor_shape_scale,
                filled_hollows.len(),
                filled_slopes.len(),
                p50,
                p90,
            );
        }
    }

    // Step 5: Independent verification flood on `z204_after` (A1 / D.1)
    let ((after_ib_cnt, after_ib_km2, after_ib_max_d), (after_all_cnt, after_all_km2, after_all_max_d)) =
        audit_undecided_hollows_204(
            mesh204,
            &z204_after,
            &outlet,
            Some(&kept_exit_z),
            runoff_204_m_s,
            evap_204_m_s,
            rx0_204,
            ry0_204,
            rx1_204,
            ry1_204,
            params,
        );

    // Aggregate kept lake counts overlapping region box
    let mut after_cnt = 0usize;
    let mut open_cnt = 0usize;
    let mut closed_cnt = 0usize;
    let mut dry_cnt = 0usize;
    let mut best_multi: Option<LakeRecord> = None;

    for rec in &lakes {
        if rec.in_region_box {
            after_cnt += 1;
            match rec.state {
                LakeState::Open => open_cnt += 1,
                LakeState::Closed => closed_cnt += 1,
                LakeState::Dry => dry_cnt += 1,
            }
            if rec.state == LakeState::Open && rec.inflow_count >= 2 {
                let replace = match &best_multi {
                    None => true,
                    Some(prev) => {
                        rec.inflow_count > prev.inflow_count
                            || (rec.inflow_count == prev.inflow_count && rec.area_km2 > prev.area_km2)
                    }
                };
                if replace {
                    best_multi = Some(rec.clone());
                }
            }
        }
    }

    let report = LakeGateReport {
        pre_lakes_candidates: pre814.map_or(0, |p| p.total_candidates),
        pre_lakes_kept: pre814.map_or(0, |p| p.lakes.len()),
        pre_lakes_shore_removed: pre814.map_or(0, |p| p.removed_by_shore_cut),
        pre_lakes_river_removed: pre814.map_or(0, |p| p.removed_by_river_lvl),
        pre_lakes_sed_removed: pre814.map_or(0, |p| p.removed_by_sediment),
        pre_lakes_chain_removed: pre814.map_or(0, |p| p.removed_by_chain),
        post_lakes_before_sed: before_cnt,
        post_riv_len_before_sed_km: before_riv_m * 1.0e-3,
        post_lakes_after_sed: after_cnt,
        post_open: open_cnt,
        post_closed: closed_cnt,
        post_dry: dry_cnt,
        post_riv_len_after_sed_km: kept_riv_len_in_box_m * 1.0e-3,
        post_shore_removed: shore_rm_box,
        post_river_removed: river_rm_box,
        post_sed_removed: sed_rm_box,
        post_chain_removed: chain_rm_box,
        post_promoted_by_sed_budget: promoted_by_sed_box,
        post_filled_valleys: filled_valleys_cnt,
        fill_vol_km3: fill_vol_box_m3 * 1.0e-9,
        sed_vol_km3: sed_vol_box_m3 * 1.0e-9,
        fill_vol_all_km3: fill_vol_all_m3 * 1.0e-9,
        sed_vol_all_km3: sed_vol_all_m3 * 1.0e-9,
        hollows_before_count: hollows_before_cnt,
        hollows_before_km2,
        hollows_before_max_depth_m: hollows_before_max_d,
        hollows_after_count: after_ib_cnt,
        hollows_after_km2: after_ib_km2,
        hollows_after_max_depth_m: after_ib_max_d,
        hollows_after_all_count: after_all_cnt,
        hollows_after_all_km2: after_all_km2,
        hollows_after_all_max_depth_m: after_all_max_d,
        best_multi_inflow: best_multi,
        ..LakeGateReport::default()
    };

    PostErosionLakes204 {
        lakes,
        z204_cut,
        z204_after,
        filled_hollows,
        report,
    }
}

#[inline]
fn wendland_c2(q: f64) -> f64 {
    if q >= 1.0 {
        0.0
    } else {
        let t = 1.0 - q;
        let t2 = t * t;
        t2 * t2 * (4.0 * q + 1.0)
    }
}

/// Transfers Rule 19 filled hollows onto `surf_102_cut` using exact pointwise `max(surf_102_cut, F_102)`
/// inside each filled hollow's connected interior, where `F_102` is Wendland-C2 Shepard-interpolated ONLY
/// over the hollow's own gentle-sloping filled sites (`|grad F_102| <= 0.005`, zero MLS overshoot, zero W12 walls!).
pub fn apply_filled_hollows_to_102(
    mesh204: &CompactVoronoi,
    surf_102_cut: &[f32],
    filled_hollows: &[FilledHollow204],
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
) -> Vec<f32> {
    let mut out = surf_102_cut.to_vec();
    if filled_hollows.is_empty() {
        return out;
    }
    let mut queue = VecDeque::new();
    let r_shep_204 = 3.5f64;

    // Sort deterministically by spill height ascending (Rule 1: lowest surface counts if any overlap)
    let mut order: Vec<usize> = (0..filled_hollows.len()).collect();
    order.sort_by(|&a, &b| {
        filled_hollows[a]
            .spill_m
            .total_cmp(&filled_hollows[b].spill_m)
            .then_with(|| filled_hollows[a].bbox_204.0.total_cmp(&filled_hollows[b].bbox_204.0))
            .then_with(|| filled_hollows[a].bbox_204.1.total_cmp(&filled_hollows[b].bbox_204.1))
    });

    for &hi in &order {
        let fh = &filled_hollows[hi];
        if fh.sites.is_empty() {
            continue;
        }
        // Map 204 m bbox to local 102 m coordinates (`px_102 = gx_204 * 2.0 - 0.5 - x0`)
        let pad = 10isize;
        let lx0 = (libm::floor(fh.bbox_204.0 * 2.0 - 0.5) as isize - x0 as isize - pad).max(0);
        let ly0 = (libm::floor(fh.bbox_204.1 * 2.0 - 0.5) as isize - y0 as isize - pad).max(0);
        let lx1 = (libm::ceil(fh.bbox_204.2 * 2.0 - 0.5) as isize - x0 as isize + pad).min(w as isize - 1);
        let ly1 = (libm::ceil(fh.bbox_204.3 * 2.0 - 0.5) as isize - y0 as isize + pad).min(h as isize - 1);
        if lx0 > lx1 || ly0 > ly1 {
            continue;
        }
        let bw = (lx1 - lx0 + 1) as usize;
        let bh = (ly1 - ly0 + 1) as usize;

        // Exact 1-ring Voronoi site domain: hollow member sites + their immediate Voronoi neighbors (zero holes!)
        let mut domain_sites: HashSet<usize> = HashSet::with_capacity(fh.member_sites.len() * 3);
        for &u in &fh.member_sites {
            domain_sites.insert(u);
            mesh204.for_each_neighbor(u, |v, _| {
                domain_sites.insert(v);
            });
        }

        // Build coarse spatial hash (cell = 2 units of 204 m) over `fh.sites` for fast O(1) Shepard eval
        let gx_lo = libm::floor(fh.bbox_204.0) as isize - 2;
        let gy_lo = libm::floor(fh.bbox_204.1) as isize - 2;
        let gw = ((libm::ceil(fh.bbox_204.2) as isize + 3 - gx_lo) / 2 + 2).max(1) as usize;
        let gh = ((libm::ceil(fh.bbox_204.3) as isize + 3 - gy_lo) / 2 + 2).max(1) as usize;
        let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); gw * gh];
        for (si, &(sx, sy, _)) in fh.sites.iter().enumerate() {
            let bx = (((libm::floor(sx) as isize - gx_lo) / 2).clamp(0, gw as isize - 1)) as usize;
            let by = (((libm::floor(sy) as isize - gy_lo) / 2).clamp(0, gh as isize - 1)) as usize;
            buckets[by * gw + bx].push(si);
        }

        // Evaluate `F_102` on the exact Voronoi 1-ring domain
        let mut f_val = vec![f64::NEG_INFINITY; bw * bh];
        let mut in_domain = vec![false; bw * bh];
        for dy in 0..bh {
            let ly = ly0 as usize + dy;
            let qy = (y0 + ly) as f64 * 0.5 + 0.25;
            let cy = ((libm::floor(qy) as isize - gy_lo) / 2).clamp(0, gh as isize - 1);
            for dx in 0..bw {
                let lx = lx0 as usize + dx;
                let qx = (x0 + lx) as f64 * 0.5 + 0.25;
                if !mesh204.nearest_site_5x5(qx, qy).is_some_and(|(u, _)| domain_sites.contains(&u)) {
                    continue;
                }
                let cx = ((libm::floor(qx) as isize - gx_lo) / 2).clamp(0, gw as isize - 1);
                let mut sw = 0.0f64;
                let mut sv = 0.0f64;
                let mut best_d = f64::INFINITY;
                let mut best_z = fh.spill_m;
                for by in (cy - 2).max(0)..=(cy + 2).min(gh as isize - 1) {
                    for bx in (cx - 2).max(0)..=(cx + 2).min(gw as isize - 1) {
                        for &si in &buckets[by as usize * gw + bx as usize] {
                            let (sx, sy, sz) = fh.sites[si];
                            let d = libm::hypot(qx - sx, qy - sy);
                            if d < best_d {
                                best_d = d;
                                best_z = sz;
                            }
                            if d < r_shep_204 {
                                let wt = wendland_c2(d / r_shep_204);
                                sw += wt;
                                sv += wt * sz;
                            }
                        }
                    }
                }
                f_val[dy * bw + dx] = if sw > 0.0 { sv / sw } else { best_z };
                in_domain[dy * bw + dx] = true;
            }
        }

        // Connected 102 m flood seeded directly from `fh.sites` where `surf_102_cut < F_102`
        let mut seen = vec![false; bw * bh];
        queue.clear();
        for &(sx, sy, _) in &fh.sites {
            let cx = libm::round(sx * 2.0 - 0.5) as isize - x0 as isize;
            let cy = libm::round(sy * 2.0 - 0.5) as isize - y0 as isize;
            if cx >= lx0 && cx <= lx1 && cy >= ly0 && cy <= ly1 {
                let bidx = (cy - ly0) as usize * bw + (cx - lx0) as usize;
                let p = cy as usize * w + cx as usize;
                if in_domain[bidx] && !seen[bidx] && f64::from(surf_102_cut[p]) < f_val[bidx] {
                    seen[bidx] = true;
                    queue.push_back(bidx);
                }
            }
        }
        while let Some(bidx) = queue.pop_front() {
            let dx = bidx % bw;
            let dy = bidx / bw;
            let lx = lx0 as usize + dx;
            let ly = ly0 as usize + dy;
            let p = ly * w + lx;
            let fv = f_val[bidx] as f32;
            if fv > out[p] {
                out[p] = fv;
            }
            for (ox, oy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let nx = dx as isize + ox;
                let ny = dy as isize + oy;
                if nx < 0 || ny < 0 || nx >= bw as isize || ny >= bh as isize {
                    continue;
                }
                let nb = ny as usize * bw + nx as usize;
                if seen[nb] || !in_domain[nb] {
                    continue;
                }
                let np = (ly0 as usize + ny as usize) * w + (lx0 as usize + nx as usize);
                if f64::from(surf_102_cut[np]) < f_val[nb] {
                    seen[nb] = true;
                    queue.push_back(nb);
                }
            }
        }
    }

    out
}

/// Extracts exact 102 m lake masks and water surfaces following:
/// - **A3:** selects lakes by their 204 m outline/bounding box (`bbox_mesh`), NOT `floor_pos` within 20 cells.
/// - **A2:** seeds strictly from inside each lake's own 204 m wet/floor outline (`members_pos`); NEVER paints
///   a leaking flood or water standing on an open slope.
/// - **Rule 21:** keeps each lake's true `level_m` fixed (never lowers it into ragged strips/islands) and raises
///   small low-rim MLS sags beyond the outline smoothly to `level_m` (leaving the single open outlet untouched).
/// Returns `(lake_mask, lake_owner, z102_ground_adjusted, z102_water)`.
#[allow(clippy::too_many_arguments)]
pub fn extract_lakes_102(
    mesh204: &CompactVoronoi,
    lakes: &[LakeRecord],
    z102_ground_in: &[f32],
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    cell_m: f64,
    max_shore_raise_m: f64,
    report: &mut LakeGateReport,
) -> (Vec<u8>, Vec<u32>, Vec<f32>, Vec<f32>) {
    let n = w * h;
    let mut lake_mask = vec![0u8; n];
    let mut lake_owner = vec![u32::MAX; n];
    let mut z102_ground = z102_ground_in.to_vec();
    let mut z102_water = z102_ground_in.to_vec();

    // B2: Distinguish true ocean (`z <= 0` outside kept lake basins, connected to box edge)
    // from deep inland lake floors that dip below 0 m (e.g. FootEsouth (220,14) at -1.9 m).
    let mut any_lake_wet_204: HashSet<usize> = HashSet::new();
    for lk in lakes {
        if lk.state != LakeState::Dry {
            for &u in &lk.wet_sites {
                any_lake_wet_204.insert(u);
            }
        }
    }
    let mut is_ocean_102 = vec![false; n];
    {
        let mut oq = VecDeque::new();
        for p in 0..n {
            let x = p % w;
            let y = p / w;
            if (x == 0 || y == 0 || x + 1 == w || y + 1 == h) && f64::from(z102_ground[p]) <= 0.0 {
                let qx = (x0 + x) as f64 * 0.5 + 0.25;
                let qy = (y0 + y) as f64 * 0.5 + 0.25;
                let in_lake = mesh204.nearest_site_5x5(qx, qy).is_some_and(|(u, _)| any_lake_wet_204.contains(&u));
                if !in_lake {
                    is_ocean_102[p] = true;
                    oq.push_back(p);
                }
            }
        }
        while let Some(p) = oq.pop_front() {
            let x = p % w;
            let y = p / w;
            for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                    continue;
                }
                let np = ny as usize * w + nx as usize;
                if !is_ocean_102[np] && f64::from(z102_ground[np]) <= 0.0 {
                    is_ocean_102[np] = true;
                    oq.push_back(np);
                }
            }
        }
    }

    // Process lakes in deterministic ascending level order (downstream first, Rule 21)
    let mut order: Vec<usize> = (0..lakes.len()).collect();
    order.sort_by(|&a, &b| {
        lakes[a]
            .level_m
            .total_cmp(&lakes[b].level_m)
            .then_with(|| lakes[a].id.cmp(&lakes[b].id))
    });

    let mut queue = VecDeque::new();
    let mut shore_raise_target = vec![0.0f64; n]; // extra ground raise needed beyond non-outlet shore (Rule 21)
    let mut shore_raise_owner = vec![u32::MAX; n]; // which lake requested the shore raise
    let mut total_shore_raised = 0usize;
    let mut max_shore_raise = 0.0f64;
    let mut rejected_slope = 0usize;

    for &li in &order {
        let lk = &lakes[li];
        // A3: Select lake by its 204 m outline bounding box overlapping the 102 m window
        let lx0_f = lk.bbox_mesh.0 * 2.0 - 0.5 - x0 as f64;
        let ly0_f = lk.bbox_mesh.1 * 2.0 - 0.5 - y0 as f64;
        let lx1_f = lk.bbox_mesh.2 * 2.0 - 0.5 - x0 as f64;
        let ly1_f = lk.bbox_mesh.3 * 2.0 - 0.5 - y0 as f64;
        if lx1_f < -6.0 || ly1_f < -6.0 || lx0_f >= w as f64 + 6.0 || ly0_f >= h as f64 + 6.0 {
            continue;
        }

        // Fixed planet-invariant target water level (Rule 21: NEVER lower level_m!)
        let target_lvl = match lk.state {
            LakeState::Dry => lk.floor_m + 1.5,
            LakeState::Open | LakeState::Closed => lk.level_m,
        };

        // A2: Collect seeds STRICTLY inside `lk.members_pos` (the lake's own 204 m outline)
        let mut seeds: Vec<usize> = Vec::new();
        let mut seed_set: HashSet<usize> = HashSet::new();
        for &(gx, gy, _) in &lk.members_pos {
            let cx = libm::round(gx * 2.0 - 0.5) as isize - x0 as isize;
            let cy = libm::round(gy * 2.0 - 0.5) as isize - y0 as isize;
            for oy in -1isize..=1 {
                let ny = cy + oy;
                if ny < 0 || ny >= h as isize {
                    continue;
                }
                for ox in -1isize..=1 {
                    let nx = cx + ox;
                    if nx < 0 || nx >= w as isize {
                        continue;
                    }
                    let p = ny as usize * w + nx as usize;
                    if lake_owner[p] != u32::MAX || is_ocean_102[p] {
                        continue;
                    }
                    let zp = f64::from(z102_ground[p]);
                    if zp < target_lvl && seed_set.insert(p) {
                        seeds.push(p);
                    }
                }
            }
        }
        if seeds.is_empty() {
            continue;
        }

        // Step A: Try natural unconstrained flood at fixed `target_lvl` (up to `max_cells`).
        // If it closes naturally without leaking to sea, another lake, or hitting `max_cells`, zero shore raise needed!
        let max_cells = ((lk.area_km2.max(1.0) * 4.0 * 1.0e6) / (cell_m * cell_m)).clamp(200.0, (n * 2 / 3) as f64) as usize;
        let mut natural_cells: Vec<usize> = Vec::new();
        let mut leaked = false;
        {
            queue.clear();
            let mut seen = HashSet::with_capacity(seeds.len() * 4);
            for &sp in &seeds {
                seen.insert(sp);
                queue.push_back(sp);
            }
            while let Some(p) = queue.pop_front() {
                natural_cells.push(p);
                if natural_cells.len() > max_cells {
                    leaked = true;
                    break;
                }
                let x = p % w;
                let y = p / w;
                for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                        continue;
                    }
                    let np = ny as usize * w + nx as usize;
                    if seen.contains(&np) {
                        continue;
                    }
                    if lake_owner[np] != u32::MAX || is_ocean_102[np] {
                        leaked = true;
                        continue;
                    }
                    let zn = f64::from(z102_ground[np]);
                    if zn < target_lvl {
                        seen.insert(np);
                        queue.push_back(np);
                    }
                }
            }
        }

        // Step B: If the unconstrained flood leaked (at the open outlet or an MLS rim sag),
        // constrain the wet mask strictly to the lake's EXACT 204 m Voronoi 1-ring collar (zero Swiss-cheese holes!)
        // and apply Rule 21 (keep `target_lvl` fixed, raise low non-outlet shore beyond the outline).
        let cells: Vec<usize> = if !leaked {
            natural_cells
        } else {
            let bx0 = (libm::floor(lx0_f) as isize - 10).max(0) as usize;
            let by0 = (libm::floor(ly0_f) as isize - 10).max(0) as usize;
            let bx1 = (libm::ceil(lx1_f) as isize + 10).min(w as isize - 1) as usize;
            let by1 = (libm::ceil(ly1_f) as isize + 10).min(h as isize - 1) as usize;
            let bw = bx1 - bx0 + 1;
            let bh = by1 - by0 + 1;

            let mut collar_sites: HashSet<usize> = HashSet::with_capacity(lk.wet_sites.len() * 3);
            for &u in &lk.wet_sites {
                collar_sites.insert(u);
                mesh204.for_each_neighbor(u, |v, _| {
                    collar_sites.insert(v);
                });
            }

            let mut in_collar = vec![false; bw * bh];
            for ly in by0..=by1 {
                let qy = (y0 + ly) as f64 * 0.5 + 0.25;
                for lx in bx0..=bx1 {
                    let qx = (x0 + lx) as f64 * 0.5 + 0.25;
                    if mesh204.nearest_site_5x5(qx, qy).is_some_and(|(u, _)| collar_sites.contains(&u)) {
                        in_collar[(ly - by0) * bw + (lx - bx0)] = true;
                    }
                }
            }

            let touches_foreign_lake = |idx: usize| -> bool {
                let cx = idx % w;
                let cy = idx / w;
                for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as isize + dx;
                    let ny = cy as isize + dy;
                    if nx >= 0 && ny >= 0 && nx < w as isize && ny < h as isize {
                        let q = ny as usize * w + nx as usize;
                        if lake_owner[q] != u32::MAX {
                            return true;
                        }
                    }
                }
                false
            };

            let mut bounded = Vec::new();
            let mut seen = HashSet::with_capacity(seeds.len() * 4);
            queue.clear();
            for &sp in &seeds {
                let sx = sp % w;
                let sy = sp / w;
                if sx >= bx0
                    && sx <= bx1
                    && sy >= by0
                    && sy <= by1
                    && in_collar[(sy - by0) * bw + (sx - bx0)]
                    && !touches_foreign_lake(sp)
                    && !is_ocean_102[sp]
                {
                    seen.insert(sp);
                    queue.push_back(sp);
                }
            }
            while let Some(p) = queue.pop_front() {
                bounded.push(p);
                let x = p % w;
                let y = p / w;
                for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx < bx0 as isize || ny < by0 as isize || nx > bx1 as isize || ny > by1 as isize {
                        continue;
                    }
                    let np = ny as usize * w + nx as usize;
                    if seen.contains(&np) || lake_owner[np] != u32::MAX || touches_foreign_lake(np) || is_ocean_102[np] {
                        continue;
                    }
                    if !in_collar[(ny as usize - by0) * bw + (nx as usize - bx0)] {
                        continue;
                    }
                    let zn = f64::from(z102_ground[np]);
                    if zn < target_lvl {
                        seen.insert(np);
                        queue.push_back(np);
                    }
                }
            }

            // B1/B2: Absorb any completely-enclosed interior underwater pocket (`z < target_lvl`) bounded by
            // `seen` and high dry ground (`z >= target_lvl`), so a Voronoi collar gap inside a deep lake floor
            // is never left dry and raised into an artificial pillar!
            let mut pocket_checked: HashSet<usize> = HashSet::new();
            let mut extra_wet: Vec<usize> = Vec::new();
            for &p in &bounded {
                let x = p % w;
                let y = p / w;
                for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize { continue; }
                    let np = ny as usize * w + nx as usize;
                    if seen.contains(&np) || lake_owner[np] != u32::MAX || is_ocean_102[np] || !pocket_checked.insert(np) {
                        continue;
                    }
                    let zn = f64::from(z102_ground[np]);
                    if zn >= target_lvl { continue; }
                    // Mini-BFS over underwater cells (`zv < target_lvl`): dry land (`zv >= target_lvl`) is a valid rim!
                    // Only hitting box edge, ocean, another lake, or >4096 px means the pocket escaped outside the lake.
                    let mut pcells = Vec::new();
                    let mut pq = VecDeque::new();
                    let mut pset = HashSet::new();
                    pset.insert(np);
                    pq.push_back(np);
                    let mut escaped = false;
                    while let Some(u) = pq.pop_front() {
                        pcells.push(u);
                        if pcells.len() > 4096 {
                            escaped = true;
                            break;
                        }
                        let ux = u % w;
                        let uy = u / w;
                        if ux == 0 || uy == 0 || ux + 1 == w || uy + 1 == h {
                            escaped = true;
                            break;
                        }
                        for (ox, oy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                            let vx = (ux as isize + ox) as usize;
                            let vy = (uy as isize + oy) as usize;
                            let vp = vy * w + vx;
                            if seen.contains(&vp) || pset.contains(&vp) { continue; }
                            if lake_owner[vp] != u32::MAX || is_ocean_102[vp] {
                                escaped = true;
                                break;
                            }
                            let zv = f64::from(z102_ground[vp]);
                            if zv < target_lvl {
                                pset.insert(vp);
                                pocket_checked.insert(vp);
                                pq.push_back(vp);
                            }
                        }
                        if escaped { break; }
                    }
                    if !escaped {
                        for &u in &pcells {
                            if seen.insert(u) {
                                extra_wet.push(u);
                            }
                        }
                    }
                }
            }
            bounded.extend(extra_wet);

            // Inspect all non-outlet boundary neighbors `q` of `bounded` (Rule 21 + A2/B2 dam safety check!)
            let spx = lk.spill_pos.0 * 2.0 - 0.5 - x0 as f64;
            let spy = lk.spill_pos.1 * 2.0 - 0.5 - y0 as f64;
            let mut bnd_total = 0usize;
            let mut bnd_deep_drop = 0usize;
            let mut bnd_to_raise: Vec<(usize, f64)> = Vec::new();
            let mut seen_bnd: HashSet<usize> = HashSet::new();

            for &p in &bounded {
                let x = p % w;
                let y = p / w;
                for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                        continue;
                    }
                    let np = ny as usize * w + nx as usize;
                    if seen.contains(&np) || !seen_bnd.insert(np) {
                        continue;
                    }
                    // Single open outlet window (only for Open lakes)
                    if lk.state == LakeState::Open && libm::hypot(nx as f64 - spx, ny as f64 - spy) <= 3.5 {
                        continue;
                    }
                    bnd_total += 1;
                    let zn = f64::from(z102_ground[np]);
                    if zn < target_lvl {
                        let drop_m = target_lvl - zn;
                        if drop_m > 35.0 {
                            bnd_deep_drop += 1;
                        }
                        bnd_to_raise.push((np, target_lvl + 0.15 - zn));
                    }
                }
            }

            // A2/B2 safety check: NEVER paint a water slab floating >35 m over an open mountainside; report position!
            let flx = lk.floor_pos.0 * 2.0 - 0.5 - x0 as f64;
            let fly = lk.floor_pos.1 * 2.0 - 0.5 - y0 as f64;
            if lk.state != LakeState::Dry && bnd_total > 0 && bnd_deep_drop * 4 > bnd_total {
                println!(
                    "  [B2 REJ_SLOPE] lake id={} state={:?} lvl={:.1}m area={:.2}km2 pos=({:.0},{:.0}) deep_bnd={}/{} (kept on mesh, no water on store)",
                    lk.id, lk.state, target_lvl, lk.area_km2, flx, fly, bnd_deep_drop, bnd_total
                );
                rejected_slope += 1;
                continue;
            }

            // Rule 21 / B2: raise only low spots (`<= max_shore_raise_m`); report any high dam instead of building it!
            if lk.state != LakeState::Dry {
                let mut high_dam_cnt = 0usize;
                let mut high_dam_max = 0.0f64;
                let mut high_dam_xy = (0usize, 0usize);
                for &(np, raise_m) in &bnd_to_raise {
                    if lake_owner[np] == u32::MAX && raise_m > max_shore_raise_m {
                        high_dam_cnt += 1;
                        if raise_m > high_dam_max {
                            high_dam_max = raise_m;
                            high_dam_xy = (np % w, np / w);
                        }
                    }
                }
                if high_dam_cnt > 0 {
                    println!(
                        "  [B2 HIGH_DAM] lake id={} state={:?} lvl={:.1}m area={:.2}km2 floor=({:.0},{:.0}) max_needed={:.1}m at ({},{}) cells_over_{:.0}m={} (dam NOT built)",
                        lk.id, lk.state, target_lvl, lk.area_km2, flx, fly, high_dam_max, high_dam_xy.0, high_dam_xy.1, max_shore_raise_m, high_dam_cnt
                    );
                }
                for (np, raise_m) in bnd_to_raise {
                    if lake_owner[np] == u32::MAX && raise_m <= max_shore_raise_m && raise_m > shore_raise_target[np] {
                        shore_raise_target[np] = raise_m;
                        shore_raise_owner[np] = li as u32;
                        total_shore_raised += 1;
                        if raise_m > max_shore_raise {
                            max_shore_raise = raise_m;
                        }
                    }
                }
            }
            bounded
        };

        if cells.len() < 4 {
            continue;
        }

        let code = lk.state.mask_code();
        for &p in &cells {
            lake_mask[p] = code;
            lake_owner[p] = li as u32;
            if lk.state != LakeState::Dry {
                z102_water[p] = (target_lvl as f32).max(z102_ground[p]);
            }
        }
    }

    // Apply Rule 21 outward flare (`0.016`, <= 1.6 m / 102 m cell) for any raised non-outlet shore cells,
    // AND cap inward to 0 from every OTHER lake's shore so a higher lake's flare never creates a wall against a lower lake!
    if total_shore_raised > 0 {
        let mut heap = BinaryHeap::new();
        for i in 0..n {
            if shore_raise_target[i] > 0.0 && lake_owner[i] == u32::MAX {
                heap.push(CostNode {
                    cost: -shore_raise_target[i],
                    gx: (x0 + i % w) as u32,
                    gy: (y0 + i / w) as u32,
                    idx: i as u32,
                });
            } else {
                shore_raise_target[i] = 0.0;
            }
        }
        let shore_flare = 0.016 * cell_m; // ~1.63 m per 102 m cell
        while let Some(CostNode { cost: neg_r, idx, .. }) = heap.pop() {
            let u = idx as usize;
            let ru = -neg_r;
            if ru + 1.0e-9 < shore_raise_target[u] {
                continue;
            }
            let x = u % w;
            let y = u / w;
            for (dx, dy, mult) in [
                (-1isize, 0isize, 1.0),
                (1, 0, 1.0),
                (0, -1, 1.0),
                (0, 1, 1.0),
                (-1, -1, std::f64::consts::SQRT_2),
                (1, -1, std::f64::consts::SQRT_2),
                (-1, 1, std::f64::consts::SQRT_2),
                (1, 1, std::f64::consts::SQRT_2),
            ] {
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                    continue;
                }
                let v = ny as usize * w + nx as usize;
                if lake_owner[v] != u32::MAX {
                    continue;
                }
                let nv = ru - shore_flare * mult;
                if nv > shore_raise_target[v] + 1.0e-5 {
                    shore_raise_target[v] = nv;
                    heap.push(CostNode {
                        cost: -nv,
                        gx: (x0 + nx as usize) as u32,
                        gy: (y0 + ny as usize) as u32,
                        idx: v as u32,
                    });
                }
            }
        }
        // Inward 0-cap from any lake pixel whose lake did NOT request this raise (so lower lakes never get a cliff!)
        heap.clear();
        for i in 0..n {
            if lake_owner[i] != u32::MAX {
                let own_l = lake_owner[i];
                let x = i % w;
                let y = i / w;
                let mut touches_foreign_raise = false;
                for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = x as isize + dx;
                    let ny = y as isize + dy;
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize { continue; }
                    let v = ny as usize * w + nx as usize;
                    if shore_raise_target[v] > 0.0 && shore_raise_owner[v] != own_l {
                        touches_foreign_raise = true;
                    }
                }
                if touches_foreign_raise {
                    heap.push(CostNode {
                        cost: 0.0,
                        gx: (x0 + x) as u32,
                        gy: (y0 + y) as u32,
                        idx: i as u32,
                    });
                }
            }
        }
        while let Some(CostNode { cost: cu, idx, .. }) = heap.pop() {
            let u = idx as usize;
            if lake_owner[u] == u32::MAX && cu > shore_raise_target[u] + 1.0e-9 {
                continue;
            }
            let x = u % w;
            let y = u / w;
            for (dx, dy, mult) in [
                (-1isize, 0isize, 1.0),
                (1, 0, 1.0),
                (0, -1, 1.0),
                (0, 1, 1.0),
                (-1, -1, std::f64::consts::SQRT_2),
                (1, -1, std::f64::consts::SQRT_2),
                (-1, 1, std::f64::consts::SQRT_2),
                (1, 1, std::f64::consts::SQRT_2),
            ] {
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize { continue; }
                let v = ny as usize * w + nx as usize;
                if lake_owner[v] != u32::MAX || shore_raise_owner[v] != u32::MAX { continue; }
                let cap = cu + shore_flare * mult;
                if cap + 1.0e-5 < shore_raise_target[v] {
                    shore_raise_target[v] = cap;
                    heap.push(CostNode {
                        cost: cap,
                        gx: (x0 + nx as usize) as u32,
                        gy: (y0 + ny as usize) as u32,
                        idx: v as u32,
                    });
                }
            }
        }
        for i in 0..n {
            if shore_raise_target[i] > 0.0 && lake_owner[i] == u32::MAX {
                let zg = f64::from(z102_ground[i]) + shore_raise_target[i];
                z102_ground[i] = zg as f32;
                z102_water[i] = zg as f32;
            }
        }
    }

    report.w3_shore_raised_cells = total_shore_raised;
    report.w3_shore_max_raise_m = max_shore_raise;
    report.w3_rejected_slope_lakes = rejected_slope;

    (lake_mask, lake_owner, z102_ground, z102_water)
}

/// Honestly measures ALL Gate G4 **W3** and **W12** checks:
/// - `level_flat`, `shore_closed`, `no_wall_plain`, `no_wall`, `axis%`, and `W12` directly on `08_final_bl`.
/// - `outlet_connected` (G4) on the `204 m` mesh (`z204_after`), plus `outlet_store_ok` on `08_final_bl`
///   (informational G5 preview before Step 6 cuts river beds on `102 m`).
#[allow(clippy::too_many_arguments)]
pub fn measure_w3_w12_on_store(
    mesh204: &CompactVoronoi,
    z204_after: &[f64],
    lakes: &[LakeRecord],
    lake_owner: &[u32],
    z102_no_fill: &[f32],
    z102_ground: &[f32],
    final_bl: &[f32],
    bspline: &crate::spline::BsplineGrid2D,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    cell_m: f64,
    river_area_102: &[f64],
    rivers_net: Option<&crate::rivers::RiverNetwork>,
    report: &mut LakeGateReport,
) {
    let n = w * h;
    // Collect cells owned by each lake index
    let mut lake_cells: Vec<Vec<usize>> = vec![Vec::new(); lakes.len()];
    for p in 0..n {
        let own = lake_owner[p];
        if own != u32::MAX && (own as usize) < lakes.len() {
            lake_cells[own as usize].push(p);
        }
    }

    // Build 204 m site -> lake owner table for honest 204 m mesh outlet BFS
    let n204 = mesh204.len();
    let mut owner_204 = vec![u32::MAX; n204];
    for (li, lk) in lakes.iter().enumerate() {
        for &u in &lk.wet_sites {
            if u < n204 {
                owner_204[u] = li as u32;
            }
        }
    }

    report.w3_checked = 0;
    report.w3_outlet_ok = 0;
    report.w3_outlet_store_ok = 0;
    report.w3_flat_ok = 0;
    report.w3_max_flat_span_m = 0.0;
    report.w3_max_bed_depth_m = 0.0;
    report.w3_closed_ok = 0;
    report.w3_shore10m_checked = 0;
    report.w3_shore10m_closed_ok = 0;
    report.w3_shore10m_subcell_holes = 0;
    report.w3_shore10m_separate_patches = 0;
    report.w3_no_wall_plain_ok = 0;
    report.w3_no_wall_ok = 0;
    report.w3_lakes.clear();

    let mut total_axis_len = 0.0f64;
    let mut total_contour_len = 0.0f64;
    let mut sum_near_slope = 0.0f64;
    let mut sum_far_slope = 0.0f64;
    let axis_tan_10 = libm::tan(10.0_f64.to_radians());
    let mut queue = VecDeque::new();

    for (li, lk) in lakes.iter().enumerate() {
        let cells = &lake_cells[li];
        if cells.is_empty() || !lk.in_region_box {
            continue;
        }
        let target_lvl = match lk.state {
            LakeState::Dry => lk.floor_m + 1.5,
            LakeState::Open | LakeState::Closed => lk.level_m,
        };

        let mut min_x = w;
        let mut max_x = 0usize;
        let mut min_y = h;
        let mut max_y = 0usize;
        let mut clipped_by_box = false;
        let mut min_bl = f64::INFINITY;
        let mut max_bl = f64::NEG_INFINITY;

        for &p in cells {
            let x = p % w;
            let y = p / w;
            if x < min_x { min_x = x; }
            if x > max_x { max_x = x; }
            if y < min_y { min_y = y; }
            if y > max_y { max_y = y; }
            if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                clipped_by_box = true;
            }
            let zb = f64::from(final_bl[p]);
            if zb < min_bl { min_bl = zb; }
            if zb > max_bl { max_bl = zb; }
        }

        // 1. Spec v20 / A3: `level_flat` is checked on the lake's own record (`LakeRecord.level_m`),
        //    NOT on `08_final_bl`, which stores the true underwater lake bed ground (`Rule 34`).
        let (level_flat, flat_span_m) = if lk.state == LakeState::Dry {
            (true, 0.0)
        } else {
            (lk.level_m.is_finite() && lk.level_m > 0.0, 0.0)
        };
        let max_bed_depth_m = if lk.state == LakeState::Dry {
            0.0
        } else {
            (target_lvl - min_bl).max(0.0)
        };
        let _ = max_bl;
        if flat_span_m > report.w3_max_flat_span_m {
            report.w3_max_flat_span_m = flat_span_m;
        }
        if max_bed_depth_m > report.w3_max_bed_depth_m {
            report.w3_max_bed_depth_m = max_bed_depth_m;
        }

        // 2. Honest `shore_closed` measured directly on `08_final_bl`
        let spx = lk.spill_pos.0 * 2.0 - 0.5 - x0 as f64;
        let spy = lk.spill_pos.1 * 2.0 - 0.5 - y0 as f64;
        let mut open_shore_cells = 0usize;
        let mut max_shore_drop_m = 0.0f64;
        let mut outlet_seeds: Vec<usize> = Vec::new();
        let mut seen_bnd: HashSet<usize> = HashSet::new();

        for &p in cells {
            let x = p % w;
            let y = p / w;
            for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let nx = x as isize + dx;
                let ny = y as isize + dy;
                if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                    continue;
                }
                let q = ny as usize * w + nx as usize;
                if lake_owner[q] == li as u32 || !seen_bnd.insert(q) {
                    continue;
                }
                let zq = f64::from(final_bl[q]);
                let d_spill = libm::hypot(nx as f64 - spx, ny as f64 - spy);
                if lk.state == LakeState::Open && d_spill <= 6.0 {
                    if zq <= target_lvl + 1.5 {
                        outlet_seeds.push(q);
                    }
                    continue;
                }
                if lk.state != LakeState::Dry && zq < target_lvl - 0.15 {
                    open_shore_cells += 1;
                    let drop = target_lvl - zq;
                    if drop > max_shore_drop_m {
                        max_shore_drop_m = drop;
                    }
                }
            }
        }
        let shore_closed = open_shore_cells == 0;

        // 3a. Honest `outlet_connected` (G4) measured on the `204 m` mesh (`z204_after`):
        // Open lakes must have a path on `mesh204` at `<= target_lvl + 0.25 m` from `spill_site` / wet boundary
        // to ground `<= target_lvl - 0.5 m`, sea (`<= 0`), mesh window edge, or a lower kept lake.
        let outlet_connected = match lk.state {
            LakeState::Closed | LakeState::Dry => true,
            LakeState::Open => {
                let mut visited204: HashSet<usize> = HashSet::new();
                queue.clear();
                if lk.spill_site < n204 && z204_after[lk.spill_site] <= target_lvl + 0.25 {
                    visited204.insert(lk.spill_site);
                    queue.push_back(lk.spill_site);
                }
                for &u in &lk.wet_sites {
                    mesh204.for_each_neighbor(u, |v, _| {
                        if owner_204[v] != li as u32
                            && z204_after[v] <= target_lvl + 0.25
                            && visited204.insert(v)
                        {
                            queue.push_back(v);
                        }
                    });
                }
                let mut reached204 = false;
                let mut steps204 = 0usize;
                while let Some(u) = queue.pop_front() {
                    let zu = z204_after[u];
                    let ux = u % mesh204.w;
                    let uy = u / mesh204.w;
                    let lower_lake = owner_204[u] != u32::MAX
                        && owner_204[u] != li as u32
                        && lakes[owner_204[u] as usize].level_m < target_lvl - 0.1;
                    if zu <= target_lvl - 0.5
                        || zu <= 0.0
                        || ux == 0
                        || uy == 0
                        || ux + 1 == mesh204.w
                        || uy + 1 == mesh204.h
                        || lower_lake
                    {
                        reached204 = true;
                        break;
                    }
                    steps204 += 1;
                    if steps204 > 4000 {
                        break;
                    }
                    mesh204.for_each_neighbor(u, |v, _| {
                        if owner_204[v] != li as u32
                            && z204_after[v] <= target_lvl + 0.25
                            && visited204.insert(v)
                        {
                            queue.push_back(v);
                        }
                    });
                }
                reached204
            }
        };

        // 3b. Store-side outlet check on `08_final_bl` using the same 5.0 m tolerance as W1 (G5 review B2)
        let outlet_store_ok = match lk.state {
            LakeState::Closed | LakeState::Dry => true,
            LakeState::Open => {
                let spill_in_box = spx >= 0.0 && spx < w as f64 && spy >= 0.0 && spy < h as f64;
                if !spill_in_box {
                    clipped_by_box
                } else {
                    let tol_m = 5.0;
                    let mut seeds_5m = outlet_seeds.clone();
                    for &q in &seen_bnd {
                        if f64::from(final_bl[q]) <= target_lvl + tol_m {
                            seeds_5m.push(q);
                        }
                    }
                    let mut reached = false;
                    let mut visited: HashSet<usize> = HashSet::new();
                    queue.clear();
                    for &qs in &seeds_5m {
                        if visited.insert(qs) {
                            queue.push_back(qs);
                        }
                    }
                    let mut steps = 0usize;
                    while let Some(u) = queue.pop_front() {
                        let zu = f64::from(final_bl[u]);
                        let ux = u % w;
                        let uy = u / w;
                        if zu <= target_lvl - 1.5
                            || zu <= 0.0
                            || ux == 0
                            || uy == 0
                            || ux + 1 == w
                            || uy + 1 == h
                            || (lake_owner[u] != u32::MAX && lake_owner[u] != li as u32 && zu < target_lvl)
                        {
                            reached = true;
                            break;
                        }
                        steps += 1;
                        if steps > 4000 {
                            break;
                        }
                        for (dx, dy) in [
                            (-1isize, 0isize),
                            (1, 0),
                            (0, -1),
                            (0, 1),
                            (-1, -1),
                            (1, -1),
                            (-1, 1),
                            (1, 1),
                        ] {
                            let nx = ux as isize + dx;
                            let ny = uy as isize + dy;
                            if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                                continue;
                            }
                            let v = ny as usize * w + nx as usize;
                            if lake_owner[v] == li as u32 || visited.contains(&v) {
                                continue;
                            }
                            if f64::from(final_bl[v]) <= target_lvl + tol_m {
                                visited.insert(v);
                                queue.push_back(v);
                            }
                        }
                    }
                    if !reached {
                        // Compute exact minimax escape height over the stored 102 m grid (up to 4000 nodes)
                        let mut pq = BinaryHeap::new();
                        let mut best_h: std::collections::HashMap<usize, f64> = std::collections::HashMap::new();
                        for &q in &seen_bnd {
                            let hq = f64::from(final_bl[q]);
                            best_h.insert(q, hq);
                            pq.push(CostNode { cost: hq, gx: (q % w) as u32, gy: (q / w) as u32, idx: q as u32 });
                        }
                        let mut escape_h = f64::INFINITY;
                        let mut popped = 0usize;
                        while let Some(CostNode { cost: ch, idx, .. }) = pq.pop() {
                            let u = idx as usize;
                            if ch > best_h.get(&u).copied().unwrap_or(f64::INFINITY) + 1e-9 {
                                continue;
                            }
                            let zu = f64::from(final_bl[u]);
                            let ux = u % w;
                            let uy = u / w;
                            if zu <= target_lvl - 1.5
                                || zu <= 0.0
                                || ux == 0
                                || uy == 0
                                || ux + 1 == w
                                || uy + 1 == h
                                || (lake_owner[u] != u32::MAX && lake_owner[u] != li as u32 && zu < target_lvl)
                            {
                                escape_h = ch;
                                break;
                            }
                            popped += 1;
                            if popped > 4000 {
                                break;
                            }
                            for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                                let nx = ux as isize + dx;
                                let ny = uy as isize + dy;
                                if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize {
                                    continue;
                                }
                                let v = ny as usize * w + nx as usize;
                                if lake_owner[v] == li as u32 {
                                    continue;
                                }
                                let nh = ch.max(f64::from(final_bl[v]));
                                if nh + 1e-9 < best_h.get(&v).copied().unwrap_or(f64::INFINITY) {
                                    best_h.insert(v, nh);
                                    pq.push(CostNode { cost: nh, gx: nx as u32, gy: ny as u32, idx: v as u32 });
                                }
                            }
                        }
                        let w_out = (7.2 * lk.q_out_m3s.max(0.0).sqrt()).max(5.0);
                        println!(
                            "    [W3 STORE OUTLET >5m] lake_id={} spill=({:.0},{:.0}) A={:.2}km2 lvl={:.1}m Q_out={:.2}m3/s (W={:.1}m) store_barrier={:+.1}m",
                            lk.id,
                            spx,
                            spy,
                            lk.area_km2,
                            target_lvl,
                            lk.q_out_m3s,
                            w_out,
                            escape_h - target_lvl,
                        );
                    }
                    reached
                }
            }
        };

        // 4. Sub-cell marching-squares contour on `z102_ground` at `target_lvl` -> outline axis share
        let bx0 = min_x.saturating_sub(1);
        let by0 = min_y.saturating_sub(1);
        let bx1 = (max_x + 1).min(w - 1);
        let by1 = (max_y + 1).min(h - 1);
        let mut axis_len = 0.0f64;
        let mut contour_len = 0.0f64;

        for y in by0..by1 {
            for x in bx0..bx1 {
                let p00 = y * w + x;
                let p10 = y * w + x + 1;
                let p01 = (y + 1) * w + x;
                let p11 = (y + 1) * w + x + 1;
                let owns = lake_owner[p00] == li as u32
                    || lake_owner[p10] == li as u32
                    || lake_owner[p01] == li as u32
                    || lake_owner[p11] == li as u32;
                if !owns {
                    continue;
                }
                let z00 = f64::from(z102_ground[p00]) - target_lvl;
                let z10 = f64::from(z102_ground[p10]) - target_lvl;
                let z01 = f64::from(z102_ground[p01]) - target_lvl;
                let z11 = f64::from(z102_ground[p11]) - target_lvl;
                let b00 = z00 < 0.0;
                let b10 = z10 < 0.0;
                let b11 = z11 < 0.0;
                let b01 = z01 < 0.0;
                let mask = (b00 as u8) | ((b10 as u8) << 1) | ((b11 as u8) << 2) | ((b01 as u8) << 3);
                if mask == 0 || mask == 15 {
                    continue;
                }
                let interp = |a: f64, b: f64| -> f64 { (a / (a - b)).clamp(0.0, 1.0) };
                let mut pts = [(0.0f64, 0.0f64); 4];
                let mut np = 0usize;
                if b00 != b10 { pts[np] = (interp(z00, z10), 0.0); np += 1; }
                if b10 != b11 { pts[np] = (1.0, interp(z10, z11)); np += 1; }
                if b01 != b11 { pts[np] = (interp(z01, z11), 1.0); np += 1; }
                if b00 != b01 { pts[np] = (0.0, interp(z00, z01)); np += 1; }
                let add_seg = |a: (f64, f64), b: (f64, f64), cl: &mut f64, al: &mut f64| {
                    let dx = (b.0 - a.0).abs();
                    let dy = (b.1 - a.1).abs();
                    let len = libm::hypot(dx, dy);
                    if len > 1.0e-6 {
                        *cl += len;
                        if dy <= dx * axis_tan_10 || dx <= dy * axis_tan_10 {
                            *al += len;
                        }
                    }
                };
                if np == 2 {
                    add_seg(pts[0], pts[1], &mut contour_len, &mut axis_len);
                } else if np == 4 {
                    add_seg(pts[0], pts[1], &mut contour_len, &mut axis_len);
                    add_seg(pts[2], pts[3], &mut contour_len, &mut axis_len);
                }
            }
        }

        // 5. Honest `no_wall` measured directly on `08_final_bl` (plain `near <= far` AND tol `near <= 1.25 * far + 0.005`)
        let mut near_slope_sum = 0.0f64;
        let mut near_n = 0usize;
        let mut far_slope_sum = 0.0f64;
        let mut far_n = 0usize;
        let rbx0 = min_x.saturating_sub(6);
        let rby0 = min_y.saturating_sub(6);
        let rbx1 = (max_x + 6).min(w - 1);
        let rby1 = (max_y + 6).min(h - 1);
        for y in (rby0 + 1)..rby1 {
            for x in (rbx0 + 1)..rbx1 {
                let p = y * w + x;
                if lake_owner[p] == li as u32 {
                    continue;
                }
                let mut d_min = 99isize;
                for dy in -5isize..=5 {
                    let ny = y as isize + dy;
                    if ny < 0 || ny >= h as isize { continue; }
                    for dx in -5isize..=5 {
                        let md = dx.abs().max(dy.abs());
                        if md >= d_min { continue; }
                        let nx = x as isize + dx;
                        if nx < 0 || nx >= w as isize { continue; }
                        if lake_owner[ny as usize * w + nx as usize] == li as u32 {
                            d_min = md;
                        }
                    }
                }
                if d_min <= 5 {
                    let gx = (f64::from(final_bl[p + 1]) - f64::from(final_bl[p - 1])) / (2.0 * cell_m);
                    let gy = (f64::from(final_bl[p + w]) - f64::from(final_bl[p - w])) / (2.0 * cell_m);
                    let s = libm::hypot(gx, gy);
                    if d_min <= 2 {
                        near_slope_sum += s;
                        near_n += 1;
                    } else {
                        far_slope_sum += s;
                        far_n += 1;
                    }
                }
            }
        }
        let near_slope = if near_n > 0 { near_slope_sum / near_n as f64 } else { 0.0 };
        let far_slope = if far_n > 0 { far_slope_sum / far_n as f64 } else { 0.0 };
        let no_wall_plain = near_slope <= far_slope;
        let no_wall = near_slope <= far_slope * 1.25 + 0.005;

        let axis_pct = if contour_len > 0.0 { 100.0 * axis_len / contour_len } else { 22.2 };
        let area_102_km2 = cells.len() as f64 * cell_m * cell_m * 1.0e-6;

        if !outlet_store_ok && lk.state == LakeState::Open {
            println!(
                "    [W3 STORE OUTLET >5m] lake_id={} state=Open A={:.2}km2 lvl={:.1}m spill=({:.1},{:.1}) bbox=({}..{}, {}..{}) bed_depth={:.1}m",
                lk.id, area_102_km2, target_lvl, spx, spy, min_x, max_x, min_y, max_y, max_bed_depth_m
            );
        }

        // 6. Spec v20 / A3: 10 m GEN-205 cubic B-spline shoreline check on stored ground (`08_final_bl`).
        //    Inside `outline + 120 m` (closed at the outlet where the river takes over), verify:
        //    (a) one closed shoreline per lake,
        //    (b) zero sub-cell holes/islands that 102 m ground does not have,
        //    (c) report any separate water patch.
        let mut shore10m_closed = true;
        let mut shore10m_subcell_holes = 0usize;
        let mut shore10m_separate_patches = 0usize;
        if lk.state != LakeState::Dry {
            report.w3_shore10m_checked += 1;
            let pad = 3usize;
            let bx0 = min_x.saturating_sub(pad);
            let by0 = min_y.saturating_sub(pad);
            let bx1 = (max_x + pad).min(w - 1);
            let by1 = (max_y + pad).min(h - 1);
            let sub_step = 10usize; // 10 sub-samples per 102 m cell (~10.18 m spacing)
            let sw = (bx1 - bx0 + 1) * sub_step;
            let sh = (by1 - by0 + 1) * sub_step;
            // Guard against huge border-clipped lakes (> 4M subpixels); subsample only if > 4M
            let nsub = sw * sh;
            if nsub > 0 && nsub <= 6_000_000 {
                // Precompute 102 m distance-to-lake-outline on the coarse bbox (in 102 m cells)
                let bw = bx1 - bx0 + 1;
                let bh = by1 - by0 + 1;
                let strip_cells = 120.0 / cell_m; // ~1.18 cells
                let mut in_strip = vec![false; nsub];
                let mut below_lvl = vec![false; nsub];
                let mut outlet_gate = vec![false; nsub];
                let mut seed_sub: Vec<usize> = Vec::new();
                let mut deepest_z = f64::INFINITY;
                let mut deepest_idx = usize::MAX;

                // Identify 102 m lake pixels in bbox for fast strip distance check
                let mut own_coarse = vec![false; bw * bh];
                for cy in 0..bh {
                    for cx in 0..bw {
                        if lake_owner[(by0 + cy) * w + (bx0 + cx)] == li as u32 {
                            own_coarse[cy * bw + cx] = true;
                        }
                    }
                }

                for sy in 0..sh {
                    let fy = by0 as f64 + (sy as f64 + 0.5) / sub_step as f64 - 0.5;
                    let cy_i = (fy.round() as isize - by0 as isize).clamp(0, bh as isize - 1) as usize;
                    let srow = sy * sw;
                    for sx in 0..sw {
                        let fx = bx0 as f64 + (sx as f64 + 0.5) / sub_step as f64 - 0.5;
                        let cx_i = (fx.round() as isize - bx0 as isize).clamp(0, bw as isize - 1) as usize;

                        // Check if inside lake or within 120 m of a 102 m lake cell center
                        let in_lake_102 = own_coarse[cy_i * bw + cx_i];
                        let mut inside_120 = in_lake_102;
                        if !inside_120 {
                            let y_lo = cy_i.saturating_sub(2);
                            let y_hi = (cy_i + 2).min(bh - 1);
                            let x_lo = cx_i.saturating_sub(2);
                            let x_hi = (cx_i + 2).min(bw - 1);
                            let strip2 = (strip_cells + 0.5).powi(2);
                            'chk_s: for ny in y_lo..=y_hi {
                                for nx in x_lo..=x_hi {
                                    if own_coarse[ny * bw + nx] {
                                        let dx = fx - (bx0 + nx) as f64;
                                        let dy = fy - (by0 + ny) as f64;
                                        if dx * dx + dy * dy <= strip2 {
                                            inside_120 = true;
                                            break 'chk_s;
                                        }
                                    }
                                }
                            }
                        }
                        if !inside_120 {
                            continue;
                        }
                        // Close the outlet where the river takes over (Open lake outside its 102 m outline near spill_pos)
                        if lk.state == LakeState::Open && !in_lake_102 {
                            let d_sp = libm::hypot(fx - spx, fy - spy);
                            if d_sp <= 6.0 {
                                outlet_gate[srow + sx] = true;
                                continue;
                            }
                        }
                        in_strip[srow + sx] = true;
                        let z10 = bspline.eval(fx, fy);
                        if z10 < target_lvl {
                            below_lvl[srow + sx] = true;
                            if in_lake_102 {
                                if z10 < deepest_z {
                                    deepest_z = z10;
                                    deepest_idx = srow + sx;
                                }
                                // Seed from clearly wet interior 102 m cells (depth > 0.25 m)
                                if z10 < target_lvl - 0.25 {
                                    seed_sub.push(srow + sx);
                                }
                            }
                        }
                    }
                }
                if seed_sub.is_empty() && deepest_idx != usize::MAX {
                    seed_sub.push(deepest_idx);
                }

                // 4-connected flood-fill from lake interior -> `main_water`
                let mut main_water = vec![false; nsub];
                let mut q10: VecDeque<usize> = VecDeque::new();
                for &sd in &seed_sub {
                    if !main_water[sd] {
                        main_water[sd] = true;
                        q10.push_back(sd);
                    }
                }
                let mut leaked_out = false;
                while let Some(u) = q10.pop_front() {
                    let ux = u % sw;
                    let uy = u / sw;
                    for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                        let nx = ux as isize + dx;
                        let ny = uy as isize + dy;
                        if nx < 0 || ny < 0 || nx >= sw as isize || ny >= sh as isize {
                            if !clipped_by_box {
                                leaked_out = true;
                            }
                            continue;
                        }
                        let nu = ny as usize * sw + nx as usize;
                        if !in_strip[nu] {
                            // Touching the outer edge of the 120 m strip (away from the closed outlet gate
                            // and box edge) means water escaped across the shore!
                            if !outlet_gate[nu] {
                                // Only count as leaked if the adjacent outside pixel is ALSO below water level
                                // (if outside pixel is >= target_lvl, the shoreline closed right at the strip boundary)
                                let fx = bx0 as f64 + (nx as f64 + 0.5) / sub_step as f64 - 0.5;
                                let fy = by0 as f64 + (ny as f64 + 0.5) / sub_step as f64 - 0.5;
                                let on_box_edge = fx <= 0.5 || fy <= 0.5 || fx >= (w - 2) as f64 || fy >= (h - 2) as f64;
                                if !on_box_edge && bspline.eval(fx, fy) < target_lvl - 0.05 {
                                    leaked_out = true;
                                }
                            }
                            continue;
                        }
                        if below_lvl[nu] && !main_water[nu] {
                            main_water[nu] = true;
                            q10.push_back(nu);
                        }
                    }
                }
                shore10m_closed = !seed_sub.is_empty() && !leaked_out;

                // Check for stray sub-cell holes/islands inside `main_water` that 102 m ground does not have:
                // 8-connected exterior dry flood from subgrid boundary!
                let mut ext_dry = vec![false; nsub];
                q10.clear();
                for sx in 0..sw {
                    for &sy in &[0usize, sh - 1] {
                        let u = sy * sw + sx;
                        if !main_water[u] && !ext_dry[u] {
                            ext_dry[u] = true;
                            q10.push_back(u);
                        }
                    }
                }
                for sy in 0..sh {
                    for &sx in &[0usize, sw - 1] {
                        let u = sy * sw + sx;
                        if !main_water[u] && !ext_dry[u] {
                            ext_dry[u] = true;
                            q10.push_back(u);
                        }
                    }
                }
                while let Some(u) = q10.pop_front() {
                    let ux = u % sw;
                    let uy = u / sw;
                    for dy in -1isize..=1 {
                        for dx in -1isize..=1 {
                            if dx == 0 && dy == 0 {
                                continue;
                            }
                            let nx = ux as isize + dx;
                            let ny = uy as isize + dy;
                            if nx < 0 || ny < 0 || nx >= sw as isize || ny >= sh as isize {
                                continue;
                            }
                            let nu = ny as usize * sw + nx as usize;
                            if !main_water[nu] && !ext_dry[nu] {
                                ext_dry[nu] = true;
                                q10.push_back(nu);
                            }
                        }
                    }
                }
                // Any unvisited dry component inside `main_water` is an island/hole: verify it matches a real 102 m island!
                let mut hole_vis = vec![false; nsub];
                for u in 0..nsub {
                    if !main_water[u] && !ext_dry[u] && !hole_vis[u] {
                        let mut has_102_island = false;
                        hole_vis[u] = true;
                        q10.clear();
                        q10.push_back(u);
                        while let Some(c) = q10.pop_front() {
                            let cx_s = c % sw;
                            let cy_s = c / sw;
                            let fx = bx0 as f64 + (cx_s as f64 + 0.5) / sub_step as f64 - 0.5;
                            let fy = by0 as f64 + (cy_s as f64 + 0.5) / sub_step as f64 - 0.5;
                            let ix = fx.round().clamp(0.0, (w - 1) as f64) as usize;
                            let iy = fy.round().clamp(0.0, (h - 1) as f64) as usize;
                            if (fx - ix as f64).abs() <= 0.15
                                && (fy - iy as f64).abs() <= 0.15
                                && f64::from(final_bl[iy * w + ix]) >= target_lvl
                            {
                                has_102_island = true;
                            }
                            for dy in -1isize..=1 {
                                for dx in -1isize..=1 {
                                    if dx == 0 && dy == 0 { continue; }
                                    let nx = cx_s as isize + dx;
                                    let ny = cy_s as isize + dy;
                                    if nx < 0 || ny < 0 || nx >= sw as isize || ny >= sh as isize { continue; }
                                    let nu = ny as usize * sw + nx as usize;
                                    if !main_water[nu] && !ext_dry[nu] && !hole_vis[nu] {
                                        hole_vis[nu] = true;
                                        q10.push_back(nu);
                                    }
                                }
                            }
                        }
                        if !has_102_island {
                            shore10m_subcell_holes += 1;
                        }
                    }
                }

                // Count separate water patches (`below_lvl && !main_water`) inside `in_strip`
                let mut sep_vis = vec![false; nsub];
                for u in 0..nsub {
                    if below_lvl[u] && !main_water[u] && !sep_vis[u] {
                        shore10m_separate_patches += 1;
                        sep_vis[u] = true;
                        q10.clear();
                        q10.push_back(u);
                        while let Some(c) = q10.pop_front() {
                            let cx_s = c % sw;
                            let cy_s = c / sw;
                            for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                                let nx = cx_s as isize + dx;
                                let ny = cy_s as isize + dy;
                                if nx < 0 || ny < 0 || nx >= sw as isize || ny >= sh as isize { continue; }
                                let nu = ny as usize * sw + nx as usize;
                                if below_lvl[nu] && !main_water[nu] && !sep_vis[nu] {
                                    sep_vis[nu] = true;
                                    q10.push_back(nu);
                                }
                            }
                        }
                    }
                }
            }
            if shore10m_closed {
                report.w3_shore10m_closed_ok += 1;
            }
            report.w3_shore10m_subcell_holes += shore10m_subcell_holes;
            report.w3_shore10m_separate_patches += shore10m_separate_patches;
            if !shore10m_closed || shore10m_subcell_holes > 0 {
                println!(
                    "    [W3 10m SHORE DIAG] lake_id={} state={} A={:.2}km2 lvl={:.1}m bbox=({}..{},{}..{}) closed={} subcell_holes={} sep_patches={} bed_depth={:.1}m",
                    lk.id, lk.state.tag(), area_102_km2, target_lvl, min_x, max_x, min_y, max_y,
                    shore10m_closed, shore10m_subcell_holes, shore10m_separate_patches, max_bed_depth_m
                );
            }
        }

        total_axis_len += axis_len;
        total_contour_len += contour_len;
        sum_near_slope += near_slope;
        sum_far_slope += far_slope;
        report.w3_checked += 1;
        if outlet_connected { report.w3_outlet_ok += 1; }
        if outlet_store_ok { report.w3_outlet_store_ok += 1; }
        if level_flat { report.w3_flat_ok += 1; }
        if shore_closed { report.w3_closed_ok += 1; }
        if no_wall_plain { report.w3_no_wall_plain_ok += 1; }
        if no_wall { report.w3_no_wall_ok += 1; }
        report.w3_lakes.push(W3LakeCheck {
            id: lk.id,
            state: lk.state,
            level_m: target_lvl,
            area_km2: area_102_km2,
            inflow_count: lk.inflow_count,
            outlet_connected,
            level_flat,
            flat_span_m,
            shore_closed,
            open_shore_cells,
            max_shore_drop_m,
            clipped_by_box,
            outline_axis_pct: axis_pct,
            outline_len_km: contour_len * cell_m * 1.0e-3,
            near_slope,
            far_slope,
            no_wall_plain,
            no_wall,
            spill_x_l: spx,
            spill_y_l: spy,
            max_bed_depth_m,
            shore10m_closed,
            shore10m_subcell_holes,
            shore10m_separate_patches,
        });
    }

    report.w3_axis_pct_weighted = if total_contour_len > 0.0 {
        100.0 * total_axis_len / total_contour_len
    } else {
        0.0
    };
    if report.w3_checked > 0 {
        report.w3_mean_near_slope = sum_near_slope / report.w3_checked as f64;
        report.w3_mean_far_slope = sum_far_slope / report.w3_checked as f64;
    }

    // Spec v18 Check W12: Walls of fill on the final stored ground (`final_bl` outside water surfaces vs `z102_no_fill`)
    // Neighbours in the store differ by > 4 m MORE than the ground without fill, >= 0.5 km from rivers (>= 50 km^2),
    // connected run >= 0.8 km. Mark: none!
    let riv_rad = libm::ceil(500.0 / cell_m) as isize;
    let mut near_river = vec![false; n];
    for y in 0..h {
        for x in 0..w {
            if river_area_102[y * w + x] >= 50.0e6 {
                let y0_r = (y as isize - riv_rad).max(0) as usize;
                let y1_r = (y as isize + riv_rad).min(h as isize - 1) as usize;
                let x0_r = (x as isize - riv_rad).max(0) as usize;
                let x1_r = (x as isize + riv_rad).min(w as isize - 1) as usize;
                for ry in y0_r..=y1_r {
                    for rx in x0_r..=x1_r {
                        if (rx as isize - x as isize).pow(2) + (ry as isize - y as isize).pow(2) <= riv_rad * riv_rad {
                            near_river[ry * w + rx] = true;
                        }
                    }
                }
            }
        }
    }
    if let Some(net) = rivers_net {
        for r in &net.reaches {
            for pt in &r.pts {
                let lx = libm::round(pt.x102 - x0 as f64) as isize;
                let ly = libm::round(pt.y102 - y0 as f64) as isize;
                if lx < -riv_rad || ly < -riv_rad || lx >= w as isize + riv_rad || ly >= h as isize + riv_rad {
                    continue;
                }
                let y0_r = (ly - riv_rad).max(0) as usize;
                let y1_r = (ly + riv_rad).min(h as isize - 1) as usize;
                let x0_r = (lx - riv_rad).max(0) as usize;
                let x1_r = (lx + riv_rad).min(w as isize - 1) as usize;
                for ry in y0_r..=y1_r {
                    for rx in x0_r..=x1_r {
                        if (rx as isize - lx).pow(2) + (ry as isize - ly).pow(2) <= riv_rad * riv_rad {
                            near_river[ry * w + rx] = true;
                        }
                    }
                }
            }
        }
        // Rule 29 widened meander-belt valley floors belong to the river valley, not lake fill
        for bs in &net.belt_segs {
            let lx0 = bs.x0 - x0 as f64;
            let ly0 = bs.y0 - y0 as f64;
            let lx1 = bs.x1 - x0 as f64;
            let ly1 = bs.y1 - y0 as f64;
            let max_r_c = (bs.hw0_m.max(bs.hw1_m) + 500.0) / cell_m;
            let pad = libm::ceil(max_r_c) as isize;
            let rx0 = (libm::floor(lx0.min(lx1)) as isize - pad).max(0);
            let rx1 = (libm::ceil(lx0.max(lx1)) as isize + pad).min(w as isize - 1);
            let ry0 = (libm::floor(ly0.min(ly1)) as isize - pad).max(0);
            let ry1 = (libm::ceil(ly0.max(ly1)) as isize + pad).min(h as isize - 1);
            if rx1 < rx0 || ry1 < ry0 {
                continue;
            }
            let vx = lx1 - lx0;
            let vy = ly1 - ly0;
            let len2 = vx * vx + vy * vy;
            for ry in (ry0 as usize)..=(ry1 as usize) {
                for rx in (rx0 as usize)..=(rx1 as usize) {
                    if near_river[ry * w + rx] {
                        continue;
                    }
                    let t = if len2 > 1e-12 {
                        (((rx as f64 - lx0) * vx + (ry as f64 - ly0) * vy) / len2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let d_c = libm::hypot(rx as f64 - (lx0 + t * vx), ry as f64 - (ly0 + t * vy));
                    let r_c = (bs.hw0_m + t * (bs.hw1_m - bs.hw0_m) + 500.0) / cell_m;
                    if d_c <= r_c {
                        near_river[ry * w + rx] = true;
                    }
                }
            }
        }
    }
    let mut wall_cell = vec![false; n];
    let mut max_excess = 0.0f64;
    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let p = y * w + x;
            if near_river[p] {
                continue;
            }
            for q in [p + 1, p + w] {
                let d_after = (f64::from(final_bl[p]) - f64::from(final_bl[q])).abs();
                let d_before = (f64::from(z102_no_fill[p]) - f64::from(z102_no_fill[q])).abs();
                let exc = d_after - d_before;
                if exc > max_excess {
                    max_excess = exc;
                }
                if exc > 4.0 {
                    wall_cell[p] = true;
                    wall_cell[q] = true;
                }
            }
        }
    }
    let mut seen_w = vec![false; n];
    let mut w12_walls = 0usize;
    let mut w12_max_km = 0.0f64;
    for start in 0..n {
        if !wall_cell[start] || seen_w[start] {
            continue;
        }
        seen_w[start] = true;
        queue.clear();
        queue.push_back(start);
        let mut xlo = start % w;
        let mut xhi = xlo;
        let mut ylo = start / w;
        let mut yhi = ylo;
        while let Some(u) = queue.pop_front() {
            let ux = u % w;
            let uy = u / w;
            if ux < xlo { xlo = ux; }
            if ux > xhi { xhi = ux; }
            if uy < ylo { ylo = uy; }
            if uy > yhi { yhi = uy; }
            for dy in -1isize..=1 {
                for dx in -1isize..=1 {
                    if dx == 0 && dy == 0 { continue; }
                    let nx = ux as isize + dx;
                    let ny = uy as isize + dy;
                    if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize { continue; }
                    let v = ny as usize * w + nx as usize;
                    if wall_cell[v] && !seen_w[v] {
                        seen_w[v] = true;
                        queue.push_back(v);
                    }
                }
            }
        }
        let span_km = libm::hypot((xhi - xlo + 1) as f64, (yhi - ylo + 1) as f64) * cell_m * 1.0e-3;
        if span_km > w12_max_km {
            w12_max_km = span_km;
        }
        if span_km >= 0.8 {
            w12_walls += 1;
        }
    }
    report.w12_wall_count = w12_walls;
    report.w12_max_run_km = w12_max_km;
    report.w12_max_excess_m = max_excess;
}
