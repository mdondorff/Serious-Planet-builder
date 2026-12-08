//! Tier B: the terrain shader's fine-channel atlas read runs from a compute entry of the product module (STRM-090, REND-074, TEST-221): `atlas_cells` (the plane's own bilinear read of a node's slot, each texel decoded to metres
//! before the mix, and at level 11 the blend of the fine read and the parent's block quadrant by the morph factor) and `tile_channels` over it, against their f64 twin. Class: presentation data (ADR 0035).
//!
//! Declared bounds (set before the cases; CON-31: a failure is a finding, never a looser bound):
//! - the read: |GPU - twin| <= 1e-5 of the channel's full scale (deposit 451.6 m, fill 256 m, erosion depth 1,024 m). The codes decode exactly in f32 (`round` of the unorm texel, a square over a constant), the mix of values below
//!   the scale adds a few roundings (6e-8 relative each), and the cell position `x = uv n - 0.5` is f32: for a node of up to 48 cells it is exact to about 4e-6 cells (a product and a difference, ulp 3.8e-6 at 48), and the
//!   random codes of this test make a neighbouring cell differ by up to a full scale, so the read is off by up to 4e-6 of the full scale at the worst. The first declaration was 1e-6 (the position's error was not counted); its
//!   first run measured 1.06e-6 at a cell centre, a finding of that derivation, not a loosened bound: the corrected bound is the arithmetic's, with a margin of two;
//! - at a cell's centre (weights 0 and 1) the read is the decode of the cell's texel;
//! - `tile_channels` is the read's fill and erosion depth capped at the block's 64 m (GEN-126: the shading consumes no more);
//! - a texel without a value (alpha 0) among the four makes the read absent (present 0), and `tile_channels` then reads the blocks (here zero);
//! - a node with no slot word reads nothing from the atlas.
//!
//! The functions are the shader's own (`planet_render::ground_probe::probe_atlas_read`).

use planet_generators::channel_atlas::{slot_word, texel_metres, MIP_INTERVALS, MIP_SIDE, SLOT_BYTES, SLOT_H, SLOT_W};
use planet_render::ground_probe::{probe_atlas_read, AtlasCase};
use planet_render::{AdapterPolicy, GpuContext};

const FULL_SCALE: [f64; 3] = [451.5625, 256.0, 1024.0];
const BOUND: f64 = 1e-5;
/// The slots of the test atlas: the first row of the renderer's grid (32 columns of `SLOT_W` texels).
const COLS: usize = 32;

