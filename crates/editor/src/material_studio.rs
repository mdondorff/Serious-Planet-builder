//! Pure-CPU, GPU-free model helpers for World Authoring O2 (Unified Material UI):
//! - Deterministic IEC 61966-2-1 sRGB ↔ linear RGB color conversion (`CON-14`, `LOOK-015`).
//! - Exact `slope_cos` ↔ `slope_deg` (`0°..=90°`) conversion & trapezoid reversal (`WDEF-021`, `CON-14`).
//! - Monotone draggable trapezoid corner solver (`[a, b, c, d]`) with open-end preservation.
//! - Validated Material CRUD (`add`, `clone`, `delete`, `rename`, `set_fallback`) over [`SurfaceMaterialTable`].
//! - Bounded unified `Undo` / `Redo` snapshot history over `(SurfaceMaterialTable, LookFile)` with drag coalescing.

use planet_frame::look::file::LookFile;
use planet_world_def::region::SURFACE_TYPES;
use planet_world_def::surface_material::{Entry, Response, SurfaceMaterialTable, MAX_MATERIALS};

use crate::curve_studio::{CurveSeries, DeadZone, MaterialSweep};
use crate::material_probe::MaterialProbe;

/// Channel index of `slope_cos` inside [`planet_world_def::surface_material::DRIVER_CHANNELS`].
pub const SLOPE_COS_CHANNEL: usize = 0;

/// Default maximum undo history depth for material/look editing sessions.
pub const DEFAULT_HISTORY_LIMIT: usize = 128;

fn norm_zero(v: f64) -> f64 {
    if v == 0.0 {
        0.0
    } else {
        v
    }
}

/// Converts one linear light channel (`0.0..=1.0`) to sRGB (`0.0..=1.0`) using IEC 61966-2-1 via `libm::pow` (`CON-14`).
pub fn linear_channel_to_srgb(c: f64) -> f64 {
    if !c.is_finite() || c <= 0.0 {
        return 0.0;
    }
    if c >= 1.0 {
        return 1.0;
    }
    let out = if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * libm::pow(c, 1.0 / 2.4) - 0.055 };
    norm_zero(out.clamp(0.0, 1.0))
}

/// Converts one sRGB channel (`0.0..=1.0`) to linear light (`0.0..=1.0`) using IEC 61966-2-1 via `libm::pow` (`CON-14`).
pub fn srgb_channel_to_linear(s: f64) -> f64 {
    if !s.is_finite() || s <= 0.0 {
        return 0.0;
    }
    if s >= 1.0 {
        return 1.0;
    }
    let out = if s <= 0.040_45 { s / 12.92 } else { libm::pow((s + 0.055) / 1.055, 2.4) };
    norm_zero(out.clamp(0.0, 1.0))
}

/// Converts linear RGB `[0..=1; 3]` to 8-bit sRGB `[0..=255; 3]` for an sRGB color picker.
pub fn linear_rgb_to_srgb_u8(rgb: [f64; 3]) -> [u8; 3] {
    [
        libm::round(linear_channel_to_srgb(rgb[0]) * 255.0).clamp(0.0, 255.0) as u8,
        libm::round(linear_channel_to_srgb(rgb[1]) * 255.0).clamp(0.0, 255.0) as u8,
        libm::round(linear_channel_to_srgb(rgb[2]) * 255.0).clamp(0.0, 255.0) as u8,
    ]
}

/// Converts 8-bit sRGB `[0..=255; 3]` back to linear RGB `[0..=1; 3]` for [`planet_frame::look::file::SurfaceMaterialLook`].
pub fn srgb_u8_to_linear_rgb(srgb: [u8; 3]) -> [f64; 3] {
    [
        srgb_channel_to_linear(f64::from(srgb[0]) / 255.0),
        srgb_channel_to_linear(f64::from(srgb[1]) / 255.0),
        srgb_channel_to_linear(f64::from(srgb[2]) / 255.0),
    ]
}

/// Converts `slope_cos` (`cos(theta)` in `0.0..=1.0`) to slope angle in degrees (`0.0..=90.0`) via `libm::acos` (`CON-14`).
pub fn slope_cos_to_deg(cos_val: f64) -> f64 {
    if !cos_val.is_finite() {
        return 0.0;
    }
    let c = cos_val.clamp(0.0, 1.0);
    if c >= 1.0 {
        return 0.0;
    }
    if c <= 0.0 {
        return 90.0;
    }
    norm_zero(libm::acos(c).to_degrees().clamp(0.0, 90.0))
}

