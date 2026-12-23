// spec: GEN-237, LOD-012, LOD-016, TEST-246, TEST-247
//! Tier A tests for band-limited CPU callers (`TileDriverRanges`, `WaterBook`), the `LOD-016`
//! recursive source allowlist guard over `crates/*/src/**/*.rs`, and `LOD-012` held-back regression
//! checks with local-relief recipes enabled.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, PlanetFixed, TileId, Vec3};
use planet_frame::camera::Camera;
use planet_frame::one_material::TileDriverRanges;
use planet_frame::water::{tile_above_water, WaterBook};
use planet_frame::{select_nodes_in_view_field, LodParams};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::compact::compact_tile_field;
use planet_generators::erosion::{ErosionField, ErosionGenerator};
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::global::{GlobalSample, LatticeSource, ReadError};
use planet_generators::height::HeightField;
use planet_generators::local_relief::stamps::{Exemplar, StampPack};
use planet_world_def::relief::ReliefTable;
use planet_world_def::{BodyId, GenContext, WorldDefinition};

const R: f64 = 6_371_000.0;
const SEED: u64 = 7;
const KEY: [u8; 16] = [0x43; 16];
const LAYER_CELLS: usize = 256;
const TILE: usize = 64;
const SEA: f64 = 0.0;

const NOISE_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_noise.toml");
const STAMPS_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_stamps.toml");

fn parse_table(text: &str) -> ReliefTable {
    planet_world_def::toml_io::parse_definition(text).expect("fixture parses").relief(BodyId(0)).expect("relief table").clone()
}

fn synthetic_pack() -> Arc<StampPack> {
    let make = |salt: u64| -> Exemplar {
        let n = 32usize;
        let mut h = Vec::with_capacity(n * n);
        for y in 0..n {
            for x in 0..n {
                let fx = x as f64 / n as f64 * core::f64::consts::TAU;
                let fy = y as f64 / n as f64 * core::f64::consts::TAU;
                let v = libm::sin(2.0 * fx + salt as f64) * libm::cos(3.0 * fy) + 0.6 * libm::sin(5.0 * fx - 4.0 * fy);
                h.push(v as f32);
            }
        }
        Exemplar { n, h }
    };
    Arc::new(
        StampPack::new(vec![
            ("rock".to_string(), 2.0, vec![make(1), make(2), make(3)]),
            ("meadow".to_string(), 2.0, vec![make(4), make(5), make(6)]),
        ])
        .expect("synthetic stamp pack"),
    )
}

struct SynthBase;

impl LatticeSource for SynthBase {
    fn res(&self) -> u32 {
        LAYER_CELLS as u32
    }
    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        let s = 2.0 * f64::from(i) / LAYER_CELLS as f64 - 1.0;
        let t = 2.0 * f64::from(j) / LAYER_CELLS as f64 - 1.0;
        let d = face_to_direction(&TangentWarp, face, s, t);
        let e = 600.0 * libm::sin(3.0 * d.x + 0.7) + 500.0 * libm::cos(2.5 * d.y - 0.3) + 350.0 * d.z + 250.0;
        Ok(GlobalSample {
            continent: if e > SEA { 1.0 } else { -1.0 },
            elevation_m: e as f32,
            temperature_c: 12.0,
            precipitation_mm: 900.0,
        })
    }
}

struct SynthLayer {
    grid: TileGrid,
    held: Mutex<HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl SynthLayer {
    fn new() -> Arc<Self> {
        Arc::new(Self { grid: TileGrid { cells: LAYER_CELLS, tile: TILE, halo: 8, radius_m: R }, held: Mutex::new(HashMap::new()) })
    }
}

impl LayerSource for SynthLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if let Some(t) = self.held.lock().unwrap().get(&(face.0, ti, tj)) {
            return Ok(Some(Arc::clone(t)));
        }
        let n = self.grid.tile;
        let mut core = Vec::with_capacity(n * n);
        for ly in 0..n {
            for lx in 0..n {
                let ci = ti as usize * n + lx;
                let cj = tj as usize * n + ly;
                let d = self.grid.direction(face, ci as i64, cj as i64);
                core.push((35.0 * libm::sin(4.0 * d.x) * libm::cos(3.0 * d.y)) as f32);
            }
        }
        let res = Arc::new(TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: TileStats {
                land_cells: 0,
                thermal_passes: 0,
                thermal_moving_at_cap: 0,
                eroded_m3: 0.0,
                deposited_m3: 0.0,
                exported_m3: 0.0,
                clamped_cells: 0,
            },
        });
        let made = Arc::new(LayerTile::new(res, n)?);
        self.held.lock().unwrap().insert((face.0, ti, tj), Arc::clone(&made));
        Ok(Some(made))
    }
    fn global_range(&self) -> (f64, f64) {
        (-40.0, 40.0)
    }
    fn id(&self) -> u64 {
        0x2470_0001
    }
}

