//! Pure-CPU Cover Suitability & Equal-Area Placement-Cell Prototype (`2E`, aligned with proposed
//! `ADR 0145` and `docs/epics/instancing.md` `O1` / `IC1`–`IC3` / `IC9`).
//!
//! GPU-free and isolated in `crates/editor` without bumping `WorldDefinition::SCHEMA_VERSION` or
//! touching hot crates (`crates/world-def`, `crates/generators`, `crates/render`, `crates/frame`)
//! while `ADR 0145` awaits acceptance and `docs/epics/instancing.md` sequences `O2` before `O1`.
//!
//! Implements:
//! - [`CoverKindTable`] with [`CoverClass`] (`Rock`, `GroundCover`, `Shrub`; no trees per owner
//!   2026-12-05), compatibility factors in `[0, 1]` per surface material, `WDEF-021` trapezoid
//!   driver responses, bounded per-surface-type region scales, validation, canonical hashing,
//!   canonical TOML round-trip, and [`CoverKindTable::barren`] / [`CoverKindTable::earth_starter`]
//!   presets (`IC1`, `Q4`).
//! - [`evaluate_cover_suitability`]: exact `ADR 0145` point 5 suitability over `GEN-221`
//!   [`MaterialProbe`] weights with `max(S_class, 1)` class normalization and exact candidate
//!   liquid and slope exclusion gates (`IC9`).
//! - [`place_cell`] and [`thin_keep`]: fixed physical placement cells derived from `body.radius_m`
//!   (`ADR 0108`, never LOD tiles per `CON-30`), true `f64` spherical area candidate counts,
//!   shared-border density lattice (`IC2`), deterministic progressive R2 stencil with cell-hashed
//!   Cranley-Patterson shift & rotation, cell-local `f32` offsets (`CON-11`), and normalized
//!   progressive rank for smooth distance thinning (`IC3`, `ADR 0145` point 8).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use planet_core::cube::face_to_direction;
use planet_core::hash::{hash_u64s, HASH_VERSION};
use planet_core::{Face, TangentWarp, TileId, Vec3};
use planet_world_def::region::SURFACE_TYPES;
use planet_world_def::surface_material::{channel_index, Response, SurfaceMaterialTable, BREAKUP_CHANNEL, DRIVER_CHANNELS, MAX_RESPONSES};

use crate::material_probe::{evaluate_trapezoid, MaterialProbe};

/// Maximum cover kinds permitted in one [`CoverKindTable`].
pub const MAX_COVER_KINDS: usize = 32;
/// Maximum suitability scale multiplier a `WDEF-012` region surface-type rule may apply to a kind (`ADR 0145` point 4).
pub const MAX_REGION_KIND_SCALE: f64 = 4.0;
/// Number of shared-border density lattice intervals per placement cell side (`(LATTICE_N + 1)^2` corners).
pub const LATTICE_INTERVALS: usize = 8;
/// Default physical finite-difference baseline in metres for [`canonical_surface_normal`] (`ADR 0145` point 5).
pub const DEFAULT_NORMAL_BASELINE_M: f64 = 1.0;
/// Safety cap on candidates emitted by one [`place_cell`] call when testing coarse cells.
pub const MAX_CELL_CANDIDATES: usize = 65_536;

const COVER_TABLE_HASH_TAG: u64 = 0x636f_7672;
const CELL_HASH_TAG: u64 = 0x706c_6365;
const NI: f64 = f64::NEG_INFINITY;
const PI: f64 = f64::INFINITY;

/// Cover class (`ADR 0145` point 4; trees stay explicitly out of scope per owner 2026-12-05).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CoverClass {
    Rock,
    GroundCover,
    Shrub,
}

impl CoverClass {
    pub const ALL: [CoverClass; 3] = [CoverClass::Rock, CoverClass::GroundCover, CoverClass::Shrub];

    pub const fn name(self) -> &'static str {
        match self {
            CoverClass::Rock => "rock",
            CoverClass::GroundCover => "ground_cover",
            CoverClass::Shrub => "shrub",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == s)
    }

    /// Default fixed physical placement-cell edge in metres for this class (`ADR 0145` point 2).
    pub const fn default_cell_edge_m(self) -> f64 {
        match self {
            CoverClass::Rock => 128.0,
            CoverClass::GroundCover => 32.0,
            CoverClass::Shrub => 64.0,
        }
    }

    /// Default class-level stencil spacing in metres (`docs/design/instancing-testability.md` §3).
    pub const fn default_spacing_m(self) -> f64 {
        match self {
            CoverClass::Rock => 6.0,
            CoverClass::GroundCover => 1.0,
            CoverClass::Shrub => 4.0,
        }
    }

    const fn tag(self) -> u64 {
        match self {
            CoverClass::Rock => 1,
            CoverClass::GroundCover => 2,
            CoverClass::Shrub => 3,
        }
    }
}

/// One cover archetype inside a [`CoverKindTable`] (`ADR 0145` point 4).
#[derive(Clone, Debug, PartialEq)]
pub struct CoverKind {
    pub id: u16,
    pub name: String,
    pub class: CoverClass,
    /// Reference spacing in metres (`> 0`).
    pub spacing_m: f64,
    /// Candidate slope exclusion cutoff in degrees, in `(0, 90]` (`ADR 0145` point 5, `IC9`).
    pub slope_max_deg: f64,
    /// Compatibility factor in `[0, 1]` keyed by surface material id (`WDEF-021`).
    pub compat: BTreeMap<u16, f64>,
    /// Trapezoid driver responses over `GEN-221`'s 11 [`DRIVER_CHANNELS`].
    pub responses: Vec<Response>,
}

/// Per-body cover kind table (`ADR 0145` point 4; prototype in `crates/editor` pending `O1` schema step).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverKindTable {
    pub kinds: Vec<CoverKind>,
    /// Per `WDEF-012` surface-type index: `(kind_id -> suitability scale in [0, MAX_REGION_KIND_SCALE])`.
    pub rules: BTreeMap<usize, BTreeMap<u16, f64>>,
}

