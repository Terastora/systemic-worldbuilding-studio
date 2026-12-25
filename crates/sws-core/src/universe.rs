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

pub(crate) fn schema_version(conn: &Connection) -> Result<u32, CoreError> {
    meta_value(conn, "schema_version")?
        .parse()
        .map_err(|_| CoreError::Db("schema_version is not a number".into()))
}

/// A folder name that is valid on Windows, macOS and Linux, derived from a universe name.
pub(crate) fn folder_name(name: &str) -> Result<String, CoreError> {
    let folder = without_forbidden(name);
    if folder.is_empty() || is_reserved(&folder) {
        return Err(CoreError::InvalidName(name.to_string()));
    }
    Ok(folder)
}

/// The same for any text at all: what `folder_name` refuses gets another name, and a long one is cut.
pub(crate) fn file_name(text: &str) -> String {
    let mut name: String = without_forbidden(text).chars().take(80).collect();
    name.truncate(name.floor_char_boundary(200));
    name.truncate(name.trim_end_matches(['.', ' ']).len());
    if name.is_empty() {
        return "Untitled".into();
    }
    if is_reserved(&name) {
        name.insert(name.find('.').unwrap_or(name.len()), '_');
    }
    name
}

fn without_forbidden(name: &str) -> String {
    let kept: String = name
        .chars()
        .filter(|c| !c.is_control() && !r#"<>:"/\|?*"#.contains(*c))
        .collect();
    let name = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    name.trim_end_matches(['.', ' ']).into()
}

/// Whether Windows keeps the name for a device, whatever follows the first dot.
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end();
    let stem = stem.to_ascii_uppercase();
    let port = stem.strip_prefix("COM").or(stem.strip_prefix("LPT"));
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || port.is_some_and(|n| {
        let mut n = n.chars();
        n.next()
            .is_some_and(|d| d.is_ascii_digit() || "¹²³".contains(d))
            && n.next().is_none()
    })
}
pub(crate) const DB_FILE: &str = "universe.sqlite";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UniverseInfo {
    pub id: String,
    pub name: String,
    pub path: String,
    pub schema_version: u32,
    pub created_at: String,
    /// Hidden from the universe list unless archived universes are shown. Nothing is deleted.
    pub archived: bool,
}

