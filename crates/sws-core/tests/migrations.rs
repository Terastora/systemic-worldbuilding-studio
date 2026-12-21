//! Issue #6: versioned, forward-only migrations with a backup before upgrading, and full revision history.

use std::path::Path;

use rusqlite::Connection;
use sws_core::{SCHEMA_VERSION, Universe};

fn db(dir: &Path) -> Connection {
    Connection::open(dir.join("universe.sqlite")).unwrap()
}

fn meta(conn: &Connection, key: &str) -> String {
    conn.query_row(
        "SELECT value FROM universe_meta WHERE key = ?1",
        [key],
        |r| r.get(0),
    )
    .unwrap()
}

fn has_table(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [name],
        |r| r.get::<_, i64>(0),
    )
    .unwrap()
        == 1
}

/// A universe exactly as the walking-skeleton build (schema version 1) wrote it.
fn make_v1(dir: &Path) -> String {
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    let conn = db(dir);
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    conn.execute_batch(include_str!("../migrations/0001_init.sql"))
        .unwrap();
    let id = "0190a000-0000-7000-8000-000000000001";
    conn.execute(
        "INSERT INTO universe_meta(key, value) VALUES ('id', ?1), ('name', 'Old World'),
           ('schema_version', '1'), ('created_at', '2026-12-21T00:00:00Z')",
        [id],
    )
    .unwrap();
    id.to_owned()
}

#[test]
fn new_universe_is_at_latest_schema() {
    let tmp = tempfile::tempdir().unwrap();
    let info = Universe::create(tmp.path(), "Test Universe")
        .unwrap()
        .info();
    assert_eq!(info.schema_version, SCHEMA_VERSION);
    let conn = db(tmp.path());
    for table in [
        "entity",
        "entity_version",
        "relationship",
        "assertion",
        "revision",
        "entity_fts",
    ] {
        assert!(has_table(&conn, table), "missing table {table}");
    }
    assert!(
        !tmp.path().join("backups").exists(),
        "a new universe needs no backup"
    );
}

#[test]
fn v1_universe_is_backed_up_then_migrated() {
    let tmp = tempfile::tempdir().unwrap();
    let id = make_v1(tmp.path());
    let info = Universe::open(tmp.path()).unwrap().info();
    assert_eq!(
        (info.id.as_str(), info.name.as_str()),
        (id.as_str(), "Old World")
    );
    assert_eq!(info.schema_version, SCHEMA_VERSION);
    assert!(has_table(&db(tmp.path()), "entity_version"));

    let backups: Vec<_> = std::fs::read_dir(tmp.path().join("backups"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(backups.len(), 1, "{backups:?}");
    let name = backups[0]
        .file_name()
        .unwrap()
        .to_string_lossy()
        .to_string();
    assert!(
        name.starts_with("pre-migration-v1-") && name.ends_with(".sqlite"),
        "{name}"
    );
    let old = Connection::open(&backups[0]).unwrap();
    assert_eq!(meta(&old, "schema_version"), "1");
    assert_eq!(meta(&old, "id"), id);
    assert!(
        !has_table(&old, "entity"),
        "the backup is the untouched v1 database"
    );

    // Opening again does not migrate or back up again.
    Universe::open(tmp.path()).unwrap();
    assert_eq!(
        std::fs::read_dir(tmp.path().join("backups"))
            .unwrap()
            .count(),
        1
    );
}

#[test]
fn every_author_data_table_has_revision_triggers() {
    let tmp = tempfile::tempdir().unwrap();
    Universe::create(tmp.path(), "Test Universe").unwrap();
    let conn = db(tmp.path());
    let tables: Vec<String> = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table'
               AND name NOT IN ('revision', 'sqlite_sequence') AND name NOT LIKE 'entity_fts%'",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(tables.len() >= 14, "{tables:?}");
    for table in &tables {
        for op in ["ins", "upd", "del"] {
            let name = format!("{table}_rev_{op}");
            let n: i64 = conn
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type = 'trigger' AND name = ?1 AND tbl_name = ?2",
                    [&name, table],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "missing trigger {name}");
        }
    }
}

#[test]
fn revisions_record_full_rows_and_skip_no_op_updates() {
    let tmp = tempfile::tempdir().unwrap();
    Universe::create(tmp.path(), "Test Universe").unwrap();
    let conn = db(tmp.path());
    conn.execute("INSERT INTO tag(id, name) VALUES ('t1', 'war')", [])
        .unwrap();
    conn.execute("UPDATE tag SET name = 'war' WHERE id = 't1'", [])
        .unwrap(); // no-op
    conn.execute("UPDATE tag SET name = 'wars' WHERE id = 't1'", [])
        .unwrap();
    conn.execute("DELETE FROM tag WHERE id = 't1'", []).unwrap();
    let log: Vec<(String, String)> = conn
        .prepare("SELECT op, state FROM revision WHERE record_kind = 'tag' ORDER BY seq")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let ops: Vec<&str> = log.iter().map(|(op, _)| op.as_str()).collect();
    assert_eq!(ops, ["insert", "update", "delete"]);
    let last: serde_json::Value = serde_json::from_str(&log[2].1).unwrap();
    assert_eq!(last, serde_json::json!({"id": "t1", "name": "wars"}));
}

#[test]
fn author_entered_dates_are_stored_beside_ticks() {
    let tmp = tempfile::tempdir().unwrap();
    Universe::create(tmp.path(), "Test Universe").unwrap();
    let conn = db(tmp.path());
    for table in ["entity_version", "relationship", "assertion"] {
        let default: String = conn
            .query_row(
                &format!(
                    "SELECT dflt_value FROM pragma_table_info('{table}') WHERE name = 'dates_meta'"
                ),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(default, "'{}'", "{table}.dates_meta");
    }
}
