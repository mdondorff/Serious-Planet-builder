//! SPIKE-166 (S-GroundTex-8 E3, branch `spike/local-relief`, never merged): local relief of about 12 to 200 m added after the bake, chosen by the
//! surface material (ADR 0138) and read from a text recipe per material. CPU canonical (CON-28), f64 with `libm` and integer-hash lattices (CON-14);
//! the WGSL twin is `crates/render/src/local_relief.wgsl`. Two methods:
//! - noise: domain-warped gradient noise with erosion-like derivative damping and slope-aligned gullies (the fall line of the pre-relief surface);
//! - stamps: height exemplars made by a small deterministic landscape-evolution run, hex-tiled (three cells, weights b^4, variance-preserving blend)
//!   and turned so the exemplar's downhill axis follows the fall line at each hex vertex.
//!
//! The field (`erosion.rs`) pins the result to 0 at the layer's cell centres (GEN-187's pin), so the store's samples stay bit-equal (SPIKE-113).

use planet_core::Vec3;
use planet_world_def::surface_material::SurfaceMaterialTable;
use std::sync::{Arc, OnceLock, RwLock};

/// The relief method of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Noise,
    Stamps,
}

/// The noise basis of a recipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basis {
    /// Plain gradient noise.
    Perlin,
    /// A smooth billow: `2 sqrt(n^2 + e) - c`, rounded hummocks with soft hollows (no crease).
    Billow,
    /// A smooth ridge: `c - 2 sqrt(n^2 + e)` (kept for comparison; the owner's "wormy" family).
    Ridged,
}

/// One recipe: what a surface material's relief is made of. Every length in metres, every slope in degrees.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub name: String,
    /// The relief's scale: about its RMS in metres where the driver response is 1.
    pub amplitude_m: f64,
    pub basis: Basis,
    /// The first octave's lattice cell.
    pub wavelength_m: f64,
    /// Octaves stop below this cell (12 m for the product band; the sub-12 m column lowers it).
    pub min_wavelength_m: f64,
    pub lacunarity: f64,
    pub gain: f64,
    /// The derivative damping: an octave's weight is `1 / (1 + k |D|^2)`, `D` the slope the earlier octaves made.
    pub erosion_k: f64,
    /// Domain warp: its displacement and its lattice cell.
    pub warp_m: f64,
    pub warp_wavelength_m: f64,
    /// Gullies along the fall line: amplitude, spacing and octaves.
    pub gully_m: f64,
    pub gully_wavelength_m: f64,
    pub gully_octaves: u32,
    /// The slope over which the gullies come in (smoothstep from `[0]` to `[1]` degrees).
    pub gully_slope_deg: [f64; 2],
    /// Stamps: the exemplar family (0 rock, 1 meadow), the hex spacing and the exemplar's texel in metres.
    pub stamp_kind: u32,
    pub stamp_cell_m: f64,
    pub stamp_texel_m: f64,
    /// Driver response of the amplitude: a trapezoid over the slope in degrees, floored at `slope_floor`.
    pub slope_deg: [f64; 4],
    pub slope_floor: f64,
    /// Driver response over the height above the sea level.
    pub height_m: [f64; 4],
    /// Round 2: the recipe's weight from the stage drivers (index into [`DRIVERS`], trapezoid), multiplied; empty in a round-1 file.
    pub when: Vec<(usize, [f64; 4])>,
}

/// Round 2: the stage drivers a recipe's weight reads. The first [`POINT_DRIVERS`] are the point's own (pre-relief slope in degrees, pre-relief
/// curvature as the Laplacian of the height in 1/m, positive in a hollow); the rest are read at the driver lattice's nodes.
pub const DRIVERS: [&str; 11] = [
    "slope_deg",
    "curvature",
    "height_m",
    "temperature_c",
    "precipitation_mm",
    "hardness",
    "soil_depth_m",
    "moisture",
    "erosion_depth_m",
    "fill_depth_m",
    "node_noise",
];
/// The drivers the point gives itself.
pub const POINT_DRIVERS: usize = 2;
/// The most recipes a round-2 file holds.
pub const MAX_RECIPES: usize = 8;

impl Recipe {
    fn named(name: &str) -> Recipe {
        Recipe {
            name: name.to_string(),
            amplitude_m: 2.0,
            basis: Basis::Perlin,
            wavelength_m: 96.0,
            min_wavelength_m: 12.0,
            lacunarity: 2.0,
            gain: 0.5,
            erosion_k: 0.0,
            warp_m: 0.0,
            warp_wavelength_m: 200.0,
            gully_m: 0.0,
            gully_wavelength_m: 40.0,
            gully_octaves: 2,
            gully_slope_deg: [10.0, 30.0],
            stamp_kind: 1,
            stamp_cell_m: 128.0,
            stamp_texel_m: 2.0,
            slope_deg: [-1.0, 0.0, 90.0, 91.0],
            slope_floor: 1.0,
            height_m: [-1.0e9, -1.0e9, 1.0e9, 1.0e9],
            when: Vec::new(),
        }
    }
}

/// The parsed recipe file: the recipes, the material map (material name to recipe and scale) and the run's switches.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeFile {
    pub recipes: Vec<Recipe>,
    /// `(material name, recipe index, amplitude scale)`.
    pub map: Vec<(String, usize, f64)>,
    /// The lowest cell of the sub-12 m prototype column.
    pub sub12_min_wavelength_m: f64,
    /// The sub-12 m octaves' gain (each halving of the cell multiplies the amplitude by this).
    pub sub12_gain: f64,
    /// Variance compensation of the pin (`1 / sqrt(1 + sum w^2)`); 0 off, 1 on.
    pub pin_compensation: f64,
    /// The pin at the layer's centres (1, the default); 0 leaves the relief unpinned (the grid check's estimator floor only: the store's samples move).
    pub pin: f64,
    /// The drivers read at the layer's cell centres and interpolated (1), or at every point (0, the default).
    pub centre_drivers: f64,
    /// The slope at a driver node: 0 from the neighbouring stored samples (two cells apart), 1 from quarter-cell differences of base and change.
    pub node_gradient: f64,
    /// The pin's kernel: 0 the bilinear interpolant of the four centres (GEN-187's), else the nearest centre alone, faded out within this many cells.
    pub pin_kernel: f64,
    /// One warp for every recipe (the first recipe's warp terms, each recipe's own `warp_m`): 1 on, 0 off.
    pub shared_warp: f64,
    /// Round 2: the height blend between recipes: each recipe's value biased by `blend_m ln w`, the highest wins over `blend_soft_m` (0: the linear blend of round 1).
    pub blend_m: f64,
    pub blend_soft_m: f64,
    /// Round 2: the recipe that takes what the others leave (its index), if any.
    pub fallback: Option<usize>,
    /// Round 2: the driver lattice read through a noise-displaced point: the displacement's largest share of a node spacing (0: no displacement, bilinear).
    pub node_jitter: f64,
    /// Round 2: the local pin's radius varies by this share either way with a noise (0: constant).
    pub pin_kernel_var: f64,
    /// Round 2: the contrast blend's power (1: linear).
    pub blend_power: f64,
    /// Round 2: the driver nodes' interpolation: 1 quadratic B-spline (the default), 0 bilinear.
    pub node_interp: f64,
    /// E1 step 0: the shore rule: 0 the round-1 water guard, 1 the shore fade of ADR 0144 point 6 (needs `pin = 0`).
    pub shore: f64,
    /// E1 step 0: the shore fade's band: a fixed height in metres (when `shore_band_mult` is 0) ...
    pub shore_band_m: f64,
    /// ... or this multiple of the local relief amplitude (`shore_amp` 0: nominal, 1: the hard bound), floored at `shore_band_m`.
    pub shore_band_mult: f64,
    pub shore_amp: f64,
    /// E1 step 0: the safety net `max(h, level)` where `h_pre >= level` (1 on, 0 off: to count what it would bind).
    pub shore_net: f64,
    /// E1 step 0: the pre-relief slope and curvature from the layer's plain read (0, GEN-188, C1) or its smoothed read (1, GEN-205, C2).
    pub slope_read: f64,
    /// E1 step 0: a factor on the whole relief (0: the relief term off with every other path unchanged).
    pub relief_scale: f64,
    /// E1 step 0: GEN-205's sea wet test reads the ground without the relief (1) or the drawn plain surface (0).
    pub wet_pre: f64,
    /// E1 step 0b: the lake reach rule: 0 the step-0 reach (weight 1 within 1 cell, smoothstep to 0 at 2), 1 weight 1 over the whole 2-cell reach and
    /// none beyond (a step at 2 cells where the ground there lies within the band), 2 weight 1 within 2 cells and a smoothstep to 0 at 3.
    pub lake_reach: f64,
    /// E1 step 0b: the crease/relief split on land: 0 by the bake base `e` (step 0), 1 by the stored surface `B + L` without crease and relief (ADR 0144
    /// point 1's `h_pre` before the crease); the split's width in metres `split_m`.
    pub split_pre: f64,
    pub split_m: f64,
    /// E1 Stop A: the split's read of `B + L`: 0 the field's read (halo-blended where the halo weighs, step 0b), 1 the plain read (GEN-230: no halo weight).
    pub split_read: f64,
    /// E1 Stop A: the safety net: 0 step 0's `h = level` where `h_pre >= level`, 1 GEN-234's `h += w max(0, min(h_pre, level) - h)` (`w = 1` sea, `w_r` lake).
    pub net_rule: f64,
    /// E1 Stop A: the point drivers' base: 0 the C1 base's central difference over `SLOPE_CELLS` (step 0, no base curvature), 1 GEN-231's `B_s`
    /// (the bake's cubic B-spline, analytic gradient and Laplacian).
    pub driver_read: f64,
}

fn parse_num(v: &str, at: &str) -> Result<f64, String> {
    v.trim().parse::<f64>().map_err(|_| format!("{at}: `{v}` is not a number"))
}

