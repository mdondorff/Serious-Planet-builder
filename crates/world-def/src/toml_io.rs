//! Canonical TOML reading and writing of a [`WorldDefinition`] (WDEF-002, ADR 0007).
//!
//! The file carries its own `schema_version`, independent of any generator version (CON-10). Reading migrates older
//! versions step by step, then flattens the tables into nodes; the hash is taken from the parsed nodes, never from the
//! file bytes, so comments, key order, whitespace and formatting never change a key. Writing is canonical: the version
//! first, root values, then one table per path prefix, everything sorted, floats in Rust's shortest round-trip form.
//!
//! Supported values: non-negative integers (a `u64` beyond TOML's `i64` range, and only that, is written as a decimal
//! string and read back from one) and finite floats. Anything else is an error naming the path, never a silent default.
//!
//! Typing: a node's type is the type of its literal, except for the paths the program itself reads, whose type is fixed
//! (`world.seed` is an integer, `body.<n>.radius_m` a float): there an integer literal for a float is accepted when it
//! is exact and a float for an integer is an error, so `radius_m = 6371000` and `6371000.0` are one definition.

use std::collections::BTreeSet;
use std::fmt;

use crate::{is_height_field_path, valid_implementation_id, NodeValue, WorldDefinition, HEIGHT_FIELD_PATH, SITE_PATH};

/// Schema version this build writes and reads without migration.
/// History: 1 = the first layout; 2 = adds the liquid table (`liquid.<k>.*`) and the sea of a body (`body.<n>.sea.*`), WDEF-006; `world.site` (GEN-108) was added within 2: an optional key, so
/// older files load unchanged (the migration is the identity), and a build from before it refuses a file that has it, naming the path; 3 = adds the surface
/// material table of a body (`surface_material.<n>`, WDEF-021): a body without one has the Earth preset of version 3, so the step from 2 is the identity too;
/// 4 = the Earth preset of version 4 (WDEF-021: today's climate ramps, forest, snow by the slope): the step from 3 writes version 3's preset into every body of
/// the file that has no table, so the file means what it meant;
/// 5 = the Earth preset of version 5 (WDEF-021: shallow-water shore/seabed 0.0-1.0 m overlap, sand k=150, forest rule scaling id 10): the step from 4 writes
/// version 4's preset into every body of the file that has no table, so version-4 files keep their look;
/// 6 = adds the cover kind table of a body (`cover.<n>`, WDEF-024): a body without one places no cover. The step from 5 writes the Earth cover table into every body of the
/// file that has none and whose surface material table names every material the table's compatibilities use, so a version-5 file keeps the cover it was drawn with.
pub const SCHEMA_VERSION: u32 = 6;

const VERSION_KEY: &str = "schema_version";
/// The top-level key of the surface material tables (WDEF-021).
pub const SURFACE_MATERIAL_KEY: &str = "surface_material";
/// The top-level key of the relief recipe tables (WDEF-023): optional, no schema step.
pub const RELIEF_KEY: &str = "relief";
/// The top-level key of the cover kind tables (WDEF-024).
pub const COVER_KEY: &str = "cover";

/// One step of the migration chain: rewrites a table of schema version `from` into the layout of `from + 1`. The
/// engine sets `schema_version` itself.
pub struct Migration {
    pub from: u32,
    pub apply: fn(&mut toml::Table) -> Result<(), String>,
}

/// Migrations from every older version to the current one. Version 1 to 2 changes no layout: version 2 only adds keys (the
/// liquid table and the sea of a body, both optional with Earth defaults), so a version 1 file means the same definition. The
/// step exists so that an older build says "newer schema version" instead of "unknown key" (the rule of ADR 0049 point 4).
/// Version 2 to 3 is the identity as well: a body without a surface material table has the Earth preset of version 3 (WDEF-021), so a version-2 file means
/// the same definition with that preset in every body. A later change of the preset is a new version whose step writes the former preset into the files:
/// version 3 to 4 writes version 3's preset ([`write_earth_v3`]), and version 4 to 5 writes version 4's preset ([`write_earth_v4`]).
pub const MIGRATIONS: &[Migration] = &[
    Migration { from: 1, apply: |_| Ok(()) },
    Migration { from: 2, apply: |_| Ok(()) },
    Migration { from: 3, apply: write_earth_v3 },
    Migration { from: 4, apply: write_earth_v4 },
    Migration { from: 5, apply: write_earth_cover },
];

