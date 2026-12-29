//! Repro bundles (CON-19): everything needed to replay a visual result in any run mode.

use crate::plan::{DebugView, FramePlan, PlanRequest};
use planet_core::{PlanetFixed, TileId, Vec3};

pub const BUNDLE_FORMAT_VERSION: u32 = 3;

/// Whether `s` is a valid compact alphanumeric build hash (`1..16` ASCII alphanumeric chars, `< 16`).
pub fn is_valid_short_build_hash(s: &str) -> bool {
    (1..16).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReproBundle {
    pub generator_version: u32,
    pub implementation_id: String,
    pub seed: u64,
    pub res: u32,
    /// Hash of the WorldDefinition read set; the world's `WorldDefinition::hash` (WDEF-003), or the single planet of the seed and radius for a seed-only bundle.
    pub definition_hash: u64,
    /// The surface material hash of the world's body (WDEF-022, CON-19), beside the definition hash; `None` for a bundle of format 1.
    pub material_hash: Option<u64>,
    /// The cover kind table hash of the world's body (WDEF-024, ADR 0145 point 7, CON-19); `None` for a bundle of format 2 or older.
    pub cover_hash: Option<u64>,
    /// Short alphanumeric build hash (`< 16` ASCII alphanumeric chars) identifying the compiled build; `None` for a bundle of format 2 or older.
    pub build_hash: Option<String>,
    /// Adapter the bundle was recorded on (informational: debug views compare per adapter).
    pub adapter: String,
    pub request: PlanRequest,
    pub plan: FramePlan,
}

fn hex(v: f64) -> String {
    format!("{:016x}", v.to_bits())
}

impl ReproBundle {
    pub fn to_text(&self) -> String {
        let r = &self.request;
        let mut s = format!("planet-repro {BUNDLE_FORMAT_VERSION}\n");
        s += &format!(
            "generator_version {}\nimplementation_id {}\nseed {}\nres {}\n",
            self.generator_version, self.implementation_id, self.seed, self.res
        );
        s += &format!("definition_hash {:016x}\nadapter {}\n", self.definition_hash, self.adapter);
        if let Some(m) = self.material_hash {
            s += &format!("material_hash {m:016x}\n");
        }
        if let Some(c) = self.cover_hash {
            s += &format!("cover_hash {c:016x}\n");
        }
        if let Some(bh) = &self.build_hash {
            s += &format!("build_hash {bh}\n");
        }
        s += &format!(
            "face_mapping {}\nradius {}\nview {}\nsize {} {}\n",
            r.face_mapping,
            hex(r.radius_m),
            r.view.name(),
            r.size.0,
            r.size.1
        );
        s += &format!("camera {} {} {}\n", hex(r.camera.0.x), hex(r.camera.0.y), hex(r.camera.0.z));
        for t in &r.tiles {
            s += &format!("tile {:016x}\n", t.raw());
        }
        s += &format!("plan_hash {:016x}\n---\n", self.plan.plan_hash());
        s += &self.plan.to_text();
        s
    }

    pub fn from_text(text: &str) -> Result<ReproBundle, String> {
        let (head, plan_text) = text.split_once("\n---\n").ok_or("bundle has no '---' separator before the plan")?;
        let mut lines = head.lines();
        let first = lines.next().ok_or("empty bundle")?;
        let version = match first {
            "planet-repro 1" => 1,
            "planet-repro 2" => 2,
            "planet-repro 3" => 3,
            _ => return Err(format!("unsupported bundle header '{first}' (this build reads planet-repro 1 to {BUNDLE_FORMAT_VERSION})")),
        };
        let mut b = ReproBundle {
            generator_version: 0,
            implementation_id: String::new(),
            seed: 0,
            res: 0,
            definition_hash: 0,
            material_hash: None,
            cover_hash: None,
            build_hash: None,
            adapter: String::new(),
            request: PlanRequest {
                tiles: vec![],
                camera: PlanetFixed(Vec3::ZERO),
                size: (0, 0),
                view: DebugView::Face,
                radius_m: 0.0,
                face_mapping: String::new(),
            },
            plan: FramePlan::from_text(plan_text)?,
        };
        let mut recorded_hash = None;
        let f64s = |s: &str| u64::from_str_radix(s, 16).map(f64::from_bits).map_err(|e| format!("bad f64 bits '{s}': {e}"));
        for line in lines {
            let t: Vec<&str> = line.split_whitespace().collect();
            let bad = |e: std::num::ParseIntError| format!("bad value in '{line}': {e}");
            match t.as_slice() {
                ["generator_version", v] => b.generator_version = v.parse().map_err(bad)?,
                ["implementation_id", v] => b.implementation_id = v.to_string(),
                ["seed", v] => b.seed = v.parse().map_err(bad)?,
                ["res", v] => b.res = v.parse().map_err(bad)?,
                ["definition_hash", v] => b.definition_hash = u64::from_str_radix(v, 16).map_err(bad)?,
                ["material_hash", v] if version >= 2 => b.material_hash = Some(u64::from_str_radix(v, 16).map_err(bad)?),
                ["cover_hash", v] if version >= 3 => b.cover_hash = Some(u64::from_str_radix(v, 16).map_err(bad)?),
                ["build_hash", v] if version >= 3 => {
                    if !is_valid_short_build_hash(v) {
                        return Err(format!("bad build_hash '{v}': expected 1..16 ASCII alphanumeric characters"));
                    }
                    b.build_hash = Some(v.to_string());
                }
                ["adapter", v] => b.adapter = v.to_string(),
                ["face_mapping", v] => b.request.face_mapping = v.to_string(),
                ["radius", v] => b.request.radius_m = f64s(v)?,
                ["view", v] => b.request.view = DebugView::parse(v).ok_or(format!("unknown view '{v}'"))?,
                ["size", w, h] => b.request.size = (w.parse().map_err(bad)?, h.parse().map_err(bad)?),
                ["camera", x, y, z] => b.request.camera = PlanetFixed(Vec3::new(f64s(x)?, f64s(y)?, f64s(z)?)),
                ["tile", id] => {
                    let raw = u64::from_str_radix(id, 16).map_err(bad)?;
                    b.request.tiles.push(TileId::from_raw(raw).ok_or(format!("invalid tile id {raw:#x}"))?);
                }
                ["plan_hash", v] => recorded_hash = Some(u64::from_str_radix(v, 16).map_err(bad)?),
                _ => return Err(format!("cannot parse bundle line '{line}'")),
            }
        }
        let recorded = recorded_hash.ok_or("bundle has no plan_hash")?;
        if recorded != b.plan.plan_hash() {
            return Err(format!(
                "bundle is corrupt: recorded plan hash {recorded:016x}, embedded plan hashes to {:016x}",
                b.plan.plan_hash()
            ));
        }
        Ok(b)
    }
}