fn rng(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// A slot of `n` cells: random codes in the `n + 2` squared texels and, when `mip`, in the 5 by 5 texels of the parent's block quadrant; `hole` makes one fine texel valueless (alpha 0).
fn slot(next: &mut impl FnMut() -> f64, n: usize, mip: bool, hole: Option<(usize, usize)>) -> Vec<u8> {
    let mut out = vec![0u8; SLOT_BYTES];
    let mut put = |x: usize, y: usize, t: [u8; 4]| {
        let at = (y * SLOT_W + x) * 4;
        out[at..at + 4].copy_from_slice(&t);
    };
    for j in 0..n + 2 {
        for i in 0..n + 2 {
            let a = if hole == Some((i, j)) { 0 } else { 255 };
            put(i, j, [(next() * 256.0) as u8, (next() * 256.0) as u8, (next() * 256.0) as u8, a]);
        }
    }
    if mip {
        for j in 0..MIP_SIDE {
            for i in 0..MIP_SIDE {
                put(i, SLOT_W + j, [(next() * 256.0) as u8, (next() * 256.0) as u8, (next() * 256.0) as u8, 255]);
            }
        }
    }
    out
}

/// The twin of `atlas_read`: the plane's bilinear read of the image at `origin` of `cells` cells (the fine image, or the mip below it), each texel decoded to metres, mixed in f64; `None` where one of the four has no value.
fn twin_read(atlas: &[u8], origin: (usize, usize), cells: usize, uv: [f64; 2]) -> Option<[f64; 3]> {
    let (x, y) = (uv[0].clamp(0.0, 1.0) * cells as f64 - 0.5, uv[1].clamp(0.0, 1.0) * cells as f64 - 0.5);
    let (fx, fy) = (libm::floor(x), libm::floor(y));
    let (wx, wy) = (x - fx, y - fy);
    let at = |dx: i64, dy: i64| -> ([f64; 3], bool) {
        let (tx, ty) = (origin.0 as i64 + fx as i64 + 1 + dx, origin.1 as i64 + fy as i64 + 1 + dy);
        let i = (ty as usize * COLS * SLOT_W + tx as usize) * 4;
        let t = [atlas[i], atlas[i + 1], atlas[i + 2], atlas[i + 3]];
        (texel_metres(t), t[3] > 127)
    };
    let (t00, t10, t01, t11) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
    // A texel without a value makes the read absent only if it carries weight (the plane's own read does not read a cell of weight 0).
    if !((t00.1 || (1.0 - wx) * (1.0 - wy) == 0.0)
        && (t10.1 || wx * (1.0 - wy) == 0.0)
        && (t01.1 || (1.0 - wx) * wy == 0.0)
        && (t11.1 || wx * wy == 0.0))
    {
        return None;
    }
    let mut out = [0.0; 3];
    for (k, o) in out.iter_mut().enumerate() {
        *o = (t00.0[k] * (1.0 - wx) + t10.0[k] * wx) * (1.0 - wy) + (t01.0[k] * (1.0 - wx) + t11.0[k] * wx) * wy;
    }
    Some(out)
}

/// The twin of `atlas_quadrant`: the parent's block quadrant at row `SLOT_W` of the slot, `MIP_SIDE` texels a side, nodes at the integers, read bilinearly in metres like the block (`min(i, intervals - 1)`); `None` where a texel with weight has no value.
fn twin_quadrant(atlas: &[u8], slot: usize, uv: [f64; 2]) -> Option<[f64; 3]> {
    let (x, y) = (uv[0].clamp(0.0, 1.0) * MIP_INTERVALS as f64, uv[1].clamp(0.0, 1.0) * MIP_INTERVALS as f64);
    let (i, j) = ((x as usize).min(MIP_INTERVALS - 1), (y as usize).min(MIP_INTERVALS - 1));
    let (wx, wy) = (x - i as f64, y - j as f64);
    let at = |di: usize, dj: usize| -> ([f64; 3], bool) {
        let p = ((SLOT_W + j + dj) * COLS * SLOT_W + slot * SLOT_W + i + di) * 4;
        let t = [atlas[p], atlas[p + 1], atlas[p + 2], atlas[p + 3]];
        (texel_metres(t), t[3] > 127)
    };
    let (t00, t10, t01, t11) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
    if !((t00.1 || (1.0 - wx) * (1.0 - wy) == 0.0)
        && (t10.1 || wx * (1.0 - wy) == 0.0)
        && (t01.1 || (1.0 - wx) * wy == 0.0)
        && (t11.1 || wx * wy == 0.0))
    {
        return None;
    }
    let mut out = [0.0; 3];
    for (k, o) in out.iter_mut().enumerate() {
        *o = (t00.0[k] * (1.0 - wx) + t10.0[k] * wx) * (1.0 - wy) + (t01.0[k] * (1.0 - wx) + t11.0[k] * wx) * wy;
    }
    Some(out)
}

/// The test atlas: `COLS` slots of one row, the slot `s` at texel `(s * SLOT_W, 0)`; the slots are written into `bytes` row by row.
fn atlas_of(slots: &[Vec<u8>]) -> (Vec<u8>, (u32, u32)) {
    let (w, h) = (COLS * SLOT_W, SLOT_H);
    let mut bytes = vec![0u8; w * h * 4];
    for (s, data) in slots.iter().enumerate() {
        for y in 0..SLOT_H {
            let src = &data[y * SLOT_W * 4..(y + 1) * SLOT_W * 4];
            let at = (y * w + s * SLOT_W) * 4;
            bytes[at..at + SLOT_W * 4].copy_from_slice(src);
        }
    }
    (bytes, (w as u32, h as u32))
}

fn check(label: &str, atlas: &[u8], size: (u32, u32), cases: &[(AtlasCase, usize, usize, bool)]) {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let asked: Vec<AtlasCase> = cases.iter().map(|c| c.0).collect();
    let got = probe_atlas_read(&ctx, atlas, size, &asked);
    let mut worst = 0.0f64;
    for ((case, slot, n, with_mip), (r, ch)) in cases.iter().zip(&got) {
        let uv = [f64::from(case.uv[0]), f64::from(case.uv[1])];
        let fine = twin_read(atlas, (slot * SLOT_W, 0), *n, uv);
        let want = match (fine, with_mip) {
            (Some(f), true) => twin_quadrant(atlas, *slot, uv)
                .map_or(Some(f), |m| Some([0, 1, 2].map(|k| f[k] * (1.0 - f64::from(case.morph)) + m[k] * f64::from(case.morph)))),
            (f, _) => f,
        };
        match want {
            None => {
                assert_eq!(r[3], 0.0, "{label}: {case:?}: a texel without a value makes the read absent");
                assert_eq!(*ch, [0.0, 0.0], "{label}: {case:?}: tile_channels then reads the blocks (zero here)");
            }
            Some(w) => {
                assert_eq!(r[3], 1.0, "{label}: {case:?}: the read is present");
                for k in 0..3 {
                    let d = (f64::from(r[k]) - w[k]).abs() / FULL_SCALE[k];
                    worst = worst.max(d);
                    assert!(
                        d <= BOUND,
                        "{label}: {case:?}: channel {k}: the shader gives {} and the twin {} (delta {d} of the full scale, bound {BOUND})",
                        r[k],
                        w[k]
                    );
                }
                assert_eq!(ch[0], r[1].min(64.0), "{label}: {case:?}: tile_channels is the atlas read's fill, capped at the block's 64 m");
                assert_eq!(
                    ch[1],
                    r[2].min(64.0),
                    "{label}: {case:?}: tile_channels is the atlas read's erosion depth, capped at the block's 64 m"
                );
            }
        }
    }
    println!("{label}: {} cases, worst delta {worst:.2e} of the full scale", cases.len());
}

// spec: STRM-090, REND-074, TEST-221
#[test]
fn the_atlas_read_matches_the_twin_at_the_cell_centres_between_them_and_with_the_level_11_blend() {
    let mut next = rng(11);
    // Slot 0: a level-12 node of 24 cells; slot 1: a level-11 node of 48 cells with the mip; slot 2: a node of 24 cells with one texel without a value.
    let slots = vec![slot(&mut next, 24, false, None), slot(&mut next, 48, true, None), slot(&mut next, 24, false, Some((5, 5)))];
    let (atlas, size) = atlas_of(&slots);
    let words = [slot_word(0, 24, false), slot_word(1, 48, true), slot_word(2, 24, false)];
    let sizes = [(0usize, 24usize, false), (1, 48, true), (2, 24, false)];
    let mut cases = Vec::new();
    // The cell centres of the nodes with a value in every texel: the read is the decode of the cell's texel (slot 2, with its hole, is read between the cells and by the hole's own cases below: at a cell centre the weight
    // of a neighbour is 0 in the twin's f64 and may be 1e-8 in the shader's f32 position, so the neighbour's absence would flip the presence).
    for (k, &(slot, n, mip)) in sizes.iter().enumerate().take(2) {
        for j in 0..n {
            for i in 0..n {
                let uv = [(i as f32 + 0.5) / n as f32, (j as f32 + 0.5) / n as f32];
                cases.push((AtlasCase { word: words[k], uv, morph: 0.0 }, slot, n, mip));
            }
        }
    }
    check("cell centres", &atlas, size, &cases);
    // Between the cells and across the node, at morph factors 0, 0.25, 0.5 and 1.
    let mut cases = Vec::new();
    for (k, &(slot, n, mip)) in sizes.iter().enumerate() {
        for _ in 0..300 {
            let morph = [0.0, 0.25, 0.5, 1.0][(next() * 4.0) as usize % 4] as f32;
            cases.push((AtlasCase { word: words[k], uv: [next() as f32, next() as f32], morph }, slot, n, mip));
        }
        for uv in [[0.0, 0.0], [1.0, 1.0], [0.0, 1.0], [1.0, 0.0], [0.5, 0.5]] {
            cases.push((AtlasCase { word: words[k], uv, morph: 0.5 }, slot, n, mip));
        }
    }
    check("between the cells", &atlas, size, &cases);
    // The texel without a value (slot 2, texel (5, 5) is cell (4, 4)): the reads that touch it are absent, the others are present.
    let hole: Vec<_> = [[4.3, 4.3], [4.0, 4.0], [5.0, 5.0], [10.7, 10.7]]
        .iter()
        .map(|c| (AtlasCase { word: words[2], uv: [c[0] / 24.0, c[1] / 24.0], morph: 0.0 }, 2usize, 24usize, false))
        .collect();
    check("a texel without a value", &atlas, size, &hole);
    // A node with no slot word reads nothing from the atlas: not present, and tile_channels reads the blocks (zero here).
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let none = probe_atlas_read(&ctx, &atlas, size, &[AtlasCase { word: 0, uv: [0.3, 0.6], morph: 0.0 }]);
    assert_eq!(none[0], ([0.0; 4], [0.0, 0.0]), "a node with no slot word reads the blocks");
}
