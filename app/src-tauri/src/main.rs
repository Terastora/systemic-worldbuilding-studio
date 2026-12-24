// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Thin Tauri layer: commands and events over sws-core. No logic lives here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};

use sws_core::{
    Attached, Attachment, AttachmentEdit, BackupInfo, CanonStatus, Category, ChangeOp, Checked,
    Copier, CoreError, CoreEvent, DateLook, DatePlace, DeleteOutcome, Entry, EntryFiles,
    EntryPatch, EntrySummary, EventSink, Explained, ExportInfo, FieldDef, FiledMatches, Filing,
    Folders, Framing, Graph, GraphPreset, GraphQuery, HistoryInfo, LinkTarget, Moment, PastEntry,
    Picture, Related, RelatedPair, RelationshipPatch, RelationshipType, Revision, SavedEntry,
    SearchQuery, SearchResults, Session, TimelineInfo, TypeInfo, UniverseInfo, UniverseSummary,
    UnusedFiles, Upload, ViewAt, ViewDate,
};
use tauri::{AppHandle, Emitter, Manager, State};

mod closing;
use closing::{Closing, Request, Watch};

/// Read-held while a backup, restore, export or the copy of the entries runs, or a file is stored: the app waits for it before it ends.
static WORKING: RwLock<()> = RwLock::new(());

fn working() -> std::sync::RwLockReadGuard<'static, ()> {
    WORKING.read().unwrap_or_else(|e| e.into_inner())
}

/// The session (open universe + recent list) lives in sws-core, where it is tested.
struct AppState(Mutex<Session>);

/// Writes the entries as files, from a thread of its own.
static COPIER: LazyLock<Copier> = LazyLock::new(Copier::default);

/// Forwards core change events to the UI as the `core-event` event.
struct TauriSink(AppHandle);
impl EventSink for TauriSink {
    fn emit(&self, event: CoreEvent) {
        if let Err(e) = self.0.emit("core-event", event) {
            eprintln!("failed to deliver core-event: {e}");
        }
    }
}

/// A relative path would resolve against the app's working directory, which the author never sees.
fn absolute(path: &str) -> Result<&Path, CoreError> {
    // Windows' "Copy as path" puts quotes around it.
    let p = Path::new(path.trim().trim_matches('"'));
    if p.is_absolute() {
        Ok(p)
    } else {
        Err(CoreError::Io(format!(
            "choose a full folder path (for example F:\\Worlds), not '{path}'"
        )))
    }
}

fn session<'a>(state: &'a State<AppState>) -> std::sync::MutexGuard<'a, Session> {
    state.0.lock().expect("session lock")
}

// `async`: commands run off the UI thread, so a long duplicate or a slow drive never freezes the window.

#[tauri::command(async)]
fn list_universes(
    state: State<'_, AppState>,
    show_archived: bool,
) -> Result<Vec<UniverseSummary>, CoreError> {
    Ok(session(&state).list(show_archived))
}

#[tauri::command(async)]
fn create_universe(
    app: AppHandle,
    state: State<'_, AppState>,
    parent: String,
    name: String,
    template: Option<String>,
    year_days: Option<u32>,
) -> Result<UniverseInfo, CoreError> {
    let template = template.as_deref().map(absolute).transpose()?;
    // Checked first so a bad value can't leave a half-made universe behind.
    year_days.map(sws_core::check_year_days).transpose()?;
    let mut s = session(&state);
    let info = s.create(absolute(&parent)?, &name, template, &TauriSink(app))?;
    if let Some(days) = year_days {
        s.with_current(|u| u.set_calendar_year_days(days))?;
    }
    Ok(info)
}

