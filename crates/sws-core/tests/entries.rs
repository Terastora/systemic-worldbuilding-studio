//! Entries (#9): create, edit (per timeline), aliases, tags, archive, protected deletion.

use std::path::Path;

use rusqlite::Connection;
use sws_core::{CoreError, EntryPatch, FieldDef, FieldKind, Universe};

fn field(key: &str, kind: FieldKind) -> FieldDef {
    FieldDef {
        id: format!("f-{key}"),
        key: key.into(),
        label: key[..1].to_uppercase() + &key[1..],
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

/// Characters (title text, age ≥ 0, house → Factions) and Factions, plus an alternate timeline.
fn world(dir: &Path) -> (Universe, String, String) {
    let mut u = Universe::create(dir, "T").unwrap();
    let factions = u.create_type("Factions", None).unwrap();
    let chars = u.create_type("Characters", None).unwrap();
    let mut age = field("age", FieldKind::Number);
    age.min = Some(0.0);
    let mut house = field("house", FieldKind::Reference);
    house.target_type = Some(factions.id.clone());
    u.apply_type_change(&chars.id, &[field("title", FieldKind::Text), age, house], 1)
        .unwrap();
    db(dir)
        .execute(
            "INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 0)",
            [],
        )
        .unwrap();
    (u, chars.id, factions.id)
}

fn patch() -> EntryPatch {
    EntryPatch::default()
}

#[test]
fn new_entries_get_a_permanent_uuidv7_id() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, _) = world(tmp.path());
    let e = u.create_entry(&chars, "canon", "Ilse").unwrap();
    assert_eq!(e.id.len(), 36);
    assert_eq!(&e.id[14..15], "7", "UUID version 7: {}", e.id);
    assert_eq!(
        (e.name.as_str(), e.canon_status.as_str()),
        ("Ilse", "draft")
    );
    assert!(e.own_version && !e.archived);
    let listed: Vec<String> = u
        .entries("canon", &chars)
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(listed, std::slice::from_ref(&e.id));
    let saved = u
        .update_entry(
            "canon",
            &e.id,
            &EntryPatch {
                name: Some("Ilse Varn".into()),
                ..patch()
            },
        )
        .unwrap();
    assert_eq!(saved.entry.id, e.id, "renaming keeps the id");
    assert!(matches!(
        u.create_entry("nope", "canon", "X"),
        Err(CoreError::NotFound(_))
    ));
}

#[test]
fn edits_are_saved_even_when_a_value_breaks_a_rule() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, _) = world(tmp.path());
    let e = u.create_entry(&chars, "canon", "Ilse").unwrap();
    let saved = u
        .update_entry(
            "canon",
            &e.id,
            &EntryPatch {
                summary: Some("Queen".into()),
                body_md: Some("Rose to power.".into()),
                attributes: Some(r#"{"title": "Queen", "age": -3}"#.into()),
                canon_status: Some("canon".into()),
                ..patch()
            },
        )
        .unwrap();
    assert_eq!(
        saved
            .problems
            .iter()
            .map(|p| p.key.as_str())
            .collect::<Vec<_>>(),
        ["age"]
    );
    let now = u.entry("canon", &e.id).unwrap().unwrap();
    assert_eq!(
        (
            now.summary.as_str(),
            now.body_md.as_str(),
            now.canon_label.as_str()
        ),
        ("Queen", "Rose to power.", "Canon")
    );
    assert!(
        now.attributes.contains("-3"),
        "the invalid value is kept: {}",
        now.attributes
    );
    let empty = u
        .update_entry(
            "canon",
            &e.id,
            &EntryPatch {
                name: Some("  ".into()),
                ..patch()
            },
        )
        .unwrap();
    assert!(
        empty.problems.iter().any(|p| p.key == "name"),
        "an empty name is flagged"
    );
    assert!(matches!(
        u.update_entry(
            "canon",
            &e.id,
            &EntryPatch {
                attributes: Some("{oops".into()),
                ..patch()
            }
        ),
        Err(CoreError::Refused(_))
    ));
}

#[test]
fn dates_set_the_entrys_existence_interval() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, _) = world(tmp.path());
    let e = u.create_entry(&chars, "canon", "Ilse").unwrap();
    let dates =
        r#"{"from": {"entered": "year 389", "lo": 1, "hi": 2}, "to": {"entered": "year 438"}}"#;
    u.update_entry(
        "canon",
        &e.id,
        &EntryPatch {
            dates_meta: Some(dates.into()),
            ..patch()
        },
    )
    .unwrap();
    let (lo, hi): (i64, i64) = db(tmp.path())
        .query_row(
            "SELECT exists_from_lo, exists_to_hi FROM entity_version",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    // To the last second of year 438. The bounds that were sent don't count.
    assert_eq!((lo, hi), (141_985 * 86_400, 439 * 365 * 86_400 - 1));
    assert!(
        u.entry("canon", &e.id)
            .unwrap()
            .unwrap()
            .dates_meta
            .contains("year 389")
    );
}

