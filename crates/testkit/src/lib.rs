//! Test support: RGBA8 images, PNG I/O, golden comparison and image metrics.
//!
//! Goldens live in `tests/goldens/<adapter>/<name>.png` and are promoted only by the owner
//! (`/bless`). A test that finds no golden writes a *candidate* to
//! `target/review/candidates/<adapter>/<name>.png` and reports `Pending`; it never creates a golden.

use std::fmt;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

pub mod dem3dep;
pub mod glo30;
pub mod pair;
pub mod review;

/// An 8-bit RGBA image, row-major, no padding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Image {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        assert_eq!(rgba.len(), (width * height * 4) as usize, "RGBA buffer size does not match {width}x{height}");
        Self { width, height, rgba }
    }

    pub fn filled(width: u32, height: u32, px: [u8; 4]) -> Self {
        Self::new(width, height, px.iter().copied().cycle().take((width * height * 4) as usize).collect())
    }

    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]]
    }

    pub fn set_pixel(&mut self, x: u32, y: u32, px: [u8; 4]) {
        let i = ((y * self.width + x) * 4) as usize;
        self.rgba[i..i + 4].copy_from_slice(&px);
    }

    pub fn pixels(&self) -> impl Iterator<Item = [u8; 4]> + '_ {
        self.rgba.as_chunks::<4>().0.iter().copied()
    }

    /// Number of pixels exactly equal to `px`.
    pub fn count(&self, px: [u8; 4]) -> usize {
        self.pixels().filter(|p| *p == px).count()
    }
}

pub fn write_png(path: &Path, img: &Image) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut enc = png::Encoder::new(BufWriter::new(File::create(path)?), img.width, img.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(std::io::Error::other)?;
    w.write_image_data(&img.rgba).map_err(std::io::Error::other)
}

pub fn read_png(path: &Path) -> std::io::Result<Image> {
    let mut dec = png::Decoder::new(BufReader::new(File::open(path)?));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut reader = dec.read_info().map_err(std::io::Error::other)?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or_else(|| std::io::Error::other("PNG too large"))?];
    let info = reader.next_frame(&mut buf).map_err(std::io::Error::other)?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf.as_chunks::<3>().0.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        other => return Err(std::io::Error::other(format!("unsupported PNG colour type {other:?} in {}", path.display()))),
    };
    Ok(Image::new(info.width, info.height, rgba))
}

/// Walk up from the current directory to the repository root (the folder holding `docs/constitution.md`).
pub fn repo_root() -> PathBuf {
    let mut dir = std::env::current_dir().expect("current dir");
    loop {
        if dir.join("docs").join("constitution.md").is_file() {
            return dir;
        }
        assert!(dir.pop(), "repository root (docs/constitution.md) not found above the current directory");
    }
}

/// Turn an adapter description into a directory-safe key of the adapter *family*, e.g.
/// `dx12-microsoft-basic-render-driver` or `vulkan-llvmpipe`: parenthesised details (LLVM version, bit width) are
/// dropped so a driver or runner-image update does not orphan the goldens. The full driver string is recorded in
/// `driver.txt` beside the goldens and printed on every mismatch.
pub fn adapter_key(backend: &str, name: &str) -> String {
    let mut family = String::new();
    let mut depth = 0u32;
    for c in name.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => family.push(c),
            _ => {}
        }
    }
    let raw = format!("{backend}-{family}").to_lowercase();
    let mut key = String::new();
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() {
            key.push(c);
        } else if !key.ends_with('-') {
            key.push('-');
        }
    }
    key.trim_matches('-').to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tolerance {
    /// Debug views: every channel of every pixel must match.
    Exact,
    /// Per-channel absolute difference allowed (lit views; reviewed by the owner before use).
    MaxChannelDelta(u8),
}

impl Tolerance {
    fn allowed(self) -> u8 {
        match self {
            Tolerance::Exact => 0,
            Tolerance::MaxChannelDelta(d) => d,
        }
    }
}

#[derive(Debug)]
pub struct Diff {
    pub differing_pixels: usize,
    pub max_channel_delta: u8,
    pub first_differing: Option<(u32, u32)>,
}

fn channel_delta(a: [u8; 4], b: [u8; 4]) -> u8 {
    a.iter().zip(b.iter()).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)
}

