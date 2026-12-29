//! The command layer over the world definition (AUTH-004, ADR 0066 point 7): put, change and delete an authored item; undo and redo; a drag
//! coalesced into one command; a group of such steps (the parts of a line, VIEW-028) as one command.
//!
//! Every command writes the item files through the store (undo and redo too): git is the history, and the log is only the in-memory
//! stack of this session. Undo and redo restore the exact previous item, so the definition hash is exactly the previous one (the hash is a
//! function of the set of items). Nothing in here touches a GPU or a window.

use crate::ids::IdMaker;
use crate::polyline::{self, GeoPoint, PolylineError};
use crate::store_watch::{LoadTimer, StoreWatch, WallTimer};
use planet_core::Vec3;
use planet_world_def::item::{ActiveVersions, Anchor, Item, ItemFileError, ItemStroke, PutError};
use planet_world_def::item_store::{ItemStore, StoreError};
use planet_world_def::{BodyId, ItemError, ItemId, WorldDefinition};
use std::collections::BTreeMap;
use std::fmt;

/// The most operations the undo stack keeps (the oldest are dropped): ten times the 1,000 the M6 exit criterion asks for.
pub const UNDO_LIMIT: usize = 10_000;

/// What a new item is: everything but its id and the versions it is authored against, which the command fills in.
#[derive(Clone, Debug, PartialEq)]
pub struct NewItem {
    pub body: BodyId,
    pub surface: String,
    pub layer: String,
    pub priority: i32,
    pub kind: String,
    pub anchor: Anchor,
    pub reach_m: f64,
    pub max_delta_m: f64,
    pub params: BTreeMap<String, f64>,
    pub name: Option<String>,
    pub notes: Option<String>,
    /// The points of a line or a region in degrees, the first being the anchor's place (ADR 0069); empty for an item without points.
    pub points: Vec<(f64, f64)>,
    /// The line this item is a part of, with `part` (the editor sets both when it splits a long line).
    pub group: Option<ItemId>,
    pub part: Option<u32>,
    /// The layer a region clips (regions only).
    pub mask_layer: Option<String>,
    /// The strokes of a brush in application order (brush items only, ADR 0070); empty for every other item.
    pub strokes: Vec<ItemStroke>,
}

/// The kinds that are lines (ADR 0069): an open point list with a width.
fn is_line_kind(kind: &str) -> bool {
    matches!(kind, "ridge" | "channel")
}

fn not_a_line(kind: &str) -> EditError {
    EditError::Invalid(ItemFileError { key: "kind".into(), why: format!("a {kind} is not a line (a ridge or a channel)") })
}

/// The content of an item as a new item's fields (everything but the id and the versions).
fn new_of(item: &Item) -> NewItem {
    NewItem {
        body: item.body,
        surface: item.surface.clone(),
        layer: item.layer.clone(),
        priority: item.priority,
        kind: item.kind.clone(),
        anchor: item.anchor,
        reach_m: item.reach_m,
        max_delta_m: item.max_delta_m,
        params: item.params.clone(),
        name: item.name.clone(),
        notes: item.notes.clone(),
        points: item.points.clone(),
        group: item.group,
        part: item.part,
        mask_layer: item.mask_layer.clone(),
        strokes: item.strokes.clone(),
    }
}

/// One step of a group command (VIEW-028): put a new item, replace the content of an item (its id, body and versions stay), or delete one.
#[derive(Clone, Debug, PartialEq)]
pub enum GroupStep {
    Put(NewItem),
    Change(ItemId, NewItem),
    Delete(ItemId),
}

/// A place whose tiles an edit may have changed: the anchor of an item before or after the edit and its reach. The caller turns these
/// into the tiles to refresh (the footprint find, `ManagedLoop::edit`).
#[derive(Clone, Debug, PartialEq)]
pub struct Affected {
    pub body: BodyId,
    /// The unit direction of the anchor.
    pub dir: Vec3,
    pub reach_m: f64,
    /// The brush stamp of the item in that state: its strokes bound the change inside the reach disc (WDEF-007), so only the tiles a
    /// stroke can touch are named. `None`: the whole disc.
    pub brush: Option<std::sync::Arc<planet_world_def::stamp::Stamp>>,
}

/// Why a command did not happen. When a command fails nothing has changed: not the definition, not the files, not the stack.
#[derive(Debug)]
pub enum EditError {
    /// The item is not valid (its numbers, names or ranges): the key and the reason.
    Invalid(ItemFileError),
    /// The points of a line or a region are refused (VIEW-027): the reason.
    Geometry(PolylineError),
    /// The index refused the item (a body without a radius, a reach over the limit, ...).
    Index(ItemError),
    /// The store could not write or remove a file.
    Store(StoreError),
    /// There is no item of that id.
    NoSuchItem(ItemId),
    /// An item of that id exists already (an id made twice, or an item loaded twice).
    Duplicate(ItemId),
    /// A drag is open: finish or cancel it first.
    EditOpen,
    /// A command failed and taking back its earlier steps failed too: these items were left as the command made them, the definition,
    /// the files and the item copy may disagree about them. The editor refuses commands until [`Editor::reload`].
    RollbackFailed { cause: String, ids: Vec<ItemId> },
    /// An earlier rollback failed ([`EditError::RollbackFailed`]) and the items were not reloaded from the store since.
    Inconsistent { ids: Vec<ItemId> },
    /// No drag is open.
    NoEditOpen,
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EditError::Invalid(e) => write!(f, "{e}"),
            EditError::Geometry(e) => write!(f, "{e}"),
            EditError::Index(e) => write!(f, "item refused by the index: {e:?}"),
            EditError::Store(e) => write!(f, "{e}"),
            EditError::NoSuchItem(id) => write!(f, "no item {}", planet_world_def::item::ulid_text(*id)),
            EditError::Duplicate(id) => write!(f, "an item {} exists already", planet_world_def::item::ulid_text(*id)),
            EditError::EditOpen => write!(f, "an edit is open: end or cancel it first"),
            EditError::RollbackFailed { cause, ids } => write!(
                f,
                "{cause}; and taking back the earlier steps failed, so {} left as the command made {}: {}; reload the items from the store before editing again",
                if ids.len() == 1 { "this item was" } else { "these items were" },
                if ids.len() == 1 { "it" } else { "them" },
                ids.iter().map(|id| planet_world_def::item::ulid_text(*id)).collect::<Vec<_>>().join(", ")
            ),
            EditError::Inconsistent { ids } => write!(
                f,
                "an earlier command could not be taken back for {}; reload the items from the store before editing again",
                ids.iter().map(|id| planet_world_def::item::ulid_text(*id)).collect::<Vec<_>>().join(", ")
            ),
            EditError::NoEditOpen => write!(f, "no edit is open"),
        }
    }
}