fn build_field(table: Option<&ReliefTable>) -> ErosionField<'static> {
    static BASE: SynthBase = SynthBase;
    let def = WorldDefinition::single_planet(R, SEED);
    let ctx = GenContext::new(&def);
    let base = ErosionGenerator.field_c1(&ctx, BodyId::PLANET, &BASE, KEY).expect("c1 field");
    let layer = Arc::new(ErosionLayer::new(SynthLayer::new()).expect("layer"));
    let field = base.with_layer(layer, SEA).expect("with_layer");
    match table {
        Some(t) => field.with_relief_table(t, &[synthetic_pack()]).expect("local relief"),
        None => field,
    }
}

// spec: GEN-237, TEST-246
#[test]
fn tile_driver_ranges_and_water_book_stay_conservative_under_band_limit() {
    let noise_tbl = parse_table(NOISE_TOML);
    let stamps_tbl = parse_table(STAMPS_TOML);
    let noise_field = build_field(Some(&noise_tbl));
    let stamps_field = build_field(Some(&stamps_tbl));
    let inland = face_to_direction(&TangentWarp, Face(0), 0.12, 0.08);
    let cells = 32u32;

    for (name, field) in [("noise", &noise_field), ("stamps", &stamps_field)] {
        for level in [13u8, 14, 15] {
            let tile = TileId::from_direction(&TangentWarp, inland, level);
            let ct = compact_tile_field(field, &TangentWarp, tile, cells, R);
            let ranges = TileDriverRanges::from_compact_tile(&ct);
            let mut min_full = f64::INFINITY;
            let mut max_full = f64::NEG_INFINITY;
            for j in 0..=cells {
                for i in 0..=cells {
                    let d = tile.sample_direction(&TangentWarp, cells, i, j);
                    let hf = field.height(d);
                    min_full = min_full.min(hf);
                    max_full = max_full.max(hf);
                    assert!(
                        ranges.height_m.0 <= hf && hf <= ranges.height_m.1,
                        "{name} L={level}: TileDriverRanges height_m {:?} missed unfiltered height {hf}",
                        ranges.height_m
                    );
                }
            }
            // WaterBook stores conservative_min_height_m for wet tiles and never falsely dry-cuts a tile whose unfiltered vertex drops below water.
            struct WetStub(f64);
            impl planet_frame::water::WaterSource for WetStub {
                fn water_at(
                    &self,
                    _dir: Vec3,
                ) -> Result<Option<planet_generators::water::WaterSample>, planet_generators::global::ReadError> {
                    Ok(Some(planet_generators::water::WaterSample {
                        level_m: self.0,
                        body: planet_generators::water::WaterBodyId::SEA,
                        kind: planet_world_def::LiquidKindId::WATER,
                    }))
                }
            }
            let book = WaterBook::new();
            book.fill(&WetStub(min_full - 0.1), &TangentWarp, tile, R).expect("fill wet tile");
            book.set_min_height(tile, ct.conservative_min_height_m());
            let stored = book.min_height(tile).expect("stored min height");
            assert!(f64::from(stored) <= min_full, "{name} L={level}: WaterBook min_height {stored} > min_full {min_full}");
            // If water stands at min_full - 0.1 m with 0.5 m wave rise, tile_above_water must NOT falsely cut it.
            assert!(
                !tile_above_water(f64::from(stored), min_full - 0.1, 0.5),
                "{name} L={level}: WaterBook falsely dry-cut a tile whose unfiltered height reaches water"
            );
            // Confirm ranges also cover own and parent vertices.
            assert!(ranges.height_m.0 <= max_full && ranges.height_m.1 >= max_full);
        }
    }

    // Numerics regression (GEN-237): large-relief / large-|hr_min| full-band tile with h_origin == 0.0 must still enclose exact f64 heights despite f32 rel_height rounding.
    struct SteepRamp;
    impl HeightField for SteepRamp {
        fn height(&self, d: Vec3) -> f64 {
            // Spans ~[-4000 m, +4000 m] over a level-4 tile, with centre near 0.0.
            let (_, s, t) = planet_core::cube::direction_to_face(&TangentWarp, d);
            32_000.0 * (s - 0.0625) + 1_000.0 * (t - 0.0625)
        }
        fn seed(&self) -> u64 {
            1
        }
        fn implementation_id(&self) -> &'static str {
            "steep-ramp"
        }
        fn version(&self) -> u32 {
            1
        }
        fn max_abs_height_m(&self) -> f64 {
            40_000.0
        }
    }
    let ramp_tile = TileId::new(Face(0), 4, 8, 8).unwrap();
    let ramp_ct = compact_tile_field(&SteepRamp, &TangentWarp, ramp_tile, cells, R);
    assert!(ramp_ct.relief_m > 3_500.0 && ramp_ct.h_origin.abs() < 10.0, "expected high-relief near-zero-origin tile");
    let ramp_ranges = TileDriverRanges::from_compact_tile(&ramp_ct);
    for j in 0..=cells {
        for i in 0..=cells {
            let d = ramp_tile.sample_direction(&TangentWarp, cells, i, j);
            let hf = SteepRamp.height(d);
            assert!(
                ramp_ranges.height_m.0 <= hf && hf <= ramp_ranges.height_m.1,
                "TileDriverRanges {:?} missed exact f64 height {hf} at ({i},{j})",
                ramp_ranges.height_m
            );
        }
    }
}

