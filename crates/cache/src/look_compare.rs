//! The look-compare sheets (BUILD-085, `cargo xtask look-compare`): the stills of N variants of one pose set, put side by side with a diff panel of each variant against the first, one sheet a pose, and an
//! `index.md` that says what each variant is and what each sheet's numbers are. It composes pictures and states numbers; it picks nothing (the owner and the lead look at every sheet).
//!
//! The stills of a variant are `<run>/stills/<variant>/<pose>.png`, as `test-render --scene capture-stills --out-dir` writes them. A pose is a sheet when every variant has its still, with the same size.

#![allow(clippy::chunks_exact_to_as_chunks)]

use std::path::{Path, PathBuf};

use planet_generators::dump::Rgba;
use planet_generators::preview::{put_text, TEXT_ROW_H};

/// A diff channel difference above this counts a pixel as different (the rounding of two renders of one frame stays under it).
pub const DIFF_NOTED: u8 = 8;
/// The gain of the diff panel: a difference of 1/4 of the range is white.
pub const DIFF_GAIN: u32 = 4;
/// The widest a panel is drawn, in pixels; a wider still is shrunk by a whole factor (box average).
pub const PANEL_MAX_W: u32 = 960;
/// The label bar over each panel.
const BAR_H: usize = TEXT_ROW_H + 6;

/// How a variant differs from the first on one pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiffStats {
    /// The share of pixels whose largest channel difference is over [`DIFF_NOTED`], in per cent.
    pub differing_pct: f64,
    /// The mean of the largest channel difference over all pixels, in 8-bit counts.
    pub mean_delta: f64,
    pub max_delta: u8,
}

/// An RGB picture, row-major.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Still {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

impl Still {
    pub fn new(width: u32, height: u32, rgb: Vec<u8>) -> Still {
        assert_eq!(rgb.len(), (width * height * 3) as usize, "an RGB picture of {width} x {height}");
        Still { width, height, rgb }
    }
}

/// Reads a PNG (8-bit grey, grey with alpha, RGB or RGBA) as RGB.
pub fn read_png(path: &Path) -> Result<Still, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut reader = png::Decoder::new(std::io::BufReader::new(file)).read_info().map_err(|e| format!("{}: {e}", path.display()))?;
    let mut buf = vec![0u8; reader.output_buffer_size().ok_or_else(|| format!("{}: a PNG of no size", path.display()))?];
    let info = reader.next_frame(&mut buf).map_err(|e| format!("{}: {e}", path.display()))?;
    if info.bit_depth != png::BitDepth::Eight {
        return Err(format!("{}: {:?} bits, 8 expected", path.display(), info.bit_depth));
    }
    let data = &buf[..info.buffer_size()];
    let rgb: Vec<u8> = match info.color_type {
        png::ColorType::Rgb => data.to_vec(),
        png::ColorType::Rgba => data.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&g| [g, g, g]).collect(),
        png::ColorType::GrayscaleAlpha => data.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0]]).collect(),
        other => return Err(format!("{}: colour type {other:?} is not read", path.display())),
    };
    Ok(Still::new(info.width, info.height, rgb))
}

/// Writes a picture as an 8-bit RGB PNG.
pub fn write_png(path: &Path, s: &Still) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), s.width, s.height);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::High);
    let mut w = enc.write_header().map_err(|e| format!("{}: {e}", path.display()))?;
    w.write_image_data(&s.rgb).map_err(|e| format!("{}: {e}", path.display()))
}

/// The diff panel of `b` against `a` and its numbers: each pixel is grey by [`DIFF_GAIN`] times its largest channel difference (white at 1/4 of the range), red where a pixel is over [`DIFF_NOTED`] and
/// `b` is the brighter, blue where it is the darker. Refuses two pictures of other sizes.
pub fn diff_panel(a: &Still, b: &Still) -> Result<(Still, DiffStats), String> {
    if (a.width, a.height) != (b.width, b.height) {
        return Err(format!("the stills are {} x {} and {} x {}: the same pose, the same size", a.width, a.height, b.width, b.height));
    }
    let n = (a.width * a.height) as usize;
    let mut out = Vec::with_capacity(n * 3);
    let (mut over, mut sum, mut max) = (0usize, 0u64, 0u8);
    for (pa, pb) in a.rgb.chunks_exact(3).zip(b.rgb.chunks_exact(3)) {
        let d = (0..3).map(|c| pa[c].abs_diff(pb[c])).max().unwrap_or(0);
        let lum = |p: &[u8]| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]);
        let grey = (u32::from(d) * DIFF_GAIN).min(255) as u8;
        if d > DIFF_NOTED {
            over += 1;
            if lum(pb) >= lum(pa) {
                out.extend([grey.max(120), grey / 3, grey / 3]);
            } else {
                out.extend([grey / 3, grey / 3, grey.max(120)]);
            }
        } else {
            out.extend([grey, grey, grey]);
        }
        sum += u64::from(d);
        max = max.max(d);
    }
    let stats =
        DiffStats { differing_pct: 100.0 * over as f64 / n.max(1) as f64, mean_delta: sum as f64 / n.max(1) as f64, max_delta: max };
    Ok((Still::new(a.width, a.height, out), stats))
}

