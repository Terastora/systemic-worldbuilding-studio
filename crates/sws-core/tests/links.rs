//! Links in the text (#20): reference rows, renames, link targets and the finder.

use std::path::Path;

use rusqlite::Connection;
use sws_core::{Entry, EntryPatch, Universe};

fn db(dir: &Path) -> Connection {
    Connection::open(dir.join("universe.sqlite")).unwrap()
}

/// One type, "Pages", and an alternate timeline that branches from canon.
fn world(dir: &Path) -> (Universe, String) {
    let u = Universe::create(dir, "T").unwrap();
    let pages = u.create_type("Pages", None).unwrap();
    db(dir)
        .execute(
            "INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 0)",
            [],
        )
        .unwrap();
    (u, pages.id)
}

fn write(u: &Universe, timeline: &str, id: &str, body: &str) -> Entry {
    let patch = EntryPatch {
        body_md: Some(body.into()),
        ..Default::default()
    };
    u.update_entry(timeline, id, &patch).unwrap().entry
}

fn rename(u: &Universe, timeline: &str, id: &str, name: &str) {
    let patch = EntryPatch {
        name: Some(name.into()),
        ..Default::default()
    };
    u.update_entry(timeline, id, &patch).unwrap();
}

fn body(u: &Universe, timeline: &str, id: &str) -> String {
    u.entry(timeline, id).unwrap().unwrap().body_md
}

fn linked_from(u: &Universe, timeline: &str, id: &str) -> Vec<String> {
    let e = u.entry(timeline, id).unwrap().unwrap();
    e.linked_from.into_iter().map(|s| s.name).collect()
}

fn link(label: &str, id: &str) -> String {
    format!("[{label}](swu://entity/{id})")
}

#[test]
fn links_in_the_text_become_backlinks_and_go_when_removed() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, pages) = world(tmp.path());
    let ilse = u.create_entry(&pages, "canon", "Ilse").unwrap().id;
    let salt = u.create_entry(&pages, "canon", "Saltmarch").unwrap().id;
    let text = format!(
        "Ruled {} and {} and {}.\n\n```\n{}\n```",
        link("the coast", &salt),
        link("it", &salt),
        link("a stranger", "no-such-id"),
        link("code", &ilse)
    );
    let saved = write(&u, "canon", &ilse, &text);
    assert_eq!(saved.body_md, text, "the text is stored as written");
    assert_eq!(linked_from(&u, "canon", &salt), ["Ilse"]);
    let targets: Vec<_> = saved
        .links
        .iter()
        .map(|l| (l.name.as_str(), l.type_name.as_str()))
        .collect();
    assert_eq!(targets, [("Saltmarch", "Pages")]);

    // A save that leaves the body alone keeps the links.
    rename(&u, "canon", &ilse, "Ilse Varn");
    assert_eq!(linked_from(&u, "canon", &salt), ["Ilse Varn"]);

    // The link protects its target from deletion.
    u.archive_entry(&salt).unwrap();
    let outcome = u.delete_entry(&salt).unwrap();
    assert!(!outcome.deleted);
    assert_eq!(outcome.referrers[0].via, "link in the text");
    assert!(
        u.entry("canon", &ilse).unwrap().unwrap().links.is_empty(),
        "an archived target is not a live link"
    );
    u.restore_entry(&salt).unwrap();

    write(&u, "canon", &ilse, "No links.");
    assert!(linked_from(&u, "canon", &salt).is_empty());
}

#[test]
fn the_first_edit_in_an_alternate_timeline_keeps_the_links() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, pages) = world(tmp.path());
    let ilse = u.create_entry(&pages, "canon", "Ilse").unwrap().id;
    let salt = u.create_entry(&pages, "canon", "Saltmarch").unwrap().id;
    write(&u, "canon", &ilse, &link("Saltmarch", &salt));
    db(tmp.path())
        .execute(
            "INSERT INTO reference(source_kind, source_id, target_id, kind)
             SELECT 'entity_version', vid, ?2, 'mention' FROM entity_version WHERE entity_id = ?1",
            [&ilse, &salt],
        )
        .unwrap();
    let patch = EntryPatch {
        summary: Some("Exiled".into()),
        ..Default::default()
    };
    assert!(
        u.update_entry("alt", &ilse, &patch)
            .unwrap()
            .entry
            .own_version
    );
    assert_eq!(linked_from(&u, "alt", &salt), ["Ilse"]);
    let kinds: Vec<String> = db(tmp.path())
        .prepare(
            "SELECT r.kind FROM reference r JOIN entity_version v ON v.vid = CAST(r.source_id AS INTEGER)
             WHERE v.timeline_id = 'alt' ORDER BY r.kind",
        )
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(kinds, ["body_link", "mention"]);

    write(&u, "alt", &ilse, "Never ruled.");
    assert_eq!(
        linked_from(&u, "canon", &salt),
        ["Ilse"],
        "canon keeps its link"
    );
}

