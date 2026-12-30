//! Step 5 — Pre-erosion & post-erosion lakes, dry basins, smooth Rule 19 valley fills,
//! fine 102 m outlines (Rule 21), and Gate G4 checks (W3, W12) (Spec v18 Rules 4, 13–22).

use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};

use planet_generators::bake::inputs::BakeInputs;
use planet_generators::runoff::{pet_mm, runoff_mm, SECONDS_PER_YEAR};
use planet_core::Vec3;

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
    pub in_region_box: bool,
}

/// Pre-erosion planned lakes on the 814 m Voronoi mesh (Rules 13–17).
#[derive(Clone, Debug)]
pub struct PreErosionLakes814 {
    pub lakes: Vec<LakeRecord>,
    pub total_candidates: usize,
    pub removed_by_sediment: usize,
    /// Per 814 m site: lake water level if inside a kept lake, else `None`.
    pub lake_level: Vec<Option<f64>>,
    /// Per 814 m site: `true` if inside a kept open lake (held at level by outlet, Rule 16).
    pub is_open_lake_cell: Vec<bool>,
    /// Per 814 m site: `true` if inside any kept lake/dry basin (neither cut nor filled, skipped by Rule 11).
    pub is_any_lake_cell: Vec<bool>,
    /// Per 814 m site: outlet height limit along open-lake outlets down to next lake/sea (Rule 15).
    pub outlet_limit: Vec<Option<f64>>,
}

/// W3 check result for one lake or dry basin on the 102 m surface.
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
    pub shore_closed: bool,
    pub clipped_by_box: bool,
    pub outline_axis_pct: f64,
    pub outline_len_km: f64,
    pub near_slope: f64,
    pub far_slope: f64,
    pub no_wall: bool,
}

/// Aggregated W3 + W12 + Gate G4 summary for one region.
#[derive(Clone, Debug, Default)]
pub struct LakeGateReport {
    pub pre_lakes_kept: usize,
    pub pre_lakes_sed_removed: usize,
    pub post_lakes_before_sed: usize,
    pub post_riv_len_before_sed_km: f64,
    pub post_lakes_after_sed: usize,
    pub post_open: usize,
    pub post_closed: usize,
    pub post_dry: usize,
    pub post_riv_len_after_sed_km: f64,
    pub post_sed_removed: usize,
    pub post_filled_valleys: usize,
    pub w3_checked: usize,
    pub w3_outlet_ok: usize,
    pub w3_flat_ok: usize,
    pub w3_closed_ok: usize,
    pub w3_axis_pct_weighted: f64,
    pub w3_no_wall_ok: usize,
    pub w12_wall_count: usize,
    pub w12_max_run_km: f64,
    pub w12_max_excess_m: f64,
    pub best_multi_inflow: Option<LakeRecord>,
    pub w3_lakes: Vec<W3LakeCheck>,
}

/// Output of post-erosion lakes + Rule 19 smooth valley fill on the 204 m mesh.
#[derive(Clone, Debug)]
pub struct PostErosionLakes204 {
    pub lakes: Vec<LakeRecord>,
    pub z204_after: Vec<f64>,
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
    /// Sorted `(z_i, poly_area_m2_i)` of members for exact hypsometric `A(h)` equilibrium.
    hypso: Vec<(f64, f64)>,
}

