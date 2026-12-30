//! Region catalog (spec 1.4): 8 spec regions + 4 pre-registered unseen regions.

use planet_cache::global_store::class_inputs;
use planet_cache::regions_file::{RegionLayout, SEED_WORLD_RADIUS_M};
use planet_core::cube::face_to_direction;
use planet_core::{Face, TangentWarp};
use planet_world_def::WorldDefinition;

/// A region box in regional (814 m, 12288/face) inclusive cell coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegionDef {
    pub name: &'static str,
    pub face: u8,
    pub seed: u64,
    pub i0: usize,
    pub i1: usize,
    pub j0: usize,
    pub j1: usize,
    pub role: &'static str,
    pub unseen_gate_only: bool,
}

impl RegionDef {
    #[allow(dead_code)]
    pub fn reg_dims(&self) -> (usize, usize) {
        (self.i1 - self.i0 + 1, self.j1 - self.j0 + 1)
    }
}

/// The 8 regions from spec 1.4.
pub const SPEC_REGIONS: &[RegionDef] = &[
    RegionDef { name: "F1", face: 4, seed: 15, i0: 5088, i1: 5279, j0: 3552, j1: 3743, role: "plain, streaks, lakes", unseen_gate_only: false },
    RegionDef { name: "n1", face: 5, seed: 15, i0: 9408, i1: 9599, j0: 2880, j1: 3071, role: "diagonal grain", unseen_gate_only: false },
    RegionDef { name: "n2", face: 4, seed: 15, i0: 1920, i1: 2111, j0: 1344, j1: 1535, role: "base checker pattern", unseen_gate_only: false },
    RegionDef { name: "M1b", face: 4, seed: 15, i0: 6912, i1: 7103, j0: 10272, j1: 10463, role: "deep valleys, uphill beds", unseen_gate_only: false },
    RegionDef { name: "Dry", face: 2, seed: 15, i0: 8640, i1: 8831, j0: 10080, j1: 10271, role: "closed basins, dry outlets", unseen_gate_only: false },
    RegionDef { name: "R1h", face: 1, seed: 14, i0: 8352, i1: 8543, j0: 768, j1: 959, role: "alpine relief", unseen_gate_only: false },
    RegionDef { name: "Unseen1", face: 4, seed: 16, i0: 8640, i1: 8831, j0: 672, j1: 863, role: "highland; seen once", unseen_gate_only: false },
    RegionDef { name: "Unseen2", face: 2, seed: 16, i0: 9504, i1: 9695, j0: 5856, j1: 6047, role: "coastal plain; seen once", unseen_gate_only: false },
    RegionDef { name: "FootEsouth", face: 2, seed: 14, i0: 5280, i1: 5471, j0: 2400, j1: 2591, role: "mountain foot", unseen_gate_only: false },
    RegionDef { name: "FootW", face: 2, seed: 14, i0: 3744, i1: 3935, j0: 2496, j1: 2687, role: "mountain foot", unseen_gate_only: false },
];

/// Fast inner-loop set (prompt: "Work quickly on F1, n2 and M1b").
pub const QUICK_NAMES: &[&str] = &["F1", "n2", "M1b"];

/// Four new pre-registered unseen regions drawn on seed 17 (draw_seed=0x20261226) before any new algorithm runs.
/// Kept strictly unseen until gates (U5 is an overlapping box pair; U6 lies near a cube edge).
pub const NEW_UNSEEN_REGIONS: &[RegionDef] = &[
    RegionDef { name: "U3_High", face: 2, seed: 17, i0: 1920, i1: 2111, j0: 3456, j1: 3647, role: "unseen highland", unseen_gate_only: true },
    RegionDef { name: "U4_Plain", face: 1, seed: 17, i0: 7680, i1: 7871, j0: 5760, j1: 5951, role: "unseen plain", unseen_gate_only: true },
    RegionDef { name: "U5_PairA", face: 1, seed: 17, i0: 4224, i1: 4415, j0: 1920, j1: 2111, role: "unseen border box A", unseen_gate_only: true },
    RegionDef { name: "U5_PairB", face: 1, seed: 17, i0: 4320, i1: 4511, j0: 1920, j1: 2111, role: "unseen border box B", unseen_gate_only: true },
    RegionDef { name: "U6_Edge", face: 2, seed: 17, i0: 96, i1: 287, j0: 3456, j1: 3647, role: "unseen cube edge", unseen_gate_only: true },
];

pub fn find_region(name: &str) -> Option<RegionDef> {
    SPEC_REGIONS
        .iter()
        .chain(NEW_UNSEEN_REGIONS.iter())
        .find(|r| r.name.eq_ignore_ascii_case(name))
        .copied()
}

pub fn select_regions(selector: &str) -> Result<Vec<RegionDef>, String> {
    match selector {
        "quick" => Ok(QUICK_NAMES.iter().map(|n| find_region(n).expect("quick region")).collect()),
        "all" => Ok(SPEC_REGIONS.to_vec()),
        "unseen" => Ok(NEW_UNSEEN_REGIONS.to_vec()),
        other => {
            let mut out = Vec::new();
            for part in other.split(',') {
                let r = find_region(part.trim()).ok_or_else(|| format!("unknown region `{part}`"))?;
                out.push(r);
            }
            Ok(out)
        }
    }
}

