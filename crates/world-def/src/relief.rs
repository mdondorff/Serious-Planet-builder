//! The relief recipe table of a body (WDEF-023, GEN-232, ADR 0144 point 4): recipes, each with a method (`noise` or `stamps`), its terms, its driver
//! weights, its amplitude response and a slope limit, one fallback recipe and the blend's power. World data held beside the nodes: it enters no node
//! hash, no definition hash and no base hash; its canonical bytes enter the field's inputs hash (GEN-232) through [`ReliefTable::canonical_bytes`].
//!
//! The file place is the top-level table `relief`: `[relief.<body>]` with `blend_power`, and the recipes in their order as `[[relief.<body>.recipe]]`.
//! The section is optional and needs no schema step: a definition without it parses and hashes as it always did.

use std::fmt::Write as _;

/// At most this many recipes in a table (the plan's fixed slot count, GEN-232).
pub const MAX_RECIPES: usize = 8;
/// The drivers read at the point (GEN-231), in their canonical order.
pub const POINT_DRIVERS: [&str; 2] = ["slope_deg", "curvature"];
/// The drivers read at the nodes (GEN-231), in their canonical order.
pub const NODE_DRIVERS: [&str; 9] = [
    "height_over_sea_m",
    "temperature_c",
    "precipitation_mm",
    "hardness",
    "soil_depth_m",
    "moisture",
    "erosion_depth_m",
    "fill_depth_m",
    "node_noise",
];
/// The driver names a recipe's weight may read: the point drivers, then the node drivers.
pub fn driver_names() -> impl Iterator<Item = &'static str> {
    POINT_DRIVERS.iter().chain(NODE_DRIVERS.iter()).copied()
}

/// The noise basis of a recipe (GEN-232).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basis {
    Perlin,
    Billow,
    Ridged,
}

impl Basis {
    pub fn name(self) -> &'static str {
        match self {
            Basis::Perlin => "perlin",
            Basis::Billow => "billow",
            Basis::Ridged => "ridged",
        }
    }
    fn from_name(s: &str) -> Option<Basis> {
        [Basis::Perlin, Basis::Billow, Basis::Ridged].into_iter().find(|b| b.name() == s)
    }
}

/// The terms of a `noise` recipe: the octaves of a basis with derivative damping and a domain warp, plus fall-line gullies (GEN-232).
#[derive(Clone, Debug, PartialEq)]
pub struct NoiseTerms {
    pub basis: Basis,
    /// The first octave's wavelength in metres (> 0).
    pub wavelength_m: f64,
    /// The finest octave's wavelength in metres (> 0, at most `wavelength_m`).
    pub min_wavelength_m: f64,
    /// Wavelength ratio between octaves (> 1).
    pub lacunarity: f64,
    /// Amplitude ratio between octaves (> 0).
    pub gain: f64,
    /// The derivative damping (>= 0).
    pub damping: f64,
    /// The domain warp's amplitude in metres (>= 0) and wavelength (> 0).
    pub warp_m: f64,
    pub warp_wavelength_m: f64,
    /// The gullies' depth in metres (>= 0), wavelength (> 0), octave count (1 to 4) and slope ramp in degrees (first corner > 0, second above it).
    pub gully_m: f64,
    pub gully_wavelength_m: f64,
    pub gully_octaves: u32,
    pub gully_slope_deg: [f64; 2],
}

/// The terms of a `stamps` recipe: a hex tiling of exemplars of one stamp family (GEN-232, GEN-233).
#[derive(Clone, Debug, PartialEq)]
pub struct StampTerms {
    /// The stamp id the recipe names (`Heightmap(<stamp_id>)`): a pack supplies it (GEN-233), else the plan is refused.
    pub stamp: String,
    /// The tiling's cell in metres (> 0) and the exemplars' texel in metres (> 0).
    pub cell_m: f64,
    pub texel_m: f64,
}

