//! The surface material table of a body (WDEF-021, ADR 0138): the materials with stable ids, the substrates with trapezoid responses over the
//! driver vector of the point query (GEN-221), the overlays in their order, the fallback substrate and the rules of WDEF-012's surface types.
//! The table is world data held beside the nodes (it enters no node hash, so no height key); its words enter the surface material hash
//! (WDEF-022), which the readers of surface materials fold.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::region::SURFACE_TYPES;

/// The channels of the driver vector of the point query, in their order (GEN-221). A response names one of them.
pub const DRIVER_CHANNELS: [&str; 11] = [
    "slope_cos",
    "height_m",
    "liquid_depth_m",
    "temperature_c",
    "precipitation_mm",
    "soil_depth_m",
    "moisture",
    "insolation",
    "fill_depth_m",
    "erosion_depth_m",
    "breakup",
];
/// Version of the driver vector's channels and their order (GEN-221): part of the surface material hash.
pub const DRIVER_VECTOR_VERSION: u32 = 1;
/// The channel a response reads its break-up from (GEN-222).
pub const BREAKUP_CHANNEL: usize = 10;
/// At most this many materials in a table, and this many responses in an entry (WDEF-021).
pub const MAX_MATERIALS: usize = 64;
pub const MAX_RESPONSES: usize = 16;

/// The index of a channel by name.
pub fn channel_index(name: &str) -> Option<usize> {
    DRIVER_CHANNELS.iter().position(|c| *c == name)
}

/// A trapezoid response over one channel: 0 below `at[0]`, rising to 1 at `at[1]`, 1 to `at[2]`, falling to 0 at `at[3]` (WDEF-021, GEN-221).
/// `at[0] = at[1] = -inf` and `at[2] = at[3] = inf` are the open ends. `breakup` shifts the input by `breakup (b - 0.5)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Response {
    pub channel: usize,
    pub at: [f64; 4],
    pub breakup: f64,
}

/// A substrate or an overlay: a material id and its responses.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub material: u16,
    pub responses: Vec<Response>,
}

/// The rule of one of WDEF-012's surface types: a bias added to a channel and a scale of a material's suitability or coverage.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceTypeRule {
    /// By channel index.
    pub bias: BTreeMap<usize, f64>,
    /// By material id.
    pub scale: BTreeMap<u16, f64>,
}

/// The surface material table of a body (WDEF-021).
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceMaterialTable {
    /// `(id, name)` by id.
    pub materials: Vec<(u16, String)>,
    pub substrates: Vec<Entry>,
    /// Lowest first.
    pub overlays: Vec<Entry>,
    pub fallback: u16,
    /// By the index of the surface type in WDEF-012's table.
    pub rules: BTreeMap<usize, SurfaceTypeRule>,
}

fn r(channel: &str, at: [f64; 4], breakup: f64) -> Response {
    Response { channel: channel_index(channel).expect("a channel of the vector"), at, breakup }
}

const NI: f64 = f64::NEG_INFINITY;
const PI: f64 = f64::INFINITY;

impl SurfaceMaterialTable {
    /// The Earth preset (WDEF-021's tables, schema version 5): the table of a body that has none in its definition. Version 4's preset with:
    /// - shallow-water overlap across 0.0 to 1.0 m liquid depth (`shore` height `[-2.0, -1.5, 1.5, 3.0]` k=1 and `liquid_depth_m [-inf, -inf, 0, 1]`,
    ///   `seabed` `liquid_depth_m [0, 1, inf, inf]`), closing the brown soil fallback dead zone between 0.25 and 1.0 m;
    /// - `sand` precipitation break-up `k = 150` matching `grass`'s `k = 150`;
    /// - the `forest` surface-type rule scaling `forest` (id 10) instead of `grass` (id 4).
    pub fn earth() -> SurfaceMaterialTable {
        let mut t = Self::earth_v4();
        for s in &mut t.substrates {
            match s.material {
                5 => s.responses[1] = r("precipitation_mm", [NI, NI, 250.0, 900.0], 150.0),
                6 => {
                    s.responses[0] = r("height_m", [-2.0, -1.5, 1.5, 3.0], 1.0);
                    s.responses[2] = r("liquid_depth_m", [NI, NI, 0.0, 1.0], 0.0);
                }
                7 => s.responses[0] = r("liquid_depth_m", [0.0, 1.0, PI, PI], 0.0),
                _ => {}
            }
        }
        let forest_ty = SURFACE_TYPES.iter().position(|s| s.name == "forest").expect("a surface type of WDEF-012");
        if let Some(rule) = t.rules.get_mut(&forest_ty) {
            rule.scale.clear();
            rule.scale.insert(10, 2.0);
        }
        t
    }

