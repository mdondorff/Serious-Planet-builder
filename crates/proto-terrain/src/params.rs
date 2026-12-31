//! Single place for all prototype parameters and per-stage switches (HR5, HR6).

/// Per-stage switches. All `false` reproduces today's unmodified chain (control).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StageSwitches {
    /// Step 2: evaluate `inputs.base(d)` finely (102 m direct + area-averaged coarse) instead of 611 m point lattice.
    pub fine_base: bool,
    /// Step 4 (Rule 10): real border exit levels from one global coarse route over the whole planet.
    pub real_exits: bool,
    /// Step 4 (Rule 11): mesh-only least-effort basin crossings before erosion (max cut 150 m).
    pub basin_crossings: bool,
    /// Step 3+: Voronoi irregular mesh erosion at 814 m + 204 m (Approach C: K7 removed).
    pub mesh_erosion: bool,
    /// Step 3+: fix >=300 km^2 river beds from 814 m down into 204 m (Rule 25).
    pub fixed_rivers: bool,
    /// Step 4+ (Rules 18, 25): compare 814 m rivers against true 204 m ground, never fix beds inside hollows or raise ground into dykes.
    pub l13_hollows: bool,
    /// Step 5+: pre-erosion & post-erosion lakes with downstream-to-upstream mesh outlets.
    pub lakes: bool,
    /// Step 6.1 (Rule 29): smooth >=300 km^2 river courses (6 passes of 1/4, 1/2, 1/4) and shift 814->204 ground with them.
    pub smooth_courses: bool,
    /// Step 6+: analytical valleys, banks, and beds from smooth river curves (Rule 33).
    pub analytical_valleys: bool,
    /// Step 7+: migrating rivers carving broad valley floors (Rule 29).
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
        if self.real_exits {
            on.push("exits");
        }
        if self.basin_crossings {
            on.push("cross");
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
        if self.smooth_courses {
            on.push("smooth");
        }
        if self.analytical_valleys {
            on.push("valleys");
        }
        if self.meanders {
            on.push("bends");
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
    /// Water-fade area scale A0 in mean cells (Spec v15 Rule 23: 10 at 814 m, 16 at 204 m).
    pub diff_a0_cells: f64,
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
    /// Regional solve margin in 814 m cells (Spec v15 standard: 320; production check: 200).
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
    /// Fixed river bed threshold in finer levels (m^2). Spec v15 Rule 25: 300 km^2.
    pub fixed_river_min_m2: f64,
    /// Near-river floor full protection half-width (m). Spec v15: ~3 cells of 102 m.
    pub river_floor_full_m: f64,
    /// Near-river floor smooth fade outer radius (m). Spec v15: ~8 cells of 102 m.
    pub river_floor_fade_m: f64,
    /// Overlap margin around each 204 m box in 204 m cells (Spec v15 Rule 45: 15 km = 74 cells of 204 m).
    pub margin_204_cells: usize,
    /// Wendland C2 MLS read radius (in coarse cells) for 814 -> 204 broad transfer (Spec v15: 4.0).
    pub mls_r_814_to_204: f64,
    /// Wendland C2 MLS read radius (in 204 m cells) for 204 -> 102 transfer (Spec v15: 2.4).
    pub mls_r_204_to_102: f64,
    /// Max cut depth for pre-erosion mesh basin crossings (Spec v15 Rule 11: 150 m).
    pub basin_cross_max_m: f64,
    /// Pre-erosion lake sediment age (m worn off upstream catchment; Spec v18 Rule 17 trial: 0.2 m).
    pub lake_age_pre_m: f64,
    /// Post-erosion lake sediment age (m worn off upstream catchment; Spec v18 Rule 17 owner: 1.0 m).
    pub lake_age_post_m: f64,
    /// Minimum post-erosion hollow area to become a lake (km^2; Spec v18 starting value: 0.5 km^2).
    pub lake_min_area_km2: f64,
    /// Maximum lake area cap (km^2; Rule 22 world setting).
    pub lake_max_area_km2: f64,
    /// Minimum hollow depth to become a lake (m; Spec v18 starting value: 5.0 m).
    pub lake_min_depth_m: f64,
    /// Open-water evaporation multiplier (Rule 22 world setting; 1.0 = physical PET - (P - r)).
    pub lake_evap_scale: f64,
    /// Pre-erosion outlet resistance multiplier (Rule 22 world setting; higher keeps more pre-erosion lakes).
    pub lake_outlet_resistance: f64,
    /// Rule 19 valley fill sideways rise slope (Spec v18 starting value: 0.004 = 0.4%).
    pub lake_fill_side_slope: f64,
    /// Rule 19 valley fill along-river rise slope (Spec v18 starting value: 0.0008 = 0.08%).
    pub lake_fill_along_slope: f64,
    /// Rule 20 shaped-floor amplitude scale (0.0 turns shaped floors off; deferred until genuine side-valley fans).
    pub lake_floor_shape_scale: f64,
    /// Enable named pre-erosion planning filters on 814 m (false = pure lake_min_area/depth ablation, Check C).
    pub use_pre_lake_limits: bool,
    /// Pre-erosion endorheic (Closed/Dry) min basin area on 814 m (km^2).
    pub pre_lake_endorheic_min_area_km2: f64,
    /// Pre-erosion endorheic (Closed/Dry) min basin depth on 814 m (m).
    pub pre_lake_endorheic_min_depth_m: f64,
    /// Pre-erosion Open lake min area on 814 m (km^2).
    pub pre_lake_open_min_area_km2: f64,
    /// Pre-erosion Open lake min depth on 814 m (m; aligns with Rule 11 crossing depth).
    pub pre_lake_open_min_depth_m: f64,
    /// Pre-erosion Open lake max depth on 814 m (m).
    pub pre_lake_open_max_depth_m: f64,
    /// Pre-erosion Open lake min upstream catchment area on 814 m (km^2).
    pub pre_lake_open_min_upstream_km2: f64,
    /// Pre-erosion Open lake min upstream-to-lake area ratio on 814 m.
    pub pre_lake_open_min_up_ratio: f64,
    /// Rule 21 maximum allowed shore raise on 102 m store (m); higher raises are reported instead of building a dam (B2).
    pub lake_max_shore_raise_m: f64,
    /// Rule 29 smooth courses: number of synchronous [1/4, 1/2, 1/4] passes (Spec v18: 6).
    pub smooth_course_passes: usize,
    /// Rule 29 smooth courses: ground-shift fade sigma in 814 m cells (Spec v18: 2.5).
    pub smooth_course_sigma_cells: f64,
    /// Rule 29 smooth courses: IDW softening constant c0 in 814 m cells^2 (lab: 0.3).
    pub smooth_course_c0: f64,
    /// Rule 29 bends: minimum channel width eligible for meandering (m; Spec v19: ~12 m).
    pub bend_min_width_m: f64,
    /// Rule 29 bends: initial course smoothing length (m; Spec v19 starting value: 480 m).
    pub bend_smooth_m: f64,
    /// Rule 29 bends: upstream curvature memory decay in channel widths (Spec v19 starting value: 1.4).
    pub bend_upstream_fade_w: f64,
    /// Rule 29 bends: simulated migration steps (Spec v20 owner-approved default: 500).
    pub bend_steps: usize,
    /// Rule 29 bends: maximum meander belt half-width in channel widths each side (Spec v20 starting value: 5.0).
    pub bend_max_belt_w: f64,
    /// Rule 29 bends: bank/floor transition blend distance along the valley (m; Spec v20 starting value: 2000 m).
    pub bend_bank_blend_m: f64,
    /// Rule 29/31 bends: bank-to-bank self-contact cutoff threshold in channel widths (Spec v20 starting value: 1.3).
    pub bend_cutoff_bank_w: f64,
    /// Rule 38 bends: rock/erodibility influence strength (0.0 = uniform factor 1, 1.0 = full physical lithology driver).
    pub bend_rock_strength: f64,
    /// Rule 5/29 bends: uneven bank resistance strength (clay plugs, fresh bars, fans, residual planet-seeded noise; 0.0 = off).
    pub bend_bank_patch_strength: f64,
    /// Rule 29 bends: dimensionless lateral migration rate per step.
    pub bend_mig_rate: f64,
    /// Rule 28 river network minimum drainage area (m^2; Spec v20: 50 km^2).
    pub river_net_min_area_m2: f64,
    /// Rule 30 river valley-bottom fit maximum lateral shift (m; Spec v20: 460 m).
    pub river_fit_max_shift_m: f64,
    /// Rule 33 analytical valley wall search reach (m; Rule 1 weight uses 2500 m).
    pub valley_reach_m: f64,
    /// Rule 33 analytical valley wall slope for river valleys (m/m; 0.45 ~= 24.2 deg).
    pub valley_wall_slope: f64,
    /// Rule 33 valley foot rounding radius for river valleys (m; Spec v20: 30 m each side).
    pub valley_foot_round_m: f64,
    /// Rule 33 broad meander-floor edge slope in the 102 m store (Spec v20 A4: 0.10).
    pub belt_wall_slope: f64,
    /// Rule 33 broad meander-floor edge rounding radius in the 102 m store (Spec v20 A4: 150 m).
    pub belt_wall_round_m: f64,
    /// 814 m Voronoi erosion parameters (Spec v20 Rule 23).
    pub mesh_814: MeshLevelParams,
    /// 204 m Voronoi erosion parameters (Spec v20 Rule 23).
    pub mesh_204: MeshLevelParams,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            margin: 320,
            threads: 4,
            switches: StageSwitches::default(),
            metric_river_min_m2: 200.0e6,
            uphill_tol_m: 5.0,
            blocked_tol_m: 5.0,
            straight_tol_m: 250.0,
            fixed_river_min_m2: 300.0e6,
            river_floor_full_m: 306.0,
            river_floor_fade_m: 816.0,
            margin_204_cells: 74, // ~15.1 km (Spec v20 Rule 45: 15 km overlap)
            mls_r_814_to_204: 4.0,
            mls_r_204_to_102: 2.4,
            basin_cross_max_m: 150.0,
            lake_age_pre_m: 0.2,
            lake_age_post_m: 1.0,
            lake_min_area_km2: 0.5,
            lake_max_area_km2: 2500.0,
            lake_min_depth_m: 5.0,
            lake_evap_scale: 1.0,
            lake_outlet_resistance: 1.0,
            lake_fill_side_slope: 0.004,
            lake_fill_along_slope: 0.0008,
            lake_floor_shape_scale: 1.0,
            use_pre_lake_limits: true,
            pre_lake_endorheic_min_area_km2: 15.0,
            pre_lake_endorheic_min_depth_m: 12.0,
            pre_lake_open_min_area_km2: 40.0,
            pre_lake_open_min_depth_m: 150.0,
            pre_lake_open_max_depth_m: 250.0,
            pre_lake_open_min_upstream_km2: 250.0,
            pre_lake_open_min_up_ratio: 3.0,
            lake_max_shore_raise_m: 15.0,
            smooth_course_passes: 6,
            smooth_course_sigma_cells: 2.5,
            smooth_course_c0: 0.3,
            bend_min_width_m: 12.0,
            bend_smooth_m: 480.0,
            bend_upstream_fade_w: 1.4,
            bend_steps: 500,
            bend_max_belt_w: 5.0,
            bend_bank_blend_m: 2000.0,
            bend_cutoff_bank_w: 1.3,
            bend_rock_strength: 1.0,
            bend_bank_patch_strength: 1.0,
            bend_mig_rate: 0.24,
            river_net_min_area_m2: 50.0e6,
            river_fit_max_shift_m: 460.0,
            valley_reach_m: 800.0,
            valley_wall_slope: 0.45,
            valley_foot_round_m: 30.0,
            belt_wall_slope: 0.10,
            belt_wall_round_m: 150.0,
            mesh_814: MeshLevelParams {
                rounds: 4,
                steps: 5,
                k_dt: 0.05,
                mfd_p: 1.25,
                diff_kappa: 0.05,
                diff_a0_cells: 10.0,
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
                diff_a0_cells: 16.0,
                ridge_slope: 0.14,
                breach_max_m: 140.0,
                breach_slope: 2.0e-4,
                // Spec v18 Rule 25: 120 mean 204 m cells (~4.98 km^2), independent of fixed_river_min_m2 (300 km^2)
                max_area_m2: {
                    let dx_204 = 2.0 * planet_cache::window_reads::CELL_M;
                    120.0 * dx_204 * dx_204
                },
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
                "mesh_814={}x{} k_dt={} mfd_p={} diff={} breach={}/{:.1e} max_area_km2={:.2}",
                self.mesh_814.rounds,
                self.mesh_814.steps,
                self.mesh_814.k_dt,
                self.mesh_814.mfd_p,
                self.mesh_814.diff_kappa,
                self.mesh_814.breach_max_m,
                self.mesh_814.breach_slope,
                self.mesh_814.max_area_m2 * 1.0e-6
            ),
            format!(
                "mesh_204={}x{} k_dt={} mfd_p={} diff={} breach={}/{:.1e} max_area_km2={:.2}",
                self.mesh_204.rounds,
                self.mesh_204.steps,
                self.mesh_204.k_dt,
                self.mesh_204.mfd_p,
                self.mesh_204.diff_kappa,
                self.mesh_204.breach_max_m,
                self.mesh_204.breach_slope,
                self.mesh_204.max_area_m2 * 1.0e-6
            ),
        ]
    }
}
