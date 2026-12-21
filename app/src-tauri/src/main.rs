// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Thin Tauri layer: commands and events over sws-core. No logic lives here.

use std::path::Path;
use std::sync::Mutex;

use sws_core::{
    Category, CoreError, CoreEvent, Entry, EntrySummary, EventSink, Session, TimelineInfo,
    UniverseInfo, UniverseSummary,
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
) -> Result<UniverseInfo, CoreError> {
    let template = template.as_deref().map(absolute).transpose()?;
    session(&state).create(absolute(&parent)?, &name, template, &TauriSink(app))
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

fn main() {
    tauri::Builder::default()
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
            get_entry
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