fn canonical_bits(v: f64) -> u64 {
    if v == 0.0 {
        0.0f64.to_bits()
    } else {
        v.to_bits()
    }
}

fn resp(channel: &str, at: [f64; 4], breakup: f64) -> Response {
    Response { channel: channel_index(channel).expect("canonical GEN-221 driver channel"), at, breakup }
}

fn valid_kind_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

impl CoverKindTable {
    /// Barren preset (`IC1`): empty table; a body without a kind table places zero cover and never inherits Earth's (`ADR 0145` point 4).
    pub fn barren() -> Self {
        Self::default()
    }

    /// Earth starter preset matching `docs/design/instancing-testability.md` Q4 (2 rocks, 2 grasses, 1 shrub; zero trees)
    /// bound to `SurfaceMaterialTable::earth()` material IDs (1=rock, 2=scree, 3=soil, 4=grass, 5=sand, 10=forest).
    pub fn earth_starter() -> Self {
        let mut boulder_compat = BTreeMap::new();
        boulder_compat.insert(1, 0.90);
        boulder_compat.insert(2, 0.70);
        boulder_compat.insert(3, 0.40);
        boulder_compat.insert(4, 0.35);
        boulder_compat.insert(5, 0.15);
        boulder_compat.insert(10, 0.30);

        let mut talus_compat = BTreeMap::new();
        talus_compat.insert(2, 1.00);
        talus_compat.insert(1, 0.85);
        talus_compat.insert(3, 0.30);

        let mut meadow_compat = BTreeMap::new();
        meadow_compat.insert(4, 1.00);
        meadow_compat.insert(10, 0.80);
        meadow_compat.insert(3, 0.50);

        let mut tuft_compat = BTreeMap::new();
        tuft_compat.insert(4, 0.70);
        tuft_compat.insert(3, 0.65);
        tuft_compat.insert(2, 0.40);
        tuft_compat.insert(1, 0.25);

        let mut shrub_compat = BTreeMap::new();
        shrub_compat.insert(10, 1.00);
        shrub_compat.insert(4, 0.85);
        shrub_compat.insert(3, 0.65);

        let kinds = vec![
            CoverKind {
                id: 1,
                name: "boulder".to_string(),
                class: CoverClass::Rock,
                spacing_m: 6.0,
                slope_max_deg: 42.0,
                compat: boulder_compat,
                responses: vec![resp("slope_cos", [0.70, 0.80, PI, PI], 0.04), resp("liquid_depth_m", [NI, NI, 0.0, 0.05], 0.0)],
            },
            CoverKind {
                id: 2,
                name: "talus_rock".to_string(),
                class: CoverClass::Rock,
                spacing_m: 4.5,
                slope_max_deg: 48.0,
                compat: talus_compat,
                responses: vec![
                    // Talus scree band ~28..42 deg (cos ~0.74..0.88) below steep faces with deposit (`instancing-testability.md` §3).
                    resp("slope_cos", [0.70, 0.78, 0.86, 0.92], 0.04),
                    resp("fill_depth_m", [0.0, 0.15, PI, PI], 0.05),
                    resp("liquid_depth_m", [NI, NI, 0.0, 0.05], 0.0),
                ],
            },
            CoverKind {
                id: 3,
                name: "meadow_grass".to_string(),
                class: CoverClass::GroundCover,
                spacing_m: 1.0,
                slope_max_deg: 32.0,
                compat: meadow_compat,
                responses: vec![
                    resp("temperature_c", [-2.0, 4.0, 32.0, 40.0], 2.0),
                    resp("precipitation_mm", [250.0, 550.0, PI, PI], 120.0),
                    resp("soil_depth_m", [0.05, 0.25, PI, PI], 0.05),
                    resp("liquid_depth_m", [NI, NI, 0.0, 0.05], 0.0),
                ],
            },
            CoverKind {
                id: 4,
                name: "alpine_tuft".to_string(),
                class: CoverClass::GroundCover,
                spacing_m: 1.2,
                slope_max_deg: 38.0,
                compat: tuft_compat,
                responses: vec![
                    resp("temperature_c", [-8.0, -2.0, 10.0, 18.0], 2.0),
                    resp("precipitation_mm", [180.0, 400.0, PI, PI], 100.0),
                    resp("liquid_depth_m", [NI, NI, 0.0, 0.05], 0.0),
                ],
            },
            CoverKind {
                id: 5,
                name: "low_shrub".to_string(),
                class: CoverClass::Shrub,
                spacing_m: 4.0,
                slope_max_deg: 28.0,
                compat: shrub_compat,
                responses: vec![
                    resp("temperature_c", [0.0, 6.0, 30.0, 38.0], 2.0),
                    resp("precipitation_mm", [350.0, 700.0, PI, PI], 120.0),
                    resp("soil_depth_m", [0.15, 0.45, PI, PI], 0.05),
                    resp("liquid_depth_m", [NI, NI, 0.0, 0.05], 0.0),
                ],
            },
        ];

        Self { kinds, rules: BTreeMap::new() }
    }

    /// Returns the kind matching `id`, if present.
    pub fn kind(&self, id: u16) -> Option<&CoverKind> {
        self.kinds.iter().find(|k| k.id == id)
    }

