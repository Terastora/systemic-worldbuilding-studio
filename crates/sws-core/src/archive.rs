//! Backups (#12): a whole universe in one `.swsarchive`, a ZIP of the database, the assets and a manifest
//! with every file's SHA-256. These work on folders, not on an open `Universe`: a backup reads through its
//! own connection, so it never holds up saving.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{RwLock, RwLockReadGuard, TryLockError};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::migrate::{self, SCHEMA_VERSION};
use crate::universe::{DB_FILE, folder_name};
use crate::{CoreError, Universe, UniverseInfo, now_utc};

const MANIFEST: &str = "manifest.json";
const FORMAT: u32 = 1;
const EXT: &str = "swsarchive";
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Serialize, Deserialize)]
struct Manifest {
    format_version: u32,
    app_version: String,
    universe_id: String,
    name: String,
    schema_version: u32,
    created_at: String,
    /// The last change in it, so an automatic backup can tell that nothing is new.
    revision: i64,
    files: Vec<ManifestFile>,
}

#[derive(Serialize, Deserialize)]
struct ManifestFile {
    path: String,
    size: u64,
    sha256: String,
}

/// One backup in a universe's `backups/` folder.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct BackupInfo {
    pub path: String,
    /// `None` if the file can't be read as a backup.
    pub created_at: Option<String>,
    pub bytes: f64,
    /// Made by the app, which removes it when newer ones replace it.
    pub automatic: bool,
}

fn damaged(why: impl std::fmt::Display) -> CoreError {
    CoreError::Refused(format!("this backup is damaged ({why})"))
}

/// Held for a whole backup, the check before and the pruning after: the daily one and the one on closing
/// may meet.
static ONE_AT_A_TIME: RwLock<()> = RwLock::new(());

/// For deleting stored files: a backup that is being made has listed them and would fail. Refuses rather than
/// waits, because the caller holds up every save.
pub(crate) fn not_during_backup() -> Result<RwLockReadGuard<'static, ()>, CoreError> {
    match ONE_AT_A_TIME.try_read() {
        Ok(guard) => Ok(guard),
        Err(TryLockError::Poisoned(e)) => Ok(e.into_inner()),
        Err(TryLockError::WouldBlock) => Err(CoreError::Refused(
            "A backup is being made. Try again when it is finished".into(),
        )),
    }
}

/// Backs up the universe in `dir` into the folder `to`, or into its own `backups/`.
pub fn backup(dir: &Path, to: Option<&Path>) -> Result<BackupInfo, CoreError> {
    let _guard = ONE_AT_A_TIME.write().unwrap_or_else(|e| e.into_inner());
    let own = dir.join("backups");
    let name = Universe::peek(dir)?.name;
    let name = folder_name(&name).unwrap_or_else(|_| "Universe".into());
    write_archive(dir, to.unwrap_or(&own), &format!("{name} "))
}

