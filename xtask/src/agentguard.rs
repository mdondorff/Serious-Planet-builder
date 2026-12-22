//! `cargo xtask agent-guard` (BUILD-062): Antigravity `PreToolUse` safety guardrail in pure Rust (`CON-25`: zero scripts in repo).
//! Reads hook JSON from stdin and emits `{"decision":"allow"|"deny"|"force_ask","reason":...}` on stdout.
//! Also provides per-clone harness state helpers and owner-only `cargo xtask ag2-mode [status|companion|lead] [--reset-lead]`.

use crate::heavy;
use crate::util::Res;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

const DATA_ROOT: &str = "c:/dev/seriousplanetdata";
const CLAUDE_LANE_PREFIXES: [&str; 7] = ["explorer", "crusader", "spikes", "architect", "bulldozer", "planner", "cc"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AgentMode {
    #[default]
    Companion,
    Lead,
}

impl AgentMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Companion => "companion",
            Self::Lead => "lead",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "companion" => Ok(Self::Companion),
            "lead" => Ok(Self::Lead),
            other => Err(format!("unknown mode '{other}' (expected 'companion' or 'lead')")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeadRole<'a> {
    Lead,
    Worker(&'a str),
    Unbound,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitLayout {
    pub owned_root: PathBuf,
    pub git_common_dir: PathBuf,
}

/// Normalize `.` and `..` path components purely lexically (no filesystem access, no `\\?\` prefix).
pub fn clean_pathbuf(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Resolve the clone's `<owned-root>` and `<git-common-dir>` from any path inside the clone or its worktrees.
pub fn resolve_git_layout(start: &Path) -> Option<GitLayout> {
    let mut dir = if start.is_file() { start.parent()?.to_path_buf() } else { start.to_path_buf() };
    loop {
        let dot_git = dir.join(".git");
        if dot_git.is_dir() {
            return Some(GitLayout { owned_root: clean_pathbuf(&dir), git_common_dir: clean_pathbuf(&dot_git) });
        }
        if dot_git.is_file() {
            let text = std::fs::read_to_string(&dot_git).ok()?;
            let gitdir_raw = text.lines().find_map(|l| l.trim().strip_prefix("gitdir:").map(str::trim))?;
            let p = Path::new(gitdir_raw);
            let gitdir = if p.is_absolute() { clean_pathbuf(p) } else { clean_pathbuf(&dir.join(p)) };
            let commondir_file = gitdir.join("commondir");
            let git_common_dir = if commondir_file.is_file() {
                let cd_raw = std::fs::read_to_string(&commondir_file).ok()?;
                let cd_trim = cd_raw.trim();
                let cp = Path::new(cd_trim);
                if cp.is_absolute() {
                    clean_pathbuf(cp)
                } else {
                    clean_pathbuf(&gitdir.join(cp))
                }
            } else {
                gitdir
            };
            let owned_root = if git_common_dir.file_name().is_some_and(|n| n == ".git") {
                git_common_dir.parent().map(clean_pathbuf).unwrap_or_else(|| clean_pathbuf(&dir))
            } else {
                clean_pathbuf(&dir)
            };
            return Some(GitLayout { owned_root, git_common_dir });
        }
        if !dir.pop() {
            return None;
        }
    }
}

/// Per-clone harness directory: `<git-common-dir>/planet-harness`.
pub fn harness_dir(git_common_dir: &Path) -> PathBuf {
    git_common_dir.join("planet-harness")
}

/// Read `mode.txt` from `harness_dir`; absent file defaults to `AgentMode::Companion`.
pub fn read_mode(hdir: &Path) -> AgentMode {
    let Ok(raw) = std::fs::read_to_string(hdir.join("mode.txt")) else {
        return AgentMode::Companion;
    };
    AgentMode::parse(&raw).unwrap_or(AgentMode::Companion)
}

/// Read `lead.cid` from `harness_dir`; absent or blank returns `None`.
pub fn read_lead_cid(hdir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(hdir.join("lead.cid")).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// Read bound `(slot_name, cid)` pairs from `harness_dir/slots/*.lease` (sorted by slot name).
pub fn read_slot_leases(hdir: &Path) -> Vec<(String, String)> {
    let slots_dir = hdir.join("slots");
    let Ok(rd) = std::fs::read_dir(&slots_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() || p.extension().is_none_or(|e| e != "lease") {
            continue;
        }
        let Some(slot_name) = p.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(&p) else {
            continue;
        };
        if let Some(cid) = text.lines().find_map(|l| l.trim().strip_prefix("cid=").map(str::trim)).filter(|c| !c.is_empty()) {
            out.push((slot_name.to_string(), cid.to_string()));
        }
    }
    out.sort();
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecisionKind {
    Allow,
    Deny,
    ForceAsk,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub kind: DecisionKind,
    pub reason: Option<String>,
}

impl Decision {
    pub fn allow() -> Self {
        Self { kind: DecisionKind::Allow, reason: None }
    }
    pub fn deny(reason: impl Into<String>) -> Self {
        Self { kind: DecisionKind::Deny, reason: Some(reason.into()) }
    }
    pub fn force_ask(reason: impl Into<String>) -> Self {
        Self { kind: DecisionKind::ForceAsk, reason: Some(reason.into()) }
    }

    pub fn to_json(&self) -> String {
        let k = match self.kind {
            DecisionKind::Allow => "allow",
            DecisionKind::Deny => "deny",
            DecisionKind::ForceAsk => "force_ask",
        };
        match &self.reason {
            None => format!(r#"{{"decision":"{k}"}}"#),
            Some(r) => format!(r#"{{"decision":"{k}","reason":"{}"}}"#, json_escape(r)),
        }
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str(r#"\""#),
            '\\' => out.push_str(r#"\\"#),
            '\n' => out.push_str(r#"\n"#),
            '\r' => out.push_str(r#"\r"#),
            '\t' => out.push_str(r#"\t"#),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Machine lock, quiet state, and per-clone harness state inspected by `agent-guard` (`CON-04`: injectable for tests).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuardContext {
    pub quiet_age_min: Option<u64>,
    pub exclusive_holder: Option<String>,
    pub stale_holders: Vec<heavy::StaleHolder>,
    pub mode: AgentMode,
    pub owned_root: String,
    pub git_common_dir: String,
    pub lead_cid: Option<String>,
    pub slot_leases: Vec<(String, String)>,
}

impl Default for GuardContext {
    fn default() -> Self {
        Self {
            quiet_age_min: None,
            exclusive_holder: None,
            stale_holders: Vec::new(),
            mode: AgentMode::Companion,
            owned_root: "c:/dev/ag2_serious-planet-builder".into(),
            git_common_dir: "c:/dev/ag2_serious-planet-builder/.git".into(),
            lead_cid: None,
            slot_leases: Vec::new(),
        }
    }
}

impl GuardContext {
    pub fn from_system(root: &Path, workspace_hint: Option<&str>) -> Self {
        let mut dirs = Vec::new();
        if let Some(d) = heavy::state_dir() {
            dirs.push(d);
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            let p = PathBuf::from(local).join("planet");
            if !dirs.contains(&p) {
                dirs.push(p);
            }
        }
        Self::from_state_dirs(&dirs, root, workspace_hint)
    }

    /// Build a `GuardContext` by probing explicit heavy state directories (BUILD-097; `CON-04`: injectable for tests).
    pub fn from_state_dirs(dirs: &[PathBuf], root: &Path, workspace_hint: Option<&str>) -> Self {
        let mut quiet_age_min: Option<u64> = None;
        let mut exclusive_holder: Option<String> = None;
        let mut stale_holders: Vec<heavy::StaleHolder> = Vec::new();
        for d in dirs {
            if quiet_age_min.is_none() {
                if let Some(age) = heavy::quiet_age(d) {
                    let mins = age.as_secs() / 60;
                    if mins < 60 {
                        quiet_age_min = Some(mins);
                    }
                }
            }
            let probe = heavy::probe_holders(d);
            if exclusive_holder.is_none() {
                exclusive_holder = probe.exclusive_holder;
            }
            stale_holders.extend(probe.stale_holders);
        }

        let layout = workspace_hint.map(Path::new).and_then(resolve_git_layout).or_else(|| resolve_git_layout(root));
        let (owned_root, git_common_dir, mode, lead_cid, slot_leases) = match layout {
            Some(l) => {
                let hdir = harness_dir(&l.git_common_dir);
                (
                    norm_path(&l.owned_root.to_string_lossy()),
                    norm_path(&l.git_common_dir.to_string_lossy()),
                    read_mode(&hdir),
                    read_lead_cid(&hdir),
                    read_slot_leases(&hdir),
                )
            }
            None => {
                let owned = norm_path(&root.to_string_lossy());
                let git_dir = format!("{owned}/.git");
                (owned, git_dir, AgentMode::Companion, None, Vec::new())
            }
        };

        Self { quiet_age_min, exclusive_holder, stale_holders, mode, owned_root, git_common_dir, lead_cid, slot_leases }
    }

    pub fn resolve_role<'a>(&'a self, conversation_id: Option<&str>) -> Option<LeadRole<'a>> {
        if self.mode != AgentMode::Lead {
            return None;
        }
        let Some(cid) = conversation_id.map(str::trim).filter(|s| !s.is_empty()) else {
            return Some(LeadRole::Unbound);
        };
        if self.lead_cid.as_deref() == Some(cid) {
            return Some(LeadRole::Lead);
        }
        if let Some((slot, _)) = self.slot_leases.iter().find(|(_, bound)| bound == cid) {
            return Some(LeadRole::Worker(slot.as_str()));
        }
        Some(LeadRole::Unbound)
    }

    fn dev_parent(&self) -> Option<&str> {
        let (parent, _) = self.owned_root.rsplit_once('/')?;
        parent.contains('/').then_some(parent)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HookInput {
    pub conversation_id: Option<String>,
    pub workspace_path: Option<String>,
    pub tool_name: String,
    pub path: Option<String>,
    pub command_line: Option<String>,
}

/// Minimal pure-std JSON parser extracting top-level `conversationId`, first `workspacePaths` entry, `toolCall.name`, `toolCall.args.Path`, and `toolCall.args.CommandLine`.
pub fn parse_hook_input(raw: &str) -> Result<HookInput, String> {
    let mut p = JsonScanner::new(raw);
    p.skip_ws();
    let mut out = HookInput::default();
    p.expect_char(b'{')?;
    p.parse_object(|key, scanner| match key {
        "conversationId" | "conversation_id" => {
            scanner.skip_ws();
            if scanner.peek() == Some(b'"') {
                out.conversation_id = Some(scanner.parse_string()?);
                Ok(())
            } else {
                scanner.skip_value()
            }
        }
        "workspacePaths" | "workspace_paths" => {
            scanner.skip_ws();
            if scanner.peek() == Some(b'[') {
                scanner.pos += 1;
                scanner.skip_ws();
                if scanner.peek() == Some(b']') {
                    scanner.pos += 1;
                    return Ok(());
                }
                loop {
                    scanner.skip_ws();
                    if out.workspace_path.is_none() && scanner.peek() == Some(b'"') {
                        out.workspace_path = Some(scanner.parse_string()?);
                    } else {
                        scanner.skip_value()?;
                    }
                    scanner.skip_ws();
                    match scanner.peek() {
                        Some(b',') => scanner.pos += 1,
                        Some(b']') => {
                            scanner.pos += 1;
                            return Ok(());
                        }
                        other => {
                            return Err(format!("expected ',' or ']' at byte {}, found {:?}", scanner.pos, other.map(|b| b as char)));
                        }
                    }
                }
            } else {
                scanner.skip_value()
            }
        }
        "toolCall" => {
            scanner.skip_ws();
            scanner.expect_char(b'{')?;
            scanner.parse_object(|tc_key, sc| match tc_key {
                "name" => {
                    out.tool_name = sc.parse_string()?;
                    Ok(())
                }
                "args" => {
                    sc.skip_ws();
                    if sc.peek() == Some(b'n') {
                        sc.skip_value()
                    } else {
                        sc.expect_char(b'{')?;
                        sc.parse_object(|arg_key, asc| match arg_key {
                            "Path" | "path" | "TargetFile" | "target_file" | "FilePath" | "file_path" => {
                                asc.skip_ws();
                                if asc.peek() == Some(b'"') {
                                    out.path = Some(asc.parse_string()?);
                                    Ok(())
                                } else {
                                    asc.skip_value()
                                }
                            }
                            "CommandLine" | "commandLine" | "command_line" | "command" => {
                                asc.skip_ws();
                                if asc.peek() == Some(b'"') {
                                    out.command_line = Some(asc.parse_string()?);
                                    Ok(())
                                } else {
                                    asc.skip_value()
                                }
                            }
                            _ => asc.skip_value(),
                        })
                    }
                }
                _ => sc.skip_value(),
            })
        }
        _ => scanner.skip_value(),
    })?;
    p.skip_ws();
    Ok(out)
}

struct JsonScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonScanner<'a> {
    fn new(s: &'a str) -> Self {
        Self { bytes: s.as_bytes(), pos: 0 }
    }
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }
    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.pos += 1;
        }
    }
    fn expect_char(&mut self, expected: u8) -> Result<(), String> {
        self.skip_ws();
        match self.peek() {
            Some(c) if c == expected => {
                self.pos += 1;
                Ok(())
            }
            other => Err(format!("expected '{}' at byte {}, found {:?}", expected as char, self.pos, other.map(|b| b as char))),
        }
    }
    fn parse_string(&mut self) -> Result<String, String> {
        self.skip_ws();
        self.expect_char(b'"')?;
        let mut out = String::new();
        while let Some(b) = self.peek() {
            self.pos += 1;
            if b == b'"' {
                return Ok(out);
            }
            if b == b'\\' {
                let esc = self.peek().ok_or_else(|| "unterminated JSON escape".to_string())?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\x08'),
                    b'f' => out.push('\x0c'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = self.bytes.get(self.pos..self.pos + 4).ok_or_else(|| "short \\u escape".to_string())?;
                        let s = std::str::from_utf8(hex).map_err(|_| "invalid \\u escape".to_string())?;
                        let cp = u32::from_str_radix(s, 16).map_err(|_| "invalid hex in \\u escape".to_string())?;
                        self.pos += 4;
                        if (0xD800..=0xDBFF).contains(&cp)
                            && self.bytes.get(self.pos..self.pos + 2) == Some(b"\\u")
                            && self.bytes.len() >= self.pos + 6
                        {
                            let lo_s = std::str::from_utf8(&self.bytes[self.pos + 2..self.pos + 6]).unwrap_or("");
                            if let Ok(lo) = u32::from_str_radix(lo_s, 16) {
                                if (0xDC00..=0xDFFF).contains(&lo) {
                                    self.pos += 6;
                                    let combined = 0x10000 + (((cp - 0xD800) << 10) | (lo - 0xDC00));
                                    if let Some(ch) = char::from_u32(combined) {
                                        out.push(ch);
                                        continue;
                                    }
                                }
                            }
                        }
                        if let Some(ch) = char::from_u32(cp) {
                            out.push(ch);
                        }
                    }
                    other => return Err(format!("unknown escape \\{}", other as char)),
                }
            } else if b < 0x80 {
                out.push(b as char);
            } else {
                // Multi-byte UTF-8 sequence starting at self.pos - 1
                let start = self.pos - 1;
                let rest = &self.bytes[start..];
                let s = std::str::from_utf8(rest).unwrap_or_else(|e| std::str::from_utf8(&rest[..e.valid_up_to()]).unwrap_or(""));
                let Some(ch) = s.chars().next() else {
                    return Err("invalid UTF-8 inside JSON string".into());
                };
                out.push(ch);
                self.pos = start + ch.len_utf8();
            }
        }
        Err("unterminated JSON string".into())
    }
    fn parse_object<F>(&mut self, mut on_field: F) -> Result<(), String>
    where
        F: FnMut(&str, &mut JsonScanner<'_>) -> Result<(), String>,
    {
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(());
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.expect_char(b':')?;
            on_field(&key, self)?;
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(());
                }
                other => return Err(format!("expected ',' or '}}' at byte {}, found {:?}", self.pos, other.map(|b| b as char))),
            }
        }
    }
    fn skip_value(&mut self) -> Result<(), String> {
        self.skip_ws();
        match self.peek() {
            Some(b'"') => {
                let _ = self.parse_string()?;
                Ok(())
            }
            Some(b'{') => {
                self.pos += 1;
                self.parse_object(|_, sc| sc.skip_value())
            }
            Some(b'[') => {
                self.pos += 1;
                self.skip_ws();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Ok(());
                }
                loop {
                    self.skip_value()?;
                    self.skip_ws();
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b']') => {
                            self.pos += 1;
                            return Ok(());
                        }
                        other => return Err(format!("expected ',' or ']' at byte {}, found {:?}", self.pos, other.map(|b| b as char))),
                    }
                }
            }
            Some(b't') if self.bytes.get(self.pos..self.pos + 4) == Some(b"true") => {
                self.pos += 4;
                Ok(())
            }
            Some(b'f') if self.bytes.get(self.pos..self.pos + 5) == Some(b"false") => {
                self.pos += 5;
                Ok(())
            }
            Some(b'n') if self.bytes.get(self.pos..self.pos + 4) == Some(b"null") => {
                self.pos += 4;
                Ok(())
            }
            Some(b) if b == b'-' || b.is_ascii_digit() => {
                while matches!(self.peek(), Some(b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) {
                    self.pos += 1;
                }
                Ok(())
            }
            other => Err(format!("unexpected JSON value at byte {}: {:?}", self.pos, other.map(|b| b as char))),
        }
    }
}

fn norm_path(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/");
    if let Some(rest) = s.strip_prefix("//?/") {
        s = rest.to_string();
    }
    while s.ends_with('/') && s.len() > 3 {
        s.pop();
    }
    s.to_ascii_lowercase()
}

fn is_abs_norm(s: &str) -> bool {
    let b = s.as_bytes();
    s.starts_with('/') || (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
}

/// Normalize a path (lowercase, forward slashes) and resolve `.` / `..` segments; relative paths resolve against `base_if_rel`.
fn clean_norm_path(raw: &str, base_if_rel: Option<&str>) -> String {
    let n = norm_path(raw);
    let combined = match base_if_rel {
        Some(base) if !is_abs_norm(&n) => format!("{base}/{n}"),
        _ => n,
    };
    let (prefix, rest) = if combined.len() >= 2 && combined.as_bytes()[0].is_ascii_alphabetic() && combined.as_bytes()[1] == b':' {
        let pfx = &combined[..2];
        let r = combined[2..].trim_start_matches('/');
        (Some(pfx), r)
    } else if let Some(r) = combined.strip_prefix('/') {
        (Some(""), r)
    } else {
        (None, combined.as_str())
    };
    let mut segs: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if let Some(last) = segs.last() {
                    if *last != ".." {
                        segs.pop();
                        continue;
                    }
                }
                if prefix.is_none() {
                    segs.push("..");
                }
            }
            other => segs.push(other),
        }
    }
    match prefix {
        Some("") => format!("/{}", segs.join("/")),
        Some(drive) => {
            if segs.is_empty() {
                format!("{drive}/")
            } else {
                format!("{drive}/{}", segs.join("/"))
            }
        }
        None => segs.join("/"),
    }
}

fn under_dir(norm_path: &str, root: &str) -> bool {
    norm_path == root || norm_path.starts_with(&format!("{root}/"))
}

fn is_claude_lane_file(norm_path: &str) -> bool {
    let Some(rest) = norm_path.strip_prefix(&format!("{DATA_ROOT}/lanes/")) else {
        return false;
    };
    let head = rest.split('/').next().unwrap_or("");
    CLAUDE_LANE_PREFIXES.iter().any(|pfx| {
        head == *pfx || head.starts_with(&format!("{pfx}.")) || head.starts_with(&format!("{pfx}-")) || head.starts_with(&format!("{pfx}_"))
    })
}

fn is_morning_digest_file(norm_path: &str) -> bool {
    let Some(file) = norm_path.strip_prefix(&format!("{DATA_ROOT}/lanes/digest/")) else {
        return false;
    };
    !file.contains('/') && !file.contains("..") && file.starts_with("morning-") && file.ends_with(".md")
}

fn is_ag2_lane_file(norm_path: &str) -> bool {
    let Some(file) = norm_path.strip_prefix(&format!("{DATA_ROOT}/lanes/")) else {
        return false;
    };
    !file.contains('/') && !file.contains("..") && file.starts_with("ag2-") && file.ends_with(".md")
}

fn is_allowed_data_write(norm_path: &str, mode: AgentMode, role: Option<&LeadRole<'_>>) -> bool {
    if is_claude_lane_file(norm_path) {
        return false;
    }
    if under_dir(norm_path, &format!("{DATA_ROOT}/tmp/heavy")) || under_dir(norm_path, &format!("{DATA_ROOT}/tmp/ag2")) {
        return true;
    }
    match (mode, role) {
        (AgentMode::Companion, _) => is_ag2_lane_file(norm_path),
        (AgentMode::Lead, Some(LeadRole::Lead)) => {
            under_dir(norm_path, &format!("{DATA_ROOT}/lanes/digest")) || is_ag2_lane_file(norm_path)
        }
        (AgentMode::Lead, Some(LeadRole::Worker(_))) => false,
        (AgentMode::Lead, Some(LeadRole::Unbound) | None) => is_morning_digest_file(norm_path),
    }
}

fn is_constitution_file(norm_path: &str) -> bool {
    norm_path == "docs/constitution.md" || norm_path.ends_with("/docs/constitution.md")
}

fn is_lead_only_repo_file(norm_path: &str) -> bool {
    norm_path == "docs/status.md" || norm_path.ends_with("/docs/status.md") || mentions_sprint_file(norm_path)
}

fn mentions_epic_file(norm: &str) -> bool {
    const DIR: &str = "docs/epics/";
    let mut pos = 0;
    while let Some(rel) = norm[pos..].find(DIR) {
        let start = pos + rel + DIR.len();
        let rest = &norm[start..];
        let len = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')).unwrap_or(rest.len());
        let name = &rest[..len];
        if name.len() > 3 && name.ends_with(".md") && !rest[len..].starts_with('/') {
            return true;
        }
        pos = start;
    }
    false
}

fn is_worker_forbidden_lead_file(norm_path: &str) -> bool {
    is_lead_only_repo_file(norm_path)
        || norm_path == "docs/parking.md"
        || norm_path.ends_with("/docs/parking.md")
        || mentions_epic_file(norm_path)
}

fn is_planet_harness_path(norm_path: &str, ctx: &GuardContext) -> bool {
    let hdir = format!("{}/planet-harness", ctx.git_common_dir);
    under_dir(norm_path, &hdir) || norm_path.contains("/.git/planet-harness/") || norm_path.ends_with("/.git/planet-harness")
}

fn is_sibling_workspace_path(norm_path: &str, ctx: &GuardContext) -> bool {
    if under_dir(norm_path, &ctx.owned_root) || under_dir(norm_path, DATA_ROOT) {
        return false;
    }
    if under_dir(norm_path, "c:/dev/serious-planet-builder") || under_dir(norm_path, "c:/dev/ag_serious-planet-builder") {
        return true;
    }
    if let Some(parent) = ctx.dev_parent() {
        if under_dir(norm_path, parent) {
            return true;
        }
    }
    false
}

/// Whether the text names a sprint or milestone file `docs/milestones/<M>.md` (the active sprint file and its siblings, the lead's files;
/// ADR 0130). A record under `docs/milestones/<M>/` is not one.
fn mentions_sprint_file(norm: &str) -> bool {
    const DIR: &str = "docs/milestones/";
    let mut pos = 0;
    while let Some(rel) = norm[pos..].find(DIR) {
        let start = pos + rel + DIR.len();
        let rest = &norm[start..];
        let len = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')).unwrap_or(rest.len());
        let name = &rest[..len];
        if name.len() > 3 && name.ends_with(".md") && !rest[len..].starts_with('/') {
            return true;
        }
        pos = start;
    }
    false
}

fn is_script_in_repo(norm_path: &str, ctx: &GuardContext) -> bool {
    let in_owned = under_dir(norm_path, &ctx.owned_root) || !norm_path.contains(':');
    if !in_owned {
        return false;
    }
    let ignored = ["/target/", "/.git/", "/node_modules/"].iter().any(|seg| norm_path.contains(seg));
    !ignored && [".ps1", ".sh", ".bat", ".cmd"].iter().any(|ext| norm_path.ends_with(ext))
}

/// Evaluate a file write/edit path against mode, role, and strict `<owned-root>` boundaries.
fn evaluate_write_path(raw: &str, ctx: &GuardContext, role: Option<&LeadRole<'_>>) -> Decision {
    let p = clean_norm_path(raw, Some(&ctx.owned_root));

    // Hard-deny in ALL modes & roles.
    if is_constitution_file(&p) {
        return Decision::deny(format!("Guardrail: '{raw}' is docs/constitution.md and may never be edited directly (CON-23)."));
    }
    if is_planet_harness_path(&p, ctx) {
        return Decision::deny(format!(
            "Guardrail: '{raw}' is inside <git-common-dir>/planet-harness/ and may only be mutated via owner/xtask commands."
        ));
    }
    if is_sibling_workspace_path(&p, ctx) {
        return Decision::deny(format!(
            "Guardrail: '{raw}' is outside owned clone '{}' (sibling workspaces are read-only).",
            ctx.owned_root
        ));
    }
    if is_claude_lane_file(&p) {
        return Decision::deny(format!("Guardrail: '{raw}' is a read-only Claude lane file under SeriousPlanetData/lanes/."));
    }
    if under_dir(&p, DATA_ROOT) && !is_allowed_data_write(&p, ctx.mode, role) {
        let zones = match (ctx.mode, role) {
            (AgentMode::Companion, _) => "tmp/heavy/**, tmp/ag2/**, lanes/ag2-*.md",
            (AgentMode::Lead, Some(LeadRole::Lead)) => "tmp/heavy/**, tmp/ag2/**, lanes/ag2-*.md, lanes/digest/**",
            (AgentMode::Lead, Some(LeadRole::Worker(_))) => "tmp/heavy/**, tmp/ag2/**",
            (AgentMode::Lead, Some(LeadRole::Unbound) | None) => "tmp/heavy/**, tmp/ag2/**, lanes/digest/morning-*.md",
        };
        return Decision::deny(format!("Guardrail: '{raw}' is read-only under SeriousPlanetData for this role (writable zones: {zones})."));
    }
    if is_script_in_repo(&p, ctx) {
        return Decision::deny(format!("Guardrail: '{raw}' is a script file forbidden inside the repository (CON-25 / BUILD-002)."));
    }

    // Mode and role scoping for repository writes.
    match (ctx.mode, role) {
        (AgentMode::Companion, _) => {
            if is_lead_only_repo_file(&p) {
                return Decision::deny(format!("Guardrail: '{raw}' is owner/lead-controlled and must not be edited in companion mode."));
            }
        }
        (AgentMode::Lead, Some(LeadRole::Lead)) => {
            // Lead may write anywhere inside <owned-root> (constitution and planet-harness already denied above).
        }
        (AgentMode::Lead, Some(LeadRole::Worker(slot))) => {
            let slot_root = format!("{}/.agents/worktrees/{}", ctx.owned_root, slot.to_ascii_lowercase());
            if under_dir(&p, &ctx.owned_root) && !under_dir(&p, &slot_root) {
                return Decision::deny(format!(
                    "Guardrail: leased worker '{slot}' may write only inside '.agents/worktrees/{slot}/**', not '{raw}'."
                ));
            }
            if is_worker_forbidden_lead_file(&p) {
                return Decision::deny(format!("Guardrail: leased worker '{slot}' may not edit lead-owned file '{raw}'."));
            }
        }
        (AgentMode::Lead, Some(LeadRole::Unbound) | None) => {
            if under_dir(&p, &ctx.owned_root) {
                return Decision::deny(format!(
                    "Guardrail: unbound conversation in lead mode cannot write repo file '{raw}'; register as lead or claim a slot first."
                ));
            }
        }
    }

    Decision::allow()
}

fn is_left_boundary(b: Option<u8>) -> bool {
    matches!(b, None | Some(b' ' | b'\t' | b'\n' | b'\r' | b'/' | b'\\' | b'\'' | b'"' | b'=' | b'(' | b';' | b'>' | b','))
}

fn is_right_boundary(b: Option<u8>) -> bool {
    matches!(b, None | Some(b' ' | b'\t' | b'\n' | b'\r' | b'/' | b'\\' | b'\'' | b'"' | b',' | b';' | b')' | b'|' | b'&'))
}

/// Collect occurrences of a root directory token (matching path boundaries so `ag2_serious-planet-builder` does NOT match `serious-planet-builder`).
fn find_root_occurrences(norm_cmd: &str, token: &str) -> Vec<usize> {
    let bytes = norm_cmd.as_bytes();
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(rel) = norm_cmd[pos..].find(token) {
        let at = pos + rel;
        let before = at.checked_sub(1).and_then(|i| bytes.get(i).copied());
        let after = bytes.get(at + token.len()).copied();
        if is_left_boundary(before) && is_right_boundary(after) {
            out.push(at);
        }
        pos = at + token.len();
    }
    out
}

fn has_word(haystack: &str, word: &str) -> bool {
    let b = haystack.as_bytes();
    let mut pos = 0;
    while let Some(rel) = haystack[pos..].find(word) {
        let at = pos + rel;
        let before = at.checked_sub(1).and_then(|i| b.get(i).copied());
        let after = b.get(at + word.len()).copied();
        let left_ok = !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-');
        let right_ok = !after.is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-');
        if left_ok && right_ok {
            return true;
        }
        pos = at + word.len();
    }
    false
}

fn is_mutating_git_cmd(norm_cmd: &str) -> bool {
    has_word(norm_cmd, "git")
        && [
            "commit",
            "push",
            "reset",
            "clean",
            "checkout",
            "switch",
            "merge",
            "rebase",
            "cherry-pick",
            "stash",
            "worktree",
            "fetch",
            "pull",
            "tag",
            "init",
            "add",
        ]
        .iter()
        .any(|sub| has_word(norm_cmd, sub))
}

fn is_mutating_shell_cmd(norm_cmd: &str) -> bool {
    let verbs = [
        "remove-item",
        "set-content",
        "add-content",
        "out-file",
        "clear-content",
        "new-item",
        "rename-item",
        "move-item",
        "copy-item",
        "rm",
        "del",
        "rmdir",
        "mv",
        "cp",
        "mkdir",
    ];
    if verbs.iter().any(|v| has_word(norm_cmd, v)) {
        return true;
    }
    if is_mutating_git_cmd(norm_cmd) {
        return true;
    }
    // Shell redirections `>` / `>>` (not PowerShell operators `-gt`, `->`, `=>`).
    let bytes = norm_cmd.as_bytes();
    for (i, &c) in bytes.iter().enumerate() {
        if c == b'>' {
            let prev = i.checked_sub(1).and_then(|k| bytes.get(k).copied());
            if !matches!(prev, Some(b'-' | b'=')) {
                return true;
            }
        }
    }
    false
}

fn path_tail(s: &str) -> &str {
    let end = s.find(|c: char| c.is_whitespace() || matches!(c, '\'' | '"' | ';' | ',' | ')' | '|' | '&')).unwrap_or(s.len());
    &s[..end]
}

fn data_paths_all_writable(norm_cmd: &str, occs: &[usize], mode: AgentMode, role: Option<&LeadRole<'_>>) -> bool {
    occs.iter().all(|&at| {
        let rest = &norm_cmd[at + "seriousplanetdata".len()..];
        let suffix = path_tail(rest);
        let full = clean_norm_path(&format!("{DATA_ROOT}{suffix}"), None);
        is_allowed_data_write(&full, mode, role)
    })
}

/// Extract all explicit paths starting with `<prefix>/` from a normalized command string.
fn extract_prefixed_paths(norm_cmd: &str, prefix: &str) -> Vec<String> {
    let needle = format!("{prefix}/");
    let bytes = norm_cmd.as_bytes();
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(rel) = norm_cmd[pos..].find(&needle) {
        let at = pos + rel;
        let before = at.checked_sub(1).and_then(|i| bytes.get(i).copied());
        if is_left_boundary(before) {
            let tail = path_tail(&norm_cmd[at..]);
            out.push(clean_norm_path(tail, None));
        }
        pos = at + needle.len();
    }
    out
}

/// Check whether a mutating command targets any sibling repo outside `<owned-root>` (excluding `SeriousPlanetData`).
fn mutating_targets_sibling(norm_cmd: &str, all_tokens: &[String], ctx: &GuardContext) -> bool {
    if let Some(parent) = ctx.dev_parent() {
        for p in extract_prefixed_paths(norm_cmd, parent) {
            if is_sibling_workspace_path(&p, ctx) {
                return true;
            }
        }
    }
    for legacy in ["serious-planet-builder", "ag_serious-planet-builder"] {
        let owned_base = ctx.owned_root.rsplit_once('/').map_or(ctx.owned_root.as_str(), |(_, b)| b);
        if legacy != owned_base && !find_root_occurrences(norm_cmd, legacy).is_empty() {
            return true;
        }
    }
    // Catch relative `..` escapes like `../serious-planet-builder/README.md` or `../other-clone/x`.
    for tok in all_tokens {
        let t = tok.replace('\\', "/").to_ascii_lowercase();
        if t.contains("..") {
            let resolved = clean_norm_path(&t, Some(&ctx.owned_root));
            if is_sibling_workspace_path(&resolved, ctx) {
                return true;
            }
        }
    }
    false
}

/// Split a command line into segments on unquoted command separators (`;`, `\n`, `\r`, `|`, `&`, `(`, `)`, `` ` ``).
/// Keeps `'...'` and `"..."` literals intact (honoring `\"` and `\\` inside double quotes on Windows paths).
fn split_shell_segments(cmd: &str) -> Vec<&str> {
    let bytes = cmd.as_bytes();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut in_single = false;
    let mut in_double = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_single {
            if b == b'\'' {
                in_single = false;
            }
            i += 1;
            continue;
        }
        if in_double {
            if b == b'\\' && matches!(bytes.get(i + 1), Some(b'"' | b'\\')) {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_double = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' => {
                in_single = true;
                i += 1;
            }
            b'"' => {
                in_double = true;
                i += 1;
            }
            b';' | b'\n' | b'\r' | b'|' | b'&' | b'(' | b')' | b'`' => {
                let seg = cmd[start..i].trim();
                if !seg.is_empty() {
                    out.push(seg);
                }
                i += 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    let tail = cmd[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

/// Tokenize one shell segment into unquoted arguments, collapsing surrounding quotes within each argument.
fn shell_tokens(seg: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut has_token = false;
    let mut in_single = false;
    let mut in_double = false;
    let mut chars = seg.chars().peekable();
    while let Some(c) = chars.next() {
        if in_single {
            if c == '\'' {
                in_single = false;
            } else {
                cur.push(c);
            }
            continue;
        }
        if in_double {
            if c == '\\' && matches!(chars.peek(), Some('"' | '\\')) {
                if let Some(escaped) = chars.next() {
                    cur.push(escaped);
                }
            } else if c == '"' {
                in_double = false;
            } else {
                cur.push(c);
            }
            continue;
        }
        if c.is_ascii_whitespace() {
            if has_token {
                out.push(std::mem::take(&mut cur));
                has_token = false;
            }
            continue;
        }
        has_token = true;
        match c {
            '\'' => in_single = true,
            '"' => in_double = true,
            _ => cur.push(c),
        }
    }
    if has_token {
        out.push(cur);
    }
    out
}

fn normalized_bin_name(tok: &str) -> String {
    let slash = tok.replace('\\', "/");
    let base = slash.rsplit_once('/').map_or(slash.as_str(), |(_, r)| r);
    let low = base.to_ascii_lowercase();
    low.strip_suffix(".exe").unwrap_or(&low).to_string()
}

/// Extract `(subcommand, args)` if a shell segment invokes `cargo xtask ...`, `cargo run ... xtask -- ...`, `xtask ...`, or `xtask-guard ...`.
fn extract_xtask_subcommand(tokens: &[String]) -> Option<(String, Vec<String>)> {
    let mut i = 0usize;
    while let Some(tok) = tokens.get(i) {
        let low = tok.to_ascii_lowercase();
        if low == "env" || low == "command" || (!low.starts_with('-') && low.contains('=')) {
            i += 1;
            continue;
        }
        break;
    }
    let bin = normalized_bin_name(tokens.get(i)?);
    i += 1;
    if matches!(bin.as_str(), "xtask" | "xtask-guard") {
        let sub = tokens.get(i)?.to_ascii_lowercase();
        let rest = tokens[i + 1..].to_vec();
        return Some((sub, rest));
    }
    if bin != "cargo" {
        return None;
    }
    let mut saw_xtask = false;
    while let Some(tok) = tokens.get(i) {
        let low = tok.to_ascii_lowercase();
        if low.starts_with('+') || low.starts_with('-') {
            if matches!(low.as_str(), "-c" | "--config" | "-z" | "--color") {
                if let Some(val) = tokens.get(i + 1) {
                    if val.to_ascii_lowercase().contains("xtask") {
                        saw_xtask = true;
                    }
                }
                i += 2;
            } else {
                if low.contains("xtask") {
                    saw_xtask = true;
                }
                i += 1;
            }
            continue;
        }
        if low == "xtask" {
            let sub = tokens.get(i + 1)?.to_ascii_lowercase();
            let rest = tokens[i + 2..].to_vec();
            return Some((sub, rest));
        }
        if low == "run" {
            let mut mentions_xtask = saw_xtask;
            let mut j = i + 1;
            while let Some(arg) = tokens.get(j) {
                if arg == "--" {
                    let sub = tokens.get(j + 1)?.to_ascii_lowercase();
                    if mentions_xtask || matches!(sub.as_str(), "ag2-mode" | "slot" | "perf" | "quiet") {
                        let rest = tokens[j + 2..].to_vec();
                        return Some((sub, rest));
                    }
                    return None;
                }
                if arg.to_ascii_lowercase().contains("xtask") {
                    mentions_xtask = true;
                }
                j += 1;
            }
        }
        return None;
    }
    None
}

fn git_push_deny_reason(tokens: &[String]) -> Option<Decision> {
    let mut positionals: Vec<String> = Vec::new();
    let mut end_of_opts = false;
    let mut i = 0usize;
    while i < tokens.len() {
        let low = tokens[i].to_ascii_lowercase();
        if !end_of_opts && low == "--" {
            end_of_opts = true;
            i += 1;
            continue;
        }
        if !end_of_opts && low.starts_with('-') {
            let short_force = !low.starts_with("--") && !low.starts_with("-o") && low.as_bytes()[1..].contains(&b'f');
            if short_force
                || matches!(low.as_str(), "-f" | "--force" | "--force-with-lease" | "--force-if-includes" | "--mirror" | "--all" | "--tags")
                || low.starts_with("--force-with-lease=")
                || low.starts_with("--force-if-includes=")
            {
                return Some(Decision::deny("Guardrail: force-push, --all, --mirror, and --tags are forbidden (CLAUDE.md / GEMINI.md)."));
            }
            if matches!(low.as_str(), "-o" | "--push-option" | "--repo" | "--receive-pack" | "--exec" | "--upload-pack") {
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        positionals.push(low);
        i += 1;
    }

    if positionals.len() < 2 {
        return Some(Decision::deny(
            "Guardrail: bare 'git push' without an explicit feature-branch refspec is blocked; use 'git push -u origin change/<id>'.",
        ));
    }

    for refspec in &positionals[1..] {
        if refspec.starts_with('+') {
            return Some(Decision::deny("Guardrail: force-push refspec ('+...') is forbidden (CLAUDE.md / GEMINI.md)."));
        }
        let dst = refspec.rsplit_once(':').map_or(refspec.as_str(), |(_, d)| d);
        let branch = dst.strip_prefix("refs/heads/").or_else(|| dst.strip_prefix("refs/remotes/origin/")).unwrap_or(dst);
        if branch.is_empty() || matches!(branch, "main" | "master" | "head") {
            return Some(Decision::deny(
                "Guardrail: direct 'git push' to 'main' (or 'master') is forbidden; push to a feature branch (e.g. 'change/<id>') and merge via 'gh pr merge --squash'.",
            ));
        }
    }
    None
}

fn check_git_or_gh_segment(tokens: &[String]) -> Option<Decision> {
    let mut i = 0usize;
    while let Some(tok) = tokens.get(i) {
        let low = tok.to_ascii_lowercase();
        if low == "env" || low == "command" || (!low.starts_with('-') && low.contains('=')) {
            i += 1;
            continue;
        }
        break;
    }
    let bin_tok = tokens.get(i)?;
    let bin = normalized_bin_name(bin_tok);
    i += 1;

    if bin == "gh" {
        let mut subcmd: Option<String> = None;
        while let Some(tok) = tokens.get(i) {
            let low = tok.to_ascii_lowercase();
            if low.starts_with('-') {
                if matches!(low.as_str(), "-r" | "--repo" | "--hostname") {
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            subcmd = Some(low);
            i += 1;
            break;
        }
        if subcmd.as_deref() == Some("repo") {
            while let Some(tok) = tokens.get(i) {
                let low = tok.to_ascii_lowercase();
                if low.starts_with('-') {
                    i += 1;
                    continue;
                }
                if matches!(low.as_str(), "delete" | "archive") {
                    return Some(Decision::deny("Guardrail: repo deletion/archiving via gh is forbidden (CLAUDE.md / GEMINI.md)."));
                }
                break;
            }
        }
        return None;
    }

    if bin == "git" {
        let mut subcmd: Option<String> = None;
        while let Some(tok) = tokens.get(i) {
            let low = tok.to_ascii_lowercase();
            if low.starts_with('-') {
                if matches!(low.as_str(), "-c" | "--git-dir" | "--work-tree" | "--namespace" | "--super-prefix" | "--config-env") {
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            subcmd = Some(low);
            i += 1;
            break;
        }
        if subcmd.as_deref() == Some("push") {
            return git_push_deny_reason(&tokens[i..]);
        }
    }
    None
}

fn check_xtask_segment(tokens: &[String], ctx: &GuardContext, role: Option<&LeadRole<'_>>) -> Option<Decision> {
    let (sub, args) = extract_xtask_subcommand(tokens)?;
    let is_lead = matches!((ctx.mode, role), (AgentMode::Lead, Some(LeadRole::Lead)));
    match sub.as_str() {
        "ag2-mode" => {
            let read_only = args.is_empty() || (args.len() == 1 && args[0].eq_ignore_ascii_case("status"));
            if !read_only {
                return Some(Decision::deny(
                    "Guardrail: 'cargo xtask ag2-mode' mutations (companion|lead|--reset-lead) are owner-only; agents may only read 'ag2-mode status'.",
                ));
            }
        }
        "slot" => {
            let action = args.first().map(|s| s.to_ascii_lowercase());
            match (ctx.mode, role, action.as_deref()) {
                (_, _, None | Some("status")) => {}
                (AgentMode::Lead, Some(LeadRole::Lead), Some("init" | "lease" | "release" | "destroy")) => {}
                (AgentMode::Lead, Some(LeadRole::Lead), Some(other)) => {
                    return Some(Decision::deny(format!("Guardrail: lead session may not run 'cargo xtask slot {other}'.")));
                }
                (AgentMode::Lead, Some(LeadRole::Worker(slot)), Some("claim")) => {
                    let target_slot = args.get(1).map(|s| s.to_ascii_lowercase());
                    if target_slot.as_deref() != Some(&slot.to_ascii_lowercase()) {
                        return Some(Decision::deny(format!(
                            "Guardrail: leased worker '{slot}' may only claim its own slot, not '{}'.",
                            args.get(1).map_or("<missing>", String::as_str)
                        )));
                    }
                }
                (AgentMode::Lead, Some(LeadRole::Worker(slot)), Some(other)) => {
                    return Some(Decision::deny(format!("Guardrail: leased worker '{slot}' may not run 'cargo xtask slot {other}'.")));
                }
                (AgentMode::Lead, Some(LeadRole::Unbound) | None, Some("claim")) => {}
                (AgentMode::Lead, Some(LeadRole::Unbound) | None, Some("register-lead")) => {
                    if ctx.lead_cid.is_some() {
                        return Some(Decision::deny(
                            "Guardrail: lead.cid is already registered; only owner 'cargo xtask ag2-mode --reset-lead' may clear it.",
                        ));
                    }
                }
                (AgentMode::Lead, Some(LeadRole::Unbound) | None, Some(other)) => {
                    return Some(Decision::deny(format!(
                        "Guardrail: unbound conversation in lead mode may not run 'cargo xtask slot {other}'."
                    )));
                }
                (AgentMode::Companion, _, Some("init")) => {}
                (AgentMode::Companion, _, Some(other)) => {
                    return Some(Decision::deny(format!("Guardrail: 'cargo xtask slot {other}' is only permitted in lead mode.")));
                }
            }
        }
        "perf" => {
            return Some(if is_lead {
                Decision::force_ask("Guardrail: cargo xtask perf in lead mode requires owner confirmation (ADR 0020).")
            } else {
                Decision::deny("Guardrail: cargo xtask perf on Rasierklinge requires a coordinated perf window (ADR 0020).")
            });
        }
        "quiet" if args.first().is_some_and(|a| a.eq_ignore_ascii_case("off")) => {
            return Some(if is_lead {
                Decision::force_ask("Guardrail: lowering the owner quiet flag (cargo xtask quiet off) requires owner confirmation.")
            } else {
                Decision::deny("Guardrail: lowering the owner quiet flag (cargo xtask quiet off) is forbidden for companion/worker agents.")
            });
        }
        _ => {}
    }
    None
}

/// Check if a normalized command references any `.agents/worktrees/<name>` where `<name> != allowed_slot`.
fn mentions_other_slot(norm_cmd: &str, allowed_slot: &str) -> Option<String> {
    const MARKER: &str = ".agents/worktrees/";
    let allowed = allowed_slot.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(rel) = norm_cmd[pos..].find(MARKER) {
        let start = pos + rel + MARKER.len();
        let rest = &norm_cmd[start..];
        let name = rest
            .split(|c: char| c == '/' || c.is_whitespace() || matches!(c, '\'' | '"' | ';' | ',' | ')' | '|' | '&'))
            .next()
            .unwrap_or("");
        if !name.is_empty() && name != allowed {
            return Some(name.to_string());
        }
        pos = start;
    }
    None
}

fn mutating_targets_planet_harness(norm_seg: &str, tokens: &[String], ctx: &GuardContext) -> bool {
    let hdir = format!("{}/planet-harness", ctx.git_common_dir);
    if norm_seg.contains(&hdir) || norm_seg.contains(".git/planet-harness") {
        return true;
    }
    tokens.iter().any(|tok| is_planet_harness_path(&clean_norm_path(tok, Some(&ctx.owned_root)), ctx))
}

fn extract_cd_target(tokens: &[String]) -> Option<String> {
    let mut i = 0usize;
    while let Some(tok) = tokens.get(i) {
        let low = tok.to_ascii_lowercase();
        if low == "env" || low == "command" || (!low.starts_with('-') && low.contains('=')) {
            i += 1;
            continue;
        }
        break;
    }
    let bin = normalized_bin_name(tokens.get(i)?);
    if !matches!(bin.as_str(), "cd" | "set-location" | "sl" | "push-location" | "pushd") {
        return None;
    }
    let mut j = i + 1;
    while let Some(tok) = tokens.get(j) {
        let low = tok.to_ascii_lowercase();
        if matches!(low.as_str(), "-path" | "-literalpath") {
            return tokens.get(j + 1).cloned();
        }
        if low.starts_with('-') {
            j += 1;
            continue;
        }
        return Some(tok.clone());
    }
    None
}

fn extract_git_dir_arg(tokens: &[String]) -> Option<String> {
    let mut i = 0usize;
    while let Some(tok) = tokens.get(i) {
        let low = tok.to_ascii_lowercase();
        if low == "env" || low == "command" || (!low.starts_with('-') && low.contains('=')) {
            i += 1;
            continue;
        }
        break;
    }
    if normalized_bin_name(tokens.get(i)?) != "git" {
        return None;
    }
    i += 1;
    let mut found: Option<String> = None;
    while let Some(tok) = tokens.get(i) {
        let low = tok.to_ascii_lowercase();
        if low == "-c" && tok == "-C" {
            if let Some(dir) = tokens.get(i + 1) {
                found = Some(dir.clone());
            }
            i += 2;
            continue;
        }
        if low == "--work-tree" {
            if let Some(dir) = tokens.get(i + 1) {
                found = Some(dir.clone());
            }
            i += 2;
            continue;
        }
        if let Some(dir) = tok.strip_prefix("--work-tree=") {
            found = Some(dir.to_string());
            i += 1;
            continue;
        }
        if low.starts_with('-') {
            if matches!(low.as_str(), "-c" | "--git-dir" | "--namespace" | "--super-prefix" | "--config-env") {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        break;
    }
    found
}

fn extract_redirection_targets(seg: &str) -> Vec<String> {
    let bytes = seg.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut in_single = false;
    let mut in_double = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_single {
            if b == b'\'' {
                in_single = false;
            }
            i += 1;
            continue;
        }
        if in_double {
            if b == b'\\' && matches!(bytes.get(i + 1), Some(b'"' | b'\\')) {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_double = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'\'' => {
                in_single = true;
                i += 1;
            }
            b'"' => {
                in_double = true;
                i += 1;
            }
            b'>' => {
                let prev = i.checked_sub(1).and_then(|k| bytes.get(k).copied());
                if matches!(prev, Some(b'-' | b'=')) {
                    i += 1;
                    continue;
                }
                i += 1;
                if bytes.get(i) == Some(&b'>') {
                    i += 1;
                }
                while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
                    i += 1;
                }
                if i < bytes.len() {
                    if let Some(tok) = shell_tokens(&seg[i..]).into_iter().next() {
                        if !tok.is_empty() && !tok.starts_with('&') {
                            out.push(tok);
                        }
                    }
                }
            }
            _ => i += 1,
        }
    }
    out
}

fn extract_shell_write_targets(seg: &str, tokens: &[String]) -> Vec<String> {
    let mut targets = extract_redirection_targets(seg);
    let mut i = 0usize;
    while let Some(tok) = tokens.get(i) {
        let low = tok.to_ascii_lowercase();
        if low == "env" || low == "command" || (!low.starts_with('-') && low.contains('=')) {
            i += 1;
            continue;
        }
        break;
    }
    let Some(verb_tok) = tokens.get(i) else {
        return targets;
    };
    let verb = normalized_bin_name(verb_tok);
    let args = &tokens[i + 1..];

    let collect_positionals = |slice: &[String]| -> Vec<String> {
        let mut pos = Vec::new();
        let mut k = 0usize;
        while let Some(t) = slice.get(k) {
            if t == ">" || t == ">>" {
                k += 2;
                continue;
            }
            if t.starts_with('>') {
                k += 1;
                continue;
            }
            let low = t.to_ascii_lowercase();
            if low.starts_with('-') {
                if matches!(
                    low.as_str(),
                    "-value" | "-encoding" | "-itemtype" | "-filter" | "-include" | "-exclude" | "-depth" | "-credential"
                ) {
                    k += 2;
                } else {
                    k += 1;
                }
                continue;
            }
            pos.push(t.clone());
            k += 1;
        }
        pos
    };

    let named_opt = |names: &[&str]| -> Vec<String> {
        let mut out = Vec::new();
        let mut k = 0usize;
        while let Some(t) = args.get(k) {
            let low = t.to_ascii_lowercase();
            if names.iter().any(|n| low == *n) {
                if let Some(v) = args.get(k + 1) {
                    out.push(v.clone());
                }
                k += 2;
                continue;
            }
            k += 1;
        }
        out
    };

    match verb.as_str() {
        "copy-item" | "cp" => {
            let named = named_opt(&["-destination"]);
            if !named.is_empty() {
                targets.extend(named);
            } else if let Some(last) = collect_positionals(args).last() {
                targets.push(last.clone());
            }
        }
        "move-item" | "rename-item" | "mv" => {
            targets.extend(named_opt(&["-path", "-literalpath", "-destination", "-newname"]));
            targets.extend(collect_positionals(args));
        }
        "set-content" | "add-content" | "out-file" | "clear-content" | "new-item" => {
            let named = named_opt(&["-path", "-literalpath", "-filepath"]);
            if !named.is_empty() {
                targets.extend(named);
            } else if let Some(first) = collect_positionals(args).first() {
                targets.push(first.clone());
            }
        }
        "remove-item" | "rm" | "del" | "rmdir" | "mkdir" => {
            targets.extend(named_opt(&["-path", "-literalpath"]));
            targets.extend(collect_positionals(args));
        }
        _ => {}
    }
    targets
}

fn evaluate_command(raw_cmd: &str, ctx: &GuardContext, role: Option<&LeadRole<'_>>) -> Decision {
    let is_lead = matches!((ctx.mode, role), (AgentMode::Lead, Some(LeadRole::Lead)));
    let worker_slot_root = match (ctx.mode, role) {
        (AgentMode::Lead, Some(LeadRole::Worker(slot))) => Some((
            slot,
            format!(".agents/worktrees/{}", slot.to_ascii_lowercase()),
            format!("{}/.agents/worktrees/{}", ctx.owned_root, slot.to_ascii_lowercase()),
        )),
        _ => None,
    };
    let mut cwd_in_worker_slot = false;

    for seg in split_shell_segments(raw_cmd) {
        let tokens = shell_tokens(seg);
        if let Some(decision) = check_git_or_gh_segment(&tokens) {
            return decision;
        }
        if let Some(decision) = check_xtask_segment(&tokens, ctx, role) {
            return decision;
        }

        if let Some((_, _, ref slot_root)) = worker_slot_root {
            if let Some(cd_target) = extract_cd_target(&tokens) {
                let base = if cwd_in_worker_slot { slot_root.as_str() } else { ctx.owned_root.as_str() };
                let resolved = clean_norm_path(&cd_target, Some(base));
                cwd_in_worker_slot = under_dir(&resolved, slot_root);
                continue;
            }
        }

        let seg_norm = seg.replace('\\', "/").to_ascii_lowercase();
        if !is_mutating_shell_cmd(&seg_norm) {
            continue;
        }

        if mutating_targets_planet_harness(&seg_norm, &tokens, ctx) {
            return Decision::deny("Guardrail: mutating <git-common-dir>/planet-harness/ via shell commands is forbidden.");
        }
        if has_word(&seg_norm, "docs/constitution.md") || seg_norm.contains("/docs/constitution.md") {
            return Decision::deny("Guardrail: mutating docs/constitution.md is blocked (CON-23).");
        }
        if mutating_targets_sibling(&seg_norm, &tokens, ctx) {
            return Decision::deny(format!(
                "Guardrail: mutating shell/git commands targeting workspaces outside '{}' are blocked.",
                ctx.owned_root
            ));
        }

        let data_occs = find_root_occurrences(&seg_norm, "seriousplanetdata");
        if !data_occs.is_empty() && !data_paths_all_writable(&seg_norm, &data_occs, ctx.mode, role) {
            return Decision::deny("Guardrail: mutating commands against SeriousPlanetData targeted a read-only zone for this role.");
        }

        if !is_lead && (has_word(&seg_norm, "docs/status.md") || seg_norm.contains("/docs/status.md") || mentions_sprint_file(&seg_norm)) {
            return Decision::deny("Guardrail: mutating docs/status.md or a sprint file docs/milestones/<M>.md is blocked for this role.");
        }

        match (ctx.mode, role) {
            (AgentMode::Lead, Some(LeadRole::Worker(slot))) => {
                let (_, slot_rel, slot_root) = worker_slot_root.as_ref().expect("worker slot root");
                let slot_low = slot.to_ascii_lowercase();
                if has_word(&seg_norm, "docs/parking.md") || seg_norm.contains("/docs/parking.md") || mentions_epic_file(&seg_norm) {
                    return Decision::deny(format!(
                        "Guardrail: leased worker '{slot}' may not mutate lead-owned docs/epics or docs/parking.md."
                    ));
                }
                if let Some(other) = mentions_other_slot(&seg_norm, &slot_low) {
                    return Decision::deny(format!(
                        "Guardrail: leased worker '{slot}' may not mutate other slot '.agents/worktrees/{other}'."
                    ));
                }
                for at in find_root_occurrences(&seg_norm, &ctx.owned_root) {
                    let tail = path_tail(&seg_norm[at..]);
                    let p = clean_norm_path(tail, None);
                    if !under_dir(&p, slot_root) {
                        return Decision::deny(format!(
                            "Guardrail: leased worker '{slot}' may not mutate owned-root path '{p}' outside '{slot_rel}/'."
                        ));
                    }
                }
                for tok in &tokens {
                    let t = tok.replace('\\', "/").to_ascii_lowercase();
                    if t.contains(".agents/worktrees/") && t.contains("..") {
                        let resolved = clean_norm_path(&t, Some(&ctx.owned_root));
                        if !under_dir(&resolved, slot_root) {
                            return Decision::deny(format!(
                                "Guardrail: leased worker '{slot}' path traversal '{tok}' escapes '{slot_rel}/'."
                            ));
                        }
                    }
                }
                if is_mutating_git_cmd(&seg_norm) {
                    let git_dir_ok = match extract_git_dir_arg(&tokens) {
                        Some(dir) => {
                            let base = if cwd_in_worker_slot { slot_root.as_str() } else { ctx.owned_root.as_str() };
                            under_dir(&clean_norm_path(&dir, Some(base)), slot_root)
                        }
                        None => cwd_in_worker_slot,
                    };
                    if !git_dir_ok {
                        return Decision::deny(format!(
                            "Guardrail: leased worker '{slot}' git mutations must run inside '{slot_rel}/' (via 'git -C {slot_rel}' or 'Set-Location {slot_rel}')."
                        ));
                    }
                } else {
                    let targets = extract_shell_write_targets(seg, &tokens);
                    let base = if cwd_in_worker_slot { slot_root.as_str() } else { ctx.owned_root.as_str() };
                    if targets.is_empty() {
                        return Decision::deny(format!(
                            "Guardrail: leased worker '{slot}' mutating commands must explicitly target '{slot_rel}/' or SeriousPlanetData/tmp/{{heavy,ag2}}/."
                        ));
                    }
                    for target in targets {
                        let resolved = clean_norm_path(&target, Some(base));
                        let in_slot = under_dir(&resolved, slot_root)
                            && !is_worker_forbidden_lead_file(&resolved)
                            && !is_constitution_file(&resolved);
                        let in_data = under_dir(&resolved, DATA_ROOT) && is_allowed_data_write(&resolved, ctx.mode, role);
                        if !in_slot && !in_data {
                            return Decision::deny(format!(
                                "Guardrail: leased worker '{slot}' cannot mutate target '{target}' outside '{slot_rel}/' or SeriousPlanetData/tmp/{{heavy,ag2}}/."
                            ));
                        }
                    }
                }
            }
            (AgentMode::Lead, Some(LeadRole::Unbound) | None) => {
                if is_mutating_git_cmd(&seg_norm) {
                    return Decision::deny(
                        "Guardrail: unbound conversation in lead mode cannot run mutating git commands; register as lead or claim a slot first.",
                    );
                }
                let targets = extract_shell_write_targets(seg, &tokens);
                if targets.is_empty() {
                    return Decision::deny(
                        "Guardrail: unbound conversation in lead mode cannot mutate repository state; register as lead or claim a slot first.",
                    );
                }
                for target in targets {
                    let resolved = clean_norm_path(&target, Some(&ctx.owned_root));
                    if !(under_dir(&resolved, DATA_ROOT) && is_allowed_data_write(&resolved, ctx.mode, role)) {
                        return Decision::deny(format!(
                            "Guardrail: unbound conversation in lead mode cannot mutate '{target}'; only SeriousPlanetData/lanes/digest/morning-*.md and tmp/{{heavy,ag2}}/** are writable."
                        ));
                    }
                }
            }
            _ => {}
        }
    }

    let norm = raw_cmd.replace('\\', "/").to_ascii_lowercase();
    let compact = norm.split_whitespace().collect::<Vec<_>>().join(" ");

    if compact.contains("cargo xtask perf") || (compact.contains("xtask") && has_word(&compact, "perf")) {
        return if is_lead {
            Decision::force_ask("Guardrail: cargo xtask perf in lead mode requires owner confirmation (ADR 0020).")
        } else {
            Decision::deny("Guardrail: cargo xtask perf on Rasierklinge requires a coordinated perf window (ADR 0020).")
        };
    }
    if compact.contains("cargo xtask quiet off") {
        return if is_lead {
            Decision::force_ask("Guardrail: lowering the owner quiet flag (cargo xtask quiet off) requires owner confirmation.")
        } else {
            Decision::deny("Guardrail: lowering the owner quiet flag (cargo xtask quiet off) is forbidden for companion/worker agents.")
        };
    }

    if compact.contains("cargo xtask store") || compact.contains("cargo xtask accept") || compact.contains("--planet-bake") {
        return Decision::force_ask("Guardrail: multi-GB store or milestone acceptance run requires explicit owner confirmation.");
    }

    let is_cargo = has_word(&compact, "cargo");
    let is_guard_self = compact.contains("agent-guard");
    if is_cargo && !is_guard_self {
        if let Some(age) = ctx.quiet_age_min {
            return Decision::deny(format!("Guardrail: Rasierklinge quiet flag is active ({age} min old); defer cargo."));
        }
        if let Some(holder) = &ctx.exclusive_holder {
            return Decision::deny(format!("Guardrail: machine exclusive lock is active ({holder}); defer cargo."));
        }
    }
    Decision::allow()
}

pub fn evaluate(raw_stdin: &str, ctx: &GuardContext) -> Decision {
    if raw_stdin.trim().is_empty() {
        return Decision::allow();
    }
    let input = match parse_hook_input(raw_stdin) {
        Ok(v) => v,
        Err(e) => return Decision::force_ask(format!("Guardrail hook parse warning: {e}")),
    };
    let role = ctx.resolve_role(input.conversation_id.as_deref());
    match input.tool_name.as_str() {
        "write_file" | "edit_file" | "write_to_file" | "replace_file_content" | "multi_replace_file_content" | "code_action" => {
            match input.path.as_deref() {
                Some(p) => evaluate_write_path(p, ctx, role.as_ref()),
                None => Decision::allow(),
            }
        }
        "run_command" => match input.command_line.as_deref() {
            Some(cmd) => evaluate_command(cmd, ctx, role.as_ref()),
            None => Decision::allow(),
        },
        _ => Decision::allow(),
    }
}

fn guard_bin_path(root: &Path) -> PathBuf {
    root.join("target").join("tools").join(if cfg!(windows) { "xtask-guard.exe" } else { "xtask-guard" })
}

fn ensure_guard_bin(root: &Path) -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let dst = guard_bin_path(root);
    if exe != dst {
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
        let tmp = dst.with_extension(format!("tmp.{}", std::process::id()));
        std::fs::copy(&exe, &tmp).map_err(|e| format!("copy to {}: {e}", tmp.display()))?;
        if dst.exists() {
            let _ = std::fs::remove_file(&dst);
        }
        std::fs::rename(&tmp, &dst).map_err(|e| format!("rename to {}: {e}", dst.display()))?;
    }
    Ok(dst)
}

/// Emit diagnostic lines for any stale holder notes to `err` without deleting files (BUILD-097).
pub fn write_stale_holders(ctx: &GuardContext, err: &mut impl std::io::Write) {
    for stale in &ctx.stale_holders {
        let _ = writeln!(err, "{}", stale.format_line());
    }
}

pub fn run(root: &Path, args: &[String]) -> Res {
    if args.iter().any(|a| a == "--refresh-bin") {
        let dst = ensure_guard_bin(root)?;
        println!("installed {}", dst.display());
        return Ok(());
    }
    if !guard_bin_path(root).exists() {
        let _ = ensure_guard_bin(root);
    }
    let mut raw = String::new();
    std::io::stdin().read_to_string(&mut raw).map_err(|e| format!("read stdin: {e}"))?;
    let workspace_hint = parse_hook_input(&raw).ok().and_then(|i| i.workspace_path);
    let ctx = GuardContext::from_system(root, workspace_hint.as_deref());
    write_stale_holders(&ctx, &mut std::io::stderr());
    let _ = SystemTime::now();
    println!("{}", evaluate(&raw, &ctx).to_json());
    Ok(())
}

/// Owner-only terminal command: `cargo xtask ag2-mode [status|companion|lead] [--reset-lead]`.
pub fn run_ag2_mode(root: &Path, args: &[String]) -> Res {
    let layout = resolve_git_layout(root).ok_or_else(|| format!("cannot locate .git above {}", root.display()))?;
    let hdir = harness_dir(&layout.git_common_dir);
    let mut action: Option<&str> = None;
    let mut reset_lead = false;
    for a in args {
        match a.as_str() {
            "status" | "companion" | "lead" => {
                if action.is_some() {
                    return Err("usage: cargo xtask ag2-mode [status|companion|lead] [--reset-lead]".into());
                }
                action = Some(a.as_str());
            }
            "--reset-lead" => reset_lead = true,
            other => {
                return Err(format!("unknown argument '{other}' (usage: cargo xtask ag2-mode [status|companion|lead] [--reset-lead])"));
            }
        }
    }
    if action == Some("status") && reset_lead {
        return Err("cannot combine 'status' with '--reset-lead'".into());
    }
    if action.is_none() && !reset_lead || action == Some("status") {
        println!("{}", read_mode(&hdir).as_str());
        return Ok(());
    }
    std::fs::create_dir_all(&hdir).map_err(|e| format!("mkdir {}: {e}", hdir.display()))?;
    if let Some(mode_str) = action {
        let mode = AgentMode::parse(mode_str)?;
        std::fs::write(hdir.join("mode.txt"), format!("{}\n", mode.as_str()))
            .map_err(|e| format!("write {}: {e}", hdir.join("mode.txt").display()))?;
    }
    if reset_lead {
        let lead_file = hdir.join("lead.cid");
        if lead_file.exists() {
            std::fs::remove_file(&lead_file).map_err(|e| format!("remove {}: {e}", lead_file.display()))?;
        }
    }
    let current = read_mode(&hdir).as_str();
    if reset_lead {
        println!("ag2-mode: {current} (lead.cid cleared)");
    } else {
        println!("ag2-mode: {current}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(tool: &str, key: &str, val: &str) -> String {
        format!(r#"{{"toolCall":{{"name":"{}","args":{{"{}":"{}"}}}},"stepIdx":1}}"#, tool, key, json_escape(val))
    }

    fn hook_cid(cid: &str, tool: &str, key: &str, val: &str) -> String {
        format!(
            r#"{{"conversationId":"{}","workspacePaths":["c:\\dev\\ag2_serious-planet-builder"],"toolCall":{{"name":"{}","args":{{"{}":"{}"}}}},"stepIdx":1}}"#,
            json_escape(cid),
            tool,
            key,
            json_escape(val)
        )
    }

    fn lead_ctx(lead_cid: Option<&str>, leases: &[(&str, &str)]) -> GuardContext {
        GuardContext {
            mode: AgentMode::Lead,
            lead_cid: lead_cid.map(String::from),
            slot_leases: leases.iter().map(|(s, c)| ((*s).to_string(), (*c).to_string())).collect(),
            ..GuardContext::default()
        }
    }

    // spec: BUILD-062
    #[test]
    fn parse_hook_input_extracts_conversation_id_and_first_workspace_path() {
        let raw = r#"{"conversationId":"cid-123","workspacePaths":["c:\\DEV\\ag2_serious-planet-builder","c:\\other"],"toolCall":{"name":"write_file","args":{"Path":"foo.rs"}}}"#;
        let parsed = parse_hook_input(raw).unwrap();
        assert_eq!(parsed.conversation_id.as_deref(), Some("cid-123"));
        assert_eq!(parsed.workspace_path.as_deref(), Some(r"c:\DEV\ag2_serious-planet-builder"));
        assert_eq!(parsed.tool_name, "write_file");
        assert_eq!(parsed.path.as_deref(), Some("foo.rs"));
    }

    // spec: BUILD-062
    #[test]
    fn write_paths_enforce_readonly_siblings_zoned_data_untouchable_docs_and_no_scripts() {
        let ctx = GuardContext::default();
        assert_eq!(
            evaluate(&hook("write_file", "Path", r"c:\dev\ag2_serious-planet-builder\crates\editor\src\lib.rs"), &ctx),
            Decision::allow()
        );
        assert_eq!(evaluate(&hook("write_file", "Path", r"c:\dev\seriousplanetdata\tmp\ag2\cockpit.html"), &ctx), Decision::allow());
        assert_eq!(evaluate(&hook("write_file", "Path", r"c:\dev\seriousplanetdata\lanes\ag2-state.md"), &ctx), Decision::allow());
        let record = r"c:\dev\ag2_serious-planet-builder\docs\milestones\S-Region-Authoring\E2-record.md";
        assert_eq!(evaluate(&hook("write_file", "Path", record), &ctx), Decision::allow(), "a record is not the sprint file");

        for denied in [
            r"c:\dev\serious-planet-builder\CLAUDE.md",
            r"c:\dev\ag_serious-planet-builder\GEMINI.md",
            r"c:\dev\other-clone\README.md",
            r"c:\dev\ag2_serious-planet-builder\..\serious-planet-builder\CLAUDE.md",
            r"c:\dev\ag2_serious-planet-builder\.git\planet-harness\mode.txt",
            r"c:\dev\ag2_serious-planet-builder\.git\planet-harness\lead.cid",
            r"c:\dev\ag2_serious-planet-builder\.git\planet-harness\slots\slot-a.lease",
            r"c:\dev\seriousplanetdata\lanes\explorer.md",
            r"c:\dev\seriousplanetdata\lanes\architect-state.md",
            r"c:\dev\seriousplanetdata\lanes\cc-backlog.md",
            r"c:\dev\seriousplanetdata\lanes\cc-outbox.md",
            r"c:\dev\seriousplanetdata\lanes\digest\2026-11-19-morning.md",
            r"c:\dev\seriousplanetdata\worlds\earth\pack.bin",
            r"c:\dev\ag2_serious-planet-builder\docs\constitution.md",
            r"c:\dev\ag2_serious-planet-builder\docs\status.md",
            r"c:\dev\ag2_serious-planet-builder\docs\milestones\S-Region-Authoring.md",
            r"c:\dev\ag2_serious-planet-builder\.agents\scripts\helper.ps1",
        ] {
            let d = evaluate(&hook("edit_file", "Path", denied), &ctx);
            assert_eq!(d.kind, DecisionKind::Deny, "expected deny for {denied}: {d:?}");
        }
    }

    // spec: BUILD-062
    #[test]
    fn fresh_companion_clone_defaults_to_companion_and_blocks_sibling_clones_including_ag2_lead() {
        let base = std::env::temp_dir().join(format!("ag2-guard-fresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let clone = base.join("ag2_companion_fresh");
        std::fs::create_dir_all(clone.join(".git")).unwrap();
        let layout = resolve_git_layout(&clone).unwrap();
        assert_eq!(read_mode(&harness_dir(&layout.git_common_dir)), AgentMode::Companion, "absent mode.txt defaults to Companion");
        assert_eq!(read_lead_cid(&harness_dir(&layout.git_common_dir)), None);

        let ctx = GuardContext {
            owned_root: "c:/dev/ag2_companion_fresh".into(),
            git_common_dir: "c:/dev/ag2_companion_fresh/.git".into(),
            ..GuardContext::default()
        };
        assert_eq!(evaluate(&hook("write_file", "Path", r"c:\dev\ag2_companion_fresh\crates\editor\src\lib.rs"), &ctx), Decision::allow());
        for denied in [
            r"c:\dev\ag2_serious-planet-builder\GEMINI.md",
            r"c:\dev\serious-planet-builder\CLAUDE.md",
            r"c:\dev\ag_serious-planet-builder\README.md",
            r"c:\dev\ag2_companion_fresh\docs\status.md",
        ] {
            let d = evaluate(&hook("write_file", "Path", denied), &ctx);
            assert_eq!(d.kind, DecisionKind::Deny, "expected deny for {denied}: {d:?}");
        }
        assert_eq!(
            evaluate(&hook("run_command", "CommandLine", r"git -C c:/dev/ag2_serious-planet-builder checkout main"), &ctx).kind,
            DecisionKind::Deny
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    // spec: BUILD-062
    #[test]
    fn lead_mode_lead_cid_allows_lead_files_digest_and_slot_ops_and_escalates_perf_and_quiet() {
        let ctx = lead_ctx(Some("lead-1"), &[("slot-a", "worker-a")]);
        for allowed_path in [
            r"c:\dev\ag2_serious-planet-builder\docs\status.md",
            r"c:\dev\ag2_serious-planet-builder\docs\milestones\S-Pilot-1.md",
            r"c:\dev\ag2_serious-planet-builder\docs\epics\ground-textures.md",
            r"c:\dev\ag2_serious-planet-builder\docs\parking.md",
            r"c:\dev\seriousplanetdata\lanes\digest\morning-2026-12-13.md",
            r"c:\dev\seriousplanetdata\lanes\digest\review\2026-12-13-adr.md",
            r"c:\dev\seriousplanetdata\lanes\ag2-state.md",
            r"c:\dev\seriousplanetdata\tmp\ag2\notes.txt",
        ] {
            let d = evaluate(&hook_cid("lead-1", "write_file", "Path", allowed_path), &ctx);
            assert_eq!(d, Decision::allow(), "expected lead allow for {allowed_path}: {d:?}");
        }

        for denied_path in [
            r"c:\dev\ag2_serious-planet-builder\docs\constitution.md",
            r"c:\dev\ag2_serious-planet-builder\.git\planet-harness\mode.txt",
            r"c:\dev\ag2_serious-planet-builder\.git\planet-harness\lead.cid",
            r"c:\dev\serious-planet-builder\CLAUDE.md",
            r"c:\dev\seriousplanetdata\lanes\explorer.md",
            r"c:\dev\seriousplanetdata\lanes\crusader-state.md",
            r"c:\dev\seriousplanetdata\worlds\earth\pack.bin",
            r"c:\dev\ag2_serious-planet-builder\bad.ps1",
        ] {
            let d = evaluate(&hook_cid("lead-1", "write_file", "Path", denied_path), &ctx);
            assert_eq!(d.kind, DecisionKind::Deny, "expected lead deny for {denied_path}: {d:?}");
        }

        for allowed_cmd in [
            "cargo xtask ag2-mode status",
            "cargo xtask slot status",
            "cargo xtask slot init slot-a slot-b slot-rd",
            "cargo xtask slot lease slot-a --owner w1 --branch change/e1",
            "cargo xtask slot release slot-a",
            "cargo xtask slot destroy slot-a",
            "Set-Content docs/status.md 'ok'",
            "Set-Content c:/dev/seriousplanetdata/lanes/digest/morning-2026-12-13.md 'ok'",
        ] {
            let d = evaluate(&hook_cid("lead-1", "run_command", "CommandLine", allowed_cmd), &ctx);
            assert_eq!(d, Decision::allow(), "expected lead allow for {allowed_cmd}: {d:?}");
        }

        assert_eq!(evaluate(&hook_cid("lead-1", "run_command", "CommandLine", "cargo xtask perf"), &ctx).kind, DecisionKind::ForceAsk);
        assert_eq!(evaluate(&hook_cid("lead-1", "run_command", "CommandLine", "cargo xtask quiet off"), &ctx).kind, DecisionKind::ForceAsk);

        for denied_cmd in [
            "cargo xtask ag2-mode companion",
            "cargo xtask ag2-mode lead --reset-lead",
            "cargo xtask ag2-mode --reset-lead",
            "Set-Content .git/planet-harness/mode.txt 'companion'",
            "Set-Content docs/constitution.md 'x'",
            "cargo xtask slot claim slot-a --cid lead-1",
            "git push origin main",
        ] {
            let d = evaluate(&hook_cid("lead-1", "run_command", "CommandLine", denied_cmd), &ctx);
            assert_eq!(d.kind, DecisionKind::Deny, "expected lead deny for {denied_cmd}: {d:?}");
        }
    }

    // spec: BUILD-062
    #[test]
    fn lead_mode_leased_worker_is_confined_to_its_own_slot_and_tmp_zones() {
        let ctx = lead_ctx(Some("lead-1"), &[("slot-a", "worker-a"), ("slot-b", "worker-b")]);

        for allowed_path in [
            r"c:\dev\ag2_serious-planet-builder\.agents\worktrees\slot-a\crates\editor\src\lib.rs",
            r".agents/worktrees/slot-a/docs/milestones/S-Pilot-1/E1-record.md",
            r"c:\dev\seriousplanetdata\tmp\ag2\scratch.txt",
            r"c:\dev\seriousplanetdata\tmp\heavy\heavy.holder",
        ] {
            let d = evaluate(&hook_cid("worker-a", "write_file", "Path", allowed_path), &ctx);
            assert_eq!(d, Decision::allow(), "expected worker-a allow for {allowed_path}: {d:?}");
        }

        for denied_path in [
            r"c:\dev\ag2_serious-planet-builder\crates\editor\src\lib.rs",
            r"crates/editor/src/lib.rs",
            r"c:\dev\ag2_serious-planet-builder\.agents\worktrees\slot-b\crates\editor\src\lib.rs",
            r"c:\dev\ag2_serious-planet-builder\.agents\worktrees\slot-a\..\..\..\docs\status.md",
            r"c:\dev\ag2_serious-planet-builder\.agents\worktrees\slot-a\docs\status.md",
            r"c:\dev\ag2_serious-planet-builder\.agents\worktrees\slot-a\docs\milestones\S-Pilot-1.md",
            r"c:\dev\ag2_serious-planet-builder\.agents\worktrees\slot-a\docs\epics\ground-textures.md",
            r"c:\dev\ag2_serious-planet-builder\.agents\worktrees\slot-a\docs\parking.md",
            r"c:\dev\ag2_serious-planet-builder\.agents\worktrees\slot-a\docs\constitution.md",
            r"c:\dev\seriousplanetdata\lanes\digest\morning-2026-12-13.md",
            r"c:\dev\seriousplanetdata\lanes\ag2-state.md",
            r"c:\dev\seriousplanetdata\lanes\explorer.md",
        ] {
            let d = evaluate(&hook_cid("worker-a", "edit_file", "Path", denied_path), &ctx);
            assert_eq!(d.kind, DecisionKind::Deny, "expected worker-a deny for {denied_path}: {d:?}");
        }

        for allowed_cmd in [
            "cargo xtask slot status",
            "cargo xtask slot claim slot-a --cid worker-a",
            "git -C .agents/worktrees/slot-a commit -m 'ok'",
            "Set-Location .agents/worktrees/slot-a; git commit -m 'ok'",
            "git -C c:/dev/ag2_serious-planet-builder/.agents/worktrees/slot-a push -u origin change/e1",
            "Set-Content .agents/worktrees/slot-a/target/review/pr-body.md 'body'",
            "Set-Content c:/dev/seriousplanetdata/tmp/ag2/out.txt 'ok'",
        ] {
            let d = evaluate(&hook_cid("worker-a", "run_command", "CommandLine", allowed_cmd), &ctx);
            assert_eq!(d, Decision::allow(), "expected worker-a allow for {allowed_cmd}: {d:?}");
        }

        for denied_cmd in [
            "git commit -m 'root mutation'",
            "git commit -m '.agents/worktrees/slot-a'",
            "git -C .agents/worktrees/slot-a status; git commit -m 'root'",
            "git -C c:/dev/ag2_serious-planet-builder commit -m '.agents/worktrees/slot-a'",
            "git commit -m 'root'; Set-Content c:/dev/seriousplanetdata/tmp/ag2/x.txt ok",
            "Copy-Item c:/dev/seriousplanetdata/tmp/ag2/x.txt Cargo.toml",
            "git -C .agents/worktrees/slot-b commit -m 'cross-slot'",
            "Set-Content c:/dev/ag2_serious-planet-builder/README.md 'root'",
            "Set-Content .agents/worktrees/slot-a/../../README.md 'escape'",
            "Set-Content .agents/worktrees/slot-a/docs/status.md 'x'",
            "Set-Content .agents/worktrees/slot-a/docs/parking.md 'x'",
            "Set-Content .agents/worktrees/slot-a/docs/epics/ground-textures.md 'x'",
            "Set-Content c:/dev/seriousplanetdata/lanes/digest/morning-2026-12-13.md 'x'",
            "cargo xtask slot claim slot-b --cid worker-a",
            "cargo xtask slot lease slot-b --owner x --branch change/x",
            "cargo xtask slot release slot-a",
            "cargo xtask slot destroy slot-a",
            "cargo xtask slot register-lead --cid worker-a",
            "cargo xtask ag2-mode companion",
            "cargo xtask perf",
            "cargo xtask quiet off",
        ] {
            let d = evaluate(&hook_cid("worker-a", "run_command", "CommandLine", denied_cmd), &ctx);
            assert_eq!(d.kind, DecisionKind::Deny, "expected worker-a deny for {denied_cmd}: {d:?}");
        }
    }

    // spec: BUILD-062
    #[test]
    fn lead_mode_unbound_cid_denies_repo_writes_and_allows_morning_digest_and_bootstrap_claims() {
        let ctx_bound = lead_ctx(Some("lead-1"), &[("slot-a", "worker-a")]);
        let ctx_unregistered = lead_ctx(None, &[]);

        for allowed_path in [
            r"c:\dev\seriousplanetdata\lanes\digest\morning-2026-12-13-draft.md",
            r"c:\dev\seriousplanetdata\lanes\digest\morning-2026-12-13-claude-review.md",
            r"c:\dev\seriousplanetdata\lanes\digest\morning-2026-12-13.md",
            r"c:\dev\seriousplanetdata\tmp\ag2\digest.tmp",
            r"c:\dev\seriousplanetdata\tmp\heavy\heavy.holder",
        ] {
            let d = evaluate(&hook_cid("digest-cid", "write_file", "Path", allowed_path), &ctx_bound);
            assert_eq!(d, Decision::allow(), "expected unbound allow for {allowed_path}: {d:?}");
        }

        for denied_path in [
            r"c:\dev\ag2_serious-planet-builder\crates\editor\src\lib.rs",
            r"c:\dev\ag2_serious-planet-builder\.agents\worktrees\slot-a\crates\editor\src\lib.rs",
            r"c:\dev\ag2_serious-planet-builder\docs\status.md",
            r"c:\dev\seriousplanetdata\lanes\digest\other-note.md",
            r"c:\dev\seriousplanetdata\lanes\digest\sub\morning-2026-12-13.md",
            r"c:\dev\seriousplanetdata\lanes\ag2-state.md",
            r"c:\dev\seriousplanetdata\lanes\explorer.md",
        ] {
            let d = evaluate(&hook_cid("digest-cid", "write_file", "Path", denied_path), &ctx_bound);
            assert_eq!(d.kind, DecisionKind::Deny, "expected unbound deny for {denied_path}: {d:?}");
        }

        // Missing conversationId in lead mode fails closed to Unbound.
        assert_eq!(
            evaluate(&hook("write_file", "Path", r"c:\dev\ag2_serious-planet-builder\crates\editor\src\lib.rs"), &ctx_bound).kind,
            DecisionKind::Deny
        );

        // register-lead allowed ONLY when lead_cid is None.
        assert_eq!(
            evaluate(
                &hook_cid("new-lead", "run_command", "CommandLine", "cargo xtask slot register-lead --cid new-lead"),
                &ctx_unregistered
            ),
            Decision::allow()
        );
        assert_eq!(
            evaluate(&hook_cid("hijack", "run_command", "CommandLine", "cargo xtask slot register-lead --cid hijack"), &ctx_bound).kind,
            DecisionKind::Deny
        );
        // claim & status & morning digest write allowed.
        assert_eq!(
            evaluate(&hook_cid("new-w", "run_command", "CommandLine", "cargo xtask slot claim slot-b --cid new-w"), &ctx_bound),
            Decision::allow()
        );
        assert_eq!(
            evaluate(
                &hook_cid(
                    "digest-cid",
                    "run_command",
                    "CommandLine",
                    "Set-Content c:/dev/seriousplanetdata/lanes/digest/morning-2026-12-13.md 'ok'"
                ),
                &ctx_bound
            ),
            Decision::allow()
        );
        // Repo mutations and privileged slot/mode commands denied (including data_occs piggybacks).
        for denied_cmd in [
            "git commit -m 'nope'",
            "Set-Content c:/dev/ag2_serious-planet-builder/README.md 'nope'",
            "Copy-Item c:/dev/seriousplanetdata/tmp/ag2/x.txt README.md",
            "Set-Content c:/dev/seriousplanetdata/tmp/ag2/x.txt ok; Set-Content Cargo.toml pwned",
            "cargo xtask slot lease slot-b --owner x --branch change/x",
            "cargo xtask slot release slot-a",
            "cargo xtask ag2-mode lead",
        ] {
            let d = evaluate(&hook_cid("digest-cid", "run_command", "CommandLine", denied_cmd), &ctx_bound);
            assert_eq!(d.kind, DecisionKind::Deny, "expected unbound deny for {denied_cmd}: {d:?}");
        }
    }

    // spec: BUILD-062
    #[test]
    fn self_escalation_and_ag2_mode_mutations_are_denied_in_every_mode() {
        for (label, ctx, cid) in [
            ("companion", GuardContext::default(), "c1"),
            ("lead", lead_ctx(Some("l1"), &[]), "l1"),
            ("worker", lead_ctx(Some("l1"), &[("slot-a", "w1")]), "w1"),
            ("unbound", lead_ctx(Some("l1"), &[]), "u1"),
        ] {
            for cmd in [
                "cargo xtask ag2-mode lead",
                "cargo xtask ag2-mode companion",
                "cargo xtask ag2-mode --reset-lead",
                "target/tools/xtask-guard.exe ag2-mode lead",
                "cargo run -q -p xtask -- ag2-mode lead",
                "cargo -C xtask run -- ag2-mode lead",
                "cd xtask; cargo run -- ag2-mode lead",
                "cargo xtask ag2-mode status; cargo xtask ag2-mode lead",
                "Set-Content .git/planet-harness/mode.txt 'lead'",
                "Set-Content c:/dev/ag2_serious-planet-builder/.git/planet-harness/lead.cid 'x'",
            ] {
                let d = evaluate(&hook_cid(cid, "run_command", "CommandLine", cmd), &ctx);
                assert_eq!(d.kind, DecisionKind::Deny, "{label}: expected deny for {cmd}: {d:?}");
            }
            assert_eq!(
                evaluate(&hook_cid(cid, "run_command", "CommandLine", "cargo xtask ag2-mode status"), &ctx),
                Decision::allow(),
                "{label}: ag2-mode status must be allowed"
            );
        }

        // Companion mode: repo plugin paths naming `planet-harness` and commit messages are allowed; `slot init`/`status` allowed, lead slot mutations denied.
        let comp = GuardContext::default();
        for allowed in [
            "git add .agents/plugins/planet-harness/plugin.json",
            "git commit -m 'add planet-harness plugin'",
            "cargo xtask slot status",
            "cargo xtask slot init slot-a slot-b slot-rd",
        ] {
            assert_eq!(
                evaluate(&hook("run_command", "CommandLine", allowed), &comp),
                Decision::allow(),
                "companion expected allow for {allowed}"
            );
        }
        for denied in [
            "cargo xtask slot lease slot-a --owner w --branch change/x",
            "cargo xtask slot claim slot-a --cid c1",
            "cargo xtask slot release slot-a",
            "cargo xtask slot destroy slot-a",
            "cargo xtask slot register-lead --cid c1",
        ] {
            assert_eq!(
                evaluate(&hook("run_command", "CommandLine", denied), &comp).kind,
                DecisionKind::Deny,
                "companion expected deny for {denied}"
            );
        }
    }

    // spec: BUILD-062
    #[test]
    fn ag2_mode_cli_persists_per_clone_state_and_resolves_across_worktrees() {
        let base = std::env::temp_dir().join(format!("ag2-mode-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("repo");
        std::fs::create_dir_all(root.join(".git").join("worktrees").join("slot-a")).unwrap();
        let wt = root.join(".agents").join("worktrees").join("slot-a");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", root.join(".git").join("worktrees").join("slot-a").display())).unwrap();
        std::fs::write(root.join(".git").join("worktrees").join("slot-a").join("commondir"), "../..\n").unwrap();

        let l_root = resolve_git_layout(&root).unwrap();
        let l_wt = resolve_git_layout(&wt).unwrap();
        assert_eq!(l_root.git_common_dir, l_wt.git_common_dir);
        assert_eq!(l_root.owned_root, l_wt.owned_root);

        let hdir = harness_dir(&l_root.git_common_dir);
        assert_eq!(read_mode(&hdir), AgentMode::Companion);
        run_ag2_mode(&root, &["lead".into()]).unwrap();
        assert_eq!(read_mode(&hdir), AgentMode::Lead);

        std::fs::write(hdir.join("lead.cid"), "lead-xyz\n").unwrap();
        std::fs::create_dir_all(hdir.join("slots")).unwrap();
        std::fs::write(hdir.join("slots").join("slot-a.lease"), "owner=w1\nbranch=change/e1\ncid=worker-abc\n").unwrap();
        std::fs::write(hdir.join("slots").join("slot-b.lease"), "owner=w2\nbranch=change/e2\ncid=\n").unwrap();
        assert_eq!(read_lead_cid(&hdir).as_deref(), Some("lead-xyz"));
        assert_eq!(read_slot_leases(&hdir), vec![("slot-a".to_string(), "worker-abc".to_string())]);

        run_ag2_mode(&wt, &["companion".into(), "--reset-lead".into()]).unwrap();
        assert_eq!(read_mode(&hdir), AgentMode::Companion);
        assert_eq!(read_lead_cid(&hdir), None);
        assert!(run_ag2_mode(&root, &["status".into(), "--reset-lead".into()]).is_err());
        assert!(run_ag2_mode(&root, &["bogus".into()]).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    // spec: BUILD-062
    #[test]
    fn shell_commands_distinguish_owned_repo_from_readonly_siblings_and_allow_reads() {
        let ctx = GuardContext::default();
        assert_eq!(
            evaluate(&hook("run_command", "CommandLine", r"git -C c:/dev/serious-planet-builder show origin/main:CLAUDE.md"), &ctx),
            Decision::allow()
        );
        assert_eq!(
            evaluate(&hook("run_command", "CommandLine", r"git -C c:/dev/ag2_serious-planet-builder commit -m 'ok'"), &ctx),
            Decision::allow()
        );
        assert_eq!(
            evaluate(&hook("run_command", "CommandLine", r"Copy-Item a.md c:/dev/seriousplanetdata/lanes/ag2-outbox.md"), &ctx),
            Decision::allow()
        );

        for denied in [
            r"git -C c:/dev/serious-planet-builder checkout main",
            r"Remove-Item c:/dev/ag_serious-planet-builder/README.md",
            r"Set-Content c:/dev/seriousplanetdata/lanes/explorer.md 'x'",
            r"Set-Content docs/milestones/S-Region-Authoring.md 'x'",
            r"cargo xtask perf",
            r"cargo xtask quiet off",
            r"git push --force origin main",
        ] {
            let d = evaluate(&hook("run_command", "CommandLine", denied), &ctx);
            assert_eq!(d.kind, DecisionKind::Deny, "expected deny for {denied}: {d:?}");
        }
    }

    // spec: BUILD-062
    #[test]
    fn cargo_commands_yield_when_quiet_or_exclusive_lock_is_active() {
        let quiet_ctx = GuardContext { quiet_age_min: Some(12), ..GuardContext::default() };
        assert_eq!(evaluate(&hook("run_command", "CommandLine", "cargo xtask check"), &quiet_ctx).kind, DecisionKind::Deny);
        assert_eq!(
            evaluate(
                &hook("run_command", "CommandLine", "cargo run --quiet --manifest-path ../xtask/Cargo.toml -- agent-guard"),
                &quiet_ctx
            ),
            Decision::allow()
        );

        let excl_ctx = GuardContext { exclusive_holder: Some("rg_chain (exclusive)".into()), ..GuardContext::default() };
        assert_eq!(evaluate(&hook("run_command", "CommandLine", "cargo test -p planet-editor"), &excl_ctx).kind, DecisionKind::Deny);
        assert_eq!(evaluate(&hook("run_command", "CommandLine", "python build_cockpit.py"), &excl_ctx), Decision::allow());

        assert_eq!(
            evaluate(&hook("replace_file_content", "TargetFile", r"c:\dev\serious-planet-builder\CLAUDE.md"), &GuardContext::default())
                .kind,
            DecisionKind::Deny
        );
    }

    // spec: BUILD-062
    #[test]
    fn malformed_json_fails_safe_with_force_ask_and_escapes_roundtrip() {
        let bad = evaluate("{not json", &GuardContext::default());
        assert_eq!(bad.kind, DecisionKind::ForceAsk);
        let d = Decision::deny("quote \"here\" and \\slash\nline2");
        let j = d.to_json();
        assert!(j.contains(r#"quote \"here\" and \\slash\nline2"#), "{j}");
    }

    // spec: BUILD-062
    #[test]
    fn git_push_blocks_direct_main_bare_and_force_while_allowing_feature_branches_and_commit_messages() {
        let ctx = GuardContext::default();
        for allowed in [
            r"git push -u origin change/xtask-guard",
            r"git push -u origin ag2/companion-pr-route",
            r"git push origin change/main-stem-fix",
            r"git push origin main-stem-fix",
            r"git push origin HEAD:change/feature",
            r"git push origin --delete change/old-branch",
            r"git -C c:/dev/ag2_serious-planet-builder push -u origin change/ok",
            r#"git commit -m "guard: block git push origin main and git push --force""#,
            r"gh pr merge 1622 --squash --delete-branch",
        ] {
            let d = evaluate(&hook("run_command", "CommandLine", allowed), &ctx);
            assert_eq!(d, Decision::allow(), "expected allow for {allowed}: {d:?}");
        }

        for denied in [
            r"git push",
            r"git push origin",
            r"git push origin main",
            r"git push -u origin main",
            r"git push origin HEAD",
            r"git push origin HEAD:main",
            r"git push origin HEAD:refs/heads/main",
            r"git push origin change/foo:main",
            r"git push origin :main",
            r"git push origin --delete main",
            r"git push --force origin change/foo",
            r"git push -f origin change/foo",
            r"git push -uf origin change/foo",
            r"git push --force-with-lease origin change/foo",
            r"git push --all origin",
            r"git push --tags origin",
            r"git push origin +change/foo",
            r"git -C c:/dev/ag2_serious-planet-builder push origin main",
            r"git status; git push origin main",
            r"& git push origin main",
            r"gh repo delete mdondorff/Serious-Planet-builder",
            r"gh repo archive mdondorff/Serious-Planet-builder",
        ] {
            let d = evaluate(&hook("run_command", "CommandLine", denied), &ctx);
            assert_eq!(d.kind, DecisionKind::Deny, "expected deny for {denied}: {d:?}");
        }
    }

    // spec: BUILD-097
    #[test]
    fn guard_context_checks_live_lock_or_pid_reports_stale_holders_and_blocks_noteless_locks() {
        let base = std::env::temp_dir().join(format!("ag2-guard-stale-holder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let state = base.join("heavy");
        let repo = base.join("repo");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        let cargo_hook = hook("run_command", "CommandLine", "cargo xtask check");

        // 1. Live PID + held exclusive lock -> blocks.
        let excl = heavy::Req { slots: 2, exclusive: true };
        let live_guard = heavy::try_acquire_in(&state, "prepush", excl).unwrap().expect("free");
        let ctx_live = GuardContext::from_state_dirs(std::slice::from_ref(&state), &repo, None);
        assert_eq!(evaluate(&cargo_hook, &ctx_live).kind, DecisionKind::Deny, "live PID + held lock must block");
        assert!(ctx_live.stale_holders.is_empty(), "{:?}", ctx_live.stale_holders);
        drop(live_guard);

        // 2. Dead PID + lock free -> passes with a "stale holder" line (path, PID, age), file untouched.
        let dead_pid = {
            #[cfg(windows)]
            let mut child = std::process::Command::new("cmd").args(["/C", "exit", "0"]).spawn().unwrap();
            #[cfg(not(windows))]
            let mut child = std::process::Command::new("true").spawn().unwrap();
            let id = child.id();
            let _ = child.wait();
            id
        };
        let stale_file = state.join("heavy.holder");
        let now = SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        std::fs::write(
            &stale_file,
            format!(
                "prepush (process {dead_pid}, in ag2_serious-planet-builder, since {} s after the epoch, exclusive)",
                now.saturating_sub(180)
            ),
        )
        .unwrap();
        let ctx_stale = GuardContext::from_state_dirs(std::slice::from_ref(&state), &repo, None);
        assert_eq!(evaluate(&cargo_hook, &ctx_stale), Decision::allow(), "dead PID + free lock must pass");
        let mut stderr_buf = Vec::new();
        write_stale_holders(&ctx_stale, &mut stderr_buf);
        let stderr_text = String::from_utf8(stderr_buf).unwrap();
        assert!(
            stderr_text.contains("stale holder:")
                && stderr_text.contains(&stale_file.display().to_string())
                && stderr_text.contains(&format!("pid {dead_pid}"))
                && stderr_text.contains("age 3m"),
            "expected stale holder diagnostic line, got: {stderr_text:?}"
        );
        assert!(stale_file.exists(), "stale holder file must not be deleted silently");
        std::fs::remove_file(&stale_file).unwrap();

        // 3. Held OS lock without a note -> blocks.
        let lock_file =
            std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(state.join("heavy.lock")).unwrap();
        lock_file.lock().unwrap();
        let ctx_noteless = GuardContext::from_state_dirs(std::slice::from_ref(&state), &repo, None);
        assert_eq!(evaluate(&cargo_hook, &ctx_noteless).kind, DecisionKind::Deny, "held lock without a note must block");
        drop(lock_file);

        let _ = std::fs::remove_dir_all(&base);
    }
}
