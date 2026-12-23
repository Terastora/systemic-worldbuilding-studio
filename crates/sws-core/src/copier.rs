//! When the copy of the entries (`copies.rs`) is written: while a universe is open, once nothing new came for a
//! while, and never as part of saving. Whether a universe has one is a setting inside it.

use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rusqlite::OptionalExtension;
use serde::Serialize;
use ts_rs::TS;

use crate::copies::ENTRIES;
use crate::{
    CopyReport, CoreError, CoreEvent, EventSink, Session, Universe, copy_entries_watched, now_utc,
};

/// The copy waits until nothing has changed for so long.
const QUIET: Duration = Duration::from_secs(30);
/// Before the first new try after a run that left something undone. Each further one waits twice as long.
const RETRY: Duration = Duration::from_secs(60);
/// On closing, the copy is only written if the last run was quicker than this.
pub const QUICK: Duration = Duration::from_secs(2);

/// The copy of a universe's entries as files, for its overview.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct EntryFiles {
    pub on: bool,
    /// The folder with the files, whether or not it exists yet.
    pub path: String,
    pub writing: bool,
    /// Something isn't in the files yet that the next run brings.
    pub waiting: bool,
    /// What the last run did, unless it stopped before its end.
    pub report: Option<CopyReport>,
    /// When it ended (UTC).
    pub ended_at: Option<String>,
    /// Why the last run stopped, as part of a sentence.
    pub stopped: Option<String>,
}

impl Universe {
    fn has_entry_files(&self) -> Result<bool, CoreError> {
        let off = self
            .conn
            .query_row(
                "SELECT 1 FROM universe_meta WHERE key = 'entry_files' AND value = 'off'",
                [],
                |_| Ok(()),
            )
            .optional()?;
        Ok(off.is_none())
    }

    fn set_entry_files(&self, on: bool) -> Result<(), CoreError> {
        let sql = match on {
            true => "DELETE FROM universe_meta WHERE key = 'entry_files'",
            false => {
                "INSERT OR REPLACE INTO universe_meta(key, value) VALUES ('entry_files', 'off')"
            }
        };
        self.conn.execute(sql, [])?;
        Ok(())
    }

    /// The number of the last change. The setting itself is none.
    fn last_change(&self) -> Result<i64, CoreError> {
        let last = self.conn.query_row(
            "SELECT seq FROM revision WHERE NOT (record_kind = 'universe_meta' AND record_key = 'entry_files')
             ORDER BY seq DESC LIMIT 1",
            [],
            |r| r.get(0),
        );
        Ok(last.optional()?.unwrap_or(0))
    }
}

/// What the copier knows of the open universe.
struct Known {
    dir: PathBuf,
    /// The last change seen, and when it was new.
    seen: i64,
    since: Instant,
    /// The last change when the last run began, whatever came of it. `None` before the first.
    tried: Option<i64>,
    /// After runs that left something undone: when to try again, and how many there were.
    again: Option<Instant>,
    failed: u32,
    took: Duration,
    writing: bool,
    report: Option<CopyReport>,
    ended_at: Option<String>,
    stopped: Option<String>,
}

/// Keeps the files of the open universe up to date. `None` until it has looked at the universe.
#[derive(Default)]
pub struct Copier(Mutex<Option<Known>>);

