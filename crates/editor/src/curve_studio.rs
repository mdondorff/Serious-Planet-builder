//! Pure-CPU trapezoid curve studio model (`WDEF-021` `SurfaceMaterialTable` and `WDEF-023`
//! `ReliefTable`, `GEN-221`, `GEN-232`): interactive trapezoid editing with validation and rollback,
//! 1D driver sweeps with dead-zone detection, fast `< 1 ms` 2D synthetic blend swatches, and
//! canonical TOML export.
//!
//! Uses exact `f64` trapezoid arithmetic reusing [`crate::material_probe::{evaluate_trapezoid, MaterialProbe}`],
//! integer multiplication for `blend_power` in `1..=4`, and `libm::round` for deterministic
//! quantization (`CON-11`, `CON-14`).

use std::fmt::Write as _;

use planet_world_def::region::SURFACE_TYPES;
use planet_world_def::relief::{driver_names, Basis, Method, NoiseTerms, ReliefTable, StampTerms, Trapezoid, NODE_DRIVERS, POINT_DRIVERS};
use planet_world_def::surface_material::{Entry, Response, SurfaceMaterialTable, SurfaceTypeRule, BREAKUP_CHANNEL, DRIVER_CHANNELS};
use planet_world_def::BodyId;

use crate::material_probe::{evaluate_trapezoid, MaterialProbe};

/// Number of canonical surface-material driver channels (`WDEF-021`, `GEN-221`).
pub const MATERIAL_AXIS_COUNT: usize = 11;
/// Number of canonical relief driver channels (`WDEF-023`, `GEN-231`).
pub const RELIEF_AXIS_COUNT: usize = 11;

const _: () = assert!(DRIVER_CHANNELS.len() == MATERIAL_AXIS_COUNT);
const _: () = assert!(POINT_DRIVERS.len() + NODE_DRIVERS.len() == RELIEF_AXIS_COUNT);

/// Maximum width or height accepted by [`MaterialCurveStudio::swatch_2d`] and [`ReliefCurveStudio::swatch_2d`].
const MAX_SWATCH_DIM: usize = 256;
/// Neutral fallback RGB used by [`ReliefCurveStudio::swatch_2d`] if a caller supplies fewer palette colors than recipes.
const DEFAULT_RELIEF_COLOR: [f32; 3] = [0.5, 0.5, 0.5];

/// Metadata and sensible authoring defaults for one driver axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriverAxisSpec {
    pub index: usize,
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub default_range: [f64; 2],
    pub default_value: f64,
}

const MATERIAL_AXES: [DriverAxisSpec; MATERIAL_AXIS_COUNT] = [
    DriverAxisSpec { index: 0, key: "slope_cos", label: "Slope (cos)", unit: "", default_range: [0.0, 1.0], default_value: 0.95 },
    DriverAxisSpec { index: 1, key: "height_m", label: "Height", unit: "m", default_range: [-2000.0, 6000.0], default_value: 400.0 },
    DriverAxisSpec { index: 2, key: "liquid_depth_m", label: "Liquid depth", unit: "m", default_range: [0.0, 20.0], default_value: 0.0 },
    DriverAxisSpec { index: 3, key: "temperature_c", label: "Temperature", unit: "°C", default_range: [-30.0, 40.0], default_value: 12.0 },
    DriverAxisSpec {
        index: 4,
        key: "precipitation_mm",
        label: "Precipitation",
        unit: "mm/yr",
        default_range: [0.0, 3000.0],
        default_value: 800.0,
    },
    DriverAxisSpec { index: 5, key: "soil_depth_m", label: "Soil depth", unit: "m", default_range: [0.0, 3.0], default_value: 0.5 },
    DriverAxisSpec { index: 6, key: "moisture", label: "Moisture", unit: "", default_range: [0.0, 1.0], default_value: 0.4 },
    DriverAxisSpec { index: 7, key: "insolation", label: "Insolation", unit: "", default_range: [0.0, 1.0], default_value: 0.6 },
    DriverAxisSpec { index: 8, key: "fill_depth_m", label: "Fill depth", unit: "m", default_range: [0.0, 5.0], default_value: 0.0 },
    DriverAxisSpec { index: 9, key: "erosion_depth_m", label: "Erosion depth", unit: "m", default_range: [0.0, 5.0], default_value: 0.0 },
    DriverAxisSpec { index: 10, key: "breakup", label: "Break-up", unit: "", default_range: [0.0, 1.0], default_value: 0.5 },
];

const RELIEF_AXES: [DriverAxisSpec; RELIEF_AXIS_COUNT] = [
    DriverAxisSpec { index: 0, key: "slope_deg", label: "Slope", unit: "°", default_range: [0.0, 75.0], default_value: 15.0 },
    DriverAxisSpec { index: 1, key: "curvature", label: "Curvature", unit: "", default_range: [-1.0, 1.0], default_value: 0.0 },
    DriverAxisSpec {
        index: 2,
        key: "height_over_sea_m",
        label: "Height over sea",
        unit: "m",
        default_range: [-500.0, 5000.0],
        default_value: 500.0,
    },
    DriverAxisSpec { index: 3, key: "temperature_c", label: "Temperature", unit: "°C", default_range: [-30.0, 40.0], default_value: 10.0 },
    DriverAxisSpec {
        index: 4,
        key: "precipitation_mm",
        label: "Precipitation",
        unit: "mm/yr",
        default_range: [0.0, 3000.0],
        default_value: 800.0,
    },
    DriverAxisSpec { index: 5, key: "hardness", label: "Hardness", unit: "", default_range: [0.0, 1.0], default_value: 0.5 },
    DriverAxisSpec { index: 6, key: "soil_depth_m", label: "Soil depth", unit: "m", default_range: [0.0, 3.0], default_value: 0.4 },
    DriverAxisSpec { index: 7, key: "moisture", label: "Moisture", unit: "", default_range: [0.0, 1.0], default_value: 0.4 },
    DriverAxisSpec { index: 8, key: "erosion_depth_m", label: "Erosion depth", unit: "m", default_range: [0.0, 5.0], default_value: 0.0 },
    DriverAxisSpec { index: 9, key: "fill_depth_m", label: "Fill depth", unit: "m", default_range: [0.0, 5.0], default_value: 0.0 },
    DriverAxisSpec { index: 10, key: "node_noise", label: "Node noise", unit: "", default_range: [0.0, 1.0], default_value: 0.5 },
];

/// Returns authoring metadata and default sweep range for surface-material driver `channel`.
pub fn material_axis_spec(channel: usize) -> Option<DriverAxisSpec> {
    MATERIAL_AXES.get(channel).copied()
}

/// Neutral baseline 11-channel driver vector for surface-material curve sweeps and swatches.
pub fn default_material_drivers() -> [f64; MATERIAL_AXIS_COUNT] {
    let mut out = [0.0; MATERIAL_AXIS_COUNT];
    for (dst, spec) in out.iter_mut().zip(MATERIAL_AXES.iter()) {
        *dst = spec.default_value;
    }
    out
}

/// Returns authoring metadata and default sweep range for relief driver `index`.
pub fn relief_axis_spec(index: usize) -> Option<DriverAxisSpec> {
    RELIEF_AXES.get(index).copied()
}

/// Returns the canonical `0..11` index of a `WDEF-023` relief driver name.
pub fn relief_axis_index(name: &str) -> Option<usize> {
    RELIEF_AXES.iter().position(|spec| spec.key == name)
}

/// Neutral baseline 11-channel driver vector for relief curve sweeps and swatches.
pub fn default_relief_drivers() -> [f64; RELIEF_AXIS_COUNT] {
    let mut out = [0.0; RELIEF_AXIS_COUNT];
    for (dst, spec) in out.iter_mut().zip(RELIEF_AXES.iter()) {
        *dst = spec.default_value;
    }
    out
}

fn clean_zero(v: f64) -> f64 {
    if v == 0.0 {
        0.0
    } else {
        v
    }
}

