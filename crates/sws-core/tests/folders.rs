//! The author's folders for entries: moving, naming, deleting and undoing, and what must never happen to the
//! entries meanwhile.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use sws_core::{
    CoreError, Filing, Folder, FolderPlace, Universe, auto_backup, backup, export, import, restore,
    validate,
};

struct World {
    u: Universe,
    dir: PathBuf,
    person: String,
    /// Last, because Windows deletes no folder with an open database in it.
    _tmp: tempfile::TempDir,
}

/// "alt" leaves canon in year 0.
fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create_in(tmp.path(), "T").unwrap();
    let person = u.create_type("Person", None).unwrap().id;
    let dir = PathBuf::from(u.info().path);
    let w = World {
        _tmp: tmp,
        u,
        dir,
        person,
    };
    w.sql(
        "INSERT INTO timeline(id, name, kind, parent_id, diverges_at)
           VALUES ('alt', 'Alt', 'alternate', 'canon', 0)",
    );
    w
}

impl World {
    fn db(&self) -> Connection {
        Connection::open(self.dir.join("universe.sqlite")).unwrap()
    }
    fn sql(&self, sql: &str) {
        self.db().execute_batch(sql).unwrap();
    }
    fn count(&self, sql: &str) -> i64 {
        self.db().query_row(sql, [], |r| r.get(0)).unwrap()
    }
    fn entry(&self, name: &str) -> String {
        self.u.create_entry(&self.person, "canon", name).unwrap().id
    }
    fn folder(&self, name: &str, parent: Option<&str>) -> String {
        let made = self.u.create_folder(name, parent).unwrap();
        made.folders[0].id.clone()
    }
    fn put(&self, entry: &str, folder: &str) -> Filing {
        let entries = [entry.to_string()];
        self.u.move_to_folder(&entries, &[], Some(folder)).unwrap()
    }
    fn move_folder(&self, folder: &str, to: Option<&str>) -> Result<Filing, CoreError> {
        self.u.move_to_folder(&[], &[folder.into()], to)
    }
    fn names(&self, folder: Option<&str>) -> Vec<String> {
        let entries = self.u.folder_entries("canon", folder).unwrap();
        entries.into_iter().map(|e| e.name).collect()
    }
    /// Every folder as "path (count)", and how many are in none.
    fn tree(&self) -> (Vec<String>, u32) {
        let all = self.u.folders("canon").unwrap();
        let path = |f: &Folder| {
            let mut path = vec![f.name.as_str()];
            let mut at = f;
            while let Some(parent) = &at.parent_id {
                at = all.folders.iter().find(|f| f.id == *parent).unwrap();
                path.insert(0, &at.name);
                assert!(path.len() <= all.folders.len(), "a circle");
            }
            format!("{} ({})", path.join("/"), f.count)
        };
        let mut paths: Vec<String> = all.folders.iter().map(path).collect();
        paths.sort();
        (paths, all.unfiled)
    }
    /// What is stored, for "exactly as before".
    fn stored(&self) -> Vec<String> {
        let conn = self.db();
        let mut stmt = conn
            .prepare(
                "SELECT id || '|' || name || '|' || coalesce(parent_id, '-') FROM folder
                 UNION ALL SELECT entity_id || '>' || folder_id FROM entity_folder ORDER BY 1",
            )
            .unwrap();
        let rows = stmt.query_map([], |r| r.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }
}

fn says<T: std::fmt::Debug>(result: Result<T, CoreError>, why: &str) {
    let error = result.unwrap_err();
    assert!(!matches!(error, CoreError::Db(_)), "{error:?}");
    assert!(error.to_string().contains(why), "{error}");
}

#[test]
fn folders_and_entries_are_listed_and_counted_as_the_timeline_has_them() {
    let w = world();
    let crown = w.folder(" The Crown ", None);
    let kings = w.folder("Kings", Some(&crown));
    let empty = w.folder("Empty", None);
    for name in ["King 10", "king 2", "King 1", "King 02b"] {
        w.put(&w.entry(name), &kings);
    }
    w.put(&w.entry("Orrenkeep"), &crown);
    let hob = w.entry("Hob");
    let late = w.u.create_entry(&w.person, "alt", "Only there").unwrap().id;
    w.put(&late, &crown);
    assert_eq!(
        w.tree(),
        (
            ["Empty (0)", "The Crown (5)", "The Crown/Kings (4)"]
                .map(String::from)
                .to_vec(),
            1
        )
    );
    assert_eq!(
        w.names(Some(&kings)),
        ["King 1", "king 2", "King 02b", "King 10"]
    );
    assert_eq!(w.names(Some(&crown)), ["Orrenkeep"]);
    assert_eq!(w.names(None), ["Hob"]);
    assert!(w.names(Some(&empty)).is_empty());
    let alt = w.u.folders("alt").unwrap();
    let count = |id: &str| alt.folders.iter().find(|f| f.id == id).unwrap().count;
    assert_eq!((count(&crown), count(&kings), alt.unfiled), (6, 4, 1));

    // Taken out of the branch alone: only its counts change.
    w.sql(&format!(
        "INSERT INTO entity_version(entity_id, timeline_id, name, tombstone) VALUES ('{hob}', 'alt', '', 1)"
    ));
    assert_eq!(w.u.folders("alt").unwrap().unfiled, 0);
    assert_eq!(w.u.folders("canon").unwrap().unfiled, 1);
    // The order of folders is by name too.
    for name in ["Part 10", "part 9"] {
        w.folder(name, None);
    }
    let all = w.u.folders("canon").unwrap().folders;
    let names: Vec<&str> = all.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["Empty", "Kings", "part 9", "Part 10", "The Crown"]);
}

