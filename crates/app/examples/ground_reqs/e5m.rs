//! S-GroundTex-3 E5: D2's bars on the two methods' CPU twins (`e5.rs`), with the oracles E5-O1 to E5-O4 and E5-O6 of the package's header.
use super::e5::{
    self, cell_frame, face_plane, hash01, library, plane_stretch, plane_weights, planes, sample, GRASS, ROCK, SCREE, SNOW, SOIL,
};
use super::{
    add, base_albedo, bedding_with, crest_with, dot, frame_at, lit, luma, mul, pair_stat, pattern, pct, places, secondary_peak, smooth,
    tilted, unit, weights, Method, Rng, R, V3,
};

pub fn run(what: &str, points: usize) {
    let all = what == "e5";
    if all || what == "e5-oracles" {
        oracles();
    }
    if all || what == "e5-stretch" {
        stretch_cells();
    }
    if all || what == "e5-repeat" {
        repeat_m();
    }
    if all || what == "e5-crest" {
        // the photo sets' texels are 1.4 to 2.7 mm: the pair statistic needs a pitch under a quarter of a texel (0.3 mm, the same footprint)
        crest_with(&[(Method::M1(ROCK), "m1-rock"), (Method::M2(ROCK), "m2-rock"), (Method::M2(GRASS), "m2-grass")], 60, 0.0003, 0.8, 0.65);
    }
    if all || what == "e5-bedding" {
        bedding_with(&[(Method::M1(ROCK), "m1-rock"), (Method::M2(ROCK), "m2-rock")], points);
    }
    if all || what == "e5-drift" {
        drift_m(points);
    }
    if what == "e5-fade" {
        fade_m(points);
    }
    if all || what == "e5-edge" {
        edge_m();
    }
    if all || what == "e5-seam" {
        seam_m();
    }
    if all || what == "e5-cost" {
        cost();
    }
    if what == "e5-cuts" {
        cuts_m(points);
    }
}

/// S-GroundTex-5 E5's own measures (run with and without `PLANET_SPIKE_E5_CUT`):
/// - `tap2`'s step: rock and grass mixed length-preserving on the 37-degree slope, the grass at weight 0.1 to 0.5; the relative change of the lit
///   luminance between two points 2 mm apart (a cell edge of a one-tap set shows as a heavier tail), its p99, p99.9 and max, at a 2 mm footprint;
/// - `tile1`'s share: on REND-083's ramp (20 -> 50 deg over 200 m, the break-up at a 0.5 m footprint) and on a 5-degree pad, the share of square
///   tiles of 8 to 64 m on which every point's second material weight (normalised over the six) is under 0.03 (level 11's fade: then one set is read).
fn cuts_m(points: usize) {
    let lib = library();
    let (_, d) = places()[2];
    let (east, north) = frame_at(d);
    let sun = unit(add(mul(d, 0.5), mul(east, 0.866)));
    let cs_half = (0.62f64 + 0.86) / 2.0;
    let th = cs_half.acos();
    let (n, _, _) = tilted(d, th, 0.7);
    println!(
        "## E5 tap2: the 2 mm step of the lit luminance of a rock + grass mix (cut {:?})",
        std::env::var("PLANET_SPIKE_E5_CUT").unwrap_or_default()
    );
    println!("grass_w,mean_rel_step,p99,p999,max");
    for wg in [0.1, 0.2, 0.3, 0.4, 0.5] {
        let wr = 1.0 - wg;
        let lum = |p: V3| {
            let (ar, nr, _) = e5::with_set_w(wr, || e5::m2_detail(&lib[ROCK], p, n, 0.002, R));
            let (ag, ng, _) = e5::with_set_w(wg, || e5::m2_detail(&lib[GRASS], p, n, 0.002, R));
            let a = add(mul(ar, wr), mul(ag, wg));
            let ns = add(mul(nr, wr), mul(ng, wg));
            luma(a) * dot(ns, sun).max(0.0)
        };
        let mut rng = super::Rng(23);
        let mut steps = Vec::with_capacity(points);
        let mut mean = 0.0;
        for _ in 0..points {
            let p = add(mul(d, R), add(mul(east, rng.next() * 64.0), mul(north, rng.next() * 64.0)));
            let (l0, l1) = (lum(p), lum(add(p, mul(east, 0.002))));
            mean += l0;
            steps.push((l1 - l0).abs());
        }
        mean /= points as f64;
        steps.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let q = |f: f64| steps[((steps.len() - 1) as f64 * f) as usize] / mean;
        let avg = steps.iter().sum::<f64>() / steps.len() as f64 / mean;
        println!("{wg},{avg:.4},{:.4},{:.4},{:.4}", q(0.99), q(0.999), steps.last().unwrap() / mean);
    }
    println!("## E5 tile1: share of tiles with one material (second weight under 0.03 at every 0.5 m point)");
    println!("ground,tile_m,tiles,one_material_share");
    let second = |cs: f64| {
        let w = weights(cs.clamp(0.0, 1.0));
        let s: f64 = w.iter().sum();
        let mut v: Vec<f64> = w.iter().map(|x| x / s.max(1e-12)).collect();
        v.sort_by(|a, b| b.partial_cmp(a).unwrap());
        v[1]
    };
    let grounds: [(&str, &(dyn Fn(f64) -> f64 + Sync)); 2] =
        [("ramp 20-50 deg", &|x: f64| (20.0 + 30.0 * x / 200.0f64).to_radians()), ("pad 5 deg", &|_x: f64| 5f64.to_radians())];
    for (gname, slope_at) in grounds {
        let (nx, ny, dx) = (400usize, 128usize, 0.5);
        let sec: Vec<f64> = super::par_rows(nx * ny, &|k: usize| {
            let (i, j) = (k % nx, k / nx);
            let (x, y) = (i as f64 * dx, j as f64 * dx);
            let p = add(mul(d, R), add(mul(east, x), mul(north, y)));
            second(slope_at(x).cos() + breakup(p, 0.5))
        });
        for tile in [8.0, 16.0, 32.0, 64.0f64] {
            let t = (tile / dx) as usize;
            let (tx, ty) = (nx / t, ny / t);
            let mut one = 0usize;
            for bj in 0..ty {
                for bi in 0..tx {
                    let worst = (0..t)
                        .flat_map(|j| (0..t).map(move |i| (bi * t + i, bj * t + j)))
                        .map(|(i, j)| sec[j * nx + i])
                        .fold(0.0, f64::max);
                    if worst < 0.03 {
                        one += 1;
                    }
                }
            }
            println!("{gname},{tile},{},{:.3}", tx * ty, one as f64 / (tx * ty).max(1) as f64);
        }
    }
}

