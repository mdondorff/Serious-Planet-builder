//! Tier A, STRM-065 and GEN-154: the counts codec that the tile layer's records keep (`layer_tiles::encode_change_core` and `decode_change_core`, the row-delta `i16` counts of 0.25 m in a brotli stream; the new
//! chain's record, `layer_l`, packs its core the same way). The legacy pass-2 store that these tests once ran through is retired (ADR 0135, S-Erosion-8 E3); the codec is what stays.

use std::io::Write;

use planet_cache::layer_tiles::{decode_change_core, encode_change_core};
use planet_generators::bake::tile::QUANT_STEP_M;

/// A brotli stream (quality 5, window 22) of `raw`, as the records write theirs.
fn brotli_of(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut w = brotli::CompressorWriter::new(&mut out, 4096, 5, 22);
        w.write_all(raw).unwrap();
    }
    out
}

// spec: STRM-065
#[test]
fn a_stream_that_decodes_to_more_or_fewer_bytes_than_the_tile_is_refused_without_reading_it_all() {
    let t = 24usize;
    // A bomb: a megabyte of zeros where 24 x 24 x 2 bytes are expected; and one byte too many, one byte too few.
    for (name, raw) in [
        ("too many bytes", vec![0u8; 1 << 20]),
        ("one byte too many", vec![0u8; t * t * 2 + 1]),
        ("one byte too few", vec![0u8; t * t * 2 - 1]),
    ] {
        let e = decode_change_core(&brotli_of(&raw), t).expect_err(name);
        assert!(e.contains("expected"), "{name}: {e}");
    }
    assert!(decode_change_core(&brotli_of(&vec![0u8; t * t * 2]), t).is_ok(), "exactly tile x tile x 2 bytes decodes");
}

// spec: STRM-065
#[test]
fn counts_at_the_ends_of_the_i16_range_survive_the_row_delta() {
    let t = 24usize;
    // Alternate the extreme counts along a row (differences of 65,535 steps wrap) and down a column.
    let change: Vec<f32> =
        (0..t * t).map(|k| if (k % t + k / t).is_multiple_of(2) { -32768.0 * QUANT_STEP_M } else { 32767.0 * QUANT_STEP_M }).collect();
    let back = decode_change_core(&encode_change_core(&change, t), t).expect("the stream decodes");
    assert_eq!(back, change, "extreme counts changed in the stream");
}

// spec: GEN-154
#[test]
fn the_stored_change_reads_back_as_the_quantisation_of_the_surface_gate() {
    // The gate's quantised L is `round(v / step)` clamped to the i16 counts, times the step; the counts stream decodes to the same values (G-SURF on the stored L, not on a model of it).
    let t = 24usize;
    let change: Vec<f32> = (0..t * t).map(|p| (((p * 37) % 211) as f32 - 100.0) * 0.173 + (p / t) as f32 * 1.7).collect();
    let step = f64::from(QUANT_STEP_M);
    let model: Vec<f64> =
        change.iter().map(|v| (libm::round(f64::from(*v) / step).clamp(f64::from(i16::MIN), f64::from(i16::MAX))) * step).collect();
    let back = decode_change_core(&encode_change_core(&change, t), t).expect("the stream decodes");
    assert_eq!(back.len(), model.len());
    for (b, m) in back.iter().zip(&model) {
        assert_eq!(f64::from(*b), *m, "the stored value is the gate's quantised value");
    }
}