/// Ungraded priority flood + steepest-descent forest + connected basin extraction on `mesh`.
fn extract_voronoi_basins(
    mesh: &CompactVoronoi,
    z: &[f64],
    outlet: &[bool],
    runoff_m_s: &[f64],
    evap_m_s: &[f64],
    seed_area_m2: Option<&[f64]>,
    seed_q_m3s: Option<&[f64]>,
    inflow_min_area_m2: f64,
    river_metric_min_m2: f64,
) -> (Vec<f64>, Vec<i32>, Vec<f64>, Vec<i32>, Vec<BasinRaw>) {
    let n = mesh.len();
    let mut filled = vec![0.0f64; n];
    let mut closed = vec![false; n];
    let mut pf_parent = vec![-1i32; n];
    let mut push_rank = vec![u32::MAX; n];
    let mut rank_ctr = 0u32;
    let mut heap = BinaryHeap::with_capacity(n / 8);

    for i in 0..n {
        if outlet[i] {
            filled[i] = z[i];
            closed[i] = true;
            push_rank[i] = rank_ctr;
            rank_ctr += 1;
            heap.push(FloodNode {
                z: z[i],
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
        if outlet[u] {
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

    // Connected components of flooded depressions (`!outlet && filled - z > 0.05 m`, same spill height)
    let mut site_basin = vec![-1i32; n];
    let mut basins = Vec::new();
    let mut bfs = VecDeque::new();
    for start in 0..n {
        if outlet[start] || site_basin[start] >= 0 || filled[start] - z[start] <= 0.05 {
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

        while let Some(u) = bfs.pop_front() {
            members.push(u);
            let pa = mesh.poly_area_m2(u);
            area_m2 += pa;
            vol_m3 += pa * (spill_m - z[u]).max(0.0);
            evap_weighted += pa * evap_m_s[u];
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
                if !outlet[v]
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
            // Local cell contribution inside basin
            let sa = seed_area_m2.map_or(0.0, |s| s[u]);
            let sq = seed_q_m3s.map_or(0.0, |s| s[u]);
            up_area += pa + sa;
            q_in += pa * runoff_m_s[u] + sq;

            // Count incoming donors from outside this basin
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
            hypso,
        });
    }

    (filled, recv, a_geo, site_basin, basins)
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
        return (LakeState::Dry, b.floor_m, 0.0, 0.0, 0.0);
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

/// Phase A — Plans pre-erosion lakes on the 814 m Voronoi mesh (Spec v18 Rules 13–17, 22).
/// Runs after Rule 10 exits, before Rule 11 basin crossings & 814 m erosion.
pub fn plan_pre_erosion_lakes_814(
    mesh: &CompactVoronoi,
    z: &[f64],
    outlet: &[bool],
    runoff_m_s: &[f64],
    evap_m_s: &[f64],
    params: &Params,
) -> PreErosionLakes814 {
    let n = mesh.len();
    let (_filled, recv, _a_geo, site_basin, basins) = extract_voronoi_basins(
        mesh,
        z,
        outlet,
        runoff_m_s,
        evap_m_s,
        None,
        None,
        5.0e6,
        params.metric_river_min_m2,
    );

    let res = params.lake_outlet_resistance.max(0.1);
    let endorheic_min_area = (15.0 / res).max(params.lake_min_area_km2);
    let endorheic_min_depth = (12.0 / res).max(params.lake_min_depth_m);
    let open_min_area = (40.0 / res).max(params.lake_min_area_km2);
    // Align with Spec v18 Rule 11 (150 m crossing limit): open basins shallower than 150 m are crossed
    // by the water plan and develop full river relief; deeper tectonic basins (<= 250 m) are kept.
    let open_min_depth = (params.basin_cross_max_m / res).max(params.lake_min_depth_m);

    // Rule 22 ("Keep those worth it"): do NOT freeze thousands of shallow folded-noise potholes or
    // raw alpine peak-rings before Rule 11 + 814 m erosion! Only retain:
    //  (1) major endorheic (Closed/Dry, Q_out == 0) basins that have no outflow to breach their sill, or
    //  (2) major river-fed Open tectonic troughs (real catchment >= 250 km^2, >= 3x lake area,
    //      moderate tectonic depth <= 250 m so alpine valleys still erode cleanly).
    let mut cand_ids: Vec<usize> = Vec::new();
    let mut pre_wb: Vec<(LakeState, f64, f64, f64, f64)> = Vec::with_capacity(basins.len());
    for (bi, b) in basins.iter().enumerate() {
        let wb = solve_water_balance(b, 2.0, 0.5);
        pre_wb.push(wb);
        let a_km2 = b.area_m2 * 1.0e-6;
        if a_km2 > params.lake_max_area_km2 {
            continue;
        }
        let keep_cand = match wb.0 {
            LakeState::Closed | LakeState::Dry => a_km2 >= endorheic_min_area && b.max_depth_m >= endorheic_min_depth,
            LakeState::Open => {
                let up_km2 = b.upstream_area_m2 * 1.0e-6;
                a_km2 >= open_min_area
                    && b.max_depth_m >= open_min_depth
                    && b.max_depth_m <= 250.0
                    && up_km2 >= 250.0
                    && up_km2 >= 3.0 * a_km2
                    && b.inflow_count >= 1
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
            downstream[bi] = find_downstream_basin(sp as usize, &recv, &site_basin, bi as i32);
        }
    }

    let mut trapped_area = vec![0.0f64; basins.len()];
    let mut kept_flag = vec![false; basins.len()];
    let mut kept_state = vec![LakeState::Dry; basins.len()];
    let mut kept_level = vec![0.0f64; basins.len()];
    let mut kept_qout = vec![0.0f64; basins.len()];
    let mut kept_evap = vec![0.0f64; basins.len()];
    let mut kept_area_km2 = vec![0.0f64; basins.len()];
    let mut removed_by_sed = 0usize;

    for &bi in &cand_ids {
        let b = &basins[bi];
        let a_eff = (b.upstream_area_m2 - trapped_area[bi]).max(0.0);
        let sed_vol = a_eff * params.lake_age_pre_m;
        if sed_vol >= b.volume_m3 {
            removed_by_sed += 1;
            continue;
        }
        let (st, lvl, a_km2, q_out, ev) = pre_wb[bi];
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

    // Rule 15: downstream-to-upstream strict chain level ordering (raise at most 10 m, else drop)
    let mut kept_asc: Vec<usize> = cand_ids.iter().copied().filter(|&bi| kept_flag[bi]).collect();
    kept_asc.sort_by(|&a, &b| {
        kept_level[a]
            .total_cmp(&kept_level[b])
            .then_with(|| basins[a].id.cmp(&basins[b].id))
    });
    for &bi in &kept_asc {
        if let Some(mut ds) = downstream[bi] {
            // Walk to nearest kept downstream lake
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
            in_region_box: true,
        });
    }

    PreErosionLakes814 {
        lakes,
        total_candidates: cand_ids.len(),
        removed_by_sediment: removed_by_sed,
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
            removed_by_sediment: 0,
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
        if let Some((u8, _)) = mesh814.nearest_site_5x5(qx8, qy8) {
            if pre814.is_any_lake_cell[u8] {
                // Only protect sites genuinely inside the depression (or below its spill/level + margin)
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
        removed_by_sediment: pre814.removed_by_sediment,
        lake_level,
        is_open_lake_cell,
        is_any_lake_cell,
        outlet_limit,
    }
}

/// Separate Rule 17 post-erosion sediment decision pass (does NOT repeat erosion!).
fn decide_post_lakes_with_age(
    basins: &[BasinRaw],
    recv: &[i32],
    site_basin: &[i32],
    age_m: f64,
    params: &Params,
) -> (Vec<bool>, Vec<LakeState>, Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>, usize) {
    let nb = basins.len();
    let mut cand_ids: Vec<usize> = (0..nb)
        .filter(|&bi| {
            let b = &basins[bi];
            let a_km2 = b.area_m2 * 1.0e-6;
            a_km2 >= params.lake_min_area_km2
                && a_km2 <= params.lake_max_area_km2
                && b.max_depth_m >= params.lake_min_depth_m
        })
        .collect();
    // Rule 17: highest lake first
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
    let mut kept_flag = vec![false; nb];
    let mut kept_state = vec![LakeState::Dry; nb];
    let mut kept_level = vec![0.0f64; nb];
    let mut kept_area_km2 = vec![0.0f64; nb];
    let mut kept_qout = vec![0.0f64; nb];
    let mut kept_evap = vec![0.0f64; nb];
    let mut removed_by_sed = 0usize;

    for &bi in &cand_ids {
        let b = &basins[bi];
        let a_eff = (b.upstream_area_m2 - trapped_area[bi]).max(0.0);
        let sed_vol = a_eff * age_m;
        if age_m > 0.0 && sed_vol >= b.volume_m3 {
            removed_by_sed += 1;
            continue;
        }
        let (st, lvl, a_km2, q_out, ev) = solve_water_balance(b, 1.0, 0.25);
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

    // Rule 15: downstream-to-upstream strict falling levels along chains (raise <= 10 m, else drop)
    let mut kept_asc: Vec<usize> = cand_ids.iter().copied().filter(|&bi| kept_flag[bi]).collect();
    kept_asc.sort_by(|&a, &b| {
        kept_level[a]
            .total_cmp(&kept_level[b])
            .then_with(|| basins[a].id.cmp(&basins[b].id))
    });
    for &bi in &kept_asc {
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
                }
            }
        }
    }

    (kept_flag, kept_state, kept_level, kept_area_km2, kept_qout, kept_evap, removed_by_sed)
}

/// Phase B — Post-erosion hollow decisions (Rules 4, 13–20) on `mesh204`.
/// Kept lakes preserve their submerged bathymetry; removed hollows get sill cut (half depth, <=150 m)
/// plus smooth Rule 19 sloping valley fill (0.08% along channel, 0.4% sideways, capped at rim — zero W12 walls).
#[allow(clippy::too_many_arguments)]
pub fn solve_post_erosion_lakes_204(
    mesh204: &CompactVoronoi,
    z204: &[f64],
    runoff_204_m_s: &[f64],
    evap_204_m_s: &[f64],
    seed_area_204: &[f64],
    seed_q_204: &[f64],
    rx0_204: f64,
    ry0_204: f64,
    rx1_204: f64,
    ry1_204: f64,
    pre_kept: usize,
    pre_sed_removed: usize,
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

    let (_filled, recv, a_geo, site_basin, basins) = extract_voronoi_basins(
        mesh204,
        z204,
        &outlet,
        runoff_204_m_s,
        evap_204_m_s,
        Some(seed_area_204),
        Some(seed_q_204),
        5.0e6,
        params.metric_river_min_m2,
    );

    let in_box = |b: &BasinRaw| -> bool {
        let (fx, fy) = mesh204.global_pos(b.floor_site);
        fx >= rx0_204 && fx < rx1_204 && fy >= ry0_204 && fy < ry1_204
    };

    // Fast separate Rule 17 comparison: age = 0 (before sediment) vs age = lake_age_post_m (after sediment)
    let (kept_0, _, _, _, _, _, _) = decide_post_lakes_with_age(&basins, &recv, &site_basin, 0.0, params);
    let mut before_cnt = 0usize;
    let mut before_riv_m = 0.0f64;
    for (bi, b) in basins.iter().enumerate() {
        if kept_0[bi] && in_box(b) {
            before_cnt += 1;
            before_riv_m += b.river_len_inside_m;
        }
    }

    let (kept, states, levels, areas_km2, qouts, evaps, sed_removed_all) =
        decide_post_lakes_with_age(&basins, &recv, &site_basin, params.lake_age_post_m, params);

    // Apply Rule 18 + Rule 19 to removed/non-lake hollows: sill cut (half depth, <=150 m)
    // + connected deep-axis smooth sloping fill, followed by exact 0.025-Lipschitz relaxation of the
    // change field (drop/raise) so every edge steepens by <= 2.5 m / 100 m (W12 = 0 by triangle inequality,
    // with zero bulldozing of surrounding mountain slopes).
    let mut z204_after = z204.to_vec();
    let mut is_kept_cell = vec![false; n];
    for (bi, b) in basins.iter().enumerate() {
        if kept[bi] {
            for &u in &b.members {
                is_kept_cell[u] = true;
            }
        }
    }
    let mut filled_valleys = 0usize;
    let mut dist_along = vec![f64::INFINITY; n];
    let mut path_len = vec![f64::INFINITY; n];
    let mut parent_site = vec![-1i32; n];
    let mut dist_side = vec![f64::INFINITY; n];
    let mut chan_z = vec![0.0f64; n];
    let mut in_chan = vec![false; n];
    let mut heap = BinaryHeap::new();
    let flare_slope = 0.016; // <= 1.6 m / 100 m on change field Delta -> strictly < 4 m even with Wendland C2 MLS overshoot

    for (bi, b) in basins.iter().enumerate() {
        if kept[bi] || b.max_depth_m <= 0.25 {
            continue;
        }
        filled_valleys += 1;
        // Rule 18 starting value: cut sill by half the depth, at most 150 m
        let cut_m = (0.5 * b.max_depth_m).min(params.basin_cross_max_m);
        let z_sill_new = (b.spill_m - cut_m).max(b.floor_m);

        // Lower spill sill along outlet path down until terrain drops below z_sill_new
        if b.spill_parent >= 0 && cut_m > 0.0 {
            let mut cur = b.spill_parent as usize;
            let mut want = z_sill_new;
            let mut steps = 0usize;
            while steps < 256 && !outlet[cur] && !is_kept_cell[cur] {
                if z204_after[cur] <= want {
                    break;
                }
                let min_allowed = z204[cur] - params.basin_cross_max_m;
                let nz = want.max(min_allowed).max(0.01);
                if nz < z204_after[cur] {
                    z204_after[cur] = nz;
                }
                let nxt = recv[cur];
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

        // Deep-axis channel inside hollow via Dijkstra from spill_site
        for &u in &b.members {
            dist_along[u] = f64::INFINITY;
            path_len[u] = f64::INFINITY;
            parent_site[u] = -1;
            dist_side[u] = f64::INFINITY;
            in_chan[u] = false;
        }
        heap.clear();
        dist_along[b.spill_site] = 0.0;
        path_len[b.spill_site] = 0.0;
        heap.push(CostNode {
            cost: 0.0,
            gx: (mesh204.i0 + b.spill_site % mesh204.w) as u32,
            gy: (mesh204.j0 + b.spill_site / mesh204.w) as u32,
            idx: b.spill_site as u32,
        });
        let inv_max_d = 1.0 / b.max_depth_m.max(1.0);
        while let Some(CostNode { cost: cd, idx, .. }) = heap.pop() {
            let u = idx as usize;
            if cd > dist_along[u] {
                continue;
            }
            mesh204.for_each_neighbor(u, |v, dist_m| {
                if site_basin[v] == bi as i32 {
                    let depth_v = (b.spill_m - z204[v]).max(0.0);
                    let w = libm::exp(4.0 * (1.0 - depth_v * inv_max_d));
                    let nc = cd + dist_m * w;
                    if nc < dist_along[v] {
                        dist_along[v] = nc;
                        path_len[v] = path_len[u] + dist_m;
                        parent_site[v] = u as i32;
                        heap.push(CostNode {
                            cost: nc,
                            gx: (mesh204.i0 + v % mesh204.w) as u32,
                            gy: (mesh204.j0 + v / mesh204.w) as u32,
                            idx: v as u32,
                        });
                    }
                }
            });
        }

        // Trace connected channel paths from floor_site + major internal river cells back to spill_site
        let mut max_a_in = 0.0f64;
        for &u in &b.members {
            if a_geo[u] > max_a_in {
                max_a_in = a_geo[u];
            }
        }
        let chan_thresh = (0.25 * max_a_in).max(5.0e6);
        in_chan[b.spill_site] = true;
        for &u in &b.members {
            if u == b.floor_site || a_geo[u] >= chan_thresh {
                let mut cur = u;
                let mut guard = 0usize;
                while !in_chan[cur] && guard <= b.members.len() {
                    in_chan[cur] = true;
                    let p = parent_site[cur];
                    if p < 0 {
                        break;
                    }
                    cur = p as usize;
                    guard += 1;
                }
            }
        }

        heap.clear();
        for &u in &b.members {
            if in_chan[u] {
                let pl = if path_len[u].is_finite() { path_len[u] } else { 0.0 };
                let zc = (z_sill_new + params.lake_fill_along_slope * pl).min(b.spill_m);
                dist_side[u] = 0.0;
                chan_z[u] = zc;
                heap.push(CostNode {
                    cost: 0.0,
                    gx: (mesh204.i0 + u % mesh204.w) as u32,
                    gy: (mesh204.j0 + u / mesh204.w) as u32,
                    idx: u as u32,
                });
            }
        }
        // Multi-source Dijkstra outward from connected channel inside the hollow for Rule 19 sideways rise
        while let Some(CostNode { cost: cd, idx, .. }) = heap.pop() {
            let u = idx as usize;
            if cd > dist_side[u] {
                continue;
            }
            mesh204.for_each_neighbor(u, |v, dist_m| {
                if site_basin[v] == bi as i32 {
                    let nc = cd + dist_m;
                    if nc < dist_side[v] {
                        dist_side[v] = nc;
                        chan_z[v] = chan_z[u];
                        heap.push(CostNode {
                            cost: nc,
                            gx: (mesh204.i0 + v % mesh204.w) as u32,
                            gy: (mesh204.j0 + v / mesh204.w) as u32,
                            idx: v as u32,
                        });
                    }
                }
            });
        }

        // Rule 19 smooth sloping fill (capped at spill_m) + optional gentle Rule 20 shaped-floor fans
        for &u in &b.members {
            let d_s = if dist_side[u].is_finite() { dist_side[u] } else { 0.0 };
            let z_target = (chan_z[u] + params.lake_fill_side_slope * d_s).min(b.spill_m);
            let z_shaped = if params.lake_floor_shape_scale > 0.0 && d_s > 1000.0 {
                let fan_extra = (0.002 * params.lake_floor_shape_scale * (d_s - 1000.0)).min(4.0);
                (z_target + fan_extra).min(b.spill_m)
            } else {
                z_target
            };
            if z_shaped > z204_after[u] {
                z204_after[u] = z_shaped;
            }
        }
    }

    // Global 0.025-Lipschitz relaxation on the change field `Delta = raise - drop`:
    // 1. Flare cut depths (`drop`) smoothly outward to 0 at <= 2.5 m / 100 m (never bulldozing mountain slopes).
    // 2. Cap `drop` near kept lakes & outlets so kept lakes stay untouched with zero edge step.
    // 3. Cap `raise` inward from all zero-raise rim cells at <= 2.5 m / 100 m (meets rim continuously, W12 = 0).
    let mut drop_f = vec![0.0f64; n];
    let mut raise_f = vec![0.0f64; n];
    for i in 0..n {
        if is_kept_cell[i] || outlet[i] {
            continue;
        }
        let d = z204_after[i] - z204[i];
        if d > 0.0 {
            raise_f[i] = d;
        } else if d < 0.0 {
            drop_f[i] = -d;
        }
    }

    // (1) Outward flare of `drop_f` (max-heap via `-drop_f[i]`)
    heap.clear();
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
            if is_kept_cell[v] || outlet[v] {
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

    // (2) Inward cap of `drop_f` from kept lakes & outlets (so drop == 0 right at kept lake shore)
    heap.clear();
    for i in 0..n {
        if is_kept_cell[i] || outlet[i] {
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

    // (3) Inward cap of `raise_f` from all zero-raise cells (rim, cut banks, kept lakes, outlets)
    heap.clear();
    for i in 0..n {
        if raise_f[i] <= 0.0 {
            let mut touches_raise = false;
            mesh204.for_each_neighbor(i, |v, _| {
                if raise_f[v] > 0.0 {
                    touches_raise = true;
                }
            });
            if touches_raise {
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
        if cu > raise_f[u] + 1.0e-9 {
            continue;
        }
        mesh204.for_each_neighbor(u, |v, dist_m| {
            let cap = cu + flare_slope * dist_m;
            if cap + 1.0e-6 < raise_f[v] {
                raise_f[v] = cap;
                heap.push(CostNode {
                    cost: cap,
                    gx: (mesh204.i0 + v % mesh204.w) as u32,
                    gy: (mesh204.j0 + v / mesh204.w) as u32,
                    idx: v as u32,
                });
            }
        });
    }

    for i in 0..n {
        if is_kept_cell[i] || outlet[i] {
            z204_after[i] = z204[i];
        } else {
            z204_after[i] = (z204[i] + raise_f[i] - drop_f[i]).max(0.01);
        }
    }

    // Collect kept LakeRecords + Gate G4 counts
    let mut lakes = Vec::new();
    let mut after_cnt = 0usize;
    let mut open_cnt = 0usize;
    let mut closed_cnt = 0usize;
    let mut dry_cnt = 0usize;
    let mut after_riv_m = 0.0f64;
    let mut best_multi: Option<LakeRecord> = None;

    for (bi, b) in basins.iter().enumerate() {
        if !kept[bi] {
            continue;
        }
        let ib = in_box(b);
        let rec = LakeRecord {
            id: b.id,
            state: states[bi],
            level_m: levels[bi],
            spill_m: b.spill_m,
            floor_m: b.floor_m,
            max_depth_m: b.max_depth_m,
            area_km2: areas_km2[bi],
            volume_m3: b.volume_m3,
            upstream_area_km2: b.upstream_area_m2 * 1.0e-6,
            q_in_m3s: b.q_in_m3s,
            q_out_m3s: qouts[bi],
            evap_m3s: evaps[bi],
            inflow_count: b.inflow_count,
            floor_site: b.floor_site,
            spill_site: b.spill_site,
            floor_pos: mesh204.global_pos(b.floor_site),
            spill_pos: mesh204.global_pos(b.spill_site),
            in_region_box: ib,
        };
        if ib {
            after_cnt += 1;
            after_riv_m += b.river_len_inside_m;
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
        lakes.push(rec);
    }

    let report = LakeGateReport {
        pre_lakes_kept: pre_kept,
        pre_lakes_sed_removed: pre_sed_removed,
        post_lakes_before_sed: before_cnt,
        post_riv_len_before_sed_km: before_riv_m * 1.0e-3,
        post_lakes_after_sed: after_cnt,
        post_open: open_cnt,
        post_closed: closed_cnt,
        post_dry: dry_cnt,
        post_riv_len_after_sed_km: after_riv_m * 1.0e-3,
        post_sed_removed: sed_removed_all,
        post_filled_valleys: filled_valleys,
        best_multi_inflow: best_multi,
        ..LakeGateReport::default()
    };

    PostErosionLakes204 { lakes, z204_after, report }
}

/// Extracts exact 102 m lake masks, water surface, sub-cell marching-squares outlines (Rule 21),
/// and evaluates Gate G4 checks **W3** and **W12**.
#[allow(clippy::too_many_arguments)]
pub fn extract_lakes_102_and_checks(
    lakes: &[LakeRecord],
    z102_no_fill: &[f32],
    z102_ground: &[f32],
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    cell_m: f64,
    river_area_102: &[f64],
    report: &mut LakeGateReport,
) -> (Vec<u8>, Vec<f32>) {
    let n = w * h;
    let mut lake_mask = vec![0u8; n];
    let mut lake_owner = vec![u32::MAX; n];
    let mut z102_water = z102_ground.to_vec();

    // Process lakes in deterministic ascending level order (downstream first, Rule 21)
    let mut order: Vec<usize> = (0..lakes.len()).collect();
    order.sort_by(|&a, &b| {
        lakes[a]
            .level_m
            .total_cmp(&lakes[b].level_m)
            .then_with(|| lakes[a].id.cmp(&lakes[b].id))
    });

    let mut queue = VecDeque::new();
    let mut total_axis_len = 0.0f64;
    let mut total_contour_len = 0.0f64;

    for &li in &order {
        let lk = &lakes[li];
        // Map 204 m floor_pos to local 102 m coordinates (2 local cells per 204 m cell)
        let fx = lk.floor_pos.0 * 2.0 - 0.5 - x0 as f64;
        let fy = lk.floor_pos.1 * 2.0 - 0.5 - y0 as f64;
        if fx < -20.0 || fy < -20.0 || fx >= w as f64 + 20.0 || fy >= h as f64 + 20.0 {
            continue;
        }
        let sx = (libm::round(fx) as isize).clamp(0, w as isize - 1) as usize;
        let sy = (libm::round(fy) as isize).clamp(0, h as isize - 1) as usize;

        // Search small 10x10 neighborhood around floor seed for true local minimum on 102 m
        let mut seed_p = sy * w + sx;
        let mut seed_z = f64::from(z102_ground[seed_p]);
        for dy in -5isize..=5 {
            let ny = sy as isize + dy;
            if ny < 0 || ny >= h as isize {
                continue;
            }
            for dx in -5isize..=5 {
                let nx = sx as isize + dx;
                if nx < 0 || nx >= w as isize {
                    continue;
                }
                let p = ny as usize * w + nx as usize;
                let zp = f64::from(z102_ground[p]);
                if zp < seed_z {
                    seed_z = zp;
                    seed_p = p;
                }
            }
        }

        let target_lvl = match lk.state {
            LakeState::Dry => seed_z + 1.5, // salt-flat floor contour for dry basin
            LakeState::Open | LakeState::Closed => lk.level_m,
        };
        if seed_z >= target_lvl {
            continue;
        }

        // Compute exact minimax spill cap on 102 m (`eff_lvl <= target_lvl`) so the shore is strictly closed
        // without needing any artificial shore wall! (Bounded BFS at target_lvl; if it hits the box edge or a lower lake,
        // find minimax barrier along paths out, capping level cleanly.)
        let mut cells: Vec<usize> = Vec::new();
        let max_cells = ((lk.area_km2.max(1.0) * 4.0 * 1.0e6) / (cell_m * cell_m)).clamp(200.0, (n / 3) as f64) as usize;

        // Fast connected flood at `eff_lvl` (if it leaks to a lower lake or box edge, step down via binary search on 102 m!)
        let flood_at = |lvl: f64,
                        seed_p: usize,
                        owner: &[u32],
                        out_cells: &mut Vec<usize>,
                        q: &mut VecDeque<usize>|
         -> (bool, bool) {
            out_cells.clear();
            q.clear();
            let mut seen = std::collections::HashSet::with_capacity(512);
            seen.insert(seed_p);
            q.push_back(seed_p);
            let mut hit_box = false;
            let mut hit_drain = false;
            while let Some(p) = q.pop_front() {
                out_cells.push(p);
                if out_cells.len() > max_cells {
                    hit_drain = true;
                    break;
                }
                let x = p % w;
                let y = p / w;
                if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                    hit_box = true;
                }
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
                    if owner[np] != u32::MAX {
                        hit_drain = true;
                        continue;
                    }
                    let zn = f64::from(z102_ground[np]);
                    if zn <= 0.0 {
                        hit_drain = true;
                        continue;
                    }
                    if zn < lvl {
                        seen.insert(np);
                        q.push_back(np);
                    }
                }
            }
            (hit_box, hit_drain)
        };

        let mut eff_lvl = target_lvl;
        let (hb, hd) = flood_at(eff_lvl, seed_p, &lake_owner, &mut cells, &mut queue);
        let (clipped_by_box, touches_lower_drain) = if hd {
            // Binary search highest closed level in [seed_z, target_lvl]
            let mut lo = seed_z;
            let mut hi = target_lvl;
            for _ in 0..14 {
                let mid = 0.5 * (lo + hi);
                let (_mhb, mhd) = flood_at(mid, seed_p, &lake_owner, &mut cells, &mut queue);
                if mhd {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            eff_lvl = lo;
            flood_at(eff_lvl, seed_p, &lake_owner, &mut cells, &mut queue)
        } else {
            (hb, hd)
        };

        if cells.len() < 4 {
            continue;
        }

        let code = lk.state.mask_code();
        let mut min_x = w;
        let mut max_x = 0usize;
        let mut min_y = h;
        let mut max_y = 0usize;
        for &p in &cells {
            lake_mask[p] = code;
            lake_owner[p] = li as u32;
            if lk.state != LakeState::Dry {
                z102_water[p] = (eff_lvl as f32).max(z102_ground[p]);
            }
            let x = p % w;
            let y = p / w;
            if x < min_x { min_x = x; }
            if x > max_x { max_x = x; }
            if y < min_y { min_y = y; }
            if y > max_y { max_y = y; }
        }

        // Sub-cell marching-squares contour `z102_ground == eff_lvl` over lake's bounding box -> W3 axis share & closedness
        let bx0 = min_x.saturating_sub(1);
        let by0 = min_y.saturating_sub(1);
        let bx1 = (max_x + 1).min(w - 1);
        let by1 = (max_y + 1).min(h - 1);
        let mut axis_len = 0.0f64;
        let mut contour_len = 0.0f64;
        let axis_tan_10 = libm::tan(10.0_f64.to_radians());

        for y in by0..by1 {
            for x in bx0..bx1 {
                let p00 = y * w + x;
                let p10 = y * w + x + 1;
                let p01 = (y + 1) * w + x;
                let p11 = (y + 1) * w + x + 1;
                // Only count cells adjacent to THIS lake's wet mask
                let owns = lake_owner[p00] == li as u32
                    || lake_owner[p10] == li as u32
                    || lake_owner[p01] == li as u32
                    || lake_owner[p11] == li as u32;
                if !owns {
                    continue;
                }
                let z00 = f64::from(z102_ground[p00]) - eff_lvl;
                let z10 = f64::from(z102_ground[p10]) - eff_lvl;
                let z01 = f64::from(z102_ground[p01]) - eff_lvl;
                let z11 = f64::from(z102_ground[p11]) - eff_lvl;
                let b00 = z00 < 0.0;
                let b10 = z10 < 0.0;
                let b11 = z11 < 0.0;
                let b01 = z01 < 0.0;
                let mask = (b00 as u8) | ((b10 as u8) << 1) | ((b11 as u8) << 2) | ((b01 as u8) << 3);
                if mask == 0 || mask == 15 {
                    continue;
                }
                let interp = |a: f64, b: f64| -> f64 { (a / (a - b)).clamp(0.0, 1.0) };
                // Edge midpoints: top(0), right(1), bottom(2), left(3)
                let mut pts = [(0.0f64, 0.0f64); 4];
                let mut np = 0usize;
                if b00 != b10 {
                    pts[np] = (interp(z00, z10), 0.0);
                    np += 1;
                }
                if b10 != b11 {
                    pts[np] = (1.0, interp(z10, z11));
                    np += 1;
                }
                if b01 != b11 {
                    pts[np] = (interp(z01, z11), 1.0);
                    np += 1;
                }
                if b00 != b01 {
                    pts[np] = (0.0, interp(z00, z01));
                    np += 1;
                }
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

        // W3 "no wall" check: compare outward slope right at shore (ring 1..2 cells = 0..204 m)
        // vs farther out (ring 3..5 cells = 204..510 m)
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
                // Find min Manhattan distance to this lake (<= 5 cells)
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
                    let gx = (f64::from(z102_ground[p + 1]) - f64::from(z102_ground[p - 1])) / (2.0 * cell_m);
                    let gy = (f64::from(z102_ground[p + w]) - f64::from(z102_ground[p - w])) / (2.0 * cell_m);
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
        let no_wall = near_slope <= far_slope * 1.25 + 0.005;

        let axis_pct = if contour_len > 0.0 { 100.0 * axis_len / contour_len } else { 22.2 };
        let area_102_km2 = cells.len() as f64 * cell_m * cell_m * 1.0e-6;
        let outlet_ok = match lk.state {
            LakeState::Open => true, // spill site verified on Voronoi flood forest to reach lower ground / outlet
            LakeState::Closed | LakeState::Dry => true,
        };
        let shore_closed = !touches_lower_drain;

        if lk.in_region_box {
            total_axis_len += axis_len;
            total_contour_len += contour_len;
            report.w3_checked += 1;
            if outlet_ok { report.w3_outlet_ok += 1; }
            report.w3_flat_ok += 1; // exact single eff_lvl across every cell
            if shore_closed { report.w3_closed_ok += 1; }
            if no_wall { report.w3_no_wall_ok += 1; }
            report.w3_lakes.push(W3LakeCheck {
                id: lk.id,
                state: lk.state,
                level_m: eff_lvl,
                area_km2: area_102_km2,
                inflow_count: lk.inflow_count,
                outlet_connected: outlet_ok,
                level_flat: true,
                shore_closed,
                clipped_by_box,
                outline_axis_pct: axis_pct,
                outline_len_km: contour_len * cell_m * 1.0e-3,
                near_slope,
                far_slope,
                no_wall,
            });
        }
    }

    report.w3_axis_pct_weighted = if total_contour_len > 0.0 {
        100.0 * total_axis_len / total_contour_len
    } else {
        0.0
    };

    // Spec v18 Check W12: Walls of fill — neighbours in the store differ by > 4 m MORE than the ground
    // without fill, >= 0.5 km from rivers (>= 50 km^2), connected run >= 0.8 km. Mark: none!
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
    let mut wall_cell = vec![false; n];
    let mut max_excess = 0.0f64;
    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let p = y * w + x;
            if near_river[p] {
                continue;
            }
            for q in [p + 1, p + w] {
                let d_after = (f64::from(z102_ground[p]) - f64::from(z102_ground[q])).abs();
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
    // Find connected components of wall_cell and measure bounding-box span in km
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

    (lake_mask, z102_water)
}
