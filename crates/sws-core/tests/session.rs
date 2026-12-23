//! Issue #7 review: the app's session logic (open, switch, list, actions from the list) lives in core so it
//! is tested; the Tauri layer only passes arguments through.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::Connection;
use sws_core::{CoreError, CoreEvent, EventSink, Session, Universe};

#[derive(Default)]
struct Recorder(Mutex<Vec<String>>);
impl EventSink for Recorder {
    fn emit(&self, e: CoreEvent) {
        let line = match e {
            CoreEvent::UniverseOpened(i) => format!("opened {}", i.name),
            CoreEvent::UniverseClosed { id } => format!("closed {id}"),
            CoreEvent::EntryFilesChanged => return,
        };
        self.0.lock().unwrap().push(line);
    }
}

fn setup() -> (tempfile::TempDir, Session) {
    let tmp = tempfile::tempdir().unwrap();
    let session = Session::new(tmp.path().join("config").join("recent.json"));
    (tmp, session)
}

fn path(info: &sws_core::UniverseInfo) -> PathBuf {
    PathBuf::from(&info.path)
}

#[test]
fn work_begun_in_one_universe_does_not_end_in_another() {
    let (tmp, mut s) = setup();
    let sink = Recorder::default();
    let a = s.create(tmp.path(), "Ash", None, &sink).unwrap();
    // It has the same ids, so an entry of the one is found in the other.
    let copy = s.duplicate(&path(&a)).unwrap();
    let before = s.current();
    assert!(s.still_open(before.clone()).is_ok());
    s.open(&path(&copy), &sink).unwrap();
    let refused = s.still_open(before.clone());
    assert!(matches!(refused, Err(CoreError::Refused(_))));
    s.close(&sink);
    assert!(s.still_open(before.clone()).is_err());
    s.open(&path(&a), &sink).unwrap();
    assert!(s.still_open(before).is_ok());
}

#[test]
fn switching_opens_the_next_then_closes_and_releases_the_previous() {
    let (tmp, mut s) = setup();
    let sink = Recorder::default();
    let a = Universe::create_in(tmp.path(), "Ash").unwrap().info();
    let b = Universe::create_in(tmp.path(), "Brine").unwrap().info();
    s.open(&path(&a), &sink).unwrap();
    s.open(&path(&b), &sink).unwrap();
    assert_eq!(
        *sink.0.lock().unwrap(),
        ["opened Ash", "opened Brine", &format!("closed {}", a.id)]
    );
    assert_eq!(s.current().unwrap().id, b.id);
    // On Windows an open database file blocks renaming its folder: this proves Ash was released.
    std::fs::rename(path(&a), tmp.path().join("Ash moved")).unwrap();
    let names: Vec<String> = s
        .list(false)
        .iter()
        .filter_map(|u| u.info.as_ref().map(|i| i.name.clone()))
        .collect();
    assert_eq!(
        names,
        ["Brine"],
        "newest first; the moved folder is listed as unavailable"
    );
}

#[test]
fn reopening_the_open_universe_keeps_it_open() {
    let (tmp, mut s) = setup();
    let sink = Recorder::default();
    let a = Universe::create_in(tmp.path(), "Ash").unwrap().info();
    s.open(&path(&a), &sink).unwrap();
    s.open(&path(&a), &sink).unwrap();
    assert_eq!(*sink.0.lock().unwrap(), ["opened Ash", "opened Ash"]);
    assert!(s.current().is_some());
}