fn parse_list<const N: usize>(v: &str, at: &str) -> Result<[f64; N], String> {
    let parts: Vec<&str> = v.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    if parts.len() != N {
        return Err(format!("{at}: `{v}` needs {N} numbers separated by commas"));
    }
    let mut out = [0.0; N];
    for (k, p) in parts.iter().enumerate() {
        out[k] = parse_num(p, at)?;
    }
    Ok(out)
}

/// Parses the recipe text: `[recipe NAME]` sections of `key = value` lines, a `[material]` section of `material = recipe [scale]` lines, a `[run]`
/// section; `#` starts a comment. An unknown key or section is an error naming the line.
pub fn parse_recipes(text: &str) -> Result<RecipeFile, String> {
    let mut f = RecipeFile {
        recipes: Vec::new(),
        map: Vec::new(),
        sub12_min_wavelength_m: 1.0,
        sub12_gain: 0.5,
        pin_compensation: 0.0,
        pin: 1.0,
        centre_drivers: 0.0,
        node_gradient: 1.0,
        pin_kernel: 0.0,
        shared_warp: 0.0,
        blend_m: 0.0,
        blend_soft_m: 0.5,
        fallback: None,
        node_jitter: 0.0,
        pin_kernel_var: 0.0,
        blend_power: 1.0,
        node_interp: 1.0,
        shore: 0.0,
        shore_band_m: 4.0,
        shore_band_mult: 0.0,
        shore_amp: 0.0,
        shore_net: 1.0,
        slope_read: 0.0,
        relief_scale: 1.0,
        wet_pre: 0.0,
        lake_reach: 0.0,
        split_pre: 0.0,
        split_m: 10.0,
        split_read: 0.0,
        net_rule: 0.0,
        driver_read: 0.0,
    };
    let mut fallback_name: Option<String> = None;
    enum Sec {
        None,
        Recipe(usize),
        Material,
        Run,
    }
    let mut sec = Sec::None;
    let mut pending_map: Vec<(String, String, f64, usize)> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let at = format!("recipe line {}", n + 1);
        if let Some(h) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let h = h.trim();
            sec = if let Some(name) = h.strip_prefix("recipe ") {
                let name = name.trim();
                if f.recipes.iter().any(|r| r.name == name) {
                    return Err(format!("{at}: recipe `{name}` given twice"));
                }
                f.recipes.push(Recipe::named(name));
                Sec::Recipe(f.recipes.len() - 1)
            } else if h == "material" {
                Sec::Material
            } else if h == "run" {
                Sec::Run
            } else {
                return Err(format!("{at}: unknown section `[{h}]`"));
            };
            continue;
        }
        let (k, v) = line.split_once('=').ok_or(format!("{at}: `key = value` expected"))?;
        let (k, v) = (k.trim(), v.trim());
        match sec {
            Sec::None => return Err(format!("{at}: `{k}` outside a section")),
            Sec::Run => match k {
                "sub12_min_wavelength_m" => f.sub12_min_wavelength_m = parse_num(v, &at)?,
                "sub12_gain" => f.sub12_gain = parse_num(v, &at)?,
                "pin_compensation" => f.pin_compensation = parse_num(v, &at)?,
                "pin" => f.pin = parse_num(v, &at)?,
                "centre_drivers" => f.centre_drivers = parse_num(v, &at)?,
                "node_gradient" => f.node_gradient = parse_num(v, &at)?,
                "pin_kernel" => f.pin_kernel = parse_num(v, &at)?,
                "shared_warp" => f.shared_warp = parse_num(v, &at)?,
                "blend_m" => f.blend_m = parse_num(v, &at)?,
                "blend_soft_m" => f.blend_soft_m = parse_num(v, &at)?,
                "node_jitter" => f.node_jitter = parse_num(v, &at)?,
                "pin_kernel_var" => f.pin_kernel_var = parse_num(v, &at)?,
                "blend_power" => f.blend_power = parse_num(v, &at)?,
                "node_interp" => f.node_interp = parse_num(v, &at)?,
                "shore" => f.shore = parse_num(v, &at)?,
                "shore_band_m" => f.shore_band_m = parse_num(v, &at)?,
                "shore_band_mult" => f.shore_band_mult = parse_num(v, &at)?,
                "shore_amp" => f.shore_amp = parse_num(v, &at)?,
                "shore_net" => f.shore_net = parse_num(v, &at)?,
                "slope_read" => f.slope_read = parse_num(v, &at)?,
                "relief_scale" => f.relief_scale = parse_num(v, &at)?,
                "wet_pre" => f.wet_pre = parse_num(v, &at)?,
                "lake_reach" => f.lake_reach = parse_num(v, &at)?,
                "split_pre" => f.split_pre = parse_num(v, &at)?,
                "split_m" => f.split_m = parse_num(v, &at)?,
                "split_read" => f.split_read = parse_num(v, &at)?,
                "net_rule" => f.net_rule = parse_num(v, &at)?,
                "driver_read" => f.driver_read = parse_num(v, &at)?,
                "fallback" => fallback_name = Some(v.to_string()),
                _ => return Err(format!("{at}: unknown run key `{k}`")),
            },
            Sec::Material => {
                let mut parts = v.split_whitespace();
                let recipe = parts.next().ok_or(format!("{at}: `material = recipe [scale]`"))?.to_string();
                let scale = match parts.next() {
                    Some(s) => parse_num(s, &at)?,
                    None => 1.0,
                };
                pending_map.push((k.to_string(), recipe, scale, n + 1));
            }
            Sec::Recipe(i) => {
                let r = &mut f.recipes[i];
                match k {
                    "amplitude_m" => r.amplitude_m = parse_num(v, &at)?,
                    "basis" => {
                        r.basis = match v {
                            "perlin" => Basis::Perlin,
                            "billow" => Basis::Billow,
                            "ridged" => Basis::Ridged,
                            _ => return Err(format!("{at}: basis is perlin, billow or ridged, not `{v}`")),
                        }
                    }
                    "wavelength_m" => r.wavelength_m = parse_num(v, &at)?,
                    "min_wavelength_m" => r.min_wavelength_m = parse_num(v, &at)?,
                    "lacunarity" => r.lacunarity = parse_num(v, &at)?,
                    "gain" => r.gain = parse_num(v, &at)?,
                    "erosion_k" => r.erosion_k = parse_num(v, &at)?,
                    "warp_m" => r.warp_m = parse_num(v, &at)?,
                    "warp_wavelength_m" => r.warp_wavelength_m = parse_num(v, &at)?,
                    "gully_m" => r.gully_m = parse_num(v, &at)?,
                    "gully_wavelength_m" => r.gully_wavelength_m = parse_num(v, &at)?,
                    "gully_octaves" => r.gully_octaves = parse_num(v, &at)? as u32,
                    "gully_slope_deg" => r.gully_slope_deg = parse_list::<2>(v, &at)?,
                    "stamp_kind" => {
                        r.stamp_kind = match v {
                            "rock" => 0,
                            "meadow" => 1,
                            _ => return Err(format!("{at}: stamp_kind is rock or meadow, not `{v}`")),
                        }
                    }
                    "stamp_cell_m" => r.stamp_cell_m = parse_num(v, &at)?,
                    "stamp_texel_m" => r.stamp_texel_m = parse_num(v, &at)?,
                    "slope_deg" => r.slope_deg = parse_list::<4>(v, &at)?,
                    "slope_floor" => r.slope_floor = parse_num(v, &at)?,
                    "height_m" => r.height_m = parse_list::<4>(v, &at)?,
                    _ if k.starts_with("when_") => {
                        let d = DRIVERS.iter().position(|n| *n == &k[5..]).ok_or(format!(
                            "{at}: unknown driver `{}` (known: {})",
                            &k[5..],
                            DRIVERS.join(", ")
                        ))?;
                        r.when.push((d, parse_list::<4>(v, &at)?));
                    }
                    _ => return Err(format!("{at}: unknown recipe key `{k}`")),
                }
            }
        }
    }
    if let Some(name) = fallback_name {
        f.fallback = Some(f.recipes.iter().position(|r| r.name == name).ok_or(format!("fallback: no recipe `{name}`"))?);
    }
    if f.recipes.len() > MAX_RECIPES {
        return Err(format!("at most {MAX_RECIPES} recipes"));
    }
    for (m, recipe, scale, line) in pending_map {
        if recipe == "none" {
            continue;
        }
        let i = f.recipes.iter().position(|r| r.name == recipe).ok_or(format!("recipe line {line}: no recipe `{recipe}`"))?;
        f.map.push((m, i, scale));
    }
    for r in &f.recipes {
        let ok = r.wavelength_m > 0.0
            && r.min_wavelength_m > 0.0
            && r.lacunarity > 1.0
            && r.stamp_cell_m > 0.0
            && r.stamp_texel_m > 0.0
            && r.gully_wavelength_m > 0.0
            && r.warp_wavelength_m > 0.0;
        if !ok {
            return Err(format!("recipe `{}`: lengths must be positive and the lacunarity above 1", r.name));
        }
    }
    Ok(f)
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------
// Hash, rotations and gradient noise (the WGSL twin mirrors each function).

/// The 32-bit integer hash of a lattice point (wrapping i32 coordinates, so the GPU's i32 lattice gives the same bits).
pub fn hash3(x: i64, y: i64, z: i64, salt: u32) -> u32 {
    let mut h = (x as i32 as u32).wrapping_mul(0x8da6_b343)
        ^ (y as i32 as u32).wrapping_mul(0xd816_3841)
        ^ (z as i32 as u32).wrapping_mul(0xcb1a_b31f)
        ^ salt.wrapping_mul(0x9e37_79b9);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    h
}

/// A hash in `[0, 1)`.
pub fn unit(h: u32) -> f64 {
    f64::from(h) / 4_294_967_296.0
}

