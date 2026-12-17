//! The look file (ADR 0042 point 6, ADR 0048 point 2; LOOK-001 to LOOK-004): presentation parameters per body, in a TOML file beside
//! the world definition and **outside** it. Nothing here touches `WorldDefinition`, its hash, a read set or a cache key: a look
//! change re-keys nothing and invalidates no authored content (CON-05, CON-09). The file has its own `schema_version` and tested
//! migrations (CON-10), like the definition's but independent of it.
//!
//! GPU-free (CON-03): schema, parse, validate, migrate, canonical write and the Earth defaults. The renderer never sees the file;
//! it sees the numbers the plan carries ([`LitPlan`](super::LitPlan)).
//!
//! Layout, schema version 4 (every table and key is optional; a missing one is the Earth default, so a body without an entry is
//! the Earth default as a whole):
//!
//! ```toml
//! schema_version = 4
//! kind = "look"
//!
//! [body.0.units]
//! solar_illuminance_lux = 126600.0
//!
//! [body.0.exposure]
//! min_ev100 = -2.0
//! max_ev100 = 16.0
//! speed_up = 3.0
//! speed_down = 1.0
//!
//! [body.0.histogram]
//! ev_min = -10.0
//! ev_max = 20.0
//! band_low = 0.4
//! band_high = 0.9
//!
//! [body.0.tone_map]
//! curve = "aces"
//!
//! [body.0.sun]                 # schema version 2 (ADR 0039)
//! direction = [0.5014059, 0.6016871, 0.6217433]   # unit vector towards the sun in the planet-fixed axes
//!
//! [body.0.albedo]              # schema version 2 (ADR 0039 point 3): linear RGB albedos, then the thresholds of the mixes
//! rock = [0.3, 0.27, 0.24]     # snow, grass, forest, desert, tundra, beach, seabed likewise
//! dry_mm = 250.0               # wet_mm, forest_mm_lo/hi, tundra_c_lo/hi, rock_cos_full/none, snow_c_full/none,
//! shore_blend_m = 1.0          # snow_cos_none/full, beach_height_m, beach_fade_m, shore_blend_m
//!
//! [body.0.atmosphere]          # schema version 3 (ADR 0040): Hillaire 2020 coefficients per metre, Earth defaults
//! rayleigh_scattering = [5.802e-6, 13.558e-6, 33.1e-6]   # mie_scattering, mie_absorption, ozone_absorption likewise
//! rayleigh_scale_height_m = 8000.0   # mie_scale_height_m, mie_g, ozone_center_m, ozone_half_width_m, top_height_m,
//! ground_albedo = [0.3, 0.3, 0.3]    # sun_angular_radius_rad
//!
//! [body.0.water]               # schema version 4 (ADR 0041 points 4 to 6): how the water surface is shown
//! absorption_per_m = 0.5       # fresnel_f0, glint_roughness, shore_fade_m, foam_width_m, foam_strength, choppy,
//! wave_scale = 1.0             # gravity_m_s2, wave_scale
//!
//! [body.0.ground]              # schema version 5 (LOOK-011): the strength of the ground detail and the curves of the ground materials
//! detail = 0.6                 # 0 to 1
//! [body.0.ground.rock]         # sand, grass, soil likewise: per input a (lo, hi) pair, slope_cos = [0.86, 0.62]; lo == hi leaves the input out
//! ```
//!
//! Bodies are addressed by id as in the world definition (`body.<n>`). Unknown tables and keys are errors that name them (a typo
//! must not silently fall back to a default). Extension points for the coming M5 items are new optional tables under `body.<n>`
//! (`albedo` and `sun` for ADR 0039 since schema version 2, `atmosphere` for ADR 0040 since schema version 3, `water` for ADR 0041 since schema version 4, `ground` for LOOK-011 since schema version 5, `surface_material` for LOOK-015 since 11, its `set`, `f0` and `metallic` for LOOK-016 since 12). **Every
//! change that adds a table or a key raises `schema_version` and adds an identity migration step** (the planner's rule after the
//! review of the look file change): an older build then says "newer schema version N" instead of "unknown key", the clearer failure
//! under CON-10. Moving or renaming a key needs a real migration step as well. Version 1 files load unchanged through the identity
//! step. What a generator reads (kind ids, liquid kinds, thresholds that shape the world) stays in the world definition, never here.

use super::atmosphere::AtmosphereParams;
use super::materials::{DetailCoefficients, MaterialParams, INPUT_NAMES, MATERIAL_NAMES, NATURAL_STRENGTH, OCTAVE_NAMES};
use super::shading::AlbedoParams;
use super::water::WaterLook;
use super::{ExposureParams, HistogramParams, SceneUnits, ToneMapMode, DEFAULT_SUN};
use planet_world_def::BodyId;
use std::collections::BTreeMap;
use std::fmt;

/// Schema version this build writes and reads without migration.
pub const SCHEMA_VERSION: u32 = 12;

const VERSION_KEY: &str = "schema_version";
const KIND_KEY: &str = "kind";
const KIND_VALUE: &str = "look";

/// The file name beside a world definition `world.toml`: `world.look.toml` (the stem, `.look.toml`).
pub fn sibling_file_name(definition_file_stem: &str) -> String {
    format!("{definition_file_stem}.look.toml")
}

/// Valid ranges (the declared bound of each attribute is stated in `openspec/specs/look`; these are the limits a value must stay in).
pub const SOLAR_ILLUMINANCE_RANGE_LUX: (f64, f64) = (1.0, 1.0e7);
pub const EXPOSURE_EV100_LIMITS: (f64, f64) = (-20.0, 40.0);
pub const ADAPTATION_SPEED_MAX: f64 = 100.0;
pub const HISTOGRAM_EV_LIMITS: (f64, f64) = (-50.0, 50.0);
pub const HISTOGRAM_MIN_WIDTH_STOPS: f64 = 1.0;
pub const HISTOGRAM_MIN_BAND_WIDTH: f64 = 0.01;
/// The darkest value the scene target may be asked to hold for one unit of radiance at the highest exposure: the smallest normal f16.
pub const MIN_WRITTEN_UNIT_VALUE: f64 = 6.103_515_625e-5;

/// The tone curve (the look's choice; the false-colour band view is a debug mode of the plan, not a look choice).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToneCurve {
    /// The ACES filmic fit (Narkowicz 2015) and the sRGB encode (ADR 0038 point 3).
    Aces,
}

impl ToneCurve {
    pub fn name(self) -> &'static str {
        match self {
            ToneCurve::Aces => "aces",
        }
    }

    pub fn from_name(s: &str) -> Option<ToneCurve> {
        match s {
            "aces" => Some(ToneCurve::Aces),
            _ => None,
        }
    }

    /// The tone-map mode of a plan that shows this curve.
    pub fn mode(self) -> ToneMapMode {
        match self {
            ToneCurve::Aces => ToneMapMode::Aces,
        }
    }
}

/// The presentation parameters of one body, all `f64` as read (rounded once to `f32` where a shader takes them). The default is
/// the physically based Earth look, identical to the values that were code constants before the look file existed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookParams {
    pub units: SceneUnits,
    /// Exposure range and speeds as read (the `f32` form is [`exposure_params`](LookParams::exposure_params)).
    pub exposure: ExposureLook,
    pub histogram: HistogramParams,
    pub tone_curve: ToneCurve,
    /// The albedo table of the base shading (schema version 2, ADR 0039 point 3).
    pub albedo: AlbedoParams,
    /// The sun (schema version 2, ADR 0039 point 1).
    pub sun: SunLook,
    /// The atmosphere's coefficients (schema version 3, ADR 0040 point 1); the body radius is world data, not here.
    pub atmosphere: AtmosphereParams,
    /// How the water surface is shown (schema version 4, ADR 0041 points 4 to 6): waves, absorption, glint, foam. What a liquid is
    /// (colour, emission, viscosity, wave height and length) is world data.
    pub water: WaterLook,
    /// The ground detail and the material curves the window can show beside its defaults (schema version 5, LOOK-011).
    pub ground: GroundLook,
    /// The surface materials' appearance and the shader function's switch (schema version 11, LOOK-015).
    pub surface_material: SurfaceMaterialLook,
}

