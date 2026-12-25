//! Issue #6: versioned, forward-only migrations with a backup before upgrading, and full revision history.

use std::path::Path;

use rusqlite::Connection;
use sws_core::{SCHEMA_VERSION, Session, Universe};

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

fn world(tmp: &Path) -> Connection {
    Universe::create(tmp, "Test Universe").unwrap();
    let conn = db(tmp);
    conn.pragma_update(None, "foreign_keys", "ON").unwrap();
    conn.execute_batch(
        "INSERT INTO entity_type(id, key, name) VALUES ('person', 'person', 'Person');
         INSERT INTO entity(id, type_id) VALUES ('e1', 'person'), ('e2', 'person');
         INSERT INTO entity_version(entity_id, timeline_id, name) VALUES ('e1', 'canon', 'Ilse'), ('e2', 'canon', 'Vael');",
    )
    .unwrap();
    conn
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

// M0 review R1-5: aliases stay in sync with search on insert, update and delete.
#[test]
fn search_follows_alias_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = world(tmp.path());
    let hits = |q: &str| {
        count(
            &conn,
            &format!("SELECT count(*) FROM entity_fts WHERE entity_fts MATCH '{q}'"),
        )
    };
    conn.execute(
        "INSERT INTO entity_alias(entity_id, alias) VALUES ('e1', 'Stormqueen')",
        [],
    )
    .unwrap();
    assert_eq!(hits("stormqueen"), 1);
    conn.execute(
        "UPDATE entity_alias SET alias = 'Seaqueen' WHERE entity_id = 'e1'",
        [],
    )
    .unwrap();
    assert_eq!((hits("stormqueen"), hits("seaqueen")), (0, 1));
    conn.execute("DELETE FROM entity_alias WHERE entity_id = 'e1'", [])
        .unwrap();
    assert_eq!(hits("seaqueen"), 0);
}

// M0 review R1-1 / re-verification R3: a hard-deleted entity can be rebuilt from the revision log,
// including rows removed by cascade.
#[test]
fn hard_delete_is_fully_logged_including_cascades() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = world(tmp.path());
    conn.execute_batch(
        "INSERT INTO entity_alias(entity_id, alias) VALUES ('e1', 'Stormqueen');
         INSERT INTO tag(id, name) VALUES ('t', 'royal');
         INSERT INTO entity_tag(entity_id, tag_id) VALUES ('e1', 't');
         INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value) VALUES ('a', 'canon', 'e1', 'title', '\"Queen\"');
         DELETE FROM entity WHERE id = 'e1';",
    )
    .unwrap();
    for kind in [
        "entity",
        "entity_version",
        "entity_alias",
        "entity_tag",
        "assertion",
    ] {
        let n = count(
            &conn,
            &format!(
                "SELECT count(*) FROM revision WHERE record_kind = '{kind}' AND op = 'delete'"
            ),
        );
        assert_eq!(n, 1, "delete of {kind} not logged");
    }
    let name: String = conn
        .query_row("SELECT state ->> '$.name' FROM revision WHERE record_kind = 'entity_version' AND op = 'delete'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "Ilse");
}

// M0 review R1-8 / R2-7: a reference alone, from any kind of source, keeps its target from being deleted.
#[test]
fn a_reference_alone_blocks_deleting_its_target() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = world(tmp.path());
    conn.execute(
        "INSERT INTO reference(source_kind, source_id, target_id, kind) VALUES ('map_feature', 'f1', 'e2', 'geometry')",
        [],
    )
    .unwrap();
    assert!(
        conn.execute("DELETE FROM entity WHERE id = 'e2'", [])
            .is_err()
    );
}

// M0 review R2-6: canon statuses are data; an author's own status works everywhere a built-in does.
#[test]
fn custom_canon_status_is_usable() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = world(tmp.path());
    assert!(
        conn.execute(
            "UPDATE entity_version SET canon_status = 'apocryphal' WHERE entity_id = 'e1'",
            []
        )
        .is_err()
    );
    conn.execute("INSERT INTO canon_status(key, label, counts_as_fact) VALUES ('apocryphal', 'Apocryphal', 0)", []).unwrap();
    conn.execute(
        "UPDATE entity_version SET canon_status = 'apocryphal' WHERE entity_id = 'e1'",
        [],
    )
    .unwrap();
    conn.execute(
        "UPDATE canon_status SET label = 'Accepted' WHERE key = 'canon'",
        [],
    )
    .unwrap();
}