/// The number of fixed rotations (octaves of every term draw from them by index).
pub const ROTATIONS: usize = 32;

/// The fixed rotation `k` (row-major 3x3): a unit quaternion from integer hashes. A pure function; the GPU receives the table.
pub fn rotation(k: usize) -> [f64; 9] {
    static TABLE: OnceLock<Vec<[f64; 9]>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..ROTATIONS)
            .map(|i| {
                let q: Vec<f64> = (0..4).map(|c| unit(hash3(i as i64, c, 7, 0x0072_6f74)) * 2.0 - 1.0).collect();
                let l = libm::sqrt(q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]);
                let (w, x, y, z) = (q[0] / l, q[1] / l, q[2] / l, q[3] / l);
                [
                    1.0 - 2.0 * (y * y + z * z),
                    2.0 * (x * y - w * z),
                    2.0 * (x * z + w * y),
                    2.0 * (x * y + w * z),
                    1.0 - 2.0 * (x * x + z * z),
                    2.0 * (y * z - w * x),
                    2.0 * (x * z - w * y),
                    2.0 * (y * z + w * x),
                    1.0 - 2.0 * (x * x + y * y),
                ]
            })
            .collect()
    })[k % ROTATIONS]
}

fn mat_mul(m: &[f64; 9], v: [f64; 3]) -> [f64; 3] {
    [m[0] * v[0] + m[1] * v[1] + m[2] * v[2], m[3] * v[0] + m[4] * v[1] + m[5] * v[2], m[6] * v[0] + m[7] * v[1] + m[8] * v[2]]
}

fn mat_t_mul(m: &[f64; 9], v: [f64; 3]) -> [f64; 3] {
    [m[0] * v[0] + m[3] * v[1] + m[6] * v[2], m[1] * v[0] + m[4] * v[1] + m[7] * v[2], m[2] * v[0] + m[5] * v[1] + m[8] * v[2]]
}

/// E1 step 0b: the proven bound of [`perlin_cf`]: `max over f, over every corner's gradient choice, of sum_k w_k(f) max_g g . p_k` = 1.036354 (at
/// f = (0.3553, 0.4815, 0.5) and its mirror images; the gradient table is symmetric, so the lower bound is its negative), times [`PERLIN_SCALE`],
/// rounded up.
pub const PERLIN_BOUND: f64 = 1.036_36 * PERLIN_SCALE;

/// E1 step 0b: the lower bound of [`gully_profile`] (at wave -1): `2 sqrt(0.03 / 1.03) - 1`; its upper bound is 1.
pub fn gully_profile_min() -> f64 {
    2.0 * libm::sqrt(0.03 / 1.03) - 1.0
}

/// E1 step 0b: a basis' value bounds `(lo, hi)` from the noise bound `PERLIN_BOUND`.
pub fn basis_bounds(b: Basis) -> (f64, f64) {
    let n = PERLIN_BOUND;
    let top = 2.0 * libm::sqrt(n * n + 0.01) - 0.9;
    match b {
        Basis::Perlin => (-n, n),
        Basis::Billow => (-0.7, top),
        Basis::Ridged => (-top, 0.7),
    }
}

/// E1 step 0b: the proven bounds `(neg, pos)` (both >= 0; the term lies in `[-neg, pos]`) of a recipe's noise relief at response 1, over every octave
/// of its plan (a band limit leaves terms out; each term's range holds 0, so the bound stands): the octaves' basis bounds times `2 a inv_norm`
/// (the derivative damping lies in (0, 1]; the warp moves the point only), plus the gullies' `[min profile, 1] gully_m`.
pub fn noise_bounds(r: &Recipe, plan: &NoisePlan) -> (f64, f64) {
    let (lo, hi) = basis_bounds(r.basis);
    let sa: f64 = plan.octaves.iter().map(|t| t.a).sum();
    let k = 2.0 * sa * plan.inv_norm * r.amplitude_m;
    let g = if plan.gully.is_empty() { 0.0 } else { r.gully_m };
    ((-lo).max(0.0) * k + (-gully_profile_min()) * g, hi.max(0.0) * k + g)
}

/// E1 step 0b: the proven bounds `(neg, pos)` of a recipe's stamp relief at response 1: the blend `sum wt e / sqrt(sum wt^2)` of three taps with
/// `sum wt = 1` lies within `[sqrt 3 min e, sqrt 3 max e]` (the factor `1 / sqrt(sum wt^2)` is at most `sqrt 3`, at equal weights; a bilinear read lies
/// within its texels), `e` over every exemplar of the family.
pub fn stamp_bounds(r: &Recipe, family: &[Exemplar]) -> (f64, f64) {
    let lo = family.iter().flat_map(|e| e.h.iter()).fold(f64::INFINITY, |a, v| a.min(f64::from(*v)));
    let hi = family.iter().flat_map(|e| e.h.iter()).fold(f64::NEG_INFINITY, |a, v| a.max(f64::from(*v)));
    let s3 = libm::sqrt(3.0);
    ((-lo).max(0.0) * s3 * r.amplitude_m, hi.max(0.0) * s3 * r.amplitude_m)
}

/// Scale of the gradient noise so its RMS is about 0.5 (measured over random points: `perlin_rms` test).
pub const PERLIN_SCALE: f64 = 1.85;

const GRADS: [[f64; 3]; 16] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [0.0, -1.0, 1.0],
    [0.0, -1.0, -1.0],
];

fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn dfade(t: f64) -> f64 {
    30.0 * t * t * (t - 1.0) * (t - 1.0)
}

/// Gradient noise at the lattice cell `c` and fraction `f` (in `[0, 1)`), with its derivative in lattice units: `(n, dn/dq)`.
pub fn perlin_cf(c: [i64; 3], f: [f64; 3], salt: u32) -> (f64, [f64; 3]) {
    let u = [fade(f[0]), fade(f[1]), fade(f[2])];
    let du = [dfade(f[0]), dfade(f[1]), dfade(f[2])];
    let mut n = 0.0;
    let mut d = [0.0; 3];
    for k in 0..8 {
        let o = [(k & 1) as i64, ((k >> 1) & 1) as i64, ((k >> 2) & 1) as i64];
        let g = GRADS[(hash3(c[0] + o[0], c[1] + o[1], c[2] + o[2], salt) & 15) as usize];
        let p = [f[0] - o[0] as f64, f[1] - o[1] as f64, f[2] - o[2] as f64];
        let v = g[0] * p[0] + g[1] * p[1] + g[2] * p[2];
        let w = |a: usize| if o[a] == 1 { u[a] } else { 1.0 - u[a] };
        let dw = |a: usize| if o[a] == 1 { du[a] } else { -du[a] };
        let (w0, w1, w2) = (w(0), w(1), w(2));
        n += w0 * w1 * w2 * v;
        d[0] += dw(0) * w1 * w2 * v + w0 * w1 * w2 * g[0];
        d[1] += w0 * dw(1) * w2 * v + w0 * w1 * w2 * g[1];
        d[2] += w0 * w1 * dw(2) * v + w0 * w1 * w2 * g[2];
    }
    (n * PERLIN_SCALE, [d[0] * PERLIN_SCALE, d[1] * PERLIN_SCALE, d[2] * PERLIN_SCALE])
}

/// Splits a lattice coordinate into its cell and fraction.
pub fn split(q: [f64; 3]) -> ([i64; 3], [f64; 3]) {
    let c = [libm::floor(q[0]), libm::floor(q[1]), libm::floor(q[2])];
    ([c[0] as i64, c[1] as i64, c[2] as i64], [q[0] - c[0], q[1] - c[1], q[2] - c[2]])
}