fn oracles() {
    println!("## E5 oracles");
    // E5-O1: the library loads, and the validator refuses what it should
    let lib = library();
    for s in lib.iter() {
        println!(
            "O1 set {}: {} px, period {} m, bedded {}, mean albedo ({:.3}, {:.3}, {:.3}), normal length dev p99 {:.4}, z below 0 {:.4} %",
            s.name,
            s.albedo.size,
            s.period_m,
            s.bedded,
            s.mean_albedo[0],
            s.mean_albedo[1],
            s.mean_albedo[2],
            s.normal_len_p99_dev,
            100.0 * s.normal_neg_z_share
        );
    }
    let src = std::path::Path::new(e5::LIBRARY).join("Grass004");
    let tmp = std::env::temp_dir().join(format!("e5-o1-{}", std::process::id()));
    let fresh = |tag: &str| -> std::path::PathBuf {
        let d = tmp.join(tag).join("Grass004");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for f in ["manifest.txt", "Grass004_1K-PNG_Color.png", "Grass004_1K-PNG_NormalGL.png", "Grass004_1K-PNG_Roughness.png"] {
            std::fs::copy(src.join(f), d.join(f)).unwrap();
        }
        d
    };
    let ok = e5::load_set(&fresh("ok"), "Grass004", 1.5, false).is_ok();
    let d = fresh("byte");
    let mut b = std::fs::read(d.join("Grass004_1K-PNG_Color.png")).unwrap();
    let k = b.len() / 2;
    b[k] ^= 1;
    std::fs::write(d.join("Grass004_1K-PNG_Color.png"), b).unwrap();
    let e_byte = e5::load_set(&d, "Grass004", 1.5, false).err().unwrap_or_default();
    let d = fresh("licence");
    let m = std::fs::read_to_string(d.join("manifest.txt")).unwrap().replace("licence CC0 1.0", "licence CC-BY 4.0");
    std::fs::write(d.join("manifest.txt"), m).unwrap();
    let e_lic = e5::load_set(&d, "Grass004", 1.5, false).err().unwrap_or_default();
    let d = fresh("missing");
    std::fs::remove_file(d.join("Grass004_1K-PNG_Roughness.png")).unwrap();
    let e_miss = e5::load_set(&d, "Grass004", 1.5, false).err().unwrap_or_default();
    // a normal map with its z flipped: re-encode the NormalGL with blue inverted and re-pin it in the copy's manifest
    let d = fresh("flipz");
    let png = std::fs::read(d.join("Grass004_1K-PNG_NormalGL.png")).unwrap();
    let mut dec = png::Decoder::new(std::io::Cursor::new(&png[..]));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let info = r.next_frame(&mut buf).unwrap();
    let ch = info.color_type.samples();
    for px in buf.chunks_mut(ch) {
        px[2] = 255 - px[2];
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, info.width, info.height);
        enc.set_color(info.color_type);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&buf[..info.buffer_size()]).unwrap();
    }
    let old = std::fs::read_to_string(d.join("manifest.txt")).unwrap();
    let line = old.lines().find(|l| l.ends_with(" Grass004_1K-PNG_NormalGL.png")).unwrap().to_string();
    let newline = format!("file {} {} Grass004_1K-PNG_NormalGL.png", e5::sha256_hex(&out), out.len());
    std::fs::write(d.join("manifest.txt"), old.replace(&line, &newline)).unwrap();
    std::fs::write(d.join("Grass004_1K-PNG_NormalGL.png"), &out).unwrap();
    let e_flip = e5::load_set(&d, "Grass004", 1.5, false).err().unwrap_or_default();
    let _ = std::fs::remove_dir_all(&tmp);
    let o1 =
        ok && e_byte.contains("differs") && e_lic.contains("licence") && e_miss.contains("Roughness") && e_flip.contains("points down");
    println!(
        "O1 {}: accepts the set {ok}; a changed byte: {e_byte:?}; a licence: {e_lic:?}; a missing map: {e_miss:?}; z flipped: {e_flip:?}",
        if o1 { "PASS" } else { "FAIL" }
    );

    // E5-O2: the sampler
    let set = &lib[GRASS];
    let map = &set.albedo;
    let texel = set.period_m / map.size as f64;
    let mut rng = Rng(3);
    let mut worst0 = 0.0f64;
    let mut worst1 = 0.0f64;
    for _ in 0..200 {
        let (x, y) = ((rng.next() * map.size as f64) as usize, (rng.next() * map.size as f64) as usize);
        let (u, v) = ((x as f64 + 0.5) / map.size as f64, (y as f64 + 0.5) / map.size as f64);
        let s0 = sample(map, u, v, texel * 0.5, set.period_m);
        worst0 = worst0.max((0..3).map(|c| (s0[c] - f64::from(map.levels[0][y * map.size + x][c])).abs()).fold(0.0, f64::max));
        let (x1, y1) = (x / 2, y / 2);
        let n1 = map.size / 2;
        let (u1, v1) = ((x1 as f64 + 0.5) / n1 as f64, (y1 as f64 + 0.5) / n1 as f64);
        let s1 = sample(map, u1, v1, texel * 2.0, set.period_m);
        let boxm: Vec<f64> = (0..3)
            .map(|c| {
                let l = &map.levels[0];
                let s = map.size;
                0.25 * f64::from(
                    l[2 * y1 * s + 2 * x1][c]
                        + l[2 * y1 * s + 2 * x1 + 1][c]
                        + l[(2 * y1 + 1) * s + 2 * x1][c]
                        + l[(2 * y1 + 1) * s + 2 * x1 + 1][c],
                )
            })
            .collect();
        worst1 = worst1.max((0..3).map(|c| (s1[c] - boxm[c]).abs()).fold(0.0, f64::max));
    }
    let full: Vec<f64> =
        (0..3).map(|c| map.levels[0].iter().map(|t| f64::from(t[c])).sum::<f64>() / (map.size * map.size) as f64).collect();
    let top = (0..3).map(|c| (f64::from(map.levels.last().unwrap()[0][c]) - full[c]).abs()).fold(0.0, f64::max);
    let o2 = worst0 < 1e-9 && worst1 < 1e-6 && top < 1.0 / 255.0;
    println!(
        "O2 {}: mip 0 at texel centres {worst0:.2e}; LOD 1 against the box mean {worst1:.2e}; last mip against the mean {top:.2e}",
        if o2 { "PASS" } else { "FAIL" }
    );

    // E5-O3: the plane weights
    let mut rng = Rng(9);
    let (mut sum_dev, mut step) = (0.0f64, 0.0f64);
    for _ in 0..20_000 {
        let d = unit([rng.next() - 0.5, rng.next() - 0.5, rng.next() - 0.5]);
        let (_, _, _, ax, _, _) = face_plane(mul(d, R));
        let up = d;
        let (e, n) = cell_frame(up, ax, e5::turn8(rng.next()));
        let pl = planes(up, e, n);
        let nrm = unit([rng.next() - 0.5, rng.next() - 0.5, rng.next() - 0.5]);
        let w = plane_weights(nrm, &pl);
        sum_dev = sum_dev.max((w.iter().sum::<f64>() - 1.0).abs());
        let turned = unit(add(nrm, mul(unit(super::cross(nrm, [0.3, 0.5, 0.8])), 1e-6)));
        let w2 = plane_weights(turned, &pl);
        step = step.max((0..5).map(|k| (w[k] - w2[k]).abs()).fold(0.0, f64::max));
    }
    let d = places()[2].1;
    let (_, _, _, ax, _, _) = face_plane(mul(d, R));
    let up = d;
    let (e, n) = cell_frame(up, ax, 3);
    let pl = planes(up, e, n);
    let one_up = plane_weights(up, &pl)[0];
    let one_v = plane_weights(pl[2].0, &pl)[2];
    let o3 = sum_dev < 1e-12 && one_up == 1.0 && one_v == 1.0;
    println!("O3 {}: sum - 1 at most {sum_dev:.1e}; a pure up normal gives the up plane {one_up}, a pure vertical normal its plane {one_v}; the largest weight step for a 1e-6 rad turn {step:.2e} (Lipschitz {:.1})", if o3 { "PASS" } else { "FAIL" }, step / 1e-6);

    // E5-O4: the pattern is a function of the world point (the cell hash of integers); the same point from two decompositions gives the same values
    let p = mul(d, R + 12.0);
    let q = add(mul(d, R), mul(d, 12.0));
    let (a1, n1, _) = e5::m2_detail(&lib[ROCK], p, d, 0.002, R);
    let (a2, n2, _) = e5::m2_detail(&lib[ROCK], q, d, 0.002, R);
    let dp = (0..3).map(|c| (a1[c] - a2[c]).abs().max((n1[c] - n2[c]).abs())).fold(0.0, f64::max);
    let hashes_equal = hash01(1, -7, 12, 3) == hash01(1, -7, 12, 3) && hash01(1, -7, 12, 3) != hash01(1, -7, 13, 3);
    println!(
        "O4 {}: the same point from two sums differs by {dp:.1e}; the hash is a function of (face, i, j, salt) only: {hashes_equal}",
        if dp < 1e-9 && hashes_equal { "PASS" } else { "FAIL" }
    );
}

