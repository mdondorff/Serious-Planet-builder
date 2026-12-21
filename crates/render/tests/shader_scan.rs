//! REND-005: geometry shaders see only tile-local and camera-relative quantities: no planet-radius constants or uniforms. The
//! atmosphere's shaders (presentation shading, CON-11 v1.4) may hold the radius in their uniform block but carry no planet-scale
//! literal or radius-like name, and no vertex stage may touch that block.

use planet_render::{compact_terrain_shader, lit_post_shaders, EXEC_SHADERS, SHADERS};

/// Violations in one WGSL source: numeric literals of planet-radius magnitude (>= 1e6) and radius-like identifiers.
fn scan(source: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for (n, line) in source.lines().enumerate() {
        let code = line.split("//").next().unwrap_or("");
        for tok in code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '+' || c == '-')) {
            let t = tok.trim_end_matches(['f', 'u', 'i']);
            if t.starts_with(|c: char| c.is_ascii_digit()) {
                if let Ok(v) = t.parse::<f64>() {
                    if v.abs() >= 1.0e6 {
                        hits.push(format!("line {}: literal {tok} has planet-scale magnitude", n + 1));
                    }
                }
            }
        }
        let lower = code.to_lowercase();
        for word in ["radius", "planet_r", "earth"] {
            if lower.contains(word) {
                hits.push(format!("line {}: identifier containing '{word}'", n + 1));
            }
        }
    }
    hits
}

// spec: REND-005
#[test]
fn the_scanner_flags_planet_scale_constants_and_names() {
    assert!(scan("let r = 6371000.0;").len() == 1);
    assert!(scan("let r = 6.371e6;").len() == 1);
    assert!(!scan("let x = planet_radius * 2.0;").is_empty());
    assert!(scan("let ok = 1e-6 + 0.5 + 255.0; // 6371000.0 in a comment").is_empty());
}

// spec: REND-005, REND-095, TEST-253, ATMO-016
#[test]
fn shipped_shaders_contain_no_planet_scale_values() {
    let mut all = Vec::new();
    for (name, src) in SHADERS.iter().chain(EXEC_SHADERS) {
        for h in scan(src) {
            all.push(format!("{name}: {h}"));
        }
    }
    for (name, src) in lit_post_shaders() {
        for h in scan(&src) {
            all.push(format!("{name}: {h}"));
        }
    }
    for h in scan(&planet_render::reference::reference_shader()) {
        all.push(format!("terrain-reference: {h}"));
    }
    // The atmosphere's shaders are presentation shading (CON-11 v1.4, ADR 0043): they hold the body's radius as a value of their
    // uniform block, decided in f64 on the CPU, so the radius-uniform rule does not apply; they carry no planet-scale literal and
    // no radius-like name either.
    for (name, src) in planet_render::atmosphere_shaders() {
        for h in scan(&src) {
            all.push(format!("{name}: {h}"));
        }
        // A vertex stage places geometry: it must not read the atmosphere's block (which holds the body's radius).
        for (at, _) in src.match_indices("@vertex") {
            let body = &src[at..];
            let end = body.find("\n}\n").unwrap_or(body.len());
            if body[..end].contains("A.") {
                all.push(format!("{name}: a vertex stage reads the atmosphere's uniform block"));
            }
        }
    }
    // The water pass places a surface on the terrain's grid (geometry stays tile-local, CON-11): no planet-scale literal or name in any
    // flavour, and the vertex stage reads neither the atmosphere's block nor anything but the node's tile-local numbers.
    for (name, src) in planet_render::water_shaders() {
        for h in scan(&src) {
            all.push(format!("{name}: {h}"));
        }
        for (at, _) in src.match_indices("@vertex") {
            let body = &src[at..];
            let end = body.find("\n}\n").unwrap_or(body.len());
            if body[..end].contains("A.") {
                all.push(format!("{name}: a vertex stage reads the atmosphere's uniform block"));
            }
        }
        // The functions the vertex stage calls: the entry is a one-line call, so their bodies are scanned too.
        for func in ["fn water_vertex(", "fn water_waves(", "fn terrain_vertex("] {
            for (at, _) in src.match_indices(func) {
                let body = &src[at..];
                let end = body.find("\n}\n").unwrap_or(body.len());
                if body[..end].contains("A.") {
                    all.push(format!("{name}: {func} reads the atmosphere's uniform block"));
                }
            }
        }
    }
    for cells in [4, 32, 64] {
        for h in scan(&compact_terrain_shader(cells)) {
            all.push(format!("terrain-compact ({cells} cells): {h}"));
        }
    }
    for cells in [4, 16, 32] {
        for h in scan(&planet_render::shadow::gather_shader(cells)) {
            all.push(format!("clipmap-gather ({cells} cells): {h}"));
        }
    }
    for cells in [4, 16, 32] {
        for h in scan(&planet_render::shadow::cube_shader(cells)) {
            all.push(format!("coarse-cube ({cells} cells): {h}"));
        }
    }
    for h in scan(&planet_render::shadow::cube_mip_shader()) {
        all.push(format!("coarse-cube-mip: {h}"));
    }
    for h in scan(&planet_render::march::march_shader()) {
        all.push(format!("shadow-march: {h}"));
    }
    for h in scan(&planet_render::shadow::mip_shader()) {
        all.push(format!("clipmap-mip: {h}"));
    }
    for (name, src) in [
        ("shadow-receivers", planet_render::resolve::receivers_shader()),
        ("shadow-fill", planet_render::resolve::fill_shader()),
        ("shadow-upsample", planet_render::resolve::upsample_shader()),
        ("shadow-temporal", planet_render::resolve::temporal_shader()),
    ] {
        for h in scan(&src) {
            all.push(format!("{name}: {h}"));
        }
    }
    for (name, src) in planet_render::instancing_shaders() {
        for h in scan(src) {
            all.push(format!("{name}: {h}"));
        }
    }
    assert!(all.is_empty(), "CON-11: shaders must not compute planet-radius magnitudes:\n{}", all.join("\n"));
}

