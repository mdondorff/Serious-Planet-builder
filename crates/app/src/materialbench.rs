//! `test-render --scene material-bench` (REND-073, S-GroundTex-1 E1): the ground shading on synthetic terrain, through the production tile, lit and atmosphere path, with no bake and no world.
//!
//! The field is [`MaterialBench`]: a plain at [`BASE_M`] with five features at fixed places ([`FEATURES`]): a flat pad, a cone, a ridge across a cube edge, a long ramp (`lod-step`) whose heights cross the snowline and the same ramp with relief at every scale (`lod-step-rough`);
//! every height, climate texel and driver texel is a pure function of the direction. The poses file is the one of `capture-stills` (TEST-050) with one more key in a `[[pose]]`: `feature` names the feature the pose looks at, in
//! place of the `[place]` table. A tool beside the harness, never a measurement.

use crate::litperf::{capture_lod, new_renderer, LitSetup, Rig, WATER_T0};
use crate::stills::{direction_of, parse_look, parse_pose, pose_camera, pose_label, sun_for, Pose, StillShadow, SHADOW_STILL_FRAMES};
use crate::worldfield::WorldTerrain;
use crate::{err, Options};
use planet_core::cube::{FaceMapping, TangentWarp};
use planet_core::{smoothstep, Side, TileId, Vec3};
use planet_frame::lod::LodParams;
use planet_frame::{Camera, SelectionCache, TerrainPlan, TerrainRequest, TerrainView};
use planet_generators::climate::ClimateTexture;
use planet_generators::drivers::ChannelSample;
use planet_generators::height::HeightField;
use planet_render::GpuContext;
use std::io::Write;
use std::sync::Arc;

/// Whether `--scene NAME` names the material bench.
pub fn is_bench_scene(name: &str) -> bool {
    name == "material-bench"
}

/// The plain every feature stands on, above the sea (the seed-only world has none, and the beach band of the albedo is not what the bench looks at).
pub const BASE_M: f64 = 80.0;

/// A feature of the bench: its name in a poses file, its place in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feature {
    pub name: &'static str,
    pub lat_deg: f64,
    pub lon_deg: f64,
}

/// The features and where they stand. `pad`: a flat disc of [`PAD_RADIUS_M`] at [`PAD_HEIGHT_M`] above the plain, with a skirt of [`PAD_SKIRT_M`]. `cone`: a cone of [`CONE_RADIUS_M`] and [`CONE_HEIGHT_M`] (constant slope, a rounded apex of
/// [`CONE_APEX_M`], a crease at its foot). `cube-edge`: a ridge of [`EDGE_HEIGHT_M`] along the great circle of the cube edge between faces 0 and 1 (the plane x = y), across the face edge at latitude 0. `lod-step`: a ramp of [`RAMP_HEIGHT_M`]
/// rising to the north over [`RAMP_LENGTH_M`] that crosses the snowline and the lapse edge of the climate, with a width of [`RAMP_WIDTH_M`]; the camera poses put a level boundary of the plan on it. `lod-step-rough`: the same
/// ramp with relief at every scale from [`ROUGH_LONGEST_WAVE_M`] down to a 128th of it ([`ROUGH_WAVES`] directional waves, a constant slope per octave), where the normals of two levels differ (SPIKE-157).
pub const FEATURES: [Feature; 5] = [
    Feature { name: "pad", lat_deg: 20.0, lon_deg: 10.0 },
    Feature { name: "cone", lat_deg: 20.0, lon_deg: 14.0 },
    Feature { name: "cube-edge", lat_deg: 0.0, lon_deg: 45.0 },
    Feature { name: "lod-step", lat_deg: 35.0, lon_deg: 100.0 },
    Feature { name: "lod-step-rough", lat_deg: 35.0, lon_deg: 130.0 },
];
/// The waves of the rough ramp: the longest wavelength, their number (each half the wavelength of the one before) and the amplitude as a share of the wavelength (a slope of 2 pi x 0.012 per wave).
pub const ROUGH_LONGEST_WAVE_M: f64 = 2000.0;
pub const ROUGH_WAVES: u32 = 8;
pub const ROUGH_AMPLITUDE_SHARE: f64 = 0.012;
/// The sum of the amplitudes, rounded up: 0.012 x 2000 m x (2 - 2^-7) = 47.8 m.
pub const ROUGH_MAX_M: f64 = 48.0;
pub const PAD_RADIUS_M: f64 = 2000.0;
pub const PAD_SKIRT_M: f64 = 400.0;
pub const PAD_HEIGHT_M: f64 = 220.0;
pub const CONE_RADIUS_M: f64 = 3000.0;
pub const CONE_HEIGHT_M: f64 = 1500.0;
pub const CONE_APEX_M: f64 = 150.0;
pub const EDGE_HEIGHT_M: f64 = 500.0;
pub const EDGE_WIDTH_M: f64 = 700.0;
pub const RAMP_HEIGHT_M: f64 = 4800.0;
pub const RAMP_LENGTH_M: f64 = 40_000.0;
pub const RAMP_WIDTH_M: f64 = 30_000.0;
/// The ramp's plateau fades to the plain between these distances (chord, metres) from its anchor.
pub const RAMP_FADE_START_M: f64 = 50_000.0;
pub const RAMP_FADE_END_M: f64 = 70_000.0;

/// The feature named `name`.
pub fn feature(name: &str) -> Option<Feature> {
    FEATURES.iter().copied().find(|f| f.name == name)
}

/// The synthetic field of the bench (see the module doc). Its heights stand on the sphere of `radius_m`.
#[derive(Clone, Copy, Debug)]
pub struct MaterialBench {
    pub seed: u64,
    pub radius_m: f64,
}

impl MaterialBench {
    pub fn new(seed: u64, radius_m: f64) -> MaterialBench {
        MaterialBench { seed, radius_m }
    }

    fn anchor(f: &Feature) -> Vec3 {
        direction_of(f.lat_deg, f.lon_deg)
    }

    /// The height of the bench at `d`, in metres.
    pub fn height_m(&self, d: Vec3) -> f64 {
        let r = self.radius_m;
        let mut h = BASE_M;
        // pad: a disc with a smooth skirt
        let pad = Self::anchor(&FEATURES[0]);
        let dp = (d - pad).length() * r;
        h += PAD_HEIGHT_M * (1.0 - smoothstep(PAD_RADIUS_M, PAD_RADIUS_M + PAD_SKIRT_M, dp));
        // cone: constant slope with a rounded apex
        let cone = Self::anchor(&FEATURES[1]);
        let dc = (d - cone).length() * r;
        let q = (libm::sqrt(dc * dc + CONE_APEX_M * CONE_APEX_M) - CONE_APEX_M) / (CONE_RADIUS_M - CONE_APEX_M + 4.0);
        h += CONE_HEIGHT_M * (1.0 - q).max(0.0);
        // cube edge: a ridge along the plane x = y, near latitude 0 on the side of faces 0 and 1
        if d.x + d.y > 0.0 {
            let e = (d.x - d.y) * std::f64::consts::FRAC_1_SQRT_2 * r;
            let window = 1.0 - smoothstep(6000.0, 8000.0, d.z.abs() * r);
            h += EDGE_HEIGHT_M * libm::exp(-(e / EDGE_WIDTH_M) * (e / EDGE_WIDTH_M)) * window;
        }
        h + self.ramp_height_m(d, &FEATURES[3], false) + self.ramp_height_m(d, &FEATURES[4], true)
    }

    /// The ramp of `feature` at `d` (without the plain): a smooth rise to the north, a window across and a window round the anchor (the projections `s` and `e` alone leave the plateau on a great circle round the planet);
    /// `rough` adds [`ROUGH_WAVES`] directional waves (wavelength [`ROUGH_LONGEST_WAVE_M`] halving, amplitude [`ROUGH_AMPLITUDE_SHARE`] of it) under the same windows.
    fn ramp_height_m(&self, d: Vec3, feature: &Feature, rough: bool) -> f64 {
        let r = self.radius_m;
        let ramp = Self::anchor(feature);
        let (north, east) = Self::frame(ramp);
        let (s, e) = ((d - ramp).dot(north) * r, (d - ramp).dot(east) * r);
        let across = 1.0 - smoothstep(RAMP_WIDTH_M * 0.5, RAMP_WIDTH_M, e.abs());
        let near = 1.0 - smoothstep(RAMP_FADE_START_M, RAMP_FADE_END_M, (d - ramp).length() * r);
        let mut h = RAMP_HEIGHT_M * smoothstep(-RAMP_LENGTH_M * 0.5, RAMP_LENGTH_M * 0.5, s);
        if rough {
            for k in 0..ROUGH_WAVES {
                let lambda = ROUGH_LONGEST_WAVE_M / f64::from(1u32 << k);
                let theta = 0.7 + 1.3 * f64::from(k);
                let phase = 0.9 * f64::from(k * k) + 0.3;
                h += ROUGH_AMPLITUDE_SHARE
                    * lambda
                    * libm::sin(std::f64::consts::TAU * (s * libm::cos(theta) + e * libm::sin(theta)) / lambda + phase);
            }
        }
        h * across * near
    }