impl std::error::Error for EditError {}

impl From<PolylineError> for EditError {
    fn from(e: PolylineError) -> Self {
        EditError::Geometry(e)
    }
}

impl From<StoreError> for EditError {
    fn from(e: StoreError) -> Self {
        EditError::Store(e)
    }
}

impl From<PutError> for EditError {
    fn from(e: PutError) -> Self {
        match e {
            PutError::Invalid(e) => EditError::Invalid(e),
            PutError::Index(e) => EditError::Index(e),
        }
    }
}

impl From<ItemFileError> for EditError {
    fn from(e: ItemFileError) -> Self {
        EditError::Invalid(e)
    }
}

/// One item's part of a command: the item before (none for a put) and after (none for a delete).
#[derive(Clone, Debug, PartialEq)]
struct Step {
    before: Option<Item>,
    after: Option<Item>,
}

impl Step {
    fn id(&self) -> ItemId {
        self.after.as_ref().or(self.before.as_ref()).expect("a step has an item").id
    }

    fn inverse(&self) -> Step {
        Step { before: self.after.clone(), after: self.before.clone() }
    }
}

/// One command as the log keeps it: one step for a put, a change, a delete or a drag, several for a group, undone together.
#[derive(Clone, Debug, PartialEq)]
struct Command {
    steps: Vec<Step>,
}

impl Command {
    fn one(before: Option<Item>, after: Option<Item>) -> Command {
        Command { steps: vec![Step { before, after }] }
    }

    fn affected(&self) -> Vec<Affected> {
        self.steps.iter().flat_map(|s| [&s.before, &s.after]).flatten().map(affected_of).collect()
    }

    fn inverse(&self) -> Command {
        Command { steps: self.steps.iter().rev().map(Step::inverse).collect() }
    }
}

fn affected_of(item: &Item) -> Affected {
    let brush = (!item.strokes.is_empty()).then(|| {
        std::sync::Arc::new(
            planet_world_def::stamp::Stamp::new(planet_world_def::stamp::StampKind::Brush, [0.0; 3])
                .with_strokes(&item.stroke_directions()),
        )
    });
    Affected { body: item.body, dir: item.direction(), reach_m: item.reach_m, brush }
}

/// A drag in progress: the item as it was, and as it is now (in the definition, not yet in its file).
struct OpenEdit {
    before: Item,
    now: Item,
}

/// What a load did: how many items it put into the definition, and which of them were authored against an older stage version and
/// were re-keyed under the active one (AUTH-002).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoadReport {
    pub loaded: usize,
    pub restaged: Vec<ItemId>,
}

/// The editor's state over a definition and a store.
pub struct Editor<S: ItemStore> {
    def: WorldDefinition,
    store: S,
    ids: IdMaker,
    generator_version: u32,
    stage_version: u32,
    undo: Vec<Command>,
    redo: Vec<Command>,
    open: Option<OpenEdit>,
    /// The items by id, the copy the log works from (the definition keeps the index form).
    items: BTreeMap<ItemId, Item>,
    /// Counts the changes made to the definition (commands, undo, redo, a drag step, a load); a cheap way to ask whether it moved.
    revision: u64,
    /// The items a failed rollback left as the command made them; commands are refused while there are any, until [`Editor::reload`].
    inconsistent: Vec<ItemId>,
    /// The ids of the items whose copy changed, in order (an id again for every change): the lists that follow the items read the tail they have
    /// not seen ([`Editor::changes_since`]) instead of all of them. The oldest entries are dropped past `CHANGE_LOG_MAX`.
    changes: Vec<ItemId>,
    /// The sequence number of `changes[0]`.
    changes_base: u64,
    /// The item counts and the last load against the revisit trigger of ADR 0066 point 6 (AUTH-006).
    watch: StoreWatch,
    timer: Box<dyn LoadTimer>,
}

/// The entries of the change log kept; a reader further behind than this starts again from all the items.
const CHANGE_LOG_MAX: usize = 1 << 16;

impl<S: ItemStore> Editor<S> {
    /// An editor over `def` and `store`. `versions` are the generator and stage versions new items are authored against; their base hash
    /// is that of the definition at the time of each command. The items already in `def` are not known to the editor (use
    /// [`load`](Editor::load) for those of the store).
    pub fn new(def: WorldDefinition, store: S, ids: IdMaker, generator_version: u32, stage_version: u32) -> Editor<S> {
        Editor {
            def,
            store,
            ids,
            generator_version,
            stage_version,
            undo: Vec::new(),
            redo: Vec::new(),
            open: None,
            items: BTreeMap::new(),
            revision: 0,
            inconsistent: Vec::new(),
            changes: Vec::new(),
            changes_base: 0,
            watch: StoreWatch::default(),
            timer: Box::new(WallTimer::new()),
        }
    }

