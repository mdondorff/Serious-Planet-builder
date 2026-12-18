//! Loading the look file for a run (LOOK-005, ADR 0042 point 6): `--look F`, else the file beside `--world` (`<stem>.look.toml`),
//! else the Earth defaults. The look is presentation data outside the world definition and every cache key, so a run loads it
//! after the options are checked and before any world is built or device opened, and a bad file stops the run with the path, the
//! key and the value. The viewer and the test harness take a body's parameters from [`LookSet::params`] when they build a plan
//! (`LitPlan::fixed_with` / `adaptive_with`); nothing generated depends on it.

use crate::Options;
use planet_frame::look::file::{parse_look, sibling_file_name, LookFile, LookParams};
use planet_world_def::BodyId;
use std::path::{Path, PathBuf};

/// Where a run's look came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LookSource {
    /// No file: every body is the Earth default.
    Defaults,
    /// `--look F`.
    Explicit(PathBuf),
    /// `<stem>.look.toml` beside the `--world` file.
    BesideWorld(PathBuf),
}

/// The loaded look of a run.
#[derive(Clone, Debug, PartialEq)]
pub struct LookSet {
    file: LookFile,
    source: LookSource,
}

impl LookSet {
    /// The Earth defaults for every body.
    pub fn defaults() -> LookSet {
        LookSet { file: LookFile::empty(), source: LookSource::Defaults }
    }

    pub fn source(&self) -> &LookSource {
        &self.source
    }

    /// The look of a body: its entry in the file, else the Earth default.
    pub fn params(&self, body: BodyId) -> LookParams {
        self.file.body(body)
    }

    pub fn file(&self) -> &LookFile {
        &self.file
    }

    /// The line a run prints when it uses a file; `None` for the defaults (nothing is printed, so default runs print what they
    /// always did).
    pub fn describe(&self) -> Option<String> {
        let (how, path) = match &self.source {
            LookSource::Defaults => return None,
            LookSource::Explicit(p) => ("--look", p),
            LookSource::BesideWorld(p) => ("beside the world", p),
        };
        let bodies: Vec<String> = self.file.bodies().map(|(b, _)| b.0.to_string()).collect();
        let entries =
            if bodies.is_empty() { "no body entries, Earth defaults".to_string() } else { format!("bodies {}", bodies.join(", ")) };
        Some(format!("look: {} ({how}; schema {}; {entries})", path.display(), planet_frame::look::file::SCHEMA_VERSION))
    }
}

/// The look file that sits beside a definition file: `<dir>/<stem>.look.toml`.
pub fn beside_world(world: &Path) -> PathBuf {
    let stem = world.file_stem().map_or_else(|| "world".to_string(), |s| s.to_string_lossy().into_owned());
    world.with_file_name(sibling_file_name(&stem))
}

fn read(path: &Path) -> Result<LookFile, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("reading look file {}: {e}", path.display()))?;
    parse_look(&text).map_err(|e| format!("look file {}: {e}", path.display()))
}

/// Resolve and load the look of a run. An explicit `--look` that cannot be read is an error; a sibling file that does not exist is
/// simply absent; one that exists and is bad is an error.
pub fn load(o: &Options) -> Result<LookSet, String> {
    if let Some(p) = &o.look {
        return Ok(LookSet { file: read(p)?, source: LookSource::Explicit(p.clone()) });
    }
    if let Some(w) = &o.world {
        let p = beside_world(w);
        if p.is_file() {
            return Ok(LookSet { file: read(&p)?, source: LookSource::BesideWorld(p) });
        }
    }
    Ok(LookSet::defaults())
}

/// Why the lit path cannot have the atmosphere with this look on a body of this radius, or `None` when it can: the one decision the start
/// and every look reload take (LOOK-014, VIEW-007).
pub fn atmosphere_fit(look: &LookParams, radius_m: f64) -> Option<String> {
    planet_frame::viewer::viewer_lit_plan(look, radius_m, 0.0, true, true).err()
}

/// The frame-clock period of the watcher's stat (LOOK-014).
pub const LOOK_POLL_MS: u64 = 250;

/// What a stat tells of the look file: its modification time and length (LOOK-014).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    modified: Option<std::time::SystemTime>,
    len: u64,
}

