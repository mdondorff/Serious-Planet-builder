//! `cargo xtask slot <init|register-lead|status|lease|claim|release|destroy>` (BUILD-091):
//! persistent warm worktree slot pool under `<owned-root>/.agents/worktrees/<slot>` (`slot-a`, `slot-b`, `slot-rd`),
//! with per-clone state under `<git-common-dir>/planet-harness/` (`lead.cid`, `slots/<slot>.lease`).

use crate::agentguard::{harness_dir, read_lead_cid, read_mode, resolve_git_layout, AgentMode};
use crate::disk::{dir_size, GB};
use crate::lanes::{age_text, running_build_processes, Proc};
use crate::util::{capture, Res};
use crate::worktrees::norm;
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const DEFAULT_SLOTS: [&str; 3] = ["slot-a", "slot-b", "slot-rd"];

const USAGE: &str = "usage: cargo xtask slot <subcommand>
  init [slot...]                                     create detached worktrees at origin/main (default: slot-a slot-b slot-rd)
  register-lead --cid <cid>                          bind lead.cid (requires mode=lead and unset lead.cid)
  status [--no-size]                                 show mode, lead.cid, and per-slot branch, dirty count, lease, target/ size, and PIDs
  lease <slot> --owner <name> --branch <branch> [--no-fetch]   switch clean idle slot in place to <branch> at origin/main without touching target/
  claim <slot> --cid <cid>                           atomically bind <cid> to an unclaimed lease
  release <slot> [--force-clean]                     detach slot at origin/main and remove lease while preserving warm target/
  destroy <slot>                                     remove clean unleased slot worktree and lease";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lease {
    pub owner: String,
    pub branch: String,
    pub cid: String,
    pub leased_at: String,
}

impl Lease {
    pub fn render(&self) -> String {
        format!("owner={}\nbranch={}\ncid={}\nleased_at={}\n", self.owner, self.branch, self.cid, self.leased_at)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut owner = None;
        let mut branch = None;
        let mut cid = String::new();
        let mut leased_at = None;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Some((k, v)) = trimmed.split_once('=') else {
                return Err(format!("malformed lease line: '{trimmed}'"));
            };
            match k.trim() {
                "owner" => owner = Some(v.trim().to_string()),
                "branch" => branch = Some(v.trim().to_string()),
                "cid" => cid = v.trim().to_string(),
                "leased_at" => leased_at = Some(v.trim().to_string()),
                _ => {}
            }
        }
        let owner = owner.filter(|s| !s.is_empty()).ok_or_else(|| "lease missing owner=".to_string())?;
        let branch = branch.filter(|s| !s.is_empty()).ok_or_else(|| "lease missing branch=".to_string())?;
        let leased_at = leased_at.filter(|s| !s.is_empty()).ok_or_else(|| "lease missing leased_at=".to_string())?;
        Ok(Self { owner, branch, cid, leased_at })
    }
}

pub fn validate_slot_name(name: &str) -> Res {
    if name.is_empty() {
        return Err("slot name cannot be empty".into());
    }
    let first = name.as_bytes()[0];
    if !first.is_ascii_alphanumeric() {
        return Err(format!("invalid slot name '{name}': must start with a letter or digit"));
    }
    if !name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')) {
        return Err(format!("invalid slot name '{name}': use only ASCII letters, digits, '-' or '_'"));
    }
    Ok(())
}

fn validate_single_line(label: &str, value: &str) -> Res {
    if value.trim().is_empty() {
        return Err(format!("{label} cannot be empty"));
    }
    if value.contains('\n') || value.contains('\r') {
        return Err(format!("{label} must be single-line"));
    }
    Ok(())
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = m + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn format_iso_utc(secs: u64) -> String {
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rest / 3600, (rest % 3600) / 60, rest % 60)
}

