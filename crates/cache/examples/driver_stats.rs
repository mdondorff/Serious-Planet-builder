//! SPIKE-153 / S-Erosion-8 E1 (spike, read only): the K5 drivers of a region at its regional cells (every `--stride`-th cell): K (carve factor times lithology K times vegetation), uplift U/K, the Budyko runoff weight,
//! precipitation and temperature, as percentiles, plus the base's height. Usage: `driver_stats --seed N --regions FILE --name NAME [--stride 16] [--threads T]`.
use planet_cache::global_store::class_inputs;
use planet_cache::regions_file::{base_lattice, region_inputs_id, BakeArgs, RegionLayout, RegionsFile};
use planet_core::{TangentWarp, Vec3};
use planet_generators::bake::face::FaceSpec;
use planet_generators::global::read_elevation_c1;

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * p) as usize]
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let stride: usize = match args.iter().position(|a| a == "--stride") {
        Some(at) => {
            let v = args[at + 1].parse().expect("--stride");
            args.drain(at..=at + 1);
            v
        }
        None => 16,
    };
    // `--window FACE I0,I1,J0,J1` reads a window of regional cells (bl_dump's) instead of a region of the file
    let window = args.iter().position(|a| a == "--window").map(|at| {
        let w = (args[at + 1].parse::<u8>().expect("FACE"), args[at + 2].split(',').map(|v| v.parse::<usize>().expect("I0,I1,J0,J1")).collect::<Vec<_>>());
        args.drain(at..=at + 2);
        w
    });
    let a = BakeArgs::parse(&args).unwrap_or_else(|e| panic!("{e}"));
    let (def, seed, radius_m) = a.definition().unwrap_or_else(|e| panic!("{e}"));
    let layout = RegionLayout::PRODUCTION;
    let threads = a.threads.max(1);
    let (entry, spec) = match window {
        Some((face, r)) => {
            let entry = planet_cache::regions_file::RegionEntry { name: "window".into(), face, tiles_per_edge: layout.tiles_per_edge(), i0: 0, j0: 0, i1: 0, j1: 0 };
            let mut spec = entry.region_spec(&layout, seed, radius_m, threads, region_inputs_id(&def, seed), false);
            spec.region = (r[0], r[1], r[2], r[3]);
            spec.margin = 0;
            (entry, spec)
        }
        None => {
            let file = RegionsFile::read(&a.regions).unwrap_or_else(|e| panic!("{e}"));
            let entry = file.regions.iter().find(|e| a.name.as_ref().is_none_or(|n| *n == e.name)).expect("no such region").clone();
            let spec = entry.region_spec(&layout, seed, radius_m, threads, region_inputs_id(&def, seed), a.rivers);
            (entry, spec)
        }
    };
    let inputs = class_inputs(&def, seed, threads);
    inputs.lithology();
    let orography = inputs.orography();
    let lattice = base_lattice(&def, &spec, threads);
    let base = |d: Vec3| -> f64 { read_elevation_c1(&lattice, &TangentWarp, d).map(f64::from).unwrap_or_else(|e| panic!("{e}")) };
    let face_spec = FaceSpec { face: spec.face, cells: spec.regional, radius_m: spec.radius_m, sea_level: 0.0, seed: spec.seed, halo: 0 };
    let (i0, i1, j0, j1) = spec.region;
    let (mut zs, mut ks, mut cf, mut ck, mut us, mut rs, mut ps, mut ts) = (vec![], vec![], vec![], vec![], vec![], vec![], vec![], vec![]);
    let _ = TangentWarp;
    let mut j = j0;
    while j <= j1 {
        let mut i = i0;
        while i <= i1 {
            let d = face_spec.halo_direction(i as i64, j as i64);
            let z = base(d);
            if z > 0.0 {
                let c = inputs.carve_factor(d);
                let k = inputs.climate_k(d, z).k;
                zs.push(z);
                cf.push(c);
                ck.push(k);
                ks.push(c * k);
                us.push(inputs.uplift_at(d));
                rs.push(inputs.runoff_weight(d));
                ps.push(orography.precipitation_mm(d));
                ts.push(orography.temperature_c(d));
            }
            i += stride;
        }
        j += stride;
    }
    println!("region {}: {} land samples (stride {stride}) of the regional cells", entry.name, zs.len());
    for (name, v) in [("base z (m)", &mut zs), ("K = carve x climate_k", &mut ks), ("carve_factor", &mut cf), ("climate_k.k", &mut ck), ("uplift U/K", &mut us), ("runoff weight", &mut rs), ("precipitation (mm)", &mut ps), ("temperature (C)", &mut ts)] {
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        println!("  {name}: mean {mean:.4}, p10 {:.4}, p50 {:.4}, p90 {:.4}", pct(v, 0.1), pct(v, 0.5), pct(v, 0.9));
    }
}
