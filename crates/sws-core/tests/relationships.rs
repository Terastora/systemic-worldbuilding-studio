//! Issue #21: kinds of relationship as data, relationships per timeline, and the rules they are held to.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use proptest::prelude::*;
use rusqlite::Connection;
use serde_json::json;
use sws_core::{
    CoreError, EntryPatch, FieldDef, Related, RelationshipPatch, RelationshipType, Universe,
    export, import, validate,
};

/// The years of a line's four bounds, and how much of each has gone by.
fn years(r: &Related) -> [Option<f64>; 4] {
    [&r.from_lo, &r.from_hi, &r.to_lo, &r.to_hi].map(|m| m.as_ref().map(|m| m.at))
}

struct World {
    u: Universe,
    person: String,
    noble: String,
    place: String,
    /// Last, because Windows deletes no folder with an open database in it.
    tmp: tempfile::TempDir,
}

/// Nobles are persons. "alt" leaves canon in year 100 and "alt2" leaves that in year 200.
fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let mut u = Universe::create(tmp.path(), "T").unwrap();
    let person = u.create_type("Person", None).unwrap().id;
    let noble = u.create_type("Noble", Some(&person)).unwrap().id;
    let place = u.create_type("Place", None).unwrap().id;
    let sex = json!([{"id": "f-sex", "key": "sex", "label": "Sex", "kind": "enum",
        "options": [{"key": "f", "label": "Female"}, {"key": "m", "label": "Male"}]}]);
    let sex: Vec<FieldDef> = serde_json::from_value(sex).unwrap();
    u.apply_type_change(&person, &sex, 1).unwrap();
    let w = World {
        tmp,
        u,
        person,
        noble,
        place,
    };
    w.sql(
        "INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES
           ('alt', 'The claimant wins', 'alternate', 'canon', 36500 * 86400), ('alt2', 'Later', 'alternate', 'alt', 73000 * 86400)",
    );
    w
}

impl World {
    fn dir(&self) -> &Path {
        self.tmp.path()
    }
    fn db(&self) -> Connection {
        Connection::open(self.dir().join("universe.sqlite")).unwrap()
    }
    fn sql(&self, sql: &str) {
        self.db().execute_batch(sql).unwrap();
    }
    fn count(&self, sql: &str) -> i64 {
        self.db().query_row(sql, [], |r| r.get(0)).unwrap()
    }
    fn entry(&self, type_id: &str, name: &str) -> String {
        self.u.create_entry(type_id, "canon", name).unwrap().id
    }
    fn nobles<const N: usize>(&self, names: [&str; N]) -> [String; N] {
        names.map(|n| self.entry(&self.noble, n))
    }
    fn kind(&self, more: impl FnOnce(&mut RelationshipType)) -> String {
        let mut kind = kind("Parentage", "parent of", "child of");
        more(&mut kind);
        self.u.save_relationship_type(&kind).unwrap().id
    }
    fn parentage(&self) -> String {
        self.kind(|k| k.acyclic = true)
    }
    fn add(&self, timeline: &str, a: &str, kind: &str, b: &str) -> Result<Related, CoreError> {
        self.u.add_relationship(timeline, a, kind, false, b)
    }
    fn patch(&self, timeline: &str, entry: &str, id: &str, patch: serde_json::Value) -> Related {
        let patch: RelationshipPatch = serde_json::from_value(patch).unwrap();
        self.u
            .update_relationship(timeline, entry, id, &patch)
            .unwrap()
    }
    /// "phrase other", with a mark for one that was taken out.
    fn page(&self, timeline: &str, entry: &str) -> Vec<String> {
        let all = self.u.relationships(timeline, entry).unwrap();
        let line = |r: &Related| {
            let gone = if r.removed { " (removed)" } else { "" };
            format!("{} {}{gone}", r.phrase, r.other.name)
        };
        all.iter().map(line).collect()
    }
    fn problems(&self, timeline: &str, entry: &str) -> Vec<String> {
        let all = self.u.relationships(timeline, entry).unwrap();
        let of = all.into_iter().flat_map(|r| r.problems);
        of.map(|p| format!("{}: {}", p.key, p.message)).collect()
    }
    fn rows(&self) -> i64 {
        self.count("SELECT count(*) FROM relationship")
    }
    fn log(&self) -> i64 {
        self.count("SELECT coalesce(max(seq), 0) FROM revision")
    }
    /// Everything so far happened a minute earlier, so that what follows is a save of its own.
    fn pass(&self) {
        self.sql("UPDATE revision SET changed_at = strftime('%Y-%m-%dT%H:%M:%fZ', changed_at, '-1 minutes')");
    }
    fn saves(&self, timeline: &str, id: &str) -> Vec<(i64, String)> {
        let all = self.u.entry_history(timeline, id).unwrap();
        all.iter().map(|r| (r.seq, r.changes.join(", "))).collect()
    }
    fn undo(&self, timeline: &str, id: &str) -> Result<(), CoreError> {
        let before = self.saves(timeline, id)[1].0;
        self.pass();
        self.u
            .restore_revision(timeline, id, before, true)
            .map(|_| ())
    }
}

fn kind(name: &str, forward: &str, inverse: &str) -> RelationshipType {
    RelationshipType {
        name: name.into(),
        forward_label: forward.into(),
        inverse_label: inverse.into(),
        directed: true,
        ..Default::default()
    }
}

fn refusal<T: std::fmt::Debug>(result: Result<T, CoreError>) -> String {
    match result {
        Err(CoreError::Refused(m) | CoreError::InvalidType(m)) => m,
        other => panic!("not refused: {other:?}"),
    }
}

// Kinds.

#[test]
fn a_kind_is_made_changed_and_deleted() {
    let w = world();
    let mut k = kind(" Reign ", "rules", "ruled by");
    k.wording.forward_past = "ruled".into();
    k.max_sources = Some(1);
    k.allowed_source_types = vec![w.person.clone()];
    k.fields = serde_json::from_value(
        json!([{"id": "f1", "key": "style", "label": "Style", "kind": "text"}]),
    )
    .unwrap();
    let saved = w.u.save_relationship_type(&k).unwrap();
    assert_eq!(
        (saved.name.as_str(), saved.key.as_str(), saved.used),
        ("Reign", "reign", 0)
    );
    assert_eq!(
        (&saved.wording, &saved.fields, saved.max_sources),
        (&k.wording, &k.fields, Some(1))
    );
    // A second one of the same name gets a key of its own.
    let second = w.u.save_relationship_type(&k).unwrap();
    assert_eq!(second.key, "reign_2");
    w.u.delete_relationship_type(&second.id).unwrap();

    let changed = RelationshipType {
        name: "Rule".into(),
        max_sources: None,
        fields: vec![],
        wording: Default::default(),
        ..saved.clone()
    };
    let changed = w.u.save_relationship_type(&changed).unwrap();
    assert_eq!(
        (changed.name.as_str(), changed.key.as_str()),
        ("Rule", "reign")
    );
    assert_eq!(
        w.count("SELECT count(*) FROM relationship_type WHERE wording = '{}' AND metadata_schema_json = '{}' AND max_sources IS NULL"),
        1
    );

    let ([edda], vael) = (w.nobles(["Edda"]), w.entry(&w.place, "Vael"));
    let reign = w.add("canon", &edda, &saved.id, &vael).unwrap();
    w.u.remove_relationship("alt", &reign.id).unwrap();
    assert_eq!(
        w.u.relationship_types().unwrap()[0].used,
        1,
        "two rows, one relationship"
    );
    assert!(refusal(w.u.delete_relationship_type(&saved.id)).contains("still used by 1"));
    w.u.remove_relationship("canon", &reign.id).unwrap();
    w.u.delete_relationship_type(&saved.id).unwrap();
    assert!(w.u.relationship_types().unwrap().is_empty());
}

