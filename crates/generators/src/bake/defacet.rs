//! SPIKE-145 (S-Erosion-2 E4, branch `spike/k5-defacet`, never merged as it is): the K5 de-faceting levers, each on its own switch, default off and bit-identical to main when off.
//! - C2 upsampling of K5's change in [`RegionField`](super::k7::RegionField) (a cubic B-spline of the cells' values, interpolating, in place of the clamped Catmull-Rom);
//! - isotropic 8-neighbour hillslope diffusion after every sweep of the K5 carve (`diffusion` is `D dt / dx^2`, at most [`MAX_DIFFUSION`]);
//! - a 2-receiver D-infinity stream-power pull in the K5 carve (Tarboton's facet angle between the D8 receiver and its better neighbour, both strictly lower).
//!
//! The env switches are PLANET_SPIKE_C2 (1), PLANET_SPIKE_DIFF (a number) and PLANET_SPIKE_DINF (1); the tests set the parameters directly. [`identity`] is part of the region identity.
//! A lever that changes K5 runs the serial carve in the region solve (the round solver's catchment partition has no second receiver; the serial carve is its bits, G-ROUND).

use super::{Grid, NEIGHBOURS};

/// The largest `D dt / dx^2` of the explicit 9-point diffusion that makes no new extreme (the cell's own weight `1 - 20 kappa / 6` stays above 0); the scheme is stable up to 3/8 (the stencil's
/// largest eigenvalue is 16/3). The stencil is that of unit cells: the cell metric (a few percent across a window) is not in it.
pub const MAX_DIFFUSION: f64 = 0.3;

/// The K5 levers of the carve (SPIKE-145): hillslope diffusion and D-infinity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Defacet {
    /// `D dt / dx^2` per step of the isotropic diffusion (0: off).
    pub diffusion: f64,
    /// The 2-receiver D-infinity pull (false: the single D8 receiver).
    pub dinf: bool,
    /// The diffusion acts on the change since the start of the carve (the surface minus the start surface), so the start's own relief is not smoothed (round 2).
    pub on_change: bool,
    /// Round 3 (the operator fixed at the source): the change-diffusion (needs `on_change`; without it the flag changes only the second receiver's read) runs before the step's routing and its stream-power
    /// sweep, so every step ends with the sweep; the channel-filling part (positive Laplacian of the change) is divided by `1 + area / (4 dx^2)` (the operator is then a net sink of the change: it is not
    /// conservative); and D-infinity reads its second receiver at its new height when the sweep has reached it.
    pub round3: bool,
    /// SPIKE-146 (S-Erosion-3 E3), from r3b: the catchment-local operator. The diffusion's stencil has no flux across a catchment divide (a neighbour of another catchment counts as the cell itself),
    /// a closed pit (`z[c] < z[receiver]`) is filled at the full step (the damping is off there), the diffusion never lifts a cell above the height of a donor of the routing (a sill: `monotone_guard`),
    /// and D-infinity's second receiver lies in the cell's own catchment. Needs `round3` and `on_change`.
    pub r4: bool,
    /// SPIKE-146: no change-diffusion after the last re-routing step (the sweeps after the last breach lift no sill).
    pub cutoff: bool,
    /// SPIKE-146: the headwater ramp `A / (A + acrit dx^2)` on K5's stream-power factor, `acrit` in cells (0: off), so a one- or two-cell catchment cuts no steep 814 m terrace.
    pub acrit: f64,
    /// SPIKE-147: the diffusion's stencil has no catchment labels (it crosses the divides) while the pit fill and the guard stay: the read of `local.labels` on R3b.
    pub nolabels: bool,
    /// SPIKE-147: change-diffusion steps after the last sweep (the step-19 groove is otherwise undiffused), with the round-4 parts (needs `r4`; not after the cutoff); 0: none. The damping divides the
    /// filling step of a trunk by `1 + A / (4 dx^2)`, so the tail mostly lowers the lips of the banks: a null result of the tail alone does not clear the undiffused last step.
    pub tail: u32,
    /// SPIKE-147: the bank bevel: next to a trunk (a cell of drainage area at least `bevel_a` cells) a bank cell stands at most `bevel` (a slope) times the distance above the trunk cell, and not below its own
    /// receiver; applied after every sweep; 0: off.
    pub bevel: f64,
    /// SPIKE-147: the trunk area of the bevel, in cells (`n dx^2`).
    pub bevel_a: f64,
    /// SPIKE-147 round 2: the change bevel: a bank cell beside a channel (area at least `cbevel_a` cells) takes at least this share of the channel's change since the start of the carve (its incision), so the
    /// valley widens in proportion to the groove, a few metres in a lowland and a hundred in a mountain; 0: off.
    pub cbevel: f64,
    /// SPIKE-147: the channel area of the change bevel, in cells.
    pub cbevel_a: f64,
    /// SPIKE-148: the breach bevel: the banks of a cell that a breach lowered stand at most `bbevel` (a slope) times the distance above it, and not below their own receiver; 0: off. The breach cuts a slot of one
    /// cell, up to `breach_max_m` deep; the bevel makes it a V.
    pub bbevel: f64,
}