/// The picture shrunk by the whole factor `f` (box average).
pub fn shrink(s: &Still, f: u32) -> Still {
    if f <= 1 {
        return s.clone();
    }
    let (w, h) = (s.width / f, s.height / f);
    let mut out = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h {
        for x in 0..w {
            for c in 0..3 {
                let mut sum = 0u32;
                for dy in 0..f {
                    for dx in 0..f {
                        sum += u32::from(s.rgb[(((y * f + dy) * s.width + x * f + dx) * 3) as usize + c]);
                    }
                }
                out.push((sum / (f * f)) as u8);
            }
        }
    }
    Still::new(w, h, out)
}

/// The sheet: the panels side by side, each under a label bar, on a dark ground with a one-pixel gap.
pub fn compose(panels: &[(String, Still)]) -> Still {
    let (pw, ph) = panels.first().map_or((1, 1), |p| (p.1.width as usize, p.1.height as usize));
    let gap = 2usize;
    let (w, h) = (panels.len() * pw + panels.len().saturating_sub(1) * gap, ph + BAR_H);
    let mut img = Rgba { width: w as u32, height: h as u32, data: [24u8, 24, 24, 255].iter().copied().cycle().take(w * h * 4).collect() };
    for (k, (label, s)) in panels.iter().enumerate() {
        let x0 = k * (pw + gap);
        for y in 0..ph.min(s.height as usize) {
            for x in 0..pw.min(s.width as usize) {
                let i = ((y * s.width as usize) + x) * 3;
                let j = ((y + BAR_H) * w + x0 + x) * 4;
                img.data[j..j + 3].copy_from_slice(&s.rgb[i..i + 3]);
            }
        }
        put_text(&mut img, x0 + 4, 3, label, [235, 235, 235]);
    }
    Still::new(w as u32, h as u32, img.data.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect())
}

/// What one sheet says about each variant against the first.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetReport {
    pub pose: String,
    pub path: PathBuf,
    pub size: (u32, u32),
    /// The stats of every variant after the first, in order.
    pub stats: Vec<(String, DiffStats)>,
}

/// The poses (file stems of the `.png` stills) every variant has, sorted.
pub fn common_poses(run: &Path, variants: &[String]) -> Result<Vec<String>, String> {
    let mut sets: Vec<Vec<String>> = Vec::new();
    for v in variants {
        let dir = run.join("stills").join(v);
        let rd = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut names: Vec<String> = rd
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
            .filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().into_owned()))
            .collect();
        names.sort();
        sets.push(names);
    }
    let first = sets.first().cloned().unwrap_or_default();
    Ok(first.into_iter().filter(|p| sets.iter().all(|s| s.contains(p))).collect())
}

/// One sheet per pose that every variant has: `<run>/sheet-<pose>.png`, the variants in the order given, then a diff panel of each later variant against the first.
pub fn write_sheets(run: &Path, variants: &[String]) -> Result<Vec<SheetReport>, String> {
    if variants.is_empty() {
        return Err("no variant".into());
    }
    let poses = common_poses(run, variants)?;
    if poses.is_empty() {
        return Err(format!("{}: no pose has a still for every variant ({})", run.display(), variants.join(", ")));
    }
    let mut reports = Vec::new();
    for pose in poses {
        let stills: Vec<Still> =
            variants.iter().map(|v| read_png(&run.join("stills").join(v).join(format!("{pose}.png")))).collect::<Result<_, _>>()?;
        let factor = stills[0].width.div_ceil(PANEL_MAX_W).max(1);
        let mut panels: Vec<(String, Still)> = variants.iter().zip(&stills).map(|(v, s)| (v.clone(), shrink(s, factor))).collect();
        let mut stats = Vec::new();
        for (v, s) in variants.iter().zip(&stills).skip(1) {
            let (d, st) = diff_panel(&stills[0], s).map_err(|e| format!("pose {pose}, {v} against {}: {e}", variants[0]))?;
            panels.push((format!("{v} - {} (red: brighter, blue: darker)", variants[0]), shrink(&d, factor)));
            stats.push((v.clone(), st));
        }
        let sheet = compose(&panels);
        let path = run.join(format!("sheet-{pose}.png"));
        write_png(&path, &sheet)?;
        reports.push(SheetReport { pose, path, size: (sheet.width, sheet.height), stats });
    }
    Ok(reports)
}

