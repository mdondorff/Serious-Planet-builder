//! Pure-`std` TOML extractors for `cargo xtask cockpit` v2 (`1N`, `BUILD-064`):
//! extracts `[surface_material.<body>]` and `[relief.<body>]` trapezoid tables from `WorldDefinition` TOML files
//! and flattens `.look.toml` key-value pairs for offline curve charts and config diffing without external crates.

use super::JsonVal;
use std::collections::{BTreeMap, BTreeSet};

/// One `[a, b, c, d]` trapezoid curve bound to a driver name.
#[derive(Clone, Debug, PartialEq)]
pub struct DriverCurve {
    pub driver: String,
    pub corners: [f64; 4],
}

/// One extracted entry from `[[surface_material.<body>.material]]` or `[[relief.<body>.recipe]]`.
#[derive(Clone, Debug, PartialEq)]
pub struct CurveEntry {
    pub name: String,
    pub fallback: bool,
    pub method: Option<String>,
    pub amplitude_m: Option<f64>,
    pub slope_floor: Option<f64>,
    pub response_slope_deg: Option<[f64; 4]>,
    pub response_height_over_sea_m: Option<[f64; 4]>,
    pub when: Vec<DriverCurve>,
}

/// Extracted material and relief tables from one `WorldDefinition` TOML file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldCurves {
    pub label: String,
    pub path: String,
    pub material_blend_power: Option<u64>,
    pub materials: Vec<CurveEntry>,
    pub relief_blend_power: Option<u64>,
    pub reliefs: Vec<CurveEntry>,
}

/// One row of a `.look.toml` comparison diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookDiffRow {
    pub key: String,
    pub primary: Option<String>,
    pub compare: Option<String>,
    pub status: &'static str,
}

/// Strip `# ...` comments outside quoted strings.
fn strip_toml_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_double => escaped = true,
            '"' if !in_single => in_double = !in_double,
            '\'' if !in_double => in_single = !in_single,
            '#' if !in_single && !in_double => return &line[..i],
            _ => {}
        }
    }
    line
}

