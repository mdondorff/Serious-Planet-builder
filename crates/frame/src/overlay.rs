//! The viewer's debug overlay (VIEW-085): the text that names the variant and the build, the short window title and the
//! variant label's choice. Pure functions of their arguments, so a test reads the lines without a window; the window (egui
//! overlay, F9's picture) only draws what they return.

use crate::viewer::StatsReport;

/// The label of a build that sets none.
pub const DEFAULT_LABEL: &str = "main";
/// The environment variable that names the variant (VIEW-085).
pub const LABEL_VAR: &str = "PLANET_LABEL";
/// The older name of the same variable, which the spike builds of S-Erosion-6 used; it stays an alias.
pub const LABEL_ALIAS_VAR: &str = "PLANET_SPIKE_O3_LABEL";

/// Characters of the commit hash the overlay shows.
pub const SHORT_COMMIT_CHARS: usize = 9;
/// Columns the overlay's status line is wrapped at (the F9 picture draws the lines as they are).
pub const WRAP_COLUMNS: usize = 96;

/// The variant label: `planet_label` (`PLANET_LABEL`), else `spike_label` (`PLANET_SPIKE_O3_LABEL`), else `main`; a value that is empty
/// after trimming counts as unset, and white space inside a label becomes `_` (the bundle records it as one word).
pub fn label_of(planet_label: Option<&str>, spike_label: Option<&str>) -> String {
    [planet_label, spike_label]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|s| !s.is_empty())
        .map_or_else(|| DEFAULT_LABEL.to_string(), |s| s.split_whitespace().collect::<Vec<_>>().join("_"))
}

/// The commit and the branch of the working tree a binary was compiled in (VIEW-085); `unknown` where git could not say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildInfo {
    /// `git rev-parse HEAD`, `+dirty` appended where tracked files of the build differed from it.
    pub commit: String,
    pub branch: String,
}

impl BuildInfo {
    pub fn unknown() -> Self {
        Self { commit: "unknown".to_string(), branch: "unknown".to_string() }
    }

    /// The commit cut to [`SHORT_COMMIT_CHARS`] characters; a `+dirty` mark is kept.
    pub fn short_commit(&self) -> String {
        match self.commit.split_once('+') {
            Some((hash, mark)) => format!("{}+{mark}", cut(hash)),
            None => cut(&self.commit).to_string(),
        }
    }
}

fn cut(hash: &str) -> &str {
    match hash.char_indices().nth(SHORT_COMMIT_CHARS) {
        Some((i, _)) => &hash[..i],
        None => hash,
    }
}

/// What a bundle records of the variant and the build (VIEW-085): the label and the branch, beside its `commit` line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildStamp {
    pub label: String,
    pub branch: String,
}

/// What the overlay shows.
#[derive(Clone, Debug)]
pub struct OverlayInfo<'a> {
    pub label: &'a str,
    pub build: &'a BuildInfo,
    /// The frame rate and the cpu time of the last window of frames; `None` before the first report.
    pub stats: Option<StatsReport>,
    /// GPU time of the terrain pass; `None` when the device has no timestamps or none was taken yet.
    pub gpu_ms: Option<f64>,
    pub altitude_m: f64,
    /// [`Readiness::summary`](crate::viewer::Readiness::summary): the stream and bake status.
    pub readiness: &'a str,
    /// The rest of what the window title carried (the camera, the view, the input, the world, the look and the lens): `|`-separated.
    pub status: &'a str,
    /// The notice of an F9 capture while it is shown.
    pub notice: Option<&'a str>,
}

/// An altitude as the title writes it: metres below 10 km, kilometres above.
pub fn altitude_text(altitude_m: f64) -> String {
    if altitude_m >= 10_000.0 {
        format!("{:.0} km", altitude_m / 1000.0)
    } else {
        format!("{altitude_m:.1} m")
    }
}