    /// The Earth preset of schema version 4 (WDEF-021): what a body without a table meant in a file of version 4. The step from version 4 writes it
    /// into every such body (WDEF-002), so a version-4 world keeps its look.
    pub fn earth_v4() -> SurfaceMaterialTable {
        let mut t = Self::earth_v3();
        t.materials.push((10, "forest".to_string()));
        for s in &mut t.substrates {
            match s.material {
                4 => s.responses[1] = r("precipitation_mm", [250.0, 900.0, 1000.0, 2200.0], 150.0),
                5 => s.responses[1] = r("precipitation_mm", [NI, NI, 250.0, 900.0], 100.0),
                _ => {}
            }
        }
        t.substrates.push(Entry {
            material: 10,
            responses: vec![
                r("slope_cos", [0.80, 0.88, PI, PI], 0.04),
                r("precipitation_mm", [1000.0, 2200.0, PI, PI], 150.0),
                r("temperature_c", [-4.0, 2.0, PI, PI], 2.0),
                r("liquid_depth_m", [NI, NI, 0.0, 0.25], 0.0),
            ],
        });
        for o in &mut t.overlays {
            if o.material == 9 {
                o.responses[0] = r("temperature_c", [NI, NI, -8.0, -1.0], 2.0);
                o.responses.push(r("slope_cos", [0.55, 0.80, PI, PI], 0.0));
            }
        }
        t
    }

    /// The Earth preset of schema version 3 (WDEF-021): what a body without a table meant in a file of version 3 or older. The step from version 3 writes it
    /// into every such body (WDEF-002), so an older world keeps its look.
    pub fn earth_v3() -> SurfaceMaterialTable {
        let names = ["rock", "scree", "soil", "grass", "sand", "shore", "seabed", "wet", "snow"];
        let materials: Vec<(u16, String)> = names.iter().enumerate().map(|(i, n)| (i as u16 + 1, n.to_string())).collect();
        let e = |m: u16, responses: Vec<Response>| Entry { material: m, responses };
        let substrates = vec![
            e(1, vec![r("slope_cos", [NI, NI, 0.70, 0.80], 0.06)]),
            e(2, vec![r("slope_cos", [0.70, 0.78, 0.84, 0.90], 0.04)]),
            e(
                4,
                vec![
                    r("slope_cos", [0.80, 0.88, PI, PI], 0.04),
                    r("precipitation_mm", [250.0, 500.0, PI, PI], 150.0),
                    r("temperature_c", [-4.0, 2.0, PI, PI], 2.0),
                    r("liquid_depth_m", [NI, NI, 0.0, 0.25], 0.0),
                ],
            ),
            e(
                5,
                vec![
                    r("slope_cos", [0.82, 0.90, PI, PI], 0.0),
                    r("precipitation_mm", [NI, NI, 200.0, 350.0], 100.0),
                    r("liquid_depth_m", [NI, NI, 0.0, 0.25], 0.0),
                ],
            ),
            e(
                6,
                vec![
                    r("height_m", [-0.5, 0.0, 1.5, 3.0], 1.0),
                    r("slope_cos", [0.85, 0.92, PI, PI], 0.0),
                    r("liquid_depth_m", [NI, NI, 0.0, 0.25], 0.0),
                ],
            ),
            e(7, vec![r("liquid_depth_m", [0.25, 1.0, PI, PI], 0.0)]),
        ];
        let overlays = vec![
            e(8, vec![r("moisture", [0.65, 0.85, PI, PI], 0.1), r("slope_cos", [0.90, 0.96, PI, PI], 0.0)]),
            e(9, vec![r("temperature_c", [NI, NI, -4.0, 0.0], 2.0)]),
        ];
        let ty = |name: &str| SURFACE_TYPES.iter().position(|s| s.name == name).expect("a surface type of WDEF-012");
        let ch = |name: &str| channel_index(name).expect("a channel");
        let rule = |bias: &[(&str, f64)], scale: &[(u16, f64)]| SurfaceTypeRule {
            bias: bias.iter().map(|(c, v)| (ch(c), *v)).collect(),
            scale: scale.iter().copied().collect(),
        };
        let rules = BTreeMap::from([
            (ty("rock"), rule(&[], &[(1, 3.0), (2, 2.0)])),
            (ty("sand"), rule(&[], &[(5, 3.0), (6, 2.0)])),
            (ty("grass"), rule(&[], &[(4, 3.0)])),
            (ty("snow"), rule(&[("temperature_c", -8.0)], &[])),
            (ty("forest"), rule(&[("moisture", 0.2)], &[(4, 2.0)])),
            (ty("ice"), rule(&[("temperature_c", -15.0)], &[])),
            (ty("desert"), rule(&[("precipitation_mm", -300.0)], &[(5, 2.0)])),
            (ty("wetland"), rule(&[("moisture", 0.4)], &[(8, 2.0)])),
            (ty("urban"), rule(&[], &[(4, 0.3)])),
        ]);
        SurfaceMaterialTable { materials, substrates, overlays, fallback: 3, rules }
    }

