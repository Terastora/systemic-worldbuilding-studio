//! The open export (#13): a folder with everything in one JSON file, its schema, and the pictures. The
//! format is docs/formats/universe-export.schema.json. `import` reads it back, which proves nothing is lost.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::Path;
use std::sync::Mutex;

use rusqlite::types::{Value, ValueRef};
use rusqlite::{Connection, OpenFlags, params_from_iter};
use serde::Serialize;
use serde_json::value::RawValue;
use ts_rs::TS;

use crate::archive::{copy_hashed, is_asset, move_folder, unused_folder};
use crate::migrate::SCHEMA_VERSION;
use crate::universe::{DB_FILE, folder_name};
use crate::{CoreError, Universe, UniverseInfo, now_utc};

const SCHEMA: &str = include_str!("../../../docs/formats/universe-export.schema.json");
const FILE: &str = "universe.json";
const FORMAT: &str = "sws-universe";
/// 9 only says that a kind of relationship can have sides.
const FORMAT_VERSION: u32 = 10;

/// Name in the file, table, and the key its records are ordered by. A table comes after those it refers to.
const LISTS: &[(&str, &str, &str)] = &[
    ("calendars", "calendar", "id"),
    ("canon_statuses", "canon_status", "key"),
    ("timelines", "timeline", "id"),
    ("types", "entity_type", "id"),
    ("relationship_types", "relationship_type", "id"),
    ("entities", "entity", "id"),
    ("entity_versions", "entity_version", "vid"),
    ("entity_aliases", "entity_alias", "entity_id, alias"),
    ("tags", "tag", "id"),
    ("entity_tags", "entity_tag", "entity_id, tag_id"),
    ("folders", "folder", "id"),
    ("entity_folders", "entity_folder", "entity_id"),
    ("relationships", "relationship", "vid"),
    ("assertions", "assertion", "vid"),
    (
        "references",
        "reference",
        "source_kind, source_id, target_id, kind, field_key",
    ),
    ("validation_issues", "validation_issue", "fingerprint"),
    ("assets", "asset", "sha256"),
    ("attachments", "attachment", "entity_id, sha256"),
    ("pictures", "picture", "owner"),
    ("saved_queries", "saved_query", "id"),
    (HISTORY, "revision", "seq"),
];
const HISTORY: &str = "revisions";

/// Without the history, what the author took away stays out too: these rows outlive their last use.
const IN_USE: &[(&str, &str, &str)] = &[
    ("tag", "id", "SELECT tag_id FROM entity_tag"),
    ("asset", "sha256", crate::attachments::SHOWN),
];

fn rows_to_export(table: &str, history: bool) -> String {
    IN_USE
        .iter()
        .find(|(t, ..)| !history && *t == table)
        .map_or_else(String::new, |(_, key, used)| {
            format!("WHERE {key} IN ({used})")
        })
}

/// Two exports in the same second would pick the same folder name.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Columns that hold JSON text; in the file it is part of the JSON, character for character.
const JSON: &[&str] = &[
    "schema_json",
    "allowed_source_types",
    "allowed_target_types",
    "metadata_schema_json",
    "wording",
    "framing",
    "attributes",
    "dates_meta",
    "metadata",
    "value",
    "subject_ids",
    "state",
    "body",
    "definition",
];
const YES_NO: &[&str] = &[
    "counts_as_fact",
    "builtin",
    "directed",
    "acyclic",
    "source_must_exist",
    "target_must_exist",
    "tombstone",
    "in_box",
];

/// What an export wrote.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct ExportInfo {
    pub path: String,
    pub entries: u32,
    /// Pictures and attached files.
    pub pictures: u32,
    /// Those whose file is gone or damaged, so they could not be exported.
    pub missing: u32,
}

