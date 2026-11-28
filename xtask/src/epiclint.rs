//! spec-lint's checks of the epic files (BUILD-079, ADR 0131): `docs/epics/<slug>.md` at most 4 KB, with the header labels and outcome states; the
//! `[<epic> O<n>]` link of an exit row and the outcome's `in <M>` state checked both ways against the active sprint; an active epic with an open or
//! in-sprint outcome left; no finished epic outside `docs/archive/epics/`. `plan` prints one line per epic and `archive-milestone` moves the finished ones.

use crate::sprintfile;
use std::path::Path;

/// The largest epic file, bytes (ADR 0131).
pub const EPIC_MAX_BYTES: usize = 4096;
/// The header labels every epic carries.
pub const LABELS: [&str; 7] = ["Created", "Status", "Vision", "Unlocks", "Directions", "Non-goals", "Exit signal"];
/// The first words of an epic's `Status:` line.
pub const STATUSES: [&str; 4] = ["draft", "active", "done", "dropped"];

/// What an outcome's `State` cell says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Open,
    /// `in <M>`: the sprint file `docs/milestones/<M>.md` carries the outcome.
    In(String),
    Done(String),
    Dropped(String),
}

/// One row of an epic's `## Target outcomes` table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub id: String,
    pub state: Result<State, String>,
}

/// An epic file, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Epic {
    pub slug: String,
    /// The first word of `Status:`, lower case (empty when there is none).
    pub status: String,
    pub outcomes: Vec<Outcome>,
    /// The date of the last `- YYYY-MM-DD |` line of the steering log.
    pub last_log: Option<String>,
}

fn cells(line: &str) -> Vec<String> {
    line.trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect()
}

/// A state cell: `open`, `in <M>`, `done (<M>)`, `dropped (<why>)`; anything else is `Err` with the cell.
pub fn parse_state(cell: &str) -> Result<State, String> {
    let c = cell.trim();
    let paren = |rest: &str| {
        rest.trim().strip_prefix('(').and_then(|r| r.strip_suffix(')')).map(|r| r.trim().to_string()).filter(|r| !r.is_empty())
    };
    if c == "open" {
        Ok(State::Open)
    } else if let Some(m) = c.strip_prefix("in ").map(str::trim).filter(|m| !m.is_empty() && !m.contains(char::is_whitespace)) {
        Ok(State::In(m.to_string()))
    } else if let Some(m) = c.strip_prefix("done").and_then(paren) {
        Ok(State::Done(m))
    } else if let Some(w) = c.strip_prefix("dropped").and_then(paren) {
        Ok(State::Dropped(w))
    } else {
        Err(c.to_string())
    }
}

/// The value of the header line `Label:` or `Label (note):` (empty when the label has none on its line); `None` when there is no such line.
fn header<'a>(text: &'a str, label: &str) -> Option<&'a str> {
    text.lines().find_map(|l| {
        let rest = l.strip_prefix(label)?;
        if let Some(v) = rest.strip_prefix(':') {
            Some(v.trim())
        } else if rest.starts_with(" (") {
            rest.split_once("):").map(|(_, v)| v.trim())
        } else {
            None
        }
    })
}