pub fn parse_iso_utc(s: &str) -> Option<u64> {
    let s = s.trim().strip_suffix('Z')?;
    let (date, time) = s.split_once('T')?;
    let mut dp = date.split('-');
    let y: i64 = dp.next()?.parse().ok()?;
    let m: i64 = dp.next()?.parse().ok()?;
    let d: i64 = dp.next()?.parse().ok()?;
    if dp.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let mut tp = time.split(':');
    let hh: u64 = tp.next()?.parse().ok()?;
    let mm: u64 = tp.next()?.parse().ok()?;
    let ss: u64 = tp.next()?.parse().ok()?;
    if tp.next().is_some() || hh > 23 || mm > 59 || ss > 59 {
        return None;
    }
    let days = days_from_civil(y, m, d);
    if days < 0 {
        return None;
    }
    Some((days as u64) * 86_400 + hh * 3600 + mm * 60 + ss)
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn worktrees_root(owned_root: &Path) -> PathBuf {
    owned_root.join(".agents").join("worktrees")
}

fn slot_dir(owned_root: &Path, slot: &str) -> PathBuf {
    worktrees_root(owned_root).join(slot)
}

fn leases_dir(hdir: &Path) -> PathBuf {
    hdir.join("slots")
}

fn lease_path(hdir: &Path, slot: &str) -> PathBuf {
    leases_dir(hdir).join(format!("{slot}.lease"))
}

fn read_lease(hdir: &Path, slot: &str) -> Result<Option<Lease>, String> {
    let p = lease_path(hdir, slot);
    if !p.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
    Lease::parse(&text).map(Some).map_err(|e| format!("{}: {e}", p.display()))
}

fn write_atomic_replace(path: &Path, contents: &str) -> Res {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension(format!("lease.tmp.{}", std::process::id()));
    std::fs::write(&tmp, contents).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("rename {} -> {}: {e}", tmp.display(), path.display())
    })
}

fn dirty_count(slot_path: &Path) -> Res<usize> {
    let out = capture(slot_path, "git", &["status", "--porcelain"])?;
    Ok(out.lines().filter(|l| !l.trim().is_empty()).count())
}

fn ensure_origin_main(owned_root: &Path) -> Res {
    capture(owned_root, "git", &["rev-parse", "--verify", "--quiet", "origin/main"])
        .map(|_| ())
        .map_err(|_| "origin/main does not resolve; run `git fetch origin` first".to_string())
}

pub fn init_slots(owned_root: &Path, names: &[String]) -> Res<Vec<String>> {
    let slots: Vec<String> = if names.is_empty() { DEFAULT_SLOTS.iter().map(|s| (*s).to_string()).collect() } else { names.to_vec() };
    for s in &slots {
        validate_slot_name(s)?;
    }
    ensure_origin_main(owned_root)?;
    let wt_root = worktrees_root(owned_root);
    std::fs::create_dir_all(&wt_root).map_err(|e| format!("mkdir {}: {e}", wt_root.display()))?;
    let mut messages = Vec::new();
    for s in slots {
        let path = slot_dir(owned_root, &s);
        if path.exists() {
            messages.push(format!("slot {s}: already exists ({})", path.display()));
            continue;
        }
        let path_str = path.to_string_lossy().into_owned();
        capture(owned_root, "git", &["worktree", "add", "--detach", &path_str, "origin/main"])?;
        messages.push(format!("slot {s}: initialized at origin/main ({})", path.display()));
    }
    Ok(messages)
}

pub fn register_lead(hdir: &Path, cid: &str) -> Res<String> {
    validate_single_line("cid", cid)?;
    let mode = read_mode(hdir);
    if mode != AgentMode::Lead {
        return Err(format!("cannot register lead: clone mode is '{}' (owner must run `cargo xtask ag2-mode lead` first)", mode.as_str()));
    }
    if let Some(existing) = read_lead_cid(hdir) {
        return Err(format!("lead.cid is already set to '{existing}'; only owner `cargo xtask ag2-mode --reset-lead` may clear it"));
    }
    std::fs::create_dir_all(hdir).map_err(|e| format!("mkdir {}: {e}", hdir.display()))?;
    let path = hdir.join("lead.cid");
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| format!("cannot create {} (already set?): {e}", path.display()))?;
    writeln!(f, "{}", cid.trim()).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(format!("registered lead.cid: {}", cid.trim()))
}

