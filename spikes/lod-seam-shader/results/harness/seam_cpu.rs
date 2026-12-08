//! E3 harness (S-GroundTex-1): what the terrain shader reads at one world point from the compact tile of level L, and how the shading changes from L to L+1.
//! CPU twin of the shader's `tile_normal`, `tile_climate` and the albedo of `shade_lit`; same tiles as the renderer (`compact_tile_field`). Not a measurement.
use planet::materialbench::{feature, MaterialBench, FEATURES};
use planet_core::cube::{direction_to_face, TangentWarp};
use planet_core::{TileId, Vec3};
use planet_frame::look::shading::AlbedoParams;
use planet_generators::climate::f16_to_f32;
use planet_generators::compact::{compact_tile_field, oct_decode, unpack_normal};

const R: f64 = planet_core::EARTH_RADIUS_M;

/// What the shader reads at `d` from the tile of `level`: (normal, temperature, precipitation).
fn read(field: &MaterialBench, d: Vec3, level: u8) -> ([f64; 3], f64, f64) {
    let map = &TangentWarp;
    let id = TileId::from_direction(map, d, level);
    let tile = compact_tile_field(field, map, id, 32, R);
    let (_, s, t) = direction_to_face(map, d);
    let (s0, s1, t0, t1) = id.bounds();
    let (u, v) = (((s - s0) / (s1 - s0)).clamp(0.0, 1.0), ((t - t0) / (t1 - t0)).clamp(0.0, 1.0));
    // the normal: bilinear of the four texel normals of the cell (REND-068)
    let (x, y) = (u * 32.0, v * 32.0);
    let (a, b) = ((x as usize).min(31), (y as usize).min(31));
    let (wx, wy) = (x - a as f64, y - b as f64);
    let n_at = |i: usize, j: usize| {
        let e = unpack_normal(tile.texels[j * 33 + i][1]);
        let n = oct_decode(e);
        [f64::from(n[0]), f64::from(n[1]), f64::from(n[2])]
    };
    let (n00, n10, n01, n11) = (n_at(a, b), n_at(a + 1, b), n_at(a, b + 1), n_at(a + 1, b + 1));
    let mut n = [0.0; 3];
    for k in 0..3 {
        n[k] = (n00[k] * (1.0 - wx) + n10[k] * wx) * (1.0 - wy) + (n01[k] * (1.0 - wx) + n11[k] * wx) * wy;
    }
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let n = n.map(|c| c / l);
    // the climate: bilinear of the 9 x 9 block
    let (cx, cy) = (u * 8.0, v * 8.0);
    let (ca, cb) = ((cx as usize).min(7), (cy as usize).min(7));
    let (cwx, cwy) = (cx - ca as f64, cy - cb as f64);
    let c_at = |i: usize, j: usize| {
        let w = tile.climate_words[j * 9 + i];
        (f64::from(f16_to_f32((w & 0xffff) as u16)), f64::from(f16_to_f32((w >> 16) as u16)))
    };
    let (c00, c10, c01, c11) = (c_at(ca, cb), c_at(ca + 1, cb), c_at(ca, cb + 1), c_at(ca + 1, cb + 1));
    let mix = |p: f64, q: f64, r: f64, s: f64| (p * (1.0 - cwx) + q * cwx) * (1.0 - cwy) + (r * (1.0 - cwx) + s * cwx) * cwy;
    (n, mix(c00.0, c10.0, c01.0, c11.0), mix(c00.1, c10.1, c01.1, c11.1))
}

