//! Sides of an entry's fact box and its relationships of a kind as a row (#19).

use rusqlite::Connection;
use serde_json::{Value, json};
use sws_core::{Entry, EntryPatch, FieldDef, RelationshipType, SavedEntry, Universe};

struct World {
    dir: tempfile::TempDir,
    u: Universe,
    people: String,
    wars: String,
    fought: String,
}

fn field(value: Value) -> FieldDef {
    serde_json::from_value(value).unwrap()
}

/// Lines: who fought in it, how strong they were.
fn sides(kind: &str) -> FieldDef {
    field(
        json!({"id": "sides", "key": "sides", "label": "Sides", "kind": "sides", "parts": [
        {"id": "f", "label": "Fighters", "from": {"kind": kind, "inverse": true}, "by_dates": true},
        {"id": "s", "label": "Strength"}]}),
    )
}
fn row(key: &str, kind: &str, inverse: bool) -> FieldDef {
    field(
        json!({"id": key, "key": key, "label": key, "kind": "relationships", "from": {"kind": kind, "inverse": inverse}}),
    )
}

fn kind(u: &Universe, name: &str, forward: &str, inverse: &str) -> String {
    let kind: RelationshipType = serde_json::from_value(json!({
        "id": "", "key": "", "name": name, "forward_label": forward, "inverse_label": inverse,
        "wording": {"forward_past": "", "inverse_past": "", "by_field": null},
        "directed": forward != inverse, "acyclic": false, "source_must_exist": false, "target_must_exist": false,
        "allowed_source_types": [], "allowed_target_types": [], "max_sources": null, "max_targets": null,
        "fields": [], "used": 0}))
    .unwrap();
    u.save_relationship_type(&kind).unwrap().id
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut u = Universe::create(dir.path(), "T").unwrap();
    let people = u.create_type("People", None).unwrap().id;
    let wars = u.create_type("War", None).unwrap().id;
    let fought = kind(&u, "Fighting", "fought in", "was fought by");
    u.apply_type_change(&wars, &[sides(&fought)], 1).unwrap();
    let w = World {
        dir,
        u,
        people,
        wars,
        fought,
    };
    w.db()
        .execute("INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 0)", [])
        .unwrap();
    w
}

impl World {
    fn db(&self) -> Connection {
        Connection::open(self.dir.path().join("universe.sqlite")).unwrap()
    }
    fn add(&self, kind: &str, name: &str) -> String {
        self.u.create_entry(kind, "canon", name).unwrap().id
    }
    /// Someone who fought in `war`: the relationship.
    fn fighter(&self, war: &str, name: &str) -> String {
        let who = self.add(&self.people, name);
        self.u
            .add_relationship("canon", war, &self.fought, true, &who)
            .unwrap()
            .id
    }
    fn save(&self, timeline: &str, id: &str, sides: Value) -> SavedEntry {
        self.db()
            .execute("UPDATE revision SET changed_at = strftime('%Y-%m-%dT%H:%M:%fZ', changed_at, '-1 minutes')", [])
            .unwrap();
        let patch = EntryPatch {
            attributes: Some(json!({"sides": sides}).to_string()),
            ..EntryPatch::default()
        };
        self.u.update_entry(timeline, id, &patch).unwrap()
    }
    fn sides(&self, timeline: &str, id: &str) -> Value {
        values(&self.u.entry(timeline, id).unwrap().unwrap())["sides"].clone()
    }
}

fn values(e: &Entry) -> Value {
    serde_json::from_str(&e.attributes).unwrap()
}
fn problems(saved: &SavedEntry) -> Vec<&str> {
    saved.problems.iter().map(|p| &*p.message).collect()
}

