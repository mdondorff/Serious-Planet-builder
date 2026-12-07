//! SPIKE-156 (S-GroundTex-1 E4, spike code, never merged): the shift of the snowline and the lapse edge per level pair on `lod-step` of the material bench (REND-073): the ramp (35N, 100E; 4,800 m over 40 km northward) under the
//! bench's own climate (`height_climate` over its heights, 9 x 9 per tile). Truth = `temperature_c` at the point's exact bench height; `I_l` = the bilinear of the level-l tile's 9 x 9 block as the fragment stage reads it.
//! shift = `|I_a - I_b| / |grad truth|` at the points within `--band` K of `--t0`; lapse edges = the steepest quarter of the gradient. Writes `pairs.csv`.
//! `cargo run --release -p planet --example ground_inputs_lodstep -- [--levels 8..17] [--step-m 100] [--t0 -4.5] [--band 2.5] [--gmin 0.0001] [--threads 8] [--out DIR]`.
use std::collections::HashMap;
use std::path::PathBuf;

use planet::materialbench::{feature, MaterialBench};
use planet_core::cube::{direction_to_face, TangentWarp};
use planet_core::{Face, TileId, Vec3};
use planet_generators::climate::ClimateTexture;
use planet_generators::global::temperature_c;
use planet_generators::height::HeightField;

const R: f64 = planet_core::EARTH_RADIUS_M;

