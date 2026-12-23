//! What happened to an entry in its world, told from its dates and those of its relationships (#19).

use rusqlite::Connection;
use serde_json::{Value, json};
use sws_core::{
    CoreError, EntryPatch, FieldDef, Moment, MomentEnd, RelationshipPatch, RelationshipType,
    Universe,
};

struct World {
    u: Universe,
    noble: String,
    marriage: String,
    holding: String,
    dir: tempfile::TempDir,
}

fn kind(u: &Universe, name: &str, words: [&str; 4]) -> String {
    let kind: RelationshipType = serde_json::from_value(json!({
        "id": "", "key": "", "name": name, "forward_label": words[0], "inverse_label": words[1],
        "wording": {"forward_past": words[2], "inverse_past": words[3], "by_field": null},
        "directed": words[0] != words[1], "acyclic": false, "source_must_exist": false, "target_must_exist": false,
        "allowed_source_types": [], "allowed_target_types": [], "max_sources": null, "max_targets": null,
        "fields": [], "used": 0}))
    .unwrap();
    u.save_relationship_type(&kind).unwrap().id
}

fn fields(value: Value) -> Vec<FieldDef> {
    serde_json::from_value(value).unwrap()
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let mut u = Universe::create(dir.path(), "T").unwrap();
    let person = u.create_type("Person", None).unwrap().id;
    let noble = u.create_type("Noble", Some(&person)).unwrap().id;
    let of_person = json!([{"id": "b", "key": "born", "label": "Born", "kind": "date"}, {"id": "n", "key": "n", "label": "N", "kind": "number"}]);
    u.apply_type_change(&person, &fields(of_person), 1).unwrap();
    let of_noble = json!([{"id": "r", "key": "reign", "label": "Reign", "kind": "date"}, {"id": "d", "key": "died", "label": "Died", "kind": "date"}]);
    u.apply_type_change(&noble, &fields(of_noble), 1).unwrap();
    let marriage = kind(&u, "Marriage", ["married to", "married to", "", ""]);
    let holding = kind(&u, "Holding", ["holds", "held by", "held", "was held by"]);
    Connection::open(dir.path().join("universe.sqlite"))
        .unwrap()
        .execute("INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 400000)", [])
        .unwrap();
    World {
        u,
        noble,
        marriage,
        holding,
        dir,
    }
}

impl World {
    fn add(&self, name: &str) -> String {
        self.u.create_entry(&self.noble, "canon", name).unwrap().id
    }
    fn dates(&self, id: &str, own: Value, attributes: Value) {
        let patch = EntryPatch {
            dates_meta: Some(own.to_string()),
            attributes: Some(attributes.to_string()),
            ..EntryPatch::default()
        };
        self.u.update_entry("canon", id, &patch).unwrap();
    }
    fn tie(&self, a: &str, kind: &str, b: &str, from: &str, to: &str) -> String {
        let id = self
            .u
            .add_relationship("canon", a, kind, false, b)
            .unwrap()
            .id;
        self.patch("canon", a, &id, json!({"from": from, "to": to}));
        id
    }
    fn patch(&self, timeline: &str, entry: &str, id: &str, patch: Value) {
        let patch: RelationshipPatch = serde_json::from_value(patch).unwrap();
        self.u
            .update_relationship(timeline, entry, id, &patch)
            .unwrap();
    }
    fn tell(&self, timeline: &str, id: &str) -> Vec<String> {
        let all = self.u.chronology(timeline, id).unwrap();
        all.iter().map(words).collect()
    }
}

/// "when: what", with a mark for what is special.
fn words(m: &Moment) -> String {
    let what = match (&m.line, &*m.label) {
        (Some(r), _) => format!("{} {}", r.phrase, r.other.name),
        (None, "") => "self".into(),
        (None, label) => label.into(),
    };
    let end = match m.end {
        MomentEnd::Begins => " begins",
        MomentEnd::Ends => " ends",
        MomentEnd::At => "",
    };
    let marks = [
        (m.unsure, " ~"),
        (m.unread, " ?"),
        (m.backwards, " <"),
        (!m.side.is_empty(), " |"),
    ];
    let marks: String = (marks.iter()).filter(|(on, _)| *on).map(|m| m.1).collect();
    format!("{}: {what}{end}{marks}{}", m.when, m.side)
}
/// An own date as the page stores it: the text and its day, if it can be read.
fn at(year: i64) -> Value {
    json!({"entered": format!("year {year}"), "ticks": year * 365})
}

#[test]
fn a_life_is_told_in_order() {
    let w = world();
    let [aldric, maud, orren, weir] = ["Aldric", "Maud", "Orrenmark", "Weir"].map(|n| w.add(n));
    let last = json!({"entered": "year 1019 day 40", "ticks": 1019 * 365 + 39});
    w.dates(
        &aldric,
        json!({"from": at(961), "to": last}),
        json!({"born": {"from": at(961)}, "died": {"from": last}, "reign": {"from": at(988), "to": last}, "n": 4}),
    );
    w.tie(&aldric, &w.marriage, &maud, "year 989", "year 1019 day 40");
    w.tie(
        &aldric,
        &w.holding,
        &orren,
        "between year 987 and year 988",
        "year 1019 day 40",
    );
    // Without dates it is only under Relationships; since the first day comes after the birth.
    w.tie(&aldric, &w.holding, &maud, "", "");
    w.tie(&weir, &w.marriage, &aldric, "year 961", "");
    assert_eq!(
        w.tell("canon", &aldric),
        [
            "year 961: self begins",
            "year 961: Born",
            "year 961: married to Weir begins",
            "between year 987 and year 988: held Orrenmark begins ~",
            "year 988: Reign begins",
            "year 989: married to Maud begins",
            "year 1019 day 40: married to Maud ends",
            "year 1019 day 40: held Orrenmark ends",
            "year 1019 day 40: Reign ends",
            "year 1019 day 40: Died",
            "year 1019 day 40: self ends",
        ]
    );
    // From the other side, and in the other's own words.
    assert_eq!(
        w.tell("canon", &orren),
        [
            "between year 987 and year 988: was held by Aldric begins ~",
            "year 1019 day 40: was held by Aldric ends"
        ]
    );
}