#[test]
fn a_kind_that_cannot_be_is_refused() {
    let w = world();
    let refuse = |why: &str, change: &dyn Fn(&mut RelationshipType)| {
        let mut k = kind("Tie", "tied to", "tied by");
        change(&mut k);
        let said = refusal(w.u.save_relationship_type(&k));
        assert!(said.contains(why), "{said}");
        assert_eq!(refusal(w.u.preview_relationship_type(&k)), said);
    };
    refuse("needs a name", &|k| k.name = " ".into());
    refuse("each side", &|k| k.inverse_label = String::new());
    refuse("at least 1", &|k| k.max_targets = Some(0));
    refuse("can't forbid circles", &|k| {
        (k.directed, k.acyclic) = (false, true)
    });
    let fields = |json| serde_json::from_value::<Vec<FieldDef>>(json).unwrap();
    refuse("isn't a valid key", &|k| {
        k.fields = fields(json!([{"id": "a", "key": "Not ok", "label": "A", "kind": "text"}]))
    });
    refuse("used twice", &|k| {
        k.fields = fields(
            json!([{"id": "a", "key": "a", "label": "A", "kind": "text"},
            {"id": "b", "key": "a", "label": "B", "kind": "text"}]),
        )
    });
    refuse("links of its own", &|k| {
        k.fields = fields(json!([{"id": "a", "key": "a", "label": "A", "kind": "reference"}]))
    });
    let mut unknown = kind("Tie", "tied to", "tied by");
    unknown.allowed_target_types = vec!["nowhere".into()];
    assert!(matches!(
        w.u.save_relationship_type(&unknown),
        Err(CoreError::NotFound(_))
    ));
    assert_eq!(w.count("SELECT count(*) FROM relationship_type"), 0);
}

#[test]
fn a_kind_without_a_direction_has_one_wording_and_one_list_of_types() {
    let w = world();
    let id = w.kind(|k| {
        (k.directed, k.forward_label, k.inverse_label) = (false, "married to".into(), "".into());
        k.allowed_source_types = vec![w.person.clone()];
        k.max_sources = Some(1);
    });
    let saved = &w.u.relationship_types().unwrap()[0];
    assert_eq!(saved.inverse_label, "married to");
    assert_eq!(saved.allowed_target_types, std::slice::from_ref(&w.person));
    assert_eq!(saved.max_targets, Some(1));
    let [a, b, c] = w.nobles(["Ada", "Bo", "Cy"]);
    let vael = w.entry(&w.place, "Vael");
    w.u.add_relationship("canon", &a, &id, true, &b).unwrap();
    assert_eq!(w.page("canon", &a), ["married to Bo"]);
    assert_eq!(w.page("canon", &b), ["married to Ada"]);
    refusal(w.add("canon", &vael, &id, &a));
    // One at a time counts from either side.
    w.add("canon", &c, &id, &a).unwrap();
    assert_eq!(
        w.problems("canon", &b),
        ["limit: Ada: married to more than 1 at the same time"]
    );
}

#[test]
fn a_type_named_by_a_kind_cannot_be_deleted() {
    let w = world();
    let id = w.kind(|k| k.allowed_target_types = vec![w.place.clone()]);
    assert!(refusal(w.u.delete_type(&w.place)).contains("Parentage"));
    w.u.delete_relationship_type(&id).unwrap();
    w.u.delete_type(&w.place).unwrap();
}