/// Converts slope angle in degrees (`0.0..=90.0`) to `slope_cos` (`cos(theta)` in `0.0..=1.0`) via `libm::cos` (`CON-14`).
pub fn slope_deg_to_cos(deg: f64) -> f64 {
    if !deg.is_finite() {
        return 1.0;
    }
    let d = deg.clamp(0.0, 90.0);
    if d <= 0.0 {
        return 1.0;
    }
    if d >= 90.0 {
        return 0.0;
    }
    norm_zero(libm::cos(d.to_radians()).clamp(0.0, 1.0))
}

/// Converts a `slope_cos` trapezoid `[a, b, c, d]` into `slope_deg` space (`0°..=90°`), reversing
/// corner order because `cos` is strictly decreasing on `[0°, 90°]`:
/// - right-open `slope_cos` (`[.., +inf, +inf]`, flat ground) becomes left-open `slope_deg` (`[-inf, -inf, ..]`, `0°` flat).
/// - left-open `slope_cos` (`[-inf, -inf, ..]`, steep cliffs) becomes right-open `slope_deg` (`[.., +inf, +inf]`, `90°` steep).
pub fn trapezoid_cos_to_deg(at_cos: [f64; 4]) -> [f64; 4] {
    let cos_left_open = at_cos[0].is_infinite() && at_cos[0].is_sign_negative() && at_cos[1].is_infinite() && at_cos[1].is_sign_negative();
    let cos_right_open = at_cos[2].is_infinite() && at_cos[2].is_sign_positive() && at_cos[3].is_infinite() && at_cos[3].is_sign_positive();

    let (da, db) =
        if cos_right_open { (f64::NEG_INFINITY, f64::NEG_INFINITY) } else { (slope_cos_to_deg(at_cos[3]), slope_cos_to_deg(at_cos[2])) };
    let (dc, dd) = if cos_left_open { (f64::INFINITY, f64::INFINITY) } else { (slope_cos_to_deg(at_cos[1]), slope_cos_to_deg(at_cos[0])) };
    enforce_monotone([da, db, dc, dd])
}

/// Converts a `slope_deg` trapezoid `[da, db, dc, dd]` back into `slope_cos` space (`0.0..=1.0`),
/// preserving open-end pairs and monotone ordering (`a <= b <= c <= d`).
pub fn trapezoid_deg_to_cos(at_deg: [f64; 4]) -> [f64; 4] {
    let deg_left_open = at_deg[0].is_infinite() && at_deg[0].is_sign_negative() && at_deg[1].is_infinite() && at_deg[1].is_sign_negative();
    let deg_right_open = at_deg[2].is_infinite() && at_deg[2].is_sign_positive() && at_deg[3].is_infinite() && at_deg[3].is_sign_positive();

    let (ca, cb) =
        if deg_right_open { (f64::NEG_INFINITY, f64::NEG_INFINITY) } else { (slope_deg_to_cos(at_deg[3]), slope_deg_to_cos(at_deg[2])) };
    let (cc, cd) = if deg_left_open { (f64::INFINITY, f64::INFINITY) } else { (slope_deg_to_cos(at_deg[1]), slope_deg_to_cos(at_deg[0])) };
    enforce_monotone([ca, cb, cc, cd])
}

fn enforce_monotone(mut at: [f64; 4]) -> [f64; 4] {
    for i in 1..4 {
        if at[i].is_finite() && at[i - 1].is_finite() && at[i] < at[i - 1] {
            at[i] = at[i - 1];
        }
    }
    for v in &mut at {
        if v.is_finite() {
            *v = norm_zero(*v);
        }
    }
    at
}