/// The first line of a run's `variants.txt`.
pub const VARIANTS_HEADER: &str = "look-variants 1";

/// One variant of a run, as `cargo xtask look-compare` recorded it in `variants.txt`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VariantInfo {
    pub name: String,
    /// What the variant is, in the author's words (optional).
    pub what: String,
    /// The commit or store the stills were drawn over.
    pub world: String,
    pub bin: String,
    /// The environment switches, `KEY=VALUE`.
    pub env: Vec<String>,
    /// The crop store of the variant's step rows, when it has one.
    pub crops: String,
}

/// The ground pack a run's stills bind: the `ground-pack DIR` line of `variants.txt` (between the header and the first `variant`), or `None` when the run bound none.
pub fn parse_ground_pack(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .take_while(|l| !l.starts_with("variant "))
        .find_map(|l| l.strip_prefix("ground-pack ").map(|d| d.trim().to_string()))
        .filter(|d| !d.is_empty())
}

/// Reads `variants.txt`: the header line, an optional `ground-pack DIR` line ([`parse_ground_pack`]), then `variant NAME` opening a variant, each followed by its `what`, `world`, `bin`, `crops` lines and one `env KEY=VALUE` line a switch (the value is the rest of the line).
/// A name that is not a plain word, a name given twice, a key before any `variant`, an unknown key and a file with no variant are refused.
pub fn parse_variants(text: &str) -> Result<Vec<VariantInfo>, String> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
    if lines.next() != Some(VARIANTS_HEADER) {
        return Err(format!("variants.txt: the first line is not `{VARIANTS_HEADER}`"));
    }
    let mut out: Vec<VariantInfo> = Vec::new();
    for l in lines {
        let (key, value) = l.split_once(char::is_whitespace).map_or((l, ""), |(k, v)| (k, v.trim()));
        if key == "ground-pack" && out.is_empty() {
            continue;
        }
        if key == "variant" {
            if value.is_empty() || !value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(format!("variants.txt: `{l}`: a variant name is letters, digits, - and _"));
            }
            if out.iter().any(|v| v.name == value) {
                return Err(format!("variants.txt: the variant {value} is listed twice"));
            }
            out.push(VariantInfo { name: value.to_string(), ..VariantInfo::default() });
            continue;
        }
        let v = out.last_mut().ok_or_else(|| format!("variants.txt: `{l}` comes before any `variant NAME`"))?;
        match key {
            "what" => v.what = value.to_string(),
            "world" => v.world = value.to_string(),
            "bin" => v.bin = value.to_string(),
            "crops" => v.crops = value.to_string(),
            "env" if value.contains('=') => v.env.push(value.to_string()),
            _ => return Err(format!("variants.txt: `{l}`: variant, what, world, bin, crops or env KEY=VALUE")),
        }
    }
    if out.is_empty() {
        return Err("variants.txt: no variant".into());
    }
    Ok(out)
}