// M0 review R1-2 / R6 on every dated table, and dates_meta must be JSON.
#[test]
fn interval_and_date_checks_hold_on_every_dated_table() {
    let tmp = tempfile::tempdir().unwrap();
    let conn = world(tmp.path());
    conn.execute("INSERT INTO relationship_type(id, key, forward_label, inverse_label) VALUES ('r', 'r', 'r', 'r')", []).unwrap();
    let bad = [
        "INSERT INTO entity_version(entity_id, timeline_id, name, exists_from_lo) VALUES ('e1', 'x', 'n', NULL)",
        "INSERT INTO entity(id, type_id) VALUES ('e3', 'person'); INSERT INTO entity_version(entity_id, timeline_id, name, exists_from_lo, exists_from_hi) VALUES ('e3', 'canon', 'n', 10, 5)",
        "INSERT INTO entity(id, type_id) VALUES ('e4', 'person'); INSERT INTO entity_version(entity_id, timeline_id, name, exists_from_lo, exists_from_hi, exists_to_lo, exists_to_hi) VALUES ('e4', 'canon', 'n', 0, 200, 0, 50)",
        "INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, valid_to_hi) VALUES ('l', 'canon', 'r', 'e1', 'e2', NULL)",
        "INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, valid_from_lo, valid_from_hi) VALUES ('l', 'canon', 'r', 'e1', 'e2', 9, 1)",
        "INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, dates_meta) VALUES ('l', 'canon', 'r', 'e1', 'e2', 'not json')",
        "UPDATE entity_version SET dates_meta = '{' WHERE entity_id = 'e1'",
    ];
    for sql in bad {
        conn.execute_batch("SAVEPOINT s").unwrap();
        assert!(conn.execute_batch(sql).is_err(), "accepted: {sql}");
        conn.execute_batch("ROLLBACK TO s; RELEASE s").unwrap();
    }
}

