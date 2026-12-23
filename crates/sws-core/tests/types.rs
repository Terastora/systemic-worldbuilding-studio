//! Custom entity types (#8): type CRUD, inheritance, field validation, previewed migrations, indexes,
//! and the placeholder plain-count calendar.

use std::path::Path;

use rusqlite::Connection;
use serde_json::json;
use sws_core::{CoreError, FieldDef, FieldKind, Universe, plain_count_ticks};

fn field(key: &str, kind: FieldKind) -> FieldDef {
    FieldDef {
        id: format!("f-{key}"),
        key: key.into(),
        label: key.into(),
        kind,
        required: false,
        indexed: false,
        min: None,
        max: None,
        pattern: None,
        options: vec![],
        target_type: None,
        group: String::new(),
        calculation: None,
        from: None,
        parts: vec![],
    }
}

fn db(dir: &Path) -> Connection {
    Connection::open(dir.join("universe.sqlite")).unwrap()
}

/// A Living being → Characters chain, with two characters holding a `title`.
fn world(dir: &Path) -> (Universe, String, String) {
    let mut u = Universe::create(dir, "T").unwrap();
    let living = u.create_type("Living being", None).unwrap();
    let chars = u.create_type("Characters", Some(&living.id)).unwrap();
    let mut title = field("title", FieldKind::Text);
    title.indexed = true;
    u.apply_type_change(&chars.id, &[title], chars.schema_version)
        .unwrap();
    db(dir)
        .execute_batch(&format!(
            "INSERT INTO entity(id, type_id) VALUES ('ilse', '{c}'), ('oren', '{c}');
             INSERT INTO entity_version(entity_id, timeline_id, name, attributes) VALUES
               ('ilse', 'canon', 'Ilse', '{{\"title\": \"Queen\"}}'),
               ('oren', 'canon', 'Oren', '{{\"title\": \"Speaker\"}}');
             INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 0);
             INSERT INTO entity_version(entity_id, timeline_id, name, attributes) VALUES ('ilse', 'alt', 'Ilse', '{{\"title\": \"Exile\"}}');
             INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value) VALUES ('l1', 'canon', 'ilse', 'title', '\"Queen\"');",
            c = chars.id
        ))
        .unwrap();
    (u, living.id, chars.id)
}

fn titles(dir: &Path, key: &str) -> Vec<String> {
    let c = db(dir);
    let mut s = c
        .prepare(&format!(
            "SELECT coalesce(json_extract(attributes, '$.{key}'), '-') FROM entity_version ORDER BY vid"
        ))
        .unwrap();
    s.query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn indexes(dir: &Path) -> Vec<String> {
    let c = db(dir);
    let mut s = c
        .prepare("SELECT name FROM sqlite_master WHERE type = 'index' AND name LIKE 'attr_%' ORDER BY name")
        .unwrap();
    s.query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn invalid(r: Result<impl std::fmt::Debug, CoreError>, needle: &str) {
    match r {
        Err(CoreError::InvalidType(m)) => {
            assert!(m.contains(needle), "message {m:?} lacks {needle:?}")
        }
        other => panic!("expected InvalidType containing {needle:?}, got {other:?}"),
    }
}

#[test]
fn types_get_a_key_from_their_name_and_inherit_parent_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let mut u = Universe::create(tmp.path(), "T").unwrap();
    let living = u.create_type("Living being", None).unwrap();
    assert_eq!(living.key, "living_being");
    u.apply_type_change(&living.id, &[field("lifespan", FieldKind::Date)], 1)
        .unwrap();
    let chars = u.create_type("Characters", Some(&living.id)).unwrap();
    let listed = u.categories("canon").unwrap();
    let parents: Vec<_> = listed.iter().map(|c| c.parent_type_id.as_ref()).collect();
    assert_eq!(parents, [Some(&living.id), None]);
    let info = u.type_info(&chars.id).unwrap();
    assert_eq!(info.inherited.len(), 1);
    assert_eq!(
        (
            info.inherited[0].from_type_name.as_str(),
            info.inherited[0].field.key.as_str()
        ),
        ("Living being", "lifespan")
    );
    assert_eq!(
        u.create_type("Living being", None).unwrap().key,
        "living_being_2",
        "keys stay unique"
    );
}

#[test]
fn a_key_cannot_repeat_along_an_inheritance_chain() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut u, living, chars) = world(tmp.path());
    invalid(
        u.apply_type_change(&living, &[field("title", FieldKind::Text)], 1),
        "title",
    );
    invalid(
        u.apply_type_change(
            &chars,
            &[
                field("title", FieldKind::Text),
                field("title", FieldKind::Number),
            ],
            2,
        ),
        "title",
    );
}