#[test]
fn sides_are_kept_per_timeline_compared_and_brought_back() {
    let w = world();
    let war = w.add(&w.wars, "War of the Two Fords");
    let (a, b) = (w.fighter(&war, "Aldric"), w.fighter(&war, "Osric"));
    let first = json!([{"name": "Realm", "of": [a], "text": {"s": "22,000"}}, {"name": "Free Fords", "of": []}]);
    assert_eq!(problems(&w.save("canon", &war, first.clone())), [""; 0]);
    let other = json!([{"name": "Realm", "of": [b]}, {"name": "Free Fords", "of": [a]}]);
    w.save("alt", &war, other.clone());
    assert_eq!(w.sides("canon", &war), first);
    assert_eq!(w.sides("alt", &war), other);

    w.save("canon", &war, json!([]));
    let log = w.u.entry_history("canon", &war).unwrap();
    assert_eq!(log[0].changes, ["Sides"]);
    let back =
        w.u.restore_revision("canon", &war, log[1].seq, false)
            .unwrap();
    assert_eq!(values(&back.entry)["sides"], first);

    // Taking the relationship away leaves the place it had, for when it comes back.
    w.u.remove_relationship("canon", &a).unwrap();
    assert_eq!(w.sides("canon", &war), first);
}

#[test]
fn what_is_wrong_with_sides_is_said_and_kept() {
    let w = world();
    let war = w.add(&w.wars, "W");
    let side = |name: &str, of: &[&str]| json!({"name": name, "of": of});
    for (value, why) in [
        (json!("Realm"), "Sides can't be read as sides"),
        (json!([{"name": 3}]), "Sides can't be read as sides"),
        (
            json!([side("A", &[])]),
            "Sides: there is only one side; name at least two",
        ),
        (
            json!(vec![side("A", &[]); 5]),
            "Sides: at most four sides are possible",
        ),
        (
            json!([side("A", &["x"]), side("B", &["x"])]),
            "Sides: the same relationship has more than one place; only the first counts",
        ),
        (
            json!([side("A", &["x", "x"]), side("B", &[])]),
            "Sides: the same relationship has more than one place; only the first counts",
        ),
    ] {
        assert_eq!(problems(&w.save("canon", &war, value.clone())), [why]);
        assert_eq!(w.sides("canon", &war), value);
    }
    sws_core::copy_entries(w.dir.path()).unwrap();
}

#[test]
fn a_type_and_its_parents_have_sides_once() {
    let mut w = world();
    let civil = w.u.create_type("Civil war", Some(&w.wars)).unwrap().id;
    let second = FieldDef {
        id: "x".into(),
        key: "x".into(),
        ..sides(&w.fought)
    };
    let once = "only one field of Sides";
    let mut refused = |id: &str, fields: &[FieldDef], version: i64, why: &str| {
        let e =
            w.u.preview_type_change(id, fields, version)
                .unwrap_err()
                .to_string();
        assert!(e.contains(why), "{e}");
        let e =
            w.u.apply_type_change(id, fields, version)
                .unwrap_err()
                .to_string();
        assert!(e.contains(why), "{e}");
    };
    refused(&civil, std::slice::from_ref(&second), 1, once);
    let wars = w.wars.clone();
    refused(&wars, &[sides(&w.fought), second.clone()], 2, once);
    // A field without what it needs.
    let mut none = sides(&w.fought);
    none.parts.clear();
    refused(&wars, &[none], 2, "at least one line");
    let mut twice = sides(&w.fought);
    twice.parts[1].from = twice.parts[0].from.clone();
    refused(&wars, &[twice], 2, "the same relationships");
    let mut same = sides(&w.fought);
    same.parts[1].label = "Fighters ".into();
    refused(&wars, &[same], 2, "its own name");
    let mut unnamed = sides(&w.fought);
    unnamed.parts[1].label = " ".into();
    refused(&wars, &[unnamed], 2, "needs a name");
    let mut of_none = row("r", &w.fought, true);
    of_none.from = None;
    refused(&wars, &[of_none], 2, "choose a kind of relationship");

    // Nor by moving a type under another.
    let alone = w.u.create_type("Feud", None).unwrap().id;
    w.u.apply_type_change(&alone, std::slice::from_ref(&second), 1)
        .unwrap();
    let e = w.u.set_type_parent(&alone, Some(&wars)).unwrap_err();
    assert!(e.to_string().contains(once), "{e}");
}

