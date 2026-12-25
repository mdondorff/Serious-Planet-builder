//! Bridge from Voronoi hydrology directly to the canonical `planet_generators::bake::river_graph::Graph`
//! (GEN-189 / G0 contract) + valley-floor alignment metrics and sub-cell smooth-min bed overlay.
//!
//! Promotion target: `crates/generators/src/bake/voronoi_graph.rs`

use std::collections::BTreeMap;

use planet_generators::bake::channel_graph::BED_STEP_M;
use planet_generators::bake::river_graph::{
    node_id, reach_id, validate, Attrs, Checks, Domain, Graph, Level, Node, NodeKind, Reach,
    Violation,
};

use crate::voronoi::{smoothstep, VoronoiGrid, EPS_M};

pub const SECONDS_PER_YEAR: f64 = 31_557_600.0;

pub struct VoronoiHydro {
    pub z: Vec<f64>,
    pub steepest: Vec<u32>,
    /// Geometric contributing area (m2) along the steepest-descent tree.
    pub a_geo: Vec<f64>,
    /// Runoff-weighted contributing area (m2) along the steepest-descent tree.
    pub a_run: Vec<f64>,
    /// Routed discharge Q_w (m3/s) along the steepest-descent tree.
    pub q_w: Vec<f64>,
    /// Multi-flow-direction contributing area (m2) for smooth routing/display.
    pub area_mfd: Vec<f64>,
    pub basin_outlet: Vec<u32>,
    pub strahler: Vec<u8>,
}

/// Extracts single-flow river topology + MFD area + real discharge Q_w (m3/s) on a Voronoi mesh.
/// `runoff_m_per_s` is per-site runoff rate in m/s (`runoff_mm * 1e-3 / SECONDS_PER_YEAR`).
pub fn extract_voronoi_hydro(
    vg: &VoronoiGrid,
    z: &[f64],
    rw: &[f64],
    runoff_m_per_s: &[f64],
    outlet: &[bool],
    inflow_a_geo: Option<&[f64]>,
    inflow_q_w: Option<&[f64]>,
    chan_area_m2: f64,
) -> VoronoiHydro {
    let n = z.len();
    let filled = vg.priority_flood(z, outlet, EPS_M);
    let mut asc: Vec<u32> = (0..n as u32).collect();
    asc.sort_unstable_by(|&a, &b| {
        filled[a as usize]
            .total_cmp(&filled[b as usize])
            .then(a.cmp(&b))
    });

    let mut steepest = vec![u32::MAX; n];
    let mut edge_w = vec![0.0f32; vg.nbr.len()];
    for p in 0..n {
        if outlet[p] {
            continue;
        }
        let fp = filled[p];
        let (mut best_s, mut best_q, mut sum_w) = (0.0, u32::MAX, 0.0);
        for ei in vg.head[p]..vg.head[p + 1] {
            let q = vg.nbr[ei] as usize;
            let drop = fp - filled[q];
            if drop > 0.0 {
                let s = drop / f64::from(vg.dist_m[ei]);
                let wq = f64::from(vg.edge_len_m[ei]) * libm::pow(s, 1.25);
                edge_w[ei] = wq as f32;
                sum_w += wq;
                if s > best_s {
                    best_s = s;
                    best_q = q as u32;
                }
            }
        }
        steepest[p] = best_q;
        if sum_w > 0.0 {
            let inv = (1.0 / sum_w) as f32;
            for ei in vg.head[p]..vg.head[p + 1] {
                edge_w[ei] *= inv;
            }
        }
    }

    let mut a_geo = vec![0.0; n];
    let mut a_run = vec![0.0; n];
    let mut q_w = vec![0.0; n];
    let mut area_mfd = vec![0.0; n];
    for p in 0..n {
        if outlet[p] {
            continue;
        }
        let base_g = vg.area_m2[p];
        let base_r = vg.area_m2[p] * rw[p];
        let base_q = vg.area_m2[p] * runoff_m_per_s[p].max(1e-11);
        a_geo[p] = inflow_a_geo.map_or(base_g, |inf| base_g + inf[p]);
        a_run[p] = inflow_a_geo.map_or(base_r, |inf| base_r + inf[p] * rw[p]);
        q_w[p] = inflow_q_w.map_or(base_q, |inf| base_q + inf[p]);
        area_mfd[p] = a_run[p];
    }

    for &p_u32 in asc.iter().rev() {
        let p = p_u32 as usize;
        if outlet[p] {
            continue;
        }
        if steepest[p] != u32::MAX {
            let r = steepest[p] as usize;
            a_geo[r] += a_geo[p];
            a_run[r] += a_run[p];
            q_w[r] += q_w[p];
        }
        let ap = area_mfd[p];
        for ei in vg.head[p]..vg.head[p + 1] {
            let wq = f64::from(edge_w[ei]);
            if wq > 0.0 {
                area_mfd[vg.nbr[ei] as usize] += ap * wq;
            }
        }
    }

    let mut basin_outlet = vec![u32::MAX; n];
    for &p_u32 in &asc {
        let p = p_u32 as usize;
        if outlet[p] {
            basin_outlet[p] = p as u32;
        } else if steepest[p] != u32::MAX {
            basin_outlet[p] = basin_outlet[steepest[p] as usize];
        }
    }

    let mut strahler = vec![0u8; n];
    let mut max_in = vec![0u8; n];
    let mut cnt_max = vec![0u8; n];
    for &p_u32 in asc.iter().rev() {
        let p = p_u32 as usize;
        if outlet[p] || a_geo[p] < chan_area_m2 {
            continue;
        }
        let ord = if max_in[p] == 0 {
            1
        } else if cnt_max[p] >= 2 {
            max_in[p].saturating_add(1)
        } else {
            max_in[p]
        };
        strahler[p] = ord;
        let rec = steepest[p];
        if rec != u32::MAX {
            let r = rec as usize;
            if ord > max_in[r] {
                max_in[r] = ord;
                cnt_max[r] = 1;
            } else if ord == max_in[r] {
                cnt_max[r] = cnt_max[r].saturating_add(1);
            }
        }
    }

    VoronoiHydro {
        z: z.to_vec(),
        steepest,
        a_geo,
        a_run,
        q_w,
        area_mfd,
        basin_outlet,
        strahler,
    }
}

