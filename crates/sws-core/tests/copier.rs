//! When the entries are written as files: never as part of saving, and only for the universe that is open.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Barrier, Mutex};
use std::time::{Duration, Instant};

use sws_core::{
    Copier, CoreEvent, EntryFiles, EntryPatch, EventSink, NoopSink, Session, Universe, export,
    import, write_last,
};

struct World {
    session: Mutex<Session>,
    copier: Copier,
    start: Instant,
    dir: PathBuf,
    ty: String,
    /// Last, because Windows deletes no folder with an open database in it.
    tmp: tempfile::TempDir,
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let mut session = Session::new(tmp.path().join("config").join("recent.json"));
    let info = session.create(tmp.path(), "Vael", None, &NoopSink).unwrap();
    let ty = session.with_current(|u| u.create_type("People", None));
    World {
        ty: ty.unwrap().id,
        session: Mutex::new(session),
        copier: Copier::default(),
        start: Instant::now(),
        dir: info.path.into(),
        tmp,
    }
}

impl World {
    fn with<T>(&self, f: impl FnOnce(&Universe) -> T) -> T {
        let session = self.session.lock().unwrap();
        session.with_current(|u| Ok(f(u))).unwrap()
    }
    fn add(&self, name: &str) -> String {
        self.with(|u| u.create_entry(&self.ty, "canon", name).unwrap().id)
    }
    /// A look so many seconds after the start.
    fn look(&self, at: u64) {
        self.look_with(at, &NoopSink);
    }
    fn look_with(&self, at: u64, sink: &dyn EventSink) {
        let now = self.start + Duration::from_secs(at);
        self.copier.look(&self.session, now, &|| false, sink);
    }
    fn info(&self) -> EntryFiles {
        self.with(|u| self.copier.entry_files(u).unwrap())
    }
    fn switch(&self, on: bool) {
        self.with(|u| self.copier.switch(u, on).unwrap());
    }
    fn has(&self, name: &str) -> bool {
        self.dir.join("Entries").join(format!("{name}.md")).exists()
    }
}

/// Does something each time a run begins or ends.
struct Then<F: Fn(u32) + Send + Sync>(AtomicU32, F);
impl<F: Fn(u32) + Send + Sync> EventSink for Then<F> {
    fn emit(&self, event: CoreEvent) {
        assert_eq!(event, CoreEvent::EntryFilesChanged);
        (self.1)(self.0.fetch_add(1, Ordering::SeqCst) + 1);
    }
}

#[test]
fn it_writes_on_opening_and_then_once_nothing_new_came_for_thirty_seconds() {
    let w = world();
    w.add("Edda");
    assert!(w.info().on && w.info().waiting, "on by default");
    w.look(0);
    assert!(w.has("Edda"));
    let info = w.info();
    assert!(!info.waiting && !info.writing && info.ended_at.is_some());
    assert_eq!(info.report.unwrap().entries, 1);
    assert_eq!(Path::new(&info.path), w.dir.join("Entries"));

    w.add("Ida");
    assert!(w.info().waiting);
    w.look(10);
    w.look(39);
    w.add("Osric"); // the wait starts again
    w.look(40);
    w.look(69);
    assert!(!w.has("Ida") && !w.has("Osric"));
    w.look(70);
    assert!(w.has("Ida") && w.has("Osric"));

    fs::remove_file(w.dir.join("Entries/Ida.md")).unwrap();
    w.look(1_000);
    assert!(!w.has("Ida"), "nothing changed, so there was no run");
}

#[test]
fn the_database_is_the_same_before_and_after_and_a_save_goes_on_during_a_run() {
    let w = world();
    let edda = w.add("Edda");
    let db = |w: &World| {
        ["universe.sqlite", "universe.sqlite-wal"].map(|f| fs::read(w.dir.join(f)).unwrap())
    };
    let before = db(&w);
    w.look(0);
    assert!(w.has("Edda"));
    assert_eq!(db(&w), before);

    // `stop` is asked in the middle of the run.
    let saved = AtomicBool::new(false);
    w.add("Ida");
    let now = w.start + Duration::from_secs(1);
    w.copier.look(&w.session, now, &|| false, &NoopSink);
    let save = || {
        let writing = w.dir.join("entries.partial").exists();
        if writing && !saved.swap(true, Ordering::SeqCst) {
            let patch = EntryPatch {
                summary: Some("Queen".into()),
                ..Default::default()
            };
            w.with(|u| u.update_entry("canon", &edda, &patch).unwrap());
        }
        false
    };
    let now = now + Duration::from_secs(40);
    w.copier.look(&w.session, now, &save, &NoopSink);
    assert!(saved.load(Ordering::SeqCst) && w.has("Ida"));
    assert!(w.info().waiting, "the save came too late for this run");
}