pub fn diff(a: &Image, b: &Image, tol: Tolerance) -> Option<Diff> {
    assert_eq!((a.width, a.height), (b.width, b.height), "image sizes differ");
    let (mut n, mut max, mut first) = (0usize, 0u8, None);
    for (i, (pa, pb)) in a.pixels().zip(b.pixels()).enumerate() {
        let d = channel_delta(pa, pb);
        if d > tol.allowed() {
            n += 1;
            max = max.max(d);
            first.get_or_insert(((i as u32) % a.width, (i as u32) / a.width));
        }
    }
    (n > 0).then_some(Diff { differing_pixels: n, max_channel_delta: max, first_differing: first })
}

/// Diff visualisation: differing pixels red, matching pixels dimmed.
pub fn diff_image(a: &Image, b: &Image, tol: Tolerance) -> Image {
    let mut out = Image::filled(a.width, a.height, [0, 0, 0, 255]);
    for (i, (pa, pb)) in a.pixels().zip(b.pixels()).enumerate() {
        let px = if channel_delta(pa, pb) > tol.allowed() { [255, 0, 0, 255] } else { [pa[0] / 4, pa[1] / 4, pa[2] / 4, 255] };
        out.set_pixel((i as u32) % a.width, (i as u32) / a.width, px);
    }
    out
}

#[derive(Debug)]
pub enum GoldenOutcome {
    Match,
    /// No golden exists. A candidate was written; the owner must bless it.
    Pending {
        candidate: PathBuf,
    },
    Mismatch {
        diff: Diff,
        golden: PathBuf,
        candidate: PathBuf,
        diff_image: Option<PathBuf>,
    },
}

impl fmt::Display for GoldenOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GoldenOutcome::Match => write!(f, "golden match"),
            GoldenOutcome::Pending { candidate } => {
                write!(f, "PENDING BLESS: no golden yet; candidate written to {}", candidate.display())
            }
            GoldenOutcome::Mismatch { diff, golden, candidate, diff_image } => {
                write!(
                    f,
                    "golden MISMATCH: {} pixels differ (max channel delta {}, first at {:?}); golden {}, candidate {}",
                    diff.differing_pixels,
                    diff.max_channel_delta,
                    diff.first_differing,
                    golden.display(),
                    candidate.display()
                )?;
                if let Some(d) = diff_image {
                    write!(f, ", diff {}", d.display())?;
                }
                Ok(())
            }
        }
    }
}

/// Compare `img` with `tests/goldens/<adapter>/<name>.png` under `root`, writing review artefacts to
/// `root/target/review/`. Pure file logic, so it is testable without a GPU.
pub fn compare_golden_in(root: &Path, adapter: &str, name: &str, img: &Image, tol: Tolerance) -> std::io::Result<GoldenOutcome> {
    let golden = root.join("tests").join("goldens").join(adapter).join(format!("{name}.png"));
    let review = root.join("target").join("review");
    let candidate = review.join("candidates").join(adapter).join(format!("{name}.png"));
    if !golden.is_file() {
        write_png(&candidate, img)?;
        return Ok(GoldenOutcome::Pending { candidate });
    }
    let expected = read_png(&golden)?;
    if (expected.width, expected.height) != (img.width, img.height) {
        write_png(&candidate, img)?;
        let all = (img.width * img.height) as usize;
        return Ok(GoldenOutcome::Mismatch {
            diff: Diff { differing_pixels: all, max_channel_delta: 255, first_differing: Some((0, 0)) },
            golden,
            candidate,
            diff_image: None,
        });
    }
    match diff(&expected, img, tol) {
        None => {
            // A stale candidate or diff from an earlier run must not survive a match: golden-review would treat it as
            // current (ADR 0017).
            let _ = fs::remove_file(&candidate);
            let _ = fs::remove_file(review.join("diffs").join(adapter).join(format!("{name}.png")));
            Ok(GoldenOutcome::Match)
        }
        Some(d) => {
            write_png(&candidate, img)?;
            let diff_path = review.join("diffs").join(adapter).join(format!("{name}.png"));
            write_png(&diff_path, &diff_image(&expected, img, tol))?;
            Ok(GoldenOutcome::Mismatch { diff: d, golden, candidate, diff_image: Some(diff_path) })
        }
    }
}

/// Names listed (one per line, `#` comments allowed) in `tests/goldens/pending.txt` are goldens that are waiting for
/// the owner's `/bless`; a missing golden of such a name is reported but does not fail, even for a blessed adapter.
/// `/bless` removes the line when it promotes the golden.
pub fn is_listed_pending(root: &Path, name: &str) -> bool {
    std::fs::read_to_string(root.join("tests").join("goldens").join("pending.txt"))
        .map(|t| t.lines().map(str::trim).any(|l| l == name))
        .unwrap_or(false)
}

