//! Issue #13: everything can be taken out in an open format, and nothing is lost on the way.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::Value;
use sws_core::{CoreError, Picture, Universe, backup, export, import, restore};

fn picture() -> Picture {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(8, 6, image::Rgb([7, 90, 40]))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    Picture::read("salt \"marsh\".png", out.get_ref()).unwrap()
}

/// A universe with at least one record of every kind, and values that are easy to spoil.
fn universe() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let mut u = Universe::create_in(tmp.path(), "Vael").unwrap();
    let place = u.create_type("Places", None).unwrap().id;
    let field = serde_json::json!({"id": "f1", "key": "z", "label": "Z", "kind": "number",
        "required": false, "indexed": true, "min": null, "max": null, "pattern": null,
        "options": [], "target_type": null});
    let field = serde_json::from_value(field).unwrap();
    u.apply_type_change(&place, &[field], 1).unwrap();
    let town = u.create_type("Towns", Some(&place)).unwrap().id;
    let salt = u.create_entry(&place, "canon", "Saltmarch").unwrap().id;
    let ash = u
        .create_entry(&town, "canon", "Ashfen \"the\\grey\"\n\u{1}é🜁")
        .unwrap()
        .id;
    u.set_aliases(&salt, &["Zout".into(), "Ålt".into()])
        .unwrap();
    u.set_tags(&salt, &["coast".into()]).unwrap();
    u.set_picture("universe", &picture()).unwrap();
    u.set_calendar_year_days(360).unwrap();
    let dir = PathBuf::from(u.info().path);
    drop(u);
    let conn = Connection::open(dir.join("universe.sqlite")).unwrap();
    conn.execute_batch(&format!(
        r#"INSERT INTO timeline VALUES ('alt', 'Never', 'alternate', 'canon', -5);
        UPDATE entity_version SET attributes =
          '{{"z": 1.10, "a": 12345678901234567890123,  "e": [1e3, null, "\u00e9"]}}', exists_from_lo = -7,
          exists_from_hi = 9007199254740993, body_md = '[x](swu://entity/{ash})' WHERE entity_id = '{salt}';
        INSERT INTO relationship_type(id, key, forward_label, inverse_label) VALUES ('rt', 'near', 'near', 'near');
        INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, strength, source_ref)
          VALUES ('l1', 'canon', 'rt', '{salt}', '{ash}', 0.1, 'a "book"'),
                 ('l2', 'alt', 'rt', '{ash}', '{salt}', 2.0, NULL);
        INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value, perspective_id)
          VALUES ('a1', 'canon', '{salt}', 'people', '4000.0', '{ash}');
        INSERT INTO reference VALUES ('entity_version', '1', '{ash}', 'body_link', '');
        INSERT INTO validation_issue VALUES ('f1', 'r', 'canon', 'info', '["{salt}"]', 'open', '');
        UPDATE entity SET archived_at = '2026-12-22T00:00:00Z' WHERE id = '{ash}';"#
    ))
    .unwrap();
    (tmp, dir)
}

/// Every stored row, without the history and the derived tables.
fn rows(dir: impl AsRef<Path>) -> Vec<String> {
    let conn = Connection::open(dir.as_ref().join("universe.sqlite")).unwrap();
    let names = |sql: &str| -> Vec<String> {
        let mut query = conn.prepare(sql).unwrap();
        let found = query.query_map([], |r| r.get(0)).unwrap();
        found.map(Result::unwrap).collect()
    };
    let mut all = names(
        "SELECT sql FROM sqlite_schema WHERE type = 'index' AND sql IS NOT NULL ORDER BY name",
    );
    assert!(all.iter().any(|sql| sql.contains("attr_")), "{all:#?}");
    for table in names(
        "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'entity_fts%'
           AND name NOT LIKE 'sqlite_%' AND name <> 'revision' ORDER BY name",
    ) {
        let mut query = conn
            .prepare(&format!("SELECT * FROM {table} ORDER BY 1, 2"))
            .unwrap();
        let columns = query.column_count();
        let mut found = query.query([]).unwrap();
        while let Some(row) = found.next().unwrap() {
            let values: Vec<_> = (0..columns).map(|i| row.get_ref(i).unwrap()).collect();
            all.push(format!("{table} {values:?}"));
        }
    }
    all
}

fn json(folder: impl AsRef<Path>) -> String {
    std::fs::read_to_string(folder.as_ref().join("universe.json")).unwrap()
}