/// Plot coordinates `(x, y, draggable)` for the 4 corners `[a, b, c, d]` of a trapezoid in display space.
/// Open-end corners (`±inf`) pin to `(lo, 1.0)` / `(hi, 1.0)` and are non-draggable.
pub fn trapezoid_handle_coords(at: [f64; 4], lo: f64, hi: f64) -> [(f64, f64, bool); 4] {
    let y_levels = [0.0, 1.0, 1.0, 0.0];
    let mut out = [(lo, 0.0, false); 4];
    for i in 0..4 {
        if at[i].is_finite() {
            out[i] = (at[i].clamp(lo, hi), y_levels[i], true);
        } else if at[i].is_sign_negative() {
            out[i] = (lo, 1.0, false);
        } else {
            out[i] = (hi, 1.0, false);
        }
    }
    out
}

/// Moves one finite trapezoid corner `corner` (`0..=3`) to `new_x` within `lo..=hi`, clamping
/// monotonically against neighboring finite corners so `a <= b <= c <= d` always holds.
/// Non-finite (open-end) corners or out-of-range indices are returned unchanged.
pub fn drag_trapezoid_corner(mut at: [f64; 4], corner: usize, new_x: f64, lo: f64, hi: f64) -> [f64; 4] {
    if corner >= 4 || !at[corner].is_finite() || !new_x.is_finite() || lo > hi {
        return at;
    }
    let mut min_x = lo;
    for prev in at[..corner].iter().rev() {
        if prev.is_finite() {
            min_x = prev.max(lo);
            break;
        }
    }
    let mut max_x = hi;
    for next in &at[(corner + 1)..] {
        if next.is_finite() {
            max_x = next.min(hi);
            break;
        }
    }
    if min_x > max_x {
        min_x = max_x;
    }
    at[corner] = norm_zero(new_x.clamp(min_x, max_x));
    at
}

/// Convenience helper for dragging a material response corner directly in plot display space:
/// when `channel == SLOPE_COS_CHANNEL && slope_in_degrees`, drags in `0°..=90°` space and converts
/// cleanly back to `slope_cos`.
pub fn drag_response_corner(
    channel: usize,
    at_raw: [f64; 4],
    corner_in_display_space: usize,
    new_display_x: f64,
    display_lo: f64,
    display_hi: f64,
    slope_in_degrees: bool,
) -> [f64; 4] {
    if channel == SLOPE_COS_CHANNEL && slope_in_degrees {
        let deg = trapezoid_cos_to_deg(at_raw);
        let dragged = drag_trapezoid_corner(deg, corner_in_display_space, new_display_x, display_lo, display_hi);
        trapezoid_deg_to_cos(dragged)
    } else {
        drag_trapezoid_corner(at_raw, corner_in_display_space, new_display_x, display_lo, display_hi)
    }
}

/// Role of a material inside a [`SurfaceMaterialTable`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialRole {
    Substrate,
    Overlay,
    Fallback,
}

impl MaterialRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::Substrate => "Substrate",
            Self::Overlay => "Overlay",
            Self::Fallback => "Fallback",
        }
    }
}

/// Returns the role of `material_id` in `table`, if listed as fallback, substrate, or overlay.
pub fn material_role(table: &SurfaceMaterialTable, material_id: u16) -> Option<MaterialRole> {
    if table.fallback == material_id {
        return Some(MaterialRole::Fallback);
    }
    if table.substrates.iter().any(|e| e.material == material_id) {
        return Some(MaterialRole::Substrate);
    }
    if table.overlays.iter().any(|e| e.material == material_id) {
        return Some(MaterialRole::Overlay);
    }
    None
}

/// Allocates the next unused material id (`max + 1`, falling back to lowest gap in `1..=65535`).
pub fn next_material_id(table: &SurfaceMaterialTable) -> Result<u16, String> {
    if table.materials.len() >= MAX_MATERIALS {
        return Err(format!("cannot add material: table already has {MAX_MATERIALS} materials"));
    }
    let max_id = table.materials.iter().map(|(id, _)| *id).max().unwrap_or(0);
    if max_id < u16::MAX {
        return Ok(max_id + 1);
    }
    for candidate in 1..=u16::MAX {
        if table.name(candidate).is_none() {
            return Ok(candidate);
        }
    }
    Err("no free material ids left in 1..=65535".to_string())
}

/// Produces a valid unique material name (`[A-Za-z0-9_-]+`) derived from `base`.
pub fn unique_material_name(table: &SurfaceMaterialTable, base: &str) -> String {
    let cleaned: String = base.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    let stem = if cleaned.is_empty() { "material".to_string() } else { cleaned };
    if table.id(&stem).is_none() {
        return stem;
    }
    let mut suffix = 2u32;
    loop {
        let candidate = format!("{stem}_{suffix}");
        if table.id(&candidate).is_none() {
            return candidate;
        }
        suffix += 1;
    }
}

