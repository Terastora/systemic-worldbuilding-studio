//! Issue #15: looking for problems without changing anything, and trying an upgrade on a copy.

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use sws_core::{CoreError, FieldDef, FieldKind, Picture, SCHEMA_VERSION, Universe};
use sws_core::{try_migration, validate};

fn db(dir: &Path) -> Connection {
    Connection::open(dir.join("universe.sqlite")).unwrap()
}

fn picture() -> Picture {
    let mut png = std::io::Cursor::new(vec![]);
    image::RgbImage::from_pixel(4, 4, image::Rgb([9, 90, 40]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    Picture::read("salt.png", &png.into_inner()).unwrap()
}

/// People with a required motto; Ilse has none. The universe has a picture.
fn world(dir: &Path) -> (String, PathBuf) {
    let mut u = Universe::create(dir, "Vael").unwrap();
    let people = u.create_type("People", None).unwrap();
    let motto = FieldDef {
        id: "f1".into(),
        key: "motto".into(),
        label: "Motto".into(),
        kind: FieldKind::Text,
        required: true,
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
    };
    u.apply_type_change(&people.id, &[motto], people.schema_version)
        .unwrap();
    u.create_entry(&people.id, "canon", "Ilse").unwrap();
    u.set_picture("universe", &picture()).unwrap();
    (people.id, u.picture_file("universe").unwrap())
}

#[test]
fn what_an_author_left_open_is_no_damage() {
    let tmp = tempfile::tempdir().unwrap();
    world(tmp.path());
    let v = validate(tmp.path()).unwrap();
    assert!(v.damage.is_empty(), "{:?}", v.damage);
    assert_eq!((v.entries_checked, v.pictures_checked), (1, 1));
    let [p] = &v.entry_problems[..] else {
        panic!("{:?}", v.entry_problems)
    };
    assert_eq!(
        (p.name.as_str(), p.timeline.as_str(), p.problem.as_str()),
        ("Ilse", "canon", "Motto is required")
    );
}

#[test]
fn a_damaged_and_a_missing_picture_are_found_and_an_unused_one_is_not_looked_for() {
    let tmp = tempfile::tempdir().unwrap();
    let (_, file) = world(tmp.path());
    std::fs::write(&file, b"not the picture").unwrap();
    let damage = validate(tmp.path()).unwrap().damage;
    assert!(
        damage.len() == 1 && damage[0].contains("checksum"),
        "{damage:?}"
    );
    std::fs::remove_file(&file).unwrap();
    let damage = validate(tmp.path()).unwrap().damage;
    assert!(
        damage.len() == 1 && damage[0].contains("assets/"),
        "{damage:?}"
    );
    Universe::open(tmp.path())
        .unwrap()
        .clear_picture("universe")
        .unwrap();
    assert!(validate(tmp.path()).unwrap().damage.is_empty());
}

#[test]
fn records_that_refer_to_nothing_and_unreadable_types_are_found() {
    let tmp = tempfile::tempdir().unwrap();
    let (people, _) = world(tmp.path());
    let c = db(tmp.path());
    c.execute_batch(&format!(
        "PRAGMA foreign_keys = OFF;
         INSERT INTO entity(id, type_id) VALUES ('lost', 'no-such-type');
         INSERT INTO entity_version(entity_id, timeline_id, name) VALUES ('lost', 'canon', 'Lost');
         UPDATE entity_type SET schema_json = '{{\"fields\": 3}}' WHERE id = '{people}';"
    ))
    .unwrap();
    let v = validate(tmp.path()).unwrap();
    assert!(
        v.damage.iter().any(|d| d.contains("missing entity_type")),
        "{:?}",
        v.damage
    );
    assert!(
        v.damage
            .iter()
            .any(|d| d.contains("People") && d.contains("damaged schema")),
        "{:?}",
        v.damage
    );
    assert_eq!(v.entries_checked, 2, "it goes on after a problem");
}

#[test]
fn a_damaged_database_file_is_found() {
    let tmp = tempfile::tempdir().unwrap();
    world(tmp.path());
    // A table's own pages, not the first one, so that the universe can still be named.
    let c = db(tmp.path());
    c.pragma_update(None, "wal_checkpoint", "TRUNCATE").unwrap();
    let page: u32 = c
        .query_row(
            "SELECT rootpage FROM sqlite_master WHERE name = 'entity_version'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let size: u32 = c.query_row("PRAGMA page_size", [], |r| r.get(0)).unwrap();
    drop(c);
    let file = tmp.path().join("universe.sqlite");
    let mut bytes = std::fs::read(&file).unwrap();
    let start = ((page - 1) * size) as usize;
    bytes[start..start + size as usize].fill(0xAB);
    std::fs::write(&file, bytes).unwrap();
    let damage = validate(tmp.path()).unwrap().damage;
    assert!(damage.iter().any(|d| d.contains("page")), "{damage:?}");
}

#[test]
fn nothing_changes_in_the_universe() {
    let tmp = tempfile::tempdir().unwrap();
    world(tmp.path());
    let revisions = || -> i64 {
        db(tmp.path())
            .query_row("SELECT max(seq) FROM revision", [], |r| r.get(0))
            .unwrap()
    };
    let file = || std::fs::read(tmp.path().join("universe.sqlite")).unwrap();
    let before = (revisions(), file());
    validate(tmp.path()).unwrap();
    // The copy has no pictures of its own: these are looked for in the universe.
    let after = try_migration(tmp.path()).unwrap().after;
    assert_eq!((after.pictures_checked, after.damage), (1, vec![]));
    assert!((revisions(), file()) == before);
    assert!(!tmp.path().join("backups").exists());
}

#[test]
fn an_older_universe_is_tried_on_a_copy() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("assets")).unwrap();
    db(tmp.path())
        .execute_batch(&format!(
            "{} INSERT INTO universe_meta(key, value) VALUES ('id', 'old'), ('name', 'Old World'),
               ('schema_version', '1'), ('created_at', '2026-12-21T00:00:00Z');",
            include_str!("../migrations/0001_init.sql")
        ))
        .unwrap();
    assert!(matches!(
        validate(tmp.path()),
        Err(CoreError::NeedsUpgrade { found: 1, .. })
    ));
    let trial = try_migration(tmp.path()).unwrap();
    assert_eq!((trial.from, trial.to), (1, SCHEMA_VERSION));
    assert!(trial.after.damage.is_empty(), "{:?}", trial.after.damage);
    assert_eq!(Universe::peek(tmp.path()).unwrap().schema_version, 1);
    assert!(!tmp.path().join("backups").exists());
}

#[test]
fn a_newer_universe_and_an_empty_folder_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(matches!(
        validate(tmp.path()),
        Err(CoreError::NotAUniverse(_))
    ));
    world(tmp.path());
    db(tmp.path())
        .execute(
            "UPDATE universe_meta SET value = '99' WHERE key = 'schema_version'",
            [],
        )
        .unwrap();
    for refused in [validate(tmp.path()).err(), try_migration(tmp.path()).err()] {
        assert!(
            matches!(
                refused,
                Some(CoreError::UnsupportedSchema { found: 99, .. })
            ),
            "{refused:?}"
        );
    }
}

