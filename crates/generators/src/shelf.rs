//! The continental shelf of the default class source (GEN-118; ADR 0107, ADR 0108): the ocean floor falls from the coast to the shelf break over a width set by the margin type, then down the
//! continental slope to the abyssal depth. Land is untouched.
//!
//! The margin type is a smooth weight from the plate mask (active where a convergent margin lies near, passive elsewhere), never a switch. Every value is a named parameter with Earth's as the
//! default ([`ShelfProfile::earth`]); a tuning changes the preset's defaults, not this code.
//!
//! GPU-free, `libm`-free closed forms on `f64`, no thread-count dependence (CON-14).

use planet_core::smoothstep;

/// The parameters of the shelf profile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShelfProfile {
    /// The depth of the shelf break in metres (positive down). Earth: about 130 m (the global median, Kennett 1982).
    pub break_depth_m: f64,
    /// The depth of the abyssal plain the slope ends at, in metres (positive down). Earth: the ocean basins' 4,500 m of the global field.
    pub abyssal_depth_m: f64,
    /// The shelf width at a passive margin in km. Earth: tens to a few hundred km (Atlantic margins; the global mean about 80 km, the passive median higher).
    pub passive_width_km: f64,
    /// The shelf width at an active margin in km. Earth: a few tens of km (Pacific rim trenches).
    pub active_width_km: f64,
    /// The horizontal extent of the continental slope from the shelf break to the abyssal depth, in km. Earth: 50 to 150 km (3 to 6 degrees).
    pub slope_width_km: f64,
    /// The distance to a plate margin, in km, within which a margin counts as active: full weight up to the first, none from the second.
    pub active_within_km: (f64, f64),
    /// The convergence rates (the mask's units) over which a margin goes from passive to active.
    pub active_convergence: (f64, f64),
    /// The cells per face edge of the lattice of the distance to the coast (a power of two): about 20 km a cell at 512. Calibration.
    pub coast_lattice_cells: usize,
    /// The sea depth (land depth) over which the profile fades in from the field's coast, so that it meets the land's coast ramp. Calibration.
    pub coast_ramp: f64,
    /// The water depth in metres a sea has beyond a thin coastal strip of `min_sea_ramp` of sea depth (a bay is not dry). Calibration.
    pub min_sea_m: f64,
    pub min_sea_ramp: f64,
    /// The shelf by island size of [`crate::classes::SeaFloor::Points`]; the lattice's floor does not read it.
    pub islands: IslandShelf,
    /// The ground below sea level that no ocean reaches, with the same switch.
    pub dry: DryFloor,
}

/// The parameters of a shelf that follows the size of its island ([`crate::coast_points`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IslandShelf {
    /// The radius in km of the land mass a coast point sees (weight `(1 - (r / R)^2)^2`). Calibration: an island of 10 km radius gets a shelf of about 13 km.
    pub land_reach_km: f64,
    /// The least shelf width in km. Calibration.
    pub min_shelf_km: f64,
    /// The least slope width as a share of `slope_width_km`. Calibration: 31 km for 4,370 m, a mean of 8 degrees.
    pub min_slope_share: f64,
    /// How much wider a bay's shelf gets with land all around. Calibration.
    pub bay_widening: f64,
    /// The median depth of the sea in the continent value at 1 km from the coast on Earth's radius; it grows with the distance to the power 3/4. Measured on the field of seeds 14 and 1.
    pub typical_depth: f64,
    /// The limits of the variation: the factor on a shelf's reach, the square root of the typical over the actual depth, levels off towards them. Calibration.
    pub variation: (f64, f64),
    /// The depth in the continent value at which the cone under a shoal reaches the abyss: that of a usual coast about 23 km out. Calibration.
    pub cone_depth: f64,
    /// The depth in metres of the floor beyond the slopes where the continent value is shallow (a sea between islands or an arm of the sea). Calibration: 1,200 to 2,000 m in the Bahamas, the
    /// Bohol Sea and the basins off California (ETOPO1).
    pub basin_depth_m: f64,
    /// The depths in the continent value over which that floor falls from `basin_depth_m` to the abyssal depth. Calibration.
    pub basin_range: (f64, f64),
    /// The longest wavelength in km and the most each component of the noise displaces, as a share of the octave's wavelength: the coast as the floor sees it is displaced, so that the lines where two shelves meet wander. At 0.2 the displacement folds over in 8 % of the directions, at 0.12 in 0.5 %. Calibration.
    pub wander_km: f64,
    pub wander_share: f64,
    /// The radius in km over which the lines where two shelves meet are rounded: under the finest wavelength of the continent value (31 km), so that it takes no relief. Calibration.
    pub seam_km: f64,
    /// The depth in the continent value at which half of the displacement and the rounding acts: both fade to 0 at the coast, where the floor meets the land. Calibration: about 4 km off a usual coast.
    pub offshore_depth: f64,
}

