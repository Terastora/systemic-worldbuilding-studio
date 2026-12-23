//! The sources of an entry and what its author notes for themselves (#19).

use std::fs;
use std::path::Path;

use rusqlite::Connection;
use serde_json::{Value, json};
use sws_core::{Entry, EntryPatch, SearchQuery, Universe, copy_entries, export, import};

const SOURCES: &str = "The Roll of Orrenkeep\n\n  *A song*, sung at Vailford  ";
const NOTES: &str = "He KILLED Osric.\n\nTell nobody.";

struct World {
    dir: tempfile::TempDir,
    u: Universe,
    id: String,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let u = Universe::create(dir.path(), "T").unwrap();
    let ty = u.create_type("People", None).unwrap().id;
    let id = u.create_entry(&ty, "canon", "Aldric").unwrap().id;
    let w = World { dir, u, id };
    let alt = "INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 0)";
    w.db().execute(alt, []).unwrap();
    w
}

impl World {
    fn db(&self) -> Connection {
        Connection::open(self.dir.path().join("universe.sqlite")).unwrap()
    }
    /// A minute after the last change, so that it is a save of its own.
    fn save(&self, timeline: &str, patch: Value) -> Entry {
        let sql = "UPDATE revision SET changed_at = strftime('%Y-%m-%dT%H:%M:%fZ', changed_at, '-1 minutes')";
        self.db().execute(sql, []).unwrap();
        let patch: EntryPatch = serde_json::from_value(patch).unwrap();
        let saved = self.u.update_entry(timeline, &self.id, &patch).unwrap();
        saved.entry
    }
    fn both(&self, timeline: &str) -> (String, String) {
        let e = self.u.entry(timeline, &self.id).unwrap().unwrap();
        (e.sources, e.author_notes)
    }
}

fn pair(sources: &str, notes: &str) -> (String, String) {
    (sources.into(), notes.into())
}

#[test]
fn they_are_kept_as_typed_and_belong_to_their_timeline() {
    let w = world();
    assert_eq!(w.both("canon"), pair("", ""));
    let e = w.save("canon", json!({"sources": SOURCES, "author_notes": NOTES}));
    assert_eq!((e.sources, e.author_notes), pair(SOURCES, NOTES));
    // A change to anything else leaves them alone.
    w.save("canon", json!({"summary": "King"}));
    assert_eq!(w.both("canon"), pair(SOURCES, NOTES));
    // A timeline's own version starts with them, and goes its own way.
    w.save("alt", json!({"summary": "Exile"}));
    assert_eq!(w.both("alt"), pair(SOURCES, NOTES));
    w.save("alt", json!({"sources": "", "author_notes": "He lives."}));
    assert_eq!(w.both("alt"), pair("", "He lives."));
    assert_eq!(w.both("canon"), pair(SOURCES, NOTES));
    // As if there had never been any.
    let sql = "SELECT count(*) FROM entity_version WHERE source_ref IS NULL";
    let none: i64 = w.db().query_row(sql, [], |r| r.get(0)).unwrap();
    assert_eq!(none, 1);
}

#[test]
fn the_history_names_them_and_undo_puts_them_back() {
    let w = world();
    w.save("canon", json!({"author_notes": "First"}));
    w.save("canon", json!({"author_notes": NOTES}));
    w.save("canon", json!({"sources": SOURCES}));
    let saves = w.u.entry_history("canon", &w.id).unwrap();
    let said: Vec<_> = saves.iter().map(|s| s.changes.join(", ")).collect();
    assert_eq!(
        said,
        ["Sources", "Author's notes", "Author's notes", "Created"]
    );
    let past = w.u.past_entry("canon", &w.id, saves[2].seq).unwrap();
    assert_eq!((past.sources, past.author_notes), pair("", "First"));
    let back = |seq| w.u.restore_revision("canon", &w.id, seq, true).unwrap();
    back(saves[1].seq);
    assert_eq!(w.both("canon"), pair("", NOTES));
    // A row from before the notes were there counts as none.
    let sql = "UPDATE revision SET state = json_remove(state, '$.author_notes') WHERE seq = ?1";
    w.db().execute(sql, [saves[3].seq]).unwrap();
    back(saves[3].seq);
    assert_eq!(w.both("canon"), pair("", ""));
    back(saves[0].seq);
    assert_eq!(w.both("canon"), pair(SOURCES, NOTES));
}

/// Everything below a folder, as text.
fn all_text(dir: &Path) -> String {
    let mut out = String::new();
    for file in fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()) {
        match file.is_dir() {
            true => out += &all_text(&file),
            false => out += &String::from_utf8_lossy(&fs::read(&file).unwrap()),
        }
    }
    out
}

/// The readable copies are what an author may hand on, so the notes must not be in them.
#[test]
fn the_readable_copies_have_the_sources_and_never_the_notes() {
    let w = world();
    let patch = json!({"sources": SOURCES, "author_notes": NOTES, "body_md": "A king."});
    w.save("canon", patch);
    copy_entries(w.dir.path()).unwrap();
    let text = all_text(&w.dir.path().join("Entries"));
    let part =
        "\nA king.\n\n## Sources\n\n- The Roll of Orrenkeep\n- \\*A song\\*, sung at Vailford\n";
    assert!(text.contains(part), "{text}");
    for word in ["KILLED", "nobody", "author", "otes"] {
        assert!(!text.contains(word), "{word}: {text}");
    }
    // Nothing is said about sources that aren't there.
    w.save("canon", json!({"sources": " \n "}));
    copy_entries(w.dir.path()).unwrap();
    assert!(!all_text(&w.dir.path().join("Entries")).contains("Sources"));
}

#[test]
fn an_export_moves_both_and_the_search_finds_neither() {
    let w = world();
    w.save("canon", json!({"sources": SOURCES, "author_notes": NOTES}));
    for text in ["KILLED", "Orrenkeep"] {
        let query = SearchQuery {
            text: text.into(),
            ..Default::default()
        };
        assert_eq!(w.u.search("canon", &query).unwrap().hits, vec![], "{text}");
    }
    let made = export(w.dir.path(), None, false).unwrap();
    let to = tempfile::tempdir().unwrap();
    let info = import(Path::new(&made.path), to.path()).unwrap();
    let u = Universe::open(Path::new(&info.path)).unwrap();
    let e = u.entry("canon", &w.id).unwrap().unwrap();
    assert_eq!((e.sources, e.author_notes), pair(SOURCES, NOTES));
}
