//! Live cursor material and driver probe (GEN-221, WDEF-021, ADR 0138): pure-CPU, GPU-free inspection
//! model over a body's [`SurfaceMaterialTable`] and an 11-channel driver vector.
//!
//! Uses exact `f64` trapezoid arithmetic matching `GEN-221` and `libm` for transcendentals (`CON-11`, `CON-14`).

use planet_world_def::region::SURFACE_TYPES;
use planet_world_def::surface_material::{Entry, SurfaceMaterialTable, BREAKUP_CHANNEL, DRIVER_CHANNELS};

/// Display metadata for the 11 canonical driver channels in [`DRIVER_CHANNELS`] order.
const DRIVER_META: [(&str, &str); 11] = [
    ("Slope", ""),
    ("Height", "m"),
    ("Liquid depth", "m"),
    ("Temperature", "°C"),
    ("Precipitation", "mm/yr"),
    ("Soil depth", "m"),
    ("Moisture", ""),
    ("Insolation", ""),
    ("Fill depth", "m"),
    ("Erosion depth", "m"),
    ("Break-up", ""),
];

fn clean_zero(v: f64) -> f64 {
    if v == 0.0 {
        0.0
    } else {
        v
    }
}

/// Formats one canonical driver channel value for human-readable inspection.
fn format_driver(index: usize, value: f64) -> String {
    if !value.is_finite() {
        return format!("{value}");
    }
    let v = clean_zero(value);
    match index {
        0 => {
            let deg = clean_zero(libm::acos(v.clamp(-1.0, 1.0)).to_degrees());
            format!("{v:.3} ({deg:.1}°)")
        }
        1 => format!("{v:.1} m"),
        2 | 5 | 8 | 9 => format!("{v:.2} m"),
        3 => format!("{v:.1} °C"),
        4 => format!("{v:.0} mm/yr"),
        6 | 7 | 10 => format!("{v:.3}"),
        _ => format!("{v:.3}"),
    }
}

/// One driver channel reading at the probed point, with any active region bias.
#[derive(Clone, Debug, PartialEq)]
pub struct DriverReading {
    pub index: usize,
    pub name: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub value: f64,
    pub bias: f64,
    pub formatted: String,
}

/// Role of a material entry inside [`SurfaceMaterialTable`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryRole {
    Substrate,
    Overlay,
    Fallback,
}

/// Which segment of a trapezoid response an effective input falls on (`GEN-221`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResponseState {
    ZeroBelow,
    Rising,
    Plateau,
    Falling,
    ZeroAbove,
}

/// Evaluates a `GEN-221` trapezoid response `[a, b, c, d]` at `x`, returning `(value, state)`.
pub fn evaluate_trapezoid(at: [f64; 4], x: f64) -> (f64, ResponseState) {
    let [a, b, c, d] = at;
    if b <= x && x <= c {
        (1.0, ResponseState::Plateau)
    } else if a < x && x < b {
        ((x - a) / (b - a), ResponseState::Rising)
    } else if c < x && x < d {
        ((d - x) / (d - c), ResponseState::Falling)
    } else if x <= a {
        (0.0, ResponseState::ZeroBelow)
    } else if x >= d {
        (0.0, ResponseState::ZeroAbove)
    } else {
        (0.0, ResponseState::ZeroBelow)
    }
}

/// Trace of one trapezoid response contributing to a material's suitability or coverage.
#[derive(Clone, Debug, PartialEq)]
pub struct ResponseTrace {
    pub channel: usize,
    pub channel_name: &'static str,
    pub effective_x: f64,
    pub at: [f64; 4],
    pub breakup: f64,
    pub value: f64,
    pub state: ResponseState,
}

/// One material's evaluated weight, raw response, rule scale, and response trace at the probed point.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialWeightRow {
    pub id: u16,
    pub name: String,
    pub role: EntryRole,
    pub weight: f64,
    pub raw_response: f64,
    pub rule_scale: f64,
    pub responses: Vec<ResponseTrace>,
}

/// Complete cursor material and driver probe result for UI inspection (`GEN-221`).
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialProbe {
    pub drivers: Vec<DriverReading>,
    pub weights: Vec<MaterialWeightRow>,
    pub dominant_id: u16,
    pub dominant_name: String,
    pub dominant_weight: f64,
    pub fallback_id: u16,
    pub fallback_weight: f64,
    pub fallback_active: bool,
    pub surface_type_name: Option<String>,
}

fn material_name(table: &SurfaceMaterialTable, id: u16) -> String {
    table.name(id).map(str::to_string).unwrap_or_else(|| format!("#{id}"))
}