/// REND-081 for the methods: the cell's planes at the point (the cell's up is the local up within a cell), over 72 azimuths and 8 cell turns.
fn stretch_cells() {
    println!("## REND-081 stretch of the methods' planes (white-box): worst active plane (weight over 0.05) and the weighted mean, 72 azimuths x 8 cell turns");
    println!("place,slope_deg,worst_active_max,weighted_mean_max,bar");
    for (pname, d) in places() {
        let (_, _, _, ax, _, _) = face_plane(mul(d, R));
        for slope in [0.0, 15.0, 30.0, 45.0, 54.7, 60.0, 75.0, 90.0f64] {
            let (mut worst, mut mean) = (0.0f64, 0.0f64);
            for t in 0..8 {
                let up = d;
                let (e, n) = cell_frame(up, ax, t as u32);
                let pl = planes(up, e, n);
                for k in 0..72 {
                    let (nrm, _, _) = tilted(d, slope.to_radians(), (k as f64 * 5.0).to_radians());
                    let w = plane_weights(nrm, &pl);
                    let st = plane_stretch(nrm, &pl);
                    let wa = (0..5).filter(|&i| w[i] > 0.05).map(|i| st[i]).fold(0.0, f64::max);
                    let wm: f64 = (0..5).map(|i| w[i] * st[i]).sum();
                    worst = worst.max(wa);
                    mean = mean.max(wm);
                }
            }
            let bar = if slope <= 30.0 { "worst <= 1.25" } else { "worst <= 1.75, mean <= 1.50" };
            println!("{pname},{slope},{worst:.3},{mean:.3},{bar}");
        }
    }
}