/// A recipe's method and its terms.
#[derive(Clone, Debug, PartialEq)]
pub enum Method {
    Noise(NoiseTerms),
    Stamps(StampTerms),
}

/// A trapezoid `[a, b, c, d]` (GEN-221): 1 on `[b, c]`, linear on `(a, b)` and `(c, d)`, 0 elsewhere.
pub type Trapezoid = [f64; 4];

/// One recipe.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub name: String,
    /// The fallback takes what the others leave (`1 - S`); exactly one per table.
    pub fallback: bool,
    /// The weight's trapezoids by driver, in the canonical driver order (a driver the recipe does not read is absent).
    pub when: Vec<(&'static str, Trapezoid)>,
    /// Optional break-up gains `k >= 0` (`GEN-239`) for `when` drivers in canonical driver order (only `k > 0` stored).
    pub when_breakup: Vec<(&'static str, f64)>,
    /// The amplitude response: a trapezoid over the slope floored at `slope_floor`, and one over the height over the sea; absent = 1.
    pub response_slope_deg: Option<Trapezoid>,
    pub response_height_over_sea_m: Option<Trapezoid>,
    /// Optional break-up gains `k >= 0` (`GEN-239`) for `response_slope_deg` and `response_height_over_sea_m` (`0.0` = absent).
    pub response_slope_breakup: f64,
    pub response_height_breakup: f64,
    /// The slope response's floor, in `[0, 1]`.
    pub slope_floor: f64,
    /// The amplitude in metres (> 0).
    pub amplitude_m: f64,
    /// The slope limit in degrees, in `(0, 90]` (90: no limit).
    pub slope_max_deg: f64,
    pub method: Method,
}

/// The relief recipe table of a body (WDEF-023).
#[derive(Clone, Debug, PartialEq)]
pub struct ReliefTable {
    /// The blend's power: an integer from 1 to 4 (1 linear).
    pub blend_power: u32,
    /// The recipes in their order (the order is part of the table's identity).
    pub recipes: Vec<Recipe>,
}

fn norm(x: f64) -> f64 {
    if x == 0.0 {
        0.0
    } else {
        x
    }
}

/// A number or an integer of the file as `f64`.
fn number(v: &toml::Value) -> Option<f64> {
    match v {
        toml::Value::Float(f) => Some(*f),
        toml::Value::Integer(i) => Some(*i as f64),
        _ => None,
    }
}

struct Ctx<'a> {
    body: &'a str,
    recipe: String,
}

impl Ctx<'_> {
    fn err(&self, key: &str, why: &str) -> String {
        if self.recipe.is_empty() {
            format!("relief.{}: key {key}: {why}", self.body)
        } else {
            format!("relief.{}: recipe {}: key {key}: {why}", self.body, self.recipe)
        }
    }
    fn num(&self, t: &toml::Table, key: &str) -> Result<Option<f64>, String> {
        match t.get(key) {
            None => Ok(None),
            Some(v) => {
                let x = number(v).ok_or_else(|| self.err(key, "must be a number"))?;
                if !x.is_finite() {
                    return Err(self.err(key, "must be finite"));
                }
                Ok(Some(norm(x)))
            }
        }
    }
    fn trapezoid(&self, v: &toml::Value, key: &str) -> Result<Trapezoid, String> {
        let a = v.as_array().filter(|a| a.len() == 4).ok_or_else(|| self.err(key, "must be four numbers [a, b, c, d]"))?;
        let mut out = [0.0; 4];
        for (o, x) in out.iter_mut().zip(a) {
            let x = number(x).ok_or_else(|| self.err(key, "must be four numbers [a, b, c, d]"))?;
            if !x.is_finite() {
                return Err(self.err(key, "must be finite"));
            }
            *o = norm(x);
        }
        if out.windows(2).any(|w| w[1] < w[0]) {
            return Err(self.err(key, "the corners must not decrease"));
        }
        Ok(out)
    }
}

