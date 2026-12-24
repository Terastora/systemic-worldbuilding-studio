//! The app's session: which universe is open, and the recent-universes list. The Tauri layer only passes
//! arguments through, so everything the author can do from the universe list is tested here.

use std::path::{Path, PathBuf};

use crate::{CoreError, EventSink, RecentList, Universe, UniverseInfo, UniverseSummary, now_utc};

const KEEP_FILE: &str = "backups-kept.txt";

pub struct Session {
    current: Option<Universe>,
    recent_file: PathBuf,
}

impl Session {
    pub fn new(recent_file: PathBuf) -> Self {
        Self {
            current: None,
            recent_file,
        }
    }

    /// Where the app keeps its own files, never universe data.
    pub(crate) fn config_dir(&self) -> &Path {
        self.recent_file.parent().unwrap_or(Path::new(""))
    }

    pub fn current(&self) -> Option<UniverseInfo> {
        self.current.as_ref().map(Universe::info)
    }

    /// For work that began without the lock: refuses if the universe open then (`before`, its `current`) isn't
    /// the open one now. A duplicate has the same ids, so the folder decides.
    pub fn still_open(&self, before: Option<UniverseInfo>) -> Result<(), CoreError> {
        match self.current().map(|u| u.path) == before.map(|u| u.path) {
            true => Ok(()),
            false => Err(CoreError::Refused(
                "The universe this file was for is no longer open, so the file was not added"
                    .into(),
            )),
        }
    }

    /// Runs a change on the open universe.
    pub fn with_current_mut<T>(
        &mut self,
        f: impl FnOnce(&mut Universe) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        f(self.current.as_mut().ok_or(CoreError::NoUniverseOpen)?)
    }

    /// Runs a read query on the open universe.
    pub fn with_current<T>(
        &self,
        f: impl FnOnce(&Universe) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        f(self.current.as_ref().ok_or(CoreError::NoUniverseOpen)?)
    }

    /// Reads the open universe as of a date.
    pub fn as_of<T>(
        &self,
        at: Option<&crate::ViewAt>,
        f: impl FnOnce(&Universe) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        self.with_current(|u| u.as_of(at, f))
    }

    pub fn list(&self, show_archived: bool) -> Vec<UniverseSummary> {
        RecentList::load_or_recover(&self.recent_file).summaries(show_archived)
    }

    pub fn create(
        &mut self,
        parent: &Path,
        name: &str,
        template: Option<&Path>,
        sink: &dyn EventSink,
    ) -> Result<UniverseInfo, CoreError> {
        let universe = match template {
            Some(t) => {
                let made = Universe::create_in_from(parent, name, t)?.info();
                Universe::open_with(Path::new(&made.path), sink)?
            }
            None => Universe::create_in_with(parent, name, sink)?,
        };
        Ok(self.switch_to(universe, sink))
    }

    /// Opens `dir` (upgrading it after a backup if it is older) and closes the previous universe.
    pub fn open(&mut self, dir: &Path, sink: &dyn EventSink) -> Result<UniverseInfo, CoreError> {
        if let Some(open) = self
            .current
            .as_ref()
            .filter(|u| same_folder(&u.info().path, dir))
        {
            let info = open.info();
            sink.emit(crate::CoreEvent::UniverseOpened(info.clone()));
            return Ok(info);
        }
        let universe = Universe::open_with(dir, sink)?;
        // Best effort: old history that can't be deleted now is no reason not to open.
        let _ = universe.prune_on_open();
        Ok(self.switch_to(universe, sink))
    }

    pub fn close(&mut self, sink: &dyn EventSink) {
        if let Some(u) = self.current.take() {
            u.close(sink);
        }
    }

    /// The copy is added to the list; the open universe stays open.
    pub fn duplicate(&mut self, dir: &Path) -> Result<UniverseInfo, CoreError> {
        let copy = self.with_universe(dir, |u| Ok(u.duplicate()?.info()))?;
        self.remember(&copy.path);
        Ok(copy)
    }

    pub fn set_archived(&mut self, dir: &Path, archived: bool) -> Result<(), CoreError> {
        self.with_universe(dir, |u| u.set_archived(archived))
    }

    /// Like the other actions from the list, never upgrades. The open universe says its new name.
    pub fn rename(
        &mut self,
        dir: &Path,
        name: &str,
        sink: &dyn EventSink,
    ) -> Result<UniverseInfo, CoreError> {
        let info = self.with_universe(dir, |u| {
            u.rename(name)?;
            Ok(u.info())
        })?;
        if self
            .current()
            .is_some_and(|open| open.id == info.id && open.path == info.path)
        {
            sink.emit(crate::CoreEvent::UniverseOpened(info.clone()));
        }
        Ok(info)
    }

    /// Removes the list entry only; the folder is untouched.
    pub fn forget(&mut self, dir: &Path) -> Result<(), CoreError> {
        let mut list = RecentList::load_or_recover(&self.recent_file);
        list.forget(&dir.display().to_string());
        list.save(&self.recent_file)
    }

    /// Open first, then close the previous one, so a failed open leaves the previous universe open.
    fn switch_to(&mut self, universe: Universe, sink: &dyn EventSink) -> UniverseInfo {
        let info = universe.info();
        if let Some(old) = self.current.replace(universe) {
            // A restored copy has the id of its original: "closed" would then seem to mean the new one.
            if old.info().id == info.id {
                drop(old);
            } else {
                old.close(sink);
            }
        }
        self.remember(&info.path);
        info
    }

    /// How many automatic backups each universe keeps; 0 turns them off.
    pub fn backups_kept(&self) -> u32 {
        std::fs::read_to_string(self.config_dir().join(KEEP_FILE))
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(3)
    }

    pub fn set_backups_kept(&self, keep: u32) -> Result<(), CoreError> {
        std::fs::create_dir_all(self.config_dir())?;
        std::fs::write(self.config_dir().join(KEEP_FILE), keep.to_string())?;
        Ok(())
    }

    /// Best effort: the list is a convenience, so failing to save it never fails what the author did.
    pub fn remember(&self, path: &str) {
        let mut list = RecentList::load_or_recover(&self.recent_file);
        list.touch(path, &now_utc());
        let _ = list.save(&self.recent_file);
    }

    /// The open universe if `dir` is it; otherwise a short-lived handle that never upgrades.
    pub(crate) fn with_universe<T>(
        &mut self,
        dir: &Path,
        f: impl FnOnce(&mut Universe) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        match self.current.as_mut() {
            Some(u) if same_folder(&u.info().path, dir) => f(u),
            _ => f(&mut Universe::open_current(dir)?),
        }
    }
}

fn same_folder(a: &str, b: &Path) -> bool {
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    canon(Path::new(a)) == canon(b)
}
