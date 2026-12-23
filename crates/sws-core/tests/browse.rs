//! App shell (direction C): read-only workspace queries, resolved in the chosen timeline.

use std::path::Path;

use rusqlite::Connection;
use sws_core::{CoreError, Session, Universe};

fn world(dir: &Path) -> Universe {
    let u = Universe::create(dir, "Vael").unwrap();
    Connection::open(dir.join("universe.sqlite"))
        .unwrap()
        .execute_batch(
            "PRAGMA foreign_keys = ON;
             INSERT INTO entity_type(id, key, name) VALUES ('person', 'person', 'Characters'), ('place', 'place', 'Places'),
               ('faction', 'faction', 'Factions');
             INSERT INTO entity(id, type_id) VALUES ('ilse', 'person'), ('oren', 'person'), ('gone', 'person'),
               ('salt', 'place');
             UPDATE entity SET archived_at = '2026-12-22T00:00:00Z' WHERE id = 'gone';
             INSERT INTO entity_version(entity_id, timeline_id, name, summary, body_md, attributes, canon_status, dates_meta)
               VALUES ('ilse', 'canon', 'Ilse Varn', 'Queen of Saltmarch', 'Rose to power after the Drowned Year.',
                       '{\"title\": \"Queen\"}', 'canon', '{\"from\": {\"entered\": \"389 AF\"}}'),
                      ('oren', 'canon', 'oren the Elder', '', '', '{}', 'draft', '{}'),
                      ('gone', 'canon', 'Archived Person', '', '', '{}', 'draft', '{}'),
                      ('salt', 'canon', 'Saltmarch', 'A drowned kingdom', '', '{}', 'canon', '{}');
             INSERT INTO reference(source_kind, source_id, target_id, kind)
               SELECT 'entity_version', vid, 'ilse', 'body_link' FROM entity_version WHERE entity_id = 'salt';
             INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Ilse never rules', 'alternate', 'canon', 0);
             INSERT INTO entity_version(entity_id, timeline_id, name, tombstone) VALUES ('ilse', 'alt', 'Ilse Varn', 1);",
        )
        .unwrap();
    u
}

#[test]
fn categories_count_visible_entries_per_timeline() {
    let tmp = tempfile::tempdir().unwrap();
    let u = world(tmp.path());
    let counts = |tl: &str| -> Vec<(String, u32)> {
        u.categories(tl)
            .unwrap()
            .into_iter()
            .map(|c| (c.name, c.count))
            .collect()
    };
    let canon = [
        ("Characters".to_string(), 2),
        ("Factions".into(), 0),
        ("Places".into(), 1),
    ];
    assert_eq!(
        counts("canon"),
        canon,
        "sorted by name; archived entries not counted"
    );
    assert_eq!(
        counts("alt")[0],
        ("Characters".to_string(), 1),
        "Ilse is tombstoned in alt"
    );
}

#[test]
fn entries_are_sorted_case_insensitively_and_resolved() {
    let tmp = tempfile::tempdir().unwrap();
    let u = world(tmp.path());
    let names = |tl: &str| -> Vec<String> {
        u.entries(tl, "person")
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect()
    };
    assert_eq!(names("canon"), ["Ilse Varn", "oren the Elder"]);
    assert_eq!(names("alt"), ["oren the Elder"]);
}

#[test]
fn an_entry_carries_type_status_attributes_dates_and_backlinks() {
    let tmp = tempfile::tempdir().unwrap();
    let u = world(tmp.path());
    let e = u.entry("canon", "ilse").unwrap().expect("visible in canon");
    assert_eq!(
        (
            e.name.as_str(),
            e.type_name.as_str(),
            e.canon_label.as_str()
        ),
        ("Ilse Varn", "Characters", "Canon")
    );
    assert_eq!(e.summary, "Queen of Saltmarch");
    let attrs: serde_json::Value = serde_json::from_str(&e.attributes).unwrap();
    assert_eq!(attrs["title"], "Queen");
    let dates: serde_json::Value = serde_json::from_str(&e.dates_meta).unwrap();
    assert_eq!(dates["from"]["entered"], "389 AF");
    let linked: Vec<&str> = e.linked_from.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(linked, ["Saltmarch"]);
    assert!(
        u.entry("alt", "ilse").unwrap().is_none(),
        "tombstoned in alt"
    );
}

#[test]
fn timelines_are_listed_canon_first() {
    let tmp = tempfile::tempdir().unwrap();
    let u = world(tmp.path());
    let t: Vec<(String, String)> = u
        .timelines()
        .unwrap()
        .into_iter()
        .map(|t| (t.id, t.name))
        .collect();
    assert_eq!(
        t,
        [
            ("canon".to_string(), "Canon".to_string()),
            ("alt".into(), "Ilse never rules".into())
        ]
    );
}

#[test]
fn workspace_queries_need_an_open_universe() {
    let tmp = tempfile::tempdir().unwrap();
    let s = Session::new(tmp.path().join("recent.json"));
    match s.with_current(|u| u.timelines()) {
        Err(CoreError::NoUniverseOpen) => {}
        other => panic!("expected NoUniverseOpen, got {other:?}"),
    }
}

#[test]
fn backlinks_come_only_from_the_version_resolved_in_the_timeline() {
    let tmp = tempfile::tempdir().unwrap();
    let u = world(tmp.path());
    // Alt overrides Saltmarch with a version that does not link to Oren; Oren is linked only from that alt version.
    Connection::open(tmp.path().join("universe.sqlite"))
        .unwrap()
        .execute_batch(
            "INSERT INTO entity_version(entity_id, timeline_id, name) VALUES ('salt', 'alt', 'Saltmarch');
             INSERT INTO reference(source_kind, source_id, target_id, kind)
               SELECT 'entity_version', vid, 'oren', 'body_link' FROM entity_version
               WHERE entity_id = 'salt' AND timeline_id = 'alt';",
        )
        .unwrap();
    let linked = |tl: &str, id: &str| -> Vec<String> {
        u.entry(tl, id)
            .unwrap()
            .unwrap()
            .linked_from
            .into_iter()
            .map(|l| l.name)
            .collect()
    };
    assert!(
        linked("canon", "oren").is_empty(),
        "the alt link must not show in canon"
    );
    assert_eq!(linked("alt", "oren"), ["Saltmarch"]);
}

#[test]
fn categories_say_which_type_they_are_a_kind_of() {
    let tmp = tempfile::tempdir().unwrap();
    let u = world(tmp.path());
    let noble = u.create_type("Noble", Some("person")).unwrap().id;
    let parent = |id: &str| {
        let all = u.categories("canon").unwrap();
        all.into_iter()
            .find(|c| c.type_id == id)
            .unwrap()
            .parent_type_id
    };
    assert_eq!(parent(&noble).as_deref(), Some("person"));
    assert_eq!(parent("person"), None);
}