#[test]
fn an_export_read_into_an_empty_universe_exports_the_same_again() {
    let (tmp, dir) = universe();
    for history in [true, false] {
        let first = export(&dir, None, history).unwrap();
        assert_eq!((first.entries, first.pictures, first.missing), (2, 1, 0));
        let made = import(Path::new(&first.path), &tmp.path().join("new")).unwrap();
        let again = export(Path::new(&made.path), None, history).unwrap();
        assert_eq!(json(&first.path), json(&again.path));
        // The same loss twice would look equal above.
        assert_eq!(rows(&dir), rows(&made.path));
        assert!(json(&first.path).contains("\"exists_from_hi\": 9007199254740993"));
        let text = json(&first.path);
        assert!(
            text.contains(
                r#"{"z": 1.10, "a": 12345678901234567890123,  "e": [1e3, null, "\u00e9"]}"#
            )
        );
        assert_eq!(text.contains("\"revisions\""), history);
        let u = Universe::open(Path::new(&made.path)).unwrap();
        assert!(u.picture_file("universe").unwrap().is_file());
        assert_eq!(u.find_entries("canon", "zout").unwrap().len(), 1);
        assert!(!made.path.contains("partial"));
    }
    assert_eq!(std::fs::read_dir(dir.join("exports")).unwrap().count(), 2);
}

#[test]
fn every_table_and_column_is_in_the_export_and_the_published_schema_describes_it() {
    let (_tmp, dir) = universe();
    let made = export(&dir, None, true).unwrap();
    let data: Value = serde_json::from_str(&json(&made.path)).unwrap();
    let file = Path::new(&made.path).join("universe.schema.json");
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let problems: Vec<String> = validator
        .iter_errors(&data)
        .map(|e| e.to_string())
        .collect();
    assert!(problems.is_empty(), "{problems:#?}");

    let conn = Connection::open(dir.join("universe.sqlite")).unwrap();
    let mut stored: Vec<(BTreeSet<String>, i64)> = vec![];
    let tables: Vec<String> = conn
        .prepare(
            "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'entity_fts%'
               AND name NOT LIKE 'sqlite_%' AND name <> 'universe_meta'",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for table in tables {
        let query = conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let columns = query.column_names().map(|c| c.to_string()).collect();
        let count = conn
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert!(count > 0, "this test needs a record in {table}");
        stored.push((columns, count));
    }
    let mut exported: Vec<(BTreeSet<String>, i64)> = data
        .as_object()
        .unwrap()
        .values()
        .filter_map(Value::as_array)
        .map(|l| {
            (
                l[0].as_object().unwrap().keys().cloned().collect(),
                l.len() as i64,
            )
        })
        .collect();
    stored.sort();
    exported.sort();
    assert_eq!(exported, stored);
}

#[test]
fn a_restored_backup_exports_exactly_like_the_original() {
    let (_tmp, dir) = universe();
    let made = backup(&dir, None).unwrap();
    let back = restore(Path::new(&made.path), None).unwrap();
    let original = export(&dir, None, true).unwrap();
    let restored = export(Path::new(&back.path), None, true).unwrap();
    assert_eq!(json(original.path), json(restored.path));
}

#[test]
fn exporting_changes_nothing_and_tells_of_missing_pictures() {
    let (tmp, dir) = universe();
    let revisions = |dir: &Path| -> i64 {
        let conn = Connection::open(dir.join("universe.sqlite")).unwrap();
        conn.query_row("SELECT max(seq) FROM revision", [], |r| r.get(0))
            .unwrap()
    };
    let before = revisions(&dir);
    std::fs::remove_dir_all(dir.join("assets")).unwrap();
    let to = tmp.path().join("out");
    let made = export(&dir, Some(&to), false).unwrap();
    assert!(Path::new(&made.path).starts_with(&to));
    assert_eq!((made.pictures, made.missing), (0, 1));
    assert_eq!(revisions(&dir), before);
    assert!(!dir.join("exports").exists());
}