// spec: GEN-025, REND-016
#[test]
fn the_compact_shader_takes_the_slot_offsets_and_the_normal_scale_from_the_generators_constants() {
    use planet_generators::compact::{NORMAL_SCALE, SLOT_CLIMATE_OFFSET, SLOT_DRIVER_OFFSET, SLOT_TEXEL_OFFSET};
    let src = compact_terrain_shader(32);
    for p in ["{CELLS}", "{CLIMATE_WORD}", "{DRIVER_WORD}", "{TEXEL_WORD}", "{NORMAL_SCALE}"] {
        assert!(!src.contains(p), "an unreplaced placeholder {p}");
    }
    for needle in [
        format!("const CLIMATE_WORD: u32 = {}u;", SLOT_CLIMATE_OFFSET / 4),
        format!("const DRIVER_WORD: u32 = {}u;", SLOT_DRIVER_OFFSET / 4),
        format!("const TEXEL_WORD: u32 = {}u;", SLOT_TEXEL_OFFSET / 4),
        format!("const NORMAL_SCALE: f32 = {NORMAL_SCALE:?};"),
    ] {
        assert!(src.contains(&needle), "the shader lacks `{needle}`");
    }
    assert_eq!((SLOT_CLIMATE_OFFSET % 4, SLOT_DRIVER_OFFSET % 4, SLOT_TEXEL_OFFSET % 4), (0, 0, 0), "offsets are whole words");
}

// spec: GEN-025, REND-016
#[test]
fn the_slot_stride_is_a_whole_number_of_words_because_the_block_is_bound_whole_and_read_as_u32_words() {
    // The slot is 1,100 + 8 (cells + 1)^2 bytes, a multiple of 4 and not of 16 (MESH_VERSION 11): that is safe only while (1) no binding or dynamic offset starts at a slot boundary and
    // (2) every read of the slot is a u32 word (no vec4 or struct access into it). Pad the slot to a multiple of 16 if either test below fails.
    for cells in [16u32, 32, 64] {
        assert_eq!(planet_generators::compact::slot_bytes(cells) % 4, 0, "cells {cells}");
    }
    let src = compact_terrain_shader(32);
    assert_eq!(src.matches("var<storage, read> block:").count(), 1, "one declaration of the block");
    assert!(src.contains("var<storage, read> block: array<u32>;"), "the block is read as u32 words");
    // Every access to the block is a word read `block[...]` whose value is used as a u32 or bitcast to f32; no other type is declared over it.
    assert!(
        !src.contains("block: array<vec") && !src.contains("block: array<Slot") && !src.contains("block: array<Texel"),
        "no vector or struct view of the block"
    );
    let bytes = src.as_bytes();
    let mut reads = 0;
    for (at, _) in src.match_indices("block[") {
        if at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_') {
            continue;
        }
        let (mut depth, mut end) = (0, at + 5);
        for (k, c) in src[at + 5..].char_indices() {
            match c {
                '[' => depth += 1,
                ']' if depth == 0 => {
                    end = at + 5 + k;
                    break;
                }
                ']' => depth -= 1,
                _ => {}
            }
        }
        assert_ne!(bytes.get(end + 1), Some(&b'.'), "a member access on an element of the block: {}", &src[at..(end + 3).min(src.len())]);
        reads += 1;
    }
    assert!(reads >= 3, "the shader reads the block word by word ({reads} reads)");
    // The block is bound whole: no binding offset, no dynamic offset (REND-016 binds each block as one storage buffer).
    let host = include_str!("../src/compact.rs");
    assert!(host.contains("buffer.as_entire_binding()"), "the block's bind group binds the whole buffer");
    assert!(
        !host.contains("BufferBinding {") && !host.contains("has_dynamic_offset: true"),
        "no sub-range or dynamic-offset binding of the block"
    );
    let terrain = include_str!("../src/terrain.rs");
    assert!(!terrain.contains("has_dynamic_offset: true"), "no dynamic offset anywhere in the terrain renderer");
    // The shadow passes bind the same blocks (the clipmap gather and the coarse cube): whole, by the same call (their `BufferBinding`s are the per-job uniform ranges).
    let shadow = include_str!("../src/shadow.rs");
    assert_eq!(
        shadow.matches("buffer.as_entire_binding()").count(),
        2,
        "the two block bind groups of the shadow passes bind the whole block"
    );
}