fn quantize_channel(v: f64) -> u8 {
    let clamped = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
    libm::round(clamped * 255.0) as u8
}

fn validate_range(label: &str, range: [f64; 2]) -> Result<(), String> {
    if !range[0].is_finite() || !range[1].is_finite() {
        return Err(format!("{label} range {:?} must be finite", range));
    }
    if range[0] >= range[1] {
        return Err(format!("{label} range {:?} must be strictly increasing", range));
    }
    Ok(())
}

fn validate_drivers(drivers: &[f64; 11]) -> Result<(), String> {
    if let Some((idx, v)) = drivers.iter().enumerate().find(|(_, v)| !v.is_finite()) {
        return Err(format!("driver channel {idx} has non-finite value {v}"));
    }
    Ok(())
}

fn validate_sweep_args(
    axis: usize,
    axis_count: usize,
    range: [f64; 2],
    samples: usize,
    base_drivers: &[f64; 11],
    dead_zone_threshold: f64,
) -> Result<(), String> {
    if axis >= axis_count {
        return Err(format!("axis index {axis} is out of range (expected < {axis_count})"));
    }
    validate_range("sweep", range)?;
    if samples < 2 {
        return Err(format!("samples must be at least 2, got {samples}"));
    }
    validate_drivers(base_drivers)?;
    if !dead_zone_threshold.is_finite() || dead_zone_threshold <= 0.0 || dead_zone_threshold > 1.0 {
        return Err(format!("dead_zone_threshold must lie in (0.0, 1.0], got {dead_zone_threshold}"));
    }
    Ok(())
}

fn validate_swatch_args(
    x: (usize, [f64; 2]),
    y: (usize, [f64; 2]),
    width: usize,
    height: usize,
    axis_count: usize,
    base_drivers: &[f64; 11],
) -> Result<(), String> {
    let (x_axis, x_range) = x;
    let (y_axis, y_range) = y;
    if x_axis >= axis_count {
        return Err(format!("x axis index {x_axis} is out of range (expected < {axis_count})"));
    }
    if y_axis >= axis_count {
        return Err(format!("y axis index {y_axis} is out of range (expected < {axis_count})"));
    }
    validate_range("x", x_range)?;
    validate_range("y", y_range)?;
    if !(1..=MAX_SWATCH_DIM).contains(&width) {
        return Err(format!("swatch width must be in 1..={MAX_SWATCH_DIM}, got {width}"));
    }
    if !(1..=MAX_SWATCH_DIM).contains(&height) {
        return Err(format!("swatch height must be in 1..={MAX_SWATCH_DIM}, got {height}"));
    }
    validate_drivers(base_drivers)?;
    Ok(())
}

fn sample_axis(range: [f64; 2], index: usize, count: usize) -> f64 {
    if count <= 1 {
        return clean_zero(0.5 * (range[0] + range[1]));
    }
    if index == 0 {
        return clean_zero(range[0]);
    }
    if index + 1 == count {
        return clean_zero(range[1]);
    }
    let t = index as f64 / (count - 1) as f64;
    clean_zero(range[0] + (range[1] - range[0]) * t)
}

fn detect_dead_zones(x_values: &[f64], fallback_weights: &[f64], threshold: f64) -> Vec<DeadZone> {
    let mut zones = Vec::new();
    let mut active: Option<DeadZone> = None;
    for (&x, &fw) in x_values.iter().zip(fallback_weights.iter()) {
        if fw >= threshold {
            match &mut active {
                Some(zone) => {
                    zone.end_x = x;
                    if fw > zone.max_fallback {
                        zone.max_fallback = fw;
                    }
                }
                None => {
                    active = Some(DeadZone { start_x: x, end_x: x, max_fallback: fw });
                }
            }
        } else if let Some(zone) = active.take() {
            zones.push(zone);
        }
    }
    if let Some(zone) = active {
        zones.push(zone);
    }
    zones
}

fn pow_u32(x: f64, p: u32) -> f64 {
    match p {
        0 => 1.0,
        1 => x,
        2 => x * x,
        3 => x * x * x,
        4 => {
            let x2 = x * x;
            x2 * x2
        }
        _ => {
            let mut acc = 1.0;
            for _ in 0..p {
                acc *= x;
            }
            acc
        }
    }
}

/// Which entry list in a [`SurfaceMaterialTable`] an edit targets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialListKind {
    Substrate,
    Overlay,
}

/// One material's evaluated weight curve across a 1D driver sweep.
#[derive(Clone, Debug, PartialEq)]
pub struct CurveSeries {
    pub id: u16,
    pub name: String,
    pub is_fallback: bool,
    pub is_overlay: bool,
    pub weights: Vec<f64>,
}

/// Contiguous sweep interval where fallback weight reaches or exceeds `dead_zone_threshold`.
#[derive(Clone, Debug, PartialEq)]
pub struct DeadZone {
    pub start_x: f64,
    pub end_x: f64,
    pub max_fallback: f64,
}

/// 1D driver sweep over a [`SurfaceMaterialTable`].
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialSweep {
    pub channel: usize,
    pub x_values: Vec<f64>,
    pub series: Vec<CurveSeries>,
    pub dead_zones: Vec<DeadZone>,
    pub fallback_id: u16,
}

/// 2D synthetic blend swatch (row-major `y` in `0..height`, `x` in `0..width`).
#[derive(Clone, Debug, PartialEq)]
pub struct Swatch2D {
    pub x_channel: usize,
    pub y_channel: usize,
    pub x_range: [f64; 2],
    pub y_range: [f64; 2],
    pub width: usize,
    pub height: usize,
    pub dominant_ids: Vec<u16>,
    pub rgb: Vec<[u8; 3]>,
}

/// One material's before-vs-after weight change under a region `SurfaceTypeRule` (`WDEF-021`).
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialWeightDelta {
    pub id: u16,
    pub name: String,
    pub before: f64,
    pub after: f64,
    pub delta: f64,
}

/// Before-vs-after material probe delta produced by applying one region surface-type rule (`WDEF-021`).
#[derive(Clone, Debug, PartialEq)]
pub struct RuleProbeDelta {
    pub surface_type: usize,
    pub surface_type_name: &'static str,
    pub before_dominant_id: u16,
    pub before_dominant_name: String,
    pub after_dominant_id: u16,
    pub after_dominant_name: String,
    pub rows: Vec<MaterialWeightDelta>,
}

/// Pure-CPU stateful trapezoid curve studio over a body's [`SurfaceMaterialTable`] (`WDEF-021`).
#[derive(Clone, Debug)]
pub struct MaterialCurveStudio {
    baseline: SurfaceMaterialTable,
    current: SurfaceMaterialTable,
    dirty: bool,
}

impl MaterialCurveStudio {
    /// Creates a new studio initialized from `table` with `dirty = false`.
    pub fn new(table: SurfaceMaterialTable) -> Self {
        Self { baseline: table.clone(), current: table, dirty: false }
    }

    pub fn table(&self) -> &SurfaceMaterialTable {
        &self.current
    }