// Review I1: the backup is complete and verified before the upgrade, and a failed backup blocks it.
#[test]
fn backup_is_finished_before_upgrading_and_failure_blocks_upgrade() {
    let tmp = tempfile::tempdir().unwrap();
    make_v1(tmp.path());
    std::fs::write(
        tmp.path().join("backups"),
        "a file where the folder should be",
    )
    .unwrap();
    assert!(Universe::open(tmp.path()).is_err());
    assert_eq!(
        meta(&db(tmp.path()), "schema_version"),
        "1",
        "no upgrade without a backup"
    );

    std::fs::remove_file(tmp.path().join("backups")).unwrap();
    Universe::open(tmp.path()).unwrap();
    let names: Vec<String> = std::fs::read_dir(tmp.path().join("backups"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(
        names[0].ends_with(".sqlite") && !names[0].contains("partial"),
        "{names:?}"
    );
}

#[test]
fn the_search_index_of_a_v4_universe_is_made_anew() {
    let tmp = tempfile::tempdir().unwrap();
    make_v1(tmp.path());
    let conn = db(tmp.path());
    for sql in [
        include_str!("../migrations/0002_core_schema.sql"),
        include_str!("../migrations/0003_referrer_indexes.sql"),
        include_str!("../migrations/0004_pictures.sql"),
    ] {
        conn.execute_batch(sql).unwrap();
    }
    let body = "a \"b\" \\ [the marsh](swu://entity/x-1) near\n[c](swu://entity/y \"t\"), end";
    conn.execute_batch(
        "UPDATE universe_meta SET value = '4' WHERE key = 'schema_version';
         INSERT INTO timeline(id, name, kind) SELECT 'canon', 'Canon', 'canon'
           WHERE NOT EXISTS (SELECT 1 FROM timeline);
         INSERT INTO entity_type(id, key, name) VALUES ('t', 'pages', 'Pages');
         INSERT INTO entity(id, type_id) VALUES ('i', 't');
         INSERT INTO entity_version(entity_id, timeline_id, name) VALUES ('i', 'canon', 'Ilse');
         INSERT INTO entity_alias VALUES ('i', 'Red Owl');",
    )
    .unwrap();
    conn.execute("UPDATE entity_version SET body_md = ?1", [body])
        .unwrap();
    let one = |sql: &str| -> String { db(tmp.path()).query_row(sql, [], |r| r.get(0)).unwrap() };
    let changes = "SELECT CAST(count(*) AS TEXT) FROM revision WHERE record_kind LIKE 'entity%'";
    let before = one(changes);
    drop(conn);
    let u = Universe::open(tmp.path()).unwrap();
    let conn = db(tmp.path());
    let indexed = "SELECT body_md FROM entity_fts";
    let expected = "a \"b\" \\ [the marsh]() near\n[c]( \"t\"), end";
    assert_eq!(one(indexed), expected);
    assert_eq!(one("SELECT aliases FROM entity_fts"), "Red Owl");
    assert_eq!(one(changes), before);
    assert_eq!(u.entry("canon", "i").unwrap().unwrap().body_md, body);
    // The new triggers do the same.
    conn.execute("UPDATE entity_version SET body_md = body_md || '!'", [])
        .unwrap();
    assert_eq!(one(indexed), format!("{expected}!"));
}

/// A version 5 universe with something in every table, and changes and deletions in its history.
fn make_v5(dir: &Path) {
    make_v1(dir);
    let conn = db(dir);
    for sql in [
        include_str!("../migrations/0002_core_schema.sql"),
        include_str!("../migrations/0003_referrer_indexes.sql"),
        include_str!("../migrations/0004_pictures.sql"),
        include_str!("../migrations/0005_search.sql"),
    ] {
        conn.execute_batch(sql).unwrap();
    }
    conn.execute_batch(
        r#"UPDATE universe_meta SET value = '5' WHERE key = 'schema_version';
        INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 500);
        INSERT INTO canon_status(key, label) VALUES ('rumour', 'Rumour');
        INSERT INTO entity_type(id, key, name) VALUES ('p', 'people', 'People');
        INSERT INTO entity(id, type_id) VALUES ('a', 'p'), ('b', 'p'), ('gone', 'p');
        INSERT INTO entity_version(entity_id, timeline_id, name, body_md) VALUES ('a', 'canon', 'Ada', 'Text'),
          ('b', 'canon', 'Bo', ''), ('a', 'alt', 'Ada of Alt', ''), ('gone', 'canon', 'Gone', '');
        DELETE FROM entity WHERE id = 'gone';
        INSERT INTO entity_alias(entity_id, alias) VALUES ('a', 'Adda');
        INSERT INTO tag(id, name) VALUES ('t', 'coast');
        INSERT INTO entity_tag(entity_id, tag_id) VALUES ('a', 't');
        INSERT INTO relationship_type(id, key, forward_label, inverse_label, directed, acyclic, source_must_exist,
            target_must_exist, allowed_source_types, allowed_target_types, metadata_schema_json) VALUES
          ('k1', 'taught', 'taught', 'learned from', 1, 1, 1, 0, '["p"]', '["p"]',
            '{"fields": [{"id": "f", "key": "hours", "label": "Hours", "kind": "number"}]}'),
          ('k2', 'married', 'married to', 'married to', 0, 0, 0, 1, '[]', '[]', '{}'),
          ('k3', 'unused', 'x', 'y', 1, 0, 0, 0, '[]', '[]', '{}');
        DELETE FROM relationship_type WHERE id = 'k3';
        INSERT INTO relationship(vid, lineage_id, timeline_id, type_id, source_id, target_id, valid_from_lo, valid_from_hi,
            valid_to_lo, valid_to_hi, dates_meta, strength, canon_status, perspective_id, source_ref, metadata, tombstone)
          VALUES (7, 'l1', 'canon', 'k1', 'a', 'b', -3, 4, 90071992547409, 9223372036854775807,
              '{"from": {"entered": "between"}}', 0.1, 'rumour', NULL, 'Leaf "2"', '{"hours": 1.10,  "x": [null]}', 0),
            (9, 'l1', 'alt', 'k1', 'a', 'b', -9223372036854775808, -9223372036854775808, 5, 6, '{}', NULL, 'draft', 'b',
              NULL, '{}', 1);
        INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id) VALUES
          ('l2', 'canon', 'k2', 'b', 'b'), ('l3', 'canon', 'k2', 'a', 'b');
        UPDATE relationship SET strength = 3 WHERE lineage_id = 'l2';
        DELETE FROM relationship WHERE lineage_id = 'l3';
        INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value) VALUES ('s', 'canon', 'a', 'eyes', '"blue"');
        INSERT INTO validation_issue VALUES ('f1', 'r', 'canon', 'info', '["a"]', 'open', '');
        INSERT INTO reference VALUES ('entity_version', '1', 'b', 'body_link', '');
        INSERT INTO asset VALUES (printf('%064d', 1), 'png', 'x.png', 1, 1, 1);
        INSERT INTO picture VALUES ('universe', printf('%064d', 1));"#,
    )
    .unwrap();
}

/// These came to tables that were there before; the tests of versions 10 and 11 look at what they hold.
const NEW_SINCE_11: [&str; 5] = [
    "picture.framing",
    "attachment.framing",
    "attachment.in_box",
    "entity_version.box_caption",
    "entity_version.author_notes",
];

