//! Interactive surface-material look editor model (`LOOK-015`, `LOOK-016`, `ADR 0138`): pure-CPU,
//! GPU-free stateful editor over a [`LookFile`], a [`BodyId`], and a body's [`SurfaceMaterialTable`].
//!
//! All mutations validate through [`SurfaceMaterialLook::validate`] before committing, maintain
//! `entries[..count]` and `pbr[..count]` strictly sorted by ascending material id, and serialize via
//! canonical [`planet_frame::look::file::to_toml`] with atomic file saves (`CON-05`).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use planet_frame::look::file::{
    parse_look, to_toml, LookFile, LookParams, MaterialPbr, SetName, SurfaceMaterialLook, SET_NAME_MAX, SURFACE_APPEARANCES,
};
use planet_world_def::surface_material::SurfaceMaterialTable;
use planet_world_def::BodyId;

/// Effective appearance and dirty status of one material in a body's [`SurfaceMaterialTable`].
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialLookRow {
    pub id: u16,
    pub name: String,
    pub albedo: [f64; 3],
    pub roughness: f64,
    pub f0: f64,
    pub metallic: f64,
    pub set: Option<String>,
    pub uses_fallback: bool,
    pub modified: bool,
}

/// Pure-CPU stateful editor over one body's [`SurfaceMaterialLook`] inside a [`LookFile`].
#[derive(Clone, Debug)]
pub struct MaterialLookEditor {
    body: BodyId,
    table: SurfaceMaterialTable,
    baseline: LookFile,
    current: LookFile,
    available_sets: Vec<String>,
    save_path: Option<PathBuf>,
    dirty: bool,
}

#[derive(Clone, Copy, PartialEq)]
struct EffectiveAppearance {
    albedo: [f64; 3],
    roughness: f64,
    pbr: MaterialPbr,
    uses_fallback: bool,
}

fn effective_for(sm: &SurfaceMaterialLook, id: u16) -> EffectiveAppearance {
    if let Some(idx) = sm.listed().iter().position(|(m, _)| *m == id) {
        let a = sm.entries[idx].1;
        EffectiveAppearance { albedo: [a[0], a[1], a[2]], roughness: a[3], pbr: sm.pbr[idx], uses_fallback: false }
    } else {
        let f = sm.fallback;
        EffectiveAppearance { albedo: [f[0], f[1], f[2]], roughness: f[3], pbr: sm.fallback_pbr, uses_fallback: true }
    }
}

fn find_or_insert_sorted(sm: &mut SurfaceMaterialLook, id: u16) -> Result<usize, String> {
    if id == 0 {
        return Err("material id 0 is outside 1..=65535".to_string());
    }
    if let Some(idx) = sm.listed().iter().position(|(m, _)| *m == id) {
        return Ok(idx);
    }
    if sm.count >= SURFACE_APPEARANCES {
        return Err(format!("cannot add material id {id}: at most {SURFACE_APPEARANCES} materials"));
    }
    let pos = sm.entries[..sm.count].partition_point(|(m, _)| *m < id);
    for i in (pos..sm.count).rev() {
        sm.entries[i + 1] = sm.entries[i];
        sm.pbr[i + 1] = sm.pbr[i];
    }
    sm.entries[pos] = (id, sm.fallback);
    sm.pbr[pos] = sm.fallback_pbr;
    sm.count += 1;
    Ok(pos)
}

fn remove_entry_sorted(sm: &mut SurfaceMaterialLook, id: u16) {
    if let Some(idx) = sm.listed().iter().position(|(m, _)| *m == id) {
        for i in idx + 1..sm.count {
            sm.entries[i - 1] = sm.entries[i];
            sm.pbr[i - 1] = sm.pbr[i];
        }
        sm.count -= 1;
        sm.entries[sm.count] = (0, [0.0; 4]);
        sm.pbr[sm.count] = MaterialPbr::default();
    }
}

impl MaterialLookEditor {
    /// Creates a new editor bound to `body`, its `table`, the loaded look `file`, available texture
    /// pack set names, and an optional target `save_path`.
    pub fn new(body: BodyId, table: SurfaceMaterialTable, file: LookFile, available_sets: Vec<String>, save_path: Option<PathBuf>) -> Self {
        Self { body, table, baseline: file.clone(), current: file, available_sets, save_path, dirty: false }
    }

    /// Replaces both baseline and current look state after an external reload (`LOOK-014`), clearing `dirty`.
    pub fn sync_external(&mut self, file: LookFile) {
        self.baseline = file.clone();
        self.current = file;
        self.dirty = false;
    }