    /// Validates all table invariants, returning `Some(reason)` on the first violation.
    /// When `mat_table` is supplied, also checks that every `compat` key names a material in `mat_table`.
    pub fn refusal(&self, mat_table: Option<&SurfaceMaterialTable>) -> Option<String> {
        if self.kinds.len() > MAX_COVER_KINDS {
            return Some(format!("at most {MAX_COVER_KINDS} cover kinds are allowed, got {}", self.kinds.len()));
        }
        let mut seen_ids = BTreeSet::new();
        let mut seen_names = BTreeSet::new();
        let mut prev_id = 0u16;
        for k in &self.kinds {
            if k.id == 0 {
                return Some(format!("kind '{}': id must be >= 1", k.name));
            }
            if k.id <= prev_id {
                return Some(format!("kind '{}' (id {}): kinds must be strictly sorted by id", k.name, k.id));
            }
            prev_id = k.id;
            seen_ids.insert(k.id);
            if !valid_kind_name(&k.name) {
                return Some(format!("kind id {}: invalid name '{}' (use lowercase ASCII, digits, '_' or '-')", k.id, k.name));
            }
            if !seen_names.insert(k.name.as_str()) {
                return Some(format!("duplicate cover kind name '{}'", k.name));
            }
            if !k.spacing_m.is_finite() || k.spacing_m <= 0.0 {
                return Some(format!("kind '{}': spacing_m must be finite > 0, got {}", k.name, k.spacing_m));
            }
            if !k.slope_max_deg.is_finite() || !(k.slope_max_deg > 0.0 && k.slope_max_deg <= 90.0) {
                return Some(format!("kind '{}': slope_max_deg must be in (0, 90], got {}", k.name, k.slope_max_deg));
            }
            if k.responses.len() > MAX_RESPONSES {
                return Some(format!("kind '{}': at most {MAX_RESPONSES} responses allowed, got {}", k.name, k.responses.len()));
            }
            for (&mat_id, &factor) in &k.compat {
                if !factor.is_finite() || !(0.0..=1.0).contains(&factor) {
                    return Some(format!("kind '{}': compat[{mat_id}] must be in [0, 1], got {factor}", k.name));
                }
                if let Some(mt) = mat_table {
                    if mt.name(mat_id).is_none() {
                        return Some(format!("kind '{}': compat references unknown surface material id {mat_id}", k.name));
                    }
                }
            }
            for (idx, r) in k.responses.iter().enumerate() {
                if r.channel >= DRIVER_CHANNELS.len() {
                    return Some(format!("kind '{}': response {idx} channel {} out of range", k.name, r.channel));
                }
                if !r.breakup.is_finite() || r.breakup < 0.0 {
                    return Some(format!("kind '{}': response {idx} breakup must be finite >= 0, got {}", k.name, r.breakup));
                }
                let [a, b, c, d] = r.at;
                let left_ok = (a == NI && b == NI) || (a.is_finite() && b.is_finite());
                let right_ok = (c == PI && d == PI) || (c.is_finite() && d.is_finite());
                if !left_ok || !right_ok || !(a <= b && b <= c && c <= d) {
                    return Some(format!(
                        "kind '{}': response {idx} corners must have paired open ends (-inf,-inf / +inf,+inf) and satisfy a <= b <= c <= d, got {:?}",
                        k.name, r.at
                    ));
                }
            }
        }
        for (&st_idx, scales) in &self.rules {
            if st_idx >= SURFACE_TYPES.len() {
                return Some(format!("rule surface_type index {st_idx} out of range (0..{})", SURFACE_TYPES.len()));
            }
            for (&kind_id, &scale) in scales {
                if !seen_ids.contains(&kind_id) {
                    return Some(format!("rule for surface_type {st_idx} references unknown cover kind id {kind_id}"));
                }
                if !scale.is_finite() || !(0.0..=MAX_REGION_KIND_SCALE).contains(&scale) {
                    return Some(format!(
                        "rule for surface_type {st_idx} kind {kind_id}: scale must be in [0, {MAX_REGION_KIND_SCALE}], got {scale}"
                    ));
                }
            }
        }
        None
    }

    /// Canonical word sequence for content hashing (`CON-14`, `ADR 0145` point 6).
    pub fn canonical_words(&self) -> Vec<u64> {
        let mut w = vec![u64::from(HASH_VERSION), self.kinds.len() as u64];
        for k in &self.kinds {
            w.push(u64::from(k.id));
            w.push(k.class.tag());
            w.push(k.name.len() as u64);
            w.extend(k.name.bytes().map(u64::from));
            w.push(canonical_bits(k.spacing_m));
            w.push(canonical_bits(k.slope_max_deg));
            w.push(k.compat.len() as u64);
            for (&mat_id, &factor) in &k.compat {
                w.push(u64::from(mat_id));
                w.push(canonical_bits(factor));
            }
            w.push(k.responses.len() as u64);
            for r in &k.responses {
                w.push(r.channel as u64);
                w.extend(r.at.into_iter().map(canonical_bits));
                w.push(canonical_bits(r.breakup));
            }
        }
        let non_empty_rules: Vec<_> = self.rules.iter().filter(|(_, scales)| !scales.is_empty()).collect();
        w.push(non_empty_rules.len() as u64);
        for (&st_idx, scales) in non_empty_rules {
            w.push(st_idx as u64);
            w.push(scales.len() as u64);
            for (&kind_id, &scale) in scales {
                w.push(u64::from(kind_id));
                w.push(canonical_bits(scale));
            }
        }
        w
    }

    /// Deterministic 64-bit content hash of this kind table.
    pub fn content_hash(&self) -> u64 {
        hash_u64s(COVER_TABLE_HASH_TAG, &self.canonical_words())
    }

    /// Serializes this table to canonical TOML (`[[kind]]` + optional `[rule.<surface_type>]`).
    pub fn to_toml(&self) -> String {
        let mut out = String::new();
        for k in &self.kinds {
            let _ = writeln!(out, "[[kind]]");
            let _ = writeln!(out, "id = {}", k.id);
            let _ = writeln!(out, "name = \"{}\"", k.name);
            let _ = writeln!(out, "class = \"{}\"", k.class.name());
            let _ = writeln!(out, "spacing_m = {}", fmt_f64(k.spacing_m));
            let _ = writeln!(out, "slope_max_deg = {}", fmt_f64(k.slope_max_deg));
            if !k.compat.is_empty() {
                let mut pairs = Vec::with_capacity(k.compat.len());
                for (&mat_id, &factor) in &k.compat {
                    pairs.push(format!("\"{mat_id}\" = {}", fmt_f64(factor)));
                }
                let _ = writeln!(out, "compat = {{ {} }}", pairs.join(", "));
            }
            for r in &k.responses {
                let ch = DRIVER_CHANNELS.get(r.channel).copied().unwrap_or("unknown");
                let _ = writeln!(
                    out,
                    "[[kind.response]]\nchannel = \"{ch}\"\nat = [{}, {}, {}, {}]\nbreakup = {}",
                    fmt_f64(r.at[0]),
                    fmt_f64(r.at[1]),
                    fmt_f64(r.at[2]),
                    fmt_f64(r.at[3]),
                    fmt_f64(r.breakup)
                );
            }
            out.push('\n');
        }
        for (&st_idx, scales) in &self.rules {
            if scales.is_empty() {
                continue;
            }
            let st_name = SURFACE_TYPES.get(st_idx).map_or("unknown", |s| s.name);
            let _ = writeln!(out, "[rule.{st_name}]");
            for (&kind_id, &scale) in scales {
                let _ = writeln!(out, "\"{kind_id}\" = {}", fmt_f64(scale));
            }
            out.push('\n');
        }
        out
    }