#[test]
fn an_export_that_was_changed_by_hand_is_refused_with_the_reason() {
    let (tmp, dir) = universe();
    let made = export(&dir, None, false).unwrap();
    let good = json(&made.path);
    let into = tmp.path().join("into");
    let refuse = |text: &str, why: &str| {
        std::fs::write(Path::new(&made.path).join("universe.json"), text).unwrap();
        let error = import(Path::new(&made.path), &into).unwrap_err();
        assert!(matches!(error, CoreError::Refused(_)), "{error:?}");
        assert!(error.to_string().contains(why), "{error}");
        assert_eq!(std::fs::read_dir(&into).map_or(0, |d| d.count()), 0);
    };
    refuse(&good[..good.len() / 2], "can't be read");
    refuse(
        &good.replace("\"format_version\": 1", "\"format_version\": 2"),
        "newer version",
    );
    refuse(
        &good.replace("sws-universe", "other"),
        "isn't a universe export",
    );
    refuse(
        &good.replace("\"tags\": [", "\"flags\": ["),
        "'tags' is missing",
    );
    refuse(
        &good.replace("\"tags\": [", "\"flags\": [],\n\"tags\": ["),
        "'flags' is not known",
    );
    refuse(
        &good.replace("\"forward_label\"", "\"label\""),
        "no 'forward_label'",
    );
    refuse(
        &good.replace("\"kind\": \"alternate\"", "\"kind\": \"odd\""),
        "not valid",
    );
    refuse(
        &good.replace("\"type_id\": \"rt\"", "\"type_id\": \"gone\""),
        "refers to one",
    );

    std::fs::write(Path::new(&made.path).join("universe.json"), &good).unwrap();
    let mut asset = Path::new(&made.path).join("assets");
    while asset.is_dir() {
        let next = std::fs::read_dir(&asset).unwrap().next().unwrap();
        asset = next.unwrap().path();
    }
    std::fs::write(&asset, b"another picture").unwrap();
    let error = import(Path::new(&made.path), &into).unwrap_err();
    assert!(error.to_string().contains("checksum"), "{error}");
}

#[test]
fn a_picture_record_that_leads_elsewhere_is_never_followed() {
    let (_tmp, dir) = universe();
    let conn = Connection::open(dir.join("universe.sqlite")).unwrap();
    conn.execute("UPDATE asset SET ext = '/../../universe.sqlite'", [])
        .unwrap();
    assert!(matches!(export(&dir, None, false), Err(CoreError::Db(_))));
}

#[test]
fn what_the_author_took_away_only_leaves_with_the_history() {
    let (_tmp, dir) = universe();
    let u = Universe::open(&dir).unwrap();
    let id = u.find_entries("canon", "zout").unwrap()[0].id.clone();
    let owner = format!("entry:{id}");
    let mut other = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(3, 3)
        .write_to(&mut other, image::ImageFormat::Png)
        .unwrap();
    u.set_picture(
        &owner,
        &Picture::read("SECRET.png", other.get_ref()).unwrap(),
    )
    .unwrap();
    u.clear_picture(&owner).unwrap();
    u.set_tags(&id, &["coast".into(), "SECRET-tag".into()])
        .unwrap();
    u.set_tags(&id, &["coast".into()]).unwrap();
    let without = export(&dir, None, false).unwrap();
    assert!(!json(&without.path).contains("SECRET"));
    assert!(json(&without.path).contains("coast"));
    assert_eq!(without.pictures, 1);
    let with = export(&dir, None, true).unwrap();
    assert!(json(&with.path).contains("SECRET.png") && json(&with.path).contains("SECRET-tag"));
    assert_eq!(with.pictures, 2);
}

#[test]
fn a_damaged_picture_is_left_out_so_that_the_rest_can_be_read() {
    let (tmp, dir) = universe();
    let file = Universe::open(&dir)
        .unwrap()
        .picture_file("universe")
        .unwrap();
    std::fs::write(file, b"broken").unwrap();
    let made = export(&dir, None, false).unwrap();
    assert_eq!((made.pictures, made.missing), (0, 1));
    import(Path::new(&made.path), &tmp.path().join("new")).unwrap();
}

#[test]
fn exports_started_at_the_same_moment_all_succeed() {
    let (_tmp, dir) = universe();
    std::thread::scope(|s| {
        let all: Vec<_> = (0..3)
            .map(|_| s.spawn(|| export(&dir, None, false)))
            .collect();
        for made in all {
            made.join().unwrap().unwrap();
        }
    });
    assert_eq!(std::fs::read_dir(dir.join("exports")).unwrap().count(), 3);
}

#[test]
fn a_value_that_cannot_be_exported_is_named() {
    let (_tmp, dir) = universe();
    let conn = Connection::open(dir.join("universe.sqlite")).unwrap();
    conn.execute("UPDATE relationship SET strength = 9e999 WHERE vid = 1", [])
        .unwrap();
    let error = export(&dir, None, false).unwrap_err().to_string();
    assert!(
        error.contains("strength") && error.contains("relationship"),
        "{error}"
    );
    assert_eq!(std::fs::read_dir(dir.join("exports")).unwrap().count(), 0);
}