impl Copier {
    fn known(&self) -> MutexGuard<'_, Option<Known>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Writes the files if it is time. Called every few seconds, always from the same thread. The session is only
    /// locked for a moment, never during a run; the run ends early once the universe is closed, its copy is switched
    /// off, or `stop` says so.
    pub fn look(
        &self,
        session: &Mutex<Session>,
        now: Instant,
        stop: &dyn Fn() -> bool,
        sink: &dyn EventSink,
    ) {
        if stop() {
            return;
        }
        let open = session.lock().ok().and_then(|s| {
            s.with_current(|u| {
                Ok((
                    PathBuf::from(u.info().path),
                    u.has_entry_files()?,
                    u.last_change()?,
                ))
            })
            .ok()
        });
        let Some((dir, true, last)) = open else {
            *self.known() = None;
            return;
        };
        {
            let mut known = self.known();
            if known.as_ref().is_none_or(|c| c.dir != dir) {
                *known = Some(Known {
                    dir: dir.clone(),
                    seen: last,
                    since: now,
                    tried: None,
                    again: None,
                    failed: 0,
                    took: Duration::ZERO,
                    writing: false,
                    report: None,
                    ended_at: None,
                    stopped: None,
                });
            }
            let c = known.as_mut().expect("just set");
            if c.seen != last {
                (c.seen, c.since) = (last, now);
            }
            let new = c.tried != Some(last) && now.duration_since(c.since) >= QUIET;
            if c.tried.is_some() && !new && c.again.is_none_or(|t| now < t) {
                return;
            }
            c.writing = true;
        }
        sink.emit(CoreEvent::EntryFilesChanged);

        let began = Instant::now();
        let stopped = Cell::new(false);
        let made = copy_until(&dir, || {
            stopped.set(stop() || !still_wanted(session, &dir));
            stopped.get()
        });
        if let Some(c) = self.known().as_mut().filter(|c| c.dir == dir && c.writing) {
            c.writing = false;
            c.took = began.elapsed();
            if stopped.get() {
                return; // the next look finds out what is left to do
            }
            c.tried = Some(last);
            c.ended_at = Some(now_utc());
            (c.report, c.stopped) = match made {
                Ok(report) => (Some(report), None),
                Err(CoreError::Db(e)) => {
                    let why = format!("the universe's database could not be read ({e})");
                    (None, Some(why))
                }
                Err(e) => (None, Some(e.to_string())),
            };
            if c.report.as_ref().is_some_and(|r| r.skipped.is_empty()) {
                (c.failed, c.again) = (0, None);
            } else {
                c.again = Some(now + c.took + RETRY * (1 << c.failed.min(6)));
                c.failed += 1;
            }
        }
        sink.emit(CoreEvent::EntryFilesChanged);
    }

    pub fn entry_files(&self, u: &Universe) -> Result<EntryFiles, CoreError> {
        let (on, last) = (u.has_entry_files()?, u.last_change()?);
        let known = self.known();
        let dir = PathBuf::from(u.info().path);
        let c = known.as_ref().filter(|c| on && c.dir == dir);
        Ok(EntryFiles {
            on,
            path: dir.join(ENTRIES).display().to_string(),
            writing: c.is_some_and(|c| c.writing),
            waiting: on && c.is_none_or(|c| c.tried != Some(last)),
            report: c.and_then(|c| c.report.clone()),
            ended_at: c.and_then(|c| c.ended_at.clone()),
            stopped: c.and_then(|c| c.stopped.clone()),
        })
    }

    /// Switched on, the next look writes the files. Switched off, a run that goes on ends, and the files stay.
    pub fn switch(&self, u: &Universe, on: bool) -> Result<EntryFiles, CoreError> {
        u.set_entry_files(on)?;
        *self.known() = None;
        self.entry_files(u)
    }

    /// Just before the open universe is closed: its folder, if `write_last` should then be called. `quick` is `QUICK`,
    /// except in tests, which must not depend on how busy the computer is.
    pub fn leave(&self, session: &Session, quick: Duration) -> Option<PathBuf> {
        let c = self.known().take()?;
        let last = session
            .with_current(|u| Ok(u.has_entry_files()?.then_some(u.last_change()?)))
            .ok()??;
        let here = Path::new(&session.current()?.path) == c.dir;
        // Otherwise the next opening brings the files up to date.
        let quick = c.report.is_some() && !c.writing && c.took < quick;
        (here && quick && c.tried != Some(last)).then_some(c.dir)
    }
}

/// Writes what is new when a universe has been closed. Gives up after a moment: the next opening goes on.
pub fn write_last(dir: &Path, quick: Duration) {
    let end = Instant::now() + 2 * quick;
    if let Err(e) = copy_until(dir, || Instant::now() > end) {
        eprintln!("the entries were not written as files on closing: {e}");
    }
}

/// Whether `dir` is still open with its copy switched on. While somebody else has the session, it counts as yes:
/// that may be a save, or a long duplicate.
fn still_wanted(session: &Mutex<Session>, dir: &Path) -> bool {
    session.try_lock().map_or(true, |s| {
        s.with_current(|u| Ok(Path::new(&u.info().path) == dir && u.has_entry_files()?))
            .unwrap_or(false)
    })
}

/// A run that ends early once `stop` says so, at a step where no file is on its way.
fn copy_until(dir: &Path, stop: impl Fn() -> bool) -> Result<CopyReport, CoreError> {
    copy_entries_watched(dir, &|what, _| {
        if matches!(what, "write" | "move aside") && stop() {
            // Of the kind that ends the whole run, as a full disk does.
            return Err(io::Error::new(io::ErrorKind::QuotaExceeded, "stopped"));
        }
        Ok(())
    })
}