#[test]
fn a_type_cannot_become_its_own_ancestor() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, living, chars) = world(tmp.path());
    invalid(u.set_type_parent(&living, Some(&chars)), "own");
    invalid(u.set_type_parent(&living, Some(&living)), "own");
}

#[test]
fn bad_field_settings_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let mut u = Universe::create(tmp.path(), "T").unwrap();
    let t = u.create_type("Places", None).unwrap();
    let mut bad_key = field("Bad Key", FieldKind::Text);
    bad_key.key = "Bad Key".into();
    invalid(u.apply_type_change(&t.id, &[bad_key], 1), "key");
    let mut pattern = field("code", FieldKind::Text);
    pattern.pattern = Some("([".into());
    invalid(u.apply_type_change(&t.id, &[pattern], 1), "pattern");
    let mut range = field("pop", FieldKind::Number);
    (range.min, range.max) = (Some(10.0), Some(1.0));
    invalid(u.apply_type_change(&t.id, &[range], 1), "min");
    invalid(
        u.apply_type_change(&t.id, &[field("kind", FieldKind::Enum)], 1),
        "option",
    );
    let mut target = field("ruler", FieldKind::Reference);
    target.target_type = Some("nope".into());
    invalid(u.apply_type_change(&t.id, &[target], 1), "target");
}

#[test]
fn a_stale_edit_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut u, _, chars) = world(tmp.path());
    match u.apply_type_change(&chars, &[], 1) {
        Err(CoreError::Stale(_)) => {}
        other => panic!("expected Stale, got {other:?}"),
    }
}

#[test]
fn renaming_a_key_is_previewed_then_updates_every_timeline_assertions_and_indexes() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut u, _, chars) = world(tmp.path());
    let mut renamed = u.type_info(&chars).unwrap().fields;
    renamed[0].key = "rank".into();
    let preview = u.preview_type_change(&chars, &renamed, 2).unwrap();
    assert_eq!(preview.len(), 1);
    assert!(preview[0].description.contains("title") && preview[0].description.contains("rank"));
    assert_eq!(
        preview[0].entries_affected, 3,
        "Ilse in two timelines, and Oren"
    );
    assert_eq!(
        titles(tmp.path(), "title"),
        ["Queen", "Speaker", "Exile"],
        "preview changes nothing"
    );

    let info = u.apply_type_change(&chars, &renamed, 2).unwrap();
    assert_eq!(info.schema_version, 3);
    assert_eq!(titles(tmp.path(), "rank"), ["Queen", "Speaker", "Exile"]);
    assert_eq!(titles(tmp.path(), "title"), ["-", "-", "-"]);
    let key: String = db(tmp.path())
        .query_row("SELECT field_key FROM assertion", [], |r| r.get(0))
        .unwrap();
    assert_eq!(key, "rank");
    assert_eq!(indexes(tmp.path()), ["attr_rank"]);
    let backups = std::fs::read_dir(tmp.path().join("backups"))
        .unwrap()
        .count();
    assert!(backups >= 1, "a backup is made before applying");
}

#[test]
fn renaming_reaches_child_types_and_field_references() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut u, living, _chars) = world(tmp.path());
    let mut lineage = field("lineage", FieldKind::Reference);
    lineage.target_type = None;
    u.apply_type_change(&living, &[lineage.clone()], 1).unwrap();
    db(tmp.path())
        .execute_batch(
            "UPDATE entity_version SET attributes = json_set(attributes, '$.lineage', 'oren') WHERE entity_id = 'ilse';
             INSERT INTO reference(source_kind, source_id, target_id, kind, field_key)
               SELECT 'entity_version', vid, 'oren', 'field', 'lineage' FROM entity_version WHERE entity_id = 'ilse';",
        )
        .unwrap();
    lineage.key = "house".into();
    let preview = u
        .preview_type_change(&living, std::slice::from_ref(&lineage), 2)
        .unwrap();
    assert_eq!(
        preview[0].entries_affected, 2,
        "Ilse's versions in both timelines, via the child type"
    );
    u.apply_type_change(&living, &[lineage], 2).unwrap();
    assert_eq!(titles(tmp.path(), "house"), ["oren", "-", "oren"]);
    let n: i64 = db(tmp.path())
        .query_row(
            "SELECT count(*) FROM reference WHERE field_key = 'house'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 2);
}