pub fn lease_slot(owned_root: &Path, hdir: &Path, slot: &str, owner: &str, branch: &str, do_fetch: bool) -> Res<String> {
    validate_slot_name(slot)?;
    validate_single_line("owner", owner)?;
    validate_single_line("branch", branch)?;
    let path = slot_dir(owned_root, slot);
    if !path.is_dir() {
        return Err(format!("slot '{slot}' is not initialized (run `cargo xtask slot init {slot}`)"));
    }
    if let Some(existing) = read_lease(hdir, slot)? {
        return Err(format!("slot '{slot}' is already leased by '{}' on '{}' (release it first)", existing.owner, existing.branch));
    }
    let dirty = dirty_count(&path)?;
    if dirty > 0 {
        return Err(format!("slot '{slot}' has {dirty} uncommitted change(s); clean or release it before leasing"));
    }
    if do_fetch {
        capture(owned_root, "git", &["fetch", "--quiet", "origin", "main"])?;
    }
    ensure_origin_main(owned_root)?;
    capture(&path, "git", &["checkout", "-B", branch.trim(), "origin/main"])?;

    let ldir = leases_dir(hdir);
    std::fs::create_dir_all(&ldir).map_err(|e| format!("mkdir {}: {e}", ldir.display()))?;
    let lease = Lease {
        owner: owner.trim().to_string(),
        branch: branch.trim().to_string(),
        cid: String::new(),
        leased_at: format_iso_utc(now_secs()),
    };
    let lp = lease_path(hdir, slot);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lp)
        .map_err(|e| format!("cannot create lease {}: {e}", lp.display()))?;
    f.write_all(lease.render().as_bytes()).map_err(|e| format!("write {}: {e}", lp.display()))?;
    Ok(format!(
        "leased {slot} to {} on {} (unclaimed; worker must run `cargo xtask slot claim {slot} --cid <cid>`)",
        lease.owner, lease.branch
    ))
}

pub fn claim_slot(hdir: &Path, slot: &str, cid: &str) -> Res<String> {
    validate_slot_name(slot)?;
    validate_single_line("cid", cid)?;
    let cid = cid.trim();
    let Some(mut lease) = read_lease(hdir, slot)? else {
        return Err(format!("slot '{slot}' is not leased"));
    };
    if !lease.cid.is_empty() && lease.cid != cid {
        return Err(format!("slot '{slot}' is already claimed by cid '{}'", lease.cid));
    }
    if lease.cid == cid {
        return Ok(format!("slot {slot}: already claimed by cid {cid}"));
    }
    lease.cid = cid.to_string();
    write_atomic_replace(&lease_path(hdir, slot), &lease.render())?;
    Ok(format!("claimed {slot} for cid {cid} (owner={}, branch={})", lease.owner, lease.branch))
}

pub fn release_slot(owned_root: &Path, hdir: &Path, slot: &str, force_clean: bool) -> Res<String> {
    validate_slot_name(slot)?;
    let path = slot_dir(owned_root, slot);
    if !path.is_dir() {
        return Err(format!("slot '{slot}' does not exist at {}", path.display()));
    }
    let dirty = dirty_count(&path)?;
    if dirty > 0 {
        if !force_clean {
            return Err(format!("slot '{slot}' has {dirty} uncommitted change(s); commit/stash them or pass `--force-clean`"));
        }
        capture(&path, "git", &["reset", "--hard"])?;
        capture(&path, "git", &["clean", "-fd", "-e", "target/"])?;
    }
    ensure_origin_main(owned_root)?;
    capture(&path, "git", &["checkout", "--detach", "origin/main"])?;
    let lp = lease_path(hdir, slot);
    if lp.exists() {
        std::fs::remove_file(&lp).map_err(|e| format!("remove {}: {e}", lp.display()))?;
    }
    Ok(format!("released {slot} (detached at origin/main; warm target/ preserved)"))
}