/// The backup made on closing and once a day. Does nothing if `keep` is 0, if nothing changed since the
/// last one, or if `daily` and that one is less than a day old. Then only the newest `keep` stay.
pub fn auto_backup(dir: &Path, keep: u32, daily: bool) -> Result<Option<BackupInfo>, CoreError> {
    if keep == 0 {
        return Ok(None);
    }
    let _guard = ONE_AT_A_TIME.write().unwrap_or_else(|e| e.into_inner());
    let own = dir.join("backups");
    if let Some(last) = automatic_ones(&own).pop() {
        // A time in the future counts as old: a wrong clock must not stop backups.
        let age = last.metadata()?.modified()?.elapsed().unwrap_or(DAY);
        if daily && age < DAY {
            return Ok(None);
        }
        let conn =
            Connection::open_with_flags(dir.join(DB_FILE), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        if open_archive(&last).is_ok_and(|(_, m)| m.revision == last_revision(&conn)) {
            return Ok(None);
        }
    }
    let made = write_archive(dir, &own, "auto-")?;
    let mut old = automatic_ones(&own);
    old.retain(|p| p.as_path() != Path::new(&made.path));
    let extra = (old.len() + 1).saturating_sub(keep as usize);
    for path in old.iter().take(extra) {
        // The new backup is made, so a file that is locked now is left for the next time.
        let _ = std::fs::remove_file(path);
    }
    // What a crash left of an unfinished backup.
    for path in list(&own).unwrap_or_default() {
        let age = path.metadata().and_then(|m| m.modified());
        if path.extension().is_some_and(|e| e == "partial")
            && age.is_ok_and(|t| t.elapsed().is_ok_and(|a| a > DAY))
        {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(Some(made))
}

/// The backups in the universe's own folder, newest first.
pub fn backups(dir: &Path) -> Vec<BackupInfo> {
    let mut found: Vec<_> = list(&dir.join("backups"))
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == EXT))
        .map(|p| describe(&p))
        .collect();
    found.sort_by(|a, b| (&b.created_at, &b.path).cmp(&(&a.created_at, &a.path)));
    found
}

/// Restores into a new folder inside `parent`, or next to the universe whose `backups/` holds the file.
/// Nothing that exists is changed, and nothing is left behind if it fails.
pub fn restore(archive: &Path, parent: Option<&Path>) -> Result<UniverseInfo, CoreError> {
    let beside = archive
        .parent()
        .filter(|b| b.file_name().is_some_and(|n| n == "backups"))
        .and_then(|b| b.parent()?.parent());
    let parent = parent.or(beside).ok_or_else(|| {
        CoreError::Refused("choose the folder to put the restored universe in".into())
    })?;
    if parent.join(DB_FILE).exists() {
        return Err(CoreError::InsideUniverse(parent.display().to_string()));
    }
    let (mut zip, manifest) = open_archive(archive)?;
    std::fs::create_dir_all(parent)?;
    let partial = parent.join(format!("{}.partial", uuid::Uuid::now_v7()));
    std::fs::create_dir(&partial)?;
    let restored = (|| {
        std::fs::create_dir(partial.join("assets"))?;
        for file in &manifest.files {
            let path = partial.join(&file.path);
            std::fs::create_dir_all(path.parent().expect("inside the new folder"))?;
            let mut out = File::create(path)?;
            copy_checked(&mut zip, file, &mut out)?;
            out.sync_all()?;
        }
        prepare(&partial, &manifest)?;
        let folder = folder_name(&manifest.name).unwrap_or_else(|_| "Restored universe".into());
        let target = unused_folder(parent, &folder, "restored");
        move_folder(&partial, &target)?;
        // Fails if the path is now too long for SQLite.
        Universe::peek(&target).inspect_err(|_| {
            let _ = std::fs::remove_dir_all(&target); // this call created it
        })
    })();
    if restored.is_err() {
        let _ = std::fs::remove_dir_all(&partial); // this call created it
    }
    restored
}

/// `<parent>/<name>`, or `<name> (<label>)`, `<name> (<label> 2)`... if that is taken.
pub(crate) fn unused_folder(parent: &Path, name: &str, label: &str) -> PathBuf {
    (1..)
        .map(|n| match n {
            1 => parent.join(name),
            2 => parent.join(format!("{name} ({label})")),
            n => parent.join(format!("{name} ({label} {})", n - 1)),
        })
        .find(|p| !p.exists())
        .expect("an unused name exists")
}

/// Gives a finished folder its name.
pub(crate) fn move_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    // A virus scanner may still be reading the new files, and Windows then refuses to rename.
    for _ in 0..10 {
        if std::fs::rename(from, to).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    std::fs::rename(from, to)
}

/// Checks the unpacked database against the manifest and upgrades it if it is older.
fn prepare(dir: &Path, manifest: &Manifest) -> Result<(), CoreError> {
    let db = dir.join(DB_FILE);
    let mut conn = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let check: String = conn
        .query_row("PRAGMA quick_check", [], |r| r.get(0))
        .map_err(damaged)?;
    let info = Universe::peek(dir).map_err(damaged)?;
    if check != "ok"
        || info.id != manifest.universe_id
        || info.schema_version != manifest.schema_version
    {
        return Err(damaged("its database doesn't match its list of contents"));
    }
    conn.pragma_update(None, "journal_mode", "WAL")?;
    migrate::upgrade(&mut conn, info.schema_version)?;
    // Otherwise a universe that was archived when it was backed up would come back hidden.
    conn.execute("DELETE FROM universe_meta WHERE key = 'archived_at'", [])?;
    Ok(())
}

/// Opens an archive and checks everything but the files' contents.
fn open_archive(path: &Path) -> Result<(ZipArchive<File>, Manifest), CoreError> {
    let file = File::open(path)?;
    let mut zip = ZipArchive::new(file).map_err(|e| match e {
        zip::result::ZipError::Io(e) if e.kind() != std::io::ErrorKind::UnexpectedEof => e.into(),
        _ => damaged("it isn't a complete .swsarchive file"),
    })?;
    let manifest: serde_json::Value = {
        let entry = zip
            .by_name(MANIFEST)
            .map_err(|_| damaged("its list of contents is missing"))?;
        // Limited, because a tampered file could unpack to any size.
        serde_json::from_reader(entry.take(64 << 20)).map_err(damaged)?
    };
    // The version is read first: a newer format may look different in every other way.
    if manifest["format_version"]
        .as_u64()
        .is_some_and(|v| v > FORMAT.into())
    {
        return Err(CoreError::Refused(
            "this backup was made by a newer version of the app; update the app to restore it"
                .into(),
        ));
    }
    let manifest: Manifest = serde_json::from_value(manifest).map_err(damaged)?;
    if manifest.schema_version > SCHEMA_VERSION {
        return Err(CoreError::UnsupportedSchema {
            found: manifest.schema_version,
            supported: SCHEMA_VERSION,
        });
    }
    let listed: HashSet<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    let names: Vec<_> = zip
        .file_names()
        .collect::<Result<_, _>>()
        .map_err(damaged)?;
    let held: HashSet<&str> = names
        .iter()
        .map(|n| &**n)
        .filter(|n| *n != MANIFEST)
        .collect();
    if listed != held || listed.len() != manifest.files.len() || !listed.contains(DB_FILE) {
        return Err(damaged("it doesn't hold the files it lists"));
    }
    // These become file paths: nothing but the names a backup writes.
    if let Some(odd) = listed.iter().find(|p| **p != DB_FILE && !is_asset(p)) {
        return Err(damaged(format!("unexpected file {odd:?}")));
    }
    Ok((zip, manifest))
}

/// `assets/<first two hex digits>/<sha256>.<ext>`, with an extension the app gives: nothing in `assets/`,
/// also from someone else's universe, can be started by a double-click.
pub(crate) fn is_asset(path: &str) -> bool {
    let hex = |s: &str| s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let parts: Vec<&str> = path.split('/').collect();
    let ["assets", start, file] = parts[..] else {
        return false;
    };
    let Some((sha, ext)) = file.split_once('.') else {
        return false;
    };
    sha.len() == 64
        && hex(sha)
        && start.len() == 2
        && sha.starts_with(start)
        && matches!(ext, "png" | "jpg" | "webp" | "gif" | "bin")
}

fn copy_checked(
    zip: &mut ZipArchive<File>,
    file: &ManifestFile,
    out: &mut impl Write,
) -> Result<(), CoreError> {
    let entry = zip.by_name(&file.path).map_err(damaged)?;
    // One byte more than listed is enough to notice that it is longer, and never fills the disk.
    let (size, sha256) = copy_hashed(entry.take(file.size.saturating_add(1)), out, damaged)?;
    if size != file.size || sha256 != file.sha256 {
        return Err(damaged(format!("{} doesn't match its checksum", file.path)));
    }
    Ok(())
}

/// Copies and returns the size and SHA-256. `unreadable` says what a failed read means; a failed write is
/// always the disk's.
pub(crate) fn copy_hashed(
    mut from: impl Read,
    to: &mut impl Write,
    unreadable: impl Fn(std::io::Error) -> CoreError,
) -> Result<(u64, String), CoreError> {
    let (mut hash, mut size, mut buffer) = (Sha256::new(), 0, vec![0; 1 << 16]);
    loop {
        let n = from.read(&mut buffer).map_err(&unreadable)?;
        if n == 0 {
            return Ok((size, format!("{:x}", hash.finalize())));
        }
        hash.update(&buffer[..n]);
        to.write_all(&buffer[..n])?;
        size += n as u64;
    }
}

/// Writes `<to>/<prefix><UTC time>.swsarchive`, reads it back against its manifest, then names it.
fn write_archive(dir: &Path, to: &Path, prefix: &str) -> Result<BackupInfo, CoreError> {
    let info = Universe::peek(dir)?;
    if info.schema_version > SCHEMA_VERSION {
        return Err(CoreError::UnsupportedSchema {
            found: info.schema_version,
            supported: SCHEMA_VERSION,
        });
    }
    std::fs::create_dir_all(to)?;
    // Short, because Windows limits the length of a path.
    let unique = &uuid::Uuid::now_v7().simple().to_string()[24..];
    let partial = to.join(format!("{unique}.partial"));
    let db = to.join(format!("{unique}.db.partial"));
    let written = (|| {
        let conn =
            Connection::open_with_flags(dir.join(DB_FILE), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        migrate::snapshot(&conn, &db, info.schema_version)?;
        // A folder that can't be read stops the backup: one without its pictures must not replace a good one.
        // Listed after the database was copied: a picture's file is always stored before its record.
        let mut files = vec![(DB_FILE.to_string(), db.clone())];
        for sub in list(&dir.join("assets"))?.iter().filter(|s| s.is_dir()) {
            for file in list(sub)? {
                let path = [Some("assets"), name_of(sub), name_of(&file)];
                let path = path.map(Option::unwrap_or_default).join("/");
                if is_asset(&path) {
                    files.push((path, file));
                }
            }
        }
        let created_at = now_utc();
        let mut zip = ZipWriter::new(File::create(&partial)?);
        let failed = |e: zip::result::ZipError| CoreError::Io(e.to_string());
        let mut manifest = Manifest {
            format_version: FORMAT,
            app_version: env!("CARGO_PKG_VERSION").into(),
            universe_id: info.id,
            name: info.name,
            schema_version: info.schema_version,
            created_at: created_at.clone(),
            revision: last_revision(&Connection::open_with_flags(
                &db,
                OpenFlags::SQLITE_OPEN_READ_ONLY,
            )?),
            files: vec![],
        };
        for (path, file) in files {
            let from = File::open(&file)?;
            // Pictures are compressed already.
            let method = match path == DB_FILE {
                true => CompressionMethod::Deflated,
                false => CompressionMethod::Stored,
            };
            let options = SimpleFileOptions::default()
                .compression_method(method)
                .large_file(from.metadata()?.len() >= u32::MAX.into());
            zip.start_file(&path, options).map_err(failed)?;
            let (size, sha256) = copy_hashed(from, &mut zip, CoreError::from)?;
            manifest.files.push(ManifestFile { path, size, sha256 });
        }
        zip.start_file(MANIFEST, SimpleFileOptions::default())
            .map_err(failed)?;
        let text =
            serde_json::to_vec_pretty(&manifest).map_err(|e| CoreError::Io(e.to_string()))?;
        zip.write_all(&text)?;
        zip.finish().map_err(failed)?.sync_all()?;

        (|| {
            let (mut zip, manifest) = open_archive(&partial)?;
            for file in &manifest.files {
                copy_checked(&mut zip, file, &mut std::io::sink())?;
            }
            Ok(())
        })()
        .map_err(|e: CoreError| {
            CoreError::Io(format!(
                "the new backup could not be read back, so it was not kept: {e}"
            ))
        })?;
        let stamp = created_at.replace(['-', ':'], "");
        let path = (1..)
            .map(|n| match n {
                1 => to.join(format!("{prefix}{stamp}.{EXT}")),
                n => to.join(format!("{prefix}{stamp}-{n}.{EXT}")),
            })
            .find(|p| !p.exists())
            .expect("an unused name exists");
        std::fs::rename(&partial, &path)?;
        Ok(describe(&path))
    })();
    let _ = std::fs::remove_file(&db);
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    written
}

fn describe(path: &Path) -> BackupInfo {
    BackupInfo {
        path: path.display().to_string(),
        created_at: open_archive(path).ok().map(|(_, m)| m.created_at),
        bytes: path.metadata().map_or(0, |m| m.len()) as f64,
        automatic: is_automatic(path),
    }
}

/// `auto-<time>` or `auto-<time>-<n>`, exactly: renaming a backup is how the author keeps it.
fn is_automatic(path: &Path) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let shape = |s: &str| {
        let (time, n) = s.split_once('-').unwrap_or((s, "1"));
        let Some((day, clock)) = time.strip_suffix('Z').and_then(|t| t.split_once('T')) else {
            return false;
        };
        digits(n) && digits(day) && day.len() == 8 && digits(clock) && clock.len() == 6
    };
    path.extension().is_some_and(|e| e == EXT)
        && path
            .file_stem()
            .and_then(|s| s.to_str()?.strip_prefix("auto-"))
            .is_some_and(shape)
}

/// Oldest first: the time is in the name. One from the future was made while the clock was wrong. It counts
/// as the oldest, or it would push out every real one after it.
fn automatic_ones(folder: &Path) -> Vec<PathBuf> {
    let now = format!("auto-{}", now_utc().replace(['-', ':'], ""));
    let mut found = list(folder).unwrap_or_default();
    found.retain(|p| is_automatic(p));
    found.sort_by_key(|p| {
        // Without the extension, or `<time>-2` would come before `<time>`.
        let stem = p.file_stem().unwrap_or_default().to_string_lossy();
        (stem[..now.len()] <= *now, stem.into_owned())
    });
    found
}

/// The number of the last change, or 0 for a universe older than the change log.
fn last_revision(conn: &Connection) -> i64 {
    conn.query_row("SELECT coalesce(max(seq), 0) FROM revision", [], |r| {
        r.get(0)
    })
    .unwrap_or(0)
}

fn name_of(path: &Path) -> Option<&str> {
    path.file_name()?.to_str()
}

/// A folder that isn't there is empty; one that can't be read is an error.
pub(crate) fn list(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    match std::fs::read_dir(folder) {
        Ok(entries) => entries.map(|e| Ok(e?.path())).collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_deleted_while_a_backup_reads_the_files() {
        let tmp = tempfile::tempdir().unwrap();
        let u = Universe::create(tmp.path(), "T").unwrap();
        let backup = ONE_AT_A_TIME.write().unwrap();
        let why = u.delete_unused_files(&[]).unwrap_err().to_string();
        assert!(why.starts_with("A backup is being made"), "{why}");
        drop(backup);
        u.delete_unused_files(&[]).unwrap();
    }
}