/// What the watcher found at a poll.
#[derive(Clone, Debug, PartialEq)]
pub enum Reload {
    /// The file changed and is good: the new look, and the file's modification time (the start of the edit-to-frame time).
    Loaded { set: LookSet, modified: Option<std::time::SystemTime> },
    /// The file changed and cannot be used: the text to show (path, full key, value); the look stays.
    Refused(String),
}

/// How much work the watcher did, for the tests and the smoke line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatchCounts {
    pub stats: u64,
    pub reads: u64,
}

/// Watches the look file of a window run (LOOK-014): the file `--look` names, else the one beside `--world` (also when it appears after
/// the start). Pure and GPU-free: the window calls [`LookWatcher::poll`] with its frame clock and applies what comes back.
#[derive(Clone, Debug)]
pub struct LookWatcher {
    path: PathBuf,
    explicit: bool,
    /// The stamp of the file as last read (or at the start); `None` when there was no file.
    seen: Option<Stamp>,
    last_poll_ms: Option<u64>,
    /// The last read error that was not a parse error (a file locked by the editor that saves it), shown once and retried at every poll.
    last_io_error: Option<String>,
    counts: WatchCounts,
}

fn stamp_of(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    Some(Stamp { modified: m.modified().ok(), len: m.len() })
}

impl LookWatcher {
    /// The watcher of a run's options, or `None` for a run with neither `--look` nor `--world` (the Earth defaults: nothing to watch).
    /// Make it before [`load`], so an edit between the two is read at the first poll.
    pub fn for_options(o: &Options) -> Option<LookWatcher> {
        let (path, explicit) = match (&o.look, &o.world) {
            (Some(p), _) => (p.clone(), true),
            (None, Some(w)) => (beside_world(w), false),
            (None, None) => return None,
        };
        let seen = stamp_of(&path);
        Some(LookWatcher { path, explicit, seen, last_poll_ms: None, last_io_error: None, counts: WatchCounts::default() })
    }

