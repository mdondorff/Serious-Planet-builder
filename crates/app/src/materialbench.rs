//! `test-render --scene material-bench` (REND-073, S-GroundTex-1 E1): the ground shading on synthetic terrain, through the production tile, lit and atmosphere path, with no bake and no world.
//!
//! The field is [`MaterialBench`]: a plain at [`BASE_M`] with four features at fixed places ([`FEATURES`]): a flat pad, a cone, a ridge across a cube edge and a long ramp (`lod-step`) whose heights cross the snowline;
//! every height, climate texel and driver texel is a pure function of the direction. The poses file is the one of `capture-stills` (TEST-050) with one more key in a `[[pose]]`: `feature` names the feature the pose looks at, in
//! place of the `[place]` table. A tool beside the harness, never a measurement.

use crate::litperf::{capture_lod, new_renderer, request, LitSetup, Rig, WATER_T0};
use crate::stills::{direction_of, parse_look, parse_pose, pose_camera, pose_label, sun_for, Pose, StillShadow, SHADOW_STILL_FRAMES};
use crate::worldfield::WorldTerrain;
use crate::{err, Options};
use planet_core::cube::{FaceMapping, TangentWarp};
use planet_core::{smoothstep, Side, TileId, Vec3};
use planet_frame::SelectionCache;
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
/// rising to the north over [`RAMP_LENGTH_M`] that crosses the snowline and the lapse edge of the climate, with a width of [`RAMP_WIDTH_M`]; the camera poses put a level boundary of the plan on it.
pub const FEATURES: [Feature; 4] = [
    Feature { name: "pad", lat_deg: 20.0, lon_deg: 10.0 },
    Feature { name: "cone", lat_deg: 20.0, lon_deg: 14.0 },
    Feature { name: "cube-edge", lat_deg: 0.0, lon_deg: 45.0 },
    Feature { name: "lod-step", lat_deg: 35.0, lon_deg: 100.0 },
];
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
        // ramp: a smooth rise to the north, a window across
        let ramp = Self::anchor(&FEATURES[3]);
        let (north, east) = Self::frame(ramp);
        let (s, e) = ((d - ramp).dot(north) * r, (d - ramp).dot(east) * r);
        let across = 1.0 - smoothstep(RAMP_WIDTH_M * 0.5, RAMP_WIDTH_M, e.abs());
        h += RAMP_HEIGHT_M * smoothstep(-RAMP_LENGTH_M * 0.5, RAMP_LENGTH_M * 0.5, s) * across;
        h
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
        let wave = |v: f64, period: f64| 0.5 + 0.5 * libm::sin(tau * v / period);
        let patch = libm::sin(tau * x / 9000.0) * libm::sin(tau * y / 9000.0);
        ChannelSample {
            soil_m: Some((0.2 + 3.8 * wave(x, 20_000.0)) as f32),
            area_log2_cells: Some((10.0 * wave(y, 30_000.0)) as f32),
            fill_m: Some((3.0 * patch.max(0.0)) as f32),
            erosion_m: Some((2.0 * (-patch).max(0.0)) as f32),
        }
    }
}

/// Names the implementation in the keys of the bench's tiles.
pub const IMPLEMENTATION_ID: &str = "material-bench";
/// Bumped with every change of the bench's output.
pub const VERSION: u32 = 1;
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
        BASE_M + PAD_HEIGHT_M + CONE_HEIGHT_M + EDGE_HEIGHT_M + RAMP_HEIGHT_M
    }
    fn driver_channels(&self, dirs: &[Vec3]) -> Option<Vec<ChannelSample>> {
        Some(dirs.iter().map(|&d| self.channels_at(d)).collect())
    }
    fn climate(&self, map: &dyn FaceMapping, id: TileId) -> ClimateTexture {
        planet_generators::climate::height_climate(self.seed, map, id, &|d| self.height_m(d))
    }
    fn climate_version_word(&self) -> u64 {
        planet_core::hash::mix64(
            planet_generators::climate::analytic_version_word() ^ planet_generators::drivers::channel_word(CHANNEL_IDENTITY),
        )
    }
}