pub fn destroy_slot(owned_root: &Path, hdir: &Path, slot: &str) -> Res<String> {
    validate_slot_name(slot)?;
    if let Some(existing) = read_lease(hdir, slot)? {
        return Err(format!(
            "slot '{slot}' is currently leased by '{}' on '{}'; run `cargo xtask slot release {slot}` first",
            existing.owner, existing.branch
        ));
    }
    let path = slot_dir(owned_root, slot);
    if path.is_dir() {
        let dirty = dirty_count(&path)?;
        if dirty > 0 {
            return Err(format!("slot '{slot}' has {dirty} uncommitted change(s); clean or release it before destroying"));
        }
        let path_str = path.to_string_lossy().into_owned();
        capture(owned_root, "git", &["worktree", "remove", &path_str])?;
    }
    let lp = lease_path(hdir, slot);
    if lp.exists() {
        std::fs::remove_file(&lp).map_err(|e| format!("remove {}: {e}", lp.display()))?;
    }
    Ok(format!("destroyed {slot}"))
}

#[derive(Clone, Debug)]
pub struct SlotStatus {
    pub name: String,
    pub head_desc: String,
    pub dirty: usize,
    pub lease: Option<Lease>,
    pub target_size: Option<(u64, bool)>,
    pub pids: Vec<u32>,
}

pub fn collect_status(owned_root: &Path, hdir: &Path, size_budget: Option<Duration>, procs: &[Proc]) -> Vec<SlotStatus> {
    let mut names = BTreeSet::new();
    let wt_root = worktrees_root(owned_root);
    if let Ok(rd) = std::fs::read_dir(&wt_root) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                if let Some(s) = e.file_name().to_str() {
                    names.insert(s.to_string());
                }
            }
        }
    }
    if let Ok(rd) = std::fs::read_dir(leases_dir(hdir)) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && p.extension().is_some_and(|x| x == "lease") {
                if let Some(s) = p.file_stem().and_then(|x| x.to_str()) {
                    names.insert(s.to_string());
                }
            }
        }
    }

    let mut out = Vec::new();
    for name in names {
        let path = slot_dir(owned_root, &name);
        let exists = path.is_dir();
        let head_desc = if exists {
            let br = capture(&path, "git", &["symbolic-ref", "--short", "-q", "HEAD"])
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            match br {
                Some(b) => b,
                None => {
                    let sha = capture(&path, "git", &["rev-parse", "--short=8", "HEAD"]).unwrap_or_default();
                    format!("detached {}", sha.trim())
                }
            }
        } else {
            "missing".into()
        };
        let dirty = if exists { dirty_count(&path).unwrap_or(0) } else { 0 };
        let lease = read_lease(hdir, &name).ok().flatten();
        let target_dir = path.join("target");
        let target_size = size_budget.filter(|_| target_dir.is_dir()).map(|b| dir_size(&target_dir, Instant::now() + b));
        let prefix = format!("{}/", norm(&path.to_string_lossy()));
        let mut pids: Vec<u32> = procs.iter().filter(|p| norm(&p.path).starts_with(&prefix)).map(|p| p.pid).collect();
        pids.sort_unstable();
        pids.dedup();
        out.push(SlotStatus { name, head_desc, dirty, lease, target_size, pids });
    }
    out
}