const COMMON_KEYS: [&str; 12] = [
    "name",
    "method",
    "fallback",
    "when",
    "when_breakup",
    "response_slope_deg",
    "response_height_over_sea_m",
    "response_slope_breakup",
    "response_height_breakup",
    "slope_floor",
    "amplitude_m",
    "slope_max_deg",
];
const NOISE_KEYS: [&str; 11] = [
    "basis",
    "wavelength_m",
    "min_wavelength_m",
    "lacunarity",
    "gain",
    "damping",
    "warp_m",
    "warp_wavelength_m",
    "gully_m",
    "gully_wavelength_m",
    "gully_octaves",
];
const NOISE_KEYS_2: [&str; 1] = ["gully_slope_deg"];
const STAMP_KEYS: [&str; 3] = ["stamp", "cell_m", "texel_m"];

impl ReliefTable {
    /// The shipped Earth preset relief recipe table (`GEN-238`, SPIKE-166 `recipes-r2`, S-Erosion-10 D2 default:
    /// `rock` as built-in hex-tiled stamps with `cell_m = 112`, `texel_m = 2`, provisional `wider-ramp` + `GEN-239`
    /// `when_breakup = [("slope_deg", 8.0)]` rock row for the E2 owner look, and `meadow` as the noise fallback,
    /// `blend_power = 3`). `crates/world-def/tests/fixtures/relief_r2_stamps.toml` stays frozen for generator fixture tests.
    pub fn earth() -> ReliefTable {
        ReliefTable {
            blend_power: 3,
            recipes: vec![
                Recipe {
                    name: "rock".into(),
                    fallback: false,
                    when: vec![
                        ("slope_deg", [16.0, 42.0, 90.0, 91.0]),
                        ("curvature", [-1.0, -1.0, 0.0015, 0.006]),
                        ("hardness", [0.0, 0.3, 2.0, 3.0]),
                    ],
                    when_breakup: vec![("slope_deg", 8.0)],
                    response_slope_deg: Some([15.0, 55.0, 90.0, 91.0]),
                    response_height_over_sea_m: None,
                    response_slope_breakup: 0.0,
                    response_height_breakup: 0.0,
                    slope_floor: 0.2,
                    amplitude_m: 3.0,
                    slope_max_deg: 90.0,
                    method: Method::Stamps(StampTerms { stamp: "rock".into(), cell_m: 112.0, texel_m: 2.0 }),
                },
                Recipe {
                    name: "meadow".into(),
                    fallback: true,
                    when: Vec::new(),
                    when_breakup: Vec::new(),
                    response_slope_deg: Some([-1.0, 12.0, 90.0, 91.0]),
                    response_height_over_sea_m: None,
                    response_slope_breakup: 0.0,
                    response_height_breakup: 0.0,
                    slope_floor: 0.0,
                    amplitude_m: 0.6,
                    slope_max_deg: 90.0,
                    method: Method::Noise(NoiseTerms {
                        basis: Basis::Perlin,
                        wavelength_m: 48.0,
                        min_wavelength_m: 12.0,
                        lacunarity: 1.93,
                        gain: 0.35,
                        damping: 0.0,
                        warp_m: 20.0,
                        warp_wavelength_m: 120.0,
                        gully_m: 0.0,
                        gully_wavelength_m: 56.0,
                        gully_octaves: 1,
                        gully_slope_deg: [6.0, 25.0],
                    }),
                },
            ],
        }
    }

