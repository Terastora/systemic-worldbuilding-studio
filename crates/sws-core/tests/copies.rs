//! The readable copy of the entries on disk. What matters most: no file that the app didn't write itself, in exactly
//! that place and state, is ever changed. Design: docs/superpowers/specs/2026-12-23-folders-design.md, part 3.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, ErrorKind};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};

use proptest::prelude::*;
use pulldown_cmark::{Event, Options, Parser, Tag};
use sws_core::{
    CopyReport, CoreError, EntryPatch, Universe, copy_entries, copy_entries_watched, import,
};
use tempfile::TempDir;

struct World {
    dir: PathBuf,
    u: Universe,
    ty: String,
    /// Last, because Windows deletes no folder with an open database in it.
    _tmp: TempDir,
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("w");
    let u = Universe::create(&dir, "World").unwrap();
    let ty = u.create_type("Characters", None).unwrap().id;
    World {
        _tmp: tmp,
        dir,
        u,
        ty,
    }
}

impl World {
    fn add(&self, name: &str, folder: Option<&str>) -> String {
        let id = self.u.create_entry(&self.ty, "canon", name).unwrap().id;
        if folder.is_some() {
            self.file(&id, folder);
        }
        id
    }
    fn folder(&self, name: &str, parent: Option<&str>) -> String {
        self.u.create_folder(name, parent).unwrap().folders[0]
            .id
            .clone()
    }
    fn file(&self, id: &str, folder: Option<&str>) {
        self.u
            .move_to_folder(&[id.to_string()], &[], folder)
            .unwrap();
    }
    fn rename(&self, id: &str, name: &str) {
        let name = Some(name.to_string());
        self.patch(
            id,
            EntryPatch {
                name,
                ..Default::default()
            },
        );
    }
    fn write(&self, id: &str, body: &str) {
        let body_md = Some(body.to_string());
        self.patch(
            id,
            EntryPatch {
                body_md,
                ..Default::default()
            },
        );
    }
    fn patch(&self, id: &str, patch: EntryPatch) {
        self.u.update_entry("canon", id, &patch).unwrap();
    }
    fn at(&self, place: &str) -> PathBuf {
        self.dir.join("Entries").join(place)
    }
    fn read(&self, place: &str) -> String {
        fs::read_to_string(self.at(place)).unwrap_or_else(|e| panic!("{place}: {e}"))
    }
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        files(&self.dir)
    }
    /// The places of the entries' files.
    fn places(&self) -> Vec<String> {
        let mut all: Vec<String> = self.files().into_keys().collect();
        all.retain(|p| !p.starts_with("About these files"));
        all
    }
    /// A run in which nothing is in the way.
    fn copy(&self) -> CopyReport {
        let report = copy_entries(&self.dir).unwrap();
        assert_eq!(report.skipped, vec![]);
        self.settled(&report.left_alone);
        report
    }
    /// The next run has nothing to do.
    fn settled(&self, left_alone: &[String]) {
        assert!(!self.dir.join("entries.partial").exists());
        let before = self.files();
        let watch = |what: &str, path: &Path| panic!("{what} {}", path.display());
        let again = copy_entries_watched(&self.dir, &watch).unwrap();
        assert_eq!((again.written, again.removed), (0, 0));
        assert_eq!(again.left_alone, left_alone);
        assert_eq!(self.files(), before);
    }
}

/// Every file in `Entries` and what is in it, without following links.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn add(dir: &Path, start: &str, all: &mut BTreeMap<String, Vec<u8>>) {
        for item in fs::read_dir(dir).into_iter().flatten().map(Result::unwrap) {
            let place = format!("{start}{}", item.file_name().to_str().unwrap());
            match item.file_type().unwrap() {
                t if t.is_dir() => add(&item.path(), &format!("{place}/"), all),
                t if t.is_file() => {
                    all.insert(place, fs::read(item.path()).unwrap());
                }
                _ => {
                    all.insert(place, b"link".into());
                }
            }
        }
    }
    let mut all = BTreeMap::new();
    add(&dir.join("Entries"), "", &mut all);
    all
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for item in fs::read_dir(from).unwrap().map(Result::unwrap) {
        let target = to.join(item.file_name());
        match item.file_type().unwrap().is_dir() {
            true => copy_folder(&item.path(), &target),
            false => drop(fs::copy(item.path(), target).unwrap()),
        }
    }
}

/// The decoded addresses of the links in a file, without its head.
fn links(text: &str) -> Vec<String> {
    let body = text.strip_prefix("---\n").unwrap().split_once("\n---\n");
    let gfm = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let links = Parser::new_ext(body.unwrap().1, gfm).filter_map(|e| match e {
        Event::Start(Tag::Link { dest_url, .. }) => Some(dest_url.to_string()),
        _ => None,
    });
    links.map(|url| decoded(&url)).collect()
}

fn decoded(url: &str) -> String {
    let mut parts = url.split('%');
    let mut out = parts.next().unwrap().to_string();
    for part in parts {
        match part.get(..2).and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(byte) => out += &format!("{}{}", byte as char, &part[2..]),
            None => out += &format!("%{part}"),
        }
    }
    out
}

/// Every relative link in the app's files leads to a file. Returns how many there are.
fn check_links(dir: &Path) -> usize {
    check_links_but(dir, &BTreeMap::new())
}

fn check_links_but(dir: &Path, theirs: &BTreeMap<String, Vec<u8>>) -> usize {
    let entries = dir.join("Entries");
    let mut n = 0;
    for (place, bytes) in files(dir) {
        if !place.ends_with(".md") || theirs.contains_key(&place) {
            continue;
        }
        let from = entries.join(&place);
        for link in links(std::str::from_utf8(&bytes).unwrap()) {
            if link.ends_with(".md") {
                assert!(
                    from.parent().unwrap().join(&link).is_file(),
                    "{place}: {link}"
                );
                n += 1;
            }
        }
    }
    n
}

