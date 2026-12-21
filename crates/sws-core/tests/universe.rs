use std::sync::Mutex;

use sws_core::{CoreError, CoreEvent, EventSink, SCHEMA_VERSION, Universe};

const NAME: &str = "Test Universe";

#[derive(Default)]
struct Recorder(Mutex<Vec<CoreEvent>>);
impl EventSink for Recorder {
    fn emit(&self, event: CoreEvent) {
        self.0.lock().unwrap().push(event);
    }
}

#[test]
fn create_then_open_roundtrips() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("u");
    let created = Universe::create(&dir, NAME).unwrap().info();
    assert_eq!(created.name, NAME);
    assert_eq!(created.schema_version, 1);
    assert_eq!(SCHEMA_VERSION, 1);
    assert!(dir.join("assets").is_dir());
    assert_eq!(Universe::open(&dir).unwrap().info(), created);
}

#[test]
fn create_refuses_existing() {
    let tmp = tempfile::tempdir().unwrap();
    let first = Universe::create(tmp.path(), NAME).unwrap().info();
    assert!(matches!(
        Universe::create(tmp.path(), "Other"),
        Err(CoreError::AlreadyExists(_))
    ));
    assert_eq!(Universe::open(tmp.path()).unwrap().info().id, first.id);
}

#[test]
fn open_missing_is_error_and_creates_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(matches!(
        Universe::open(tmp.path()),
        Err(CoreError::NotAUniverse(_))
    ));
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
}

#[test]
fn paths_with_spaces_and_unicode() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("Wörld Bùilding ☆");
    let id = Universe::create(&dir, NAME).unwrap().info().id;
    assert_eq!(Universe::open(&dir).unwrap().info().id, id);
}

#[test]
fn newer_schema_refused() {
    let tmp = tempfile::tempdir().unwrap();
    drop(Universe::create(tmp.path(), NAME).unwrap());
    let db = tmp.path().join("universe.sqlite");
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute(
            "UPDATE universe_meta SET value = '2' WHERE key = 'schema_version'",
            [],
        )
        .unwrap();
    let before = std::fs::metadata(&db).unwrap().modified().unwrap();
    match Universe::open(tmp.path()) {
        Err(CoreError::UnsupportedSchema {
            found: 2,
            supported: 1,
        }) => {}
        other => panic!("expected UnsupportedSchema, got {other:?}"),
    }
    assert_eq!(std::fs::metadata(&db).unwrap().modified().unwrap(), before);
}

#[test]
fn events_are_emitted() {
    let tmp = tempfile::tempdir().unwrap();
    let rec = Recorder::default();
    let info = Universe::create_with(tmp.path(), NAME, &rec)
        .unwrap()
        .info();
    Universe::open_with(tmp.path(), &rec).unwrap();
    let events = rec.0.lock().unwrap();
    assert_eq!(
        *events,
        vec![
            CoreEvent::UniverseOpened(info.clone()),
            CoreEvent::UniverseOpened(info)
        ]
    );
}

#[test]
fn error_serialises_as_kind_and_message() {
    let v = serde_json::to_value(CoreError::NotAUniverse("x".into())).unwrap();
    assert_eq!(v["kind"], "NotAUniverse");
    assert!(!v["message"].as_str().unwrap().is_empty());
}