    pub fn baseline(&self) -> &SurfaceMaterialTable {
        &self.baseline
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Replaces both baseline and current tables after an external reload, clearing `dirty`.
    pub fn sync_external(&mut self, table: SurfaceMaterialTable) {
        self.baseline = table.clone();
        self.current = table;
        self.dirty = false;
    }

    /// Restores the baseline table and clears `dirty`.
    pub fn reset(&mut self) {
        self.current = self.baseline.clone();
        self.dirty = false;
    }

    /// Replaces the active table after validating `WDEF-021` invariants, preserving `baseline`
    /// and updating `dirty` (used by Material CRUD and Undo / Redo).
    pub fn replace_table(&mut self, table: SurfaceMaterialTable) -> Result<(), String> {
        self.commit_candidate(table)
    }

    fn commit_candidate(&mut self, candidate: SurfaceMaterialTable) -> Result<(), String> {
        if let Some(why) = candidate.refusal() {
            return Err(why);
        }
        self.dirty = candidate != self.baseline;
        self.current = candidate;
        Ok(())
    }

    fn entry_mut(table: &mut SurfaceMaterialTable, kind: MaterialListKind, entry_idx: usize) -> Result<&mut Entry, String> {
        let (label, list) = match kind {
            MaterialListKind::Substrate => ("substrate", &mut table.substrates),
            MaterialListKind::Overlay => ("overlay", &mut table.overlays),
        };
        let len = list.len();
        list.get_mut(entry_idx).ok_or_else(|| format!("{label} index {entry_idx} is out of range (len {len})"))
    }

    /// Updates trapezoid corners `at` and `breakup` on an existing response, validating against
    /// `WDEF-021` (`SurfaceMaterialTable::refusal`) before committing.
    pub fn set_response(
        &mut self,
        kind: MaterialListKind,
        entry_idx: usize,
        response_idx: usize,
        at: [f64; 4],
        breakup: f64,
    ) -> Result<(), String> {
        if at.iter().any(|x| x.is_nan()) {
            return Err("trapezoid corners must not contain NaN".to_string());
        }
        if breakup.is_nan() {
            return Err("break-up amplitude must not be NaN".to_string());
        }
        let mut candidate = self.current.clone();
        let entry = Self::entry_mut(&mut candidate, kind, entry_idx)?;
        let len = entry.responses.len();
        let resp =
            entry.responses.get_mut(response_idx).ok_or_else(|| format!("response index {response_idx} is out of range (len {len})"))?;
        resp.at = at.map(clean_zero);
        resp.breakup = clean_zero(breakup);
        self.commit_candidate(candidate)
    }

    /// Appends a new trapezoid response on `channel` to an entry, returning its index if valid.
    pub fn add_response(
        &mut self,
        kind: MaterialListKind,
        entry_idx: usize,
        channel: usize,
        at: [f64; 4],
        breakup: f64,
    ) -> Result<usize, String> {
        if channel >= DRIVER_CHANNELS.len() {
            return Err(format!("driver channel {channel} is out of range (expected < {})", DRIVER_CHANNELS.len()));
        }
        if at.iter().any(|x| x.is_nan()) {
            return Err("trapezoid corners must not contain NaN".to_string());
        }
        if breakup.is_nan() {
            return Err("break-up amplitude must not be NaN".to_string());
        }
        let mut candidate = self.current.clone();
        let entry = Self::entry_mut(&mut candidate, kind, entry_idx)?;
        entry.responses.push(Response { channel, at: at.map(clean_zero), breakup: clean_zero(breakup) });
        let new_idx = entry.responses.len() - 1;
        self.commit_candidate(candidate)?;
        Ok(new_idx)
    }

    /// Removes response `response_idx` from an entry, validating `WDEF-021` invariants before committing.
    pub fn remove_response(&mut self, kind: MaterialListKind, entry_idx: usize, response_idx: usize) -> Result<(), String> {
        let mut candidate = self.current.clone();
        let entry = Self::entry_mut(&mut candidate, kind, entry_idx)?;
        let len = entry.responses.len();
        if response_idx >= len {
            return Err(format!("response index {response_idx} is out of range (len {len})"));
        }
        entry.responses.remove(response_idx);
        self.commit_candidate(candidate)
    }

    /// Evaluates a 1D sweep over `channel` across `[range[0], range[1]]` using [`MaterialProbe::from_drivers`]
    /// for exact `GEN-221` parity and flags contiguous fallback dead zones.
    pub fn sweep_1d(
        &self,
        channel: usize,
        range: [f64; 2],
        samples: usize,
        base_drivers: &[f64; 11],
        surface_type: Option<usize>,
        dead_zone_threshold: f64,
    ) -> Result<MaterialSweep, String> {
        validate_sweep_args(channel, MATERIAL_AXIS_COUNT, range, samples, base_drivers, dead_zone_threshold)?;

        let mut series: Vec<CurveSeries> = self
            .current
            .materials
            .iter()
            .map(|(id, name)| CurveSeries {
                id: *id,
                name: name.clone(),
                is_fallback: *id == self.current.fallback,
                is_overlay: self.current.overlays.iter().any(|o| o.material == *id),
                weights: Vec::with_capacity(samples),
            })
            .collect();

        let mut x_values = Vec::with_capacity(samples);
        let mut fallback_weights = Vec::with_capacity(samples);

        for i in 0..samples {
            let x = sample_axis(range, i, samples);
            x_values.push(x);
            let mut drivers = *base_drivers;
            drivers[channel] = x;
            let probe = MaterialProbe::from_drivers(&self.current, drivers, surface_type);
            for s in &mut series {
                let w = probe.weights.iter().find(|r| r.id == s.id).map_or(0.0, |r| r.weight);
                s.weights.push(w);
            }
            fallback_weights.push(probe.fallback_weight);
        }

        let dead_zones = detect_dead_zones(&x_values, &fallback_weights, dead_zone_threshold);
        Ok(MaterialSweep { channel, x_values, series, dead_zones, fallback_id: self.current.fallback })
    }

    /// Evaluates a fast row-major 2D synthetic blend swatch over `(x_channel, y_channel)`.
    ///
    /// Matches [`MaterialProbe::from_drivers`] weight and dominant-id rules without per-pixel heap allocations.
    #[allow(clippy::too_many_arguments)]
    pub fn swatch_2d(
        &self,
        x_channel: usize,
        x_range: [f64; 2],
        y_channel: usize,
        y_range: [f64; 2],
        width: usize,
        height: usize,
        base_drivers: &[f64; 11],
        surface_type: Option<usize>,
        palette: &[(u16, [f32; 3])],
        fallback_rgb: [f32; 3],
    ) -> Result<Swatch2D, String> {
        validate_swatch_args((x_channel, x_range), (y_channel, y_range), width, height, MATERIAL_AXIS_COUNT, base_drivers)?;

        let table = &self.current;
        let rule = surface_type.and_then(|t| table.rules.get(&t));
        let mut biases = [0.0f64; MATERIAL_AXIS_COUNT];
        if let Some(r) = rule {
            for (&c, &b) in &r.bias {
                if c < MATERIAL_AXIS_COUNT {
                    biases[c] = b;
                }
            }
        }
        let scale_of = |m: u16| rule.and_then(|r| r.scale.get(&m)).copied().unwrap_or(1.0);
        let color_of = |id: u16| -> [f64; 3] {
            let c = palette.iter().find(|(pid, _)| *pid == id).map(|(_, rgb)| *rgb).unwrap_or(fallback_rgb);
            [f64::from(c[0]), f64::from(c[1]), f64::from(c[2])]
        };

        let sub_scales: Vec<f64> = table.substrates.iter().map(|e| scale_of(e.material)).collect();
        let sub_colors: Vec<[f64; 3]> = table.substrates.iter().map(|e| color_of(e.material)).collect();
        let ov_scales: Vec<f64> = table.overlays.iter().rev().map(|e| scale_of(e.material)).collect();
        let ov_colors: Vec<[f64; 3]> = table.overlays.iter().rev().map(|e| color_of(e.material)).collect();
        let fb_present = table.name(table.fallback).is_some() || !table.materials.is_empty();
        let fb_color = color_of(table.fallback);

        // Lowest unused material id, in case every weight is 0.0 on a degenerate table.
        let min_unused_id = table
            .materials
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| {
                *id != table.fallback
                    && !table.substrates.iter().any(|e| e.material == *id)
                    && !table.overlays.iter().any(|e| e.material == *id)
            })
            .min();

        let cells = width * height;
        let mut dominant_ids = Vec::with_capacity(cells);
        let mut rgb = Vec::with_capacity(cells);
        let mut sub_suits = vec![0.0f64; table.substrates.len()];

        for iy in 0..height {
            let y = sample_axis(y_range, iy, height);
            for ix in 0..width {
                let x = sample_axis(x_range, ix, width);
                let mut drivers = *base_drivers;
                drivers[y_channel] = y;
                drivers[x_channel] = x;
                let breakup = drivers[BREAKUP_CHANNEL];

                let mut s = 0.0;
                for (k, entry) in table.substrates.iter().enumerate() {
                    let mut prod = sub_scales[k];
                    for resp in &entry.responses {
                        let base = drivers.get(resp.channel).copied().unwrap_or(0.0);
                        let bias = biases.get(resp.channel).copied().unwrap_or(0.0);
                        let eff_x = base + bias + resp.breakup * (breakup - 0.5);
                        prod *= evaluate_trapezoid(resp.at, eff_x).0;
                    }
                    sub_suits[k] = prod;
                    s += prod;
                }
                let denom = s.max(1.0);

                let mut left = 1.0;
                let mut col = [0.0f64; 3];
                let mut best_id: Option<u16> = None;
                let mut best_weight: f64 = -1.0;

                let mut consider = |id: u16, weight: f64| {
                    let better = match best_id {
                        None => true,
                        Some(cur_id) => match weight.total_cmp(&best_weight) {
                            std::cmp::Ordering::Greater => true,
                            std::cmp::Ordering::Equal => id < cur_id,
                            std::cmp::Ordering::Less => false,
                        },
                    };
                    if better {
                        best_id = Some(id);
                        best_weight = weight;
                    }
                };

                for (k, entry) in table.overlays.iter().rev().enumerate() {
                    let mut prod = ov_scales[k];
                    for resp in &entry.responses {
                        let base = drivers.get(resp.channel).copied().unwrap_or(0.0);
                        let bias = biases.get(resp.channel).copied().unwrap_or(0.0);
                        let eff_x = base + bias + resp.breakup * (breakup - 0.5);
                        prod *= evaluate_trapezoid(resp.at, eff_x).0;
                    }
                    let cov = prod.clamp(0.0, 1.0);
                    let w = clean_zero(cov * left);
                    left *= 1.0 - cov;
                    let c = ov_colors[k];
                    col[0] += w * c[0];
                    col[1] += w * c[1];
                    col[2] += w * c[2];
                    consider(entry.material, w);
                }

                for (k, entry) in table.substrates.iter().enumerate() {
                    let w = clean_zero(left * sub_suits[k] / denom);
                    let c = sub_colors[k];
                    col[0] += w * c[0];
                    col[1] += w * c[1];
                    col[2] += w * c[2];
                    consider(entry.material, w);
                }

                if fb_present {
                    let fb_w = clean_zero(left * (1.0 - s).max(0.0));
                    col[0] += fb_w * fb_color[0];
                    col[1] += fb_w * fb_color[1];
                    col[2] += fb_w * fb_color[2];
                    consider(table.fallback, fb_w);
                }

                if let Some(uid) = min_unused_id {
                    consider(uid, 0.0);
                }

                dominant_ids.push(best_id.unwrap_or(0));
                rgb.push([quantize_channel(col[0]), quantize_channel(col[1]), quantize_channel(col[2])]);
            }
        }

        Ok(Swatch2D { x_channel, y_channel, x_range, y_range, width, height, dominant_ids, rgb })
    }

