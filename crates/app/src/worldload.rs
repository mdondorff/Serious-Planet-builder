//! Live `world.toml` hot-reload watcher, change classifier, and atomic section save helpers (`WDEF-021`, `WDEF-023`).
//!
//! Mirrors [`crate::lookload::LookWatcher`]: pure and GPU-free, polling at most once every [`WORLD_POLL_MS`] on the
//! window's frame clock. A `[surface_material.*]` edit is hot-swapped into the live `WorldDefinition` with zero tile
//! re-bake while preserving all authored items and hashes; `[relief.*]` and base generator edits leave resident tiles
//! untouched and surface a clear notice to reopen.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use planet_world_def::cover::CoverKindTable;
use planet_world_def::relief::ReliefTable;
use planet_world_def::surface_material::SurfaceMaterialTable;
use planet_world_def::toml_io::{parse_definition, to_toml, RELIEF_KEY};
use planet_world_def::{BodyId, WorldDefinition, HEIGHT_FIELD_PATH};

use crate::Options;

/// The frame-clock period of the world file watcher's stat.
pub const WORLD_POLL_MS: u64 = 250;

/// What a stat tells of the watched world file: its modification time and length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    modified: Option<std::time::SystemTime>,
    len: u64,
}

/// How much work [`WorldWatcher`] did, for tests and diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatchCounts {
    pub stats: u64,
    pub reads: u64,
}

/// What [`WorldWatcher::poll`] found when the watched `world.toml` changed.
#[derive(Clone, Debug, PartialEq)]
pub enum WorldReload {
    /// The file changed and parsed cleanly: the new definition and the file's modification time.
    Loaded { def: Box<WorldDefinition>, modified: Option<std::time::SystemTime> },
    /// The file changed and could not be read or parsed: the message to show; the live world stays.
    Refused(String),
}

/// Classification of the difference between the live [`WorldDefinition`] and a newly loaded `world.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorldChange {
    /// No difference in base nodes, height field, surface material table, cover kind table, or relief table for the body.
    Unchanged,
    /// Only `[surface_material.<body>]` changed: safe to hot-swap immediately with zero tile re-bake.
    SurfaceMaterialOnly,
    /// `[cover.<body>]` changed on disk (and possibly `[surface_material.<body>]` alongside it): safe to hot-swap without terrain re-bake (`WDEF-024`).
    CoverChanged { surface_material_changed: bool },
    /// `[relief.<body>]` changed on disk (and possibly `[surface_material.<body>]` and/or `[cover.<body>]` alongside it).
    ReliefChanged { surface_material_changed: bool, cover_changed: bool },
    /// Base generator nodes or `world.height_field` changed (`base_hash` differs): requires reopen.
    BaseChanged { changed_keys: Vec<String> },
}

fn stamp_of(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    Some(Stamp { modified: m.modified().ok(), len: m.len() })
}

/// Watches the `--world` TOML file of a viewer run. Pure and GPU-free: the window calls [`WorldWatcher::poll`]
/// on its frame clock and classifies/applies what comes back.
#[derive(Clone, Debug)]
pub struct WorldWatcher {
    path: PathBuf,
    seen: Option<Stamp>,
    last_poll_ms: Option<u64>,
    last_io_error: Option<String>,
    counts: WatchCounts,
}

impl WorldWatcher {
    /// The watcher of a run's options, or `None` when `--world` was not given.
    /// Construct before opening/loading the world so an edit between startup and load is read on the first poll.
    pub fn for_options(o: &Options) -> Option<WorldWatcher> {
        o.world.clone().map(WorldWatcher::for_path)
    }

    /// Watches a specific `world.toml` path, capturing its initial on-disk stamp.
    pub fn for_path(path: PathBuf) -> WorldWatcher {
        let seen = stamp_of(&path);
        WorldWatcher { path, seen, last_poll_ms: None, last_io_error: None, counts: WatchCounts::default() }
    }