    /// The name of material `id`.
    pub fn name(&self, id: u16) -> Option<&str> {
        self.materials.iter().find(|(i, _)| *i == id).map(|(_, n)| n.as_str())
    }

    /// The id of the material called `name`.
    pub fn id(&self, name: &str) -> Option<u16> {
        self.materials.iter().find(|(_, n)| n == name).map(|(i, _)| *i)
    }

    /// Why the table cannot be one, if it cannot (WDEF-021): the entry and the fault.
    pub fn refusal(&self) -> Option<String> {
        if self.materials.is_empty() {
            return Some("the table has no material".into());
        }
        if self.materials.len() > MAX_MATERIALS {
            return Some(format!("the table has {} materials, at most {MAX_MATERIALS}", self.materials.len()));
        }
        for (k, (id, name)) in self.materials.iter().enumerate() {
            if *id == 0 {
                return Some(format!("material `{name}`: the id 0 is outside 1 to 65535"));
            }
            if !valid_name(name) {
                return Some(format!("material id {id}: the name `{name}` is not letters, digits, `_` and `-`"));
            }
            if self.materials[..k].iter().any(|(i, _)| i == id) {
                return Some(format!("material `{name}`: the id {id} is repeated"));
            }
            if self.materials[..k].iter().any(|(_, n)| n == name) {
                return Some(format!("material `{name}`: the name is repeated"));
            }
        }
        if self.materials.windows(2).any(|w| w[0].0 > w[1].0) {
            return Some("the materials are not in the order of their ids".into());
        }
        let mut used: Vec<u16> = Vec::new();
        for (kind, list) in [("substrate", &self.substrates), ("overlay", &self.overlays)] {
            for (k, e) in list.iter().enumerate() {
                let Some(name) = self.name(e.material) else {
                    return Some(format!("{kind} {k}: the material id {} is not in the table", e.material));
                };
                if used.contains(&e.material) {
                    return Some(format!("{kind} `{name}`: the material is used twice"));
                }
                used.push(e.material);
                if kind == "substrate" && e.responses.is_empty() {
                    return Some(format!("substrate `{name}`: a substrate needs a response (only the fallback has none)"));
                }
                if e.responses.len() > MAX_RESPONSES {
                    return Some(format!("{kind} `{name}`: {} responses, at most {MAX_RESPONSES}", e.responses.len()));
                }
                for (j, resp) in e.responses.iter().enumerate() {
                    if let Some(why) = response_refusal(resp) {
                        return Some(format!("{kind} `{name}`, response {j}: {why}"));
                    }
                }
            }
        }
        match self.name(self.fallback) {
            None => return Some(format!("the fallback id {} is not a material of the table", self.fallback)),
            Some(name) if used.contains(&self.fallback) => {
                return Some(format!("the fallback `{name}` is also a substrate or an overlay"));
            }
            Some(_) => {}
        }
        for (ty, rule) in &self.rules {
            let Some(surface) = SURFACE_TYPES.get(*ty) else {
                return Some(format!("a surface-type rule for the index {ty}, outside WDEF-012's table"));
            };
            for (c, v) in &rule.bias {
                if *c >= DRIVER_CHANNELS.len() {
                    return Some(format!("surface type `{}`: a bias of an unknown channel {c}", surface.name));
                }
                if !v.is_finite() {
                    return Some(format!("surface type `{}`: the bias of `{}` is not finite", surface.name, DRIVER_CHANNELS[*c]));
                }
            }
            for (m, s) in &rule.scale {
                if self.name(*m).is_none() {
                    return Some(format!("surface type `{}`: a scale of the material id {m}, not in the table", surface.name));
                }
                if *m == self.fallback {
                    return Some(format!(
                        "surface type `{}`: a scale of the fallback `{}`, which has no suitability to scale",
                        surface.name,
                        self.name(*m).unwrap_or("?")
                    ));
                }
                if !(s.is_finite() && *s >= 0.0) {
                    return Some(format!(
                        "surface type `{}`: the scale {s} of `{}` is not finite and at least 0",
                        surface.name,
                        self.name(*m).unwrap_or("?")
                    ));
                }
            }
        }
        None
    }

