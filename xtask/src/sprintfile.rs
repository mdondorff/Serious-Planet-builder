//! The sprint file of ADR 0130 (BUILD-074): `docs/milestones/<M>.md` in the form of the combined plan's 2.2, read and checked by `cargo xtask plan` v2.
//! A file is a sprint file when it has an `Opened:` line; an older milestone file (P3 and before) keeps BUILD-053's form.
//! Checked here: the header (dates, at most 7 days, objective, out of scope), at most five exit rows with every cell, the mode, the gate class,
//! the state and, for `promoted` and `parked`, the record file and its criteria table; at most three open decisions, each with a default and a
//! `By` date, and A1 (only a safe default fires on silence; any other waits for the owner); `overdue` past `Closes by`; and `--pr`, the R/P
//! firewall. The gate-ledger park counters are not built (combined plan 0, item 3b).

use std::path::Path;

/// The modes of an exit row (ADR 0130 point 2).
pub const MODES: [&str; 4] = ["R", "P", "X", "M"];
/// The gate classes of a Gate cell part (combined plan 2.4), short and long forms.
pub const GATE_CLASSES: [&str; 8] = ["num", "numerical", "fun", "func", "functional", "dom", "domain", "look"];
/// The longest sprint, days from `Opened` to `Closes by`.
pub const MAX_DAYS: i64 = 7;
/// At most this many exit rows.
pub const MAX_EXITS: usize = 5;
/// At most this many open decisions.
pub const MAX_OPEN_DECISIONS: usize = 3;
/// At most this many open side-track items (routing rule 17).
pub const MAX_OPEN_SIDE: usize = 3;
/// The side-track section's heading and its own byte cap (BUILD-076; the sprint file's 4 KB cap leaves the section out).
pub const SIDE_HEADING: &str = "## Side track";
pub const SIDE_MAX_BYTES: usize = 1536;
/// Whether a path is docs-only in CLAUDE.md's sense: `docs/`, `openspec/`, `.claude/`, `.agents/`, a root `*.md`, `spikes/**/results/**` or `spikes/README.md`.
pub fn is_docs_path(p: &str) -> bool {
    let p = p.replace('\\', "/");
    ["docs/", "openspec/", ".claude/", ".agents/"].iter().any(|d| p.starts_with(d))
        || (!p.contains('/') && p.ends_with(".md"))
        || p == "spikes/README.md"
        || (p.starts_with("spikes/") && p.split('/').nth(2) == Some("results"))
}

/// The companion route's branch prefixes (routing rule 20, BUILD-087): `ag2/*` for the Antigravity companion, `cc/*` for the Claude companion.
pub const COMPANION_BRANCH_PREFIXES: [&str; 2] = ["ag2/", "cc/"];

/// Whether a PR head ref is on the companion route ([`COMPANION_BRANCH_PREFIXES`]).
pub fn is_companion_branch(branch: &str) -> bool {
    COMPANION_BRANCH_PREFIXES.iter().any(|p| branch.starts_with(p))
}

/// Hot engine crates, protected lead files and sprint outputs that an off-sprint companion PR (`ag2/*`, `cc/*`) may not change (routing rule 20, BUILD-087).
pub const COMPANION_BLOCKED_PREFIXES: [&str; 7] =
    ["crates/core/", "crates/generators/", "crates/cache/", "crates/render/", "crates/frame/", "docs/milestones/", "tests/goldens/"];

/// Whether an R or P exit's PR may touch a path: a docs-only path or anything under `spikes/` (never `crates/`, `xtask/` or other code on main).
pub fn is_rp_path(p: &str) -> bool {
    is_docs_path(p) || p.replace('\\', "/").starts_with("spikes/")
}

/// One exit row of a sprint file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit {
    pub id: String,
    pub item: String,
    pub mode: String,
    pub done_when: String,
    pub gate: String,
    pub park: String,
    pub lane: String,
    pub state: String,
    pub result: String,
}

impl Exit {
    /// The first word of the state, lower case (`done`, `promoted`, ...).
    pub fn state_word(&self) -> String {
        self.state.split_whitespace().next().unwrap_or("").to_lowercase()
    }
    /// An exit is open unless done, promoted, parked or carried.
    pub fn is_open(&self) -> bool {
        !matches!(self.state_word().as_str(), "done" | "promoted" | "parked" | "carried")
    }
    /// The record named by a `promoted <record>` or `parked <record>` state (backticks stripped).
    pub fn record(&self) -> Option<String> {
        let mut w = self.state.split_whitespace();
        match w.next()?.to_lowercase().as_str() {
            "promoted" | "parked" => w.next().map(|r| r.trim_matches('`').to_string()).filter(|r| !r.is_empty()),
            _ => None,
        }
    }
}

/// One row of the Decisions table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub id: String,
    pub decision: String,
    pub recommendation: String,
    pub default: String,
    pub by: String,
    pub state: String,
}

impl Decision {
    /// Open while the owner has not answered and no default was taken: state `open` or `waiting-owner`.
    pub fn is_open(&self) -> bool {
        let s = self.state.trim().to_lowercase();
        s.is_empty() || s.starts_with("open") || s.starts_with("waiting-owner")
    }
    /// A1: only park, keep-off or keep today's may fire on silence.
    pub fn default_is_safe(&self) -> bool {
        let d = self.default.trim().to_lowercase().replace('\u{2019}', "'");
        // a whole word or words at the start: `park E2` and `keep today's read` are safe, `parkway` is not
        ["park", "keep-off", "keep off", "keep today", "keep-today"]
            .iter()
            .any(|p| d.strip_prefix(p).is_some_and(|rest| rest.chars().next().is_none_or(|c| !c.is_alphanumeric())))
    }
}

/// One row of the side-track table (routing rule 17).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SideItem {
    pub id: String,
    pub item: String,
    pub source: String,
    pub affects: String,
    pub state: String,
}

impl SideItem {
    /// The first word of the state, lower case.
    pub fn state_word(&self) -> String {
        self.state.split_whitespace().next().unwrap_or("").to_lowercase()
    }
    /// Open while the state is `open` (or empty).
    pub fn is_open(&self) -> bool {
        matches!(self.state_word().as_str(), "" | "open")
    }
}

/// The `## Side track` section of a sprint file: the version constants the exits use (`Stage versions:`), the goldens of the sprint's views
/// (`Sprint views:`; `none` for an empty list) and the items.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SideTrack {
    pub stage_versions: Option<Vec<String>>,
    pub views: Option<Vec<String>>,
    pub items: Vec<SideItem>,
}

/// A parsed sprint file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sprint {
    pub status: String,
    pub opened: String,
    pub closes_by: String,
    pub owner_look: String,
    pub rd_lane: String,
    pub objective: String,
    pub out_of_scope: Vec<String>,
    pub exits: Vec<Exit>,
    pub decisions: Vec<Decision>,
    pub side_track: Option<SideTrack>,
}

/// Whether a milestone file is in the sprint form: it has an `Opened:` line.
pub fn is_sprint_file(text: &str) -> bool {
    text.lines().any(|l| l.trim_start().starts_with("Opened:"))
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Days since 1970-01-01 of a `YYYY-MM-DD` date at the start of `s` (later text is ignored); `None` when there is none or it is not a calendar date.
pub fn day_number(s: &str) -> Option<i64> {
    let s = s.trim();
    let d = s.get(0..10)?;
    let b = d.as_bytes();
    if b[4] != b'-' || b[7] != b'-' || !d.chars().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
        return None;
    }
    let (y, m, dd): (i64, i64, i64) = (d[0..4].parse().ok()?, d[5..7].parse().ok()?, d[8..10].parse().ok()?);
    if !(1..=12).contains(&m) || dd < 1 {
        return None;
    }
    let n = days_from_civil(y, m, dd);
    (crate::accept::utc_date((n * 86_400) as u64) == d).then_some(n)
}

/// Today's day number (UTC).
pub fn today() -> i64 {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    (secs / 86_400) as i64
}

/// The header labels of 2.2's date line, in order.
const LABELS: [&str; 4] = ["Opened:", "Closes by:", "Owner look:", "R&D lane:"];

/// The value after `label` on the first line holding it, up to the next label of [`LABELS`] or the line's end.
fn field(text: &str, label: &str) -> Option<String> {
    let line = text.lines().take_while(|l| !l.starts_with("## ")).find(|l| l.contains(label))?;
    let rest = &line[line.find(label)? + label.len()..];
    let end = LABELS.iter().filter_map(|l| rest.find(l)).min().unwrap_or(rest.len());
    Some(rest[..end].trim().to_string())
}

/// The value of a `Name:` line (the first line starting with it).
fn line_value(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|l| l.trim_start().strip_prefix(name).map(|v| v.trim().to_string()))
}

