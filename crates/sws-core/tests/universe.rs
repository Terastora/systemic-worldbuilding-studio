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
    assert_eq!(created.schema_version, SCHEMA_VERSION);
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
            "UPDATE universe_meta SET value = ?1 WHERE key = 'schema_version'",
            [(SCHEMA_VERSION + 1).to_string()],
        )
        .unwrap();
    let before = std::fs::metadata(&db).unwrap().modified().unwrap();
    match Universe::open(tmp.path()) {
        Err(CoreError::UnsupportedSchema { found, supported })
            if found == SCHEMA_VERSION + 1 && supported == SCHEMA_VERSION => {}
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

// Create inside a chosen parent folder: the universe gets its own subfolder named after it.
#[test]
fn create_in_makes_named_subfolder() {
    let tmp = tempfile::tempdir().unwrap();
    let info = Universe::create_in(tmp.path(), "Vael").unwrap().info();
    let dir = tmp.path().join("Vael");
    assert!(dir.join("universe.sqlite").is_file());
    assert_eq!(info.path, dir.display().to_string());
    assert_eq!(Universe::open(&dir).unwrap().info().id, info.id);
}

#[test]
fn create_in_sanitises_folder_name_but_keeps_exact_name() {
    let tmp = tempfile::tempdir().unwrap();
    let name = r#"Vael: The "First" Age? <draft>/\|*. "#;
    let info = Universe::create_in(tmp.path(), name).unwrap().info();
    assert_eq!(info.name, name.trim());
    assert!(
        tmp.path()
            .join("Vael The First Age draft")
            .join("universe.sqlite")
            .is_file()
    );
}

#[test]
fn create_in_refuses_unusable_names() {
    let tmp = tempfile::tempdir().unwrap();
    for name in ["", "   ", "...", "?*", "CON", "nul", "com1"] {
        assert!(
            matches!(
                Universe::create_in(tmp.path(), name),
                Err(CoreError::InvalidName(_))
            ),
            "{name:?} should be refused"
        );
    }
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
}

#[test]
fn create_in_refuses_existing_universe_and_nonempty_folder() {
    let tmp = tempfile::tempdir().unwrap();
    Universe::create_in(tmp.path(), "Vael").unwrap();
    assert!(matches!(
        Universe::create_in(tmp.path(), "Vael"),
        Err(CoreError::AlreadyExists(_))
    ));
    std::fs::create_dir(tmp.path().join("Notes")).unwrap();
    std::fs::write(tmp.path().join("Notes").join("todo.txt"), "keep me").unwrap();
    assert!(matches!(
        Universe::create_in(tmp.path(), "Notes"),
        Err(CoreError::FolderNotEmpty(_))
    ));
    assert_eq!(
        std::fs::read_dir(tmp.path().join("Notes")).unwrap().count(),
        1
    );
}

#[test]
fn create_in_refuses_a_folder_that_is_itself_a_universe() {
    let tmp = tempfile::tempdir().unwrap();
    let world = tmp.path().join("World");
    Universe::create(&world, "Vena").unwrap();
    assert!(matches!(
        Universe::create_in(&world, "Other"),
        Err(CoreError::InsideUniverse(_))
    ));
    assert!(!world.join("Other").exists());
}

#[test]
fn failed_create_leaves_no_half_universe() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(
        tmp.path().join("assets"),
        "a file, so assets/ cannot be created",
    )
    .unwrap();
    assert!(matches!(
        Universe::create(tmp.path(), NAME),
        Err(CoreError::Io(_))
    ));
    let left: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, vec![std::ffi::OsString::from("assets")]);
}