    /// Parses a [`CoverKindTable`] from canonical TOML and validates it.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        let root: toml::Table = text.parse().map_err(|e: toml::de::Error| format!("cover table TOML: {e}"))?;
        let mut kinds = Vec::new();
        if let Some(val) = root.get("kind") {
            let arr = val.as_array().ok_or("`kind` must be an array of tables ([[kind]])")?;
            for (idx, item) in arr.iter().enumerate() {
                let t = item.as_table().ok_or_else(|| format!("kind[{idx}] must be a table"))?;
                let id_i = t.get("id").and_then(toml::Value::as_integer).ok_or_else(|| format!("kind[{idx}]: missing integer id"))?;
                let id = u16::try_from(id_i).map_err(|_| format!("kind[{idx}]: id {id_i} out of u16 range"))?;
                let name =
                    t.get("name").and_then(toml::Value::as_str).ok_or_else(|| format!("kind[{idx}]: missing string name"))?.to_string();
                let class_str =
                    t.get("class").and_then(toml::Value::as_str).ok_or_else(|| format!("kind '{name}': missing string class"))?;
                let class = CoverClass::from_name(class_str).ok_or_else(|| format!("kind '{name}': unknown class '{class_str}'"))?;
                let spacing_m = toml_f64(t.get("spacing_m")).ok_or_else(|| format!("kind '{name}': missing numeric spacing_m"))?;
                let slope_max_deg =
                    toml_f64(t.get("slope_max_deg")).ok_or_else(|| format!("kind '{name}': missing numeric slope_max_deg"))?;

                let mut compat = BTreeMap::new();
                if let Some(cval) = t.get("compat") {
                    let ct = cval.as_table().ok_or_else(|| format!("kind '{name}': compat must be a table"))?;
                    for (mk, mv) in ct {
                        let mat_id = mk.parse::<u16>().map_err(|_| format!("kind '{name}': invalid compat material id '{mk}'"))?;
                        let f = toml_f64(Some(mv)).ok_or_else(|| format!("kind '{name}': compat['{mk}'] must be numeric"))?;
                        compat.insert(mat_id, f);
                    }
                }

                let mut responses = Vec::new();
                if let Some(rval) = t.get("response") {
                    let rarr = rval.as_array().ok_or_else(|| format!("kind '{name}': response must be an array"))?;
                    for (ridx, ritem) in rarr.iter().enumerate() {
                        let rt = ritem.as_table().ok_or_else(|| format!("kind '{name}': response[{ridx}] must be a table"))?;
                        let ch_name = rt
                            .get("channel")
                            .and_then(toml::Value::as_str)
                            .ok_or_else(|| format!("kind '{name}': response[{ridx}] missing channel"))?;
                        let channel =
                            channel_index(ch_name).ok_or_else(|| format!("kind '{name}': response[{ridx}] unknown channel '{ch_name}'"))?;
                        let at_arr = rt
                            .get("at")
                            .and_then(toml::Value::as_array)
                            .filter(|a| a.len() == 4)
                            .ok_or_else(|| format!("kind '{name}': response[{ridx}] `at` must be a 4-element array"))?;
                        let mut at = [0.0; 4];
                        for (c, v) in at_arr.iter().enumerate() {
                            at[c] = toml_f64(Some(v)).ok_or_else(|| format!("kind '{name}': response[{ridx}] at[{c}] must be numeric"))?;
                        }
                        let breakup = match rt.get("breakup") {
                            Some(v) => {
                                toml_f64(Some(v)).ok_or_else(|| format!("kind '{name}': response[{ridx}] breakup must be numeric"))?
                            }
                            None => 0.0,
                        };
                        responses.push(Response { channel, at, breakup });
                    }
                }
                kinds.push(CoverKind { id, name, class, spacing_m, slope_max_deg, compat, responses });
            }
        }
        kinds.sort_by_key(|k| k.id);

        let mut rules = BTreeMap::new();
        if let Some(rval) = root.get("rule") {
            let rtab = rval.as_table().ok_or("`rule` must be a table")?;
            for (st_name, st_val) in rtab {
                let st_idx = SURFACE_TYPES
                    .iter()
                    .position(|s| s.name == st_name)
                    .ok_or_else(|| format!("rule: unknown surface_type '{st_name}'"))?;
                let inner = st_val.as_table().ok_or_else(|| format!("rule.{st_name}: must be a table"))?;
                let mut scales = BTreeMap::new();
                for (kk, kv) in inner {
                    let kind_id = kk.parse::<u16>().map_err(|_| format!("rule.{st_name}: invalid kind id '{kk}'"))?;
                    let scale = toml_f64(Some(kv)).ok_or_else(|| format!("rule.{st_name}['{kk}']: must be numeric"))?;
                    scales.insert(kind_id, scale);
                }
                rules.insert(st_idx, scales);
            }
        }

        let table = Self { kinds, rules };
        if let Some(why) = table.refusal(None) {
            return Err(why);
        }
        Ok(table)
    }
}

fn fmt_f64(v: f64) -> String {
    if v.is_infinite() {
        if v.is_sign_positive() {
            "inf".to_string()
        } else {
            "-inf".to_string()
        }
    } else if v == 0.0 {
        "0.0".to_string()
    } else if v.fract() == 0.0 {
        format!("{v:.1}")
    } else {
        format!("{v}")
    }
}