    pub fn body(&self) -> BodyId {
        self.body
    }

    pub fn table(&self) -> &SurfaceMaterialTable {
        &self.table
    }

    /// Replaces the body's [`SurfaceMaterialTable`] (e.g. after a live `world.toml` reload)
    /// while preserving `baseline`, `current`, `dirty`, `available_sets`, and `save_path`.
    pub fn set_table(&mut self, table: SurfaceMaterialTable) {
        self.table = table;
    }

    /// Whether the surface material shader function is enabled for this body (`REND-080`, `LOOK-015`).
    pub fn on(&self) -> bool {
        self.surface_look().on
    }

    /// Enables or disables the surface material shader function for this body.
    pub fn set_on(&mut self, on: bool) {
        let mut params = self.params();
        params.surface_material.on = on;
        let _ = self.commit_params(params);
    }

    /// Current fallback `(albedo, roughness, pbr)`.
    pub fn fallback(&self) -> ([f64; 3], f64, MaterialPbr) {
        let sm = self.surface_look();
        ([sm.fallback[0], sm.fallback[1], sm.fallback[2]], sm.fallback[3], sm.fallback_pbr)
    }

    /// Updates fallback appearance and PBR terms after validating through [`SurfaceMaterialLook::validate`].
    pub fn set_fallback(&mut self, albedo: [f64; 3], roughness: f64, pbr: MaterialPbr) -> Result<(), String> {
        let mut params = self.params();
        params.surface_material.fallback = [albedo[0], albedo[1], albedo[2], roughness];
        params.surface_material.fallback_pbr = pbr;
        params.surface_material.validate().map_err(|e| e.to_string())?;
        self.commit_params(params)
    }

    /// Material rows in `table.materials` order, showing effective appearance (explicit or fallback) and `modified` flag.
    pub fn rows(&self) -> Vec<MaterialLookRow> {
        let cur_sm = self.surface_look();
        let base_sm = self.baseline.body(self.body).surface_material;
        self.table
            .materials
            .iter()
            .map(|(id, name)| {
                let cur = effective_for(&cur_sm, *id);
                let base = effective_for(&base_sm, *id);
                MaterialLookRow {
                    id: *id,
                    name: name.clone(),
                    albedo: cur.albedo,
                    roughness: cur.roughness,
                    f0: cur.pbr.f0,
                    metallic: cur.pbr.metallic,
                    set: cur.pbr.set.map(|s| s.as_str().to_string()),
                    uses_fallback: cur.uses_fallback,
                    modified: cur != base,
                }
            })
            .collect()
    }

    fn mutate_material(&mut self, id: u16, edit: impl FnOnce(&mut [f64; 4], &mut MaterialPbr)) -> Result<(), String> {
        let mut params = self.params();
        let idx = find_or_insert_sorted(&mut params.surface_material, id)?;
        edit(&mut params.surface_material.entries[idx].1, &mut params.surface_material.pbr[idx]);
        params.surface_material.validate().map_err(|e| e.to_string())?;
        self.commit_params(params)
    }

    /// Sets linear RGB albedo for material `id` (each component in `0.0..=1.0`).
    pub fn set_albedo(&mut self, id: u16, rgb: [f64; 3]) -> Result<(), String> {
        self.mutate_material(id, |app, _| {
            app[0] = rgb[0];
            app[1] = rgb[1];
            app[2] = rgb[2];
        })
    }

    /// Sets roughness for material `id` (in `0.02..=1.0`).
    pub fn set_roughness(&mut self, id: u16, roughness: f64) -> Result<(), String> {
        self.mutate_material(id, |app, _| {
            app[3] = roughness;
        })
    }

    /// Sets dielectric F0 for material `id` (in `0.0..=1.0`).
    pub fn set_f0(&mut self, id: u16, f0: f64) -> Result<(), String> {
        self.mutate_material(id, |_, pbr| {
            pbr.f0 = f0;
        })
    }

    /// Sets metallic factor for material `id` (in `0.0..=1.0`).
    pub fn set_metallic(&mut self, id: u16, metallic: f64) -> Result<(), String> {
        self.mutate_material(id, |_, pbr| {
            pbr.metallic = metallic;
        })
    }