/// Reads an epic file and returns its shape errors (BUILD-079): the size, the header labels, the status word, the outcome table and its states.
pub fn parse(slug: &str, text: &str) -> (Epic, Vec<String>) {
    let at = format!("docs/epics/{slug}.md");
    let mut e = Vec::new();
    if text.len() > EPIC_MAX_BYTES {
        e.push(format!("{at}: {} bytes, an epic is at most {EPIC_MAX_BYTES} (BUILD-079)", text.len()));
    }
    for l in LABELS {
        if header(text, l).is_none() {
            e.push(format!("{at}: the header needs a `{l}:` line (BUILD-079)"));
        }
    }
    let status = header(text, "Status").unwrap_or("").split_whitespace().next().unwrap_or("").to_lowercase();
    if header(text, "Status").is_some() && !STATUSES.contains(&status.as_str()) {
        e.push(format!("{at}: `Status:` starts with `{status}`, not one of {} (BUILD-079)", STATUSES.join(", ")));
    }
    let rows: Vec<Vec<String>> = text
        .lines()
        .skip_while(|l| !l.starts_with("## Target outcomes"))
        .skip(1)
        .take_while(|l| !l.starts_with("## "))
        .filter(|l| l.trim_start().starts_with('|'))
        .map(cells)
        .collect();
    let mut outcomes = Vec::new();
    let cols = rows.first().map(|h| {
        let low: Vec<String> = h.iter().map(|c| c.to_lowercase()).collect();
        (low.iter().position(|c| c == "id"), low.iter().position(|c| c == "state"))
    });
    match cols {
        Some((Some(id), Some(state))) => {
            for r in rows.iter().skip(1).filter(|r| !r.iter().all(|c| c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))) {
                let (Some(i), Some(s)) = (r.get(id), r.get(state)) else {
                    e.push(format!("{at}: an outcome row is short (BUILD-079)"));
                    continue;
                };
                let n_ok = i.strip_prefix('O').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
                if !n_ok {
                    e.push(format!("{at}: outcome id `{i}` is not O<n> (BUILD-079)"));
                }
                let state = parse_state(s);
                if let Err(bad) = &state {
                    e.push(format!("{at}: outcome {i}: state `{bad}` is none of open, in <M>, done (<M>), dropped (<why>) (BUILD-079)"));
                }
                outcomes.push(Outcome { id: i.clone(), state });
            }
        }
        _ => e.push(format!("{at}: no `## Target outcomes` table with the columns ID and State (BUILD-079)")),
    }
    let last_log = text
        .lines()
        .skip_while(|l| !l.starts_with("## Sprint steering log"))
        .skip(1)
        .filter_map(|l| l.strip_prefix("- ").map(|r| r.split('|').next().unwrap_or("").trim().to_string()))
        .filter(|d| sprintfile::day_number(d).is_some())
        .max();
    (Epic { slug: slug.to_string(), status, outcomes, last_log }, e)
}

/// The epic and outcome an exit's Item cell links to: `[<epic> O<n>] ...`.
pub fn item_link(item: &str) -> Option<(String, String)> {
    let inner = item.trim_start().strip_prefix('[')?.split_once(']')?.0;
    let mut w = inner.split_whitespace();
    let (epic, o) = (w.next()?, w.next()?);
    let n_ok = o.strip_prefix('O').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    (w.next().is_none() && n_ok).then(|| (epic.to_string(), o.to_string()))
}

/// The links of one sprint file's exits, as `(exit id, epic, outcome)`.
fn sprint_links(text: &str) -> Vec<(String, String, String)> {
    match sprintfile::parse(text) {
        Ok(s) => s.exits.iter().filter_map(|x| item_link(&x.item).map(|(e, o)| (x.id.clone(), e, o))).collect(),
        Err(_) => Vec::new(),
    }
}

/// The lifecycle errors of the epics against the milestone files `(name, text)` (BUILD-079): the link both ways, an active epic with nothing left, a finished epic still live.
pub fn lifecycle_errors(epics: &[Epic], sprints: &[(String, String)]) -> Vec<String> {
    let mut e = Vec::new();
    let active: Vec<&(String, String)> =
        sprints.iter().filter(|(_, t)| sprintfile::is_sprint_file(t) && crate::plancmd::is_active(t)).collect();
    // 1. an active sprint's link names an active epic whose outcome is `in <M>`
    for (m, text) in &active {
        for (exit, epic, o) in sprint_links(text) {
            let at = format!("docs/milestones/{m}.md exit {exit} `[{epic} {o}]`");
            let Some(ep) = epics.iter().find(|x| x.slug == epic) else {
                e.push(format!("{at}: no docs/epics/{epic}.md (BUILD-079)"));
                continue;
            };
            if ep.status != "active" {
                e.push(format!("{at}: docs/epics/{epic}.md is `{}`, not active (BUILD-079)", ep.status));
            }
            match ep.outcomes.iter().find(|x| x.id == o) {
                None => e.push(format!("{at}: docs/epics/{epic}.md has no outcome {o} (BUILD-079)")),
                Some(out) if out.state.as_ref().ok() != Some(&State::In(m.clone())) => {
                    e.push(format!("{at}: outcome {o} of {epic} is `{}`, not `in {m}` (BUILD-079)", state_text(&out.state)))
                }
                _ => {}
            }
        }
    }
    // 2. an outcome `in <M>` needs the active sprint M with the link
    for ep in epics {
        for out in &ep.outcomes {
            let Ok(State::In(m)) = &out.state else { continue };
            let at = format!("docs/epics/{}.md outcome {}", ep.slug, out.id);
            match active.iter().find(|(name, _)| name == m) {
                None => e.push(format!(
                    "{at}: `in {m}`, but docs/milestones/{m}.md is not an active sprint: set the outcome to done ({m}), open or dropped (<why>) (BUILD-079)"
                )),
                Some((_, text)) => {
                    if !sprint_links(text).iter().any(|(_, epic, o)| epic == &ep.slug && o == &out.id) {
                        e.push(format!("{at}: `in {m}`, but no exit of {m} starts its Item with `[{} {}]` (BUILD-079)", ep.slug, out.id));
                    }
                }
            }
        }
        // 3. an active epic keeps an open or in-sprint outcome; a finished epic leaves docs/epics/
        if ep.status == "active" && !ep.outcomes.iter().any(|o| matches!(o.state, Ok(State::Open) | Ok(State::In(_)))) {
            e.push(format!(
                "docs/epics/{}.md: active with no open or in-sprint outcome: mark `Status: done` or add what remains (BUILD-079)",
                ep.slug
            ));
        }
        if matches!(ep.status.as_str(), "done" | "dropped") {
            e.push(format!(
                "docs/epics/{}.md: a {} epic stays in docs/archive/epics/, not docs/epics/ (`cargo xtask archive-milestone <M>`, BUILD-079)",
                ep.slug, ep.status
            ));
        }
    }
    e
}