#[test]
fn a_file_holds_the_head_the_article_and_the_relationships() {
    let mut w = world();
    let kings = w.folder("Kings & queens #1", None);
    let osric = w.add("Osric", Some(&kings));
    let robin = w.add("Robin Vail", None);
    let gone = w.add("Gone", None);
    let fields = serde_json::json!([
        {"id": "a", "key": "rank", "label": "Rank", "kind": "enum", "options": [{"key": "k", "label": "Knight"}]},
        {"id": "b", "key": "liege", "label": "Liege", "kind": "reference"},
        {"id": "c", "key": "born", "label": "Reign", "kind": "date"},
        {"id": "d", "key": "tall", "label": "rank", "kind": "boolean"},
        {"id": "e", "key": "motto", "label": "Rank", "kind": "text"},
        {"id": "f", "key": "deeds", "label": "Deeds", "kind": "rich_text", "group": "In war"}]);
    let fields: Vec<_> = serde_json::from_value(fields).unwrap();
    w.u.apply_type_change(&w.ty, &fields, 1).unwrap();
    let nasty = "He said \"no\"\n---\ntitle: 'x' \\ \u{1b}\u{85}\u{2028}";
    w.patch(
        &robin,
        EntryPatch {
            summary: Some("A *knight*".into()),
            body_md: Some(format!(
                "Serves [the *king*](swu://entity/{osric}), not [Gone](swu://entity/{gone}) or [w](https://e.x).\n\n\
                 [r][x] <swu://entity/{osric}> `[c](swu://entity/{osric})`\n\n[x]: swu://entity/{osric}"
            )),
            attributes: Some(
                serde_json::json!({"rank": "k", "liege": osric, "tall": true, "motto": nasty,
                    "deeds": format!("- beside [him](swu://entity/{osric})"),
                    "born": {"from": {"entered": "year 3", "ticks": 730}}})
                .to_string(),
            ),
            dates_meta: Some(r#"{"from": {"entered": "year 2", "ticks": 365}}"#.into()),
            box_caption: Some(format!("With [Osric](swu://entity/{osric})")),
            ..Default::default()
        },
    );
    w.u.archive_entry(&gone).unwrap();
    let report = w.copy();
    assert_eq!((report.entries, report.written, report.removed), (2, 3, 0));
    let text = w.read("Robin Vail.md");
    let to = "Kings %26 queens %231/Osric.md";
    for part in [
        "---\ntitle: \"Robin Vail\"\ntype: \"Characters\"\nstatus: \"Draft\"\nfrom: \"year 2\"\ncaption: \"With [Osric](<Kings %26 queens %231/Osric.md>)\"\nfields:\n  \"Rank\": \"Knight\"\n  \"Liege\": \"Osric\"\n",
        "  \"Reign\": {\"from\":\"year 3\"}\n  \"rank\": true\n  \"Rank (2)\": \"He said \\\"no\\\"\\n---\\ntitle: 'x' \\\\ \\u001b\\u0085\\u2028\"\n  \"Deeds\": \"- beside [him](<Kings %26 queens %231/Osric.md>)\"\n---\n",
        "\n# Robin Vail\n\nA \\*knight\\*\n\nServes ",
        &format!("[the *king*](<{to}>), not [Gone](swu://entity/{gone}) or [w](https://e.x)."),
        &format!("[r][x] [Osric](<{to}>) `[c](swu://entity/{osric})`\n\n[x]: <{to}>\n"),
        &format!("\n<!-- Systemic Worldbuilding Studio: entry {robin}, file Robin Vail.md, check "),
    ] {
        assert!(text.contains(part), "{part}\nis not in\n{text}");
    }
    assert!(text.ends_with(" -->\n"));
    assert_eq!(check_links(&w.dir), 3);
    let about = w.read("About these files.txt");
    assert!(about.contains(&format!("change {} (2", report.last_change)));
}

#[test]
fn a_relationship_reads_as_a_sentence_from_both_sides() {
    let w = world();
    let (maud, robin) = (w.add("Maud", None), w.add("Robin", None));
    let hidden = w.add("Hidden", None);
    let rules = sws_core::RelationshipType {
        name: "Rule".into(),
        forward_label: "rules".into(),
        inverse_label: "is ruled by".into(),
        directed: true,
        ..Default::default()
    };
    let rules = w.u.save_relationship_type(&rules).unwrap().id;
    let patch = sws_core::RelationshipPatch {
        from: Some("year 2".into()),
        to: Some("year 5".into()),
        status: Some("secret".into()),
        notes: Some("NOT IN THE FILE".into()),
        ..Default::default()
    };
    let add = |other: &str| w.u.add_relationship("canon", &maud, &rules, false, other);
    let made = add(&robin).unwrap().id;
    w.u.update_relationship("canon", &maud, &made, &patch)
        .unwrap();
    add(&hidden).unwrap();
    w.u.archive_entry(&hidden).unwrap();
    w.copy();
    let text = w.read("Maud.md");
    assert!(text.contains("\n## Relationships\n\n"), "{text}");
    assert!(
        text.contains("- Maud rules [Robin](<Robin.md>), from year 2 to year 5 (secret)\n"),
        "{text}"
    );
    assert!(text.contains("- Maud rules Hidden\n"), "{text}");
    assert!(!text.contains("NOT IN"));
    let line = "- Robin is ruled by [Maud](<Maud.md>), from year 2 to year 5 (secret)\n";
    assert!(w.read("Robin.md").contains(line));
}

#[test]
fn all_seven_worlds_are_copied_and_every_link_leads_to_a_file() {
    let worlds = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/worlds");
    let mut n = 0;
    for world in fs::read_dir(worlds).unwrap().map(|w| w.unwrap().path()) {
        if !world.is_dir() {
            continue;
        }
        n += 1;
        let tmp = tempfile::tempdir().unwrap();
        let dir = PathBuf::from(import(&world, tmp.path()).unwrap().path);
        let db = fs::read(dir.join("universe.sqlite")).unwrap();
        let report = copy_entries(&dir).unwrap();
        assert_eq!((&report.skipped, &report.left_alone), (&vec![], &vec![]));
        let u = Universe::open(&dir).unwrap();
        let categories = u.categories("canon").unwrap();
        let live: u32 = categories.iter().map(|c| c.count).sum();
        assert_eq!((report.entries, report.written), (live, live + 1));
        assert_eq!(files(&dir).len() as u32, live + 1);
        // A head has one value for each key, all of them in JSON.
        for text in files(&dir).values().filter(|t| t.starts_with(b"---")) {
            let text = std::str::from_utf8(text).unwrap();
            let head = text[4..].split_once("\n---\n").unwrap().0;
            let mut keys = BTreeSet::new();
            for line in head.lines().filter(|l| *l != "fields:") {
                let split = match line.strip_prefix("  ") {
                    Some(field) => 2 + field.find("\": ").unwrap() + 1,
                    None => line.find(':').unwrap(),
                };
                assert!(keys.insert(&line[..split]), "{line}");
                serde_json::from_str::<serde_json::Value>(&line[split + 1..]).unwrap();
            }
        }
        check_links(&dir);
        let again = copy_entries(&dir).unwrap();
        assert_eq!((again.written, again.removed), (0, 0));
        drop(u);
        assert!(db == fs::read(dir.join("universe.sqlite")).unwrap());
    }
    assert_eq!(n, 7);
}

// One test for each row of the first table: "Never harming a file".

#[test]
fn a_changed_file_stays_and_the_copy_goes_beside_it() {
    let w = world();
    let edda = w.add("Edda", None);
    w.add("Robin", None);
    w.write(&edda, "One");
    w.copy();
    let mine = w.read("Edda.md") + "mine";
    put(&w.at("Edda.md"), &mine);
    let link = format!("[Edda](swu://entity/{edda})");
    w.add("Later", None);
    w.write(&w.add("Linking", None), &link);
    let report = w.copy();
    assert_eq!(report.left_alone, ["Edda.md"]);
    assert_eq!(w.read("Edda.md"), mine);
    assert!(w.read("Edda (2).md").contains("One"));
    assert!(w.read("Linking.md").contains("(<Edda (2).md>)"));
    // Also when the entry changes, moves or goes.
    w.write(&edda, "Two");
    w.copy();
    w.rename(&edda, "Ida");
    let report = w.copy();
    assert_eq!(
        (report.removed, report.left_alone),
        (1, vec!["Edda.md".to_string()])
    );
    assert_eq!(w.read("Edda.md"), mine);
    assert!(!w.at("Edda (2).md").exists());
}

#[test]
fn the_authors_own_files_and_folders_stay_and_only_cost_the_name() {
    let w = world();
    let kings = w.folder("Kings", None);
    w.add("Osric", Some(&kings));
    let queens = w.folder("Queens", None);
    w.add("Edda", Some(&queens));
    w.add("Map", None);
    // One stands where a folder should be, one where a file should be; "Map.md" is even a folder.
    put(&w.at("Kings"), "a file");
    put(&w.at("Queens/edda.md"), "");
    put(&w.at("Queens/picture.png"), "png -->\n");
    put(&w.at("About these files.txt"), "about me");
    put(&w.at("Map.md/x.txt"), "x");
    fs::create_dir(w.at("Empty")).unwrap();
    let before = w.files();
    let report = w.copy();
    assert_eq!(
        report.left_alone,
        ["About these files.txt", "Kings", "Queens/edda.md"]
    );
    let after = w.files();
    assert!(before.iter().all(|(place, text)| &after[place] == text));
    for place in [
        "Kings (2)/Osric.md",
        "Queens/Edda (2).md",
        "Map (2).md",
        "About these files (2).txt",
    ] {
        assert!(after.contains_key(place), "{place}");
    }
    assert!(w.at("Empty").is_dir());
}

#[test]
fn moved_renamed_and_copied_files_belong_to_the_author() {
    let w = world();
    let id = w.add("Edda", None);
    w.add("Robin", None);
    w.add("Osric", None);
    w.copy();
    let text = w.read("Edda.md");
    fs::create_dir(w.at("Mine")).unwrap();
    fs::rename(w.at("Edda.md"), w.at("Mine/Edda.md")).unwrap();
    fs::rename(w.at("Robin.md"), w.at("My Robin.md")).unwrap();
    fs::copy(w.at("Osric.md"), w.at("Osric - copy.md")).unwrap();
    // The conflict copy of a synchronising program.
    fs::copy(w.at("Osric.md"), w.at("Osric-PC.md")).unwrap();
    assert_eq!(w.copy().written, 2);
    w.rename(&id, "Ida");
    w.copy();
    assert_eq!(w.read("Mine/Edda.md"), text);
    let all = [
        "Ida.md",
        "Mine/Edda.md",
        "My Robin.md",
        "Osric - copy.md",
        "Osric-PC.md",
        "Osric.md",
        "Robin.md",
    ];
    assert_eq!(w.places(), all);
}

#[test]
fn a_file_of_another_universe_is_not_the_apps() {
    let (a, b) = (world(), world());
    a.add("Edda", None);
    b.add("Edda", None);
    a.copy();
    let theirs = a.read("Edda.md");
    put(&b.at("Edda.md"), &theirs);
    assert_eq!(b.copy().left_alone, ["Edda.md"]);
    assert_eq!(b.read("Edda.md"), theirs);
}

#[test]
fn a_deleted_file_comes_back_and_the_entry_is_untouched() {
    let w = world();
    let id = w.add("Edda", None);
    w.write(&id, "One");
    w.copy();
    let text = w.read("Edda.md");
    fs::remove_file(w.at("Edda.md")).unwrap();
    assert_eq!(w.copy().written, 1);
    assert_eq!(w.read("Edda.md"), text);
    assert_eq!(w.u.entry("canon", &id).unwrap().unwrap().body_md, "One");
    fs::remove_dir_all(w.dir.join("Entries")).unwrap();
    assert_eq!(w.copy().written, 2);
}

#[test]
fn the_old_file_of_a_renamed_moved_archived_or_deleted_entry_goes() {
    let w = world();
    let (a, b) = (w.folder("A", None), w.folder("B", None));
    let inner = w.folder("Inner", Some(&a));
    let ids = ["Renamed", "Moved", "Archived", "Deleted"].map(|n| w.add(n, Some(&inner)));
    let stays = w.add("Stays", Some(&b));
    w.copy();
    w.rename(&ids[0], "New");
    w.file(&ids[1], Some(&b));
    w.u.archive_entry(&ids[2]).unwrap();
    w.u.archive_entry(&ids[3]).unwrap();
    w.u.delete_entry(&ids[3]).unwrap();
    let report = w.copy();
    assert_eq!((report.written, report.removed), (3, 4));
    assert_eq!(w.places(), ["A/Inner/New.md", "B/Moved.md", "B/Stays.md"]);
    // A folder goes if that leaves it empty, and only then.
    w.file(&ids[0], None);
    put(&w.at("B/mine.txt"), "mine");
    w.file(&ids[1], None);
    w.file(&stays, None);
    w.copy();
    assert_eq!(w.places(), ["B/mine.txt", "Moved.md", "New.md", "Stays.md"]);
    assert!(!w.at("A").exists());
}

#[test]
fn a_file_changed_in_the_very_moment_goes_back_where_it_was() {
    for obsolete in [false, true] {
        let w = world();
        let id = w.add("Edda", None);
        w.copy();
        match obsolete {
            true => w.rename(&id, "Ida"),
            false => w.write(&id, "Two"),
        }
        let edda = w.at("Edda.md");
        let watch = |what: &str, path: &Path| {
            if what == "move aside" && path == edda {
                fs::write(path, "mine")?;
            }
            Ok(())
        };
        let report = copy_entries_watched(&w.dir, &watch).unwrap();
        assert_eq!(w.read("Edda.md"), "mine");
        assert_eq!(report.skipped[0].file, "Edda.md");
        assert_eq!(report.left_alone, ["Edda.md"]);
        w.copy();
        assert_eq!(w.read("Edda.md"), "mine");
        let new = if obsolete { "Ida.md" } else { "Edda (2).md" };
        assert!(w.at(new).exists());
    }
}

#[test]
fn another_file_of_the_app_that_takes_the_place_in_the_very_moment_is_kept() {
    let w = world();
    let id = w.add("Edda", None);
    w.add("Robin", None);
    w.copy();
    w.write(&id, "Two");
    let (edda, robin) = (w.at("Edda.md"), w.read("Robin.md"));
    let watch = |what: &str, path: &Path| {
        if what == "move aside" && path == edda {
            fs::rename(w.at("Robin.md"), path)?;
        }
        Ok(())
    };
    let report = copy_entries_watched(&w.dir, &watch).unwrap();
    assert_eq!(report.left_alone, ["Edda.md"]);
    assert_eq!(w.read("Edda.md"), robin);
}

#[test]
fn an_old_file_that_cannot_be_replaced_is_not_called_the_authors() {
    for taken in [false, true] {
        let w = world();
        let id = w.add("Edda", None);
        w.copy();
        w.write(&id, "Two");
        let (edda, old, first) = (w.at("Edda.md"), w.read("Edda.md"), Cell::new(true));
        let watch = |what: &str, path: &Path| {
            if what == "link" && path == edda && first.replace(false) {
                match taken {
                    true => put(path, "mine"),
                    false => return Err(ErrorKind::InvalidInput.into()),
                }
            }
            if what == "copy" && path == edda && !taken {
                return Err(ErrorKind::PermissionDenied.into());
            }
            Ok(())
        };
        let report = copy_entries_watched(&w.dir, &watch).unwrap();
        assert_eq!(report.left_alone, Vec::<String>::new());
        assert_eq!(report.skipped[0].file, "Edda.md");
        assert_eq!(w.read("Edda.md"), if taken { "mine" } else { &old });
        assert_eq!(w.places(), ["Edda.md"]);
        w.copy();
        let new = if taken { "Edda (2).md" } else { "Edda.md" };
        assert!(w.read(new).contains("Two"));
    }
}

/// Only Windows can keep others from writing.
#[cfg(windows)]
#[test]
fn a_file_that_a_program_has_open_for_writing_stays_in_its_folder() {
    use std::io::{Seek, Write};
    for hard_links in [true, false] {
        for obsolete in [false, true] {
            let w = world();
            let kings = w.folder("Kings", None);
            let id = w.add("Edda", Some(&kings));
            w.add("Robin", None);
            w.copy();
            match obsolete {
                true => w.rename(&id, "Ida"),
                false => w.write(&id, "Two"),
            }
            let before = w.read("Kings/Edda.md");
            let mut open = fs::File::options()
                .write(true)
                .open(w.at("Kings/Edda.md"))
                .unwrap();
            let watch = |what: &str, _: &Path| match what {
                "link" if !hard_links => Err(ErrorKind::Unsupported.into()),
                _ => Ok(()),
            };
            for _ in 0..2 {
                let report = copy_entries_watched(&w.dir, &watch).unwrap();
                assert_eq!(report.skipped.len(), 1);
                assert_eq!(report.skipped[0].file, "Kings/Edda.md");
                assert_eq!(report.skipped[0].why, "another program is using it");
                assert_eq!(w.read("Kings/Edda.md"), before);
                assert!(!w.at("Edda.md").exists());
            }
            open.rewind().unwrap();
            open.set_len(0).unwrap();
            open.write_all(b"mine").unwrap();
            drop(open);
            copy_entries_watched(&w.dir, &watch).unwrap();
            assert_eq!(w.read("Kings/Edda.md"), "mine");
        }
    }
}

#[test]
fn an_unclosed_code_block_does_not_swallow_the_relationships() {
    for (body, end) in [
        ("One\n\n```rust\nlet x", "\nlet x\n```\n"),
        ("~~~~\n~~~\nx", "\nx\n~~~~\n"),
        ("```\nx\n```", "\nx\n```\n"),
        ("- a\n\n  ```\n  x", "\n  x\n"),
        ("`` ``` ``", "`` ``` ``\n"),
    ] {
        let w = world();
        let id = w.add("Edda", None);
        w.write(&id, body);
        w.copy();
        let text = w.read("Edda.md");
        assert!(text.contains(&format!("{end}\n<!-- ")), "{text}");
    }
}

#[test]
fn a_file_that_appears_in_the_very_moment_is_not_replaced() {
    for hard_links in [true, false] {
        let w = world();
        w.add("Edda", None);
        let edda = w.at("Edda.md");
        let watch = |what: &str, path: &Path| {
            if what == "link" && !hard_links {
                return Err(ErrorKind::Unsupported.into());
            }
            if path == edda {
                put(path, "mine");
            }
            Ok(())
        };
        let report = copy_entries_watched(&w.dir, &watch).unwrap();
        assert_eq!(report.skipped[0].why, "another file has taken its name");
        assert_eq!(w.read("Edda.md"), "mine");
        assert!(
            w.read("About these files.txt")
                .contains("- Edda.md: another file")
        );
        w.copy();
        assert_eq!(w.places(), ["Edda (2).md", "Edda.md"]);
    }
}

#[test]
fn it_works_on_a_drive_without_hard_links() {
    let w = world();
    let id = w.add("Edda", None);
    let watch = |what: &str, _: &Path| match what {
        "link" => Err(ErrorKind::Unsupported.into()),
        _ => Ok(()),
    };
    for body in ["One", "Two"] {
        w.write(&id, body);
        let report = copy_entries_watched(&w.dir, &watch).unwrap();
        assert_eq!((report.written, report.skipped), (2, vec![]));
        assert!(w.read("Edda.md").contains(body));
        w.settled(&[]);
    }
}

#[test]
fn what_a_crash_left_is_cleared_away_and_what_is_not_the_apps_comes_back() {
    let w = world();
    let osric = w.add("Osric", None);
    w.copy();
    let partial = w.dir.join("entries.partial");
    let name = |n: u32, name: &str| partial.join(format!("{n:024x} {name}"));
    fs::create_dir(&partial).unwrap();
    fs::copy(w.at("Osric.md"), name(1, "Osric.md")).unwrap();
    put(&name(2, "Osric.md"), "changed by the author");
    put(&name(3, "Osric.md"), "");
    put(&name(4, "New.md"), "half a fi");
    // New files of the app begin with "new-". Nothing but a file with exactly such a name is one.
    let new = |unique: &str| partial.join(format!("new-{unique} Edda.md"));
    put(&new(&"a1".repeat(12)), "unfinished");
    put(&new(&"a1".repeat(11)), "too short");
    put(&new(&"xy".repeat(12)), "no number");
    put(&new(&"b2".repeat(12)).join("y.txt"), "y");
    let elsewhere = w.dir.join("elsewhere");
    put(&elsewhere.join("z.txt"), "z");
    link(&elsewhere, &new(&"c3".repeat(12)));
    put(&partial.join("my own.txt"), "own");
    put(&name(5, "Folder/x.txt"), "x");
    w.write(&osric, "Two");
    let report = copy_entries(&w.dir).unwrap();
    assert_eq!(report.skipped, vec![]);
    assert!(!partial.exists());
    let texts: BTreeSet<Vec<u8>> = w.files().into_values().collect();
    for text in [
        "changed by the author",
        "",
        "half a fi",
        "own",
        "x",
        "too short",
        "no number",
        "y",
        "link",
    ] {
        assert!(texts.contains(text.as_bytes()), "{text:?}");
    }
    assert!(!texts.contains(&b"unfinished"[..]));
    assert_eq!(files_in(&elsewhere), ["z.txt"]);
    assert!(
        w.at("my own.txt").exists() && w.at("New.md").exists() && w.at("Folder/x.txt").exists()
    );
    let again = copy_entries(&w.dir).unwrap();
    assert_eq!((again.written, again.removed), (0, 0));
}

#[test]
fn a_new_file_that_a_crash_left_unfinished_does_not_become_the_authors() {
    let w = world();
    w.add("Edda", None);
    let crash = |what: &str, path: &Path| {
        if what == "write" {
            fs::write(path, "---\ntitle: \"Ed")?;
            resume_unwind(Box::new("stopped"));
        }
        Ok(())
    };
    let run = || copy_entries_watched(&w.dir, &crash);
    assert!(catch_unwind(AssertUnwindSafe(run)).is_err());
    w.copy();
    assert_eq!(w.places(), ["Edda.md"]);
}

#[test]
fn a_file_moved_aside_is_never_taken_for_an_unfinished_one() {
    let w = world();
    let id = w.add("Edda", None);
    w.copy();
    w.write(&id, "Two");
    // Its author writes to it when it is aside, and the app ends.
    let partial = w.dir.join("entries.partial");
    let crash = |what: &str, _: &Path| {
        if what == "link" {
            for name in files_in(&partial) {
                let path = partial.join(name);
                if !fs::read_to_string(&path)?.contains("Two") {
                    fs::write(path, "mine")?;
                }
            }
            resume_unwind(Box::new("stopped"));
        }
        Ok(())
    };
    let run = || copy_entries_watched(&w.dir, &crash);
    assert!(catch_unwind(AssertUnwindSafe(run)).is_err());
    copy_entries(&w.dir).unwrap();
    assert!(w.files().values().any(|text| text == b"mine"));
}

#[test]
fn a_folder_or_link_that_comes_back_takes_nobodys_place() {
    let w = world();
    let partial = w.dir.join("entries.partial");
    put(&partial.join("Kings/mine.txt"), "mine");
    let elsewhere = w.dir.join("elsewhere");
    put(&elsewhere.join("z.txt"), "z");
    link(&elsewhere, &partial.join("Road"));
    for taken in ["Kings", "Road"] {
        fs::create_dir_all(w.at(taken)).unwrap();
    }
    copy_entries(&w.dir).unwrap();
    assert_eq!(w.places(), ["Kings (2)/mine.txt", "Road (2)"]);
    assert!(w.at("Kings").is_dir() && w.at("Road").is_dir());
    assert!(!partial.exists());
}

/// A junction on Windows, where making other links needs special rights.
fn link(to: &Path, at: &Path) {
    #[cfg(windows)]
    assert!(
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([at, to])
            .output()
            .unwrap()
            .status
            .success()
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
}

#[test]
fn links_out_of_entries_are_never_followed() {
    let w = world();
    let kings = w.folder("Kings", None);
    let osric = w.add("Osric", Some(&kings));
    w.copy();
    // The author moves the folder elsewhere and leaves a link: its files even pass the check.
    let elsewhere = w.dir.join("elsewhere");
    fs::rename(w.at("Kings"), &elsewhere).unwrap();
    link(&elsewhere, &w.at("Kings"));
    let before = fs::read(elsewhere.join("Osric.md")).unwrap();
    w.write(&osric, "Two");
    let report = w.copy();
    assert_eq!(report.left_alone, ["Kings"]);
    assert_eq!(w.places(), ["Kings", "Kings (2)/Osric.md"]);
    w.rename(&osric, "Ida");
    w.copy();
    w.file(&osric, None);
    w.copy();
    assert!(w.at("Kings").exists());
    assert_eq!(fs::read(elsewhere.join("Osric.md")).unwrap(), before);
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 1);
}

#[test]
fn a_link_that_appears_in_the_very_moment_is_not_followed_either() {
    for step in 0.. {
        let w = world();
        let kings = w.folder("Kings", None);
        let ids = ["Osric", "Edda", "Ida"].map(|n| w.add(n, Some(&kings)));
        w.copy();
        w.write(&ids[0], "Two");
        w.rename(&ids[1], "Zoe");
        w.add("New", Some(&kings));
        let elsewhere = w.dir.join("elsewhere");
        let (left, before) = (Cell::new(step), Cell::new(vec![]));
        let watch = |_: &str, _: &Path| {
            if left.replace(left.get() - 1) == 0 && w.at("Kings").exists() {
                fs::rename(w.at("Kings"), &elsewhere)?;
                link(&elsewhere, &w.at("Kings"));
                before.set(files_in(&elsewhere));
            }
            Ok(())
        };
        copy_entries_watched(&w.dir, &watch).unwrap();
        if left.get() >= 0 {
            assert!(step > 10);
            break;
        }
        // Between the look and the change there is still one moment, in which one file of the app itself can go or come.
        let (before, after) = (before.take(), files_in(&elsewhere));
        let gone = before.iter().filter(|f| !after.contains(f)).count();
        let come = after.iter().filter(|f| !before.contains(f)).count();
        assert!(gone + come <= 1, "step {step}: {before:?}, {after:?}");
    }
}

fn files_in(dir: &Path) -> Vec<String> {
    let names = fs::read_dir(dir).unwrap().map(|f| f.unwrap().file_name());
    names.map(|n| n.into_string().unwrap()).collect()
}

#[test]
fn if_entries_itself_is_a_link_or_a_file_nothing_is_written() {
    for name in ["Entries", "entries.partial"] {
        let w = world();
        w.add("Edda", None);
        let elsewhere = w.dir.join("elsewhere");
        put(&elsewhere.join("mine.txt"), "mine");
        link(&elsewhere, &w.dir.join(name));
        let refused = |w: &World| {
            let e = copy_entries(&w.dir).unwrap_err();
            assert!(
                matches!(&e, CoreError::Refused(m) if m.contains(name)),
                "{e}"
            );
        };
        refused(&w);
        assert_eq!(files_in(&elsewhere), ["mine.txt"]);

        let w = world();
        put(&w.dir.join(name), "a file");
        refused(&w);
        assert_eq!(fs::read(w.dir.join(name)).unwrap(), b"a file");
    }
}

/// Only on Windows, which has the attribute that OneDrive uses.
#[cfg(windows)]
#[test]
fn a_file_that_is_only_in_the_cloud_is_not_fetched() {
    let w = world();
    let (edda, robin) = (w.add("Edda", None), w.add("Robin", None));
    w.add("Osric", None);
    w.copy();
    let offline = |place: &str, on: &str| {
        let attrib = std::process::Command::new("attrib")
            .arg(on)
            .arg(w.at(place))
            .status();
        assert!(attrib.unwrap().success());
    };
    for place in ["Edda.md", "Robin.md", "Osric.md"] {
        offline(place, "+O");
    }
    w.write(&edda, "Two");
    w.rename(&robin, "Zoe");
    let before = (w.read("Edda.md"), w.read("Robin.md"));
    let report = copy_entries(&w.dir).unwrap();
    let skipped: Vec<&str> = report.skipped.iter().map(|s| s.file.as_str()).collect();
    assert_eq!(skipped, ["Edda.md", "Robin.md"]);
    assert_eq!((w.read("Edda.md"), w.read("Robin.md")), before);
    offline("Edda.md", "-O");
    offline("Robin.md", "-O");
    w.copy();
    assert_eq!(w.places(), ["Edda.md", "Osric.md", "Zoe.md"]);
}

#[test]
fn a_locked_file_is_skipped_and_done_the_next_time() {
    let w = world();
    let (edda, robin) = (w.add("Edda", None), w.add("Robin", None));
    let folder = w.folder("folder", None);
    w.add("Ida", Some(&folder));
    w.copy();
    w.write(&edda, "Two");
    w.rename(&robin, "Zoe");
    w.u.rename_folder(&folder, "Folder").unwrap();
    let before = w.files();
    let locked = ["Edda.md", "Robin.md", "folder/Ida.md"];
    let lock = |place: &str| {
        #[cfg(windows)]
        return std::os::windows::fs::OpenOptionsExt::share_mode(fs::File::options().read(true), 0)
            .open(w.at(place))
            .unwrap();
        #[cfg(unix)]
        fs::set_permissions(
            w.at(place),
            std::os::unix::fs::PermissionsExt::from_mode(0o0),
        )
        .unwrap();
    };
    let locks = locked.map(lock);
    if cfg!(unix) && fs::read(w.at("Edda.md")).is_ok() {
        return; // root can read everything
    }
    let report = copy_entries(&w.dir).unwrap();
    let skipped: Vec<&str> = report.skipped.iter().map(|s| s.file.as_str()).collect();
    assert_eq!(skipped, locked);
    assert_eq!(report.left_alone, Vec::<String>::new());
    #[allow(clippy::drop_non_drop, dropping_copy_types)]
    drop(locks);
    #[cfg(unix)]
    for place in locked {
        fs::set_permissions(
            w.at(place),
            std::os::unix::fs::PermissionsExt::from_mode(0o644),
        )
        .unwrap();
    }
    for place in locked {
        assert_eq!(w.files()[place], before[place]);
    }
    w.copy();
    assert_eq!(w.places(), ["Edda.md", "Folder/Ida.md", "Zoe.md"]);
}

#[test]
fn a_file_marked_as_read_only_stays_as_it_is() {
    let w = world();
    let (edda, robin) = (w.add("Edda", None), w.add("Robin", None));
    w.add("Osric", None);
    w.copy();
    let read_only = |place: &str, on: bool| {
        let mut p = fs::metadata(w.at(place)).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(on);
        fs::set_permissions(w.at(place), p).unwrap();
    };
    for place in ["Edda.md", "Robin.md", "Osric.md"] {
        read_only(place, true);
    }
    w.write(&edda, "Two");
    w.rename(&robin, "Zoe");
    let before = (w.read("Edda.md"), w.read("Robin.md"));
    let report = copy_entries(&w.dir).unwrap();
    assert_eq!(report.skipped.len(), 2);
    assert!(
        report
            .skipped
            .iter()
            .all(|s| s.why == "it is marked as read-only")
    );
    assert_eq!((w.read("Edda.md"), w.read("Robin.md")), before);
    for place in ["Edda.md", "Robin.md", "Osric.md"] {
        read_only(place, false);
    }
    w.copy();
    assert_eq!(w.places(), ["Edda.md", "Osric.md", "Zoe.md"]);
}

#[cfg(unix)]
#[test]
fn a_folder_nobody_may_write_to_stops_the_run() {
    use std::os::unix::fs::PermissionsExt;
    let w = world();
    let id = w.add("Edda", None);
    w.copy();
    w.write(&id, "Two");
    let before = w.files();
    let set = |mode| fs::set_permissions(&w.dir, fs::Permissions::from_mode(mode)).unwrap();
    set(0o555);
    let denied = fs::write(w.dir.join("x"), "").is_err();
    let run = copy_entries(&w.dir);
    set(0o755);
    if denied {
        assert!(run.is_err());
        assert_eq!(w.files(), before);
    }
}

// The second table: names.

#[test]
fn any_name_makes_a_file_inside_entries() {
    let w = world();
    let long = "x".repeat(300);
    let names = [
        (r"..\..\x", "....x.md"),
        ("../../y", "....y.md"),
        ("..", "Untitled.md"),
        ("???", "Untitled (2).md"),
        ("CON", "CON_.md"),
        ("nul.x", "nul_.x.md"),
        ("COM¹", "COM¹_.md"),
        ("a:b. .", "ab.md"),
        ("Эдда", "Эдда.md"),
        ("حكاية", "حكاية.md"),
        ("50%25 `x` #1 [&amp;]", "50%25 `x` #1 [&amp;].md"),
        (&long, &format!("{}.md", "x".repeat(80))),
        (&"語".repeat(300), &format!("{}.md", "語".repeat(66))),
    ];
    let ids: Vec<String> = names.iter().map(|(name, _)| w.add(name, None)).collect();
    let links = ids.iter().map(|id| format!("[x](swu://entity/{id})\n"));
    w.write(&ids[4], &links.collect::<String>());
    let folder = w.folder(r"..\..\up", None);
    let inner = w.folder("aux", Some(&folder));
    let deep = w.add("Deep", Some(&inner));
    w.write(
        &deep,
        &format!("[x](swu://entity/{}) [y](swu://entity/{deep})", ids[10]),
    );
    w.copy();
    let mut want: Vec<String> = names.iter().map(|(_, place)| place.to_string()).collect();
    want.push("....up/aux_/Deep.md".into());
    want.sort();
    assert_eq!(w.places(), want);
    assert_eq!(check_links(&w.dir), names.len() + 2);
    let mut beside = files_in(&w.dir);
    beside.retain(|n| !n.starts_with("universe.sqlite"));
    beside.sort();
    assert_eq!(beside, ["Entries", "assets"]);
}

#[test]
fn names_that_are_the_same_on_disk_get_numbers_and_the_older_one_keeps_its_own() {
    let w = world();
    let first = w.add("Edda", None);
    w.add("edda", None);
    w.add("Edda (2)", None);
    w.add("ΣΊΣΥΦΟΣ", None);
    w.add("σίσυφος", None);
    let (a, b) = (w.folder("a?", None), w.folder("A", None));
    w.add("One", Some(&a));
    w.add("Two", Some(&b));
    // A folder with the name of a file.
    let c = w.folder("Edda.md", None);
    w.add("Three", Some(&c));
    w.copy();
    let mut want = vec![
        "A (2)/Two.md",
        "Edda (2) (2).md",
        "Edda (2).md",
        "Edda.md/Three.md",
        "a/One.md",
        "edda (3).md",
        "ΣΊΣΥΦΟΣ.md",
        "σίσυφος (2).md",
    ];
    want.sort();
    assert_eq!(w.places(), want);
    assert!(w.read("Edda (2).md").contains(&first));
}

#[test]
fn a_change_of_big_and_small_letters_renames_files_and_folders() {
    let w = world();
    let folder = w.folder("kings", None);
    let id = w.add("edda", Some(&folder));
    let other = w.add("Osric", Some(&folder));
    w.copy();
    w.rename(&id, "Edda");
    w.copy();
    assert_eq!(w.places(), ["kings/Edda.md", "kings/Osric.md"]);
    w.u.rename_folder(&folder, "Kings").unwrap();
    w.copy();
    assert_eq!(w.places(), ["Kings/Edda.md", "Kings/Osric.md"]);
    // With something of the author's in it, the folder stays as it is.
    put(&w.at("Kings/mine.txt"), "mine");
    w.u.rename_folder(&folder, "KINGS").unwrap();
    w.write(&other, &format!("[x](swu://entity/{id})"));
    w.copy();
    assert_eq!(
        w.places(),
        ["Kings/Edda.md", "Kings/Osric.md", "Kings/mine.txt"]
    );
}

#[test]
fn swapped_names_and_folders_that_take_each_others_names() {
    let w = world();
    let (a, b) = (w.add("Maud", None), w.add("Robin", None));
    let folders = ["A", "B", "C"].map(|n| w.folder(n, None));
    for (i, folder) in folders.iter().enumerate() {
        w.add(&format!("In {i}"), Some(folder));
        w.add("Same", Some(folder));
    }
    w.copy();
    w.rename(&a, "Robin");
    w.rename(&b, "Maud");
    for (folder, name) in [(0, "x"), (1, "A"), (2, "B"), (0, "C")] {
        w.u.rename_folder(&folders[folder], name).unwrap();
    }
    w.copy();
    let want = [
        "A/In 1.md",
        "A/Same.md",
        "B/In 2.md",
        "B/Same.md",
        "C/In 0.md",
        "C/Same.md",
        "Maud.md",
        "Robin.md",
    ];
    assert_eq!(w.places(), want);
    // The order of making them decides: "Robin" is the first entry now.
    assert!(w.read("Robin.md").contains(&a) && w.read("Maud.md").contains(&b));
    // A folder goes into one that was inside it.
    w.u.move_to_folder(&[], &[folders[1].clone()], Some(&folders[0]))
        .unwrap();
    w.copy();
    w.u.move_to_folder(&[], &[folders[1].clone()], None)
        .unwrap();
    w.u.move_to_folder(&[], &[folders[0].clone()], Some(&folders[1]))
        .unwrap();
    w.copy();
    assert!(w.at("A/C/In 0.md").exists() && !w.at("C").exists());
}

#[test]
fn a_file_goes_further_up_if_the_path_would_be_too_long() {
    let w = world();
    let mut parent = None;
    for n in 0..6 {
        parent = Some(w.folder(&format!("{n}{}", "x".repeat(40)), parent.as_deref()));
    }
    let deep = w.add("Deep", parent.as_deref());
    w.write(&w.add("Top", None), &format!("[d](swu://entity/{deep})"));
    w.copy();
    let place = w.places().remove(0);
    assert!(
        place.ends_with("/Deep.md") && place.matches('/').count() < 6,
        "{place}"
    );
    assert!(w.at(&place).as_os_str().len() <= 240);
    assert_eq!(check_links(&w.dir), 1);
    assert!(
        w.read("About these files.txt")
            .contains(&format!("- {place}, instead of in 0x"))
    );
}

#[test]
fn a_damaged_type_or_folder_does_not_stop_the_copy() {
    let w = world();
    let folder = w.folder("Loop", None);
    w.add("Edda", Some(&folder));
    let db = rusqlite::Connection::open(w.dir.join("universe.sqlite")).unwrap();
    db.execute_batch(
        "UPDATE folder SET parent_id = id; UPDATE entity_type SET schema_json = '{\"fields\": 1}'",
    )
    .unwrap();
    w.copy();
    assert_eq!(w.places(), ["Loop/Edda.md"]);
}

// Stopping, and the author at work, between any two steps.

/// A world whose next run makes, replaces, moves and removes files and folders, with files of the author's in it.
fn busy() -> World {
    let w = world();
    let (a, b) = (w.folder("a", None), w.folder("B", None));
    let ids = ["Edda", "Robin", "Osric", "Ida", "Maud"].map(|n| w.add(n, Some(&a)));
    w.add("Edda", Some(&b));
    let small = w.folder("small", None);
    w.add("Alone", Some(&small));
    w.copy();
    w.u.rename_folder(&small, "Small").unwrap();
    put(&w.at("a/mine.txt"), "mine");
    put(&w.at("B/Edda.md"), "my Edda");
    w.write(&ids[0], &format!("[x](swu://entity/{})", ids[1]));
    w.rename(&ids[1], "Zoe");
    w.file(&ids[2], None);
    w.u.archive_entry(&ids[3]).unwrap();
    w.rename(&ids[4], "maud");
    let c = w.folder("C", Some(&b));
    w.add("New", Some(&c));
    w
}

/// Runs `at` just before step `step`. Returns whether there was such a step, and the run.
fn at_step(
    dir: &Path,
    step: usize,
    at: impl Fn() -> io::Result<()>,
) -> (bool, Option<Result<CopyReport, CoreError>>) {
    let n = Cell::new(0);
    let watch = |_: &str, _: &Path| match n.replace(n.get() + 1) == step {
        true => at(),
        false => Ok(()),
    };
    let run = catch_unwind(AssertUnwindSafe(|| copy_entries_watched(dir, &watch)));
    (n.get() > step, run.ok())
}

#[test]
fn stopped_at_any_step_the_next_runs_end_the_same_and_the_authors_files_stand() {
    let w = busy();
    let whole = {
        let tmp = tempfile::tempdir().unwrap();
        copy_folder(&w.dir, tmp.path());
        copy_entries(tmp.path()).unwrap();
        files(tmp.path())
    };
    let last = (0..)
        .find(|step| {
            let mut going_on = true;
            // The process ends; or the disk is full, or the step fails in some other way.
            for how in [
                None,
                Some(ErrorKind::StorageFull),
                Some(ErrorKind::PermissionDenied),
            ] {
                let tmp = tempfile::tempdir().unwrap();
                copy_folder(&w.dir, tmp.path());
                let (reached, run) = at_step(tmp.path(), *step, || match how {
                    None => resume_unwind(Box::new("stopped")),
                    Some(kind) => Err(kind.into()),
                });
                going_on = reached;
                let mine = |all: &BTreeMap<String, Vec<u8>>| {
                    assert_eq!(all["a/mine.txt"], b"mine", "step {step}, {how:?}");
                    assert_eq!(all["B/Edda.md"], b"my Edda", "step {step}, {how:?}");
                };
                mine(&files(tmp.path()));
                if !reached {
                    break;
                }
                assert_eq!(run.is_none(), how.is_none());
                // An empty folder that was left behind keeps its old big and small letters for one more run.
                copy_entries(tmp.path()).unwrap();
                mine(&files(tmp.path()));
                assert_eq!(files(tmp.path()).len(), whole.len());
                copy_entries(tmp.path()).unwrap();
                let report = copy_entries(tmp.path()).unwrap();
                assert_eq!(
                    (report.written, report.removed, report.skipped),
                    (0, 0, vec![])
                );
                assert!(!tmp.path().join("entries.partial").exists());
                let all = files(tmp.path());
                assert_eq!(all, whole, "step {step}, {how:?}");
            }
            !going_on
        })
        .unwrap();
    assert!(last > 30, "only {last} steps");
    assert_eq!(whole.len(), 10);
}

#[test]
fn whatever_the_author_writes_between_two_steps_is_kept() {
    let start = busy();
    for step in 0.. {
        let tmp = tempfile::tempdir().unwrap();
        copy_folder(&start.dir, tmp.path());
        let written = std::cell::RefCell::new(BTreeSet::new());
        let (reached, run) = at_step(tmp.path(), step, || {
            // Every file there is gets a text of its own, and new ones come where the app is about to write.
            let mut places: Vec<String> = files(tmp.path()).into_keys().collect();
            places
                .extend(["a/Zoe.md", "Osric.md", "B/C/New.md", "B/Edda (2).md"].map(String::from));
            for place in places {
                let text = format!("{place} by the author");
                put(&tmp.path().join("Entries").join(&place), &text);
                written.borrow_mut().insert(text.into_bytes());
            }
            Ok(())
        });
        if !reached {
            assert!(step > 30);
            break;
        }
        run.unwrap().unwrap();
        copy_entries(tmp.path()).unwrap();
        let texts: BTreeSet<Vec<u8>> = files(tmp.path()).into_values().collect();
        let lost: Vec<_> = written.borrow().difference(&texts).cloned().collect();
        assert!(lost.is_empty(), "step {step}: {lost:?}");
        assert!(!tmp.path().join("entries.partial").exists());
    }
}

const NAMES: [&str; 8] = [
    "Edda.md",
    "edda.md",
    "Edda (2).md",
    "Robin.md",
    "a",
    "A",
    "About these files.txt",
    "x.txt",
];

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    #[test]
    fn whatever_files_stand_there_none_that_the_app_did_not_write_changes(
        theirs in prop::collection::vec((prop::collection::vec(0..NAMES.len(), 1..4), 0..6u8, any::<[u8; 4]>()), 0..14),
        changes in prop::collection::vec((0..6u8, 0..5usize, 0..3usize), 0..10),
        stop in prop::option::of(0..60usize),
    ) {
        let w = world();
        let folders = [w.folder("a", None), w.folder("Edda.md", None)];
        let ids = ["Edda", "Robin", "x", "edda", "Robin"].map(|n| w.add(n, None));
        w.file(&ids[1], Some(&folders[0]));
        w.file(&ids[2], Some(&folders[1]));
        w.copy();
        let of_the_app = w.files();

        for (path, kind, bytes) in theirs {
            let path = path.iter().map(|n| NAMES[*n]).collect::<Vec<_>>().join("/");
            let at = w.at(&path);
            if fs::create_dir_all(at.parent().unwrap()).is_err() || at.is_dir() {
                continue;
            }
            let some = of_the_app.values().nth(usize::from(bytes[0]) % of_the_app.len()).unwrap();
            let text = match kind {
                0 => bytes.to_vec(),
                1 => vec![],
                2 => some.clone(), // a copy of one of the app's files, perhaps in its own place
                3 => some[..some.len() - 1].to_vec(),
                4 => [&bytes[..], some].concat(),
                _ => String::from_utf8_lossy(some).replace("Edda", "edda").into_bytes(),
            };
            fs::write(at, text).unwrap();
        }
        // Those that aren't as the app wrote them there.
        let mut theirs = w.files();
        theirs.retain(|place, text| of_the_app.get(place) != Some(text));

        for (what, n, to) in changes {
            let id = &ids[n];
            match what {
                0 => w.rename(id, ["Edda", "x", "Robin"][to]),
                1 => w.file(id, folders.get(to).map(String::as_str)),
                2 => w.write(id, &format!("[x](swu://entity/{})", ids[to])),
                3 => w.u.archive_entry(id).unwrap(),
                4 => w.u.restore_entry(id).unwrap(),
                _ => drop(w.u.rename_folder(&folders[n % 2], ["A", "b", "Edda.MD"][to])),
            }
        }
        if let Some(step) = stop {
            at_step(&w.dir, step, || resume_unwind(Box::new("stopped")));
            // Folders can need a second run to get their new big and small letters.
            copy_entries(&w.dir).unwrap();
        }
        let report = copy_entries(&w.dir).unwrap();
        prop_assert_eq!(&report.skipped, &vec![]);
        let after = w.files();
        for (place, text) in &theirs {
            prop_assert_eq!(after.get(place), Some(text), "{}", place);
        }
        // And the copy is whole.
        prop_assert_eq!(after.len() - theirs.len(), report.entries as usize + 1);
        check_links_but(&w.dir, &theirs);
        w.settled(&report.left_alone);
    }
}