#[test]
fn an_archived_entry_keeps_its_folder_and_a_deleted_one_leaves_it() {
    let w = world();
    let folder = w.folder("Kings", None);
    let edda = w.entry("Edda");
    w.put(&edda, &folder);
    w.u.archive_entry(&edda).unwrap();
    assert_eq!(w.tree(), (vec!["Kings (0)".into()], 0));
    assert!(w.names(Some(&folder)).is_empty());
    let unfiled = w.entry("Hob");
    assert_eq!(w.names(None), ["Hob"]);
    w.u.archive_entry(&unfiled).unwrap();
    assert!(w.names(None).is_empty());
    w.u.restore_entry(&edda).unwrap();
    assert_eq!(w.names(Some(&folder)), ["Edda"]);
    w.u.archive_entry(&edda).unwrap();
    assert!(w.u.delete_entry(&edda).unwrap().deleted);
    assert_eq!(w.count("SELECT count(*) FROM entity_folder"), 0);
    let logged =
        "SELECT count(*) FROM revision WHERE record_kind = 'entity_folder' AND op = 'delete'";
    assert_eq!(w.count(logged), 1);
}

#[test]
fn a_name_that_is_empty_too_long_or_taken_is_refused() {
    let w = world();
    let a = w.folder("Ärzte", None);
    let b = w.folder("Other", None);
    let before = w.stored();
    let u = &w.u;
    for name in ["", "  \t\n"] {
        says(u.create_folder(name, None), "needs a name");
        says(u.rename_folder(&a, name), "needs a name");
    }
    says(u.create_folder(&"é".repeat(101), None), "100 characters");
    says(u.create_folder("ärzte ", None), "already a folder");
    says(u.rename_folder(&b, "ÄRZTE"), "already a folder");
    says(u.create_folder("New", Some("gone")), "not found");
    says(u.rename_folder("gone", "New"), "not found");
    says(u.delete_folder("gone"), "not found");
    assert_eq!(w.stored(), before);

    u.create_folder(&"é".repeat(100), None).unwrap();
    let inner = w.folder("ärzte", Some(&a));
    says(w.move_folder(&inner, None), "already a folder");
    // Its own name in other letters is free.
    u.rename_folder(&a, "ÄRZTE").unwrap();
    assert_eq!(u.rename_folder(&a, " ÄRZTE").unwrap(), Filing::default());
}