/// The largest patch shift of the slope cosine (REND-055).
pub const PATCH_MAX: f64 = 0.5;

/// The ground look of a body: the strength of the procedural ground detail (LOOK-009) and the response curves of the ground materials
/// (LOOK-008). The default is the window's natural detail and the Earth curves, so a file without the table shows what the window shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundLook {
    pub detail: f64,
    pub materials: MaterialParams,
    /// The patch break-up of the material boundaries (REND-055): how far, as a share of the slope cosine, two patch octaves of 32 m and 8 m shift the slope input of the material weights;
    /// 0 is off (the default: the picture is what it was, and the key does not change).
    pub patch: f64,
    /// The coefficients of the detail octaves per material (LOOK-013, REND-056, REND-057).
    pub coef: DetailCoefficients,
}

impl Default for GroundLook {
    fn default() -> Self {
        Self { detail: NATURAL_STRENGTH, materials: MaterialParams::EARTH, patch: 0.0, coef: DetailCoefficients::EARTH }
    }
}

impl GroundLook {
    /// The detail strength is 0 or from 1e-6 to 1 (LOOK-009), the curves are those of LOOK-008; a violation names the key under `ground`.
    pub fn validate(&self) -> Result<(), ParamError> {
        if !(self.detail == 0.0 || (1e-6..=1.0).contains(&self.detail)) {
            return Err(bad("ground.detail", self.detail, "the strength must be 0 or from 1e-6 to 1"));
        }
        if !(self.patch == 0.0 || (1e-6..=PATCH_MAX).contains(&self.patch)) {
            return Err(bad("ground.patch", self.patch, "the patch shift must be 0 (off) or from 1e-6 to 0.5 of the slope cosine"));
        }
        self.coef.validate().map_err(|(key, value, why)| ParamError { key: leak_key(&key), value, why })?;
        self.materials.validate().map_err(|(key, value, why)| ParamError {
            key: leak_key(&key.replacen("materials.", "ground.", 1)),
            value,
            why,
        })
    }
}

/// At most this many materials' appearances in a look's surface material table (WDEF-021's cap of materials).
pub const SURFACE_APPEARANCES: usize = planet_world_def::surface_material::MAX_MATERIALS;
/// The roughness range of an appearance (LOOK-015).
pub const APPEARANCE_ROUGHNESS: (f64, f64) = (0.02, 1.0);

/// The longest name of a texture set (LOOK-016).
pub const SET_NAME_MAX: usize = 32;

/// The name of a set of the ground's texture pack (LOOK-016, REND-090): 1 to [`SET_NAME_MAX`] ASCII letters, digits, `_` or `-`. A name, never a position
/// or a layer index: the pack's layer order is the renderer's.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SetName {
    len: u8,
    bytes: [u8; SET_NAME_MAX],
}

impl SetName {
    /// The name, or none when it is empty, too long or holds another character.
    pub fn new(name: &str) -> Option<SetName> {
        let b = name.as_bytes();
        if b.is_empty() || b.len() > SET_NAME_MAX || !b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'-') {
            return None;
        }
        let mut bytes = [0u8; SET_NAME_MAX];
        bytes[..b.len()].copy_from_slice(b);
        Some(SetName { len: b.len() as u8, bytes })
    }

    pub fn as_str(&self) -> &str {
        // only ASCII is stored (`new`)
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or("")
    }
}

impl fmt::Debug for SetName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}

/// A material's texture set and its specular terms (LOOK-016): the set of the pack (none: the albedo and roughness alone), f0 and metallic, each from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialPbr {
    pub set: Option<SetName>,
    pub f0: f64,
    pub metallic: f64,
}

impl Default for MaterialPbr {
    /// No set, f0 0.04 (a dielectric), metallic 0.
    fn default() -> Self {
        Self { set: None, f0: 0.04, metallic: 0.0 }
    }
}

/// The appearance of the surface materials (LOOK-015): whether the lit plan turns the shader's material function on (REND-080), the fallback appearance, and
/// per material id an appearance `(albedo r, g, b, roughness)`, in id order (the first `count` of `entries`). Look data keyed by the stable id, never by position.
/// LOOK-016 adds each one's texture set, f0 and metallic: `fallback_pbr` and `pbr` (in the order of `entries`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceMaterialLook {
    pub on: bool,
    pub fallback: [f64; 4],
    pub count: usize,
    pub entries: [(u16, [f64; 4]); SURFACE_APPEARANCES],
    pub fallback_pbr: MaterialPbr,
    pub pbr: [MaterialPbr; SURFACE_APPEARANCES],
}

impl Default for SurfaceMaterialLook {
    /// Off, the fallback of albedo 0.18 and roughness 0.8, and the Earth preset's materials (WDEF-021) from today's ground look: the ground detail's tone
    /// for rock, grass, soil, scree and wet ground, LOOK-001's beach, seabed and snow albedo for shore, seabed and snow; sand half way between S5's
    /// first value (0.53, 0.44, 0.31) and LOOK-001's desert (0.42, 0.33, 0.22): 0.48, 0.39, 0.27 (the owner, 2026-12-12) and forest (WDEF-021's id 10) LOOK-001's forest albedo with grass's roughness (S-GroundTex-5 S5,
    /// owner 2026-12-11); the roughness LOOK-010's where the look has one, else 0.8.
    fn default() -> Self {
        let a = AlbedoParams::EARTH;
        let r = super::materials::GlossParams::EARTH.roughness;
        let e = |rgb: [f64; 3], rough: f64| [rgb[0], rgb[1], rgb[2], rough];
        let earth: [(u16, [f64; 4]); 10] = [
            (1, e([0.285, 0.275, 0.265], r[0])),
            (2, e([0.33, 0.31, 0.29], r[4])),
            (3, e([0.12, 0.08, 0.05], r[3])),
            (4, e([0.110, 0.195, 0.063], r[2])),
            (5, e([0.48, 0.39, 0.27], r[1])),
            (6, e(a.beach, 0.8)),
            (7, e(a.seabed, 0.8)),
            (8, e([0.07, 0.06, 0.05], r[5])),
            (9, e(a.snow, 0.8)),
            (10, e(a.forest, r[2])),
        ];
        let mut entries = [(0u16, [0.0; 4]); SURFACE_APPEARANCES];
        entries[..earth.len()].copy_from_slice(&earth);
        // LOOK-016: the library's sets (SPIKE-160's mapping) for rock, scree, soil, grass, sand, wet ground and snow; shore and seabed none; forest the
        // nearest set, Grass004 (the pack has no forest set: near the camera forest draws Grass004's luminance and normals in forest's colour)
        let sets = ["Rock030", "Gravel026", "Ground037", "Grass004", "Ground037", "", "", "Ground037", "Snow006", "Grass004"];
        let mut pbr = [MaterialPbr::default(); SURFACE_APPEARANCES];
        for (m, name) in pbr.iter_mut().zip(sets) {
            m.set = SetName::new(name);
        }
        // On by default (owner's D2, S-GroundTex-5; REND-080): a file that sets `on` keeps its value.
        Self { on: true, fallback: [0.18, 0.18, 0.18, 0.8], count: earth.len(), entries, fallback_pbr: MaterialPbr::default(), pbr }
    }
}