    /// Read the table of body `body` from its value in the file: `{ blend_power, recipe = [..] }`. A fault is refused naming the body, the recipe and the key.
    pub fn from_value(body: &str, value: &toml::Value) -> Result<ReliefTable, String> {
        let top = Ctx { body, recipe: String::new() };
        let t = value.as_table().ok_or_else(|| top.err("relief", "must be a table"))?;
        for k in t.keys() {
            if k != "blend_power" && k != "recipe" {
                return Err(top.err(k, "unknown key (a table holds blend_power and recipe)"));
            }
        }
        let blend_power = match t.get("blend_power") {
            None => 1,
            Some(toml::Value::Integer(i)) if (1..=4).contains(i) => *i as u32,
            Some(_) => return Err(top.err("blend_power", "must be an integer from 1 to 4")),
        };
        let list = t.get("recipe").and_then(toml::Value::as_array).ok_or_else(|| top.err("recipe", "must be an array of recipe tables"))?;
        if list.len() > MAX_RECIPES {
            return Err(top.err("recipe", &format!("at most {MAX_RECIPES} recipes, found {}", list.len())));
        }
        let mut recipes: Vec<Recipe> = Vec::with_capacity(list.len());
        for (i, r) in list.iter().enumerate() {
            let recipe = Self::recipe_from_value(body, i, r)?;
            if recipes.iter().any(|o| o.name == recipe.name) {
                return Err(Ctx { body, recipe: recipe.name.clone() }.err("name", "a recipe name is used once"));
            }
            recipes.push(recipe);
        }
        let fallbacks = recipes.iter().filter(|r| r.fallback).count();
        if fallbacks != 1 {
            return Err(top.err("fallback", &format!("exactly one recipe is the fallback, found {fallbacks}")));
        }
        Ok(ReliefTable { blend_power, recipes })
    }