fn repeat_m() {
    println!("## REND-082 repetition of the methods: highest autocorrelation outside the central lobe (512 x 512 flat patch)");
    println!("# std_luma: the field's standard deviation (linear); under 1/255 (0.0039) the field is flat and the peak means nothing (E3 level 4's fade)");
    println!("method,set,range,pitch_m,peak,peak_lag_m,lobe_m,std_luma");
    let n = 512;
    let lib = library();
    for (mk, mname) in [(0usize, "m1"), (1, "m2")] {
        for set in [ROCK, GRASS, SCREE, SOIL, SNOW] {
            for (range, pitch, foot) in [("near", 0.125, 0.005), ("aerial", 4.0, 1.0)] {
                let (_, d) = places()[2];
                let (east, north) = frame_at(d);
                let p0 = mul(d, R);
                let field: Vec<f64> = super::par_rows(n * n, &|k: usize| {
                    let (r, c) = ((k / n) as f64, (k % n) as f64);
                    let p = add(p0, add(mul(east, c * pitch), mul(north, r * pitch)));
                    let a = if mk == 0 { e5::m1_sample(&lib[set], p, d, foot, R).0 } else { e5::m2_detail(&lib[set], p, d, foot, R).0 };
                    luma(a)
                });
                let (peak, lag, lobe) = secondary_peak(&field, n);
                let mean = field.iter().sum::<f64>() / field.len() as f64;
                let std = (field.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / field.len() as f64).sqrt();
                println!("{mname},{},{range},{pitch},{peak:.3},{:.2},{:.2},{std:.5}", lib[set].name, lag * pitch, lobe * pitch);
            }
        }
    }
}

/// The break-up's two octave cells in metres (the header's 6 m and 1.5 m; `edge_m` compares coarser pairs).
pub static BREAKUP_CELLS: std::sync::Mutex<(f64, f64)> = std::sync::Mutex::new((24.0, 6.0));

/// The break-up of the material boundary (#229): two value-noise octaves on the face plane, each faded by the footprint between 0.06 and
/// 0.25 of its cell, shifting the slope cosine by up to 0.08.
pub fn breakup(p: V3, foot: f64) -> f64 {
    let (c1, c2) = *BREAKUP_CELLS.lock().unwrap();
    let (face, x, y, _, _, _) = face_plane(p);
    let oct = |cell: f64, salt: u32| -> f64 {
        let f = 1.0 - smooth(0.06, 0.25, foot / cell);
        if f <= 0.0 {
            return 0.0;
        }
        let (gx, gy) = (x / cell, y / cell);
        let (i, j) = (gx.floor(), gy.floor());
        let (fx, fy) = (gx - i, gy - j);
        let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
        let c = |a: i64, b: i64| 2.0 * hash01(face.0, i as i64 + a, j as i64 + b, salt) - 1.0;
        let v = (c(0, 0) * (1.0 - sx) + c(1, 0) * sx) * (1.0 - sy) + (c(0, 1) * (1.0 - sx) + c(1, 1) * sx) * sy;
        v * f
    };
    0.08 * (0.65 * oct(c1, 21) + 0.35 * oct(c2, 22))
}

/// The variance one break-up octave holds per unit amplitude, averaged over a cell: lattice values uniform in [-1, 1] (variance 1/3) under the
/// smoothstep-bilinear interpolation (`int (1 - s)^2 + s^2 dx = 26/35` an axis): `1/3 x (26/35)^2 = 0.18395`.
const BREAKUP_NOISE_VAR: f64 = (1.0 / 3.0) * (26.0 / 35.0) * (26.0 / 35.0);

