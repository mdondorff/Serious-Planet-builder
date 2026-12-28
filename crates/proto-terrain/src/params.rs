//! Single place for all prototype parameters and per-stage switches (HR5, HR6).

/// Per-stage switches. All `false` reproduces today's unmodified chain (control).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StageSwitches {
    /// Step 2: evaluate `inputs.base(d)` finely (102 m direct + area-averaged coarse) instead of 611 m point lattice.
    pub fine_base: bool,
    /// Step 3+: water plan before erosion (exits + basin crossing).
    pub water_plan: bool,
    /// Step 3+: Voronoi irregular mesh erosion at 814 m + 204 m (Approach C: K7 removed).
    pub mesh_erosion: bool,
    /// Step 3+: fix >=50 km^2 river beds from 814 m down into 204 m (E4).
    pub fixed_rivers: bool,
    /// Step 4+ (L13): compare 814 m rivers against true 204 m ground, never fix beds inside hollows or raise ground into dykes.
    pub l13_hollows: bool,
    /// Step 5+: pre-erosion & post-erosion lakes with downstream-to-upstream mesh outlets.
    pub lakes: bool,
    /// Step 6+: analytical valleys, banks, and beds from smooth river curves (KR3).
    pub analytical_valleys: bool,
    /// Step 7+: migrating rivers carving broad valley floors.
    pub meanders: bool,
    /// Step 8+: fine sub-cell channel carving down to 5 m on 1-2 m crops.
    pub fine_channels: bool,
}

impl StageSwitches {
    pub fn is_control(&self) -> bool {
        *self == Self::default()
    }

    pub fn label(&self) -> String {
        let mut on = Vec::new();
        if self.fine_base {
            on.push("fine_base");
        }
        if self.water_plan {
            on.push("water_plan");
        }
        if self.mesh_erosion {
            on.push("mesh_c");
        }
        if self.fixed_rivers {
            on.push("fixed_riv");
        }
        if self.l13_hollows {
            on.push("l13");
        }
        if self.lakes {
            on.push("lakes");
        }
        if self.analytical_valleys {
            on.push("valleys");
        }
        if self.meanders {
            on.push("meanders");
        }
        if self.fine_channels {
            on.push("fine_ch");
        }
        if on.is_empty() {
            "control".to_string()
        } else {
            on.join("+")
        }
    }
}

/// Parameters for one Voronoi erosion level (spec v3 §2.5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshLevelParams {
    pub rounds: usize,
    pub steps: usize,
    pub k_dt: f64,
    pub mfd_p: f64,
    pub diff_kappa: f64,
    pub ridge_slope: f64,
    pub breach_max_m: f64,
    pub breach_slope: f64,
    /// Cap drainage area on finer incise-only levels (0.0 = uncapped).
    pub max_area_m2: f64,
    /// Incise-only (no tectonic uplift) on finer levels.
    pub incise_only: bool,
}