#[test]
fn removing_a_field_deletes_its_values_assertions_and_index() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut u, _, chars) = world(tmp.path());
    let preview = u.preview_type_change(&chars, &[], 2).unwrap();
    assert!(preview[0].description.contains("Remove") && preview[0].entries_affected == 3);
    u.apply_type_change(&chars, &[], 2).unwrap();
    assert_eq!(titles(tmp.path(), "title"), ["-", "-", "-"]);
    let n: i64 = db(tmp.path())
        .query_row("SELECT count(*) FROM assertion", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
    assert!(indexes(tmp.path()).is_empty());
}

#[test]
fn unmarking_searchable_drops_the_index() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut u, _, chars) = world(tmp.path());
    let mut f = u.type_info(&chars).unwrap().fields;
    f[0].indexed = false;
    u.apply_type_change(&chars, &f, 2).unwrap();
    assert!(indexes(tmp.path()).is_empty());
}

#[test]
fn the_field_kind_cannot_change_while_values_exist() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut u, _, chars) = world(tmp.path());
    let mut f = u.type_info(&chars).unwrap().fields;
    f[0].kind = FieldKind::Number;
    invalid(u.apply_type_change(&chars, &f, 2), "values");
}

#[test]
fn types_with_entries_or_children_cannot_be_deleted_or_reparented() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, living, chars) = world(tmp.path());
    invalid(u.delete_type(&living), "child");
    invalid(u.delete_type(&chars), "entries");
    invalid(u.set_type_parent(&chars, None), "entries");
    let empty = u.create_type("Empty", None).unwrap();
    u.rename_type(&empty.id, "Spare").unwrap();
    assert_eq!(u.type_info(&empty.id).unwrap().name, "Spare");
    u.delete_type(&empty.id).unwrap();
    assert!(matches!(
        u.type_info(&empty.id),
        Err(CoreError::NotFound(_))
    ));
}

#[test]
fn attributes_are_validated_against_the_effective_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut u, living, chars) = world(tmp.path());
    let mut age = field("age", FieldKind::Number);
    (age.min, age.required) = (Some(0.0), true);
    let mut lifespan = field("lifespan", FieldKind::Date);
    lifespan.required = false;
    u.apply_type_change(&living, &[age, lifespan], 1).unwrap();
    let mut code = field("code", FieldKind::Text);
    code.pattern = Some("[A-Z]{3}".into());
    let mut status = field("status", FieldKind::Enum);
    status.options = vec![sws_core::EnumOption {
        key: "alive".into(),
        label: "Alive".into(),
    }];
    let mut friends = field("friends", FieldKind::ReferenceList);
    (friends.target_type, friends.max) = (Some(chars.clone()), Some(1.0));
    let mut f = u.type_info(&chars).unwrap().fields;
    f.extend([code, status, friends]);
    u.apply_type_change(&chars, &f, 2).unwrap();

    let ok = json!({"age": 30, "title": "Queen", "code": "ABC", "status": "alive", "friends": ["oren"],
                    "lifespan": {"from": {"entered": "year 389", "ticks": 1}, "to": {"entered": "year 438", "ticks": 2}}});
    assert!(u.validate_attributes(&chars, &ok).unwrap().is_empty());

    let bad = json!({"age": -1, "code": "abcd", "status": "dead", "friends": ["oren", "ilse"],
                     "lifespan": {"from": {"ticks": 5}, "to": {"ticks": 2}}});
    let errs: Vec<String> = u
        .validate_attributes(&chars, &bad)
        .unwrap()
        .into_iter()
        .map(|e| e.key)
        .collect();
    for key in ["age", "code", "status", "friends", "lifespan"] {
        assert!(
            errs.contains(&key.to_string()),
            "{key} should be flagged: {errs:?}"
        );
    }
    let missing: Vec<String> = u
        .validate_attributes(&chars, &json!({}))
        .unwrap()
        .into_iter()
        .map(|e| e.key)
        .collect();
    assert_eq!(missing, ["age"], "only the required field is missing");
    let wrong_target = json!({"age": 1, "friends": ["nobody"]});
    assert!(
        u.validate_attributes(&chars, &wrong_target)
            .unwrap()
            .iter()
            .any(|e| e.key == "friends")
    );
}