impl Default for Defacet {
    /// Everything off; the bevel's trunk area is 64 cells (the environment default), so a `bevel` set alone is not a no-op (numerics review of SPIKE-147).
    fn default() -> Defacet {
        Defacet {
            diffusion: 0.0,
            dinf: false,
            on_change: false,
            round3: false,
            r4: false,
            cutoff: false,
            acrit: 0.0,
            nolabels: false,
            tail: 0,
            bevel: 0.0,
            bevel_a: 64.0,
            cbevel: 0.0,
            cbevel_a: 4.0,
            bbevel: 0.0,
        }
    }
}

impl Defacet {
    pub fn is_off(&self) -> bool {
        self.diffusion == 0.0 && !self.dinf && self.acrit == 0.0 && self.bevel == 0.0 && self.cbevel == 0.0 && self.bbevel == 0.0
    }
}

/// SPIKE-148: the levers of K7's local stages (the incision, the deposition, the breach), each on its own switch, default off; they are applied by `K7Params::standard`, so the pass-2 parameters (and with them the
/// tile keys) carry the ones that live in the carve, and the region identity carries all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct K7Levers {
    /// The local carve's incision pulls on two receivers (D-infinity, read at the new height when swept, in the cell's own catchment).
    pub dinf: bool,
    /// The V stencil of the incision: a bank beside an incised cell (drainage area at least `va` cells) takes this share of the cell's incision (the change bevel, 0: off); a share of 0.5 over the eight neighbours
    /// makes a V of about three cells.
    pub vshare: f64,
    /// The V stencil's channel area, in cells.
    pub va: f64,
    /// The deposition sweep passes what it carries on to two receivers (the same second receiver as the incision's).
    pub dep_dinf: bool,
    /// The local carve's breach limit in metres (`< 0`: the standard 500 m; 0: no breach).
    pub breach_m: f64,
    /// The breach bevel (a slope, [`Defacet::bbevel`]).
    pub bbevel: f64,
    /// The local carve's catchment cap in cells (0: the standard 96).
    pub area_cells: f64,
    /// A factor on the local carve's `k_dt` (1: the standard), against cutting twice the valleys K5 cut.
    pub kdt: f64,
    /// Diagnosis (which stage makes the comb): thermal passes (`< 0`: the standard 300), the deposition's `zeta` (`< 0`: the standard 0.5), the pit spreading's passes (`< 0`: the standard 32).
    pub thermal_passes: f64,
    pub zeta: f64,
    pub pit_passes: f64,
    /// Round 2: the incision's change-diffusion (`D dt / dx^2` per step on the change since the start of the local carve, damped on channels, catchment-local, with r4e's guard): it rounds the comb the 8-neighbour incision cuts; 0: off.
    pub diffusion: f64,
}

impl Default for K7Levers {
    fn default() -> K7Levers {
        K7Levers {
            dinf: false,
            vshare: 0.0,
            va: 4.0,
            dep_dinf: false,
            breach_m: -1.0,
            bbevel: 0.0,
            area_cells: 0.0,
            kdt: 1.0,
            thermal_passes: -1.0,
            zeta: -1.0,
            pit_passes: -1.0,
            diffusion: 0.0,
        }
    }
}