#[test]
fn a_folder_never_goes_into_itself_or_too_deep() {
    let w = world();
    let mut deep = vec![w.folder("1", None)];
    for n in 2..=20 {
        let next = w.folder(&n.to_string(), deep.last().map(String::as_str));
        deep.push(next);
    }
    let before = w.stored();
    says(w.u.create_folder("21", Some(&deep[19])), "20 levels");
    for to in [0, 1, 19] {
        says(w.move_folder(&deep[0], Some(&deep[to])), "into itself");
    }
    let (two, inner) = (w.folder("Two", None), "In two");
    let inner = w.folder(inner, Some(&two));
    says(w.move_folder(&two, Some(&deep[18])), "20 levels");
    w.move_folder(&inner, Some(&deep[18])).unwrap();
    says(w.move_folder(&deep[0], Some("gone")), "not found");
    w.u.delete_folder(&two).unwrap();
    w.u.delete_folder(&inner).unwrap();
    assert_eq!(w.stored(), before);
    // Both at once would each be allowed alone.
    let (a, b) = (w.folder("A", None), w.folder("B", None));
    w.move_folder(&a, Some(&b)).unwrap();
    says(w.move_folder(&b, Some(&a)), "into itself");
}

#[test]
fn several_move_at_once_and_what_is_inside_goes_along() {
    let w = world();
    let (from, to) = (w.folder("From", None), w.folder("To", None));
    let inner = w.folder("Inner", Some(&from));
    let [edda, osric, hob] = ["Edda", "Osric", "Hob"].map(|n| w.entry(n));
    w.put(&edda, &inner);
    w.put(&osric, &from);
    let before = w.stored();
    let all = [edda.clone(), osric, hob.clone(), hob.clone()];
    let both = [from.clone(), inner.clone()];
    let done = w.u.move_to_folder(&all, &both, Some(&to)).unwrap();
    assert_eq!((done.folders.len(), done.entries.len()), (1, 1));
    let tree = ["To (3)", "To/From (2)", "To/From/Inner (1)"];
    assert_eq!(w.tree(), (tree.map(String::from).to_vec(), 0));
    w.u.undo_filing(&done).unwrap();
    assert_eq!(w.stored(), before);

    let log = "SELECT max(seq) FROM revision";
    let last = w.count(log);
    let nothing =
        w.u.move_to_folder(std::slice::from_ref(&edda), &[], Some(&inner));
    assert_eq!(nothing.unwrap(), Filing::default());
    assert_eq!(w.count(log), last, "nothing changed, nothing logged");
    // All or nothing.
    let some = [edda.clone(), "gone".into()];
    says(w.u.move_to_folder(&some, &[], Some(&to)), "not found");
    says(
        w.u.move_to_folder(&some[..1], &[], Some("gone")),
        "not found",
    );
    assert_eq!(w.stored(), before);
    w.u.move_to_folder(&some[..1], &[], None).unwrap();
    assert_eq!(w.names(None), ["Edda", "Hob"]);
}

#[test]
fn deleting_a_folder_keeps_everything_in_it_and_can_be_undone() {
    let w = world();
    let up = w.folder("Up", None);
    let long = "x".repeat(100);
    for name in ["Maps", "kings", &long] {
        w.folder(name, Some(&up));
    }
    // Its own name is free once it is gone.
    let gone = w.folder("Gone", Some(&up));
    for name in ["gone", "Kings", "Kings (2)", &long] {
        w.folder(name, Some(&gone));
    }
    let [edda, osric] = ["Edda", "Osric"].map(|n| w.entry(n));
    w.put(&edda, &gone);
    w.put(&osric, &gone);
    w.u.archive_entry(&osric).unwrap();
    let before = w.stored();
    let done = w.u.delete_folder(&gone).unwrap();
    assert_eq!(w.count("SELECT count(*) FROM entity"), 2);
    let cut = format!("Up/{} (2) (0)", "x".repeat(96));
    let tree = [
        "Up (1)",
        "Up/Kings (2) (0)",
        "Up/Kings (3) (0)",
        "Up/Maps (0)",
        "Up/gone (0)",
        "Up/kings (0)",
        &cut,
        &format!("Up/{long} (0)"),
    ];
    assert_eq!(w.tree().0, tree);
    w.u.restore_entry(&osric).unwrap();
    assert_eq!(w.names(Some(&up)), ["Edda", "Osric"]);

    let again = w.u.undo_filing(&done).unwrap();
    assert_eq!(w.stored(), before);
    // The undo can be undone, and so on.
    let back = w.u.undo_filing(&again).unwrap();
    assert_eq!(w.tree().0[1], "Up/Kings (2) (0)");
    w.u.undo_filing(&back).unwrap();
    assert_eq!(w.stored(), before);

    // At the top, entries end up in no folder.
    w.u.delete_folder(&up).unwrap();
    w.u.delete_folder(&gone).unwrap();
    assert_eq!(w.names(None), ["Edda", "Osric"]);
}