#[test]
fn an_edit_in_an_alternate_timeline_makes_its_own_version_and_leaves_canon_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, _) = world(tmp.path());
    let e = u.create_entry(&chars, "canon", "Ilse").unwrap();
    u.update_entry(
        "canon",
        &e.id,
        &EntryPatch {
            summary: Some("Queen".into()),
            ..patch()
        },
    )
    .unwrap();
    assert!(
        !u.entry("alt", &e.id).unwrap().unwrap().own_version,
        "alt inherits canon"
    );
    let saved = u
        .update_entry(
            "alt",
            &e.id,
            &EntryPatch {
                name: Some("Ilse the Exile".into()),
                ..patch()
            },
        )
        .unwrap();
    assert!(saved.entry.own_version);
    assert_eq!(saved.entry.summary, "Queen", "copied from what alt showed");
    u.update_entry(
        "alt",
        &e.id,
        &EntryPatch {
            summary: Some("Exile".into()),
            ..patch()
        },
    )
    .unwrap();
    assert_eq!(u.entry("canon", &e.id).unwrap().unwrap().name, "Ilse");
    assert_eq!(u.entry("alt", &e.id).unwrap().unwrap().summary, "Exile");
    let versions: i64 = db(tmp.path())
        .query_row("SELECT count(*) FROM entity_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(versions, 2);
}

#[test]
fn an_entry_missing_from_a_timeline_cannot_be_edited_there() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, _) = world(tmp.path());
    let e = u.create_entry(&chars, "alt", "Only in alt").unwrap();
    assert!(u.entry("canon", &e.id).unwrap().is_none());
    assert!(matches!(
        u.update_entry(
            "canon",
            &e.id,
            &EntryPatch {
                name: Some("x".into()),
                ..patch()
            }
        ),
        Err(CoreError::NotFound(_))
    ));
}

#[test]
fn renaming_keeps_links_and_field_references_follow_the_values() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, factions) = world(tmp.path());
    let varn = u.create_entry(&factions, "canon", "House Varn").unwrap();
    let holt = u.create_entry(&factions, "canon", "House Holt").unwrap();
    let ilse = u.create_entry(&chars, "canon", "Ilse").unwrap();
    let link = |to: &str| EntryPatch {
        attributes: Some(format!(r#"{{"house": "{to}"}}"#)),
        ..patch()
    };
    u.update_entry("canon", &ilse.id, &link(&varn.id)).unwrap();
    u.update_entry(
        "canon",
        &varn.id,
        &EntryPatch {
            name: Some("The Varn Dynasty".into()),
            ..patch()
        },
    )
    .unwrap();
    let varn_now = u.entry("canon", &varn.id).unwrap().unwrap();
    assert_eq!(
        varn_now
            .linked_from
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["Ilse"]
    );
    assert!(
        u.entry("canon", &ilse.id)
            .unwrap()
            .unwrap()
            .attributes
            .contains(&varn.id)
    );
    u.update_entry("canon", &ilse.id, &link(&holt.id)).unwrap();
    let targets: Vec<String> = {
        let c = db(tmp.path());
        let mut s = c
            .prepare("SELECT target_id FROM reference WHERE kind = 'field' AND field_key = 'house'")
            .unwrap();
        s.query_map([], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    assert_eq!(
        targets,
        std::slice::from_ref(&holt.id),
        "the old field reference is replaced"
    );
    assert!(
        u.entry("canon", &varn.id)
            .unwrap()
            .unwrap()
            .linked_from
            .is_empty()
    );
}

#[test]
fn aliases_and_tags_are_kept_and_searchable() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, _) = world(tmp.path());
    let ilse = u.create_entry(&chars, "canon", "Ilse").unwrap();
    let oren = u.create_entry(&chars, "canon", "Oren").unwrap();
    u.set_aliases(
        &ilse.id,
        &["The Salt Queen".into(), " ".into(), "The Salt Queen".into()],
    )
    .unwrap();
    u.set_tags(&ilse.id, &["royalty".into(), "saltmarch".into()])
        .unwrap();
    u.set_tags(&oren.id, &["royalty".into()]).unwrap();
    let e = u.entry("canon", &ilse.id).unwrap().unwrap();
    assert_eq!(e.aliases, ["The Salt Queen"]);
    assert_eq!(e.tags, ["royalty", "saltmarch"]);
    let hit: String = db(tmp.path())
        .query_row(
            "SELECT v.entity_id FROM entity_fts f JOIN entity_version v ON v.vid = f.rowid WHERE entity_fts MATCH 'salt queen'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(hit, ilse.id);
    let tags: i64 = db(tmp.path())
        .query_row("SELECT count(*) FROM tag", [], |r| r.get(0))
        .unwrap();
    assert_eq!(tags, 2, "a tag is created once");
    u.set_tags(&ilse.id, &[]).unwrap();
    assert!(u.entry("canon", &ilse.id).unwrap().unwrap().tags.is_empty());
    let summaries = u.entries("canon", &chars).unwrap();
    assert_eq!(
        summaries.iter().find(|s| s.id == ilse.id).unwrap().aliases,
        ["The Salt Queen"],
        "aliases reach the sidebar filter"
    );
}

#[test]
fn archiving_hides_an_entry_until_it_is_restored() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, _) = world(tmp.path());
    let e = u.create_entry(&chars, "canon", "Ilse").unwrap();
    u.archive_entry(&e.id).unwrap();
    assert!(u.entries("canon", &chars).unwrap().is_empty());
    assert_eq!(
        u.categories("canon")
            .unwrap()
            .iter()
            .find(|c| c.type_id == chars)
            .unwrap()
            .count,
        0
    );
    assert_eq!(u.archived_entries("canon", &chars).unwrap().len(), 1);
    assert!(
        u.entry("canon", &e.id).unwrap().unwrap().archived,
        "still opens, marked archived"
    );
    u.restore_entry(&e.id).unwrap();
    assert_eq!(u.entries("canon", &chars).unwrap().len(), 1);
    assert!(u.archived_entries("canon", &chars).unwrap().is_empty());
}