// spec: LOD-012, TEST-247
#[test]
fn lod012_has_zero_held_back_regressions_with_local_relief_recipes() {
    let plain = build_field(None);
    let noise_tbl = parse_table(NOISE_TOML);
    let stamps_tbl = parse_table(STAMPS_TOML);
    let earth_tbl = ReliefTable::earth();
    let noise = build_field(Some(&noise_tbl));
    let stamps = build_field(Some(&stamps_tbl));
    let earth = build_field(Some(&earth_tbl));
    let site = face_to_direction(&TangentWarp, Face(0), 0.12, 0.08);
    let aspect = 16.0 / 9.0;

    for alt_m in [2_000_000.0, 200_000.0, 20_000.0, 2_000.0, 200.0, 30.0, 1.8] {
        let make_lod = |f: &dyn HeightField| LodParams {
            cells: 32,
            viewport_h_px: 1440.0,
            tau_px: 6.0,
            max_level: 22,
            radius_m: R,
            max_height_m: LodParams::earth_1080p().max_height_m.max(f.max_abs_height_m() + 10.0),
            ..LodParams::earth_1080p()
        };
        let count_capped = |f: &dyn HeightField| -> usize {
            let h = f.height(site);
            let cam = Camera::at_surface_point(
                PlanetFixed(site * (R + h + alt_m)),
                Vec3::new(0.0, 0.0, 1.0),
                12f64.to_radians(),
                60f64.to_radians(),
                aspect,
                0.05,
            );
            let sel = select_nodes_in_view_field(&TangentWarp, &cam, f, &make_lod(f));
            sel.nodes.iter().filter(|n| n.capped).count()
        };
        let plain_capped = count_capped(&plain);
        let noise_capped = count_capped(&noise);
        let stamps_capped = count_capped(&stamps);
        let earth_capped = count_capped(&earth);
        assert!(
            noise_capped <= plain_capped,
            "LOD-012 held-back regression with noise recipes at alt={alt_m} m: {noise_capped} > {plain_capped}"
        );
        assert!(
            stamps_capped <= plain_capped,
            "LOD-012 held-back regression with stamp recipes at alt={alt_m} m: {stamps_capped} > {plain_capped}"
        );
        assert!(
            earth_capped <= plain_capped,
            "LOD-012 held-back regression with ReliefTable::earth() (micro) at alt={alt_m} m: {earth_capped} > {plain_capped}"
        );
    }
}