#[tauri::command(async)]
fn open_universe(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<UniverseInfo, CoreError> {
    session(&state).open(absolute(&path)?, &TauriSink(app))
}

#[tauri::command(async)]
fn close_universe(app: AppHandle, state: State<'_, AppState>) -> Result<(), CoreError> {
    let _working = working(); // before the page hears that the universe is closed
    let open = open_folder(&state);
    let unwritten = {
        let mut s = session(&state);
        let unwritten = COPIER.leave(&s, sws_core::QUICK);
        s.close(&TauriSink(app));
        unwritten
    };
    let backed_up = match open {
        Some((dir, keep)) => sws_core::auto_backup(&dir, keep, false)
            .map(|_| ())
            .map_err(|e| {
                CoreError::Io(format!(
                    "your work is saved, but the automatic backup failed: {e}"
                ))
            }),
        None => Ok(()),
    };
    if let Some(dir) = unwritten {
        sws_core::write_last(&dir, sws_core::QUICK);
    }
    backed_up
}

/// The open universe's folder and how many automatic backups to keep. Backups then run without the lock,
/// so they never hold up a save.
fn open_folder(state: &State<AppState>) -> Option<(PathBuf, u32)> {
    let s = session(state);
    Some((PathBuf::from(s.current()?.path), s.backups_kept()))
}

#[tauri::command(async)]
fn duplicate_universe(state: State<'_, AppState>, path: String) -> Result<UniverseInfo, CoreError> {
    session(&state).duplicate(absolute(&path)?)
}

#[tauri::command(async)]
fn rename_universe(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    name: String,
) -> Result<UniverseInfo, CoreError> {
    session(&state).rename(absolute(&path)?, &name, &TauriSink(app))
}

#[tauri::command(async)]
fn set_archived(state: State<'_, AppState>, path: String, archived: bool) -> Result<(), CoreError> {
    session(&state).set_archived(absolute(&path)?, archived)
}

#[tauri::command(async)]
fn forget_universe(state: State<'_, AppState>, path: String) -> Result<(), CoreError> {
    session(&state).forget(Path::new(&path))
}

// Workspace reads on the open universe.

#[tauri::command(async)]
fn list_timelines(state: State<'_, AppState>) -> Result<Vec<TimelineInfo>, CoreError> {
    session(&state).with_current(|u| u.timelines())
}

#[tauri::command(async)]
fn list_categories(
    state: State<'_, AppState>,
    timeline: String,
    at: Option<ViewAt>,
) -> Result<Vec<Category>, CoreError> {
    session(&state).as_of(at.as_ref(), |u| u.categories(&timeline))
}

#[tauri::command(async)]
fn list_entries(
    state: State<'_, AppState>,
    timeline: String,
    type_id: String,
    at: Option<ViewAt>,
) -> Result<Vec<EntrySummary>, CoreError> {
    session(&state).as_of(at.as_ref(), |u| u.entries(&timeline, &type_id))
}

#[tauri::command(async)]
fn get_entry(
    state: State<'_, AppState>,
    timeline: String,
    id: String,
    at: Option<ViewAt>,
) -> Result<Option<Entry>, CoreError> {
    session(&state).as_of(at.as_ref(), |u| u.entry(&timeline, &id))
}

// Entries (#9).

#[tauri::command(async)]
fn create_entry(
    state: State<'_, AppState>,
    type_id: String,
    timeline: String,
    name: String,
) -> Result<Entry, CoreError> {
    session(&state).with_current(|u| u.create_entry(&type_id, &timeline, &name))
}

#[tauri::command(async)]
fn update_entry(
    state: State<'_, AppState>,
    timeline: String,
    id: String,
    patch: EntryPatch,
) -> Result<SavedEntry, CoreError> {
    session(&state).with_current(|u| u.update_entry(&timeline, &id, &patch))
}

#[tauri::command(async)]
fn set_aliases(
    state: State<'_, AppState>,
    id: String,
    aliases: Vec<String>,
) -> Result<(), CoreError> {
    session(&state).with_current(|u| u.set_aliases(&id, &aliases))
}

#[tauri::command(async)]
fn set_tags(state: State<'_, AppState>, id: String, tags: Vec<String>) -> Result<(), CoreError> {
    session(&state).with_current(|u| u.set_tags(&id, &tags))
}

#[tauri::command(async)]
fn archive_entry(state: State<'_, AppState>, id: String) -> Result<(), CoreError> {
    session(&state).with_current(|u| u.archive_entry(&id))
}

#[tauri::command(async)]
fn restore_entry(state: State<'_, AppState>, id: String) -> Result<(), CoreError> {
    session(&state).with_current(|u| u.restore_entry(&id))
}

#[tauri::command(async)]
fn list_archived(
    state: State<'_, AppState>,
    timeline: String,
    type_id: String,
    at: Option<ViewAt>,
) -> Result<Vec<EntrySummary>, CoreError> {
    session(&state).as_of(at.as_ref(), |u| u.archived_entries(&timeline, &type_id))
}

#[tauri::command(async)]
fn delete_entry(state: State<'_, AppState>, id: String) -> Result<DeleteOutcome, CoreError> {
    session(&state).with_current(|u| u.delete_entry(&id))
}

#[tauri::command(async)]
fn list_link_targets(
    state: State<'_, AppState>,
    timeline: String,
    type_id: Option<String>,
) -> Result<Vec<EntrySummary>, CoreError> {
    session(&state).with_current(|u| u.link_targets(&timeline, type_id.as_deref()))
}

#[tauri::command(async)]
fn find_entries(
    state: State<'_, AppState>,
    timeline: String,
    text: String,
    types: Option<Vec<String>>,
) -> Result<Vec<LinkTarget>, CoreError> {
    session(&state)
        .with_current(|u| u.find_entries(&timeline, &text, types.as_deref().unwrap_or_default()))
}

// Folders. Every change returns what it did, for `undo_filing`.

#[tauri::command(async)]
fn folders(
    state: State<'_, AppState>,
    timeline: String,
    at: Option<ViewAt>,
) -> Result<Folders, CoreError> {
    session(&state).as_of(at.as_ref(), |u| u.folders(&timeline))
}

/// `folder`: null for the entries that are in none.
#[tauri::command(async)]
fn folder_entries(
    state: State<'_, AppState>,
    timeline: String,
    folder: Option<String>,
    at: Option<ViewAt>,
) -> Result<Vec<EntrySummary>, CoreError> {
    session(&state).as_of(at.as_ref(), |u| {
        u.folder_entries(&timeline, folder.as_deref())
    })
}

#[tauri::command(async)]
fn filter_filed(
    state: State<'_, AppState>,
    timeline: String,
    text: String,
    at: Option<ViewAt>,
) -> Result<FiledMatches, CoreError> {
    session(&state).as_of(at.as_ref(), |u| u.filter_filed(&timeline, &text))
}

#[tauri::command(async)]
fn create_folder(
    state: State<'_, AppState>,
    name: String,
    parent: Option<String>,
) -> Result<Filing, CoreError> {
    session(&state).with_current(|u| u.create_folder(&name, parent.as_deref()))
}

#[tauri::command(async)]
fn rename_folder(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> Result<Filing, CoreError> {
    session(&state).with_current(|u| u.rename_folder(&id, &name))
}

/// `to`: null takes them out of every folder.
#[tauri::command(async)]
fn move_to_folder(
    state: State<'_, AppState>,
    entries: Vec<String>,
    folders: Vec<String>,
    to: Option<String>,
) -> Result<Filing, CoreError> {
    session(&state).with_current(|u| u.move_to_folder(&entries, &folders, to.as_deref()))
}

#[tauri::command(async)]
fn delete_folder(state: State<'_, AppState>, id: String) -> Result<Filing, CoreError> {
    session(&state).with_current(|u| u.delete_folder(&id))
}

#[tauri::command(async)]
fn undo_filing(state: State<'_, AppState>, filing: Filing) -> Result<Filing, CoreError> {
    session(&state).with_current(|u| u.undo_filing(&filing))
}

// Kinds of relationship and relationships (#21).

#[tauri::command(async)]
fn relationship_types(state: State<'_, AppState>) -> Result<Vec<RelationshipType>, CoreError> {
    session(&state).with_current(|u| u.relationship_types())
}

#[tauri::command(async)]
fn save_relationship_type(
    state: State<'_, AppState>,
    kind: RelationshipType,
) -> Result<RelationshipType, CoreError> {
    session(&state).with_current(|u| u.save_relationship_type(&kind))
}

#[tauri::command(async)]
fn preview_relationship_type(
    state: State<'_, AppState>,
    kind: RelationshipType,
) -> Result<Vec<ChangeOp>, CoreError> {
    session(&state).with_current(|u| u.preview_relationship_type(&kind))
}

#[tauri::command(async)]
fn delete_relationship_type(state: State<'_, AppState>, id: String) -> Result<(), CoreError> {
    session(&state).with_current(|u| u.delete_relationship_type(&id))
}

#[tauri::command(async)]
fn relationships(
    state: State<'_, AppState>,
    timeline: String,
    entry: String,
    at: Option<ViewAt>,
) -> Result<Vec<Related>, CoreError> {
    session(&state).as_of(at.as_ref(), |u| u.relationships(&timeline, &entry))
}

#[tauri::command(async)]
fn chronology(
    state: State<'_, AppState>,
    timeline: String,
    entry: String,
    at: Option<ViewAt>,
) -> Result<Vec<Moment>, CoreError> {
    session(&state).as_of(at.as_ref(), |u| u.chronology(&timeline, &entry))
}

/// A few examples of how a kind reads, for its editor.
#[tauri::command(async)]
fn relationships_of_kind(
    state: State<'_, AppState>,
    timeline: String,
    kind: String,
    limit: u32,
) -> Result<Vec<RelatedPair>, CoreError> {
    session(&state).with_current(|u| u.relationships_of_kind(&timeline, &kind, limit))
}

#[tauri::command(async)]
fn add_relationship(
    state: State<'_, AppState>,
    timeline: String,
    entry: String,
    kind: String,
    inverse: bool,
    other: String,
) -> Result<Related, CoreError> {
    session(&state).with_current(|u| u.add_relationship(&timeline, &entry, &kind, inverse, &other))
}

#[tauri::command(async)]
fn update_relationship(
    state: State<'_, AppState>,
    timeline: String,
    entry: String,
    id: String,
    patch: RelationshipPatch,
) -> Result<Related, CoreError> {
    session(&state).with_current(|u| u.update_relationship(&timeline, &entry, &id, &patch))
}

#[tauri::command(async)]
fn remove_relationship(
    state: State<'_, AppState>,
    timeline: String,
    id: String,
) -> Result<(), CoreError> {
    session(&state).with_current(|u| u.remove_relationship(&timeline, &id))
}

#[tauri::command(async)]
fn inherit_relationship(
    state: State<'_, AppState>,
    timeline: String,
    id: String,
) -> Result<(), CoreError> {
    session(&state).with_current(|u| u.inherit_relationship(&timeline, &id))
}

#[tauri::command(async)]
fn neighbourhood(
    state: State<'_, AppState>,
    timeline: String,
    query: GraphQuery,
) -> Result<Graph, CoreError> {
    session(&state).with_current(|u| u.neighbourhood(&timeline, &query))
}

#[tauri::command(async)]
fn graph_presets(state: State<'_, AppState>) -> Result<Vec<GraphPreset>, CoreError> {
    session(&state).with_current(|u| u.graph_presets())
}

#[tauri::command(async)]
fn save_graph_preset(
    state: State<'_, AppState>,
    preset: GraphPreset,
) -> Result<GraphPreset, CoreError> {
    session(&state).with_current(|u| u.save_graph_preset(&preset))
}

#[tauri::command(async)]
fn delete_graph_preset(state: State<'_, AppState>, id: String) -> Result<(), CoreError> {
    session(&state).with_current(|u| u.delete_graph_preset(&id))
}

#[tauri::command(async)]
fn search(
    state: State<'_, AppState>,
    timeline: String,
    query: SearchQuery,
) -> Result<SearchResults, CoreError> {
    session(&state).with_current(|u| u.search(&timeline, &query))
}

#[tauri::command(async)]
fn list_tags(state: State<'_, AppState>) -> Result<Vec<String>, CoreError> {
    session(&state).with_current(|u| u.tags())
}

#[tauri::command(async)]
fn list_canon_statuses(state: State<'_, AppState>) -> Result<Vec<CanonStatus>, CoreError> {
    session(&state).with_current(|u| u.canon_statuses())
}

/// The world as of a date (#26): its words, and the years around it. Every command that reads what is in the world
/// takes that date as `at`; see tests/reading.rs.
#[tauri::command(async)]
fn view_date(state: State<'_, AppState>, at: ViewAt) -> Result<ViewDate, CoreError> {
    session(&state).with_current(|u| u.view_date(&at))
}

/// The same for a date that stands somewhere already.
#[tauri::command(async)]
fn view_date_of(state: State<'_, AppState>, place: DatePlace) -> Result<ViewDate, CoreError> {
    session(&state).with_current(|u| u.view_date_of(&place))
}

/// How words typed as a date are understood, for the box they are typed in.
#[tauri::command(async)]
fn look_at_date(
    state: State<'_, AppState>,
    text: String,
    place: DatePlace,
) -> Result<DateLook, CoreError> {
    session(&state).with_current(|u| u.look_at_date(&text, &place))
}

// Revision history (#10).

#[tauri::command(async)]
fn entry_history(
    state: State<'_, AppState>,
    timeline: String,
    id: String,
) -> Result<Vec<Revision>, CoreError> {
    session(&state).with_current(|u| u.entry_history(&timeline, &id))
}

#[tauri::command(async)]
fn past_entry(
    state: State<'_, AppState>,
    timeline: String,
    id: String,
    seq: i64,
) -> Result<PastEntry, CoreError> {
    session(&state).with_current(|u| u.past_entry(&timeline, &id, seq))
}

#[tauri::command(async)]
fn restore_revision(
    state: State<'_, AppState>,
    timeline: String,
    id: String,
    seq: i64,
    archiving: bool,
) -> Result<SavedEntry, CoreError> {
    session(&state).with_current(|u| u.restore_revision(&timeline, &id, seq, archiving))
}

#[tauri::command(async)]
fn history_info(state: State<'_, AppState>) -> Result<HistoryInfo, CoreError> {
    session(&state).with_current(|u| u.history_info())
}

#[tauri::command(async)]
fn history_older_than(state: State<'_, AppState>, days: u32) -> Result<HistoryInfo, CoreError> {
    session(&state).with_current(|u| u.history_older_than(days))
}

#[tauri::command(async)]
fn set_history_days(
    state: State<'_, AppState>,
    days: Option<u32>,
) -> Result<HistoryInfo, CoreError> {
    session(&state).with_current(|u| u.set_history_days(days))
}

// The entries as files.

#[tauri::command(async)]
fn entry_files(state: State<'_, AppState>) -> Result<EntryFiles, CoreError> {
    session(&state).with_current(|u| COPIER.entry_files(u))
}

#[tauri::command(async)]
fn set_entry_files(state: State<'_, AppState>, on: bool) -> Result<EntryFiles, CoreError> {
    session(&state).with_current(|u| COPIER.switch(u, on))
}

// Pictures (#24).

#[tauri::command(async)]
fn list_pictures(state: State<'_, AppState>) -> Result<HashMap<String, Option<String>>, CoreError> {
    session(&state).pictures()
}

#[tauri::command(async)]
fn list_framings(state: State<'_, AppState>) -> Result<HashMap<String, Framing>, CoreError> {
    session(&state).framings()
}

#[tauri::command(async)]
fn set_framing(
    state: State<'_, AppState>,
    owner: String,
    sha256: String,
    framing: Framing,
) -> Result<(), CoreError> {
    session(&state).set_framing(&owner, &sha256, &framing)
}

/// The page sends the file itself, after one line of JSON: `[owner or entry id, file name]`.
fn sent<'a>(request: &'a tauri::ipc::Request) -> Result<(String, String, &'a [u8]), CoreError> {
    let bad = || CoreError::Io("the file did not arrive".into());
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else {
        return Err(bad());
    };
    let line = body.iter().position(|b| *b == b'\n').ok_or_else(bad)?;
    let (to, filename) = serde_json::from_slice(&body[..line]).map_err(|_| bad())?;
    Ok((to, filename, &body[line + 1..]))
}

#[tauri::command(async)]
fn set_picture(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<(), CoreError> {
    let _working = working();
    let (owner, filename, bytes) = sent(&request)?;
    let before = session(&state).current();
    // Decoded before the lock is taken: a big photo must not hold up a save.
    let picture = Picture::read(&filename, bytes)?;
    let mut s = session(&state);
    // Those of the start page belong to no open universe.
    if owner != "start" && !owner.starts_with("dir:") {
        s.still_open(before)?;
    }
    s.set_picture(&owner, &picture)
}

#[tauri::command(async)]
fn clear_picture(state: State<'_, AppState>, owner: String) -> Result<(), CoreError> {
    session(&state).clear_picture(&owner)
}

#[tauri::command(async)]
fn picture_data(
    state: State<'_, AppState>,
    owner: String,
) -> Result<tauri::ipc::Response, CoreError> {
    let file = session(&state).picture_file(&owner)?;
    Ok(tauri::ipc::Response::new(std::fs::read(file)?))
}

#[tauri::command(async)]
fn unused_files(state: State<'_, AppState>) -> Result<UnusedFiles, CoreError> {
    session(&state).with_current(|u| u.unused_files())
}

/// `files`: their `file` from `unused_files`.
#[tauri::command(async)]
fn delete_unused_files(state: State<'_, AppState>, files: Vec<String>) -> Result<(), CoreError> {
    session(&state).with_current(|u| u.delete_unused_files(&files))
}

// Pictures and files attached to entries (#24).

#[tauri::command(async)]
fn attach(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<Attached, CoreError> {
    let _working = working();
    let (id, filename, bytes) = sent(&request)?;
    let before = session(&state).current();
    // Before the lock is taken, as for `set_picture`.
    let upload = Upload::read(&filename, bytes)?;
    let s = session(&state);
    s.still_open(before)?;
    let list = s.with_current(|u| u.attach(&id, &upload))?;
    let sha256 = upload.sha256().into();
    Ok(Attached { sha256, list })
}

/// `known`: the SHA-256s the page showed; what was attached since stays.
#[tauri::command(async)]
fn set_attachments(
    state: State<'_, AppState>,
    id: String,
    known: Vec<String>,
    list: Vec<AttachmentEdit>,
) -> Result<Vec<Attachment>, CoreError> {
    session(&state).with_current(|u| u.set_attachments(&id, &known, &list))
}

#[tauri::command(async)]
fn asset_data(
    state: State<'_, AppState>,
    sha256: String,
) -> Result<tauri::ipc::Response, CoreError> {
    let file = session(&state).with_current(|u| u.picture_path(&sha256))?;
    Ok(tauri::ipc::Response::new(sws_core::read_picture(&file)?))
}

/// Into the Downloads folder, which only this side knows; returns where the copy is.
#[tauri::command(async)]
fn save_copy(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    sha256: String,
) -> Result<String, CoreError> {
    let folder = app
        .path()
        .download_dir()
        .map_err(|_| CoreError::Refused("The Downloads folder can't be found".into()))?;
    let _working = working();
    let copy = session(&state).with_current(|u| u.copy_of(&id, &sha256))?;
    copy.save(&folder)
}

#[tauri::command(async)]
fn use_as_picture(
    state: State<'_, AppState>,
    owner: String,
    sha256: Option<String>,
) -> Result<(), CoreError> {
    session(&state).with_current(|u| u.use_as_picture(&owner, sha256.as_deref()))
}

// Backups (#12). None of these hold the session lock while they copy files.

#[tauri::command(async)]
fn list_backups(path: String) -> Result<Vec<BackupInfo>, CoreError> {
    Ok(sws_core::backups(absolute(&path)?))
}

/// `folder`: where to put it; the universe's own `backups/` if not given.
#[tauri::command(async)]
fn back_up(path: String, folder: Option<String>) -> Result<BackupInfo, CoreError> {
    let folder = folder.as_deref().map(absolute).transpose()?;
    let _working = working();
    sws_core::backup(absolute(&path)?, folder)
}

/// `folder`: where the restored universe's new folder goes; next to the original if not given.
#[tauri::command(async)]
fn restore_backup(
    state: State<'_, AppState>,
    archive: String,
    folder: Option<String>,
) -> Result<UniverseInfo, CoreError> {
    let folder = folder.as_deref().map(absolute).transpose()?;
    let _working = working();
    let info = sws_core::restore(absolute(&archive)?, folder)?;
    session(&state).remember(&info.path);
    Ok(info)
}

/// The open export (#13). `folder`: where its new folder goes; the universe's own `exports/` if not given.
#[tauri::command(async)]
fn export_universe(
    path: String,
    folder: Option<String>,
    history: bool,
) -> Result<ExportInfo, CoreError> {
    let folder = folder.as_deref().map(absolute).transpose()?;
    let _working = working();
    sws_core::export(absolute(&path)?, folder, history)
}

#[tauri::command(async)]
fn backups_kept(state: State<'_, AppState>) -> Result<u32, CoreError> {
    Ok(session(&state).backups_kept())
}

#[tauri::command(async)]
fn set_backups_kept(state: State<'_, AppState>, keep: u32) -> Result<(), CoreError> {
    session(&state).set_backups_kept(keep)
}

// Entity types (#8).

#[tauri::command(async)]
fn create_type(
    state: State<'_, AppState>,
    name: String,
    parent: Option<String>,
) -> Result<TypeInfo, CoreError> {
    session(&state).with_current(|u| u.create_type(&name, parent.as_deref()))
}

#[tauri::command(async)]
fn get_type(state: State<'_, AppState>, id: String) -> Result<TypeInfo, CoreError> {
    session(&state).with_current(|u| u.type_info(&id))
}

#[tauri::command(async)]
fn rename_type(state: State<'_, AppState>, id: String, name: String) -> Result<(), CoreError> {
    session(&state).with_current(|u| u.rename_type(&id, &name))
}

#[tauri::command(async)]
fn set_type_parent(
    state: State<'_, AppState>,
    id: String,
    parent: Option<String>,
) -> Result<(), CoreError> {
    session(&state).with_current(|u| u.set_type_parent(&id, parent.as_deref()))
}

#[tauri::command(async)]
fn delete_type(state: State<'_, AppState>, id: String) -> Result<(), CoreError> {
    session(&state).with_current(|u| u.delete_type(&id))
}

#[tauri::command(async)]
fn preview_type_change(
    state: State<'_, AppState>,
    id: String,
    fields: Vec<FieldDef>,
    base_version: i64,
) -> Result<Vec<ChangeOp>, CoreError> {
    session(&state).with_current(|u| u.preview_type_change(&id, &fields, base_version))
}

#[tauri::command(async)]
fn check_calculation(
    state: State<'_, AppState>,
    timeline: String,
    type_id: String,
    fields: Vec<FieldDef>,
    field_id: String,
) -> Result<Checked, CoreError> {
    session(&state).with_current(|u| u.check_calculation(&timeline, &type_id, &fields, &field_id))
}

#[tauri::command(async)]
fn with_new_key(
    state: State<'_, AppState>,
    type_id: String,
    fields: Vec<FieldDef>,
    field_id: String,
    key: String,
) -> Result<Vec<FieldDef>, CoreError> {
    session(&state).with_current(|u| u.with_new_key(&type_id, &fields, &field_id, &key))
}

#[tauri::command(async)]
fn explain_calculation(
    state: State<'_, AppState>,
    timeline: String,
    id: String,
    key: String,
    at: Option<ViewAt>,
) -> Result<Explained, CoreError> {
    session(&state).as_of(at.as_ref(), |u| u.explain_calculation(&timeline, &id, &key))
}

#[tauri::command(async)]
fn apply_type_change(
    state: State<'_, AppState>,
    id: String,
    fields: Vec<FieldDef>,
    base_version: i64,
) -> Result<TypeInfo, CoreError> {
    session(&state).with_current_mut(|u| u.apply_type_change(&id, &fields, base_version))
}

static CLOSING: Mutex<Closing> = Mutex::new(Closing::new());

fn closing() -> std::sync::MutexGuard<'static, Closing> {
    CLOSING.lock().unwrap_or_else(|e| e.into_inner())
}

/// After a close request, before `finish_close`: the page needs longer, for a file or an answer of the author's.
#[tauri::command(async)]
fn hold_close(window: tauri::Window) {
    if closing().hold(Instant::now()) {
        show(&window);
    }
}

/// After a close request: the window stays open.
#[tauri::command(async)]
fn cancel_close(window: tauri::Window) {
    if closing().cancel() {
        show(&window);
    }
}

/// A window closed from the taskbar can be minimized; what the page has to say must be seen.
fn show(window: &tauri::Window) {
    if window.is_minimized().unwrap_or(false) {
        let _ = window.unminimize();
    }
    let _ = window.set_focus();
}

/// The page has saved its waiting edits after a close request: close the window now.
/// The window goes at once; the app itself ends when the backup is written.
#[tauri::command(async)]
fn finish_close(window: tauri::Window, state: State<'_, AppState>) -> Result<(), String> {
    closing().answer(Instant::now());
    let _ = window.hide();
    if let Some((dir, keep)) = open_folder(&state)
        && let Err(e) = sws_core::auto_backup(&dir, keep, false)
    {
        eprintln!("automatic backup failed: {e}");
    }
    let unwritten = COPIER.leave(&session(&state), sws_core::QUICK);
    if let Some(dir) = unwritten {
        sws_core::write_last(&dir, sws_core::QUICK);
    }
    // Any other backup or restore still running, and a run of the copy, which ends early.
    let _done = WORKING.write().unwrap_or_else(|e| e.into_inner());
    closing().finish();
    window.close().map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        // Closing the window first asks the page to save waiting edits. It answers with finish_close, or calls it off
        // with cancel_close. If it never answers, the window closes anyway after five seconds; after hold_close or
        // finish_close (a file being stored, a backup on a drive that is gone) after ten minutes.
        .on_window_event(|window, event| {
            let tauri::WindowEvent::CloseRequested { api, .. } = event else {
                return;
            };
            let request = closing().request(Instant::now());
            if request == Request::Through {
                return;
            }
            api.prevent_close();
            let _ = window.emit("save-before-close", ());
            let Request::Ask(turn) = request else { return };
            let w = window.clone();
            std::thread::spawn(move || {
                loop {
                    // Not in the `match`: the lock would be kept while it sleeps.
                    let next = closing().watch(turn, Instant::now());
                    match next {
                        Watch::Wait(time) => std::thread::sleep(time),
                        Watch::Close => return drop(w.close()),
                        Watch::Gone => return,
                    }
                }
            });
        })
        .setup(|app| {
            let recent_file = app.path().app_config_dir()?.join("recent.json");
            app.manage(AppState(Mutex::new(Session::new(recent_file))));
            // The daily backup of a universe that stays open; core decides whether one is due.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(Duration::from_secs(600));
                    let _working = working();
                    if let Some((dir, keep)) = open_folder(&handle.state())
                        && let Err(e) = sws_core::auto_backup(&dir, keep, true)
                    {
                        eprintln!("daily backup failed: {e}");
                    }
                }
            });
            // The entries as files; core decides when. Not in the backup's thread, which can take minutes.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let sink = TauriSink(handle.clone());
                let ending = || closing().ending();
                loop {
                    std::thread::sleep(Duration::from_secs(10));
                    let _working = working();
                    let state: State<AppState> = handle.state();
                    COPIER.look(&state.0, Instant::now(), &ending, &sink);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_universes,
            create_universe,
            open_universe,
            close_universe,
            duplicate_universe,
            set_archived,
            rename_universe,
            forget_universe,
            list_timelines,
            list_categories,
            list_entries,
            get_entry,
            create_type,
            get_type,
            rename_type,
            set_type_parent,
            delete_type,
            preview_type_change,
            apply_type_change,
            check_calculation,
            explain_calculation,
            with_new_key,
            create_entry,
            update_entry,
            set_aliases,
            set_tags,
            archive_entry,
            restore_entry,
            list_archived,
            delete_entry,
            list_link_targets,
            find_entries,
            folders,
            folder_entries,
            filter_filed,
            create_folder,
            rename_folder,
            move_to_folder,
            delete_folder,
            undo_filing,
            relationship_types,
            save_relationship_type,
            preview_relationship_type,
            delete_relationship_type,
            relationships,
            chronology,
            relationships_of_kind,
            add_relationship,
            update_relationship,
            remove_relationship,
            inherit_relationship,
            neighbourhood,
            graph_presets,
            save_graph_preset,
            delete_graph_preset,
            search,
            list_tags,
            entry_history,
            past_entry,
            restore_revision,
            history_info,
            history_older_than,
            set_history_days,
            entry_files,
            set_entry_files,
            look_at_date,
            view_date,
            view_date_of,
            list_canon_statuses,
            list_pictures,
            list_framings,
            set_framing,
            set_picture,
            clear_picture,
            picture_data,
            unused_files,
            delete_unused_files,
            attach,
            set_attachments,
            asset_data,
            save_copy,
            use_as_picture,
            list_backups,
            back_up,
            restore_backup,
            export_universe,
            backups_kept,
            set_backups_kept,
            hold_close,
            cancel_close,
            finish_close
        ])
        .run(tauri::generate_context!())
        .expect("error while running the application");
}

#[cfg(test)]
mod tests {
    use super::absolute;

    #[test]
    fn relative_and_empty_paths_are_refused() {
        assert!(absolute("").is_err());
        assert!(absolute("My World").is_err());
        assert!(absolute(r".\My World").is_err());
        let abs = if cfg!(windows) {
            r"C:\Worlds\My World"
        } else {
            "/worlds/my world"
        };
        assert_eq!(absolute(abs).unwrap(), std::path::Path::new(abs));
        let quoted = format!("\"{abs}\"");
        assert_eq!(absolute(&quoted).unwrap(), std::path::Path::new(abs));
    }
}