#[test]
fn a_referenced_entry_cannot_be_deleted_and_its_referrers_are_listed() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, factions) = world(tmp.path());
    let varn = u.create_entry(&factions, "canon", "House Varn").unwrap();
    let ilse = u.create_entry(&chars, "canon", "Ilse").unwrap();
    u.update_entry(
        "canon",
        &ilse.id,
        &EntryPatch {
            attributes: Some(format!(r#"{{"house": "{}"}}"#, varn.id)),
            ..patch()
        },
    )
    .unwrap();
    assert!(
        matches!(u.delete_entry(&varn.id), Err(CoreError::Refused(_))),
        "only archived entries can be deleted"
    );
    u.archive_entry(&varn.id).unwrap();
    let out = u.delete_entry(&varn.id).unwrap();
    assert!(!out.deleted);
    assert_eq!(out.referrers.len(), 1);
    assert_eq!(
        (
            out.referrers[0].name.as_str(),
            out.referrers[0].via.as_str()
        ),
        ("Ilse", "field house")
    );
    assert!(
        u.entry("canon", &varn.id).unwrap().is_some(),
        "nothing was deleted"
    );

    u.update_entry(
        "canon",
        &ilse.id,
        &EntryPatch {
            attributes: Some("{}".into()),
            ..patch()
        },
    )
    .unwrap();
    assert!(u.delete_entry(&varn.id).unwrap().deleted);
    assert!(u.entry("canon", &varn.id).unwrap().is_none());
}

#[test]
fn relationships_also_block_deletion() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, _) = world(tmp.path());
    let ilse = u.create_entry(&chars, "canon", "Ilse").unwrap();
    let oren = u.create_entry(&chars, "canon", "Oren").unwrap();
    db(tmp.path())
        .execute_batch(&format!(
            "PRAGMA foreign_keys = ON;
             INSERT INTO relationship_type(id, key, forward_label, inverse_label) VALUES ('rt', 'mentor', 'mentors', 'mentored by');
             INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id) VALUES ('r1', 'canon', 'rt', '{}', '{}');",
            oren.id, ilse.id
        ))
        .unwrap();
    u.archive_entry(&ilse.id).unwrap();
    let out = u.delete_entry(&ilse.id).unwrap();
    assert!(!out.deleted);
    assert_eq!(
        (
            out.referrers[0].name.as_str(),
            out.referrers[0].via.as_str()
        ),
        ("Oren", "relationship mentors")
    );
}

