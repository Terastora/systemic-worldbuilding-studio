//! The list of recently opened universes. It lives in the app's own config folder and holds folder paths
//! and times only, never universe data.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{CoreError, Universe, UniverseInfo};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RecentEntry {
    pub path: String,
    /// UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub last_opened: String,
}

/// One row of the universe list: what `peek` found, or why the folder could not be read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UniverseSummary {
    pub path: String,
    pub last_opened: String,
    pub info: Option<UniverseInfo>,
    pub problem: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct RecentList {
    universes: Vec<RecentEntry>,
}

impl RecentList {
    /// A missing file is an empty list; a damaged one is an error (and is left untouched).
    pub fn load(file: &Path) -> Result<Self, CoreError> {
        match std::fs::read_to_string(file) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| {
                CoreError::Io(format!(
                    "the recent-universes list {} is damaged: {e}",
                    file.display()
                ))
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// Like `load`, but a damaged file is moved aside to `<file>.damaged` and an empty list is used: the
    /// list only holds paths, so losing it must never block creating or opening a universe.
    pub fn load_or_recover(file: &Path) -> Self {
        match Self::load(file) {
            Ok(list) => list,
            Err(_) => {
                let _ = std::fs::rename(file, PathBuf::from(format!("{}.damaged", file.display())));
                Self::default()
            }
        }
    }

    /// Written to a temporary file and renamed, so a crash never leaves half a list.
    pub fn save(&self, file: &Path) -> Result<(), CoreError> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = PathBuf::from(format!("{}.tmp", file.display()));
        let text = serde_json::to_string_pretty(self).map_err(|e| CoreError::Io(e.to_string()))?;
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, file)?;
        Ok(())
    }

    pub fn entries(&self) -> &[RecentEntry] {
        &self.universes
    }

    /// Moves (or adds) `path` to the top.
    pub fn touch(&mut self, path: &str, when: &str) {
        self.forget(path);
        self.universes.insert(
            0,
            RecentEntry {
                path: path.to_owned(),
                last_opened: when.to_owned(),
            },
        );
    }

    /// Removes the list entry only; the universe folder is not touched.
    pub fn forget(&mut self, path: &str) {
        self.universes.retain(|e| e.path != path);
    }

    /// Newest first. Archived universes are left out unless `show_archived`; unreadable folders stay in
    /// the list with the reason, so the author can see and remove them.
    pub fn summaries(&self, show_archived: bool) -> Vec<UniverseSummary> {
        self.universes
            .iter()
            .filter_map(|e| {
                let (info, problem) = match Universe::peek(Path::new(&e.path)) {
                    Ok(info) => (Some(info), None),
                    Err(err) => (None, Some(err.to_string())),
                };
                if !show_archived && info.as_ref().is_some_and(|i| i.archived) {
                    return None;
                }
                Some(UniverseSummary {
                    path: e.path.clone(),
                    last_opened: e.last_opened.clone(),
                    info,
                    problem,
                })
            })
            .collect()
    }
}

/// The current UTC time as `YYYY-MM-DDTHH:MM:SSZ`, without a date library.
pub fn now_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    utc(secs)
}

fn utc(secs: i64) -> String {
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn utc_formats_known_instants() {
        assert_eq!(super::utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(super::utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(super::utc(1_798_000_000), "2026-12-23T04:26:40Z");
    }
}