    /// The timer of loads (tests inject a fixed duration; the editor times with the wall clock).
    pub fn with_load_timer(mut self, timer: Box<dyn LoadTimer>) -> Editor<S> {
        self.timer = timer;
        self
    }

    /// The item counts and the last load as the revisit trigger sees them (AUTH-006): for the diagnostics.
    pub fn store_watch(&self) -> &StoreWatch {
        &self.watch
    }

    /// The items the editor holds of `body`.
    fn items_of(&self, body: BodyId) -> usize {
        self.items.values().filter(|i| i.body == body).count()
    }

    /// An item of `body` was added (`+1`) or removed (`-1`): the live count of the revisit trigger (AUTH-006), one map update, and the warning
    /// when the body has just crossed the limit.
    fn count_changed(&mut self, body: BodyId, delta: isize) {
        if let Some(w) = self.watch.adjust(body, delta) {
            self.watch.issue(&w);
        }
    }

    /// The count of item changes made so far: the position in the change log a reader remembers.
    pub fn change_seq(&self) -> u64 {
        self.changes_base + self.changes.len() as u64
    }

    /// The ids changed (added, edited, removed, put back) since position `seq` of the change log, an id again for every change; `None` when the
    /// log no longer reaches back that far (or `seq` is from another editor): the reader then starts again from all the items.
    pub fn changes_since(&self, seq: u64) -> Option<&[ItemId]> {
        let from = seq.checked_sub(self.changes_base)? as usize;
        self.changes.get(from..)
    }

    fn note_changed(&mut self, id: ItemId) {
        self.changes.push(id);
        if self.changes.len() > 2 * CHANGE_LOG_MAX {
            self.changes.drain(..CHANGE_LOG_MAX);
            self.changes_base += CHANGE_LOG_MAX as u64;
        }
    }

    /// Load the items of a body from the store into the definition. An item authored against other versions than the active ones is
    /// refused with the message of `check_versions` (AUTH-002), and so is any file the store refuses; nothing is loaded then. An item of
    /// an older stage version is not refused: it is re-keyed under the active one and written back ([`Editor::load_report`] names them).
    pub fn load(&mut self, body: BodyId) -> Result<usize, EditError> {
        self.load_report(body).map(|r| r.loaded)
    }

    /// [`load`](Editor::load), saying which items were re-keyed under the active stage version (AUTH-002).
    pub fn load_report(&mut self, body: BodyId) -> Result<LoadReport, EditError> {
        self.no_open_edit()?;
        self.timer.begin();
        let read = self.store.load_all(body);
        // The time of the store's read alone (ADR 0066 point 6): re-keying older items and writing them back is not the backend's cost.
        let elapsed = self.timer.end();
        let items = read?;
        let versions = ActiveVersions {
            generator_version: self.generator_version,
            stage_version: self.stage_version,
            base_hash: self.def.base_hash(),
        };
        let mut restaged = Vec::new();
        let mut loaded_items = Vec::with_capacity(items.len());
        for item in items {
            item.check_versions(&versions).map_err(|m| EditError::Invalid(ItemFileError { key: "versions".into(), why: m.to_string() }))?;
            if self.items.contains_key(&item.id) {
                return Err(EditError::Duplicate(item.id));
            }
            if item.is_older_stage(&versions) {
                restaged.push(item.id);
                loaded_items.push(item.restaged(&versions));
            } else {
                loaded_items.push(item);
            }
        }
        // Into a copy first, so a refused item leaves the definition as it was.
        let mut trial = self.def.clone();
        for item in &loaded_items {
            item.put_into(&mut trial).map_err(EditError::from)?;
        }
        // The re-keyed items go back to their files before the definition changes, so a store that refuses leaves everything as it was.
        for item in loaded_items.iter().filter(|i| restaged.contains(&i.id)) {
            self.store.put(item)?;
        }
        self.def = trial;
        // A load that finds nothing leaves the definition as it was.
        self.revision += u64::from(!loaded_items.is_empty());
        let loaded = loaded_items.len();
        for item in loaded_items {
            self.note_changed(item.id);
            self.items.insert(item.id, item.canonical());
        }
        let count = self.items_of(body);
        for w in self.watch.record_load(body, count, elapsed) {
            self.watch.issue(&w);
        }
        Ok(LoadReport { loaded, restaged })
    }

    /// Forget what the editor holds of `body` and read its items from the store again: the way out of [`EditError::RollbackFailed`]. The
    /// items are read, checked against the active versions and put into a copy of the definition first; only if all of that works do they
    /// replace the editor's items (so a store that refuses, an item authored against other versions or an item the index refuses leaves
    /// the editor exactly as it was, still refusing commands). The undo and redo stacks and an open drag are dropped (they describe a
    /// state that is gone), and so are the inconsistent items of this body. Returns the number of items loaded.
    pub fn reload(&mut self, body: BodyId) -> Result<usize, EditError> {
        let from_store = self.store.load_all(body)?;
        let versions = ActiveVersions {
            generator_version: self.generator_version,
            stage_version: self.stage_version,
            base_hash: self.def.base_hash(),
        };
        for item in &from_store {
            item.check_versions(&versions).map_err(|m| EditError::Invalid(ItemFileError { key: "versions".into(), why: m.to_string() }))?;
        }
        let old: Vec<ItemId> = self.items.values().filter(|i| i.body == body).map(|i| i.id).collect();
        let mut trial = self.def.clone();
        for id in &old {
            trial.remove_item(body, *id);
        }
        for item in &from_store {
            item.put_into(&mut trial).map_err(EditError::from)?;
        }
        self.def = trial;
        for id in &old {
            self.note_changed(*id);
            self.items.remove(id);
        }
        for item in &from_store {
            self.note_changed(item.id);
            self.items.insert(item.id, item.clone().canonical());
        }
        let count = self.items_of(body);
        if let Some(w) = self.watch.record_count(body, count) {
            self.watch.issue(&w);
        }
        self.undo.clear();
        self.redo.clear();
        self.open = None;
        self.inconsistent.retain(|id| !old.contains(id));
        self.revision += 1;
        Ok(from_store.len())
    }