#[test]
fn every_change_can_be_undone_unless_something_in_it_changed() {
    let w = world();
    let (a, b) = (w.folder("A", None), w.folder("B", None));
    let child = w.folder("Child", Some(&a));
    let [edda, osric] = ["Edda", "Osric"].map(|n| w.entry(n));
    w.put(&edda, &a);
    w.put(&osric, &a);
    let before = w.stored();
    let undone = |filing: &Filing| {
        w.u.undo_filing(filing).unwrap();
        assert_eq!(w.stored(), before);
    };
    undone(&w.u.create_folder("New", Some(&b)).unwrap());
    undone(&w.u.rename_folder(&b, "Bee").unwrap());
    undone(&w.move_folder(&child, Some(&b)).unwrap());
    let both = [edda.clone(), osric.clone()];
    undone(&w.u.move_to_folder(&both, &[], None).unwrap());
    undone(
        &w.u.move_to_folder(&both, std::slice::from_ref(&child), Some(&b))
            .unwrap(),
    );

    let refused = |filing: &Filing, why: &str| {
        let now = w.stored();
        says(w.u.undo_filing(filing), why);
        assert_eq!(w.stored(), now, "all or nothing");
    };
    // Something was put into the new folder since.
    let new = w.u.create_folder("New", None).unwrap();
    let new_id = new.folders[0].id.clone();
    let filed = w.put(&edda, &new_id);
    refused(&new, "in the meantime");
    w.u.undo_filing(&filed).unwrap();
    let inside = w.folder("Inside", Some(&new_id));
    refused(&new, "in the meantime");
    w.u.delete_folder(&inside).unwrap();
    undone(&new);
    // One of two entries was moved on.
    let moved = w.u.move_to_folder(&both, &[], Some(&b)).unwrap();
    let on = w.u.move_to_folder(&both[..1], &[], None).unwrap();
    refused(&moved, "in the meantime");
    w.u.undo_filing(&on).unwrap();
    // The name was given to another.
    let renamed = w.u.rename_folder(&child, "Kid").unwrap();
    let taken = w.u.create_folder("child", Some(&a)).unwrap();
    refused(&renamed, "already a folder");
    w.u.undo_filing(&taken).unwrap();
    w.u.undo_filing(&renamed).unwrap();
    // The folder it was in is inside it now.
    let out = w.move_folder(&child, None).unwrap();
    let into = w.move_folder(&a, Some(&child)).unwrap();
    refused(&out, "into itself");
    w.u.undo_filing(&into).unwrap();
    // The folder they came from was deleted; undoing that first makes it possible again.
    let deleted = w.u.delete_folder(&a).unwrap();
    refused(&out, "not found");
    refused(&moved, "not found");
    w.u.undo_filing(&deleted).unwrap();
    w.u.undo_filing(&out).unwrap();
    // An entry that is gone is left out, and an archived one goes back too.
    w.u.archive_entry(&edda).unwrap();
    w.u.delete_entry(&edda).unwrap();
    w.u.archive_entry(&osric).unwrap();
    let done = w.u.undo_filing(&moved).unwrap();
    assert_eq!(done.entries.len(), 1);
    w.u.restore_entry(&osric).unwrap();
    assert_eq!(w.names(Some(&a)), ["Osric"]);
}

#[test]
fn an_undo_is_refused_if_its_folder_changed_since() {
    let w = world();
    let (a, b) = (w.folder("A", None), w.folder("B", None));
    let refused = |filing: &Filing| {
        let now = w.stored();
        let error = w.u.undo_filing(filing).unwrap_err();
        assert!(matches!(error, CoreError::Stale(_)), "{error:?}");
        assert_eq!(w.stored(), now);
    };
    let one = w.u.rename_folder(&a, "One").unwrap();
    w.u.rename_folder(&a, "Two").unwrap();
    refused(&one);
    let moved = w.move_folder(&a, Some(&b)).unwrap();
    w.u.delete_folder(&a).unwrap();
    refused(&moved);
}