pub fn render_status(mode: AgentMode, lead_cid: Option<&str>, slots: &[SlotStatus], now: u64) -> String {
    let mut s = format!("mode: {}\nlead.cid: {}\n", mode.as_str(), lead_cid.unwrap_or("-"));
    if slots.is_empty() {
        s.push_str("slots: none (run `cargo xtask slot init`)\n");
        return s;
    }
    for st in slots {
        let dirty_txt = if st.dirty == 0 { "clean".to_string() } else { format!("{} dirty", st.dirty) };
        let lease_txt = match &st.lease {
            None => "free".to_string(),
            Some(l) => {
                let cid_txt = if l.cid.is_empty() { "unclaimed" } else { l.cid.as_str() };
                let age = parse_iso_utc(&l.leased_at).map(|t| age_text(now.saturating_sub(t))).unwrap_or_else(|| "?".into());
                format!("leased owner={} cid={} age={}", l.owner, cid_txt, age)
            }
        };
        let target_txt = match st.target_size {
            None => "target -".to_string(),
            Some((bytes, done)) => format!("target {}{:.1} GB", if done { "" } else { ">" }, bytes as f64 / GB as f64),
        };
        let pids_txt = if st.pids.is_empty() {
            "pids -".to_string()
        } else {
            format!("pids {}", st.pids.iter().map(u32::to_string).collect::<Vec<_>>().join(","))
        };
        s.push_str(&format!("  {} | {} | {} | {} | {} | {}\n", st.name, st.head_desc, dirty_txt, lease_txt, target_txt, pids_txt));
    }
    s
}

fn require_flag<'a>(args: &'a [String], flag: &str) -> Result<&'a str, String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag {
            return args.get(i + 1).map(String::as_str).ok_or_else(|| format!("missing value for {flag}"));
        }
        i += 1;
    }
    Err(format!("missing required option {flag}"))
}