impl SurfaceMaterialLook {
    /// The listed appearances, in id order.
    pub fn listed(&self) -> &[(u16, [f64; 4])] {
        &self.entries[..self.count]
    }

    /// The appearance of each material of a body's table, in the table's material order: its entry, or the fallback (LOOK-015), rounded once to f32.
    pub fn appearance_for(&self, table: &planet_world_def::surface_material::SurfaceMaterialTable) -> Vec<[f32; 4]> {
        table
            .materials
            .iter()
            .map(|(id, _)| self.listed().iter().find(|(m, _)| m == id).map_or(self.fallback, |(_, a)| *a).map(|v| v as f32))
            .collect()
    }

    /// The texture set, f0 and metallic of each material of a body's table, in the table's material order: its entry's, or the fallback's (LOOK-016).
    pub fn pbr_for(&self, table: &planet_world_def::surface_material::SurfaceMaterialTable) -> Vec<MaterialPbr> {
        table
            .materials
            .iter()
            .map(|(id, _)| self.listed().iter().position(|(m, _)| m == id).map_or(self.fallback_pbr, |i| self.pbr[i]))
            .collect()
    }

    /// An albedo is three numbers from 0 to 1 and a roughness from 0.02 to 1; f0 and metallic from 0 to 1 (LOOK-016); an id from 1 to 65,535, listed once;
    /// a violation names the key under `surface_material`.
    pub fn validate(&self) -> Result<(), ParamError> {
        let unit = |f0_key: &'static str, metal_key: &'static str, m: &MaterialPbr| -> Result<(), ParamError> {
            check_range(f0_key, m.f0, 0.0, 1.0, "f0")?;
            check_range(metal_key, m.metallic, 0.0, 1.0, "metallic")
        };
        unit("surface_material.fallback.f0", "surface_material.fallback.metallic", &self.fallback_pbr)?;
        for m in &self.pbr[..self.count.min(SURFACE_APPEARANCES)] {
            unit("surface_material.material.f0", "surface_material.material.metallic", m)?;
        }
        let check = |key: &'static str, a: [f64; 4]| -> Result<(), ParamError> {
            for v in &a[..3] {
                if !(0.0..=1.0).contains(v) {
                    return Err(bad(key, *v, "an albedo is from 0 to 1"));
                }
            }
            if !(APPEARANCE_ROUGHNESS.0..=APPEARANCE_ROUGHNESS.1).contains(&a[3]) {
                return Err(bad(key, a[3], "a roughness is from 0.02 to 1"));
            }
            Ok(())
        };
        check("surface_material.fallback", self.fallback)?;
        if self.count > SURFACE_APPEARANCES {
            return Err(bad("surface_material.material", self.count as f64, "at most 64 materials"));
        }
        for (k, (id, a)) in self.listed().iter().enumerate() {
            if *id == 0 {
                return Err(bad("surface_material.material.id", 0.0, "an id is from 1 to 65,535"));
            }
            if self.listed()[..k].iter().any(|(m, _)| m == id) {
                return Err(bad("surface_material.material.id", f64::from(*id), "an id is listed once"));
            }
            check("surface_material.material", *a)?;
        }
        Ok(())
    }
}

/// The sun of a body as the file holds it: the unit direction in the planet-fixed axes (`f64`, so the text round-trips; the plan
/// rounds it once to `f32`). The Earth default is the sun of the first lit views, exactly (`DEFAULT_SUN` widened).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunLook {
    pub direction: [f64; 3],
}

impl Default for SunLook {
    fn default() -> Self {
        Self { direction: DEFAULT_SUN.map(f64::from) }
    }
}

/// How far the length of a sun direction may differ from 1 (a unit vector written with seven digits is within this).
pub const SUN_LENGTH_TOLERANCE: f64 = 1.0e-6;

/// The exposure range and speeds as the file holds them (`f64`, so the text round-trips bit for bit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExposureLook {
    pub min_ev100: f64,
    pub max_ev100: f64,
    pub speed_up: f64,
    pub speed_down: f64,
}

impl Default for ExposureLook {
    fn default() -> Self {
        let e = ExposureParams::default();
        Self {
            min_ev100: f64::from(e.min_ev100),
            max_ev100: f64::from(e.max_ev100),
            speed_up: f64::from(e.speed_up),
            speed_down: f64::from(e.speed_down),
        }
    }
}

impl Default for LookParams {
    fn default() -> Self {
        Self {
            units: SceneUnits::EARTH,
            exposure: ExposureLook::default(),
            histogram: HistogramParams::EARTH,
            tone_curve: ToneCurve::Aces,
            albedo: AlbedoParams::EARTH,
            sun: SunLook::default(),
            atmosphere: AtmosphereParams::EARTH,
            water: WaterLook::EARTH,
            ground: GroundLook::default(),
            surface_material: SurfaceMaterialLook::default(),
        }
    }
}

impl LookParams {
    /// The exposure range and speeds as the shader and the CPU reference take them (`f32`).
    pub fn exposure_params(&self) -> ExposureParams {
        let e = self.exposure;
        ExposureParams {
            min_ev100: e.min_ev100 as f32,
            max_ev100: e.max_ev100 as f32,
            speed_up: e.speed_up as f32,
            speed_down: e.speed_down as f32,
        }
    }

    /// Check every value against its valid range; the first violation names the key (relative to the body, e.g.
    /// `exposure.min_ev100`) and the value.
    pub fn validate(&self) -> Result<(), ParamError> {
        validate_units(&self.units)?;
        validate_exposure(&self.exposure)?;
        validate_histogram(&self.histogram)?;
        validate_sun(&self.sun)?;
        self.albedo.validate().map_err(|(key, value, why)| ParamError { key: leak_key(&key), value, why })?;
        self.atmosphere.validate().map_err(|(key, value, why)| ParamError { key, value, why })?;
        self.water.validate().map_err(|(key, value, why)| ParamError { key: leak_key(&key), value, why })?;
        self.ground.validate()?;
        self.surface_material.validate()?;
        // One unit of radiance written at the highest exposure must stay a normal f16, or the scene target loses it and the
        // adaptation can no longer see light (the histogram counts only pixels above zero).
        let written = self.units.solar_illuminance_lux / (1.2 * libm::exp2(self.exposure.max_ev100));
        if written < MIN_WRITTEN_UNIT_VALUE {
            return Err(bad(
                "exposure.max_ev100",
                self.exposure.max_ev100,
                format!("with units.solar_illuminance_lux = {:?} one unit of radiance would be written as {written:e}, below the smallest normal f16", self.units.solar_illuminance_lux),
            ));
        }
        Ok(())
    }
}

/// A value outside its valid range: the key (relative to the body), the value as written and why it is refused.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamError {
    pub key: &'static str,
    pub value: String,
    pub why: String,
}