#[test]
fn the_fields_of_a_kind_keep_the_values_they_have() {
    let w = world();
    let fields = |json| serde_json::from_value::<Vec<FieldDef>>(json).unwrap();
    let hours =
        json!({"id": "f1", "key": "hours", "label": "Hours", "kind": "number", "max": 40.0});
    let id = w.kind(|k| k.fields = fields(json!([hours])));
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let r = w.add("canon", &a, &id, &b).unwrap();
    let r = w.patch(
        "canon",
        &a,
        &r.id,
        json!({"metadata": r#"{"hours": 60, "other": [1]}"#}),
    );
    assert_eq!(r.metadata, r#"{"hours": 60, "other": [1]}"#);
    assert_eq!(r.problems.len(), 1);
    assert_eq!(r.problems[0].key, "metadata.hours");

    let now = w.u.relationship_types().unwrap().remove(0);
    let with = |json| RelationshipType {
        fields: fields(json),
        ..now.clone()
    };
    for change in [
        json!([{"id": "f1", "key": "hours", "label": "Hours", "kind": "text"}]),
        json!([{"id": "f1", "key": "time", "label": "Hours", "kind": "number"}]),
    ] {
        assert!(refusal(w.u.save_relationship_type(&with(change))).contains("have values"));
    }
    let said = |k: &RelationshipType| -> Vec<(String, u32)> {
        let ops = w.u.preview_relationship_type(k).unwrap().into_iter();
        ops.map(|o| (o.description, o.entries_affected)).collect()
    };
    let gone = (
        "Values of 'Hours' are kept but no longer shown, and no new field can have the key 'hours'"
            .to_string(),
        1,
    );
    assert_eq!(said(&with(json!([]))), [gone]);
    assert_eq!(
        said(&now),
        [("Values that don't fit their field".to_string(), 1)]
    );
    w.u.save_relationship_type(&with(json!([]))).unwrap();
    // A new field must not show them as its own.
    let again = json!([{"id": "f2", "key": "hours", "label": "Opening", "kind": "text"}]);
    let said = refusal(w.u.save_relationship_type(&with(again)));
    assert!(
        said.contains("Opening") && said.contains("another key"),
        "{said}"
    );
    let other = json!([{"id": "f2", "key": "opening", "label": "Opening", "kind": "text"}]);
    w.u.save_relationship_type(&with(other)).unwrap();
    assert!(
        w.u.relationships("canon", &a).unwrap()[0]
            .metadata
            .contains("60")
    );
}

#[test]
fn a_preview_tells_what_would_be_pointed_out_in_any_timeline_and_changes_nothing() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b, c] = w.nobles(["Ada", "Bo", "Cy"]);
    let vael = w.entry(&w.place, "Vael");
    w.add("canon", &a, &id, &c).unwrap();
    w.add("alt", &b, &id, &c).unwrap();
    let to_place = w.add("canon", &a, &id, &vael).unwrap();
    w.u.update_entry(
        "canon",
        &a,
        &EntryPatch {
            dates_meta: Some(json!({"to": {"entered": "year 30"}}).to_string()),
            ..Default::default()
        },
    )
    .unwrap();
    w.patch("canon", &a, &to_place.id, json!({"from": "year 40"}));
    let mut k = w.u.relationship_types().unwrap().remove(0);
    assert!(w.u.preview_relationship_type(&k).unwrap().is_empty());
    let before = w.log();
    k.max_sources = Some(1);
    k.allowed_target_types = vec![w.person.clone()];
    k.source_must_exist = true;
    let ops = w.u.preview_relationship_type(&k).unwrap().into_iter();
    let ops: Vec<_> = ops.map(|o| (o.description, o.entries_affected)).collect();
    let expected = [
        ("Dates that don't fit", 1),
        ("More than allowed at the same time", 2),
        ("Types that aren't allowed", 1),
    ];
    assert_eq!(ops, expected.map(|(d, n)| (d.to_string(), n)));
    assert_eq!(w.log(), before);
    assert!(
        w.u.preview_relationship_type(&kind("New", "a", "b"))
            .unwrap()
            .is_empty()
    );
    // Saved, and pointed out on both pages.
    w.u.save_relationship_type(&k).unwrap();
    assert_eq!(w.problems("canon", &vael).len(), 2);
}

// What a relationship carries, from both sides.

#[test]
fn every_value_is_saved_and_reads_from_both_sides() {
    let w = world();
    let id = w.kind(|k| k.allowed_source_types = vec![w.person.clone()]);
    let [edda, osric] = w.nobles(["Edda", "Osric"]);
    w.u.update_entry(
        "canon",
        &edda,
        &EntryPatch {
            canon_status: Some("canon".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let new =
        w.u.add_relationship("canon", &edda, &id, true, &osric)
            .unwrap();
    assert_eq!(
        (new.canon_status.as_str(), new.inverse),
        ("canon", true),
        "as the open entry"
    );
    assert_eq!((years(&new), new.strength), ([None; 4], None));
    let patch = json!({"from": "year 5", "to": "between year 7 and Year 9  day 2", "strength": -1.5,
        "status": "secret", "canon_status": "disputed", "source": "Leaf 12", "notes": "A \"note\"\n",
        "metadata": "{\"a\": 1.10}"});
    let from_edda = w.patch("canon", &edda, &new.id, patch);
    let from_osric = w.u.relationships("canon", &osric).unwrap().remove(0);
    assert_eq!(
        (from_edda.phrase.as_str(), from_osric.phrase.as_str()),
        ("child of", "parent of")
    );
    assert_eq!(
        (
            from_edda.other.name.as_str(),
            from_osric.other.name.as_str()
        ),
        ("Osric", "Edda")
    );
    for r in [&from_edda, &from_osric] {
        assert_eq!(
            (r.from.as_str(), r.to.as_str()),
            ("year 5", "between year 7 and Year 9  day 2")
        );
        let day_2 = 9.0 + 1.0 / 365.0;
        assert_eq!(years(r), [5.0, 5.0, 7.0, day_2].map(Some));
        assert_eq!(r.to_hi.as_ref().unwrap().year, "9");
        assert_eq!(
            (r.strength, r.status.as_str(), r.canon_status.as_str()),
            (Some(-1.5), "secret", "disputed")
        );
        assert_eq!(
            (r.source.as_str(), r.notes.as_str()),
            ("Leaf 12", "A \"note\"\n")
        );
        assert_eq!(r.metadata, "{\"a\": 1.10}");
        assert!(
            r.own_version && !r.removed && r.problems.is_empty(),
            "{:?}",
            r.problems
        );
        assert_eq!(r.other.type_name, "Noble");
    }
    // What isn't named stays; null clears a strength and an empty text an end.
    let r = w.patch(
        "canon",
        &osric,
        &new.id,
        json!({"strength": null, "to": " "}),
    );
    assert_eq!(
        (r.strength, r.to.as_str(), years(&r)),
        (None, "", [Some(5.0), Some(5.0), None, None])
    );
    assert_eq!(
        (r.status.as_str(), r.source.as_str()),
        ("secret", "Leaf 12")
    );
    let bad = RelationshipPatch {
        strength: Some(Some(f64::NAN)),
        ..Default::default()
    };
    refusal(w.u.update_relationship("canon", &edda, &new.id, &bad));
    let bad = RelationshipPatch {
        metadata: Some("[1]".into()),
        ..Default::default()
    };
    refusal(w.u.update_relationship("canon", &edda, &new.id, &bad));
    // Someone else's page can't change it.
    let [other] = w.nobles(["Other"]);
    let none = RelationshipPatch::default();
    assert!(matches!(
        w.u.update_relationship("canon", &other, &new.id, &none),
        Err(CoreError::NotFound(_))
    ));

    // The export carries it, and a universe read from it shows the same.
    let made = export(w.dir(), None, false).unwrap();
    let back = tempfile::tempdir().unwrap();
    let back_dir = import(Path::new(&made.path), back.path()).unwrap().path;
    let u = Universe::open(Path::new(&back_dir)).unwrap();
    assert_eq!(
        u.relationships("canon", &edda).unwrap(),
        w.u.relationships("canon", &edda).unwrap()
    );
    assert_eq!(
        u.relationship_types().unwrap(),
        w.u.relationship_types().unwrap()
    );
}

#[test]
fn the_words_follow_the_field_then_the_past_then_the_label() {
    let w = world();
    let id = w.kind(|k| {
        k.wording = serde_json::from_value(json!({"forward_past": "was parent of", "by_field": {"field": "f-sex",
            "words": {"f": {"forward": "mother of", "inverse": "daughter of"}, "m": {"forward": "father of"}}}}))
        .unwrap()
    });
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let r = w.add("canon", &a, &id, &b).unwrap();
    let sex = |id: &str, sex: &str| {
        let attributes = Some(json!({"sex": sex}).to_string());
        w.u.update_entry(
            "canon",
            id,
            &EntryPatch {
                attributes,
                ..Default::default()
            },
        )
        .unwrap();
    };
    let words = || (w.page("canon", &a).remove(0), w.page("canon", &b).remove(0));
    let expect = |x: &str, y: &str| (x.to_string(), y.to_string());
    assert_eq!(words(), expect("parent of Bo", "child of Ada"));
    w.patch("canon", &a, &r.id, json!({"to": "year 9"}));
    assert_eq!(
        words(),
        expect("was parent of Bo", "child of Ada"),
        "no past form from the other side"
    );
    sex(&a, "f");
    sex(&b, "m");
    assert_eq!(
        words(),
        expect("mother of Bo", "child of Ada"),
        "no word for a son"
    );
    sex(&a, "x");
    sex(&b, "f");
    assert_eq!(words(), expect("was parent of Bo", "daughter of Ada"));
    // Words that make no sense are no error.
    w.sql("UPDATE relationship_type SET wording = '[7]'");
    assert_eq!(words(), expect("parent of Bo", "child of Ada"));
}

#[test]
fn one_from_an_entry_to_itself_is_listed_once() {
    let w = world();
    let id = w.kind(|k| (k.max_sources, k.max_targets) = (Some(1), Some(1)));
    let [a] = w.nobles(["Sleeper"]);
    w.add("canon", &a, &id, &a).unwrap();
    assert_eq!(w.page("canon", &a), ["parent of Sleeper"]);
    assert!(w.problems("canon", &a).is_empty());
    // One save, however slow the computer: half a second between the two would make it two.
    w.sql("UPDATE revision SET changed_at = (SELECT max(changed_at) FROM revision)");
    w.pass();
    assert_eq!(w.saves("canon", &a)[0].1, "Created");
    let r = w.u.relationships("canon", &a).unwrap().remove(0);
    w.u.remove_relationship("canon", &r.id).unwrap();
    w.undo("canon", &a).unwrap();
    assert_eq!(w.page("canon", &a), ["parent of Sleeper"]);
}

#[test]
fn archived_entries_stay_listed_and_deletion_names_the_relationship_from_the_other_side() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    w.add("canon", &a, &id, &b).unwrap();
    for (gone, other, via) in [
        (&a, "Bo", "relationship child of"),
        (&b, "Ada", "relationship parent of"),
    ] {
        w.u.archive_entry(gone).unwrap();
        let refused = w.u.delete_entry(gone).unwrap().referrers;
        assert_eq!(
            (refused[0].name.as_str(), refused[0].via.as_str()),
            (other, via)
        );
    }
    assert!(w.u.relationships("canon", &a).unwrap()[0].other.archived);
}

#[test]
fn choosing_who_can_be_limited_to_types_and_their_child_types() {
    let w = world();
    w.nobles(["Osa"]);
    w.entry(&w.person, "Osmund");
    w.entry(&w.place, "Osby");
    let find = |types: &[String]| -> Vec<String> {
        let found = w.u.find_entries("canon", "os", types).unwrap();
        found.into_iter().map(|e| e.name).collect()
    };
    assert_eq!(find(&[]), ["Osa", "Osby", "Osmund"]);
    assert_eq!(find(std::slice::from_ref(&w.person)), ["Osa", "Osmund"]);
    assert_eq!(find(&[w.noble.clone(), w.place.clone()]), ["Osa", "Osby"]);
}

// Dates.

#[test]
fn a_date_that_cannot_be_read_is_kept_and_a_start_after_the_end_keeps_the_last_good_dates() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let r = w.add("canon", &a, &id, &b).unwrap().id;
    let keys = |r: &Related| r.problems.iter().map(|p| p.key.clone()).collect::<Vec<_>>();
    for text in [
        "soon",
        "year 3 day 400",
        "between year 9 and year 3",
        "between year 1",
        "between 9 and 2",
    ] {
        let now = w.patch("canon", &a, &r, json!({"from": text}));
        assert_eq!(
            (now.from.as_str(), years(&now)[0], keys(&now)),
            (text, None, vec!["from".to_string()])
        );
    }
    let now = w.patch("canon", &a, &r, json!({"from": "year 10", "to": "year 20"}));
    assert!(now.problems.is_empty());
    let now = w.patch("canon", &a, &r, json!({"from": "year 30"}));
    assert_eq!(
        (now.from.as_str(), years(&now)[0], years(&now)[2]),
        ("year 30", Some(10.0), Some(20.0))
    );
    assert_eq!(keys(&now), ["dates"]);
    // Changing only the other end is enough to make sense of it.
    let now = w.patch("canon", &a, &r, json!({"to": "year 40"}));
    assert_eq!(
        (years(&now)[0], years(&now)[2], keys(&now)),
        (Some(30.0), Some(40.0), vec![])
    );
    // It may have started in year 45 or later, but not after it ended.
    let now = w.patch(
        "canon",
        &a,
        &r,
        json!({"from": "between year 35 and year 45"}),
    );
    assert_eq!(
        (years(&now)[0], years(&now)[1], keys(&now)),
        (Some(35.0), Some(40.0 + 364.0 / 365.0), vec![])
    );
    let now = w.patch("canon", &a, &r, json!({"to": "year 60"}));
    assert_eq!(years(&now)[1], Some(45.0 + 364.0 / 365.0));
}

#[test]
fn dates_from_an_import_that_the_app_cannot_read_are_left_alone() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let r = w.add("canon", &a, &id, &b).unwrap().id;
    w.sql("UPDATE relationship SET valid_from_lo = 0, valid_from_hi = 63072000, dates_meta = '{\"from\": {\"calendar\": \"x\", \"entered\": \"c. 2 AE\"}}'");
    let now = w.patch("canon", &a, &r, json!({"to": "year 9"}));
    assert_eq!(
        (now.from.as_str(), years(&now)[0], years(&now)[1]),
        ("c. 2 AE", Some(0.0), Some(2.0))
    );
    assert!(now.problems.is_empty());
}

#[test]
fn more_than_allowed_counts_only_the_time_each_certainly_lasted() {
    let w = world();
    let limits = |entry: &str| -> Vec<String> {
        let all = w.problems("canon", entry).into_iter();
        all.filter(|p| p.starts_with("limit")).collect()
    };
    let id = w.kind(|k| k.max_sources = Some(1));
    let vael = w.entry(&w.place, "Vael");
    let reign = |name: &str, from: &str, to: &str| {
        let who = w.entry(&w.noble, name);
        let r = w.add("canon", &who, &id, &vael).unwrap();
        w.patch("canon", &who, &r.id, json!({"from": from, "to": to}));
        (who, r.id)
    };
    // One starts on the day another ends; one may have started before that.
    reign("One", "year 1", "year 10");
    reign("Two", "year 10", "between year 20 and year 25");
    reign("Three", "between year 18 and year 30", "year 40");
    // No time at all, and a date nobody can read.
    reign("Coup", "year 5", "year 5");
    reign("Odd", "long ago", "year 30");
    assert!(limits(&vael).is_empty(), "{:?}", limits(&vael));
    // A claim doesn't count.
    let (rival, claim) = reign("Rival", "year 11", "year 19");
    assert_eq!(limits(&vael).len(), 2, "Two and Rival");
    assert_eq!(
        w.problems("canon", &rival),
        ["limit: Vael: child of more than 1 at the same time"]
    );
    w.sql(&format!(
        "UPDATE relationship SET perspective_id = '{rival}' WHERE lineage_id = '{claim}'"
    ));
    assert!(limits(&vael).is_empty());
    let claimed =
        w.u.relationships("canon", &rival)
            .unwrap()
            .remove(0)
            .claimed_by;
    assert_eq!(claimed.unwrap().name, "Rival");
    // Without dates it holds all the time.
    reign("Always", "", "");
    assert_eq!(limits(&vael).len(), 4, "One, Two, Three and Always");
}

#[test]
fn going_beyond_the_life_of_an_entry_that_must_exist_is_pointed_out() {
    let w = world();
    let id = w.kind(|k| k.source_must_exist = true);
    let ([edda], vael) = (w.nobles(["Edda"]), w.entry(&w.place, "Vael"));
    let r = w.add("canon", &edda, &id, &vael).unwrap().id;
    let dates = json!({"from": {"entered": "year 55"}, "to": {"entered": "year 101 day 3"}});
    let dates_meta = Some(dates.to_string());
    w.u.update_entry(
        "canon",
        &edda,
        &EntryPatch {
            dates_meta,
            ..Default::default()
        },
    )
    .unwrap();
    let said = |from: &str, to: &str| -> Vec<String> {
        w.patch("canon", &edda, &r, json!({"from": from, "to": to}));
        w.problems("canon", &vael)
    };
    assert!(said("year 55", "year 101 day 3").is_empty());
    assert!(said("", "").is_empty(), "an open end isn't compared");
    assert!(
        said(
            "between year 50 and year 60",
            "between year 90 and year 110"
        )
        .is_empty(),
        "it may fit"
    );
    assert_eq!(
        said("year 77", "year 103"),
        ["dates: This lasts longer than Edda (to year 101 day 3)"]
    );
    assert_eq!(
        said("year 54", ""),
        ["dates: This starts before Edda (from year 55)"]
    );
    assert_eq!(
        said("year 102", "year 103"),
        ["dates: This starts after Edda (to year 101 day 3)"]
    );
    assert_eq!(
        said("", "year 20"),
        ["dates: This ends before Edda (from year 55)"]
    );
}

// Refusals.

#[test]
fn types_that_do_not_fit_and_entries_that_are_not_here_are_refused() {
    let w = world();
    let id = w.kind(|k| {
        k.allowed_source_types = vec![w.person.clone()];
        k.allowed_target_types = vec![w.person.clone()];
    });
    let ([a, b], vael) = (w.nobles(["Ada", "Bo"]), w.entry(&w.place, "Vael"));
    let before = w.log();
    assert_eq!(
        refusal(w.add("canon", &a, &id, &vael)),
        "Parentage: Vael is of the type Place, which isn't allowed here"
    );
    refusal(w.u.add_relationship("canon", &a, &id, true, &vael));
    let late = w.u.create_entry(&w.noble, "alt", "Late").unwrap().id;
    let after = w.log();
    for (timeline, x, y) in [
        ("canon", &a, &late),
        ("canon", &late, &a),
        ("nowhere", &a, &b),
    ] {
        assert!(matches!(
            w.add(timeline, x, &id, y),
            Err(CoreError::NotFound(_))
        ));
    }
    assert!(matches!(
        w.add("canon", &a, "no-kind", &b),
        Err(CoreError::NotFound(_))
    ));
    assert!(matches!(
        w.u.relationships("canon", &late),
        Err(CoreError::NotFound(_))
    ));
    assert_eq!((w.rows(), w.log()), (0, after));
    assert_eq!(after, before + 2, "only the new entry was written");
    w.add("alt", &late, &id, &a).unwrap();
    // A type that is no longer allowed stays, and is pointed out.
    let mut k = w.u.relationship_types().unwrap().remove(0);
    k.allowed_source_types = vec![w.place.clone()];
    w.u.save_relationship_type(&k).unwrap();
    assert_eq!(
        w.problems("alt", &a),
        ["type: Parentage: Late is of the type Noble, which isn't allowed here"]
    );
}

#[test]
fn a_circle_of_any_length_is_refused_and_nothing_is_written() {
    let w = world();
    let id = w.parentage();
    let [aldric, ysolde, osric, edda] = w.nobles(["Aldric", "Ysolde", "Osric", "Edda"]);
    assert_eq!(
        refusal(w.add("canon", &edda, &id, &edda)),
        "This would run in a circle: Edda parent of Edda"
    );
    w.add("canon", &aldric, &id, &ysolde).unwrap();
    assert_eq!(
        refusal(w.u.add_relationship("canon", &aldric, &id, true, &ysolde)),
        "This would run in a circle: Aldric parent of Ysolde"
    );
    w.add("canon", &ysolde, &id, &osric).unwrap();
    w.add("canon", &osric, &id, &edda).unwrap();
    let before = (w.rows(), w.log());
    assert_eq!(
        refusal(w.add("canon", &edda, &id, &aldric)),
        "This would run in a circle: Aldric parent of Ysolde, Ysolde parent of Osric, Osric parent of Edda"
    );
    assert_eq!((w.rows(), w.log()), before);
    // Two ways to the same entry are no circle, and another kind has its own.
    w.add("canon", &aldric, &id, &edda).unwrap();
    let other = w.kind(|k| k.name = "Other".into());
    w.add("canon", &edda, &other, &aldric).unwrap();
}

#[test]
fn a_change_in_canon_that_closes_a_circle_in_a_branch_is_refused() {
    let w = world();
    let id = w.parentage();
    let [a, b, c] = w.nobles(["Ada", "Bo", "Cy"]);
    w.add("alt2", &b, &id, &c).unwrap();
    w.add("canon", &c, &id, &a).unwrap();
    let before = (w.rows(), w.log());
    assert_eq!(
        refusal(w.add("canon", &a, &id, &b)),
        "This would run in a circle in the timeline Later: Bo parent of Cy, Cy parent of Ada"
    );
    assert_eq!((w.rows(), w.log()), before);
    // Where the branch says otherwise there is no circle.
    let c_a = w.u.relationships("canon", &c).unwrap().remove(0).id;
    w.u.remove_relationship("alt", &c_a).unwrap();
    let a_b = w.add("canon", &a, &id, &b).unwrap();
    // Taking that back closes it.
    assert!(refusal(w.u.inherit_relationship("alt", &c_a)).contains("in the timeline Later"));
    assert_eq!(w.page("alt", &c), ["parent of Ada (removed)"]);
    // So does an earlier date, which brings a relationship into the branches.
    let hidden = w.patch("canon", &a, &a_b.id, json!({"from": "year 150"}));
    w.u.inherit_relationship("alt", &c_a).unwrap();
    let earlier: RelationshipPatch = serde_json::from_value(json!({"from": "year 50"})).unwrap();
    let said = refusal(w.u.update_relationship("canon", &a, &hidden.id, &earlier));
    assert!(said.contains("in the timeline Later"), "{said}");
    assert_eq!(
        w.u.relationships("canon", &a)
            .unwrap()
            .iter()
            .filter(|r| r.from == "year 150")
            .count(),
        1
    );
}

#[test]
fn a_circle_from_an_import_stays_editable_and_removable_and_the_rule_cannot_be_switched_on_over_one()
 {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b, c] = w.nobles(["Ada", "Bo", "Cy"]);
    w.add("canon", &a, &id, &b).unwrap();
    let last = w.add("canon", &b, &id, &c).unwrap();
    w.add("alt", &c, &id, &a).unwrap();
    let mut k = w.u.relationship_types().unwrap().remove(0);
    k.acyclic = true;
    let said = refusal(w.u.save_relationship_type(&k));
    assert!(
        said.contains("The claimant wins") && said.contains("Ada parent of Bo"),
        "{said}"
    );
    assert!(!w.u.relationship_types().unwrap()[0].acyclic);
    w.sql("UPDATE relationship_type SET acyclic = 1");
    w.patch(
        "alt",
        &b,
        &last.id,
        json!({"notes": "still here", "from": "year 3"}),
    );
    w.patch("canon", &b, &last.id, json!({"notes": "here too"}));
    k.name = "Descent".into();
    w.u.save_relationship_type(&k).unwrap();
    w.u.remove_relationship("alt", &last.id).unwrap();
    assert!(refusal(w.u.inherit_relationship("alt", &last.id)).contains("circle"));
}

