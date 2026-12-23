//! A readable copy of a universe's entries: Markdown files in `Entries/`, in the author's own folders. One way
//! only; the database is read and never written. The rule above all others: a file that the app didn't write itself,
//! in exactly that place and state, is never changed. Every file's last line says so with a check value, so there is
//! no list that could be lost or out of date. Design: docs/superpowers/specs/2026-12-23-folders-design.md, part 3.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{self, File, Metadata};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use sha2::{Digest, Sha256};
use ts_rs::TS;

use crate::entries::refused;
use crate::universe::file_name;
use crate::{CoreError, Universe};

mod text;
use text::{Page, Writer, pages};

pub(crate) const ENTRIES: &str = "Entries";
/// Files stand here before they get their name, and the app's old ones before they are deleted.
const PARTIAL: &str = "entries.partial";
/// Starts the names there of the app's new files, which nobody else has ever had in hand.
const NEW: &str = "new-";
const ABOUT: &str = "About these files";
const TIMELINE: &str = "canon";
/// The longest whole path, in the units Windows counts.
const LONGEST: usize = 240;
/// For the calculations of all entries: the database is held open for as long.
const CALCULATING: Duration = Duration::from_secs(30);

/// The last line of every file: the entry, the file's place in `Entries`, and the check value.
const MARK: &str = "<!-- Systemic Worldbuilding Studio: ";
const PLACE: &str = ", file ";
const CHECK: &str = ", check ";
const END: &str = " -->\n";

/// Two runs in one process would clear away each other's unfinished files.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// What a run did. Places are relative to `path`, with `/` between folders.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct CopyReport {
    /// The folder with the files.
    pub path: String,
    /// The number of the last change of the world that the files show, except those in `skipped`.
    #[ts(type = "number")]
    pub last_change: i64,
    pub entries: u32,
    pub written: u32,
    /// Old files of the app that went without a new one in their place.
    pub removed: u32,
    /// The author's files that were left alone: those of the app they changed, and any that have the name of an
    /// entry or folder, whose copy then stands beside it as "Name (2)".
    pub left_alone: Vec<String>,
    /// Files that are not up to date; the next run tries again.
    pub skipped: Vec<SkippedFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SkippedFile {
    pub file: String,
    pub why: String,
}

/// Brings the files in `Entries` up to date with the universe in `dir`. An error means that the run stopped: the
/// database can't be read, the disk is full or read-only, or `Entries` is a link. The next run then goes on.
pub fn copy_entries(dir: &Path) -> Result<CopyReport, CoreError> {
    copy_entries_within(dir, CALCULATING)
}

/// For tests: `calculating` is the time for all calculations together.
#[doc(hidden)]
pub fn copy_entries_within(dir: &Path, calculating: Duration) -> Result<CopyReport, CoreError> {
    run(dir, &|_, _| Ok(()), calculating)
}

type Watch<'a> = &'a dyn Fn(&str, &Path) -> io::Result<()>;

/// For tests: `watch` is told of each change on the disk just before it, and can stop there or do something else.
#[doc(hidden)]
pub fn copy_entries_watched(dir: &Path, watch: Watch) -> Result<CopyReport, CoreError> {
    run(dir, watch, CALCULATING)
}

fn run(dir: &Path, watch: Watch, calculating: Duration) -> Result<CopyReport, CoreError> {
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    // Absolute, because only then does Rust get past Windows' 260 characters.
    let dir = std::path::absolute(dir)?;
    let u = Universe::open_read_only(&dir)?;
    for name in [ENTRIES, PARTIAL] {
        match real_folder(&dir.join(name)) {
            Err(e) if e.kind() == ErrorKind::NotADirectory => {
                return Err(refused(format!(
                    "{name} in the universe's folder is a link or a file, so nothing is written there"
                )));
            }
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(refused(why(&e))),
            _ => {}
        }
    }
    let mut run = Run {
        universe: u.info().id,
        entries: dir.join(ENTRIES),
        partial: dir.join(PARTIAL),
        id: uuid::Uuid::now_v7().simple().to_string()[20..].into(),
        watch,
        calculating,
        known: RefCell::default(),
        staged: vec![],
        left_alone: BTreeSet::new(),
        skipped: BTreeMap::new(),
    };
    let made = run.all(&u);
    // This run made these, under names of its own. After a success there are none left.
    for path in &run.staged {
        let _ = fs::remove_file(path);
    }
    if real_folder(&run.partial).is_ok() {
        let _ = run.change("remove folder", &run.partial, || {
            fs::remove_dir(&run.partial)
        });
    }
    made.map_err(|stop| match stop {
        Stop::File(e) => refused(why(&e)),
        Stop::Other(e) => e,
    })
}