impl fmt::Display for ParamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` = {}: {}", self.key, self.value, self.why)
    }
}

impl std::error::Error for ParamError {}

fn bad(key: &'static str, value: impl fmt::Debug, why: impl Into<String>) -> ParamError {
    ParamError { key, value: format!("{value:?}"), why: why.into() }
}

fn check_range(key: &'static str, v: f64, lo: f64, hi: f64, what: &str) -> Result<(), ParamError> {
    if !v.is_finite() {
        return Err(bad(key, v, format!("{what} must be a finite number")));
    }
    if v < lo || v > hi {
        return Err(bad(key, v, format!("{what} must be between {lo:?} and {hi:?}")));
    }
    Ok(())
}

pub fn validate_units(u: &SceneUnits) -> Result<(), ParamError> {
    let (lo, hi) = SOLAR_ILLUMINANCE_RANGE_LUX;
    check_range("units.solar_illuminance_lux", u.solar_illuminance_lux, lo, hi, "the sun's illuminance in lux")
}

pub fn validate_exposure(e: &ExposureLook) -> Result<(), ParamError> {
    let (lo, hi) = EXPOSURE_EV100_LIMITS;
    check_range("exposure.min_ev100", e.min_ev100, lo, hi, "the lowest EV100")?;
    check_range("exposure.max_ev100", e.max_ev100, lo, hi, "the highest EV100")?;
    if e.min_ev100 > e.max_ev100 {
        return Err(bad("exposure.min_ev100", e.min_ev100, format!("must not exceed max_ev100 ({:?})", e.max_ev100)));
    }
    check_range("exposure.speed_up", e.speed_up, 0.0, ADAPTATION_SPEED_MAX, "the brightening speed in stops per second")?;
    check_range("exposure.speed_down", e.speed_down, 0.0, ADAPTATION_SPEED_MAX, "the darkening speed in stops per second")
}

/// Parameter keys are `'static` in [`ParamError`]; the albedo's come from a fixed list, so each is interned once.
fn leak_key(key: &str) -> &'static str {
    use std::sync::Mutex;
    static KEYS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut keys = KEYS.lock().expect("key table");
    if let Some(k) = keys.iter().find(|k| **k == key) {
        return k;
    }
    let k: &'static str = Box::leak(key.to_string().into_boxed_str());
    keys.push(k);
    k
}

pub fn validate_sun(s: &SunLook) -> Result<(), ParamError> {
    let d = s.direction;
    if d.iter().any(|v| !v.is_finite()) {
        return Err(bad("sun.direction", d, "every component must be a finite number"));
    }
    let len = libm::sqrt(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]);
    if (len - 1.0).abs() > SUN_LENGTH_TOLERANCE {
        return Err(bad(
            "sun.direction",
            d,
            format!("must be a unit vector (length 1 within {SUN_LENGTH_TOLERANCE:e}), its length is {len:?}"),
        ));
    }
    Ok(())
}

pub fn validate_histogram(h: &HistogramParams) -> Result<(), ParamError> {
    let (lo, hi) = HISTOGRAM_EV_LIMITS;
    check_range("histogram.ev_min", h.ev_min, lo, hi, "the lowest EV of the histogram axis")?;
    check_range("histogram.ev_max", h.ev_max, lo, hi, "the highest EV of the histogram axis")?;
    if h.ev_max - h.ev_min < HISTOGRAM_MIN_WIDTH_STOPS {
        return Err(bad(
            "histogram.ev_max",
            h.ev_max,
            format!("the axis must span at least {HISTOGRAM_MIN_WIDTH_STOPS:?} stop above ev_min ({:?})", h.ev_min),
        ));
    }
    check_range("histogram.band_low", h.band_low, 0.0, 1.0, "the lower fraction of the band")?;
    check_range("histogram.band_high", h.band_high, 0.0, 1.0, "the upper fraction of the band")?;
    if h.band_high - h.band_low < HISTOGRAM_MIN_BAND_WIDTH {
        return Err(bad(
            "histogram.band_low",
            h.band_low,
            format!(
                "must be at least {HISTOGRAM_MIN_BAND_WIDTH:?} below band_high ({:?}), so the band survives rounding to f32",
                h.band_high
            ),
        ));
    }
    Ok(())
}

/// Why a look file could not be loaded. Every variant names what to fix.
#[derive(Clone, Debug, PartialEq)]
pub enum LookError {
    Syntax(String),
    MissingSchemaVersion,
    BadSchemaVersion(String),
    NewerSchema { found: u32, known: u32 },
    NoMigration { from: u32 },
    Migration { from: u32, message: String },
    NotALookFile { found: String },
    UnknownKey { key: String },
    BadBody { key: String },
    WrongType { key: String, expected: &'static str, found: &'static str },
    BadValue { key: String, value: String, why: String },
}

impl fmt::Display for LookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LookError::Syntax(m) => write!(f, "not valid TOML: {m}"),
            LookError::MissingSchemaVersion => {
                write!(f, "missing top-level `{VERSION_KEY}`: add `{VERSION_KEY} = {SCHEMA_VERSION}`")
            }
            LookError::BadSchemaVersion(v) => write!(f, "`{VERSION_KEY}` must be a non-negative integer, found {v}"),
            LookError::NewerSchema { found, known } => write!(
                f,
                "look file schema version {found} is newer than this build understands ({known}): update the program, or load the file with the build that wrote it"
            ),
            LookError::NoMigration { from } => write!(
                f,
                "no migration from look schema version {from} to {}: load it with a build that still reads version {from}, or add the missing migration step",
                from + 1
            ),
            LookError::Migration { from, message } => write!(f, "migrating the look file from schema version {from} failed: {message}"),
            LookError::NotALookFile { found } => {
                write!(f, "not a look file: add `{KIND_KEY} = \"{KIND_VALUE}\"` (found {found}); a world definition is a different file")
            }
            LookError::UnknownKey { key } => write!(f, "`{key}`: unknown key or table in a look file of schema version {SCHEMA_VERSION}"),
            LookError::BadBody { key } => write!(f, "`{key}`: a body is addressed by its id, a non-negative integer without leading zeros (`body.0`)"),
            LookError::WrongType { key, expected, found } => write!(f, "`{key}` must be {expected}, found {found}"),
            LookError::BadValue { key, value, why } => write!(f, "`{key}` = {value}: {why}"),
        }
    }
}

impl std::error::Error for LookError {}

/// One step of the migration chain: rewrites a table of schema version `from` into the layout of `from + 1`. The engine sets
/// `schema_version` itself.
pub struct Migration {
    pub from: u32,
    pub apply: fn(&mut toml::Table) -> Result<(), String>,
}

/// Version 1 to 2 adds the optional `sun` and `albedo` tables (ADR 0039); no existing key moves, so the step changes nothing. It
/// exists so that a build that knows only version 1 says "newer schema" about a file that uses them (CON-10).
fn v1_to_v2(_: &mut toml::Table) -> Result<(), String> {
    Ok(())
}

/// Version 2 to 3 adds the optional `atmosphere` table (ADR 0040); again no existing key moves.
fn v2_to_v3(_: &mut toml::Table) -> Result<(), String> {
    Ok(())
}

/// Version 3 to 4 adds the optional `water` table (ADR 0041 points 4 to 6); again no existing key moves.
fn v3_to_v4(_: &mut toml::Table) -> Result<(), String> {
    Ok(())
}

/// Version 4 to 5 adds the optional `ground` table (LOOK-011); again no existing key moves.
fn v4_to_v5(_: &mut toml::Table) -> Result<(), String> {
    Ok(())
}

/// Version 5 to 6 adds the optional `patch` key of the `ground` table (LOOK-012); again no existing key moves.
fn v5_to_v6(_: &mut toml::Table) -> Result<(), String> {
    Ok(())
}

/// Version 6 to 7 adds the optional `octave` tables and `crack` of the `ground` table (LOOK-013); again no existing key moves.
fn v6_to_v7(_: &mut toml::Table) -> Result<(), String> {
    Ok(())
}

/// Version 7 to 8 adds the optional `scree` and `wet` materials and their `scree` and `wet` octave entries of the `ground` table (REND-056); again no existing key moves.
fn v7_to_v8(_: &mut toml::Table) -> Result<(), String> {
    Ok(())
}