impl K7Levers {
    pub fn is_off(&self) -> bool {
        *self == K7Levers::default()
    }
}

/// The three switches as read from the environment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Switches {
    pub c2: bool,
    pub carve: Defacet,
    /// SPIKE-148: the 3 x 3 binomial of K5's regional result before H1 and the lakes, with the guard of the final routing after it: 1 on the surface `zs`, 2 on K5's change `zs - zb` only (B's own relief is not smoothed); 0: off.
    pub b121: u8,
    /// Round 2: the share of the binomial in the smoothed result (1: the binomial, 0.5: half of it, the rest the unsmoothed value).
    pub b121s: f64,
    /// SPIKE-148: K7's local stages.
    pub k7: K7Levers,
}

impl Switches {
    pub fn from_env() -> Switches {
        let get = |k: &str| std::env::var(k).ok().and_then(|v| v.trim().parse::<f64>().ok());
        let diffusion = get("PLANET_SPIKE_DIFF").filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, MAX_DIFFUSION);
        Switches {
            c2: get("PLANET_SPIKE_C2").is_some_and(|v| v > 0.0),
            carve: Defacet {
                diffusion,
                dinf: get("PLANET_SPIKE_DINF").is_some_and(|v| v > 0.0),
                on_change: get("PLANET_SPIKE_DIFF_CHANGE").is_some_and(|v| v > 0.0),
                round3: get("PLANET_SPIKE_R3").is_some_and(|v| v > 0.0),
                r4: get("PLANET_SPIKE_R4").is_some_and(|v| v > 0.0),
                cutoff: get("PLANET_SPIKE_CUTOFF").is_some_and(|v| v > 0.0),
                acrit: get("PLANET_SPIKE_ACRIT").filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 1000.0),
                nolabels: get("PLANET_SPIKE_NOLABELS").is_some_and(|v| v > 0.0),
                tail: get("PLANET_SPIKE_TAIL").filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 8.0) as u32,
                bevel: get("PLANET_SPIKE_BEVEL").filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 2.0),
                bevel_a: get("PLANET_SPIKE_BEVELA").filter(|v| v.is_finite()).unwrap_or(64.0).clamp(1.0, 1.0e6),
                cbevel: get("PLANET_SPIKE_CBEVEL").filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0),
                cbevel_a: get("PLANET_SPIKE_CBEVELA").filter(|v| v.is_finite()).unwrap_or(4.0).clamp(1.0, 1.0e6),
                bbevel: 0.0,
            },
            b121: get("PLANET_SPIKE_B121").filter(|v| v.is_finite()).map_or(0, |v| v.clamp(0.0, 2.0) as u8),
            b121s: get("PLANET_SPIKE_B121S").filter(|v| v.is_finite() && *v > 0.0).unwrap_or(1.0).clamp(0.05, 1.0),
            k7: K7Levers {
                dinf: get("PLANET_SPIKE_K7_DINF").is_some_and(|v| v > 0.0),
                vshare: get("PLANET_SPIKE_K7_V").filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0),
                va: get("PLANET_SPIKE_K7_VA").filter(|v| v.is_finite()).unwrap_or(4.0).clamp(1.0, 1.0e6),
                dep_dinf: get("PLANET_SPIKE_K7_DEPDINF").is_some_and(|v| v > 0.0),
                breach_m: get("PLANET_SPIKE_K7_BREACH").filter(|v| v.is_finite()).map_or(-1.0, |v| v.clamp(0.0, 10000.0)),
                bbevel: get("PLANET_SPIKE_K7_BBEVEL").filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 2.0),
                area_cells: get("PLANET_SPIKE_K7_AREA").filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, 100000.0),
                kdt: get("PLANET_SPIKE_K7_KDT").filter(|v| v.is_finite() && *v > 0.0).unwrap_or(1.0).clamp(0.01, 10.0),
                thermal_passes: get("PLANET_SPIKE_K7_THERMAL").filter(|v| v.is_finite()).map_or(-1.0, |v| v.clamp(0.0, 1000.0).floor()),
                zeta: get("PLANET_SPIKE_K7_ZETA").filter(|v| v.is_finite()).map_or(-1.0, |v| v.clamp(0.0, 1.0)),
                pit_passes: get("PLANET_SPIKE_K7_PITS").filter(|v| v.is_finite()).map_or(-1.0, |v| v.clamp(0.0, 1000.0).floor()),
                diffusion: get("PLANET_SPIKE_K7_DIFF").filter(|v| v.is_finite()).unwrap_or(0.0).clamp(0.0, MAX_DIFFUSION),
            },
        }
    }

    /// The switches as one word: 0 while every one is off (no key moves), a hash of the values while any is on.
    pub fn identity(&self) -> u64 {
        if !self.c2 && self.carve.is_off() && self.b121 == 0 && self.k7.is_off() {
            return 0;
        }
        let mut h = 0x5eed_145a_c0de_0001u64;
        for v in [
            f64::from(u8::from(self.c2)),
            self.carve.diffusion,
            f64::from(u8::from(self.carve.dinf)),
            f64::from(u8::from(self.carve.on_change)),
            f64::from(u8::from(self.carve.round3)),
            f64::from(u8::from(self.carve.r4)),
            f64::from(u8::from(self.carve.cutoff)),
            self.carve.acrit,
            f64::from(u8::from(self.carve.nolabels)),
            f64::from(self.carve.tail),
            self.carve.bevel,
            self.carve.bevel_a,
            self.carve.cbevel,
            self.carve.cbevel_a,
            self.carve.bbevel,
            f64::from(self.b121),
            f64::from(u8::from(self.k7.dinf)),
            self.k7.vshare,
            self.k7.va,
            f64::from(u8::from(self.k7.dep_dinf)),
            self.k7.breach_m,
            self.k7.bbevel,
            self.k7.area_cells,
            self.k7.kdt,
            self.k7.thermal_passes,
            self.k7.zeta,
            self.k7.pit_passes,
            self.k7.diffusion,
            self.b121s,
        ] {
            h = (h ^ v.to_bits()).wrapping_mul(0x0000_0100_0000_01b3);
        }
        h | 1
    }
}