/// True when the owner has blessed at least one golden for this adapter.
pub fn adapter_has_goldens(root: &Path, adapter: &str) -> bool {
    std::fs::read_dir(root.join("tests").join("goldens").join(adapter))
        .map(|rd| rd.flatten().any(|e| e.path().extension().is_some_and(|x| x == "png")))
        .unwrap_or(false)
}

/// Why a missing golden fails (or `None` when it only reports). Strict mode fails every missing golden; an adapter that
/// already has blessed goldens fails unless the name is listed as pending; and with `require_adapter_goldens` (CI) an
/// adapter with no golden directory at all fails, so a key change cannot turn every golden into a silent PENDING.
pub fn pending_failure(root: &Path, adapter: &str, name: &str, strict: bool, require_adapter_goldens: bool) -> Option<&'static str> {
    if strict {
        return Some("strict mode: every golden must exist");
    }
    if require_adapter_goldens && !adapter_has_goldens(root, adapter) {
        return Some("this adapter has no golden directory (did its key or driver family change?); bless goldens for it or fix the key");
    }
    if adapter_has_goldens(root, adapter) && !is_listed_pending(root, name) {
        return Some("this adapter has blessed goldens, so a missing one is an error unless listed in tests/goldens/pending.txt");
    }
    None
}

/// The driver string recorded beside an adapter's goldens (`tests/goldens/<adapter>/driver.txt`), if any.
pub fn recorded_driver(root: &Path, adapter: &str) -> Option<String> {
    std::fs::read_to_string(root.join("tests").join("goldens").join(adapter).join("driver.txt")).ok().map(|s| s.trim().to_string())
}

/// Test-facing wrapper: panics with an actionable message (numbers, paths and both driver strings) on mismatch. A
/// missing golden is reported loudly and fails per [`pending_failure`]; the environment selects strictness
/// (`PLANET_GOLDEN_STRICT=1`, and `PLANET_REQUIRE_ADAPTER_GOLDENS=1` in CI).
pub fn assert_golden(adapter: &str, driver: &str, name: &str, img: &Image, tol: Tolerance) {
    if let Some(msg) = golden_failure(&repo_root(), adapter, driver, name, img, tol) {
        panic!("{msg}");
    }
}

/// Collects golden checks of one test and fails once at the end, listing every failure, so one run writes every
/// candidate of an adapter (ADR 0017) instead of stopping at the first mismatch.
pub struct GoldenChecks {
    root: PathBuf,
    adapter: String,
    driver: String,
    failures: Vec<String>,
}

impl GoldenChecks {
    pub fn new(adapter: &str, driver: &str) -> Self {
        Self::new_in(&repo_root(), adapter, driver)
    }

    /// [`GoldenChecks::new`] against the golden tree under `root` (tests).
    pub fn new_in(root: &Path, adapter: &str, driver: &str) -> Self {
        GoldenChecks { root: root.to_path_buf(), adapter: adapter.to_string(), driver: driver.to_string(), failures: Vec::new() }
    }

    /// Compare `img` with its golden (as [`assert_golden`]) and remember a failure instead of panicking.
    pub fn check(&mut self, name: &str, img: &Image, tol: Tolerance) {
        if let Some(msg) = golden_failure(&self.root, &self.adapter, &self.driver, name, img, tol) {
            self.failures.push(msg);
        }
    }

    /// Panic with every recorded failure, if any.
    pub fn finish(self) {
        if !self.failures.is_empty() {
            panic!("{} golden check(s) failed:\n{}", self.failures.len(), self.failures.join("\n"));
        }
    }
}