/// Version 8 to 9 adds the optional `m64` and `m8` octave tables of the `ground` table (REND-057); again no existing key moves.
fn v8_to_v9(_: &mut toml::Table) -> Result<(), String> {
    Ok(())
}

/// Version 9 to 10 adds the optional `fill_depth` and `erosion_depth` curves of every material of the `ground` table (the channel inputs, GEN-126); again no existing key moves.
fn v9_to_v10(_: &mut toml::Table) -> Result<(), String> {
    Ok(())
}

/// Version 10 to 11 adds the optional `surface_material` table (LOOK-015): no existing key moves, and a file without it keeps the function off.
fn v10_to_v11(_: &mut toml::Table) -> Result<(), String> {
    Ok(())
}

/// Version 11 to 12 adds the optional `set`, `f0` and `metallic` keys of the fallback and of each material (LOOK-016): no existing key moves; the fallback and
/// every listed material of an older file read with no set, f0 0.04 and metallic 0.
fn v11_to_v12(_: &mut toml::Table) -> Result<(), String> {
    Ok(())
}

/// Migrations from every older version to the current one.
pub const MIGRATIONS: &[Migration] = &[
    Migration { from: 1, apply: v1_to_v2 },
    Migration { from: 2, apply: v2_to_v3 },
    Migration { from: 3, apply: v3_to_v4 },
    Migration { from: 4, apply: v4_to_v5 },
    Migration { from: 5, apply: v5_to_v6 },
    Migration { from: 6, apply: v6_to_v7 },
    Migration { from: 7, apply: v7_to_v8 },
    Migration { from: 8, apply: v8_to_v9 },
    Migration { from: 9, apply: v9_to_v10 },
    Migration { from: 10, apply: v10_to_v11 },
    Migration { from: 11, apply: v11_to_v12 },
];

/// The look of every body that has an entry. A body without an entry has the Earth default.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LookFile {
    bodies: BTreeMap<BodyId, LookParams>,
}

impl LookFile {
    /// No entries: every body is the Earth default.
    pub fn empty() -> LookFile {
        LookFile::default()
    }

    /// The look of a body: its entry, or the Earth default when it has none.
    pub fn body(&self, id: BodyId) -> LookParams {
        self.bodies.get(&id).copied().unwrap_or_default()
    }

    /// Whether the file has an entry for the body.
    pub fn has_entry(&self, id: BodyId) -> bool {
        self.bodies.contains_key(&id)
    }

    /// The bodies with an entry, in id order.
    pub fn bodies(&self) -> impl Iterator<Item = (BodyId, &LookParams)> {
        self.bodies.iter().map(|(b, p)| (*b, p))
    }

    /// Give a body an entry; refuses values outside their valid ranges.
    pub fn set_body(&mut self, id: BodyId, params: LookParams) -> Result<(), ParamError> {
        params.validate()?;
        self.bodies.insert(id, params);
        Ok(())
    }
}

/// Load a look file from TOML text with the current schema and migrations.
pub fn parse_look(text: &str) -> Result<LookFile, LookError> {
    parse_with(text, SCHEMA_VERSION, MIGRATIONS)
}

/// [`parse_look`] with the current version and the migration chain as arguments, so the engine is testable with a chain longer than
/// the production one (the layout read after the chain is always the one of [`SCHEMA_VERSION`]).
pub fn parse_with(text: &str, current: u32, migrations: &[Migration]) -> Result<LookFile, LookError> {
    let mut table: toml::Table = text.parse().map_err(|e: toml::de::Error| LookError::Syntax(e.to_string()))?;
    let found = match table.get(VERSION_KEY) {
        None => return Err(LookError::MissingSchemaVersion),
        Some(toml::Value::Integer(v)) => u32::try_from(*v).map_err(|_| LookError::BadSchemaVersion(v.to_string()))?,
        Some(other) => return Err(LookError::BadSchemaVersion(format!("a {}", other.type_str()))),
    };
    if found > current {
        return Err(LookError::NewerSchema { found, known: current });
    }
    for (i, m) in migrations.iter().enumerate() {
        if migrations[..i].iter().any(|n| n.from == m.from) {
            return Err(LookError::Migration { from: m.from, message: "two migration steps start at this version".into() });
        }
    }
    let mut version = found;
    while version < current {
        let step = migrations.iter().find(|m| m.from == version).ok_or(LookError::NoMigration { from: version })?;
        (step.apply)(&mut table).map_err(|message| LookError::Migration { from: version, message })?;
        version += 1;
        table.insert(VERSION_KEY.to_string(), toml::Value::Integer(i64::from(version)));
    }
    table.remove(VERSION_KEY);
    match table.remove(KIND_KEY) {
        Some(toml::Value::String(s)) if s == KIND_VALUE => {}
        Some(other) => return Err(LookError::NotALookFile { found: describe(&other) }),
        None => return Err(LookError::NotALookFile { found: "no `kind` key".into() }),
    }
    let mut file = LookFile::empty();
    for (key, value) in table {
        if key != "body" {
            return Err(LookError::UnknownKey { key });
        }
        let toml::Value::Table(bodies) = value else {
            return Err(LookError::WrongType { key: "body".into(), expected: "a table of bodies", found: value.type_str() });
        };
        for (id_text, body_value) in bodies {
            let path = format!("body.{id_text}");
            let id: u32 =
                id_text.parse().ok().filter(|n: &u32| n.to_string() == id_text).ok_or(LookError::BadBody { key: path.clone() })?;
            let toml::Value::Table(t) = body_value else {
                return Err(LookError::WrongType { key: path, expected: "a table", found: body_value.type_str() });
            };
            let params = read_body(&path, t)?;
            file.bodies.insert(BodyId(id), params);
        }
    }
    Ok(file)
}

fn describe(v: &toml::Value) -> String {
    match v {
        toml::Value::String(s) => format!("`{KIND_KEY} = \"{s}\"`"),
        other => format!("`{KIND_KEY}` as a {}", other.type_str()),
    }
}

