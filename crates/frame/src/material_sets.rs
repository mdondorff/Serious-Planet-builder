//! The texture sets of the surface material function (REND-091, S-GroundTex-5 E1): the function's weights (GEN-221) summed per texture set (each
//! material slot names its set by a layer of the material texture pack, LOOK-016), and the blend of the two largest sets over the third. This is the
//! CPU twin the shader's set sums and blend are tested against (TEST-232); the shader draws presentation from it, the CPU decides nothing with it.

/// The most texture sets (layers of the pack) the shader sums over: two vec4 accumulators.
pub const MAX_LAYERS: usize = 8;
/// The blend's floor `e`: the denominator `D + e` is at least it, so the weights are continuous in the sums everywhere (REND-091).
pub const BLEND_E: f64 = 0.02;
/// The second set's fade over its ratio to the first, `r = (s2 - s3) / max(s1 - s3, 1e-30)`: skipped below `FADE_LO`, full from `FADE_HI` (REND-091
/// since S-GroundTex-5 S5, the owner and the lead 2026-12-12: WDEF-021's version-4 ramps blend two sets over wide areas and the second set's sample kept
/// ground shading over 2.5 ms at hills-30m-midday; the ratio is 1 where the first and second swap, so the blend stays continuous there, which a fade on
/// the second's share alone is not).
pub const FADE_LO: f64 = 0.44;
pub const FADE_HI: f64 = 0.54;
/// The floor of the ratio's denominator `s1 - s3`: only a guard against 0 / 0 (at `s1 = s3`, `w2` is 0); far below any `s1 - s3` an f32 sum can hold
/// apart, so `r` stays in [0, 1] (`s2 - s3 <= s1 - s3`) and is 1 at every first/second swap (a floor of 1e-6 left a jump of up to 2.2e-5 there when
/// `s1 - s3 < 1e-6`: numerics review, 2026-12-12).
pub const RATIO_FLOOR: f64 = 1e-30;

/// The function's weights summed per layer: `weights[i]` is slot `i`'s weight, `layer_of_slot[i]` its layer, none for a material without a set
/// (LOOK-016: it adds to no layer). A layer at or past `layers` (the pack's count), or a pack of more than [`MAX_LAYERS`] layers, is refused naming it.
pub fn layer_sums(weights: &[f64], layer_of_slot: &[Option<usize>], layers: usize) -> Result<[f64; MAX_LAYERS], String> {
    if layers > MAX_LAYERS {
        return Err(format!("the material texture pack has {layers} layers; the shader sums at most {MAX_LAYERS}"));
    }
    if weights.len() != layer_of_slot.len() {
        return Err(format!("{} weights for {} slots", weights.len(), layer_of_slot.len()));
    }
    let mut s = [0.0; MAX_LAYERS];
    for (slot, (&w, &layer)) in weights.iter().zip(layer_of_slot).enumerate() {
        let Some(layer) = layer else { continue };
        if layer >= layers {
            return Err(format!("material slot {slot} names layer {layer}, but the pack has {layers} layers"));
        }
        s[layer] += w;
    }
    Ok(s)
}

/// The blend of a fragment's sets (REND-091): the per-layer weights after the second set's fade, and the flat share (the untextured level).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SetBlend {
    /// The layer of the largest and of the second sum (the lower layer first on a tie).
    pub first: usize,
    pub second: usize,
    /// Per layer: `w1` at `first`, `f w2` at `second`, 0 elsewhere.
    pub weight: [f64; MAX_LAYERS],
    /// `1 - w1 - f w2`: a ratio of 1, the geometric normal, a diffuse factor of 1.
    pub flat: f64,
    /// Whether the second set is sampled (`f > 0`).
    pub sample_second: bool,
}

fn smoothstep(lo: f64, hi: f64, x: f64) -> f64 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The three largest sums' layers, the larger sum first, the lower layer first on a tie.
pub fn ranks(sums: &[f64; MAX_LAYERS]) -> [usize; 3] {
    let mut order: Vec<usize> = (0..MAX_LAYERS).collect();
    order.sort_by(|&a, &b| sums[b].total_cmp(&sums[a]).then(a.cmp(&b)));
    [order[0], order[1], order[2]]
}

/// REND-091's blend: with `D = s1 + s2 - 2 s3`, `w1 = (s1 - s3) / (D + e)`, `w2 = (s2 - s3) / (D + e)`; the second faded by
/// `f = smoothstep(FADE_LO, FADE_HI, r)` (0.44, 0.54) of the ratio `r = (s2 - s3) / max(s1 - s3, 1e-30)`; both scaled by `T`, the layers' total (the weight of the materials with a set, at most 1); the rest is the flat share.
pub fn set_blend(sums: &[f64; MAX_LAYERS]) -> SetBlend {
    let [first, second, third] = ranks(sums);
    let (s1, s2, s3) = (sums[first], sums[second], sums[third]);
    let d = s1 + s2 - 2.0 * s3;
    let w1 = (s1 - s3) / (d + BLEND_E);
    let w2 = (s2 - s3) / (d + BLEND_E);
    let r = (s2 - s3) / (s1 - s3).max(RATIO_FLOOR);
    let f = smoothstep(FADE_LO, FADE_HI, r);
    let t = sums.iter().sum::<f64>().min(1.0);
    let mut weight = [0.0; MAX_LAYERS];
    weight[first] = t * w1;
    weight[second] = t * f * w2;
    SetBlend { first, second, weight, flat: 1.0 - t * (w1 + f * w2), sample_second: f > 0.0 }
}