/// Why a run stopped. A file error is kept as it is until `why` puts it in plain words.
enum Stop {
    File(io::Error),
    Other(CoreError),
}
impl From<io::Error> for Stop {
    fn from(e: io::Error) -> Self {
        Self::File(e)
    }
}
impl From<CoreError> for Stop {
    fn from(e: CoreError) -> Self {
        Self::Other(e)
    }
}
impl From<rusqlite::Error> for Stop {
    fn from(e: rusqlite::Error) -> Self {
        Self::Other(e.into())
    }
}

/// What stands at a place in `Entries`.
enum Found {
    /// The app wrote it there, with this check value, and nobody changed it since.
    Ours(String),
    /// It may be the app's, but can't be read or replaced now.
    Closed {
        check: Option<String>,
        /// Only if it is just in the cloud.
        size: Option<u64>,
        why: String,
    },
    Theirs,
}

#[derive(Default)]
struct Disk {
    files: BTreeMap<String, Found>,
    /// The folders that stay whatever this run does, because they hold something it won't remove, or nothing.
    folders: Vec<String>,
}

/// The last line of a file.
struct Seal {
    place: String,
    check: String,
    right: bool,
}

struct Run<'a> {
    universe: String,
    entries: PathBuf,
    partial: PathBuf,
    /// Starts the names of this run's files in `partial`.
    id: String,
    watch: Watch<'a>,
    calculating: Duration,
    /// Folders that exist under exactly this name.
    known: RefCell<HashSet<PathBuf>>,
    /// Every path this run used in `partial` for a new file.
    staged: Vec<PathBuf>,
    left_alone: BTreeSet<String>,
    skipped: BTreeMap<String, String>,
}