fn read_body(path: &str, mut t: toml::Table) -> Result<LookParams, LookError> {
    let mut p = LookParams::default();
    let mut section = |name: &str| -> Result<Option<toml::Table>, LookError> {
        match t.remove(name) {
            None => Ok(None),
            Some(toml::Value::Table(s)) => Ok(Some(s)),
            Some(other) => Err(LookError::WrongType { key: format!("{path}.{name}"), expected: "a table", found: other.type_str() }),
        }
    };
    let units = section("units")?;
    let exposure = section("exposure")?;
    let histogram = section("histogram")?;
    let tone_map = section("tone_map")?;
    let sun = section("sun")?;
    let albedo = section("albedo")?;
    let atmosphere = section("atmosphere")?;
    let water = section("water")?;
    let ground = section("ground")?;
    let surface = section("surface_material")?;
    if let Some(key) = t.keys().next() {
        return Err(LookError::UnknownKey { key: format!("{path}.{key}") });
    }
    if let Some(mut s) = units {
        let k = format!("{path}.units");
        take_f64(&k, &mut s, "solar_illuminance_lux", &mut p.units.solar_illuminance_lux)?;
        no_more(&k, &s)?;
    }
    if let Some(mut s) = exposure {
        let k = format!("{path}.exposure");
        take_f64(&k, &mut s, "min_ev100", &mut p.exposure.min_ev100)?;
        take_f64(&k, &mut s, "max_ev100", &mut p.exposure.max_ev100)?;
        take_f64(&k, &mut s, "speed_up", &mut p.exposure.speed_up)?;
        take_f64(&k, &mut s, "speed_down", &mut p.exposure.speed_down)?;
        no_more(&k, &s)?;
    }
    if let Some(mut s) = histogram {
        let k = format!("{path}.histogram");
        take_f64(&k, &mut s, "ev_min", &mut p.histogram.ev_min)?;
        take_f64(&k, &mut s, "ev_max", &mut p.histogram.ev_max)?;
        take_f64(&k, &mut s, "band_low", &mut p.histogram.band_low)?;
        take_f64(&k, &mut s, "band_high", &mut p.histogram.band_high)?;
        no_more(&k, &s)?;
    }
    if let Some(mut s) = tone_map {
        let k = format!("{path}.tone_map");
        match s.remove("curve") {
            None => {}
            Some(toml::Value::String(name)) => {
                p.tone_curve = ToneCurve::from_name(&name).ok_or(LookError::BadValue {
                    key: format!("{k}.curve"),
                    value: format!("{name:?}"),
                    why: "unknown tone curve (known: \"aces\")".into(),
                })?
            }
            Some(other) => return Err(LookError::WrongType { key: format!("{k}.curve"), expected: "a string", found: other.type_str() }),
        }
        no_more(&k, &s)?;
    }
    if let Some(mut s) = sun {
        let k = format!("{path}.sun");
        take_vec3(&k, &mut s, "direction", &mut p.sun.direction)?;
        no_more(&k, &s)?;
    }
    if let Some(mut s) = albedo {
        let k = format!("{path}.albedo");
        let a = &mut p.albedo;
        for (name, slot) in [
            ("rock", &mut a.rock),
            ("snow", &mut a.snow),
            ("grass", &mut a.grass),
            ("forest", &mut a.forest),
            ("desert", &mut a.desert),
            ("tundra", &mut a.tundra),
            ("beach", &mut a.beach),
            ("seabed", &mut a.seabed),
        ] {
            take_vec3(&k, &mut s, name, slot)?;
        }
        for (name, slot) in ALBEDO_SCALAR_KEYS.iter().zip(albedo_scalars_mut(a)) {
            take_f64(&k, &mut s, name, slot)?;
        }
        no_more(&k, &s)?;
    }
    if let Some(mut s) = atmosphere {
        let k = format!("{path}.atmosphere");
        let a = &mut p.atmosphere;
        for (name, slot) in ATMOSPHERE_VEC3_KEYS.iter().zip(atmosphere_vec3_mut(a)) {
            take_vec3(&k, &mut s, name, slot)?;
        }
        for (name, slot) in ATMOSPHERE_SCALAR_KEYS.iter().zip(atmosphere_scalars_mut(a)) {
            take_f64(&k, &mut s, name, slot)?;
        }
        no_more(&k, &s)?;
    }
    if let Some(mut s) = water {
        let k = format!("{path}.water");
        for (name, slot) in WaterLook::KEYS.iter().zip(p.water.values_mut()) {
            take_f64(&k, &mut s, name, slot)?;
        }
        no_more(&k, &s)?;
    }
    if let Some(mut s) = ground {
        let k = format!("{path}.ground");
        take_f64(&k, &mut s, "detail", &mut p.ground.detail)?;
        take_f64(&k, &mut s, "patch", &mut p.ground.patch)?;
        take_f64(&k, &mut s, "crack", &mut p.ground.coef.crack)?;
        match s.remove("octave") {
            None => {}
            Some(toml::Value::Table(mut octaves)) => {
                let ok = format!("{k}.octave");
                for (name, o) in OCTAVE_NAMES.iter().zip(&mut p.ground.coef.octaves) {
                    match octaves.remove(*name) {
                        None => {}
                        Some(toml::Value::Table(mut t)) => {
                            let tk = format!("{ok}.{name}");
                            take_array(&tk, &mut t, "albedo", &mut o.albedo)?;
                            take_array(&tk, &mut t, "grass", &mut o.grass)?;
                            take_array(&tk, &mut t, "tilt", &mut o.tilt)?;
                            take_array(&tk, &mut t, "scree", &mut o.scree)?;
                            take_array(&tk, &mut t, "wet", &mut o.wet)?;
                            no_more(&tk, &t)?;
                        }
                        Some(other) => {
                            return Err(LookError::WrongType { key: format!("{ok}.{name}"), expected: "a table", found: other.type_str() })
                        }
                    }
                }
                no_more(&ok, &octaves)?;
            }
            Some(other) => return Err(LookError::WrongType { key: format!("{k}.octave"), expected: "a table", found: other.type_str() }),
        }
        for (m, material) in MATERIAL_NAMES.iter().enumerate() {
            let mk = format!("{k}.{material}");
            match s.remove(*material) {
                None => {}
                Some(toml::Value::Table(mut curves)) => {
                    for (i, input) in INPUT_NAMES.iter().enumerate() {
                        take_pair(&mk, &mut curves, input, &mut p.ground.materials.curves[m][i])?;
                    }
                    no_more(&mk, &curves)?;
                }
                Some(other) => return Err(LookError::WrongType { key: mk, expected: "a table", found: other.type_str() }),
            }
        }
        no_more(&k, &s)?;
    }
    if let Some(mut s) = surface {
        p.surface_material = read_surface_material(&format!("{path}.surface_material"), &mut s)?;
    }
    p.validate().map_err(|e| LookError::BadValue { key: format!("{path}.{}", e.key), value: e.value, why: e.why })?;
    Ok(p)
}