fn insert_material_sorted(table: &mut SurfaceMaterialTable, id: u16, name: String) {
    let pos = table.materials.partition_point(|(existing, _)| *existing < id);
    table.materials.insert(pos, (id, name));
}

fn default_response_for_role(role: MaterialRole) -> Response {
    match role {
        MaterialRole::Substrate | MaterialRole::Fallback => {
            Response { channel: SLOPE_COS_CHANNEL, at: [0.80, 0.88, f64::INFINITY, f64::INFINITY], breakup: 0.0 }
        }
        MaterialRole::Overlay => Response { channel: 6, at: [0.65, 0.85, f64::INFINITY, f64::INFINITY], breakup: 0.0 },
    }
}

/// Adds a new validated substrate or overlay material with an auto-allocated id and starter response.
pub fn add_material(table: &SurfaceMaterialTable, name: &str, role: MaterialRole) -> Result<(SurfaceMaterialTable, u16), String> {
    if role == MaterialRole::Fallback {
        return Err("create a material as Substrate or Overlay, then assign it as fallback".to_string());
    }
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("material name must not be empty".to_string());
    }
    let id = next_material_id(table)?;
    let mut next = table.clone();
    insert_material_sorted(&mut next, id, trimmed.to_string());
    let entry = Entry { material: id, responses: vec![default_response_for_role(role)] };
    match role {
        MaterialRole::Substrate => next.substrates.push(entry),
        MaterialRole::Overlay => next.overlays.push(entry),
        MaterialRole::Fallback => unreachable!(),
    }
    if let Some(why) = next.refusal() {
        return Err(why);
    }
    Ok((next, id))
}

/// Clones `source_id` (preserving its substrate/overlay role and responses, or creating a starter
/// substrate when cloning the fallback) under a fresh id and unique `<name>_copy` name.
pub fn clone_material(table: &SurfaceMaterialTable, source_id: u16) -> Result<(SurfaceMaterialTable, u16), String> {
    let source_name = table.name(source_id).ok_or_else(|| format!("material id {source_id} does not exist"))?;
    let new_id = next_material_id(table)?;
    let new_name = unique_material_name(table, &format!("{source_name}_copy"));
    let mut next = table.clone();
    insert_material_sorted(&mut next, new_id, new_name);

    if let Some(pos) = next.substrates.iter().position(|e| e.material == source_id) {
        let mut cloned = next.substrates[pos].clone();
        cloned.material = new_id;
        next.substrates.insert(pos + 1, cloned);
    } else if let Some(pos) = next.overlays.iter().position(|e| e.material == source_id) {
        let mut cloned = next.overlays[pos].clone();
        cloned.material = new_id;
        next.overlays.insert(pos + 1, cloned);
    } else {
        // Fallback (or unmapped) clones as a substrate so it is immediately editable without colliding with fallback.
        next.substrates.push(Entry { material: new_id, responses: vec![default_response_for_role(MaterialRole::Substrate)] });
    }
    if let Some(why) = next.refusal() {
        return Err(why);
    }
    Ok((next, new_id))
}

/// Deletes `material_id` from `materials`, `substrates`, `overlays`, and every region rule's `scale` map.
/// Refuses to delete the active fallback or the last remaining material.
pub fn delete_material(table: &SurfaceMaterialTable, material_id: u16) -> Result<SurfaceMaterialTable, String> {
    if table.name(material_id).is_none() {
        return Err(format!("material id {material_id} does not exist"));
    }
    if material_id == table.fallback {
        return Err("cannot delete the active fallback material; assign another fallback first".to_string());
    }
    if table.materials.len() <= 1 {
        return Err("cannot delete the last remaining material".to_string());
    }
    let mut next = table.clone();
    next.materials.retain(|(id, _)| *id != material_id);
    next.substrates.retain(|e| e.material != material_id);
    next.overlays.retain(|e| e.material != material_id);
    next.rules.retain(|_, rule| {
        rule.scale.remove(&material_id);
        !(rule.bias.is_empty() && rule.scale.is_empty())
    });
    if let Some(why) = next.refusal() {
        return Err(why);
    }
    Ok(next)
}