#[test]
fn an_undo_that_makes_no_sense_is_refused() {
    let w = world();
    let folder = w.folder("A", None);
    let edda = w.entry("Edda");
    let (renamed, put) = (
        w.u.rename_folder(&folder, "B").unwrap(),
        w.put(&edda, &folder),
    );
    let now = w.stored();
    for name in ["", " ", "\u{a0}\t"] {
        let mut blank = renamed.clone();
        blank.folders[0].before = Some(FolderPlace {
            name: name.into(),
            parent_id: None,
        });
        says(w.u.undo_filing(&blank), "A folder needs a name");
    }
    let mut twice = renamed;
    twice.folders.push(twice.folders[0].clone());
    says(w.u.undo_filing(&twice), "twice");
    let mut twice = put;
    twice.entries.push(twice.entries[0].clone());
    says(w.u.undo_filing(&twice), "twice");
    assert_eq!(w.stored(), now);
}

#[test]
fn undoing_a_deletion_after_the_folder_above_was_deleted_changes_nothing() {
    let w = world();
    let up = w.folder("Up", None);
    let folder = w.folder("Folder", Some(&up));
    let edda = w.entry("Edda");
    w.put(&edda, &folder);
    let before = w.stored();
    let first = w.u.delete_folder(&folder).unwrap();
    let second = w.u.delete_folder(&up).unwrap();
    let now = w.stored();
    says(w.u.undo_filing(&first), "in the meantime");
    assert_eq!(w.stored(), now);
    w.u.undo_filing(&second).unwrap();
    w.u.undo_filing(&first).unwrap();
    assert_eq!(w.stored(), before);
}

#[test]
fn damaged_folders_hide_nothing_and_are_repaired_by_the_next_change() {
    let w = world();
    let [a, b, c, lost, sane] = ["A", "B", "C", "Lost", "Sane"].map(|n| w.folder(n, None));
    let entries = ["In a", "In b", "In c", "In lost", "Nowhere"].map(|n| w.entry(n));
    for (entry, folder) in entries.iter().zip([&a, &b, &c, &lost, &sane]) {
        w.put(entry, folder);
    }
    // A and B in a circle, C hanging on it, one in a folder that is gone, and an entry in one that is gone.
    w.sql(&format!(
        "PRAGMA foreign_keys = OFF;
         UPDATE folder SET parent_id = '{b}' WHERE id = '{a}';
         UPDATE folder SET parent_id = '{a}' WHERE id IN ('{b}', '{c}');
         UPDATE folder SET parent_id = 'gone' WHERE id = '{lost}';
         UPDATE entity_folder SET folder_id = 'gone' WHERE entity_id = '{}';",
        entries[4]
    ));
    let (tree, unfiled) = w.tree();
    assert_eq!((tree.len(), unfiled), (5, 1), "{tree:?}");
    let shown: BTreeSet<String> = [None, Some(&a), Some(&b), Some(&c), Some(&lost), Some(&sane)]
        .into_iter()
        .flat_map(|f| w.names(f.map(String::as_str)))
        .collect();
    assert_eq!(shown.len(), 5, "{shown:?}");
    let found = w.u.filter_filed("canon", "o").unwrap();
    assert_eq!((found.entries.len(), found.folders.len()), (2, 1));
    let found = w.u.filter_filed("canon", "nowhere").unwrap();
    assert_eq!(found.entries[0].folder_id, None);
    let damage = validate(&w.dir).unwrap().damage;
    let circle: Vec<_> = damage.iter().filter(|d| d.contains("itself")).collect();
    assert_eq!(circle.len(), 1, "{damage:?}");
    assert!(
        damage.iter().any(|d| d.contains("missing folder")),
        "{damage:?}"
    );

    let as_shown = w.tree();
    let done = w.u.delete_folder(&a).unwrap();
    w.u.undo_filing(&done).unwrap();
    assert_eq!(w.tree(), as_shown);
    let damage = validate(&w.dir).unwrap().damage;
    assert_eq!(damage.len(), 1, "only the entry's own: {damage:?}");
    w.put(&entries[4], &sane);
    assert!(validate(&w.dir).unwrap().damage.is_empty());
}