#[test]
fn a_claim_closes_no_circle() {
    let w = world();
    let id = w.parentage();
    let [a, b] = w.nobles(["Ada", "Bo"]);
    w.add("canon", &a, &id, &b).unwrap();
    w.sql(&format!("UPDATE relationship SET perspective_id = '{a}'"));
    w.add("canon", &b, &id, &a).unwrap();
}

/// What each timeline holds of a relationship: there (true) or taken out.
type Model = Vec<(usize, usize, BTreeMap<usize, bool>)>;

fn has_circle(model: &Model, timeline: usize) -> bool {
    let seen = |held: &BTreeMap<usize, bool>| {
        let nearest = (0..=timeline).rev().find_map(|t| held.get(&t));
        nearest == Some(&true)
    };
    let mut left: Vec<(usize, usize)> = model
        .iter()
        .filter(|(.., held)| seen(held))
        .map(|(a, b, _)| (*a, *b))
        .collect();
    // Take away what nothing leads to, over and over: what is left runs in a circle.
    loop {
        let targets: BTreeSet<usize> = left.iter().map(|e| e.1).collect();
        let rest: Vec<_> = left
            .iter()
            .copied()
            .filter(|e| targets.contains(&e.0))
            .collect();
        if rest.len() == left.len() {
            return !rest.is_empty();
        }
        left = rest;
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]
    #[test]
    fn circles_are_refused_exactly_when_a_simple_check_finds_one(
        steps in prop::collection::vec((0usize..6, 0usize..3, 0usize..6, 0usize..6), 1..40)
    ) {
        let w = world();
        let id = w.parentage();
        let who = w.nobles(["A", "B", "C", "D", "E", "F"]);
        let names = ["canon", "alt", "alt2"];
        let mut model: Model = vec![];
        let mut ids: Vec<String> = vec![];
        for (what, t, x, y) in steps {
            let mut next = model.clone();
            let done = if what < 3 || model.is_empty() {
                next.push((x, y, BTreeMap::from([(t, true)])));
                w.add(names[t], &who[x], &id, &who[y]).map(|r| ids.push(r.id))
            } else {
                let n = (x * 6 + y) % model.len();
                let held = &mut next[n].2;
                let above = (0..t).rev().find_map(|t| held.get(&t)).copied();
                let shown = held.get(&t).copied().or(above) == Some(true);
                if what == 3 {
                    match (shown, above) {
                        (false, _) => {}
                        (true, Some(true)) => _ = held.insert(t, false),
                        (true, _) => _ = held.remove(&t),
                    }
                    // Nothing left to take out: the branches forget it.
                    for t in 0..3 {
                        let live = (0..t).any(|t| held.get(&t) == Some(&true));
                        if held.get(&t) == Some(&false) && !live {
                            held.remove(&t);
                        }
                    }
                    let done = w.u.remove_relationship(names[t], &ids[n]);
                    prop_assert_eq!(done.is_ok(), shown);
                    Ok(())
                } else if what == 4 && shown {
                    // A version of its own stays when the one above goes.
                    held.insert(t, true);
                    let patch = json!({"notes": format!("{} {t}", w.log())});
                    let patch: RelationshipPatch = serde_json::from_value(patch).unwrap();
                    let entry = &who[model[n].0];
                    w.u.update_relationship(names[t], entry, &ids[n], &patch).map(|_| ())
                } else if what == 5 && held.contains_key(&t) && above == Some(true) {
                    held.remove(&t);
                    w.u.inherit_relationship(names[t], &ids[n])
                } else {
                    if what == 5 {
                        prop_assert!(w.u.inherit_relationship(names[t], &ids[n]).is_err());
                    }
                    Ok(())
                }
            };
            let circle = (0..3).any(|t| has_circle(&next, t));
            prop_assert_eq!(done.is_err(), circle, "{:?}", done);
            if !circle {
                model = next;
            }
            // The rows are what the model says, tombstones included.
            let rows: usize = model.iter().map(|(.., held)| held.len()).sum();
            prop_assert_eq!(w.rows() as usize, rows);
        }
        for (t, name) in names.into_iter().enumerate() {
            prop_assert!(!has_circle(&model, t), "{}", name);
        }
        prop_assert!(validate(w.dir()).unwrap().entry_problems.is_empty());
    }
}