/// The cells of a markdown table row, trimmed.
fn cells(line: &str) -> Option<Vec<String>> {
    let t = line.trim();
    let inner = t.strip_prefix('|')?;
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    Some(inner.split('|').map(|c| c.trim().to_string()).collect())
}

fn is_separator(c: &[String]) -> bool {
    !c.is_empty() && c.iter().all(|x| !x.is_empty() && x.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
}

/// The first table under the heading starting with `heading` (up to the next `## `): the lower-cased header and the rows.
fn section_table(text: &str, heading: &str) -> Option<(Vec<String>, Vec<Vec<String>>)> {
    let mut lines = text.lines().skip_while(|l| !l.starts_with(heading)).skip(1).take_while(|l| !l.starts_with("## ")).peekable();
    let head = loop {
        let l = lines.next()?;
        if let Some(c) = cells(l) {
            break c.iter().map(|x| x.to_lowercase()).collect::<Vec<_>>();
        }
    };
    if lines.peek().and_then(|l| cells(l)).is_some_and(|c| is_separator(&c)) {
        lines.next();
    }
    let rows = lines.map_while(cells).filter(|c| c.first().is_some_and(|x| !x.is_empty())).collect();
    Some((head, rows))
}

/// Reads a table's rows by column name; an error names the missing columns.
fn by_columns(head: &[String], rows: &[Vec<String>], want: &[&[&str]], what: &str) -> Result<Vec<Vec<String>>, String> {
    let mut idx = Vec::new();
    let mut missing = Vec::new();
    for names in want {
        match head.iter().position(|h| names.contains(&h.as_str())) {
            Some(i) => idx.push(i),
            None => missing.push(names[0]),
        }
    }
    if !missing.is_empty() {
        return Err(format!("{what}: the columns {} are missing", missing.join(", ")));
    }
    Ok(rows.iter().map(|r| idx.iter().map(|&i| r.get(i).cloned().unwrap_or_default()).collect()).collect())
}

/// Parses a sprint file; an error names the section or the column that is missing.
pub fn parse(text: &str) -> Result<Sprint, String> {
    let mut s = Sprint {
        status: line_value(text, "Status:").unwrap_or_default(),
        opened: field(text, "Opened:").unwrap_or_default(),
        closes_by: field(text, "Closes by:").unwrap_or_default(),
        owner_look: field(text, "Owner look:").unwrap_or_default(),
        rd_lane: field(text, "R&D lane:").unwrap_or_default(),
        objective: line_value(text, "Objective:").unwrap_or_default(),
        ..Sprint::default()
    };
    if let Some(first) = line_value(text, "Out of scope:") {
        if !first.is_empty() {
            s.out_of_scope.push(first);
        }
        let after = text.lines().skip_while(|l| !l.trim_start().starts_with("Out of scope:")).skip(1);
        s.out_of_scope.extend(after.map_while(|l| l.trim_start().strip_prefix("- ").map(|v| v.trim().to_string())));
    }
    let (head, rows) = section_table(text, "## Exit items").ok_or("no `## Exit items` table")?;
    let cols: [&[&str]; 9] =
        [&["#"], &["item", "exit item", "exit"], &["mode"], &["done when"], &["gate"], &["park"], &["lane"], &["state"], &["result"]];
    for c in by_columns(&head, &rows, &cols, "the exit table")? {
        let [id, item, mode, done_when, gate, park, lane, state, result]: [String; 9] =
            c.try_into().map_err(|_| "the exit table: a short row")?;
        s.exits.push(Exit { id, item, mode, done_when, gate, park, lane, state, result });
    }
    let (head, rows) = section_table(text, "## Decisions").ok_or("no `## Decisions` table")?;
    let cols: [&[&str]; 6] = [
        &["#"],
        &["decision"],
        &["lead's recommendation", "recommendation", "lead\u{2019}s recommendation"],
        &["default"],
        &["by"],
        &["state"],
    ];
    for c in by_columns(&head, &rows, &cols, "the decisions table")? {
        let [id, decision, recommendation, default, by, state]: [String; 6] =
            c.try_into().map_err(|_| "the decisions table: a short row")?;
        s.decisions.push(Decision { id, decision, recommendation, default, by, state });
    }
    s.side_track = parse_side_track(text)?;
    Ok(s)
}

/// The comma-separated names of a `Name:` line inside a section; `none` is the empty list. `None` when the line is missing.
fn name_list(section: &str, name: &str) -> Option<Vec<String>> {
    let v = line_value(section, name)?;
    let v = v.trim().trim_matches('`');
    Some(if v.eq_ignore_ascii_case("none") {
        Vec::new()
    } else {
        v.split(',').map(|x| x.trim().trim_matches('`').to_string()).filter(|x| !x.is_empty()).collect()
    })
}

/// The text of the `## Side track` section (up to the next `## `), if the file has one.
pub fn side_track_text(text: &str) -> Option<String> {
    let mut lines = text.lines().skip_while(|l| !l.starts_with(SIDE_HEADING));
    lines.next()?;
    let body: Vec<&str> = lines.take_while(|l| !l.starts_with("## ")).collect();
    Some(format!("{SIDE_HEADING}\n{}\n", body.join("\n")))
}

/// Reads the section: `Stage versions:`, `Sprint views:` and the table of items (columns #, item, source, affects the sprint's work, state).
fn parse_side_track(text: &str) -> Result<Option<SideTrack>, String> {
    let Some(section) = side_track_text(text) else { return Ok(None) };
    let mut st = SideTrack {
        stage_versions: name_list(&section, "Stage versions:"),
        views: name_list(&section, "Sprint views:"),
        items: Vec::new(),
    };
    if let Some((head, rows)) = section_table(&section, SIDE_HEADING) {
        let cols: [&[&str]; 5] = [&["#"], &["item"], &["source"], &["affects the sprint's work", "affects"], &["state"]];
        for c in by_columns(&head, &rows, &cols, "the side-track table")? {
            let [id, item, source, affects, state]: [String; 5] = c.try_into().map_err(|_| "the side-track table: a short row")?;
            st.items.push(SideItem { id, item, source, affects, state });
        }
    }
    Ok(Some(st))
}

/// The section of a sprint file's text, as far as it reads (`None` for no section or text that is not a sprint file's): the merge base's copy decides what a PR may take (BUILD-086).
pub fn side_track_of(text: &str) -> Option<SideTrack> {
    parse_side_track(text).ok().flatten()
}

/// The sprint with its side track as the merge base has it (`base` is the base's sprint file text; `None`: a local run, the working tree's section stays). A PR that adds its own `S<n>` row or edits the two lists is judged by the section it started from (BUILD-086).
pub fn with_base_side_track(s: Sprint, base: Option<&str>) -> Sprint {
    match base {
        Some(text) => Sprint { side_track: side_track_of(text), ..s },
        None => s,
    }
}

/// The checks of the `## Side track` section (BUILD-076, routing rule 17): the two lists, unique `S<n>` IDs, at most [`MAX_OPEN_SIDE`] open, a source on every item
/// and, on an open one, `affects the sprint's work: no, because ...`; a state of `open`, `done`, `dropped` or `vetoed`.
pub fn side_track_errors(s: &Sprint, name: &str) -> Vec<String> {
    let Some(st) = &s.side_track else { return Vec::new() };
    let file = format!("docs/milestones/{name}.md");
    let mut e = Vec::new();
    if st.stage_versions.is_none() {
        e.push(format!("{file}: the side track needs a `Stage versions:` line (the version constants the exits use; `none` for none)"));
    }
    if st.views.is_none() {
        e.push(format!("{file}: the side track needs a `Sprint views:` line (the golden names the exits' views use; `none` for none)"));
    }
    let mut seen = std::collections::BTreeSet::new();
    for x in &st.items {
        let at = format!("{file} side track {}", x.id);
        let n = x.id.strip_prefix('S').filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        if n.is_none() {
            e.push(format!("{at}: the ID is S<n>"));
        }
        if !seen.insert(x.id.clone()) {
            e.push(format!("{at}: the ID appears twice"));
        }
        if blank(&x.item) || blank(&x.source) {
            e.push(format!("{at}: the Item and Source cells are required (a Tracked or parking item after a relevance check)"));
        }
        if !["open", "done", "dropped", "vetoed"].contains(&x.state_word().as_str()) && !x.state.trim().is_empty() {
            e.push(format!("{at}: the state is open, done, dropped or vetoed, not `{}`", x.state));
        }
        let why = x.affects.trim().to_lowercase();
        if x.is_open() && !why.strip_prefix("no, because").is_some_and(|r| !r.trim().is_empty()) {
            e.push(format!("{at}: an open item says `no, because ...` in the cell that asks whether it affects the sprint's work"));
        }
    }
    let open = st.items.iter().filter(|x| x.is_open()).count();
    if open > MAX_OPEN_SIDE {
        e.push(format!("{file}: {open} open side-track items, at most {MAX_OPEN_SIDE} (routing rule 17)"));
    }
    e
}

/// The refusals of a side-track PR (routing rule 17, BUILD-086): it changes no output the sprint measures.
pub fn side_output_errors(s: &Sprint, id: &str, paths: &[String], diff: &str) -> Vec<String> {
    let mut e = Vec::new();
    let Some(st) = &s.side_track else { return e };
    for p in paths.iter().map(|p| p.replace(char::from(92), "/")) {
        if p == "docs/tools/stages/manifest.txt" {
            e.push(format!("side-track item {id} changes the stage manifest ({p}): the sprint's stage output moves, so it waits for the close or goes into an exit by the owner's `decision:` line"));
        }
        if let Some(g) = p.strip_prefix("tests/goldens/").filter(|r| r.ends_with(".png")) {
            let stem = g.rsplit('/').next().unwrap_or("").trim_end_matches(".png");
            if st.views.iter().flatten().any(|v| v == stem) {
                e.push(format!("side-track item {id} changes the golden {stem} ({p}), which a sprint view names"));
            }
        }
    }
    let used = st.stage_versions.clone().unwrap_or_default();
    for c in changed_consts(diff).into_iter().filter(|c| used.contains(c)) {
        e.push(format!("side-track item {id} changes the version constant {c}, which a stage the exits use carries"));
    }
    e
}

/// The refusals of an off-sprint companion PR (`ag2/*`, `cc/*`) (routing rule 20, BUILD-087): it stays in cold companion zones and moves nothing the sprint measures.
pub fn companion_path_errors(s: &Sprint, paths: &[String], diff: &str) -> Vec<String> {
    let mut e = Vec::new();
    for p in paths.iter().map(|p| p.replace('\\', "/")) {
        if COMPANION_BLOCKED_PREFIXES.iter().any(|pre| p.starts_with(pre))
            || p.ends_with(".wgsl")
            || p == "docs/status.md"
            || p == "docs/tools/stages/manifest.txt"
        {
            e.push(format!(
                "companion `ag2/*`/`cc/*` PR may not change `{p}` without naming an active X/M exit, promoted P exit or open side-track item (routing rule 20, BUILD-087)"
            ));
        }
    }
    if let Some(st) = &s.side_track {
        let used = st.stage_versions.clone().unwrap_or_default();
        for c in changed_consts(diff).into_iter().filter(|c| used.contains(c)) {
            e.push(format!(
                "companion `ag2/*`/`cc/*` PR changes the version constant {c}, which a stage the exits use carries (BUILD-087)"
            ));
        }
    }
    e
}

/// The names of the constants whose declaration a unified diff changes (a `+` or `-` line holding `const NAME:`).
pub fn changed_consts(diff: &str) -> Vec<String> {
    let mut out = Vec::new();
    for l in diff.lines() {
        if (l.starts_with('+') && !l.starts_with("+++")) || (l.starts_with('-') && !l.starts_with("---")) {
            // a declaration: the line starts (after its visibility) with `const`, not a comment or an expression that holds the word
            let body = l[1..].trim_start();
            let body = body.strip_prefix("pub").map_or(body, |r| {
                r.trim_start().strip_prefix(|c: char| c == '(').map_or(r, |q| q.split_once(')').map_or(q, |x| x.1)).trim_start()
            });
            if let Some(rest) = body.strip_prefix("const ") {
                let at = l.len() - rest.len() - 6;
                let name: String = l[at + 6..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                if !name.is_empty() && l[at + 6 + name.len()..].trim_start().starts_with(':') && !out.contains(&name) {
                    out.push(name);
                }
            }
        }
    }
    out
}

/// Whether a cell counts as empty (blank).
fn blank(c: &str) -> bool {
    c.trim().is_empty()
}

/// The criteria table of a record file: `(criterion, class, verdict)` per row.
pub fn record_criteria(text: &str) -> Result<Vec<(String, String, String)>, String> {
    let mut lines = text.lines().peekable();
    while let Some(l) = lines.next() {
        let Some(head) = cells(l) else { continue };
        let low: Vec<String> = head.iter().map(|h| h.to_lowercase()).collect();
        let col = |n: &str| low.iter().position(|h| h == n);
        let (Some(c), Some(k), Some(v)) = (col("criterion"), col("class"), col("verdict")) else { continue };
        if lines.peek().and_then(|l| cells(l)).is_some_and(|x| is_separator(&x)) {
            lines.next();
        }
        let rows: Vec<(String, String, String)> = lines
            .map_while(cells)
            .map(|r| {
                let g = |i: usize| r.get(i).cloned().unwrap_or_default();
                (g(c), g(k), g(v))
            })
            .collect();
        return if rows.is_empty() { Err("the criteria table has no rows".into()) } else { Ok(rows) };
    }
    Err("no criteria table (columns criterion, class, verdict)".into())
}

/// Where a record named in a state lives: a path with a `/` is relative to the repository, a bare name is in `docs/milestones/<M>/`.
pub fn record_path(root: &Path, milestone: &str, record: &str) -> std::path::PathBuf {
    if record.contains('/') {
        root.join(record)
    } else {
        root.join("docs").join("milestones").join(milestone).join(record)
    }
}

/// The checks of BUILD-074 on a parsed sprint file. `read` gives a record's text (`None` when it does not exist).
pub fn errors(s: &Sprint, name: &str, read: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    let mut e = Vec::new();
    let file = format!("docs/milestones/{name}.md");
    let status = s.status.to_lowercase();
    if !["active", "closed", "draft"].iter().any(|w| status.starts_with(w)) {
        e.push(format!("{file}: the Status line must start `active`, `draft` or `closed`, not `{}`", s.status));
    }
    match (day_number(&s.opened), day_number(&s.closes_by)) {
        (Some(o), Some(c)) if c < o => e.push(format!("{file}: Closes by {} is before Opened {}", s.closes_by, s.opened)),
        (Some(o), Some(c)) if c - o > MAX_DAYS => {
            e.push(format!("{file}: Closes by {} is {} days after Opened {}: at most {MAX_DAYS}", s.closes_by, c - o, s.opened))
        }
        (o, c) => {
            if o.is_none() {
                e.push(format!("{file}: `Opened:` needs a YYYY-MM-DD date, not `{}`", s.opened));
            }
            if c.is_none() {
                e.push(format!("{file}: `Closes by:` needs a YYYY-MM-DD date, not `{}`", s.closes_by));
            }
        }
    }
    let look = s.owner_look.trim();
    if look.to_lowercase() != "none" && day_number(look).is_none() {
        e.push(format!("{file}: `Owner look:` needs a date or `none`, not `{look}`"));
    }
    if blank(&s.rd_lane) {
        e.push(format!("{file}: `R&D lane:` is empty"));
    }
    if blank(&s.objective) {
        e.push(format!("{file}: `Objective:` is empty"));
    }
    if s.out_of_scope.is_empty() {
        e.push(format!("{file}: `Out of scope:` names nothing"));
    }
    if s.exits.is_empty() || s.exits.len() > MAX_EXITS {
        e.push(format!("{file}: {} exit rows: 1 to {MAX_EXITS}", s.exits.len()));
    }
    let mut seen = std::collections::BTreeSet::new();
    for x in &s.exits {
        let at = format!("{file} exit {}", x.id);
        if !seen.insert(x.id.clone()) {
            e.push(format!("{at}: the exit ID appears twice"));
        }
        for (cell, v) in
            [("Item", &x.item), ("Done when", &x.done_when), ("Gate", &x.gate), ("Park", &x.park), ("Lane", &x.lane), ("State", &x.state)]
        {
            if blank(v) {
                e.push(format!("{at}: the {cell} cell is empty"));
            }
        }
        if !MODES.contains(&x.mode.trim()) {
            e.push(format!("{at}: mode `{}` is none of R, P, X, M", x.mode));
        }
        for part in x.gate.split(';').map(str::trim).filter(|p| !p.is_empty()) {
            let class = part.split(':').next().unwrap_or("").trim().to_lowercase();
            if !part.contains(':') || !GATE_CLASSES.contains(&class.as_str()) {
                e.push(format!("{at}: gate `{part}` is not `<class>: ...` with a class of num, func, dom, look"));
            }
        }
        let word = x.state_word();
        match word.as_str() {
            "open" | "running" | "look-pending" | "waiting-owner" => {}
            "done" => {
                if day_number(x.state.split_whitespace().nth(1).unwrap_or("")).is_none() {
                    e.push(format!("{at}: state `{}` needs `done <YYYY-MM-DD>`", x.state));
                }
            }
            "carried" => {
                if x.state.split_whitespace().nth(1).is_none() {
                    e.push(format!("{at}: state `{}` needs `carried <M>`", x.state));
                }
            }
            "promoted" | "parked" => e.extend(record_errors(x, &at, read)),
            _ => e.push(format!(
                "{at}: state `{}` is none of open, running, look-pending, waiting-owner, done <date>, promoted <record>, parked <record>, carried <M>",
                x.state
            )),
        }
        if word == "promoted" && x.mode.trim() != "P" {
            e.push(format!("{at}: only a P row is promoted (mode {})", x.mode));
        }
    }
    let open: Vec<&Decision> = s.decisions.iter().filter(|d| d.is_open()).collect();
    if open.len() > MAX_OPEN_DECISIONS {
        e.push(format!(
            "{file}: capped: {} open decisions ({}), at most {MAX_OPEN_DECISIONS}",
            open.len(),
            open.iter().map(|d| d.id.as_str()).collect::<Vec<_>>().join(", ")
        ));
    }
    for d in &s.decisions {
        let at = format!("{file} decision {}", d.id);
        if blank(&d.default) {
            e.push(format!("{at}: the Default cell is empty"));
        }
        if day_number(&d.by).is_none() {
            e.push(format!("{at}: `By` needs a YYYY-MM-DD date, not `{}`", d.by));
        }
        if d.state.to_lowercase().starts_with("default taken") && !d.default_is_safe() {
            e.push(format!(
                "{at}: default `{}` was taken on silence, but only park, keep-off or keep today's fire on silence (A1); the row waits for the owner (`waiting-owner`)",
                d.default
            ));
        }
    }
    e.extend(side_track_errors(s, name));
    e
}

/// The checks of a promoted or parked row's record: it exists, its criteria table has rows, a promotion has no `fail` or empty verdict, and no numerical criterion takes an exception.
fn record_errors(x: &Exit, at: &str, read: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    let Some(rec) = x.record() else { return vec![format!("{at}: state `{}` names no record", x.state)] };
    let Some(text) = read(&rec) else { return vec![format!("{at}: the record `{rec}` does not exist")] };
    let rows = match record_criteria(&text) {
        Ok(r) => r,
        Err(err) => return vec![format!("{at}: record `{rec}`: {err}")],
    };
    let promoted = x.state_word() == "promoted";
    let mut e = Vec::new();
    for (crit, class, verdict) in rows {
        let v = verdict.trim().to_lowercase();
        if promoted && (v.is_empty() || v.starts_with("fail")) {
            e.push(format!(
                "{at}: record `{rec}`: criterion `{crit}` has verdict `{verdict}`: a promotion needs pass or an owner exception"
            ));
        }
        if class.trim().to_lowercase().starts_with("num") && v.starts_with("exception") {
            e.push(format!("{at}: record `{rec}`: criterion `{crit}` is numerical and takes no exception (CON-14, CON-28 to CON-31)"));
        }
    }
    e
}

/// What `plan` prints about the sprint's dates and decisions on `today`: `overdue`, a safe default that is due, a decision waiting for the owner (A1).
pub fn notices(s: &Sprint, today: i64) -> Vec<String> {
    let mut n = Vec::new();
    if is_overdue(s, today) {
        n.push(format!("overdue: past Closes by {}; only PRs that close, carry or park an exit may merge", s.closes_by));
    }
    for d in s.decisions.iter().filter(|d| d.is_open()) {
        let Some(by) = day_number(&d.by) else { continue };
        if today > by {
            if d.default_is_safe() {
                n.push(format!(
                    "decision {}: By {} passed: the default `{}` fires (record `default taken (owner silent, <date>)`)",
                    d.id, d.by, d.default
                ));
            } else {
                n.push(format!(
                    "decision {}: waiting-owner: By {} passed, and `{}` is not a safe default (A1), so it does not fire",
                    d.id, d.by, d.default
                ));
            }
        }
    }
    n
}

/// Whether an active sprint is past its `Closes by` date.
pub fn is_overdue(s: &Sprint, today: i64) -> bool {
    s.status.to_lowercase().starts_with("active") && day_number(&s.closes_by).is_some_and(|c| today > c)
}

/// The printed sprint: the header, per exit its mode, state, lane, gate and done-when, and the open decisions.
pub fn render(name: &str, s: &Sprint, today: i64) -> String {
    let open = s.exits.iter().filter(|x| x.is_open()).count();
    let mut out = format!(
        "sprint {name}: opened {}, closes by {}{}; owner look {}; R&D lane {}; {} exits, {open} open\n  objective: {}\n",
        s.opened,
        s.closes_by,
        if is_overdue(s, today) { " (overdue)" } else { "" },
        s.owner_look,
        s.rd_lane,
        s.exits.len(),
        s.objective
    );
    for x in &s.exits {
        out.push_str(&format!(
            "{} [{}] {} [{}] lane {}\n  gate: {}\n  done when: {}\n",
            x.id, x.mode, x.item, x.state, x.lane, x.gate, x.done_when
        ));
    }
    let open_d: Vec<&Decision> = s.decisions.iter().filter(|d| d.is_open()).collect();
    out.push_str(&format!("decisions: {} open of {MAX_OPEN_DECISIONS}\n", open_d.len()));
    for d in open_d {
        out.push_str(&format!("  {} {} (default {}, by {})\n", d.id, d.decision, d.default, d.by));
    }
    for n in notices(s, today) {
        out.push_str(&format!("{n}\n"));
    }
    out
}

/// `plan --pr`: the R/P firewall and, past `Closes by`, the closing-PRs-only rule, for a PR's title, branch and changed paths.
/// - A PR whose title names an R or P exit (not promoted) may touch only docs-only paths ([`is_docs_path`]) and `spikes/`.
/// - A `change/*` PR names an X or M exit, or a promoted P exit (its promotion record), or an open item `S<n>` of the sprint file's `## Side track` section
///   (routing rule 17, BUILD-086): then it may not change `docs/tools/stages/manifest.txt` (BUILD-048), a golden named in `Sprint views:`, or the declaration of a
///   constant named in `Stage versions:` (`diff`: the unified diff of the PR's Rust files, `-U0`).
/// - A companion PR (`ag2/*`, `cc/*`; routing rule 20, BUILD-087) that names no X/M exit, promoted P exit or open side-track item is admitted in cold zones and refused on
///   hot crates, `*.wgsl`, protected lead files, `docs/tools/stages/manifest.txt`, `tests/goldens/` and `Stage versions:` constants.
/// - Past `Closes by`, a PR that is not docs-only must also change the sprint file: changing it is the mechanical stand-in for closing,
///   carrying or parking an exit (ADR 0130 point 6). A docs-only PR never fails.
pub fn pr_errors(name: &str, s: &Sprint, title: &str, branch: Option<&str>, paths: &[String], diff: &str, today: i64) -> Vec<String> {
    let mut e = Vec::new();
    let named: Vec<&Exit> = s.exits.iter().filter(|x| crate::plancmd::names(title, &x.id)).collect();
    let promoted = |x: &Exit| x.state_word() == "promoted";
    let slash = |p: &String| p.replace('\\', "/");
    for x in named.iter().filter(|x| matches!(x.mode.trim(), "R" | "P") && !promoted(x)) {
        let off: Vec<String> = paths.iter().map(slash).filter(|p| !is_rp_path(p)).collect();
        if !off.is_empty() {
            e.push(format!("exit {} is mode {}: its PR may touch only docs-only paths and spikes/, not {}", x.id, x.mode, off.join(", ")));
        }
    }
    let names_production_exit = named.iter().any(|x| matches!(x.mode.trim(), "X" | "M") || (x.mode.trim() == "P" && promoted(x)));
    if branch.is_some_and(|b| b.starts_with("change/")) && !names_production_exit {
        let side: Vec<&SideItem> =
            s.side_track.iter().flat_map(|st| st.items.iter()).filter(|i| crate::plancmd::names(title, &i.id)).collect();
        if side.is_empty() {
            e.push(format!(
                "a change/* PR names an X or M exit, a promoted P exit or a side-track item of {name}; the title `{title}` names none"
            ));
        }
        for i in side {
            if i.is_open() {
                e.extend(side_output_errors(s, &i.id, paths, diff));
            } else {
                e.push(format!("side-track item {} is `{}`: only an open item takes a PR", i.id, i.state));
            }
        }
    } else if branch.is_some_and(is_companion_branch) && !names_production_exit {
        let side: Vec<&SideItem> =
            s.side_track.iter().flat_map(|st| st.items.iter()).filter(|i| crate::plancmd::names(title, &i.id)).collect();
        if !side.is_empty() {
            for i in side {
                if i.is_open() {
                    e.extend(side_output_errors(s, &i.id, paths, diff));
                } else {
                    e.push(format!("side-track item {} is `{}`: only an open item takes a PR", i.id, i.state));
                }
            }
        } else {
            e.extend(companion_path_errors(s, paths, diff));
        }
    }
    if is_overdue(s, today) {
        let sprint_file = format!("docs/milestones/{name}.md");
        let docs_only = paths.iter().all(|p| is_docs_path(p));
        if !docs_only && !paths.iter().map(slash).any(|p| p == sprint_file) {
            e.push(format!(
                "{name} is overdue (Closes by {}): only a PR that closes, carries or parks an exit (it changes {sprint_file}) may merge",
                s.closes_by
            ));
        }
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = include_str!("fixtures/sprint-good.md");
    const RECORD_PASS: &str = include_str!("fixtures/record-pass.md");
    const RECORD_FAIL: &str = include_str!("fixtures/record-fail.md");

    fn day(s: &str) -> i64 {
        day_number(s).unwrap()
    }

    fn reader<'a>(files: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |r: &str| files.iter().find(|(n, _)| *n == r).map(|(_, t)| t.to_string())
    }

    fn errs(text: &str, files: &[(&str, &str)]) -> Vec<String> {
        errors(&parse(text).unwrap(), "S-Test", &reader(files))
    }

    const PASS: [(&str, &str); 1] = [("E2-record.md", RECORD_PASS)];

    // spec: BUILD-074, TEST-161
    #[test]
    fn the_good_fixture_parses_into_its_header_exits_and_decisions_and_passes() {
        let s = parse(GOOD).unwrap();
        assert_eq!(
            (s.opened.as_str(), s.closes_by.as_str(), s.owner_look.as_str(), s.rd_lane.as_str()),
            ("2026-12-01", "2026-12-05", "2026-12-04", "spikes")
        );
        assert!(s.objective.starts_with("Region boxes"), "{}", s.objective);
        assert_eq!(s.out_of_scope.len(), 2, "{:?}", s.out_of_scope);
        assert_eq!(
            s.exits.iter().map(|x| (x.id.as_str(), x.mode.as_str())).collect::<Vec<_>>(),
            [("E1", "X"), ("E2", "P"), ("E3", "R"), ("E4", "M")]
        );
        assert_eq!(s.decisions.len(), 2);
        assert!(errs(GOOD, &PASS).is_empty(), "{:?}", errs(GOOD, &PASS));
        assert!(is_sprint_file(GOOD) && !is_sprint_file("# P3\nStatus: active\n| # | Exit item | Done when | Lane | State |\n"));
    }

    // spec: BUILD-074, TEST-161
    #[test]
    fn dates_are_calendar_dates_and_a_sprint_lasts_at_most_seven_days() {
        assert_eq!(day("1970-01-02"), 1);
        assert_eq!(day("2026-12-08") - day("2026-12-01"), 7);
        assert!(day_number("2026-02-30").is_none() && day_number("2026-13-01").is_none() && day_number("26-12-01").is_none());
        assert_eq!(day_number("2026-12-01 (owner)"), day_number("2026-12-01"));
        let long = GOOD.replace("Closes by: 2026-12-05", "Closes by: 2026-12-09");
        assert!(errs(&long, &PASS).iter().any(|m| m.contains("8 days") && m.contains("at most 7")));
        assert!(errs(&GOOD.replace("Closes by: 2026-12-05", "Closes by: 2026-12-08"), &PASS).is_empty());
        let back = GOOD.replace("Closes by: 2026-12-05", "Closes by: 2026-11-30");
        assert!(errs(&back, &PASS).iter().any(|m| m.contains("before Opened")));
        let bad = GOOD.replace("Opened: 2026-12-01", "Opened: soon");
        assert!(errs(&bad, &PASS).iter().any(|m| m.contains("`Opened:` needs")));
    }

    // spec: BUILD-074, TEST-161
    #[test]
    fn the_header_needs_an_objective_out_of_scope_lines_a_look_date_and_a_lane() {
        let no_obj = GOOD.replace("Objective: Region boxes are marked, baked and reopened in the editor.", "Objective:");
        assert!(errs(&no_obj, &PASS).iter().any(|m| m.contains("`Objective:` is empty")));
        let no_scope = GOOD.replace("Out of scope: editing source maps\n- cross-face regions\n", "Out of scope:\n");
        assert!(errs(&no_scope, &PASS).iter().any(|m| m.contains("names nothing")), "{:?}", errs(&no_scope, &PASS));
        let look = GOOD.replace("Owner look: 2026-12-04", "Owner look: later");
        assert!(errs(&look, &PASS).iter().any(|m| m.contains("`Owner look:`")));
        assert!(errs(&GOOD.replace("Owner look: 2026-12-04", "Owner look: none"), &PASS).is_empty());
        let no_lane = GOOD.replace("R&D lane: spikes", "R&D lane:");
        assert!(errs(&no_lane, &PASS).iter().any(|m| m.contains("`R&D lane:` is empty")));
        let status = GOOD.replace("Status: active (owner, 2026-12-01)", "Status: planned");
        assert!(errs(&status, &PASS).iter().any(|m| m.contains("Status line")));
        let draft =
            GOOD.replace("Status: active (owner, 2026-12-01)", "Status: draft (lead, 2026-11-30): waits for the owner's decision: open");
        assert!(errs(&draft, &PASS).is_empty(), "a draft gets the same checks and passes: {:?}", errs(&draft, &PASS));
    }

    // spec: BUILD-074, TEST-161
    #[test]
    fn at_most_five_exits_each_with_every_cell_a_mode_and_a_gate_class() {
        let row = "| E9 | extra | X | x | fun: BUILD-001 (2026-12-01) | days 3 -> park, keep today's | crusader | open | - |\n";
        let six = GOOD.replacen("| E4 |", &format!("{}{}| E4 |", row, row.replace("E9", "E8")), 1);
        assert!(errs(&six, &PASS).iter().any(|m| m.contains("6 exit rows")), "{:?}", errs(&six, &PASS));
        let mode = GOOD.replace("| E1 | Region file | X |", "| E1 | Region file | Production |");
        assert!(errs(&mode, &PASS).iter().any(|m| m.contains("exit E1") && m.contains("none of R, P, X, M")));
        let gate = GOOD.replace("fun: BUILD-074 (2026-12-01)", "tier A/B");
        assert!(errs(&gate, &PASS).iter().any(|m| m.contains("exit E1") && m.contains("gate `tier A/B`")));
        let park = GOOD.replace("| days 3 -> park, keep today's | explorer |", "|  | explorer |");
        assert!(errs(&park, &PASS).iter().any(|m| m.contains("exit E1") && m.contains("Park cell is empty")), "{:?}", errs(&park, &PASS));
        let state = GOOD.replace("| explorer | running |", "| explorer | busy |");
        assert!(errs(&state, &PASS).iter().any(|m| m.contains("state `busy`")));
        let done = GOOD.replace("| explorer | running |", "| explorer | done |");
        assert!(errs(&done, &PASS).iter().any(|m| m.contains("done <YYYY-MM-DD>")));
        assert!(errs(&GOOD.replace("| explorer | running |", "| explorer | done 2026-12-03 |"), &PASS).is_empty());
        let dup = GOOD.replace("| E4 |", "| E1 |");
        assert!(errs(&dup, &PASS).iter().any(|m| m.contains("appears twice")));
        assert!(parse(&GOOD.replace("| Park |", "| Limit |")).unwrap_err().contains("park"));
    }

    // spec: BUILD-074, TEST-161
    #[test]
    fn a_promoted_or_parked_row_needs_its_record_and_a_promotion_has_no_fail_or_empty_verdict() {
        assert!(errs(GOOD, &[]).iter().any(|m| m.contains("exit E2") && m.contains("`E2-record.md` does not exist")));
        let e = errs(GOOD, &[("E2-record.md", RECORD_FAIL)]);
        assert!(e.iter().any(|m| m.contains("criterion `relief10`") && m.contains("verdict `fail`")), "{e:?}");
        assert!(e.iter().any(|m| m.contains("criterion `look R1h`") && m.contains("verdict ``")), "{e:?}");
        assert!(e.iter().any(|m| m.contains("criterion `bit-identical off`") && m.contains("takes no exception")), "{e:?}");
        assert!(errs(GOOD, &[("E2-record.md", "# E2 record\nno table\n")]).iter().any(|m| m.contains("no criteria table")));
        let parked = GOOD.replace("promoted E2-record.md", "parked E2-record.md");
        let p = errs(&parked, &[("E2-record.md", RECORD_FAIL)]);
        assert!(!p.iter().any(|m| m.contains("verdict `fail`")), "a park records failed criteria: {p:?}");
        assert!(p.iter().any(|m| m.contains("takes no exception")), "a numerical exception fails a park too: {p:?}");
        let no_name = GOOD.replace("promoted E2-record.md", "promoted");
        assert!(errs(&no_name, &[]).iter().any(|m| m.contains("names no record")));
        let x_promoted = GOOD.replace("| explorer | running |", "| explorer | promoted E2-record.md |");
        assert!(errs(&x_promoted, &PASS).iter().any(|m| m.contains("exit E1") && m.contains("only a P row is promoted")));
        assert_eq!(record_path(Path::new("/r"), "S-Test", "E2-record.md"), Path::new("/r/docs/milestones/S-Test/E2-record.md"));
        assert_eq!(record_path(Path::new("/r"), "S-Test", "spikes/x/results/results.md"), Path::new("/r/spikes/x/results/results.md"));
    }

    // spec: BUILD-074, TEST-161
    #[test]
    fn at_most_three_open_decisions_each_with_a_default_and_a_by_date() {
        let more = "| D3 | c | x | park | 2026-12-03 | open |\n| D4 | d | x | keep-off | 2026-12-03 | waiting-owner |\n";
        let four = GOOD.replacen("\n## Changes", &format!("{more}\n## Changes"), 1);
        assert!(errs(&four, &PASS).iter().any(|m| m.contains("capped: 4 open decisions") && m.contains("D4")), "{:?}", errs(&four, &PASS));
        let answered = four.replace(
            "| D1 | Cube margin | 4 cells | keep today's | 2026-12-02 | open |",
            "| D1 | Cube margin | 4 cells | keep today's | 2026-12-02 | decided 2026-12-02: 4 cells |",
        );
        assert!(errs(&answered, &PASS).is_empty(), "an answered decision is not open: {:?}", errs(&answered, &PASS));
        let no_default = GOOD.replace("| 4 cells | keep today's | 2026-12-02 |", "| 4 cells |  | 2026-12-02 |");
        assert!(errs(&no_default, &PASS).iter().any(|m| m.contains("decision D1") && m.contains("Default cell is empty")));
        let no_by = GOOD.replace("| keep today's | 2026-12-02 |", "| keep today's | Tuesday |");
        assert!(errs(&no_by, &PASS).iter().any(|m| m.contains("decision D1") && m.contains("`By` needs")));
        assert!(parse(&GOOD.replace("## Decisions (at most 3 open)", "## Choices")).unwrap_err().contains("Decisions"));
    }

    // spec: BUILD-074, TEST-161
    #[test]
    fn only_a_safe_default_fires_on_silence_and_any_other_waits_for_the_owner() {
        let s = parse(GOOD).unwrap();
        assert!(s.decisions[0].default_is_safe(), "keep today's");
        assert!(!s.decisions[1].default_is_safe(), "promote is a promotion decision");
        for safe in ["park", "park E2", "keep-off", "Keep off", "keep today's read", "keep today\u{2019}s"] {
            assert!(Decision { default: safe.into(), ..s.decisions[0].clone() }.default_is_safe(), "{safe}");
        }
        assert!(notices(&s, day("2026-12-02")).is_empty(), "nothing is due on the By date");
        let n = notices(&s, day("2026-12-03"));
        assert!(n.iter().any(|m| m.contains("decision D1") && m.contains("fires")), "{n:?}");
        assert!(n.iter().any(|m| m.contains("decision D2") && m.contains("waiting-owner") && m.contains("A1")), "{n:?}");
        let taken =
            GOOD.replace("| promote E2 | 2026-12-02 | open |", "| promote E2 | 2026-12-02 | default taken (owner silent, 2026-12-03) |");
        assert!(errs(&taken, &PASS).iter().any(|m| m.contains("decision D2") && m.contains("A1")));
        let safe_taken = GOOD
            .replace("| keep today's | 2026-12-02 | open |", "| keep today's | 2026-12-02 | default taken (owner silent, 2026-12-03) |");
        assert!(errs(&safe_taken, &PASS).is_empty());
    }

    // spec: BUILD-074, TEST-161
    #[test]
    fn past_closes_by_an_active_sprint_is_overdue() {
        let s = parse(GOOD).unwrap();
        assert!(!is_overdue(&s, day("2026-12-05")) && is_overdue(&s, day("2026-12-06")));
        assert!(render("S-Test", &s, day("2026-12-06")).contains("closes by 2026-12-05 (overdue)"));
        assert!(notices(&s, day("2026-12-06")).iter().any(|m| m.starts_with("overdue")));
        let closed = parse(&GOOD.replace("Status: active (owner, 2026-12-01)", "Status: closed (owner, 2026-12-05)")).unwrap();
        assert!(!is_overdue(&closed, day("2026-12-09")), "a closed sprint is never overdue");
        let out = render("S-Test", &s, day("2026-12-02"));
        assert!(out.contains("E2 [P] Erosion C2 read [promoted E2-record.md]") && out.contains("decisions: 2 open of 3"), "{out}");
    }

    // spec: BUILD-074, TEST-161
    #[test]
    fn each_missing_header_date_cell_record_and_gate_is_named() {
        let no_close = GOOD.replace("Closes by: 2026-12-05", "Closes by: TBD");
        assert!(errs(&no_close, &PASS).iter().any(|m| m.contains("`Closes by:` needs")));
        let no_lane = GOOD.replace("| explorer | running |", "|  | running |");
        assert!(errs(&no_lane, &PASS).iter().any(|m| m.contains("exit E1") && m.contains("Lane cell is empty")));
        let no_item = GOOD.replace("| E1 | Region file | X |", "| E1 |  | X |");
        assert!(errs(&no_item, &PASS).iter().any(|m| m.contains("exit E1") && m.contains("Item cell is empty")));
        let rows: String = GOOD.lines().filter(|l| !l.starts_with("| E")).map(|l| format!("{l}\n")).collect();
        assert!(errs(&rows, &[]).iter().any(|m| m.contains("0 exit rows")), "{:?}", errs(&rows, &[]));
        let parked = GOOD.replace("promoted E2-record.md", "parked E2-record.md");
        assert!(errs(&parked, &[]).iter().any(|m| m.contains("exit E2") && m.contains("does not exist")));
        let dash = GOOD.replace("fun: BUILD-053 (2026-12-01)", "-");
        assert!(errs(&dash, &PASS).iter().any(|m| m.contains("exit E4") && m.contains("gate `-`")), "a gate is never `-`");
        let func = GOOD.replace("fun: BUILD-053 (2026-12-01)", "func: BUILD-053 (2026-12-01)");
        assert!(errs(&func, &PASS).is_empty(), "spikes' skills write func:");
        let d = parse(GOOD).unwrap().decisions[0].clone();
        for unsafe_default in ["parkway", "keeper", "promote E2", "raise the bar"] {
            assert!(!Decision { default: unsafe_default.into(), ..d.clone() }.default_is_safe(), "{unsafe_default}");
        }
    }

    // spec: BUILD-074, TEST-161
    #[test]
    fn docs_only_paths_are_claude_mds_list_and_an_r_or_p_pr_may_add_spikes() {
        for p in [
            "docs/x.md",
            "openspec/specs/a/spec.md",
            ".claude/skills/x.md",
            "README.md",
            "spikes/README.md",
            "spikes/hump/results/results.md",
            "docs\\y.md",
        ] {
            assert!(is_docs_path(p), "{p}");
        }
        for p in ["crates/cache/src/x.rs", "xtask/src/x.rs", "spikes/hump/src/main.rs", "Cargo.toml", "docs"] {
            assert!(!is_docs_path(p), "{p}");
        }
        assert!(is_rp_path("spikes/hump/src/main.rs") && is_rp_path(".claude/agents/x.md") && !is_rp_path("xtask/src/x.rs"));
    }

    // spec: BUILD-074, TEST-161
    #[test]
    fn an_r_or_p_rows_pr_touches_only_docs_and_spikes_and_a_change_pr_names_an_x_or_m_exit() {
        let s = parse(GOOD).unwrap();
        let t = day("2026-12-02");
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let e = pr_errors(
            "S-Test",
            &s,
            "E3: hump survey",
            Some("spike/e3"),
            &p(&["crates/cache/src/x.rs", "spikes/hump/results/results.md"]),
            "",
            t,
        );
        assert!(
            e.iter().any(|m| m.contains("exit E3 is mode R") && m.contains("crates/cache/src/x.rs") && !m.contains("spikes/hump")),
            "{e:?}"
        );
        assert!(pr_errors("S-Test", &s, "E3: results", None, &p(&["spikes/hump/results/results.md", "docs/spikes.md"]), "", t).is_empty());
        let on = pr_errors("S-Test", &s, "E2: switch on (record)", Some("change/e2-on"), &p(&["crates/cache/src/x.rs"]), "", t);
        assert!(on.is_empty(), "a promoted P row may land: {on:?}");
        assert!(pr_errors("S-Test", &s, "E1: region file", Some("change/region-file"), &p(&["xtask/src/x.rs"]), "", t).is_empty());
        let none = pr_errors("S-Test", &s, "tidy imports", Some("change/tidy"), &p(&["xtask/src/x.rs"]), "", t);
        assert!(none.iter().any(|m| m.contains("names none")), "{none:?}");
        let r_change = pr_errors("S-Test", &s, "E3: hump", Some("change/hump"), &p(&["docs/x.md"]), "", t);
        assert!(r_change.iter().any(|m| m.contains("names none")), "an R row does not open a change: {r_change:?}");
        assert!(pr_errors("S-Test", &s, "docs: typo", None, &p(&["docs/x.md"]), "", t).is_empty());
        let late = day("2026-12-06");
        assert!(pr_errors("S-Test", &s, "docs: typo", None, &p(&["docs/x.md"]), "", late).is_empty(), "a docs-only PR never fails");
        let code = pr_errors("S-Test", &s, "E1: more", Some("change/region-file"), &p(&["xtask/src/x.rs"]), "", late);
        assert!(code.iter().any(|m| m.contains("overdue")), "{code:?}");
        let closing = pr_errors(
            "S-Test",
            &s,
            "E1: close",
            Some("change/region-file"),
            &p(&["xtask/src/x.rs", "docs/milestones/S-Test.md"]),
            "",
            late,
        );
        assert!(closing.is_empty(), "{closing:?}");
    }

    const SIDE: &str = "\n## Side track\nStage versions: EROSION_VERSION, `H1_HYDRO_VERSION`\nSprint views: water_lake_stripes\n| # | Item | Source | Affects the sprint's work | State |\n|---|---|---|---|---|\n| S1 | Near-limit tests | Tracked 2026-11-29 | no, because it edits only the nextest config | open |\n| S2 | Old fix | Tracked 2026-11-20 | no, because it changed docs only | done (PR 1) |\n";

    fn with_side() -> Sprint {
        parse(&format!("{GOOD}{SIDE}")).unwrap()
    }

    // spec: BUILD-086, BUILD-076, TEST-176
    #[test]
    fn the_side_track_section_is_read_and_a_sprint_without_one_has_none() {
        assert!(parse(GOOD).unwrap().side_track.is_none());
        let st = with_side().side_track.unwrap();
        assert_eq!(st.stage_versions, Some(vec!["EROSION_VERSION".to_string(), "H1_HYDRO_VERSION".to_string()]));
        assert_eq!(st.views, Some(vec!["water_lake_stripes".to_string()]));
        assert_eq!(st.items.iter().map(|i| (i.id.as_str(), i.is_open())).collect::<Vec<_>>(), [("S1", true), ("S2", false)]);
        assert!(errs(&format!("{GOOD}{SIDE}"), &PASS).is_empty(), "{:?}", errs(&format!("{GOOD}{SIDE}"), &PASS));
        let none = SIDE.replace("EROSION_VERSION, `H1_HYDRO_VERSION`", "none");
        assert_eq!(
            parse(&format!("{GOOD}{none}")).unwrap().side_track.unwrap().stage_versions,
            Some(Vec::new()),
            "`none` is the empty list"
        );
    }

    // spec: BUILD-086, BUILD-076, TEST-176
    #[test]
    fn the_side_track_section_keeps_its_shape_at_most_three_open_and_a_reason_on_each() {
        let bad = |from: &str, to: &str| errs(&format!("{GOOD}{}", SIDE.replace(from, to)), &PASS);
        assert!(bad("Stage versions: EROSION_VERSION, `H1_HYDRO_VERSION`\n", "").iter().any(|m| m.contains("`Stage versions:` line")));
        assert!(bad("Sprint views: water_lake_stripes\n", "").iter().any(|m| m.contains("`Sprint views:` line")));
        assert!(bad("no, because it edits only the nextest config", "yes").iter().any(|m| m.contains("S1") && m.contains("no, because")));
        assert!(bad("no, because it edits only the nextest config", "no, because")
            .iter()
            .any(|m| m.contains("S1") && m.contains("no, because")));
        assert!(bad("| S2 |", "| S1 |").iter().any(|m| m.contains("appears twice")));
        assert!(bad("| S2 |", "| X2 |").iter().any(|m| m.contains("the ID is S<n>")));
        assert!(bad("| Tracked 2026-11-29 |", "|  |").iter().any(|m| m.contains("Item and Source")));
        assert!(bad("done (PR 1)", "finished").iter().any(|m| m.contains("open, done, dropped or vetoed")));
        let four = format!(
            "{SIDE}| S3 | a | b | no, because c | open |\n| S4 | a | b | no, because c | open |\n| S5 | a | b | no, because c | open |\n"
        );
        assert!(errs(&format!("{GOOD}{four}"), &PASS).iter().any(|m| m.contains("4 open side-track items, at most 3")));
        let three = format!("{SIDE}| S3 | a | b | no, because c | open |\n| S4 | a | b | no, because c | open |\n");
        assert!(errs(&format!("{GOOD}{three}"), &PASS).is_empty(), "three open is the limit");
    }

    // spec: BUILD-086, TEST-176
    #[test]
    fn a_change_pr_naming_an_open_side_track_item_is_admitted_unless_it_moves_what_the_sprint_measures() {
        let s = with_side();
        let t = day("2026-12-02");
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let go = |title: &str, paths: &[&str], diff: &str| pr_errors("S-Test", &s, title, Some("change/side"), &p(paths), diff, t);
        assert!(go("S1: more bake tests take 4 slots", &[".config/nextest.toml", "docs/status.md"], "").is_empty());
        let named = go("tidy imports", &["xtask/src/x.rs"], "");
        assert!(named.iter().any(|m| m.contains("names none")), "a title that names nothing is refused as before: {named:?}");
        let ghost = go("S9: not listed", &["xtask/src/x.rs"], "");
        assert!(ghost.iter().any(|m| m.contains("names none")), "{ghost:?}");
        let done = go("S2: old fix", &["xtask/src/x.rs"], "");
        assert!(done.iter().any(|m| m.contains("S2") && m.contains("only an open item")), "{done:?}");
        let manifest = go("S1: x", &["docs/tools/stages/manifest.txt"], "");
        assert!(manifest.iter().any(|m| m.contains("S1") && m.contains("stage manifest")), "{manifest:?}");
        let golden = go("S1: x", &["tests/goldens/vulkan-nvidia/water_lake_stripes.png"], "");
        assert!(golden.iter().any(|m| m.contains("water_lake_stripes") && m.contains("sprint view")), "{golden:?}");
        assert!(go("S1: x", &["tests/goldens/vulkan-nvidia/other_view.png"], "").is_empty(), "a golden no sprint view names may change");
        let bump = go(
            "S1: x",
            &["crates/generators/src/erosion.rs"],
            "+++ b/e.rs\n-pub const EROSION_VERSION: u32 = 3;\n+pub const EROSION_VERSION: u32 = 4;\n",
        );
        assert!(bump.iter().any(|m| m.contains("EROSION_VERSION") && m.contains("exits use")), "{bump:?}");
        assert!(
            go("S1: x", &["crates/generators/src/stamp.rs"], "+pub const STAMP_STAGE_VERSION: u32 = 5;\n").is_empty(),
            "a stage no exit uses may bump"
        );
        // a PR that names an exit is checked as before, and a sprint with no section has no side track
        assert!(go("E1: region file", &["xtask/src/x.rs"], "").is_empty());
        let plain = parse(GOOD).unwrap();
        let e = pr_errors("S-Test", &plain, "S1: x", Some("change/side"), &p(&["xtask/src/x.rs"]), "", t);
        assert!(e.iter().any(|m| m.contains("names none")), "{e:?}");
        // an R or P exit's firewall and the overdue rule still hold for a side-track PR
        let late = pr_errors("S-Test", &s, "S1: x", Some("change/side"), &p(&["xtask/src/x.rs"]), "", day("2026-12-06"));
        assert!(late.iter().any(|m| m.contains("overdue")), "{late:?}");
    }

    // spec: BUILD-086, TEST-176
    #[test]
    fn the_constants_a_diff_changes_are_read_from_its_added_and_removed_lines() {
        let d = "--- a/x.rs\n+++ b/x.rs\n@@ -1 +1 @@\n-pub const A_VERSION: u32 = 1;\n+pub const A_VERSION: u32 = 2;\n+const B: &str = \"x\";\n let const_ok = 1;\n+let c = 1; // const D: not a declaration\n-    pub(crate) const E_V: u8 = 0;\n";
        assert_eq!(changed_consts(d), vec!["A_VERSION".to_string(), "B".to_string(), "E_V".to_string()]);
        assert!(changed_consts("").is_empty());
    }

    // spec: BUILD-086, TEST-176
    #[test]
    fn the_side_track_is_read_as_the_merge_base_has_it_so_a_pr_cannot_admit_itself() {
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let t = day("2026-12-02");
        // the head adds S9 and empties the stage-version list; the base has only S1
        let base = format!("{GOOD}{SIDE}");
        let head_text = base
            .replace(
                "| S2 | Old fix | Tracked 2026-11-20 | no, because it changed docs only | done (PR 1) |",
                "| S9 | Sneak | Tracked | no, because x | open |",
            )
            .replace("Stage versions: EROSION_VERSION, `H1_HYDRO_VERSION`", "Stage versions: none");
        let head = parse(&head_text).unwrap();
        let own = pr_errors("S-Test", &head, "S9: sneak in", Some("change/x"), &p(&["crates/g.rs"]), "", t);
        assert!(own.is_empty(), "the head's own section would admit S9: {own:?}");
        let judged = with_base_side_track(head.clone(), Some(&base));
        let e = pr_errors("S-Test", &judged, "S9: sneak in", Some("change/x"), &p(&["crates/g.rs"]), "", t);
        assert!(e.iter().any(|m| m.contains("names none")), "the base lacks S9: {e:?}");
        let bump = "-pub const EROSION_VERSION: u32 = 3;\n+pub const EROSION_VERSION: u32 = 4;\n";
        let e = pr_errors("S-Test", &judged, "S1: x", Some("change/x"), &p(&["crates/g.rs"]), bump, t);
        assert!(e.iter().any(|m| m.contains("EROSION_VERSION")), "the base's list still names the constant: {e:?}");
        let e = pr_errors("S-Test", &with_base_side_track(head.clone(), Some("")), "S1: x", Some("change/x"), &p(&["crates/g.rs"]), "", t);
        assert!(e.iter().any(|m| m.contains("names none")), "a base with no sprint file text has no side track: {e:?}");
        assert_eq!(with_base_side_track(head.clone(), None), head, "a local run keeps the working tree's section");
    }

    // spec: BUILD-086, TEST-176
    #[test]
    fn every_named_item_is_checked_a_golden_is_its_stem_on_any_adapter_and_an_exit_row_keeps_its_firewall() {
        let s = with_side();
        let t = day("2026-12-02");
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let go = |title: &str, paths: &[&str]| pr_errors("S-Test", &s, title, Some("change/side"), &p(paths), "", t);
        for title in ["S1, S2: two items", "S2, S1: two items"] {
            let e = go(title, &["xtask/src/x.rs"]);
            assert!(e.iter().any(|m| m.contains("S2") && m.contains("only an open item")), "{title}: {e:?}");
        }
        for path in
            ["tests/goldens/dx12-microsoft-basic-render-driver/water_lake_stripes.png", r"tests\goldens\llvmpipe\water_lake_stripes.png"]
        {
            let e = go("S1: x", &[path]);
            assert!(e.iter().any(|m| m.contains("water_lake_stripes")), "{path}: {e:?}");
        }
        // an R exit named beside the item keeps its firewall: E3 is mode R and may not touch code
        let e = go("S1, E3: both", &["xtask/src/x.rs"]);
        assert!(e.iter().any(|m| m.contains("exit E3 is mode R")), "{e:?}");
    }

    // spec: BUILD-087, TEST-192
    #[test]
    fn an_ag2_companion_pr_lands_cold_zones_and_refuses_hot_crates_lead_files_and_sprint_outputs() {
        let plain = parse(GOOD).unwrap();
        let sided = with_side();
        let t = day("2026-12-02");
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(is_docs_path(".agents/hooks.json"), ".agents/ matches .claude/ in docs-only paths");
        // cold companion zones pass without naming an exit or side-track item
        let cold = &[
            "crates/editor/src/ruler.rs",
            "crates/app/src/panels.rs",
            "crates/world-def/src/lib.rs",
            "xtask/src/cockpit.rs",
            "openspec/specs/viewer/spec.md",
            ".agents/hooks.json",
            "GEMINI.md",
        ];
        assert!(pr_errors("S-Test", &plain, "editor: ruler panel", Some("ag2/ruler"), &p(cold), "", t).is_empty());
        assert!(pr_errors("S-Test", &sided, "editor: ruler panel", Some("ag2/ruler"), &p(cold), "", t).is_empty());
        // hot engine crates, wgsl shaders, protected lead files, stage manifest and goldens are refused even with no side-track section
        for bad in [
            "crates/core/src/coord.rs",
            "crates/generators/src/erosion.rs",
            r"crates\generators\src\erosion.rs",
            "crates/cache/src/region_bake.rs",
            "crates/render/src/terrain.rs",
            "crates/frame/src/plan.rs",
            "crates/app/src/overlay.wgsl",
            "docs/status.md",
            "docs/milestones/S-Test.md",
            "docs/tools/stages/manifest.txt",
            "tests/goldens/vulkan-nvidia/any_view.png",
        ] {
            let e = pr_errors("S-Test", &plain, "companion: sneak", Some("ag2/sneak"), &p(&[bad]), "", t);
            assert!(e.iter().any(|m| m.contains("companion `ag2/*`") && m.contains(&bad.replace('\\', "/"))), "{bad}: {e:?}");
        }
        // a Stage versions: constant bump in the diff is refused when the sprint has a side-track section
        let bump = "-pub const EROSION_VERSION: u32 = 3;\n+pub const EROSION_VERSION: u32 = 4;\n";
        let e = pr_errors("S-Test", &sided, "companion: bump", Some("ag2/bump"), &p(&["xtask/src/x.rs"]), bump, t);
        assert!(e.iter().any(|m| m.contains("EROSION_VERSION") && m.contains("BUILD-087")), "{e:?}");
        // an ag2/* PR naming an X/M exit or open side-track item follows that route; an unpromoted R exit keeps its firewall
        assert!(pr_errors("S-Test", &plain, "E1: region file", Some("ag2/e1"), &p(&["crates/cache/src/x.rs"]), "", t).is_empty());
        assert!(pr_errors("S-Test", &sided, "S1: side fix", Some("ag2/s1"), &p(&["crates/cache/src/x.rs"]), "", t).is_empty());
        let closed_side = pr_errors("S-Test", &sided, "S2: old fix", Some("ag2/s2"), &p(&["xtask/src/x.rs"]), "", t);
        assert!(closed_side.iter().any(|m| m.contains("S2") && m.contains("only an open item")), "{closed_side:?}");
        let rp = pr_errors("S-Test", &plain, "E3: hump", Some("ag2/hump"), &p(&["xtask/src/x.rs"]), "", t);
        assert!(rp.iter().any(|m| m.contains("exit E3 is mode R")), "{rp:?}");
        // overdue sprint still blocks non-docs ag2/* PRs, while docs-only ag2/* (including .agents/) passes
        let late = day("2026-12-06");
        let overdue_code = pr_errors("S-Test", &plain, "editor: tweak", Some("ag2/tweak"), &p(&["crates/editor/src/x.rs"]), "", late);
        assert!(overdue_code.iter().any(|m| m.contains("overdue")), "{overdue_code:?}");
        assert!(pr_errors("S-Test", &plain, "docs: sync", Some("ag2/docs"), &p(&[".agents/hooks.json", "GEMINI.md"]), "", late).is_empty());
    }

    // spec: BUILD-087
    #[test]
    fn a_cc_companion_pr_follows_the_same_route_as_ag2() {
        let plain = parse(GOOD).unwrap();
        let t = day("2026-12-02");
        let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(is_companion_branch("cc/hang-dump") && is_companion_branch("ag2/ui"));
        assert!(!is_companion_branch("claude/quizzical-tu") && !is_companion_branch("change/cc") && !is_companion_branch("docs/cc"));
        // cold zones pass without naming an exit or side-track item
        let cold = &["xtask/src/hangdump.rs", "crates/app/src/window.rs", ".claude/skills/companion/SKILL.md", "CLAUDE.md"];
        assert!(pr_errors("S-Test", &plain, "xtask: hang-dump", Some("cc/hang-dump"), &p(cold), "", t).is_empty());
        // hot crates, shaders and lead files are refused with the same message as on ag2/*
        for bad in ["crates/render/src/terrain.rs", "crates/app/src/overlay.wgsl", "docs/status.md", "tests/goldens/vulkan-nvidia/x.png"] {
            let e = pr_errors("S-Test", &plain, "companion: sneak", Some("cc/sneak"), &p(&[bad]), "", t);
            assert!(e.iter().any(|m| m.contains("`cc/*`") && m.contains(bad)), "{bad}: {e:?}");
        }
        // a claude/* session branch is not the companion route: it falls through to no route check (neither change/* nor companion)
        assert!(pr_errors("S-Test", &plain, "tidy", Some("claude/x"), &p(&["crates/render/src/terrain.rs"]), "", t).is_empty());
    }
}