#[test]
fn every_timeline_is_checked_but_not_what_was_removed_from_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (people, _) = world(tmp.path());
    db(tmp.path())
        .execute_batch(&format!(
            "INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 0);
             INSERT INTO entity(id, type_id) VALUES ('oren', '{people}'), ('gone', '{people}');
             INSERT INTO entity_version(entity_id, timeline_id, name, tombstone) VALUES
               ('oren', 'alt', '', 0), ('gone', 'alt', 'Gone', 1);"
        ))
        .unwrap();
    let v = validate(tmp.path()).unwrap();
    assert_eq!((v.damage, v.entries_checked), (vec![], 2));
    let alt: Vec<_> = v
        .entry_problems
        .iter()
        .filter(|p| p.timeline == "alt")
        .collect();
    let problems: Vec<_> = alt
        .iter()
        .map(|p| (p.id.as_str(), p.problem.as_str()))
        .collect();
    assert_eq!(
        problems,
        [("oren", "Name is required"), ("oren", "Motto is required")]
    );
}

#[test]
fn one_bad_record_does_not_hide_the_others() {
    let tmp = tempfile::tempdir().unwrap();
    let (people, file) = world(tmp.path());
    std::fs::remove_file(file).unwrap();
    let odd = "X".repeat(64);
    db(tmp.path())
        .execute_batch(&format!(
            "UPDATE entity_type SET schema_json = '{{\"fields\": 3}}' WHERE id = '{people}';
             INSERT INTO entity_type(id, key, name, parent_type_id) VALUES ('k1', 'k1', 'K1', '{people}'), ('k2', 'k2', 'K2', '{people}');
             INSERT INTO entity(id, type_id) VALUES ('blob', '{people}'), ('list', '{people}'), ('empty', '{people}');
             INSERT INTO entity_version(entity_id, timeline_id, name, attributes) VALUES
               ('blob', 'canon', CAST(x'C328' AS TEXT), '{{}}'), ('list', 'canon', 'List', '[1, 2]');
             INSERT INTO asset(sha256, ext, filename, bytes, width, height) VALUES ('{odd}', 'png', 'x', 1, 1, 1);
             INSERT INTO picture(owner, sha256) VALUES ('entry:list', '{odd}');"
        ))
        .unwrap();
    let v = validate(tmp.path()).unwrap();
    for part in [
        "entity_version",              // a name with broken text
        "List (list): its values",     // values that aren't fields
        "empty has no content",        // an entry without a version
        "picture's record is damaged", // a picture with an impossible name
        ": file error",                // the missing picture
        "People has a damaged schema", // once, though two types inherit from it
    ] {
        let n = v.damage.iter().filter(|d| d.contains(part)).count();
        assert_eq!(n, 1, "{part}: {:?}", v.damage);
    }
    assert_eq!((v.entries_checked, v.pictures_checked), (3, 2));
}