/// The `surface_material` table (LOOK-015): `on`, `fallback = { albedo, roughness }` and `[[...material]]` with `id`, `albedo` and `roughness`; a file that
/// lists no material keeps the Earth defaults; a `material` key (also an empty one) replaces them.
fn read_surface_material(k: &str, s: &mut toml::Table) -> Result<SurfaceMaterialLook, LookError> {
    // A file that lists no material keeps the Earth defaults (LOOK-015); a `material` key replaces them.
    let mut out = SurfaceMaterialLook::default();
    match s.remove("on") {
        None => {}
        Some(toml::Value::Boolean(b)) => out.on = b,
        Some(other) => return Err(LookError::WrongType { key: format!("{k}.on"), expected: "true or false", found: other.type_str() }),
    }
    let appearance = |key: &str, mut t: toml::Table, a: &mut [f64; 4], m: &mut MaterialPbr| -> Result<(), LookError> {
        let mut rgb = [a[0], a[1], a[2]];
        take_array(key, &mut t, "albedo", &mut rgb)?;
        take_f64(key, &mut t, "roughness", &mut a[3])?;
        a[..3].copy_from_slice(&rgb);
        // LOOK-016: the texture set by name, f0 and metallic
        match t.remove("set") {
            None => {}
            Some(toml::Value::String(name)) => {
                m.set = Some(SetName::new(&name).ok_or_else(|| LookError::BadValue {
                    key: format!("{key}.set"),
                    value: name.clone(),
                    why: format!("a set name is 1 to {SET_NAME_MAX} letters, digits, '_' or '-'"),
                })?)
            }
            Some(other) => return Err(LookError::WrongType { key: format!("{key}.set"), expected: "a string", found: other.type_str() }),
        }
        take_f64(key, &mut t, "f0", &mut m.f0)?;
        take_f64(key, &mut t, "metallic", &mut m.metallic)?;
        no_more(key, &t)
    };
    match s.remove("fallback") {
        None => {}
        Some(toml::Value::Table(t)) => appearance(&format!("{k}.fallback"), t, &mut out.fallback, &mut out.fallback_pbr)?,
        Some(other) => return Err(LookError::WrongType { key: format!("{k}.fallback"), expected: "a table", found: other.type_str() }),
    }
    match s.remove("material") {
        None => {}
        Some(toml::Value::Array(items)) => {
            out.count = 0;
            out.entries = [(0, [0.0; 4]); SURFACE_APPEARANCES];
            out.pbr = [MaterialPbr::default(); SURFACE_APPEARANCES];
            if items.len() > SURFACE_APPEARANCES {
                return Err(LookError::BadValue {
                    key: format!("{k}.material"),
                    value: format!("{} entries", items.len()),
                    why: "at most 64 materials".into(),
                });
            }
            for (n, item) in items.into_iter().enumerate() {
                let mk = format!("{k}.material[{n}]");
                let toml::Value::Table(mut t) = item else {
                    return Err(LookError::WrongType { key: mk, expected: "a table", found: "another value" });
                };
                let id = match t.remove("id") {
                    Some(toml::Value::Integer(i)) if (1..=65_535).contains(&i) => i as u16,
                    Some(toml::Value::Integer(i)) => {
                        return Err(LookError::BadValue {
                            key: format!("{mk}.id"),
                            value: i.to_string(),
                            why: "an id is from 1 to 65,535".into(),
                        })
                    }
                    Some(other) => {
                        return Err(LookError::WrongType { key: format!("{mk}.id"), expected: "an integer", found: other.type_str() })
                    }
                    None => {
                        return Err(LookError::BadValue {
                            key: format!("{mk}.id"),
                            value: "none".into(),
                            why: "a material entry names its id".into(),
                        })
                    }
                };
                if out.listed().iter().any(|(m, _)| *m == id) {
                    return Err(LookError::BadValue { key: format!("{mk}.id"), value: id.to_string(), why: "an id is listed once".into() });
                }
                let mut a = out.fallback;
                // an entry's set, f0 and metallic start at the defaults, not the fallback's (LOOK-016): what the file does not name is none, 0.04, 0
                let mut m = MaterialPbr::default();
                appearance(&mk, t, &mut a, &mut m)?;
                out.entries[out.count] = (id, a);
                out.pbr[out.count] = m;
                out.count += 1;
            }
            let mut both: Vec<((u16, [f64; 4]), MaterialPbr)> = (0..out.count).map(|i| (out.entries[i], out.pbr[i])).collect();
            both.sort_by_key(|e| e.0 .0);
            for (i, (e, m)) in both.into_iter().enumerate() {
                out.entries[i] = e;
                out.pbr[i] = m;
            }
        }
        Some(other) => {
            return Err(LookError::WrongType { key: format!("{k}.material"), expected: "an array of tables", found: other.type_str() })
        }
    }
    no_more(k, s)?;
    Ok(out)
}

/// Read an array of exactly `N` numbers into `slot` when the key is present.
fn take_array<const N: usize>(table_path: &str, t: &mut toml::Table, key: &str, slot: &mut [f64; N]) -> Result<(), LookError> {
    let full = format!("{table_path}.{key}");
    match t.remove(key) {
        None => Ok(()),
        Some(toml::Value::Array(items)) => {
            if items.len() != N {
                return Err(LookError::BadValue {
                    key: full,
                    value: format!("{} values", items.len()),
                    why: format!("must be an array of exactly {N} numbers"),
                });
            }
            let mut out = [0.0; N];
            for (k, item) in items.into_iter().enumerate() {
                let mut one = toml::Table::new();
                one.insert("v".to_string(), item);
                take_f64(&format!("{full}[{k}]"), &mut one, "v", &mut out[k])?;
            }
            *slot = out;
            Ok(())
        }
        Some(other) => Err(LookError::WrongType { key: full, expected: "an array of numbers", found: other.type_str() }),
    }
}

/// Read an array of exactly two numbers into `slot` when the key is present.
fn take_pair(table_path: &str, t: &mut toml::Table, key: &str, slot: &mut [f64; 2]) -> Result<(), LookError> {
    let full = format!("{table_path}.{key}");
    match t.remove(key) {
        None => Ok(()),
        Some(toml::Value::Array(items)) => {
            if items.len() != 2 {
                return Err(LookError::BadValue {
                    key: full,
                    value: format!("{} values", items.len()),
                    why: "must be an array of exactly two numbers (lo, hi)".into(),
                });
            }
            let mut out = [0.0; 2];
            for (k, item) in items.into_iter().enumerate() {
                let mut one = toml::Table::new();
                one.insert("v".to_string(), item);
                take_f64(&format!("{full}[{k}]"), &mut one, "v", &mut out[k])?;
            }
            *slot = out;
            Ok(())
        }
        Some(other) => Err(LookError::WrongType { key: full, expected: "an array of two numbers", found: other.type_str() }),
    }
}

/// The colour-valued keys of the atmosphere table in the order of [`atmosphere_vec3_mut`].
const ATMOSPHERE_VEC3_KEYS: [&str; 5] = ["rayleigh_scattering", "mie_scattering", "mie_absorption", "ozone_absorption", "ground_albedo"];

/// The scalar keys of the atmosphere table in the order of [`atmosphere_scalars_mut`].
const ATMOSPHERE_SCALAR_KEYS: [&str; 7] = [
    "rayleigh_scale_height_m",
    "mie_scale_height_m",
    "mie_g",
    "ozone_center_m",
    "ozone_half_width_m",
    "top_height_m",
    "sun_angular_radius_rad",
];

fn atmosphere_vec3_mut(a: &mut AtmosphereParams) -> [&mut [f64; 3]; 5] {
    [&mut a.rayleigh_scattering, &mut a.mie_scattering, &mut a.mie_absorption, &mut a.ozone_absorption, &mut a.ground_albedo]
}

fn atmosphere_scalars_mut(a: &mut AtmosphereParams) -> [&mut f64; 7] {
    [
        &mut a.rayleigh_scale_height_m,
        &mut a.mie_scale_height_m,
        &mut a.mie_g,
        &mut a.ozone_center_m,
        &mut a.ozone_half_width_m,
        &mut a.top_height_m,
        &mut a.sun_angular_radius_rad,
    ]
}

/// The scalar keys of the albedo table in the order of [`albedo_scalars_mut`].
const ALBEDO_SCALAR_KEYS: [&str; 15] = [
    "dry_mm",
    "wet_mm",
    "forest_mm_lo",
    "forest_mm_hi",
    "tundra_c_lo",
    "tundra_c_hi",
    "rock_cos_full",
    "rock_cos_none",
    "snow_c_full",
    "snow_c_none",
    "snow_cos_none",
    "snow_cos_full",
    "beach_height_m",
    "beach_fade_m",
    "shore_blend_m",
];

fn albedo_scalars_mut(a: &mut AlbedoParams) -> [&mut f64; 15] {
    [
        &mut a.dry_mm,
        &mut a.wet_mm,
        &mut a.forest_mm_lo,
        &mut a.forest_mm_hi,
        &mut a.tundra_c_lo,
        &mut a.tundra_c_hi,
        &mut a.rock_cos_full,
        &mut a.rock_cos_none,
        &mut a.snow_c_full,
        &mut a.snow_c_none,
        &mut a.snow_cos_none,
        &mut a.snow_cos_full,
        &mut a.beach_height_m,
        &mut a.beach_fade_m,
        &mut a.shore_blend_m,
    ]
}

/// Read an array of three numbers into `slot` when the key is present.
fn take_vec3(table_path: &str, t: &mut toml::Table, key: &str, slot: &mut [f64; 3]) -> Result<(), LookError> {
    let full = format!("{table_path}.{key}");
    match t.remove(key) {
        None => Ok(()),
        Some(toml::Value::Array(items)) => {
            if items.len() != 3 {
                return Err(LookError::BadValue {
                    key: full,
                    value: format!("{} values", items.len()),
                    why: "must be an array of exactly three numbers".into(),
                });
            }
            let mut out = [0.0; 3];
            for (k, item) in items.into_iter().enumerate() {
                let mut one = toml::Table::new();
                one.insert("v".to_string(), item);
                take_f64(&format!("{full}[{k}]"), &mut one, "v", &mut out[k])?;
            }
            *slot = out;
            Ok(())
        }
        Some(other) => Err(LookError::WrongType { key: full, expected: "an array of three numbers", found: other.type_str() }),
    }
}