    /// The canonical words of the table (WDEF-022): the version of the driver vector, the materials by id, the substrates and overlays in
    /// their order with their responses, the fallback, the rules by surface type with their biases by channel and scales by id.
    pub fn words(&self) -> Vec<u64> {
        let mut v = vec![0x736d_7462, u64::from(DRIVER_VECTOR_VERSION), self.materials.len() as u64];
        for (id, name) in &self.materials {
            v.push(u64::from(*id));
            v.push(name.len() as u64);
            v.extend(name.bytes().map(u64::from));
        }
        for list in [&self.substrates, &self.overlays] {
            v.push(list.len() as u64);
            for e in list {
                v.extend([u64::from(e.material), e.responses.len() as u64]);
                for resp in &e.responses {
                    v.push(resp.channel as u64);
                    v.extend(resp.at.iter().map(|x| canonical_bits(*x)));
                    v.push(canonical_bits(resp.breakup));
                }
            }
        }
        v.push(u64::from(self.fallback));
        v.push(self.rules.len() as u64);
        for (ty, rule) in &self.rules {
            v.extend([*ty as u64, rule.bias.len() as u64]);
            for (c, b) in &rule.bias {
                v.extend([*c as u64, canonical_bits(*b)]);
            }
            v.push(rule.scale.len() as u64);
            for (m, s) in &rule.scale {
                v.extend([u64::from(*m), canonical_bits(*s)]);
            }
        }
        v
    }

    /// The table as a `toml::Value` of the file's keys (WDEF-021), for a migration or a test.
    pub fn to_value(&self) -> toml::Value {
        let text = self.to_text("t");
        let table: toml::Table = text.parse().expect("the canonical text parses");
        table["surface_material"]["t"].clone()
    }

    /// The canonical text of the table of body `body` (WDEF-021): `[surface_material.<body>]` and its entries.
    pub fn to_text(&self, body: &str) -> String {
        let name = |id: u16| self.name(id).unwrap_or("?").to_string();
        let f = |x: f64| format!("{x:?}");
        let mut out = String::new();
        let _ = writeln!(out, "\n[surface_material.{body}]");
        let _ = writeln!(out, "fallback = \"{}\"", name(self.fallback));
        for (id, n) in &self.materials {
            let _ = writeln!(out, "\n[[surface_material.{body}.material]]\nid = {id}\nname = \"{n}\"");
        }
        for (kind, list) in [("substrate", &self.substrates), ("overlay", &self.overlays)] {
            for e in list {
                let responses: Vec<String> = e
                    .responses
                    .iter()
                    .map(|r| {
                        format!(
                            "{{ channel = \"{}\", at = [{}, {}, {}, {}], breakup = {} }}",
                            DRIVER_CHANNELS[r.channel],
                            f(r.at[0]),
                            f(r.at[1]),
                            f(r.at[2]),
                            f(r.at[3]),
                            f(r.breakup)
                        )
                    })
                    .collect();
                let _ = writeln!(
                    out,
                    "\n[[surface_material.{body}.{kind}]]\nmaterial = \"{}\"\nresponse = [{}]",
                    name(e.material),
                    responses.join(", ")
                );
            }
        }
        let mut rules: Vec<(&str, &SurfaceTypeRule)> = self.rules.iter().map(|(t, r)| (SURFACE_TYPES[*t].name, r)).collect();
        rules.sort_by(|a, b| a.0.cmp(b.0));
        for (ty, rule) in rules {
            let _ = writeln!(out, "\n[surface_material.{body}.surface_type.{ty}]");
            let mut bias: Vec<(&str, f64)> = rule.bias.iter().map(|(c, v)| (DRIVER_CHANNELS[*c], *v)).collect();
            bias.sort_by(|a, b| a.0.cmp(b.0));
            let mut scale: Vec<(String, f64)> = rule.scale.iter().map(|(m, v)| (name(*m), *v)).collect();
            scale.sort_by(|a, b| a.0.cmp(&b.0));
            let inline = |kv: Vec<String>| format!("{{ {} }}", kv.join(", "));
            let _ = writeln!(out, "bias = {}", inline(bias.iter().map(|(k, v)| format!("{k} = {}", f(*v))).collect()));
            let _ = writeln!(out, "scale = {}", inline(scale.iter().map(|(k, v)| format!("{k} = {}", f(*v))).collect()));
        }
        out
    }