/// The variance the break-up's fade has taken out at `foot`, `sum (1 - f_i^2) a_i^2 var` (the octaves' amplitudes 0.08 x 0.65 and 0.08 x 0.35).
fn breakup_faded_var(foot: f64) -> f64 {
    let (c1, c2) = *BREAKUP_CELLS.lock().unwrap();
    let f = |cell: f64| (1.0 - smooth(0.06, 0.25, foot / cell)).max(0.0);
    let (f1, f2, a1, a2) = (f(c1), f(c2), 0.08 * 0.65, 0.08 * 0.35);
    ((1.0 - f1 * f1) * a1 * a1 + (1.0 - f2 * f2) * a2 * a2) * BREAKUP_NOISE_VAR
}

/// A mean-keeping fade (#232's candidate, an attribution only; the shader fades to zero): the faded variance returns as the expectation of the
/// weights over it, a three-point Gauss-Hermite rule (nodes 0 and `+-sqrt(3 v)`, weights 2/3 and 1/6).
fn breakup_weights_mean_keeping(cs: f64, p: V3, foot: f64) -> super::W {
    let b = breakup(p, foot);
    let v = breakup_faded_var(foot);
    let w = |c: f64| weights(c.clamp(0.0, 1.0));
    if v <= 0.0 {
        return w(cs + b);
    }
    let s = (3.0 * v).sqrt();
    let (w0, wp, wm) = (w(cs + b), w(cs + b + s), w(cs + b - s));
    std::array::from_fn(|k| (4.0 * w0[k] + wp[k] + wm[k]) / 6.0)
}

/// #232's attribution of the mixed rock/grass drift (sonnet-explorer, 2026-12-09): the shader's fade to zero against a mean-keeping fade on the
/// first runs' 64 m patch and the lead's 1 km one, and each patch's own mean of the break-up at 2 m (the 24 m octave shown, the 6 m one faded).
fn fade_m(points: usize) {
    println!("## #232 the break-up fade: mixed rock/grass (length-preserving) drift with the fade to zero and a mean-keeping fade; the patch mean of the break-up");
    println!("method,row,patch_m,max_rel_drift_pct,at_foot_m");
    let (_, d) = places()[2];
    let (east, _) = frame_at(d);
    let north = super::cross(d, east);
    let sun = unit(add(mul(d, 0.5), mul(east, 0.866)));
    let feet: Vec<f64> = (0..17).map(|i| 0.002 * (100.0f64 / 0.002).powf(i as f64 / 16.0)).collect();
    let lib = library();
    let cs_half = (0.62f64 + 0.86) / 2.0;
    let (n, _, _) = tilted(d, cs_half.acos(), 0.7);
    for patch in [64.0, 1000.0] {
        let point = |rng: &mut Rng| add(mul(d, R), add(mul(east, rng.next() * patch), mul(north, rng.next() * patch)));
        for (mk, mname) in [(0usize, "m1"), (1, "m2")] {
            for (row, keep) in [("fade to zero", false), ("mean-keeping", true)] {
                let means: Vec<f64> = feet
                    .iter()
                    .map(|&foot| {
                        let mut rng = Rng(17);
                        let mut s = 0.0;
                        for _ in 0..points {
                            let p = point(&mut rng);
                            let w = if keep {
                                breakup_weights_mean_keeping(cs_half, p, foot)
                            } else {
                                weights((cs_half + breakup(p, foot)).clamp(0.0, 1.0))
                            };
                            let (wr, wg) = (w[0] / (w[0] + w[2]).max(1e-12), w[2] / (w[0] + w[2]).max(1e-12));
                            let smp = |k: usize| {
                                if mk == 0 {
                                    e5::m1_sample(&lib[k], p, n, foot, R)
                                } else {
                                    e5::m2_sample(&lib[k], p, n, foot, R)
                                }
                            };
                            let (ar, nr, _) = smp(ROCK);
                            let (ag, ng, _) = smp(GRASS);
                            s += luma(add(mul(ar, wr), mul(ag, wg))) * dot(add(mul(nr, wr), mul(ng, wg)), sun).max(0.0);
                        }
                        s / points as f64
                    })
                    .collect();
                let far = *means.last().unwrap();
                let (mut worst, mut at) = (0.0f64, 0.0);
                for (i, m) in means.iter().enumerate() {
                    let r = 100.0 * (m / far - 1.0);
                    if r.abs() > worst.abs() {
                        worst = r;
                        at = feet[i];
                    }
                }
                println!("{mname},{row},{patch},{worst:.2},{at:.3}");
            }
        }
        let mut rng = Rng(17);
        let (mut s, mut s2) = (0.0, 0.0);
        for _ in 0..points {
            let b = breakup(point(&mut rng), 2.0);
            s += b;
            s2 += b * b;
        }
        let (m, rms) = (s / points as f64, (s2 / points as f64).sqrt());
        println!(
            "# patch {patch} m: the break-up at 2 m has mean {m:.5} and rms {rms:.5} (the distribution's rms {:.5})",
            (0.08 * 0.65) * BREAKUP_NOISE_VAR.sqrt()
        );
    }
}