    fn recipe_from_value(body: &str, index: usize, value: &toml::Value) -> Result<Recipe, String> {
        let mut cx = Ctx { body, recipe: format!("#{index}") };
        let t = value.as_table().ok_or_else(|| cx.err("recipe", "must be a table"))?;
        let name = match t.get("name") {
            Some(toml::Value::String(s)) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') => {
                s.clone()
            }
            _ => return Err(cx.err("name", "must be a name of letters, digits, - and _")),
        };
        cx.recipe = name.clone();
        let method_name = match t.get("method") {
            Some(toml::Value::String(s)) => s.as_str(),
            _ => return Err(cx.err("method", "must be \"noise\" or \"stamps\"")),
        };
        let stamps = match method_name {
            "noise" => false,
            "stamps" => true,
            _ => return Err(cx.err("method", "must be \"noise\" or \"stamps\"")),
        };
        for k in t.keys() {
            let known = COMMON_KEYS.contains(&k.as_str())
                || (!stamps && (NOISE_KEYS.contains(&k.as_str()) || NOISE_KEYS_2.contains(&k.as_str())))
                || (stamps && STAMP_KEYS.contains(&k.as_str()));
            if !known {
                return Err(cx.err(k, &format!("unknown key for a {method_name} recipe")));
            }
        }
        let fallback = match t.get("fallback") {
            None => false,
            Some(toml::Value::Boolean(b)) => *b,
            Some(_) => return Err(cx.err("fallback", "must be true or false")),
        };
        let amplitude_m = cx.num(t, "amplitude_m")?.ok_or_else(|| cx.err("amplitude_m", "is required"))?;
        if amplitude_m <= 0.0 {
            return Err(cx.err("amplitude_m", "must be above 0"));
        }
        let mut when: Vec<(&'static str, Trapezoid)> = Vec::new();
        if let Some(w) = t.get("when") {
            let wt = w.as_table().ok_or_else(|| cx.err("when", "must be a table of driver trapezoids"))?;
            for k in wt.keys() {
                if !driver_names().any(|d| d == k) {
                    return Err(cx.err(&format!("when.{k}"), "unknown driver"));
                }
            }
            for d in driver_names() {
                if let Some(v) = wt.get(d) {
                    when.push((d, cx.trapezoid(v, &format!("when.{d}"))?));
                }
            }
        }
        let mut when_breakup: Vec<(&'static str, f64)> = Vec::new();
        if let Some(wb) = t.get("when_breakup") {
            let wbt = wb.as_table().ok_or_else(|| cx.err("when_breakup", "must be a table of non-negative driver break-up gains"))?;
            for k in wbt.keys() {
                if !driver_names().any(|d| d == k) {
                    return Err(cx.err(&format!("when_breakup.{k}"), "unknown driver"));
                }
                if !when.iter().any(|(d, _)| *d == k) {
                    return Err(cx.err(&format!("when_breakup.{k}"), "driver is not present in when"));
                }
            }
            for d in driver_names() {
                if let Some(v) = wbt.get(d) {
                    let g = number(v).ok_or_else(|| cx.err(&format!("when_breakup.{d}"), "must be a number"))?;
                    if !g.is_finite() {
                        return Err(cx.err(&format!("when_breakup.{d}"), "must be finite"));
                    }
                    if g < 0.0 {
                        return Err(cx.err(&format!("when_breakup.{d}"), "must not be negative"));
                    }
                    let g = norm(g);
                    if g > 0.0 {
                        when_breakup.push((d, g));
                    }
                }
            }
        }
        let response_slope_deg = t.get("response_slope_deg").map(|v| cx.trapezoid(v, "response_slope_deg")).transpose()?;
        let response_height_over_sea_m =
            t.get("response_height_over_sea_m").map(|v| cx.trapezoid(v, "response_height_over_sea_m")).transpose()?;
        let response_slope_breakup = cx.num(t, "response_slope_breakup")?.unwrap_or(0.0);
        if response_slope_breakup < 0.0 {
            return Err(cx.err("response_slope_breakup", "must not be negative"));
        }
        if response_slope_breakup > 0.0 && response_slope_deg.is_none() {
            return Err(cx.err("response_slope_breakup", "requires response_slope_deg"));
        }
        let response_height_breakup = cx.num(t, "response_height_breakup")?.unwrap_or(0.0);
        if response_height_breakup < 0.0 {
            return Err(cx.err("response_height_breakup", "must not be negative"));
        }
        if response_height_breakup > 0.0 && response_height_over_sea_m.is_none() {
            return Err(cx.err("response_height_breakup", "requires response_height_over_sea_m"));
        }
        let slope_floor = cx.num(t, "slope_floor")?.unwrap_or(0.0);
        if !(0.0..=1.0).contains(&slope_floor) {
            return Err(cx.err("slope_floor", "must lie in [0, 1]"));
        }
        let slope_max_deg = cx.num(t, "slope_max_deg")?.unwrap_or(90.0);
        if !(slope_max_deg > 0.0 && slope_max_deg <= 90.0) {
            return Err(cx.err("slope_max_deg", "must lie in (0, 90]"));
        }
        let method = if stamps {
            let stamp = match t.get("stamp") {
                Some(toml::Value::String(s)) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') => {
                    s.clone()
                }
                _ => return Err(cx.err("stamp", "a stamp recipe names a stamp id (letters, digits, - and _)")),
            };
            let cell_m = cx.num(t, "cell_m")?.ok_or_else(|| cx.err("cell_m", "is required"))?;
            let texel_m = cx.num(t, "texel_m")?.ok_or_else(|| cx.err("texel_m", "is required"))?;
            if cell_m <= 0.0 {
                return Err(cx.err("cell_m", "must be above 0"));
            }
            if texel_m <= 0.0 {
                return Err(cx.err("texel_m", "must be above 0"));
            }
            Method::Stamps(StampTerms { stamp, cell_m, texel_m })
        } else {
            let basis = match t.get("basis") {
                None => Basis::Perlin,
                Some(toml::Value::String(s)) => Basis::from_name(s).ok_or_else(|| cx.err("basis", "must be perlin, billow or ridged"))?,
                Some(_) => return Err(cx.err("basis", "must be perlin, billow or ridged")),
            };
            let wavelength_m = cx.num(t, "wavelength_m")?.ok_or_else(|| cx.err("wavelength_m", "is required"))?;
            if wavelength_m <= 0.0 {
                return Err(cx.err("wavelength_m", "must be above 0"));
            }
            let min_wavelength_m = cx.num(t, "min_wavelength_m")?.unwrap_or(1.0);
            if min_wavelength_m <= 0.0 {
                return Err(cx.err("min_wavelength_m", "must be above 0"));
            }
            if min_wavelength_m > wavelength_m {
                return Err(cx.err("min_wavelength_m", "must not exceed wavelength_m"));
            }
            let lacunarity = cx.num(t, "lacunarity")?.unwrap_or(2.0);
            if lacunarity <= 1.0 {
                return Err(cx.err("lacunarity", "must be above 1"));
            }
            let gain = cx.num(t, "gain")?.unwrap_or(0.5);
            if gain <= 0.0 {
                return Err(cx.err("gain", "must be above 0"));
            }
            let damping = cx.num(t, "damping")?.unwrap_or(0.0);
            if damping < 0.0 {
                return Err(cx.err("damping", "must not be negative"));
            }
            let warp_m = cx.num(t, "warp_m")?.unwrap_or(0.0);
            if warp_m < 0.0 {
                return Err(cx.err("warp_m", "must not be negative"));
            }
            let warp_wavelength_m = cx.num(t, "warp_wavelength_m")?.unwrap_or(wavelength_m);
            if warp_wavelength_m <= 0.0 {
                return Err(cx.err("warp_wavelength_m", "must be above 0"));
            }
            let gully_m = cx.num(t, "gully_m")?.unwrap_or(0.0);
            if gully_m < 0.0 {
                return Err(cx.err("gully_m", "must not be negative"));
            }
            let gully_wavelength_m = cx.num(t, "gully_wavelength_m")?.unwrap_or(50.0);
            if gully_wavelength_m <= 0.0 {
                return Err(cx.err("gully_wavelength_m", "must be above 0"));
            }
            let gully_octaves = match t.get("gully_octaves") {
                None => 1,
                Some(toml::Value::Integer(i)) if (1..=4).contains(i) => *i as u32,
                Some(_) => return Err(cx.err("gully_octaves", "must be an integer from 1 to 4")),
            };
            let gully_slope_deg = match t.get("gully_slope_deg") {
                None => [8.0, 30.0],
                Some(v) => {
                    let a = v.as_array().filter(|a| a.len() == 2).ok_or_else(|| cx.err("gully_slope_deg", "must be two numbers [a, b]"))?;
                    let (x, y) = (number(&a[0]), number(&a[1]));
                    match (x, y) {
                        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => {
                            if x <= 0.0 {
                                return Err(cx.err(
                                    "gully_slope_deg",
                                    "the first corner must be above 0 degrees (the fall line is undefined on flat ground)",
                                ));
                            }
                            if y <= x {
                                return Err(cx.err("gully_slope_deg", "the second corner must exceed the first"));
                            }
                            [norm(x), norm(y)]
                        }
                        (Some(_), Some(_)) => return Err(cx.err("gully_slope_deg", "must be finite")),
                        _ => return Err(cx.err("gully_slope_deg", "must be two numbers [a, b]")),
                    }
                }
            };
            Method::Noise(NoiseTerms {
                basis,
                wavelength_m,
                min_wavelength_m,
                lacunarity,
                gain,
                damping,
                warp_m,
                warp_wavelength_m,
                gully_m,
                gully_wavelength_m,
                gully_octaves,
                gully_slope_deg,
            })
        };
        Ok(Recipe {
            name,
            fallback,
            when,
            when_breakup,
            response_slope_deg,
            response_height_over_sea_m,
            response_slope_breakup,
            response_height_breakup,
            slope_floor,
            amplitude_m,
            slope_max_deg,
            method,
        })
    }