fn tile_of(face: Face, u: f64, v: f64, level: u8) -> (TileId, f32, f32) {
    let n = (1u64 << level) as f64;
    let (sx, sy) = ((u + 1.0) / 2.0 * n, (v + 1.0) / 2.0 * n);
    let (x, y) = ((sx.floor().max(0.0) as u32).min((1u32 << level) - 1), (sy.floor().max(0.0) as u32).min((1u32 << level) - 1));
    (TileId::new(face, level, x, y).expect("a tile"), (sx - f64::from(x)) as f32, (sy - f64::from(y)) as f32)
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (mut threads, mut lo, mut hi, mut step) = (8usize, 8u8, 17u8, 100.0f64);
    let (mut t0, mut band, mut gmin) = (-4.5f64, 2.5f64, 0.0001f64);
    let mut out = PathBuf::from("target/ground-inputs-lodstep");
    let mut it = a.iter();
    while let Some(k) = it.next() {
        let v = it.next().expect("a value").clone();
        match k.as_str() {
            "--threads" => threads = v.parse().unwrap(),
            "--levels" => {
                let (l, h) = v.split_once("..").unwrap();
                (lo, hi) = (l.parse().unwrap(), h.parse().unwrap());
            }
            "--step-m" => step = v.parse().unwrap(),
            "--t0" => t0 = v.parse().unwrap(),
            "--band" => band = v.parse().unwrap(),
            "--gmin" => gmin = v.parse().unwrap(),
            "--out" => out = PathBuf::from(v),
            o => panic!("unknown {o}"),
        }
    }
    std::fs::create_dir_all(&out).unwrap();
    let seed = 14u64;
    let bench = MaterialBench::new(seed, R);
    let f = feature("lod-step").unwrap();
    let (la, lo_r) = (f.lat_deg.to_radians(), f.lon_deg.to_radians());
    let anchor = Vec3::new(la.cos() * lo_r.cos(), la.cos() * lo_r.sin(), la.sin());
    let north = Vec3::new(-la.sin() * lo_r.cos(), -la.sin() * lo_r.sin(), la.cos());
    let east = Vec3::new(-lo_r.sin(), lo_r.cos(), 0.0);
    let at = |s: f64, e: f64| -> Vec3 {
        let p = anchor + north * (s / R) + east * (e / R);
        let n = (p.x * p.x + p.y * p.y + p.z * p.z).sqrt();
        Vec3::new(p.x / n, p.y / n, p.z / n)
    };
    let temp = |s: f64, e: f64| -> f64 {
        let d = at(s, e);
        temperature_c(seed, d, bench.height_m(d))
    };
    // the window: 50 km northward from the ramp's start, 30 km across
    let mut pts: Vec<(f64, f64)> = Vec::new();
    let mut s = -25_000.0;
    while s <= 25_000.0 {
        let mut e = -15_000.0;
        while e <= 15_000.0 {
            pts.push((s, e));
            e += step;
        }
        s += step;
    }
    let truths: Vec<(f64, f64)> = planet_core::par::map(&threads, pts.len(), &|k| {
        let (s, e) = pts[k];
        let gs = (temp(s + step, e) - temp(s - step, e)) / (2.0 * step);
        let ge = (temp(s, e + step) - temp(s, e - step)) / (2.0 * step);
        (temp(s, e), gs.hypot(ge))
    });
    let sel: Vec<usize> = (0..pts.len()).filter(|&k| (truths[k].0 - t0).abs() <= band && truths[k].1 >= gmin).collect();
    println!(
        "{} points; truth {:.1} .. {:.1} C; {} within {band} K of {t0} C with |grad| >= {gmin}",
        pts.len(),
        truths.iter().map(|t| t.0).fold(f64::MAX, f64::min),
        truths.iter().map(|t| t.0).fold(f64::MIN, f64::max),
        sel.len()
    );
    let mut gs: Vec<f64> = sel.iter().map(|&k| truths[k].1).collect();
    let g75 = pct(&mut gs, 0.75);
    println!("gradient p50 {:.5} p75 {:.5} p95 {:.5} K/m", pct(&mut gs, 0.5), g75, pct(&mut gs, 0.95));
    let levels: Vec<u8> = (lo..=hi).collect();
    let mut reads: Vec<Vec<f64>> = Vec::new();
    let mut texel_m: Vec<f64> = Vec::new();
    for &lv in &levels {
        let place: Vec<(TileId, f32, f32)> = sel
            .iter()
            .map(|&k| {
                let (face, u, v) = direction_to_face(&TangentWarp, at(pts[k].0, pts[k].1));
                tile_of(face, u, v, lv)
            })
            .collect();
        let mut index: HashMap<TileId, usize> = HashMap::new();
        let mut ids: Vec<TileId> = Vec::new();
        for (id, _, _) in &place {
            index.entry(*id).or_insert_with(|| {
                ids.push(*id);
                ids.len() - 1
            });
        }
        let tex: Vec<ClimateTexture> = planet_core::par::map(&threads, ids.len(), &|k| bench.climate(&TangentWarp, ids[k]));
        reads.push(place.iter().map(|(id, u, v)| f64::from(tex[index[id]].sample(*u, *v).0)).collect());
        let (e0, e1) = (ids[0].sample_direction(&TangentWarp, 8, 0, 0), ids[0].sample_direction(&TangentWarp, 8, 8, 0));
        texel_m.push((e0.x * e1.x + e0.y * e1.y + e0.z * e1.z).clamp(-1.0, 1.0).acos() * R / 8.0);
        println!("level {lv}: {} tiles, texel {:.0} m", ids.len(), texel_m.last().unwrap());
    }
    let mut csv = String::from("kind,level_a,level_b,texel_a_m,texel_b_m,subset,n,dT_p50_K,dT_p95_K,shift_p50_m,shift_p95_m,shift_max_m\n");
    let subsets: [(&str, Box<dyn Fn(f64) -> bool>); 2] = [("all", Box::new(|_| true)), ("lapse-edge(top-quarter-gradient)", Box::new(move |g| g >= g75))];
    for (sname, keep) in &subsets {
        let idx: Vec<usize> = (0..sel.len()).filter(|&i| keep(truths[sel[i]].1)).collect();
        for l in 0..levels.len() - 1 {
            let (mut dts, mut sh): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
            for &i in &idx {
                let dt = (reads[l][i] - reads[l + 1][i]).abs();
                dts.push(dt);
                sh.push(dt / truths[sel[i]].1);
            }
            csv.push_str(&format!(
                "pair,{},{},{:.0},{:.0},{sname},{},{:.3},{:.3},{:.1},{:.1},{:.1}\n",
                levels[l], levels[l + 1], texel_m[l], texel_m[l + 1], idx.len(), pct(&mut dts, 0.5), pct(&mut dts, 0.95), pct(&mut sh, 0.5), pct(&mut sh, 0.95), pct(&mut sh, 1.0)
            ));
        }
        for l in 0..levels.len() {
            let (mut dts, mut sh): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
            for &i in &idx {
                let dt = (reads[l][i] - truths[sel[i]].0).abs();
                dts.push(dt);
                sh.push(dt / truths[sel[i]].1);
            }
            csv.push_str(&format!(
                "vs-truth,{},,{:.0},,{sname},{},{:.3},{:.3},{:.1},{:.1},{:.1}\n",
                levels[l], texel_m[l], idx.len(), pct(&mut dts, 0.5), pct(&mut dts, 0.95), pct(&mut sh, 0.5), pct(&mut sh, 0.95), pct(&mut sh, 1.0)
            ));
        }
    }
    std::fs::write(out.join("pairs.csv"), &csv).unwrap();
    println!("{csv}");
}