impl MaterialProbe {
    /// Evaluates `table` on the 11-channel `drivers` vector and optional region `surface_type`
    /// using the exact `GEN-221` trapezoid, substrate normalization, overlay attenuation, and fallback rules.
    pub fn from_drivers(table: &SurfaceMaterialTable, drivers: [f64; 11], surface_type: Option<usize>) -> MaterialProbe {
        let rule = surface_type.and_then(|t| table.rules.get(&t));
        let bias_of = |c: usize| rule.and_then(|r| r.bias.get(&c)).copied().unwrap_or(0.0);
        let scale_of = |m: u16| rule.and_then(|r| r.scale.get(&m)).copied().unwrap_or(1.0);

        let readings: Vec<DriverReading> = DRIVER_CHANNELS
            .iter()
            .enumerate()
            .map(|(index, &name)| {
                let (label, unit) = DRIVER_META[index];
                let value = drivers[index];
                let bias = bias_of(index);
                DriverReading { index, name, label, unit, value, bias, formatted: format_driver(index, value) }
            })
            .collect();

        let eval_entry = |entry: &Entry| -> (f64, f64, Vec<ResponseTrace>) {
            let rule_scale = scale_of(entry.material);
            let mut product = rule_scale;
            let mut traces = Vec::with_capacity(entry.responses.len());
            let b = drivers[BREAKUP_CHANNEL];
            for resp in &entry.responses {
                let ch = resp.channel;
                let base = drivers.get(ch).copied().unwrap_or(0.0);
                let channel_name = DRIVER_CHANNELS.get(ch).copied().unwrap_or("?");
                let effective_x = base + bias_of(ch) + resp.breakup * (b - 0.5);
                let (value, state) = evaluate_trapezoid(resp.at, effective_x);
                product *= value;
                traces.push(ResponseTrace { channel: ch, channel_name, effective_x, at: resp.at, breakup: resp.breakup, value, state });
            }
            (product, rule_scale, traces)
        };

        // Substrates: product of responses scaled by any active surface-type rule.
        let mut sub_evals: Vec<(u16, f64, f64, Vec<ResponseTrace>)> = Vec::with_capacity(table.substrates.len());
        let mut s = 0.0;
        for entry in &table.substrates {
            let (suit, rule_scale, traces) = eval_entry(entry);
            s += suit;
            sub_evals.push((entry.material, suit, rule_scale, traces));
        }
        let denom = s.max(1.0);

        // Overlays: topmost down (`table.overlays` is lowest first).
        let mut left = 1.0;
        let mut overlay_rows: Vec<MaterialWeightRow> = Vec::with_capacity(table.overlays.len());
        for entry in table.overlays.iter().rev() {
            let (prod, rule_scale, traces) = eval_entry(entry);
            let cov = prod.clamp(0.0, 1.0);
            let weight = clean_zero(cov * left);
            left *= 1.0 - cov;
            overlay_rows.push(MaterialWeightRow {
                id: entry.material,
                name: material_name(table, entry.material),
                role: EntryRole::Overlay,
                weight,
                raw_response: clean_zero(cov),
                rule_scale,
                responses: traces,
            });
        }

        let mut weights: Vec<MaterialWeightRow> = Vec::with_capacity(table.materials.len().max(sub_evals.len() + overlay_rows.len() + 1));
        let mut seen_ids: Vec<u16> = Vec::with_capacity(table.materials.len());

        for (id, suit, rule_scale, traces) in sub_evals {
            seen_ids.push(id);
            weights.push(MaterialWeightRow {
                id,
                name: material_name(table, id),
                role: EntryRole::Substrate,
                weight: clean_zero(left * suit / denom),
                raw_response: clean_zero(suit),
                rule_scale,
                responses: traces,
            });
        }

        let fallback_raw = (1.0 - s).max(0.0);
        let fallback_weight = clean_zero(left * fallback_raw);
        if table.name(table.fallback).is_some() || !table.materials.is_empty() {
            seen_ids.push(table.fallback);
            weights.push(MaterialWeightRow {
                id: table.fallback,
                name: material_name(table, table.fallback),
                role: EntryRole::Fallback,
                weight: fallback_weight,
                raw_response: clean_zero(fallback_raw),
                rule_scale: 1.0,
                responses: Vec::new(),
            });
        }

        for row in overlay_rows {
            seen_ids.push(row.id);
            weights.push(row);
        }

        // Include any declared material in `table.materials` not referenced as substrate/overlay/fallback.
        for (id, name) in &table.materials {
            if !seen_ids.contains(id) {
                weights.push(MaterialWeightRow {
                    id: *id,
                    name: name.clone(),
                    role: EntryRole::Substrate,
                    weight: 0.0,
                    raw_response: 0.0,
                    rule_scale: scale_of(*id),
                    responses: Vec::new(),
                });
            }
        }

        weights.sort_by(|a, b| b.weight.total_cmp(&a.weight).then_with(|| a.id.cmp(&b.id)));

        let (dominant_id, dominant_name, dominant_weight) = match weights.first() {
            Some(top) => (top.id, top.name.clone(), top.weight),
            None => (0, String::new(), 0.0),
        };

        let surface_type_name = surface_type.and_then(|idx| SURFACE_TYPES.get(idx)).map(|st| st.name.to_string());

        MaterialProbe {
            drivers: readings,
            weights,
            dominant_id,
            dominant_name,
            dominant_weight,
            fallback_id: table.fallback,
            fallback_weight,
            fallback_active: fallback_weight > 0.0,
            surface_type_name,
        }
    }

    /// Concise one-line summary of the active material mix, e.g. `"grass 64% · rock 36%"` or `"rock 100% (fallback)"`.
    pub fn summary(&self) -> String {
        if self.weights.is_empty() {
            return "no materials".to_string();
        }
        let format_row = |row: &MaterialWeightRow| -> String {
            let pct = clean_zero(row.weight * 100.0);
            if row.role == EntryRole::Fallback && self.fallback_active {
                format!("{} {pct:.0}% (fallback)", row.name)
            } else {
                format!("{} {pct:.0}%", row.name)
            }
        };
        let parts: Vec<String> = self.weights.iter().filter(|r| r.weight >= 0.005).take(4).map(format_row).collect();
        if parts.is_empty() {
            format_row(&self.weights[0])
        } else {
            parts.join(" · ")
        }
    }
}