fn toml_f64(v: Option<&toml::Value>) -> Option<f64> {
    match v? {
        toml::Value::Float(f) => Some(*f),
        toml::Value::Integer(i) => Some(*i as f64),
        _ => None,
    }
}

/// Evaluated suitability details for one [`CoverKind`] at one surface point (`ADR 0145` point 5).
#[derive(Clone, Debug, PartialEq)]
pub struct CoverKindScore {
    pub id: u16,
    pub name: String,
    pub class: CoverClass,
    pub compat_sum: f64,
    pub driver_product: f64,
    pub region_scale: f64,
    pub raw_suitability: f64,
    pub suitability: f64,
    pub excluded_liquid: bool,
    pub excluded_slope: bool,
}

/// Complete pure-CPU suitability breakdown for all cover kinds at one point (`ADR 0145` points 5 & 9).
#[derive(Clone, Debug, PartialEq)]
pub struct CoverSuitabilityResult {
    pub material_probe: MaterialProbe,
    pub kinds: Vec<CoverKindScore>,
    pub class_totals: [(CoverClass, f64); 3],
    pub local_slope_deg: f64,
    pub liquid_depth_m: f64,
}

impl CoverSuitabilityResult {
    /// Total post-exclusion suitability `S_class` (`<= 1.0`) for `class`.
    pub fn class_total(&self, class: CoverClass) -> f64 {
        self.class_totals.iter().find(|(c, _)| *c == class).map_or(0.0, |(_, v)| *v)
    }
}

/// Evaluates `ADR 0145` point 5 cover suitability over `GEN-221` material weights and 11-channel drivers,
/// applying `max(S_class, 1)` class normalization and exact candidate liquid & slope exclusion gates (`IC9`).
pub fn evaluate_cover_suitability(
    mat_table: &SurfaceMaterialTable,
    cover_table: &CoverKindTable,
    drivers: [f64; 11],
    surface_type: Option<usize>,
    exact_liquid_depth_m: f64,
    exact_slope_deg: f64,
) -> CoverSuitabilityResult {
    let material_probe = MaterialProbe::from_drivers(mat_table, drivers, surface_type);
    let mat_rule = surface_type.and_then(|t| mat_table.rules.get(&t));
    let cover_rule = surface_type.and_then(|t| cover_table.rules.get(&t));
    let breakup_val = drivers[BREAKUP_CHANNEL];

    // Pre-extract weight lookup by material id from the exact GEN-221 probe.
    let weight_of = |mat_id: u16| -> f64 { material_probe.weights.iter().find(|r| r.id == mat_id).map_or(0.0, |r| r.weight) };

    let mut scores: Vec<CoverKindScore> = Vec::with_capacity(cover_table.kinds.len());
    let mut raw_class_sums = [0.0f64; 3];

    for kind in &cover_table.kinds {
        let compat_sum: f64 = kind.compat.iter().map(|(&mid, &c)| c.clamp(0.0, 1.0) * weight_of(mid)).sum::<f64>().clamp(0.0, 1.0);
        let mut driver_product = 1.0f64;
        for r in &kind.responses {
            let bias = mat_rule.and_then(|mr| mr.bias.get(&r.channel)).copied().unwrap_or(0.0);
            let eff_x = drivers[r.channel] + bias + r.breakup * (breakup_val - 0.5);
            let (val, _) = evaluate_trapezoid(r.at, eff_x);
            driver_product *= val;
        }
        let region_scale = cover_rule.and_then(|cr| cr.get(&kind.id)).copied().unwrap_or(1.0).clamp(0.0, MAX_REGION_KIND_SCALE);
        let raw_suitability = (compat_sum * driver_product * region_scale).max(0.0);
        let class_idx = CoverClass::ALL.iter().position(|c| *c == kind.class).unwrap_or(0);
        raw_class_sums[class_idx] += raw_suitability;

        scores.push(CoverKindScore {
            id: kind.id,
            name: kind.name.clone(),
            class: kind.class,
            compat_sum,
            driver_product,
            region_scale,
            raw_suitability,
            suitability: raw_suitability,
            excluded_liquid: false,
            excluded_slope: false,
        });
    }

    // ADR 0145 point 5: normalize per class by max(S_class_raw, 1.0), then apply exact liquid & slope gates.
    let in_liquid = !exact_liquid_depth_m.is_finite() || exact_liquid_depth_m > 0.0;
    let mut final_sums = [0.0f64; 3];
    for (score, kind) in scores.iter_mut().zip(cover_table.kinds.iter()) {
        let class_idx = CoverClass::ALL.iter().position(|c| *c == score.class).unwrap_or(0);
        let denom = raw_class_sums[class_idx].max(1.0);
        let mut u = score.raw_suitability / denom;
        if in_liquid {
            score.excluded_liquid = true;
            u = 0.0;
        }
        if !exact_slope_deg.is_finite() || exact_slope_deg > kind.slope_max_deg {
            score.excluded_slope = true;
            u = 0.0;
        }
        score.suitability = u;
        final_sums[class_idx] += u;
    }

    let class_totals = [
        (CoverClass::Rock, final_sums[0].min(1.0)),
        (CoverClass::GroundCover, final_sums[1].min(1.0)),
        (CoverClass::Shrub, final_sums[2].min(1.0)),
    ];

    CoverSuitabilityResult {
        material_probe,
        kinds: scores,
        class_totals,
        local_slope_deg: exact_slope_deg,
        liquid_depth_m: exact_liquid_depth_m,
    }
}

/// Derives the fixed planet-wide quadtree placement level for a physical `target_edge_m` on a body
/// of `radius_m` (`ADR 0108`, `ADR 0145` point 2, `CON-30`: never a camera-dependent LOD tile).
pub fn placement_level_for_edge(radius_m: f64, target_edge_m: f64) -> u8 {
    if !radius_m.is_finite() || radius_m <= 0.0 || !target_edge_m.is_finite() || target_edge_m <= 0.0 {
        return 0;
    }
    // Nominal equatorial arc of one cube face is (pi / 2) * radius_m.
    let face_arc_m = core::f64::consts::FRAC_PI_2 * radius_m;
    let ratio = (face_arc_m / target_edge_m).max(1.0);
    let level = libm::round(libm::log2(ratio));
    (level.clamp(0.0, f64::from(planet_core::tile::MAX_LEVEL))) as u8
}

