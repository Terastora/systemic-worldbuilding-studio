//! The fact box of an entry's page (#19): its caption and headings, the pictures in it, and links in its texts.

use rusqlite::Connection;
use serde_json::{Value, json};
use sws_core::{AttachmentEdit, Entry, EntryPatch, FieldDef, Framing, Universe, Upload};

struct World {
    dir: tempfile::TempDir,
    u: Universe,
    people: String,
}

fn field(key: &str, kind: &str, group: &str) -> FieldDef {
    let f = json!({"id": key, "key": key, "label": key, "kind": kind, "group": group});
    serde_json::from_value(f).unwrap()
}

/// People with a motto in several lines and a home, and an alternate timeline.
fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut u = Universe::create(dir.path(), "T").unwrap();
    let people = u.create_type("People", None).unwrap().id;
    let fields = [
        field("deeds", "rich_text", "Deeds"),
        field("home", "reference", ""),
        field("note", "text", ""),
    ];
    u.apply_type_change(&people, &fields, 1).unwrap();
    let w = World { dir, u, people };
    w.db()
        .execute(
            "INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 0)",
            [],
        )
        .unwrap();
    w
}

impl World {
    fn db(&self) -> Connection {
        Connection::open(self.dir.path().join("universe.sqlite")).unwrap()
    }
    fn add(&self, name: &str) -> String {
        self.u.create_entry(&self.people, "canon", name).unwrap().id
    }
    /// A minute goes by: the next change is another save.
    fn pass(&self) {
        self.db()
            .execute("UPDATE revision SET changed_at = strftime('%Y-%m-%dT%H:%M:%fZ', changed_at, '-1 minutes')", [])
            .unwrap();
    }
    fn save(&self, timeline: &str, id: &str, patch: Value) -> Entry {
        self.pass();
        let patch: EntryPatch = serde_json::from_value(patch).unwrap();
        self.u.update_entry(timeline, id, &patch).unwrap().entry
    }
    fn entry(&self, timeline: &str, id: &str) -> Entry {
        self.u.entry(timeline, id).unwrap().unwrap()
    }
    fn deeds(&self, timeline: &str, id: &str) -> String {
        let values: Value = serde_json::from_str(&self.entry(timeline, id).attributes).unwrap();
        values["deeds"].as_str().unwrap().into()
    }
}

fn link(label: &str, id: &str) -> String {
    format!("[{label}](swu://entity/{id})")
}
fn deeds(text: &str) -> Value {
    json!({"attributes": json!({"deeds": text}).to_string()})
}
fn names<'a>(list: impl IntoIterator<Item = &'a String>) -> Vec<&'a str> {
    list.into_iter().map(String::as_str).collect()
}

#[test]
fn links_in_the_caption_and_in_several_lines_are_links() {
    let w = world();
    let (ilse, salt, oren) = (w.add("Ilse"), w.add("Saltmarch"), w.add("Oren"));
    w.save(
        "canon",
        &ilse,
        deeds(&format!("- took {}", link("Saltmarch", &salt))),
    );
    let caption = format!("Beside {}", link("Oren", &oren));
    let e = w.save("canon", &ilse, json!({"box_caption": caption}));
    assert_eq!(e.box_caption, caption);
    let mut live = names(e.links.iter().map(|l| &l.name));
    live.sort();
    assert_eq!(live, ["Oren", "Saltmarch"]);
    for id in [&salt, &oren] {
        assert_eq!(
            names(w.entry("canon", id).linked_from.iter().map(|l| &l.name)),
            ["Ilse"]
        );
    }

    // A new name is followed in both, and what the author worded stays.
    w.save("canon", &salt, json!({"name": "Salt \"&\" Sea"}));
    w.save("canon", &oren, json!({"name": "Oren the Elder"}));
    assert_eq!(
        w.deeds("canon", &ilse),
        format!("- took {}", link("Salt \"&\" Sea", &salt))
    );
    assert_eq!(
        w.entry("canon", &ilse).box_caption,
        format!("Beside {}", link("Oren the Elder", &oren))
    );

    // They protect what they lead to, and say from where.
    for (id, via) in [(&salt, "field deeds"), (&oren, "caption of the fact box")] {
        w.u.archive_entry(id).unwrap();
        let kept = w.u.delete_entry(id).unwrap();
        assert!(!kept.deleted);
        assert_eq!(kept.referrers[0].via, via);
    }
    w.save(
        "canon",
        &ilse,
        json!({"box_caption": "", "attributes": "{}"}),
    );
    for id in [&salt, &oren] {
        assert!(w.u.delete_entry(id).unwrap().deleted);
    }
}