const DATES: [&str; 9] = [
    "exists_from_lo",
    "exists_from_hi",
    "exists_to_lo",
    "exists_to_hi",
    "valid_from_lo",
    "valid_from_hi",
    "valid_to_lo",
    "valid_to_hi",
    "diverges_at",
];

/// A stored value as it was before version 14, if `now` is one from then on: dates in days, without a calendar.
fn in_days(column: &str, value: rusqlite::types::Value, now: bool) -> rusqlite::types::Value {
    use rusqlite::types::Value as Sql;
    let day = |at: i64| match at {
        i64::MIN | i64::MAX => at,
        _ => {
            assert_eq!(at % 86_400, 0, "{column}");
            at / 86_400
        }
    };
    match value {
        Sql::Integer(at) if now && DATES.contains(&column) => Sql::Integer(day(at)),
        Sql::Text(text) if ["dates_meta", "state"].contains(&column) => {
            let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
            for key in DATES {
                if let Some(at) = json.get(key).and_then(|at| at.as_i64()).filter(|_| now) {
                    json[key] = day(at).into();
                }
            }
            let dates = match column {
                "state" => json.get_mut("dates_meta"),
                _ => Some(&mut json),
            };
            for end in dates.and_then(|d| d.as_object_mut()).into_iter().flatten() {
                let calendar = end.1.as_object_mut().unwrap().remove("calendar");
                assert_eq!(calendar.is_some(), now);
            }
            Sql::Text(json.to_string())
        }
        other => other,
    }
}

/// Every row of every table as column = value, but for `skip` and the calendar; dates as they were before version 14.
fn all_rows(conn: &Connection, skip: &[&str]) -> Vec<String> {
    let mut all = vec![];
    let now = has_table(conn, "calendar");
    let tables: Vec<String> = conn
        .prepare(
            "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'entity_fts_%'
                    AND name <> 'calendar' ORDER BY name",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for table in tables {
        let mut query = conn
            .prepare(&format!("SELECT * FROM {table} ORDER BY 1, 2"))
            .unwrap();
        let columns: Vec<String> = query.column_names().map(String::from).collect();
        let mut rows = query.query([]).unwrap();
        let mut count = 0;
        while let Some(row) = rows.next().unwrap() {
            let mut line = table.clone();
            for (i, column) in columns.iter().enumerate() {
                let name = format!("{table}.{column}");
                if !skip.contains(&&*name) && !NEW_SINCE_11.contains(&&*name) {
                    let value = in_days(column, row.get(i).unwrap(), now);
                    line += &format!(" {column}={value:?}");
                }
            }
            if line.contains("default_calendar") {
                continue;
            }
            all.push(line);
            count += 1;
        }
        assert!(
            count > 0
                || ["folder", "entity_folder", "attachment", "saved_query"]
                    .contains(&table.as_str()),
            "this test needs a row in {table}"
        );
    }
    all
}

const NEW_IN_6: [&str; 6] = [
    "relationship_type.name",
    "relationship_type.wording",
    "relationship_type.max_sources",
    "relationship_type.max_targets",
    "relationship.status",
    "relationship.notes",
];

