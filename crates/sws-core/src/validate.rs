//! Looking for problems without changing anything (#15), and trying an upgrade on a copy.

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;
use std::time::{Duration, Instant};

use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use serde_json::Value;

use crate::archive::copy_hashed;
use crate::export::asset_paths;
use crate::migrate::{self, SCHEMA_VERSION};
use crate::universe::DB_FILE;
use crate::{CoreError, FieldDef, FieldKind, Universe};

/// For the calculations of all entries together. Each has limits of its own, but there may be very many.
const CALCULATING: Duration = Duration::from_secs(10);

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Validation {
    /// What the app never does itself: broken storage, records or pictures.
    pub damage: Vec<String>,
    /// What the app lets an author save and points out: empty required fields, values outside their
    /// limits, relationships that run in a circle or join types their kind doesn't allow.
    pub entry_problems: Vec<EntryProblem>,
    pub entries_checked: u32,
    /// Pictures and attached files.
    pub pictures_checked: u32,
    /// Entries whose calculated fields there was no time left to check.
    pub calculations_not_checked: u32,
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

/// Goes on after a bad record, so that one doesn't hide the rest. `dir` holds the pictures: for a trial,
/// `universe` is a copy without them.
fn check(universe: &Universe, dir: &Path) -> Result<Validation, CoreError> {
    let mut found = Validation::default();
    // One transaction, so that every check sees the same moment.
    let tx = universe.conn.unchecked_transaction()?;
    let storage = strings(&tx, "PRAGMA integrity_check", &mut found.damage);
    if storage != ["ok"] || !found.damage.is_empty() {
        found.damage.splice(0..0, storage);
        return Ok(found); // nothing read from it can be trusted
    }
    for sql in [
        "SELECT \"table\" || ': ' || count(*) || ' record(s) refer to a missing ' || parent
         FROM pragma_foreign_key_check GROUP BY \"table\", parent",
        "SELECT 'entry ' || id || ' has no content in any timeline' FROM entity
         WHERE id NOT IN (SELECT entity_id FROM entity_version)",
    ] {
        let bad = strings(&tx, sql, &mut found.damage);
        found.damage.extend(bad);
    }

    // The fields of each type that can be read.
    let mut fields: HashMap<String, Vec<FieldDef>> = HashMap::new();
    let types = "SELECT id FROM entity_type ORDER BY name, id";
    for id in strings(&tx, types, &mut found.damage) {
        match universe.effective_fields(&id) {
            Ok(read) => _ = fields.insert(id, read),
            Err(e) => {
                let e = e.to_string();
                // A damaged type is met again through each of its child types.
                if !found.damage.contains(&e) {
                    found.damage.push(e);
                }
            }
        }
    }

    let mut query = tx.prepare(
        "SELECT v.vid, v.entity_id, v.name, v.timeline_id, e.type_id, v.attributes
         FROM entity_version v JOIN entity e ON e.id = v.entity_id
         WHERE v.tombstone = 0 ORDER BY v.vid",
    )?;
    let rows = query.query_map([], |r| {
        let vid: i64 = r.get(0)?;
        let text = |i| r.get::<_, String>(i);
        let columns = (|| Ok((text(1)?, text(2)?, text(3)?, text(4)?, text(5)?)))();
        Ok((vid, columns.map_err(|e: rusqlite::Error| e.to_string())))
    })?;
    for row in rows {
        found.entries_checked += 1;
        let (vid, columns) = row?;
        let (id, name, timeline, type_id, attributes) = match columns {
            Ok(columns) => columns,
            Err(e) => {
                found.damage.push(format!("entity_version {vid}: {e}"));
                continue;
            }
        };
        let mut problems = vec![];
        if name.trim().is_empty() {
            problems.push("Name is required".to_string());
        }
        match serde_json::from_str::<Value>(&attributes) {
            Ok(values) if values.is_object() => {
                if let Some(fields) = fields.get(&type_id) {
                    for f in fields.iter().filter(|f| !f.kind.is_stored()) {
                        let value = values.get(&f.key).filter(|v| !v.is_null() && *v != "");
                        problems.extend(value.map(|v| {
                            let label = &f.label;
                            let how = match f.kind {
                                FieldKind::Calculated => "is worked out",
                                _ => "comes from the relationships",
                            };
                            format!("{label} {how}, but a value is stored under it too, which isn't shown: {v}")
                        }));
                    }
                    match universe.field_errors(fields, &values) {
                        Ok(errors) => problems.extend(errors.into_iter().map(|e| e.message)),
                        Err(e) => found.damage.push(format!("{name} ({id}): {e}")),
                    }
                }
            }
            _ => found
                .damage
                .push(format!("{name} ({id}): its values can't be read")),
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

    match universe.unreadable_calculations() {
        Ok(why) => found.damage.extend(why),
        Err(e) => found
            .damage
            .push(format!("the calculations can't be read: {e}")),
    }
    match universe.calculation_problems(Instant::now() + CALCULATING) {
        Ok((problems, _, left)) => {
            found.entry_problems.extend(problems);
            found.calculations_not_checked = left;
        }
        Err(e) => found
            .damage
            .push(format!("the calculations can't be checked: {e}")),
    }

    match universe.damaged_calendars() {
        Ok(why) => found.damage.extend(why),
        Err(e) => found
            .damage
            .push(format!("the calendars can't be checked: {e}")),
    }

    match crate::seconds::damaged(&tx) {
        Ok(why) => found.damage.extend(why),
        Err(e) => found
            .damage
            .push(format!("the dates can't be checked: {e}")),
    }

    match crate::folders::circles(&tx) {
        Ok(names) => found.damage.extend(
            names
                .iter()
                .map(|name| format!("the folder {name} is inside itself")),
        ),
        Err(e) => found
            .damage
            .push(format!("the folders can't be checked: {e}")),
    }

    match crate::attachments::not_allowed(&tx) {
        Ok(why) => found.damage.extend(why),
        Err(e) => found
            .damage
            .push(format!("the stored files can't be checked: {e}")),
    }

    match crate::relationships::presets::not_allowed(&tx) {
        Ok(why) => found.damage.extend(why),
        Err(e) => found
            .damage
            .push(format!("the saved views can't be checked: {e}")),
    }

    match universe.relationship_problems(&mut found.damage) {
        Ok(problems) => {
            let problems = problems.into_iter();
            found
                .entry_problems
                .extend(problems.map(|[id, name, timeline, problem]| EntryProblem {
                    id,
                    name,
                    timeline,
                    problem,
                }));
        }
        Err(e) => found
            .damage
            .push(format!("the relationships can't be checked: {e}")),
    }

    let lost = tx
        .prepare(crate::attachments::LOST_IN_TEXT)
        .and_then(|mut q| {
            let rows = q.query_map([], |r| {
                Ok(EntryProblem {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    timeline: r.get(2)?,
                    problem: "A picture in the text isn't stored in this universe".into(),
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>()
        });
    match lost {
        Ok(problems) => found.entry_problems.extend(problems),
        Err(e) => found
            .damage
            .push(format!("the pictures in the texts can't be checked: {e}")),
    }

    for path in asset_paths(&tx, false)? {
        found.pictures_checked += 1;
        if let Err(e) = path.and_then(|path| check_picture(dir, &path)) {
            found.damage.push(e.to_string());
        }
    }
    Ok(found)
}

fn check_picture(dir: &Path, path: &str) -> Result<(), CoreError> {
    let (_, sha) = File::open(dir.join(path))
        .map_err(CoreError::from)
        .and_then(|f| copy_hashed(f, &mut std::io::sink(), CoreError::from))
        .map_err(|e| CoreError::Refused(format!("{path}: {e}")))?;
    match path.contains(&format!("/{sha}.")) {
        true => Ok(()),
        false => Err(CoreError::Refused(format!(
            "{path} doesn't match its checksum"
        ))),
    }
}

/// The rows of a one-column query. One that can't be read goes to `damage` instead.
fn strings(conn: &Connection, sql: &str, damage: &mut Vec<String>) -> Vec<String> {
    let mut read = vec![];
    let mut all = || -> rusqlite::Result<()> {
        for row in conn.prepare(sql)?.query_map([], |r| r.get(0))? {
            match row {
                Ok(text) => read.push(text),
                Err(e) => damage.push(e.to_string()),
            }
        }
        Ok(())
    };
    if let Err(e) = all() {
        damage.push(e.to_string());
    }
    read
}