#[test]
fn a_line_taken_from_the_type_says_what_is_no_longer_shown() {
    let w = world();
    let war = w.add(&w.wars, "W");
    w.save(
        "canon",
        &war,
        json!([{"name": "A", "text": {"s": "22,000"}}, {"name": "B"}]),
    );
    let mut without = sides(&w.fought);
    without.parts.pop();
    let ops = w.u.preview_type_change(&w.wars, &[without], 2).unwrap();
    let ops: Vec<_> = ops
        .iter()
        .map(|o| (&*o.description, o.entries_affected))
        .collect();
    assert!(
        ops.contains(&(
            "What was written under 'Strength' of 'Sides' is kept but no longer shown",
            1
        )),
        "{ops:?}"
    );
}

#[test]
fn a_row_of_relationships_holds_nothing_and_hides_nothing() {
    let mut w = world();
    let e = w.add(&w.people, "Aldric");
    w.db()
        .execute(
            "UPDATE entity_version SET attributes = '{\"fights\": \"many\"}' WHERE entity_id = ?1",
            [&e],
        )
        .unwrap();
    let people = w.people.clone();
    let fights = row("fights", &w.fought, false);
    let refused =
        w.u.apply_type_change(&people, std::slice::from_ref(&fights), 1)
            .unwrap_err();
    assert!(
        refused.to_string().contains("already have values"),
        "{refused}"
    );
    let fields = [FieldDef {
        required: true,
        indexed: true,
        max: Some(1.0),
        ..row("wars", &w.fought, false)
    }];
    let saved = w.u.apply_type_change(&people, &fields, 1).unwrap();
    assert_eq!(saved.fields, [row("wars", &w.fought, false)]);
    // Neither required nor lost, if something is stored under it all the same.
    w.db()
        .execute(
            "UPDATE entity_version SET attributes = '{\"wars\": \"many\"}' WHERE entity_id = ?1",
            [&e],
        )
        .unwrap();
    let patch = EntryPatch {
        attributes: Some("{}".into()),
        ..EntryPatch::default()
    };
    let saved = w.u.update_entry("canon", &e, &patch).unwrap();
    assert_eq!(saved.problems.len(), 0);
    assert_eq!(values(&saved.entry), json!({"wars": "many"}));
    let found = sws_core::validate(w.dir.path()).unwrap();
    assert!(
        found
            .entry_problems
            .iter()
            .any(|p| p.problem.contains("comes from the relationships")),
        "{found:?}"
    );
}

#[test]
fn relationships_calculations_and_deleted_kinds() {
    let mut w = world();
    for f in [sides(&w.fought), row("r", &w.fought, true)] {
        let mut kind = w.u.relationship_types().unwrap().remove(0);
        kind.fields = vec![f];
        let e = w.u.save_relationship_type(&kind).unwrap_err();
        assert!(e.to_string().contains("a relationship can't have"), "{e}");
    }
    let wars = w.wars.clone();
    for used in ["entry.sides", "entry.r"] {
        let calc = field(
            json!({"id": "c", "key": "c", "label": "C", "kind": "calculated", "calculation": {"expression": used}}),
        );
        let fields = [sides(&w.fought), row("r", &w.fought, true), calc];
        let e = w.u.apply_type_change(&wars, &fields, 2).unwrap_err();
        assert!(e.to_string().contains("can't use"), "{e}");
    }
    // The kind can go; the type stays readable and can be changed.
    let gone = w.fought.clone();
    w.u.delete_relationship_type(&gone).unwrap();
    let mut fields = vec![sides(&gone)];
    fields[0].label = "Camps".into();
    assert_eq!(
        w.u.apply_type_change(&wars, &fields, 2).unwrap().fields,
        fields
    );
}