    /// The table of body `body` from its file keys (WDEF-021); an error names the body, the entry and the fault.
    pub fn from_value(body: &str, value: &toml::Value) -> Result<SurfaceMaterialTable, String> {
        let at = |what: String| format!("surface_material.{body}: {what}");
        let t = value.as_table().ok_or_else(|| at("not a table".into()))?;
        for key in t.keys() {
            if !["fallback", "material", "substrate", "overlay", "surface_type"].contains(&key.as_str()) {
                return Err(at(format!("unknown key `{key}`")));
            }
        }
        let mut materials: Vec<(u16, String)> = Vec::new();
        for (k, m) in array_of_tables(t, "material").map_err(at)?.iter().enumerate() {
            let id = m.get("id").and_then(|v| v.as_integer()).ok_or_else(|| at(format!("material {k}: `id` is not a whole number")))?;
            let id =
                u16::try_from(id).ok().filter(|i| *i >= 1).ok_or_else(|| at(format!("material {k}: the id {id} is outside 1 to 65535")))?;
            let name = m.get("name").and_then(|v| v.as_str()).ok_or_else(|| at(format!("material {k}: `name` is not a string")))?;
            if let Some(extra) = m.keys().find(|k| !["id", "name"].contains(&k.as_str())) {
                return Err(at(format!("material `{name}`: unknown key `{extra}`")));
            }
            materials.push((id, name.to_string()));
        }
        materials.sort_by_key(|(i, _)| *i);
        // The materials' own faults first (a repeated id or name), so an entry naming one is judged against a valid list.
        let only = SurfaceMaterialTable {
            materials: materials.clone(),
            substrates: Vec::new(),
            overlays: Vec::new(),
            fallback: 0,
            rules: BTreeMap::new(),
        };
        if let Some(why) = only.refusal().filter(|w| !w.starts_with("the fallback")) {
            return Err(at(why));
        }
        let names = materials.clone();
        let id_of = |name: &str| names.iter().find(|(_, n)| n == name).map(|(i, _)| *i);
        let entries = |kind: &str| -> Result<Vec<Entry>, String> {
            let mut out = Vec::new();
            for (k, e) in array_of_tables(t, kind).map_err(at)?.iter().enumerate() {
                let mname =
                    e.get("material").and_then(|v| v.as_str()).ok_or_else(|| at(format!("{kind} {k}: `material` is not a string")))?;
                let material = id_of(mname).ok_or_else(|| at(format!("{kind} {k}: the material `{mname}` is not in the table")))?;
                if let Some(extra) = e.keys().find(|k| !["material", "response"].contains(&k.as_str())) {
                    return Err(at(format!("{kind} `{mname}`: unknown key `{extra}`")));
                }
                let mut responses = Vec::new();
                if let Some(list) = e.get("response") {
                    let list = list.as_array().ok_or_else(|| at(format!("{kind} `{mname}`: `response` is not an array")))?;
                    for (j, rv) in list.iter().enumerate() {
                        let rt = rv.as_table().ok_or_else(|| at(format!("{kind} `{mname}`, response {j}: not a table")))?;
                        if let Some(extra) = rt.keys().find(|k| !["channel", "at", "breakup"].contains(&k.as_str())) {
                            return Err(at(format!("{kind} `{mname}`, response {j}: unknown key `{extra}`")));
                        }
                        let cname = rt
                            .get("channel")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| at(format!("{kind} `{mname}`, response {j}: `channel` is not a string")))?;
                        let channel =
                            channel_index(cname).ok_or_else(|| at(format!("{kind} `{mname}`, response {j}: unknown channel `{cname}`")))?;
                        let corners = rt
                            .get("at")
                            .and_then(|v| v.as_array())
                            .filter(|a| a.len() == 4)
                            .ok_or_else(|| at(format!("{kind} `{mname}`, response {j}: `at` is not four numbers")))?;
                        let mut c = [0.0f64; 4];
                        for (i, x) in corners.iter().enumerate() {
                            c[i] = number(x).ok_or_else(|| at(format!("{kind} `{mname}`, response {j}: corner {i} is not a number")))?;
                        }
                        let breakup = match rt.get("breakup") {
                            None => 0.0,
                            Some(x) => number(x).ok_or_else(|| at(format!("{kind} `{mname}`, response {j}: `breakup` is not a number")))?,
                        };
                        responses.push(Response { channel, at: c, breakup });
                    }
                }
                out.push(Entry { material, responses });
            }
            Ok(out)
        };
        let substrates = entries("substrate")?;
        let overlays = entries("overlay")?;
        let fname = t.get("fallback").and_then(|v| v.as_str()).ok_or_else(|| at("`fallback` is missing or not a string".into()))?;
        let fallback = id_of(fname).ok_or_else(|| at(format!("the fallback `{fname}` is not a material of the table")))?;
        let mut rules = BTreeMap::new();
        if let Some(st) = t.get("surface_type") {
            let st = st.as_table().ok_or_else(|| at("`surface_type` is not a table".into()))?;
            for (ty, rv) in st {
                let index = SURFACE_TYPES
                    .iter()
                    .position(|s| s.name == ty)
                    .ok_or_else(|| at(format!("surface type `{ty}` is not in WDEF-012's table")))?;
                let rt = rv.as_table().ok_or_else(|| at(format!("surface type `{ty}`: not a table")))?;
                let mut rule = SurfaceTypeRule::default();
                for (key, v) in rt {
                    let kv = v.as_table().ok_or_else(|| at(format!("surface type `{ty}`: `{key}` is not a table")))?;
                    match key.as_str() {
                        "bias" => {
                            for (c, x) in kv {
                                let ci = channel_index(c)
                                    .ok_or_else(|| at(format!("surface type `{ty}`: a bias of the unknown channel `{c}`")))?;
                                let x = number(x).ok_or_else(|| at(format!("surface type `{ty}`: the bias of `{c}` is not a number")))?;
                                rule.bias.insert(ci, x);
                            }
                        }
                        "scale" => {
                            for (m, x) in kv {
                                let mi = id_of(m)
                                    .ok_or_else(|| at(format!("surface type `{ty}`: a scale of `{m}`, not a material of the table")))?;
                                let x = number(x).ok_or_else(|| at(format!("surface type `{ty}`: the scale of `{m}` is not a number")))?;
                                rule.scale.insert(mi, x);
                            }
                        }
                        other => return Err(at(format!("surface type `{ty}`: unknown key `{other}`"))),
                    }
                }
                rules.insert(index, rule);
            }
        }
        let table = SurfaceMaterialTable { materials, substrates, overlays, fallback, rules };
        if let Some(why) = table.refusal() {
            return Err(at(why));
        }
        Ok(table)
    }
}