impl IslandShelf {
    /// The Earth preset.
    pub fn earth() -> IslandShelf {
        IslandShelf {
            land_reach_km: 150.0,
            min_shelf_km: 0.5,
            min_slope_share: 0.35,
            bay_widening: 0.4,
            typical_depth: 0.0038,
            variation: (0.5, 1.6),
            cone_depth: 0.04,
            basin_depth_m: 1500.0,
            basin_range: (0.02, 0.2),
            wander_km: 48.0,
            wander_share: 0.12,
            seam_km: 4.0,
            offshore_depth: 0.01,
        }
    }

    fn check(&self) {
        let positive = [
            self.land_reach_km,
            self.min_shelf_km,
            self.min_slope_share,
            self.typical_depth,
            self.variation.0,
            self.cone_depth,
            self.basin_depth_m,
            self.wander_km,
            self.offshore_depth,
        ];
        assert!(
            positive.iter().all(|v| v.is_finite() && *v > 0.0),
            "the island shelf's lengths, shares and depths are positive and finite: {self:?}"
        );
        assert!(self.min_slope_share <= 1.0, "the least slope is a share: {self:?}");
        assert!(self.bay_widening.is_finite() && self.bay_widening >= 0.0, "a bay does not narrow its shelf: {self:?}");
        assert!(
            self.variation.0 < 1.0 && self.variation.1 > 1.0 && self.variation.1.is_finite(),
            "the variation's limits lie on both sides of 1: {self:?}"
        );
        assert!((0.0..=0.2).contains(&self.wander_share), "the seams wander by at most a fifth of a wavelength: {self:?}");
        assert!(self.seam_km.is_finite() && self.seam_km >= 0.0, "the rounding of a seam is a length: {self:?}");
        let (b0, b1) = self.basin_range;
        assert!(b0.is_finite() && b1.is_finite() && b0 < b1, "the basins' range has two ordered edges: {self:?}");
    }
}