/// The switches of this process (read once).
pub fn switches() -> Switches {
    static S: std::sync::OnceLock<Switches> = std::sync::OnceLock::new();
    *S.get_or_init(Switches::from_env)
}

/// [`Switches::identity`] of this process.
pub fn identity() -> u64 {
    switches().identity()
}

/// The 8 neighbours in the order of their angle, as indices into [`NEIGHBOURS`]: E, SE, S, SW, W, NW, N, NE (the rows grow with `j`).
pub const RING: [usize; 8] = [1, 7, 3, 6, 0, 4, 2, 5];

/// One explicit step of the isotropic 9-point Laplacian (`4/6` on the axis neighbours, `1/6` on the diagonals, `-20/6` on the cell) on every cell that has all eight neighbours, is no outlet and is
/// not fixed; the heights read are those at the start of the step (Jacobi), so the result does not depend on the visiting order. A cell never falls below `floor`.
pub fn diffuse(grid: &Grid, z: &mut [f64], outlet: &[bool], fixed: &[bool], kappa: f64, floor: f64) {
    diffuse_with(grid, z, outlet, fixed, kappa, floor, None);
}

/// [`diffuse`] with the round-3 damping: `damp = Some((area, a_hill))` divides the step of a cell whose Laplacian is positive (it would rise) by `1 + area[c] / a_hill`; a cell that would fall keeps the full step.
pub fn diffuse_with(grid: &Grid, z: &mut [f64], outlet: &[bool], fixed: &[bool], kappa: f64, floor: f64, damp: Option<(&[f64], f64)>) {
    diffuse_local(grid, z, outlet, fixed, kappa, floor, damp, &Local::default());
}