fn drift_m(points: usize) {
    // The patch rule (the lead, 2026-12-09): the patch spans at least 40 cells of the coarsest break-up octave (24 m: 1 km); 64 m is the first
    // runs' patch, kept for the record (under 3 x 3 cells of the octave, and one M1 cell: a local offset, not a drift).
    for patch in [64.0, 1000.0] {
        drift_patch(points, patch);
    }
}

fn drift_patch(points: usize, patch: f64) {
    println!("## REND-087 luminance drift of the methods (and the break-up fade, #229): mean lit luminance (linear) at footprints 2 mm to 100 m against 100 m; patch {patch} m");
    println!("method,set,slope_deg,max_rel_drift_pct,at_foot_m");
    let (_, d) = places()[2];
    let (east, _) = frame_at(d);
    let sun = unit(add(mul(d, 0.5), mul(east, 0.866)));
    let feet: Vec<f64> = (0..17).map(|i| 0.002 * (100.0f64 / 0.002).powf(i as f64 / 16.0)).collect();
    let lib = library();
    let report = |label: &str, f: &dyn Fn(V3, f64) -> f64| {
        let means: Vec<f64> = feet
            .iter()
            .map(|&foot| {
                let mut rng = Rng(17);
                let mut s = 0.0;
                for _ in 0..points {
                    let p = add(mul(d, R), add(mul(east, rng.next() * patch), mul(super::cross(d, east), rng.next() * patch)));
                    s += f(p, foot);
                }
                s / points as f64
            })
            .collect();
        let far = *means.last().unwrap();
        let (mut worst, mut at) = (0.0f64, 0.0);
        for (i, m) in means.iter().enumerate() {
            let r = 100.0 * (m / far - 1.0);
            if r.abs() > worst.abs() {
                worst = r;
                at = feet[i];
            }
        }
        println!("{label},{worst:.2},{at:.3}");
    };
    for (mk, mname) in [(0usize, "m1"), (1, "m2")] {
        for set in [ROCK, GRASS, SCREE, SOIL, SNOW] {
            for slope in [0.0, 30.0f64] {
                let (n, _, _) = tilted(d, slope.to_radians(), 0.7);
                let label = format!("{mname},{},{slope}", lib[set].name);
                report(&label, &|p, foot| {
                    let (a, ns, _) =
                        if mk == 0 { e5::m1_sample(&lib[set], p, n, foot, R) } else { e5::m2_detail(&lib[set], p, n, foot, R) };
                    luma(a) * dot(ns, sun).max(0.0)
                });
                // attribution: the albedo alone (the geometric normal), and the normal alone (the set's mean albedo)
                report(&format!("{label} albedo-only"), &|p, foot| {
                    let (a, _, _) = if mk == 0 { e5::m1_sample(&lib[set], p, n, foot, R) } else { e5::m2_detail(&lib[set], p, n, foot, R) };
                    luma(a) * dot(n, sun).max(0.0)
                });
                report(&format!("{label} normal-only"), &|p, foot| {
                    let (_, ns, _) =
                        if mk == 0 { e5::m1_sample(&lib[set], p, n, foot, R) } else { e5::m2_detail(&lib[set], p, n, foot, R) };
                    luma(lib[set].mean_albedo) * dot(ns, sun).max(0.0)
                });
                // the normal strength s (the shader's rule): tone x mix(1, |n_t|, s), the cosine of normalize(mix(n, n_t / |n_t|, s))
                if slope > 0.0 {
                    for st in [0.5, 0.25] {
                        report(&format!("{label} strength {st}"), &|p, foot| {
                            let (a, ns, _) =
                                if mk == 0 { e5::m1_sample(&lib[set], p, n, foot, R) } else { e5::m2_detail(&lib[set], p, n, foot, R) };
                            let len = dot(ns, ns).sqrt().max(1e-9);
                            let nn = unit(add(mul(n, 1.0 - st), mul(ns, st / len)));
                            luma(a) * (1.0 + st * (len - 1.0)) * dot(nn, sun).max(0.0)
                        });
                    }
                }
            }
        }
        // the break-up's own fade: rock and grass mixed at the slope of half rock (its weights from the slope cosine plus the break-up)
        let cs_half = (0.62f64 + 0.86) / 2.0;
        let th = cs_half.acos();
        let (n, _, _) = tilted(d, th, 0.7);
        report(&format!("{mname},rock+grass with break-up,{:.1}", th.to_degrees()), &|p, foot| {
            let w = weights((cs_half + breakup(p, foot)).clamp(0.0, 1.0));
            let (wr, wg) = (w[0] / (w[0] + w[2]).max(1e-12), w[2] / (w[0] + w[2]).max(1e-12));
            let s = |k: usize| if mk == 0 { e5::m1_sample(&lib[k], p, n, foot, R) } else { e5::m2_detail(&lib[k], p, n, foot, R) };
            let (ar, nr, _) = e5::with_set_w(wr, || s(ROCK));
            let (ag, ng, _) = e5::with_set_w(wg, || s(GRASS));
            let a = add(mul(ar, wr), mul(ag, wg));
            let ns = unit(add(mul(nr, wr), mul(ng, wg)));
            luma(a) * dot(ns, sun).max(0.0)
        });
        // attribution: the blend length-preserving (no unit, the shader's rule), and the same without the break-up
        for (tag, bu) in [("length-preserving", true), ("length-preserving no break-up", false)] {
            report(&format!("{mname},rock+grass {tag},{:.1}", th.to_degrees()), &|p, foot| {
                let b = if bu { breakup(p, foot) } else { 0.0 };
                let w = weights((cs_half + b).clamp(0.0, 1.0));
                let (mut wr, mut wg) = (w[0] / (w[0] + w[2]).max(1e-12), w[2] / (w[0] + w[2]).max(1e-12));
                if planet_render::e5lib::ladder() >= 11 {
                    // E3 level 11: the weaker set fades out between 0.06 and 0.03 (e5.wgsl's rule)
                    let x = ((wr.min(wg) - 0.03) / 0.03).clamp(0.0, 1.0);
                    let fs = x * x * (3.0 - 2.0 * x);
                    if wr < wg {
                        wr *= fs;
                        wg = 1.0 - wr;
                    } else {
                        wg *= fs;
                        wr = 1.0 - wg;
                    }
                }
                let s = |k: usize| if mk == 0 { e5::m1_sample(&lib[k], p, n, foot, R) } else { e5::m2_detail(&lib[k], p, n, foot, R) };
                let (ar, nr, _) = e5::with_set_w(wr, || s(ROCK));
                let (ag, ng, _) = e5::with_set_w(wg, || s(GRASS));
                let a = add(mul(ar, wr), mul(ag, wg));
                let ns = add(mul(nr, wr), mul(ng, wg));
                luma(a) * dot(ns, sun).max(0.0)
            });
        }
    }
}

