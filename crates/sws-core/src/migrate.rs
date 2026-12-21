//! Forward-only schema migrations, embedded in the binary. `universe_meta.schema_version` records the
//! applied version. Never edit a released migration: add a new file instead.

use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::CoreError;

const MIGRATIONS: &[(u32, &str)] = &[
    (1, include_str!("../migrations/0001_init.sql")),
    (2, include_str!("../migrations/0002_core_schema.sql")),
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
        tx.execute(
            "UPDATE universe_meta SET value = ?1 WHERE key = 'schema_version'",
            [version.to_string()],
        )?;
        tx.commit()?;
    }
    Ok(())
}

/// Copies the database, as it is now, to `backups/pre-migration-v<from>-<UTC time>.sqlite`.
pub(crate) fn backup(dir: &Path, conn: &Connection, from: u32) -> Result<PathBuf, CoreError> {
    let backups = dir.join("backups");
    std::fs::create_dir_all(&backups)?;
    let stamp: String =
        conn.query_row("SELECT strftime('%Y%m%dT%H%M%SZ', 'now')", [], |r| r.get(0))?;
    let mut path = backups.join(format!("pre-migration-v{from}-{stamp}.sqlite"));
    for n in 2.. {
        if !path.exists() {
            break;
        }
        path = backups.join(format!("pre-migration-v{from}-{stamp}-{n}.sqlite"));
    }
    conn.execute("VACUUM INTO ?1", [path.to_string_lossy()])?;
    Ok(path)
}