    /// The canonical text of the table of body `body`: `[relief.<body>]` and its recipes in order, every key written, numbers as shortest round-trip floats,
    /// `-0.0` as `0.0`. `parse(canonical(x)) == x`, and the same table gives the same bytes.
    pub fn to_text(&self, body: &str) -> String {
        let mut s = String::new();
        let f = |x: f64| format!("{:?}", norm(x));
        let trap = |t: &Trapezoid| format!("[{}, {}, {}, {}]", f(t[0]), f(t[1]), f(t[2]), f(t[3]));
        let _ = write!(s, "\n[relief.{body}]\nblend_power = {}\n", self.blend_power);
        for r in &self.recipes {
            let _ = write!(s, "\n[[relief.{body}.recipe]]\nname = \"{}\"\n", r.name);
            let _ = writeln!(s, "method = \"{}\"", if matches!(r.method, Method::Noise(_)) { "noise" } else { "stamps" });
            let _ = writeln!(s, "fallback = {}", r.fallback);
            if !r.when.is_empty() {
                let items: Vec<String> = r.when.iter().map(|(d, t)| format!("{d} = {}", trap(t))).collect();
                let _ = writeln!(s, "when = {{ {} }}", items.join(", "));
            }
            let active_wb: Vec<String> = r.when_breakup.iter().filter(|(_, g)| *g > 0.0).map(|(d, g)| format!("{d} = {}", f(*g))).collect();
            if !active_wb.is_empty() {
                let _ = writeln!(s, "when_breakup = {{ {} }}", active_wb.join(", "));
            }
            if let Some(t) = &r.response_slope_deg {
                let _ = writeln!(s, "response_slope_deg = {}", trap(t));
            }
            if let Some(t) = &r.response_height_over_sea_m {
                let _ = writeln!(s, "response_height_over_sea_m = {}", trap(t));
            }
            if r.response_slope_breakup > 0.0 {
                let _ = writeln!(s, "response_slope_breakup = {}", f(r.response_slope_breakup));
            }
            if r.response_height_breakup > 0.0 {
                let _ = writeln!(s, "response_height_breakup = {}", f(r.response_height_breakup));
            }
            let _ = writeln!(s, "slope_floor = {}", f(r.slope_floor));
            let _ = writeln!(s, "amplitude_m = {}", f(r.amplitude_m));
            let _ = writeln!(s, "slope_max_deg = {}", f(r.slope_max_deg));
            match &r.method {
                Method::Noise(n) => {
                    let _ = writeln!(s, "basis = \"{}\"", n.basis.name());
                    let _ = writeln!(s, "wavelength_m = {}", f(n.wavelength_m));
                    let _ = writeln!(s, "min_wavelength_m = {}", f(n.min_wavelength_m));
                    let _ = writeln!(s, "lacunarity = {}", f(n.lacunarity));
                    let _ = writeln!(s, "gain = {}", f(n.gain));
                    let _ = writeln!(s, "damping = {}", f(n.damping));
                    let _ = writeln!(s, "warp_m = {}", f(n.warp_m));
                    let _ = writeln!(s, "warp_wavelength_m = {}", f(n.warp_wavelength_m));
                    let _ = writeln!(s, "gully_m = {}", f(n.gully_m));
                    let _ = writeln!(s, "gully_wavelength_m = {}", f(n.gully_wavelength_m));
                    let _ = writeln!(s, "gully_octaves = {}", n.gully_octaves);
                    let _ = writeln!(s, "gully_slope_deg = [{}, {}]", f(n.gully_slope_deg[0]), f(n.gully_slope_deg[1]));
                }
                Method::Stamps(m) => {
                    let _ = writeln!(s, "stamp = \"{}\"", m.stamp);
                    let _ = writeln!(s, "cell_m = {}", f(m.cell_m));
                    let _ = writeln!(s, "texel_m = {}", f(m.texel_m));
                }
            }
        }
        s
    }

    /// The canonical bytes of the table of body `body` (GEN-232): what enters the field's inputs hash, the text of [`ReliefTable::to_text`].
    pub fn canonical_bytes(&self, body: &str) -> Vec<u8> {
        self.to_text(body).into_bytes()
    }
}