#[test]
fn switched_off_nothing_is_written_and_the_files_stay() {
    let w = world();
    w.add("Edda");
    w.look(0);
    w.switch(false);
    w.add("Ida");
    w.look(100);
    w.look(200);
    assert!(w.has("Edda") && !w.has("Ida"));
    let info = w.info();
    assert!(!info.on && !info.waiting && info.report.is_none());

    // The choice is part of the universe: a duplicate, a backup and an export have it.
    let on = |dir: &Path| {
        let u = Universe::open(dir).unwrap();
        Copier::default().entry_files(&u).unwrap().on
    };
    let copy = w.session.lock().unwrap().duplicate(&w.dir).unwrap();
    assert!(!on(Path::new(&copy.path)));
    let backup = sws_core::backup(&w.dir, None).unwrap();
    let restored = sws_core::restore(Path::new(&backup.path), None).unwrap();
    assert!(!on(Path::new(&restored.path)));
    let made = export(&w.dir, None, false).unwrap();
    let read = import(Path::new(&made.path), &w.tmp.path().join("in")).unwrap();
    assert!(!on(Path::new(&read.path)));

    w.switch(true);
    w.look(210);
    assert!(w.has("Ida"), "at once");
    assert!(!w.info().waiting);
    w.switch(true); // the setting is no change of the world
    w.look(220);
    assert_eq!(w.info().report.unwrap().written, 0);
}

#[test]
fn a_run_ends_when_it_is_switched_off_or_the_universe_is_closed_or_another_opened() {
    let nothing_there = |w: &World| {
        assert!(!w.dir.join("Entries").exists() && !w.dir.join("entries.partial").exists());
    };
    let w = world();
    w.add("Edda");
    let off = Then(AtomicU32::new(0), |n| {
        if n == 1 {
            w.switch(false);
        }
    });
    w.look_with(0, &off);
    nothing_there(&w);
    assert!(!w.info().writing);

    w.switch(true);
    let close = Then(AtomicU32::new(0), |n| {
        if n == 1 {
            w.session.lock().unwrap().close(&NoopSink);
        }
    });
    w.look_with(10, &close);
    nothing_there(&w);
    w.look(20);
    nothing_there(&w);

    w.session.lock().unwrap().open(&w.dir, &NoopSink).unwrap();
    let other = Then(AtomicU32::new(0), |n| {
        if n == 1 {
            let mut s = w.session.lock().unwrap();
            s.create(w.tmp.path(), "Other", None, &NoopSink).unwrap();
        }
    });
    w.look_with(30, &other);
    nothing_there(&w);
    assert!(
        w.info().report.is_none(),
        "nothing is said of the other one"
    );
    w.look(40);
    assert_eq!(w.info().report.unwrap().entries, 0);
}

#[test]
fn a_duplicate_during_a_run_works_and_neither_waits_for_the_other() {
    let w = world();
    w.add("Edda");
    let [started, locked, ended] = [(); 3].map(|()| Barrier::new(2));
    let run = Then(AtomicU32::new(0), |n| match n {
        1 => {
            started.wait();
            locked.wait();
        }
        _ => {
            ended.wait();
        }
    });
    std::thread::scope(|scope| {
        scope.spawn(|| {
            started.wait();
            let mut session = w.session.lock().unwrap();
            session.duplicate(&w.dir).unwrap();
            locked.wait();
            ended.wait(); // the session is locked during the whole run
        });
        w.look_with(0, &run);
    });
    assert!(w.has("Edda"));
    let copy = Universe::open(&w.tmp.path().join("Vael (copy)")).unwrap();
    assert_eq!(copy.entries("canon", &w.ty).unwrap().len(), 1);
    assert!(!w.tmp.path().join("Vael (copy)/Entries").exists());
}