/// The catchment-local parts of [`diffuse_with`] (SPIKE-146): `labels` (one per cell, or empty) gives the catchment of each cell, and a neighbour of another catchment counts as the cell itself (no flux across
/// a divide, so a catchment's result depends on its own cells alone: the partition changes nothing); `full` (one flag per cell, or empty) marks the cells whose step is never damped (the closed pits).
#[derive(Clone, Copy, Default)]
pub struct Local<'a> {
    pub labels: &'a [u32],
    pub full: &'a [bool],
}

#[allow(clippy::too_many_arguments)]
pub fn diffuse_local(
    grid: &Grid,
    z: &mut [f64],
    outlet: &[bool],
    fixed: &[bool],
    kappa: f64,
    floor: f64,
    damp: Option<(&[f64], f64)>,
    local: &Local,
) {
    assert!((0.0..=MAX_DIFFUSION).contains(&kappa), "the diffusion number {kappa} is within 0 and {MAX_DIFFUSION}");
    let old = z.to_vec();
    for c in 0..grid.len() {
        if outlet[c] || (!fixed.is_empty() && fixed[c]) {
            continue;
        }
        let mut ring = [0.0f64; 8];
        let mut all = true;
        for (d, v) in ring.iter_mut().enumerate() {
            match grid.neighbour(c, d) {
                Some(q) => *v = if !local.labels.is_empty() && local.labels[q] != local.labels[c] { old[c] } else { old[q] },
                None => {
                    all = false;
                    break;
                }
            }
        }
        if !all {
            continue;
        }
        // NEIGHBOURS order: the four axis neighbours first, then the diagonals.
        let lap = (4.0 * (ring[0] + ring[1] + ring[2] + ring[3]) + (ring[4] + ring[5] + ring[6] + ring[7]) - 20.0 * old[c]) / 6.0;
        let k = match damp {
            Some((area, a_hill)) if lap > 0.0 && !(!local.full.is_empty() && local.full[c]) => kappa / (1.0 + area[c] / a_hill),
            _ => kappa,
        };
        z[c] = (old[c] + k * lap).max(floor);
    }
}

/// [`diffuse`] of the change `z - start` (the start surface is kept): the cells keep `start` plus the diffused change, never below `floor`; outlets and fixed cells stay.
pub fn diffuse_change(
    grid: &Grid,
    z: &mut [f64],
    start: &[f64],
    outlet: &[bool],
    fixed: &[bool],
    kappa: f64,
    floor: f64,
    damp: Option<(&[f64], f64)>,
) {
    diffuse_change_local(grid, z, start, outlet, fixed, kappa, floor, damp, &Local::default());
}

/// [`diffuse_change`] with the catchment-local parts of [`diffuse_local`].
#[allow(clippy::too_many_arguments)]
pub fn diffuse_change_local(
    grid: &Grid,
    z: &mut [f64],
    start: &[f64],
    outlet: &[bool],
    fixed: &[bool],
    kappa: f64,
    floor: f64,
    damp: Option<(&[f64], f64)>,
    local: &Local,
) {
    let mut d: Vec<f64> = z.iter().zip(start).map(|(a, b)| a - b).collect();
    diffuse_local(grid, &mut d, outlet, fixed, kappa, f64::NEG_INFINITY, damp, local);
    for c in 0..grid.len() {
        if !(outlet[c] || (!fixed.is_empty() && fixed[c])) {
            z[c] = (start[c] + d[c]).max(floor);
        }
    }
}