    /// Sets or clears the texture pack set name for material `id`, validating non-empty names via [`SetName::new`].
    pub fn set_texture_set(&mut self, id: u16, set: Option<&str>) -> Result<(), String> {
        let parsed = match set {
            None => None,
            Some(raw) => Some(SetName::new(raw).ok_or_else(|| {
                format!("invalid texture set name `{raw}`: expected 1 to {SET_NAME_MAX} ASCII letters, digits, '_' or '-'")
            })?),
        };
        self.mutate_material(id, |_, pbr| {
            pbr.set = parsed;
        })
    }

    /// Restores material `id` to its baseline entry, or removes its explicit entry if baseline lacked one.
    pub fn reset_material(&mut self, id: u16) {
        let base_sm = self.baseline.body(self.body).surface_material;
        let mut params = self.params();
        if let Some(base_idx) = base_sm.listed().iter().position(|(m, _)| *m == id) {
            if let Ok(cur_idx) = find_or_insert_sorted(&mut params.surface_material, id) {
                params.surface_material.entries[cur_idx] = base_sm.entries[base_idx];
                params.surface_material.pbr[cur_idx] = base_sm.pbr[base_idx];
            }
        } else {
            remove_entry_sorted(&mut params.surface_material, id);
        }
        let _ = self.commit_params(params);
    }

    /// Restores the entire look file to `baseline` and clears `dirty`.
    pub fn reset_all(&mut self) {
        self.current = self.baseline.clone();
        self.dirty = false;
    }

    /// Copies the effective appearance (albedo, roughness, PBR, texture set) of `from_id` onto `to_id`
    /// when cloning a material in the Unified Material UI (`LOOK-015`).
    pub fn copy_material_appearance(&mut self, from_id: u16, to_id: u16) -> Result<(), String> {
        let cur_sm = self.surface_look();
        let eff = effective_for(&cur_sm, from_id);
        self.mutate_material(to_id, |app, pbr| {
            app[0] = eff.albedo[0];
            app[1] = eff.albedo[1];
            app[2] = eff.albedo[2];
            app[3] = eff.roughness;
            *pbr = eff.pbr;
        })
    }

    /// Removes any explicit appearance entry for a deleted material `id`.
    pub fn remove_material_appearance(&mut self, id: u16) {
        let mut params = self.params();
        remove_entry_sorted(&mut params.surface_material, id);
        let _ = self.commit_params(params);
    }

    /// Restores a snapshot [`LookFile`] from Undo / Redo while keeping `baseline` intact.
    pub fn restore_file(&mut self, file: LookFile) {
        self.dirty = file != self.baseline;
        self.current = file;
    }

    pub fn params(&self) -> LookParams {
        self.current.body(self.body)
    }

    pub fn surface_look(&self) -> SurfaceMaterialLook {
        self.params().surface_material
    }

    pub fn file(&self) -> &LookFile {
        &self.current
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn available_sets(&self) -> &[String] {
        &self.available_sets
    }

    pub fn save_path(&self) -> Option<&Path> {
        self.save_path.as_deref()
    }

    /// Canonical TOML serialization of the current [`LookFile`].
    pub fn to_toml(&self) -> String {
        to_toml(&self.current)
    }

    /// Atomically writes the current [`LookFile`] to `path` after verifying round-trip parseability,
    /// creating parent directories as needed, and syncs `baseline`, `dirty`, and `save_path`.
    pub fn save_to(&mut self, path: &Path) -> Result<PathBuf, String> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);

        let text = self.to_toml();
        let parsed = parse_look(&text).map_err(|e| format!("look file failed round-trip parse check: {e}"))?;
        if parsed != self.current {
            return Err("look file failed round-trip equality check".to_string());
        }

        let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(parent).map_err(|e| format!("creating {}: {e}", parent.display()))?;
        let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("world.look.toml");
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

        let saved = path.to_path_buf();
        self.baseline = self.current.clone();
        self.dirty = false;
        self.save_path = Some(saved.clone());
        Ok(saved)
    }

    /// Atomically writes the current [`LookFile`] to the configured `save_path`, or returns an error if none is set.
    pub fn save(&mut self) -> Result<PathBuf, String> {
        let path = self.save_path.clone().ok_or_else(|| "no save path configured for look file".to_string())?;
        self.save_to(&path)
    }

    fn commit_params(&mut self, params: LookParams) -> Result<(), String> {
        let base_params = self.baseline.body(self.body);
        if params == base_params {
            self.current = self.baseline.clone();
            self.dirty = false;
            return Ok(());
        }
        let mut next = self.current.clone();
        next.set_body(self.body, params).map_err(|e| e.to_string())?;
        self.current = next;
        self.dirty = true;
        Ok(())
    }
}