/// Exports the universe in `dir` into a new folder inside `to`, or inside its own `exports/`. Reads through
/// its own connection, so saving goes on meanwhile.
pub fn export(dir: &Path, to: Option<&Path>, history: bool) -> Result<ExportInfo, CoreError> {
    let info = Universe::peek(dir)?;
    let (found, supported) = (info.schema_version, SCHEMA_VERSION);
    if found > supported {
        return Err(CoreError::UnsupportedSchema { found, supported });
    }
    if found < supported {
        return Err(CoreError::NeedsUpgrade { found, supported });
    }
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let own = dir.join("exports");
    let to = to.unwrap_or(&own);
    std::fs::create_dir_all(to)?;
    in_new_folder(to, |partial| {
        let mut conn =
            Connection::open_with_flags(dir.join(DB_FILE), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        // One transaction, so that every list is from the same moment.
        let tx = conn.transaction()?;
        let mut out = BufWriter::new(File::create(partial.join(FILE))?);
        write_json(&tx, &mut out, history)?;
        out.into_inner()
            .map_err(|e| CoreError::Io(e.to_string()))?
            .sync_all()?;
        std::fs::write(partial.join("universe.schema.json"), SCHEMA)?;

        let (mut pictures, mut missing) = (0, 0);
        for path in asset_paths(&tx, history)? {
            let path = path?;
            let from = dir.join(&path);
            if !from.is_file() {
                missing += 1;
                continue;
            }
            let target = partial.join(&path);
            std::fs::create_dir_all(target.parent().expect("inside the new folder"))?;
            let mut out = File::create(&target)?;
            match copy_hashed(File::open(from)?, &mut out, refused) {
                Ok((_, sha)) if path.contains(&format!("/{sha}.")) => {
                    out.sync_all()?;
                    pictures += 1;
                }
                // Damaged or unreadable. Reading the export back would refuse it, so it stays out.
                Ok(_) | Err(CoreError::Refused(_)) => {
                    drop(out);
                    std::fs::remove_file(target)?;
                    missing += 1;
                }
                Err(e) => return Err(e),
            }
        }
        let entries = tx.query_row("SELECT count(*) FROM entity", [], |r| r.get(0))?;
        let name = folder_name(&info.name).unwrap_or_else(|_| "Universe".into());
        let name = format!("{name} {}", now_utc().replace(['-', ':'], ""));
        let target = unused_folder(to, &name, "again");
        move_folder(partial, &target)?;
        Ok(ExportInfo {
            path: target.display().to_string(),
            entries,
            pictures,
            missing,
        })
    })
}

/// Makes a new universe inside `parent` from the export in `folder`. Refuses anything it doesn't know, and
/// leaves nothing behind if it fails.
pub fn import(folder: &Path, parent: &Path) -> Result<UniverseInfo, CoreError> {
    if parent.join(DB_FILE).exists() {
        return Err(CoreError::InsideUniverse(parent.display().to_string()));
    }
    // shortcut: read into memory at once, fine for text; stream it if exports reach gigabytes.
    let text = std::fs::read_to_string(folder.join(FILE))?;
    let mut parts: BTreeMap<String, Box<RawValue>> = parse(&text)?;
    let mut take = |name: &str| parts.remove(name);
    let missing = |name: &str| refused(format!("'{name}' is missing"));
    let format: String = parse(take("format").ok_or_else(|| missing("format"))?.get())?;
    let version: u32 = parse(
        take("format_version")
            .ok_or_else(|| missing("format_version"))?
            .get(),
    )?;
    if format != FORMAT {
        return Err(refused("it isn't a universe export"));
    }
    if version == 0 {
        return Err(refused("its format version is not valid"));
    }
    if version > FORMAT_VERSION {
        return Err(refused("it was made by a newer version of the app"));
    }
    let settings: BTreeMap<String, String> =
        parse(take("universe").ok_or_else(|| missing("universe"))?.get())?;
    let name = settings.get("name").ok_or_else(|| missing("name"))?;
    if !settings.contains_key("id") || !settings.contains_key("created_at") {
        return Err(missing("id or created_at"));
    }
    if version < 10
        && let Some(days) = settings.get("calendar_year_days")
    {
        crate::check_year_days(days.parse().unwrap_or(0)).map_err(refused)?;
    }
    let mut lists = vec![];
    for (list, table, _) in LISTS {
        if version < 10 && *list == "calendars" {
            continue;
        }
        match take(list) {
            Some(rows) => lists.push((*table, rows)),
            None if *list == HISTORY => {}
            None if version < 3 && matches!(*list, "folders" | "entity_folders") => {}
            None if version < 4 && *list == "attachments" => {}
            None if version < 5 && *list == "saved_queries" => {}
            None => return Err(missing(list)),
        }
    }
    if let Some(name) = parts.keys().next() {
        return Err(refused(format!("'{name}' is not known")));
    }

    std::fs::create_dir_all(parent)?;
    in_new_folder(parent, |partial| {
        let mut universe = Universe::create(partial, name)?;
        let tx = universe.conn.transaction()?;
        tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
        // What a new universe starts with is in the export too.
        for (_, table, _) in LISTS.iter().rev() {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        tx.execute(
            "DELETE FROM universe_meta WHERE key <> 'schema_version'",
            [],
        )?;
        for (key, value) in settings.iter().filter(|(k, _)| *k != "schema_version") {
            tx.execute(
                "INSERT INTO universe_meta(key, value) VALUES (?1, ?2)",
                [key, value],
            )?;
        }
        for (table, rows) in &lists {
            if *table == "revision" {
                // The history of the universe itself, not of this import.
                tx.execute("DELETE FROM revision", [])?;
            }
            insert(&tx, table, rows.get(), version)?;
        }
        if version < 8 {
            crate::entries::index_text_fields(&tx)?;
        }
        if version < 10 {
            crate::seconds::convert(&tx)?;
        }
        let main = "SELECT EXISTS (SELECT 1 FROM calendar WHERE id =
                      (SELECT value FROM universe_meta WHERE key = 'default_calendar'))";
        if !tx.query_row(main, [], |r| r.get(0))? {
            return Err(refused("its main calendar isn't there"));
        }
        if lists.iter().all(|(table, _)| *table != "revision") {
            // One moment, however long it took: otherwise a page's history could start with several saves, and
            // undo would take away what came with the import.
            tx.execute(
                "UPDATE revision SET changed_at = (SELECT max(changed_at) FROM revision)",
                [],
            )?;
        }
        if let Some(why) = crate::folders::not_allowed(&tx)? {
            return Err(refused(why));
        }
        if let Some(why) = crate::attachments::not_allowed(&tx)? {
            return Err(refused(why));
        }
        if let Some(why) = crate::relationships::presets::not_allowed(&tx)?.pop() {
            return Err(refused(why));
        }
        tx.commit()
            .map_err(|_| refused("a record refers to one that isn't there"))?;
        crate::types::sync_indexes(&universe.conn)?;
        for path in asset_paths(&universe.conn, true)? {
            let path = path?;
            let from = folder.join(&path);
            if !from.is_file() {
                continue; // the export said so when it was made
            }
            let target = partial.join(&path);
            std::fs::create_dir_all(target.parent().expect("inside the new folder"))?;
            let mut out = File::create(target)?;
            // `asset_paths` made it: assets/, two digits, / and the 64 of the checksum.
            let sha = &path[10..74];
            let sql = "SELECT bytes FROM asset WHERE sha256 = ?1";
            let listed: i64 = universe.conn.query_row(sql, [sha], |r| r.get(0))?;
            // One byte more than listed is enough to notice that it is longer, and never fills the disk.
            let from = File::open(from)?.take(listed as u64 + 1);
            let (size, found) = copy_hashed(from, &mut out, CoreError::from)?;
            out.sync_all()?;
            if size != listed as u64 {
                return Err(refused(format!("{path} isn't as large as the list says")));
            }
            if found != sha {
                return Err(refused(format!("{path} doesn't match its checksum")));
            }
        }
        universe.close(&crate::NoopSink);
        let folder = folder_name(name).unwrap_or_else(|_| "Imported universe".into());
        let target = unused_folder(parent, &folder, "imported");
        move_folder(partial, &target)?;
        // Fails if the path is now too long for SQLite.
        Universe::peek(&target).inspect_err(|_| {
            let _ = std::fs::remove_dir_all(&target); // this call created it
        })
    })
}

fn refused(why: impl std::fmt::Display) -> CoreError {
    CoreError::Refused(format!("this export can't be read ({why})"))
}

fn parse<'a, T: serde::Deserialize<'a>>(text: &'a str) -> Result<T, CoreError> {
    serde_json::from_str(text).map_err(refused)
}

/// Runs `make` in a temporary folder inside `parent`; it moves the folder to its name when it is done.
fn in_new_folder<T>(
    parent: &Path,
    make: impl FnOnce(&Path) -> Result<T, CoreError>,
) -> Result<T, CoreError> {
    let unique = &uuid::Uuid::now_v7().simple().to_string()[24..];
    let partial = parent.join(format!("{unique}.partial"));
    std::fs::create_dir(&partial)?;
    let made = make(&partial);
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&partial); // this call created it
    }
    made
}