    /// Canonical `[surface_material.<body>]` TOML section (`WDEF-021`).
    pub fn to_toml_section(&self, body: BodyId) -> String {
        self.current.to_text(&body.0.to_string())
    }

    /// Inserts or updates a driver-channel `bias` on `surface_type`'s rule (`WDEF-021`), validating
    /// bounds, finiteness, and [`SurfaceMaterialTable::refusal`] with rollback on error.
    ///
    /// A `0.0` (or `-0.0`) bias removes `channel` from the rule and prunes `surface_type` from
    /// `rules` if both `bias` and `scale` become empty.
    pub fn set_rule_bias(&mut self, surface_type: usize, channel: usize, bias: f64) -> Result<(), String> {
        if surface_type >= SURFACE_TYPES.len() {
            return Err(format!("surface type index {surface_type} is out of range (expected < {})", SURFACE_TYPES.len()));
        }
        if channel >= DRIVER_CHANNELS.len() {
            return Err(format!("driver channel {channel} is out of range (expected < {})", DRIVER_CHANNELS.len()));
        }
        if !bias.is_finite() {
            return Err(format!("rule bias for `{}` must be finite", DRIVER_CHANNELS[channel]));
        }
        let bias = clean_zero(bias);
        let mut candidate = self.current.clone();
        if bias == 0.0 {
            if let Some(rule) = candidate.rules.get_mut(&surface_type) {
                rule.bias.remove(&channel);
                if rule.bias.is_empty() && rule.scale.is_empty() {
                    candidate.rules.remove(&surface_type);
                }
            }
        } else {
            candidate.rules.entry(surface_type).or_default().bias.insert(channel, bias);
        }
        self.commit_candidate(candidate)
    }

    /// Removes driver-channel `channel` from `surface_type`'s bias map and prunes the rule if empty.
    pub fn remove_rule_bias(&mut self, surface_type: usize, channel: usize) -> Result<(), String> {
        self.set_rule_bias(surface_type, channel, 0.0)
    }

    /// Inserts or updates a material weight multiplier `scale` on `surface_type`'s rule (`WDEF-021`),
    /// validating bounds, known material id, non-negative finiteness, and [`SurfaceMaterialTable::refusal`]
    /// with rollback on error.
    ///
    /// An exact `1.0` scale removes `material_id` from the rule and prunes `surface_type` from
    /// `rules` if both `bias` and `scale` become empty.
    pub fn set_rule_scale(&mut self, surface_type: usize, material_id: u16, scale: f64) -> Result<(), String> {
        if surface_type >= SURFACE_TYPES.len() {
            return Err(format!("surface type index {surface_type} is out of range (expected < {})", SURFACE_TYPES.len()));
        }
        if self.current.name(material_id).is_none() {
            return Err(format!("material id {material_id} is not in the surface material table"));
        }
        if !(scale.is_finite() && scale >= 0.0) {
            return Err(format!("rule scale {scale} for material #{material_id} must be finite and >= 0"));
        }
        let scale = clean_zero(scale);
        let mut candidate = self.current.clone();
        if (scale - 1.0).abs() == 0.0 {
            if let Some(rule) = candidate.rules.get_mut(&surface_type) {
                rule.scale.remove(&material_id);
                if rule.bias.is_empty() && rule.scale.is_empty() {
                    candidate.rules.remove(&surface_type);
                }
            }
        } else {
            candidate.rules.entry(surface_type).or_default().scale.insert(material_id, scale);
        }
        self.commit_candidate(candidate)
    }

    /// Removes `material_id` from `surface_type`'s scale map and prunes the rule if empty.
    pub fn remove_rule_scale(&mut self, surface_type: usize, material_id: u16) -> Result<(), String> {
        self.set_rule_scale(surface_type, material_id, 1.0)
    }

    /// Removes all biases and scale multipliers for `surface_type` (`WDEF-021`).
    pub fn clear_rule(&mut self, surface_type: usize) -> Result<(), String> {
        if surface_type >= SURFACE_TYPES.len() {
            return Err(format!("surface type index {surface_type} is out of range (expected < {})", SURFACE_TYPES.len()));
        }
        let mut candidate = self.current.clone();
        candidate.rules.remove(&surface_type);
        self.commit_candidate(candidate)
    }