// Timelines.

#[test]
fn a_branch_gets_a_version_of_its_own_and_can_go_back() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let r = w.add("canon", &a, &id, &b).unwrap().id;
    let notes = |t: &str| {
        let r = w.u.relationships(t, &b).unwrap().remove(0);
        (r.notes, r.own_version)
    };
    w.patch("alt", &a, &r, json!({"notes": "there"}));
    w.patch("canon", &a, &r, json!({"status": "secret"}));
    assert_eq!(notes("canon"), ("".into(), true));
    assert_eq!(notes("alt"), ("there".into(), true));
    assert_eq!(notes("alt2"), ("there".into(), false));
    assert_eq!(w.rows(), 2);
    assert_eq!(
        w.count("SELECT count(*) FROM entity_version"),
        2,
        "the entries stay canon's"
    );
    w.u.inherit_relationship("alt", &r).unwrap();
    assert_eq!(notes("alt"), ("".into(), false));
    // Only there: nothing to go back to.
    refusal(w.u.inherit_relationship("canon", &r));
    assert!(matches!(
        w.u.inherit_relationship("alt", &r),
        Err(CoreError::NotFound(_))
    ));
    assert_eq!(w.rows(), 1);
}

#[test]
fn removing_leaves_a_mark_only_where_there_is_something_above_to_take_out() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let r = w.add("canon", &a, &id, &b).unwrap().id;
    w.patch("alt", &a, &r, json!({"notes": "own"}));
    w.u.remove_relationship("alt", &r).unwrap();
    assert_eq!(w.page("alt", &b), ["child of Ada (removed)"]);
    assert_eq!(w.u.relationships("alt", &a).unwrap()[0].notes, "own");
    assert_eq!(w.page("alt2", &b), Vec::<String>::new());
    assert_eq!(w.page("canon", &b), ["child of Ada"]);
    assert!(matches!(
        w.u.remove_relationship("alt", &r),
        Err(CoreError::NotFound(_))
    ));
    let none = RelationshipPatch::default();
    assert!(
        w.u.update_relationship("alt", &a, &r, &none).is_err(),
        "bring it back first"
    );
    w.u.inherit_relationship("alt", &r).unwrap();
    assert_eq!(w.page("alt", &b), ["child of Ada"]);

    // A version of its own in alt keeps the mark below it when canon's goes.
    w.patch("alt", &a, &r, json!({"notes": "own"}));
    w.u.remove_relationship("alt2", &r).unwrap();
    w.u.remove_relationship("canon", &r).unwrap();
    assert_eq!(
        (w.page("canon", &a), w.page("alt", &a)),
        (vec![], vec!["parent of Bo".into()])
    );
    assert_eq!(w.page("alt2", &a), ["parent of Bo (removed)"]);
    // Then nothing is left above it.
    w.u.remove_relationship("alt", &r).unwrap();
    assert_eq!(w.rows(), 0);
    w.u.archive_entry(&a).unwrap();
    assert!(w.u.delete_entry(&a).unwrap().deleted);
}

