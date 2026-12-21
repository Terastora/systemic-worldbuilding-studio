use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{CoreError, CoreEvent, EventSink, NoopSink};

pub const SCHEMA_VERSION: u32 = 1;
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
    #[allow(dead_code)] // used by the entity services that follow the skeleton
    conn: Connection,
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

    pub fn create_with(dir: &Path, name: &str, sink: &dyn EventSink) -> Result<Self, CoreError> {
        let db = dir.join(DB_FILE);
        if db.exists() {
            return Err(CoreError::AlreadyExists(dir.display().to_string()));
        }
        std::fs::create_dir_all(dir.join("assets"))?;
        let conn = Connection::open(&db)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.execute_batch(include_str!("../migrations/0001_init.sql"))?;
        conn.execute(
            "INSERT INTO universe_meta(key, value) VALUES
               ('id', ?1), ('name', ?2), ('schema_version', ?3),
               ('created_at', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
            (
                uuid::Uuid::now_v7().to_string(),
                name,
                SCHEMA_VERSION.to_string(),
            ),
        )?;
        Self::finish_open(dir, conn, sink)
    }

    pub fn open_with(dir: &Path, sink: &dyn EventSink) -> Result<Self, CoreError> {
        let db = dir.join(DB_FILE);
        if !db.is_file() {
            return Err(CoreError::NotAUniverse(dir.display().to_string()));
        }
        // No CREATE flag, and nothing is written before the version check below.
        let conn = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        Self::finish_open(dir, conn, sink)
    }

    fn finish_open(dir: &Path, conn: Connection, sink: &dyn EventSink) -> Result<Self, CoreError> {
        let meta = |key: &str| -> Result<String, CoreError> {
            conn.query_row(
                "SELECT value FROM universe_meta WHERE key = ?1",
                [key],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| CoreError::Db(format!("universe_meta is missing '{key}'")))
        };
        let version: u32 = meta("schema_version")?
            .parse()
            .map_err(|_| CoreError::Db("schema_version is not a number".into()))?;
        if version > SCHEMA_VERSION {
            return Err(CoreError::UnsupportedSchema {
                found: version,
                supported: SCHEMA_VERSION,
            });
        }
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