impl Run<'_> {
    fn all(&mut self, u: &Universe) -> Result<CopyReport, Stop> {
        self.recover()?;
        let mut disk = Disk::default();
        match fs::symlink_metadata(&self.entries) {
            Ok(_) => self.scan("", &mut disk).map(|_| ())?,
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }

        // One transaction, so that every file shows the same moment.
        let tx = u.conn.unchecked_transaction()?;
        let (last_change, changed_at): (i64, String) = tx.query_row(
            "SELECT coalesce(max(seq), 0), coalesce(changed_at, '') FROM revision",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let (pages, names) = pages(u, TIMELINE)?;
        let mut plan = Plan::new(self, &disk);
        let about = plan.free("", ABOUT, ".txt", false);
        let places = plan.places(u, &pages)?;
        let higher = plan.higher;
        self.left_alone.extend(plan.in_the_way);
        for page in pages.iter().filter(|p| !places.contains_key(&p.id)) {
            let name = format!("{}.md", file_name(&page.name));
            self.skip(&name, "the path to the universe is too long".into());
        }

        // First everything new is finished, then the first old file goes.
        let until = Instant::now() + self.calculating;
        let writer = Writer::new(u, TIMELINE, &pages, names, places.clone(), until)?;
        let mut new = vec![];
        for page in &pages {
            if let Some(place) = places.get(&page.id) {
                // Read only if there was no time for a calculation.
                let old = || match disk.files.get(place) {
                    Some(Found::Ours(_)) => {
                        fs::read_to_string(self.entries.join(place)).unwrap_or_default()
                    }
                    _ => String::new(),
                };
                let text = self.sealed(&page.id, place, writer.text(page, place, &old)?);
                if self.is_wanted(disk.files.get(place), place, &text) {
                    new.push((place, self.stage(place, &text)?));
                }
            }
        }
        let entries = pages.len() as u32;
        drop(writer);
        drop(pages);
        drop(tx);

        // Old files go before new ones come: "edda" can only become "Edda" once it is gone.
        let wanted: HashSet<&String> = places.values().chain([&about]).collect();
        let above = |place: &str| {
            let ends = place
                .match_indices('/')
                .map(|(i, _)| place[..i].to_string());
            ends.collect::<Vec<_>>()
        };
        let folders: HashSet<String> = wanted.iter().flat_map(|p| above(p)).collect();
        let (mut written, mut removed) = (0, 0);
        let mut emptied = BTreeSet::new();
        for (place, found) in disk.files.iter().filter(|(p, _)| !wanted.contains(p)) {
            match found {
                Found::Ours(_) => match self.take_out(place) {
                    Ok(Some(aside)) => {
                        self.settle(&aside, place);
                        removed += 1;
                        // Those further in come later, and are taken from the end.
                        emptied.extend(above(place).into_iter().filter(|f| !folders.contains(f)));
                    }
                    Ok(None) => {}
                    Err(e) => self.skip_or_stop(place, e)?,
                },
                Found::Closed { why, .. } => self.skip(place, why.clone()),
                Found::Theirs => {}
            }
        }
        for folder in emptied.iter().rev() {
            let path = self.at(folder);
            // Never a link, and fails for one that isn't empty.
            if self
                .real_way_to(folder)
                .and_then(|()| real_folder(&path))
                .is_ok()
            {
                let _ = self.change("remove folder", &path, || fs::remove_dir(&path));
            }
        }
        for (place, staged) in new {
            written += self.put(place, &staged, &disk)?;
        }

        // Last, so that an unfinished run can be told from a finished one.
        let text = self.about(last_change, &changed_at, &higher);
        let text = self.sealed("none", &about, text);
        if self.is_wanted(disk.files.get(&about), &about, &text) {
            let staged = self.stage(&about, &text)?;
            written += self.put(&about, &staged, &disk)?;
        }
        let skipped = std::mem::take(&mut self.skipped).into_iter();
        Ok(CopyReport {
            path: self.entries.display().to_string(),
            last_change,
            entries,
            written,
            removed,
            left_alone: std::mem::take(&mut self.left_alone).into_iter().collect(),
            skipped: skipped
                .map(|(file, why)| SkippedFile { file, why })
                .collect(),
        })
    }

    fn about(&self, change: i64, changed_at: &str, higher: &[(String, String)]) -> String {
        let mut out = format!(
            "These files are a copy of your entries that you can read in any program. Systemic Worldbuilding\n\
             Studio writes them; your world itself is in universe.sqlite.\n\n\
             - Changing a file here does not change your world.\n\
             - A file you change, move, rename or copy is yours from then on: the app never touches it again,\n  \
               and writes its own copy beside it.\n\
             - Only the main timeline is here, without archived entries, history, or pictures and files.\n\n\
             They show the world as of change {change} ({changed_at}).\n"
        );
        let mut list = |title: &str, lines: Vec<String>| {
            if !lines.is_empty() {
                out += &format!("\n{title}\n{}\n", lines.join("\n"));
            }
        };
        let higher = higher
            .iter()
            .map(|(from, to)| format!("- {to}, instead of in {from}"));
        list(
            "In a folder further up, because the path would be too long:",
            higher.collect(),
        );
        let skipped = self
            .skipped
            .iter()
            .map(|(file, why)| format!("- {file}: {why}"));
        list("Not up to date:", skipped.collect());
        out
    }

    // The seal.

    /// SHA-256 over the universe's id and everything above the check value, which includes the file's place.
    fn check(&self, above: &[u8]) -> String {
        let mut hash = Sha256::new();
        hash.update(format!("{}:{}", self.universe.len(), self.universe));
        hash.update(above);
        format!("{:x}", hash.finalize())
    }

    fn sealed(&self, id: &str, place: &str, mut text: String) -> String {
        // An imported id can be any text.
        let id: String = id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        text += &format!("\n{MARK}entry {id}{PLACE}{place}{CHECK}");
        let check = self.check(text.as_bytes());
        text + &check + END
    }

    /// The last line, if it is one of ours.
    fn seal(&self, bytes: &[u8]) -> Option<Seal> {
        let (above, check) = bytes
            .strip_suffix(END.as_bytes())?
            .split_last_chunk::<64>()?;
        let line = above.rsplit(|b| *b == b'\n').next()?;
        let line = std::str::from_utf8(line).ok()?.strip_prefix(MARK)?;
        let place = line.split_once(PLACE)?.1.strip_suffix(CHECK)?;
        Some(Seal {
            place: place.into(),
            check: String::from_utf8_lossy(check).into(),
            right: self.check(above).as_bytes() == check,
        })
    }

    /// The open file, if it is as the app wrote it for this place, or for any if none is given. While it is open,
    /// nobody can write to it (on Windows).
    fn ours(&self, path: &Path, place: Option<&str>) -> io::Result<Option<File>> {
        if !fs::symlink_metadata(path)?.is_file() {
            return Ok(None);
        }
        let mut file = open_alone(path)?;
        let mut bytes = vec![];
        file.read_to_end(&mut bytes)?;
        let right = self
            .seal(&bytes)
            .is_some_and(|s| s.right && place.is_none_or(|p| p == s.place));
        Ok(right.then_some(file))
    }

    // Looking.

    fn at(&self, place: &str) -> PathBuf {
        let parts = place.split('/').filter(|p| !p.is_empty());
        parts.fold(self.entries.clone(), |path, part| path.join(part))
    }

    /// Reads what is in a folder of `Entries`. Returns whether the folder stays, whatever this run does.
    fn scan(&mut self, folder: &str, disk: &mut Disk) -> io::Result<bool> {
        let (mut empty, mut stays) = (true, false);
        for item in fs::read_dir(self.at(folder))? {
            let item = item?;
            empty = false;
            let name = item.file_name();
            let Some(name) = name.to_str() else {
                stays = true; // the app gives no such name
                continue;
            };
            let place = join(folder, name);
            // Not of what a link leads to.
            let meta = match item.metadata() {
                Ok(meta) => meta,
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            if !meta.is_dir() {
                let found = self.look(&place, &meta);
                stays |= !matches!(found, Found::Ours(_));
                disk.files.insert(place, found);
                continue;
            }
            // So deep that nothing in it can be the app's.
            let deep = place.chars().count() > LONGEST;
            let inner = deep
                || self.scan(&place, disk).unwrap_or_else(|e| {
                    self.skip(&place, why(&e));
                    true
                });
            if inner {
                stays = true;
                disk.folders.push(place);
            }
        }
        Ok(empty || stays)
    }

    fn look(&mut self, place: &str, meta: &Metadata) -> Found {
        let named = place.ends_with(".md") || place.starts_with(ABOUT) && place.ends_with(".txt");
        if !named || !meta.is_file() {
            return Found::Theirs;
        }
        let closed = |check, size, why| Found::Closed { check, size, why };
        if only_in_the_cloud(meta) {
            return closed(None, Some(meta.len()), "it is only in the cloud".into());
        }
        let bytes = match fs::read(self.at(place)) {
            Ok(bytes) => bytes,
            Err(e) => return closed(None, None, why(&e)),
        };
        match self.seal(&bytes) {
            Some(seal) if seal.place == place && seal.right => {
                match meta.permissions().readonly() {
                    true => closed(Some(seal.check), None, "it is marked as read-only".into()),
                    false => Found::Ours(seal.check),
                }
            }
            _ => {
                // It was the app's, here, and somebody changed it.
                let mark = format!("{PLACE}{place}{CHECK}");
                if bytes
                    .windows(mark.len())
                    .any(|part| part == mark.as_bytes())
                {
                    self.left_alone.insert(place.into());
                }
                Found::Theirs
            }
        }
    }

    /// Whether `text` has to be written, and can be.
    fn is_wanted(&mut self, found: Option<&Found>, place: &str, text: &str) -> bool {
        let is = |check: &String| text.strip_suffix(END).is_some_and(|t| t.ends_with(check));
        match found {
            None => true,
            Some(Found::Ours(check)) => !is(check),
            Some(Found::Closed { check, size, why }) => {
                // One that is only in the cloud isn't fetched to compare it: the same length has to do.
                let same = check.as_ref().is_some_and(is) || *size == Some(text.len() as u64);
                if !same {
                    self.skip(place, why.clone());
                }
                false
            }
            Some(Found::Theirs) => false, // the plan goes around them
        }
    }

    // Changing. Everything that changes the disk goes through `change`.

    fn change<T>(
        &self,
        what: &str,
        path: &Path,
        f: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        (self.watch)(what, path)?;
        f()
    }

    fn skip(&mut self, place: &str, why: String) {
        self.skipped.insert(place.into(), why);
    }

    fn skip_or_stop(&mut self, place: &str, e: io::Error) -> io::Result<()> {
        if stops(&e) {
            return Err(e);
        }
        self.skip(place, why(&e));
        Ok(())
    }

    /// A new path in `entries.partial` that ends in the file's own name, for `recover`. `start` is `NEW` or nothing.
    fn aside(&self, start: &str, place: &str) -> io::Result<PathBuf> {
        self.make_folder(&self.partial)?;
        let name = place.rsplit('/').next().unwrap_or(place);
        let unique = &uuid::Uuid::now_v7().simple().to_string()[20..];
        Ok(self
            .partial
            .join(format!("{start}{}{unique} {name}", self.id)))
    }

    /// Finishes a new file in `entries.partial`.
    fn stage(&mut self, place: &str, text: &str) -> io::Result<PathBuf> {
        let path = self.aside(NEW, place)?;
        self.staged.push(path.clone());
        self.change("write", &path, || {
            let mut file = File::create_new(&path)?;
            file.write_all(text.as_bytes())?;
            // Otherwise a power cut leaves files that look as if somebody had changed them.
            file.sync_all()
        })?;
        Ok(path)
    }

    /// Fails if there is a link among the folders above `place`: somebody may have put it there since the scan.
    fn real_way_to(&self, place: &str) -> io::Result<()> {
        real_folder(&self.entries)?;
        for (end, _) in place.match_indices('/') {
            real_folder(&self.at(&place[..end]))?;
        }
        Ok(())
    }

    fn make_way_to(&self, place: &str) -> io::Result<()> {
        self.make_folder(&self.entries)?;
        for (end, _) in place.match_indices('/') {
            self.make_folder(&self.at(&place[..end]))?;
        }
        Ok(())
    }

    fn make_folder(&self, path: &Path) -> io::Result<()> {
        match real_folder(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                self.change("make folder", path, || fs::create_dir(path))?;
            }
            Err(e) => return Err(e),
            Ok(()) if self.known.borrow().contains(path) => return Ok(()),
            // Windows takes "edda" for "Edda", and a file's place has to be its real one.
            Ok(()) if path != self.entries && path != self.partial => {
                let above = path.parent().expect("inside the universe");
                let mut there = fs::read_dir(above)?.flatten();
                if !there.any(|item| Some(&*item.file_name()) == path.file_name()) {
                    return Err(io::Error::other(
                        "its folder has other big and small letters",
                    ));
                }
            }
            Ok(()) => {}
        }
        self.known.borrow_mut().insert(path.into());
        Ok(())
    }

    /// Moves a file of the app out of `Entries` and looks at it there, where nobody works on it. `None` if it is
    /// no longer the app's; then it is back in `Entries`.
    fn take_out(&mut self, place: &str) -> io::Result<Option<PathBuf>> {
        self.real_way_to(place)?;
        let from = self.at(place);
        // Before it moves as well: one that is open elsewhere could not always be put back.
        if self.ours(&from, Some(place))?.is_none() {
            self.skip(place, "it was changed at this very moment".into());
            return Ok(None);
        }
        let aside = self.aside("", place)?;
        self.change("move aside", &from, || fs::rename(&from, &aside))?;
        if matches!(self.ours(&aside, Some(place)), Ok(Some(_))) {
            return Ok(Some(aside));
        }
        self.put_back(&aside, place);
        self.skip(place, "it was changed at this very moment".into());
        Ok(None)
    }

    /// Puts a finished file in its place, and takes out the app's old one. Returns how many were written.
    fn put(&mut self, place: &str, staged: &Path, disk: &Disk) -> io::Result<u32> {
        let old = match disk.files.contains_key(place) {
            false => None,
            true => match self.take_out(place) {
                Ok(Some(aside)) => Some(aside),
                Ok(None) => return Ok(0),
                Err(e) => return self.skip_or_stop(place, e).map(|()| 0),
            },
        };
        let to = self.at(place);
        let put = self
            .make_way_to(place)
            .and_then(|()| self.move_new(staged, &to));
        match (put, old) {
            (Ok(()), old) => {
                if let Some(old) = old {
                    self.settle(&old, place);
                }
                Ok(1)
            }
            (Err(e), old) => {
                if let Some(old) = old {
                    let back = self
                        .make_way_to(place)
                        .and_then(|()| self.move_new(&old, &to));
                    // It is the app's, so it needs no other place. After any other error the next run clears it away.
                    if back.is_err_and(|e| e.kind() == ErrorKind::AlreadyExists) {
                        self.settle(&old, place);
                    }
                }
                self.skip_or_stop(place, e).map(|()| 0)
            }
        }
    }

    /// Gives a file in `entries.partial` its place, and fails if that is taken: `rename` would replace what is there.
    fn move_new(&self, from: &Path, to: &Path) -> io::Result<()> {
        match self.change("link", to, || fs::hard_link(from, to)) {
            Ok(()) => {}
            Err(e) if stops(&e) || e.kind() == ErrorKind::AlreadyExists => return Err(e),
            // A drive without hard links.
            Err(_) => {
                let mut source = open_alone(from)?;
                self.change("copy", to, || {
                    let mut out = File::create_new(to)?;
                    let copied = io::copy(&mut source, &mut out).and_then(|_| out.sync_all());
                    if copied.is_err() {
                        drop(out);
                        let _ = fs::remove_file(to); // this call made it
                    }
                    copied
                })?;
                // Still open, so that nobody writes to it in between (on Windows).
                let _ = self.change("remove", from, || fs::remove_file(from));
                return Ok(());
            }
        }
        // If this fails, the next run finds it.
        let _ = self.change("remove", from, || fs::remove_file(from));
        Ok(())
    }

    /// Deletes a file in `entries.partial` that is as the app wrote it; any other goes back to `Entries`.
    fn settle(&mut self, aside: &Path, place: &str) {
        let removed = match self.ours(aside, None) {
            Ok(Some(_open)) => self.change("remove", aside, || fs::remove_file(aside)),
            Ok(None) => return self.put_back(aside, place),
            Err(e) => Err(e),
        };
        if let Err(e) = removed {
            self.skip(&in_partial(aside), why(&e));
        }
    }

    /// Puts what isn't the app's back into `Entries`: at `place`, or beside it if that is taken.
    fn put_back(&mut self, aside: &Path, place: &str) {
        let end = place.rfind('.').filter(|i| !place[*i..].contains('/'));
        let (name, end) = place.split_at(end.unwrap_or(place.len()));
        let mut back = self.make_way_to(place);
        for n in 1..1000 {
            let free = match n {
                1 => place.to_string(),
                n => format!("{name} ({n}){end}"),
            };
            let to = self.at(&free);
            back = back.and_then(|()| match fs::symlink_metadata(aside)?.is_file() {
                true => self.move_new(aside, &to),
                // A folder or a link got in there; neither can be linked or copied.
                false => match fs::symlink_metadata(&to) {
                    Ok(_) => Err(ErrorKind::AlreadyExists.into()),
                    Err(_) => self.change("move back", &to, || fs::rename(aside, &to)),
                },
            });
            match back {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => back = Ok(()),
                Err(e) => return self.skip(&in_partial(aside), why(&e)),
                Ok(()) => {
                    self.left_alone.insert(free);
                    return;
                }
            }
        }
        self.skip(&in_partial(aside), "no free name was found for it".into());
    }

    /// Clears away what a run that was cut short left behind.
    fn recover(&mut self) -> io::Result<()> {
        let left = match fs::read_dir(&self.partial) {
            Ok(items) => items.collect::<io::Result<Vec<_>>>()?,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        for item in left {
            let name = item.file_name().to_string_lossy().into_owned();
            // Without what `aside` put in front.
            let own = |name: &str| {
                let (unique, own) = name.split_once(' ')?;
                let right = unique.len() == 24
                    && unique.bytes().all(|b| b.is_ascii_hexdigit())
                    && !own.is_empty();
                right.then(|| own.to_string())
            };
            let path = item.path();
            // Perhaps only half written, so it can't be checked; but it never held anything of the author's.
            if name.strip_prefix(NEW).and_then(own).is_some()
                && fs::symlink_metadata(&path)?.is_file()
            {
                if let Err(e) = self.change("remove", &path, || fs::remove_file(&path)) {
                    self.skip(&in_partial(&path), why(&e));
                }
                continue;
            }
            self.settle(&path, &own(&name).unwrap_or(name));
        }
        Ok(())
    }
}

/// Which file each entry gets.
struct Plan<'a> {
    run: &'a Run<'a>,
    /// Names that are given away or not to be had, as `same` spells them.
    taken: HashSet<String>,
    theirs: HashMap<String, &'a String>,
    folders: HashMap<String, Vec<&'a String>>,
    /// The next number to try for a name, or a thousand entries of one name would take a million looks.
    next: HashMap<String, u32>,
    in_the_way: BTreeSet<String>,
    /// The folder an entry belongs in, and the file further up it got because of the length.
    higher: Vec<(String, String)>,
}