    /// `(min, max)` of the height over the directions within the angle `alpha` (radians) of `centre` (LOD-008): the sum of the bounds of each feature's term, each from the distances of the cap to the
    /// feature. A direction `d` of the cap is within the chord `alpha` of the centre, so a distance or a projection onto a unit vector (the ridge's, the ramp's) changes by at most `alpha` times the radius from its
    /// value at the centre. Every term is monotone in the distance it reads (the pad and the cone fall with it, the ramp rises in `s` and falls with `|e|`), so its extremes are at the ends of that interval; the ridge's
    /// minimum is 0 (the plane and the window may cut the cap). Sound and monotone in the cap (LOD-012), not tight.
    pub fn bounds_m(&self, centre: Vec3, alpha: f64) -> (f64, f64) {
        let (r, reach) = (self.radius_m, alpha * self.radius_m);
        let (mut lo, mut hi) = (BASE_M, BASE_M);
        // pad
        let dp = (centre - Self::anchor(&FEATURES[0])).length() * r;
        let fall = |d: f64| PAD_HEIGHT_M * (1.0 - smoothstep(PAD_RADIUS_M, PAD_RADIUS_M + PAD_SKIRT_M, d));
        hi += fall((dp - reach).max(0.0));
        lo += fall(dp + reach);
        // cone
        let dc = (centre - Self::anchor(&FEATURES[1])).length() * r;
        let cone = |d: f64| {
            CONE_HEIGHT_M
                * (1.0 - (libm::sqrt(d * d + CONE_APEX_M * CONE_APEX_M) - CONE_APEX_M) / (CONE_RADIUS_M - CONE_APEX_M + 4.0)).max(0.0)
        };
        hi += cone((dc - reach).max(0.0));
        lo += cone(dc + reach);
        // cube edge: the window is at most 1
        let e = (centre.x - centre.y) * std::f64::consts::FRAC_1_SQRT_2 * r;
        let nearest = (e.abs() - reach).max(0.0);
        hi += EDGE_HEIGHT_M * libm::exp(-(nearest / EDGE_WIDTH_M) * (nearest / EDGE_WIDTH_M));
        // the ramps (the rough one adds its waves, at most `ROUGH_MAX_M` under the windows' upper bounds)
        for (feature, rough) in [(&FEATURES[3], false), (&FEATURES[4], true)] {
            let ramp = Self::anchor(feature);
            let (north, east) = Self::frame(ramp);
            let (s, e) = ((centre - ramp).dot(north) * r, (centre - ramp).dot(east) * r);
            let across = |e: f64| 1.0 - smoothstep(RAMP_WIDTH_M * 0.5, RAMP_WIDTH_M, e);
            let rise = |s: f64| smoothstep(-RAMP_LENGTH_M * 0.5, RAMP_LENGTH_M * 0.5, s);
            let near = |d: f64| 1.0 - smoothstep(RAMP_FADE_START_M, RAMP_FADE_END_M, d);
            let dr = (centre - ramp).length() * r;
            let window_hi = across((e.abs() - reach).max(0.0)) * near((dr - reach).max(0.0));
            let extra = if rough { ROUGH_MAX_M * window_hi } else { 0.0 };
            hi += RAMP_HEIGHT_M * rise(s + reach) * window_hi + extra;
            lo += RAMP_HEIGHT_M * rise(s - reach) * across(e.abs() + reach) * near(dr + reach) - extra;
        }
        // A rounding margin: the terms are summed in another order and from other operands than `height_m`.
        (lo - 1e-6, hi + 1e-6)
    }

    /// The unit tangents (north, east) at `at`.
    fn frame(at: Vec3) -> (Vec3, Vec3) {
        let (lat, lon) = at.lat_lon();
        (
            Vec3::new(-libm::sin(lat) * libm::cos(lon), -libm::sin(lat) * libm::sin(lon), libm::cos(lat)),
            Vec3::new(-libm::sin(lon), libm::cos(lon), 0.0),
        )
    }

    /// The channels at `d` (GEN-119, GEN-126): the deposited depth varies east-west (period 20 km), the drainage area north-south (30 km), the fill and erosion depths in patches of 9 km. Every sample is present.
    pub fn channels_at(&self, d: Vec3) -> ChannelSample {
        let (lat, lon) = d.lat_lon();
        let (x, y) = (lon * self.radius_m, lat * self.radius_m);
        let tau = std::f64::consts::TAU;
        // Along the longitude the periods are whole parts of the circumference, so the channels have no seam at the antimeridian.
        let whole = |period: f64| tau * self.radius_m / libm::round(tau * self.radius_m / period);
        let wave = |v: f64, period: f64| 0.5 + 0.5 * libm::sin(tau * v / period);
        let patch = libm::sin(tau * x / whole(9000.0)) * libm::sin(tau * y / 9000.0);
        ChannelSample {
            soil_m: Some((0.2 + 3.8 * wave(x, whole(20_000.0))) as f32),
            area_log2_cells: Some((10.0 * wave(y, 30_000.0)) as f32),
            moisture: None,
            fill_m: Some((3.0 * patch.max(0.0)) as f32),
            erosion_m: Some((2.0 * (-patch).max(0.0)) as f32),
        }
    }
}

/// Names the implementation in the keys of the bench's tiles.
pub const IMPLEMENTATION_ID: &str = "material-bench";
/// Bumped with every change of the bench's output.
pub const VERSION: u32 = 2;
/// The identity of the bench's channels in its climate version word (GEN-119).
const CHANNEL_IDENTITY: u64 = 0x6d62_6368;

impl HeightField for MaterialBench {
    fn height(&self, dir: Vec3) -> f64 {
        self.height_m(dir)
    }
    fn seed(&self) -> u64 {
        self.seed
    }
    fn implementation_id(&self) -> &'static str {
        IMPLEMENTATION_ID
    }
    fn version(&self) -> u32 {
        VERSION
    }
    fn max_abs_height_m(&self) -> f64 {
        BASE_M + PAD_HEIGHT_M + CONE_HEIGHT_M + EDGE_HEIGHT_M + RAMP_HEIGHT_M + ROUGH_MAX_M
    }
    fn height_bounds(&self, centre: Vec3, angular_radius: f64) -> (f64, f64) {
        self.bounds_m(centre, angular_radius)
    }
    fn bounds_monotone(&self) -> bool {
        true
    }
    fn driver_channels(&self, dirs: &[Vec3]) -> Option<Vec<ChannelSample>> {
        Some(dirs.iter().map(|&d| self.channels_at(d)).collect())
    }
    fn climate(&self, map: &dyn FaceMapping, id: TileId) -> ClimateTexture {
        planet_generators::climate::height_climate(self.seed, map, id)
    }
    fn climate_version_word(&self) -> u64 {
        planet_core::hash::mix64(
            planet_generators::climate::analytic_version_word() ^ planet_generators::drivers::channel_word(CHANNEL_IDENTITY),
        )
    }
}

/// A bench poses file read: the poses with their features, the look override and whether the level masks are asked for.
type BenchPoses = (Vec<(Feature, Pose)>, crate::stills::LookOverride, bool);

/// The poses of a bench poses file: each `[[pose]]` names its `feature` (a key `capture-stills` does not know; a pose without one is refused) and is otherwise a `capture-stills` pose, anchored at the feature; the file's `[look]` is
/// the look override of the run; the top-level key `level_mask = true` asks for a level mask beside each picture.
fn read_poses(text: &str) -> Result<BenchPoses, String> {
    let root: toml::Table = text.parse().map_err(|e| format!("the poses file: {e}"))?;
    let list = root.get("pose").and_then(|v| v.as_array()).ok_or("the poses file: no [[pose]]")?;
    let known = || FEATURES.iter().map(|f| f.name).collect::<Vec<&str>>().join(", ");
    let mut poses: Vec<(Feature, Pose)> = Vec::new();
    for (k, v) in list.iter().enumerate() {
        let t = v.as_table().ok_or_else(|| format!("[[pose]] {}: not a table", k + 1))?;
        let name = t
            .get("feature")
            .and_then(|f| f.as_str())
            .ok_or_else(|| format!("[[pose]] {}: 'feature' is missing (one of {})", k + 1, known()))?;
        let f = feature(name).ok_or_else(|| format!("[[pose]] {}: feature '{name}' is not one of {}", k + 1, known()))?;
        let pose = parse_pose(t, k, &|n| Err(format!("sun_from '{n}' does not apply to the bench")))?;
        if poses.iter().any(|(_, q)| q.name == pose.name) {
            return Err(format!("[[pose]] '{}' is given twice", pose.name));
        }
        poses.push((f, pose));
    }
    if poses.is_empty() {
        return Err("the poses file: no [[pose]]".into());
    }
    let level_mask = match root.get("level_mask") {
        None => false,
        Some(v) => v.as_bool().ok_or("the poses file: level_mask is true or false")?,
    };
    Ok((poses, parse_look(&root)?, level_mask))
}