/// Exact sphere-tangent finite-difference normal and slope angle in degrees at `dir` (`ADR 0145` point 5, `IC9`).
/// Independent of LOD tiles and `ADR 0144` tile filtering; uses `libm` for cross-OS bit determinism (`CON-14`).
pub fn canonical_surface_normal(dir: Vec3, radius_m: f64, baseline_m: f64, height: &dyn Fn(Vec3) -> f64) -> (Vec3, f64) {
    let up = dir.normalized();
    let ref_axis = if up.y.abs() < 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) };
    let east = ref_axis.cross(up).normalized();
    let north = up.cross(east).normalized();

    let eps_rad = (baseline_m / radius_m.max(1.0)).clamp(1e-12, 0.05);
    let step_m = 2.0 * eps_rad * radius_m.max(1.0);
    let d_ep = (up + east * eps_rad).normalized();
    let d_em = (up - east * eps_rad).normalized();
    let d_np = (up + north * eps_rad).normalized();
    let d_nm = (up - north * eps_rad).normalized();

    let dh_de = (height(d_ep) - height(d_em)) / step_m;
    let dh_dn = (height(d_np) - height(d_nm)) / step_m;
    let normal = (up - east * dh_de - north * dh_dn).normalized();
    let cos_slope = normal.dot(up).clamp(-1.0, 1.0);
    let slope_deg = libm::acos(cos_slope).to_degrees();
    (normal, slope_deg)
}

/// The face and `(s0, s1, t0, t1)` face-coordinate bounds of a placement cell.
pub fn cell_face_bounds(cell: TileId) -> (Face, f64, f64, f64, f64) {
    let n = f64::from(1u32 << cell.level());
    let s0 = 2.0 * f64::from(cell.x()) / n - 1.0;
    let s1 = 2.0 * f64::from(cell.x() + 1) / n - 1.0;
    let t0 = 2.0 * f64::from(cell.y()) / n - 1.0;
    let t1 = 2.0 * f64::from(cell.y() + 1) / n - 1.0;
    (cell.face(), s0, s1, t0, t1)
}

fn spherical_triangle_area_unit(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    // Shift b, c relative to a before crossing: mathematically identical to a.(b x c)
    // while avoiding double cancellation at fine quadtree levels (relative error O(eps / theta)).
    let num = a.dot((b - a).cross(c - a)).abs();
    let den = 1.0 + a.dot(b) + b.dot(c) + c.dot(a);
    2.0 * libm::atan2(num, den.max(1e-15))
}

/// True `f64` spherical surface area of `cell` under `TangentWarp` on a planet of `radius_m` (`ADR 0145` point 3).
pub fn cell_spherical_area_m2(cell: TileId, radius_m: f64) -> f64 {
    if !radius_m.is_finite() || radius_m <= 0.0 {
        return 0.0;
    }
    let (face, s0, s1, t0, t1) = cell_face_bounds(cell);
    const SUB: usize = 4;
    let mut solid_angle = 0.0f64;
    let lerp = |a: f64, b: f64, k: usize| a + (b - a) * (k as f64 / SUB as f64);
    for iy in 0..SUB {
        let ta = lerp(t0, t1, iy);
        let tb = lerp(t0, t1, iy + 1);
        for ix in 0..SUB {
            let sa = lerp(s0, s1, ix);
            let sb = lerp(s0, s1, ix + 1);
            let p00 = face_to_direction(&TangentWarp, face, sa, ta);
            let p10 = face_to_direction(&TangentWarp, face, sb, ta);
            let p11 = face_to_direction(&TangentWarp, face, sb, tb);
            let p01 = face_to_direction(&TangentWarp, face, sa, tb);
            solid_angle += spherical_triangle_area_unit(p00, p10, p11) + spherical_triangle_area_unit(p00, p11, p01);
        }
    }
    solid_angle * radius_m * radius_m
}

/// One placed cover instance produced by [`place_cell`] (`ADR 0145` points 2, 3, 8).
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedInstance {
    pub kind_id: u16,
    pub class: CoverClass,
    pub dir: Vec3,
    pub height_m: f64,
    /// Cell-local `f32` offset relative to the cell anchor `cell_centre_dir * radius_m` (`CON-11`).
    pub cell_local_offset_m: [f32; 3],
    pub normal: Vec3,
    pub yaw_rad: f32,
    /// Normalized progressive rank `rank_i / S_class` in `[0, 1)` for smooth distance thinning (`ADR 0145` point 8).
    pub thin_rank: f64,
    /// Quantized normalized rank in `0..=65535` for GPU culling parity (`IC3`).
    pub thin_rank_u16: u16,
}

/// Output of placing one fixed-scale placement cell for one [`CoverClass`].
#[derive(Clone, Debug, PartialEq)]
pub struct PlacementCellResult {
    pub cell: TileId,
    pub class: CoverClass,
    pub area_m2: f64,
    pub candidate_count: usize,
    pub cell_anchor_m: Vec3,
    pub instances: Vec<PlacedInstance>,
}

/// Exact distance-thinning predicate shared by CPU reference and WGSL (`ADR 0145` point 8, `IC3`).
/// Keeps instances whose quantized normalized rank falls strictly below `keep_fraction`.
pub fn thin_keep(thin_rank_u16: u16, keep_fraction: f32) -> bool {
    if !keep_fraction.is_finite() || keep_fraction <= 0.0 {
        return false;
    }
    if keep_fraction >= 1.0 {
        return true;
    }
    let r = (f32::from(thin_rank_u16) + 0.5) / 65_536.0;
    r < keep_fraction
}

