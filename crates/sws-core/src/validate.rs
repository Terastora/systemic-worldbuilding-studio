//! Looking for problems without changing anything (#15), and trying an upgrade on a copy.

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use serde::Serialize;

use crate::archive::copy_hashed;
use crate::export::asset_paths;
use crate::migrate::{self, SCHEMA_VERSION};
use crate::universe::DB_FILE;
use crate::{CoreError, FieldDef, Universe};

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Validation {
    /// What the app never does itself: broken storage, records or pictures.
    pub damage: Vec<String>,
    /// What the app lets an author save and points out: empty required fields, values outside their limits.
    pub entry_problems: Vec<EntryProblem>,
    pub entries_checked: u32,
    pub pictures_checked: u32,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct EntryProblem {
    pub id: String,
    pub name: String,
    pub timeline: String,
    pub problem: String,
}

/// What an upgrade would do, tried on a copy.
#[derive(Debug, PartialEq, Serialize)]
pub struct MigrationTrial {
    pub from: u32,
    pub to: u32,
    pub after: Validation,
}

/// Checks the universe in `dir`. Only reads. An older one is refused: `try_migration` checks those.
pub fn validate(dir: &Path) -> Result<Validation, CoreError> {
    check(&Universe::open_read_only(dir)?, dir)
}

/// Upgrades a copy of the database in the system's temporary folder and validates that. The universe in
/// `dir` is only read.
pub fn try_migration(dir: &Path) -> Result<MigrationTrial, CoreError> {
    let from = Universe::peek(dir)?.schema_version;
    if from > SCHEMA_VERSION {
        return Err(CoreError::UnsupportedSchema {
            found: from,
            supported: SCHEMA_VERSION,
        });
    }
    let copy = std::env::temp_dir().join(format!("sws-{}", uuid::Uuid::now_v7()));
    std::fs::create_dir(&copy)?;
    let tried = (|| {
        let db = copy.join(DB_FILE);
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
        let original = Connection::open_with_flags(dir.join(DB_FILE), flags)?;
        migrate::snapshot(&original, &db, from)?;
        let mut conn = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        migrate::upgrade(&mut conn, from)?;
        drop(conn);
        check(&Universe::open_read_only(&copy)?, dir)
    })();
    let _ = std::fs::remove_dir_all(&copy); // this call created it
    Ok(MigrationTrial {
        from,
        to: SCHEMA_VERSION,
        after: tried?,
    })
}

/// `dir` holds the pictures: for a trial, `universe` is a copy without them.
fn check(universe: &Universe, dir: &Path) -> Result<Validation, CoreError> {
    let mut found = Validation::default();
    // One transaction, so that every check sees the same moment.
    let tx = universe.conn.unchecked_transaction()?;
    let storage = strings(&tx, "PRAGMA integrity_check").unwrap_or_else(|e| vec![e.to_string()]);
    if storage != ["ok"] {
        found.damage = storage;
        return Ok(found); // nothing read from it can be trusted
    }
    found.damage = strings(
        &tx,
        "SELECT \"table\" || ': ' || count(*) || ' record(s) refer to a missing ' || parent
         FROM pragma_foreign_key_check GROUP BY \"table\", parent",
    )?;

    // Per type: its fields, or `None` if they can't be read.
    let mut fields: HashMap<String, Option<Vec<FieldDef>>> = HashMap::new();
    for id in strings(&tx, "SELECT id FROM entity_type ORDER BY name, id")? {
        let read = universe.effective_fields(&id);
        if let Err(e) = &read {
            found.damage.push(e.to_string());
        }
        fields.insert(id, read.ok());
    }

    let mut query = tx.prepare(
        "SELECT v.entity_id, v.name, v.timeline_id, e.type_id, v.attributes
         FROM entity_version v JOIN entity e ON e.id = v.entity_id
         WHERE v.tombstone = 0 ORDER BY v.name COLLATE NOCASE, v.vid",
    )?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let (id, name, timeline): (String, String, String) =
            (row.get(0)?, row.get(1)?, row.get(2)?);
        let (type_id, attributes): (String, String) = (row.get(3)?, row.get(4)?);
        found.entries_checked += 1;
        let mut problems = vec![];
        if name.trim().is_empty() {
            problems.push("Name is required".to_string());
        }
        if let Some(Some(fields)) = fields.get(&type_id) {
            match serde_json::from_str(&attributes) {
                Ok(values) => problems.extend(
                    universe
                        .field_errors(fields, &values)?
                        .into_iter()
                        .map(|e| e.message),
                ),
                Err(e) => found
                    .damage
                    .push(format!("{name} ({id}): unreadable values: {e}")),
            }
        }
        found
            .entry_problems
            .extend(problems.into_iter().map(|problem| EntryProblem {
                id: id.clone(),
                name: name.clone(),
                timeline: timeline.clone(),
                problem,
            }));
    }

    match asset_paths(&tx, false) {
        Err(e) => found.damage.push(e.to_string()),
        Ok(paths) => {
            for path in paths {
                found.pictures_checked += 1;
                let sum = File::open(dir.join(&path))
                    .map_err(CoreError::from)
                    .and_then(|f| copy_hashed(f, &mut std::io::sink(), CoreError::from));
                match sum {
                    Err(e) => found.damage.push(format!("{path}: {e}")),
                    Ok((_, sha)) if !path.contains(&format!("/{sha}.")) => found
                        .damage
                        .push(format!("{path}: the picture doesn't match its checksum")),
                    Ok(_) => {}
                }
            }
        }
    }
    Ok(found)
}

fn strings(conn: &Connection, sql: &str) -> Result<Vec<String>, CoreError> {
    let mut query = conn.prepare(sql)?;
    let rows = query.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}