    /// The watched `world.toml` path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn counts(&self) -> WatchCounts {
        self.counts
    }

    /// Records the current on-disk stamp after the editor itself saved `world.toml`, suppressing a redundant
    /// self-reload while still detecting subsequent external edits.
    pub fn note_saved(&mut self) {
        self.seen = stamp_of(&self.path);
        self.last_io_error = None;
    }

    /// One poll on the frame clock: at most one stat every [`WORLD_POLL_MS`], and a read only when `(modified, len)`
    /// differs from the last seen stamp or an I/O read error is retrying.
    pub fn poll(&mut self, now_ms: u64) -> Option<WorldReload> {
        if self.last_poll_ms.is_some_and(|t| now_ms < t.saturating_add(WORLD_POLL_MS)) {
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
                let msg = format!("reading world file {}: {e}", self.path.display());
                let first = self.last_io_error.as_deref() != Some(msg.as_str());
                self.last_io_error = Some(msg.clone());
                return first.then_some(WorldReload::Refused(msg));
            }
        };
        self.last_io_error = None;
        self.seen = Some(stamp);
        match parse_definition(&text) {
            Ok(def) => Some(WorldReload::Loaded { def: Box::new(def), modified: stamp.modified }),
            Err(e) => Some(WorldReload::Refused(format!("world file {}: {e}", self.path.display()))),
        }
    }
}

/// Classifies the change from `current` to `loaded` for `body`.
pub fn classify_world_change(current: &WorldDefinition, loaded: &WorldDefinition, body: BodyId) -> WorldChange {
    if current.base_hash() != loaded.base_hash() {
        let mut changed = BTreeSet::new();
        for (path, value) in current.nodes() {
            if loaded.get(path) != Some(value) {
                changed.insert(path.to_string());
            }
        }
        for (path, value) in loaded.nodes() {
            if current.get(path) != Some(value) {
                changed.insert(path.to_string());
            }
        }
        if current.height_field() != loaded.height_field() {
            changed.insert(HEIGHT_FIELD_PATH.to_string());
        }
        return WorldChange::BaseChanged { changed_keys: changed.into_iter().collect() };
    }
    let sm_changed = current.surface_material(body).as_ref() != loaded.surface_material(body).as_ref();
    let cover_changed = current.cover(body).words() != loaded.cover(body).words();
    let relief_changed = current.relief_canonical_bytes(body) != loaded.relief_canonical_bytes(body);
    if relief_changed {
        WorldChange::ReliefChanged { surface_material_changed: sm_changed, cover_changed }
    } else if cover_changed {
        WorldChange::CoverChanged { surface_material_changed: sm_changed }
    } else if sm_changed {
        WorldChange::SurfaceMaterialOnly
    } else {
        WorldChange::Unchanged
    }
}

/// Returns a clone of `current` with `body`'s [`SurfaceMaterialTable`] replaced by `table`, preserving every
/// authored item, region, node, chunk stage, cover table, and relief table while asserting neither `base_hash` nor `hash` changes.
pub fn apply_surface_material_preserving_items(
    current: &WorldDefinition,
    table: SurfaceMaterialTable,
    body: BodyId,
) -> Result<WorldDefinition, String> {
    let mut updated = current.clone();
    updated.set_surface_material(body, table)?;
    if updated.base_hash() != current.base_hash() || updated.hash() != current.hash() {
        return Err("internal error: surface_material swap unexpectedly mutated world definition hash".to_string());
    }
    Ok(updated)
}

/// Returns a clone of `current` with `body`'s [`CoverKindTable`] replaced by `table`, preserving every
/// authored item, region, node, chunk stage, surface-material table, and relief table while asserting neither
/// `base_hash` nor `hash` changes (`WDEF-024`).
pub fn apply_cover_preserving_items(current: &WorldDefinition, table: CoverKindTable, body: BodyId) -> Result<WorldDefinition, String> {
    let mut updated = current.clone();
    updated.set_cover(body, table)?;
    if updated.base_hash() != current.base_hash() || updated.hash() != current.hash() {
        return Err("internal error: cover swap unexpectedly mutated world definition hash".to_string());
    }
    Ok(updated)
}