fn srgb(c: f64) -> f64 {
    let c = c.clamp(0.0, 1.0);
    255.0 * if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

struct Shaded {
    n: [f64; 3],
    t: f64,
    albedo8: [f64; 3],
    lit8: [f64; 3],
    cos: f64,
}

fn shade(field: &MaterialBench, d: Vec3, level: u8) -> Shaded {
    let (n, t, p) = read(field, d, level);
    let up = [d.x, d.y, d.z];
    let east = {
        let e = Vec3::new(-d.y, d.x, 0.0).normalized();
        e
    };
    let sun = {
        let v = Vec3::new(0.5 * d.x + 0.866 * east.x, 0.5 * d.y + 0.866 * east.y, 0.5 * d.z + 0.866 * east.z).normalized();
        [v.x, v.y, v.z]
    };
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cos = dot(n, up).clamp(0.0, 1.0);
    let h = field_height(field, d);
    let a = AlbedoParams::EARTH.albedo(t, p, cos, h);
    let ndl = dot(n, sun).max(0.0);
    Shaded { n, t, albedo8: a.map(srgb), lit8: a.map(|c| srgb(c * ndl)), cos }
}

fn field_height(field: &MaterialBench, d: Vec3) -> f64 {
    field.height_m(d)
}

fn offset(anchor: Vec3, along: Vec3, metres: f64) -> Vec3 {
    let a = metres / R;
    (anchor * a.cos() + along * a.sin()).normalized()
}

fn frame(at: Vec3) -> (Vec3, Vec3) {
    let east = Vec3::new(-at.y, at.x, 0.0).normalized();
    let north = at.cross(east).normalized();
    (north, east)
}

fn points(name: &str) -> Vec<(String, Vec3)> {
    let f = feature(name).unwrap();
    let a = Vec3::from_lat_lon(f.lat_deg.to_radians(), f.lon_deg.to_radians());
    let (north, east) = frame(a);
    let mut out = Vec::new();
    match name {
        "pad" => {
            for k in 0..40 {
                let (r, th) = (2400.0 * (k as f64 + 0.5) / 40.0, 2.399963 * k as f64);
                out.push((format!("r{r:.0}"), offset(offset(a, north, r * th.cos()), east, r * th.sin())));
            }
        }
        "cone" => {
            for k in 0..60 {
                let (r, th) = (200.0 + 2900.0 * (k as f64) / 60.0, 2.399963 * k as f64);
                out.push((format!("r{r:.0}"), offset(offset(a, north, r * th.cos()), east, r * th.sin())));
            }
        }
        "cube-edge" => {
            for k in 0..60 {
                let e = -2000.0 + 4000.0 * (k as f64) / 59.0;
                out.push((format!("e{e:.0}"), offset(offset(a, north, 300.0 * (k % 5) as f64), east, e)));
            }
        }
        _ => {
            for k in 0..90 {
                let s = -22_000.0 + 44_000.0 * (k as f64) / 89.0;
                let e = if k % 2 == 0 { 0.0 } else { 8_000.0 };
                out.push((format!("s{s:.0}"), offset(offset(a, north, s), east, e)));
            }
        }
    }
    out
}

fn main() {
    let field = MaterialBench::new(7, R);
    println!("feature,level,point,dn_mrad,dcos,dT_C,albedo8,lit8,cos,T");
    let mut summary: Vec<String> = Vec::new();
    for f in FEATURES {
        let pts = points(f.name);
        for level in 9u8..=19 {
            let (mut dn, mut dalb, mut dlit, mut dt): (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>) = (vec![], vec![], vec![], vec![]);
            for (label, d) in &pts {
                let (a, b) = (shade(&field, *d, level), shade(&field, *d, level + 1));
                let ang = (a.n[0] * b.n[0] + a.n[1] * b.n[1] + a.n[2] * b.n[2]).clamp(-1.0, 1.0).acos() * 1000.0;
                let alb = (0..3).map(|k| (a.albedo8[k] - b.albedo8[k]).abs()).fold(0.0, f64::max);
                let lit = (0..3).map(|k| (a.lit8[k] - b.lit8[k]).abs()).fold(0.0, f64::max);
                println!("{},{level}-{},{label},{ang:.4},{:.6},{:.4},{alb:.3},{lit:.3},{:.4},{:.2}", f.name, level + 1, (a.cos - b.cos).abs(), (a.t - b.t).abs(), a.cos, a.t);
                dn.push(ang);
                dalb.push(alb);
                dlit.push(lit);
                dt.push((a.t - b.t).abs());
            }
            let max = |v: &Vec<f64>| v.iter().copied().fold(0.0, f64::max);
            summary.push(format!(
                "{:10} {level:2}->{:2}  normal max {:8.3} mrad  dT max {:7.4} C  albedo8 max {:6.2}  lit8 max {:6.2}  (points {})",
                f.name,
                level + 1,
                max(&dn),
                max(&dt),
                max(&dalb),
                max(&dlit),
                pts.len()
            ));
        }
    }
    eprintln!("{}", summary.join("\n"));
}