fn state_text(s: &Result<State, String>) -> String {
    match s {
        Ok(State::Open) => "open".into(),
        Ok(State::In(m)) => format!("in {m}"),
        Ok(State::Done(m)) => format!("done ({m})"),
        Ok(State::Dropped(w)) => format!("dropped ({w})"),
        Err(c) => c.clone(),
    }
}

/// The epic files of `docs/epics/` as `(slug, text)`, sorted.
pub fn epic_files(root: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root.join("docs").join("epics")) {
        for e in rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "md")) {
            if let (Some(slug), Ok(t)) = (e.path().file_stem().map(|s| s.to_string_lossy().into_owned()), std::fs::read_to_string(e.path()))
            {
                out.push((slug, t));
            }
        }
    }
    out.sort();
    out
}

/// Every check of BUILD-079 on the repository.
pub fn errors(root: &Path) -> Vec<String> {
    let mut e = Vec::new();
    let mut epics = Vec::new();
    for (slug, text) in epic_files(root) {
        let (ep, errs) = parse(&slug, &text);
        e.extend(errs);
        epics.push(ep);
    }
    let sprints: Vec<(String, String)> = crate::sprintlint::milestone_tree(root)
        .into_iter()
        .filter(|(p, _)| !p.contains('/'))
        .map(|(p, t)| (p.trim_end_matches(".md").to_string(), t))
        .collect();
    e.extend(lifecycle_errors(&epics, &sprints));
    e
}

/// One line per epic for `plan`: `epic <slug>: <status>, <done>/<total> outcomes done, last steering log <date>`.
pub fn plan_lines(root: &Path) -> String {
    let mut out = String::new();
    for (slug, text) in epic_files(root) {
        let (ep, _) = parse(&slug, &text);
        let done = ep.outcomes.iter().filter(|o| matches!(o.state, Ok(State::Done(_)))).count();
        let in_sprint: Vec<String> = ep
            .outcomes
            .iter()
            .filter_map(|o| match &o.state {
                Ok(State::In(m)) => Some(format!("{} in {m}", o.id)),
                _ => None,
            })
            .collect();
        let sprint = if in_sprint.is_empty() { String::new() } else { format!(" ({})", in_sprint.join(", ")) };
        out.push_str(&format!(
            "epic {slug}: {}, {done}/{} outcomes done{sprint}, last steering log {}\n",
            ep.status,
            ep.outcomes.len(),
            ep.last_log.as_deref().unwrap_or("none")
        ));
    }
    out
}

