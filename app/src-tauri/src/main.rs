// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Thin Tauri layer: commands and events over sws-core. No logic lives here.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use sws_core::{
    CanonStatus, Category, ChangeOp, CoreError, CoreEvent, DeleteOutcome, Entry, EntryPatch,
    EntrySummary, EventSink, FieldDef, LinkTarget, Picture, SavedEntry, Session, TimelineInfo,
    TypeInfo, UniverseInfo, UniverseSummary, UnusedFiles,
};
use tauri::{AppHandle, Emitter, Manager, State};

/// The session (open universe + recent list) lives in sws-core, where it is tested.
struct AppState(Mutex<Session>);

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
    let p = Path::new(path.trim());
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
    session(&state).close(&TauriSink(app));
    Ok(())
}

#[tauri::command(async)]
fn duplicate_universe(state: State<'_, AppState>, path: String) -> Result<UniverseInfo, CoreError> {
    session(&state).duplicate(absolute(&path)?)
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
) -> Result<Vec<Category>, CoreError> {
    session(&state).with_current(|u| u.categories(&timeline))
}

#[tauri::command(async)]
fn list_entries(
    state: State<'_, AppState>,
    timeline: String,
    type_id: String,
) -> Result<Vec<EntrySummary>, CoreError> {
    session(&state).with_current(|u| u.entries(&timeline, &type_id))
}

#[tauri::command(async)]
fn get_entry(
    state: State<'_, AppState>,
    timeline: String,
    id: String,
) -> Result<Option<Entry>, CoreError> {
    session(&state).with_current(|u| u.entry(&timeline, &id))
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
) -> Result<Vec<EntrySummary>, CoreError> {
    session(&state).with_current(|u| u.archived_entries(&timeline, &type_id))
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
) -> Result<Vec<LinkTarget>, CoreError> {
    session(&state).with_current(|u| u.find_entries(&timeline, &text))
}

#[tauri::command(async)]
fn list_canon_statuses(state: State<'_, AppState>) -> Result<Vec<CanonStatus>, CoreError> {
    session(&state).with_current(|u| u.canon_statuses())
}

#[tauri::command(async)]
fn calendar_year_days(state: State<'_, AppState>) -> Result<u32, CoreError> {
    session(&state).with_current(|u| u.calendar_year_days())
}

// Pictures (#24).

#[tauri::command(async)]
fn list_pictures(state: State<'_, AppState>) -> Result<HashMap<String, String>, CoreError> {
    session(&state).pictures()
}

/// The page sends the file itself, after one line of JSON: `[owner, file name]`.
#[tauri::command(async)]
fn set_picture(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<(), CoreError> {
    let bad = || CoreError::Io("the picture did not arrive".into());
    let tauri::ipc::InvokeBody::Raw(body) = request.body() else {
        return Err(bad());
    };
    let line = body.iter().position(|b| *b == b'\n').ok_or_else(bad)?;
    let (owner, filename): (String, String) =
        serde_json::from_slice(&body[..line]).map_err(|_| bad())?;
    // Decoded before the lock is taken: a big photo must not hold up a save.
    let picture = Picture::read(&filename, &body[line + 1..])?;
    session(&state).set_picture(&owner, &picture)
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
fn apply_type_change(
    state: State<'_, AppState>,
    id: String,
    fields: Vec<FieldDef>,
    base_version: i64,
) -> Result<TypeInfo, CoreError> {
    session(&state).with_current_mut(|u| u.apply_type_change(&id, &fields, base_version))
}

/// Set once the page has saved what was waiting; the next close request then goes through.
static CLOSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The page has saved its waiting edits after a close request: close the window now.
#[tauri::command]
fn finish_close(window: tauri::Window) -> Result<(), String> {
    CLOSING.store(true, std::sync::atomic::Ordering::SeqCst);
    window.close().map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        // Closing the window first asks the page to save waiting edits (it answers with finish_close);
        // if the page never answers, the window closes anyway after five seconds.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && !CLOSING.load(std::sync::atomic::Ordering::SeqCst)
            {
                api.prevent_close();
                let _ = window.emit("save-before-close", ());
                let w = window.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    CLOSING.store(true, std::sync::atomic::Ordering::SeqCst);
                    let _ = w.close();
                });
            }
        })
        .setup(|app| {
            let recent_file = app.path().app_config_dir()?.join("recent.json");
            app.manage(AppState(Mutex::new(Session::new(recent_file))));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_universes,
            create_universe,
            open_universe,
            close_universe,
            duplicate_universe,
            set_archived,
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
            calendar_year_days,
            list_canon_statuses,
            list_pictures,
            set_picture,
            clear_picture,
            picture_data,
            unused_files,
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
    }
}
