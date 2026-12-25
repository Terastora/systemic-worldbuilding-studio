//! Forward-only schema migrations, embedded in the binary. `universe_meta.schema_version` records the
//! applied version. Never edit a released migration: add a new file instead.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::CoreError;

const MIGRATIONS: &[(u32, &str)] = &[
    (1, include_str!("../migrations/0001_init.sql")),
    (2, include_str!("../migrations/0002_core_schema.sql")),
    (3, include_str!("../migrations/0003_referrer_indexes.sql")),
    (4, include_str!("../migrations/0004_pictures.sql")),
    (5, include_str!("../migrations/0005_search.sql")),
    (6, include_str!("../migrations/0006_relationships.sql")),
    (7, include_str!("../migrations/0007_folders.sql")),
    (8, include_str!("../migrations/0008_attachments.sql")),
    (9, include_str!("../migrations/0009_saved_queries.sql")),
    (10, include_str!("../migrations/0010_calculated_fields.sql")),
    (11, include_str!("../migrations/0011_backgrounds.sql")),
    (12, include_str!("../migrations/0012_fact_box.sql")),
    (13, include_str!("../migrations/0013_sides.sql")),
    (14, include_str!("../migrations/0014_calendars.sql")),
];

/// The newest schema version this build can read and write.
pub const SCHEMA_VERSION: u32 = MIGRATIONS[MIGRATIONS.len() - 1].0;

/// SQL that creates version 1 (`universe_meta`); the caller seeds the universe identity.
pub(crate) fn initial() -> &'static str {
    MIGRATIONS[0].1
}

/// Applies every migration after `from`, each in its own transaction together with its version bump.
pub(crate) fn upgrade(conn: &mut Connection, from: u32) -> Result<(), CoreError> {
    for (version, sql) in MIGRATIONS.iter().filter(|(v, _)| *v > from) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        match *version {
            12 => crate::entries::index_text_fields(&tx)?,
            14 => crate::seconds::convert(&tx)?,
            _ => {}
        }
        tx.execute(
            "UPDATE universe_meta SET value = ?1 WHERE key = 'schema_version'",
            [version.to_string()],
        )?;
        tx.commit()?;
    }
    Ok(())
}

/// Backs up and upgrades a universe that nobody else has open, now or until it is done: an older version of the app
/// would go on writing in its own way into tables that mean something else by then.
pub(crate) fn upgrade_alone(dir: &Path, conn: &mut Connection, from: u32) -> Result<(), CoreError> {
    let mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
    let done = hold(conn).and_then(|()| {
        let saved = backup(dir, conn, from)?;
        upgrade(conn, from).inspect_err(|_| {
            // Still the version that was copied: the next try makes the same copy again.
            if crate::universe::schema_version(conn).is_ok_and(|now| now == from) {
                let _ = std::fs::remove_file(&saved);
            }
        })
    });
    let after = if done.is_ok() { "WAL" } else { &mode };
    let released = release(conn, after);
    done.and(released)
}

pub(crate) const OPEN_ELSEWHERE: &str =
    "This universe is open in another window or program. Close it there, then open it again.";

/// Leaving WAL works only for the last connection there is, in this program or another.
fn hold(conn: &Connection) -> Result<(), CoreError> {
    let held = conn
        .pragma_update(None, "locking_mode", "EXCLUSIVE")
        .and_then(|()| conn.pragma_update(None, "journal_mode", "DELETE"))
        .and_then(|()| conn.execute_batch("BEGIN EXCLUSIVE; COMMIT"));
    held.map_err(|e| match e.sqlite_error_code() {
        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => {
            CoreError::Refused(OPEN_ELSEWHERE.into())
        }
        _ => e.into(),
    })
}

fn release(conn: &Connection, mode: &str) -> Result<(), CoreError> {
    conn.pragma_update(None, "locking_mode", "NORMAL")?;
    // The lock goes with the next look at the file.
    crate::universe::schema_version(conn)?;
    // If somebody was quicker, the universe is only slower for now: opening it again puts that right.
    let _ = conn.pragma_update(None, "journal_mode", mode);
    Ok(())
}

/// Copies the database, as it is now, to `backups/pre-migration-v<from>-<UTC time>.sqlite`.
/// The copy is written under a `.partial` name, flushed to disk (VACUUM INTO does not sync), checked,
/// and only then renamed: a file with the final name is always a complete, readable backup.
pub(crate) fn backup(dir: &Path, conn: &Connection, from: u32) -> Result<PathBuf, CoreError> {
    backup_named(dir, conn, &format!("pre-migration-v{from}"), from)
}

/// The same checked backup under `backups/<label>-<UTC time>.sqlite`; `version` is the schema version the
/// copy must report.
pub(crate) fn backup_named(
    dir: &Path,
    conn: &Connection,
    label: &str,
    from: u32,
) -> Result<PathBuf, CoreError> {
    let backups = dir.join("backups");
    std::fs::create_dir_all(&backups)?;
    let stamp: String =
        conn.query_row("SELECT strftime('%Y%m%dT%H%M%SZ', 'now')", [], |r| r.get(0))?;
    let mut path = backups.join(format!("{label}-{stamp}.sqlite"));
    for n in 2.. {
        if !path.exists() {
            break;
        }
        path = backups.join(format!("{label}-{stamp}-{n}.sqlite"));
    }
    let partial = path.with_extension("sqlite.partial");
    let _ = std::fs::remove_file(&partial);
    snapshot(conn, &partial, from)?;
    std::fs::rename(&partial, &path)?;
    Ok(path)
}

/// A consistent copy of the database at `to`, flushed to disk and checked.
pub(crate) fn snapshot(conn: &Connection, to: &Path, version: u32) -> Result<(), CoreError> {
    conn.execute("VACUUM INTO ?1", [to.to_string_lossy()])?;
    std::fs::OpenOptions::new()
        .write(true)
        .open(to)?
        .sync_all()?;
    let copy = Connection::open_with_flags(to, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let check: String = copy.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    let found: String = copy.query_row(
        "SELECT value FROM universe_meta WHERE key = 'schema_version'",
        [],
        |r| r.get(0),
    )?;
    if check != "ok" || found != version.to_string() {
        return Err(CoreError::Db(format!(
            "backup {} failed its check",
            to.display()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::MIGRATIONS;

    /// A universe that was upgraded past a missing version would never get it.
    #[test]
    fn no_version_is_missing() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/migrations");
        let files = std::fs::read_dir(folder).unwrap();
        let mut files: Vec<u32> = files
            .map(|f| {
                f.unwrap().file_name().to_string_lossy()[..4]
                    .parse()
                    .unwrap()
            })
            .collect();
        files.sort();
        let versions: Vec<u32> = MIGRATIONS.iter().map(|(v, _)| *v).collect();
        assert_eq!(versions, files, "each file is in the list, in order");
        let all: Vec<u32> = (1..=versions.len() as u32).collect();
        assert_eq!(versions, all);
    }
}