#[test]
fn what_was_left_undone_is_tried_again_after_ever_longer_waits() {
    let w = world();
    w.add("Edda");
    let runs = AtomicU32::new(0);
    let count = Then(AtomicU32::new(0), |_| {
        runs.fetch_add(1, Ordering::SeqCst);
    });
    // A file in the place of the folder stops the run.
    fs::write(w.dir.join("Entries"), "mine").unwrap();
    let mut at = vec![];
    for t in (0..1_000).step_by(10) {
        let before = runs.load(Ordering::SeqCst);
        w.look_with(t, &count);
        if runs.load(Ordering::SeqCst) != before {
            at.push(t);
        }
    }
    assert_eq!(at.len(), 5, "{at:?}"); // after 1, 2, 4 and 8 minutes
    let why = w.info().stopped.unwrap();
    assert!(why.contains("is a link or a file"), "{why}");
    assert!(w.info().report.is_none() && !w.info().waiting);

    fs::remove_file(w.dir.join("Entries")).unwrap();
    w.look_with(10_000, &count);
    assert!(w.has("Edda") && w.info().stopped.is_none());
    w.look_with(20_000, &count);
    assert_eq!(runs.load(Ordering::SeqCst), 12, "a clean run is the last");
}

#[test]
fn a_file_that_was_skipped_is_tried_again() {
    let w = world();
    let edda = w.add("Edda");
    w.look(0);
    let file = w.dir.join("Entries/Edda.md");
    let read_only = |on| {
        let mut p = fs::metadata(&file).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(on);
        fs::set_permissions(&file, p).unwrap();
    };
    read_only(true);
    let patch = EntryPatch {
        summary: Some("Queen".into()),
        ..Default::default()
    };
    w.with(|u| u.update_entry("canon", &edda, &patch).unwrap());
    w.look(10);
    w.look(40);
    assert_eq!(w.info().report.unwrap().skipped[0].file, "Edda.md");
    read_only(false);
    w.look(90);
    assert!(!fs::read_to_string(&file).unwrap().contains("Queen"));
    w.look(110);
    assert!(fs::read_to_string(&file).unwrap().contains("Queen"));
    assert!(w.info().report.unwrap().skipped.is_empty());
}

#[test]
fn closing_writes_what_is_new_only_if_that_is_quick() {
    let w = world();
    w.add("Edda");
    const HOUR: Duration = Duration::from_secs(3600);
    let leave_within = |w: &World, quick| w.copier.leave(&w.session.lock().unwrap(), quick);
    let leave = |w: &World| leave_within(w, HOUR);
    assert_eq!(leave(&w), None, "a first run could take long");
    w.look(0);
    assert_eq!(leave(&w), None, "nothing is new");
    w.look(10);
    w.add("Ida");
    assert_eq!(
        leave_within(&w, Duration::ZERO),
        None,
        "the last run was slow"
    );
    w.look(11);
    w.add("Maud");
    let dir = leave(&w).unwrap();
    w.session.lock().unwrap().close(&NoopSink);
    write_last(&dir, Duration::ZERO);
    assert!(!w.has("Maud"), "it gives up when it takes too long");
    write_last(&dir, HOUR);
    assert!(w.has("Ida") && w.has("Maud"));

    w.session.lock().unwrap().open(&w.dir, &NoopSink).unwrap();
    w.look(20);
    w.add("Osric");
    w.with(|u| w.copier.switch(u, false).unwrap());
    assert_eq!(leave(&w), None, "switched off");

    // Closed in the middle of a run: the app doesn't wait.
    w.switch(true);
    let during = Then(AtomicU32::new(0), |n| {
        if n == 1 {
            assert!(w.info().writing);
            assert_eq!(leave(&w), None);
        }
    });
    w.look_with(30, &during);
}

#[test]
fn it_does_not_begin_when_the_app_is_ending() {
    let w = world();
    w.add("Edda");
    w.copier.look(&w.session, w.start, &|| true, &NoopSink);
    assert!(!w.dir.join("Entries").exists());
}