#[test]
fn renaming_updates_link_text_that_was_the_old_name_and_nothing_else() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, pages) = world(tmp.path());
    let ilse = u.create_entry(&pages, "canon", "Ilse Varn").unwrap().id;
    let salt = u.create_entry(&pages, "canon", "Saltmarch").unwrap().id;
    let other = u.create_entry(&pages, "canon", "Other").unwrap().id;
    write(
        &u,
        "canon",
        &salt,
        &format!(
            "* {} and **{}** and {}\n\n\nIlse Varn, {}",
            link("Ilse Varn", &ilse),
            link("Ilse Varn", &ilse),
            link("the queen", &ilse),
            link("Ilse Varn", &other)
        ),
    );
    rename(&u, "canon", &ilse, "Ilse [the *Bold*]");
    let new = r"Ilse \[the \*Bold\*\]";
    assert_eq!(
        body(&u, "canon", &salt),
        format!(
            "* {} and **{}** and {}\n\n\nIlse Varn, {}",
            link(new, &ilse),
            link(new, &ilse),
            link("the queen", &ilse),
            link("Ilse Varn", &other)
        )
    );
    // The escaped text still counts as the name, and links still point at the entry.
    rename(&u, "canon", &ilse, "Ilse");
    assert!(body(&u, "canon", &salt).starts_with(&format!("* {}", link("Ilse", &ilse))));
    assert_eq!(linked_from(&u, "canon", &ilse), ["Saltmarch"]);
    // A blank name leaves the text readable.
    rename(&u, "canon", &ilse, " ");
    assert!(body(&u, "canon", &salt).contains(&link("Ilse", &ilse)));
}

#[test]
fn an_entrys_own_links_to_itself_follow_its_rename() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, pages) = world(tmp.path());
    let ilse = u.create_entry(&pages, "canon", "Ilse").unwrap().id;
    write(&u, "canon", &ilse, &link("Ilse", &ilse));
    let patch = EntryPatch {
        name: Some("Ilsa".into()),
        body_md: Some(format!("{}!", link("Ilse", &ilse))),
        ..Default::default()
    };
    let saved = u.update_entry("canon", &ilse, &patch).unwrap().entry;
    assert_eq!(saved.body_md, format!("{}!", link("Ilsa", &ilse)));
    assert!(saved.linked_from.is_empty());
}

#[test]
fn a_rename_reaches_every_timeline_that_shows_the_new_name() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, pages) = world(tmp.path());
    let ilse = u.create_entry(&pages, "canon", "Ilse").unwrap().id;
    let salt = u.create_entry(&pages, "canon", "Saltmarch").unwrap().id;
    let hall = u.create_entry(&pages, "canon", "Hall").unwrap().id;
    write(&u, "canon", &salt, &link("Ilse", &ilse));
    write(&u, "canon", &hall, &link("Ilse", &ilse));
    write(&u, "alt", &hall, &format!("Alt {}", link("Ilse", &ilse)));

    // Alt still inherits Ilse from canon, so its own text follows a canon rename.
    rename(&u, "canon", &ilse, "Ilsa");
    assert_eq!(
        body(&u, "alt", &hall),
        format!("Alt {}", link("Ilsa", &ilse))
    );

    // Renamed only in alt: canon's stored text stays, but alt shows its own name for inherited text.
    rename(&u, "alt", &ilse, "Exile");
    assert_eq!(body(&u, "canon", &salt), link("Ilsa", &ilse));
    assert_eq!(body(&u, "alt", &salt), link("Exile", &ilse));
    assert_eq!(
        body(&u, "alt", &hall),
        format!("Alt {}", link("Exile", &ilse))
    );

    // Copying the inherited text into alt keeps what alt showed; canon renames no longer reach it.
    let patch = EntryPatch {
        summary: Some("s".into()),
        ..Default::default()
    };
    u.update_entry("alt", &salt, &patch).unwrap();
    rename(&u, "canon", &ilse, "Ilse II");
    assert_eq!(body(&u, "alt", &salt), link("Exile", &ilse));
    assert_eq!(body(&u, "canon", &salt), link("Ilse II", &ilse));
}

#[test]
fn entries_are_found_by_name_or_alias_in_the_timeline() {
    let tmp = tempfile::tempdir().unwrap();
    let (u, pages) = world(tmp.path());
    let ilse = u.create_entry(&pages, "canon", "Ilse Varn").unwrap().id;
    let tide = u.create_entry(&pages, "canon", "Tide Council").unwrap().id;
    let gone = u.create_entry(&pages, "canon", "Ilse the Lost").unwrap().id;
    u.create_entry(&pages, "alt", "Ilse of Alt").unwrap();
    u.set_aliases(&tide, &["The Nine".into()]).unwrap();
    u.archive_entry(&gone).unwrap();
    write(&u, "canon", &tide, "Mentions Ilse only in its text.");
    let find = |tl: &str, text: &str| -> Vec<String> {
        let found = u.find_entries(tl, text, &[]).unwrap();
        found.into_iter().map(|t| t.name).collect()
    };
    assert_eq!(find("canon", "il"), ["Ilse Varn"]);
    assert_eq!(find("canon", "VAR"), ["Ilse Varn"]);
    assert_eq!(find("canon", "the ni"), ["Tide Council"]);
    assert_eq!(find("alt", "ilse"), ["Ilse of Alt", "Ilse Varn"]);
    let hit = &u.find_entries("canon", "nine", &[]).unwrap()[0];
    assert_eq!(
        (hit.id.as_str(), hit.type_name.as_str()),
        (tide.as_str(), "Pages")
    );
    assert_eq!(hit.aliases, ["The Nine"]);
    for odd in ["", "  ", "\"", "- *", "a\" OR name:x", "(", "NOT"] {
        assert!(find("canon", odd).is_empty(), "{odd:?}");
    }
    rename(&u, "alt", &ilse, "Exile");
    assert_eq!(find("alt", "exi"), ["Exile"]);
    assert!(find("canon", "exi").is_empty());
    for n in 0..12 {
        u.create_entry(&pages, "canon", &format!("House {n}"))
            .unwrap();
    }
    assert_eq!(find("canon", "house").len(), 8);
}