/// What the terrain shader reads at a world point from the compact tile of one level (SPIKE-157): the bilinear texel normal (`tile_normal`, REND-068) and the bilinear climate (`tile_climate`, GEN-021), computed on the CPU from the
/// real tile (`compact_tile_field`). The twin mirrors the shader's reads (REND-068, GEN-021) in f64 over the stored words; it is checked against the tile's own texels (TEST-213), and its agreement with the picture is the business of the views of E1 PR 2b. The level's tile is built here, once per call.
#[derive(Clone, Copy, Debug)]
pub struct TileReads {
    pub normal: [f64; 3],
    pub temperature_c: f64,
    pub precipitation_mm: f64,
}

/// The reads of the tile of `level` (tiles of `cells` cells) at `d`, for the field `field` on a sphere of `radius_m`.
pub fn tile_reads(field: &dyn HeightField, d: Vec3, level: u8, cells: u32, radius_m: f64) -> TileReads {
    reads_of(field, d, level, cells, radius_m, None)
}

/// [`tile_reads`] with the normal the lit fragment shows at the morph factor `morph` (REND-078): the tile's own at 0, its parent's at 1, the normalised mix between; the climate is the tile's own (the climate at the levels is E3's).
pub fn tile_reads_morphed(field: &dyn HeightField, d: Vec3, level: u8, cells: u32, radius_m: f64, morph: f64) -> TileReads {
    reads_of(field, d, level, cells, radius_m, Some(morph))
}

fn reads_of(field: &dyn HeightField, d: Vec3, level: u8, cells: u32, radius_m: f64, morph: Option<f64>) -> TileReads {
    let map = &TangentWarp;
    let id = TileId::from_direction(map, d, level);
    let tile = planet_generators::compact::compact_tile_field(field, map, id, cells, radius_m);
    let (_, s, t) = planet_core::cube::direction_to_face(map, d);
    let (s0, s1, t0, t1) = id.bounds();
    let (u, v) = (((s - s0) / (s1 - s0)).clamp(0.0, 1.0), ((t - t0) / (t1 - t0)).clamp(0.0, 1.0));
    // the normal: the four texel normals of the cell, mixed, normalised
    let (x, y) = (u * f64::from(cells), v * f64::from(cells));
    let (a, b) = ((x as usize).min(cells as usize - 1), (y as usize).min(cells as usize - 1));
    let (wx, wy) = (x - a as f64, y - b as f64);
    let w = cells as usize + 1;
    let n_at = |i: usize, j: usize| {
        let n = planet_generators::compact::oct_decode(planet_generators::compact::unpack_normal(tile.texels[j * w + i][1]));
        [f64::from(n[0]), f64::from(n[1]), f64::from(n[2])]
    };
    let (n00, n10, n01, n11) = (n_at(a, b), n_at(a + 1, b), n_at(a, b + 1), n_at(a + 1, b + 1));
    let mut n = [0.0; 3];
    for k in 0..3 {
        n[k] = (n00[k] * (1.0 - wx) + n10[k] * wx) * (1.0 - wy) + (n01[k] * (1.0 - wx) + n11[k] * wx) * wy;
    }
    let len = libm::sqrt(n[0] * n[0] + n[1] * n[1] + n[2] * n[2]);
    let normal = match morph {
        None => n.map(|c| c / len),
        Some(m) => {
            let words: Vec<u32> = tile.slot_data().as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect();
            planet_frame::look::shading::slot_normal(&words, cells, [u, v], m)
        }
    };
    // the climate: the 9 x 9 block
    let (cx, cy) = (u * 8.0, v * 8.0);
    let (ca, cb) = ((cx as usize).min(7), (cy as usize).min(7));
    let (cwx, cwy) = (cx - ca as f64, cy - cb as f64);
    let c_at = |i: usize, j: usize| {
        let word = tile.climate_words[j * 9 + i];
        (
            f64::from(planet_generators::climate::f16_to_f32((word & 0xffff) as u16)),
            f64::from(planet_generators::climate::f16_to_f32((word >> 16) as u16)),
        )
    };
    let (c00, c10, c01, c11) = (c_at(ca, cb), c_at(ca + 1, cb), c_at(ca, cb + 1), c_at(ca + 1, cb + 1));
    let mix = |p: f64, q: f64, r: f64, s: f64| (p * (1.0 - cwx) + q * cwx) * (1.0 - cwy) + (r * (1.0 - cwx) + s * cwx) * cwy;
    TileReads {
        normal,
        // GEN-220: the block holds the temperature at sea level; the fragment takes the lapse of its own height off it (the field's height at the point stands for the fragment's).
        temperature_c: mix(c00.0, c10.0, c01.0, c11.0) - planet_generators::global::lapse_c(field.height(d)),
        precipitation_mm: mix(c00.1, c10.1, c01.1, c11.1),
    }
}

/// The lit value of `reads` at `d` as 8-bit sRGB per channel (a fixed measure of the seam, not the picture's value: no exposure, atmosphere or ambient): the albedo of the look's default table (`AlbedoParams::EARTH`) times the cosine of the normal and a sun 30 degrees above the horizon in the east (`height_m` the
/// height above the water). The seam of SPIKE-157 is the change of this value from one level to the next at one point.
pub fn lit_8bit(d: Vec3, height_m: f64, reads: &TileReads) -> [f64; 3] {
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let up = [d.x, d.y, d.z];
    let east = Vec3::new(-d.y, d.x, 0.0).normalized();
    let sun = Vec3::new(0.5 * d.x + 0.866 * east.x, 0.5 * d.y + 0.866 * east.y, 0.5 * d.z + 0.866 * east.z).normalized();
    let albedo = planet_frame::look::shading::AlbedoParams::EARTH.albedo(
        reads.temperature_c,
        reads.precipitation_mm,
        dot(reads.normal, up).clamp(0.0, 1.0),
        height_m,
    );
    let ndl = dot(reads.normal, [sun.x, sun.y, sun.z]).max(0.0);
    let srgb = |c: f64| {
        let c = c.clamp(0.0, 1.0);
        255.0 * if c <= 0.0031308 { 12.92 * c } else { 1.055 * libm::pow(c, 1.0 / 2.4) - 0.055 }
    };
    albedo.map(|c| srgb(c * ndl))
}

/// The contacts of the plan's nodes with a coarser neighbour: `(fine, coarse)` tile pairs across an edge, the level steps of the plan.
pub fn level_steps(tiles: &[TileId]) -> Vec<(TileId, TileId)> {
    let set: std::collections::BTreeSet<TileId> = tiles.iter().copied().collect();
    let mut pairs = Vec::new();
    for &t in tiles {
        for side in Side::ALL {
            if let Some(coarse) = t.neighbor(&TangentWarp, side).parent().filter(|p| set.contains(p)) {
                pairs.push((t, coarse));
            }
        }
    }
    pairs
}

/// The camera, the LOD parameters and the plan of a pose over the bench's field: what the scene draws, and what a tier-A test reads (CPU only: no height is read beyond the field's own function). The sea of the world
/// is at `sea_level_m`.
pub(crate) fn plan_of_pose(
    o: &Options,
    size: (u32, u32),
    field: &MaterialBench,
    feature: &Feature,
    pose: &Pose,
    sea_level_m: f64,
) -> Result<(Camera, LodParams, TerrainPlan), String> {
    let aspect = f64::from(size.0) / f64::from(size.1);
    let fov = planet_frame::litscenes::FOV_DEG.to_radians();
    let anchor = direction_of(feature.lat_deg, feature.lon_deg);
    let camera = pose_camera(anchor, pose, &|d| field.height_m(d), field.radius_m, sea_level_m, aspect, fov);
    let lod = capture_lod(o, size, field.radius_m, field)?;
    let request = TerrainRequest {
        camera,
        size,
        view: TerrainView::Level,
        lod: lod.clone(),
        face_mapping: TangentWarp.id().to_string(),
        seed: field.seed,
    };
    let plan = planet_frame::plan_terrain_cached(&request, field, &mut SelectionCache::new()).map_err(|e| e.to_string())?;
    Ok((camera, lod, plan))
}

/// `test-render --scene material-bench --poses FILE --out-dir DIR [--size WxH] [--views A,B] [--look FILE] [--no-shadow-march]` (REND-073): one PNG per pose, `DIR/<pose>.png`, `DIR/bench.txt` with the camera, the sun and the plan of
/// each (the nodes by level and the level steps), and `DIR/nodes-<pose>.txt` with every node of the plan (tile, level, the morph interval). Never a measurement.
pub fn run_material_bench(o: &Options, ctx: &GpuContext, out: &mut dyn Write) -> Result<(), String> {
    bench(o, ctx, out, None)
}