#[test]
fn deleting_removes_versions_aliases_tags_and_outgoing_links() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, factions) = world(tmp.path());
    let varn = u.create_entry(&factions, "canon", "House Varn").unwrap();
    let ilse = u.create_entry(&chars, "canon", "Ilse").unwrap();
    u.update_entry(
        "canon",
        &ilse.id,
        &EntryPatch {
            attributes: Some(format!(r#"{{"house": "{}"}}"#, varn.id)),
            ..patch()
        },
    )
    .unwrap();
    u.update_entry(
        "alt",
        &ilse.id,
        &EntryPatch {
            summary: Some("alt".into()),
            ..patch()
        },
    )
    .unwrap();
    u.set_aliases(&ilse.id, &["Salt Queen".into()]).unwrap();
    u.set_tags(&ilse.id, &["royalty".into()]).unwrap();
    u.archive_entry(&ilse.id).unwrap();
    assert!(u.delete_entry(&ilse.id).unwrap().deleted);
    let c = db(tmp.path());
    for (table, n) in [
        ("entity_version", 1),
        ("entity_alias", 0),
        ("entity_tag", 0),
        ("reference", 0),
    ] {
        let got: i64 = c
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(got, n, "{table}");
    }
    let history: i64 = c
        .query_row(
            "SELECT count(*) FROM revision WHERE record_kind = 'entity' AND op = 'delete'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(history, 1, "the revision log keeps the deleted row");
}

#[test]
fn canon_statuses_are_listed_in_order() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, _, _) = world(tmp.path());
    let keys: Vec<String> = u
        .canon_statuses()
        .unwrap()
        .into_iter()
        .map(|s| s.key)
        .collect();
    assert_eq!(
        keys,
        [
            "draft",
            "proposed",
            "canon",
            "disputed",
            "non_canon",
            "superseded"
        ]
    );
}

#[test]
fn link_targets_are_the_target_type_and_its_child_types() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, factions) = world(tmp.path());
    let houses = u.create_type("Houses", Some(&factions)).unwrap();
    let guild = u.create_entry(&factions, "canon", "Salt Guild").unwrap();
    let varn = u.create_entry(&houses.id, "canon", "House Varn").unwrap();
    let ilse = u.create_entry(&chars, "canon", "Ilse").unwrap();
    let gone = u.create_entry(&factions, "canon", "Gone").unwrap();
    u.archive_entry(&gone.id).unwrap();
    let ids = |t: Option<&str>| -> Vec<String> {
        u.link_targets("canon", t)
            .unwrap()
            .into_iter()
            .map(|s| s.id)
            .collect()
    };
    assert_eq!(
        ids(Some(&factions)),
        [varn.id.clone(), guild.id.clone()],
        "sorted by name, archived left out"
    );
    assert_eq!(ids(None).len(), 3);
    assert!(ids(None).contains(&ilse.id));
}

#[test]
fn links_from_an_entry_to_itself_do_not_block_its_deletion() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, _) = world(tmp.path());
    let ilse = u.create_entry(&chars, "canon", "Ilse").unwrap();
    db(tmp.path())
        .execute_batch(&format!(
            "PRAGMA foreign_keys = ON;
             INSERT INTO relationship_type(id, key, forward_label, inverse_label) VALUES ('rt', 'mirror', 'mirrors', 'mirrored by');
             INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id) VALUES ('r1', 'canon', 'rt', '{0}', '{0}');
             UPDATE entity SET superseded_by = '{0}' WHERE id = '{0}';",
            ilse.id
        ))
        .unwrap();
    u.archive_entry(&ilse.id).unwrap();
    let out = u.delete_entry(&ilse.id).unwrap();
    assert!(out.deleted, "{:?}", out.referrers);
}

#[test]
fn a_reference_from_a_missing_version_is_listed_not_a_raw_error() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, _) = world(tmp.path());
    let ilse = u.create_entry(&chars, "canon", "Ilse").unwrap();
    db(tmp.path())
        .execute(
            "INSERT INTO reference(source_kind, source_id, target_id, kind) VALUES ('entity_version', '999999', ?1, 'body_link')",
            [&ilse.id],
        )
        .unwrap();
    u.archive_entry(&ilse.id).unwrap();
    let out = u.delete_entry(&ilse.id).unwrap();
    assert!(!out.deleted);
    assert_eq!(out.referrers[0].via, "link in the text");
}

#[test]
fn a_date_that_cannot_be_read_is_kept_and_flagged() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, chars, _) = world(tmp.path());
    let e = u.create_entry(&chars, "canon", "Ilse").unwrap();
    let dates = r#"{"from": {"entered": "year 412 da"}}"#;
    let saved = u
        .update_entry(
            "canon",
            &e.id,
            &EntryPatch {
                dates_meta: Some(dates.into()),
                ..patch()
            },
        )
        .unwrap();
    assert!(
        saved.entry.dates_meta.contains("year 412 da"),
        "kept: {}",
        saved.entry.dates_meta
    );
    assert!(
        saved.problems.iter().any(|p| p.key == "dates"),
        "{:?}",
        saved.problems
    );
}
