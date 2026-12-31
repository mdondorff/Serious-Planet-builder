//! Cached direct 102 m evaluation of `inputs.base(d)` (stage 1 reference) and runtime `e3p` read helper.

use std::path::{Path, PathBuf};

use planet_core::cube::face_to_direction;
use planet_core::{Face, TangentWarp, Vec3};
use planet_generators::bake::inputs::BakeInputs;

pub fn par_fill_f32(out: &mut [f32], w: usize, threads: usize, f: &(dyn Fn(usize) -> f64 + Sync)) {
    let h = out.len() / w;
    let rows = h.div_ceil(threads.max(1)).max(1);
    std::thread::scope(|s| {
        for (k, chunk) in out.chunks_mut(rows * w).enumerate() {
            s.spawn(move || {
                let base_idx = k * rows * w;
                for (c, v) in chunk.iter_mut().enumerate() {
                    *v = f(base_idx + c) as f32;
                }
            });
        }
    });
}

/// Direction of local L-grid cell `(x, y)` on a face with `nloc` cells per edge.
#[inline]
pub fn local_dir(face: Face, nloc: usize, x: usize, y: usize) -> Vec3 {
    let n = nloc as f64;
    face_to_direction(&TangentWarp, face, 2.0 * (x as f64 + 0.5) / n - 1.0, 2.0 * (y as f64 + 0.5) / n - 1.0)
}

/// Evaluates `inputs.base(d)` directly on the `w x h` L-grid starting at `(x0, y0)`, using a disk cache under `cache_dir`.
/// Thread-count independent (each cell evaluated independently).
pub fn load_or_eval_ref_base(
    inputs: &BakeInputs,
    seed: u64,
    face: Face,
    nloc: usize,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    threads: usize,
    cache_dir: &Path,
) -> Result<(Vec<f32>, bool), String> {
    let fname = format!("ref_base_s{seed}_f{}_{x0}_{y0}_{w}x{h}.f32", face.0);
    let path: PathBuf = cache_dir.join(fname);
    let expected_bytes = w * h * 4;
    if path.exists() {
        let bytes = std::fs::read(&path).map_err(|e| format!("read cache {}: {e}", path.display()))?;
        if bytes.len() == expected_bytes {
            let vals: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            return Ok((vals, true));
        }
    }
    let t_eval = std::time::Instant::now();
    let mut out = vec![0.0f32; w * h];
    par_fill_f32(&mut out, w, threads, &|p| {
        let x = x0 + p % w;
        let y = y0 + p / w;
        inputs.base(local_dir(face, nloc, x, y))
    });
    crate::cost_audit::add_ns(&crate::cost_audit::C1.base_ref_ns, t_eval);
    crate::cost_audit::add_cnt(&crate::cost_audit::C1.base_ref_samples, (w * h) as u64);
    std::fs::create_dir_all(cache_dir).map_err(|e| format!("mkdir {}: {e}", cache_dir.display()))?;
    let mut raw = Vec::with_capacity(expected_bytes);
    for &v in &out {
        raw.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(&path, raw).map_err(|e| format!("write cache {}: {e}", path.display()))?;
    Ok((out, false))
}

/// Evaluates `2 x 2` area-averaged `inputs.base(d)` over each `102 m` cell of `[x0..x0+w) x [y0..y0+h)` (Spec v14 Rule 7),
/// disk-cached under `cache_dir`. Thread-count independent.
pub fn load_or_eval_avg102_2x2(
    inputs: &BakeInputs,
    seed: u64,
    face: Face,
    nloc: usize,
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    threads: usize,
    cache_dir: &Path,
) -> Result<(Vec<f32>, bool), String> {
    let fname = format!("avg102_2x2_s{seed}_f{}_{x0}_{y0}_{w}x{h}.f32", face.0);
    let path: PathBuf = cache_dir.join(fname);
    let expected_bytes = w * h * 4;
    if path.exists() {
        let bytes = std::fs::read(&path).map_err(|e| format!("read cache {}: {e}", path.display()))?;
        if bytes.len() == expected_bytes {
            let vals: Vec<f32> = bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            return Ok((vals, true));
        }
    }
    let t_eval = std::time::Instant::now();
    let nf = nloc as f64;
    let mut out = vec![0.0f32; w * h];
    par_fill_f32(&mut out, w, threads, &|p| {
        let x = (x0 + p % w) as f64;
        let y = (y0 + p / w) as f64;
        let mut sum = 0.0f64;
        for sj in 0..2 {
            let t = 2.0 * (y + (sj as f64 + 0.5) * 0.5) / nf - 1.0;
            for si in 0..2 {
                let s = 2.0 * (x + (si as f64 + 0.5) * 0.5) / nf - 1.0;
                sum += inputs.base(face_to_direction(&TangentWarp, face, s, t));
            }
        }
        sum * 0.25
    });
    crate::cost_audit::add_ns(&crate::cost_audit::C1.base_102_ns, t_eval);
    crate::cost_audit::add_cnt(&crate::cost_audit::C1.base_102_samples, (4 * w * h) as u64);
    std::fs::create_dir_all(cache_dir).map_err(|e| format!("mkdir {}: {e}", cache_dir.display()))?;
    let mut raw = Vec::with_capacity(expected_bytes);
    for &v in &out {
        raw.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(&path, raw).map_err(|e| format!("write cache {}: {e}", path.display()))?;
    Ok((out, false))
}