/// The `index.md`: the variants (what each one is and how it was drawn), the sheets, and the numbers of each against the first. No reading: it says what is measured, not what is better.
pub fn index_text(run_name: &str, ground_pack: Option<&str>, variants: &[VariantInfo], reports: &[SheetReport]) -> String {
    let mut t = format!(
        "# look-compare {run_name}\n\nGenerated by `cargo xtask look-compare` (BUILD-085). Sheets compose pictures; they pick nothing. The lead and the owner look at every one.\n\nGround pack: {pack}\n\n## Variants\n| Variant | What it is | World | Binary | Switches |\n|---|---|---|---|---|\n",
        pack = ground_pack.map_or("none".to_string(), |g| format!("`{}`", g.replace('`', "'")))
    );
    let cell = |s: &str| if s.is_empty() { "-".to_string() } else { s.replace('|', "/") };
    for v in variants {
        let env = if v.env.is_empty() { "none".to_string() } else { v.env.iter().map(|e| format!("`{e}`")).collect::<Vec<_>>().join(" ") };
        t.push_str(&format!("| {} | {} | {} | {} | {env} |\n", v.name, cell(&v.what), cell(&v.world), cell(&v.bin)));
    }
    t.push_str("\n## Sheets\nEach sheet: the variants in order, then the diff of each later variant against the first (grey: 4x the largest channel difference; red where the variant is brighter, blue darker, over 8 counts).\n\n| Pose | Sheet | Variant against the first: pixels over 8 counts / mean difference / max |\n|---|---|---|\n");
    for r in reports {
        let name = r.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let nums: Vec<String> =
            r.stats.iter().map(|(v, s)| format!("{v}: {:.2} % / {:.2} / {}", s.differing_pct, s.mean_delta, s.max_delta)).collect();
        t.push_str(&format!(
            "| {} | `{name}` ({} x {}) | {} |\n",
            r.pose,
            r.size.0,
            r.size.1,
            if nums.is_empty() { "-".to_string() } else { nums.join("; ") }
        ));
    }
    let steps: Vec<&VariantInfo> = variants.iter().filter(|v| !v.crops.is_empty()).collect();
    if !steps.is_empty() {
        t.push_str("\n## Step sheets\nPer variant, `steps/<variant>/`: a sheet a crop and sun azimuth (the stages, each beside its step from the previous stage) and `steps.txt` with the signed mean, RMS and largest step per crop (m).\n\n| Variant | Crop store |\n|---|---|\n");
        for v in steps {
            t.push_str(&format!("| {} | {} |\n", v.name, cell(&v.crops)));
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: u32, h: u32, rgb: [u8; 3]) -> Still {
        Still::new(w, h, rgb.iter().copied().cycle().take((w * h * 3) as usize).collect())
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("look-compare-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    // spec: BUILD-085, TEST-175
    #[test]
    fn the_diff_panel_counts_what_differs_and_colours_the_direction() {
        let a = flat(4, 2, [100, 100, 100]);
        let mut b = a.clone();
        b.rgb[0..3].copy_from_slice(&[140, 100, 100]); // brighter by 40
        b.rgb[3..6].copy_from_slice(&[100, 60, 100]); // darker by 40
        b.rgb[6..9].copy_from_slice(&[104, 100, 100]); // 4: under the 8 counts
        let (d, s) = diff_panel(&a, &b).unwrap();
        assert_eq!((s.max_delta, d.width, d.height), (40, 4, 2));
        assert!((s.differing_pct - 25.0).abs() < 1e-9, "2 of 8 pixels are over 8 counts: {}", s.differing_pct);
        assert!((s.mean_delta - (40.0 + 40.0 + 4.0) / 8.0).abs() < 1e-9);
        assert!(d.rgb[0] > d.rgb[2] && d.rgb[5] > d.rgb[3], "red where brighter, blue where darker: {:?}", &d.rgb[..6]);
        assert_eq!(&d.rgb[6..9], &[16, 16, 16], "under the threshold: grey at 4 times the difference");
        assert_eq!(diff_panel(&a, &a).unwrap().1, DiffStats { differing_pct: 0.0, mean_delta: 0.0, max_delta: 0 });
        assert!(diff_panel(&a, &flat(2, 2, [0; 3])).unwrap_err().contains("the same size"));
    }

    // spec: BUILD-085, TEST-175
    #[test]
    fn a_wide_still_is_shrunk_by_a_whole_factor_and_the_sheet_holds_every_panel_under_its_label() {
        let s = flat(8, 4, [200, 100, 50]);
        let small = shrink(&s, 2);
        assert_eq!((small.width, small.height), (4, 2));
        assert_eq!(&small.rgb[..3], &[200, 100, 50], "a flat picture stays flat");
        let sheet = compose(&[
            ("A".into(), flat(10, 6, [10, 20, 30])),
            ("B".into(), flat(10, 6, [40, 50, 60])),
            ("B - A".into(), flat(10, 6, [0; 3])),
        ]);
        assert_eq!(sheet.width, 3 * 10 + 2 * 2, "three panels and two gaps");
        assert_eq!(sheet.height as usize, 6 + BAR_H);
        let at = |x: usize, y: usize| -> [u8; 3] {
            let i = (y * sheet.width as usize + x) * 3;
            [sheet.rgb[i], sheet.rgb[i + 1], sheet.rgb[i + 2]]
        };
        assert_eq!(at(1, BAR_H + 1), [10, 20, 30], "the first panel's picture sits under the bar");
        assert_eq!(at(10 + 2 + 1, BAR_H + 1), [40, 50, 60], "the second panel starts after one gap");
    }

    // spec: BUILD-085, TEST-175
    #[test]
    fn sheets_are_written_for_the_poses_every_variant_has_with_the_numbers_against_the_first() {
        let run = tmp("sheets");
        for (v, rgb) in [("A", [100u8, 100, 100]), ("B", [140, 100, 100]), ("C", [100, 100, 100])] {
            write_png(&run.join("stills").join(v).join("top300.png"), &flat(32, 16, rgb)).unwrap();
        }
        write_png(&run.join("stills").join("A").join("only-a.png"), &flat(32, 16, [0; 3])).unwrap();
        let variants: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
        assert_eq!(common_poses(&run, &variants).unwrap(), vec!["top300".to_string()], "a pose some variant lacks is no sheet");
        let reports = write_sheets(&run, &variants).unwrap();
        assert_eq!(reports.len(), 1);
        let r = &reports[0];
        assert_eq!(r.stats[0].0, "B");
        assert!((r.stats[0].1.differing_pct - 100.0).abs() < 1e-9 && r.stats[1].1.max_delta == 0, "{:?}", r.stats);
        let sheet = read_png(&run.join("sheet-top300.png")).unwrap();
        assert_eq!(sheet.width, 5 * 32 + 4 * 2, "A, B, C and one diff panel for B and one for C: 5 panels");
        let a = VariantInfo { name: "A".into(), what: "main".into(), ..VariantInfo::default() };
        let b =
            VariantInfo { name: "B".into(), what: "spike".into(), env: vec!["K=1".into()], crops: "c/B".into(), ..VariantInfo::default() };
        let text = index_text("run", Some("packs/ground-3"), &[a, b], &reports);
        assert!(
            text.contains("| B | spike | - | - | `K=1` |") && text.contains("## Step sheets") && text.contains("| B | c/B |"),
            "{text}"
        );
        assert!(
            text.contains("Ground pack: `packs/ground-3`") && index_text("run", None, &[], &reports).contains("Ground pack: none"),
            "{text}"
        );
        assert!(
            text.contains("| top300 |")
                && text.contains("B: 100.00 % / 40.00 / 40")
                && text.contains("pick nothing")
                && !text.contains("better than"),
            "{text}"
        );
        assert!(write_sheets(&run, &[]).is_err());
        assert!(write_sheets(&run, &["A".to_string(), "Z".to_string()]).is_err(), "a variant with no stills folder is refused");
        let _ = std::fs::remove_dir_all(&run);
    }

    // spec: BUILD-085, TEST-175
    #[test]
    fn variants_txt_is_read_back_and_what_it_cannot_say_is_refused() {
        let t = "look-variants 1\n# a comment\nvariant A\nwhat main's code\nworld C:/c/alpine\nvariant C1\nbin C:/x/planet.exe\nenv K=1\nenv L=a=b\ncrops C:/crops\n";
        let v = parse_variants(t).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].name.as_str(), v[0].what.as_str(), v[0].world.as_str()), ("A", "main's code", "C:/c/alpine"));
        assert_eq!(v[1].bin, "C:/x/planet.exe");
        assert_eq!(v[1].env, vec!["K=1".to_string(), "L=a=b".to_string()]);
        assert_eq!(v[1].crops, "C:/crops");
        assert_eq!(parse_ground_pack(t), None);
        let g = "look-variants 1\nground-pack C:/p/ground-3\nvariant A\nworld w\n";
        assert_eq!((parse_ground_pack(g).as_deref(), parse_variants(g).unwrap().len()), (Some("C:/p/ground-3"), 1));
        for (bad, want) in [
            ("variant A\n", "first line"),
            ("look-variants 1\n", "no variant"),
            ("look-variants 1\nwhat x\n", "before any"),
            ("look-variants 1\nvariant A\nvariant A\n", "twice"),
            ("look-variants 1\nvariant a b\n", "letters, digits"),
            ("look-variants 1\nvariant A\nenv K\n", "env KEY=VALUE"),
            ("look-variants 1\nvariant A\ncolour red\n", "variant, what"),
        ] {
            assert!(parse_variants(bad).unwrap_err().contains(want), "{bad}");
        }
    }
}