/// The failure message of one golden check, or `None` when it passes (a missing golden that only reports also passes).
fn golden_failure(root: &Path, adapter: &str, driver: &str, name: &str, img: &Image, tol: Tolerance) -> Option<String> {
    let root = root.to_path_buf();
    let outcome = compare_golden_in(&root, adapter, name, img, tol).expect("golden I/O");
    // Record the full driver string with the candidates, so a bless can commit it beside the goldens.
    let sidecar = root.join("target").join("review").join("candidates").join(adapter).join("driver.txt");
    let _ = std::fs::create_dir_all(sidecar.parent().expect("dir"));
    let _ = std::fs::write(&sidecar, format!("{driver}\n"));
    let drivers = || {
        format!(
            "driver now: {driver}; driver recorded with the goldens: {}",
            recorded_driver(&root, adapter).unwrap_or_else(|| "none".into())
        )
    };
    match &outcome {
        GoldenOutcome::Match => None,
        GoldenOutcome::Pending { .. } => {
            eprintln!("{name} [{adapter}]: {outcome}");
            let strict = std::env::var("PLANET_GOLDEN_STRICT").as_deref() == Ok("1");
            let require = std::env::var("PLANET_REQUIRE_ADAPTER_GOLDENS").as_deref() == Ok("1");
            pending_failure(&root, adapter, name, strict, require)
                .map(|why| format!("{name} [{adapter}]: {outcome}\n  {why}\n  {}", drivers()))
        }
        GoldenOutcome::Mismatch { .. } => Some(format!("{name} [{adapter}]: {outcome}\n  {}", drivers())),
    }
}

#[cfg(test)]
mod key_tests {
    use super::*;