/// Gradient noise of octave rotation `rot` at world point `p` (metres) over a lattice of cell `cell_m`: value and derivative in 1/m (world frame).
pub fn perlin_world(p: [f64; 3], cell_m: f64, rot: usize, salt: u32) -> (f64, [f64; 3]) {
    let m = rotation(rot);
    let r = mat_mul(&m, p);
    let (c, f) = split([r[0] / cell_m, r[1] / cell_m, r[2] / cell_m]);
    let (n, dq) = perlin_cf(c, f, salt);
    let dw = mat_t_mul(&m, dq);
    (n, [dw[0] / cell_m, dw[1] / cell_m, dw[2] / cell_m])
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn trapezoid(at: [f64; 4], x: f64) -> f64 {
    crate::surface_material::trapezoid(at, x)
}

fn tangent(v: [f64; 3], d: Vec3) -> [f64; 3] {
    let k = v[0] * d.x + v[1] * d.y + v[2] * d.z;
    [v[0] - k * d.x, v[1] - k * d.y, v[2] - k * d.z]
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------
// The point's inputs and the two methods.

/// What the relief at one point reads: the world point, the up direction, the fall-line gradient of the pre-relief surface (tangent, m/m) and its
/// height above the sea level, the per-recipe weights (material weight times the map's scale), and the point on its face plane (stamps).
#[derive(Clone, Debug)]
pub struct PointIn {
    /// The world point in metres: the unit direction times the body radius.
    pub p: [f64; 3],
    pub d: Vec3,
    /// The gradient of the pre-relief surface, tangent, metres per metre.
    pub grad: [f64; 3],
    pub height_over_sea_m: f64,
    /// Per recipe: the material weight summed over the materials the map sends to it, times their scales.
    pub recipe_weights: Vec<f64>,
    /// The face and the rotated face-plane point in metres (stamps).
    pub face: u8,
    pub plane: [f64; 2],
}

/// The driver response of a recipe at a point: the amplitude factor of slope and height.
pub fn response(r: &Recipe, slope_deg: f64, height_over_sea_m: f64) -> f64 {
    let s = r.slope_floor + (1.0 - r.slope_floor) * trapezoid(r.slope_deg, slope_deg);
    s * trapezoid(r.height_m, height_over_sea_m)
}

/// The slope in degrees of a tangent gradient.
pub fn slope_deg(grad: [f64; 3]) -> f64 {
    let g = libm::sqrt(grad[0] * grad[0] + grad[1] * grad[1] + grad[2] * grad[2]);
    libm::atan(g).to_degrees()
}

/// The salt of recipe `i`'s term `term`.
pub fn salt(seed: u64, i: usize, term: u32) -> u32 {
    (planet_core::hash::mix64(seed ^ ((i as u64) << 8) ^ u64::from(term)) & 0xffff_ffff) as u32
}

/// One lattice term of a noise plan: its cell in metres, weight, rotation index and salt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Term {
    pub cell_m: f64,
    pub a: f64,
    pub rot: usize,
    pub salt: u32,
}

/// The terms of a recipe's noise relief: the warp's three reads, the octaves (with `1 / sqrt(sum a^2)` of the product band) and the gully octaves
/// (with `1 / sum a`). The CPU function and the GPU twin's inputs are both made from it.
#[derive(Clone, Debug, PartialEq)]
pub struct NoisePlan {
    pub warp: Vec<Term>,
    pub octaves: Vec<Term>,
    pub inv_norm: f64,
    pub gully: Vec<Term>,
    pub inv_gully_norm: f64,
}

/// The plan of recipe `r` (index `i`); `min_cell_m` overrides the lowest cell (the sub-12 m column) with its gain below the recipe's own lowest cell.
pub fn noise_plan(seed: u64, i: usize, r: &Recipe, min_cell_m: Option<(f64, f64)>) -> NoisePlan {
    let warp = if r.warp_m > 0.0 {
        (0..3).map(|a| Term { cell_m: r.warp_wavelength_m, a: 1.0, rot: 24 + a, salt: salt(seed, i, 100 + a as u32) }).collect()
    } else {
        Vec::new()
    };
    let mut octaves = Vec::new();
    let mut norm = 0.0;
    let mut a = 1.0;
    let mut cell = r.wavelength_m;
    let floor = min_cell_m.map_or(r.min_wavelength_m, |m| m.0);
    let mut o = 0usize;
    while cell >= floor * 0.999 && o < 24 {
        octaves.push(Term { cell_m: cell, a, rot: o, salt: salt(seed, i, o as u32) });
        if cell >= r.min_wavelength_m * 0.999 {
            norm += a * a;
        }
        let next_sub = cell / r.lacunarity < r.min_wavelength_m * 0.999;
        a *= if next_sub { min_cell_m.map_or(r.gain, |m| m.1) } else { r.gain };
        cell /= r.lacunarity;
        o += 1;
    }
    let mut gully = Vec::new();
    let mut gn = 0.0;
    let (mut ga, mut gc) = (1.0, r.gully_wavelength_m);
    if r.gully_m > 0.0 {
        for go in 0..r.gully_octaves as usize {
            gully.push(Term { cell_m: gc, a: ga, rot: 16 + go, salt: salt(seed, i, 200 + go as u32) });
            gn += ga;
            ga *= 0.5;
            gc *= 0.5;
        }
    }
    NoisePlan {
        warp,
        octaves,
        inv_norm: if norm > 0.0 { 1.0 / libm::sqrt(norm) } else { 0.0 },
        gully,
        inv_gully_norm: if gn > 0.0 { 1.0 / gn } else { 0.0 },
    }
}

/// The most a gully corner's grooves turn off the fall line (radians).
pub const GULLY_TURN: f64 = 0.45;

/// The basis of a noise value and its derivative.
pub fn basis(b: Basis, n: f64, dn: [f64; 3]) -> (f64, [f64; 3]) {
    match b {
        Basis::Perlin => (n, dn),
        Basis::Billow => {
            let s = libm::sqrt(n * n + 0.01);
            (2.0 * s - 0.9, [2.0 * n / s * dn[0], 2.0 * n / s * dn[1], 2.0 * n / s * dn[2]])
        }
        Basis::Ridged => {
            let s = libm::sqrt(n * n + 0.01);
            (0.9 - 2.0 * s, [-2.0 * n / s * dn[0], -2.0 * n / s * dn[1], -2.0 * n / s * dn[2]])
        }
    }
}

/// The gully profile of a blended wave in `[-1, 1]`: narrow V floors, broad rounded crests.
pub fn gully_profile(wave: f64) -> f64 {
    let t = (1.0 + wave) * 0.5;
    2.0 * libm::sqrt(t + 0.03) / libm::sqrt(1.03) - 1.0
}

/// The noise relief of recipe `r` (index `i`) at a point, before its amplitude response: metres at amplitude 1 response. `min_cell_m` overrides the
/// recipe's lowest cell (the sub-12 m column) with the gain below the recipe's own lowest cell.
pub fn noise_relief(seed: u64, i: usize, r: &Recipe, pt: &PointIn, min_cell_m: Option<(f64, f64)>) -> f64 {
    noise_relief_plan(r, &noise_plan(seed, i, r, min_cell_m), pt)
}

/// [`noise_relief`] over a made plan.
pub fn noise_relief_plan(r: &Recipe, plan: &NoisePlan, pt: &PointIn) -> f64 {
    noise_relief_plan_with(r, plan, pt, None)
}

thread_local! {
    /// Round 2's coarse-tile band limit (spike only): lattice terms with a cell under this many metres are left out (0: none). Set by whoever builds a
    /// tile, from its vertex spacing (two spacings).
    static BAND_MIN_CELL: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// Sets this thread's band limit (see [`BAND_MIN_CELL`]).
pub fn set_band_min_cell(m: f64) {
    BAND_MIN_CELL.with(|c| {
        if c.get().to_bits() != m.to_bits() {
            c.set(m);
            crate::erosion::clear_pin_memo();
        }
    });
}

/// This thread's band limit.
pub fn band_min_cell() -> f64 {
    BAND_MIN_CELL.with(|c| c.get())
}

/// The tangent warp direction of a plan's warp terms at a point (three noise reads), before the recipe's `warp_m`.
pub fn warp_unit(plan: &NoisePlan, pt: &PointIn) -> [f64; 3] {
    let mut w = [0.0; 3];
    for (a, t) in plan.warp.iter().enumerate() {
        w[a] = perlin_world(pt.p, t.cell_m, t.rot, t.salt).0;
    }
    tangent(w, pt.d)
}

/// [`noise_relief_plan`] with the warp direction given (one warp shared by the recipes, `shared_warp`), or made from the plan's own terms.
pub fn noise_relief_plan_with(r: &Recipe, plan: &NoisePlan, pt: &PointIn, shared: Option<[f64; 3]>) -> f64 {
    // Domain warp: a tangent displacement from three noise reads.
    let mut p = pt.p;
    if !plan.warp.is_empty() {
        let w = shared.unwrap_or_else(|| warp_unit(plan, pt));
        p = [p[0] + r.warp_m * w[0], p[1] + r.warp_m * w[1], p[2] + r.warp_m * w[2]];
    }
    // fBm with derivative damping.
    let mut sum = 0.0;
    let mut slope = [0.0; 3];
    let band = band_min_cell();
    for t in &plan.octaves {
        if t.cell_m < band {
            continue;
        }
        let (n, dn) = perlin_world(p, t.cell_m, t.rot, t.salt);
        let (v, dv) = basis(r.basis, n, dn);
        let dv = tangent(dv, pt.d);
        let damp = 1.0 / (1.0 + r.erosion_k * (slope[0] * slope[0] + slope[1] * slope[1] + slope[2] * slope[2]));
        sum += t.a * v * damp;
        for k in 0..3 {
            slope[k] += r.amplitude_m * t.a * dv[k] * damp;
        }
    }
    let fbm = 2.0 * sum * plan.inv_norm;
    // Gullies along the fall line: cosine waves across it, one per corner of a rotated lattice, blended by the corners' fade weights.
    let mut gully = 0.0;
    let g = pt.grad;
    let gl = libm::sqrt(g[0] * g[0] + g[1] * g[1] + g[2] * g[2]);
    let gully_share = if plan.gully.is_empty() || gl <= 1e-9 {
        0.0
    } else {
        smoothstep(r.gully_slope_deg[0], r.gully_slope_deg[1], libm::atan(gl).to_degrees())
    };
    if gully_share > 0.0 {
        let fall = [-g[0] / gl, -g[1] / gl, -g[2] / gl];
        let d = [pt.d.x, pt.d.y, pt.d.z];
        let across = [d[1] * fall[2] - d[2] * fall[1], d[2] * fall[0] - d[0] * fall[2], d[0] * fall[1] - d[1] * fall[0]];
        for t in &plan.gully {
            if t.cell_m < band {
                continue;
            }
            let m = rotation(t.rot);
            let q = mat_mul(&m, p);
            let (c, f) = split([q[0] / t.cell_m, q[1] / t.cell_m, q[2] / t.cell_m]);
            let ac = mat_mul(&m, across);
            let af = mat_mul(&m, fall);
            let u = [fade(f[0]), fade(f[1]), fade(f[2])];
            let mut wave = 0.0;
            for k in 0..8 {
                let o = [(k & 1) as i64, ((k >> 1) & 1) as i64, ((k >> 2) & 1) as i64];
                let h = hash3(c[0] + o[0], c[1] + o[1], c[2] + o[2], t.salt);
                // each corner's grooves turn up to GULLY_TURN off the fall line and take their own spacing, so the blend is no corrugation
                let ha = hash3(c[0] + o[0], c[1] + o[1], c[2] + o[2], t.salt ^ 0x5151);
                let ang = (f64::from(ha & 0xffff) / 65536.0 * 2.0 - 1.0) * GULLY_TURN;
                let freq = 0.75 + 0.55 * (f64::from(ha >> 16) / 65536.0);
                let (ca, sa) = (libm::cos(ang), libm::sin(ang));
                let dirk = [ac[0] * ca + af[0] * sa, ac[1] * ca + af[1] * sa, ac[2] * ca + af[2] * sa];
                let off = [f[0] - o[0] as f64, f[1] - o[1] as f64, f[2] - o[2] as f64];
                let along = (off[0] * dirk[0] + off[1] * dirk[1] + off[2] * dirk[2]) * freq;
                let phase = unit(h) * core::f64::consts::TAU;
                let w = |a: usize| if o[a] == 1 { u[a] } else { 1.0 - u[a] };
                wave += w(0) * w(1) * w(2) * libm::cos(core::f64::consts::TAU * along + phase);
            }
            gully += t.a * gully_profile(wave);
        }
        gully = gully * plan.inv_gully_norm * r.gully_m * gully_share;
    }
    r.amplitude_m * fbm + gully
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------
// Stamps: exemplars and the hex blend.

/// Texels a side of an exemplar.
pub const EXEMPLAR_N: usize = 256;
/// The exemplars' high-pass: minus a Gaussian blur of this sigma (metres).
pub const HIGH_PASS_SIGMA_M: f64 = 16.0;
/// Exemplars per family.
pub const EXEMPLARS_PER_KIND: usize = 3;
/// The fixed turn of the hex lattice against the face axes (degrees): no hex row runs along the layer's grid.
pub const HEX_TURN_DEG: f64 = 17.0;

/// One exemplar: `EXEMPLAR_N^2` heights, zero mean, unit RMS, plane removed; its downhill axis is `+v` (rows increasing).
#[derive(Clone, Debug)]
pub struct Exemplar {
    pub h: Vec<f32>,
}

impl Exemplar {
    /// Bilinear read at texel coordinates `(u, v)` (clamped to the exemplar).
    pub fn at(&self, u: f64, v: f64) -> f64 {
        let n = EXEMPLAR_N as f64;
        let (u, v) = (u.clamp(0.0, n - 1.000_001), v.clamp(0.0, n - 1.000_001));
        let (i, j) = (libm::floor(u) as usize, libm::floor(v) as usize);
        let (fu, fv) = (u - i as f64, v - j as f64);
        let g = |a: usize, b: usize| f64::from(self.h[b * EXEMPLAR_N + a]);
        let r0 = g(i, j) + fu * (g(i + 1, j) - g(i, j));
        let r1 = g(i, j + 1) + fu * (g(i + 1, j + 1) - g(i, j + 1));
        r0 + fv * (r1 - r0)
    }
}

/// The parameters of an exemplar run (`make_exemplar_with`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExParams {
    /// The initial surface's tilt (m/m, downhill along `+v`) and noise relief (m).
    pub tilt: f64,
    pub relief_m: f64,
    /// Stream power `K` (per step, `A` in m^2), hillslope diffusion (per step, in texel units), the talus slope (m/m), the steps.
    pub k_sp: f64,
    pub diffusion: f64,
    pub talus: f64,
    pub steps: usize,
    /// The flow-split exponent of the multiple-flow-direction routing.
    pub mfd_p: f64,
}

impl ExParams {
    /// The defaults of family `kind` (0 rock, 1 meadow).
    pub fn of(kind: u32) -> ExParams {
        if kind == 0 {
            ExParams { tilt: 0.35, relief_m: 22.0, k_sp: 0.004, diffusion: 0.03, talus: 1.2, steps: 100, mfd_p: 1.5 }
        } else {
            ExParams { tilt: 0.08, relief_m: 6.0, k_sp: 0.0006, diffusion: 0.2, talus: 10.0, steps: 60, mfd_p: 1.1 }
        }
    }
}

/// The exemplar `index` of family `kind` (0 rock, 1 meadow) for `seed` with the family's default parameters.
pub fn make_exemplar(seed: u64, kind: u32, index: usize) -> Exemplar {
    make_exemplar_with(seed, kind, index, &ExParams::of(kind))
}

/// The exemplar `index` of family `kind`: a deterministic landscape-evolution run (stream power with multiple-flow-direction routing, hillslope
/// diffusion and a talus limit) over a tilted noise surface, high-passed, the centre cropped, the plane removed, scaled to unit RMS. Pure, single-threaded.
pub fn make_exemplar_with(seed: u64, kind: u32, index: usize, ep: &ExParams) -> Exemplar {
    let pad = 32usize;
    let m = EXEMPLAR_N + 2 * pad;
    let texel = 2.0; // metres
    let s = salt(seed, 900 + kind as usize * 16 + index, 0);
    let mut h = vec![0.0f64; m * m];
    for y in 0..m {
        for x in 0..m {
            let p = [x as f64 * texel, y as f64 * texel, 0.37 * index as f64 * 1000.0];
            let mut v = 0.0;
            let mut a = 1.0;
            let mut cell = 160.0;
            let mut norm = 0.0;
            for o in 0..6 {
                v += a * perlin_world(p, cell, o, s.wrapping_add(o as u32)).0;
                norm += a;
                a *= 0.55;
                cell *= 0.5;
            }
            h[y * m + x] = ep.relief_m * v / norm - ep.tilt * y as f64 * texel;
        }
    }
    let idx = |x: usize, y: usize| y * m + x;
    const NB: [(i64, i64); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];
    let mut area = vec![0.0f64; m * m];
    let mut order: Vec<usize> = (0..m * m).collect();
    for _ in 0..ep.steps {
        order.sort_by(|&a, &b| h[b].total_cmp(&h[a]).then(a.cmp(&b)));
        area.iter_mut().for_each(|a| *a = texel * texel);
        // Multiple-flow-direction routing: each cell sends its area to its lower neighbours by `(slope L)^p`; the last row drains out.
        for &i in &order {
            let (x, y) = (i % m, i / m);
            if y == m - 1 {
                continue;
            }
            let mut w = [0.0f64; 8];
            let mut sum = 0.0;
            for (k, (dx, dy)) in NB.iter().enumerate() {
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if nx < 0 || ny < 0 || nx >= m as i64 || ny >= m as i64 {
                    continue;
                }
                let j = idx(nx as usize, ny as usize);
                let diag = *dx != 0 && *dy != 0;
                let dist = if diag { core::f64::consts::SQRT_2 } else { 1.0 } * texel;
                let sl = (h[i] - h[j]) / dist;
                if sl > 0.0 {
                    let l = if diag { 0.354 } else { 0.5 };
                    w[k] = libm::pow(sl * l, ep.mfd_p);
                    sum += w[k];
                }
            }
            if sum > 0.0 {
                let a = area[i];
                for (k, (dx, dy)) in NB.iter().enumerate() {
                    if w[k] > 0.0 {
                        let j = idx((x as i64 + dx) as usize, (y as i64 + dy) as usize);
                        area[j] += a * w[k] / sum;
                    }
                }
            }
        }
        // Stream power (m 0.5, n 1) on the isotropic slope, never below the lowest neighbour; diffusion; the talus limit.
        let mut nh = h.clone();
        for y in 1..m - 1 {
            for x in 1..m - 1 {
                let i = idx(x, y);
                let gx = (h[idx(x + 1, y)] - h[idx(x - 1, y)]) / (2.0 * texel);
                let gy = (h[idx(x, y + 1)] - h[idx(x, y - 1)]) / (2.0 * texel);
                let sl = libm::sqrt(gx * gx + gy * gy);
                let mut low = h[i];
                for (dx, dy) in NB {
                    low = low.min(h[idx((x as i64 + dx) as usize, (y as i64 + dy) as usize)]);
                }
                let e = (ep.k_sp * libm::sqrt(area[i]) * sl).min(0.5 * (h[i] - low).max(0.0));
                let lap = h[idx(x - 1, y)] + h[idx(x + 1, y)] + h[idx(x, y - 1)] + h[idx(x, y + 1)] - 4.0 * h[i];
                let mut t = 0.0;
                for j in [idx(x - 1, y), idx(x + 1, y), idx(x, y - 1), idx(x, y + 1)] {
                    let dh = (h[i] - h[j]) / texel;
                    if dh > ep.talus {
                        t += 0.1 * (dh - ep.talus) * texel;
                    }
                }
                nh[i] = h[i] - e + ep.diffusion * lap - t;
            }
        }
        h = nh;
    }
    // High-pass (E3 attribution, lead 2026-12-16): the pin aliases wavelengths near the layer cell, so the exemplar keeps only what is finer than about
    // 100 m: minus its Gaussian blur of sigma `HIGH_PASS_SIGMA_M` (the 100-200 m band is the layer's change).
    let sigma = HIGH_PASS_SIGMA_M / texel;
    let rad = libm::ceil(3.0 * sigma) as i64;
    let kern: Vec<f64> = (-rad..=rad).map(|k| libm::exp(-0.5 * (k as f64 / sigma) * (k as f64 / sigma))).collect();
    let ksum: f64 = kern.iter().sum();
    let blur = |src: &Vec<f64>, horizontal: bool| -> Vec<f64> {
        let mut out = vec![0.0; m * m];
        for y in 0..m {
            for x in 0..m {
                let mut acc = 0.0;
                for (k, w) in kern.iter().enumerate() {
                    let o = k as i64 - rad;
                    let (sx, sy) = if horizontal {
                        ((x as i64 + o).clamp(0, m as i64 - 1) as usize, y)
                    } else {
                        (x, (y as i64 + o).clamp(0, m as i64 - 1) as usize)
                    };
                    acc += w * src[sy * m + sx];
                }
                out[y * m + x] = acc / ksum;
            }
        }
        out
    };
    let low = blur(&blur(&h, true), false);
    for (v, l) in h.iter_mut().zip(&low) {
        *v -= l;
    }
    // Crop, remove the plane, unit RMS.
    let n = EXEMPLAR_N;
    let mut c = vec![0.0f64; n * n];
    for y in 0..n {
        for x in 0..n {
            c[y * n + x] = h[idx(x + pad, y + pad)];
        }
    }
    let (mut sx, mut sy, mut sz, mut sxx, mut syy, mut sxz, mut syz) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let cnt = (n * n) as f64;
    for y in 0..n {
        for x in 0..n {
            let (fx, fy, z) = (x as f64, y as f64, c[y * n + x]);
            sx += fx;
            sy += fy;
            sz += z;
            sxx += fx * fx;
            syy += fy * fy;
            sxz += fx * z;
            syz += fy * z;
        }
    }
    let (mx, my, mz) = (sx / cnt, sy / cnt, sz / cnt);
    let bx = (sxz / cnt - mx * mz) / (sxx / cnt - mx * mx);
    let by = (syz / cnt - my * mz) / (syy / cnt - my * my);
    let mut ss = 0.0;
    for y in 0..n {
        for x in 0..n {
            let v = c[y * n + x] - mz - bx * (x as f64 - mx) - by * (y as f64 - my);
            c[y * n + x] = v;
            ss += v * v;
        }
    }
    let rms = libm::sqrt(ss / cnt).max(1e-9);
    Exemplar { h: c.iter().map(|v| (v / rms) as f32).collect() }
}

/// The exemplars of a seed: `[kind][index]`, made once a process.
pub fn exemplars(seed: u64) -> Arc<Vec<Vec<Exemplar>>> {
    static MADE: OnceLock<RwLock<Vec<(u64, Arc<Vec<Vec<Exemplar>>>)>>> = OnceLock::new();
    let lock = MADE.get_or_init(|| RwLock::new(Vec::new()));
    if let Some((_, e)) = lock.read().unwrap().iter().find(|(s, _)| *s == seed) {
        return e.clone();
    }
    let mut w = lock.write().unwrap();
    if let Some((_, e)) = w.iter().find(|(s, _)| *s == seed) {
        return e.clone();
    }
    let made: Vec<Vec<Exemplar>> = (0..2u32).map(|k| (0..EXEMPLARS_PER_KIND).map(|i| make_exemplar(seed, k, i)).collect()).collect();
    let made = Arc::new(made);
    w.push((seed, made.clone()));
    made
}

/// The hex cells around a face-plane point: three `(i, j, weight b^4)` and the point's offset `(dx, dy)` in metres from each cell's vertex.
pub fn hex_taps(plane: [f64; 2], cell_m: f64) -> [(i64, i64, f64, f64, f64); 3] {
    let hh = cell_m * 0.866_025_403_784_438_6;
    let r = plane[1] / hh;
    let q = plane[0] / cell_m - r * 0.5;
    let (qi, ri) = (libm::floor(q), libm::floor(r));
    let (fq, fr) = (q - qi, r - ri);
    let tri: [(f64, f64, f64); 3] = if fq + fr < 1.0 {
        [(0.0, 0.0, 1.0 - fq - fr), (1.0, 0.0, fq), (0.0, 1.0, fr)]
    } else {
        [(1.0, 1.0, fq + fr - 1.0), (0.0, 1.0, 1.0 - fq), (1.0, 0.0, 1.0 - fr)]
    };
    tri.map(|(a, b, bary)| {
        let (dq, dr) = (fq - a, fr - b);
        let b2 = bary.max(0.0) * bary.max(0.0);
        ((qi as i64) + a as i64, (ri as i64) + b as i64, b2 * b2, (dq + 0.5 * dr) * cell_m, dr * hh)
    })
}

/// The face-plane point of a hex vertex `(i, j)`.
pub fn hex_vertex(i: i64, j: i64, cell_m: f64) -> [f64; 2] {
    [(i as f64 + 0.5 * j as f64) * cell_m, j as f64 * cell_m * 0.866_025_403_784_438_6]
}

/// The stamp relief of recipe `r` at a point (unit-RMS exemplars, so metres at amplitude 1 response before `amplitude_m`): the three hex taps, each its
/// exemplar turned so `+v` runs along `fall(i, j)` (a unit face-plane vector), offset by its hash, blended with weights b^4, variance-preserving.
pub fn stamp_relief(seed: u64, i: usize, r: &Recipe, ex: &[Vec<Exemplar>], pt: &PointIn, fall: &dyn Fn(f64, i64, i64) -> [f64; 2]) -> f64 {
    let taps = hex_taps(pt.plane, r.stamp_cell_m);
    let wsum: f64 = taps.iter().map(|t| t.2).sum();
    let family = &ex[(r.stamp_kind as usize).min(ex.len() - 1)];
    let s = salt(seed, i, 300);
    let half = EXEMPLAR_N as f64 * 0.5;
    let reach = half - r.stamp_cell_m / r.stamp_texel_m - 1.0;
    let (mut acc, mut w2) = (0.0, 0.0);
    for (vi, vj, w, dx, dy) in taps {
        let wt = w / wsum;
        if wt <= 0.0 {
            continue;
        }
        let h = hash3(vi, vj, i64::from(pt.face), s);
        let pick = (h as usize) % family.len();
        let f = fall(r.stamp_cell_m, vi, vj);
        let right = [f[1], -f[0]];
        let u = (dx * right[0] + dy * right[1]) / r.stamp_texel_m;
        let v = (dx * f[0] + dy * f[1]) / r.stamp_texel_m;
        let ou = (unit(hash3(vi, vj, i64::from(pt.face), s ^ 0x55)) * 2.0 - 1.0) * reach.max(0.0);
        let ov = (unit(hash3(vi, vj, i64::from(pt.face), s ^ 0xaa)) * 2.0 - 1.0) * reach.max(0.0);
        acc += wt * family[pick].at(half + ou + u, half + ov + v);
        w2 += wt * wt;
    }
    r.amplitude_m * acc / libm::sqrt(w2)
}

/// The most table entries (substrates and overlays) a node's factors hold.
pub const MAX_ENTRIES: usize = 16;

/// A driver node's material factors (GEN-221's function split at the slope): per table entry (substrates, then overlays) the product of every
/// response but the slope cosine's, and the slope response's break-up offset. A point multiplies in its own slope response.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Factors {
    pub p: [f64; MAX_ENTRIES],
    pub off: [f64; MAX_ENTRIES],
}

impl Factors {
    /// `self (1 - t) + other t`, entry by entry.
    pub fn lerp_add(&mut self, other: &Factors, w: f64) {
        for k in 0..MAX_ENTRIES {
            self.p[k] += w * other.p[k];
            self.off[k] += w * other.off[k];
        }
    }
}

/// The factors of driver vector `v` (its slope channel unused) over `table`.
pub fn node_factors(table: &SurfaceMaterialTable, v: &[f64; 11]) -> Factors {
    let mut f = Factors::default();
    for (k, e) in table.substrates.iter().chain(table.overlays.iter()).enumerate().take(MAX_ENTRIES) {
        let mut prod = 1.0;
        let mut off = 0.0;
        for r in &e.responses {
            let b = r.breakup * (v[planet_world_def::surface_material::BREAKUP_CHANNEL] - 0.5);
            if r.channel == 0 {
                off = b;
                continue;
            }
            prod *= trapezoid(r.at, v[r.channel] + b);
        }
        f.p[k] = prod;
        f.off[k] = off;
    }
    f
}

// ---------------------------------------------------------------------------------------------------------------------------------------------------
// The run's relief: recipes, the material map over the body's table, the method.

/// The relief of a run (the spike's switch `PLANET_RELIEF`).
pub struct LocalRelief {
    pub method: Method,
    /// The sub-12 m prototype column: octaves below the recipes' lowest cell down to this one.
    pub sub12: bool,
    pub file: RecipeFile,
    /// For each material of the table (in the table's order of `materials`): `(recipe index, scale)`.
    pub material_recipe: Vec<Option<(usize, f64)>>,
    pub table: SurfaceMaterialTable,
    pub seed: u64,
    pub radius_m: f64,
    /// The water guard (on unless `PLANET_RELIEF_GUARD=0`).
    pub guard: bool,
    /// A key of everything above (enters the field's inputs).
    pub key: u64,
    pub exemplars: Option<Arc<Vec<Vec<Exemplar>>>>,
    /// The recipes' noise plans, made once (the sub-12 m column's when `sub12`).
    pub plans: Vec<NoisePlan>,
    /// Round 2: the seed's lithology (rock hardness), when a recipe reads it.
    pub lithology: Option<Arc<crate::lithology::Lithology>>,
    /// E1 step 0b: each recipe's proven term bounds `(neg, pos)` at response 1 (noise or stamps, by the method).
    pub term_bounds: Vec<(f64, f64)>,
}

impl LocalRelief {
    pub fn new(
        method: Method,
        sub12: bool,
        text: &str,
        table: SurfaceMaterialTable,
        seed: u64,
        radius_m: f64,
        guard: bool,
    ) -> Result<LocalRelief, String> {
        let file = parse_recipes(text)?;
        let mut material_recipe = Vec::with_capacity(table.materials.len());
        for (_, name) in &table.materials {
            material_recipe.push(file.map.iter().find(|(m, _, _)| m == name).map(|(_, i, s)| (*i, *s)));
        }
        let mut words: Vec<u64> = text.bytes().map(u64::from).collect();
        words.extend([u64::from(method == Method::Stamps), u64::from(sub12), u64::from(guard), seed, radius_m.to_bits()]);
        let key = planet_core::hash::hash_u64s(0x6c72_6c66, &words);
        let exemplars = if method == Method::Stamps { Some(exemplars(seed)) } else { None };
        let sub = sub12.then_some((file.sub12_min_wavelength_m, file.sub12_gain));
        let plans: Vec<NoisePlan> = file.recipes.iter().enumerate().map(|(i, r)| noise_plan(seed, i, r, sub)).collect();
        let lithology = if file.recipes.iter().any(|r| r.when.iter().any(|(d, _)| DRIVERS[*d] == "hardness")) {
            Some(lithology_of(seed))
        } else {
            None
        };
        let term_bounds = file
            .recipes
            .iter()
            .enumerate()
            .map(|(i, r)| match (&exemplars, method) {
                (Some(ex), Method::Stamps) => stamp_bounds(r, &ex[(r.stamp_kind as usize).min(ex.len() - 1)]),
                _ => noise_bounds(r, &plans[i]),
            })
            .collect();
        Ok(LocalRelief {
            method,
            sub12,
            file,
            material_recipe,
            table,
            seed,
            radius_m,
            guard,
            key,
            exemplars,
            plans,
            lithology,
            term_bounds,
        })
    }

    /// The recipe weights at slope cosine `c` from a node's (interpolated) factors: GEN-221's normalisation and overlays as `material_weights` makes them.
    pub fn weights_from_factors(&self, f: &Factors, c: f64) -> Vec<f64> {
        let t = &self.table;
        let ns = t.substrates.len();
        let slope = |k: usize, e: &planet_world_def::surface_material::Entry| -> f64 {
            match e.responses.iter().find(|r| r.channel == 0) {
                Some(r) => trapezoid(r.at, c + f.off[k]),
                None => 1.0,
            }
        };
        // fixed arrays, the same sums in the same order as `material_weights` (no allocation a point)
        let nm = t.materials.len().min(64);
        let mut mw = [0.0f64; 64];
        let mut add = |id: u16, w: f64| {
            if let Some(k) = t.materials[..nm].iter().position(|(i, _)| *i == id) {
                mw[k] += w;
            }
        };
        let mut suit = [0.0; MAX_ENTRIES];
        let mut s = 0.0;
        for (k, e) in t.substrates.iter().enumerate().take(MAX_ENTRIES) {
            suit[k] = f.p[k] * slope(k, e);
            s += suit[k];
        }
        let denom = s.max(1.0);
        let mut left = 1.0;
        let mut ow = [(0u16, 0.0f64); MAX_ENTRIES];
        let mut no = 0;
        for (j, e) in t.overlays.iter().enumerate().rev() {
            let k = ns + j;
            let cov = if k < MAX_ENTRIES { (f.p[k] * slope(k, e)).clamp(0.0, 1.0) } else { 0.0 };
            if no < MAX_ENTRIES {
                ow[no] = (e.material, cov * left);
                no += 1;
            }
            left *= 1.0 - cov;
        }
        for (k, e) in t.substrates.iter().enumerate().take(MAX_ENTRIES) {
            add(e.material, left * suit[k] / denom);
        }
        add(t.fallback, left * (1.0 - s).max(0.0));
        for &(id, w) in &ow[..no] {
            add(id, w);
        }
        let mut rw = vec![0.0; self.file.recipes.len()];
        for (k, w) in mw[..nm].iter().enumerate() {
            if let Some(Some((i, sc))) = self.material_recipe.get(k) {
                rw[*i] += w * sc;
            }
        }
        rw
    }

    /// The largest lattice cell any recipe's relief holds (its first octave, its gullies, its stamps' finest useful scale), for the band limit.
    pub fn max_cell(&self) -> f64 {
        self.file
            .recipes
            .iter()
            .map(|r| {
                let stamps = if self.method == Method::Stamps { 8.0 * r.stamp_texel_m } else { 0.0 };
                r.wavelength_m.max(if r.gully_m > 0.0 { r.gully_wavelength_m } else { 0.0 }).max(stamps)
            })
            .fold(0.0, f64::max)
    }

    /// Round 2: whether the file keys its recipes on the stage drivers.
    pub fn drivers_mode(&self) -> bool {
        self.file.recipes.iter().any(|r| !r.when.is_empty())
    }

    /// Round 2: each recipe's product of its node-driver responses, from the node drivers `nd` (indexed as [`DRIVERS`]; the point drivers unused).
    pub fn node_products(&self, nd: &[f64; 11]) -> [f64; MAX_RECIPES] {
        let mut out = [0.0; MAX_RECIPES];
        for (i, r) in self.file.recipes.iter().enumerate().take(MAX_RECIPES) {
            let mut p = 1.0;
            for (d, at) in &r.when {
                if *d >= POINT_DRIVERS {
                    p *= trapezoid(*at, nd[*d]);
                }
            }
            out[i] = p;
        }
        out
    }

    /// Round 2: the recipe weights at a point from the (interpolated) node products and the point's slope and curvature: each recipe's product,
    /// normalised when they sum over 1, the remainder to the fallback recipe.
    pub fn point_weights(&self, prod: &[f64; MAX_RECIPES], slope_deg: f64, curvature: f64) -> Vec<f64> {
        let nr = self.file.recipes.len().min(MAX_RECIPES);
        let mut w = vec![0.0; self.file.recipes.len()];
        let mut sum = 0.0;
        for (i, r) in self.file.recipes.iter().enumerate().take(nr) {
            if Some(i) == self.file.fallback {
                continue;
            }
            let mut p = prod[i];
            for (d, at) in &r.when {
                match *d {
                    0 => p *= trapezoid(*at, slope_deg),
                    1 => p *= trapezoid(*at, curvature),
                    _ => {}
                }
            }
            w[i] = p;
            sum += p;
        }
        if sum > 1.0 {
            for x in w.iter_mut() {
                *x /= sum;
            }
        }
        if let Some(f) = self.file.fallback {
            w[f] = (1.0 - sum).max(0.0) * prod[f];
        }
        w
    }

    /// The per-recipe weights from the material weights (in the table's order).
    pub fn recipe_weights(&self, material_weights: &[(u16, f64)]) -> Vec<f64> {
        let mut w = vec![0.0; self.file.recipes.len()];
        for (k, (_, mw)) in material_weights.iter().enumerate() {
            if let Some(Some((i, s))) = self.material_recipe.get(k) {
                w[*i] += mw * s;
            }
        }
        w
    }

    /// E1 step 0: the local relief amplitude at a point: each recipe's share of the blend (as [`Self::relief`] weighs it) times its driver response
    /// times its amplitude plus its gully depth: `(nominal, bound)`, the bound with the fBm's hard factor `2 sum a / sqrt(sum a^2)` (noise values within 1).
    pub fn amplitude_at(&self, pt: &PointIn) -> (f64, f64) {
        let sd = slope_deg(pt.grad);
        let wland: f64 = pt.recipe_weights.iter().sum::<f64>().min(1.0);
        let pw = self.file.blend_power;
        let wpow_sum: f64 = if pw > 1.0 { pt.recipe_weights.iter().map(|w| libm::pow(w.max(0.0), pw)).sum() } else { 0.0 };
        let (mut nom, mut bnd) = (0.0, 0.0);
        for (i, r) in self.file.recipes.iter().enumerate() {
            let w = pt.recipe_weights[i];
            if w <= 1e-3 {
                continue;
            }
            let resp = response(r, sd, pt.height_over_sea_m);
            if resp <= 0.0 {
                continue;
            }
            let share = if pw > 1.0 && wpow_sum > 0.0 { wland * libm::pow(w, pw) / wpow_sum } else { w };
            let plan = &self.plans[i];
            let sa: f64 = plan.octaves.iter().map(|t| t.a).sum();
            let hard = 2.0 * sa * plan.inv_norm;
            nom += share * resp * (r.amplitude_m + r.gully_m);
            bnd += share * resp * (r.amplitude_m * hard + r.gully_m);
        }
        (nom * self.file.relief_scale, bnd * self.file.relief_scale)
    }

    /// E1 step 0b: the proven bounds `(neg, pos)` of the relief at a point: each recipe's share (as [`Self::relief`] weighs it) times its driver
    /// response times its term bounds ([`noise_bounds`], [`stamp_bounds`]), times `relief_scale`.
    pub fn amplitude_proven(&self, pt: &PointIn) -> (f64, f64) {
        let sd = slope_deg(pt.grad);
        let wland: f64 = pt.recipe_weights.iter().sum::<f64>().min(1.0);
        let pw = self.file.blend_power;
        let wpow_sum: f64 = if pw > 1.0 { pt.recipe_weights.iter().map(|w| libm::pow(w.max(0.0), pw)).sum() } else { 0.0 };
        let (mut neg, mut pos) = (0.0, 0.0);
        for (i, r) in self.file.recipes.iter().enumerate() {
            let w = pt.recipe_weights[i];
            if w <= 1e-3 {
                continue;
            }
            let resp = response(r, sd, pt.height_over_sea_m);
            if resp <= 0.0 {
                continue;
            }
            let share = if pw > 1.0 && wpow_sum > 0.0 { wland * libm::pow(w, pw) / wpow_sum } else { w };
            let (n, p) = self.term_bounds[i];
            neg += share * resp * n;
            pos += share * resp * p;
        }
        (neg * self.file.relief_scale.abs(), pos * self.file.relief_scale.abs())
    }

    /// The relief at a point (metres, unpinned): each recipe with a weight, at its driver response.
    pub fn relief(&self, pt: &PointIn, fall: &dyn Fn(f64, i64, i64) -> [f64; 2]) -> f64 {
        self.relief_unscaled(pt, fall) * self.file.relief_scale
    }

    fn relief_unscaled(&self, pt: &PointIn, fall: &dyn Fn(f64, i64, i64) -> [f64; 2]) -> f64 {
        let sd = slope_deg(pt.grad);
        let mut out = 0.0;
        let mut shared: Option<[f64; 3]> = None;
        // round 2's height blend: each recipe's value and log-weight bias
        let mut vals = [(0.0f64, 0.0f64); MAX_RECIPES];
        let mut nv = 0;
        let wland: f64 = pt.recipe_weights.iter().sum::<f64>().min(1.0);
        // round 2's contrast blend: the weights raised to `blend_power` and normalised (a recipe with a small weight shows a vanishing share of its
        // relief: no rock channel cut into a meadow), times the land weight
        let pw = self.file.blend_power;
        let wpow_sum: f64 = if pw > 1.0 { pt.recipe_weights.iter().map(|w| libm::pow(w.max(0.0), pw)).sum() } else { 0.0 };
        for (i, r) in self.file.recipes.iter().enumerate() {
            let w = pt.recipe_weights[i];
            if w <= 1e-3 {
                continue;
            }
            let resp = response(r, sd, pt.height_over_sea_m);
            if resp <= 0.0 {
                continue;
            }
            let v = match (self.method, &self.exemplars) {
                (Method::Stamps, Some(ex)) if band_min_cell() <= 8.0 * r.stamp_texel_m => stamp_relief(self.seed, i, r, ex, pt, fall),
                (Method::Stamps, Some(_)) => 0.0,
                _ if self.file.shared_warp > 0.0 && !self.plans[0].warp.is_empty() => {
                    let w = *shared.get_or_insert_with(|| warp_unit(&self.plans[0], pt));
                    noise_relief_plan_with(r, &self.plans[i], pt, Some(w))
                }
                _ => noise_relief_plan(r, &self.plans[i], pt),
            };
            if self.file.blend_m > 0.0 {
                if nv < MAX_RECIPES {
                    vals[nv] = (resp * v, resp * v + self.file.blend_m * libm::log(w));
                    nv += 1;
                }
            } else {
                if pw > 1.0 && wpow_sum > 0.0 {
                    out += wland * libm::pow(w, pw) / wpow_sum * resp * v;
                } else {
                    out += w * resp * v;
                }
            }
        }
        if self.file.blend_m > 0.0 && nv > 0 {
            // the highest biased value wins; within `blend_soft_m` of it the recipes mix by the square of their lead (C1 across a switch)
            let top = vals[..nv].iter().map(|x| x.1).fold(f64::NEG_INFINITY, f64::max);
            let d = self.file.blend_soft_m.max(1e-6);
            let (mut num, mut den) = (0.0, 0.0);
            for &(v, sb) in &vals[..nv] {
                let a = (sb - (top - d)).max(0.0);
                let a = a * a;
                num += a * v;
                den += a;
            }
            // where the recipes' weights sum under 1 (no recipe applies) the relief fades with their sum
            out = wland * num / den;
        }
        out
    }
}

/// The run's relief, from `PLANET_RELIEF` (`off`, `noise`, `stamps`, `sub12`) and `PLANET_RELIEF_RECIPE` (the recipe file; default
/// `spikes/local-relief/recipes.txt` under the working directory). Installed by the world that knows the table (`install`), read by every field built after.
static ACTIVE: RwLock<Option<Arc<LocalRelief>>> = RwLock::new(None);

/// The recipe file of the run.
pub fn recipe_path() -> std::path::PathBuf {
    std::env::var("PLANET_RELIEF_RECIPE")
        .map_or_else(|_| std::path::PathBuf::from("spikes/local-relief/recipes.txt"), std::path::PathBuf::from)
}

/// Builds the run's relief from the environment and installs it; `Ok(None)` when the switch is off.
pub fn install_from_env(table: SurfaceMaterialTable, seed: u64, radius_m: f64) -> Result<Option<Arc<LocalRelief>>, String> {
    let mode = std::env::var("PLANET_RELIEF").unwrap_or_default();
    let (method, sub12) = match mode.as_str() {
        "" | "off" => {
            *ACTIVE.write().unwrap() = None;
            return Ok(None);
        }
        "noise" => (Method::Noise, false),
        "stamps" => (Method::Stamps, false),
        "sub12" => (Method::Noise, true),
        other => return Err(format!("PLANET_RELIEF is off, noise, stamps or sub12, not `{other}`")),
    };
    let path = recipe_path();
    let text = std::fs::read_to_string(&path).map_err(|e| format!("the relief recipe {}: {e}", path.display()))?;
    let guard = std::env::var("PLANET_RELIEF_GUARD").map_or(true, |v| v != "0");
    let lr = Arc::new(LocalRelief::new(method, sub12, &text, table, seed, radius_m, guard)?);
    *ACTIVE.write().unwrap() = Some(lr.clone());
    Ok(Some(lr))
}

/// Re-reads the recipe file into a new relief of the same method (the reload): its key changes, so every field built after keys new tiles.
pub fn reload() -> Result<Option<Arc<LocalRelief>>, String> {
    let cur = ACTIVE.read().unwrap().clone();
    let Some(cur) = cur else { return Ok(None) };
    let path = recipe_path();
    let text = std::fs::read_to_string(&path).map_err(|e| format!("the relief recipe {}: {e}", path.display()))?;
    let lr = Arc::new(LocalRelief::new(cur.method, cur.sub12, &text, cur.table.clone(), cur.seed, cur.radius_m, cur.guard)?);
    *ACTIVE.write().unwrap() = Some(lr.clone());
    Ok(Some(lr))
}

/// SPIKE-166's cost switches (`PLANET_RELIEF_PROF`, bits): 1 no layer gradient, 2 fixed material weights, 4 the inputs alone, 8 nothing.
pub fn prof() -> u32 {
    static P: OnceLock<u32> = OnceLock::new();
    *P.get_or_init(|| std::env::var("PLANET_RELIEF_PROF").ok().and_then(|v| v.parse().ok()).unwrap_or(0))
}

/// The lithology of a seed (round 2's hardness driver), made once a process.
pub fn lithology_of(seed: u64) -> Arc<crate::lithology::Lithology> {
    static MADE: OnceLock<RwLock<Vec<(u64, Arc<crate::lithology::Lithology>)>>> = OnceLock::new();
    let lock = MADE.get_or_init(|| RwLock::new(Vec::new()));
    if let Some((_, l)) = lock.read().unwrap().iter().find(|(s, _)| *s == seed) {
        return l.clone();
    }
    let mut w = lock.write().unwrap();
    if let Some((_, l)) = w.iter().find(|(s, _)| *s == seed) {
        return l.clone();
    }
    let l = Arc::new(crate::lithology::Lithology::new(&crate::classes::ClassSource::new(seed), 8));
    w.push((seed, l.clone()));
    l
}

/// The installed relief, if any.
pub fn active() -> Option<Arc<LocalRelief>> {
    ACTIVE.read().unwrap().clone()
}

/// Installs a relief directly (probes and tests).
pub fn set_active(lr: Option<Arc<LocalRelief>>) {
    *ACTIVE.write().unwrap() = lr;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perlin_rms_is_about_a_half_and_its_derivative_matches_differences() {
        let mut ss = 0.0;
        let n = 20000;
        for k in 0..n {
            let p = [unit(hash3(k, 1, 2, 3)) * 1000.0, unit(hash3(k, 4, 5, 6)) * 1000.0, unit(hash3(k, 7, 8, 9)) * 1000.0];
            let (v, d) = perlin_world(p, 37.0, 3, 11);
            ss += v * v;
            let e = 1e-4;
            for a in 0..3 {
                let mut q = p;
                q[a] += e;
                let mut r = p;
                r[a] -= e;
                let fd = (perlin_world(q, 37.0, 3, 11).0 - perlin_world(r, 37.0, 3, 11).0) / (2.0 * e);
                assert!((fd - d[a]).abs() < 1e-5, "derivative {a}: {fd} vs {}", d[a]);
            }
        }
        let rms = (ss / n as f64).sqrt();
        assert!((rms - 0.5).abs() < 0.08, "rms {rms}");
    }

    #[test]
    fn the_hex_blend_is_continuous_and_its_weights_vanish_at_the_far_edge() {
        let mut last: Option<f64> = None;
        for k in 0..4000 {
            let p = [k as f64 * 0.05, 13.0 + k as f64 * 0.031];
            let t = hex_taps(p, 100.0);
            let s: f64 = t.iter().map(|x| x.2).sum();
            assert!(s > 0.0);
            let blend: f64 = t.iter().map(|x| x.2 / s * (x.0 * 7 + x.1 * 3) as f64).sum();
            if let Some(l) = last {
                assert!((blend - l).abs() < 1.0, "jump at {k}: {l} -> {blend}");
            }
            last = Some(blend);
        }
    }

    #[test]
    fn the_recipe_parser_reads_sections_and_refuses_unknown_keys() {
        let f = parse_recipes("[recipe rock]\namplitude_m = 6\nbasis = billow\nslope_deg = 20, 35, 90, 91\n[material]\nrock = rock\nscree = rock 0.5\nshore = none\n")
            .unwrap();
        assert_eq!(f.recipes.len(), 1);
        assert_eq!(f.map.len(), 2);
        assert_eq!(f.recipes[0].basis, Basis::Billow);
        assert!(parse_recipes("[recipe a]\nfoo = 1\n").unwrap_err().contains("foo"));
        assert!(parse_recipes("[material]\nrock = nothing\n").unwrap_err().contains("nothing"));
    }
    #[test]
    fn the_node_factors_give_the_material_function_at_any_slope() {
        let table = SurfaceMaterialTable::earth();
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../spikes/local-relief/recipes.txt")).unwrap();
        let lr = LocalRelief::new(Method::Noise, false, &text, table.clone(), 14, 6.371e6, true).unwrap();
        for k in 0..400i64 {
            let u = |c: i64| unit(hash3(k, c, 3, 5));
            let v = [0.0, u(1) * 3000.0 - 50.0, 0.0, u(2) * 40.0 - 15.0, u(3) * 2500.0, u(4) * 3.0, u(5), u(6), 0.0, 0.0, u(7)];
            let f = node_factors(&table, &v);
            for c in [1.0, 0.93, 0.85, 0.78, 0.71, 0.6, 0.4] {
                let mut vc = v;
                vc[0] = c;
                let want = lr.recipe_weights(&crate::surface_material::material_weights(&table, &vc, None));
                let got = lr.weights_from_factors(&f, c);
                for (a, b) in want.iter().zip(&got) {
                    assert!((a - b).abs() < 1e-12, "case {k} slope {c}: {want:?} vs {got:?}");
                }
            }
        }
    }
}