/// The parameters of dry basins below sea level ([`crate::dry_basin`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DryFloor {
    /// The least connected area below sea level that is an ocean, as a share of the sphere: the bake's rule ([`crate::ocean`], ADR 0041 point 2). Earth state.
    pub ocean_min_area_fraction: f64,
    /// The depth in metres no basin reaches: the lowest dry land on Earth lies about 430 m below sea level, at the Dead Sea. Earth state.
    pub depth_m: f64,
    /// The deepest ground of the shallowest basin, in metres. Calibration: 111 to 159 m in Qattara, Turpan and Danakil, 16 m in Lake Eyre.
    pub least_depth_m: f64,
    /// The most depth in metres a km of a basin's width (the root of its area). Calibration: 2.7 in Turpan.
    pub depth_per_km: f64,
    /// How far off the field is read against the low side: a share of the basin's width, at most so many km. Calibration.
    pub shift_share: f64,
    pub shift_km: f64,
    /// The share of the field's depth that shapes the ramp where that read finds land. Calibration.
    pub far_side: f64,
    /// The share of the basin's greatest field depth at which the pan begins. Calibration: 32 to 72 % of the ground deeper than half the depth on Earth.
    pub pan_share: f64,
    /// The field depth by which most of the fall from the shore is done: that of a usual coast about 5 km out. Calibration.
    pub scarp_depth: f64,
    /// The strength of the rolling ground (0: none). Calibration: relief of 1 to 12 m about 5 km wide on Earth.
    pub rolling: f64,
    /// The benches between the shore and the pan, and how firmly the ground keeps to them (0: not at all). Calibration.
    pub benches: f64,
    pub bench_weight: f64,
    /// The widths of a basin in km (the root of its area) between which the benches set in: in a smaller one their steps are narrower than the bake's lattice of 0.6 km. Numerical.
    pub bench_basin_km: (f64, f64),
    /// The height of the hills as a share of the depth under them (0: none). Calibration.
    pub hills: f64,
    /// The wavelengths of the rolling ground in km, the longest first. Look.
    pub rolling_km: [f64; 4],
    /// The wavelengths of the hills in km, the longest first. Look.
    pub hills_km: [f64; 3],
    /// The wavelength in km of the places where hard beds hold the ground up in benches. Look.
    pub hard_km: f64,
    /// The greatest depth in metres of ground too small for a sample of the coast, and the field depth by which most of that is reached. Numerical.
    pub puddle_m: f64,
    pub puddle_depth: f64,
}

impl DryFloor {
    /// The Earth preset.
    pub fn earth() -> DryFloor {
        DryFloor {
            ocean_min_area_fraction: planet_world_def::EARTH_OCEAN_MIN_AREA_FRACTION,
            depth_m: 430.0,
            least_depth_m: 80.0,
            depth_per_km: 3.0,
            shift_share: 0.1,
            shift_km: 50.0,
            far_side: 0.3,
            pan_share: 0.7,
            scarp_depth: 0.012,
            rolling: 1.0,
            benches: 5.0,
            bench_weight: 0.7,
            bench_basin_km: (60.0, 160.0),
            hills: 1.0,
            rolling_km: [70.0, 30.0, 13.0, 6.0],
            hills_km: [90.0, 22.0, 8.0],
            hard_km: 110.0,
            puddle_m: 20.0,
            puddle_depth: 0.02,
        }
    }

    fn check(&self) {
        let positive = [
            self.depth_m,
            self.least_depth_m,
            self.depth_per_km,
            self.shift_km,
            self.pan_share,
            self.scarp_depth,
            self.benches,
            self.hard_km,
            self.puddle_m,
            self.puddle_depth,
        ];
        assert!(
            positive.iter().chain(&self.rolling_km).chain(&self.hills_km).all(|v| v.is_finite() && *v > 0.0),
            "the dry basins' lengths, shares and depths are positive and finite: {self:?}"
        );
        let (none, full) = self.bench_basin_km;
        assert!(
            none.is_finite() && full.is_finite() && 0.0 <= none && none < full,
            "the benches set in between two ordered widths: {self:?}"
        );
        assert!(self.puddle_m <= self.depth_m, "ground too small for a sample is not deeper than the deepest basin: {self:?}");
        assert!(self.least_depth_m <= self.depth_m, "the shallowest basin is not deeper than the deepest: {self:?}");
        let shares = [self.ocean_min_area_fraction, self.shift_share, self.far_side, self.pan_share, self.bench_weight, self.hills];
        assert!(shares.iter().all(|v| (0.0..=1.0).contains(v)), "the dry basins' shares lie between 0 and 1: {self:?}");
        assert!((0.0..=2.0).contains(&self.rolling), "the rolling ground is at most twice Earth's: {self:?}");
    }
}