/// Shared-border `(LATTICE_INTERVALS + 1)^2` density lattice for one cell and class (`ADR 0145` point 5 & 9, `IC2`).
/// Adjacent cells (including across cube-face seams) evaluate exact shared border directions.
#[derive(Clone, Debug, PartialEq)]
pub struct CellDensityLattice {
    pub cell: TileId,
    pub class: CoverClass,
    pub kind_ids: Vec<u16>,
    /// Flat row-major `(iy * (LATTICE_INTERVALS + 1) + ix)` vectors of pre-exclusion normalized `u_k` per kind in `kind_ids`.
    pub nodes: Vec<Vec<f64>>,
}

impl CellDensityLattice {
    /// Evaluates the shared-border density lattice for `cell` and `class`.
    pub fn build(
        cell: TileId,
        class: CoverClass,
        mat_table: &SurfaceMaterialTable,
        cover_table: &CoverKindTable,
        sample_drivers: &dyn Fn(Vec3) -> ([f64; 11], Option<usize>),
    ) -> Self {
        let (face, s0, s1, t0, t1) = cell_face_bounds(cell);
        let kind_ids: Vec<u16> = cover_table.kinds.iter().filter(|k| k.class == class).map(|k| k.id).collect();
        let stride = LATTICE_INTERVALS + 1;
        let mut nodes = Vec::with_capacity(stride * stride);
        for iy in 0..stride {
            let t = if iy == LATTICE_INTERVALS { t1 } else { t0 + (t1 - t0) * (iy as f64 / LATTICE_INTERVALS as f64) };
            for ix in 0..stride {
                let s = if ix == LATTICE_INTERVALS { s1 } else { s0 + (s1 - s0) * (ix as f64 / LATTICE_INTERVALS as f64) };
                let dir = face_to_direction(&TangentWarp, face, s, t);
                let (drivers, surface_type) = sample_drivers(dir);
                // Lattice holds pre-exclusion normalized suitability; exact liquid/slope exclusions run per candidate (ADR 0145 pt 5).
                let res = evaluate_cover_suitability(mat_table, cover_table, drivers, surface_type, 0.0, 0.0);
                let vals: Vec<f64> =
                    kind_ids.iter().map(|id| res.kinds.iter().find(|k| k.id == *id).map_or(0.0, |k| k.suitability)).collect();
                nodes.push(vals);
            }
        }
        Self { cell, class, kind_ids, nodes }
    }

    /// Bilinearly interpolates the lattice density at normalized cell coordinates `(u, v)` in `[0, 1]^2`.
    pub fn sample_uv(&self, u: f64, v: f64) -> Vec<f64> {
        let stride = LATTICE_INTERVALS + 1;
        let fx = u.clamp(0.0, 1.0) * LATTICE_INTERVALS as f64;
        let fy = v.clamp(0.0, 1.0) * LATTICE_INTERVALS as f64;
        let ix0 = (libm::floor(fx) as usize).min(LATTICE_INTERVALS - 1);
        let iy0 = (libm::floor(fy) as usize).min(LATTICE_INTERVALS - 1);
        let tx = (fx - ix0 as f64).clamp(0.0, 1.0);
        let ty = (fy - iy0 as f64).clamp(0.0, 1.0);

        let n00 = &self.nodes[iy0 * stride + ix0];
        let n10 = &self.nodes[iy0 * stride + ix0 + 1];
        let n01 = &self.nodes[(iy0 + 1) * stride + ix0];
        let n11 = &self.nodes[(iy0 + 1) * stride + ix0 + 1];

        let mut out = vec![0.0f64; self.kind_ids.len()];
        for k in 0..self.kind_ids.len() {
            let a = n00[k] * (1.0 - tx) + n10[k] * tx;
            let b = n01[k] * (1.0 - tx) + n11[k] * tx;
            out[k] = (a * (1.0 - ty) + b * ty).clamp(0.0, 1.0);
        }
        out
    }
}