#[test]
fn links_in_fields_of_an_older_export_are_links() {
    let w = world();
    let (ilse, salt) = (w.add("Ilse"), w.add("Saltmarch"));
    w.save("canon", &ilse, deeds(&link("Saltmarch", &salt)));
    let made = sws_core::export(w.dir.path(), None, false).unwrap();
    let file = std::path::Path::new(&made.path).join("universe.json");
    let mut old: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    old["format_version"] = 7.into();
    old.as_object_mut().unwrap().remove("calendars");
    old["references"] = json!([]);
    for row in old["entity_versions"].as_array_mut().unwrap() {
        let row = row.as_object_mut().unwrap();
        row.remove("box_caption");
        row.remove("author_notes");
    }
    std::fs::write(&file, old.to_string()).unwrap();
    let to = tempfile::tempdir().unwrap();
    let info = sws_core::import(std::path::Path::new(&made.path), to.path()).unwrap();
    let u = Universe::open(std::path::Path::new(&info.path)).unwrap();
    let links = u.entry("canon", &ilse).unwrap().unwrap().links;
    assert_eq!(names(links.iter().map(|l| &l.name)), ["Saltmarch"]);
}

#[test]
fn a_picture_in_the_caption_or_a_field_is_in_use_now_and_in_the_history() {
    let w = world();
    let ilse = w.add("Ilse");
    let mut files = vec![];
    for n in 0..2u8 {
        let bytes = [b"%PDF-1.7".as_slice(), &[n]].concat();
        let list =
            w.u.attach(&ilse, &Upload::read(&format!("{n}.pdf"), &bytes).unwrap())
                .unwrap();
        files.push(list.last().unwrap().sha256.clone());
    }
    w.u.set_attachments(&ilse, &files, &[]).unwrap();
    assert_eq!(w.u.unused_files().unwrap().count, 2);
    let shown = |sha: &str| format!("![\"x\"](swu://asset/{sha})");
    let mut patch = deeds(&shown(&files[0]));
    patch["box_caption"] = shown(&files[1]).into();
    w.save("canon", &ilse, patch);
    assert_eq!(w.u.unused_files().unwrap().count, 0);
    let made = sws_core::export(w.dir.path(), None, false).unwrap();
    assert_eq!(made.pictures, 2);
    w.save(
        "canon",
        &ilse,
        json!({"box_caption": "", "attributes": "{}"}),
    );
    assert_eq!(w.u.unused_files().unwrap().count, 0);
}

