use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::migrate::{self, SCHEMA_VERSION};
use crate::{CoreError, CoreEvent, EventSink, NoopSink};

fn meta_value(conn: &Connection, key: &str) -> Result<String, CoreError> {
    conn.query_row(
        "SELECT value FROM universe_meta WHERE key = ?1",
        [key],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| CoreError::Db(format!("universe_meta is missing '{key}'")))
}

fn schema_version(conn: &Connection) -> Result<u32, CoreError> {
    meta_value(conn, "schema_version")?
        .parse()
        .map_err(|_| CoreError::Db("schema_version is not a number".into()))
}

/// A folder name that is valid on Windows, macOS and Linux, derived from a universe name.
fn folder_name(name: &str) -> Result<String, CoreError> {
    let kept: String = name
        .chars()
        .filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c))
        .collect();
    let folder = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let folder = folder.trim_end_matches(['.', ' ']).to_string();
    let stem = folder.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if folder.is_empty() || reserved {
        return Err(CoreError::InvalidName(name.to_string()));
    }
    Ok(folder)
}
const DB_FILE: &str = "universe.sqlite";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UniverseInfo {
    pub id: String,
    pub name: String,
    pub path: String,
    pub schema_version: u32,
    pub created_at: String,
}

/// An open universe folder: `universe.sqlite` plus `assets/`.
pub struct Universe {
    #[allow(dead_code)] // read by resolve tests now; the entity services (#9) are the real callers
    pub(crate) conn: Connection,
    info: UniverseInfo,
}

impl std::fmt::Debug for Universe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Universe")
            .field("info", &self.info)
            .finish_non_exhaustive()
    }
}

impl Universe {
    pub fn create(dir: &Path, name: &str) -> Result<Self, CoreError> {
        Self::create_with(dir, name, &NoopSink)
    }

    pub fn open(dir: &Path) -> Result<Self, CoreError> {
        Self::open_with(dir, &NoopSink)
    }

    /// Creates the universe in a new subfolder of `parent`, named after the universe.
    pub fn create_in(parent: &Path, name: &str) -> Result<Self, CoreError> {
        Self::create_in_with(parent, name, &NoopSink)
    }

    pub fn create_in_with(
        parent: &Path,
        name: &str,
        sink: &dyn EventSink,
    ) -> Result<Self, CoreError> {
        if parent.join(DB_FILE).exists() {
            return Err(CoreError::InsideUniverse(parent.display().to_string()));
        }
        let dir = parent.join(folder_name(name)?);
        if dir.join(DB_FILE).exists() {
            return Err(CoreError::AlreadyExists(dir.display().to_string()));
        }
        if dir.is_dir() && std::fs::read_dir(&dir)?.next().is_some() {
            return Err(CoreError::FolderNotEmpty(dir.display().to_string()));
        }
        Self::create_with(&dir, name.trim(), sink)
    }

    pub fn create_with(dir: &Path, name: &str, sink: &dyn EventSink) -> Result<Self, CoreError> {
        let db = dir.join(DB_FILE);
        if db.exists() {
            return Err(CoreError::AlreadyExists(dir.display().to_string()));
        }
        let dir_existed = dir.exists();
        std::fs::create_dir_all(dir)?;
        match Self::initialise(dir, &db, name) {
            Ok(conn) => Self::finish_open(dir, conn, sink),
            Err(e) => {
                // Leave nothing half-made behind: a stray universe.sqlite would block both Create and Open.
                for suffix in ["", "-wal", "-shm", "-journal"] {
                    let _ = std::fs::remove_file(dir.join(format!("{DB_FILE}{suffix}")));
                }
                let _ = std::fs::remove_dir(dir.join("assets"));
                if !dir_existed {
                    let _ = std::fs::remove_dir(dir);
                }
                Err(e)
            }
        }
    }

    /// Creates the database (schema + identity in one transaction) and the assets folder.
    fn initialise(dir: &Path, db: &Path, name: &str) -> Result<Connection, CoreError> {
        let mut conn = Connection::open(db)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let tx = conn.transaction()?;
        tx.execute_batch(migrate::initial())?;
        tx.execute(
            "INSERT INTO universe_meta(key, value) VALUES
               ('id', ?1), ('name', ?2), ('schema_version', ?3),
               ('created_at', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
            (uuid::Uuid::now_v7().to_string(), name, "1"),
        )?;
        tx.commit()?;
        migrate::upgrade(&mut conn, 1)?;
        std::fs::create_dir(dir.join("assets"))?;
        Ok(conn)
    }

    pub fn open_with(dir: &Path, sink: &dyn EventSink) -> Result<Self, CoreError> {
        let db = dir.join(DB_FILE);
        if !db.is_file() {
            return Err(CoreError::NotAUniverse(dir.display().to_string()));
        }
        // No CREATE flag, and nothing is written before the version check below.
        let mut conn = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let version = schema_version(&conn)?;
        if version > SCHEMA_VERSION {
            return Err(CoreError::UnsupportedSchema {
                found: version,
                supported: SCHEMA_VERSION,
            });
        }
        if version < SCHEMA_VERSION {
            migrate::backup(dir, &conn, version)?;
            migrate::upgrade(&mut conn, version)?;
        }
        Self::finish_open(dir, conn, sink)
    }

    fn finish_open(dir: &Path, conn: Connection, sink: &dyn EventSink) -> Result<Self, CoreError> {
        let meta = |key: &str| meta_value(&conn, key);
        let version = schema_version(&conn)?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let info = UniverseInfo {
            id: meta("id")?,
            name: meta("name")?,
            path: dir.display().to_string(),
            schema_version: version,
            created_at: meta("created_at")?,
        };
        sink.emit(CoreEvent::UniverseOpened(info.clone()));
        Ok(Self { conn, info })
    }

    pub fn info(&self) -> UniverseInfo {
        self.info.clone()
    }
}