/// After a diffusion step: no cell that the step raised stands above a donor of the routing (a cell whose receiver it is) less `eps`, unless it stood so before the step (`before`). A sill that the diffusion lifts
/// would otherwise dam the valley above it (the sweep then raises the donors to it, and a lake or a pit remains). Visits the cells donor-first (the reverse of the topological order), so a donor's own height is final
/// when its receiver is reached. A second pass, receiver-first, holds a cell that the step lowered at `min(before, z[receiver] + eps)` at least: a donor that diffusion lowered below its receiver would
/// otherwise be lifted back by the sweep (a lift without a breach) or kept as a pit (numerics review of SPIKE-146, N1). A cell that stood below its receiver before (a pit) is not deepened by the step: it goes back to its height before.
/// Catchment-local (a donor and its receiver share a catchment).
pub fn monotone_guard(z: &mut [f64], before: &[f64], receiver: &[u32], order: &[u32], eps: f64, none: u32) {
    let mut bound = vec![f64::INFINITY; z.len()];
    for &c in order.iter().rev() {
        let c = c as usize;
        if z[c] > before[c] && z[c] > bound[c] {
            z[c] = bound[c].max(before[c]);
        }
        let r = receiver[c];
        if r != none {
            let b = &mut bound[r as usize];
            *b = b.min(z[c] - eps);
        }
    }
    for &c in order {
        let c = c as usize;
        let r = receiver[c];
        if r != none {
            let hold = before[c].min(z[r as usize] + eps);
            if z[c] < hold {
                z[c] = hold;
            }
        }
    }
}

/// The bank bevel (SPIKE-147): every cell `n` beside a trunk cell `c` (drainage area `area[c] >= a_trunk`, `n` itself below it, the same catchment when `labels` are given, neither an outlet nor fixed) is held at most at
/// `z[c] + slope * distance(c, n)`, and never below its own receiver plus `eps`; a cell is only ever lowered, and the result is the lowest of the caps of the trunks around it, so it does not depend on the order. The
/// heights read are those at the start of the call (Jacobi). A groove of one cell (814 m) gets banks that stand at a slope, a valley of about two to three cells.
#[allow(clippy::too_many_arguments)]
pub fn bevel_banks(
    grid: &Grid,
    z: &mut [f64],
    area: &[f64],
    receiver: &[u32],
    labels: &[u32],
    outlet: &[bool],
    fixed: &[bool],
    a_trunk: f64,
    slope: f64,
    eps: f64,
    none: u32,
) {
    let old = z.to_vec();
    for c in 0..grid.len() {
        if area[c] < a_trunk {
            continue;
        }
        for d in 0..8 {
            let Some(n) = grid.neighbour(c, d) else { continue };
            if area[n] >= a_trunk || outlet[n] || (!fixed.is_empty() && fixed[n]) || (!labels.is_empty() && labels[n] != labels[c]) {
                continue;
            }
            let cap = old[c] + slope * grid.distance_at(c, d);
            let low = if receiver[n] != none { old[receiver[n] as usize] + eps } else { f64::NEG_INFINITY };
            let target = cap.max(low);
            if target < z[n] {
                z[n] = target;
            }
        }
    }
}

/// The change bevel (SPIKE-147 round 2; S-Erosion-5: the bank test is `area[n] < area[c]`): every cell `n` beside a channel cell `c` (drainage area `area[c] >= a_channel`, `n` itself drained less, the same catchment when `labels` are given, neither an outlet nor fixed) takes
/// at least the share `gamma` of the channel's change since the start (`z[c] - start[c]`, taken where it is negative): `z[n]` is held at most at `start[n] + gamma * (z[c] - start[c])`, never below its own receiver
/// plus `eps` or `floor`, never below the channel cell plus `eps`, and never raised (a closed pit stands under its receiver, so the clamp leaves it). The lowest of the targets of the channels around a cell wins, so the result does not depend on the order; the heights read are
/// those at the start of the call. A groove that is `D` deep gets banks that are `gamma D` lower: a valley of two to three cells in a lowland and in a mountain alike.
#[allow(clippy::too_many_arguments)]
pub fn bevel_change(
    grid: &Grid,
    z: &mut [f64],
    start: &[f64],
    area: &[f64],
    receiver: &[u32],
    labels: &[u32],
    outlet: &[bool],
    fixed: &[bool],
    a_channel: f64,
    gamma: f64,
    eps: f64,
    floor: f64,
    none: u32,
) {
    let old = z.to_vec();
    for c in 0..grid.len() {
        if area[c] < a_channel {
            continue;
        }
        let dc = old[c] - start[c];
        // a channel that has not been incised by more than `eps` is no groove (a narrowed f32 start can differ by an ulp)
        if dc >= -eps {
            continue;
        }
        for d in 0..8 {
            let Some(n) = grid.neighbour(c, d) else { continue };
            // a neighbour that is equally or more drained than the channel cell is no bank of it (S-Erosion-5: a hillside gully's bank that sheet flow has drained past `a_channel` is still a bank)
            if area[n] >= area[c] || outlet[n] || (!fixed.is_empty() && fixed[n]) || (!labels.is_empty() && labels[n] != labels[c]) {
                continue;
            }
            let rec = receiver[n];
            // a closed pit (lower than its receiver) is never lowered: the receiver's height plus eps is above it
            let low = if rec != none { old[rec as usize] + eps } else { f64::NEG_INFINITY };
            // and a bank is never taken below the channel (a cell that started lower than the channel, a hillside neighbour, is no bank of its valley)
            let target = (start[n] + gamma * dc).max(low).max(floor).max(old[c] + eps);
            if target < z[n] {
                z[n] = target;
            }
        }
    }
}