/// The step from schema version 5 to 6 (WDEF-002, WDEF-024): every body of the file without a cover kind table, whose surface material table names every material the
/// Earth cover table uses, gets the Earth cover table written in, so the file keeps the cover it was drawn with. A body whose table lacks one of the names gets none.
fn write_earth_cover(table: &mut toml::Table) -> Result<(), String> {
    let mut bodies: Vec<String> = vec!["0".to_string()];
    if let Some(toml::Value::Table(listed)) = table.get("body") {
        for k in listed.keys() {
            if !bodies.contains(k) {
                bodies.push(k.clone());
            }
        }
    }
    let earth = crate::cover::CoverKindTable::earth();
    let preset_materials = crate::surface_material::SurfaceMaterialTable::earth();
    let needed: Vec<&str> = earth.kinds.iter().flat_map(|k| k.compat.keys()).filter_map(|m| preset_materials.name(*m)).collect();
    let value = earth.to_value(&preset_materials);
    // A body without a surface material table has the Earth preset, whose names the cover table uses.
    let names_of = |t: &toml::Table, b: &str| -> Vec<String> {
        match t.get(SURFACE_MATERIAL_KEY).and_then(|m| m.get(b)) {
            None => preset_materials.materials.iter().map(|(_, n)| n.clone()).collect(),
            Some(m) => m
                .get("material")
                .and_then(|m| m.as_array())
                .map(|a| a.iter().filter_map(|e| e.get("name").and_then(|n| n.as_str()).map(str::to_string)).collect())
                .unwrap_or_default(),
        }
    };
    let mut add: Vec<String> = Vec::new();
    for b in bodies {
        let has = table.get(COVER_KEY).and_then(|c| c.get(&b)).is_some();
        let names = names_of(table, &b);
        if !has && needed.iter().all(|n| names.iter().any(|x| x == n)) {
            add.push(b);
        }
    }
    if add.is_empty() {
        return Ok(());
    }
    let covers = table.entry(COVER_KEY.to_string()).or_insert_with(|| toml::Value::Table(toml::Table::new()));
    let toml::Value::Table(covers) = covers else {
        return Err(format!("`{COVER_KEY}` is not a table of bodies"));
    };
    for b in add {
        covers.insert(b, value.clone());
    }
    Ok(())
}

/// Write `preset` into every body of `table` without an explicit surface material table (body 0 and every listed `body.<n>`).
fn write_earth_preset(table: &mut toml::Table, preset: toml::Value) -> Result<(), String> {
    let mut bodies: Vec<String> = vec!["0".to_string()];
    if let Some(toml::Value::Table(listed)) = table.get("body") {
        for k in listed.keys() {
            if !bodies.contains(k) {
                bodies.push(k.clone());
            }
        }
    }
    let materials = table.entry(SURFACE_MATERIAL_KEY.to_string()).or_insert_with(|| toml::Value::Table(toml::Table::new()));
    let toml::Value::Table(materials) = materials else {
        return Err(format!("`{SURFACE_MATERIAL_KEY}` is not a table of bodies"));
    };
    for b in bodies {
        materials.entry(b).or_insert_with(|| preset.clone());
    }
    Ok(())
}

/// The step from schema version 3 to 4 (WDEF-002, WDEF-021): every body of the file without a surface material table gets version 3's Earth preset written
/// in, so the definition keeps the table it had.
fn write_earth_v3(table: &mut toml::Table) -> Result<(), String> {
    write_earth_preset(table, crate::surface_material::SurfaceMaterialTable::earth_v3().to_value())
}

/// The step from schema version 4 to 5 (WDEF-002, WDEF-021): every body of the file without a surface material table gets version 4's Earth preset written
/// in, so a version-4 file keeps its table while older files (already given version 3's table in step 3 -> 4) stay untouched.
fn write_earth_v4(table: &mut toml::Table) -> Result<(), String> {
    write_earth_preset(table, crate::surface_material::SurfaceMaterialTable::earth_v4().to_value())
}