#[test]
fn one_whose_other_entry_is_not_here_is_not_listed_but_can_be_removed() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let r = w.add("alt", &a, &id, &b).unwrap().id;
    w.sql(&format!(
        "INSERT INTO entity_version(entity_id, timeline_id, name, tombstone) VALUES ('{b}', 'alt', 'Bo', 1)"
    ));
    assert!(w.page("alt", &a).is_empty());
    w.u.remove_relationship("alt", &r).unwrap();
    assert_eq!(w.rows(), 0);
}

// History and undo.

#[test]
fn both_pages_list_a_change_and_restoring_a_version_leaves_relationships_alone() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    w.pass();
    let r = w.add("canon", &a, &id, &b).unwrap().id;
    w.pass();
    w.patch("canon", &b, &r, json!({"notes": "x"}));
    w.pass();
    let rename = EntryPatch {
        name: Some("Ada II".into()),
        ..Default::default()
    };
    w.u.update_entry("canon", &a, &rename).unwrap();
    w.pass();
    // In another timeline: not a change to these pages.
    w.patch("alt", &b, &r, json!({"notes": "y"}));
    let words = |t: &str, id: &str| w.saves(t, id).into_iter().map(|s| s.1).collect::<Vec<_>>();
    assert_eq!(
        words("canon", &a),
        ["Name", "Relationships", "Relationships", "Created"]
    );
    assert_eq!(
        words("canon", &b),
        ["Relationships", "Relationships", "Created"]
    );
    assert_eq!(words("alt", &b), ["Relationships", "Created"]);

    let first = w.saves("canon", &a).last().unwrap().0;
    let back = w.u.restore_revision("canon", &a, first, false).unwrap();
    assert_eq!(back.entry.name, "Ada");
    assert_eq!(w.u.relationships("canon", &a).unwrap()[0].notes, "x");
    assert_eq!(
        w.u.past_entry("canon", &a, w.saves("canon", &a)[2].0)
            .unwrap()
            .name,
        "Ada"
    );
}

#[test]
fn undo_takes_back_adding_changing_and_removing() {
    let w = world();
    let id = w.kind(|k| k.name = "Reign".into());
    let [a, b] = w.nobles(["Ada", "Bo"]);
    w.pass();
    let r = w.add("canon", &a, &id, &b).unwrap().id;
    w.pass();
    w.undo("canon", &b).unwrap();
    assert_eq!(w.rows(), 0);
    w.undo("canon", &a).unwrap(); // the other page undoes the undo
    let full = json!({"from": "between year 2 and year 3", "strength": 0.1, "status": "s", "source": "q",
        "notes": "n", "canon_status": "canon", "metadata": "{\"b\": [1.5], \"a\": 1}"});
    w.pass();
    w.patch("canon", &a, &r, full);
    let before = w.u.relationships("canon", &a).unwrap();
    // Another relationship takes the row number in between.
    w.pass();
    w.u.remove_relationship("canon", &r).unwrap();
    let [c, d] = w.nobles(["Cy", "Di"]);
    w.add("canon", &c, &id, &d).unwrap();
    w.undo("canon", &a).unwrap();
    let mut after = w.u.relationships("canon", &a).unwrap();
    assert_eq!(after[0].metadata, "{\"b\":[1.5],\"a\":1}");
    after[0].metadata.clone_from(&before[0].metadata);
    assert_eq!(after, before);
    assert_eq!(w.page("canon", &c), ["parent of Di"]);
    assert_eq!(w.count("SELECT count(*) FROM entity_version"), 4);
    // The bounds are the numbers they were, the open ones too.
    assert_eq!(w.count("SELECT count(*) FROM relationship WHERE valid_to_hi = 9223372036854775807 AND typeof(valid_to_hi) = 'integer'"), 2);
}

#[test]
fn undo_in_a_branch_gives_it_no_version_of_the_entry() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    w.u.set_tags(&a, &["coast".into()]).unwrap();
    let r = w.add("canon", &a, &id, &b).unwrap().id;
    w.pass();
    w.u.remove_relationship("alt", &r).unwrap();
    assert!(w.page("alt", &a)[0].contains("removed"));
    w.undo("alt", &a).unwrap();
    assert_eq!(w.page("alt", &a), ["parent of Bo"]);
    assert_eq!(
        (w.rows(), w.count("SELECT count(*) FROM entity_version")),
        (1, 2)
    );
    assert!(!w.u.entry("alt", &a).unwrap().unwrap().own_version);
    w.pass();
    w.patch("alt", &a, &r, json!({"notes": "own"}));
    w.undo("alt", &a).unwrap();
    assert_eq!(
        (w.rows(), w.count("SELECT count(*) FROM entity_version")),
        (1, 2)
    );
    // Nothing differs: nothing is written.
    w.pass();
    let (last, log) = (w.saves("alt", &a)[0].0, w.log());
    let same = w.u.restore_revision("alt", &a, last, true).unwrap();
    assert_eq!((same.entry.tags, w.log()), (vec!["coast".to_string()], log));
}

#[test]
fn undoing_a_removal_in_canon_brings_back_what_the_branches_said() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let r = w.add("canon", &a, &id, &b).unwrap().id;
    w.u.remove_relationship("alt", &r).unwrap();
    w.pass();
    w.u.remove_relationship("canon", &r).unwrap();
    assert_eq!(w.rows(), 0);
    w.undo("canon", &a).unwrap();
    assert_eq!(w.page("canon", &a), ["parent of Bo"]);
    assert_eq!(w.page("alt", &a), ["parent of Bo (removed)"]);
    // Undone in the branch instead, there is nothing above to take out, so no mark stays behind.
    w.pass();
    w.u.remove_relationship("canon", &r).unwrap();
    w.undo("alt", &a).unwrap();
    assert_eq!(w.rows(), 0);
}

#[test]
fn undo_is_refused_when_it_would_close_a_circle_or_misses_an_entry() {
    let w = world();
    let id = w.parentage();
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let r = w.add("canon", &a, &id, &b).unwrap().id;
    w.pass();
    w.u.remove_relationship("canon", &r).unwrap();
    w.pass();
    let back = w.add("alt", &b, &id, &a).unwrap().id;
    let (rows, log) = (w.rows(), w.log());
    let before = w.saves("canon", &a)[1].0;
    let said = refusal(w.u.restore_revision("canon", &a, before, true));
    assert!(
        said.contains("circle in the timeline The claimant wins"),
        "{said}"
    );
    assert_eq!((w.rows(), w.log()), (rows, log));
    w.u.remove_relationship("alt", &back).unwrap();
    w.u.archive_entry(&b).unwrap();
    assert!(w.u.delete_entry(&b).unwrap().deleted);
    let said = refusal(w.u.restore_revision("canon", &a, before, true));
    assert!(said.contains("deleted since"), "{said}");
}

