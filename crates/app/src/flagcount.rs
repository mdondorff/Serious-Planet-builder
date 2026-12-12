//! Spike only (S-GroundTex-6 E1 step 2, `spike/sgt6-e1`): the per-tile one-material flag's coverage at a pose, sampled on the CPU with the authoritative
//! material function (GEN-221). Per plan node: a 9 x 9 grid of directions, each at five break-up values. Two rules: one layer (every sample has the same
//! top layer and the second layer's sum under the set blend's cut, `s2 / (s1 + 0.02) < 0.03`) and one material (every sample has the same top material
//! with weight at least 1 - 0.005: the flag-on-against-off gate of 2/255 needs it, the lead 2026-12-12). Sampling can miss a second material between
//! samples, so the shares are upper bounds of a conservative rule's. Weights: by node, by area (4^-level) and by projected screen pixels (the 8 x 8
//! sample quads on the ground, projected with the pose's camera and clipped to the screen; occlusion ignored). `PLANET_SPIKE_FLAG_COUNT`, spike builds only.
use planet_core::cube::TangentWarp;
use planet_core::TileId;
use planet_frame::Camera;
use planet_generators::height::HeightField;
use planet_generators::surface_material::{driver_vector, material_weights, MaterialSources, SeaLiquid};
use planet_world_def::{BodyId, WorldDefinition};
use std::collections::BTreeMap;

pub fn enabled() -> bool {
    std::env::var_os("PLANET_SPIKE_FLAG_COUNT").is_some()
}

const RES: u32 = 8;
const EPS: f64 = 0.005;

/// The projected screen area in pixels of a node's sample grid (quads clipped to the NDC square; points behind the camera drop their quad).
fn pixels(camera: &Camera, points: &[[f64; 3]], size: (u32, u32)) -> f64 {
    let n = (RES + 1) as usize;
    let eye = camera.position.0;
    let ndc: Vec<Option<(f64, f64)>> = points
        .iter()
        .map(|p| {
            let rel = planet_core::Vec3::new(p[0] - eye.x, p[1] - eye.y, p[2] - eye.z);
            let c = camera.project(rel);
            (c[3] > 1e-3).then(|| ((c[0] / c[3]).clamp(-1.0, 1.0), (c[1] / c[3]).clamp(-1.0, 1.0)))
        })
        .collect();
    let mut area = 0.0;
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let q = [ndc[j * n + i], ndc[j * n + i + 1], ndc[(j + 1) * n + i + 1], ndc[(j + 1) * n + i]];
            if q.iter().any(Option::is_none) {
                continue;
            }
            let q: Vec<(f64, f64)> = q.iter().map(|x| x.unwrap()).collect();
            let mut s = 0.0;
            for k in 0..4 {
                let (a, b) = (q[k], q[(k + 1) % 4]);
                s += a.0 * b.1 - b.0 * a.1;
            }
            area += 0.5 * s.abs();
        }
    }
    area * f64::from(size.0) * f64::from(size.1) / 4.0
}