    /// The definition as the commands have left it.
    pub fn definition(&self) -> &WorldDefinition {
        &self.def
    }

    /// Replaces `body`'s surface material table inside the definition without touching authored
    /// items or undo/redo history (`WDEF-021`).
    pub fn set_surface_material(
        &mut self,
        body: BodyId,
        table: planet_world_def::surface_material::SurfaceMaterialTable,
    ) -> Result<(), String> {
        self.def.set_surface_material(body, table)?;
        self.revision += 1;
        Ok(())
    }

    /// Replaces `body`'s relief recipe table inside the definition without touching authored
    /// items or undo/redo history (`WDEF-023`).
    pub fn set_relief(&mut self, body: BodyId, table: planet_world_def::relief::ReliefTable) {
        self.def.set_relief(body, table);
        self.revision += 1;
    }

    /// Replaces `body`'s cover kind table inside the definition without touching authored
    /// items or undo/redo history (`WDEF-024`).
    pub fn set_cover(&mut self, body: BodyId, table: planet_world_def::cover::CoverKindTable) -> Result<(), String> {
        self.def.set_cover(body, table)?;
        self.revision += 1;
        Ok(())
    }

    /// The hash of the definition.
    /// How many times the definition has been changed (zero at the start): equal revisions are the same definition.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn hash(&self) -> u64 {
        self.def.hash()
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    /// The item of an id, if there is one.
    pub fn item(&self, id: ItemId) -> Option<&Item> {
        self.items.get(&id)
    }

