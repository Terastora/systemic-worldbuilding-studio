// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Thin Tauri layer: commands and events over sws-core. No logic lives here.

use std::path::Path;
use std::sync::Mutex;

use sws_core::{CoreError, CoreEvent, EventSink, Universe, UniverseInfo};
use tauri::{AppHandle, Emitter, State};

/// The currently open universe, if any.
#[derive(Default)]
struct AppState(Mutex<Option<Universe>>);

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

#[tauri::command]
fn create_universe(
    app: AppHandle,
    state: State<AppState>,
    parent: String,
    name: String,
) -> Result<UniverseInfo, CoreError> {
    let universe = Universe::create_in_with(absolute(&parent)?, &name, &TauriSink(app))?;
    let info = universe.info();
    *state.0.lock().expect("state lock") = Some(universe);
    Ok(info)
}

#[tauri::command]
fn open_universe(
    app: AppHandle,
    state: State<AppState>,
    path: String,
) -> Result<UniverseInfo, CoreError> {
    let universe = Universe::open_with(absolute(&path)?, &TauriSink(app))?;
    let info = universe.info();
    *state.0.lock().expect("state lock") = Some(universe);
    Ok(info)
}

fn main() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![create_universe, open_universe])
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