/// One pose's line: per rule the flaggable share by nodes, area and pixels, and the alpine-style level breakdown for the one-material rule.
#[allow(clippy::too_many_arguments)]
pub fn count(
    def: &WorldDefinition,
    field: &dyn HeightField,
    nodes: &[(TileId, u8)],
    pbr: &[(Option<String>, f32, f32)],
    radius_m: f64,
    sea_level_m: f64,
    camera: &Camera,
    size: (u32, u32),
) -> Result<String, String> {
    let table = def.surface_material(BodyId::PLANET);
    let mut names: Vec<String> = Vec::new();
    let layer_of: Vec<Option<usize>> = (0..table.materials.len())
        .map(|i| {
            pbr.get(i).and_then(|p| p.0.clone()).map(|n| match names.iter().position(|x| *x == n) {
                Some(k) => k,
                None => {
                    names.push(n);
                    names.len() - 1
                }
            })
        })
        .collect();
    let grid = planet_generators::ocean::OceanGrid::zeros(64);
    let sea = SeaLiquid { ocean: &grid, ocean_identity: 1, level_m: sea_level_m };
    let sources = MaterialSources { field, channels: None, liquid: &sea };
    // [rule][weight]: nodes, area, pixels; totals in [2]
    let mut flag = [[0.0f64; 3]; 2];
    let mut total = [0.0f64; 3];
    let mut by_level: BTreeMap<u8, (usize, usize)> = BTreeMap::new();
    for &(tile, level) in nodes {
        let (mut top_layer, mut top_mat): (Option<usize>, Option<usize>) = (None, None);
        let (mut one_layer, mut one_mat) = (true, true);
        let mut points = Vec::with_capacity(((RES + 1) * (RES + 1)) as usize);
        for l in 0..=RES {
            for k in 0..=RES {
                let d = tile.sample_direction(&TangentWarp, RES, k, l);
                let h = field.height(d);
                let r = radius_m + h.max(sea_level_m);
                points.push([d.x * r, d.y * r, d.z * r]);
                if !(one_layer || one_mat) {
                    continue;
                }
                let rule = def.region_surface_type_at(BodyId::PLANET, d).map_err(|e| e.to_string())?;
                let mut v = driver_vector(&sources, radius_m, sea_level_m, d)?;
                for br in [0.0, 0.25, 0.5, 0.75, 1.0] {
                    v[10] = br;
                    let w = material_weights(&table, &v, rule);
                    // one material: the same top material at every sample, at least 1 - EPS
                    let (mi, mw) = w.iter().enumerate().fold((0usize, -1.0f64), |b, (i, (_, x))| if *x > b.1 { (i, *x) } else { b });
                    if mw < 1.0 - EPS || top_mat.is_some_and(|t| t != mi) {
                        one_mat = false;
                    }
                    top_mat = Some(mi);
                    // one layer
                    let mut sums = vec![0.0f64; names.len().max(1)];
                    for (i, (_, x)) in w.iter().enumerate() {
                        if let Some(Some(layer)) = layer_of.get(i) {
                            sums[*layer] += x;
                        }
                    }
                    let (mut s1, mut i1, mut s2) = (-1.0f64, 0usize, 0.0f64);
                    for (i, s) in sums.iter().enumerate() {
                        if *s > s1 {
                            s2 = s1.max(0.0);
                            s1 = *s;
                            i1 = i;
                        } else if *s > s2 {
                            s2 = *s;
                        }
                    }
                    if s2 / (s1 + 0.02) >= 0.03 || top_layer.is_some_and(|t| t != i1) {
                        one_layer = false;
                    }
                    top_layer = Some(i1);
                }
            }
        }
        let wts = [1.0, libm::pow(0.25, f64::from(level)), pixels(camera, &points, size)];
        for (t, x) in total.iter_mut().zip(wts) {
            *t += x;
        }
        for (rule, ok) in [one_layer, one_mat].into_iter().enumerate() {
            if ok {
                for (f, x) in flag[rule].iter_mut().zip(wts) {
                    *f += x;
                }
            }
        }
        let e = by_level.entry(level).or_insert((0, 0));
        e.1 += 1;
        if one_mat {
            e.0 += 1;
        }
    }
    let pct = |rule: usize, w: usize| 100.0 * flag[rule][w] / total[w].max(1e-300);
    let levels: Vec<String> = by_level.iter().map(|(l, (f, n))| format!("{l}:{f}/{n}")).collect();
    Ok(format!(
        "flag count (sampled, upper bounds): {} nodes, {:.0} px; one layer {:.1} % nodes {:.1} % area {:.1} % px; one material {:.1} % nodes {:.1} % area {:.1} % px; one-material by level {}",
        nodes.len(),
        total[2],
        pct(0, 0),
        pct(0, 1),
        pct(0, 2),
        pct(1, 0),
        pct(1, 1),
        pct(1, 2),
        levels.join(" ")
    ))
}