impl<'a> Plan<'a> {
    fn new(run: &'a Run, disk: &'a Disk) -> Self {
        let mut folders: HashMap<_, Vec<_>> = HashMap::new();
        for folder in &disk.folders {
            folders.entry(same(folder)).or_default().push(folder);
        }
        let theirs = disk
            .files
            .iter()
            .filter(|(_, f)| matches!(f, Found::Theirs));
        Plan {
            run,
            taken: HashSet::new(),
            theirs: theirs.map(|(place, _)| (same(place), place)).collect(),
            folders,
            next: HashMap::new(),
            in_the_way: BTreeSet::new(),
            higher: vec![],
        }
    }

    /// A place that nothing else has: `name`, or "name (2)" and so on.
    fn free(&mut self, folder: &str, name: &str, end: &str, is_folder: bool) -> String {
        let first = join(folder, name);
        let next = self.next.entry(same(&format!("{first}{end}"))).or_insert(1);
        loop {
            let mut place = match *next {
                1 => format!("{first}{end}"),
                n => format!("{first} ({n}){end}"),
            };
            *next += 1;
            let key = same(&place);
            if self.taken.contains(&key) {
                continue;
            }
            if let Some(file) = self.theirs.get(&key) {
                self.in_the_way.insert(file.to_string());
                continue;
            }
            match self.folders.get(&key) {
                Some(_) if !is_folder => continue,
                // A folder that stays keeps its big and small letters.
                Some(there) if !there.contains(&&place) => place = there[0].clone(),
                _ => {}
            }
            self.taken.insert(key);
            return place;
        }
    }