/// Why a definition file could not be loaded or written. Every variant names what to fix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    Syntax(String),
    MissingSchemaVersion,
    BadSchemaVersion(String),
    NewerSchema {
        found: u32,
        known: u32,
    },
    NoMigration {
        from: u32,
    },
    Migration {
        from: u32,
        message: String,
    },
    Unsupported {
        path: String,
        what: &'static str,
    },
    NegativeInteger {
        path: String,
    },
    NonFinite {
        path: String,
    },
    BadPath {
        path: String,
        why: &'static str,
    },
    Conflict {
        path: String,
        other: String,
    },
    WrongType {
        path: String,
        expected: &'static str,
        found: &'static str,
    },
    ItemsNotSupported,
    NotCanonical {
        path: String,
        hint: &'static str,
    },
    /// A surface material table that cannot be one (WDEF-021): the body and the fault.
    Material {
        path: String,
        why: String,
    },
    /// A relief recipe table that cannot be one (WDEF-023, GEN-232): the body, the recipe and the key.
    Relief {
        path: String,
        why: String,
    },
    /// A cover kind table that cannot be one (WDEF-024): the body and the fault.
    Cover {
        path: String,
        why: String,
    },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Syntax(m) => write!(f, "not valid TOML: {m}"),
            LoadError::MissingSchemaVersion => write!(f, "missing top-level `{VERSION_KEY}`: add `{VERSION_KEY} = {SCHEMA_VERSION}`"),
            LoadError::BadSchemaVersion(v) => write!(f, "`{VERSION_KEY}` must be a non-negative integer, found {v}"),
            LoadError::NewerSchema { found, known } => {
                write!(f, "schema version {found} is newer than this build understands ({known}): update the program")
            }
            LoadError::NoMigration { from } => write!(
                f,
                "no migration from schema version {from} to {}: load it with a build that still reads version {from}, or add the missing migration step",
                from + 1
            ),
            LoadError::Migration { from, message } => write!(f, "migrating from schema version {from} failed: {message}"),
            LoadError::Unsupported { path, what } => {
                write!(f, "`{path}`: a {what} is not a supported value (use a non-negative integer or a float)")
            }
            LoadError::NegativeInteger { path } => {
                write!(f, "`{path}`: negative integers are not supported (use a float for signed values)")
            }
            LoadError::NonFinite { path } => write!(f, "`{path}`: infinite and NaN values are not supported"),
            LoadError::BadPath { path, why } => write!(f, "`{path}`: {why}"),
            LoadError::ItemsNotSupported => write!(f, "the definition has authored items, which this file format cannot carry yet (M6): refusing to write a file that would load to a different definition"),
            LoadError::WrongType { path, expected, found } => write!(f, "`{path}` must be {expected}, found {found}"),
            LoadError::NotCanonical { path, hint } => write!(f, "`{path}`: {hint}"),
            LoadError::Material { why, .. } => write!(f, "{why}"),
            LoadError::Relief { why, .. } => write!(f, "{why}"),
            LoadError::Cover { why, .. } => write!(f, "{why}"),
            LoadError::Conflict { path, other } => write!(f, "`{path}` is a value and `{other}` is below it: a path cannot be both"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Load a definition from TOML text with the current schema and migrations.
pub fn parse_definition(text: &str) -> Result<WorldDefinition, LoadError> {
    parse_with(text, SCHEMA_VERSION, MIGRATIONS)
}

/// [`parse_definition`] with the current version and the migration chain as arguments, so the engine is testable with
/// a chain longer than the production one.
pub fn parse_with(text: &str, current: u32, migrations: &[Migration]) -> Result<WorldDefinition, LoadError> {
    let mut table: toml::Table = text.parse().map_err(|e: toml::de::Error| LoadError::Syntax(e.to_string()))?;
    let found = match table.get(VERSION_KEY) {
        None => return Err(LoadError::MissingSchemaVersion),
        Some(toml::Value::Integer(v)) => u32::try_from(*v).map_err(|_| LoadError::BadSchemaVersion(v.to_string()))?,
        Some(other) => return Err(LoadError::BadSchemaVersion(format!("a {}", other.type_str()))),
    };
    if found > current {
        return Err(LoadError::NewerSchema { found, known: current });
    }
    // The surface material table exists since version 3 (WDEF-021): an older file that has one was not written by a build that knew it.
    if found < 3 && table.contains_key(SURFACE_MATERIAL_KEY) {
        return Err(LoadError::BadPath {
            path: SURFACE_MATERIAL_KEY.into(),
            why: "a surface material table needs schema version 3 or newer",
        });
    }
    // The cover kind table exists since version 6 (WDEF-024): an older file that has one was not written by a build that knew it.
    if found < 6 && table.contains_key(COVER_KEY) {
        return Err(LoadError::BadPath { path: COVER_KEY.into(), why: "a cover kind table needs schema version 6 or newer" });
    }
    for (i, m) in migrations.iter().enumerate() {
        if migrations[..i].iter().any(|n| n.from == m.from) {
            return Err(LoadError::Migration { from: m.from, message: "two migration steps start at this version".into() });
        }
    }
    let mut version = found;
    while version < current {
        let step = migrations.iter().find(|m| m.from == version).ok_or(LoadError::NoMigration { from: version })?;
        (step.apply)(&mut table).map_err(|message| LoadError::Migration { from: version, message })?;
        version += 1;
        table.insert(VERSION_KEY.to_string(), toml::Value::Integer(i64::from(version)));
    }
    table.remove(VERSION_KEY);
    let mut def = WorldDefinition::empty();
    // The surface material tables follow their own keys (WDEF-021), not the node rules.
    let materials = table.remove(SURFACE_MATERIAL_KEY);
    let reliefs = table.remove(RELIEF_KEY);
    let covers = table.remove(COVER_KEY);
    flatten("", &table, &mut def)?;
    if let Some(value) = materials {
        let bodies = value.as_table().ok_or(LoadError::WrongType {
            path: SURFACE_MATERIAL_KEY.into(),
            expected: "a table of bodies",
            found: value.type_str(),
        })?;
        for (body, v) in bodies {
            let path = format!("{SURFACE_MATERIAL_KEY}.{body}");
            let index: u32 = body
                .parse()
                .ok()
                .filter(|_| body == "0" || !body.starts_with('0'))
                .ok_or(LoadError::BadPath { path: path.clone(), why: "a body index (a whole number without leading zeros)" })?;
            let t = crate::surface_material::SurfaceMaterialTable::from_value(body, v)
                .map_err(|why| LoadError::Material { path: path.clone(), why })?;
            def.set_surface_material(crate::BodyId(index), t).map_err(|why| LoadError::Material { path: path.clone(), why })?;
        }
    }
    if let Some(value) = reliefs {
        let bodies = value.as_table().ok_or(LoadError::WrongType {
            path: RELIEF_KEY.into(),
            expected: "a table of bodies",
            found: value.type_str(),
        })?;
        for (body, v) in bodies {
            let path = format!("{RELIEF_KEY}.{body}");
            let index: u32 = body
                .parse()
                .ok()
                .filter(|_| body == "0" || !body.starts_with('0'))
                .ok_or(LoadError::BadPath { path: path.clone(), why: "a body index (a whole number without leading zeros)" })?;
            let t = crate::relief::ReliefTable::from_value(body, v).map_err(|why| LoadError::Relief { path: path.clone(), why })?;
            def.set_relief(crate::BodyId(index), t);
        }
    }
    if let Some(value) = covers {
        let bodies = value.as_table().ok_or(LoadError::WrongType {
            path: COVER_KEY.into(),
            expected: "a table of bodies",
            found: value.type_str(),
        })?;
        for (body, v) in bodies {
            let path = format!("{COVER_KEY}.{body}");
            let index: u32 = body
                .parse()
                .ok()
                .filter(|_| body == "0" || !body.starts_with('0'))
                .ok_or(LoadError::BadPath { path: path.clone(), why: "a body index (a whole number without leading zeros)" })?;
            let id = crate::BodyId(index);
            let materials = def.surface_material(id).into_owned();
            let t = crate::cover::CoverKindTable::from_value(body, v, &materials)
                .map_err(|why| LoadError::Cover { path: path.clone(), why })?;
            def.set_cover(id, t).map_err(|why| LoadError::Cover { path: path.clone(), why })?;
        }
    }
    Ok(def)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Integer,
    Float,
}

/// The fixed type of the paths the program reads (`GenContext`), if `path` is one of them.
fn expected_kind(path: &str) -> Option<Kind> {
    if path == WorldDefinition::SEED_PATH {
        return Some(Kind::Integer);
    }
    if crate::water::liquid_node(path).is_some() {
        return Some(Kind::Float);
    }
    match crate::water::sea_node(path) {
        Some("sea.liquid") => return Some(Kind::Integer),
        Some(_) => return Some(Kind::Float),
        None => {}
    }
    let rest = path.strip_prefix("body.")?;
    let (index, leaf) = rest.split_once('.')?;
    ((leaf == "radius_m" || leaf == "relief_scale") && !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()))
        .then_some(Kind::Float)
}