fn response_refusal(r: &Response) -> Option<String> {
    if r.channel >= DRIVER_CHANNELS.len() {
        return Some(format!("unknown channel {}", r.channel));
    }
    let [a, b, c, d] = r.at;
    if [a, b, c, d].iter().any(|x| x.is_nan()) {
        return Some("a corner is not a number".into());
    }
    let open_low = a == f64::NEG_INFINITY && b == f64::NEG_INFINITY;
    let open_high = c == f64::INFINITY && d == f64::INFINITY;
    let finite = |x: f64| x.is_finite();
    if !((open_low || (finite(a) && finite(b))) && (open_high || (finite(c) && finite(d)))) {
        return Some(format!("the corners {:?} are not finite (only `a = b = -inf` and `c = d = inf` are open ends)", r.at));
    }
    if !(a <= b && b <= c && c <= d) {
        return Some(format!("the corners {:?} are not in order (a <= b <= c <= d)", r.at));
    }
    if !r.breakup.is_finite() {
        return Some("the break-up amplitude is not finite".into());
    }
    None
}

fn valid_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn number(v: &toml::Value) -> Option<f64> {
    match v {
        toml::Value::Float(f) => Some(*f),
        toml::Value::Integer(i) => Some(*i as f64),
        _ => None,
    }
}

fn array_of_tables<'a>(t: &'a toml::Table, key: &str) -> Result<Vec<&'a toml::Table>, String> {
    match t.get(key) {
        None => Ok(Vec::new()),
        Some(toml::Value::Array(a)) => {
            a.iter().map(|v| v.as_table().ok_or_else(|| format!("`{key}` holds an entry that is not a table"))).collect()
        }
        Some(_) => Err(format!("`{key}` is not an array of tables")),
    }
}

/// `-0.0` read as `0.0`, as bits (WDEF-003).
fn canonical_bits(v: f64) -> u64 {
    if v == 0.0 {
        0.0f64.to_bits()
    } else {
        v.to_bits()
    }
}