#[test]
fn undo_never_deletes_a_relationship_whose_beginning_is_no_longer_in_the_history() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let first = w.saves("canon", &a)[0].0;
    let r = w.add("canon", &a, &id, &b).unwrap().id;
    w.pass();
    w.patch("canon", &a, &r, json!({"notes": "x"}));
    w.sql("DELETE FROM revision WHERE record_kind = 'relationship' AND op = 'insert'");
    w.u.restore_revision("canon", &a, first, true).unwrap();
    assert_eq!(w.rows(), 1);
}

// Everything around it.

#[test]
fn a_template_and_a_duplicate_carry_every_part_of_a_kind() {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create_in(tmp.path(), "First").unwrap();
    let people = u.create_type("People", None).unwrap().id;
    let mut k = kind("Reign", "rules", "ruled by");
    k.wording = serde_json::from_value(json!({"forward_past": "ruled", "by_field":
        {"field": "f", "words": {"x": {"forward": "a", "inverse": "b"}}}}))
    .unwrap();
    (k.max_sources, k.max_targets, k.acyclic) = (Some(1), Some(7), true);
    k.allowed_source_types = vec![people.clone()];
    let saved = u.save_relationship_type(&k).unwrap();
    let e = u.create_entry(&people, "canon", "E").unwrap().id;
    let f = u.create_entry(&people, "canon", "F").unwrap().id;
    let r = u
        .add_relationship("canon", &e, &saved.id, false, &f)
        .unwrap()
        .id;
    let patch: RelationshipPatch =
        serde_json::from_value(json!({"status": "s", "notes": "n"})).unwrap();
    u.update_relationship("canon", &e, &r, &patch).unwrap();
    let second = Universe::create_in_from(tmp.path(), "Second", Path::new(&u.info().path)).unwrap();
    assert_eq!(second.relationship_types().unwrap(), [saved]);
    let copy = u.duplicate().unwrap();
    assert_eq!(
        copy.relationship_types().unwrap(),
        u.relationship_types().unwrap()
    );
    assert_eq!(
        copy.relationships("canon", &f).unwrap(),
        u.relationships("canon", &f).unwrap()
    );
}

#[test]
fn validate_reports_circles_once_and_types_that_are_not_allowed() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let vael = w.entry(&w.place, "Vael");
    for (x, y) in [(&a, &b), (&b, &a), (&a, &vael)] {
        w.add("canon", x, &id, y).unwrap();
    }
    assert!(validate(w.dir()).unwrap().entry_problems.is_empty());
    w.sql(&format!(
        "UPDATE relationship_type SET acyclic = 1, allowed_target_types = '[\"{}\"]'",
        w.person
    ));
    let found = validate(w.dir()).unwrap();
    assert!(found.damage.is_empty());
    let said: Vec<_> = found
        .entry_problems
        .iter()
        .map(|p| (p.name.as_str(), p.timeline.as_str(), p.problem.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            (
                "Ada",
                "canon",
                "Parentage runs in a circle: Ada parent of Bo, Bo parent of Ada"
            ),
            (
                "Vael",
                "canon",
                "Parentage: Vael is of the type Place, which isn't allowed here"
            ),
        ]
    );
    w.sql("UPDATE relationship_type SET allowed_source_types = '7'");
    let damage = validate(w.dir()).unwrap().damage;
    assert!(
        damage.len() == 1 && damage[0].contains("Parentage is damaged"),
        "{damage:?}"
    );
}

/// Every relationship of every test world is on the pages of both its entries.
#[test]
fn every_world_reads_from_both_sides() {
    let worlds = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/worlds");
    let mut worlds: Vec<PathBuf> = std::fs::read_dir(worlds)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|f| f.is_dir())
        .collect();
    worlds.sort();
    assert_eq!(worlds.len(), 7);
    let mut said = BTreeSet::new();
    for world in worlds {
        let tmp = tempfile::tempdir().unwrap();
        let u = Universe::open(Path::new(&import(&world, tmp.path()).unwrap().path)).unwrap();
        let kinds = u.relationship_types().unwrap();
        let text = std::fs::read_to_string(world.join("universe.json")).unwrap();
        let data: serde_json::Value = serde_json::from_str(&text).unwrap();
        let rows = data["relationships"].as_array().unwrap();
        for r in rows.iter().filter(|r| r["timeline_id"] == "canon") {
            let text = |key: &str| r[key].as_str().unwrap();
            let kind = kinds.iter().find(|k| k.id == text("type_id")).unwrap();
            let itself = r["source_id"] == r["target_id"];
            for (page, other, label) in [
                ("source_id", "target_id", &kind.forward_label),
                ("target_id", "source_id", &kind.inverse_label),
            ] {
                let page = u.relationships("canon", text(page)).unwrap();
                let here: Vec<_> = page.iter().filter(|x| x.id == text("lineage_id")).collect();
                assert_eq!(here.len(), 1, "{world:?} {r}");
                assert_eq!(here[0].other.id, text(other));
                if !itself {
                    assert_eq!(&here[0].phrase, label);
                }
                said.extend(here[0].problems.iter().map(|p| {
                    format!(
                        "{}: {}: {}",
                        data["universe"]["name"].as_str().unwrap(),
                        p.key,
                        p.message
                    )
                }));
            }
        }
    }
    let expected = "Untitled (do not use yet): dates: This starts after Anna (to year 340)";
    assert_eq!(said.into_iter().collect::<Vec<_>>(), [expected]);
}

// Found in review.

#[test]
fn a_damaged_kind_is_marked_and_hides_nothing() {
    for (column, value) in [
        (
            "metadata_schema_json",
            r#"'{"fields": [{"id": "f", "key": "Office-Hours", "label": "x", "kind": "text"}]}'"#,
        ),
        ("allowed_target_types", "'{}'"),
        ("max_sources", "5000000000"),
        ("max_targets", "'many'"),
    ] {
        let w = world();
        let good = w.kind(|k| k.name = "Good".into());
        let bad = w.kind(|k| k.name = "Bad".into());
        let [a, b] = w.nobles(["Ada", "Bo"]);
        w.add("canon", &a, &good, &b).unwrap();
        let r = w.add("canon", &a, &bad, &b).unwrap();
        w.sql(&format!(
            "UPDATE relationship_type SET {column} = {value} WHERE id = '{bad}'"
        ));
        let kinds = w.u.relationship_types().unwrap();
        let marked = kinds.iter().map(|k| (k.name.as_str(), k.damaged.is_some()));
        assert_eq!(
            marked.collect::<Vec<_>>(),
            [("Bad", true), ("Good", false)],
            "{column}"
        );
        assert_eq!(w.page("canon", &a), ["parent of Bo"; 2]);
        let problems = w.problems("canon", &a);
        assert_eq!(
            problems,
            [format!("kind: {}", kinds[0].damaged.as_ref().unwrap())]
        );
        assert!(
            problems[0].contains("The kind of relationship Bad is damaged")
                && !problems[0].contains("database"),
            "{problems:?}"
        );
        assert_eq!(
            w.u.relationships_of_kind("canon", &bad, 3).unwrap().len(),
            1
        );
        // Saving it, or adding to it, would go by rules nobody can read.
        let before = w.log();
        refusal(w.u.save_relationship_type(&kinds[0]));
        refusal(w.u.preview_relationship_type(&kinds[0]));
        refusal(w.add("canon", &b, &bad, &a));
        refusal(w.u.delete_relationship_type(&bad));
        assert_eq!(w.log(), before);
        assert_eq!(
            validate(w.dir()).unwrap().damage,
            [kinds[0].damaged.clone().unwrap()]
        );
        w.u.remove_relationship("canon", &r.id).unwrap();
        w.u.delete_relationship_type(&bad).unwrap();
        assert_eq!(w.u.relationship_types().unwrap().len(), 1);
    }
}