/// Every stored picture's and attached file's path inside the universe or export. The names become file paths, and the data may
/// come from someone else, so anything but our own shape is an error, each on its own.
pub(crate) fn asset_paths(
    conn: &Connection,
    history: bool,
) -> Result<Vec<Result<String, CoreError>>, CoreError> {
    let mut query = conn.prepare(&format!(
        "SELECT sha256, ext FROM asset {} ORDER BY sha256",
        rows_to_export("asset", history)
    ))?;
    let rows = query.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let paths = rows.map(|row| {
        let (sha, ext) = row?;
        let start: String = sha.chars().take(2).collect();
        let path = format!("assets/{start}/{sha}.{ext}");
        match is_asset(&path) {
            true => Ok(path),
            false => Err(CoreError::Db(format!(
                "a picture's record is damaged ({path:?})"
            ))),
        }
    });
    Ok(paths.collect())
}

/// One record per line, so that two exports can be compared line by line.
fn write_json(conn: &Connection, out: &mut impl Write, history: bool) -> Result<(), CoreError> {
    write!(
        out,
        "{{\n\"format\": \"{FORMAT}\",\n\"format_version\": {FORMAT_VERSION},\n\"universe\": "
    )?;
    let mut query =
        conn.prepare("SELECT key, value FROM universe_meta WHERE key <> 'schema_version'")?;
    let settings: BTreeMap<String, String> = query
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    out.write_all(text(&settings)?.as_bytes())?;
    for (list, table, key) in LISTS.iter().filter(|l| history || l.0 != HISTORY) {
        write!(out, ",\n\"{list}\": [")?;
        let mut query = conn.prepare(&format!(
            "SELECT * FROM {table} {} ORDER BY {key}",
            rows_to_export(table, history)
        ))?;
        let columns: Vec<String> = query.column_names().map(|c| c.to_string()).collect();
        let mut rows = query.query([])?;
        let mut line = String::new();
        while let Some(row) = rows.next()? {
            line.push_str(if line.is_empty() { "\n{" } else { ",\n{" });
            for (i, column) in columns.iter().enumerate() {
                let comma = if i > 0 { ", " } else { "" };
                write!(line, "{comma}\"{column}\": ").expect("writing to a string");
                let text = value(column, row.get_ref(i)?).ok_or_else(|| {
                    let id = row.get::<_, Value>(0);
                    CoreError::Db(format!(
                        "'{column}' of the {table} {id:?} holds a value that can't be exported"
                    ))
                })?;
                line.push_str(&text);
            }
            line.push('}');
            out.write_all(line.as_bytes())?;
            line.clear();
            line.push(' '); // no longer the first
        }
        out.write_all(b"\n]")?;
    }
    out.write_all(b"\n}\n")?;
    Ok(())
}