    /// Every item the editor knows, in id order.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
    }

    pub fn item_ids(&self) -> Vec<ItemId> {
        self.items.keys().copied().collect()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() && self.open.is_none()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty() && self.open.is_none()
    }

    /// How many commands undo can take back.
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    // ----- the commands

    /// Put a new item: its id comes from the injected clock and entropy, it is authored against the active versions and the base hash of
    /// the definition now. Returns the id and the places to refresh.
    pub fn put(&mut self, new: NewItem) -> Result<(ItemId, Vec<Affected>), EditError> {
        self.no_open_edit()?;
        let item = self.make_item(new);
        item.validate()?;
        if self.items.contains_key(&item.id) {
            return Err(EditError::Duplicate(item.id));
        }
        let id = item.id;
        let command = Command::one(None, Some(item));
        let affected = self.run(&command)?;
        self.record(command);
        Ok((id, affected))
    }

    /// Change an item: `f` edits a copy, and the result replaces the item (the id and the body stay). A change that leaves the item as it
    /// was is not a command. Returns the places to refresh.
    pub fn change(&mut self, id: ItemId, f: impl FnOnce(&mut Item)) -> Result<Vec<Affected>, EditError> {
        self.no_open_edit()?;
        let before = self.items.get(&id).cloned().ok_or(EditError::NoSuchItem(id))?;
        let mut after = before.clone();
        f(&mut after);
        let after = Item { id: before.id, body: before.body, ..after }.canonical();
        after.validate()?;
        if after == before {
            return Ok(Vec::new());
        }
        let command = Command::one(Some(before), Some(after));
        let affected = self.run(&command)?;
        self.record(command);
        Ok(affected)
    }

    /// Delete an item.
    pub fn delete(&mut self, id: ItemId) -> Result<Vec<Affected>, EditError> {
        self.no_open_edit()?;
        let before = self.items.get(&id).cloned().ok_or(EditError::NoSuchItem(id))?;
        let command = Command::one(Some(before), None);
        let affected = self.run(&command)?;
        self.record(command);
        Ok(affected)
    }

    /// An item made of a new item's fields: a fresh id from the injected clock and entropy, authored against the active versions and the
    /// base hash of the definition now.
    fn make_item(&mut self, new: NewItem) -> Item {
        Item {
            id: self.ids.next_id(),
            body: new.body,
            surface: new.surface,
            layer: new.layer,
            priority: new.priority,
            kind: new.kind,
            anchor: new.anchor,
            reach_m: new.reach_m,
            max_delta_m: new.max_delta_m,
            params: new.params,
            base_hash: self.def.base_hash(),
            generator_version: self.generator_version,
            stage_version: self.stage_version,
            name: new.name,
            notes: new.notes,
            points: new.points,
            group: new.group,
            part: new.part,
            mask_layer: new.mask_layer,
            strokes: new.strokes,
        }
        .canonical()
    }

    // ----- a group of steps: one command (VIEW-028)

    /// Apply several steps as one command: all happen or none does, and one undo takes them all back (and one redo does them again). A put
    /// gets a fresh id; a change replaces the content of the item (its id, body and the versions it was authored against stay); a delete
    /// removes it. Two steps on one item are refused, and a step that changes nothing is dropped. Returns the ids of the puts in order and
    /// the places to refresh; a group that changes nothing is not a command.
    pub fn group(&mut self, steps: Vec<GroupStep>) -> Result<(Vec<ItemId>, Vec<Affected>), EditError> {
        self.no_open_edit()?;
        let mut made: Vec<Step> = Vec::new();
        let mut put_ids = Vec::new();
        let mut touched: Vec<ItemId> = Vec::new();
        for step in steps {
            match step {
                GroupStep::Put(new) => {
                    let item = self.make_item(new);
                    item.validate()?;
                    if self.items.contains_key(&item.id) {
                        return Err(EditError::Duplicate(item.id));
                    }
                    put_ids.push(item.id);
                    made.push(Step { before: None, after: Some(item) });
                }
                GroupStep::Change(id, new) => {
                    let before = self.items.get(&id).cloned().ok_or(EditError::NoSuchItem(id))?;
                    let after = Item {
                        surface: new.surface,
                        layer: new.layer,
                        priority: new.priority,
                        kind: new.kind,
                        anchor: new.anchor,
                        reach_m: new.reach_m,
                        max_delta_m: new.max_delta_m,
                        params: new.params,
                        name: new.name,
                        notes: new.notes,
                        points: new.points,
                        group: new.group,
                        part: new.part,
                        mask_layer: new.mask_layer,
                        strokes: new.strokes,
                        ..before.clone()
                    }
                    .canonical();
                    after.validate()?;
                    if touched.contains(&id) {
                        return Err(EditError::Invalid(ItemFileError { key: "group".into(), why: "two steps name the same item".into() }));
                    }
                    touched.push(id);
                    if after != before {
                        made.push(Step { before: Some(before), after: Some(after) });
                    }
                }
                GroupStep::Delete(id) => {
                    let before = self.items.get(&id).cloned().ok_or(EditError::NoSuchItem(id))?;
                    if touched.contains(&id) {
                        return Err(EditError::Invalid(ItemFileError { key: "group".into(), why: "two steps name the same item".into() }));
                    }
                    touched.push(id);
                    made.push(Step { before: Some(before), after: None });
                }
            }
        }
        if made.is_empty() {
            return Ok((put_ids, Vec::new()));
        }
        let command = Command { steps: made };
        let affected = self.run(&command)?;
        self.record(command);
        Ok((put_ids, affected))
    }

    // ----- lines and regions (ADR 0069, VIEW-028)

    fn radius_of(&self, body: BodyId) -> Result<f64, EditError> {
        let path = planet_world_def::body_radius_path(body);
        match self.def.get(&path) {
            Some(planet_world_def::NodeValue::F64(r)) if r.is_finite() && r > 0.0 => Ok(r),
            _ => Err(EditError::Index(ItemError::Radius(planet_world_def::MissingNode(path)))),
        }
    }

    /// The group steps of a line of `points` made like `template` (its kind, layer, priority, parameters, name; `width_m` in its
    /// parameters is the line's half-width): one item when the line fits the reach of one, else the linked parts of
    /// [`polyline::split_line`] sharing one group, each anchored at its first point with a reach that covers its points and its width.
    fn line_news(&mut self, template: &NewItem, points: &[GeoPoint], group: Option<ItemId>) -> Result<Vec<NewItem>, EditError> {
        let radius = self.radius_of(template.body)?;
        // The spelling an item file takes (longitude in (-180, 180], 0 at a pole), so what the tool draws is what the file holds.
        let points: Vec<GeoPoint> = points.iter().map(|p| p.canonical()).collect();
        let points = points.as_slice();
        let width = *template.params.get("width_m").ok_or_else(|| {
            EditError::Invalid(ItemFileError { key: "width_m".into(), why: format!("a {} needs a width_m parameter", template.kind) })
        })?;
        let parts = polyline::split_line(points, width, radius)?;
        let split = parts.len() > 1;
        // A group id is made only for a line that splits (and only once the parts are known to be valid).
        let group = if split { Some(group.unwrap_or_else(|| self.ids.next_id())) } else { None };
        Ok(parts
            .iter()
            .enumerate()
            .map(|(k, part)| NewItem {
                anchor: Anchor { latitude_deg: part[0].lat_deg, longitude_deg: part[0].lon_deg, ..template.anchor },
                reach_m: polyline::extent_m(part, radius) + width + polyline::REACH_SLACK_M,
                points: part.iter().map(|p| (p.lat_deg, p.lon_deg)).collect(),
                group,
                part: split.then_some(u32::try_from(k).expect("a part index")),
                mask_layer: None,
                ..template.clone()
            })
            .collect())
    }

    /// Put a line (a `ridge` or `channel` made like `template`, which names the width and the amount in its parameters) through `points`,
    /// split into linked parts when it is longer than one item reaches: one command, one undo. Returns the ids of the parts in order.
    pub fn put_line(&mut self, template: NewItem, points: &[GeoPoint]) -> Result<(Vec<ItemId>, Vec<Affected>), EditError> {
        self.no_open_edit()?;
        if !is_line_kind(&template.kind) {
            return Err(not_a_line(&template.kind));
        }
        let news = self.line_news(&template, points, None)?;
        self.group(news.into_iter().map(GroupStep::Put).collect())
    }

    /// The items of the line `id` belongs to, by part (the item alone when it is not split).
    pub fn line_items(&self, id: ItemId) -> Result<Vec<ItemId>, EditError> {
        let item = self.items.get(&id).ok_or(EditError::NoSuchItem(id))?;
        let Some(group) = item.group else { return Ok(vec![id]) };
        let mut members: Vec<(u32, ItemId)> =
            self.items.values().filter(|i| i.group == Some(group)).map(|i| (i.part.unwrap_or(0), i.id)).collect();
        members.sort();
        Ok(members.into_iter().map(|(_, id)| id).collect())
    }

    /// The points of the line `id` belongs to, joined from its parts (a boundary point shared by two parts once).
    pub fn line_points(&self, id: ItemId) -> Result<Vec<GeoPoint>, EditError> {
        let mut points: Vec<GeoPoint> = Vec::new();
        for member in self.line_items(id)? {
            let item = &self.items[&member];
            for (k, (lat, lon)) in item.points.iter().enumerate() {
                if k == 0 && !points.is_empty() {
                    continue;
                }
                points.push(GeoPoint::new(*lat, *lon));
            }
        }
        Ok(points)
    }

    /// Give the line `id` belongs to new points: its parts are made again (more, fewer or as many as before) and the items of the line
    /// are changed, put or deleted to match, as one command; the line keeps its kind, layer, parameters, name and ids where it can.
    pub fn set_line_points(&mut self, id: ItemId, points: &[GeoPoint]) -> Result<(Vec<ItemId>, Vec<Affected>), EditError> {
        self.remake_line(id, Some(points), None, None)
    }

    /// Give the line `id` belongs to a new `amount_m` (the crest height of a ridge, the bed depth of a channel) and/or a new `width_m` (its
    /// half-width): every part of the line changes, as one command. The reach of each part is made again (a wider line can need more parts,
    /// and is split again), and the bound on the change is raised to hold the amount.
    pub fn set_line_params(
        &mut self,
        id: ItemId,
        amount_m: Option<f64>,
        width_m: Option<f64>,
    ) -> Result<(Vec<ItemId>, Vec<Affected>), EditError> {
        self.remake_line(id, None, amount_m, width_m)
    }

    /// The line `id` belongs to made again from `points` (its own, joined, when `None`), with `amount_m` and `width_m` where given.
    fn remake_line(
        &mut self,
        id: ItemId,
        points: Option<&[GeoPoint]>,
        amount_m: Option<f64>,
        width_m: Option<f64>,
    ) -> Result<(Vec<ItemId>, Vec<Affected>), EditError> {
        self.no_open_edit()?;
        let members = self.line_items(id)?;
        let first = self.items[&members[0]].clone();
        if !is_line_kind(&first.kind) {
            return Err(not_a_line(&first.kind));
        }
        let joined;
        let points = match points {
            Some(p) => p,
            None => {
                joined = self.line_points(id)?;
                &joined
            }
        };
        let group = first.group;
        let mut params = first.params.clone();
        let mut max_delta_m = first.max_delta_m;
        if let Some(a) = amount_m {
            params.insert("amount_m".into(), a);
            if a.is_finite() {
                max_delta_m = max_delta_m.max(a).min(planet_world_def::item::MAX_DELTA_LIMIT_M);
            }
        }
        if let Some(w) = width_m {
            params.insert("width_m".into(), w);
        }
        let template = NewItem {
            body: first.body,
            surface: first.surface.clone(),
            layer: first.layer.clone(),
            priority: first.priority,
            kind: first.kind.clone(),
            anchor: first.anchor,
            reach_m: first.reach_m,
            max_delta_m,
            params,
            name: first.name.clone(),
            notes: first.notes.clone(),
            points: Vec::new(),
            group: None,
            part: None,
            mask_layer: None,
            strokes: Vec::new(),
        };
        let news = self.line_news(&template, points, group)?;
        let mut steps = Vec::new();
        for (k, new) in news.into_iter().enumerate() {
            steps.push(match members.get(k) {
                Some(existing) => GroupStep::Change(*existing, new),
                None => GroupStep::Put(new),
            });
        }
        for surplus in members.iter().skip(steps.len()) {
            steps.push(GroupStep::Delete(*surplus));
        }
        self.group(steps)
    }

    /// Delete the line `id` belongs to, all its parts, as one command.
    pub fn delete_line(&mut self, id: ItemId) -> Result<Vec<Affected>, EditError> {
        self.no_open_edit()?;
        let kind = &self.items.get(&id).ok_or(EditError::NoSuchItem(id))?.kind;
        if !is_line_kind(kind) {
            return Err(not_a_line(kind));
        }
        let steps = self.line_items(id)?.into_iter().map(GroupStep::Delete).collect();
        self.group(steps).map(|(_, affected)| affected)
    }

    // ----- the brush (ADR 0070 point 3, VIEW-035)

    /// Add a brush stroke as one command. The stroke is resampled and cut into strokes of at most 64 points ([`crate::brush::split`]);
    /// each piece joins the first of the brush items in `open` (the items this session painted into) that is in the layer of `template`
    /// and has room and reach for it, else starts a new item anchored at its first point. The items the command puts share one group
    /// (consecutive parts) when there are several; the items it extends keep theirs. A new item's bound on the change is the exact sum of
    /// its strengths, an extended item's is raised to hold the sum. `template` gives the body, surface, layer and priority. Returns the ids of
    /// the items the command put or changed, and the places to refresh.
    pub fn add_stroke(
        &mut self,
        template: NewItem,
        stroke: &crate::brush::BrushStroke,
        open: &[ItemId],
    ) -> Result<(Vec<ItemId>, Vec<Affected>), EditError> {
        use crate::brush;
        self.no_open_edit()?;
        let radius = self.radius_of(template.body)?;
        let pieces = brush::split(stroke, radius);
        if pieces.is_empty() {
            return Err(EditError::Geometry(PolylineError::Count { need_min: 1, got: 0 }));
        }
        // The working copies: the open items of the layer first (as they are), then the items this command starts.
        struct Work {
            existing: Option<ItemId>,
            item: NewItem,
            changed: bool,
            /// What the item holds now, kept up to date as pieces join it (so a long drag does not read every point again for each piece).
            fill: brush::Fill,
        }
        let mut work: Vec<Work> = Vec::new();
        for id in open {
            if let Some(item) =
                self.items.get(id).filter(|i| i.kind == brush::BRUSH_KIND && i.layer == template.layer && i.body == template.body)
            {
                if work.iter().all(|w| w.existing != Some(*id)) {
                    let anchor = (item.anchor.latitude_deg, item.anchor.longitude_deg);
                    let fill = brush::Fill::of(&item.strokes, anchor, radius);
                    work.push(Work { existing: Some(*id), item: new_of(item), changed: false, fill });
                }
            }
        }
        for piece in &pieces {
            let part = brush::to_item_stroke(piece);
            let anchor_of = |n: &NewItem| (n.anchor.latitude_deg, n.anchor.longitude_deg);
            let joined = |w: &Work| {
                let with = w.fill.with(&part, anchor_of(&w.item), radius);
                (!w.item.strokes.is_empty() && with.fits(w.item.reach_m)).then_some(with)
            };
            if let Some((w, with)) = work.iter_mut().find_map(|w| joined(w).map(|f| (w, f))) {
                w.fill = with;
                w.item.strokes.push(part);
                w.item.max_delta_m =
                    w.item.max_delta_m.max(brush::strength_sum(&w.item.strokes)).min(planet_world_def::item::MAX_DELTA_LIMIT_M);
                w.changed = true;
                continue;
            }
            // A new item: anchored at the piece's first point, as the file spells it.
            let first = piece.points[0].canonical();
            let anchor = Anchor { latitude_deg: first.lat_deg, longitude_deg: first.lon_deg, ..template.anchor };
            let (far, radius_max) = brush::extent(first.dir(), std::slice::from_ref(&part), radius);
            let item = NewItem {
                anchor,
                reach_m: brush::new_reach_m(far, radius_max),
                max_delta_m: part.strength_m,
                params: BTreeMap::new(),
                kind: brush::BRUSH_KIND.to_string(),
                points: Vec::new(),
                group: None,
                part: None,
                mask_layer: None,
                strokes: vec![part],
                ..template.clone()
            };
            let fill = brush::Fill::of(&item.strokes, (item.anchor.latitude_deg, item.anchor.longitude_deg), radius);
            work.push(Work { existing: None, item, changed: true, fill });
        }
        let new_count = work.iter().filter(|w| w.existing.is_none()).count();
        let group = (new_count > 1).then(|| self.ids.next_id());
        let mut steps = Vec::new();
        let mut touched_existing = Vec::new();
        let mut part_index = 0u32;
        for w in work {
            match w.existing {
                Some(id) if w.changed => {
                    touched_existing.push(id);
                    steps.push(GroupStep::Change(id, w.item));
                }
                Some(_) => {}
                None => {
                    let part = group.map(|_| part_index);
                    part_index += 1;
                    steps.push(GroupStep::Put(NewItem { group, part, ..w.item }));
                }
            }
        }
        let (put, affected) = self.group(steps)?;
        let mut touched = touched_existing;
        touched.extend(put);
        Ok((touched, affected))
    }

    /// Put a region (a `region` made like `template`, with its surface type and mask in the parameters and `mask_layer`) over `points`.
    /// A region cannot be split (a mask of pieces is not the mask): one beyond the reach of an item is refused with the limit.
    pub fn put_region(&mut self, template: NewItem, points: &[GeoPoint]) -> Result<(ItemId, Vec<Affected>), EditError> {
        self.no_open_edit()?;
        let new = self.region_new(&template, points)?;
        self.put(new)
    }

    /// Give the region `id` new points, keeping its type, mask and name: one change.
    pub fn set_region_points(&mut self, id: ItemId, points: &[GeoPoint]) -> Result<Vec<Affected>, EditError> {
        self.no_open_edit()?;
        let item = self.items.get(&id).ok_or(EditError::NoSuchItem(id))?.clone();
        let template = NewItem {
            body: item.body,
            surface: item.surface.clone(),
            layer: item.layer.clone(),
            priority: item.priority,
            kind: item.kind.clone(),
            anchor: item.anchor,
            reach_m: item.reach_m,
            max_delta_m: item.max_delta_m,
            params: item.params.clone(),
            name: item.name.clone(),
            notes: item.notes.clone(),
            points: Vec::new(),
            group: None,
            part: None,
            mask_layer: item.mask_layer.clone(),
            strokes: Vec::new(),
        };
        let new = self.region_new(&template, points)?;
        self.change(id, |i| {
            i.anchor = new.anchor;
            i.reach_m = new.reach_m;
            i.points = new.points.clone();
        })
    }

    fn region_new(&self, template: &NewItem, points: &[GeoPoint]) -> Result<NewItem, EditError> {
        let radius = self.radius_of(template.body)?;
        if template.kind != "region" {
            return Err(EditError::Invalid(ItemFileError { key: "kind".into(), why: format!("a {} is not a region", template.kind) }));
        }
        let points: Vec<GeoPoint> = points.iter().map(|p| p.canonical()).collect();
        let points = points.as_slice();
        polyline::validate_region(points, radius)?;
        Ok(NewItem {
            anchor: Anchor { latitude_deg: points[0].lat_deg, longitude_deg: points[0].lon_deg, ..template.anchor },
            reach_m: polyline::extent_m(points, radius) + polyline::REACH_SLACK_M,
            points: points.iter().map(|p| (p.lat_deg, p.lon_deg)).collect(),
            group: None,
            part: None,
            ..template.clone()
        })
    }

    // ----- a drag: many changes, one command

    /// Begin a drag of an item: the changes that follow are applied to the definition at once (the editor shows them) and written to the
    /// file once, when the drag ends, as one command.
    pub fn begin_edit(&mut self, id: ItemId) -> Result<(), EditError> {
        self.no_open_edit()?;
        let before = self.items.get(&id).cloned().ok_or(EditError::NoSuchItem(id))?;
        self.open = Some(OpenEdit { now: before.clone(), before });
        Ok(())
    }

    /// One step of the open drag: `f` edits the item as it is now. The definition changes; no file is written. Returns the places the
    /// step changed (the item's anchor before and after the step). A step the item cannot take (an invalid number) is refused and leaves
    /// the drag as it was.
    pub fn edit(&mut self, f: impl FnOnce(&mut Item)) -> Result<Vec<Affected>, EditError> {
        let open = self.open.as_ref().ok_or(EditError::NoEditOpen)?;
        let mut next = open.now.clone();
        f(&mut next);
        let next = Item { id: open.now.id, body: open.now.body, ..next }.canonical();
        next.validate()?;
        let affected = vec![affected_of(&open.now), affected_of(&next)];
        next.put_into(&mut self.def).map_err(EditError::from)?;
        self.revision += 1;
        self.note_changed(next.id);
        self.items.insert(next.id, next.clone());
        self.open.as_mut().expect("open").now = next;
        Ok(affected)
    }

    /// End the drag: the file is written once and the whole drag is one command (none when the item is back where it was).
    pub fn end_edit(&mut self) -> Result<Vec<Affected>, EditError> {
        let open = self.open.take().ok_or(EditError::NoEditOpen)?;
        if open.now == open.before {
            return Ok(Vec::new());
        }
        let command = Command::one(Some(open.before.clone()), Some(open.now.clone()));
        // The definition holds the end of the drag already; only the file is left to write.
        if let Err(e) = self.store.put(&open.now) {
            self.open = Some(open);
            return Err(e.into());
        }
        let affected = command.affected();
        self.record(command);
        Ok(affected)
    }

    /// Cancel the drag: the item is as it was before it began.
    pub fn cancel_edit(&mut self) -> Result<Vec<Affected>, EditError> {
        // The item goes back first: a refusal (which cannot happen for an item that was accepted before) would leave the drag open.
        let open = self.open.as_ref().ok_or(EditError::NoEditOpen)?;
        open.before.put_into(&mut self.def).map_err(EditError::from)?;
        self.revision += 1;
        let open = self.open.take().expect("open");
        let affected = vec![affected_of(&open.now), affected_of(&open.before)];
        self.note_changed(open.before.id);
        self.items.insert(open.before.id, open.before);
        Ok(affected)
    }

    // ----- undo and redo

    /// Take back the last command, files included. `None` when there is none; an open drag is an error.
    pub fn undo(&mut self) -> Result<Option<Vec<Affected>>, EditError> {
        self.no_open_edit()?;
        let Some(command) = self.undo.pop() else { return Ok(None) };
        let inverse = command.inverse();
        match self.run(&inverse) {
            Ok(affected) => {
                self.redo.push(command);
                Ok(Some(affected))
            }
            Err(e) => {
                self.undo.push(command);
                Err(e)
            }
        }
    }

    /// Do again the command that was last undone, files included.
    pub fn redo(&mut self) -> Result<Option<Vec<Affected>>, EditError> {
        self.no_open_edit()?;
        let Some(command) = self.redo.pop() else { return Ok(None) };
        match self.run(&command) {
            Ok(affected) => {
                self.undo.push(command);
                Ok(Some(affected))
            }
            Err(e) => {
                self.redo.push(command);
                Err(e)
            }
        }
    }

    // ----- the one place state changes

    fn no_open_edit(&self) -> Result<(), EditError> {
        if !self.inconsistent.is_empty() {
            return Err(EditError::Inconsistent { ids: self.inconsistent.clone() });
        }
        if self.open.is_some() {
            Err(EditError::EditOpen)
        } else {
            Ok(())
        }
    }

    fn record(&mut self, command: Command) {
        self.undo.push(command);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Bring the store, the definition and the item copy to the state after `command`, step by step. A failure leaves everything as it
    /// was: the steps done before it are taken back, the index refuses an item before it changes anything, and a store failure puts the
    /// definition back.
    fn run(&mut self, command: &Command) -> Result<Vec<Affected>, EditError> {
        self.revision += 1;
        for (k, step) in command.steps.iter().enumerate() {
            if let Err(e) = self.run_step(step) {
                // Take back the steps already done; one that cannot be taken back is named, never swallowed. So is the failing step
                // itself when it could not even restore its own item.
                let (cause, mut left) = match &e {
                    EditError::RollbackFailed { cause, ids } => (cause.clone(), ids.clone()),
                    other => (other.to_string(), Vec::new()),
                };
                let mut earlier: Vec<ItemId> = Vec::new();
                for done in command.steps[..k].iter().rev() {
                    if self.run_step(&done.inverse()).is_err() {
                        earlier.push(done.id());
                    }
                }
                earlier.reverse();
                left.splice(0..0, earlier);
                if left.is_empty() {
                    return Err(e);
                }
                self.inconsistent = left.clone();
                return Err(EditError::RollbackFailed { cause, ids: left });
            }
        }
        Ok(command.affected())
    }

    fn run_step(&mut self, step: &Step) -> Result<(), EditError> {
        let id = step.id();
        let current = self.items.get(&id).cloned();
        match (&step.after, current) {
            (Some(after), current) => {
                after.put_into(&mut self.def).map_err(EditError::from)?;
                if let Err(e) = self.store.put(after) {
                    match &current {
                        Some(item) => {
                            // Putting the item back is refused only if the index changed meanwhile; then it is the item left on the
                            // after side, and the caller is told so.
                            if let Err(restore) = item.put_into(&mut self.def) {
                                return Err(EditError::RollbackFailed {
                                    cause: format!("{e}; putting the item back in the definition was refused: {restore:?}"),
                                    ids: vec![id],
                                });
                            }
                        }
                        None => {
                            self.def.remove_item(after.body, id);
                        }
                    }
                    return Err(e.into());
                }
                self.note_changed(id);
                if self.items.insert(id, after.clone()).is_none() {
                    self.count_changed(after.body, 1);
                }
            }
            (None, Some(item)) => {
                self.store.delete(item.body, id)?;
                self.def.remove_item(item.body, id);
                self.note_changed(id);
                if self.items.remove(&id).is_some() {
                    self.count_changed(item.body, -1);
                }
            }
            (None, None) => {}
        }
        Ok(())
    }
}