fn no_more(table_path: &str, t: &toml::Table) -> Result<(), LookError> {
    match t.keys().next() {
        Some(key) => Err(LookError::UnknownKey { key: format!("{table_path}.{key}") }),
        None => Ok(()),
    }
}

/// Read a number (a float, or an integer exact as a float) into `slot` when the key is present.
fn take_f64(table_path: &str, t: &mut toml::Table, key: &str, slot: &mut f64) -> Result<(), LookError> {
    let full = format!("{table_path}.{key}");
    match t.remove(key) {
        None => Ok(()),
        Some(toml::Value::Float(f)) => {
            *slot = f;
            Ok(())
        }
        Some(toml::Value::Integer(i)) => {
            if i.unsigned_abs() > 1 << 53 {
                return Err(LookError::BadValue {
                    key: full,
                    value: i.to_string(),
                    why: "an integer this large is not exact as a float: write it with a decimal point".into(),
                });
            }
            *slot = i as f64;
            Ok(())
        }
        Some(other) => Err(LookError::WrongType { key: full, expected: "a number", found: other.type_str() }),
    }
}

/// The canonical TOML text of a look file: version and kind first, bodies in id order, every key of every table written, floats in
/// Rust's shortest round-trip form. `parse_look(&to_toml(&f))` gives back a file equal to `f` bit for bit, and equal files give
/// equal text (also after a migration: a migrated file and the same content written in the current layout write the same text).
pub fn to_toml(file: &LookFile) -> String {
    let mut out = format!("{VERSION_KEY} = {SCHEMA_VERSION}\n{KIND_KEY} = \"{KIND_VALUE}\"\n");
    for (id, p) in file.bodies() {
        let b = id.0;
        let line = |k: &str, v: f64| format!("{k} = {v:?}\n");
        out.push_str(&format!("\n[body.{b}.units]\n{}", line("solar_illuminance_lux", p.units.solar_illuminance_lux)));
        out.push_str(&format!(
            "\n[body.{b}.exposure]\n{}{}{}{}",
            line("min_ev100", p.exposure.min_ev100),
            line("max_ev100", p.exposure.max_ev100),
            line("speed_up", p.exposure.speed_up),
            line("speed_down", p.exposure.speed_down)
        ));
        out.push_str(&format!(
            "\n[body.{b}.histogram]\n{}{}{}{}",
            line("ev_min", p.histogram.ev_min),
            line("ev_max", p.histogram.ev_max),
            line("band_low", p.histogram.band_low),
            line("band_high", p.histogram.band_high)
        ));
        out.push_str(&format!("\n[body.{b}.tone_map]\ncurve = \"{}\"\n", p.tone_curve.name()));
        let vec3 = |k: &str, v: [f64; 3]| format!("{k} = [{:?}, {:?}, {:?}]\n", v[0], v[1], v[2]);
        out.push_str(&format!("\n[body.{b}.sun]\n{}", vec3("direction", p.sun.direction)));
        let a = p.albedo;
        out.push_str(&format!("\n[body.{b}.albedo]\n"));
        for (name, v) in [
            ("rock", a.rock),
            ("snow", a.snow),
            ("grass", a.grass),
            ("forest", a.forest),
            ("desert", a.desert),
            ("tundra", a.tundra),
            ("beach", a.beach),
            ("seabed", a.seabed),
        ] {
            out.push_str(&vec3(name, v));
        }
        let mut a = a;
        for (name, v) in ALBEDO_SCALAR_KEYS.iter().zip(albedo_scalars_mut(&mut a)) {
            out.push_str(&line(name, *v));
        }
        let mut at = p.atmosphere;
        out.push_str(&format!("\n[body.{b}.atmosphere]\n"));
        for (name, v) in ATMOSPHERE_VEC3_KEYS.iter().zip(atmosphere_vec3_mut(&mut at)) {
            out.push_str(&vec3(name, *v));
        }
        for (name, v) in ATMOSPHERE_SCALAR_KEYS.iter().zip(atmosphere_scalars_mut(&mut at)) {
            out.push_str(&line(name, *v));
        }
        let mut wl = p.water;
        out.push_str(&format!("\n[body.{b}.water]\n"));
        for (name, v) in WaterLook::KEYS.iter().zip(wl.values_mut()) {
            out.push_str(&line(name, *v));
        }
        out.push_str(&format!("\n[body.{b}.ground]\n{}", line("detail", p.ground.detail)));
        out.push_str(&line("patch", p.ground.patch));
        out.push_str(&line("crack", p.ground.coef.crack));
        for (name, o) in OCTAVE_NAMES.iter().zip(&p.ground.coef.octaves) {
            out.push_str(&format!("\n[body.{b}.ground.octave.{name}]\n"));
            for (key, vals) in
                [("albedo", &o.albedo[..]), ("grass", &o.grass[..]), ("tilt", &o.tilt[..]), ("scree", &o.scree[..]), ("wet", &o.wet[..])]
            {
                let list: Vec<String> = vals.iter().map(|v| format!("{v:?}")).collect();
                out.push_str(&format!("{key} = [{}]\n", list.join(", ")));
            }
        }
        for (material, row) in MATERIAL_NAMES.iter().zip(&p.ground.materials.curves) {
            out.push_str(&format!("\n[body.{b}.ground.{material}]\n"));
            for (input, [lo, hi]) in INPUT_NAMES.iter().zip(row) {
                out.push_str(&format!("{input} = [{lo:?}, {hi:?}]\n"));
            }
        }
        // The surface materials' appearance (LOOK-015): `on`, the fallback, then the materials by id.
        let sm = &p.surface_material;
        let f = sm.fallback;
        // LOOK-016's keys only when not the default (none, 0.04, 0)
        let pbr_keys = |m: &MaterialPbr| -> Vec<(&'static str, String)> {
            let d = MaterialPbr::default();
            let mut v = Vec::new();
            if let Some(s) = m.set {
                v.push(("set", format!("{:?}", s.as_str())));
            }
            if m.f0 != d.f0 {
                v.push(("f0", format!("{:?}", m.f0)));
            }
            if m.metallic != d.metallic {
                v.push(("metallic", format!("{:?}", m.metallic)));
            }
            v
        };
        let inline: String = pbr_keys(&sm.fallback_pbr).iter().map(|(k, v)| format!(", {k} = {v}")).collect();
        out.push_str(&format!(
            "\n[body.{b}.surface_material]\non = {}\nfallback = {{ albedo = [{:?}, {:?}, {:?}], roughness = {:?}{inline} }}\n",
            sm.on, f[0], f[1], f[2], f[3]
        ));
        if sm.listed().is_empty() {
            // an empty list is written out, or the reader would take the Earth defaults of a file that lists none
            out.push_str(
                "material = []
",
            );
        }
        for (i, (id, a)) in sm.listed().iter().enumerate() {
            out.push_str(&format!(
                "\n[[body.{b}.surface_material.material]]\nid = {id}\nalbedo = [{:?}, {:?}, {:?}]\nroughness = {:?}\n",
                a[0], a[1], a[2], a[3]
            ));
            for (k, v) in pbr_keys(&sm.pbr[i]) {
                out.push_str(&format!("{k} = {v}\n"));
            }
        }
    }
    out
}
