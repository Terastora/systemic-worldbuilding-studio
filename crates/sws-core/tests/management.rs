//! Issue #7: duplicate, create from template, archive, close, read-only peek, and isolation.

use std::path::Path;

use rusqlite::Connection;
use sws_core::{CoreEvent, EventSink, Universe};

fn db(dir: &Path) -> Connection {
    Connection::open(dir.join("universe.sqlite")).unwrap()
}

fn count(dir: &Path, sql: &str) -> i64 {
    db(dir).query_row(sql, [], |r| r.get(0)).unwrap()
}

/// A universe with structure (types, a custom status) and content (an entity, an asset).
fn populated(parent: &Path, name: &str) -> Universe {
    let u = Universe::create_in(parent, name).unwrap();
    let dir = Path::new(&u.info().path).to_path_buf();
    db(&dir)
        .execute_batch(
            "PRAGMA foreign_keys = ON;
             INSERT INTO entity_type(id, key, name) VALUES ('t-person', 'person', 'Person');
             INSERT INTO entity_type(id, key, name, parent_type_id) VALUES ('t-ruler', 'ruler', 'Ruler', 't-person');
             -- a parent stored after its child, so copying in storage order needs deferred FK checks
             INSERT INTO entity_type(id, key, name) VALUES ('t-being', 'being', 'Being');
             UPDATE entity_type SET parent_type_id = 't-being' WHERE id = 't-person';
             INSERT INTO relationship_type(id, key, forward_label, inverse_label) VALUES ('rt-rules', 'rules', 'rules', 'ruled by');
             INSERT INTO canon_status(key, label, counts_as_fact) VALUES ('apocryphal', 'Apocryphal', 0);
             UPDATE canon_status SET label = 'Accepted' WHERE key = 'canon';
             INSERT INTO entity(id, type_id) VALUES ('e-ilse', 't-ruler');
             INSERT INTO entity_version(entity_id, timeline_id, name) VALUES ('e-ilse', 'canon', 'Ilse');",
        )
        .unwrap();
    std::fs::write(dir.join("assets").join("map.png"), b"not really a png").unwrap();
    u
}

#[test]
fn duplicate_is_an_independent_copy_with_a_new_id() {
    let tmp = tempfile::tempdir().unwrap();
    let a = populated(tmp.path(), "Vael");
    let copy = a.duplicate().unwrap().info();
    let (a_dir, c_dir) = (
        Path::new(&a.info().path).to_path_buf(),
        Path::new(&copy.path).to_path_buf(),
    );
    assert_eq!(c_dir, tmp.path().join("Vael (copy)"));
    assert_eq!(copy.name, "Vael (copy)");
    assert_ne!(copy.id, a.info().id);
    assert_eq!(
        count(&c_dir, "SELECT count(*) FROM entity WHERE id = 'e-ilse'"),
        1,
        "entity ids preserved"
    );
    assert_eq!(
        std::fs::read(c_dir.join("assets/map.png")).unwrap(),
        b"not really a png"
    );
    assert!(!c_dir.join("backups").exists());

    // Isolation both ways.
    db(&c_dir)
        .execute("UPDATE entity_version SET name = 'Ilse II'", [])
        .unwrap();
    assert_eq!(
        count(
            &a_dir,
            "SELECT count(*) FROM entity_version WHERE name = 'Ilse'"
        ),
        1
    );
    db(&a_dir)
        .execute("DELETE FROM entity_version", [])
        .unwrap();
    assert_eq!(count(&c_dir, "SELECT count(*) FROM entity_version"), 1);

    // A second duplicate gets the next free name.
    assert_eq!(a.duplicate().unwrap().info().name, "Vael (copy 2)");
}