/// Renames `material_id` after validating `SurfaceMaterialTable::refusal()`.
pub fn rename_material(table: &SurfaceMaterialTable, material_id: u16, new_name: &str) -> Result<SurfaceMaterialTable, String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err("material name must not be empty".to_string());
    }
    let mut next = table.clone();
    let Some((_, name)) = next.materials.iter_mut().find(|(id, _)| *id == material_id) else {
        return Err(format!("material id {material_id} does not exist"));
    };
    *name = trimmed.to_string();
    if let Some(why) = next.refusal() {
        return Err(why);
    }
    Ok(next)
}

/// Reassigns `table.fallback` to `new_fallback_id`, removing any conflicting substrate/overlay entry
/// and region-rule scale on `new_fallback_id` so `WDEF-021` invariants hold.
pub fn set_fallback_material(table: &SurfaceMaterialTable, new_fallback_id: u16) -> Result<SurfaceMaterialTable, String> {
    if table.name(new_fallback_id).is_none() {
        return Err(format!("material id {new_fallback_id} does not exist"));
    }
    if table.fallback == new_fallback_id {
        return Ok(table.clone());
    }
    let mut next = table.clone();
    next.substrates.retain(|e| e.material != new_fallback_id);
    next.overlays.retain(|e| e.material != new_fallback_id);
    next.rules.retain(|_, rule| {
        rule.scale.remove(&new_fallback_id);
        !(rule.bias.is_empty() && rule.scale.is_empty())
    });
    next.fallback = new_fallback_id;
    if let Some(why) = next.refusal() {
        return Err(why);
    }
    Ok(next)
}

/// Evaluates a 1D material weight sweep linearly over slope degrees (`0°..=90°`) by mapping each
/// degree sample to `drivers[SLOPE_COS_CHANNEL] = slope_deg_to_cos(deg)`.
pub fn sweep_1d_slope_deg(
    table: &SurfaceMaterialTable,
    deg_range: [f64; 2],
    samples: usize,
    base_drivers: &[f64; 11],
    surface_type: Option<usize>,
    dead_zone_threshold: f64,
) -> Result<MaterialSweep, String> {
    if samples < 2 {
        return Err(format!("sweep sample count must be >= 2 (got {samples})"));
    }
    if !(deg_range[0].is_finite() && deg_range[1].is_finite() && deg_range[0] < deg_range[1]) {
        return Err(format!("invalid slope degree range [{}, {}]", deg_range[0], deg_range[1]));
    }
    if base_drivers.iter().any(|v| !v.is_finite()) {
        return Err("base drivers must all be finite".to_string());
    }
    if !(dead_zone_threshold.is_finite() && (0.0..=1.0).contains(&dead_zone_threshold)) {
        return Err(format!("dead-zone threshold must be in 0..=1 (got {dead_zone_threshold})"));
    }

    let mut series: Vec<CurveSeries> = table
        .materials
        .iter()
        .map(|(id, name)| CurveSeries {
            id: *id,
            name: name.clone(),
            is_fallback: *id == table.fallback,
            is_overlay: table.overlays.iter().any(|o| o.material == *id),
            weights: Vec::with_capacity(samples),
        })
        .collect();

    let mut x_values = Vec::with_capacity(samples);
    let mut fallback_weights = Vec::with_capacity(samples);
    let span = deg_range[1] - deg_range[0];
    let denom = (samples - 1) as f64;

    for i in 0..samples {
        let deg = (deg_range[0] + span * (i as f64 / denom)).clamp(0.0, 90.0);
        x_values.push(deg);
        let mut drivers = *base_drivers;
        drivers[SLOPE_COS_CHANNEL] = slope_deg_to_cos(deg);
        let probe = MaterialProbe::from_drivers(table, drivers, surface_type);
        for s in &mut series {
            let w = probe.weights.iter().find(|r| r.id == s.id).map_or(0.0, |r| r.weight);
            s.weights.push(w);
        }
        fallback_weights.push(probe.fallback_weight);
    }

    let mut dead_zones = Vec::new();
    let mut start: Option<usize> = None;
    for (i, &w) in fallback_weights.iter().enumerate() {
        if w >= dead_zone_threshold {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(s) = start.take() {
            let peak = fallback_weights[s..i].iter().copied().fold(0.0_f64, f64::max);
            dead_zones.push(DeadZone { start_x: x_values[s], end_x: x_values[i - 1], max_fallback: peak });
        }
    }
    if let Some(s) = start {
        let peak = fallback_weights[s..].iter().copied().fold(0.0_f64, f64::max);
        dead_zones.push(DeadZone { start_x: x_values[s], end_x: *x_values.last().unwrap(), max_fallback: peak });
    }

    Ok(MaterialSweep { channel: SLOPE_COS_CHANNEL, x_values, series, dead_zones, fallback_id: table.fallback })
}

/// Lists every WDEF-012 surface-type rule that scales `material_id`: `(surface_type_idx, name, scale)`.
pub fn region_overrides_for_material(table: &SurfaceMaterialTable, material_id: u16) -> Vec<(usize, &'static str, f64)> {
    let mut out = Vec::new();
    for (&ty, rule) in &table.rules {
        if let (Some(surface), Some(&scale)) = (SURFACE_TYPES.get(ty), rule.scale.get(&material_id)) {
            out.push((ty, surface.name, scale));
        }
    }
    out
}

/// Combined snapshot of a body's surface-material table and look file for unified Undo / Redo.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialSnapshot {
    pub table: SurfaceMaterialTable,
    pub look: LookFile,
}