    /// The watched file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn counts(&self) -> WatchCounts {
        self.counts
    }

    /// Records the current on-disk stamp after the editor itself saved the watched look file,
    /// suppressing a redundant self-reload while still detecting subsequent external edits (LOOK-014, LOOK-015).
    pub fn note_saved(&mut self) {
        self.seen = stamp_of(&self.path);
        self.last_io_error = None;
    }

    /// One poll on the frame clock: at most one stat every [`LOOK_POLL_MS`], a read only when the stamp differs from the last read's. A
    /// removed file keeps the look and answers nothing; a file that cannot be parsed answers once for its stamp; a file that cannot be
    /// read (locked while the editor saves) answers once and is read again at every poll until it can be.
    pub fn poll(&mut self, now_ms: u64) -> Option<Reload> {
        if self.last_poll_ms.is_some_and(|t| now_ms < t.saturating_add(LOOK_POLL_MS)) {
            return None;
        }
        self.last_poll_ms = Some(now_ms);
        self.counts.stats += 1;
        let Some(stamp) = stamp_of(&self.path) else {
            self.seen = None;
            return None;
        };
        if self.seen == Some(stamp) && self.last_io_error.is_none() {
            return None;
        }
        self.counts.reads += 1;
        let text = match std::fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) => {
                let msg = format!("reading look file {}: {e}", self.path.display());
                let first = self.last_io_error.as_deref() != Some(msg.as_str());
                self.last_io_error = Some(msg.clone());
                return first.then_some(Reload::Refused(msg));
            }
        };
        self.last_io_error = None;
        self.seen = Some(stamp);
        match parse_look(&text) {
            Ok(file) => {
                let source =
                    if self.explicit { LookSource::Explicit(self.path.clone()) } else { LookSource::BesideWorld(self.path.clone()) };
                Some(Reload::Loaded { set: LookSet { file, source }, modified: stamp.modified })
            }
            Err(e) => Some(Reload::Refused(format!("look file {}: {e}", self.path.display()))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(args: &[&str]) -> Options {
        crate::parse_args(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("planet-lookload-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const LOOK: &str = "schema_version = 1\nkind = \"look\"\n[body.0.units]\nsolar_illuminance_lux = 50000.0\n";

    // spec: LOOK-005
    #[test]
    fn no_file_means_the_earth_defaults_and_prints_nothing() {
        let set = load(&options(&["editor", "--no-window"])).unwrap();
        assert_eq!(set, LookSet::defaults());
        assert_eq!(set.describe(), None);
        assert_eq!(set.params(BodyId::PLANET), LookParams::default());
        // A world file with no look file beside it: the same.
        let d = scratch("nofile");
        let world = d.join("w.toml");
        std::fs::write(&world, "schema_version = 1\n[world]\nseed = 1\n[body.0]\nradius_m = 6371000.0\n").unwrap();
        let set = load(&options(&["editor", "--no-window", "--world", world.to_str().unwrap()])).unwrap();
        assert_eq!(set.source(), &LookSource::Defaults);
    }

    // spec: LOOK-005
    #[test]
    fn an_explicit_file_and_the_file_beside_the_world_are_found_and_the_explicit_one_wins() {
        let d = scratch("found");
        let world = d.join("my.world.toml");
        std::fs::write(&world, "schema_version = 1\n[world]\nseed = 1\n[body.0]\nradius_m = 6371000.0\n").unwrap();
        assert_eq!(beside_world(&world), d.join("my.world.look.toml"));
        std::fs::write(beside_world(&world), LOOK).unwrap();
        let w = world.to_str().unwrap();
        let set = load(&options(&["editor", "--no-window", "--world", w])).unwrap();
        assert_eq!(set.source(), &LookSource::BesideWorld(beside_world(&world)));
        assert_eq!(set.params(BodyId(0)).units.solar_illuminance_lux, 50_000.0);
        assert_eq!(set.params(BodyId(1)), LookParams::default(), "a body without an entry is the Earth default");
        assert!(set.describe().unwrap().contains("beside the world") && set.describe().unwrap().contains("bodies 0"));
        // --look names another file and wins over the one beside the world.
        let other = d.join("other.toml");
        std::fs::write(&other, LOOK.replace("50000.0", "75000.0")).unwrap();
        let set = load(&options(&["test-render", "--world", w, "--look", other.to_str().unwrap()])).unwrap();
        assert_eq!(set.source(), &LookSource::Explicit(other.clone()));
        assert_eq!(set.params(BodyId(0)).units.solar_illuminance_lux, 75_000.0);
    }

    // spec: LOOK-005
    #[test]
    fn a_bad_or_missing_file_stops_the_run_naming_the_path_the_key_and_the_value() {
        let d = scratch("bad");
        let bad = d.join("bad.toml");
        std::fs::write(&bad, LOOK.replace("50000.0", "-3.0")).unwrap();
        let e = load(&options(&["editor", "--no-window", "--look", bad.to_str().unwrap()])).unwrap_err();
        assert!(e.contains("bad.toml") && e.contains("body.0.units.solar_illuminance_lux") && e.contains("-3.0"), "{e}");
        let future = d.join("future.toml");
        std::fs::write(&future, format!("schema_version = {}\nkind = \"look\"\n", planet_frame::look::file::SCHEMA_VERSION + 1)).unwrap();
        let e = load(&options(&["editor", "--no-window", "--look", future.to_str().unwrap()])).unwrap_err();
        assert!(e.contains("future.toml") && e.contains("newer") && e.contains("update the program"), "{e}");
        let missing = d.join("missing.toml");
        let e = load(&options(&["editor", "--no-window", "--look", missing.to_str().unwrap()])).unwrap_err();
        assert!(e.contains("reading look file") && e.contains("missing.toml"), "{e}");
        // A bad file beside the world is refused too (it is not silently ignored).
        let world = d.join("w.toml");
        std::fs::write(&world, "schema_version = 1\n[world]\nseed = 1\n[body.0]\nradius_m = 6371000.0\n").unwrap();
        std::fs::write(beside_world(&world), "kind = \"look\"\n").unwrap();
        let e = load(&options(&["editor", "--no-window", "--world", world.to_str().unwrap()])).unwrap_err();
        assert!(e.contains("w.look.toml") && e.contains("schema_version"), "{e}");
    }

    // spec: LOOK-005
    #[test]
    fn the_run_modes_load_it_before_anything_else_and_generate_refuses_it() {
        let d = scratch("modes");
        let bad = d.join("bad.toml");
        std::fs::write(&bad, "schema_version = 1\nkind = \"look\"\n[body.0.exposure]\nmin_ev100 = 30.0\nmax_ev100 = 20.0\n").unwrap();
        let b = bad.to_str().unwrap();
        for mode in [vec!["editor", "--smoke", "--no-window", "--look", b], vec!["test-render", "--smoke", "--look", b]] {
            let args: Vec<String> = mode.iter().map(|s| s.to_string()).collect();
            let e = crate::run(&args, &mut Vec::new()).unwrap_err();
            assert!(e.contains("body.0.exposure.min_ev100") && e.contains("30.0"), "{mode:?}: {e}");
        }
        let good = d.join("good.toml");
        std::fs::write(&good, LOOK).unwrap();
        let args: Vec<String> =
            ["editor", "--smoke", "--no-window", "--look", good.to_str().unwrap()].iter().map(|s| s.to_string()).collect();
        let mut out = Vec::new();
        crate::run(&args, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("look: ") && text.contains("good.toml") && text.contains("smoke ok"), "{text}");
        // Without the option the output has no look line at all.
        let mut out = Vec::new();
        crate::run(&["editor".into(), "--smoke".into(), "--no-window".into()], &mut out).unwrap();
        assert!(!String::from_utf8(out).unwrap().contains("look:"));
        let args: Vec<String> = ["generate", "--smoke", "--look", good.to_str().unwrap()].iter().map(|s| s.to_string()).collect();
        let e = crate::run(&args, &mut Vec::new()).unwrap_err();
        assert!(e.contains("--look only applies to `editor` and `test-render`"), "{e}");
    }

    fn watcher_of(look: &Path) -> LookWatcher {
        LookWatcher::for_options(&options(&["editor", "--no-window", "--look", look.to_str().unwrap()])).expect("--look is watched")
    }

    /// Give the file a modification time `secs` later than it has, without changing its content.
    fn push_mtime(path: &Path, secs: u64) {
        let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        let now = f.metadata().unwrap().modified().unwrap();
        f.set_modified(now + std::time::Duration::from_secs(secs)).unwrap();
    }

    // spec: LOOK-014, TEST-222
    #[test]
    fn an_unchanged_file_is_never_read_and_the_stat_runs_at_most_every_250_ms() {
        let d = scratch("watch-idle");
        let f = d.join("a.look.toml");
        std::fs::write(&f, LOOK).unwrap();
        let mut w = watcher_of(&f);
        // 1,000 ms of 10 ms frames: polls at 0, 250, 500 and 750 stat; the others return before the stat.
        for i in 0..100 {
            assert_eq!(w.poll(i * 10), None, "frame {i}");
        }
        assert_eq!(w.counts(), WatchCounts { stats: 4, reads: 0 });
        // No `--look` and no `--world`: nothing to watch.
        assert!(LookWatcher::for_options(&options(&["editor", "--no-window"])).is_none());
    }

    // spec: LOOK-014, TEST-222
    #[test]
    fn a_rewritten_file_is_read_once_and_equals_what_a_fresh_start_loads() {
        let d = scratch("watch-edit");
        let f = d.join("a.look.toml");
        std::fs::write(&f, LOOK).unwrap();
        let mut w = watcher_of(&f);
        assert_eq!(w.poll(0), None);
        // The same length (50000.0 -> 75000.0), seen by the later modification time alone.
        std::fs::write(&f, LOOK.replace("50000.0", "75000.0")).unwrap();
        push_mtime(&f, 10);
        let fresh = load(&options(&["editor", "--no-window", "--look", f.to_str().unwrap()])).unwrap();
        match w.poll(250) {
            Some(Reload::Loaded { set, modified }) => {
                assert_eq!(set, fresh);
                assert_eq!(set.params(BodyId(0)).units.solar_illuminance_lux, 75_000.0);
                assert_eq!(modified, std::fs::metadata(&f).unwrap().modified().ok());
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(w.poll(500), None);
        assert_eq!(w.counts().reads, 1, "one read for one edit");
        // Another length.
        std::fs::write(&f, LOOK.replace("50000.0", "123456.0")).unwrap();
        match w.poll(750) {
            Some(Reload::Loaded { set, .. }) => assert_eq!(set.params(BodyId(0)).units.solar_illuminance_lux, 123_456.0),
            other => panic!("{other:?}"),
        }
        assert_eq!(w.counts().reads, 2);
    }

    // spec: LOOK-014, TEST-222
    #[test]
    fn a_file_beside_the_world_that_appears_is_loaded_and_one_that_is_removed_keeps_the_look() {
        let d = scratch("watch-appear");
        let world = d.join("w.toml");
        std::fs::write(&world, "schema_version = 1\n[world]\nseed = 1\n[body.0]\nradius_m = 6371000.0\n").unwrap();
        let mut w = LookWatcher::for_options(&options(&["editor", "--no-window", "--world", world.to_str().unwrap()])).unwrap();
        assert_eq!(w.path(), beside_world(&world));
        assert_eq!(w.poll(0), None, "no file yet");
        std::fs::write(beside_world(&world), LOOK).unwrap();
        match w.poll(250) {
            Some(Reload::Loaded { set, .. }) => assert_eq!(set.source(), &LookSource::BesideWorld(beside_world(&world))),
            other => panic!("{other:?}"),
        }
        std::fs::remove_file(beside_world(&world)).unwrap();
        assert_eq!(w.poll(500), None, "a removed file says nothing");
        std::fs::write(beside_world(&world), LOOK).unwrap();
        assert!(matches!(w.poll(750), Some(Reload::Loaded { .. })), "a file that comes back is read again");
    }

    // spec: LOOK-014, TEST-222
    #[test]
    fn a_bad_edit_answers_once_naming_the_path_the_key_and_the_value_and_the_next_good_edit_is_read() {
        let d = scratch("watch-bad");
        let f = d.join("a.look.toml");
        std::fs::write(&f, LOOK).unwrap();
        let mut w = watcher_of(&f);
        std::fs::write(&f, LOOK.replace("50000.0", "-3.0")).unwrap();
        match w.poll(250) {
            Some(Reload::Refused(e)) => {
                assert!(e.contains("a.look.toml") && e.contains("body.0.units.solar_illuminance_lux") && e.contains("-3.0"), "{e}")
            }
            other => panic!("{other:?}"),
        }
        for t in [500, 750, 1000] {
            assert_eq!(w.poll(t), None, "the same bad file is not reported again at {t}");
        }
        assert_eq!(w.counts().reads, 1);
        std::fs::write(&f, LOOK.replace("50000.0", "90000.0")).unwrap();
        match w.poll(1250) {
            Some(Reload::Loaded { set, .. }) => assert_eq!(set.params(BodyId(0)).units.solar_illuminance_lux, 90_000.0),
            other => panic!("{other:?}"),
        }
    }

    // spec: LOOK-014, TEST-222
    #[test]
    fn the_atmosphere_decision_is_the_plan_builders_for_an_earth_and_for_a_small_body() {
        let look = LookParams::default();
        assert_eq!(atmosphere_fit(&look, 6_371_000.0), None);
        let why = atmosphere_fit(&look, 60_000.0).expect("the atmosphere top is above a body of 60 km");
        assert!(!why.is_empty());
    }

    // spec: LOOK-014, TEST-222
    #[cfg(windows)]
    #[test]
    fn a_file_that_cannot_be_read_answers_once_and_is_read_again_at_every_poll_until_it_can() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = scratch("watch-locked");
        let f = d.join("a.look.toml");
        std::fs::write(&f, LOOK).unwrap();
        let mut w = watcher_of(&f);
        std::fs::write(&f, LOOK.replace("50000.0", "60000.0")).unwrap();
        push_mtime(&f, 10);
        // An editor saving the file holds it exclusively (share mode 0): a read is refused by the system.
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&f).unwrap();
        match w.poll(250) {
            Some(Reload::Refused(e)) => assert!(e.contains("reading look file") && e.contains("a.look.toml"), "{e}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(w.poll(500), None, "the same read error is not shown twice");
        assert_eq!(w.poll(750), None);
        assert!(w.counts().reads >= 3, "the file is read again at every poll: {:?}", w.counts());
        drop(lock);
        match w.poll(1000) {
            Some(Reload::Loaded { set, .. }) => assert_eq!(set.params(BodyId(0)).units.solar_illuminance_lux, 60_000.0),
            other => panic!("{other:?}"),
        }
    }

    // spec: LOOK-014, TEST-222
    #[test]
    fn the_lit_plan_after_a_reload_equals_the_one_of_a_fresh_start_for_every_table_off_its_default() {
        use planet_frame::viewer::viewer_lit_plan;
        let d = scratch("watch-plan");
        let f = d.join("a.look.toml");
        std::fs::write(&f, LOOK).unwrap();
        let mut w = watcher_of(&f);
        // One value of each table off its default.
        let mut p = LookParams::default();
        p.units.solar_illuminance_lux = 80_000.0;
        p.exposure.min_ev100 = -4.0;
        p.exposure.max_ev100 = 17.0;
        p.sun.direction = [0.6, 0.0, 0.8];
        p.albedo.rock = [0.30, 0.28, 0.26];
        p.atmosphere.mie_g = 0.7;
        p.water.fresnel_f0 = 0.03;
        p.ground.detail = 0.35;
        let def = LookParams::default();
        assert_ne!(p.units, def.units);
        assert_ne!(p.exposure, def.exposure);
        assert_ne!(p.sun, def.sun);
        assert_ne!(p.albedo, def.albedo);
        assert_ne!(p.atmosphere, def.atmosphere);
        assert_ne!(p.water, def.water);
        assert_ne!(p.ground, def.ground);
        let mut file = LookFile::empty();
        file.set_body(BodyId::PLANET, p).unwrap();
        std::fs::write(&f, planet_frame::look::file::to_toml(&file)).unwrap();
        let Some(Reload::Loaded { set, .. }) = w.poll(250) else { panic!("the edit was not read") };
        let fresh = load(&options(&["editor", "--no-window", "--look", f.to_str().unwrap()])).unwrap();
        assert_eq!(set, fresh);
        // The plan of the first frame after the reload (the exposure snaps: `reset`) and of a fresh start; and the atmosphere decision of a
        // body too small for the atmosphere, which the window takes as at the start.
        for radius_m in [6_371_000.0, 60_000.0] {
            let a = viewer_lit_plan(&set.params(BodyId::PLANET), radius_m, 0.016, true, true);
            let b = viewer_lit_plan(&fresh.params(BodyId::PLANET), radius_m, 0.016, true, true);
            assert_eq!(a, b, "radius {radius_m}");
        }
        let big = viewer_lit_plan(&set.params(BodyId::PLANET), 6_371_000.0, 0.016, true, true).unwrap();
        assert_ne!(big, viewer_lit_plan(&LookParams::default(), 6_371_000.0, 0.016, true, true).unwrap(), "the edit reaches the plan");
        assert!(viewer_lit_plan(&set.params(BodyId::PLANET), 60_000.0, 0.016, true, true).is_err(), "the small body has no atmosphere");
    }

    // spec: LOOK-014, LOOK-015
    #[test]
    fn note_saved_suppresses_self_reload_while_external_edit_still_reloads() {
        let d = scratch("watch-note-saved");
        let f = d.join("a.look.toml");
        std::fs::write(&f, LOOK).unwrap();
        let mut w = watcher_of(&f);
        assert_eq!(w.poll(0), None);
        // Editor writes the file itself and calls note_saved(): no redundant reload.
        std::fs::write(&f, LOOK.replace("50000.0", "65000.0")).unwrap();
        push_mtime(&f, 10);
        w.note_saved();
        assert_eq!(w.poll(250), None);
        assert_eq!(w.counts().reads, 0, "self-save must not trigger a reload read");
        // A later external edit still reloads cleanly.
        std::fs::write(&f, LOOK.replace("50000.0", "82000.0")).unwrap();
        push_mtime(&f, 20);
        match w.poll(500) {
            Some(Reload::Loaded { set, .. }) => assert_eq!(set.params(BodyId(0)).units.solar_illuminance_lux, 82_000.0),
            other => panic!("{other:?}"),
        }
        assert_eq!(w.counts().reads, 1);
    }
}
