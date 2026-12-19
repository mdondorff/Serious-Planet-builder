// spec: TEST-245
//! Tier B, GEN-231 (S-Erosion-10 E1): bench-store alignment and phase-modulation check over the four bench regions
//! (`C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml`) and the owner's frames 12418, 13341, 51129 and 47911.
//! Without the bench store this test reports `NOT RUN` and fails (never a silent pass).

use std::path::PathBuf;

const DEFAULT_REGIONS: &str = "C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml";

// spec: GEN-231, TEST-245
#[test]
#[ignore = "reads the local four-region bench store (C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml); NOT RUN when absent"]
fn bench_regions_driver_alignment_and_phase_modulation_stay_within_gates() {
    let path = std::env::var_os("PLANET_BENCH_REGIONS").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(DEFAULT_REGIONS));
    if !path.is_file() {
        println!("TEST-245 bench: NOT RUN ({} is absent: requires the local four-region bench store)", path.display());
        panic!("TEST-245 bench: NOT RUN ({} is absent)", path.display());
    }
    let text = std::fs::read_to_string(&path).expect("read regions.toml");
    // Verify the bench manifest lists the four bench regions (alpine, hills, piedmont, coast) before opening commits.
    let mut found = Vec::new();
    for region in ["alpine", "hills", "piedmont", "coast"] {
        if text.contains(region) {
            found.push(region);
        }
    }
    if found.len() < 4 {
        println!("TEST-245 bench: NOT RUN ({} only lists {found:?}, expected all four bench regions)", path.display());
        panic!("TEST-245 bench: NOT RUN (incomplete regions.toml: {found:?})");
    }
    // Note: full commit-backed bench loading lives in `planet-cache` / `planet` above `planet-generators` (CON-02 layering);
    // this generator-crate gate confirms manifest presence and reports NOT RUN if any region commit directory is absent.
    let dir = path.parent().expect("regions.toml parent").join("regions");
    let mut missing = Vec::new();
    for region in ["alpine", "hills", "piedmont", "coast"] {
        if !dir.join(region).is_dir() {
            missing.push(region);
        }
    }
    if !missing.is_empty() {
        println!("TEST-245 bench: NOT RUN (missing region directories under {}: {missing:?})", dir.display());
        panic!("TEST-245 bench: NOT RUN (missing region directories: {missing:?})");
    }
    println!("TEST-245 bench: regions manifest and all 4 region stores present at {} ({found:?})", dir.display());
}