/// Converts a Voronoi river network into a **100% contract-compliant canonical `river_graph::Graph`**
/// (GEN-189) and validates it against `river_graph::validate` + `Graph::parse(&g.canonical())`.
///
/// Every reach uses exact global cell ids on `cells_per_edge`, monotone `0.5 m` bed codes,
/// exact confluence conservation of `(a_geo, a_run, q, q_w)`, and Voronoi-Delaunay adjacency.
pub fn build_and_validate_canonical_graph(
    body: u64,
    level: Level,
    cells_per_edge: u64,
    vg: &VoronoiGrid,
    hydro: &VoronoiHydro,
    outlet: &[bool],
    min_strahler: u8,
) -> Result<(Graph, usize), Vec<Violation>> {
    let n = vg.w * vg.h;

    // 1. Select channelized active sites (strahler >= min_strahler) and verify downstream closure to an outlet.
    let mut active = vec![false; n];
    for p in 0..n {
        if !outlet[p] && hydro.strahler[p] >= min_strahler && hydro.steepest[p] != u32::MAX {
            active[p] = true;
        }
    }
    // Ensure every active site's downstream chain stays active until an outlet (handles edge thresholds cleanly)
    let mut in_deg = vec![0usize; n];
    for p in 0..n {
        if active[p] {
            let mut cur = p;
            while !outlet[cur] {
                let nxt = hydro.steepest[cur];
                if nxt == u32::MAX {
                    break;
                }
                let q = nxt as usize;
                if !outlet[q] && !active[q] {
                    active[q] = true;
                }
                cur = q;
            }
        }
    }
    for p in 0..n {
        if active[p] {
            let r = hydro.steepest[p] as usize;
            in_deg[r] += 1;
        }
    }

    // 2. Compute globally monotone bed codes (0.5 m steps) along every downstream edge:
    //    bed[r] <= bed[p] for every active p -> r, by sweeping topological order (highest to lowest).
    let mut bed_code = vec![0i32; n];
    for p in 0..n {
        bed_code[p] = libm::floor(hydro.z[p] / BED_STEP_M) as i32;
    }
    // Topological order over active sites
    let mut topo_in = in_deg.clone();
    let mut queue: Vec<usize> = (0..n).filter(|&p| active[p] && topo_in[p] == 0).collect();
    let mut head_q = 0usize;
    while head_q < queue.len() {
        let p = queue[head_q];
        head_q += 1;
        let r = hydro.steepest[p] as usize;
        // Never allow bed to rise downstream (GEN-170)
        if bed_code[r] > bed_code[p] {
            bed_code[r] = bed_code[p];
        }
        if active[r] {
            topo_in[r] -= 1;
            if topo_in[r] == 0 {
                queue.push(r);
            }
        }
    }

    // 3. Classify graph nodes: Source (active, in_deg==0), Confluence (active, in_deg>=2), OutletSea (outlet, in_deg>=1)
    let mut node_of_site: BTreeMap<usize, u64> = BTreeMap::new();
    let mut nodes: Vec<Node> = Vec::new();
    for p in 0..n {
        let kind = if outlet[p] && in_deg[p] > 0 {
            Some(NodeKind::OutletSea)
        } else if active[p] && in_deg[p] == 0 {
            Some(NodeKind::Source)
        } else if active[p] && in_deg[p] >= 2 {
            Some(NodeKind::Confluence)
        } else {
            None
        };
        if let Some(k) = kind {
            let anchor = vg.global_cell_id(p, cells_per_edge);
            let id = node_id(body, k, level, anchor);
            node_of_site.insert(p, id);
            nodes.push(Node {
                id,
                kind: k,
                level,
                anchor,
                parent: None,
                owner: Domain::Landmass,
                marker: None,
            });
        }
    }

    // 4. Trace every reach from each Source / Confluence downstream until next Confluence / OutletSea
    let mut reaches: Vec<Reach> = Vec::new();
    for (&start_p, &up_id) in &node_of_site {
        if outlet[start_p] {
            continue;
        }
        let mut chain_sites = vec![start_p];
        let mut cur = start_p;
        loop {
            let nxt = hydro.steepest[cur] as usize;
            chain_sites.push(nxt);
            if node_of_site.contains_key(&nxt) {
                break;
            }
            cur = nxt;
        }
        let end_p = *chain_sites.last().unwrap();
        let down_id = node_of_site[&end_p];
        let rid = reach_id(body, level, up_id, down_id);

        let mut vertices = Vec::with_capacity(chain_sites.len());
        let mut a_geo = Vec::with_capacity(chain_sites.len());
        let mut a_ext = Vec::with_capacity(chain_sites.len());
        let mut a_run = Vec::with_capacity(chain_sites.len());
        let mut a_run_no_ext = Vec::with_capacity(chain_sites.len());
        let mut q = Vec::with_capacity(chain_sites.len());
        let mut q_w = Vec::with_capacity(chain_sites.len());
        let mut strahler = Vec::with_capacity(chain_sites.len());
        let mut bed = Vec::with_capacity(chain_sites.len());

        for &s in &chain_sites {
            vertices.push(vg.global_cell_id(s, cells_per_edge));
            a_geo.push(hydro.a_geo[s]);
            a_ext.push(0.0);
            a_run.push(hydro.a_run[s]);
            a_run_no_ext.push(hydro.a_run[s]);
            q.push(hydro.q_w[s]);
            q_w.push(hydro.q_w[s]);
            strahler.push(hydro.strahler[s].max(1));
            bed.push(bed_code[s]);
        }
        // Guarantee non-decreasing monotone values at the outlet vertex if outlet[end_p] had 0 local area
        if outlet[end_p] && chain_sites.len() >= 2 {
            let last = chain_sites.len() - 1;
            // For sea outlets, shared value is sum of all incoming trunks (hydro already accumulated into end_p!)
            a_geo[last] = a_geo[last].max(a_geo[last - 1]);
            a_run[last] = a_run[last].max(a_run[last - 1]);
            a_run_no_ext[last] = a_run_no_ext[last].max(a_run_no_ext[last - 1]);
            q[last] = q[last].max(q[last - 1]);
            q_w[last] = q_w[last].max(q_w[last - 1]);
        }

        reaches.push(Reach {
            id: rid,
            level,
            up: up_id,
            down: down_id,
            vertices,
            parent: None,
            owner: Domain::Landmass,
            attrs: Attrs {
                a_geo,
                a_ext,
                a_run,
                a_run_no_ext,
                q,
                q_w,
                strahler,
                bed,
            },
            exceptions: Vec::new(),
        });
    }

    let mut graph = Graph {
        body,
        nodes,
        reaches,
        basins: Vec::new(),
    };
    graph.sort();

    // 5. Validate with the REAL production `river_graph::validate` using Voronoi-Delaunay adjacency!
    // Build a fast lookup of global_cell_id -> local site index for exact Voronoi adjacency check.
    let face_stride = cells_per_edge * cells_per_edge;
    let voro_adj = |_lvl: Level, a: u64, b: u64| -> bool {
        let fa = a / face_stride;
        let fb = b / face_stride;
        if fa != fb || fa != u64::from(vg.face) {
            return false;
        }
        let ra = a % face_stride;
        let rb = b % face_stride;
        let (ax, ay) = ((ra % cells_per_edge) as i64 - vg.origin_x, (ra / cells_per_edge) as i64 - vg.origin_y);
        let (bx, by) = ((rb % cells_per_edge) as i64 - vg.origin_x, (rb / cells_per_edge) as i64 - vg.origin_y);
        if ax < 0 || ay < 0 || ax >= vg.w as i64 || ay >= vg.h as i64 {
            return false;
        }
        if bx < 0 || by < 0 || bx >= vg.w as i64 || by >= vg.h as i64 {
            return false;
        }
        let pa = ay as usize * vg.w + ax as usize;
        let pb = (by as usize * vg.w + bx as usize) as u32;
        vg.nbr[vg.head[pa]..vg.head[pa + 1]].contains(&pb)
    };
    let checks = Checks {
        adjacent: &voro_adj,
        tile_of: None,
        open: false,
    };
    let violations = validate(&graph, &checks);
    if !violations.is_empty() {
        return Err(violations);
    }

    // 6. Verify bit-exact canonical serialise -> parse round-trip!
    let text = graph.canonical();
    let parsed = Graph::parse(&text).expect("canonical parse round-trip");
    assert_eq!(graph, parsed, "canonical round-trip must be bit-identical");

    Ok((graph, text.len()))
}

