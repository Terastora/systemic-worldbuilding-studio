//! Issue #13: everything can be taken out in an open format, and nothing is lost on the way.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::Value;
use sws_core::{
    AttachmentEdit, CoreError, Framing, Picture, Related, Universe, Upload, backup, export, import,
    restore,
};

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
    u.set_picture(&format!("background:entry:{salt}"), &picture())
        .unwrap();
    u.use_as_picture(&format!("background:type:{town}"), None)
        .unwrap();
    let ledger = Upload::read("Ledger \"1\"\n.pdf", b"%PDF-1.7").unwrap();
    let sha = u.attach(&salt, &ledger).unwrap().remove(0).sha256;
    let caption = "é \"the\" ledger".into();
    let edit = AttachmentEdit {
        sha256: sha.clone(),
        caption,
        in_box: true,
        framing: Framing::default(),
    };
    u.set_attachments(&salt, &[sha], &[edit]).unwrap();
    u.set_calendar_year_days(360).unwrap();
    let dir = PathBuf::from(u.info().path);
    drop(u);
    let conn = Connection::open(dir.join("universe.sqlite")).unwrap();
    conn.execute_batch(&format!(
        r#"INSERT INTO timeline VALUES ('alt', 'Never', 'alternate', 'canon', -5);
        UPDATE entity_version SET attributes =
          '{{"z": 1.10, "a": 12345678901234567890123,  "e": [1e3, null, "\u00e9"]}}', exists_from_lo = -7,
          exists_from_hi = 9007199254740993, body_md = '[x](swu://entity/{ash})' WHERE entity_id = '{salt}';
        INSERT INTO relationship_type(id, key, forward_label, inverse_label, name, wording, max_sources)
          VALUES ('rt', 'near', 'near', 'near', 'Nearness', '{{"forward_past": "was  near"}}', 2);
        INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, strength, source_ref, status, notes)
          VALUES ('l1', 'canon', 'rt', '{salt}', '{ash}', 0.1, 'a "book"', 'secret', 'a
note'),
                 ('l2', 'alt', 'rt', '{ash}', '{salt}', 2.0, NULL, '', '');
        INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value, perspective_id)
          VALUES ('a1', 'canon', '{salt}', 'people', '4000.0', '{ash}');
        INSERT INTO reference VALUES ('entity_version', '1', '{ash}', 'body_link', '');
        INSERT INTO folder(id, name, parent_id) VALUES ('f2', 'The "Crown"', NULL), ('f1', 'Kings', 'f2');
        INSERT INTO entity_folder(entity_id, folder_id) VALUES ('{ash}', 'f1');
        UPDATE picture SET framing = '{{"all": [0.50, 1, 2]}}' WHERE owner = 'universe';
        UPDATE attachment SET framing = '{{"all": [0.1, 0.2, 1.5]}}', in_box = 1;
        UPDATE entity_version SET box_caption = 'With *[x](swu://entity/{ash})*' WHERE entity_id = '{salt}';
        INSERT INTO saved_query(id, kind, name, body)
          VALUES ('q1', 'graph', 'The "Crown"', '{{"depth": 2,  "kinds": ["rt", "gone"], "archived": false, "unsure": true}}');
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
        assert_eq!((first.entries, first.pictures, first.missing), (2, 2, 0));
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
        assert_eq!(u.find_entries("canon", "zout", &[]).unwrap().len(), 1);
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

/// The fixture is a real export from before format 2, with its history.
#[test]
fn an_export_from_before_format_2_still_loads_with_defaults() {
    let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/format-1");
    let text = json(&old);
    assert!(text.contains("\"format_version\": 1"));
    let tmp = tempfile::tempdir().unwrap();
    let info = import(&old, tmp.path()).unwrap();
    let dir = Path::new(&info.path);
    assert_eq!(
        sws_core::validate(dir).unwrap().damage,
        Vec::<String>::new()
    );
    let u = Universe::open(dir).unwrap();
    let kind = u.relationship_types().unwrap().remove(0);
    assert_eq!(
        (kind.name.as_str(), kind.forward_label.as_str()),
        ("taught", "taught")
    );
    assert_eq!(
        (kind.wording, kind.max_sources, kind.max_targets),
        Default::default()
    );
    assert_eq!((kind.fields.len(), kind.acyclic, kind.used), (1, true, 1));
    let tove = u.find_entries("canon", "tove", &[]).unwrap()[0].id.clone();
    let r = u.relationships("canon", &tove).unwrap().remove(0);
    assert_eq!(
        (r.phrase.as_str(), r.other.name.as_str()),
        ("learned from", "Ida")
    );
    assert_eq!(
        (r.status.as_str(), r.notes.as_str(), r.source.as_str()),
        ("", "", "A letter")
    );
    assert_eq!(
        (r.from.as_str(), r.from_lo.as_ref().unwrap().at),
        ("between year 2 and year 3", 2.0)
    );
    assert_eq!(r.from_hi.as_ref().unwrap().at, 3.0);
    // Written again it is in the present format with everything it had, the old history as it was.
    let again: Value = serde_json::from_str(&json(export(dir, None, true).unwrap().path)).unwrap();
    let before = in_seconds(serde_json::from_str(&text).unwrap());
    assert_eq!(again["format_version"], 10);
    for (list, rows) in before.as_object().unwrap() {
        let Some(rows) = rows.as_array() else {
            continue;
        };
        for (n, row) in rows.iter().enumerate() {
            for (column, value) in row.as_object().unwrap() {
                assert_eq!(&again[list][n][column], value, "{list} {n} {column}");
            }
        }
        assert_eq!(again[list].as_array().unwrap().len(), rows.len(), "{list}");
    }
    // Its old log rows, without status and notes, can still be undone to.
    let conn = Connection::open(dir.join("universe.sqlite")).unwrap();
    conn.execute(
        "UPDATE revision SET changed_at = '2026-12-01T00:00:00.000Z'",
        [],
    )
    .unwrap();
    let was = u.entry_history("canon", &tove).unwrap()[0].seq;
    u.remove_relationship("canon", &r.id).unwrap();
    assert!(u.relationships("canon", &tove).unwrap().is_empty());
    u.restore_revision("canon", &tove, was, true).unwrap();
    let back = u.relationships("canon", &tove).unwrap().remove(0);
    let json = |text: &str| serde_json::from_str::<Value>(text).unwrap();
    assert_eq!(json(&back.metadata), json(&r.metadata));
    assert_eq!(
        back,
        Related {
            metadata: back.metadata.clone(),
            ..r
        }
    );
    let gone = conn.query_row(
        "SELECT tombstone FROM relationship WHERE timeline_id = 'alt'",
        [],
        |r| r.get::<_, i64>(0),
    );
    assert_eq!(
        gone.unwrap(),
        1,
        "the branch still says that it isn't there"
    );
}

/// The fixture is a real export from before format 3, with its history.
#[test]
fn an_export_from_before_format_3_has_no_folders() {
    let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/format-2");
    let before = in_seconds(serde_json::from_str(&json(&old)).unwrap());
    assert_eq!(before["format_version"], 2);
    let tmp = tempfile::tempdir().unwrap();
    let info = import(&old, tmp.path()).unwrap();
    let dir = Path::new(&info.path);
    assert_eq!(
        sws_core::validate(dir).unwrap().damage,
        Vec::<String>::new()
    );
    let u = Universe::open(dir).unwrap();
    let all = u.folders("canon").unwrap();
    assert_eq!((all.folders.len(), all.unfiled), (0, 1), "one is archived");
    let made = export(dir, None, true).unwrap();
    let mut again: Value = serde_json::from_str(&json(made.path)).unwrap();
    let again_lists = again.as_object_mut().unwrap();
    for list in ["folders", "entity_folders", "attachments", "saved_queries"] {
        assert_eq!(again_lists.remove(list), Some(serde_json::json!([])));
    }
    without_later(again_lists);
    again_lists["format_version"] = 2.into();
    assert_eq!(again, before);
}

/// The fixture is a real export from before format 4, with its history, folders and pictures.
#[test]
fn an_export_from_before_format_4_has_nothing_attached() {
    let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/format-3");
    let before = in_seconds(serde_json::from_str(&json(&old)).unwrap());
    assert_eq!(before["format_version"], 3);
    let tmp = tempfile::tempdir().unwrap();
    let info = import(&old, tmp.path()).unwrap();
    let dir = Path::new(&info.path);
    assert_eq!(
        sws_core::validate(dir).unwrap().damage,
        Vec::<String>::new()
    );
    let u = Universe::open(dir).unwrap();
    let ida = u.find_entries("canon", "ida", &[]).unwrap()[0].id.clone();
    let entry = u.entry("canon", &ida).unwrap().unwrap();
    assert!(entry.attachments.is_empty());
    let page = u.picture_file(&format!("entry:{ida}")).unwrap();
    assert!(page.is_file());
    let unused = u.unused_files().unwrap().files;
    let f = &unused[0];
    assert_eq!((unused.len(), f.name.as_str()), (1, "ida 1.png"));
    assert_eq!(f.last_used_in.as_deref(), Some("Ida"));
    let made = export(dir, None, true).unwrap();
    let mut again: Value = serde_json::from_str(&json(made.path)).unwrap();
    let again_lists = again.as_object_mut().unwrap();
    for list in ["attachments", "saved_queries"] {
        assert_eq!(again_lists.remove(list), Some(serde_json::json!([])));
    }
    without_later(again_lists);
    again_lists["format_version"] = 3.into();
    assert_eq!(again, before);
}

/// The fixture is a real export from before format 5, with its history and an attached file.
#[test]
fn an_export_from_before_format_5_has_no_saved_views() {
    let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/format-4");
    let before = in_seconds(serde_json::from_str(&json(&old)).unwrap());
    assert_eq!(before["format_version"], 4);
    let tmp = tempfile::tempdir().unwrap();
    let info = import(&old, tmp.path()).unwrap();
    let dir = Path::new(&info.path);
    assert_eq!(
        sws_core::validate(dir).unwrap().damage,
        Vec::<String>::new()
    );
    let u = Universe::open(dir).unwrap();
    assert_eq!(u.graph_presets().unwrap(), []);
    let made = export(dir, None, true).unwrap();
    assert_eq!(made.pictures, 3);
    let mut again: Value = serde_json::from_str(&json(made.path)).unwrap();
    let again_lists = again.as_object_mut().unwrap();
    assert_eq!(
        again_lists.remove("saved_queries"),
        Some(serde_json::json!([]))
    );
    again_lists["format_version"] = 4.into();
    without_later(again_lists);
    assert_eq!(again, before);
}

/// Formats 5 and 6 only allow more, 7 has the positions of pictures, 8 the caption of the fact box and 9 two more kinds of fields; a file in format 4 has everything it needs.
#[test]
fn an_export_in_format_4_is_read() {
    let (tmp, dir) = universe();
    let made = export(&dir, None, false).unwrap();
    let mut lists: Value = serde_json::from_str(&json(&made.path)).unwrap();
    let lists = lists.as_object_mut().unwrap();
    lists["format_version"] = 4.into();
    lists.remove("calendars");
    let of_universe = lists["universe"].as_object_mut().unwrap();
    of_universe.remove("default_calendar");
    for list in ["pictures", "attachments", "entity_versions"] {
        for row in lists[list].as_array_mut().unwrap() {
            let row = row.as_object_mut().unwrap();
            row.remove("framing");
            row.remove("in_box");
            row.remove("box_caption");
            row.remove("author_notes");
        }
    }
    let text = serde_json::to_string(lists).unwrap();
    std::fs::write(Path::new(&made.path).join("universe.json"), text).unwrap();
    import(Path::new(&made.path), &tmp.path().join("new")).unwrap();
}

/// The dates of an old fixture as format 10 has them. In years of 365 days.
fn in_seconds(mut value: Value) -> Value {
    fn walk(value: &mut Value) {
        let Value::Object(o) = value else {
            let items = value.as_array_mut();
            return items.into_iter().flatten().for_each(walk);
        };
        for (key, value) in o {
            let day = value.as_i64().filter(|d| ![i64::MIN, i64::MAX].contains(d));
            let dated = ["_from_lo", "_from_hi", "_to_lo", "_to_hi", "diverges_at"];
            if let Some(day) = day.filter(|_| dated.iter().any(|d| key.ends_with(d))) {
                *value = (day * 86_400).into();
            }
            if ["from", "to"].contains(&&**key) && value.get("entered").is_some() {
                value["calendar"] = "plain".into();
            }
            walk(value);
        }
    }
    walk(&mut value);
    value["universe"]["default_calendar"] = "plain".into();
    value
}

/// Takes out what came with formats 7 to 10, which holds nothing yet but for the one calendar.
fn without_later(lists: &mut serde_json::Map<String, Value>) {
    let calendars = lists.remove("calendars").unwrap();
    assert_eq!(calendars[0]["id"], "plain");
    assert_eq!(calendars[0]["definition"]["days"], 365);
    assert_eq!(calendars.as_array().unwrap().len(), 1);
    for list in ["pictures", "attachments"] {
        let rows = lists.get_mut(list).and_then(Value::as_array_mut);
        for row in rows.into_iter().flatten() {
            let row = row.as_object_mut().unwrap();
            assert_eq!(row.remove("framing"), Some(serde_json::json!({})));
            if list == "attachments" {
                assert_eq!(row.remove("in_box"), Some(false.into()));
            }
        }
    }
    for row in lists["entity_versions"].as_array_mut().unwrap() {
        for column in ["box_caption", "author_notes"] {
            let row = row.as_object_mut().unwrap();
            assert_eq!(row.remove(column), Some("".into()));
        }
    }
}

/// The fixture is a real export from before format 7, with its history, a page picture and attachments.
#[test]
fn an_export_from_before_format_7_has_nothing_moved_or_marked() {
    let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/format-4-pictures");
    let before = in_seconds(serde_json::from_str(&json(&old)).unwrap());
    assert_eq!(before["format_version"], 4);
    let tmp = tempfile::tempdir().unwrap();
    let info = import(&old, tmp.path()).unwrap();
    let dir = Path::new(&info.path);
    assert_eq!(
        sws_core::validate(dir).unwrap().damage,
        Vec::<String>::new()
    );
    let u = Universe::open(dir).unwrap();
    let pictures = u.pictures().unwrap();
    assert!(pictures.keys().all(|owner| !owner.contains("background")));
    let ida = u.find_entries("canon", "ida", &[]).unwrap()[0].id.clone();
    // Its old log rows, without framing and mark, can still be undone to.
    let was = u.entry_history("canon", &ida).unwrap()[0].seq;
    let had = u.entry("canon", &ida).unwrap().unwrap().attachments;
    assert_eq!(had.len(), 2);
    let made = export(dir, None, true).unwrap();
    let mut again: Value = serde_json::from_str(&json(made.path)).unwrap();
    let again_lists = again.as_object_mut().unwrap();
    again_lists["format_version"] = 4.into();
    without_later(again_lists);
    assert_eq!(
        again_lists.remove("saved_queries"),
        Some(serde_json::json!([]))
    );
    assert_eq!(again, before);
    let known: Vec<String> = had.iter().map(|a| a.sha256.clone()).collect();
    u.set_attachments(&ida, &known, &[]).unwrap();
    u.restore_revision("canon", &ida, was, true).unwrap();
    assert_eq!(u.entry("canon", &ida).unwrap().unwrap().attachments, had);
}

/// An undo right after an import must not take away what came with it.
#[test]
fn an_import_without_history_is_one_save() {
    let (tmp, dir) = universe();
    let made = export(&dir, None, false).unwrap();
    let info = import(Path::new(&made.path), &tmp.path().join("new")).unwrap();
    let conn = Connection::open(Path::new(&info.path).join("universe.sqlite")).unwrap();
    let count = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap();
    assert!(count("SELECT count(*) FROM revision") > 10);
    assert_eq!(count("SELECT count(DISTINCT changed_at) FROM revision"), 1);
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
    assert_eq!((made.pictures, made.missing), (0, 2));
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
    refuse(
        &good[..good.find("\"format_version\"").unwrap()],
        "can't be read",
    );
    refuse(
        &good.replace("\"format_version\": 10", "\"format_version\": 11"),
        "newer version",
    );
    refuse(
        &good.replace("\"format_version\": 10", "\"format_version\": 9"),
        "'calendars' is not known",
    );
    refuse(
        &good.replace(
            "\"default_calendar\":\"plain\"",
            "\"default_calendar\": \"x\"",
        ),
        "main calendar isn't there",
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
    let of_town = "\"owner\": \"background:type:";
    assert!(good.contains(of_town));
    refuse(&good.replace(of_town, "\"owner\": \"type:"), "not valid");
    refuse(
        &good.replace("\"type_id\": \"rt\"", "\"type_id\": \"gone\""),
        "refers to one",
    );

    refuse(
        &good.replace("\"saved_queries\": [", "\"flags\": ["),
        "'saved_queries' is missing",
    );
    refuse(
        &good.replace("\"folders\": [", "\"flags\": ["),
        "'folders' is missing",
    );
    refuse(
        &good.replace("\"parent_id\": \"f2\"", "\"parent_id\": \"gone\""),
        "refers to one",
    );
    let circle = good.replace(
        r#""name": "The \"Crown\"", "parent_id": null"#,
        r#""name": "The \"Crown\"", "parent_id": "f1""#,
    );
    refuse(&circle, "is inside itself");
    refuse(
        &good.replace("\"name\": \"Kings\"", "\"name\": \"\u{a0}\\t\""),
        "a folder has no name",
    );
    let more = |name: &str, parent: &str| {
        let row = format!(r#"{{"id": "f3", "name": "{name}", "parent_id": {parent}}},"#);
        good.replace("\"folders\": [", &format!("\"folders\": [{row}"))
    };
    refuse(&more("KINGS", "\"f2\""), "two folders in one place");
    refuse(
        &more("the \\\"crown\\\"", "null"),
        "two folders in one place",
    );

    std::fs::write(Path::new(&made.path).join("universe.json"), &good).unwrap();
    let mut asset = Path::new(&made.path).join("assets");
    while asset.is_dir() {
        let next = std::fs::read_dir(&asset).unwrap().next().unwrap();
        asset = next.unwrap().path();
    }
    let whole = std::fs::read(&asset).unwrap();
    let size = format!("\"bytes\": {}", whole.len());
    refuse(&good.replace(&size, "\"bytes\": 1"), "isn't as large");
    std::fs::write(Path::new(&made.path).join("universe.json"), &good).unwrap();
    std::fs::write(&asset, vec![b'x'; whole.len()]).unwrap();
    let error = import(Path::new(&made.path), &into).unwrap_err();
    assert!(error.to_string().contains("checksum"), "{error}");
    // Longer than listed: noticed without copying all of it.
    std::fs::write(&asset, [&whole[..], b"x"].concat()).unwrap();
    let error = import(Path::new(&made.path), &into).unwrap_err();
    assert!(error.to_string().contains("isn't as large"), "{error}");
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
    let id = u.find_entries("canon", "zout", &[]).unwrap()[0].id.clone();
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
    let mut keep = u
        .attach(&id, &Upload::read("SECRET.pdf", b"x").unwrap())
        .unwrap();
    let known: Vec<_> = keep.iter().map(|a| a.sha256.clone()).collect();
    keep.pop();
    let keep = keep.into_iter().map(|a| AttachmentEdit {
        sha256: a.sha256,
        caption: a.caption,
        in_box: a.in_box,
        framing: a.framing,
    });
    u.set_attachments(&id, &known, &keep.collect::<Vec<_>>())
        .unwrap();
    u.set_tags(&id, &["coast".into(), "SECRET-tag".into()])
        .unwrap();
    u.set_tags(&id, &["coast".into()]).unwrap();
    let without = export(&dir, None, false).unwrap();
    assert!(!json(&without.path).contains("SECRET"));
    assert!(json(&without.path).contains("coast"));
    assert_eq!(without.pictures, 2);
    let with = export(&dir, None, true).unwrap();
    assert!(json(&with.path).contains("SECRET.png") && json(&with.path).contains("SECRET.pdf"));
    assert!(json(&with.path).contains("SECRET-tag"));
    assert_eq!(with.pictures, 4);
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
    assert_eq!((made.pictures, made.missing), (1, 1));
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