impl ShelfProfile {
    /// The Earth preset.
    pub fn earth() -> ShelfProfile {
        ShelfProfile {
            break_depth_m: 130.0,
            abyssal_depth_m: 4500.0,
            passive_width_km: 80.0,
            active_width_km: 30.0,
            slope_width_km: 90.0,
            active_within_km: (150.0, 450.0),
            active_convergence: (0.05, 0.35),
            coast_lattice_cells: 512,
            coast_ramp: 0.01,
            min_sea_m: 5.0,
            min_sea_ramp: 0.01,
            islands: IslandShelf::earth(),
            dry: DryFloor::earth(),
        }
    }

    /// # Panics
    /// When a depth, width or ramp length is not positive and finite, the break is not above the abyssal plain, or a ramp has equal or reversed edges (it would be 0/0).
    pub fn new(p: ShelfProfile) -> ShelfProfile {
        let positive = [
            p.break_depth_m,
            p.abyssal_depth_m,
            p.passive_width_km,
            p.active_width_km,
            p.slope_width_km,
            p.coast_ramp,
            p.min_sea_m,
            p.min_sea_ramp,
        ];
        assert!(positive.iter().all(|v| v.is_finite() && *v > 0.0), "the shelf's depths and widths are positive and finite: {p:?}");
        p.islands.check();
        p.dry.check();
        assert!(p.min_sea_m <= p.dry.depth_m, "the least water is not deeper than the deepest dry ground: {p:?}");
        assert!(p.break_depth_m < p.abyssal_depth_m, "the shelf break lies above the abyssal plain: {p:?}");
        assert!(
            p.break_depth_m < p.islands.basin_depth_m && p.islands.basin_depth_m <= p.abyssal_depth_m,
            "a basin between islands lies between the shelf break and the abyssal plain: {p:?}"
        );
        assert!(
            p.coast_lattice_cells.is_power_of_two() && (4..=4096).contains(&p.coast_lattice_cells),
            "the coast lattice has a power of two cells per face edge: {p:?}"
        );
        let ramps = [p.active_within_km, p.active_convergence];
        assert!(
            ramps.iter().all(|r| r.0.is_finite() && r.1.is_finite() && r.0 < r.1),
            "every ramp of the shelf has two ordered edges: {p:?}"
        );
        p
    }

    /// The activity in `[0, 1]` of one plate margin `dist_km` away with the plates converging at `convergence` (the mask's units): 1 at a converging margin close by, 0 far from it or where
    /// the plates do not converge.
    pub fn margin_term(&self, dist_km: f64, convergence: f64) -> f64 {
        let (n0, n1) = self.active_within_km;
        let (c0, c1) = self.active_convergence;
        (1.0 - smoothstep(n0, n1, dist_km)) * smoothstep(c0, c1, convergence)
    }

    /// The shelf width in km for an active weight in `[0, 1]`: passive's at 0, active's at 1, a smooth blend between (no switch at a margin).
    pub fn width_km(&self, active: f64) -> f64 {
        let a = active.clamp(0.0, 1.0);
        self.passive_width_km + (self.active_width_km - self.passive_width_km) * a
    }

    /// The sea floor in metres (at most 0) at `x_km` from the coast, for a shelf of `width_km`: linear down the shelf to the break, then a smoothstep down the slope to the abyssal plain.
    /// Continuous, 0 at the coast, monotone non-increasing, and flat at the abyssal depth beyond the slope.
    pub fn floor_m(&self, x_km: f64, width_km: f64) -> f64 {
        let x = x_km.max(0.0);
        if x <= width_km {
            -self.break_depth_m * x / width_km
        } else {
            let t = smoothstep(0.0, 1.0, (x - width_km) / self.slope_width_km);
            -(self.break_depth_m + (self.abyssal_depth_m - self.break_depth_m) * t)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: GEN-118
    #[test]
    fn the_earth_preset_is_valid() {
        assert_eq!(ShelfProfile::new(ShelfProfile::earth()), ShelfProfile::earth());
    }
}