fn reserved(path: &str) -> bool {
    path == "derived" || path.starts_with("derived.") || path == VERSION_KEY || path.starts_with("schema_version.")
}

fn valid_segment(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn flatten(prefix: &str, table: &toml::Table, def: &mut WorldDefinition) -> Result<(), LoadError> {
    for (key, value) in table {
        let path = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
        if !valid_segment(key) {
            return Err(LoadError::BadPath { path, why: "keys may contain only letters, digits, `_` and `-`" });
        }
        if path == SITE_PATH {
            // The descent site: two numbers, latitude and longitude in degrees (GEN-108).
            let numbers: Option<Vec<f64>> = match value {
                toml::Value::Array(a) => a
                    .iter()
                    .map(|v| match v {
                        toml::Value::Float(f) => Some(*f),
                        toml::Value::Integer(i) => Some(*i as f64),
                        _ => None,
                    })
                    .collect(),
                _ => None,
            };
            match numbers.as_deref() {
                Some([lat, lon]) if lat.is_finite() && lon.is_finite() => {
                    if !(-90.0..=90.0).contains(lat) || !(-180.0..=180.0).contains(lon) {
                        return Err(LoadError::BadPath { path, why: "`world.site` is [latitude, longitude] within 90 and 180 degrees" });
                    }
                    def.set_site(*lat, *lon);
                }
                _ => return Err(LoadError::BadPath { path, why: "`world.site` is two numbers, [latitude, longitude] in degrees" }),
            }
            continue;
        }
        if is_height_field_path(&path) {
            // The one string value: the implementation id of the world's height field.
            match value {
                toml::Value::String(s) if path == HEIGHT_FIELD_PATH && valid_implementation_id(s) => def.set_height_field(s),
                toml::Value::String(_) if path == HEIGHT_FIELD_PATH => {
                    return Err(LoadError::BadPath { path, why: "an implementation id is letters, digits, `_` and `-`, and not empty" })
                }
                toml::Value::Integer(_) | toml::Value::Float(_) | toml::Value::Boolean(_) if path == HEIGHT_FIELD_PATH => {
                    return Err(LoadError::WrongType { path, expected: "a string (an implementation id)", found: "a number or boolean" })
                }
                _ => return Err(LoadError::BadPath { path, why: "`world.height_field` is the id of the height field and holds a string" }),
            }
            continue;
        }
        match value {
            toml::Value::Table(t) => flatten(&path, t, def)?,
            toml::Value::Integer(i) => match expected_kind(&path) {
                Some(Kind::Float) => {
                    // An integer literal for a float node is the same number when it is exactly representable.
                    if i.unsigned_abs() > 1 << 53 {
                        return Err(LoadError::NotCanonical {
                            path,
                            hint: "an integer this large is not exact as a float: write it with a decimal point",
                        });
                    }
                    set(def, &path, NodeValue::F64(*i as f64))?;
                }
                _ => {
                    let v = u64::try_from(*i).map_err(|_| LoadError::NegativeInteger { path: path.clone() })?;
                    set(def, &path, NodeValue::U64(v))?;
                }
            },
            toml::Value::Float(f) => {
                if !f.is_finite() {
                    return Err(LoadError::NonFinite { path });
                }
                if expected_kind(&path) == Some(Kind::Integer) {
                    return Err(LoadError::WrongType { path, expected: "an integer", found: "a float" });
                }
                set(def, &path, NodeValue::F64(*f))?;
            }
            // A `u64` beyond TOML's integer range, and only that, travels as a canonical decimal string.
            toml::Value::String(s) if s.bytes().all(|b| b.is_ascii_digit()) && !s.is_empty() => match s.parse::<u64>() {
                Ok(v) if i64::try_from(v).is_err() && expected_kind(&path) != Some(Kind::Float) => set(def, &path, NodeValue::U64(v))?,
                Ok(_) if expected_kind(&path) == Some(Kind::Float) => {
                    return Err(LoadError::WrongType { path, expected: "a float", found: "a string" })
                }
                Ok(_) => {
                    return Err(LoadError::NotCanonical {
                        path,
                        hint: "a quoted number is only for values above 9223372036854775807: write it as a plain integer",
                    })
                }
                Err(_) => return Err(LoadError::Unsupported { path, what: "string" }),
            },
            toml::Value::String(_) => return Err(LoadError::Unsupported { path, what: "string" }),
            toml::Value::Boolean(_) => return Err(LoadError::Unsupported { path, what: "boolean" }),
            toml::Value::Datetime(_) => return Err(LoadError::Unsupported { path, what: "date or time" }),
            toml::Value::Array(_) => return Err(LoadError::Unsupported { path, what: "array" }),
        }
    }
    Ok(())
}

fn set(def: &mut WorldDefinition, path: &str, value: NodeValue) -> Result<(), LoadError> {
    if reserved(path) {
        return Err(LoadError::BadPath { path: path.to_string(), why: "this name is reserved (`derived`, `schema_version`)" });
    }
    def.set(path, value);
    Ok(())
}

/// The canonical TOML text of a definition. `parse_definition(&to_toml(&d)?)` gives back a definition equal to `d`
/// (bit for bit), and equal definitions give equal text.
pub fn to_toml(def: &WorldDefinition) -> Result<String, LoadError> {
    if def.has_items() {
        return Err(LoadError::ItemsNotSupported);
    }
    let paths: BTreeSet<&str> = def.nodes().map(|(p, _)| p).collect();
    let mut root = Vec::new();
    let mut tables: std::collections::BTreeMap<&str, Vec<String>> = std::collections::BTreeMap::new();
    for (path, value) in def.nodes() {
        if path.split('.').any(|s| !valid_segment(s)) {
            return Err(LoadError::BadPath { path: path.to_string(), why: "keys may contain only letters, digits, `_` and `-`" });
        }
        if reserved(path) {
            return Err(LoadError::BadPath { path: path.to_string(), why: "this name is reserved (`derived`, `schema_version`)" });
        }
        // A value and a table cannot share a path.
        let mut prefix = path;
        while let Some((head, _)) = prefix.rsplit_once('.') {
            if paths.contains(head) {
                return Err(LoadError::Conflict { path: head.to_string(), other: path.to_string() });
            }
            prefix = head;
        }
        let text = match value {
            NodeValue::U64(v) if i64::try_from(v).is_ok() => v.to_string(),
            NodeValue::U64(v) => format!("\"{v}\""),
            NodeValue::F64(v) if v.is_finite() => format!("{v:?}"),
            NodeValue::F64(_) => return Err(LoadError::NonFinite { path: path.to_string() }),
        };
        match path.rsplit_once('.') {
            None => root.push(format!("{path} = {text}")),
            Some((table, leaf)) => tables.entry(table).or_default().push(format!("{leaf} = {text}")),
        }
    }
    if let Some(id) = def.height_field() {
        // `valid_implementation_id` holds by construction, so the id needs no escaping. Sorted by key, as the nodes are.
        let lines = tables.entry("world").or_default();
        lines.push(format!("height_field = \"{id}\""));
        lines.sort_by(|a, b| a.split(" = ").next().cmp(&b.split(" = ").next()));
    }
    if let Some((lat, lon)) = def.site() {
        let lines = tables.entry("world").or_default();
        lines.push(format!("site = [{lat:?}, {lon:?}]"));
        lines.sort_by(|a, b| a.split(" = ").next().cmp(&b.split(" = ").next()));
    }
    let mut out = format!("{VERSION_KEY} = {SCHEMA_VERSION}\n");
    for line in &root {
        out.push_str(line);
        out.push('\n');
    }
    for (table, lines) in &tables {
        out.push_str(&format!("\n[{table}]\n"));
        for line in lines {
            out.push_str(line);
            out.push('\n');
        }
    }
    // The surface material tables the definition holds explicitly, by body (WDEF-021); a body without one is not written (it has the preset).
    for body in def.surface_material_bodies() {
        let table = def.explicit_surface_material(body).expect("a body listed holds a table");
        out.push_str(&table.to_text(&body.0.to_string()));
    }
    // The cover kind tables (WDEF-024), by body; a body without one is not written (it places no cover).
    for body in def.cover_bodies() {
        let table = def.explicit_cover(body).expect("a body listed holds a table");
        out.push_str(&table.to_text(&body.0.to_string(), &def.surface_material(body)));
    }
    // The relief recipe tables (WDEF-023), by body; a definition without one writes nothing, so its text is today's. Last in the file.
    for body in def.relief_bodies() {
        let table = def.relief(body).expect("a body listed holds a table");
        out.push_str(&table.to_text(&body.0.to_string()));
    }
    Ok(out)
}