fn text(value: &impl Serialize) -> Result<String, CoreError> {
    serde_json::to_string(value).map_err(|e| CoreError::Io(e.to_string()))
}

/// The value as JSON; `None` if JSON can't hold it.
fn value(column: &str, stored: ValueRef) -> Option<String> {
    Some(match stored {
        ValueRef::Null => "null".into(),
        ValueRef::Integer(n) if YES_NO.contains(&column) => (n != 0).to_string(),
        ValueRef::Integer(n) => n.to_string(),
        ValueRef::Real(n) if n.is_finite() => text(&n).ok()?,
        ValueRef::Text(bytes) => {
            let stored = std::str::from_utf8(bytes).ok()?;
            match JSON.contains(&column) {
                // Checked again: one broken value would make the whole file unreadable.
                true => parse::<&RawValue>(stored).ok()?.get().into(),
                false => text(&stored).ok()?,
            }
        }
        _ => return None,
    })
}

/// The format a later column came with, and what it holds for a record from before, as its migration fills it in.
fn came_later(table: &str, column: &str) -> Option<(u32, Value)> {
    Some(match (table, column) {
        ("relationship", "status" | "notes") => (2, Value::Text(String::new())),
        ("relationship_type", "wording") => (2, Value::Text("{}".into())),
        ("relationship_type", "max_sources" | "max_targets") => (2, Value::Null),
        ("picture" | "attachment", "framing") => (7, Value::Text("{}".into())),
        ("attachment", "in_box") => (7, Value::Integer(0)),
        ("entity_version", "box_caption" | "author_notes") => (8, Value::Text(String::new())),
        _ => return None,
    })
}