#[test]
fn an_archived_link_has_its_name_and_a_missing_one_none() {
    let w = world();
    let (ilse, salt) = (w.add("Ilse"), w.add("Saltmarch"));
    w.save(
        "canon",
        &ilse,
        json!({"attributes": json!({"home": salt}).to_string()}),
    );
    assert_eq!(w.entry("canon", &ilse).archived_links, []);
    w.u.archive_entry(&salt).unwrap();
    let e = w.entry("canon", &ilse);
    assert_eq!(e.links, []);
    assert_eq!(
        names(e.archived_links.iter().map(|l| &l.name)),
        ["Saltmarch"]
    );
    let e = w.save(
        "canon",
        &ilse,
        json!({"attributes": r#"{"home": "nowhere"}"#}),
    );
    assert_eq!((e.links, e.archived_links), (vec![], vec![]));
}

#[test]
fn a_timeline_names_links_its_own_way_and_has_its_own_caption() {
    let w = world();
    let (ilse, salt) = (w.add("Ilse"), w.add("Saltmarch"));
    let there = link("Saltmarch", &salt);
    w.save("canon", &ilse, deeds(&there));
    w.save("canon", &ilse, json!({"box_caption": there}));
    w.save("alt", &salt, json!({"name": "Drowned Salt"}));
    let here = link("Drowned Salt", &salt);
    assert_eq!(
        (w.deeds("alt", &ilse), w.entry("alt", &ilse).box_caption),
        (here.clone(), here.clone())
    );
    // Its own version starts from what it showed.
    let e = w.save("alt", &ilse, json!({"summary": "Exiled"}));
    assert!(e.own_version);
    assert_eq!((w.deeds("alt", &ilse), e.box_caption), (here.clone(), here));
    assert_eq!(
        names(w.entry("alt", &salt).linked_from.iter().map(|l| &l.name)),
        ["Ilse"]
    );
    w.save("alt", &ilse, json!({"box_caption": "In exile"}));
    assert_eq!(
        (w.deeds("canon", &ilse), w.entry("canon", &ilse).box_caption),
        (there.clone(), there)
    );
}

#[test]
fn the_caption_is_in_the_history_and_can_be_undone() {
    let w = world();
    let ilse = w.add("Ilse");
    w.save("canon", &ilse, json!({"box_caption": "Young"}));
    w.save("canon", &ilse, json!({"box_caption": "Old"}));
    let saves = w.u.entry_history("canon", &ilse).unwrap();
    assert_eq!(saves[0].changes, ["Caption of the fact box"]);
    assert_eq!(
        w.u.past_entry("canon", &ilse, saves[1].seq)
            .unwrap()
            .box_caption,
        "Young"
    );
    let back =
        w.u.restore_revision("canon", &ilse, saves[1].seq, true)
            .unwrap();
    assert_eq!(back.entry.box_caption, "Young");
    // A row from before the caption was there counts as none.
    w.db()
        .execute(
            "UPDATE revision SET state = json_remove(state, '$.box_caption') WHERE seq = ?1",
            [saves[1].seq],
        )
        .unwrap();
    assert_eq!(
        w.u.past_entry("canon", &ilse, saves[1].seq)
            .unwrap()
            .box_caption,
        ""
    );
}

#[test]
fn six_pictures_at_most_are_in_the_box_and_their_places_come_back() {
    let w = world();
    let ilse = w.add("Ilse");
    for n in 0..7u8 {
        let mut png = std::io::Cursor::new(vec![]);
        image::RgbImage::from_pixel(2, 2, image::Rgb([n; 3]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        w.u.attach(
            &ilse,
            &Upload::read(&format!("{n}.png"), &png.into_inner()).unwrap(),
        )
        .unwrap();
    }
    let all = w.entry("canon", &ilse).attachments;
    assert!(
        all.iter()
            .all(|a| !a.in_box && a.framing == Framing::default())
    );
    let known: Vec<String> = all.iter().map(|a| a.sha256.clone()).collect();
    let marked = |n: usize, framing: Framing| -> Vec<AttachmentEdit> {
        let edit = |(i, a): (usize, &sws_core::Attachment)| AttachmentEdit {
            sha256: a.sha256.clone(),
            caption: String::new(),
            in_box: i < n,
            framing: framing.clone(),
        };
        all.iter().enumerate().map(edit).collect()
    };
    let none = Framing::default();
    let refused =
        w.u.set_attachments(&ilse, &known, &marked(7, none.clone()))
            .unwrap_err();
    assert_eq!(
        refused.to_string(),
        "At most six pictures fit in the fact box"
    );
    // More than that in the stored data keeps nobody from other changes, also from taking one out.
    w.db()
        .execute("UPDATE attachment SET in_box = 1", [])
        .unwrap();
    let mut others = marked(7, none.clone());
    others[0].caption = "First".into();
    let set = w.u.set_attachments(&ilse, &known, &others).unwrap();
    assert_eq!(set.iter().filter(|a| a.in_box).count(), 7);
    let far = Framing {
        all: Some([9.0, 0.0, 1.0]),
        ..Default::default()
    };
    assert!(w.u.set_attachments(&ilse, &known, &marked(1, far)).is_err());
    let top = Framing {
        all: Some([0.5, 0.0, 1.5]),
        ..Default::default()
    };
    let set =
        w.u.set_attachments(&ilse, &known, &marked(6, top.clone()))
            .unwrap();
    assert_eq!(set.iter().filter(|a| a.in_box).count(), 6);
    assert_eq!(set[0].framing, top);
    let was = w.u.entry_history("canon", &ilse).unwrap()[0].seq;

    w.save("canon", &ilse, json!({"summary": "x"}));
    w.pass();
    w.u.set_attachments(&ilse, &known, &marked(0, none))
        .unwrap();
    assert_eq!(
        w.u.entry_history("canon", &ilse).unwrap()[0].changes,
        ["Pictures and files"]
    );
    w.u.restore_revision("canon", &ilse, was, true).unwrap();
    assert_eq!(w.entry("canon", &ilse).attachments, set);
    // Another file changes nothing about those that are there.
    w.u.attach(&ilse, &Upload::read("a.pdf", b"%PDF-1.7").unwrap())
        .unwrap();
    assert_eq!(w.entry("canon", &ilse).attachments[..7], set);
}

#[test]
fn a_heading_belongs_to_its_field_in_the_parent_and_the_child_type() {
    let mut w = world();
    let info = w.u.type_info(&w.people).unwrap();
    let kings = w.u.create_type("Kings", Some(&w.people)).unwrap();
    let own = [field("wars", "text", " Deeds ")];
    w.u.apply_type_change(&kings.id, &own, kings.schema_version)
        .unwrap();
    let kings = w.u.type_info(&kings.id).unwrap();
    assert_eq!(
        (
            kings.inherited[0].field.group.as_str(),
            kings.fields[0].group.as_str()
        ),
        ("Deeds", "Deeds")
    );

    // Moved under other headings, it is one line whatever the number of fields.
    let mut fields = info.fields.clone();
    for f in &mut fields {
        f.group = "Life".into();
    }
    let ops =
        w.u.preview_type_change(&w.people, &fields, info.schema_version)
            .unwrap();
    assert_eq!(
        names(ops.iter().map(|o| &o.description)),
        ["Change the headings"]
    );
    fields[0].required = true;
    let ops =
        w.u.preview_type_change(&w.people, &fields, info.schema_version)
            .unwrap();
    assert_eq!(
        names(ops.iter().map(|o| &o.description)),
        ["Change settings of 'deeds'", "Change the headings"]
    );
    let saved =
        w.u.apply_type_change(&w.people, &fields, info.schema_version)
            .unwrap();
    assert!(saved.fields.iter().all(|f| f.group == "Life"));
    // One without a heading is stored as before there were any.
    let stored: String = w
        .db()
        .query_row(
            "SELECT schema_json FROM entity_type WHERE id = ?1",
            [&kings.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stored.matches("group").count(), 1);
}