/// Bounded undo/redo stack over [`MaterialSnapshot`] with optional drag-gesture coalescing.
#[derive(Clone, Debug)]
pub struct MaterialHistory {
    past: Vec<MaterialSnapshot>,
    future: Vec<MaterialSnapshot>,
    max_entries: usize,
    active_coalesce_tag: Option<u64>,
}

impl Default for MaterialHistory {
    fn default() -> Self {
        Self::new(DEFAULT_HISTORY_LIMIT)
    }
}

impl MaterialHistory {
    pub fn new(max_entries: usize) -> Self {
        Self { past: Vec::new(), future: Vec::new(), max_entries: max_entries.max(1), active_coalesce_tag: None }
    }

    /// Records a discrete pre-edit snapshot, clearing any redo branch.
    pub fn record(&mut self, before: MaterialSnapshot) {
        self.active_coalesce_tag = None;
        self.push_past(before);
    }

    /// Records a pre-edit snapshot for a continuous drag/slider gesture keyed by `tag`.
    /// Repeated frames with the same `tag` coalesce into a single undo step until `end_coalesce()`
    /// or another action occurs.
    pub fn record_coalesced(&mut self, before: MaterialSnapshot, tag: u64) {
        if self.active_coalesce_tag == Some(tag) {
            return;
        }
        self.active_coalesce_tag = Some(tag);
        self.push_past(before);
    }

    /// Ends the active coalesced drag gesture so the next edit opens a fresh undo step.
    pub fn end_coalesce(&mut self) {
        self.active_coalesce_tag = None;
    }

    fn push_past(&mut self, before: MaterialSnapshot) {
        if self.past.last() == Some(&before) {
            self.future.clear();
            return;
        }
        if self.past.len() >= self.max_entries {
            self.past.remove(0);
        }
        self.past.push(before);
        self.future.clear();
    }

    /// Pops the previous snapshot and pushes `current` onto the redo stack.
    pub fn undo(&mut self, current: MaterialSnapshot) -> Option<MaterialSnapshot> {
        let prev = self.past.pop()?;
        self.active_coalesce_tag = None;
        if self.future.len() >= self.max_entries {
            self.future.remove(0);
        }
        self.future.push(current);
        Some(prev)
    }

    /// Pops the next redo snapshot and pushes `current` back onto the undo stack.
    pub fn redo(&mut self, current: MaterialSnapshot) -> Option<MaterialSnapshot> {
        let next = self.future.pop()?;
        self.active_coalesce_tag = None;
        if self.past.len() >= self.max_entries {
            self.past.remove(0);
        }
        self.past.push(current);
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn undo_len(&self) -> usize {
        self.past.len()
    }

    pub fn redo_len(&self) -> usize {
        self.future.len()
    }

    pub fn clear(&mut self) {
        self.past.clear();
        self.future.clear();
        self.active_coalesce_tag = None;
    }
}