/// The 3 x 3 binomial (1 2 1 / 2 4 2 / 1 2 1, over 16) of the heights on every cell that has all eight neighbours and is neither an outlet nor fixed (SPIKE-148, K5 band-limited to what 814 m resolves); the heights read are
/// those at the start of the call (Jacobi). A cell never falls below `floor`, and an outlet neighbour is read at `floor` at the lowest (so a sea cliff stays); a constant surface and a plane are kept, a one-cell spike is cut to `4/16` of its height above the ground.
pub fn smooth_b121(grid: &Grid, z: &mut [f64], outlet: &[bool], fixed: &[bool], floor: f64) {
    smooth_b121_s(grid, z, outlet, fixed, floor, 1.0);
}

/// [`smooth_b121`] with a strength: `z = (1 - s) z + s binomial(z)`, `s` in (0, 1]; 1 is the binomial.
pub fn smooth_b121_s(grid: &Grid, z: &mut [f64], outlet: &[bool], fixed: &[bool], floor: f64, strength: f64) {
    let old = z.to_vec();
    for c in 0..grid.len() {
        if outlet[c] || (!fixed.is_empty() && fixed[c]) {
            continue;
        }
        let mut sum = 4.0 * old[c];
        let mut all = true;
        for d in 0..8 {
            let Some(n) = grid.neighbour(c, d) else {
                all = false;
                break;
            };
            // an outlet neighbour (the sea, a window edge) is read at `floor` at the lowest: the ocean floor of B must not be averaged into the coast (review of SPIKE-148, F1)
            let h = if outlet[n] { old[n].max(floor) } else { old[n] };
            sum += if d < 4 { 2.0 } else { 1.0 } * h;
        }
        if all {
            z[c] = if strength >= 1.0 { (sum / 16.0).max(floor) } else { ((1.0 - strength) * old[c] + strength * (sum / 16.0)).max(floor) };
        }
    }
}

/// The breach bevel (SPIKE-148): every cell `n` beside a cell in `cells` (the cells a breach lowered) is held at most at `z[c] + slope * distance(c, n)` and never below its own receiver plus `eps`; `n` is no outlet, not fixed,
/// in the same catchment when `labels` are given, and not itself in `cells`. A cell is only lowered, the lowest of the caps around it wins (the heights read are those at the start of the call), so the result does not
/// depend on the order of `cells`. The one-cell slot of a breach gets banks that stand at a slope: a V.
#[allow(clippy::too_many_arguments)]
pub fn bevel_cells(
    grid: &Grid,
    z: &mut [f64],
    cells: &[usize],
    receiver: &[u32],
    labels: &[u32],
    outlet: &[bool],
    fixed: &[bool],
    slope: f64,
    eps: f64,
    none: u32,
) {
    let old = z.to_vec();
    let mut is_cell = vec![false; grid.len()];
    for &c in cells {
        is_cell[c] = true;
    }
    for &c in cells {
        for d in 0..8 {
            let Some(n) = grid.neighbour(c, d) else { continue };
            if is_cell[n] || outlet[n] || (!fixed.is_empty() && fixed[n]) || (!labels.is_empty() && labels[n] != labels[c]) {
                continue;
            }
            let cap = old[c] + slope * grid.distance_at(c, d);
            let low = if receiver[n] != none { old[receiver[n] as usize] + eps } else { f64::NEG_INFINITY };
            let target = cap.max(low);
            if target < z[n] {
                z[n] = target;
            }
        }
    }
}