/// Two lines may hold the two ends of a kind until its direction is taken away.
#[test]
fn a_kind_that_loses_its_direction_blocks_nothing() {
    let mut w = world();
    let wars = w.wars.clone();
    let mut ends = sides(&w.fought);
    ends.parts[1].from = Some(sws_core::RelationshipsOf {
        kind: w.fought.clone(),
        inverse: false,
    });
    w.u.apply_type_change(&wars, std::slice::from_ref(&ends), 2)
        .unwrap();
    let war = w.add(&wars, "W");
    let who = w.fighter(&war, "Aldric");
    let mut kind = w.u.relationship_types().unwrap().remove(0);
    let told = |w: &World, kind: &RelationshipType| {
        let ops = w.u.preview_relationship_type(kind).unwrap();
        ops.into_iter()
            .map(|o| (o.description, o.entries_affected))
            .collect::<Vec<_>>()
    };
    assert_eq!(told(&w, &kind), []);
    kind.directed = false;
    let warned = "War: 'Fighters' and 'Strength' of 'Sides' would take the same relationships; all of them stand under 'Fighters'";
    assert_eq!(told(&w, &kind), [(warned.to_string(), 1)]);
    w.u.save_relationship_type(&kind).unwrap();
    assert_eq!(told(&w, &kind), []);

    // Any other change to the type goes through; a clash of its own doesn't.
    ends.label = "Camps".into();
    w.u.apply_type_change(&wars, std::slice::from_ref(&ends), 3)
        .unwrap();
    let mut third = ends.clone();
    let mut more = third.parts[0].clone();
    (more.id, more.label) = ("t".into(), "Third".into());
    third.parts.push(more);
    let e =
        w.u.apply_type_change(&wars, &[third], 4)
            .unwrap_err()
            .to_string();
    assert!(e.contains("the same relationships"), "{e}");

    // Everyone stands in the first line only.
    w.save(
        "canon",
        &war,
        json!([{"name": "A", "of": [who]}, {"name": "B"}]),
    );
    sws_core::copy_entries(w.dir.path()).unwrap();
    let file = find(w.dir.path(), "W.md").unwrap();
    assert!(
        file.contains(r#""Camps": [{"A":{"Fighters":["Aldric"]}},{"B":{}}]"#),
        "{file}"
    );
}

#[test]
fn exports_new_universes_and_files_of_entries_have_them() {
    let w = world();
    let war = w.add(&w.wars, "War of the Two Fords");
    let (a, b) = (w.fighter(&war, "Aldric"), w.fighter(&war, "Osric"));
    w.fighter(&war, "Ysolde");
    let value = json!([{"name": "Realm", "of": [a, "gone"], "text": {"s": "22,000"}}, {"name": "", "of": [b]}]);
    w.save("canon", &war, value.clone());

    let made = sws_core::export(w.dir.path(), None, true).unwrap();
    let to = tempfile::tempdir().unwrap();
    let info = sws_core::import(std::path::Path::new(&made.path), to.path()).unwrap();
    let copy = Universe::open(std::path::Path::new(&info.path)).unwrap();
    assert_eq!(
        values(&copy.entry("canon", &war).unwrap().unwrap())["sides"],
        value
    );
    assert!(
        copy.relationships("canon", &war)
            .unwrap()
            .iter()
            .any(|r| r.id == a)
    );

    sws_core::copy_entries(w.dir.path()).unwrap();
    let text = find(w.dir.path(), "War of the Two Fords.md").unwrap();
    assert!(
        text.contains(r#"  "Sides": [{"Realm":{"Fighters":["Aldric"],"Strength":"22,000"}},{"Side 2":{"Fighters":["Osric"]}},{"Not on a side":{"Fighters":["Ysolde"]}}]"#),
        "{text}"
    );
    assert!(!text.contains(&a) && !text.contains("gone"), "{text}");

    let new = tempfile::tempdir().unwrap();
    let made = Universe::create_in_from(new.path(), "New", w.dir.path()).unwrap();
    assert_eq!(made.type_info(&w.wars).unwrap().fields, [sides(&w.fought)]);
    assert_eq!(made.relationship_types().unwrap()[0].id, w.fought);
}

fn find(dir: &std::path::Path, name: &str) -> Option<String> {
    std::fs::read_dir(dir).unwrap().find_map(|f| {
        let path = f.unwrap().path();
        if path.is_dir() {
            return find(&path, name);
        }
        path.ends_with(name)
            .then(|| std::fs::read_to_string(&path).unwrap())
    })
}