#[test]
fn dates_the_wrong_way_round_count_for_nothing() {
    let w = world();
    let id = w.kind(|k| (k.max_sources, k.source_must_exist) = (Some(1), true));
    let ([a, b], vael) = (w.nobles(["Ada", "Bo"]), w.entry(&w.place, "Vael"));
    let r = w.add("canon", &a, &id, &vael).unwrap();
    w.patch(
        "canon",
        &a,
        &r.id,
        json!({"from": "year 5", "to": "year 6"}),
    );
    let r = w.add("canon", &b, &id, &vael).unwrap();
    // First without older dates, when open bounds would last for ever, then with some.
    for _ in 0..2 {
        w.patch(
            "canon",
            &b,
            &r.id,
            json!({"from": "year 9", "to": "year 3"}),
        );
        assert_eq!(
            w.problems("canon", &vael),
            ["dates: The start is after the end"]
        );
        w.patch(
            "canon",
            &b,
            &r.id,
            json!({"from": "year 5", "to": "year 6"}),
        );
        assert_eq!(w.problems("canon", &vael).len(), 2);
    }
}

#[test]
fn a_patch_that_changes_nothing_writes_nothing() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let r = w.add("canon", &a, &id, &b).unwrap().id;
    w.patch(
        "canon",
        &a,
        &r,
        json!({"from": "soon", "notes": "n", "strength": 2}),
    );
    let before = (w.rows(), w.log());
    for same in [
        json!({}),
        json!({"from": "soon", "to": "", "notes": "n", "strength": 2, "source": "", "metadata": "{}"}),
    ] {
        let seen = w.patch("alt", &a, &r, same);
        assert!(!seen.own_version && seen.notes == "n");
    }
    assert_eq!((w.rows(), w.log()), before);
    assert!(
        w.patch("alt", &a, &r, json!({"strength": null}))
            .own_version
    );
}

#[test]
fn an_unknown_canon_status_is_refused_in_words() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let r = w.add("canon", &a, &id, &b).unwrap().id;
    let patch = RelationshipPatch {
        canon_status: Some("maybe".into()),
        ..Default::default()
    };
    let said = refusal(w.u.update_relationship("canon", &a, &r, &patch));
    assert_eq!(said, "there is no canon status 'maybe'");
}

#[test]
fn a_version_from_above_that_is_not_shown_here_cannot_be_gone_back_to() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    let changed = w.add("canon", &a, &id, &b).unwrap().id;
    let removed = w.add("canon", &b, &id, &a).unwrap().id;
    w.patch("alt", &a, &changed, json!({"notes": "own"}));
    w.u.remove_relationship("alt", &removed).unwrap();
    // Alt leaves canon in year 100.
    w.patch("canon", &a, &changed, json!({"from": "year 150"}));
    w.patch("canon", &a, &removed, json!({"from": "year 150"}));
    let before = (w.rows(), w.log(), w.page("alt", &a));
    for id in [&changed, &removed] {
        let said = refusal(w.u.inherit_relationship("alt", id));
        assert!(said.contains("isn't part of this timeline"), "{said}");
    }
    assert_eq!((w.rows(), w.log(), w.page("alt", &a)), before);
}

#[test]
fn a_kind_shows_real_pairs_with_the_words_of_each_side() {
    let w = world();
    let id = w.kind(|k| k.wording.forward_past = "was parent of".into());
    let [a, b, c] = w.nobles(["Ada", "Bo", "Cy"]);
    w.add("canon", &a, &id, &a).unwrap(); // no example of two sides
    let r = w.add("canon", &a, &id, &b).unwrap().id;
    w.patch("canon", &a, &r, json!({"to": "year 9"}));
    w.add("alt", &b, &id, &c).unwrap();
    let pairs = |timeline: &str, limit: u32| -> Vec<String> {
        let all =
            w.u.relationships_of_kind(timeline, &id, limit)
                .unwrap()
                .into_iter();
        all.map(|p| {
            format!(
                "{} {} {}, {}",
                p.source.name, p.forward, p.target.name, p.inverse
            )
        })
        .collect()
    };
    assert_eq!(pairs("canon", 5), ["Ada was parent of Bo, child of"]);
    assert_eq!((pairs("alt", 5).len(), pairs("alt", 1).len()), (2, 1));
    assert!(
        w.u.relationships_of_kind("canon", "no-kind", 5)
            .unwrap()
            .is_empty()
    );
}

/// The entry gets its own version in the branch after one of its relationships changed there.
#[test]
fn a_change_in_a_branch_stays_listed_when_the_entry_gets_its_own_version_there() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    w.pass();
    let rename = |timeline: &str, name: &str| {
        let patch = EntryPatch {
            name: Some(name.into()),
            ..Default::default()
        };
        w.u.update_entry(timeline, &a, &patch).unwrap();
        w.pass();
    };
    rename("canon", "Ada I");
    w.add("alt", &a, &id, &b).unwrap();
    w.pass();
    rename("alt", "Ada II");
    rename("canon", "Elsewhere");
    let steps = w.saves("alt", &a);
    let words: Vec<_> = steps.iter().map(|s| s.1.as_str()).collect();
    assert_eq!(words, ["Name", "Relationships", "Oldest version kept"]);
    for (step, name, linked) in [(1, "Ada I", 1), (2, "Ada I", 0), (0, "Ada II", 1)] {
        w.u.restore_revision("alt", &a, steps[step].0, true)
            .unwrap();
        w.pass();
        assert_eq!(w.u.entry("alt", &a).unwrap().unwrap().name, name);
        assert_eq!(w.page("alt", &a).len(), linked);
    }
}

#[test]
fn an_undo_says_whether_it_changed_relationships() {
    let w = world();
    let id = w.kind(|_| {});
    let [a, b] = w.nobles(["Ada", "Bo"]);
    w.pass();
    w.add("canon", &a, &id, &b).unwrap();
    w.pass();
    let steps = w.saves("canon", &a);
    let entry = w.u.entry("canon", &a).unwrap().unwrap();
    let to = |step: usize, undo: bool| {
        let saved =
            w.u.restore_revision("canon", &a, steps[step].0, undo)
                .unwrap();
        assert_eq!(saved.entry, entry);
        saved.relationships_changed
    };
    assert!(!to(1, false), "restoring a version leaves them alone");
    assert!(!to(0, true), "nothing to change");
    assert!(to(1, true));
    assert!(to(0, true));
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]
    /// Every step back and forward shows what the page showed then.
    #[test]
    fn undo_and_redo_go_through_the_same_pages(
        branch in any::<bool>(), steps in prop::collection::vec((0usize..6, 0usize..3), 1..12)
    ) {
        let w = world();
        let id = w.kind(|_| {});
        let [a, b] = w.nobles(["A", "B"]);
        let t = if branch { "alt" } else { "canon" };
        let mut ids: Vec<String> =
            (0..2).map(|_| w.add("canon", &a, &id, &b).unwrap().id).collect();
        w.pass();
        let page = || {
            let all = w.u.relationships(t, &a).unwrap().into_iter();
            let all = all.map(|r| (r.id, r.notes, r.to, r.own_version, r.removed));
            (w.u.entry(t, &a).unwrap().unwrap().name, all.collect::<BTreeSet<_>>())
        };
        let mut then = BTreeMap::from([(w.saves(t, &a)[0].0, page())]);
        for (n, (what, which)) in steps.into_iter().enumerate() {
            let r = ids[which % ids.len()].clone();
            let patch = |json| {
                let patch: RelationshipPatch = serde_json::from_value(json).unwrap();
                w.u.update_relationship(t, &a, &r, &patch).map(|_| ())
            };
            // Some of these are refused, as they would be on the page.
            let _ = match what {
                0 => w.add(t, &b, &id, &a).map(|r| ids.push(r.id)),
                1 => w.u.remove_relationship(t, &r),
                2 => w.u.inherit_relationship(t, &r),
                3 => patch(json!({"notes": n.to_string()})),
                4 => patch(json!({"to": format!("year {}", n + 1)})),
                _ => {
                    let name = Some(format!("A{n}"));
                    let patch = EntryPatch { name, ..Default::default() };
                    w.u.update_entry(t, &a, &patch).map(|_| ())
                }
            };
            w.pass();
            then.insert(w.saves(t, &a)[0].0, page());
        }
        let saves: Vec<i64> = w.saves(t, &a).into_iter().map(|s| s.0).collect();
        let known: Vec<i64> = saves.into_iter().filter(|s| then.contains_key(s)).collect();
        for seq in known.iter().chain(known.iter().rev()) {
            w.u.restore_revision(t, &a, *seq, true).unwrap();
            w.pass();
            prop_assert_eq!(&page(), &then[seq], "{:?}", w.saves(t, &a));
        }
    }
}