fn wrap(x: f64) -> f64 {
    let mut x = x;
    while x > core::f64::consts::PI {
        x -= 2.0 * core::f64::consts::PI;
    }
    while x < -core::f64::consts::PI {
        x += 2.0 * core::f64::consts::PI;
    }
    x
}

/// The second receiver of every cell for the D-infinity pull: `(q2, w2, d2)` with `q2` a neighbour strictly lower than the cell and adjacent in angle to the cell's D8 receiver, `w2` in `(0, 1]` its
/// share (the D8 receiver keeps `1 - w2`) and `d2` its distance in cells; `q2 = u32::MAX` where the cell keeps its D8 receiver alone (an outlet, a pit, no lower neighbour beside it, or a flow
/// direction on the receiver's side). The facet is the plane through the cell and the two neighbours; its steepest descent direction splits the flow by angle (Tarboton, 1997). The geometry is
/// that of unit cells (the metric's few percent are not in it).
pub fn second_receivers(grid: &Grid, z: &[f64], receiver: &[u32], none: u32) -> Vec<(u32, f64, f64)> {
    second_receivers_in(grid, z, receiver, none, &[])
}

/// [`second_receivers`] with the second receiver in the cell's own catchment (`labels`, one per cell, or empty for any).
pub fn second_receivers_in(grid: &Grid, z: &[f64], receiver: &[u32], none: u32, labels: &[u32]) -> Vec<(u32, f64, f64)> {
    let mut out = vec![(u32::MAX, 0.0, 1.0); grid.len()];
    for c in 0..grid.len() {
        let rec = receiver[c];
        if rec == none {
            continue;
        }
        let rec = rec as usize;
        if z[rec] >= z[c] {
            continue; // a pit of the unfilled surface: the receiver is on the filled one
        }
        // a neighbour that drains into this cell (its own receiver is this cell) is no second receiver (numerics review: the two would lift each other)
        let Some(a) = (0..8).find(|&d| grid.neighbour(c, d) == Some(rec)) else { continue };
        let ring_at = RING.iter().position(|&d| d == a).expect("a direction is on the ring");
        let (pa, sa) = (NEIGHBOURS[a], z[c] - z[rec]);
        let mut best: Option<(f64, usize, f64)> = None; // (steepness, neighbour cell, share)
        for side in [1usize, 7] {
            let b = RING[(ring_at + side) % 8];
            let Some(q) = grid.neighbour(c, b) else { continue };
            let sb = z[c] - z[q];
            if sb <= 0.0 || receiver[q] as usize == c || (!labels.is_empty() && labels[q] != labels[c]) {
                continue;
            }
            let pb = NEIGHBOURS[b];
            let (ax, ay, bx, by) = (pa.0 as f64, pa.1 as f64, pb.0 as f64, pb.1 as f64);
            let det = ax * by - ay * bx;
            let (gx, gy) = ((sa * by - sb * ay) / det, (ax * sb - bx * sa) / det);
            let steep = libm::sqrt(gx * gx + gy * gy);
            // the angle of the descent direction from the receiver's direction, as a share of the angle between the two neighbours
            let (phi, pha, phb) = (libm::atan2(gy, gx), libm::atan2(ay, ax), libm::atan2(by, bx));
            let t = wrap(phi - pha) / wrap(phb - pha);
            if t > 0.0 && steep > best.map_or(0.0, |x| x.0) {
                best = Some((steep, q, t.min(1.0)));
            }
        }
        if let Some((_, q, t)) = best {
            let d = (0..8).find(|&d| grid.neighbour(c, d) == Some(q)).expect("a neighbour");
            out[c] = (q as u32, t, if d < 4 { 1.0 } else { core::f64::consts::SQRT_2 });
        }
    }
    out
}