/// All tunable prototype parameters in one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// Regional solve margin in 814 m cells (production: 200; lab: 320).
    pub margin: usize,
    /// Worker thread count (must not affect any output bit; D1).
    pub threads: usize,
    /// Stage switches.
    pub switches: StageSwitches,
    /// River area threshold for metrics A2/A3/W1 (m^2). Spec 1.5: 200 km^2.
    pub metric_river_min_m2: f64,
    /// Uphill river tolerance at 102 m scale (m). Spec 2.6 N4: 5 m.
    pub uphill_tol_m: f64,
    /// Blocked land depression threshold (m). Spec 1.5 W2: 5 m.
    pub blocked_tol_m: f64,
    /// Straight-river corridor half-width (m). Spec 1.5 A2: 250 m.
    pub straight_tol_m: f64,
    /// Fixed river bed threshold in finer levels (m^2). Spec 2.5 E4: 50 km^2.
    pub fixed_river_min_m2: f64,
    /// Near-river floor full protection half-width (m). Spec 2.5 E4: ~3 cells of 102 m.
    pub river_floor_full_m: f64,
    /// Near-river floor smooth fade outer radius (m). Spec 2.5 E4: ~8 cells of 102 m.
    pub river_floor_fade_m: f64,
    /// Overlap margin around each 204 m box in 204 m cells (~10.2 km = 50 cells of 204 m; spec v3 2.11).
    pub margin_204_cells: usize,
    /// Wendland C2 MLS read radius (in coarse cells) for 814 -> 204 broad transfer (spec v3 E5: 4.0).
    pub mls_r_814_to_204: f64,
    /// Wendland C2 MLS read radius (in 204 m cells) for 204 -> 102 transfer (spec v3 E7: 2.4).
    pub mls_r_204_to_102: f64,
    /// 814 m Voronoi erosion parameters (spec v3 §2.5).
    pub mesh_814: MeshLevelParams,
    /// 204 m Voronoi erosion parameters (spec v3 §2.5 Approach C).
    pub mesh_204: MeshLevelParams,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            margin: 200,
            threads: 4,
            switches: StageSwitches::default(),
            metric_river_min_m2: 200.0e6,
            uphill_tol_m: 5.0,
            blocked_tol_m: 5.0,
            straight_tol_m: 250.0,
            fixed_river_min_m2: 300.0e6,
            river_floor_full_m: 306.0,
            river_floor_fade_m: 816.0,
            margin_204_cells: 74, // ~15.1 km (Spec v14 Rule 45: 15 km overlap)
            mls_r_814_to_204: 4.0,
            mls_r_204_to_102: 2.4,
            mesh_814: MeshLevelParams {
                rounds: 4,
                steps: 5,
                k_dt: 0.05,
                mfd_p: 1.25,
                diff_kappa: 0.05,
                ridge_slope: 0.14,
                breach_max_m: 500.0,
                breach_slope: 1.0e-3,
                max_area_m2: 0.0,
                incise_only: false,
            },
            mesh_204: MeshLevelParams {
                rounds: 4,
                steps: 3,
                k_dt: 0.05,
                mfd_p: 1.30,
                diff_kappa: 0.032,
                ridge_slope: 0.14,
                breach_max_m: 140.0,
                breach_slope: 2.0e-4,
                max_area_m2: 300.0e6,
                incise_only: true,
            },
        }
    }
}

impl Params {
    pub fn summary_lines(&self) -> Vec<String> {
        vec![
            format!("switches={}", self.switches.label()),
            format!("margin={}", self.margin),
            format!("metric_river_min_km2={:.1}", self.metric_river_min_m2 / 1.0e6),
            format!("uphill_tol_m={:.2}", self.uphill_tol_m),
            format!("blocked_tol_m={:.2}", self.blocked_tol_m),
            format!("straight_tol_m={:.1}", self.straight_tol_m),
            format!("fixed_river_min_km2={:.1}", self.fixed_river_min_m2 / 1.0e6),
            format!("mls_r_814_204={:.2}", self.mls_r_814_to_204),
            format!("mls_r_204_102={:.2}", self.mls_r_204_to_102),
            format!(
                "mesh_814={}x{} k_dt={} mfd_p={} diff={} breach={}/{:.1e}",
                self.mesh_814.rounds,
                self.mesh_814.steps,
                self.mesh_814.k_dt,
                self.mesh_814.mfd_p,
                self.mesh_814.diff_kappa,
                self.mesh_814.breach_max_m,
                self.mesh_814.breach_slope
            ),
            format!(
                "mesh_204={}x{} k_dt={} mfd_p={} diff={} breach={}/{:.1e}",
                self.mesh_204.rounds,
                self.mesh_204.steps,
                self.mesh_204.k_dt,
                self.mesh_204.mfd_p,
                self.mesh_204.diff_kappa,
                self.mesh_204.breach_max_m,
                self.mesh_204.breach_slope
            ),
        ]
    }
}