    /// The place of every entry's file. An entry has none if even its name alone makes the path too long.
    fn places(
        &mut self,
        u: &Universe,
        pages: &[Page],
    ) -> Result<HashMap<String, String>, CoreError> {
        let mut inside: HashMap<Option<String>, Vec<(String, String)>> = HashMap::new();
        // A folder without an entry gets none on the disk.
        for f in u
            .folders(TIMELINE)?
            .folders
            .into_iter()
            .filter(|f| f.count > 0)
        {
            inside.entry(f.parent_id).or_default().push((f.id, f.name));
        }
        let mut folders: HashMap<String, String> = HashMap::new();
        let mut waiting = vec![(None, String::new())];
        while let Some((id, place)) = waiting.pop() {
            let mut here = inside.remove(&id).unwrap_or_default();
            here.sort(); // by id, so the older one keeps its name
            for (id, name) in here {
                let place = self.free(&place, &file_name(&name), "", true);
                folders.insert(id.clone(), place.clone());
                waiting.push((Some(id), place));
            }
        }
        let mut places = HashMap::new();
        for page in pages {
            let filed = page.folder.as_ref().and_then(|id| folders.get(id));
            let filed = filed.map_or("", |place| place);
            let mut folder = Some(filed);
            while let Some(at) = folder {
                let place = self.free(at, &file_name(&page.name), ".md", false);
                let path = self.run.at(&place);
                if path.to_string_lossy().encode_utf16().count() <= LONGEST {
                    if at != filed {
                        self.higher.push((filed.into(), place.clone()));
                    }
                    places.insert(page.id.clone(), place);
                    break;
                }
                folder = (!at.is_empty()).then(|| at.rsplit_once('/').map_or("", |(up, _)| up));
            }
        }
        Ok(places)
    }
}