    /// Evaluates the exact `GEN-221` before-vs-after material weight delta caused by applying
    /// `surface_type`'s rule on `drivers`, sorted by descending `|delta|`, then descending `after`,
    /// then ascending material `id`.
    pub fn probe_rule_delta(&self, surface_type: usize, drivers: &[f64; 11]) -> Result<RuleProbeDelta, String> {
        let surface = SURFACE_TYPES
            .get(surface_type)
            .ok_or_else(|| format!("surface type index {surface_type} is out of range (expected < {})", SURFACE_TYPES.len()))?;
        validate_drivers(drivers)?;

        let before = MaterialProbe::from_drivers(&self.current, *drivers, None);
        let after = MaterialProbe::from_drivers(&self.current, *drivers, Some(surface_type));

        let mut rows: Vec<MaterialWeightDelta> = self
            .current
            .materials
            .iter()
            .map(|(id, name)| {
                let b_w = clean_zero(before.weights.iter().find(|r| r.id == *id).map_or(0.0, |r| r.weight));
                let a_w = clean_zero(after.weights.iter().find(|r| r.id == *id).map_or(0.0, |r| r.weight));
                MaterialWeightDelta { id: *id, name: name.clone(), before: b_w, after: a_w, delta: clean_zero(a_w - b_w) }
            })
            .collect();
        rows.sort_by(|a, b| {
            b.delta.abs().total_cmp(&a.delta.abs()).then_with(|| b.after.total_cmp(&a.after)).then_with(|| a.id.cmp(&b.id))
        });

        Ok(RuleProbeDelta {
            surface_type,
            surface_type_name: surface.name,
            before_dominant_id: before.dominant_id,
            before_dominant_name: before.dominant_name,
            after_dominant_id: after.dominant_id,
            after_dominant_name: after.dominant_name,
            rows,
        })
    }

    /// Emits the canonical `[surface_material.<body>.surface_type.<name>]` TOML snippet matching
    /// [`SurfaceMaterialTable::to_text`] verbatim (`WDEF-021`).
    pub fn rule_to_toml(&self, body: BodyId, surface_type: usize) -> Result<String, String> {
        let surface = SURFACE_TYPES
            .get(surface_type)
            .ok_or_else(|| format!("surface type index {surface_type} is out of range (expected < {})", SURFACE_TYPES.len()))?;
        let empty = SurfaceTypeRule::default();
        let rule = self.current.rules.get(&surface_type).unwrap_or(&empty);
        let name = |id: u16| self.current.name(id).unwrap_or("?").to_string();
        let f = |x: f64| format!("{x:?}");
        let mut bias: Vec<(&str, f64)> = rule.bias.iter().map(|(c, v)| (DRIVER_CHANNELS[*c], *v)).collect();
        bias.sort_by(|a, b| a.0.cmp(b.0));
        let mut scale: Vec<(String, f64)> = rule.scale.iter().map(|(m, v)| (name(*m), *v)).collect();
        scale.sort_by(|a, b| a.0.cmp(&b.0));
        let inline = |kv: Vec<String>| format!("{{ {} }}", kv.join(", "));
        let mut out = String::new();
        let _ = writeln!(out, "[surface_material.{}.surface_type.{}]", body.0, surface.name);
        let _ = writeln!(out, "bias = {}", inline(bias.iter().map(|(k, v)| format!("{k} = {}", f(*v))).collect()));
        let _ = writeln!(out, "scale = {}", inline(scale.iter().map(|(k, v)| format!("{k} = {}", f(*v))).collect()));
        Ok(out)
    }
}

/// Returns the shipped Earth preset [`ReliefTable`] (`GEN-238`, `WDEF-023`).
pub fn earth_relief_table() -> ReliefTable {
    ReliefTable::earth()
}

/// Default validated [`NoiseTerms`] used when switching a relief recipe to `Method::Noise`.
pub fn default_noise_terms() -> NoiseTerms {
    NoiseTerms {
        basis: Basis::Perlin,
        wavelength_m: 48.0,
        min_wavelength_m: 1.5,
        lacunarity: 2.0,
        gain: 0.55,
        damping: 0.0,
        warp_m: 15.0,
        warp_wavelength_m: 120.0,
        gully_m: 0.0,
        gully_wavelength_m: 56.0,
        gully_octaves: 1,
        gully_slope_deg: [6.0, 25.0],
    }
}

/// Default validated [`StampTerms`] used when switching a relief recipe to `Method::Stamps`.
pub fn default_stamp_terms() -> StampTerms {
    StampTerms { stamp: "rock".to_string(), cell_m: 112.0, texel_m: 2.0 }
}

/// Returns a validated sample [`ReliefTable`] (`WDEF-023`) with three noise recipes (`alpine_rock`,
/// `foothills`, and `meadow` fallback) so authors can explore relief curves even on worlds that
/// do not yet define `[relief.<body>]`.
pub fn sample_relief_table() -> ReliefTable {
    const SAMPLE_TOML: &str = r#"
[relief.0]
blend_power = 2

[[relief.0.recipe]]
name = "alpine_rock"
method = "noise"
fallback = false
when = { slope_deg = [20.0, 35.0, 90.0, 90.0], height_over_sea_m = [1200.0, 2000.0, 9000.0, 9000.0] }
response_slope_deg = [10.0, 25.0, 90.0, 90.0]
response_height_over_sea_m = [800.0, 1500.0, 9000.0, 9000.0]
slope_floor = 0.2
amplitude_m = 45.0
slope_max_deg = 75.0
basis = "ridged"
wavelength_m = 180.0
min_wavelength_m = 4.0
lacunarity = 2.1
gain = 0.55
damping = 0.15
warp_m = 25.0
warp_wavelength_m = 320.0
gully_m = 6.0
gully_wavelength_m = 60.0
gully_octaves = 2
gully_slope_deg = [12.0, 35.0]

[[relief.0.recipe]]
name = "foothills"
method = "noise"
fallback = false
when = { slope_deg = [8.0, 16.0, 28.0, 40.0], height_over_sea_m = [200.0, 600.0, 1600.0, 2400.0] }
response_slope_deg = [5.0, 15.0, 50.0, 70.0]
response_height_over_sea_m = [0.0, 300.0, 2500.0, 3500.0]
slope_floor = 0.35
amplitude_m = 18.0
slope_max_deg = 55.0
basis = "billow"
wavelength_m = 260.0
min_wavelength_m = 8.0
lacunarity = 2.0
gain = 0.5
damping = 0.1
warp_m = 15.0
warp_wavelength_m = 400.0
gully_m = 2.5
gully_wavelength_m = 80.0
gully_octaves = 1
gully_slope_deg = [8.0, 28.0]

[[relief.0.recipe]]
name = "meadow"
method = "noise"
fallback = true
response_slope_deg = [0.0, 0.0, 25.0, 45.0]
response_height_over_sea_m = [-100.0, 0.0, 1500.0, 2500.0]
slope_floor = 0.5
amplitude_m = 4.0
slope_max_deg = 45.0
basis = "perlin"
wavelength_m = 320.0
min_wavelength_m = 12.0
lacunarity = 2.0
gain = 0.45
damping = 0.05
warp_m = 8.0
warp_wavelength_m = 500.0
gully_m = 0.0
gully_wavelength_m = 50.0
gully_octaves = 1
gully_slope_deg = [8.0, 30.0]
"#;
    let doc: toml::Table = SAMPLE_TOML.parse().expect("sample relief table TOML parses");
    let body_val = &doc["relief"]["0"];
    ReliefTable::from_value("0", body_val).expect("sample relief table validates under WDEF-023")
}