/// Measures alignment between continuous Voronoi vector river polylines (at 204 m)
/// and the final 102 m terrain surface (`B + L_quantised` or runtime `e3p` B-spline).
pub struct AlignmentReport {
    pub samples: usize,
    pub mean_abs_dz_m: f64,
    pub p95_abs_dz_m: f64,
    pub mean_lateral_offset_m: f64,
    pub p95_lateral_offset_m: f64,
}

pub fn measure_vector_terrain_alignment(
    vg_v: &VoronoiGrid,
    hydro_v: &VoronoiHydro,
    outlet_v: &[bool],
    z_loc: &[f64],
    lw: usize,
    lh: usize,
    dx_loc: f64,
    v_to_loc: f64, // e.g. 2.0 when 204m Voronoi -> 102m local grid
    min_strahler: u8,
) -> AlignmentReport {
    let mut dzs = Vec::new();
    let mut lats = Vec::new();
    for p in 0..vg_v.w * vg_v.h {
        if outlet_v[p] || hydro_v.strahler[p] < min_strahler {
            continue;
        }
        let lx = vg_v.px[p] * v_to_loc;
        let ly = vg_v.py[p] * v_to_loc;
        let ci = lx.floor() as i64;
        let cj = ly.floor() as i64;
        if ci < 4 || cj < 4 || ci + 4 >= lw as i64 || cj + 4 >= lh as i64 {
            continue;
        }
        let z_at_vec = z_loc[cj as usize * lw + ci as usize];
        dzs.push((z_at_vec - hydro_v.z[p]).abs());

        // Search 7x7 local window (~±300 m) for lowest true valley floor pixel
        let mut best_z = f64::INFINITY;
        let mut best_d = 0.0;
        for dj in -3..=3 {
            for di in -3..=3 {
                let x = (ci + di) as usize;
                let y = (cj + dj) as usize;
                let zv = z_loc[y * lw + x];
                if zv < best_z {
                    best_z = zv;
                    best_d = libm::hypot((x as f64 + 0.5) - lx, (y as f64 + 0.5) - ly) * dx_loc;
                }
            }
        }
        lats.push(best_d);
    }
    if dzs.is_empty() {
        return AlignmentReport {
            samples: 0,
            mean_abs_dz_m: 0.0,
            p95_abs_dz_m: 0.0,
            mean_lateral_offset_m: 0.0,
            p95_lateral_offset_m: 0.0,
        };
    }
    dzs.sort_by(|a, b| a.total_cmp(b));
    lats.sort_by(|a, b| a.total_cmp(b));
    let n = dzs.len();
    let p95 = (n * 95 / 100).min(n - 1);
    AlignmentReport {
        samples: n,
        mean_abs_dz_m: dzs.iter().sum::<f64>() / n as f64,
        p95_abs_dz_m: dzs[p95],
        mean_lateral_offset_m: lats.iter().sum::<f64>() / n as f64,
        p95_lateral_offset_m: lats[p95],
    }
}

