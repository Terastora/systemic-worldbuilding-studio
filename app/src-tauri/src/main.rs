// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Thin Tauri layer: commands and events over sws-core. No logic lives here.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sws_core::{
    CoreError, CoreEvent, EventSink, NoopSink, RecentList, Universe, UniverseInfo, UniverseSummary,
    now_utc,
};
use tauri::{AppHandle, Emitter, Manager, State};

struct AppState {
    /// The currently open universe, if any.
    current: Mutex<Option<Universe>>,
    /// `recent.json` in the app's config folder: paths and times only.
    recent_file: PathBuf,
}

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

impl AppState {
    fn remember(&self, path: &str) -> Result<(), CoreError> {
        let mut list = RecentList::load(&self.recent_file)?;
        list.touch(path, &now_utc());
        list.save(&self.recent_file)
    }

    /// Makes `universe` the open one, closing the previous one first.
    fn switch_to(&self, app: &AppHandle, universe: Universe) -> Result<UniverseInfo, CoreError> {
        let info = universe.info();
        if let Some(old) = self.current.lock().expect("state lock").replace(universe) {
            old.close(&TauriSink(app.clone()));
        }
        self.remember(&info.path)?;
        Ok(info)
    }

    /// Runs `f` on the universe at `path`: the open one if it is that, otherwise a short-lived handle.
    fn with_universe<T>(
        &self,
        path: &str,
        f: impl FnOnce(&mut Universe) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        let mut current = self.current.lock().expect("state lock");
        match current.as_mut() {
            Some(u) if u.info().path == path => f(u),
            _ => f(&mut Universe::open_with(absolute(path)?, &NoopSink)?),
        }
    }
}

#[tauri::command]
fn list_universes(
    state: State<AppState>,
    show_archived: bool,
) -> Result<Vec<UniverseSummary>, CoreError> {
    Ok(RecentList::load(&state.recent_file)?.summaries(show_archived))
}

#[tauri::command]
fn create_universe(
    app: AppHandle,
    state: State<AppState>,
    parent: String,
    name: String,
    template: Option<String>,
) -> Result<UniverseInfo, CoreError> {
    let parent = absolute(&parent)?;
    let universe = match template.as_deref() {
        Some(t) => {
            let u = Universe::create_in_from(parent, &name, absolute(t)?)?;
            let path = u.info().path;
            drop(u);
            Universe::open_with(Path::new(&path), &TauriSink(app.clone()))?
        }
        None => Universe::create_in_with(parent, &name, &TauriSink(app.clone()))?,
    };
    state.switch_to(&app, universe)
}

#[tauri::command]
fn open_universe(
    app: AppHandle,
    state: State<AppState>,
    path: String,
) -> Result<UniverseInfo, CoreError> {
    let universe = Universe::open_with(absolute(&path)?, &TauriSink(app.clone()))?;
    state.switch_to(&app, universe)
}

#[tauri::command]
fn close_universe(app: AppHandle, state: State<AppState>) {
    if let Some(u) = state.current.lock().expect("state lock").take() {
        u.close(&TauriSink(app));
    }
}

#[tauri::command]
fn duplicate_universe(state: State<AppState>, path: String) -> Result<UniverseInfo, CoreError> {
    let copy = state.with_universe(&path, |u| Ok(u.duplicate()?.info()))?;
    state.remember(&copy.path)?;
    state.remember(&path)?; // keep the original on top
    Ok(copy)
}

#[tauri::command]
fn set_archived(state: State<AppState>, path: String, archived: bool) -> Result<(), CoreError> {
    state.with_universe(&path, |u| u.set_archived(archived))
}

#[tauri::command]
fn forget_universe(state: State<AppState>, path: String) -> Result<(), CoreError> {
    let mut list = RecentList::load(&state.recent_file)?;
    list.forget(&path);
    list.save(&state.recent_file)
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let recent_file = app.path().app_config_dir()?.join("recent.json");
            app.manage(AppState {
                current: Mutex::new(None),
                recent_file,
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
            forget_universe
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