#[test]
fn the_placeholder_calendar_counts_years_and_days() {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create(tmp.path(), "T").unwrap();
    assert_eq!(u.calendar_year_days().unwrap(), 365);
    u.set_calendar_year_days(400).unwrap();
    assert_eq!(u.calendar_year_days().unwrap(), 400);
    assert!(matches!(
        u.set_calendar_year_days(0),
        Err(CoreError::InvalidType(_))
    ));
    assert_eq!(plain_count_ticks("year 2", 400), Some(800));
    assert_eq!(plain_count_ticks("Year 2 day 10", 400), Some(809));
    assert_eq!(plain_count_ticks("year -1", 400), Some(-400));
    assert_eq!(plain_count_ticks("year 2 day 401", 400), None);
    assert_eq!(plain_count_ticks("sometime", 400), None);
}

#[test]
fn templates_bring_their_searchable_indexes() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("Src");
    let (u, _, _) = world(&src);
    drop(u);
    let copy = Universe::create_in_from(tmp.path(), "Copy", &src).unwrap();
    assert_eq!(indexes(Path::new(&copy.info().path)), ["attr_title"]);
}

// Review findings (#8).

#[test]
fn renaming_onto_a_key_removed_in_the_same_change_keeps_the_renamed_values() {
    let tmp = tempfile::tempdir().unwrap();
    let mut u = Universe::create(tmp.path(), "T").unwrap();
    let t = u.create_type("Places", None).unwrap();
    u.apply_type_change(
        &t.id,
        &[field("a", FieldKind::Text), field("b", FieldKind::Text)],
        1,
    )
    .unwrap();
    db(tmp.path())
        .execute_batch(&format!(
            "INSERT INTO entity(id, type_id) VALUES ('p', '{}');
             INSERT INTO entity_version(entity_id, timeline_id, name, attributes) VALUES ('p', 'canon', 'P', '{{\"a\": \"KEEP\", \"b\": \"old\"}}');
             INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value) VALUES ('l1', 'canon', 'p', 'a', '\"KEEP\"');",
            t.id
        ))
        .unwrap();
    let mut a_as_b = field("a", FieldKind::Text);
    a_as_b.key = "b".into();
    u.apply_type_change(&t.id, &[a_as_b], 2).unwrap();
    assert_eq!(titles(tmp.path(), "b"), ["KEEP"]);
    assert_eq!(titles(tmp.path(), "a"), ["-"]);
    let n: i64 = db(tmp.path())
        .query_row(
            "SELECT count(*) FROM assertion WHERE field_key = 'b'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1, "the renamed assertion survives");
}

#[test]
fn a_damaged_stored_key_never_reaches_sql() {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create(tmp.path(), "T").unwrap();
    let t = u.create_type("Places", None).unwrap();
    db(tmp.path())
        .execute(
            "UPDATE entity_type SET schema_json = ?2 WHERE id = ?1",
            [
                t.id.as_str(),
                r#"{"fields":[{"id":"x","key":"q')","label":"Q","kind":"text"}]}"#,
            ],
        )
        .unwrap();
    match u.preview_type_change(&t.id, &[], 1) {
        Err(CoreError::Db(m)) => assert!(m.contains("damaged"), "{m}"),
        other => panic!("expected a damaged-schema refusal, got {other:?}"),
    }
}

#[test]
fn a_type_whose_child_types_have_entries_cannot_be_reparented() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, living, _chars) = world(tmp.path());
    let other = u.create_type("Other", None).unwrap();
    invalid(u.set_type_parent(&living, Some(&other.id)), "entries");
}