/// REND-083 with the break-up: a ramp of slope 20 -> 50 deg over 200 m (x), 100 m along it (y), cells of 0.25 m; (a) the band of the mean rock weight,
/// (b) the rms excursion of the main rock region's edge and its correlation length, and the island-size distribution (connected regions cut off from
/// their side).
fn edge_m() {
    println!("## REND-083 the methods' rock/grass edge with the break-up (amplitude 0.08 of the cosine; octaves 6 m and 1.5 m)");
    let (_, d) = places()[2];
    let (east, north) = frame_at(d);
    let (nx, ny, dx) = (800usize, 400usize, 0.25);
    let slope_at = |x: f64| (20.0 + 30.0 * x / 200.0f64).to_radians();
    for cells in [(6.0, 1.5), (12.0, 4.0), (24.0, 6.0)] {
        *BREAKUP_CELLS.lock().unwrap() = cells;
        println!("# break-up octaves {} m and {} m", cells.0, cells.1);
        for foot in [0.005, 0.5, 2.0] {
            let rock: Vec<bool> = super::par_rows(nx * ny, &|k: usize| {
                let (i, j) = (k % nx, k / nx);
                let (x, y) = (i as f64 * dx, j as f64 * dx);
                let th = slope_at(x);
                let p = add(mul(d, R), add(mul(east, x), mul(north, y)));
                let w = weights((th.cos() + breakup(p, foot)).clamp(0.0, 1.0));
                if w[0] / (w[0] + w[2]).max(1e-12) > 0.5 {
                    1.0
                } else {
                    0.0
                }
            })
            .into_iter()
            .map(|v| v > 0.5)
            .collect();
            // the mean weight's band (no break-up: the table's own)
            let wr = |x: f64| {
                let w = weights(slope_at(x).cos());
                w[0] / (w[0] + w[2]).max(1e-12)
            };
            let cross = |t: f64| (1..nx).find(|&i| wr((i - 1) as f64 * dx) < t && wr(i as f64 * dx) >= t).map(|i| i as f64 * dx).unwrap();
            let (x10, x90) = (cross(0.1), cross(0.9));
            // connected components (4-neighbour) of rock and of grass
            let mut label = vec![usize::MAX; nx * ny];
            let mut comps: Vec<(bool, usize, bool, bool)> = Vec::new(); // (rock, cells, touches x = 0, touches x = max)
            for start in 0..nx * ny {
                if label[start] != usize::MAX {
                    continue;
                }
                let id = comps.len();
                let kind = rock[start];
                let mut stack = vec![start];
                label[start] = id;
                let (mut cells, mut left, mut right) = (0usize, false, false);
                while let Some(c) = stack.pop() {
                    cells += 1;
                    let (i, j) = (c % nx, c / nx);
                    left |= i == 0;
                    right |= i == nx - 1;
                    let mut push = |q: usize| {
                        if label[q] == usize::MAX && rock[q] == kind {
                            label[q] = id;
                            stack.push(q);
                        }
                    };
                    if i > 0 {
                        push(c - 1);
                    }
                    if i + 1 < nx {
                        push(c + 1);
                    }
                    if j > 0 {
                        push(c - nx);
                    }
                    if j + 1 < ny {
                        push(c + nx);
                    }
                }
                comps.push((kind, cells, left, right));
            }
            // islands: rock regions not touching the rock side (x max), grass regions not touching the grass side (x = 0)
            let mut diam: Vec<f64> = comps
                .iter()
                .filter(|c| (c.0 && !c.3) || (!c.0 && !c.2))
                .map(|c| (4.0 * c.1 as f64 * dx * dx / std::f64::consts::PI).sqrt())
                .collect();
            let main_rock = comps.iter().enumerate().filter(|(_, c)| c.0 && c.3).max_by_key(|(_, c)| c.1).map(|(k, _)| k);
            let mut edge_x: Vec<f64> = Vec::new();
            if let Some(mr) = main_rock {
                for j in 0..ny {
                    if let Some(i) = (0..nx).find(|&i| label[j * nx + i] == mr) {
                        edge_x.push(i as f64 * dx);
                    }
                }
            }
            let mean = edge_x.iter().sum::<f64>() / edge_x.len().max(1) as f64;
            let rms = (edge_x.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / edge_x.len().max(1) as f64).sqrt();
            let corr = (1..edge_x.len())
                .find(|&l| {
                    let c: f64 =
                        (0..edge_x.len() - l).map(|i| (edge_x[i] - mean) * (edge_x[i + l] - mean)).sum::<f64>() / (edge_x.len() - l) as f64;
                    c / (rms * rms).max(1e-12) < (-1.0f64).exp()
                })
                .map(|l| l as f64 * dx)
                .unwrap_or(f64::NAN);
            let n_isl = diam.len();
            let under1 = diam.iter().filter(|&&x| x < 1.0).count();
            let under2 = diam.iter().filter(|&&x| x < 2.0).count();
            let (p10, p50, mx) = if diam.is_empty() {
                (f64::NAN, f64::NAN, f64::NAN)
            } else {
                (pct(&mut diam, 0.1), pct(&mut diam, 0.5), pct(&mut diam, 1.0))
            };
            println!(
            "foot {foot} m: (a) band {:.1} deg, {:.1} m; (b) edge rms {rms:.2} m, correlation {corr:.2} m; islands {n_isl} (under 1 m: {under1}, under 2 m: {under2}), diameter p10 {p10:.2} m, p50 {p50:.2} m, max {mx:.2} m",
            (slope_at(x90) - slope_at(x10)).to_degrees(),
            x90 - x10
        );
        }
    }
    *BREAKUP_CELLS.lock().unwrap() = (24.0, 6.0);
}

