//! Tier C: the material bench scene end to end on the software adapter, with no store, bake or world file (REND-073, TEST-213).

fn run(args: &[&str]) -> Result<String, String> {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut buf = Vec::new();
    planet::run(&args, &mut buf).map(|_| String::from_utf8(buf).unwrap())
}

fn tmp(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("planet-bench-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// One pose per feature, a metre or two above the ground, small enough for the software adapter.
const POSES: &str = r#"
level_mask = true

[look]
ground_detail = 0.6

[[pose]]
feature = "pad"
name = "pad-eye"
altitude_m = 1.8
back_m = 300
heading_deg = 90
pitch_deg = 0
sun_local_hours = 15

[[pose]]
feature = "lod-step"
name = "ramp"
altitude_m = 1500
back_m = 9000
heading_deg = 0
pitch_deg = 4
sun_local_hours = 15
"#;

fn png_size(path: &std::path::Path) -> (u32, u32) {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "{}", path.display());
    (u32::from_be_bytes(bytes[16..20].try_into().unwrap()), u32::from_be_bytes(bytes[20..24].try_into().unwrap()))
}

/// The pixels of a PNG as 4-byte groups (the mask and the picture are written as 8-bit RGB or RGBA).
fn pixels(path: &std::path::Path) -> Vec<Vec<u8>> {
    let mut reader =
        png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))))
            .read_info()
            .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().expect("a buffer size")];
    let info = reader.next_frame(&mut buf).unwrap();
    let channels = info.color_type.samples();
    buf[..info.buffer_size()].chunks(channels).map(|c| c.to_vec()).collect()
}

fn call(dir: &std::path::Path, poses: &std::path::Path, extra: &[&str]) -> Result<String, String> {
    let mut a = vec![
        "test-render",
        "--scene",
        "material-bench",
        "--adapter",
        "software",
        "--size",
        "160x90",
        "--no-shadow-march",
        "--poses",
        poses.to_str().unwrap(),
        "--out-dir",
        dir.to_str().unwrap(),
    ];
    a.extend_from_slice(extra);
    run(&a)
}

// spec: REND-073, TEST-213
#[test]
fn the_material_bench_writes_a_picture_a_row_and_a_node_list_per_pose_with_no_store() {
    let (dir, poses) = (tmp("out"), tmp("poses.toml"));
    std::fs::write(&poses, POSES).unwrap();
    let out = call(&dir, &poses, &[]).expect("the bench runs on the software adapter");
    assert!(out.contains("NOT a measurement"), "the run says it is not a measurement: {out}");
    for name in ["pad-eye", "ramp"] {
        assert_eq!(png_size(&dir.join(format!("{name}-levels.png"))), (160, 90), "the level mask of {name}");
        assert_eq!(png_size(&dir.join(format!("{name}.png"))), (160, 90), "the picture of {name}");
        let nodes = std::fs::read_to_string(dir.join(format!("nodes-{name}.txt"))).unwrap();
        let rows: Vec<&str> = nodes.lines().filter(|l| !l.starts_with('#')).collect();
        assert!(!rows.is_empty(), "the plan of {name} has nodes");
        assert!(
            rows.iter().all(|r| r.split_whitespace().count() == 6),
            "a node row is face, level, x, y, morph start, morph end: {rows:?}"
        );
    }
    let index = std::fs::read_to_string(dir.join("bench.txt")).unwrap();
    let rows: Vec<Vec<&str>> = index.lines().filter(|l| !l.starts_with('#')).map(|l| l.split_whitespace().collect()).collect();
    assert_eq!(rows.len(), 2, "one row per pose: {index}");
    assert_eq!((rows[0][0], rows[0][1]), ("pad-eye", "pad"));
    assert_eq!((rows[1][0], rows[1][1]), ("ramp", "lod-step"));
    assert!(rows.iter().all(|r| r.len() == 14 && r[2] == "160" && r[3] == "90"), "the columns of bench.txt: {index}");
    // The mask holds the level colours: sky, and more than one level on the ramp's plan, and it is not the lit picture.
    let (mask, lit) = (pixels(&dir.join("ramp-levels.png")), pixels(&dir.join("ramp.png")));
    let colours: std::collections::BTreeSet<&Vec<u8>> = mask.iter().collect();
    assert!(colours.len() >= 3, "the level mask of the ramp holds {} colours: sky and at least two levels are expected", colours.len());
    assert_ne!(mask, lit, "the level mask is not the lit picture");
    // The ramp's plan holds more than one level: it has a level step to look at.
    let (lo, hi): (u32, u32) = (rows[1][11].parse().unwrap(), rows[1][12].parse().unwrap());
    assert!(hi > lo, "the plan of the ramp pose has one level only ({lo})");
}

// spec: REND-073, TEST-213
#[test]
fn the_material_bench_refuses_a_pose_without_a_feature_and_names_the_features() {
    let (dir, poses) = (tmp("refuse-out"), tmp("refuse-poses.toml"));
    std::fs::write(&poses, POSES.replace("feature = \"pad\"\n", "")).unwrap();
    let err = call(&dir, &poses, &[]).expect_err("a pose with no feature is refused");
    assert!(err.contains("'feature' is missing") && err.contains("lod-step"), "{err}");
    assert!(!dir.join("bench.txt").exists(), "a refused file writes no bench.txt");
}

// spec: REND-073, TEST-213
#[test]
fn the_level_mask_leaves_the_lit_picture_as_it_was() {
    let ramp = POSES.split("[[pose]]").nth(2).expect("the ramp pose");
    let with = format!("level_mask = true\n[[pose]]{ramp}");
    let without = with.replace("level_mask = true", "level_mask = false");
    let (dir_a, dir_b, file_a, file_b) = (tmp("mask-on"), tmp("mask-off"), tmp("mask-on.toml"), tmp("mask-off.toml"));
    std::fs::write(&file_a, with).unwrap();
    std::fs::write(&file_b, without).unwrap();
    call(&dir_a, &file_a, &[]).expect("the run with the mask");
    call(&dir_b, &file_b, &[]).expect("the run without it");
    assert!(
        dir_a.join("ramp-levels.png").exists() && !dir_b.join("ramp-levels.png").exists(),
        "the mask is written when asked and only then"
    );
    assert_eq!(pixels(&dir_a.join("ramp.png")), pixels(&dir_b.join("ramp.png")), "the lit picture differs with the mask drawn");
}