/// The lines of the overlay, top to bottom: the label, the build, the frame statistics, the altitude, the stream and bake status, the rest of
/// the status wrapped at [`WRAP_COLUMNS`], and the notice of a capture. A pure function of `i`.
pub fn overlay_lines(i: &OverlayInfo<'_>) -> Vec<String> {
    let mut lines = vec![i.label.to_string(), format!("build {} on {}", i.build.short_commit(), i.build.branch)];
    let gpu = i.gpu_ms.map_or("gpu n/a".to_string(), |g| format!("gpu {g:.2} ms"));
    lines.push(match i.stats {
        Some(r) => format!("{:.0} fps | cpu {:.2} ms | {gpu}", r.fps, r.cpu_ms),
        None => format!("- fps | cpu - | {gpu}"),
    });
    lines.push(format!("alt {}", altitude_text(i.altitude_m)));
    lines.push(i.readiness.to_string());
    lines.extend(wrap(i.status, WRAP_COLUMNS));
    if let Some(n) = i.notice {
        lines.push(n.to_string());
    }
    lines
}

/// `text` cut into lines of at most `columns` characters at its ` | ` separators (a part longer than a line stays one line).
pub fn wrap(text: &str, columns: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for part in text.split(" | ").map(str::trim).filter(|p| !p.is_empty()) {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 3 + part.chars().count() <= columns => {
                line.push_str(" | ");
                line.push_str(part);
            }
            _ => lines.push(part.to_string()),
        }
    }
    lines
}

/// The window title once the viewer runs (VIEW-085): the label and the frame rate, and the notice of a capture while it is shown. The rest of
/// what the title carried is in the overlay.
pub fn short_title(label: &str, fps: f64, notice: Option<&str>) -> String {
    match notice {
        Some(n) => format!("planet [{label}] | {fps:.0} fps | {n}"),
        None => format!("planet [{label}] | {fps:.0} fps"),
    }
}