/// Strip Rust comments, raw string literals (`r#"..."#`, including WGSL shaders), normal string literals (`"..."`),
/// and char literals (`'...'`) while preserving newlines so line numbers stay accurate.
fn strip_comments_and_strings(src: &str) -> String {
    let b = src.as_bytes();
    let n = b.len();
    let mut out = String::with_capacity(n);
    let mut i = 0usize;
    while i < n {
        // Line comment
        if i + 1 < n && b[i] == b'/' && b[i + 1] == b'/' {
            while i < n && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Block comment (nested)
        if i + 1 < n && b[i] == b'/' && b[i + 1] == b'*' {
            let mut depth = 1usize;
            i += 2;
            while i < n && depth > 0 {
                if i + 1 < n && b[i] == b'/' && b[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if i + 1 < n && b[i] == b'*' && b[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if b[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
            }
            continue;
        }
        // Raw string literal: r"..." or r#"..."# (or br#"..."#)
        if b[i] == b'r' && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') || b[i - 1] == b'b') {
            let mut j = i + 1;
            while j < n && b[j] == b'#' {
                j += 1;
            }
            let hashes = j - (i + 1);
            if j < n && b[j] == b'"' {
                i = j + 1;
                while i < n {
                    if b[i] == b'"' {
                        let mut k = i + 1;
                        let mut matched = 0usize;
                        while matched < hashes && k < n && b[k] == b'#' {
                            matched += 1;
                            k += 1;
                        }
                        if matched == hashes {
                            i = k;
                            break;
                        }
                    }
                    if b[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
                continue;
            }
        }
        // Normal string literal: "..." with backslash escapes
        if b[i] == b'"' {
            i += 1;
            while i < n {
                if b[i] == b'\\' && i + 1 < n {
                    if b[i + 1] == b'\n' {
                        out.push('\n');
                    }
                    i += 2;
                } else if b[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    if b[i] == b'\n' {
                        out.push('\n');
                    }
                    i += 1;
                }
            }
            continue;
        }
        // Char literal: 'a', '\'', '\n' (avoid lifetimes like `'a` or `'static`)
        if b[i] == b'\'' {
            if i + 2 < n && b[i + 1] != b'\\' && b[i + 2] == b'\'' {
                i += 3;
                continue;
            }
            if i + 3 < n && b[i + 1] == b'\\' && b[i + 3] == b'\'' {
                i += 4;
                continue;
            }
        }
        out.push(b[i] as char);
        i += 1;
    }
    out
}

/// Strips `#[cfg(test)]` items (modules/functions/imports) from already comment-and-string-stripped Rust source,
/// preserving line count so reported line numbers stay accurate.
fn strip_cfg_test_blocks(code: &str) -> String {
    let bytes = code.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut i = 0usize;
    while i < n {
        if bytes[i] == b'#' && code[i..].starts_with("#[cfg(") {
            if let Some(close_rel) = code[i..].find(")]") {
                let attr_inner = &code[i + 6..i + close_rel];
                if attr_inner.trim() == "test" {
                    // Advance past attribute and any whitespace/attributes attached to the same item.
                    let mut j = i + close_rel + 2;
                    for &c in &bytes[i..j] {
                        if c == b'\n' {
                            out.push('\n');
                        }
                    }
                    // Find either `;` (e.g. `mod tests;` or `use ...;`) or `{ ... }` block at depth 0.
                    let mut depth = 0usize;
                    let mut seen_brace = false;
                    while j < n {
                        let c = bytes[j];
                        if c == b'\n' {
                            out.push('\n');
                        }
                        if c == b'{' {
                            depth += 1;
                            seen_brace = true;
                        } else if c == b'}' && depth > 0 {
                            depth -= 1;
                            if depth == 0 && seen_brace {
                                j += 1;
                                break;
                            }
                        } else if c == b';' && depth == 0 && !seen_brace {
                            j += 1;
                            break;
                        }
                        j += 1;
                    }
                    i = j;
                    continue;
                }
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn scan_source_for_tile_height_reads(rel: &str, raw: &str, allowlist: &[&str], patterns: &[&str]) -> Vec<String> {
    if allowlist.contains(&rel) {
        return Vec::new();
    }
    let stripped = strip_cfg_test_blocks(&strip_comments_and_strings(raw));
    let mut violations = Vec::new();
    for (idx, line) in stripped.lines().enumerate() {
        for &pat in patterns {
            if line.contains(pat) {
                violations.push(format!("{rel}:{} calls `{pat}` outside LOD-016 allowlist", idx + 1));
            }
        }
    }
    violations
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_rs_files(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(p);
        }
    }
}

// spec: LOD-016, TEST-247
#[test]
fn cpu_tile_height_caller_allowlist_guard() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let crates_dir = root.join("crates");
    // Documented LOD-016 allowlist of production `crates/*/src/**/*.rs` files that legitimately construct, encode, upload, forward, or conservatively summarize tile heights.
    let allowlist: &[&str] = &[
        "crates/generators/src/compact.rs",
        "crates/generators/src/dump.rs",
        "crates/generators/src/height.rs",
        "crates/generators/src/chain.rs",
        "crates/generators/src/stamp.rs",
        "crates/generators/src/water.rs",
        "crates/generators/src/manifest.rs",
        "crates/generators/src/mesh.rs",
        "crates/cache/src/codec.rs",
        "crates/cache/src/meshpack.rs",
        "crates/cache/src/tiles.rs",
        "crates/frame/src/one_material.rs",
        "crates/render/src/terrain.rs",
        "crates/render/src/reference.rs",
        "crates/app/src/editscale.rs",
        "crates/app/src/globalperf.rs",
        "crates/app/src/materialbench.rs",
        "crates/app/src/coverfeed.rs",
        "crates/app/src/matplan.rs",
        "crates/app/src/skeleton.rs",
        "crates/app/src/worldfield.rs",
    ];
    let patterns: &[&str] = &[
        ".rel_height(",
        ".parent_rel_height(",
        ".height_q(",
        ".min_height_m(",
        ".conservative_min_height_m(",
        ".shade_vertex(",
        ".shade_all(",
        ".parent_heights",
        ".hr_min",
        ".hr_step",
        ".tile_heights_filtered(",
        "decode_height_tile(",
        "generate_tile_field(",
        "generate_tile(",
        "compact_tile_field(",
    ];

    // Falsifiability self-check (LOD-016): injected reads in an unlisted file fail (including before/after #[cfg(test)]),
    // WGSL raw strings and #[cfg(test)] unit-test blocks pass, and normal strings with `/*` or `//` do not mask real reads.
    for injected in [
        "fn bad(t: &CompactTile) -> f32 { t.rel_height(0, 0) }",
        "fn bad(t: &CompactTile) -> f32 { t.shade_vertex(0).height }",
        "fn bad(t: &CompactTile) -> u32 { t.parent_heights[0] }",
        "fn bad(b: &[u8]) { let _ = decode_height_tile(b); }",
        "fn bad(t: &CompactTile) -> f32 { let _s = \"crates/*/src/\"; t.hr_min }",
        "fn bad(t: &CompactTile) -> f32 { let _s = \"http://example\"; t.rel_height(0, 0) }",
        "#[cfg(test)]\nmod tests { fn ok(t: &CompactTile) -> f32 { t.rel_height(0, 0) } }\nfn prod(t: &CompactTile) -> f32 { t.rel_height(0, 0) }",
    ] {
        assert!(
            !scan_source_for_tile_height_reads("crates/frame/src/pick.rs", injected, allowlist, patterns).is_empty(),
            "LOD-016 scanner failed to flag injected read: {injected}"
        );
    }
    for allowed_snippet in [
        "const S: &str = r#\"\nfn f() -> f32 { return rel_height(texel(0, 0)); }\n\"#;\n",
        "fn prod() {}\n#[cfg(test)]\nmod tests { fn t(x: &CompactTile) -> f32 { x.rel_height(0, 0) } }\n",
    ] {
        assert!(
            scan_source_for_tile_height_reads("crates/frame/src/pick.rs", allowed_snippet, allowlist, patterns).is_empty(),
            "LOD-016 scanner falsely flagged allowed snippet: {allowed_snippet}"
        );
    }

    let mut files = Vec::new();
    for entry in std::fs::read_dir(&crates_dir).expect("read crates/").flatten() {
        let src_dir = entry.path().join("src");
        if src_dir.is_dir() {
            collect_rs_files(&src_dir, &mut files);
        }
    }
    assert!(files.len() > 20, "expected to scan production Rust sources across crates/*/src/");

    let mut violations = Vec::new();
    for path in files {
        let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        let raw = std::fs::read_to_string(&path).expect("read source file");
        violations.extend(scan_source_for_tile_height_reads(&rel, &raw, allowlist, patterns));
    }
    assert!(violations.is_empty(), "LOD-016 unauthorized CPU tile-height caller(s) found:\n{}", violations.join("\n"));
}