/// The epics `archive-milestone` moves: `(from, to)` for every epic whose status is done or dropped.
pub fn archive_moves(root: &Path) -> Vec<(String, String)> {
    epic_files(root)
        .into_iter()
        .filter(|(slug, text)| matches!(parse(slug, text).0.status.as_str(), "done" | "dropped"))
        .map(|(slug, _)| (format!("docs/epics/{slug}.md"), format!("docs/archive/epics/{slug}.md")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPIC: &str = "# Epic: Test\nCreated: 2026-11-28\nStatus: active (owner, 2026-11-28)\nVision: v\nUnlocks: u\nDirections:\n- d\nNon-goals (parked in docs/parking.md):\n- n\nExit signal: s\n\n## Target outcomes\n| ID | Outcome | Why it matters | Acceptance signal | State |\n|---|---|---|---|---|\n| O1 | a | b | c | in S-Test |\n| O2 | a | b | c | open |\n\n## Sprint steering log\n- 2026-11-28 | draft | x\n- 2026-11-30 | S-Test | opened on O1\n";
    const SPRINT: &str = include_str!("fixtures/sprint-good.md");

    fn files(epic: &str) -> (Epic, Vec<String>) {
        parse("test", epic)
    }

    /// The fixture sprint with its first exit linked to `[test O1]`; the sprint file is named `S-Test`.
    fn linked() -> String {
        let s = sprintfile::parse(SPRINT).unwrap();
        SPRINT.replacen(&s.exits[0].item, &format!("[test O1] {}", s.exits[0].item), 1)
    }

    // spec: BUILD-079, TEST-167
    #[test]
    fn an_epic_has_its_labels_its_size_and_its_outcome_states() {
        let (ep, e) = files(EPIC);
        assert!(e.is_empty(), "{e:?}");
        assert_eq!((ep.status.as_str(), ep.outcomes.len(), ep.last_log.as_deref()), ("active", 2, Some("2026-11-30")));
        assert_eq!(ep.outcomes[0].state, Ok(State::In("S-Test".into())));
        let no_exit = EPIC.replace("Exit signal: s\n", "");
        assert!(files(&no_exit).1.iter().any(|m| m.contains("`Exit signal:`")), "{:?}", files(&no_exit).1);
        let no_note = EPIC.replace("Non-goals (parked in docs/parking.md):", "Non-goals:");
        assert!(files(&no_note).1.is_empty(), "the label with or without a note");
        let big = format!("{EPIC}{}", "x".repeat(EPIC_MAX_BYTES));
        assert!(files(&big).1.iter().any(|m| m.contains("at most 4096")));
        for bad in ["in progress now", "done", "dropped", "done ()", "maybe"] {
            let e = files(&EPIC.replace("| open |", &format!("| {bad} |"))).1;
            assert!(e.iter().any(|m| m.contains("outcome O2") && m.contains("none of open")), "{bad}: {e:?}");
        }
        for ok in ["done (S-Test)", "dropped (superseded by O3)", "in S-Next"] {
            assert!(files(&EPIC.replace("| open |", &format!("| {ok} |"))).1.is_empty(), "{ok}");
        }
        assert!(files(&EPIC.replace("Status: active", "Status: paused")).1.iter().any(|m| m.contains("`Status:`")));
        assert!(files(&EPIC.replace("## Target outcomes", "## Outcomes")).1.iter().any(|m| m.contains("no `## Target outcomes`")));
        assert!(files(&EPIC.replace("| O2 |", "| X2 |")).1.iter().any(|m| m.contains("not O<n>")));
    }

    // spec: BUILD-079, TEST-167
    #[test]
    fn the_item_link_is_the_epic_and_an_outcome_in_brackets() {
        assert_eq!(item_link("[landform-erosion O1] Region keys"), Some(("landform-erosion".into(), "O1".into())));
        for none in ["Region keys", "[landform-erosion] x", "[landform-erosion O1 extra] x", "[a Ox] x", "text [a O1]"] {
            assert_eq!(item_link(none), None, "{none}");
        }
    }

    // spec: BUILD-079, TEST-167
    #[test]
    fn the_link_is_checked_both_ways_against_the_active_sprint() {
        let (ep, _) = files(EPIC);
        let sprint = vec![("S-Test".to_string(), linked())];
        assert!(
            lifecycle_errors(std::slice::from_ref(&ep), &sprint).is_empty(),
            "{:?}",
            lifecycle_errors(std::slice::from_ref(&ep), &sprint)
        );
        // the outcome is not `in <M>`
        let open = files(&EPIC.replace("| in S-Test |", "| open |")).0;
        assert!(lifecycle_errors(&[open], &sprint).iter().any(|m| m.contains("is `open`, not `in S-Test`")));
        // the sprint does not carry the link
        let plain = vec![("S-Test".to_string(), SPRINT.to_string())];
        assert!(lifecycle_errors(std::slice::from_ref(&ep), &plain).iter().any(|m| m.contains("no exit of S-Test starts its Item")));
        // the sprint is closed (archived at /sprint-close) while the outcome is still `in <M>`
        let closed =
            vec![("S-Test".to_string(), linked().replace("Status: active (owner, 2026-12-01)", "Status: closed (owner, 2026-12-05)"))];
        assert!(lifecycle_errors(std::slice::from_ref(&ep), &closed)
            .iter()
            .any(|m| m.contains("not an active sprint") && m.contains("done (S-Test)")));
        assert!(lifecycle_errors(std::slice::from_ref(&ep), &[]).iter().any(|m| m.contains("not an active sprint")));
        // the epic is missing, not active, or has no such outcome
        assert!(lifecycle_errors(&[], &sprint).iter().any(|m| m.contains("no docs/epics/test.md")));
        let draft = files(&EPIC.replace("Status: active", "Status: draft")).0;
        assert!(lifecycle_errors(&[draft], &sprint).iter().any(|m| m.contains("not active")));
        let renumbered = files(&EPIC.replace("| O1 |", "| O3 |")).0;
        assert!(lifecycle_errors(&[renumbered], &sprint).iter().any(|m| m.contains("no outcome O1")));
        // a draft sprint's link is not checked
        let drafted =
            vec![("S-Test".to_string(), linked().replace("Status: active (owner, 2026-12-01)", "Status: draft (lead, 2026-11-30)"))];
        let free = files(&EPIC.replace("| in S-Test |", "| open |")).0;
        assert!(lifecycle_errors(&[free], &drafted).is_empty());
    }

    // spec: BUILD-079, TEST-167
    #[test]
    fn an_active_epic_keeps_an_outcome_and_a_finished_epic_leaves_the_live_folder() {
        let all_done = EPIC.replace("| in S-Test |", "| done (S-Test) |").replace("| open |", "| dropped (parked) |");
        let (ep, e) = files(&all_done);
        assert!(e.is_empty(), "{e:?}");
        assert!(lifecycle_errors(&[ep], &[]).iter().any(|m| m.contains("no open or in-sprint outcome")));
        let finished = files(&all_done.replace("Status: active", "Status: done")).0;
        let e = lifecycle_errors(&[finished], &[]);
        assert!(e.iter().any(|m| m.contains("docs/archive/epics/")) && e.len() == 1, "{e:?}");
        let dropped = files(&EPIC.replace("Status: active", "Status: dropped")).0;
        assert!(lifecycle_errors(&[dropped], &[]).iter().any(|m| m.contains("a dropped epic stays in docs/archive/epics/")));
    }

    // spec: BUILD-079, TEST-167
    #[test]
    fn plan_prints_a_line_per_epic_and_archive_moves_the_finished_ones() {
        let root = std::env::temp_dir().join(format!("epiclint-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("docs").join("epics")).unwrap();
        std::fs::write(root.join("docs/epics/live.md"), EPIC).unwrap();
        std::fs::write(root.join("docs/epics/old.md"), EPIC.replace("Status: active", "Status: done")).unwrap();
        let lines = plan_lines(&root);
        assert!(lines.contains("epic live: active, 0/2 outcomes done (O1 in S-Test), last steering log 2026-11-30\n"), "{lines}");
        assert!(lines.contains("epic old: done, "), "{lines}");
        assert_eq!(archive_moves(&root), vec![("docs/epics/old.md".to_string(), "docs/archive/epics/old.md".to_string())]);
        let e = errors(&root);
        assert!(e.iter().any(|m| m.contains("docs/epics/old.md") && m.contains("a done epic")), "{e:?}");
        assert!(e.iter().any(|m| m.contains("docs/epics/live.md outcome O1") && m.contains("not an active sprint")), "{e:?}");
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(plan_lines(&root), "", "no folder, no lines");
    }

    // spec: BUILD-079, TEST-167
    #[test]
    fn the_repositorys_epics_pass_the_checks() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let e = errors(&repo);
        assert!(e.is_empty(), "{e:?}");
        assert!(plan_lines(&repo).contains("epic landform-erosion: active"), "{}", plan_lines(&repo));
    }
}