fn join(folder: &str, name: &str) -> String {
    match folder {
        "" => name.into(),
        _ => format!("{folder}/{name}"),
    }
}

/// Equal for names that Windows takes for the same. It may be equal for a few more, which only costs a "(2)".
fn same(place: &str) -> String {
    place.to_uppercase().to_lowercase()
}

/// How the report names a file that is still in `entries.partial`.
fn in_partial(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    format!("../{PARTIAL}/{name}")
}

/// Fails for a link or a junction as for anything else that isn't a folder.
fn real_folder(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path)?.is_dir() {
        true => Ok(()),
        false => Err(io::Error::new(
            ErrorKind::NotADirectory,
            "a link or a file stands where its folder should be",
        )),
    }
}

/// Whether the disk itself refuses, so that going on makes no sense.
fn stops(e: &io::Error) -> bool {
    use ErrorKind::{QuotaExceeded, ReadOnlyFilesystem, StorageFull};
    matches!(e.kind(), QuotaExceeded | ReadOnlyFilesystem | StorageFull)
}

/// In plain words, because the author reads it.
fn why(e: &io::Error) -> String {
    match (e.kind(), e.raw_os_error()) {
        // Sharing and lock violations.
        (_, Some(32 | 33)) if cfg!(windows) => "another program is using it".into(),
        (ErrorKind::AlreadyExists, _) => "another file has taken its name".into(),
        (ErrorKind::PermissionDenied, _) => {
            "the app isn't allowed to read or change what is there".into()
        }
        (ErrorKind::NotFound, _) => "it is no longer there".into(),
        (ErrorKind::StorageFull | ErrorKind::QuotaExceeded, _) => "the disk is full".into(),
        (ErrorKind::ReadOnlyFilesystem, _) => "the disk can only be read".into(),
        // The app's own words.
        (_, None) => e.to_string(),
        _ => format!("the disk or folder can't be used now ({e})"),
    }
}

/// On Windows it can't be opened while another program can write to it, and the other way round. Deleting works.
fn open_alone(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    #[cfg(windows)]
    {
        const READ_AND_DELETE: u32 = 1 | 4;
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, READ_AND_DELETE);
    }
    options.read(true).open(path)
}

/// Whether reading it would fetch it, as with OneDrive's "Free up space".
#[cfg(windows)]
fn only_in_the_cloud(meta: &Metadata) -> bool {
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    let attributes = std::os::windows::fs::MetadataExt::file_attributes(meta);
    attributes & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}
#[cfg(not(windows))]
fn only_in_the_cloud(_: &Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_errors_are_put_in_plain_words() {
        let full = if cfg!(windows) { 112 } else { 28 };
        let code = io::Error::from_raw_os_error;
        assert_eq!(why(&code(full)), "the disk is full");
        let denied = if cfg!(windows) { 5 } else { 13 };
        assert!(why(&code(denied)).starts_with("the app isn't allowed"));
        // Any other: a sentence, with what the system says in brackets.
        assert!(why(&code(1117)).starts_with("the disk or folder can't be used now ("));
        assert_eq!(why(&io::Error::other("our own")), "our own");
    }
}