pub fn run(root: &Path, args: &[String]) -> Res {
    let layout = resolve_git_layout(root).ok_or_else(|| format!("cannot locate .git above {}", root.display()))?;
    let hdir = harness_dir(&layout.git_common_dir);
    let Some(sub) = args.first().map(String::as_str) else {
        eprintln!("{USAGE}");
        return Err("missing slot subcommand".into());
    };
    let rest = &args[1..];
    match sub {
        "init" => {
            if rest.iter().any(|a| a.starts_with('-')) {
                return Err(format!("unknown option in `slot init`\n{USAGE}"));
            }
            for line in init_slots(&layout.owned_root, rest)? {
                println!("{line}");
            }
            Ok(())
        }
        "register-lead" => {
            let cid = require_flag(rest, "--cid")?;
            if rest.len() != 2 {
                return Err("usage: cargo xtask slot register-lead --cid <cid>".into());
            }
            println!("{}", register_lead(&hdir, cid)?);
            Ok(())
        }
        "status" => {
            let mut sizes = true;
            for a in rest {
                match a.as_str() {
                    "--no-size" => sizes = false,
                    other => return Err(format!("unknown option '{other}' (usage: cargo xtask slot status [--no-size])")),
                }
            }
            let procs = running_build_processes();
            let slots = collect_status(&layout.owned_root, &hdir, sizes.then(|| Duration::from_secs(2)), &procs);
            print!("{}", render_status(read_mode(&hdir), read_lead_cid(&hdir).as_deref(), &slots, now_secs()));
            Ok(())
        }
        "lease" => {
            let slot = rest
                .first()
                .filter(|a| !a.starts_with('-'))
                .ok_or_else(|| "usage: cargo xtask slot lease <slot> --owner <name> --branch <branch> [--no-fetch]".to_string())?;
            let flags = &rest[1..];
            let mut owner: Option<&str> = None;
            let mut branch: Option<&str> = None;
            let mut do_fetch = true;
            let mut i = 0;
            while i < flags.len() {
                match flags[i].as_str() {
                    "--owner" => {
                        owner = Some(flags.get(i + 1).map(String::as_str).ok_or("missing value for --owner")?);
                        i += 2;
                    }
                    "--branch" => {
                        branch = Some(flags.get(i + 1).map(String::as_str).ok_or("missing value for --branch")?);
                        i += 2;
                    }
                    "--no-fetch" => {
                        do_fetch = false;
                        i += 1;
                    }
                    other => return Err(format!("unknown option '{other}' in `slot lease`")),
                }
            }
            let owner = owner.ok_or("missing required option --owner")?;
            let branch = branch.ok_or("missing required option --branch")?;
            println!("{}", lease_slot(&layout.owned_root, &hdir, slot, owner, branch, do_fetch)?);
            Ok(())
        }
        "claim" => {
            let slot = rest
                .first()
                .filter(|a| !a.starts_with('-'))
                .ok_or_else(|| "usage: cargo xtask slot claim <slot> --cid <cid>".to_string())?;
            let cid = require_flag(&rest[1..], "--cid")?;
            if rest.len() != 3 {
                return Err("usage: cargo xtask slot claim <slot> --cid <cid>".into());
            }
            println!("{}", claim_slot(&hdir, slot, cid)?);
            Ok(())
        }
        "release" => {
            let slot = rest
                .first()
                .filter(|a| !a.starts_with('-'))
                .ok_or_else(|| "usage: cargo xtask slot release <slot> [--force-clean]".to_string())?;
            let mut force_clean = false;
            for a in &rest[1..] {
                match a.as_str() {
                    "--force-clean" => force_clean = true,
                    other => return Err(format!("unknown option '{other}' in `slot release`")),
                }
            }
            println!("{}", release_slot(&layout.owned_root, &hdir, slot, force_clean)?);
            Ok(())
        }
        "destroy" => {
            if rest.len() != 1 || rest[0].starts_with('-') {
                return Err("usage: cargo xtask slot destroy <slot>".into());
            }
            println!("{}", destroy_slot(&layout.owned_root, &hdir, &rest[0])?);
            Ok(())
        }
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown slot subcommand '{other}'\n{USAGE}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agentguard::{read_slot_leases, run_ag2_mode};

    fn git(dir: &Path, args: &[&str]) -> String {
        capture(dir, "git", args).unwrap_or_else(|e| panic!("git {args:?}: {e}"))
    }

    fn make_temp_repo(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("xtask-slots-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("repo");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.email", "t@example.com"]);
        git(&root, &["config", "user.name", "t"]);
        git(&root, &["config", "commit.gpgsign", "false"]);
        std::fs::write(root.join(".gitignore"), "/target/\n.agents/worktrees/\n").unwrap();
        std::fs::write(root.join("README.md"), "hello\n").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-q", "-m", "initial"]);
        git(&root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        let hdir = harness_dir(&root.join(".git"));
        (base, root, hdir)
    }

    // spec: BUILD-091, TEST-229
    #[test]
    fn lease_format_and_iso_utc_roundtrip() {
        let lease =
            Lease { owner: "worker-a".into(), branch: "change/e1".into(), cid: "cid-123".into(), leased_at: format_iso_utc(1_796_846_119) };
        let parsed = Lease::parse(&lease.render()).unwrap();
        assert_eq!(parsed, lease);
        assert_eq!(parse_iso_utc(&lease.leased_at), Some(1_796_846_119));
        assert!(validate_slot_name("slot-a").is_ok());
        assert!(validate_slot_name("../bad").is_err());
        assert!(validate_slot_name("").is_err());
    }

    // spec: BUILD-091, TEST-229
    #[test]
    fn register_lead_enforces_lead_mode_and_single_binding() {
        let (base, root, hdir) = make_temp_repo("reglead");
        assert!(register_lead(&hdir, "lead-1").is_err(), "companion mode must refuse register-lead");
        run_ag2_mode(&root, &["lead".into()]).unwrap();
        register_lead(&hdir, "lead-1").unwrap();
        assert_eq!(read_lead_cid(&hdir).as_deref(), Some("lead-1"));
        assert!(register_lead(&hdir, "lead-2").is_err(), "cannot overwrite existing lead.cid");
        run_ag2_mode(&root, &["--reset-lead".into()]).unwrap();
        assert_eq!(read_lead_cid(&hdir), None);
        register_lead(&hdir, "lead-2").unwrap();
        assert_eq!(read_lead_cid(&hdir).as_deref(), Some("lead-2"));
        let _ = std::fs::remove_dir_all(&base);
    }

    // spec: BUILD-091, TEST-229
    #[test]
    fn slot_lifecycle_preserves_warm_target_and_enforces_dirty_and_claim_guards() {
        let (base, root, hdir) = make_temp_repo("lifecycle");

        // Init default slots idempotently.
        let msgs = init_slots(&root, &[]).unwrap();
        assert_eq!(msgs.len(), 3);
        let msgs2 = init_slots(&root, &["slot-a".into()]).unwrap();
        assert!(msgs2[0].contains("already exists"), "{msgs2:?}");

        let slot_a = slot_dir(&root, "slot-a");
        // Simulate warm Cargo target/ artifact inside slot-a.
        let warm_marker = slot_a.join("target").join("debug").join("warm.rlib");
        std::fs::create_dir_all(warm_marker.parent().unwrap()).unwrap();
        std::fs::write(&warm_marker, b"warm-bytes").unwrap();

        // Claim on unleased slot is refused.
        assert!(claim_slot(&hdir, "slot-a", "cid-w1").is_err());

        // Lease slot-a without touching target/.
        lease_slot(&root, &hdir, "slot-a", "worker-1", "change/e1", false).unwrap();
        assert!(warm_marker.is_file(), "lease must preserve warm target/");
        assert!(lease_slot(&root, &hdir, "slot-a", "worker-2", "change/e2", false).is_err(), "double lease refused");

        // Unclaimed lease has empty cid (not in agent-guard bound leases yet).
        assert!(read_slot_leases(&hdir).is_empty());

        // Claim binds cid; same cid is idempotent; different cid is refused.
        claim_slot(&hdir, "slot-a", "cid-w1").unwrap();
        assert_eq!(read_slot_leases(&hdir), vec![("slot-a".to_string(), "cid-w1".to_string())]);
        claim_slot(&hdir, "slot-a", "cid-w1").unwrap();
        assert!(claim_slot(&hdir, "slot-a", "cid-other").is_err(), "different cid refused");

        // Status reports mode, lead.cid, branch, lease, target size, and matching PID.
        let fake_proc = Proc {
            name: "rustc.exe".into(),
            pid: 4242,
            path: slot_a.join("target").join("debug").join("rustc.exe").to_string_lossy().into_owned(),
            mem_mb: 128,
        };
        let statuses = collect_status(&root, &hdir, Some(Duration::from_secs(2)), &[fake_proc]);
        let rendered = render_status(AgentMode::Lead, Some("lead-1"), &statuses, now_secs() + 120);
        assert!(rendered.contains("mode: lead") && rendered.contains("lead.cid: lead-1"), "{rendered}");
        assert!(rendered.contains("slot-a | change/e1 | clean | leased owner=worker-1 cid=cid-w1"), "{rendered}");
        assert!(rendered.contains("pids 4242"), "{rendered}");

        // Destroy refuses leased slot.
        assert!(destroy_slot(&root, &hdir, "slot-a").is_err());

        // Dirty file blocks release without --force-clean; --force-clean cleans worktree while preserving target/.
        std::fs::write(slot_a.join("untracked.txt"), "wip").unwrap();
        assert!(release_slot(&root, &hdir, "slot-a", false).is_err());
        release_slot(&root, &hdir, "slot-a", true).unwrap();
        assert!(!slot_a.join("untracked.txt").exists(), "--force-clean removes untracked files");
        assert!(warm_marker.is_file(), "release --force-clean MUST preserve warm target/");
        assert!(read_lease(&hdir, "slot-a").unwrap().is_none(), "release removes lease");

        // Destroy removes clean unleased slot worktree.
        destroy_slot(&root, &hdir, "slot-rd").unwrap();
        assert!(!slot_dir(&root, "slot-rd").exists());

        let _ = std::fs::remove_dir_all(&base);
    }
}