fn splitmix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Deterministically draws 4 new unseen regions on seed 17 using only coarse base elevation samples
/// (never viewing terrain):
/// 1. `NewHighland` (interior mountain/highland, margin 320 fits)
/// 2. `NewPlain` (interior lowland/plain, margin 320 fits)
/// 3. `NewBorder` (interior high-land region with a shifted overlapping partner `+96` cells in `i`)
/// 4. `NewCubeEdge` (near a cube face edge, `i0 = 96`, land >= 60%)
pub fn draw_four_unseen(threads: usize) {
    let seed = 17u64;
    let draw_seed = 0x2026_1226_u64;
    let layout = RegionLayout::PRODUCTION;
    let reg = layout.regional;
    let box_sz = 192usize; // 2x2 K7 tiles
    let step = 96usize; // 1 K7 tile
    let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, seed);
    let inputs = class_inputs(&def, seed, threads.max(1));

    let sample_box = |face: u8, i0: usize, j0: usize| -> (f64, f64, f64) {
        let mut land = 0usize;
        let mut vals = Vec::with_capacity(64);
        let f = Face(face);
        for sj in 0..8 {
            for si in 0..8 {
                let ri = i0 + (si * box_sz) / 8 + box_sz / 16;
                let rj = j0 + (sj * box_sz) / 8 + box_sz / 16;
                let s = 2.0 * (ri as f64 + 0.5) / reg as f64 - 1.0;
                let t = 2.0 * (rj as f64 + 0.5) / reg as f64 - 1.0;
                let d = face_to_direction(&TangentWarp, f, s, t);
                let z = inputs.base(d);
                if z > 0.0 {
                    land += 1;
                    vals.push(z);
                }
            }
        }
        vals.sort_by(f64::total_cmp);
        let land_frac = land as f64 / 64.0;
        let p50 = if vals.is_empty() { 0.0 } else { vals[vals.len() / 2] };
        let p90 = if vals.is_empty() { 0.0 } else { vals[(vals.len() * 9) / 10] };
        (land_frac, p50, p90)
    };

    // Build interior candidates (margin 320 fits: >= 384 from every edge, step 192 to avoid overlap)
    let mut interior = Vec::new();
    for face in 0..6u8 {
        let mut j0 = 384usize;
        while j0 + box_sz + 384 <= reg {
            let mut i0 = 384usize;
            while i0 + box_sz + 384 <= reg {
                let key = splitmix64(draw_seed ^ ((face as u64) << 48) ^ ((i0 as u64) << 24) ^ (j0 as u64));
                interior.push((key, face, i0, j0));
                i0 += 384;
            }
            j0 += 384;
        }
    }
    interior.sort_by_key(|c| c.0);

    let mut chosen: Vec<(&'static str, u8, usize, usize, f64, f64, f64)> = Vec::new();
    let far_from_chosen = |chosen: &[(&str, u8, usize, usize, f64, f64, f64)], face: u8, i0: usize, j0: usize| {
        !chosen.iter().any(|c| c.1 == face && c.2.abs_diff(i0) < 768 && c.3.abs_diff(j0) < 768)
    };

    // 1. Highland / mountain
    for &(_, face, i0, j0) in &interior {
        let (lf, p50, p90) = sample_box(face, i0, j0);
        if lf >= 0.90 && p50 >= 900.0 {
            chosen.push(("U3_High", face, i0, j0, lf, p50, p90));
            break;
        }
    }
    // 2. Lowland / plain
    for &(_, face, i0, j0) in &interior {
        if !far_from_chosen(&chosen, face, i0, j0) {
            continue;
        }
        let (lf, p50, p90) = sample_box(face, i0, j0);
        if lf >= 0.85 && p90 <= 380.0 && p50 >= 25.0 {
            chosen.push(("U4_Plain", face, i0, j0, lf, p50, p90));
            break;
        }
    }
    // 3. Across two overlapping boxes (box A at i0, box B at i0 + 96)
    for &(_, face, i0, j0) in &interior {
        if !far_from_chosen(&chosen, face, i0, j0) || i0 + step + box_sz + 384 > reg {
            continue;
        }
        let (lf_a, p50_a, p90_a) = sample_box(face, i0, j0);
        let (lf_b, _, _) = sample_box(face, i0 + step, j0);
        if lf_a >= 0.90 && lf_b >= 0.90 && p50_a >= 300.0 && p90_a >= 700.0 {
            chosen.push(("U5_PairA", face, i0, j0, lf_a, p50_a, p90_a));
            chosen.push(("U5_PairB", face, i0 + step, j0, lf_b, p50_a, p90_a));
            break;
        }
    }
    // 4. Near a cube edge (i0 = 96, 1 tile from west face edge; land >= 70%)
    let mut edge_cands = Vec::new();
    for face in 0..6u8 {
        let mut j0 = 384usize;
        while j0 + box_sz + 384 <= reg {
            let i0 = 96usize;
            let key = splitmix64(draw_seed ^ 0xED6E ^ ((face as u64) << 48) ^ ((i0 as u64) << 24) ^ (j0 as u64));
            edge_cands.push((key, face, i0, j0));
            j0 += 384;
        }
    }
    edge_cands.sort_by_key(|c| c.0);
    for &(_, face, i0, j0) in &edge_cands {
        let (lf, p50, p90) = sample_box(face, i0, j0);
        if lf >= 0.70 && p50 >= 100.0 {
            chosen.push(("U6_Edge", face, i0, j0, lf, p50, p90));
            break;
        }
    }

    println!("# Pre-registered unseen regions (world_seed={seed}, draw_seed=0x{draw_seed:x})");
    for (name, face, i0, j0, lf, p50, p90) in chosen {
        println!(
            "RegionDef {{ name: \"{name}\", face: {face}, seed: {seed}, i0: {i0}, i1: {}, j0: {j0}, j1: {}, role: \"pre-registered unseen\", unseen_gate_only: true }}, // land={:.2} p50={:.0}m p90={:.0}m",
            i0 + box_sz - 1,
            j0 + box_sz - 1,
            lf,
            p50,
            p90
        );
    }
}