/// The window title where no overlay is visible (`--no-ui`, the editor mode, F2 off; VIEW-085): the label first, then everything the title
/// carried before the overlay (`full` is [`title`](crate::viewer::title)'s text, `input` the rest of it), then the notice of a capture.
pub fn long_title(label: &str, full: &str, input: &str, notice: Option<&str>) -> String {
    let full = full.strip_prefix("planet | ").unwrap_or(full);
    let mut t = format!("planet [{label}] | {full} | {input}");
    if let Some(n) = notice {
        t += &format!(" | {n}");
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build() -> BuildInfo {
        BuildInfo { commit: "0123456789abcdef0123456789abcdef01234567".to_string(), branch: "change/viewer-debug-overlay".to_string() }
    }

    fn info<'a>(label: &'a str, build: &'a BuildInfo) -> OverlayInfo<'a> {
        OverlayInfo {
            label,
            build,
            stats: Some(StatsReport { fps: 59.6, cpu_ms: 4.256 }),
            gpu_ms: Some(7.1),
            altitude_m: 1234.56,
            readiness: "ready - bake 3/3, prefill n/a, view 100% (lag 0.00)",
            status: "flight 3.0 s | alt 1.2 km | detail natural | store bench",
            notice: None,
        }
    }

    // spec: VIEW-085, TEST-186
    #[test]
    fn the_label_is_planet_label_then_the_spike_alias_then_main_and_a_blank_value_is_unset() {
        assert_eq!(label_of(Some("e3p"), Some("e1")), "e3p", "PLANET_LABEL wins");
        assert_eq!(label_of(None, Some("e3r2-fast")), "e3r2-fast", "the spike name stays an alias");
        assert_eq!(label_of(None, None), "main");
        assert_eq!(label_of(Some("   "), None), "main", "blank counts as unset");
        assert_eq!(label_of(Some(""), Some("e1")), "e1", "a blank PLANET_LABEL falls to the alias");
        assert_eq!(label_of(Some(" e3 p "), None), "e3_p", "white space inside becomes one word");
    }

    // spec: VIEW-085, TEST-186
    #[test]
    fn the_commit_is_cut_to_nine_characters_and_keeps_its_dirty_mark_and_unknown() {
        let mut b = build();
        assert_eq!(b.short_commit(), "012345678");
        b.commit = format!("{}+dirty", b.commit);
        assert_eq!(b.short_commit(), "012345678+dirty");
        assert_eq!(BuildInfo::unknown().short_commit(), "unknown");
        let short = BuildInfo { commit: "abc".to_string(), branch: "b".to_string() };
        assert_eq!(short.short_commit(), "abc", "a short hash is not padded");
    }

    // spec: VIEW-085, TEST-186
    #[test]
    fn the_overlay_names_the_label_the_build_the_statistics_the_altitude_and_the_status() {
        let b = build();
        let lines = overlay_lines(&info("e3p", &b));
        assert_eq!(lines[0], "e3p", "the label comes first");
        assert_eq!(lines[1], "build 012345678 on change/viewer-debug-overlay");
        assert_eq!(lines[2], "60 fps | cpu 4.26 ms | gpu 7.10 ms");
        assert_eq!(lines[3], "alt 1234.6 m");
        assert!(lines[4].starts_with("ready - bake 3/3"), "the stream and bake status: {}", lines[4]);
        assert_eq!(lines[5], "flight 3.0 s | alt 1.2 km | detail natural | store bench");
        assert_eq!(lines.len(), 6, "no notice, no more lines");
    }

    // spec: VIEW-085, TEST-186
    #[test]
    fn a_missing_gpu_time_and_a_missing_report_are_said_and_a_capture_notice_is_the_last_line() {
        let b = build();
        let mut i = info("main", &b);
        i.gpu_ms = None;
        i.stats = None;
        i.altitude_m = 25_000.0;
        i.notice = Some("saved frame-7.png");
        let lines = overlay_lines(&i);
        assert_eq!(lines[2], "- fps | cpu - | gpu n/a");
        assert_eq!(lines[3], "alt 25 km");
        assert_eq!(lines.last().map(String::as_str), Some("saved frame-7.png"));
        let dirty = BuildInfo { commit: "deadbeefcafe+dirty".to_string(), branch: "unknown".to_string() };
        assert_eq!(overlay_lines(&info("main", &dirty))[1], "build deadbeefc+dirty on unknown");
    }

    // spec: VIEW-085, TEST-186
    #[test]
    fn a_long_status_is_wrapped_at_its_separators_and_no_part_is_lost() {
        let parts: Vec<String> = (0..30).map(|i| format!("part number {i}")).collect();
        let status = parts.join(" | ");
        let lines = wrap(&status, WRAP_COLUMNS);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| l.chars().count() <= WRAP_COLUMNS), "{lines:?}");
        assert_eq!(lines.join(" | "), status, "the parts are the same, in order");
        assert_eq!(wrap("", WRAP_COLUMNS), Vec::<String>::new());
        let one = "x".repeat(WRAP_COLUMNS + 10);
        assert_eq!(wrap(&one, WRAP_COLUMNS), vec![one], "a part longer than a line stays one line");
    }

    // spec: VIEW-085, TEST-186
    #[test]
    fn the_short_title_is_the_label_and_the_frame_rate_and_a_notice_follows_while_it_is_shown() {
        assert_eq!(short_title("e3p", 60.2, None), "planet [e3p] | 60 fps");
        assert_eq!(short_title("main", 144.0, Some("saved frame-7.png")), "planet [main] | 144 fps | saved frame-7.png");
    }

    // spec: VIEW-085, TEST-186
    #[test]
    fn where_no_overlay_is_shown_the_title_keeps_what_it_carried_after_the_label() {
        let t = long_title("e3p", "planet | 60 fps | cpu 4.00 ms | alt 10.0 m", "keys - | pointer free", Some("saved"));
        assert_eq!(t, "planet [e3p] | 60 fps | cpu 4.00 ms | alt 10.0 m | keys - | pointer free | saved");
        assert_eq!(long_title("main", "x", "y", None), "planet [main] | x | y");
    }
}