// spec: ATMO-021
#[test]
fn the_composite_declares_the_altitude_and_the_steps_of_the_cameras_march_from_the_references_constants() {
    use planet_frame::look::atmosphere::{
        CAMERA_MARCH_BLEND_FROM_M, CAMERA_MARCH_BLEND_TO_M, CAMERA_MARCH_STEPS_DAY, CAMERA_MARCH_STEPS_TWILIGHT, CAMERA_MARCH_TWILIGHT_MU,
        HAZE_DEPTH_TOL_ABS_M, HAZE_DEPTH_TOL_REL, HAZE_MIN_WEIGHT,
    };
    let source = planet_render::atmosphere::composite_shader();
    let alt = format!("const CAM_MARCH_BLEND_FROM: f32 = {CAMERA_MARCH_BLEND_FROM_M:.1};");
    let to = format!("const CAM_MARCH_BLEND_TO: f32 = {CAMERA_MARCH_BLEND_TO_M:.1};");
    let declared = [
        alt,
        to,
        format!("const CAM_MARCH_STEPS_DAY: i32 = {CAMERA_MARCH_STEPS_DAY};"),
        format!("const CAM_MARCH_STEPS_TWILIGHT: i32 = {CAMERA_MARCH_STEPS_TWILIGHT};"),
        format!("const CAM_MARCH_TWILIGHT_MU: f32 = {CAMERA_MARCH_TWILIGHT_MU:.1};"),
        format!("const HAZE_DEPTH_TOL_REL: f32 = {HAZE_DEPTH_TOL_REL:?};"),
        format!("const HAZE_DEPTH_TOL_ABS: f32 = {HAZE_DEPTH_TOL_ABS_M:?};"),
        format!("const HAZE_MIN_WEIGHT: f32 = {HAZE_MIN_WEIGHT:?};"),
    ];
    for line in declared {
        assert!(source.contains(&line), "the composite declares `{line}`");
    }
}

// spec: REND-053, REND-008, REND-095, TEST-253
#[test]
fn the_march_and_the_mip_shaders_contain_no_atomics() {
    for (name, src) in [
        ("shadow-march", planet_render::march::march_shader()),
        ("clipmap-mip", planet_render::shadow::mip_shader()),
        ("coarse-cube", planet_render::shadow::cube_shader(16)),
        ("coarse-cube-mip", planet_render::shadow::cube_mip_shader()),
        ("shadow-receivers", planet_render::resolve::receivers_shader()),
        ("shadow-fill", planet_render::resolve::fill_shader()),
        ("shadow-upsample", planet_render::resolve::upsample_shader()),
        ("shadow-temporal", planet_render::resolve::temporal_shader()),
    ] {
        assert!(!src.contains("atomic"), "REND-053: {name} must not use atomics");
    }
    // The gather's owner pass is the one atomic of layer 1, an integer maximum (REND-047).
    let gather = planet_render::shadow::gather_shader(16);
    assert_eq!(gather.matches("atomicMax").count(), 1);
    assert!(!gather.contains("atomicAdd") && !gather.contains("atomicExchange") && !gather.contains("atomicCompareExchangeWeak"));
    // Instancing shaders use deterministic prefix-sum compaction with zero atomics (REND-008, REND-053, REND-095).
    for (name, src) in planet_render::instancing_shaders() {
        assert!(!src.contains("atomic"), "REND-053: {name} must not use atomics");
    }
}