// spec: REND-077
/// `test-render --perf --scene material-bench --poses FILE [--size WxH]` (REND-077): the ground baseline over the synthetic bench, the store-free run for repeatable comparisons (the four regions of `worlds/s9-bench-c1` are the
/// gate's world, `--scene ground-baseline`). After the readiness gate each settled pose is timed as the baseline does; no PNG is written.
pub fn perf_material_bench(o: &Options, ctx: &GpuContext, out: &mut dyn Write) -> Result<(), String> {
    let owner_override = crate::stills::baseline_start(o, ctx, out)?;
    let mut rows = Vec::new();
    bench(o, ctx, out, Some(&mut rows))?;
    crate::stills::baseline_report(o, ctx, out, "material-bench", &rows, &owner_override)
}

fn bench(
    o: &Options,
    ctx: &GpuContext,
    out: &mut dyn Write,
    mut baseline: Option<&mut Vec<crate::baselinestats::PoseTimes>>,
) -> Result<(), String> {
    // The ground texture pack of `--ground-pack` (REND-091), loaded once for the run's renderers.
    let gpack = crate::ground_pack(o)?;
    let dir = match (&o.out_dir, baseline.is_some()) {
        (Some(d), _) => d.clone(),
        (None, true) => std::path::PathBuf::new(),
        (None, false) => return Err("material-bench needs --out-dir".into()),
    };
    let file = o.poses.clone().ok_or("material-bench needs --poses FILE")?;
    let text = std::fs::read_to_string(&file).map_err(|e| format!("--poses {}: {e}", file.display()))?;
    let (mut poses, look, level_mask) = read_poses(&text).map_err(|e| format!("--poses {}: {e}", file.display()))?;
    if let Some(names) = &o.views {
        if let Some(bad) = names.iter().find(|n| !poses.iter().any(|(_, p)| &p.name == *n)) {
            let known: Vec<&str> = poses.iter().map(|(_, p)| p.name.as_str()).collect();
            return Err(format!("--views: no pose '{bad}' (the poses: {})", known.join(", ")));
        }
        poses.retain(|(_, p)| names.contains(&p.name));
    }
    // The world is the seed-only one: it names the sea and the look's body, and holds no bake; the heights are the bench's.
    let world = Arc::new(WorldTerrain::of_options(o, crate::skeleton::RADIUS_M)?);
    let radius_m = world.radius_m();
    let field = MaterialBench::new(o.seed, radius_m);
    let size = o.size.unwrap_or((2560, 1440));
    let level_m = world.definition().sea(planet_world_def::BodyId::PLANET).map_err(|e| format!("the sea of the definition: {e}"))?.level_m;
    writeln!(
        out,
        "material-bench: {}: {}x{}, {} poses, field {IMPLEMENTATION_ID} v{VERSION}",
        if baseline.is_some() { "ground baseline" } else { "NOT a measurement (no gate, no timestamps, no log)" },
        size.0,
        size.1,
        poses.len()
    )
    .map_err(err)?;
    if baseline.is_none() {
        std::fs::create_dir_all(&dir).map_err(err)?;
    }
    let mut index = String::from("# pose feature width height eye_lat_deg eye_lon_deg eye_height_m heading_deg pitch_deg sun_local_hours nodes level_min level_max level_steps\n");
    for (feature, pose) in &poses {
        let pose = &Pose { heading_deg: pose.heading_deg.rem_euclid(360.0), ..pose.clone() };
        let (camera, lod, plan) = plan_of_pose(o, size, &field, feature, pose, level_m)?;
        let mut setup = LitSetup::new(o, &world, &lod)?;
        let rig = Rig {
            ctx,
            world: &world,
            field: &field,
            lod: &lod,
            size,
            smoke: true,
            calibrate: false,
            frames: 0,
            cells: o.cells,
            radius_m,
            ground: gpack.as_ref(),
        };
        let tiles: Vec<TileId> = plan.nodes.iter().map(|n| n.tile).collect();
        let mut r = new_renderer(&rig, &setup, camera)?;
        crate::skeleton::upload_missing_meshes(ctx, None, &mut r, &plan, rig.field, radius_m, o.cells)?;
        let (_, eye_lon) = camera.position.0.lat_lon();
        let sun = sun_for(pose.sun_local_hours, eye_lon.to_degrees(), pose.sun_declination_deg);
        let mut march = if o.shadow_march {
            Some(StillShadow::new(ctx, o, &world, rig.field, &mut r, &tiles, radius_m, lod.max_height_m)?)
        } else {
            None
        };
        // The exposure adapts over a few frames of half a second, the first snapping to its target.
        for k in 0..4 {
            let mut lit = setup.plan(&world, rig.field, &plan, WATER_T0 + f64::from(k) * 0.5, 0.5, k == 0)?;
            if let Some(l) = lit.lit.as_mut() {
                l.sun_dir = sun;
                look.apply(l);
                l.view = pose.view.unwrap_or(l.view);
            }
            setup.attach_material(&world, rig.field, &mut lit)?;
            r.render(ctx, &lit, false).map_err(|e| e.to_string())?;
        }
        let mut lit = setup.plan(&world, rig.field, &plan, WATER_T0 + 2.0, 0.5, false)?;
        if let Some(l) = lit.lit.as_mut() {
            l.sun_dir = sun;
            look.apply(l);
            l.view = pose.view.unwrap_or(l.view);
        }
        setup.attach_material(&world, rig.field, &mut lit)?;
        if let Some(m) = &lit.surface_material {
            // The surface material part (REND-080, REND-092): its sea nodes (a lake carries no level) past the uniform's level slots draw no sea.
            let wet = m.node_words.iter().filter(|w| **w & planet_frame::surface_material::NODE_SEA_BIT != 0).count();
            writeln!(out, "{}: surface material part: {wet} sea nodes, {} past the level slots", pose.name, setup.material.dropped)
                .map_err(err)?;
        }
        match march.as_mut() {
            Some(m) => {
                let sun64 = Vec3::new(f64::from(sun[0]), f64::from(sun[1]), f64::from(sun[2]));
                for k in 0..SHADOW_STILL_FRAMES {
                    r.set_shadow_frame(m.frame(&camera, sun64, k));
                    r.render(ctx, &lit, false).map_err(|e| e.to_string())?;
                }
            }
            None => {
                r.render(ctx, &lit, false).map_err(|e| e.to_string())?;
            }
        }
        if let (Some(rows), Some(m)) = (baseline.as_deref_mut(), march.as_mut()) {
            let sun64 = Vec3::new(f64::from(sun[0]), f64::from(sun[1]), f64::from(sun[2]));
            rows.push(crate::stills::measure_baseline(ctx, &mut r, &mut lit, m, &camera, sun64, &pose.name)?);
            continue;
        }
        let mut shot = r.read_color(ctx);
        if level_mask {
            // The same plan on the debug path with the colour of each node's level: the mask of the level boundaries (REND-073). Drawn after the lit frame is read, so the lit picture is the same with and without it.
            r.render(ctx, &plan, false).map_err(|e| e.to_string())?;
            r.read_color(ctx)
                .write_png(&dir.join(format!("{}-levels.png", pose.name)))
                .map_err(|e| format!("writing the level mask of {}: {e}", pose.name))?;
            // The tile mask: the same plan with the colour of each node's level and of the parity of its tile (`x & 1`, `y & 1`: the colour of the level plus 30 times the parity), so that a pair of pixels across a tile edge of one level can be told
            // from one inside a tile, the control of a boundary pair (REND-078): the pixels on both sides of any tile edge straddle a texel line of two texel fields.
            let mut tiled = plan.clone();
            for n in tiled.nodes.iter_mut() {
                let parity = (n.tile.x() & 1) | ((n.tile.y() & 1) << 1);
                n.color = planet_frame::terrain::level_color((u32::from(n.tile.level()) + 30 * parity) as u8);
            }
            r.render(ctx, &tiled, false).map_err(|e| e.to_string())?;
            r.read_color(ctx)
                .write_png(&dir.join(format!("{}-tiles.png", pose.name)))
                .map_err(|e| format!("writing the tile mask of {}: {e}", pose.name))?;
        }
        planet_render::annotate::annotate_with_note(
            &mut shot,
            &pose_label(&camera, &|d| field.height_m(d), radius_m, level_m),
            Some("material-bench: synthetic terrain, not a world"),
        );
        shot.write_png(&dir.join(format!("{}.png", pose.name))).map_err(|e| format!("writing {}: {e}", pose.name))?;
        let steps = level_steps(&tiles);
        let (lo, hi) = (plan.nodes.iter().map(|n| n.level).min().unwrap_or(0), plan.nodes.iter().map(|n| n.level).max().unwrap_or(0));
        let (eye_lat, _) = camera.position.0.lat_lon();
        index += &format!(
            "{} {} {} {} {:.5} {:.5} {:.1} {} {} {} {} {} {} {}\n",
            pose.name,
            feature.name,
            size.0,
            size.1,
            eye_lat.to_degrees(),
            eye_lon.to_degrees(),
            camera.position.0.length() - radius_m,
            pose.heading_deg,
            pose.pitch_deg,
            pose.sun_local_hours,
            plan.nodes.len(),
            lo,
            hi,
            steps.len()
        );
        let mut nodes = String::from("# face level x y morph_start_m morph_end_m\n");
        for n in &plan.nodes {
            nodes +=
                &format!("{} {} {} {} {:.2} {:.2}\n", n.tile.face().0, n.level, n.tile.x(), n.tile.y(), n.morph_start_m, n.morph_end_m);
        }
        std::fs::write(dir.join(format!("nodes-{}.txt", pose.name)), nodes).map_err(err)?;
        writeln!(
            out,
            "{}: {} nodes, levels {lo}..{hi}, {} level steps -> {}",
            pose.name,
            plan.nodes.len(),
            steps.len(),
            dir.join(format!("{}.png", pose.name)).display()
        )
        .map_err(err)?;
    }
    if baseline.is_some() {
        return Ok(());
    }
    std::fs::write(dir.join("bench.txt"), index).map_err(err)?;
    writeln!(out, "wrote {} (one PNG per pose, bench.txt and nodes-<pose>.txt)", dir.display()).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use planet_core::cube::Face;
    use planet_generators::climate::f16_to_f32;
    use planet_generators::global::climate_from_elevation;

    const R: f64 = 6_371_000.0;

    fn bench() -> MaterialBench {
        MaterialBench::new(7, R)
    }

    /// The direction `metres` from `anchor` along the unit tangent `along` (an arc of the sphere).
    fn offset(anchor: Vec3, along: Vec3, metres: f64) -> Vec3 {
        let a = metres / R;
        (anchor * libm::cos(a) + along * libm::sin(a)).normalized()
    }

    fn rng(seed: u64) -> impl FnMut() -> f64 {
        let mut state = seed;
        move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    // spec: REND-073, TEST-213
    #[test]
    fn the_field_is_pure_and_deterministic_and_within_its_bound() {
        let (a, b) = (bench(), bench());
        let mut next = rng(5);
        let mut dirs: Vec<Vec3> = (0..2000).map(|_| direction_of(180.0 * next() - 90.0, 360.0 * next() - 180.0)).collect();
        dirs.extend(FEATURES.iter().map(|f| direction_of(f.lat_deg, f.lon_deg)));
        for d in &dirs {
            assert_eq!(a.height_m(*d).to_bits(), b.height_m(*d).to_bits(), "the height at {d:?} is not a pure function of the direction");
            assert!(a.height_m(*d).abs() <= a.max_abs_height_m(), "the height {} at {d:?} is over max_abs_height_m", a.height_m(*d));
            let (ca, cb) = (a.channels_at(*d), b.channels_at(*d));
            assert_eq!(ca.soil_m.map(f32::to_bits), cb.soil_m.map(f32::to_bits), "the soil depth at {d:?}");
            assert!(
                ca.soil_m.is_some() && ca.area_log2_cells.is_some() && ca.fill_m.is_some() && ca.erosion_m.is_some(),
                "every channel is present at {d:?}"
            );
        }
        // The plain is the plain away from every feature (100 km): a grid of the planet, with the great circles through the poles of every anchor included.
        let anchors: Vec<Vec3> = FEATURES.iter().map(|f| direction_of(f.lat_deg, f.lon_deg)).collect();
        for lat in (-90..=90).step_by(5) {
            for lon in (-180..180).step_by(5) {
                let d = direction_of(f64::from(lat), f64::from(lon));
                if anchors.iter().all(|a| (d - *a).length() * R > 100_000.0) {
                    assert_eq!(a.height_m(d), BASE_M, "the plain at latitude {lat}, longitude {lon} is not flat");
                }
            }
        }
        for (lat, lon) in [(0.0, -80.0), (89.0, 100.0), (30.0, -80.0), (-35.0, -80.0), (-35.0, 100.0)] {
            assert_eq!(a.height_m(direction_of(lat, lon)), BASE_M, "the ramp is local: latitude {lat}, longitude {lon}");
        }
    }

    // spec: REND-073, TEST-213
    #[test]
    fn the_channels_have_no_seam_at_the_antimeridian() {
        let b = bench();
        let eps = 1e-9;
        for lat in [-40.0, 0.0, 20.0, 35.0, 70.0] {
            let (w, e) = (b.channels_at(direction_of(lat, 180.0 - eps)), b.channels_at(direction_of(lat, -180.0 + eps)));
            let pairs = [(w.soil_m, e.soil_m), (w.fill_m, e.fill_m), (w.erosion_m, e.erosion_m), (w.area_log2_cells, e.area_log2_cells)];
            for (k, (x, y)) in pairs.iter().enumerate() {
                let (x, y) = (x.unwrap(), y.unwrap());
                assert!((x - y).abs() < 1e-3, "channel {k} at latitude {lat}: {x} west of the antimeridian, {y} east of it");
            }
        }
    }

    // spec: REND-073, TEST-213
    #[test]
    fn the_pad_is_flat_inside_its_radius_and_falls_to_the_plain_outside_its_skirt() {
        let b = bench();
        let pad = direction_of(FEATURES[0].lat_deg, FEATURES[0].lon_deg);
        let (north, east) = MaterialBench::frame(pad);
        for along in [north, east] {
            for m in [0.0, 300.0, 1000.0, 1900.0] {
                for sign in [1.0, -1.0] {
                    let h = b.height_m(offset(pad, along, sign * m));
                    assert!((h - (BASE_M + PAD_HEIGHT_M)).abs() < 1e-6, "the pad at {m} m is {h} m, not {} m", BASE_M + PAD_HEIGHT_M);
                }
            }
            let outside = b.height_m(offset(pad, along, PAD_RADIUS_M + PAD_SKIRT_M + 50.0));
            assert!((outside - BASE_M).abs() < 1e-6, "outside the skirt the plain is {outside} m");
        }
    }

    // spec: REND-073, TEST-213
    #[test]
    fn the_cone_has_a_constant_slope_between_its_apex_and_its_foot() {
        let b = bench();
        let cone = direction_of(FEATURES[1].lat_deg, FEATURES[1].lon_deg);
        let (north, _) = MaterialBench::frame(cone);
        let want = CONE_HEIGHT_M / (CONE_RADIUS_M - CONE_APEX_M + 4.0);
        let mut r = 1200.0;
        while r <= 2800.0 {
            let slope = (b.height_m(offset(cone, north, r - 5.0)) - b.height_m(offset(cone, north, r + 5.0))) / 10.0;
            assert!((slope / want - 1.0).abs() < 0.01, "the slope of the cone at {r} m is {slope}, not {want} within 1 %");
            r += 100.0;
        }
        let top = b.height_m(cone);
        assert!(top > BASE_M + 0.95 * CONE_HEIGHT_M && top <= BASE_M + CONE_HEIGHT_M, "the apex stands at {top} m");
        assert!(b.height_m(offset(cone, north, CONE_RADIUS_M + 100.0)) == BASE_M, "the plain starts at the foot");
    }

    // spec: REND-073, TEST-213
    #[test]
    fn the_ridge_is_symmetric_across_the_face_edge_and_stands_on_it() {
        let b = bench();
        let anchor = direction_of(FEATURES[2].lat_deg, FEATURES[2].lon_deg);
        assert!((anchor.x - anchor.y).abs() < 1e-12, "the anchor of cube-edge is on the plane x = y");
        let (north, east) = MaterialBench::frame(anchor);
        assert!(b.height_m(anchor) > BASE_M + EDGE_HEIGHT_M - 1e-6, "the crest stands {} m", b.height_m(anchor));
        let mut faces = std::collections::BTreeSet::new();
        for along in [0.0, 1500.0, -2500.0] {
            let at = offset(anchor, north, along);
            for e in [200.0, 700.0, 1500.0, 2500.0] {
                let p = offset(at, east, e);
                // The mirror of a direction across the plane x = y swaps x and y: the height is the same bit for bit.
                let mirror = Vec3::new(p.y, p.x, p.z);
                assert_eq!(b.height_m(p).to_bits(), b.height_m(mirror).to_bits(), "the ridge {e} m east and its mirror");
                faces.insert(planet_core::TileId::from_direction(&TangentWarp, p, 6).face().0);
                faces.insert(planet_core::TileId::from_direction(&TangentWarp, mirror, 6).face().0);
            }
        }
        assert!(faces.len() >= 2, "the ridge crosses an edge of the tile grid: the points are on faces {faces:?}");
        let _ = Face(0);
    }

    // spec: REND-073, TEST-213
    #[test]
    fn the_ramp_passes_the_snowline_and_its_climate_and_channels_vary_along_it() {
        let b = bench();
        let ramp = direction_of(FEATURES[3].lat_deg, FEATURES[3].lon_deg);
        let (north, _) = MaterialBench::frame(ramp);
        let temperature = |s: f64| {
            let d = offset(ramp, north, s);
            let h = b.height_m(d);
            (h, f64::from(climate_from_elevation(b.seed, d, h, 0.0).0))
        };
        let (foot_h, foot_t) = temperature(-RAMP_LENGTH_M * 0.5 - 1000.0);
        let (top_h, top_t) = temperature(RAMP_LENGTH_M * 0.5 + 1000.0);
        assert!(
            (foot_h - BASE_M).abs() < 1.0 && (top_h - (BASE_M + RAMP_HEIGHT_M)).abs() < 1.0,
            "the ramp rises from {foot_h} to {top_h} m"
        );
        // The look's snow band (AlbedoParams::EARTH): the foot is snow-free, the top is under full snow, and the ramp spends a good part of its length in the band.
        let table = planet_frame::look::shading::AlbedoParams::EARTH;
        assert!(foot_t > table.snow_c_none, "the foot is {foot_t} C, over the snow's upper edge {}", table.snow_c_none);
        assert!(top_t < table.snow_c_full, "the top is {top_t} C, under the snow's lower edge {}", table.snow_c_full);
        let in_band = (0..=400)
            .map(|k| temperature(-RAMP_LENGTH_M * 0.5 + RAMP_LENGTH_M * f64::from(k) / 400.0).1)
            .filter(|t| (table.snow_c_full..=table.snow_c_none).contains(t))
            .count();
        assert!(in_band >= 10, "only {in_band} of 401 points of the ramp are in the snow band: it is crossed too fast to be seen");
        // The temperature of the tile that holds the ramp is not uniform (GEN-021): the block holds the temperature at sea level (GEN-220), the fragment's lapse with the ramp's height makes it vary, and so do the channels.
        let tile = planet_core::TileId::from_direction(&TangentWarp, ramp, 8);
        let texture = b.climate(&TangentWarp, tile);
        let degrees: Vec<f32> = (0..81)
            .map(|k| {
                let d = tile.sample_direction(&TangentWarp, 8, (k % 9) as u32, (k / 9) as u32);
                f16_to_f32(texture.temperature[k]) - planet_generators::global::lapse_c(b.height_m(d)) as f32
            })
            .collect();
        let (lo, hi) = degrees.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &t| (lo.min(t), hi.max(t)));
        assert!(hi - lo > 5.0, "the temperature over the ramp tile spans {lo}..{hi} C: not uniform enough to show a level's shift");
        // The deposited depth varies east-west and the drainage area north-south (the field's doc): along the ramp the area and the patches vary, across it the soil.
        let (_, east) = MaterialBench::frame(ramp);
        let distinct = |f: &dyn Fn(Vec3) -> f32, along: Vec3| -> usize {
            (0..200).map(|k| f(offset(ramp, along, f64::from(k) * 200.0)).to_bits()).collect::<std::collections::BTreeSet<u32>>().len()
        };
        assert!(distinct(&|d| b.channels_at(d).area_log2_cells.unwrap(), north) > 20, "the drainage area varies along the ramp");
        assert!(distinct(&|d| b.channels_at(d).fill_m.unwrap(), north) > 5, "the fill depth varies along the ramp");
        assert!(distinct(&|d| b.channels_at(d).soil_m.unwrap(), east) > 20, "the soil depth varies across the ramp");
    }

    // spec: REND-073, TEST-213
    #[test]
    fn the_committed_poses_file_parses_and_names_only_features_of_the_bench() {
        let text = include_str!("../../../docs/tools/poses/material-bench.toml");
        let (poses, _look, _) = read_poses(text).expect("the committed poses file parses");
        for f in FEATURES {
            assert!(poses.iter().any(|(g, _)| g.name == f.name), "no pose looks at the feature {}", f.name);
        }
        for (f, p) in &poses {
            assert!(feature(f.name).is_some(), "pose {} names {}", p.name, f.name);
        }
        let names: std::collections::BTreeSet<&str> = poses.iter().map(|(_, p)| p.name.as_str()).collect();
        assert_eq!(names.len(), poses.len(), "pose names are unique");
    }

    // spec: REND-073, TEST-213
    #[test]
    fn a_pose_without_a_feature_or_with_an_unknown_one_is_refused_naming_the_features() {
        let no_feature = "[[pose]]\nname = \"a\"\naltitude_m = 10.0\nback_m = 0.0\nheading_deg = 0.0\npitch_deg = 0.0\nsun_local_hours = 12.0\nsun_declination_deg = 0.0\n";
        let err = read_poses(no_feature).expect_err("a pose with no feature is refused");
        assert!(err.contains("'feature' is missing") && err.contains("lod-step"), "the message names the key and the features: {err}");
        let unknown = no_feature.replace("name = \"a\"", "feature = \"mountain\"\nname = \"a\"");
        let err = read_poses(&unknown).expect_err("an unknown feature is refused");
        assert!(err.contains("mountain") && err.contains("cube-edge"), "the message names the feature and the features that exist: {err}");
        let twice = format!("{}{}", unknown.replace("mountain", "pad"), unknown.replace("mountain", "cone"));
        let err = read_poses(&twice).expect_err("a pose name given twice is refused");
        assert!(err.contains("given twice"), "{err}");
    }

    // spec: REND-073, TEST-213
    #[test]
    fn a_level_step_is_a_fine_tile_beside_a_coarser_node_and_a_uniform_plan_has_none() {
        let tile = |level, x, y| planet_core::TileId::new(Face(0), level, x, y).expect("a tile of the face");
        let fine = tile(3, 2, 2);
        let beside = fine.neighbor(&TangentWarp, Side::ALL[0]);
        let coarse = beside.parent().expect("a parent");
        let steps = level_steps(&[fine, coarse]);
        assert!(steps.contains(&(fine, coarse)), "the fine tile and the coarse tile that holds its neighbour are a level step: {steps:?}");
        assert!(level_steps(&[fine, beside]).is_empty(), "two tiles of one level have no level step between them");
        assert!(level_steps(&[]).is_empty());
    }

    /// The point at the angle `r` from `centre` on the bearing `t`.
    fn around(centre: Vec3, t: f64, r: f64) -> Vec3 {
        let a = if centre.x.abs() < 0.9 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
        let e1 = (a - centre * centre.dot(a)).normalized();
        let e2 = centre.cross(e1);
        (centre * libm::cos(r) + (e1 * libm::cos(t) + e2 * libm::sin(t)) * libm::sin(r)).normalized()
    }

    // spec: REND-073, TEST-213
    #[test]
    fn the_height_bounds_are_sound_and_monotone_over_caps_on_and_beside_every_feature() {
        let b = bench();
        let mut next = rng(11);
        let mut caps = 0;
        for f in FEATURES {
            let anchor = direction_of(f.lat_deg, f.lon_deg);
            for _ in 0..150 {
                // A cap whose centre is up to 60 km from the feature and whose radius runs from a metre to 60 km, and a cap inside it.
                let centre = around(anchor, std::f64::consts::TAU * next(), 60_000.0 / R * next());
                let alpha = (1.0 + 60_000.0 * next() * next()) / R;
                let (lo, hi) = b.height_bounds(centre, alpha);
                assert!(lo <= hi, "the bounds of a cap are ordered: {lo} .. {hi}");
                for _ in 0..40 {
                    let d = around(centre, std::f64::consts::TAU * next(), alpha * next());
                    let h = b.height_m(d);
                    assert!(
                        lo <= h && h <= hi,
                        "the height {h} m at {d:?} is outside the bounds {lo} .. {hi} of its cap ({} m round {})",
                        alpha * R,
                        f.name
                    );
                }
                // A cap inside the cap: the angle between the centres plus its radius is at most the outer radius.
                let inner_alpha = alpha * 0.5 * next();
                let inner = around(centre, std::f64::consts::TAU * next(), (alpha - inner_alpha) * next());
                let (ilo, ihi) = b.height_bounds(inner, inner_alpha);
                assert!(
                    ilo >= lo - planet_generators::height::MONOTONE_SLACK_M && ihi <= hi + planet_generators::height::MONOTONE_SLACK_M,
                    "the bounds of the inner cap {ilo} .. {ihi} are not inside those of the outer cap {lo} .. {hi}"
                );
                caps += 1;
            }
        }
        assert!(b.bounds_monotone() && caps == 150 * FEATURES.len());
        // The bounds are local: a cap of 10 m on the plain far from every feature is exactly the plain, so the plan refines there.
        let (lo, hi) = b.height_bounds(direction_of(-60.0, -80.0), 10.0 / R);
        assert!(hi - lo < 1e-4, "a cap on the plain has bounds {lo} .. {hi}");
    }

    /// The plan of each pose of the committed file at the size and the tolerance of a default run at 1440p.
    fn plans() -> Vec<(String, f64, u8, u8, usize)> {
        let text = include_str!("../../../docs/tools/poses/material-bench.toml");
        let (poses, _, _) = read_poses(text).expect("the committed poses file parses");
        let o = crate::parse_args(&["test-render".to_string()]).expect("default options");
        poses
            .iter()
            .map(|(feature, pose)| {
                let (_, _, plan) = plan_of_pose(&o, (2560, 1440), &bench(), feature, pose, 0.0).expect("the pose plans");
                let tiles: Vec<TileId> = plan.nodes.iter().map(|n| n.tile).collect();
                let (lo, hi) = (tiles.iter().map(|t| t.level()).min().unwrap(), tiles.iter().map(|t| t.level()).max().unwrap());
                (pose.name.clone(), pose.altitude_m, lo, hi, level_steps(&tiles).len())
            })
            .collect()
    }

    // spec: REND-073, TEST-213
    #[test]
    fn the_plan_of_each_pose_refines_to_the_ground_it_looks_at_and_has_level_steps() {
        for (name, altitude, lo, hi, steps) in plans() {
            eprintln!("{name}: altitude {altitude} m, levels {lo}..{hi}, {steps} level steps");
            // A cell of the finest tile near the eye is at most the tolerance (6 px) wide on the screen: at 1440p, 60 degrees, a cell of `s` metres at the distance `d` covers `s / d x 1247` px, so
            // at the eye's height `d` the finest spacing is under `d x 6 / 1247`: for an eye of 1.8 m to 6 km the finest level is at least 13 (spacing 38 m; 9.5 m at level 15).
            assert!(hi >= 13, "{name}: the finest level of the plan is {hi}: the plan is limited by a bound, not by the view");
            assert!(steps > 0, "{name}: the plan has no level step");
            assert!(hi > lo, "{name}: the plan holds one level");
        }
    }

    /// The points of a ramp feature the level seam is read at: 90 along the ramp (22 km either side of its anchor), alternately on its axis and 8 km east of it.
    fn ramp_points(name: &str) -> Vec<Vec3> {
        let f = feature(name).expect("a feature of the bench");
        let anchor = direction_of(f.lat_deg, f.lon_deg);
        let (north, east) = MaterialBench::frame(anchor);
        (0..90)
            .map(|k| {
                offset(offset(anchor, north, -22_000.0 + 44_000.0 * f64::from(k) / 89.0), east, if k % 2 == 0 { 0.0 } else { 8_000.0 })
            })
            .collect()
    }

    /// The change of the lit value (8 bits) of each point from level `level` to `level + 1`.
    fn seam_deltas(b: &MaterialBench, name: &str, level: u8) -> Vec<f64> {
        ramp_points(name)
            .iter()
            .map(|d| {
                let h = b.height_m(*d);
                let (x, y) = (lit_8bit(*d, h, &tile_reads(b, *d, level, 32, R)), lit_8bit(*d, h, &tile_reads(b, *d, level + 1, 32, R)));
                (0..3).map(|k| (x[k] - y[k]).abs()).fold(0.0, f64::max)
            })
            .collect()
    }

    // spec: REND-073, TEST-213
    #[test]
    fn the_twin_of_the_shader_reads_is_exact_at_the_texels_of_a_tile() {
        let b = bench();
        let map = &TangentWarp;
        let anchor = direction_of(FEATURES[4].lat_deg, FEATURES[4].lon_deg);
        let id = TileId::from_direction(map, anchor, 12);
        let tile = planet_generators::compact::compact_tile_field(&b, map, id, 32, R);
        for (i, j) in [(0usize, 0usize), (7, 5), (16, 16), (31, 2), (32, 32)] {
            let d = id.sample_direction(map, 32, i as u32, j as u32);
            let reads = tile_reads(&b, d, 12, 32, R);
            let n = planet_generators::compact::oct_decode(planet_generators::compact::unpack_normal(tile.texels[j * 33 + i][1]));
            for (k, want) in n.iter().enumerate() {
                assert!(
                    (reads.normal[k] - f64::from(*want)).abs() < 1e-5,
                    "the normal at texel ({i}, {j}) differs on axis {k}: {} against {}",
                    reads.normal[k],
                    want
                );
            }
        }
        for (i, j) in [(0usize, 0usize), (3, 5), (4, 4), (7, 1), (8, 8)] {
            let d = id.sample_direction(map, 32, 4 * i as u32, 4 * j as u32);
            let reads = tile_reads(&b, d, 12, 32, R);
            let word = tile.climate_words[j * 9 + i];
            // The twin takes the lapse of the field's height at the point off the block's sea-level temperature (GEN-220).
            let (want_t, want_p) = (
                f64::from(f16_to_f32((word & 0xffff) as u16)) - planet_generators::global::lapse_c(b.height_m(d)),
                f64::from(f16_to_f32((word >> 16) as u16)),
            );
            assert!(
                (reads.temperature_c - want_t).abs() < 1e-3 && (reads.precipitation_mm - want_p).abs() < 1e-2,
                "the climate at texel ({i}, {j}): {} C, {} mm against {want_t} C, {want_p} mm",
                reads.temperature_c,
                reads.precipitation_mm
            );
        }
    }

    // spec: REND-073, TEST-213
    #[test]
    fn the_smooth_ramp_shows_no_level_seam_and_the_rough_ramp_shows_it_at_the_levels_of_its_relief() {
        let b = bench();
        // Declared before the numbers (SPIKE-157): a smooth surface has the same normal at every scale, so no point of `lod-step` changes by 2/255 or more from one level to the next, at any level pair from 9 to 19;
        // the rough ramp has waves from 2 km to 16 m, where a level's normals hold less than the next level's, and at least a tenth of its points change by more than 2/255 at the pairs 12-13, 13-14 and 14-15 (the pictures
        // of SPIKE-157 show 20 to 39 % of the boundary pixel pairs). This is the baseline the fix of O2 turns round: the rough bar becomes "none over 2/255" in the spec of that change.
        for level in 9..=19 {
            let worst = seam_deltas(&b, "lod-step", level).into_iter().fold(0.0, f64::max);
            assert!(worst < 2.0, "lod-step, levels {level} to {}: a point changes by {worst}/255", level + 1);
        }
        for level in 12..=14 {
            let d = seam_deltas(&b, "lod-step-rough", level);
            let share = d.iter().filter(|v| **v > 2.0).count() as f64 / d.len() as f64;
            eprintln!("lod-step-rough levels {level} to {}: {:.1} % over 2/255", level + 1, 100.0 * share);
            assert!(
                share >= 0.10,
                "lod-step-rough, levels {level} to {}: only {:.1} % of the points change by more than 2/255",
                level + 1,
                100.0 * share
            );
        }
    }

    // spec: REND-078, TEST-213, TEST-219
    #[test]
    fn the_rough_ramp_shows_no_level_seam_where_the_fine_tile_is_at_the_end_of_its_morph() {
        // Declared before the numbers (REND-078, bound A): the fine tile read at m = 1 and the coarse tile read at the same point differ in the lit measure by under 1/255 at every point, at every pair from
        // 9-10 to 18-19 on the rough ramp (and on the smooth one); the share over 2/255 is 0. The fine tile's block is the coarse tile's own words, so the difference is the f64 and f32 decodes of one word: far under it.
        let b = bench();
        let mut worst = 0.0f64;
        for name in ["lod-step-rough", "lod-step"] {
            for level in 9..=18 {
                for d in ramp_points(name) {
                    let h = b.height_m(d);
                    // One climate for both sides, the coarse tile's (SPIKE-158): the climate at the levels is E3's, so that only the normal differs.
                    let coarse_reads = tile_reads(&b, d, level, 32, R);
                    let coarse = lit_8bit(d, h, &coarse_reads);
                    let fine =
                        lit_8bit(d, h, &TileReads { normal: tile_reads_morphed(&b, d, level + 1, 32, R, 1.0).normal, ..coarse_reads });
                    let delta = (0..3).map(|k| (coarse[k] - fine[k]).abs()).fold(0.0, f64::max);
                    worst = worst.max(delta);
                    assert!(delta < 1.0, "{name}, levels {level} to {}: a point changes by {delta}/255 at the end of the morph", level + 1);
                }
            }
        }
        eprintln!("the rough and smooth ramps at the end of the morph: worst change {worst:.3e}/255 over pairs 9-10 to 18-19");
    }

    // spec: REND-073, TEST-213
    #[test]
    fn the_rough_ramp_holds_its_waves_within_their_amplitude_and_slope_and_the_smooth_ramp_none() {
        let b = bench();
        let f = &FEATURES[4];
        let anchor = direction_of(f.lat_deg, f.lon_deg);
        let (north, east) = MaterialBench::frame(anchor);
        let (mut worst, mut slopes) = (0.0f64, Vec::new());
        for k in 0..4000 {
            let (s, e) = (-20_000.0 + 40_000.0 * f64::from(k) / 3999.0, if k % 2 == 0 { 0.0 } else { 6_000.0 });
            let d = offset(offset(anchor, north, s), east, e);
            let waves = b.ramp_height_m(d, f, true) - b.ramp_height_m(d, f, false);
            worst = worst.max(waves.abs());
            let step = offset(offset(anchor, north, s + 1.0), east, e);
            slopes.push((b.ramp_height_m(step, f, true) - b.ramp_height_m(step, f, false) - waves).abs());
        }
        assert!(worst <= ROUGH_MAX_M && worst > 0.4 * ROUGH_MAX_M, "the waves reach {worst} m: over {ROUGH_MAX_M} m or hardly any");
        // the slope of the waves per metre: the sum of eight octaves of 2 pi x 0.012 each, a root mean square of about 0.15 (a window of 5 to 40 % of a degree)
        let rms = libm::sqrt(slopes.iter().map(|s| s * s).sum::<f64>() / slopes.len() as f64);
        assert!((0.05..0.4).contains(&rms), "the rms slope of the waves is {rms}");
        // `lod-step` has no waves: at its anchor it stands half way up its ramp, exactly
        let smooth = b.height_m(direction_of(FEATURES[3].lat_deg, FEATURES[3].lon_deg));
        assert!((smooth - (BASE_M + 0.5 * RAMP_HEIGHT_M)).abs() < 1e-6, "lod-step at its anchor stands at {smooth} m");
    }

    // spec: REND-073, TEST-213
    #[test]
    fn the_level_mask_key_is_read_as_true_false_or_absent_and_refused_otherwise() {
        let pose = "[[pose]]
feature = \"pad\"
name = \"a\"
altitude_m = 10.0
back_m = 0.0
heading_deg = 0.0
pitch_deg = 0.0
sun_local_hours = 12.0
sun_declination_deg = 0.0
";
        assert!(!read_poses(pose).expect("absent").2);
        assert!(
            read_poses(&format!(
                "level_mask = true
{pose}"
            ))
            .expect("true")
            .2
        );
        assert!(
            !read_poses(&format!(
                "level_mask = false
{pose}"
            ))
            .expect("false")
            .2
        );
        let err = read_poses(&format!(
            "level_mask = \"yes\"
{pose}"
        ))
        .expect_err("a string is refused");
        assert!(err.contains("level_mask"), "{err}");
    }

    /// The knee fixture of GEN-220 (S-GroundTex-2 E3): a coast at (35 N, 100 E) from which the ground rises to the north at 1 : 1 to 300 m and stays there, so its height crosses 100 to 300 m over 200 m of ground, where the lapse
    /// (6.5 K a km) cools by 3 K in 100 m. The height is the one of the point's offset to the north (metres) of the coast.
    const KNEE_AT: (f64, f64) = (35.0, 100.0);
    const KNEE_TOP_M: f64 = 300.0;

    fn knee_height_m(d: Vec3) -> f64 {
        let anchor = direction_of(KNEE_AT.0, KNEE_AT.1);
        let (north, _) = MaterialBench::frame(anchor);
        ((d - anchor).dot(north) * R).clamp(0.0, KNEE_TOP_M)
    }

    /// The position along the knee fixture (metres north of the coast) where the temperature of the climate of the tiles of `level` crosses `target`: found by bisection over the window `lo` to `hi`, over a field of the seed `seed`.
    /// `lapsed` is the construction before GEN-220 (the block made with the field's heights, no lapse at the query); otherwise the block holds T0 and the query takes the lapse of the field's height at the point.
    fn iso_line_m(
        seed: u64,
        level: u8,
        target: f64,
        lapsed: bool,
        (lo, hi): (f64, f64),
        cache: &mut std::collections::HashMap<(u8, bool, TileId), planet_generators::climate::ClimateTexture>,
    ) -> f64 {
        let map = &TangentWarp;
        let anchor = direction_of(KNEE_AT.0, KNEE_AT.1);
        let (north, _) = MaterialBench::frame(anchor);
        let mut temperature = |s: f64| -> f64 {
            let d = offset(anchor, north, s);
            let id = TileId::from_direction(map, d, level);
            let block = cache.entry((level, lapsed, id)).or_insert_with(|| {
                if lapsed {
                    let (mut t, mut p) = ([0f32; 81], [0f32; 81]);
                    for j in 0..9 {
                        for i in 0..9 {
                            let q = id.sample_direction(map, 8, i as u32, j as u32);
                            (t[j * 9 + i], p[j * 9 + i]) = climate_from_elevation(seed, q, knee_height_m(q), 0.0);
                        }
                    }
                    planet_generators::climate::ClimateTexture::from_f32(&t, &p)
                } else {
                    planet_generators::climate::height_climate(seed, map, id)
                }
            });
            let (_, fs, ft) = planet_core::cube::direction_to_face(map, d);
            let (s0, s1, t0, t1) = id.bounds();
            let (u, v) = (((fs - s0) / (s1 - s0)).clamp(0.0, 1.0) as f32, ((ft - t0) / (t1 - t0)).clamp(0.0, 1.0) as f32);
            if lapsed {
                f64::from(block.sample(u, v).0)
            } else {
                f64::from(block.sample_at(u, v, knee_height_m(d)).0)
            }
        };
        let (mut lo, mut hi) = (lo, hi);
        assert!(
            temperature(lo) > target && temperature(hi) < target,
            "the temperature {target} is inside the search window at level {level}"
        );
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if temperature(mid) > target {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    }

    // spec: GEN-220, TEST-220
    #[test]
    fn the_iso_lines_of_the_temperature_stay_within_five_metres_from_level_to_level_on_the_knee_fixture() {
        // Declared before the numbers (GEN-220; S-GroundTex-2 E3): on the knee fixture (the ground rising 1 : 1 from the datum to 300 m, so its height crosses 100 to 300 m over 200 m of ground), the iso-line of a
        // temperature found from the tiles of a level moves by less than BOUND_M from the one found from the next level, for every level pair from 8 to 17; the construction before the change (the block made with the
        // field's heights) moves by more than OLD_AT_LEAST_M at least once, so the bound is not vacuous. The block's f16 temperatures step by at most 0.0156 K (GEN-021): on this slope (6.5 K a km) that is 2.4 m of
        // ground, two levels' roundings 4.8 m at the worst: the bound holds where the lapse is steep, and could not on a gentle slope (the `lod-step` ramp's 0.4 K a km, where the same rounding moves an iso-line by up to 8 m), which is the quantisation of the block, not the knee.
        const BOUND_M: f64 = 5.0;
        const OLD_AT_LEAST_M: f64 = 50.0;
        let seed = 7;
        let mut cache = std::collections::HashMap::new();
        // The temperatures: those at five points of the knee, 120 to 280 m north of the coast.
        let anchor = direction_of(KNEE_AT.0, KNEE_AT.1);
        let (north, _) = MaterialBench::frame(anchor);
        let targets: Vec<f64> = [120.0, 160.0, 200.0, 240.0, 280.0]
            .iter()
            .map(|s| {
                let d = offset(anchor, north, *s);
                planet_generators::global::temperature_c(seed, d, knee_height_m(d))
            })
            .collect();
        let window = (20.0, 320.0);
        let (mut worst_new, mut worst_old) = (0.0f64, 0.0f64);
        for level in 8..17u8 {
            for (k, target) in targets.iter().enumerate() {
                let new = (iso_line_m(seed, level, *target, false, window, &mut cache)
                    - iso_line_m(seed, level + 1, *target, false, window, &mut cache))
                .abs();
                // The coarse blocks of the old construction smear the knee over kilometres: its iso-line lies outside the window the new one keeps to.
                let wide = (-8_000.0, 8_000.0);
                let old = (iso_line_m(seed, level, *target, true, wide, &mut cache)
                    - iso_line_m(seed, level + 1, *target, true, wide, &mut cache))
                .abs();
                println!("levels {level}-{}: temperature {k}: now {new:.2} m, before {old:.2} m", level + 1);
                worst_new = worst_new.max(new);
                worst_old = worst_old.max(old);
            }
        }
        println!("worst: now {worst_new:.2} m, before {worst_old:.2} m");
        assert!(worst_new < BOUND_M, "an iso-line moves by {worst_new} m from one level to the next (bound {BOUND_M})");
        assert!(
            worst_old > OLD_AT_LEAST_M,
            "the construction before the change moves an iso-line by only {worst_old} m: the case does not separate the two"
        );
    }
}
