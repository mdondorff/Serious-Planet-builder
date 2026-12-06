//! The runoff the carves read (GEN-129; ADR 0104 point 3 as amended, ADR 0108): runoff as precipitation minus Budyko's evapotranspiration, the weight that turns the carve's drainage area into a
//! discharge, and the vegetation factor of the erodibility. Pure functions of `P` and `T` with `libm`; every Earth-specific value is a named constant (the Earth preset).

use crate::orography::aridity_index;

/// Bump whenever a number of this module or a formula changes the weights or the factor; folded into the bake's identity.
pub const RUNOFF_VERSION: u32 = 2;
/// Choudhury's (1999) exponent of Budyko's curve in `E = P PET / (P^n + PET^n)^(1/n)`.
pub const BUDYKO_N: f64 = 2.6;
/// Seconds of a Julian year: the conversion of the climate's runoff in m/s to a depth a year (Earth's year; ADR 0108's body year is this value until another is named).
pub const SECONDS_PER_YEAR: f64 = 31_557_600.0;
/// The reference runoff in mm a year: Earth's mean continental runoff (about 40,000 km3 a year over 1.5e8 km2), the runoff of weight 1.
pub const RUNOFF_REF_MM: f64 = 300.0;
/// The bounds of a weight: a desert cell keeps a little area of its own, a rain forest at most eight times the reference.
pub const WEIGHT_MIN: f64 = 0.02;
pub const WEIGHT_MAX: f64 = 8.0;
/// The annual precipitation in mm at which the vegetation factor peaks (the peak of sediment yield, Langbein and Schumm 1958).
pub const VEG_PEAK_MM: f64 = 300.0;
/// The factor of bare desert and dense cover, and at the peak.
pub const VEG_FLOOR: f64 = 0.5;
pub const VEG_PEAK: f64 = 1.5;
/// The exponent `q` of the erodibility the regional solve (K5) reads (GEN-211): `K^q`, so the rock's and the vegetation's contrast is compressed (K 0.19 to 2.04 reads 0.66 to 1.19 at 0.25, a contrast of about 1.8) and an average K stays 1. 0 is the uniform K of 1; 1 is the
/// full K of the legacy pass-1 chain. A preset constant of the Earth preset (the owner's decision, 2026-12-06: 0.25, with D1's M1 closed-basin bar relaxed from 23.97 % to 25.0 %; the window reads 24.48 % and 533 m at 0.25, and 25.97 % at 0.5).
pub const K5_K_EXPONENT: f64 = 0.25;

/// The erodibility the regional solve reads for the lithology-and-vegetation K `k` at the exponent `q` (GEN-211): `k^q` (`libm`, CON-14), 1 for `q` = 0 whatever `k`, 0 for a `k` of 0 or less otherwise; a NaN `k` stays NaN (the rounds refuse it, the bake does not carry on with a cell that does not erode).
pub fn k5_erodibility(k: f64, q: f64) -> f64 {
    if q == 0.0 {
        1.0
    } else if k > 0.0 || k.is_nan() {
        libm::pow(k, q)
    } else {
        0.0
    }
}

/// The potential evapotranspiration in mm a year at `t_c` degrees C (the orographic climate's law).
pub fn pet_mm(t_c: f64) -> f64 {
    1.0 / aridity_index(1.0, t_c)
}

/// The runoff in mm a year for the annual precipitation `p_mm` and temperature `t_c`: `P - E` with Budyko's evaporation in Choudhury's form; 0 for no rain, at most `P`.
pub fn runoff_mm(p_mm: f64, t_c: f64) -> f64 {
    if p_mm <= 0.0 {
        return 0.0;
    }
    let pet = pet_mm(t_c);
    let e = p_mm * pet / libm::pow(libm::pow(p_mm, BUDYKO_N) + libm::pow(pet, BUDYKO_N), 1.0 / BUDYKO_N);
    (p_mm - e).clamp(0.0, p_mm)
}

/// The weight of a cell with runoff `runoff_mm`: its runoff over the reference, within the bounds.
pub fn discharge_weight(runoff_mm: f64) -> f64 {
    (runoff_mm / RUNOFF_REF_MM).clamp(WEIGHT_MIN, WEIGHT_MAX)
}

/// The vegetation factor of the erodibility at the annual precipitation `p_mm`: `VEG_PEAK` at `VEG_PEAK_MM`, `VEG_FLOOR` for none and for much more.
pub fn vegetation_factor(p_mm: f64) -> f64 {
    let u = (p_mm / VEG_PEAK_MM).max(0.0);
    VEG_FLOOR + (VEG_PEAK - VEG_FLOOR) * u * libm::exp(1.0 - u)
}

/// An identity word of the module's constants (the Earth preset), folded into the bake's identity beside [`RUNOFF_VERSION`]: a changed constant re-keys without a version bump.
pub fn constants_identity() -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    for v in [BUDYKO_N, RUNOFF_REF_MM, WEIGHT_MIN, WEIGHT_MAX, VEG_PEAK_MM, VEG_FLOOR, VEG_PEAK, K5_K_EXPONENT] {
        h = (h ^ v.to_bits()).wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}