fn u64_to_unit_f64(h: u64) -> f64 {
    // 53-bit uniform mantissa in [0, 1).
    ((h >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
}

fn frac(x: f64) -> f64 {
    x - libm::floor(x)
}

/// Progressive 2D R2 low-discrepancy stencil with cell-hashed shift & orientation (`ADR 0145` point 3).
/// Every prefix `0..k` is evenly distributed across `[0, 1)^2` with zero cross-cell axis grid.
pub(crate) fn progressive_stencil_uv(cell: TileId, class: CoverClass, seed: u64, index: usize) -> (f64, f64) {
    // Plastic constant phi_2 = 1.32471795724474602596... (Roberts R2 progressive sequence).
    const ALPHA1: f64 = 0.754_877_666_246_692_7;
    const ALPHA2: f64 = 0.569_840_290_998_053_2;

    let h0 = hash_u64s(CELL_HASH_TAG, &[seed, cell.raw(), class.tag(), 1]);
    let h1 = hash_u64s(CELL_HASH_TAG, &[seed, cell.raw(), class.tag(), 2]);
    let h2 = hash_u64s(CELL_HASH_TAG, &[seed, cell.raw(), class.tag(), 3]);
    let ox = u64_to_unit_f64(h0);
    let oy = u64_to_unit_f64(h1);
    let rot_quad = (h2 & 3) as u8;
    let flip = ((h2 >> 2) & 1) != 0;

    let n = (index + 1) as f64;
    let mut u = frac(ox + n * ALPHA1);
    let mut v = frac(oy + n * ALPHA2);
    if flip {
        core::mem::swap(&mut u, &mut v);
    }
    match rot_quad {
        0 => (u, v),
        1 => (1.0 - v, u),
        2 => (1.0 - u, 1.0 - v),
        _ => (v, 1.0 - u),
    }
}

/// Places all surviving instances of `class` inside fixed-scale placement `cell` (`ADR 0145` points 2, 3, 5, 8, 9).
///
/// Pure CPU `f64` canonical, bit-exact across 1 and N threads, equal-area across cube-face centres
/// and corners, and enforcing exact liquid and slope exclusions at every candidate's exact direction.
#[allow(clippy::too_many_arguments)]
pub fn place_cell(
    cell: TileId,
    class: CoverClass,
    radius_m: f64,
    seed: u64,
    mat_table: &SurfaceMaterialTable,
    cover_table: &CoverKindTable,
    sample_drivers: &dyn Fn(Vec3) -> ([f64; 11], Option<usize>),
    sample_height: &dyn Fn(Vec3) -> f64,
    sample_liquid_depth: &dyn Fn(Vec3) -> f64,
) -> PlacementCellResult {
    place_cell_with(
        cell,
        class,
        radius_m,
        seed,
        mat_table,
        cover_table,
        sample_drivers,
        sample_height,
        sample_liquid_depth,
        DEFAULT_NORMAL_BASELINE_M,
    )
}

/// [`place_cell`] with an explicit candidate normal baseline in metres (X2 spike: the mesh-normal baseline until R1 picks one).
#[allow(clippy::too_many_arguments)]
pub fn place_cell_with(
    cell: TileId,
    class: CoverClass,
    radius_m: f64,
    seed: u64,
    mat_table: &SurfaceMaterialTable,
    cover_table: &CoverKindTable,
    sample_drivers: &dyn Fn(Vec3) -> ([f64; 11], Option<usize>),
    sample_height: &dyn Fn(Vec3) -> f64,
    sample_liquid_depth: &dyn Fn(Vec3) -> f64,
    normal_baseline_m: f64,
) -> PlacementCellResult {
    let (face, s0, s1, t0, t1) = cell_face_bounds(cell);
    let centre_dir = face_to_direction(&TangentWarp, face, (s0 + s1) * 0.5, (t0 + t1) * 0.5);
    let centre_h = sample_height(centre_dir);
    let anchor_h = if centre_h.is_finite() { centre_h } else { 0.0 };
    let cell_anchor_m = centre_dir * (radius_m + anchor_h);
    let area_m2 = cell_spherical_area_m2(cell, radius_m);

    let class_kinds: Vec<&CoverKind> = cover_table.kinds.iter().filter(|k| k.class == class).collect();
    if class_kinds.is_empty() || area_m2 <= 0.0 {
        return PlacementCellResult { cell, class, area_m2, candidate_count: 0, cell_anchor_m, instances: Vec::new() };
    }

    // Class stencil spacing: finest kind spacing declared by the world's table for this class (ADR 0108).
    let class_spacing_m = class_kinds.iter().map(|k| k.spacing_m).fold(f64::INFINITY, f64::min).max(0.1);
    let raw_count = libm::round(area_m2 / (class_spacing_m * class_spacing_m)).max(0.0);
    let candidate_count = (raw_count as usize).min(MAX_CELL_CANDIDATES);
    if candidate_count == 0 {
        return PlacementCellResult { cell, class, area_m2, candidate_count: 0, cell_anchor_m, instances: Vec::new() };
    }

    let lattice = CellDensityLattice::build(cell, class, mat_table, cover_table, sample_drivers);
    let mut instances = Vec::new();

    for i in 0..candidate_count {
        let rank_i = (i as f64 + 0.5) / candidate_count as f64;
        let (u, v) = progressive_stencil_uv(cell, class, seed, i);
        let s = s0 + (s1 - s0) * u;
        let t = t0 + (t1 - t0) * v;
        let dir = face_to_direction(&TangentWarp, face, s, t);

        // Exact lake/liquid exclusion at candidate direction (ADR 0145 point 5, IC9).
        let liq = sample_liquid_depth(dir);
        if !liq.is_finite() || liq > 0.0 {
            continue;
        }

        let mut weights = lattice.sample_uv(u, v);
        let pre_sum: f64 = weights.iter().sum();
        if rank_i >= pre_sum {
            continue;
        }

        // Exact canonical normal and slope exclusion per kind at candidate direction (IC9).
        let height_m = sample_height(dir);
        let (normal, slope_deg) = canonical_surface_normal(dir, radius_m, normal_baseline_m, sample_height);
        let mut s_class = 0.0f64;
        for (w, kind) in weights.iter_mut().zip(class_kinds.iter()) {
            if !slope_deg.is_finite() || slope_deg > kind.slope_max_deg {
                *w = 0.0;
            } else {
                s_class += *w;
            }
        }
        s_class = s_class.min(1.0);
        if s_class <= 0.0 || rank_i >= s_class {
            continue;
        }

        // Pick kind in fixed kind.id order by cumulative u_k / S_class (ADR 0145 point 3).
        let pick_h = hash_u64s(CELL_HASH_TAG, &[seed, cell.raw(), class.tag(), i as u64, 0x7069_636b]);
        let pick_u = u64_to_unit_f64(pick_h) * s_class;
        let mut acc = 0.0f64;
        let mut chosen: Option<&CoverKind> = None;
        for (&w, &kind) in weights.iter().zip(class_kinds.iter()) {
            if w <= 0.0 {
                continue;
            }
            chosen = Some(kind);
            acc += w;
            if pick_u < acc {
                break;
            }
        }
        let Some(chosen) = chosen else {
            continue;
        };

        let thin_rank = (rank_i / s_class).clamp(0.0, 1.0 - f64::EPSILON);
        let thin_rank_u16 = (libm::floor(thin_rank * 65_536.0).clamp(0.0, 65_535.0)) as u16;
        let yaw_h = hash_u64s(CELL_HASH_TAG, &[seed, cell.raw(), class.tag(), i as u64, 0x7961_7700]);
        let yaw_rad = (u64_to_unit_f64(yaw_h) * core::f64::consts::TAU) as f32;

        // Cell-local f32 offset from cell anchor (CON-11, ADR 0145 point 2).
        let world_pos = dir * (radius_m + height_m);
        let rel = world_pos - cell_anchor_m;
        let cell_local_offset_m = [rel.x as f32, rel.y as f32, rel.z as f32];

        instances.push(PlacedInstance {
            kind_id: chosen.id,
            class,
            dir,
            height_m,
            cell_local_offset_m,
            normal,
            yaw_rad,
            thin_rank,
            thin_rank_u16,
        });
    }

    PlacementCellResult { cell, class, area_m2, candidate_count, cell_anchor_m, instances }
}