/// Returns a clone of `current` with `body`'s [`ReliefTable`] replaced by `table`, preserving every
/// authored item, region, node, chunk stage, and surface-material table while asserting neither `base_hash`
/// nor `hash` changes (`WDEF-023`, O3 live relief reload).
pub fn apply_relief_preserving_items(current: &WorldDefinition, table: ReliefTable, body: BodyId) -> Result<WorldDefinition, String> {
    let mut updated = current.clone();
    updated.set_relief(body, table);
    if updated.base_hash() != current.base_hash() || updated.hash() != current.hash() {
        return Err("internal error: relief swap unexpectedly mutated world definition hash".to_string());
    }
    Ok(updated)
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| format!("creating {}: {e}", parent.display()))?;
    let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("world.toml");
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp = parent.join(format!(".{fname}.{}.{n}.tmp", std::process::id()));

    let write_and_swap = || -> Result<(), String> {
        {
            let mut file = std::fs::File::create(&temp).map_err(|e| format!("creating {}: {e}", temp.display()))?;
            file.write_all(text.as_bytes()).map_err(|e| format!("writing {}: {e}", temp.display()))?;
            file.sync_all().map_err(|e| format!("flushing {}: {e}", temp.display()))?;
        }
        std::fs::rename(&temp, path).map_err(|e| format!("moving {} into {}: {e}", temp.display(), path.display()))
    };
    if let Err(err) = write_and_swap() {
        let _ = std::fs::remove_file(&temp);
        return Err(err);
    }
    Ok(())
}

/// Atomically updates `[surface_material.<body>]` inside `path`, validating `table` first, preserving all other
/// sections and bodies, verifying canonical TOML round-trip, and swapping via a hidden temp file (`CON-05`, `WDEF-021`).
pub fn save_world_surface_material(path: &Path, body: BodyId, table: SurfaceMaterialTable) -> Result<(), String> {
    if let Some(why) = table.refusal() {
        return Err(format!("surface_material.{}: {why}", body.0));
    }
    let raw = std::fs::read_to_string(path).map_err(|e| format!("reading world file {}: {e}", path.display()))?;
    let mut def = parse_definition(&raw).map_err(|e| format!("world file {}: {e}", path.display()))?;
    def.set_surface_material(body, table)?;
    let text = to_toml(&def).map_err(|e| format!("serializing world file {}: {e}", path.display()))?;
    let roundtrip = parse_definition(&text).map_err(|e| format!("world file {} failed round-trip parse check: {e}", path.display()))?;
    if roundtrip.base_hash() != def.base_hash() || roundtrip.surface_material(body).as_ref() != def.surface_material(body).as_ref() {
        return Err(format!("world file {} failed round-trip equality check", path.display()));
    }
    write_atomic(path, &text)
}

