//! TEST-182: the reads of a B + L window dump: relief percentiles in floats and the rib band of a crop.
use planet_cache::crc32c::crc32c;
use planet_cache::window_reads::{band_rms, crop_centred, percentile, relief_grid, relief_percentiles, square_cells, ReadBox, CELL_M};

const N: usize = 256;

fn wave(lambda_cells: f64, amp: f64, along_x: bool) -> Vec<f64> {
    (0..N * N)
        .map(|c| {
            let u = if along_x { (c % N) as f64 } else { (c / N) as f64 };
            500.0 + amp * libm::sin(2.0 * std::f64::consts::PI * u / lambda_cells)
        })
        .collect()
}

// spec: TEST-182
#[test]
fn the_relief_of_a_cell_is_the_range_of_its_square_clipped_at_the_edge() {
    // a ramp of 2 m a cell along x: an odd square of k cells spans k - 1 steps, an even one the same k - 1 (window [i - k/2, i + (k - 1)/2])
    let (w, h) = (40usize, 40usize);
    let z: Vec<f64> = (0..w * h).map(|c| 100.0 + 2.0 * (c % w) as f64).collect();
    for k in [5usize, 4] {
        let r = relief_grid(&z, w, h, k);
        assert_eq!(r[20 * w + 20], 2.0 * (k - 1) as f64, "an inner cell, k = {k}");
        assert_eq!(r[20 * w], 2.0 * ((k - 1) / 2) as f64, "the edge clips the window, k = {k}");
    }
    // a single 100 m bump on a plain: every cell whose square holds it reads 100, the others 0
    let mut b = vec![50.0; w * h];
    b[20 * w + 20] = 150.0;
    let r = relief_grid(&b, w, h, 5);
    assert_eq!(r[18 * w + 18], 100.0);
    assert_eq!(r[22 * w + 22], 100.0);
    assert_eq!(r[23 * w + 20], 0.0);
}

// spec: TEST-182
#[test]
fn the_percentiles_are_floats_interpolated_between_ranks_over_the_lands_every_seventh_cell() {
    let v = [1.0, 2.0, 3.0, 4.0, 10.0];
    assert_eq!(percentile(&v, 50.0), 3.0);
    assert!((percentile(&v, 95.0) - 8.8).abs() < 1e-12, "0.95 x 4 = 3.8 ranks: 4 + 0.8 x 6");
    // a 30 x 30 plain of 100 m with a 3 x 3 bump of 100 m, k = 5: the 7 x 7 cells whose square holds a bump cell read 100 m, 49 of 900 (5.4 %)
    let (w, h) = (30usize, 30usize);
    let mut z = vec![100.0; w * h];
    for y in 14..17 {
        for x in 14..17 {
            z[y * w + x] = 200.0;
        }
    }
    let b = ReadBox { x0: 0, x1: w, y0: 0, y1: h };
    let all = relief_percentiles(&z, w, h, b, 5, 1);
    assert_eq!((all.samples, all.p50, all.p95), (900, 0.0, 100.0), "{all:?}");
    let r = relief_percentiles(&z, w, h, b, 5, 7);
    assert_eq!(r.samples, 129, "every seventh of 900 land cells, from the first");
    assert_eq!(r.p50, 0.0);
    // sea cells are not sampled
    let mut s = z.clone();
    s[..w * 10].fill(-5.0);
    assert_eq!(relief_percentiles(&s, w, h, b, 5, 1).samples, w * h - w * 10);
    // nothing to measure: no land, a non-finite height
    assert!(relief_percentiles(&vec![-1.0; w * h], w, h, b, 5, 7).p50.is_nan());
    let mut nan = z.clone();
    nan[3] = f64::NAN;
    assert!(relief_percentiles(&nan, w, h, b, 5, 7).p95.is_nan());
    // the squares of the gate: 10 km, 2 km and 1 km on the 101.802 m cell
    assert_eq!((square_cells(10.0), square_cells(2.0), square_cells(1.0)), (98, 20, 10));
    assert_eq!(CELL_M, 101.802);
}

// spec: TEST-182
#[test]
fn the_rib_band_reads_a_wave_of_the_band_at_its_rms_and_nothing_outside_it() {
    let rms = |lambda: f64, amp: f64, ax: bool| band_rms(&wave(lambda, amp, ax), N, 2.5, 6.5);
    let want = 3.0 / std::f64::consts::SQRT_2;
    for ax in [true, false] {
        let v = rms(4.0, 3.0, ax);
        assert!((v - want).abs() / want < 0.02, "a 4-cell wave of 3 m amplitude reads {v}, want {want}");
        assert!(rms(16.0, 3.0, ax) < 0.05, "a 16-cell wave is outside the band");
        assert!(rms(1.0e9, 3.0, ax) < 0.05, "an almost flat wave is outside the band");
        let ramp: Vec<f64> = (0..N * N).map(|c| 10.0 * (if ax { c % N } else { c / N }) as f64).collect();
        assert!(band_rms(&ramp, N, 2.5, 6.5) < 0.05, "a ramp of 10 m a cell (2,560 m over the crop) leaks less than 0.05 m into the band");
    }
    // two waves of the band add in quadrature; the mean level does not matter
    let a = wave(4.0, 3.0, true);
    let b = wave(5.0, 4.0, false);
    let sum: Vec<f64> = a.iter().zip(&b).map(|(x, y)| x + y - 500.0).collect();
    let v = band_rms(&sum, N, 2.5, 6.5);
    let want2 = (3.0f64 * 3.0 / 2.0 + 4.0 * 4.0 / 2.0).sqrt();
    assert!((v - want2).abs() / want2 < 0.03, "{v} against {want2}");
    let mut nan = a.clone();
    nan[10] = f64::NAN;
    assert!(band_rms(&nan, N, 2.5, 6.5).is_nan());
}

// spec: TEST-182
#[test]
fn a_crop_is_centred_on_a_cell_and_refused_when_it_leaves_the_grid() {
    let (w, h) = (300usize, 300usize);
    let z: Vec<f64> = (0..w * h).map(|c| c as f64).collect();
    let c = crop_centred(&z, w, h, 150, 150, 256).expect("inside");
    assert_eq!(c[0], (22 * w + 22) as f64, "the corner is the centre less half the side");
    assert!(crop_centred(&z, w, h, 100, 150, 256).is_none());
    assert!(crop_centred(&z, w, h, 150, 200, 256).is_none());
    assert!(crop_centred(&z, w, h, usize::MAX - 5, 150, 256).is_none(), "a cell far outside must not wrap into the grid");
}

// spec: TEST-182
#[test]
fn the_band_reading_is_pinned_across_platforms() {
    // a fixed integer-hashed crop: the CRC32C of the band's bits at four bands
    let z: Vec<f64> = (0..N * N)
        .map(|c| {
            let (x, y) = ((c % N) as u64, (c / N) as u64);
            let mut h = x.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ y.wrapping_mul(0xbf58_476d_1ce4_e5b9);
            h ^= h >> 31;
            h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
            h ^= h >> 29;
            300.0 + (h % 1000) as f64 / 100.0
        })
        .collect();
    let bits: Vec<u8> = [(2.5, 6.5), (6.5, 11.0), (11.0, 30.0), (2.5, 30.0)]
        .iter()
        .flat_map(|&(lo, hi)| band_rms(&z, N, lo, hi).to_bits().to_le_bytes())
        .collect();
    assert_eq!(crc32c(&bits), BAND_CRC32C, "the band readings of the hashed crop");
}

const BAND_CRC32C: u32 = 0x8869_10b6;