#[test]
fn a_damaged_recent_list_is_set_aside_not_fatal() {
    let (tmp, mut s) = setup();
    let file = tmp.path().join("config").join("recent.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "{ truncated").unwrap();
    assert!(s.list(false).is_empty());
    let a = s
        .create(tmp.path(), "Ash", None, &Recorder::default())
        .unwrap();
    assert_eq!(s.list(false).len(), 1, "create succeeded and is listed");
    assert_eq!(a.name, "Ash");
    assert_eq!(
        std::fs::read_to_string(file.with_extension("json.damaged")).unwrap(),
        "{ truncated"
    );
}

#[test]
fn actions_on_the_open_universe_use_its_handle() {
    let (tmp, mut s) = setup();
    let a = s
        .create(tmp.path(), "Ash", None, &Recorder::default())
        .unwrap();
    s.set_archived(&path(&a), true).unwrap();
    assert!(s.current().unwrap().archived);
    let copy = s.duplicate(&path(&a)).unwrap();
    assert_eq!(copy.name, "Ash (copy)");
    assert_eq!(s.current().unwrap().id, a.id, "duplicating does not switch");
    assert_eq!(s.list(true).len(), 2);
}

#[test]
fn create_from_a_template_opens_and_lists_it() {
    let (tmp, mut s) = setup();
    let sink = Recorder::default();
    let a = s.create(tmp.path(), "Ash", None, &sink).unwrap();
    let b = s
        .create(tmp.path(), "Brine", Some(&path(&a)), &sink)
        .unwrap();
    assert_eq!(s.current().unwrap().id, b.id);
    assert_eq!(
        sink.0.lock().unwrap().last().unwrap(),
        &format!("closed {}", a.id)
    );
}

/// A universe as the walking-skeleton build wrote it (schema version 1).
fn v1(dir: &Path) {
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    Connection::open(dir.join("universe.sqlite"))
        .unwrap()
        .execute_batch(
            "CREATE TABLE universe_meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
             INSERT INTO universe_meta VALUES ('id', 'old'), ('name', 'Old'), ('schema_version', '1'),
               ('created_at', '2026-12-21T00:00:00Z');",
        )
        .unwrap();
}

#[test]
fn list_actions_refuse_an_older_universe_instead_of_upgrading_it() {
    let (tmp, mut s) = setup();
    let old = tmp.path().join("Old");
    v1(&old);
    for result in [
        s.set_archived(&old, true).map(|_| ()),
        s.duplicate(&old).map(|_| ()),
    ] {
        match result {
            Err(CoreError::NeedsUpgrade { found: 1, .. }) => {}
            other => panic!("expected NeedsUpgrade, got {other:?}"),
        }
    }
    assert!(!old.join("backups").exists(), "nothing was migrated");
    assert!(!tmp.path().join("Old (copy)").exists());
}

#[test]
fn renaming_keeps_the_folder_and_reaches_the_list_copies_and_history() {
    let (tmp, mut s) = setup();
    let sink = Recorder::default();
    let a = Universe::create_in(tmp.path(), "Ash").unwrap().info();
    s.remember(&a.path);
    let renamed = s.rename(&path(&a), "  Cinder: the north ", &sink).unwrap();
    assert_eq!(renamed.name, "Cinder: the north");
    assert_eq!(renamed.path, a.path, "the folder keeps its name");
    assert!(s.current().is_none(), "one that wasn't open stays closed");
    assert!(sink.0.lock().unwrap().is_empty());
    assert_eq!(s.list(false)[0].info.as_ref().unwrap().name, renamed.name);
    let copy = s.duplicate(&path(&a)).unwrap();
    assert_eq!(copy.name, "Cinder: the north (copy)");
    let db = Connection::open(path(&a).join("universe.sqlite")).unwrap();
    let logged: u32 = db
        .query_row(
            "SELECT count(*) FROM revision WHERE record_kind = 'universe_meta' AND record_key = 'name' AND op = 'update'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(logged, 1);
}

#[test]
fn renaming_the_open_universe_tells_the_app() {
    let (tmp, mut s) = setup();
    let sink = Recorder::default();
    let a = Universe::create_in(tmp.path(), "Ash").unwrap().info();
    s.open(&path(&a), &sink).unwrap();
    s.rename(&path(&a), "Cinder", &sink).unwrap();
    assert_eq!(s.current().unwrap().name, "Cinder");
    assert_eq!(*sink.0.lock().unwrap(), ["opened Ash", "opened Cinder"]);
}

#[test]
fn renaming_refuses_what_creating_refuses_and_never_upgrades() {
    let (tmp, mut s) = setup();
    let sink = Recorder::default();
    let a = Universe::create_in(tmp.path(), "Ash").unwrap().info();
    for bad in ["", "  ", "...", "CON", "<>"] {
        let err = s.rename(&path(&a), bad, &sink).unwrap_err();
        assert!(matches!(err, CoreError::InvalidName(_)), "{bad:?}: {err}");
    }
    let db = Connection::open(path(&a).join("universe.sqlite")).unwrap();
    db.execute(
        "UPDATE universe_meta SET value = '1' WHERE key = 'schema_version'",
        [],
    )
    .unwrap();
    let err = s.rename(&path(&a), "Cinder", &sink).unwrap_err();
    assert!(matches!(err, CoreError::NeedsUpgrade { .. }), "{err}");
    assert_eq!(Universe::peek(&path(&a)).unwrap().name, "Ash");
}
