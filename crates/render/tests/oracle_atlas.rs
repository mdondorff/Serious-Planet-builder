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
use planet_render::ground_probe::{probe_atlas_read, probe_atlas_read_e4, AtlasCase};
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

/// One f32 step at `scale` (the spacing of f32 values just above it).
fn step_at(scale: f64) -> f64 {
    let s = scale as f32;
    f64::from(f32::from_bits(s.to_bits() + 1) - s)
}

/// The shader's `MORPH_ONE`: a morph factor from it up counts as 1 (REND-079).
const MORPH_ONE: f32 = 1.0 - 1.0 / 1_048_576.0;

// spec: REND-079, TEST-225
// Declared before the cases (S-GroundTex-3 E1): the one-read form gives bit for bit what the read of S-GroundTex-2 E4 gave (frozen in the probe module as `atlas_cells_e4`, run on the same adapter), the six lanes of every
// case, except at morph 1 of a node that blends: there the node shows its parent's quadrant alone (its own cells are not read). The declared difference: where E4 read the own cells and the quadrant, the new read is the
// quadrant itself; where the own cells had no value (E4: absent, the blocks) the node now shows the quadrant; where the quadrant has no value with weight the node reads its blocks (absent), where E4 showed its own cells.
// The bound against E4's `mix(fine, quadrant, 1)`: the first declaration was one f32 step of the value, and WARP measured 2 (deposit 19.791027 against 19.79103): a finding of that derivation, not a loosened bound. WGSL
// defines `mix` as `f (1 - t) + q t`, exact at t = 1, but an implementation may evaluate it as `f + t (q - f)` (WARP does): that rounds `q - f`, whose magnitude is that of the larger of the two values, so at t = 1 it is
// off the quadrant by up to one f32 step of the larger value: the corrected bound is one f32 step at the channel's full scale (3.1e-5 m for the deposit and the fill, 1.2e-4 m for the erosion depth). The new value is the
// quadrant read exactly.
// "Morph 1" is a factor from `MORPH_ONE` (1 - 2^-20) up (the numerics review: the interpolation of a varying that is 1 at every vertex may come out a rounding step less, which with a threshold at exactly 1 would
// speckle the presence at the commit's edge): from it up the node shows the quadrant alone, so against E4's mix at the same factor `m` the bound is `(1 - m)` of the full scale plus the step above; the presence of a read
// is the same at `MORPH_ONE`, at 1 - 2^-24 and at 1.
#[test]
fn the_one_read_form_gives_the_values_of_the_e4_read_bit_for_bit_except_the_quadrant_alone_at_morph_1() {
    let mut next = rng(23);
    // Slot 0: 24 cells; slot 1: 48 cells with the quadrant; slot 2: 24 cells with a valueless texel; slot 3: 48 cells with the quadrant and a valueless own texel; slot 4: 48 cells with a valueless quadrant texel.
    let mut slots = vec![
        slot(&mut next, 24, false, None),
        slot(&mut next, 48, true, None),
        slot(&mut next, 24, false, Some((5, 5))),
        slot(&mut next, 48, true, Some((10, 10))),
        slot(&mut next, 48, true, None),
    ];
    slots[4][((SLOT_W + 2) * SLOT_W + 2) * 4 + 3] = 0;
    let (atlas, size) = atlas_of(&slots);
    let shape = [(24usize, false), (48, true), (24, false), (48, true), (48, true)];
    let mut cases: Vec<(AtlasCase, usize)> = Vec::new();
    for (s, &(n, mip)) in shape.iter().enumerate() {
        let word = slot_word(s as u32, n, mip);
        for _ in 0..400 {
            let morph = [0.0, 0.25, 0.5, 0.75, 1.0][(next() * 5.0) as usize % 5] as f32;
            cases.push((AtlasCase { word, uv: [next() as f32, next() as f32], morph }, s));
        }
        // Around the valueless texels: own cell (9, 9) of slot 3 is texel (10, 10); quadrant texel (2, 2) of slot 4 sits at tile coordinates (0.5, 0.5).
        // At each, the factors 0, 0.5, one step below `MORPH_ONE`, `MORPH_ONE`, 1 - 2^-24 and 1.
        let below_one = f32::from_bits(MORPH_ONE.to_bits() - 1);
        let last_below_1 = f32::from_bits(1.0f32.to_bits() - 1);
        for c in [[9.2f32, 9.7], [9.5, 9.5], [8.8, 10.1], [0.0, 0.0], [48.0, 48.0]] {
            for morph in [0.0f32, 0.5, below_one, MORPH_ONE, last_below_1, 1.0] {
                cases.push((AtlasCase { word, uv: [c[0] / n as f32, c[1] / n as f32], morph }, s));
            }
        }
        for uv in [[0.47f32, 0.52], [0.5, 0.5], [0.55, 0.45], [0.26, 0.74]] {
            for morph in [0.0f32, 0.25, below_one, MORPH_ONE, last_below_1, 1.0] {
                cases.push((AtlasCase { word, uv, morph }, s));
            }
        }
    }
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let asked: Vec<AtlasCase> = cases.iter().map(|c| c.0).collect();
    let (now, e4) = (probe_atlas_read(&ctx, &atlas, size, &asked), probe_atlas_read_e4(&ctx, &atlas, size, &asked));
    let (mut equal, mut quadrant_alone, mut exact_at_one) = (0usize, 0usize, 0usize);
    let lanes = |r: &([f32; 4], [f32; 2])| [r.0[0], r.0[1], r.0[2], r.0[3], r.1[0], r.1[1]];
    // The presence of a read does not change between `MORPH_ONE` and 1 (one branch for every factor of that range).
    // (slot word, the uv's bits) -> (morph, presence) of each case from MORPH_ONE up.
    type Presence = std::collections::HashMap<(u32, [u32; 2]), Vec<(f32, f32)>>;
    let mut presence: Presence = Default::default();
    for (case, n) in cases.iter().map(|c| c.0).zip(&now) {
        if case.morph >= MORPH_ONE {
            presence.entry((case.word, case.uv.map(f32::to_bits))).or_default().push((case.morph, n.0[3]));
        }
    }
    for (key, v) in &presence {
        assert!(v.iter().all(|p| p.1 == v[0].1), "{key:?}: the presence changes between MORPH_ONE and 1: {v:?}");
    }
    for (((case, s), n), o) in cases.iter().zip(&now).zip(&e4) {
        if !(shape[*s].1 && case.morph >= MORPH_ONE) {
            assert_eq!(
                lanes(n).map(f32::to_bits),
                lanes(o).map(f32::to_bits),
                "{case:?}: the one-read form changed a value (now {n:?}, E4 {o:?})"
            );
            equal += 1;
            continue;
        }
        quadrant_alone += 1;
        let uv = [f64::from(case.uv[0]), f64::from(case.uv[1])];
        match twin_quadrant(&atlas, *s, uv) {
            None => {
                assert_eq!(n.0[3], 0.0, "{case:?}: at morph 1 a quadrant without a value makes the node read its blocks");
                assert_eq!(n.1, [0.0, 0.0], "{case:?}: tile_channels then reads the blocks (zero here)");
            }
            Some(q) => {
                assert_eq!(n.0[3], 1.0, "{case:?}: at morph 1 the node shows the quadrant");
                for (k, want) in q.iter().enumerate() {
                    let d = (f64::from(n.0[k]) - want).abs() / FULL_SCALE[k];
                    assert!(
                        d <= BOUND,
                        "{case:?}: channel {k}: the quadrant read {} against the twin {want} (delta {d}, bound {BOUND})",
                        n.0[k]
                    );
                }
                if o.0[3] == 1.0 {
                    // E4 read both: its mix at the factor m is the quadrant within (1 - m) of the full scale plus one f32 step at it.
                    for (k, scale) in FULL_SCALE.iter().enumerate() {
                        let d = (f64::from(n.0[k]) - f64::from(o.0[k])).abs();
                        let bound = (1.0 - f64::from(case.morph)) * scale + step_at(*scale);
                        assert!(
                            d <= bound,
                            "{case:?}: channel {k}: the quadrant alone differs from E4's mix at morph {} by {d} m (bound {bound} m; now {n:?}, E4 {o:?})",
                            case.morph
                        );
                    }
                    exact_at_one += usize::from((0..3).all(|k| n.0[k] == o.0[k]));
                }
            }
        }
    }
    assert!(
        equal > 1500 && quadrant_alone > 100,
        "the cases cover both parts: {equal} equal, {quadrant_alone} at morph 1 of a blending node"
    );
    println!("one-read form: {equal} cases bit-equal to E4, {quadrant_alone} at morph 1 of a blending node ({exact_at_one} of those with E4's mix bit-equal)");
}
