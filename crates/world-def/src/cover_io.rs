//! The file form of the cover kind table (WDEF-024): `[cover.<body>]` with its mask groups (`[[cover.<body>.group]]`), kinds (`[[cover.<body>.kind]]`) and surface-type
//! rules (`[cover.<body>.surface_type.<name>]`). Material names, kind names and group names stand for ids and indices; the canonical text round-trips bit for bit.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::cover::{Affinity, CoverClass, CoverKind, CoverKindTable, KindDist, MaskParams, MaskSource, ScaleMarks, MAX_REGION_KIND_SCALE};
use crate::region::SURFACE_TYPES;
use crate::surface_material::{channel_index, Response, SurfaceMaterialTable, DRIVER_CHANNELS};

fn f(x: f64) -> String {
    format!("{x:?}")
}

fn number(v: &toml::Value) -> Option<f64> {
    match v {
        toml::Value::Float(x) => Some(*x),
        toml::Value::Integer(i) => Some(*i as f64),
        _ => None,
    }
}

fn mask_inline(p: &MaskParams) -> String {
    format!("scale_m = {}, phi = {}, salt = {}", f(p.scale_m), f(p.phi), p.salt)
}

impl CoverKindTable {
    /// The canonical text of the table of body `body` (WDEF-024); `materials` names the surface materials the compatibilities refer to.
    pub fn to_text(&self, body: &str, materials: &SurfaceMaterialTable) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "\n[cover.{body}]");
        for (name, p) in &self.groups {
            let _ = writeln!(out, "\n[[cover.{body}.group]]\nname = \"{name}\"\n{}", mask_inline(p).replace(", ", "\n"));
        }
        for k in &self.kinds {
            let _ = writeln!(out, "\n[[cover.{body}.kind]]");
            let _ = writeln!(out, "id = {}\nname = \"{}\"\nclass = \"{}\"\nsub_tier = {}", k.id, k.name, k.class.name(), k.sub_tier);
            let _ = writeln!(out, "spacing_m = {}\nfootprint_m = {}\nslope_max_k = {}", f(k.spacing_m), f(k.footprint_m), f(k.slope_max_k));
            let mut compat: Vec<(String, f64)> =
                k.compat.iter().map(|(m, v)| (materials.name(*m).map_or_else(|| format!("m{m}"), str::to_string), *v)).collect();
            compat.sort_by(|a, b| a.0.cmp(&b.0));
            let _ =
                writeln!(out, "compat = {{ {} }}", compat.iter().map(|(n, v)| format!("{n} = {}", f(*v))).collect::<Vec<_>>().join(", "));
            let responses: Vec<String> = k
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
            let _ = writeln!(out, "response = [{}]", responses.join(", "));
            let d = &k.dist;
            let _ = writeln!(out, "g = {}", f(d.g));
            match &d.mask {
                MaskSource::None => {}
                MaskSource::Own(p) => {
                    let _ = writeln!(out, "mask = {{ source = \"own\", {} }}", mask_inline(p));
                }
                MaskSource::Group(i) => {
                    let _ = writeln!(out, "mask = {{ source = \"group\", group = \"{}\" }}", self.groups[*i].0);
                }
                MaskSource::ComplementTimesOwn { group, own } => {
                    let _ =
                        writeln!(out, "mask = {{ source = \"complement\", group = \"{}\", {} }}", self.groups[*group].0, mask_inline(own));
                }
            }
            if let Some(a) = d.affinity {
                let targets: Vec<String> =
                    CoverClass::ALL.iter().filter(|c| a.targets & c.bit() != 0).map(|c| format!("\"{}\"", c.name())).collect();
                let _ = writeln!(
                    out,
                    "affinity = {{ alpha = {}, width_m = {}, targets = [{}] }}",
                    f(a.alpha),
                    f(a.width_m),
                    targets.join(", ")
                );
            }
            let s = &d.scale;
            if *s != ScaleMarks::NONE {
                let _ = writeln!(
                    out,
                    "scale = {{ k_jitter = {}, k_mask = {}, k_ring = {}, lo = {}, hi = {} }}",
                    f(s.k_jitter),
                    f(s.k_mask),
                    f(s.k_ring),
                    f(s.lo),
                    f(s.hi)
                );
            }
        }
        let mut rules: Vec<(&str, &BTreeMap<u16, f64>)> =
            self.rules.iter().filter(|(_, r)| !r.is_empty()).map(|(t, r)| (SURFACE_TYPES[*t].name, r)).collect();
        rules.sort_by(|a, b| a.0.cmp(b.0));
        for (ty, rule) in rules {
            let mut scales: Vec<(String, f64)> =
                rule.iter().map(|(id, v)| (self.kind(*id).map_or_else(|| format!("k{id}"), |k| k.name.clone()), *v)).collect();
            scales.sort_by(|a, b| a.0.cmp(&b.0));
            let _ = writeln!(out, "\n[cover.{body}.surface_type.{ty}]");
            let _ =
                writeln!(out, "scale = {{ {} }}", scales.iter().map(|(n, v)| format!("{n} = {}", f(*v))).collect::<Vec<_>>().join(", "));
        }
        out
    }

    /// The table as a `toml::Value` of the file's keys, for a migration or a test.
    pub fn to_value(&self, materials: &SurfaceMaterialTable) -> toml::Value {
        let text = self.to_text("t", materials);
        let table: toml::Table = text.parse().expect("the canonical text parses");
        table["cover"]["t"].clone()
    }

    /// The table of body `body` from its file keys (WDEF-024); an error names the body, the entry and the fault.
    pub fn from_value(body: &str, value: &toml::Value, materials: &SurfaceMaterialTable) -> Result<CoverKindTable, String> {
        let at = |what: String| format!("cover.{body}: {what}");
        let t = value.as_table().ok_or_else(|| at("not a table".into()))?;
        for key in t.keys() {
            if !["group", "kind", "surface_type"].contains(&key.as_str()) {
                return Err(at(format!("unknown key `{key}`")));
            }
        }
        let tables = |key: &str| -> Result<Vec<&toml::Table>, String> {
            match t.get(key) {
                None => Ok(Vec::new()),
                Some(toml::Value::Array(a)) => {
                    a.iter().map(|v| v.as_table().ok_or_else(|| at(format!("`{key}` holds an entry that is not a table")))).collect()
                }
                Some(_) => Err(at(format!("`{key}` is not an array of tables"))),
            }
        };
        let num = |tab: &toml::Table, key: &str, what: &str| -> Result<f64, String> {
            tab.get(key).and_then(number).ok_or_else(|| at(format!("{what}: `{key}` is not a number")))
        };
        let check_keys = |tab: &toml::Table, allowed: &[&str], what: &str| -> Result<(), String> {
            match tab.keys().find(|k| !allowed.contains(&k.as_str())) {
                Some(extra) => Err(at(format!("{what}: unknown key `{extra}`"))),
                None => Ok(()),
            }
        };
        let salt_of = |tab: &toml::Table, what: &str| -> Result<u64, String> {
            tab.get("salt")
                .and_then(|v| v.as_integer())
                .and_then(|i| u64::try_from(i).ok())
                .ok_or_else(|| at(format!("{what}: `salt` is not a whole number of at least 0")))
        };
        let mask_params = |tab: &toml::Table, what: &str| -> Result<MaskParams, String> {
            Ok(MaskParams { scale_m: num(tab, "scale_m", what)?, phi: num(tab, "phi", what)?, salt: salt_of(tab, what)? })
        };
        let mut groups: Vec<(String, MaskParams)> = Vec::new();
        for (i, g) in tables("group")?.into_iter().enumerate() {
            let what = format!("group {i}");
            check_keys(g, &["name", "scale_m", "phi", "salt"], &what)?;
            let name = g.get("name").and_then(|v| v.as_str()).ok_or_else(|| at(format!("{what}: `name` is not a string")))?;
            groups.push((name.to_string(), mask_params(g, &format!("group `{name}`"))?));
        }
        let group_index = |name: &str, what: &str| -> Result<usize, String> {
            groups.iter().position(|(n, _)| n == name).ok_or_else(|| at(format!("{what}: the mask group `{name}` is not in the table")))
        };
        let mut kinds: Vec<CoverKind> = Vec::new();
        for (i, k) in tables("kind")?.into_iter().enumerate() {
            let what = format!("kind {i}");
            check_keys(
                k,
                &[
                    "id",
                    "name",
                    "class",
                    "sub_tier",
                    "spacing_m",
                    "footprint_m",
                    "slope_max_k",
                    "compat",
                    "response",
                    "g",
                    "mask",
                    "affinity",
                    "scale",
                ],
                &what,
            )?;
            let name = k.get("name").and_then(|v| v.as_str()).ok_or_else(|| at(format!("{what}: `name` is not a string")))?;
            let what = format!("kind `{name}`");
            let id = k
                .get("id")
                .and_then(|v| v.as_integer())
                .and_then(|v| u16::try_from(v).ok())
                .ok_or_else(|| at(format!("{what}: `id` is not a whole number in 1 to 65535")))?;
            let cname = k.get("class").and_then(|v| v.as_str()).ok_or_else(|| at(format!("{what}: `class` is not a string")))?;
            let class = CoverClass::from_name(cname)
                .ok_or_else(|| at(format!("{what}: the class `{cname}` is not rock, shrub or ground_cover")))?;
            let sub_tier = match k.get("sub_tier") {
                None => 0,
                Some(v) => v
                    .as_integer()
                    .and_then(|v| u8::try_from(v).ok())
                    .ok_or_else(|| at(format!("{what}: `sub_tier` is not a small whole number")))?,
            };
            let mut compat = BTreeMap::new();
            if let Some(c) = k.get("compat") {
                let c = c.as_table().ok_or_else(|| at(format!("{what}: `compat` is not a table")))?;
                for (m, v) in c {
                    let mid =
                        materials.id(m).ok_or_else(|| at(format!("{what}: compat names `{m}`, not a surface material of the body")))?;
                    compat.insert(mid, number(v).ok_or_else(|| at(format!("{what}: compat `{m}` is not a number")))?);
                }
            }
            let mut responses = Vec::new();
            if let Some(list) = k.get("response") {
                let list = list.as_array().ok_or_else(|| at(format!("{what}: `response` is not an array")))?;
                for (j, rv) in list.iter().enumerate() {
                    let rt = rv.as_table().ok_or_else(|| at(format!("{what}, response {j}: not a table")))?;
                    check_keys(rt, &["channel", "at", "breakup"], &format!("{what}, response {j}"))?;
                    let cname = rt
                        .get("channel")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| at(format!("{what}, response {j}: `channel` is not a string")))?;
                    let channel = channel_index(cname).ok_or_else(|| at(format!("{what}, response {j}: unknown channel `{cname}`")))?;
                    let corners = rt
                        .get("at")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() == 4)
                        .ok_or_else(|| at(format!("{what}, response {j}: `at` is not four numbers")))?;
                    let mut c = [0.0f64; 4];
                    for (n, x) in corners.iter().enumerate() {
                        c[n] = number(x).ok_or_else(|| at(format!("{what}, response {j}: corner {n} is not a number")))?;
                    }
                    let breakup = match rt.get("breakup") {
                        None => 0.0,
                        Some(x) => number(x).ok_or_else(|| at(format!("{what}, response {j}: `breakup` is not a number")))?,
                    };
                    responses.push(Response { channel, at: c, breakup });
                }
            }
            let g = match k.get("g") {
                None => 0.0,
                Some(v) => number(v).ok_or_else(|| at(format!("{what}: `g` is not a number")))?,
            };
            let mask = match k.get("mask") {
                None => MaskSource::None,
                Some(v) => {
                    let m = v.as_table().ok_or_else(|| at(format!("{what}: `mask` is not a table")))?;
                    let source =
                        m.get("source").and_then(|v| v.as_str()).ok_or_else(|| at(format!("{what}: `mask.source` is not a string")))?;
                    let mw = format!("{what}: mask");
                    match source {
                        "own" => {
                            check_keys(m, &["source", "scale_m", "phi", "salt"], &mw)?;
                            MaskSource::Own(mask_params(m, &mw)?)
                        }
                        "group" => {
                            check_keys(m, &["source", "group"], &mw)?;
                            let gname =
                                m.get("group").and_then(|v| v.as_str()).ok_or_else(|| at(format!("{mw}: `group` is not a string")))?;
                            MaskSource::Group(group_index(gname, &mw)?)
                        }
                        "complement" => {
                            check_keys(m, &["source", "group", "scale_m", "phi", "salt"], &mw)?;
                            let gname =
                                m.get("group").and_then(|v| v.as_str()).ok_or_else(|| at(format!("{mw}: `group` is not a string")))?;
                            MaskSource::ComplementTimesOwn { group: group_index(gname, &mw)?, own: mask_params(m, &mw)? }
                        }
                        other => return Err(at(format!("{mw}: the source `{other}` is not own, group or complement"))),
                    }
                }
            };
            let affinity = match k.get("affinity") {
                None => None,
                Some(v) => {
                    let a = v.as_table().ok_or_else(|| at(format!("{what}: `affinity` is not a table")))?;
                    let aw = format!("{what}: affinity");
                    check_keys(a, &["alpha", "width_m", "targets"], &aw)?;
                    let mut targets = 0u8;
                    let list = a.get("targets").and_then(|v| v.as_array()).ok_or_else(|| at(format!("{aw}: `targets` is not an array")))?;
                    for tv in list {
                        let n = tv.as_str().ok_or_else(|| at(format!("{aw}: a target is not a string")))?;
                        targets |= CoverClass::from_name(n).ok_or_else(|| at(format!("{aw}: the target `{n}` is not a class")))?.bit();
                    }
                    Some(Affinity { alpha: num(a, "alpha", &aw)?, width_m: num(a, "width_m", &aw)?, targets })
                }
            };
            let scale = match k.get("scale") {
                None => ScaleMarks::NONE,
                Some(v) => {
                    let s = v.as_table().ok_or_else(|| at(format!("{what}: `scale` is not a table")))?;
                    let sw = format!("{what}: scale");
                    check_keys(s, &["k_jitter", "k_mask", "k_ring", "lo", "hi"], &sw)?;
                    ScaleMarks {
                        k_jitter: num(s, "k_jitter", &sw)?,
                        k_mask: num(s, "k_mask", &sw)?,
                        k_ring: num(s, "k_ring", &sw)?,
                        lo: num(s, "lo", &sw)?,
                        hi: num(s, "hi", &sw)?,
                    }
                }
            };
            kinds.push(CoverKind {
                id,
                name: name.to_string(),
                class,
                sub_tier,
                spacing_m: num(k, "spacing_m", &what)?,
                footprint_m: num(k, "footprint_m", &what)?,
                slope_max_k: num(k, "slope_max_k", &what)?,
                compat,
                responses,
                dist: KindDist { g, mask, affinity, scale },
            });
        }
        kinds.sort_by_key(|k| k.id);
        let mut rules: BTreeMap<usize, BTreeMap<u16, f64>> = BTreeMap::new();
        if let Some(st) = t.get("surface_type") {
            let st = st.as_table().ok_or_else(|| at("`surface_type` is not a table".into()))?;
            for (ty, rv) in st {
                let index = SURFACE_TYPES
                    .iter()
                    .position(|s| s.name == ty)
                    .ok_or_else(|| at(format!("surface type `{ty}` is not in WDEF-012's table")))?;
                let rt = rv.as_table().ok_or_else(|| at(format!("surface type `{ty}`: not a table")))?;
                check_keys(rt, &["scale"], &format!("surface type `{ty}`"))?;
                let mut rule = BTreeMap::new();
                if let Some(sc) = rt.get("scale") {
                    let sc = sc.as_table().ok_or_else(|| at(format!("surface type `{ty}`: `scale` is not a table")))?;
                    for (kn, x) in sc {
                        let id = kinds
                            .iter()
                            .find(|k| &k.name == kn)
                            .map(|k| k.id)
                            .ok_or_else(|| at(format!("surface type `{ty}`: a scale of `{kn}`, not a kind of the table")))?;
                        let x = number(x).ok_or_else(|| at(format!("surface type `{ty}`: the scale of `{kn}` is not a number")))?;
                        if !(x.is_finite() && (0.0..=MAX_REGION_KIND_SCALE).contains(&x)) {
                            return Err(at(format!(
                                "surface type `{ty}`: the scale {x} of `{kn}` is outside [0, {MAX_REGION_KIND_SCALE}]"
                            )));
                        }
                        rule.insert(id, x);
                    }
                }
                rules.insert(index, rule);
            }
        }
        let table = CoverKindTable { kinds, rules, groups };
        if let Some(why) = table.refusal(Some(materials)) {
            return Err(at(why));
        }
        Ok(table)
    }
}