fn insert(conn: &Connection, table: &str, rows: &str, version: u32) -> Result<(), CoreError> {
    let columns: Vec<String> = conn
        .prepare(&format!("SELECT * FROM {table}"))?
        .column_names()
        .map(|c| c.to_string())
        .collect();
    let marks = vec!["?"; columns.len()].join(", ");
    let mut statement = conn.prepare(&format!(
        "INSERT INTO {table}({}) VALUES ({marks})",
        columns.join(", ")
    ))?;
    for mut row in parse::<Vec<BTreeMap<String, &RawValue>>>(rows)? {
        let mut values = vec![];
        if version < 2 && table == "relationship_type" {
            let label = row.get("forward_label").copied();
            row.extend(label.map(|label| ("name".to_string(), label)));
        }
        for column in &columns {
            if let Some((since, value)) = came_later(table, column)
                && version < since
            {
                values.push(value);
                continue;
            }
            let raw = row
                .remove(column)
                .ok_or_else(|| refused(format!("a {table} has no '{column}'")))?;
            values.push(stored(column, raw.get())?);
        }
        if let Some(name) = row.keys().next() {
            return Err(refused(format!("a {table} has an unknown '{name}'")));
        }
        statement
            .execute(params_from_iter(values))
            .map_err(|e| refused(format!("a {table} is not valid: {e}")))?;
    }
    Ok(())
}

fn stored(column: &str, raw: &str) -> Result<Value, CoreError> {
    if JSON.contains(&column) {
        return Ok(Value::Text(raw.into()));
    }
    Ok(match parse::<serde_json::Value>(raw)? {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Integer(b.into()),
        serde_json::Value::String(s) => Value::Text(s),
        // From the text itself: exact for every number.
        serde_json::Value::Number(_) => match (raw.parse(), raw.parse()) {
            (Ok(n), _) => Value::Integer(n),
            (_, Ok(n)) => Value::Real(n),
            _ => return Err(refused(format!("'{column}' is not a number"))),
        },
        _ => return Err(refused(format!("'{column}' is not a plain value"))),
    })
}