fn unquote(raw: &str) -> String {
    let s = raw.trim();
    if s.len() >= 2 && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\''))) {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn parse_trapezoid(raw: &str) -> Option<[f64; 4]> {
    let s = raw.trim().strip_prefix('[')?.strip_suffix(']')?;
    let parts: Vec<&str> = s.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.len() != 4 {
        return None;
    }
    let mut out = [0.0; 4];
    for (dst, part) in out.iter_mut().zip(parts) {
        let v = part.parse::<f64>().ok()?;
        if !v.is_finite() {
            return None;
        }
        *dst = if v == 0.0 { 0.0 } else { v };
    }
    Some(out)
}

/// Splits top-level comma-separated entries inside `{ ... }` respecting nested `[...]`.
fn split_inline_table(raw: &str) -> Vec<&str> {
    let inner = raw.trim().strip_prefix('{').and_then(|s| s.strip_suffix('}')).unwrap_or("");
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, ch) in inner.char_indices() {
        match ch {
            '[' | '{' => depth += 1,
            ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(inner[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail = inner[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn parse_when_inline(raw: &str) -> Vec<DriverCurve> {
    let mut out = Vec::new();
    for item in split_inline_table(raw) {
        let Some((k, v)) = item.split_once('=') else { continue };
        let driver = unquote(k);
        if let Some(corners) = parse_trapezoid(v) {
            out.push(DriverCurve { driver, corners });
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveSection {
    None,
    MaterialHeader,
    MaterialEntry,
    MaterialWhen,
    ReliefHeader,
    ReliefEntry,
    ReliefWhen,
}

/// Extracts `[surface_material.*]` and `[relief.*]` trapezoid curves from a `WorldDefinition` TOML string.
pub fn parse_world_curves(label: &str, path: &str, text: &str) -> WorldCurves {
    let mut out = WorldCurves { label: label.to_string(), path: path.to_string(), ..WorldCurves::default() };
    let mut sec = ActiveSection::None;

    for raw_line in text.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(arr_hdr) = line.strip_prefix("[[").and_then(|s| s.strip_suffix("]]")) {
            let h = arr_hdr.trim();
            if h.starts_with("surface_material.") && h.ends_with(".material") {
                out.materials.push(CurveEntry {
                    name: format!("material-{}", out.materials.len()),
                    fallback: false,
                    method: None,
                    amplitude_m: None,
                    slope_floor: None,
                    response_slope_deg: None,
                    response_height_over_sea_m: None,
                    when: Vec::new(),
                });
                sec = ActiveSection::MaterialEntry;
            } else if h.starts_with("relief.") && h.ends_with(".recipe") {
                out.reliefs.push(CurveEntry {
                    name: format!("recipe-{}", out.reliefs.len()),
                    fallback: false,
                    method: None,
                    amplitude_m: None,
                    slope_floor: None,
                    response_slope_deg: None,
                    response_height_over_sea_m: None,
                    when: Vec::new(),
                });
                sec = ActiveSection::ReliefEntry;
            } else {
                sec = ActiveSection::None;
            }
            continue;
        }
        if let Some(tbl_hdr) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            let h = tbl_hdr.trim();
            if h.starts_with("surface_material.") && h.ends_with(".material.when") {
                sec = ActiveSection::MaterialWhen;
            } else if h.starts_with("relief.") && h.ends_with(".recipe.when") {
                sec = ActiveSection::ReliefWhen;
            } else if h.starts_with("surface_material.") && h.matches('.').count() == 1 {
                sec = ActiveSection::MaterialHeader;
            } else if h.starts_with("relief.") && h.matches('.').count() == 1 {
                sec = ActiveSection::ReliefHeader;
            } else {
                sec = ActiveSection::None;
            }
            continue;
        }

        let Some((lhs, rhs)) = line.split_once('=') else { continue };
        let key = lhs.trim();
        let val = rhs.trim();

        match sec {
            ActiveSection::MaterialHeader => {
                if key == "blend_power" {
                    out.material_blend_power = val.parse::<u64>().ok();
                }
            }
            ActiveSection::ReliefHeader => {
                if key == "blend_power" {
                    out.relief_blend_power = val.parse::<u64>().ok();
                }
            }
            ActiveSection::MaterialEntry => {
                if let Some(cur) = out.materials.last_mut() {
                    apply_entry_kv(cur, key, val);
                }
            }
            ActiveSection::MaterialWhen => {
                if let (Some(cur), Some(corners)) = (out.materials.last_mut(), parse_trapezoid(val)) {
                    cur.when.push(DriverCurve { driver: unquote(key), corners });
                }
            }
            ActiveSection::ReliefEntry => {
                if let Some(cur) = out.reliefs.last_mut() {
                    apply_entry_kv(cur, key, val);
                }
            }
            ActiveSection::ReliefWhen => {
                if let (Some(cur), Some(corners)) = (out.reliefs.last_mut(), parse_trapezoid(val)) {
                    cur.when.push(DriverCurve { driver: unquote(key), corners });
                }
            }
            ActiveSection::None => {}
        }
    }

    out
}

fn apply_entry_kv(cur: &mut CurveEntry, key: &str, val: &str) {
    match key {
        "name" => cur.name = unquote(val),
        "fallback" => cur.fallback = val == "true",
        "method" => cur.method = Some(unquote(val)),
        "amplitude_m" => cur.amplitude_m = val.parse::<f64>().ok().filter(|v| v.is_finite()),
        "slope_floor" => cur.slope_floor = val.parse::<f64>().ok().filter(|v| v.is_finite()),
        "response_slope_deg" => cur.response_slope_deg = parse_trapezoid(val),
        "response_height_over_sea_m" => cur.response_height_over_sea_m = parse_trapezoid(val),
        "when" => cur.when.extend(parse_when_inline(val)),
        _ => {
            if let Some(driver) = key.strip_prefix("when.") {
                if let Some(corners) = parse_trapezoid(val) {
                    cur.when.push(DriverCurve { driver: unquote(driver), corners });
                }
            }
        }
    }
}

/// Flattens a `.look.toml` file into sorted `(section.key, value)` pairs.
pub fn flatten_toml_kv(text: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut section = String::new();
    let mut array_counts: BTreeMap<String, usize> = BTreeMap::new();

    for raw_line in text.lines() {
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(arr_hdr) = line.strip_prefix("[[").and_then(|s| s.strip_suffix("]]")) {
            let name = arr_hdr.trim().to_string();
            let idx = array_counts.entry(name.clone()).or_insert(0);
            section = format!("{name}[{idx}]");
            *idx += 1;
            continue;
        }
        if let Some(tbl_hdr) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = tbl_hdr.trim().to_string();
            continue;
        }
        if let Some((lhs, rhs)) = line.split_once('=') {
            let key = lhs.trim();
            let full = if section.is_empty() { key.to_string() } else { format!("{section}.{key}") };
            out.insert(full, rhs.trim().to_string());
        }
    }
    out
}

/// Computes a deterministic sorted key diff between two `.look.toml` documents.
pub fn diff_look_maps(primary: &BTreeMap<String, String>, compare: &BTreeMap<String, String>) -> Vec<LookDiffRow> {
    let mut keys = BTreeSet::new();
    keys.extend(primary.keys().cloned());
    keys.extend(compare.keys().cloned());
    let mut rows = Vec::with_capacity(keys.len());
    for k in keys {
        let a = primary.get(&k).cloned();
        let b = compare.get(&k).cloned();
        let status = match (&a, &b) {
            (Some(va), Some(vb)) if va == vb => "same",
            (Some(_), Some(_)) => "changed",
            (Some(_), None) => "removed",
            (None, Some(_)) => "added",
            (None, None) => continue,
        };
        rows.push(LookDiffRow { key: k, primary: a, compare: b, status });
    }
    rows
}

fn num_json(v: f64) -> JsonVal {
    let v = if v == 0.0 { 0.0 } else { v };
    JsonVal::Num(format!("{v:?}"))
}

fn trap_json(t: [f64; 4]) -> JsonVal {
    JsonVal::Arr(t.into_iter().map(num_json).collect())
}

fn entry_json(e: &CurveEntry) -> JsonVal {
    JsonVal::Obj(vec![
        ("name".into(), JsonVal::Str(e.name.clone())),
        ("fallback".into(), JsonVal::Bool(e.fallback)),
        ("method".into(), e.method.as_ref().map_or(JsonVal::Null, |m| JsonVal::Str(m.clone()))),
        ("amplitude_m".into(), e.amplitude_m.map_or(JsonVal::Null, num_json)),
        ("slope_floor".into(), e.slope_floor.map_or(JsonVal::Null, num_json)),
        ("response_slope_deg".into(), e.response_slope_deg.map_or(JsonVal::Null, trap_json)),
        ("response_height_over_sea_m".into(), e.response_height_over_sea_m.map_or(JsonVal::Null, trap_json)),
        (
            "when".into(),
            JsonVal::Arr(
                e.when
                    .iter()
                    .map(|c| {
                        JsonVal::Obj(vec![("driver".into(), JsonVal::Str(c.driver.clone())), ("corners".into(), trap_json(c.corners))])
                    })
                    .collect(),
            ),
        ),
    ])
}

pub fn world_curves_json(w: &WorldCurves) -> JsonVal {
    JsonVal::Obj(vec![
        ("label".into(), JsonVal::Str(w.label.clone())),
        ("path".into(), JsonVal::Str(w.path.clone())),
        ("material_blend_power".into(), w.material_blend_power.map_or(JsonVal::Null, |p| JsonVal::Num(p.to_string()))),
        ("materials".into(), JsonVal::Arr(w.materials.iter().map(entry_json).collect())),
        ("relief_blend_power".into(), w.relief_blend_power.map_or(JsonVal::Null, |p| JsonVal::Num(p.to_string()))),
        ("reliefs".into(), JsonVal::Arr(w.reliefs.iter().map(entry_json).collect())),
    ])
}

pub fn look_diff_json(primary_path: Option<&str>, compare_path: Option<&str>, rows: &[LookDiffRow]) -> JsonVal {
    JsonVal::Obj(vec![
        ("primary_path".into(), primary_path.map_or(JsonVal::Null, |p| JsonVal::Str(p.to_string()))),
        ("compare_path".into(), compare_path.map_or(JsonVal::Null, |p| JsonVal::Str(p.to_string()))),
        (
            "rows".into(),
            JsonVal::Arr(
                rows.iter()
                    .map(|r| {
                        JsonVal::Obj(vec![
                            ("key".into(), JsonVal::Str(r.key.clone())),
                            ("primary".into(), r.primary.as_ref().map_or(JsonVal::Null, |v| JsonVal::Str(v.clone()))),
                            ("compare".into(), r.compare.as_ref().map_or(JsonVal::Null, |v| JsonVal::Str(v.clone()))),
                            ("status".into(), JsonVal::Str(r.status.to_string())),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}