/// The poses of a bench poses file: each `[[pose]]` names its `feature` (a key `capture-stills` does not know; a pose without one is refused) and is otherwise a `capture-stills` pose, anchored at the feature; the file's `[look]` is
/// the look override of the run.
fn read_poses(text: &str) -> Result<(Vec<(Feature, Pose)>, crate::stills::LookOverride), String> {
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
    Ok((poses, parse_look(&root)?))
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

/// `test-render --scene material-bench --poses FILE --out-dir DIR [--size WxH] [--views A,B] [--look FILE] [--no-shadow-march]` (REND-073): one PNG per pose, `DIR/<pose>.png`, `DIR/bench.txt` with the camera, the sun and the plan of
/// each (the nodes by level and the level steps), and `DIR/nodes-<pose>.txt` with every node of the plan (tile, level, the morph interval). Never a measurement.
pub fn run_material_bench(o: &Options, ctx: &GpuContext, out: &mut dyn Write) -> Result<(), String> {
    let dir = o.out_dir.clone().ok_or("material-bench needs --out-dir")?;
    let file = o.poses.clone().ok_or("material-bench needs --poses FILE")?;
    let text = std::fs::read_to_string(&file).map_err(|e| format!("--poses {}: {e}", file.display()))?;
    let (mut poses, look) = read_poses(&text).map_err(|e| format!("--poses {}: {e}", file.display()))?;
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
    let aspect = f64::from(size.0) / f64::from(size.1);
    let level_m = world.definition().sea(planet_world_def::BodyId::PLANET).map_err(|e| format!("the sea of the definition: {e}"))?.level_m;
    writeln!(
        out,
        "material-bench: NOT a measurement (no gate, no timestamps, no log): {}x{}, {} poses, field {IMPLEMENTATION_ID} v{VERSION}",
        size.0,
        size.1,
        poses.len()
    )
    .map_err(err)?;
    std::fs::create_dir_all(&dir).map_err(err)?;
    let mut index = String::from("# pose feature width height eye_lat_deg eye_lon_deg eye_height_m heading_deg pitch_deg sun_local_hours nodes level_min level_max level_steps\n");
    for (feature, pose) in &poses {
        let pose = &Pose { heading_deg: pose.heading_deg.rem_euclid(360.0), ..pose.clone() };
        let started = std::time::Instant::now();
        let anchor = direction_of(feature.lat_deg, feature.lon_deg);
        let fov = planet_frame::litscenes::FOV_DEG.to_radians();
        let camera = pose_camera(anchor, pose, &|d| field.height_m(d), radius_m, level_m, aspect, fov);
        let lod = capture_lod(o, size, radius_m, &field)?;
        let mut setup = LitSetup::new(o, &world, &lod)?;
        let rig =
            Rig { ctx, world: &world, field: &field, lod: &lod, size, smoke: true, calibrate: false, frames: 0, cells: o.cells, radius_m };
        let plan =
            planet_frame::plan_terrain_cached(&request(&rig, camera), rig.field, &mut SelectionCache::new()).map_err(|e| e.to_string())?;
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
            r.render(ctx, &lit, false).map_err(|e| e.to_string())?;
        }
        let mut lit = setup.plan(&world, rig.field, &plan, WATER_T0 + 2.0, 0.5, false)?;
        if let Some(l) = lit.lit.as_mut() {
            l.sun_dir = sun;
            look.apply(l);
            l.view = pose.view.unwrap_or(l.view);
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
        let mut shot = r.read_color(ctx);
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
            "{}: {} nodes, levels {lo}..{hi}, {} level steps, drawn in {:.1} s -> {}",
            pose.name,
            plan.nodes.len(),
            steps.len(),
            started.elapsed().as_secs_f64(),
            dir.join(format!("{}.png", pose.name)).display()
        )
        .map_err(err)?;
    }
    std::fs::write(dir.join("bench.txt"), index).map_err(err)?;
    writeln!(out, "wrote {} (one PNG per pose, bench.txt and nodes-<pose>.txt)", dir.display()).map_err(err)
}