fn validate_noise_terms(t: &NoiseTerms) -> Result<(), String> {
    if !t.wavelength_m.is_finite() || t.wavelength_m <= 0.0 {
        return Err(format!("wavelength_m must be finite and > 0, got {}", t.wavelength_m));
    }
    if !t.min_wavelength_m.is_finite() || t.min_wavelength_m <= 0.0 || t.min_wavelength_m > t.wavelength_m {
        return Err(format!("min_wavelength_m must be in (0, wavelength_m], got {}", t.min_wavelength_m));
    }
    if !t.lacunarity.is_finite() || t.lacunarity <= 1.0 {
        return Err(format!("lacunarity must be finite and > 1, got {}", t.lacunarity));
    }
    if !t.gain.is_finite() || t.gain <= 0.0 {
        return Err(format!("gain must be finite and > 0, got {}", t.gain));
    }
    if !t.damping.is_finite() || t.damping < 0.0 {
        return Err(format!("damping must be finite and >= 0, got {}", t.damping));
    }
    if !t.warp_m.is_finite() || t.warp_m < 0.0 {
        return Err(format!("warp_m must be finite and >= 0, got {}", t.warp_m));
    }
    if !t.warp_wavelength_m.is_finite() || t.warp_wavelength_m <= 0.0 {
        return Err(format!("warp_wavelength_m must be finite and > 0, got {}", t.warp_wavelength_m));
    }
    if !t.gully_m.is_finite() || t.gully_m < 0.0 {
        return Err(format!("gully_m must be finite and >= 0, got {}", t.gully_m));
    }
    if !t.gully_wavelength_m.is_finite() || t.gully_wavelength_m <= 0.0 {
        return Err(format!("gully_wavelength_m must be finite and > 0, got {}", t.gully_wavelength_m));
    }
    if !(1..=4).contains(&t.gully_octaves) {
        return Err(format!("gully_octaves must be in 1..=4, got {}", t.gully_octaves));
    }
    if !t.gully_slope_deg[0].is_finite()
        || !t.gully_slope_deg[1].is_finite()
        || t.gully_slope_deg[0] <= 0.0
        || t.gully_slope_deg[1] <= t.gully_slope_deg[0]
    {
        return Err(format!("gully_slope_deg must satisfy 0 < a < b, got {:?}", t.gully_slope_deg));
    }
    Ok(())
}

fn clean_noise_terms(t: NoiseTerms) -> NoiseTerms {
    NoiseTerms {
        basis: t.basis,
        wavelength_m: clean_zero(t.wavelength_m),
        min_wavelength_m: clean_zero(t.min_wavelength_m),
        lacunarity: clean_zero(t.lacunarity),
        gain: clean_zero(t.gain),
        damping: clean_zero(t.damping),
        warp_m: clean_zero(t.warp_m),
        warp_wavelength_m: clean_zero(t.warp_wavelength_m),
        gully_m: clean_zero(t.gully_m),
        gully_wavelength_m: clean_zero(t.gully_wavelength_m),
        gully_octaves: t.gully_octaves,
        gully_slope_deg: [clean_zero(t.gully_slope_deg[0]), clean_zero(t.gully_slope_deg[1])],
    }
}

fn validate_stamp_terms(t: &StampTerms) -> Result<(), String> {
    if t.stamp.is_empty() || !t.stamp.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(format!("stamp id must be non-empty ASCII alphanumeric, - or _, got `{}`", t.stamp));
    }
    if !t.cell_m.is_finite() || t.cell_m <= 0.0 {
        return Err(format!("cell_m must be finite and > 0, got {}", t.cell_m));
    }
    if !t.texel_m.is_finite() || t.texel_m <= 0.0 {
        return Err(format!("texel_m must be finite and > 0, got {}", t.texel_m));
    }
    Ok(())
}

fn validate_relief_trapezoid(label: &str, at: Trapezoid) -> Result<Trapezoid, String> {
    if !at.iter().all(|x| x.is_finite()) {
        return Err(format!("{label}: trapezoid corners {at:?} must be finite"));
    }
    if at.windows(2).any(|w| w[1] < w[0]) {
        return Err(format!("{label}: trapezoid corners {at:?} must be non-decreasing (a <= b <= c <= d)"));
    }
    Ok(at.map(clean_zero))
}

fn validate_relief_table(candidate: &ReliefTable) -> Result<(), String> {
    let text = candidate.to_text("0");
    let doc: toml::Table = text.parse().map_err(|e| format!("relief table failed TOML serialization check: {e}"))?;
    let val = doc
        .get("relief")
        .and_then(toml::Value::as_table)
        .and_then(|t| t.get("0"))
        .ok_or_else(|| "relief table missing [relief.0] section".to_string())?;
    let parsed = ReliefTable::from_value("0", val)?;
    if parsed != *candidate {
        return Err("relief table failed canonical WDEF-023 round-trip check".to_string());
    }
    Ok(())
}

/// Evaluates `WDEF-023` / `GEN-232` relief recipe blend weights and effective amplitudes on the
/// 11-channel `drivers` vector (`POINT_DRIVERS` then `NODE_DRIVERS`).
///
/// Returns `(name, is_fallback, normalized_weight, effective_amplitude_m)` in recipe order.
pub fn evaluate_relief_weights(table: &ReliefTable, drivers: &[f64; 11]) -> Vec<(String, bool, f64, f64)> {
    let n = table.recipes.len();
    let mut raw = vec![0.0f64; n];
    let mut sum_non_fallback = 0.0;

    for (i, recipe) in table.recipes.iter().enumerate() {
        if recipe.fallback {
            continue;
        }
        let mut prod = 1.0;
        for &(driver_name, at) in &recipe.when {
            if let Some(idx) = relief_axis_index(driver_name) {
                prod *= evaluate_trapezoid(at, drivers[idx]).0;
            }
        }
        raw[i] = prod;
        sum_non_fallback += prod;
    }

    let fallback_raw = (1.0 - sum_non_fallback).max(0.0);
    for (i, recipe) in table.recipes.iter().enumerate() {
        if recipe.fallback {
            raw[i] = fallback_raw;
        }
    }

    let mut powered = vec![0.0f64; n];
    let mut total = 0.0;
    for (dst, &r) in powered.iter_mut().zip(raw.iter()) {
        let wp = pow_u32(r, table.blend_power);
        *dst = wp;
        total += wp;
    }

    let slope_deg = drivers[0];
    let height_over_sea_m = drivers[2];

    table
        .recipes
        .iter()
        .enumerate()
        .map(|(i, recipe)| {
            let weight = if total > 0.0 {
                clean_zero(powered[i] / total)
            } else if recipe.fallback {
                1.0
            } else {
                0.0
            };
            let slope_resp = match recipe.response_slope_deg {
                Some(at) => recipe.slope_floor + (1.0 - recipe.slope_floor) * evaluate_trapezoid(at, slope_deg).0,
                None => 1.0,
            };
            let height_resp = match recipe.response_height_over_sea_m {
                Some(at) => evaluate_trapezoid(at, height_over_sea_m).0,
                None => 1.0,
            };
            let eff_amp_m = clean_zero(recipe.amplitude_m * slope_resp * height_resp);
            (recipe.name.clone(), recipe.fallback, weight, eff_amp_m)
        })
        .collect()
}

/// One relief recipe's weight and effective amplitude curves across a 1D driver sweep.
#[derive(Clone, Debug, PartialEq)]
pub struct ReliefSweepSeries {
    pub name: String,
    pub is_fallback: bool,
    pub weights: Vec<f64>,
    pub effective_amplitudes_m: Vec<f64>,
}

/// 1D driver sweep over a [`ReliefTable`].
#[derive(Clone, Debug, PartialEq)]
pub struct ReliefSweep {
    pub driver_index: usize,
    pub x_values: Vec<f64>,
    pub series: Vec<ReliefSweepSeries>,
    pub dead_zones: Vec<DeadZone>,
}

/// Pure-CPU stateful trapezoid curve studio over a body's [`ReliefTable`] (`WDEF-023`).
#[derive(Clone, Debug)]
pub struct ReliefCurveStudio {
    baseline: ReliefTable,
    current: ReliefTable,
    dirty: bool,
}

impl ReliefCurveStudio {
    /// Creates a new studio initialized from `table` with `dirty = false`.
    pub fn new(table: ReliefTable) -> Self {
        Self { baseline: table.clone(), current: table, dirty: false }
    }

    pub fn table(&self) -> &ReliefTable {
        &self.current
    }