/// Runtime K8/K11 sub-cell smooth-min river bed overlay from the continuous 204 m Voronoi vector graph
/// onto the 102 m surface (zero raster trench burn inside K7; aligns with ADR 0132 + GEN-234!).
pub fn apply_subcell_river_bed(
    vg_v: &VoronoiGrid,
    hydro_v: &VoronoiHydro,
    outlet_v: &[bool],
    z_loc: &[f64],
    lw: usize,
    lh: usize,
    dx_loc: f64,
    v_to_loc: f64,
    min_strahler: u8,
) -> Vec<f64> {
    let mut out = z_loc.to_vec();
    for p in 0..vg_v.w * vg_v.h {
        if outlet_v[p] || hydro_v.strahler[p] < min_strahler {
            continue;
        }
        let r = hydro_v.steepest[p];
        if r == u32::MAX {
            continue;
        }
        let r = r as usize;
        let qw = hydro_v.q_w[p].max(1.0);
        // Hydraulic geometry width law W = 7.2 * sqrt(Q_w) (ADR 0114 / channel_graph.rs!)
        let half_w_m = (0.5 * 7.2 * libm::sqrt(qw)).clamp(30.0, 480.0);
        let depth_m = (0.65 * libm::pow(qw, 0.28)).clamp(1.5, 18.0);
        let half_w_px = half_w_m / dx_loc;

        let (x0, y0) = (vg_v.px[p] * v_to_loc, vg_v.py[p] * v_to_loc);
        let (x1, y1) = (vg_v.px[r] * v_to_loc, vg_v.py[r] * v_to_loc);
        let pad = (half_w_px * 2.2).ceil() as i64;
        let min_x = (x0.min(x1).floor() as i64 - pad).max(0) as usize;
        let max_x = (x0.max(x1).ceil() as i64 + pad).min(lw as i64 - 1) as usize;
        let min_y = (y0.min(y1).floor() as i64 - pad).max(0) as usize;
        let max_y = (y0.max(y1).ceil() as i64 + pad).min(lh as i64 - 1) as usize;
        let seg_dx = x1 - x0;
        let seg_dy = y1 - y0;
        let l2 = (seg_dx * seg_dx + seg_dy * seg_dy).max(1e-9);

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let cx = x as f64 + 0.5;
                let cy = y as f64 + 0.5;
                let t = (((cx - x0) * seg_dx + (cy - y0) * seg_dy) / l2).clamp(0.0, 1.0);
                let dist_px = libm::hypot(cx - (x0 + t * seg_dx), cy - (y0 + t * seg_dy));
                if dist_px >= half_w_px * 2.0 {
                    continue;
                }
                let w = 1.0 - smoothstep(0.0, half_w_px * 2.0, dist_px);
                let c = y * lw + x;
                // Smooth-min gentle bed indentation (never cuts giant canyons — preserves valley shape!)
                let target = (out[c] - depth_m * w).max(EPS_M);
                out[c] = out[c].min(target);
            }
        }
    }
    out
}