/// An open universe folder: `universe.sqlite` plus `assets/`.
pub struct Universe {
    pub(crate) conn: Connection,
    /// The second at which the world is looked at; only while `as_of` runs.
    pub(crate) at: std::cell::Cell<Option<i64>>,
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
                discard(dir, dir_existed);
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
        Self::open_inner(dir, sink, true)
    }

    /// Opens without ever upgrading: an older universe is refused (`NeedsUpgrade`). For quick actions
    /// from the universe list, which must not migrate a universe the author did not open.
    pub fn open_current(dir: &Path) -> Result<Self, CoreError> {
        Self::open_inner(dir, &NoopSink, false)
    }

    /// For looking only: nothing in the universe can change through it.
    pub(crate) fn open_read_only(dir: &Path) -> Result<Self, CoreError> {
        let (found, supported) = (Self::peek(dir)?.schema_version, SCHEMA_VERSION);
        if found > supported {
            return Err(CoreError::UnsupportedSchema { found, supported });
        }
        if found < supported {
            return Err(CoreError::NeedsUpgrade { found, supported });
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
        let conn = Connection::open_with_flags(dir.join(DB_FILE), flags)?;
        Self::finish_open(dir, conn, &NoopSink)
    }

    fn open_inner(dir: &Path, sink: &dyn EventSink, upgrade: bool) -> Result<Self, CoreError> {
        // Somebody else upgrades it just now, or has it to themselves for another reason.
        Self::open_once(dir, sink, upgrade).map_err(|e| match e {
            CoreError::Db(why) if why == "database is locked" => {
                CoreError::Refused(migrate::OPEN_ELSEWHERE.into())
            }
            e => e,
        })
    }

    fn open_once(dir: &Path, sink: &dyn EventSink, upgrade: bool) -> Result<Self, CoreError> {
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
        if version < SCHEMA_VERSION && !upgrade {
            return Err(CoreError::NeedsUpgrade {
                found: version,
                supported: SCHEMA_VERSION,
            });
        }
        if version < SCHEMA_VERSION {
            migrate::upgrade_alone(dir, &mut conn, version)?;
        }
        // Only in this mode is it seen at the next upgrade that somebody has the universe open. A copied backup, or
        // an upgrade that was cut off, has another.
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        Self::finish_open(dir, conn, sink)
    }

    fn finish_open(dir: &Path, conn: Connection, sink: &dyn EventSink) -> Result<Self, CoreError> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        // Up to 64 MB. With SQLite's 2 MB, a search through 10,000 articles reads them again and again.
        conn.pragma_update(None, "cache_size", -65536)?;
        let info = read_info(dir, &conn)?;
        sink.emit(CoreEvent::UniverseOpened(info.clone()));
        Ok(Self {
            conn,
            at: Default::default(),
            info,
        })
    }

    pub fn info(&self) -> UniverseInfo {
        self.info.clone()
    }

    /// Reads a universe's identity without changing its data: no migration, no backup. For lists.
    /// (SQLite may still create its `-shm`/`-wal` side files for a WAL database.)
    pub fn peek(dir: &Path) -> Result<UniverseInfo, CoreError> {
        let db = dir.join(DB_FILE);
        if !db.is_file() {
            return Err(CoreError::NotAUniverse(dir.display().to_string()));
        }
        let conn = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        read_info(dir, &conn)
    }

    /// Archiving only sets a flag inside the universe; it deletes and moves nothing.
    pub fn set_archived(&mut self, archived: bool) -> Result<(), CoreError> {
        if archived {
            self.conn.execute(
                "INSERT OR REPLACE INTO universe_meta(key, value)
                 VALUES ('archived_at', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
                [],
            )?;
        } else {
            self.conn
                .execute("DELETE FROM universe_meta WHERE key = 'archived_at'", [])?;
        }
        self.info.archived = archived;
        Ok(())
    }

    /// Changes the universe's name, checked as a new one is. Its folder keeps the old one.
    pub fn rename(&mut self, name: &str) -> Result<(), CoreError> {
        folder_name(name)?;
        let name = name.trim();
        self.conn.execute(
            "UPDATE universe_meta SET value = ?1 WHERE key = 'name' AND value <> ?1",
            [name],
        )?;
        self.info.name = name.into();
        Ok(())
    }

    pub fn close(self, sink: &dyn EventSink) {
        let id = self.info.id.clone();
        drop(self);
        sink.emit(CoreEvent::UniverseClosed { id });
    }

    /// An independent copy next to this universe, named "<name> (copy)" (then "(copy 2)", ...), with a
    /// new universe id. Entity ids, history and assets are kept; backups are not copied.
    pub fn duplicate(&self) -> Result<Universe, CoreError> {
        let here = Path::new(&self.info.path);
        let parent = here.parent().unwrap_or(here);
        let (name, dir) = (1..)
            .map(|n| {
                let name = match n {
                    1 => format!("{} (copy)", self.info.name),
                    n => format!("{} (copy {n})", self.info.name),
                };
                folder_name(&name).map(|f| (name, parent.join(f)))
            })
            .find(|r| r.as_ref().map_or(true, |(_, d)| !d.exists()))
            .expect("an unused name exists")?;
        std::fs::create_dir(&dir)?;
        let copied = (|| -> Result<Universe, CoreError> {
            let db = dir.join(DB_FILE);
            self.conn
                .execute("VACUUM INTO ?1", [db.to_string_lossy()])?;
            copy_dir(&here.join("assets"), &dir.join("assets"))?;
            let mut conn = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
            conn.pragma_update(None, "journal_mode", "WAL")?;
            let tx = conn.transaction()?;
            tx.execute(
                "UPDATE universe_meta SET value = ?1 WHERE key = 'id'",
                [uuid::Uuid::now_v7().to_string()],
            )?;
            tx.execute(
                "UPDATE universe_meta SET value = ?1 WHERE key = 'name'",
                [&name],
            )?;
            tx.execute("DELETE FROM universe_meta WHERE key = 'archived_at'", [])?;
            tx.commit()?;
            Self::finish_open(&dir, conn, &NoopSink)
        })();
        if copied.is_err() {
            let _ = std::fs::remove_dir_all(&dir); // this call created it, so it holds nothing else
        }
        copied
    }

    /// Like `create_in`, then copies the template universe's structure (calendars, entity types,
    /// relationship types, canon statuses, saved views), never its entries. The template is only read.
    pub fn create_in_from(parent: &Path, name: &str, template: &Path) -> Result<Self, CoreError> {
        let tpl = Self::peek(template)?;
        if tpl.schema_version > SCHEMA_VERSION {
            return Err(CoreError::UnsupportedSchema {
                found: tpl.schema_version,
                supported: SCHEMA_VERSION,
            });
        }
        if tpl.schema_version < SCHEMA_VERSION {
            return Err(CoreError::NeedsUpgrade {
                found: tpl.schema_version,
                supported: SCHEMA_VERSION,
            });
        }
        let dir = parent.join(folder_name(name)?);
        let dir_existed = dir.exists();
        let mut universe = Self::create_in(parent, name)?;
        if let Err(e) = universe.copy_structure(template) {
            drop(universe);
            discard(&dir, dir_existed);
            return Err(e);
        }
        Ok(universe)
    }

    fn copy_structure(&mut self, template: &Path) -> Result<(), CoreError> {
        self.conn.execute(
            "ATTACH DATABASE ?1 AS tpl",
            [template.join(DB_FILE).to_string_lossy()],
        )?;
        let copied = (|| -> Result<(), CoreError> {
            let tx = self.conn.transaction()?;
            tx.execute_batch(
                "PRAGMA defer_foreign_keys = ON;
                 DELETE FROM calendar;
                 INSERT INTO calendar(id, name, definition) SELECT id, name, definition FROM tpl.calendar;
                 UPDATE universe_meta SET value = t.value FROM tpl.universe_meta t
                   WHERE universe_meta.key = 'default_calendar' AND t.key = universe_meta.key;
                 INSERT INTO canon_status(key, label, counts_as_fact, builtin)
                   SELECT key, label, counts_as_fact, builtin FROM tpl.canon_status WHERE true
                   ON CONFLICT(key) DO UPDATE SET label = excluded.label,
                     counts_as_fact = excluded.counts_as_fact, builtin = excluded.builtin;
                 INSERT INTO entity_type(id, key, name, parent_type_id, schema_json, schema_version, builtin)
                   SELECT id, key, name, parent_type_id, schema_json, schema_version, builtin FROM tpl.entity_type;
                 INSERT INTO relationship_type(id, key, forward_label, inverse_label, directed, acyclic,
                     source_must_exist, target_must_exist, allowed_source_types, allowed_target_types,
                     metadata_schema_json, name, wording, max_sources, max_targets)
                   SELECT id, key, forward_label, inverse_label, directed, acyclic, source_must_exist,
                     target_must_exist, allowed_source_types, allowed_target_types, metadata_schema_json,
                     name, wording, max_sources, max_targets
                   FROM tpl.relationship_type;
                 INSERT INTO saved_query(id, kind, name, body) SELECT id, kind, name, body FROM tpl.saved_query;",
            )?;
            tx.commit()?;
            Ok(())
        })();
        self.conn.execute("DETACH DATABASE tpl", [])?;
        copied?;
        // Searchable fields came with the types; their indexes are built here, not copied.
        crate::types::sync_indexes(&self.conn)
    }
}

fn read_info(dir: &Path, conn: &Connection) -> Result<UniverseInfo, CoreError> {
    let archived = conn
        .query_row(
            "SELECT 1 FROM universe_meta WHERE key = 'archived_at'",
            [],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    Ok(UniverseInfo {
        id: meta_value(conn, "id")?,
        name: meta_value(conn, "name")?,
        path: dir.display().to_string(),
        schema_version: schema_version(conn)?,
        created_at: meta_value(conn, "created_at")?,
        archived,
    })
}

/// Removes a half-made universe: a stray universe.sqlite would block both Create and Open.
fn discard(dir: &Path, dir_existed: bool) {
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let _ = std::fs::remove_file(dir.join(format!("{DB_FILE}{suffix}")));
    }
    let _ = std::fs::remove_dir(dir.join("assets"));
    if !dir_existed {
        let _ = std::fs::remove_dir(dir);
    }
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), CoreError> {
    std::fs::create_dir_all(to)?;
    if !from.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