    // spec: TEST-002
    #[test]
    fn a_running_adapter_without_golden_directory_fails_when_required() {
        let root = std::env::temp_dir().join(format!("planet-testkit-require-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        // CI: no goldens for this adapter at all -> fatal.
        assert!(pending_failure(&root, "new-key", "t", false, true).is_some());
        // Local, nothing blessed yet: only reports.
        assert!(pending_failure(&root, "new-key", "t", false, false).is_none());
        // Blessed adapter: a missing golden fails unless listed pending.
        write_png(&root.join("tests/goldens/a/x.png"), &Image::filled(1, 1, [0, 0, 0, 255])).unwrap();
        assert!(pending_failure(&root, "a", "t", false, true).is_some());
        assert!(pending_failure(&root, "a", "t", true, false).is_some());
        std::fs::write(root.join("tests/goldens/pending.txt"), "t\n").unwrap();
        assert!(pending_failure(&root, "a", "t", false, true).is_none());
        // The recorded driver string is read back for mismatch messages.
        std::fs::write(root.join("tests/goldens/a/driver.txt"), "llvmpipe (LLVM 20.1.2)\n").unwrap();
        assert_eq!(recorded_driver(&root, "a").as_deref(), Some("llvmpipe (LLVM 20.1.2)"));
        assert_eq!(recorded_driver(&root, "b"), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("planet-testkit-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    // spec: TEST-016
    #[test]
    fn golden_checks_report_every_mismatch_of_a_run_before_failing() {
        let root = tmp("checks");
        let (a, b) = (Image::filled(4, 4, [1, 2, 3, 255]), Image::filled(4, 4, [9, 9, 9, 255]));
        for n in ["g1", "g2", "g3"] {
            write_png(&root.join(format!("tests/goldens/ad/{n}.png")), &a).unwrap();
        }
        let mut checks = GoldenChecks::new_in(&root, "ad", "driver x");
        checks.check("g1", &b, Tolerance::Exact);
        checks.check("g2", &a, Tolerance::Exact);
        checks.check("g3", &b, Tolerance::Exact);
        let msg = *std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| checks.finish())).unwrap_err().downcast::<String>().unwrap();
        assert!(
            msg.starts_with("2 golden check(s) failed") && msg.contains("g1 [ad]") && msg.contains("g3 [ad]") && !msg.contains("g2 [ad]"),
            "{msg}"
        );
        for n in ["g1", "g3"] {
            assert!(root.join(format!("target/review/candidates/ad/{n}.png")).is_file(), "{n}: every candidate of the run is written");
        }
        GoldenChecks::new_in(&root, "ad", "driver x").finish();
    }

    // spec: TEST-016
    #[test]
    fn a_match_removes_a_stale_candidate_of_that_name() {
        let root = tmp("stale");
        let img = Image::filled(4, 4, [5, 6, 7, 255]);
        write_png(&root.join("tests/goldens/a/t.png"), &img).unwrap();
        let stale = root.join("target/review/candidates/a/t.png");
        write_png(&stale, &Image::filled(4, 4, [0, 0, 0, 255])).unwrap();
        write_png(&root.join("target/review/diffs/a/t.png"), &img).unwrap();
        assert!(matches!(compare_golden_in(&root, "a", "t", &img, Tolerance::Exact).unwrap(), GoldenOutcome::Match));
        assert!(!stale.exists() && !root.join("target/review/diffs/a/t.png").exists(), "a match leaves no candidate or diff behind");
    }

    // spec: TEST-002
    #[test]
    fn missing_golden_is_pending_and_never_creates_a_golden() {
        let root = tmp("pending");
        let img = Image::filled(4, 4, [1, 2, 3, 255]);
        let out = compare_golden_in(&root, "a", "t", &img, Tolerance::Exact).unwrap();
        let GoldenOutcome::Pending { candidate } = out else { panic!("expected Pending, got {out:?}") };
        assert!(candidate.is_file());
        assert!(!root.join("tests/goldens/a/t.png").exists(), "a golden must never be created by a test");
    }

    // spec: TEST-002, TEST-007
    #[test]
    fn mismatch_reports_numbers_and_writes_diff_image() {
        let root = tmp("match");
        let img = Image::filled(4, 4, [10, 20, 30, 255]);
        write_png(&root.join("tests/goldens/a/t.png"), &img).unwrap();
        assert!(matches!(compare_golden_in(&root, "a", "t", &img, Tolerance::Exact).unwrap(), GoldenOutcome::Match));

        let mut bad = img.clone();
        bad.set_pixel(2, 1, [10, 20, 35, 255]);
        let GoldenOutcome::Mismatch { diff, diff_image, candidate, .. } =
            compare_golden_in(&root, "a", "t", &bad, Tolerance::Exact).unwrap()
        else {
            panic!("expected Mismatch")
        };
        assert_eq!(diff.differing_pixels, 1);
        assert_eq!(diff.max_channel_delta, 5);
        assert_eq!(diff.first_differing, Some((2, 1)));
        assert!(diff_image.unwrap().is_file() && candidate.is_file());
        // The same change is inside a delta-5 tolerance.
        assert!(matches!(compare_golden_in(&root, "a", "t", &bad, Tolerance::MaxChannelDelta(5)).unwrap(), GoldenOutcome::Match));
    }

    // spec: TEST-002
    #[test]
    fn adapters_with_blessed_goldens_are_detected() {
        let root = tmp("blessed");
        assert!(!adapter_has_goldens(&root, "a"));
        write_png(&root.join("tests/goldens/a/t.png"), &Image::filled(1, 1, [0, 0, 0, 255])).unwrap();
        assert!(adapter_has_goldens(&root, "a"));
        assert!(!adapter_has_goldens(&root, "b"));
    }

    // spec: TEST-002
    #[test]
    fn pending_list_exempts_only_the_listed_names() {
        let root = tmp("pendinglist");
        std::fs::create_dir_all(root.join("tests/goldens")).unwrap();
        std::fs::write(
            root.join("tests/goldens/pending.txt"),
            "# waiting for /bless
new_view
",
        )
        .unwrap();
        assert!(is_listed_pending(&root, "new_view"));
        assert!(!is_listed_pending(&root, "other_view"));
        assert!(!is_listed_pending(&tmp("nolist"), "new_view"));
    }

    // spec: TEST-003
    #[test]
    fn counts_hole_pixels() {
        let mut img = Image::filled(8, 8, [0, 0, 0, 255]);
        img.set_pixel(3, 3, [255, 0, 255, 255]);
        img.set_pixel(4, 3, [255, 0, 255, 255]);
        assert_eq!(img.count([255, 0, 255, 255]), 2);
    }

    // spec: TEST-002
    #[test]
    fn png_round_trip_is_lossless() {
        let root = tmp("png");
        let mut img = Image::filled(3, 2, [9, 8, 7, 255]);
        img.set_pixel(1, 1, [200, 100, 50, 128]);
        write_png(&root.join("x.png"), &img).unwrap();
        assert_eq!(read_png(&root.join("x.png")).unwrap(), img);
    }

    // spec: TEST-002
    #[test]
    fn adapter_keys_are_directory_safe() {
        assert_eq!(adapter_key("Dx12", "Microsoft Basic Render Driver"), "dx12-microsoft-basic-render-driver");
        // The family key ignores driver and compiler versions: a Mesa or LLVM update must not orphan the goldens.
        assert_eq!(adapter_key("Vulkan", "llvmpipe (LLVM 15.0.7, 256 bits)"), "vulkan-llvmpipe");
        assert_eq!(adapter_key("Vulkan", "llvmpipe (LLVM 20.1.2, 256 bits)"), adapter_key("Vulkan", "llvmpipe (LLVM 21.0.0, 128 bits)"));
        assert_eq!(adapter_key("Vulkan", "NVIDIA GeForce RTX 3080 Ti Laptop GPU"), "vulkan-nvidia-geforce-rtx-3080-ti-laptop-gpu");
    }
}