#[test]
fn template_copies_structure_not_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let a = populated(tmp.path(), "Vael");
    let t = Universe::create_in_from(tmp.path(), "Second Age", Path::new(&a.info().path))
        .unwrap()
        .info();
    let dir = Path::new(&t.path).to_path_buf();
    assert_ne!(t.id, a.info().id);
    assert_eq!(count(&dir, "SELECT count(*) FROM entity_type"), 3);
    assert_eq!(
        count(
            &dir,
            "SELECT count(*) FROM entity_type WHERE parent_type_id = 't-being'"
        ),
        1
    );
    // Built-in statuses are merged, not deleted and re-inserted: history shows one insert each.
    assert_eq!(
        count(
            &dir,
            "SELECT count(*) FROM revision WHERE record_kind = 'canon_status' AND record_key = 'draft'"
        ),
        1
    );
    assert_eq!(
        count(
            &dir,
            "SELECT count(*) FROM entity_type WHERE parent_type_id = 't-person'"
        ),
        1
    );
    assert_eq!(count(&dir, "SELECT count(*) FROM relationship_type"), 1);
    assert_eq!(
        count(
            &dir,
            "SELECT count(*) FROM canon_status WHERE key = 'apocryphal'"
        ),
        1
    );
    assert_eq!(
        count(
            &dir,
            "SELECT count(*) FROM canon_status WHERE key = 'canon' AND label = 'Accepted'"
        ),
        1
    );
    assert_eq!(
        count(&dir, "SELECT count(*) FROM entity")
            + count(&dir, "SELECT count(*) FROM entity_version"),
        0
    );
    assert_eq!(std::fs::read_dir(dir.join("assets")).unwrap().count(), 0);
    // Changing the template later does not touch the child.
    db(Path::new(&a.info().path))
        .execute("DELETE FROM relationship_type", [])
        .unwrap();
    assert_eq!(count(&dir, "SELECT count(*) FROM relationship_type"), 1);
}

#[test]
fn template_that_is_not_a_universe_leaves_nothing_behind() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(Universe::create_in_from(tmp.path(), "Orphan", &tmp.path().join("nowhere")).is_err());
    assert!(!tmp.path().join("Orphan").exists());
}

#[test]
fn archive_is_a_flag_in_the_universe_and_deletes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut a = populated(tmp.path(), "Vael");
    let dir = Path::new(&a.info().path).to_path_buf();
    assert!(!a.info().archived);
    a.set_archived(true).unwrap();
    assert!(a.info().archived);
    drop(a);
    assert!(Universe::peek(&dir).unwrap().archived);
    assert_eq!(count(&dir, "SELECT count(*) FROM entity"), 1);
    let mut again = Universe::open(&dir).unwrap();
    assert!(again.info().archived);
    again.set_archived(false).unwrap();
    assert!(!Universe::peek(&dir).unwrap().archived);
}

#[test]
fn peek_reads_without_writing_or_migrating() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("Old");
    std::fs::create_dir_all(&dir).unwrap();
    let conn = db(&dir);
    conn.execute_batch(
        "CREATE TABLE universe_meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
         INSERT INTO universe_meta VALUES ('id', 'x'), ('name', 'Old World'), ('schema_version', '1'),
           ('created_at', '2026-12-21T00:00:00Z');",
    )
    .unwrap();
    drop(conn);
    let info = Universe::peek(&dir).unwrap();
    assert_eq!(
        (info.name.as_str(), info.schema_version, info.archived),
        ("Old World", 1, false)
    );
    assert!(!dir.join("backups").exists(), "peek must not migrate");
    assert!(Universe::peek(&tmp.path().join("missing")).is_err());
}

#[derive(Default)]
struct Recorder(std::sync::Mutex<Vec<CoreEvent>>);
impl EventSink for Recorder {
    fn emit(&self, e: CoreEvent) {
        self.0.lock().unwrap().push(e);
    }
}

#[test]
fn close_reports_which_universe_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let a = Universe::create(tmp.path(), "Vael").unwrap();
    let id = a.info().id;
    let sink = Recorder::default();
    a.close(&sink);
    assert_eq!(
        *sink.0.lock().unwrap(),
        vec![CoreEvent::UniverseClosed { id }]
    );
}

#[test]
fn a_newer_template_is_refused_as_newer() {
    let tmp = tempfile::tempdir().unwrap();
    let a = Universe::create_in(tmp.path(), "Future").unwrap().info();
    db(Path::new(&a.path))
        .execute(
            "UPDATE universe_meta SET value = '999' WHERE key = 'schema_version'",
            [],
        )
        .unwrap();
    match Universe::create_in_from(tmp.path(), "Child", Path::new(&a.path)) {
        Err(sws_core::CoreError::UnsupportedSchema { found: 999, .. }) => {}
        other => panic!("expected UnsupportedSchema, got {other:?}"),
    }
}