/// Atomically updates `[relief.<body>]` inside `path`, validating `table` through [`ReliefTable::from_value`]
/// round-trip first, preserving all other sections and bodies, verifying canonical TOML round-trip, and swapping
/// via a hidden temp file (`CON-05`, `WDEF-023`).
pub fn save_world_relief(path: &Path, body: BodyId, table: ReliefTable) -> Result<(), String> {
    let body_str = body.0.to_string();
    let snippet = table.to_text(&body_str);
    let doc: toml::Table =
        snippet.parse().map_err(|e: toml::de::Error| format!("relief.{body_str}: invalid TOML from relief table: {e}"))?;
    let val = doc
        .get(RELIEF_KEY)
        .and_then(toml::Value::as_table)
        .and_then(|t| t.get(&body_str))
        .ok_or_else(|| format!("relief.{body_str}: missing relief table after serialization"))?;
    let validated = ReliefTable::from_value(&body_str, val)?;

    let raw = std::fs::read_to_string(path).map_err(|e| format!("reading world file {}: {e}", path.display()))?;
    let mut def = parse_definition(&raw).map_err(|e| format!("world file {}: {e}", path.display()))?;
    def.set_relief(body, validated);
    let text = to_toml(&def).map_err(|e| format!("serializing world file {}: {e}", path.display()))?;
    let roundtrip = parse_definition(&text).map_err(|e| format!("world file {} failed round-trip parse check: {e}", path.display()))?;
    if roundtrip.base_hash() != def.base_hash() || roundtrip.relief_canonical_bytes(body) != def.relief_canonical_bytes(body) {
        return Err(format!("world file {} failed round-trip equality check", path.display()));
    }
    write_atomic(path, &text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use planet_core::Vec3;
    use planet_world_def::relief::{Basis, Method, NoiseTerms, Recipe};
    use planet_world_def::stamp::{Stamp, StampKind};
    use planet_world_def::{ItemSpec, NodeValue};

    fn options(args: &[&str]) -> Options {
        crate::parse_args(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("planet-worldload-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn push_mtime(path: &Path, secs: u64) {
        let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        let now = f.metadata().unwrap().modified().unwrap();
        f.set_modified(now + std::time::Duration::from_secs(secs)).unwrap();
    }

    // spec: WDEF-023
    #[test]
    fn apply_relief_preserving_items_updates_relief_only_and_keeps_hashes_and_items() {
        let mut def = base_world_def();
        let spec = ItemSpec {
            id: 1,
            layer: "terrain".into(),
            priority: 0,
            dir: Vec3::new(1.0, 0.0, 0.0),
            content_hash: 0,
            reach_m: 1_000.0,
            max_delta_m: 300.0,
            stamp: None,
        }
        .with_stamp(Stamp::new(StampKind::Hill, [200.0, 0.0, 0.0]));
        def.put_item_spec(BodyId::PLANET, spec).unwrap();
        let hash_before = def.hash();
        let base_before = def.base_hash();
        let sm_before = def.surface_material(BodyId::PLANET).into_owned();

        let table = sample_relief_table(32.0);
        let updated = apply_relief_preserving_items(&def, table.clone(), BodyId::PLANET).expect("apply relief");
        assert_eq!(updated.base_hash(), base_before);
        assert_eq!(updated.hash(), hash_before);
        assert_eq!(updated.item_ids(BodyId::PLANET).len(), 1);
        assert_eq!(updated.surface_material(BodyId::PLANET).as_ref(), &sm_before);
        assert_eq!(updated.relief(BodyId::PLANET), Some(&table));
        assert_ne!(updated.relief_canonical_bytes(BodyId::PLANET), def.relief_canonical_bytes(BodyId::PLANET));
    }

    fn base_world_def() -> WorldDefinition {
        WorldDefinition::single_planet(6_371_000.0, 14)
    }

    fn sample_relief_table(amplitude_m: f64) -> ReliefTable {
        ReliefTable {
            blend_power: 2,
            recipes: vec![Recipe {
                name: "base_noise".to_string(),
                fallback: true,
                when: Vec::new(),
                when_breakup: Vec::new(),
                response_slope_deg: None,
                response_height_over_sea_m: None,
                response_slope_breakup: 0.0,
                response_height_breakup: 0.0,
                slope_floor: 0.1,
                amplitude_m,
                slope_max_deg: 75.0,
                method: Method::Noise(NoiseTerms {
                    basis: Basis::Perlin,
                    wavelength_m: 120.0,
                    min_wavelength_m: 4.0,
                    lacunarity: 2.0,
                    gain: 0.5,
                    damping: 0.2,
                    warp_m: 8.0,
                    warp_wavelength_m: 120.0,
                    gully_m: 0.0,
                    gully_wavelength_m: 50.0,
                    gully_octaves: 1,
                    gully_slope_deg: [8.0, 30.0],
                }),
            }],
        }
    }

    fn modified_surface_table(renamed_first: &str) -> SurfaceMaterialTable {
        let mut table = SurfaceMaterialTable::earth();
        table.materials[0].1 = renamed_first.to_string();
        table
    }

    #[test]
    fn no_world_option_means_no_watcher_and_world_option_watches_file() {
        assert!(WorldWatcher::for_options(&options(&["editor", "--no-window"])).is_none());
        let d = scratch("options");
        let world = d.join("world.toml");
        std::fs::write(&world, to_toml(&base_world_def()).unwrap()).unwrap();
        let w =
            WorldWatcher::for_options(&options(&["editor", "--no-window", "--world", world.to_str().unwrap()])).expect("watches --world");
        assert_eq!(w.path(), world.as_path());
        assert_eq!(w.counts(), WatchCounts::default());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn poll_throttles_to_period_reloads_valid_edit_and_note_saved_suppresses_self_reload() {
        let d = scratch("throttle-and-save");
        let world = d.join("world.toml");
        let def = base_world_def();
        std::fs::write(&world, to_toml(&def).unwrap()).unwrap();
        let mut w = WorldWatcher::for_path(world.clone());

        // 1,000 ms of 10 ms frames with no edit: stat at 0, 250, 500, 750; zero reads.
        for i in 0..100 {
            assert_eq!(w.poll(i * 10), None, "frame {i}");
        }
        assert_eq!(w.counts(), WatchCounts { stats: 4, reads: 0 });

        // Self-save + note_saved() must not trigger a reload read.
        let mut edited_self = def.clone();
        edited_self.set_surface_material(BodyId::PLANET, modified_surface_table("granite")).unwrap();
        std::fs::write(&world, to_toml(&edited_self).unwrap()).unwrap();
        push_mtime(&world, 10);
        w.note_saved();
        assert_eq!(w.poll(1000), None);
        assert_eq!(w.counts().reads, 0, "self-save must not trigger a reload read");

        // Subsequent external edit reloads cleanly once.
        let mut edited_ext = def.clone();
        edited_ext.set_surface_material(BodyId::PLANET, modified_surface_table("basalt")).unwrap();
        std::fs::write(&world, to_toml(&edited_ext).unwrap()).unwrap();
        push_mtime(&world, 20);
        match w.poll(1250) {
            Some(WorldReload::Loaded { def: loaded, modified }) => {
                assert_eq!(loaded.surface_material(BodyId::PLANET).name(1), Some("basalt"));
                assert_eq!(modified, std::fs::metadata(&world).unwrap().modified().ok());
            }
            other => panic!("expected Loaded, got {other:?}"),
        }
        assert_eq!(w.poll(1500), None);
        assert_eq!(w.counts().reads, 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn invalid_world_toml_is_refused_once_per_stamp_and_recovers_on_fix() {
        let d = scratch("invalid");
        let world = d.join("world.toml");
        let def = base_world_def();
        std::fs::write(&world, to_toml(&def).unwrap()).unwrap();
        let mut w = WorldWatcher::for_path(world.clone());

        std::fs::write(&world, "schema_version = 5\n[world]\nseed = \"bad\"\n").unwrap();
        push_mtime(&world, 5);
        match w.poll(250) {
            Some(WorldReload::Refused(msg)) => assert!(msg.contains("world.toml"), "{msg}"),
            other => panic!("expected Refused, got {other:?}"),
        }
        for t in [500, 750, 1000] {
            assert_eq!(w.poll(t), None, "same bad stamp should not spam at {t}");
        }
        assert_eq!(w.counts().reads, 1);

        let mut fixed = def.clone();
        fixed.set_surface_material(BodyId::PLANET, modified_surface_table("slate")).unwrap();
        std::fs::write(&world, to_toml(&fixed).unwrap()).unwrap();
        push_mtime(&world, 15);
        match w.poll(1250) {
            Some(WorldReload::Loaded { def: loaded, .. }) => {
                assert_eq!(loaded.surface_material(BodyId::PLANET).name(1), Some("slate"));
            }
            other => panic!("expected recovery Loaded, got {other:?}"),
        }
        assert_eq!(w.counts().reads, 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn classify_world_change_distinguishes_unchanged_surface_material_relief_and_base_keys() {
        let base = base_world_def();
        assert_eq!(classify_world_change(&base, &base, BodyId::PLANET), WorldChange::Unchanged);

        // Explicit Earth preset equals implicit default Earth preset -> Unchanged.
        let mut explicit_earth = base.clone();
        explicit_earth.set_surface_material(BodyId::PLANET, SurfaceMaterialTable::earth()).unwrap();
        assert_eq!(classify_world_change(&base, &explicit_earth, BodyId::PLANET), WorldChange::Unchanged);

        // Surface material only.
        let mut sm_only = base.clone();
        sm_only.set_surface_material(BodyId::PLANET, modified_surface_table("granite")).unwrap();
        assert_eq!(classify_world_change(&base, &sm_only, BodyId::PLANET), WorldChange::SurfaceMaterialOnly);

        // Relief only.
        let mut relief_only = base.clone();
        relief_only.set_relief(BodyId::PLANET, sample_relief_table(18.0));
        assert_eq!(
            classify_world_change(&base, &relief_only, BodyId::PLANET),
            WorldChange::ReliefChanged { surface_material_changed: false, cover_changed: false }
        );

        // Relief + surface material together.
        let mut both = relief_only.clone();
        both.set_surface_material(BodyId::PLANET, modified_surface_table("granite")).unwrap();
        assert_eq!(
            classify_world_change(&base, &both, BodyId::PLANET),
            WorldChange::ReliefChanged { surface_material_changed: true, cover_changed: false }
        );

        // Base nodes + height_field changed -> sorted changed_keys.
        let mut base_changed = base.clone();
        base_changed.set(WorldDefinition::SEED_PATH, NodeValue::U64(99));
        base_changed.set("body.0.custom_param", NodeValue::F64(42.0));
        base_changed.set_height_field("cpu-terrain-v1");
        assert_eq!(
            classify_world_change(&base, &base_changed, BodyId::PLANET),
            WorldChange::BaseChanged {
                changed_keys: vec![
                    "body.0.custom_param".to_string(),
                    HEIGHT_FIELD_PATH.to_string(),
                    WorldDefinition::SEED_PATH.to_string()
                ]
            }
        );
    }

    // spec: WDEF-024, WDEF-022, WDEF-023, CON-29
    #[test]
    fn classify_world_change_detects_cover_only_combined_and_removed_cover_tables() {
        let base = base_world_def();

        // Explicit barren cover table equals absent cover table -> Unchanged.
        let mut explicit_barren = base.clone();
        explicit_barren.set_cover(BodyId::PLANET, CoverKindTable::barren()).unwrap();
        assert_eq!(classify_world_change(&base, &explicit_barren, BodyId::PLANET), WorldChange::Unchanged);

        // Adding Earth cover table -> CoverChanged { surface_material_changed: false }.
        let mut with_cover = base.clone();
        with_cover.set_cover(BodyId::PLANET, CoverKindTable::earth()).unwrap();
        assert_eq!(
            classify_world_change(&base, &with_cover, BodyId::PLANET),
            WorldChange::CoverChanged { surface_material_changed: false }
        );

        // Editing an existing cover table -> CoverChanged { surface_material_changed: false }.
        let mut edited_cover = with_cover.clone();
        let mut table = CoverKindTable::earth();
        table.kinds[0].spacing_m += 1.0;
        edited_cover.set_cover(BodyId::PLANET, table).unwrap();
        assert_eq!(
            classify_world_change(&with_cover, &edited_cover, BodyId::PLANET),
            WorldChange::CoverChanged { surface_material_changed: false }
        );

        // Removing cover table (back to absent/barren) -> CoverChanged { surface_material_changed: false }.
        assert_eq!(
            classify_world_change(&with_cover, &base, BodyId::PLANET),
            WorldChange::CoverChanged { surface_material_changed: false }
        );

        // Cover + surface material together -> CoverChanged { surface_material_changed: true }.
        let mut cover_and_sm = with_cover.clone();
        cover_and_sm.set_surface_material(BodyId::PLANET, modified_surface_table("granite")).unwrap();
        assert_eq!(
            classify_world_change(&base, &cover_and_sm, BodyId::PLANET),
            WorldChange::CoverChanged { surface_material_changed: true }
        );

        // Relief + cover (without and with surface material) -> ReliefChanged { cover_changed: true, .. }.
        let mut relief_and_cover = with_cover.clone();
        relief_and_cover.set_relief(BodyId::PLANET, sample_relief_table(18.0));
        assert_eq!(
            classify_world_change(&base, &relief_and_cover, BodyId::PLANET),
            WorldChange::ReliefChanged { surface_material_changed: false, cover_changed: true }
        );
        let mut all_three = relief_and_cover.clone();
        all_three.set_surface_material(BodyId::PLANET, modified_surface_table("granite")).unwrap();
        assert_eq!(
            classify_world_change(&base, &all_three, BodyId::PLANET),
            WorldChange::ReliefChanged { surface_material_changed: true, cover_changed: true }
        );
    }

    // spec: WDEF-024, CON-29
    #[test]
    fn apply_cover_preserving_items_keeps_authored_items_relief_and_hashes_intact() {
        let mut current = base_world_def();
        current.set_relief(BodyId::PLANET, sample_relief_table(12.0));
        let stamp = Stamp::new(StampKind::Hill, [300.0, 0.0, 0.0]);
        let spec = ItemSpec {
            id: 42,
            layer: "stamps".to_string(),
            priority: 0,
            dir: Vec3::new(1.0, 0.0, 0.0),
            content_hash: 0,
            reach_m: 1_500.0,
            max_delta_m: 500.0,
            stamp: None,
        }
        .with_stamp(stamp);
        current.put_item_spec(BodyId::PLANET, spec).unwrap();
        let base_hash_before = current.base_hash();
        let hash_before = current.hash();
        let relief_before = current.relief_canonical_bytes(BodyId::PLANET);

        let earth = CoverKindTable::earth();
        let updated = apply_cover_preserving_items(&current, earth.clone(), BodyId::PLANET).unwrap();
        assert_eq!(updated.base_hash(), base_hash_before);
        assert_eq!(updated.hash(), hash_before);
        assert_eq!(updated.item_ids(BodyId::PLANET), vec![42]);
        assert_eq!(updated.relief_canonical_bytes(BodyId::PLANET), relief_before);
        assert_eq!(updated.cover(BodyId::PLANET).as_ref(), &earth);

        // Replacing with barren clears placement without moving hashes.
        let cleared = apply_cover_preserving_items(&updated, CoverKindTable::barren(), BodyId::PLANET).unwrap();
        assert_eq!(cleared.base_hash(), base_hash_before);
        assert_eq!(cleared.hash(), hash_before);
        assert_eq!(cleared.cover(BodyId::PLANET).words(), CoverKindTable::barren().words());

        // Invalid cover table (spacing_m = 0) is refused cleanly.
        let mut bad = CoverKindTable::earth();
        bad.kinds[0].spacing_m = 0.0;
        assert!(apply_cover_preserving_items(&current, bad, BodyId::PLANET).is_err());
    }

    #[test]
    fn apply_surface_material_preserving_items_keeps_authored_items_and_hashes_intact() {
        let mut current = base_world_def();
        let stamp = Stamp::new(StampKind::Hill, [300.0, 0.0, 0.0]);
        let spec = ItemSpec {
            id: 42,
            layer: "stamps".to_string(),
            priority: 0,
            dir: Vec3::new(1.0, 0.0, 0.0),
            content_hash: 0,
            reach_m: 1_500.0,
            max_delta_m: 500.0,
            stamp: None,
        }
        .with_stamp(stamp);
        current.put_item_spec(BodyId::PLANET, spec).unwrap();
        let base_hash_before = current.base_hash();
        let hash_before = current.hash();
        let words_before = current.surface_material_words(BodyId::PLANET);

        let table = modified_surface_table("obsidian");
        let updated = apply_surface_material_preserving_items(&current, table.clone(), BodyId::PLANET).unwrap();
        assert_eq!(updated.base_hash(), base_hash_before);
        assert_eq!(updated.hash(), hash_before);
        assert!(updated.has_items());
        assert_eq!(updated.item_ids(BodyId::PLANET), vec![42]);
        assert_eq!(updated.surface_material(BodyId::PLANET).as_ref(), &table);
        assert_ne!(updated.surface_material_words(BodyId::PLANET), words_before);

        // Invalid surface material table is refused cleanly.
        let mut bad = table;
        bad.materials.clear();
        assert!(apply_surface_material_preserving_items(&current, bad, BodyId::PLANET).is_err());
    }

    #[test]
    fn save_world_surface_material_and_save_world_relief_preserve_other_sections_and_leave_no_tmp_files() {
        let d = scratch("atomic-save");
        let world = d.join("world.toml");

        let mut initial = base_world_def();
        initial.set_height_field("cpu-terrain-v1");
        initial.set_site(47.25, 8.5);
        initial.set_body_radius(BodyId(1), 1_737_400.0);
        initial.set(&planet_world_def::body_sea_level_path(BodyId::PLANET), NodeValue::F64(-12.5));
        let moon_sm = modified_surface_table("regolith");
        initial.set_surface_material(BodyId(1), moon_sm.clone()).unwrap();
        let base_hash = initial.base_hash();
        std::fs::write(&world, to_toml(&initial).unwrap()).unwrap();

        // Save new surface_material for body 0.
        let planet_sm = modified_surface_table("granite");
        save_world_surface_material(&world, BodyId::PLANET, planet_sm.clone()).unwrap();
        let after_sm = parse_definition(&std::fs::read_to_string(&world).unwrap()).unwrap();
        assert_eq!(after_sm.base_hash(), base_hash);
        assert_eq!(after_sm.height_field(), Some("cpu-terrain-v1"));
        assert_eq!(after_sm.site(), Some((47.25, 8.5)));
        assert_eq!(after_sm.body_radius(BodyId(1)).unwrap(), 1_737_400.0);
        assert_eq!(after_sm.surface_material(BodyId::PLANET).as_ref(), &planet_sm);
        assert_eq!(after_sm.surface_material(BodyId(1)).as_ref(), &moon_sm);

        // Save relief for body 0; surface_material and all other sections stay intact.
        let relief = sample_relief_table(24.0);
        save_world_relief(&world, BodyId::PLANET, relief.clone()).unwrap();
        let after_relief = parse_definition(&std::fs::read_to_string(&world).unwrap()).unwrap();
        assert_eq!(after_relief.base_hash(), base_hash);
        assert_eq!(after_relief.height_field(), Some("cpu-terrain-v1"));
        assert_eq!(after_relief.site(), Some((47.25, 8.5)));
        assert_eq!(after_relief.surface_material(BodyId::PLANET).as_ref(), &planet_sm);
        assert_eq!(after_relief.surface_material(BodyId(1)).as_ref(), &moon_sm);
        assert_eq!(after_relief.relief(BodyId::PLANET), Some(&relief));

        // Invalid tables are refused before touching the file.
        let snapshot_before_bad = std::fs::read_to_string(&world).unwrap();
        let mut bad_sm = planet_sm;
        bad_sm.materials.clear();
        assert!(save_world_surface_material(&world, BodyId::PLANET, bad_sm).is_err());
        let mut bad_relief = relief;
        bad_relief.blend_power = 9;
        assert!(save_world_relief(&world, BodyId::PLANET, bad_relief).is_err());
        assert_eq!(std::fs::read_to_string(&world).unwrap(), snapshot_before_bad);

        // No hidden .tmp files left behind.
        let entries: Vec<String> =
            std::fs::read_dir(&d).unwrap().filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(entries, vec!["world.toml".to_string()], "unexpected leftovers: {entries:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(windows)]
    #[test]
    fn locked_world_file_is_refused_once_and_retried_until_readable() {
        use std::os::windows::fs::OpenOptionsExt;

        let d = scratch("locked");
        let world = d.join("world.toml");
        let def = base_world_def();
        std::fs::write(&world, to_toml(&def).unwrap()).unwrap();
        let mut w = WorldWatcher::for_path(world.clone());

        let mut edited = def.clone();
        edited.set_surface_material(BodyId::PLANET, modified_surface_table("quartzite")).unwrap();
        std::fs::write(&world, to_toml(&edited).unwrap()).unwrap();
        push_mtime(&world, 10);

        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&world).unwrap();
        match w.poll(250) {
            Some(WorldReload::Refused(e)) => assert!(e.contains("reading world file") && e.contains("world.toml"), "{e}"),
            other => panic!("expected Refused, got {other:?}"),
        }
        assert_eq!(w.poll(500), None, "same I/O error is not reported twice");
        assert_eq!(w.poll(750), None);
        assert!(w.counts().reads >= 3, "retried on each poll: {:?}", w.counts());
        drop(lock);
        match w.poll(1000) {
            Some(WorldReload::Loaded { def: loaded, .. }) => {
                assert_eq!(loaded.surface_material(BodyId::PLANET).name(1), Some("quartzite"));
            }
            other => panic!("expected Loaded after unlock, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
