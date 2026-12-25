//! A universe as version 12 of the database held it, from its export in format 8.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, types::Value as Sql};
use serde_json::{Value, value::RawValue};

const STEPS: [&str; 12] = [
    include_str!("../../migrations/0001_init.sql"),
    include_str!("../../migrations/0002_core_schema.sql"),
    include_str!("../../migrations/0003_referrer_indexes.sql"),
    include_str!("../../migrations/0004_pictures.sql"),
    include_str!("../../migrations/0005_search.sql"),
    include_str!("../../migrations/0006_relationships.sql"),
    include_str!("../../migrations/0007_folders.sql"),
    include_str!("../../migrations/0008_attachments.sql"),
    include_str!("../../migrations/0009_saved_queries.sql"),
    include_str!("../../migrations/0010_calculated_fields.sql"),
    include_str!("../../migrations/0011_backgrounds.sql"),
    include_str!("../../migrations/0012_fact_box.sql"),
];

const TABLES: [(&str, &str); 20] = [
    ("canon_statuses", "canon_status"),
    ("timelines", "timeline"),
    ("types", "entity_type"),
    ("relationship_types", "relationship_type"),
    ("entities", "entity"),
    ("entity_versions", "entity_version"),
    ("entity_aliases", "entity_alias"),
    ("tags", "tag"),
    ("entity_tags", "entity_tag"),
    ("folders", "folder"),
    ("entity_folders", "entity_folder"),
    ("relationships", "relationship"),
    ("assertions", "assertion"),
    ("references", "reference"),
    ("validation_issues", "validation_issue"),
    ("assets", "asset"),
    ("attachments", "attachment"),
    ("pictures", "picture"),
    ("saved_queries", "saved_query"),
    ("revisions", "revision"),
];

const JSON: [&str; 13] = [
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
];

pub fn recorded() -> Vec<PathBuf> {
    let all = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/before-calendars");
    let mut worlds: Vec<PathBuf> = std::fs::read_dir(all)
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    worlds.sort();
    assert_eq!(worlds.len(), 11);
    worlds
}

/// `world` is a folder with a universe.json, `dir` a folder that isn't there yet.
pub fn make_v12(world: &Path, dir: &Path) -> Connection {
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    let conn = Connection::open(dir.join("universe.sqlite")).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    conn.execute_batch("PRAGMA foreign_keys = OFF; BEGIN")
        .unwrap();
    for sql in STEPS {
        conn.execute_batch(sql).unwrap();
    }
    conn.execute_batch("DELETE FROM universe_meta; DELETE FROM timeline; DELETE FROM canon_status")
        .unwrap();
    let text = std::fs::read_to_string(world.join("universe.json")).unwrap();
    let file: BTreeMap<String, Box<RawValue>> = serde_json::from_str(&text).unwrap();
    assert_eq!(file["format_version"].get(), "8");
    let meta: BTreeMap<String, String> = serde_json::from_str(file["universe"].get()).unwrap();
    let put = "INSERT OR REPLACE INTO universe_meta(key, value) VALUES (?1, ?2)";
    for (key, value) in &meta {
        conn.execute(put, [key, value]).unwrap();
    }
    conn.execute(put, ["schema_version", "12"]).unwrap();
    for (list, table) in TABLES {
        if table == "revision" {
            conn.execute("DELETE FROM revision", []).unwrap();
        }
        let rows: Vec<BTreeMap<String, Box<RawValue>>> =
            serde_json::from_str(file[list].get()).unwrap();
        for row in rows {
            let columns: Vec<&str> = row.keys().map(String::as_str).collect();
            let marks = vec!["?"; columns.len()].join(", ");
            let values = row.iter().map(|(column, raw)| {
                if JSON.contains(&column.as_str()) {
                    return Sql::Text(raw.get().into());
                }
                match serde_json::from_str(raw.get()).unwrap() {
                    Value::Null => Sql::Null,
                    Value::Bool(b) => Sql::Integer(b.into()),
                    Value::String(s) => Sql::Text(s),
                    Value::Number(n) => n
                        .as_i64()
                        .map_or_else(|| Sql::Real(n.as_f64().unwrap()), Sql::Integer),
                    other => panic!("{table}.{column}: {other}"),
                }
            });
            let sql = format!(
                "INSERT INTO {table}({}) VALUES ({marks})",
                columns.join(", ")
            );
            conn.execute(&sql, rusqlite::params_from_iter(values))
                .unwrap_or_else(|e| panic!("{table}: {e}"));
        }
    }
    conn.execute_batch("COMMIT; PRAGMA foreign_keys = ON")
        .unwrap();
    let mut wrong = conn.prepare("PRAGMA foreign_key_check").unwrap();
    assert!(!wrong.exists([]).unwrap());
    drop(wrong);
    conn
}