/// A seam check at a cube edge (the lattice changes there; the cross-fade band of the header is not built in this twin): the lit pairs across the edge.
fn seam_m() {
    println!("## The methods across a cube edge (the lattice is the face's): lit pairs at 0.3 mm (footprint 0.3 mm) across the edge, against the same statistic 1 m inside");
    println!("method,set,edge_over2_pct,edge_max,inside_over2_pct,inside_max");
    let lib = library();
    let mut rng = Rng(77);
    for (mk, mname) in [(0usize, "m1"), (1, "m2")] {
        for set in [ROCK, GRASS] {
            let (mut edge, mut inside) = (Vec::new(), Vec::new());
            for _ in 0..400 {
                let t = rng.next() * 1.4 - 0.7;
                let d = unit([1.0, t, 1.0]); // on the edge between the +x and +z faces
                let across = unit(super::sub([1.0, 0.0, -1.0], mul(d, dot([1.0, 0.0, -1.0], d))));
                let (east, _) = frame_at(d);
                let at = |s: f64| {
                    let p = add(mul(d, R), mul(across, s));
                    let up = unit(p);
                    let a = if mk == 0 { e5::m1_sample(&lib[set], p, up, 0.0003, R) } else { e5::m2_detail(&lib[set], p, up, 0.0003, R) };
                    lit(a.1, up, east, base_albedo(Method::M2(set), [1.0; 3]), a.0)
                };
                let quad = |s0: f64| pair_stat([at(s0 - 0.00045), at(s0 - 0.00015), at(s0 + 0.00015), at(s0 + 0.00045)]);
                edge.push(quad(0.0));
                inside.push(quad(1.0));
            }
            let share = |v: &[f64]| 100.0 * v.iter().filter(|&&x| x > 2.0).count() as f64 / v.len() as f64;
            let mx = |v: &[f64]| v.iter().copied().fold(0.0, f64::max);
            println!("{mname},{},{:.1},{:.1},{:.1},{:.1}", lib[set].name, share(&edge), mx(&edge), share(&inside), mx(&inside));
        }
    }
    let _ = pattern;
}

/// REND-088 (a): the static count on the worst path (texture samples a fragment, two materials).
fn cost() {
    println!("## REND-088 (a) texture samples a fragment, worst path, two materials (albedo and normal-roughness maps)");
    println!("method,interior,cell_edge,cell_corner,cube_edge_band,bar");
    // M1: one cell inside, two along a border, four at a corner; up to two planes; two maps; two materials
    println!("m1,{},{},{},{},24", 1 * 2 * 2 * 2, 2 * 2 * 2 * 2, 4 * 2 * 2 * 2, 2 * 4 * 2 * 2 * 2);
    // M2: three taps always; up to two planes; two maps; two materials
    println!("m2,{},{},{},{},24", 3 * 2 * 2 * 2, 3 * 2 * 2 * 2, 3 * 2 * 2 * 2, 2 * 3 * 2 * 2 * 2);
    println!("# up to two planes: the band of 0.10 admits a third plane only where three are within 0.10 of the best (the octant diagonal); the count with three planes is half as much again");
}