#[test]
fn a_very_deep_import_opens_and_its_folders_can_be_moved_up() {
    let w = world();
    w.sql(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 20000)
         INSERT INTO folder(id, name, parent_id) SELECT 'f' || i, 'F' || i, iif(i = 1, NULL, 'f' || (i - 1)) FROM n",
    );
    w.put(&w.entry("Edda"), "f20000");
    let made = export(&w.dir, None, false).unwrap();
    let start = std::time::Instant::now();
    let info = import(Path::new(&made.path), &w.dir.join("exports/new")).unwrap();
    let u = Universe::open(Path::new(&info.path)).unwrap();
    let all = u.folders("canon").unwrap();
    assert!(all.folders.iter().all(|f| f.count == 1) && all.folders.len() == 20_000);
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    says(u.create_folder("New", Some("f20000")), "20 levels");
    u.move_to_folder(&[], &["f9000".into()], Some("f5"))
        .unwrap();
    let done = u.delete_folder("f500").unwrap();
    says(u.undo_filing(&done), "20 levels");
}

#[test]
fn the_filter_finds_names_other_names_and_folders() {
    let w = world();
    let vale = w.folder("The Välley", None);
    let edda = w.entry("Edda");
    w.put(&edda, &vale);
    w.u.set_aliases(&edda, &["Lady of the VÄLLEY".into()])
        .unwrap();
    w.entry("välleyford 2");
    let away = w.entry("Välley, archived");
    w.u.archive_entry(&away).unwrap();
    let found = w.u.filter_filed("canon", " väLL").unwrap();
    assert_eq!(found.folders, std::slice::from_ref(&vale));
    let entries: Vec<_> = found
        .entries
        .iter()
        .map(|f| (f.entry.name.as_str(), f.folder_id.as_deref()))
        .collect();
    assert_eq!(
        entries,
        [("Edda", Some(vale.as_str())), ("välleyford 2", None)]
    );
    assert!(!found.more);
    // Signs that mean something in a search are only signs here.
    for text in ["", "  ", "%", "_", "\"", "'"] {
        let found = w.u.filter_filed("canon", text).unwrap();
        assert!(
            found.entries.is_empty() && found.folders.is_empty(),
            "{text}"
        );
    }
    for n in 0..200 {
        w.entry(&format!("Many {n}"));
    }
    let found = w.u.filter_filed("canon", "many").unwrap();
    assert_eq!((found.entries.len(), found.more), (200, false));
    w.entry("One too many");
    let found = w.u.filter_filed("canon", "many").unwrap();
    assert_eq!((found.entries.len(), found.more), (200, true));
}

#[test]
fn copies_have_the_folders_and_a_template_gives_none() {
    let w = world();
    let folder = w.folder("Kings", None);
    w.folder("Old", Some(&folder));
    w.put(&w.entry("Edda"), &folder);
    let tree = w.tree().0;
    let same = |dir: &str| {
        let u = Universe::open(Path::new(dir)).unwrap();
        let all = u.folders("canon").unwrap();
        assert_eq!((all.folders.len(), all.unfiled), (tree.len(), 0), "{dir}");
        assert_eq!(u.folder_entries("canon", Some(&folder)).unwrap().len(), 1);
    };
    same(&w.u.duplicate().unwrap().info().path);
    let made = backup(&w.dir, None).unwrap();
    same(&restore(Path::new(&made.path), None).unwrap().path);
    let parent = w.dir.parent().unwrap();
    let new = Universe::create_in_from(parent, "From it", &w.dir).unwrap();
    let all = new.folders("canon").unwrap();
    assert_eq!((all.folders.len(), all.unfiled), (0, 0));
    assert_eq!(new.categories("canon").unwrap().len(), 1);
}

#[test]
fn a_change_is_worth_a_backup_but_no_line_in_the_entrys_history() {
    let w = world();
    let folder = w.folder("Kings", None);
    let other = w.folder("Queens", None);
    let edda = w.entry("Edda");
    let history = w.u.entry_history("canon", &edda).unwrap();
    assert!(auto_backup(&w.dir, 3, false).unwrap().is_some());
    assert!(auto_backup(&w.dir, 3, false).unwrap().is_none());
    let changes: [&dyn Fn() -> Filing; 4] = [
        &|| w.put(&edda, &folder),
        &|| w.put(&edda, &other),
        &|| w.u.rename_folder(&folder, "Rulers").unwrap(),
        &|| w.move_folder(&folder, Some(&other)).unwrap(),
    ];
    for change in changes {
        change();
        assert!(auto_backup(&w.dir, 3, false).unwrap().is_some());
    }
    assert_eq!(w.u.entry_history("canon", &edda).unwrap(), history);
}