    pub fn baseline(&self) -> &ReliefTable {
        &self.baseline
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Replaces both baseline and current tables after an external reload, clearing `dirty`.
    pub fn sync_external(&mut self, table: ReliefTable) {
        self.baseline = table.clone();
        self.current = table;
        self.dirty = false;
    }

    /// Restores the baseline table and clears `dirty`.
    pub fn reset(&mut self) {
        self.current = self.baseline.clone();
        self.dirty = false;
    }

    fn commit_candidate(&mut self, candidate: ReliefTable) -> Result<(), String> {
        validate_relief_table(&candidate)?;
        self.dirty = candidate != self.baseline;
        self.current = candidate;
        Ok(())
    }

    /// Sets `blend_power` (integer in `1..=4`).
    pub fn set_blend_power(&mut self, power: u32) -> Result<(), String> {
        if !(1..=4).contains(&power) {
            return Err(format!("blend_power must be an integer in 1..=4, got {power}"));
        }
        let mut candidate = self.current.clone();
        candidate.blend_power = power;
        self.commit_candidate(candidate)
    }

    /// Inserts or updates a `when` driver trapezoid on `recipe_idx`, keeping `when` in canonical
    /// [`driver_names`] order.
    pub fn set_when_trapezoid(&mut self, recipe_idx: usize, driver_name: &'static str, at: [f64; 4]) -> Result<(), String> {
        let canonical_name = driver_names().find(|&d| d == driver_name).ok_or_else(|| format!("unknown relief driver `{driver_name}`"))?;
        let cleaned = validate_relief_trapezoid(&format!("when.{canonical_name}"), at)?;
        let mut candidate = self.current.clone();
        let len = candidate.recipes.len();
        let recipe =
            candidate.recipes.get_mut(recipe_idx).ok_or_else(|| format!("recipe index {recipe_idx} is out of range (len {len})"))?;
        if let Some((_, existing)) = recipe.when.iter_mut().find(|(d, _)| *d == canonical_name) {
            *existing = cleaned;
        } else {
            recipe.when.push((canonical_name, cleaned));
            recipe.when.sort_by_key(|(d, _)| relief_axis_index(d).unwrap_or(usize::MAX));
        }
        self.commit_candidate(candidate)
    }

    /// Removes the `when` trapezoid for `driver_name` from `recipe_idx`.
    pub fn remove_when_trapezoid(&mut self, recipe_idx: usize, driver_name: &str) -> Result<(), String> {
        if relief_axis_index(driver_name).is_none() {
            return Err(format!("unknown relief driver `{driver_name}`"));
        }
        let mut candidate = self.current.clone();
        let len = candidate.recipes.len();
        let recipe =
            candidate.recipes.get_mut(recipe_idx).ok_or_else(|| format!("recipe index {recipe_idx} is out of range (len {len})"))?;
        let pos = recipe
            .when
            .iter()
            .position(|(d, _)| *d == driver_name)
            .ok_or_else(|| format!("recipe `{}` has no `when` trapezoid for `{driver_name}`", recipe.name))?;
        recipe.when.remove(pos);
        recipe.when_breakup.retain(|(d, _)| *d != driver_name);
        self.commit_candidate(candidate)
    }

    /// Sets or clears `response_slope_deg` on `recipe_idx`.
    pub fn set_response_slope(&mut self, recipe_idx: usize, at: Option<[f64; 4]>) -> Result<(), String> {
        let cleaned = at.map(|t| validate_relief_trapezoid("response_slope_deg", t)).transpose()?;
        let mut candidate = self.current.clone();
        let len = candidate.recipes.len();
        let recipe =
            candidate.recipes.get_mut(recipe_idx).ok_or_else(|| format!("recipe index {recipe_idx} is out of range (len {len})"))?;
        recipe.response_slope_deg = cleaned;
        if cleaned.is_none() {
            recipe.response_slope_breakup = 0.0;
        }
        self.commit_candidate(candidate)
    }

    /// Sets or clears `response_height_over_sea_m` on `recipe_idx`.
    pub fn set_response_height(&mut self, recipe_idx: usize, at: Option<[f64; 4]>) -> Result<(), String> {
        let cleaned = at.map(|t| validate_relief_trapezoid("response_height_over_sea_m", t)).transpose()?;
        let mut candidate = self.current.clone();
        let len = candidate.recipes.len();
        let recipe =
            candidate.recipes.get_mut(recipe_idx).ok_or_else(|| format!("recipe index {recipe_idx} is out of range (len {len})"))?;
        recipe.response_height_over_sea_m = cleaned;
        if cleaned.is_none() {
            recipe.response_height_breakup = 0.0;
        }
        self.commit_candidate(candidate)
    }

    /// Updates `slope_floor` (`[0, 1]`), `amplitude_m` (`> 0`), and `slope_max_deg` (`(0, 90]`) on `recipe_idx`.
    pub fn set_recipe_params(&mut self, recipe_idx: usize, slope_floor: f64, amplitude_m: f64, slope_max_deg: f64) -> Result<(), String> {
        if !slope_floor.is_finite() || !(0.0..=1.0).contains(&slope_floor) {
            return Err(format!("slope_floor must be finite and in [0, 1], got {slope_floor}"));
        }
        if !amplitude_m.is_finite() || amplitude_m <= 0.0 {
            return Err(format!("amplitude_m must be finite and > 0, got {amplitude_m}"));
        }
        if !slope_max_deg.is_finite() || !(slope_max_deg > 0.0 && slope_max_deg <= 90.0) {
            return Err(format!("slope_max_deg must be finite and in (0, 90], got {slope_max_deg}"));
        }
        let mut candidate = self.current.clone();
        let len = candidate.recipes.len();
        let recipe =
            candidate.recipes.get_mut(recipe_idx).ok_or_else(|| format!("recipe index {recipe_idx} is out of range (len {len})"))?;
        recipe.slope_floor = clean_zero(slope_floor);
        recipe.amplitude_m = clean_zero(amplitude_m);
        recipe.slope_max_deg = clean_zero(slope_max_deg);
        self.commit_candidate(candidate)
    }

    /// Sets or clears the `GEN-239` `when_breakup` gain `k >= 0` for `driver_name` on `recipe_idx`.
    /// Passing `0.0` removes the entry; entries stay in canonical [`driver_names`] order.
    pub fn set_when_breakup(&mut self, recipe_idx: usize, driver_name: &'static str, gain: f64) -> Result<(), String> {
        let canonical_name = driver_names().find(|&d| d == driver_name).ok_or_else(|| format!("unknown relief driver `{driver_name}`"))?;
        if !gain.is_finite() || gain < 0.0 {
            return Err(format!("when_breakup.{canonical_name} must be finite and >= 0, got {gain}"));
        }
        let mut candidate = self.current.clone();
        let len = candidate.recipes.len();
        let recipe =
            candidate.recipes.get_mut(recipe_idx).ok_or_else(|| format!("recipe index {recipe_idx} is out of range (len {len})"))?;
        let cleaned = clean_zero(gain);
        if cleaned == 0.0 {
            recipe.when_breakup.retain(|(d, _)| *d != canonical_name);
        } else if let Some((_, existing)) = recipe.when_breakup.iter_mut().find(|(d, _)| *d == canonical_name) {
            *existing = cleaned;
        } else {
            recipe.when_breakup.push((canonical_name, cleaned));
            recipe.when_breakup.sort_by_key(|(d, _)| relief_axis_index(d).unwrap_or(usize::MAX));
        }
        self.commit_candidate(candidate)
    }

    /// Updates `response_slope_breakup` (`>= 0`) and `response_height_breakup` (`>= 0`) on `recipe_idx` (`GEN-239`).
    pub fn set_response_breakup(&mut self, recipe_idx: usize, slope_breakup: f64, height_breakup: f64) -> Result<(), String> {
        if !slope_breakup.is_finite() || slope_breakup < 0.0 {
            return Err(format!("response_slope_breakup must be finite and >= 0, got {slope_breakup}"));
        }
        if !height_breakup.is_finite() || height_breakup < 0.0 {
            return Err(format!("response_height_breakup must be finite and >= 0, got {height_breakup}"));
        }
        let mut candidate = self.current.clone();
        let len = candidate.recipes.len();
        let recipe =
            candidate.recipes.get_mut(recipe_idx).ok_or_else(|| format!("recipe index {recipe_idx} is out of range (len {len})"))?;
        recipe.response_slope_breakup = clean_zero(slope_breakup);
        recipe.response_height_breakup = clean_zero(height_breakup);
        self.commit_candidate(candidate)
    }

    /// Updates all [`NoiseTerms`] fields on a `Method::Noise` recipe (`WDEF-023`).
    pub fn set_noise_terms(&mut self, recipe_idx: usize, terms: NoiseTerms) -> Result<(), String> {
        validate_noise_terms(&terms)?;
        let mut candidate = self.current.clone();
        let len = candidate.recipes.len();
        let recipe =
            candidate.recipes.get_mut(recipe_idx).ok_or_else(|| format!("recipe index {recipe_idx} is out of range (len {len})"))?;
        recipe.method = Method::Noise(clean_noise_terms(terms));
        self.commit_candidate(candidate)
    }

    /// Updates all [`StampTerms`] fields on a `Method::Stamps` recipe (`WDEF-023`).
    pub fn set_stamp_terms(&mut self, recipe_idx: usize, terms: StampTerms) -> Result<(), String> {
        validate_stamp_terms(&terms)?;
        let mut candidate = self.current.clone();
        let len = candidate.recipes.len();
        let recipe =
            candidate.recipes.get_mut(recipe_idx).ok_or_else(|| format!("recipe index {recipe_idx} is out of range (len {len})"))?;
        recipe.method =
            Method::Stamps(StampTerms { stamp: terms.stamp, cell_m: clean_zero(terms.cell_m), texel_m: clean_zero(terms.texel_m) });
        self.commit_candidate(candidate)
    }

    /// Switches a recipe's [`Method`] (`Noise` or `Stamps`) with validated terms (`WDEF-023`).
    pub fn set_recipe_method(&mut self, recipe_idx: usize, method: Method) -> Result<(), String> {
        match method {
            Method::Noise(terms) => self.set_noise_terms(recipe_idx, terms),
            Method::Stamps(terms) => self.set_stamp_terms(recipe_idx, terms),
        }
    }

    /// Evaluates a 1D sweep over relief driver `driver_index` across `[range[0], range[1]]`,
    /// recording per-recipe weights, effective amplitudes, and contiguous fallback dead zones.
    pub fn sweep_1d(
        &self,
        driver_index: usize,
        range: [f64; 2],
        samples: usize,
        base_drivers: &[f64; 11],
        dead_zone_threshold: f64,
    ) -> Result<ReliefSweep, String> {
        validate_sweep_args(driver_index, RELIEF_AXIS_COUNT, range, samples, base_drivers, dead_zone_threshold)?;

        let mut series: Vec<ReliefSweepSeries> = self
            .current
            .recipes
            .iter()
            .map(|r| ReliefSweepSeries {
                name: r.name.clone(),
                is_fallback: r.fallback,
                weights: Vec::with_capacity(samples),
                effective_amplitudes_m: Vec::with_capacity(samples),
            })
            .collect();

        let mut x_values = Vec::with_capacity(samples);
        let mut fallback_weights = Vec::with_capacity(samples);

        for i in 0..samples {
            let x = sample_axis(range, i, samples);
            x_values.push(x);
            let mut drivers = *base_drivers;
            drivers[driver_index] = x;
            let eval = evaluate_relief_weights(&self.current, &drivers);
            let mut fb_w = 0.0;
            for (s, (_, is_fb, w, eff_amp)) in series.iter_mut().zip(eval) {
                s.weights.push(w);
                s.effective_amplitudes_m.push(eff_amp);
                if is_fb {
                    fb_w = w;
                }
            }
            fallback_weights.push(fb_w);
        }

        let dead_zones = detect_dead_zones(&x_values, &fallback_weights, dead_zone_threshold);
        Ok(ReliefSweep { driver_index, x_values, series, dead_zones })
    }

    /// Evaluates a fast row-major 2D synthetic blend swatch over `(x_driver, y_driver)`.
    ///
    /// Blends recipe colors from `palette` by normalized recipe weight and records 1-based recipe
    /// indices in `dominant_ids`.
    #[allow(clippy::too_many_arguments)]
    pub fn swatch_2d(
        &self,
        x_driver: usize,
        x_range: [f64; 2],
        y_driver: usize,
        y_range: [f64; 2],
        width: usize,
        height: usize,
        base_drivers: &[f64; 11],
        palette: &[[f32; 3]],
    ) -> Result<Swatch2D, String> {
        validate_swatch_args((x_driver, x_range), (y_driver, y_range), width, height, RELIEF_AXIS_COUNT, base_drivers)?;

        let recipes = &self.current.recipes;
        let n = recipes.len();
        let compiled_when: Vec<Vec<(usize, Trapezoid)>> =
            recipes.iter().map(|r| r.when.iter().filter_map(|&(d, at)| relief_axis_index(d).map(|idx| (idx, at))).collect()).collect();
        let colors: Vec<[f64; 3]> = (0..n)
            .map(|i| {
                let c = palette.get(i).copied().unwrap_or(DEFAULT_RELIEF_COLOR);
                [f64::from(c[0]), f64::from(c[1]), f64::from(c[2])]
            })
            .collect();

        let cells = width * height;
        let mut dominant_ids = Vec::with_capacity(cells);
        let mut rgb = Vec::with_capacity(cells);
        let mut raw = vec![0.0f64; n];
        let mut powered = vec![0.0f64; n];
        let power = self.current.blend_power;

        for iy in 0..height {
            let y = sample_axis(y_range, iy, height);
            for ix in 0..width {
                let x = sample_axis(x_range, ix, width);
                let mut drivers = *base_drivers;
                drivers[y_driver] = y;
                drivers[x_driver] = x;

                let mut sum_non_fallback = 0.0;
                for (i, recipe) in recipes.iter().enumerate() {
                    if recipe.fallback {
                        continue;
                    }
                    let mut prod = 1.0;
                    for &(idx, at) in &compiled_when[i] {
                        prod *= evaluate_trapezoid(at, drivers[idx]).0;
                    }
                    raw[i] = prod;
                    sum_non_fallback += prod;
                }
                let fb_raw = (1.0 - sum_non_fallback).max(0.0);
                for (i, recipe) in recipes.iter().enumerate() {
                    if recipe.fallback {
                        raw[i] = fb_raw;
                    }
                }

                let mut total = 0.0;
                for (dst, &r) in powered.iter_mut().zip(raw.iter()) {
                    let wp = pow_u32(r, power);
                    *dst = wp;
                    total += wp;
                }

                let mut col = [0.0f64; 3];
                let mut best_id: u16 = 0;
                let mut best_w: f64 = -1.0;
                for (i, recipe) in recipes.iter().enumerate() {
                    let w = if total > 0.0 {
                        clean_zero(powered[i] / total)
                    } else if recipe.fallback {
                        1.0
                    } else {
                        0.0
                    };
                    let c = colors[i];
                    col[0] += w * c[0];
                    col[1] += w * c[1];
                    col[2] += w * c[2];
                    let id = (i + 1) as u16;
                    if best_id == 0 || w > best_w {
                        best_id = id;
                        best_w = w;
                    }
                }

                dominant_ids.push(best_id);
                rgb.push([quantize_channel(col[0]), quantize_channel(col[1]), quantize_channel(col[2])]);
            }
        }

        Ok(Swatch2D { x_channel: x_driver, y_channel: y_driver, x_range, y_range, width, height, dominant_ids, rgb })
    }

    /// Canonical `[relief.<body>]` TOML section (`WDEF-023`).
    pub fn to_toml_section(&self, body: BodyId) -> String {
        self.current.to_text(&body.0.to_string())
    }
}
