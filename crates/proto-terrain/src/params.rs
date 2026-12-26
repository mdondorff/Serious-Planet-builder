//! Single place for all prototype parameters and per-stage switches (HR5, HR6).

/// Per-stage switches. All `false` reproduces today's unmodified chain (control).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StageSwitches {
    /// Step 2: evaluate `inputs.base(d)` finely (102 m direct + area-averaged coarse) instead of 611 m point lattice.
    pub fine_base: bool,
    /// Step 3+: water plan before erosion (coarse exits + basin crossing).
    pub water_plan: bool,
    /// Step 3+: Voronoi irregular mesh erosion at 814 m.
    pub mesh_erosion: bool,
    /// Optional 204 m intermediate Voronoi erosion level.
    pub mesh_204: bool,
    /// Step 4+: pre-erosion lakes with downstream-to-upstream mesh outlets.
    pub lakes: bool,
    /// Step 5+: fix >=50 km^2 river beds through K7 + near-river floor protection.
    pub fixed_rivers_k7: bool,
    /// Step 6+: migrating rivers carving broad valley floors.
    pub meanders: bool,
    /// Step 7+: fine sub-cell channel carving down to 5 m on 1-2 m crops.
    pub fine_channels: bool,
}

impl StageSwitches {
    #[allow(dead_code)]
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
            on.push("mesh_814");
        }
        if self.mesh_204 {
            on.push("mesh_204");
        }
        if self.lakes {
            on.push("lakes");
        }
        if self.fixed_rivers_k7 {
            on.push("fixed_k7");
        }
        if self.meanders {
            on.push("meanders");
        }
        if self.fine_channels {
            on.push("fine_channels");
        }
        if on.is_empty() {
            "control".to_string()
        } else {
            on.join("+")
        }
    }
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
            fixed_river_min_m2: 50.0e6,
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
        ]
    }
}