#[test]
fn a_full_v5_universe_keeps_every_row_and_its_whole_history() {
    let tmp = tempfile::tempdir().unwrap();
    make_v5(tmp.path());
    let before = all_rows(&db(tmp.path()), &[]);
    let log = |conn: &Connection| count(conn, "SELECT max(seq) FROM revision");
    let last = log(&db(tmp.path()));
    let u = Universe::open(tmp.path()).unwrap();
    assert_eq!(u.info().schema_version, SCHEMA_VERSION);
    drop(u);
    let conn = db(tmp.path());
    // Only the version number changed, and only that was logged.
    let is_version = |line: &&String| {
        line.starts_with("universe_meta")
            && line.contains(&format!(
                "{:?}",
                rusqlite::types::Value::Text("schema_version".into())
            ))
    };
    let old: Vec<&String> = before.iter().filter(|l| !is_version(l)).collect();
    let after = all_rows(&conn, &NEW_IN_6);
    let new_log = |l: &&String| {
        l.starts_with("revision")
            && (last + 1..=last + 10).any(|n| l.contains(&format!(" seq=Integer({n}) ")))
    };
    let added: Vec<&String> = after.iter().filter(new_log).collect();
    let version = format!(
        "{:?}",
        rusqlite::types::Value::Text("schema_version".into())
    );
    assert!(!added.is_empty(), "{after:#?}");
    assert!(added.iter().all(|l| l.contains(&version)), "{added:#?}");
    let now: Vec<&String> = after
        .iter()
        .filter(|l| !is_version(l) && !new_log(l))
        .collect();
    let sequence = |l: &&&String| !l.starts_with("sqlite_sequence");
    assert_eq!(
        now.iter().filter(sequence).collect::<Vec<_>>(),
        old.iter().filter(sequence).collect::<Vec<_>>()
    );
    // What is new has its defaults.
    assert_eq!(
        count(
            &conn,
            "SELECT count(*) FROM relationship_type WHERE name = forward_label AND wording = '{}'
                      AND max_sources IS NULL AND max_targets IS NULL"
        ),
        2
    );
    assert_eq!(
        count(
            &conn,
            "SELECT count(*) FROM relationship WHERE status = '' AND notes = ''"
        ),
        3
    );
    let whole: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(whole, "ok");
    assert!(
        conn.prepare("PRAGMA foreign_key_check")
            .unwrap()
            .query([])
            .unwrap()
            .next()
            .unwrap()
            .is_none()
    );

    // The backup is the version 5 universe, whole.
    let backup = std::fs::read_dir(tmp.path().join("backups"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(all_rows(&Connection::open(backup).unwrap(), &[]), before);

    // The log goes on, with the new columns: changing, not changing, deleting.
    let last = log(&conn);
    conn.execute_batch(
        "UPDATE relationship SET notes = 'n', status = 's' WHERE vid = 7;
         UPDATE relationship SET notes = 'n' WHERE vid = 7;
         UPDATE relationship_type SET wording = '{\"forward_past\": \"was\"}', max_sources = 2 WHERE id = 'k1';
         DELETE FROM relationship WHERE vid = 7;",
    )
    .unwrap();
    let states: Vec<String> = conn
        .prepare("SELECT op || state FROM revision WHERE seq > ?1 ORDER BY seq")
        .unwrap()
        .query_map([last], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(states.len(), 3, "{states:#?}");
    assert!(states[0].starts_with("update") && states[0].contains(r#""status":"s","notes":"n""#));
    assert!(
        states[1].contains(r#""wording":{"forward_past":"was"},"max_sources":2"#),
        "{}",
        states[1]
    );
    assert!(
        states[2].starts_with("delete")
            && states[2].contains(&(90071992547409i64 * 86_400).to_string())
    );
    // The app reads what was there before.
    let u = Universe::open(tmp.path()).unwrap();
    let kept = u.relationships("canon", "b").unwrap();
    assert_eq!(kept[0].phrase, "married to");
    assert_eq!(
        sws_core::validate(tmp.path()).unwrap().damage.len(),
        1,
        "only the made-up picture has no file"
    );
}

#[test]
fn an_upgrade_to_6_that_fails_halfway_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    make_v5(tmp.path());
    // The migration's last statement fails.
    db(tmp.path())
        .execute_batch("CREATE INDEX rel_type_idx ON relationship(type_id)")
        .unwrap();
    let all = |conn: &Connection| {
        let sql =
            "SELECT group_concat(sql, char(10)) FROM (SELECT sql FROM sqlite_schema ORDER BY name)";
        (
            all_rows(conn, &[]),
            conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap(),
        )
    };
    let before = all(&db(tmp.path()));
    assert!(Universe::open(tmp.path()).is_err());
    assert_eq!(all(&db(tmp.path())), before);
}

/// All rows and the whole schema.
fn everything(dir: &Path) -> (Vec<String>, String) {
    let conn = db(dir);
    let sql =
        "SELECT group_concat(sql, char(10)) FROM (SELECT sql FROM sqlite_schema ORDER BY name)";
    let schema = conn.query_row(sql, [], |r| r.get(0)).unwrap();
    (all_rows(&conn, &[]), schema)
}

fn make_v6(dir: &Path) {
    make_v5(dir);
    let conn = db(dir);
    conn.execute_batch(include_str!("../migrations/0006_relationships.sql"))
        .unwrap();
    conn.execute(
        "UPDATE universe_meta SET value = '6' WHERE key = 'schema_version'",
        [],
    )
    .unwrap();
}

#[test]
fn a_v6_universe_keeps_every_row_and_gets_empty_folders() {
    let tmp = tempfile::tempdir().unwrap();
    make_v6(tmp.path());
    let before = everything(tmp.path());
    let u = Universe::open(tmp.path()).unwrap();
    let folders = u.folders("canon").unwrap();
    assert_eq!((folders.folders.len(), folders.unfiled), (0, 2));
    drop(u);
    let after = everything(tmp.path());
    let changed = |rows: &[String], others: &[String]| {
        let new = rows.iter().filter(|r| !others.contains(r));
        let mut tables: Vec<_> = new
            .map(|r| r.split(' ').next().unwrap().to_string())
            .collect();
        tables.dedup();
        tables
    };
    // The version number, and the log of it.
    assert_eq!(
        changed(&before.0, &after.0),
        ["sqlite_sequence", "universe_meta"]
    );
    let mut added = changed(&after.0, &before.0);
    added.dedup();
    assert_eq!(added, ["revision", "sqlite_sequence", "universe_meta"]);
    let backup = std::fs::read_dir(tmp.path().join("backups"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(all_rows(&Connection::open(backup).unwrap(), &[]), before.0);
}

#[test]
fn an_upgrade_to_7_that_fails_halfway_can_be_tried_again() {
    for make in [make_v5, make_v6] {
        let tmp = tempfile::tempdir().unwrap();
        make(tmp.path());
        // The migration's last statement fails.
        db(tmp.path())
            .execute_batch("CREATE INDEX entity_folder_idx ON entity(type_id)")
            .unwrap();
        assert!(Universe::open(tmp.path()).is_err());
        // Each step stands on its own: from version 5, the one to 6 is done.
        let conn = db(tmp.path());
        assert_eq!(meta(&conn, "schema_version"), "6");
        assert!(!has_table(&conn, "folder") && !has_table(&conn, "entity_folder"));
        let before = everything(tmp.path());
        drop(conn);
        assert!(Universe::open(tmp.path()).is_err());
        let conn = db(tmp.path());
        assert_eq!(everything(tmp.path()), before);

        conn.execute_batch("DROP INDEX entity_folder_idx").unwrap();
        drop(conn);
        let u = Universe::open(tmp.path()).unwrap();
        assert_eq!(u.info().schema_version, SCHEMA_VERSION);
        assert_eq!(u.folders("canon").unwrap().unfiled, 2);
    }
}

fn make_v7(dir: &Path) {
    make_v6(dir);
    let conn = db(dir);
    conn.execute_batch(include_str!("../migrations/0007_folders.sql"))
        .unwrap();
    conn.execute_batch(
        "UPDATE universe_meta SET value = '7' WHERE key = 'schema_version';
         INSERT INTO folder(id, name) VALUES ('f', 'Kings');
         INSERT INTO entity_folder(entity_id, folder_id) VALUES ('a', 'f');",
    )
    .unwrap();
}

#[test]
fn a_v7_universe_keeps_every_row_and_has_nothing_attached() {
    let tmp = tempfile::tempdir().unwrap();
    make_v7(tmp.path());
    let before = everything(tmp.path());
    // The migration's last statement fails: nothing changes, and it can be tried again.
    let conn = db(tmp.path());
    conn.execute_batch("CREATE INDEX attachment_asset_idx ON entity(type_id)")
        .unwrap();
    drop(conn);
    assert!(Universe::open(tmp.path()).is_err());
    let conn = db(tmp.path());
    conn.execute_batch("DROP INDEX attachment_asset_idx")
        .unwrap();
    assert_eq!(everything(tmp.path()), before);

    drop(conn);
    let u = Universe::open(tmp.path()).unwrap();
    assert_eq!(u.info().schema_version, SCHEMA_VERSION);
    let a = u.entry("canon", "a").unwrap().unwrap();
    assert!(a.attachments.is_empty());
    drop(u);
    let after = everything(tmp.path());
    let lost = before.0.iter().filter(|r| !after.0.contains(r));
    let lost: Vec<_> = lost.map(|r| r.split(' ').next().unwrap()).collect();
    assert_eq!(lost, ["sqlite_sequence", "universe_meta"]);
}

fn make_v8(dir: &Path) {
    make_v7(dir);
    let conn = db(dir);
    conn.execute_batch(include_str!("../migrations/0008_attachments.sql"))
        .unwrap();
    conn.execute_batch("UPDATE universe_meta SET value = '8' WHERE key = 'schema_version'")
        .unwrap();
}

#[test]
fn a_v8_universe_keeps_every_row_and_has_no_saved_views() {
    let tmp = tempfile::tempdir().unwrap();
    make_v8(tmp.path());
    let before = everything(tmp.path());
    // The migration's last statement fails: nothing changes, and it can be tried again.
    let conn = db(tmp.path());
    let in_the_way =
        "CREATE TRIGGER saved_query_rev_del AFTER DELETE ON entity BEGIN SELECT 1; END";
    conn.execute_batch(in_the_way).unwrap();
    drop(conn);
    assert!(Universe::open(tmp.path()).is_err());
    let conn = db(tmp.path());
    assert!(!has_table(&conn, "saved_query"));
    conn.execute_batch("DROP TRIGGER saved_query_rev_del")
        .unwrap();
    assert_eq!(everything(tmp.path()), before);

    drop(conn);
    let u = Universe::open(tmp.path()).unwrap();
    assert_eq!(u.info().schema_version, SCHEMA_VERSION);
    assert_eq!(u.graph_presets().unwrap(), []);
    drop(u);
    let after = everything(tmp.path());
    let lost = before.0.iter().filter(|r| !after.0.contains(r));
    let lost: Vec<_> = lost.map(|r| r.split(' ').next().unwrap()).collect();
    assert_eq!(lost, ["sqlite_sequence", "universe_meta"]);
    let backups = std::fs::read_dir(tmp.path().join("backups")).unwrap();
    let names = backups.map(|f| f.unwrap().file_name().into_string().unwrap());
    assert!(
        names
            .into_iter()
            .all(|n| n.starts_with("pre-migration-v8-"))
    );
}

#[test]
fn an_article_with_thousands_of_links_is_saved_quickly() {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create(tmp.path(), "T").unwrap();
    let pages = u.create_type("Pages", None).unwrap().id;
    u.create_entry(&pages, "canon", "List").unwrap();
    let body = ("word ".repeat(15) + "[n](swu://entity/019b4a77-aaaa-7bbb-8ccc-1234567890ab) ")
        .repeat(10_000);
    let start = std::time::Instant::now();
    db(tmp.path())
        .execute("UPDATE entity_version SET body_md = ?1", [body])
        .unwrap();
    println!("{:?}", start.elapsed());
    // Without optimisation 0.6 seconds, on a busy machine a few; copying the rest of the text at every link took 27.
    assert!(start.elapsed().as_secs() < 15, "{:?}", start.elapsed());
}

/// Version 10 changes nothing in the database.
fn make_v10(dir: &Path) {
    make_v8(dir);
    let conn = db(dir);
    conn.execute_batch(include_str!("../migrations/0009_saved_queries.sql"))
        .unwrap();
    let (a, b) = ("a".repeat(64), "b".repeat(64));
    conn.execute_batch(&format!(
        "UPDATE universe_meta SET value = '10' WHERE key = 'schema_version';
         INSERT INTO asset VALUES ('{a}', 'png', 'a.png', 1, 1, 1), ('{b}', 'png', 'b.png', 1, 1, 1);
         DELETE FROM picture;
         INSERT INTO picture(owner, sha256) VALUES ('universe', '{a}'), ('entry:a', '{a}');
         INSERT INTO attachment(entity_id, sha256, name, position) VALUES ('a', '{b}', 'b.png', 0);"
    ))
    .unwrap();
}

#[test]
fn a_v10_universe_keeps_its_pictures_and_can_have_backgrounds() {
    let tmp = tempfile::tempdir().unwrap();
    make_v10(tmp.path());
    let before = everything(tmp.path());
    // The migration's last step fails: nothing changes, and it can be tried again.
    let conn = db(tmp.path());
    let trigger: String = conn
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE name = 'picture_entry_gone'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    conn.execute_batch("DROP TRIGGER picture_entry_gone")
        .unwrap();
    drop(conn);
    assert!(Universe::open(tmp.path()).is_err());
    let conn = db(tmp.path());
    assert_eq!(meta(&conn, "schema_version"), "10");
    conn.execute_batch(&trigger).unwrap();
    assert_eq!(everything(tmp.path()), before);

    // The start page still finds the picture of one that isn't upgraded.
    let config = tempfile::tempdir().unwrap();
    let list = config.path().join("recent.json");
    let path = tmp.path().display().to_string();
    let recent =
        serde_json::json!({"universes": [{"path": path, "last_opened": "2026-12-01T00:00:00Z"}]});
    std::fs::write(&list, recent.to_string()).unwrap();
    let pictures = Session::new(list).pictures().unwrap();
    assert_eq!(pictures.values().next(), Some(&Some("a".repeat(64))));
    assert_eq!(meta(&conn, "schema_version"), "10");

    drop(conn);
    let u = Universe::open(tmp.path()).unwrap();
    let conn = db(tmp.path());
    assert_eq!(u.info().schema_version, SCHEMA_VERSION);
    assert_eq!(
        u.pictures().unwrap().len(),
        2,
        "nothing is a background yet"
    );
    assert_eq!(u.entry("canon", "a").unwrap().unwrap().attachments.len(), 1);
    drop(u);
    assert_eq!(
        count(&conn, "SELECT count(*) FROM picture WHERE framing = '{}'"),
        2
    );
    assert_eq!(
        count(
            &conn,
            "SELECT count(*) FROM attachment WHERE framing = '{}' AND in_box = 0"
        ),
        1
    );
    let backup = std::fs::read_dir(tmp.path().join("backups"))
        .unwrap()
        .map(|f| f.unwrap().path())
        .find(|p| p.to_string_lossy().contains("pre-migration-v10"))
        .unwrap();
    assert_eq!(all_rows(&Connection::open(backup).unwrap(), &[]), before.0);

    // The log knows the new columns, and an update that changes nothing isn't in it.
    conn.execute_batch(
        "UPDATE attachment SET in_box = 1; UPDATE attachment SET in_box = 1;
         UPDATE picture SET framing = '{\"all\":[0,1,2]}' WHERE owner = 'universe';",
    )
    .unwrap();
    let log = |kind: &str| -> Vec<String> {
        conn.prepare("SELECT state FROM revision WHERE record_kind = ?1 AND op = 'update'")
            .unwrap()
            .query_map([kind], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let (attachment, picture) = (log("attachment"), log("picture"));
    assert_eq!((attachment.len(), picture.len()), (1, 1));
    assert!(attachment[0].contains(r#""in_box":1"#) && attachment[0].contains(r#""framing":"#));
    assert!(picture[0].contains("[0,1,2]"), "{picture:?}");
}

#[test]
fn a_v11_universe_keeps_every_row_and_has_no_captions() {
    let tmp = tempfile::tempdir().unwrap();
    make_v10(tmp.path());
    let conn = db(tmp.path());
    conn.execute_batch(include_str!("../migrations/0011_backgrounds.sql"))
        .unwrap();
    conn.execute_batch(
        r#"UPDATE universe_meta SET value = '11' WHERE key = 'schema_version';
           INSERT INTO entity_type(id, key, name, parent_type_id, schema_json) VALUES
             ('up', 'up', 'Up', NULL, '{"fields": [{"key": "deeds", "kind": "rich_text"}, {"key": "note", "kind": "text"}]}'),
             ('down', 'down', 'Down', 'up', '{}');
           INSERT INTO entity(id, type_id) VALUES ('z', 'down');
           INSERT INTO entity_version(vid, entity_id, timeline_id, name, attributes) VALUES (900, 'z', 'canon', 'Z',
             '{"deeds": "took [B](swu://entity/b), not `[A](swu://entity/a)` nor [C](swu://entity/gone)", "note": "[A](swu://entity/a)"}');"#,
    )
    .unwrap();
    let before = everything(tmp.path());
    // The migration's last step fails: nothing changes, and it can be tried again.
    let named = "SELECT sql FROM sqlite_schema WHERE name = 'entity_version_rev_del'";
    let trigger: String = conn.query_row(named, [], |r| r.get(0)).unwrap();
    conn.execute_batch("DROP TRIGGER entity_version_rev_del")
        .unwrap();
    drop(conn);
    assert!(Universe::open(tmp.path()).is_err());
    let conn = db(tmp.path());
    assert_eq!(meta(&conn, "schema_version"), "11");
    conn.execute_batch(&trigger).unwrap();
    assert_eq!(everything(tmp.path()), before);

    let versions = count(&conn, "SELECT count(*) FROM entity_version");
    drop(conn);
    drop(Universe::open(tmp.path()).unwrap());
    let conn = db(tmp.path());
    let empty = "SELECT count(*) FROM entity_version WHERE box_caption = '' AND author_notes = ''";
    assert_eq!(count(&conn, empty), versions);
    // Links in fields of several lines weren't in the index before.
    let found = "SELECT group_concat(target_id || ' ' || kind || ' ' || field_key) FROM reference WHERE source_id = '900'";
    let found: String = conn.query_row(found, [], |r| r.get(0)).unwrap();
    assert_eq!(found, "b field deeds");

    // The log knows the new columns, and an update that changes nothing isn't in it.
    conn.execute_batch(
        "UPDATE entity_version SET box_caption = 'c', author_notes = 'n' WHERE vid = 1;
         UPDATE entity_version SET box_caption = 'c' WHERE vid = 1;
         DELETE FROM entity_version WHERE vid = 1;",
    )
    .unwrap();
    let logged: Vec<String> = conn
        .prepare("SELECT op || state FROM revision WHERE record_kind = 'entity_version' ORDER BY seq DESC LIMIT 2")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(logged[0].starts_with("delete") && logged[1].starts_with("update"));
    for state in &logged {
        assert!(
            state.contains(r#""box_caption":"c","author_notes":"n""#),
            "{state}"
        );
    }
}