#[test]
fn one_day_is_one_line_and_what_ends_makes_room() {
    let w = world();
    let [a, b, c] = ["A", "B", "C"].map(|n| w.add(n));
    w.dates(
        &a,
        json!({"from": at(5), "to": at(5)}),
        json!({"reign": {"from": at(7), "to": at(7)}, "died": {"to": at(9)}}),
    );
    w.tie(&a, &w.holding, &b, "year 6", "year 6");
    w.tie(&a, &w.holding, &c, "year 8", "");
    w.tie(&a, &w.marriage, &c, "year 1", "year 8");
    // Perhaps the same day, perhaps not.
    w.tie(
        &a,
        &w.holding,
        &c,
        "between year 10 and year 11",
        "between year 10 and year 11",
    );
    // To itself: told once.
    w.tie(&a, &w.marriage, &a, "year 12", "");
    assert_eq!(
        w.tell("canon", &a),
        [
            "year 1: married to C begins",
            "year 5: self",
            "year 6: held B",
            "year 7: Reign",
            "year 8: married to C ends",
            "year 8: holds C begins",
            "year 9: Died ends",
            "between year 10 and year 11: held C begins ~",
            "between year 10 and year 11: held C ends ~",
            "year 12: married to A begins",
        ]
    );
}

#[test]
fn dates_that_do_not_fit_are_told_and_not_dropped() {
    let w = world();
    let [a, b] = ["A", "B"].map(|n| w.add(n));
    w.dates(
        &a,
        json!({"from": at(50), "to": at(20)}),
        json!({"born": {"from": {"entered": "soon", "ticks": null}}, "died": "year 60", "reign": {"to": {"entered": " "}}}),
    );
    w.tie(&a, &w.holding, &b, "year 40", "year 30");
    w.tie(&a, &w.marriage, &b, "year 45", "one day");
    assert_eq!(
        w.tell("canon", &a),
        [
            "year 20: self ends <",
            "year 30: holds B ends <",
            "year 40: holds B begins <",
            "year 45: married to B begins",
            "year 50: self begins <",
            "year 60: Died",
            "soon: Born ?",
            "one day: married to B ends ?",
        ]
    );
}

#[test]
fn it_follows_the_timeline_and_what_was_removed() {
    let w = world();
    let [a, b, c] = ["A", "B", "C"].map(|n| w.add(n));
    let tie = w.tie(&a, &w.holding, &b, "year 40", "");
    let claimed = w.tie(&a, &w.marriage, &c, "year 41", "");
    w.patch("canon", &a, &claimed, json!({"canon_status": "disputed"}));
    w.patch("alt", &a, &tie, json!({"from": "year 42"}));
    w.u.archive_entry(&b).unwrap();
    assert_eq!(
        w.tell("canon", &a),
        ["year 40: holds B begins", "year 41: married to C begins"]
    );
    assert_eq!(
        w.tell("alt", &a),
        ["year 41: married to C begins", "year 42: holds B begins"]
    );
    let all = w.u.chronology("canon", &a).unwrap();
    assert!(all[0].line.as_ref().unwrap().other.archived);
    assert_eq!(all[1].line.as_ref().unwrap().canon_status, "disputed");
    w.u.remove_relationship("alt", &claimed).unwrap();
    assert_eq!(w.tell("alt", &a), ["year 42: holds B begins"]);
    assert_eq!(w.tell("canon", &a).len(), 2);
    assert!(matches!(
        w.u.chronology("canon", "nobody"),
        Err(CoreError::NotFound(_))
    ));
}

#[test]
fn the_side_someone_fought_on_is_told_from_both_pages() {
    let mut w = world();
    let wars = w.u.create_type("War", None).unwrap().id;
    let fought = kind(&w.u, "Fighting", ["fought in", "was fought by", "", ""]);
    let sides = json!([{"id": "s", "key": "sides", "label": "Sides", "kind": "sides",
        "parts": [{"id": "f", "label": "Fighters", "from": {"kind": fought, "inverse": true}}]}]);
    w.u.apply_type_change(&wars, &fields(sides), 1).unwrap();
    let war =
        w.u.create_entry(&wars, "canon", "The Two Fords")
            .unwrap()
            .id;
    let [a, b, c] = ["A", "B", "C"].map(|n| w.add(n));
    let ties = [&a, &b, &c].map(|x| w.tie(x, &fought, &war, "year 5", ""));
    let value =
        json!({"sides": [{"name": "The Crown", "of": [ties[0]]}, {"name": "", "of": [ties[1]]}]});
    w.dates(&war, json!({}), value);
    assert_eq!(
        w.tell("canon", &a),
        ["year 5: fought in The Two Fords begins |The Crown"]
    );
    assert_eq!(
        w.tell("canon", &war),
        [
            "year 5: was fought by A begins |The Crown",
            "year 5: was fought by B begins |Side 2",
            "year 5: was fought by C begins"
        ]
    );
    drop(w.dir);
}
