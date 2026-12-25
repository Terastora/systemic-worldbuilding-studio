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
        .execute("INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 34560000000)", [])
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
        (None, "") if !m.also.is_empty() => {
            let also: Vec<_> = m.also.iter().map(|(_, label)| label.as_str()).collect();
            format!("self + {}", also.join(" + "))
        }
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
/// An own date as the page sends it.
fn at(year: i64) -> Value {
    json!({"entered": format!("year {year}")})
}

#[test]
fn a_life_is_told_in_order() {
    let w = world();
    let [aldric, maud, orren, weir] = ["Aldric", "Maud", "Orrenmark", "Weir"].map(|n| w.add(n));
    let last = json!({"entered": "year 1019 day 40"});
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
            "year 961: self + Born begins",
            "year 961: married to Weir begins",
            "between year 987 and year 988: held Orrenmark begins ~",
            "year 988: Reign begins",
            "year 989: married to Maud begins",
            "year 1019 day 40: married to Maud ends",
            "year 1019 day 40: held Orrenmark ends",
            "year 1019 day 40: Reign ends",
            "year 1019 day 40: self + Died ends",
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
        json!({"born": {"from": {"entered": "soon"}}, "died": "year 60", "reign": {"to": {"entered": " "}}}),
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
    // The box shows nobody whose kind no line of it takes, or takes from the other end.
    for from in [
        json!({"kind": w.marriage}),
        json!({"kind": fought, "inverse": false}),
    ] {
        let sides = json!([{"id": "s", "key": "sides", "label": "Sides", "kind": "sides",
            "parts": [{"id": "f", "label": "Fighters", "from": from}]}]);
        w.u.apply_type_change(
            &wars,
            &fields(sides),
            w.u.type_info(&wars).unwrap().schema_version,
        )
        .unwrap();
        for id in [&a, &war] {
            let all = w.u.chronology("canon", id).unwrap();
            assert!(all.iter().all(|m| m.side.is_empty()), "{all:?}");
        }
    }
    drop(w.dir);
}

#[test]
fn an_end_never_stands_above_its_own_beginning() {
    let w = world();
    let [a, b] = ["A", "B"].map(|n| w.add(n));
    let maybe = json!({"entered": "between year 987 and year 990"});
    w.dates(
        &a,
        json!({"from": at(988), "to": maybe}),
        json!({"reign": {"from": at(988), "to": maybe}}),
    );
    w.tie(
        &a,
        &w.holding,
        &b,
        "year 988",
        "between year 987 and year 990",
    );
    let maybe = "between year 987 and year 990:";
    assert_eq!(
        w.tell("canon", &a),
        [
            "year 988: self begins".to_string(),
            "year 988: Reign begins".into(),
            "year 988: held B begins".into(),
            format!("{maybe} held B ends ~"),
            format!("{maybe} Reign ends ~"),
            format!("{maybe} self ends ~"),
        ]
    );
    // The last day of the entry has ranks of its own.
    w.dates(
        &a,
        json!({"to": at(987)}),
        json!({"reign": {"from": {"entered": "between year 987 and year 990"}, "to": at(987)}}),
    );
    assert_eq!(
        w.tell("canon", &a)[..3],
        [
            format!("{maybe} Reign begins ~"),
            "year 987: Reign ends".into(),
            "year 987: self ends".into()
        ]
    );
}

/// "before 500" can be any time before; with an end in 400 it was before that.
#[test]
fn a_start_known_only_as_before_a_date_does_not_push_the_end_behind_it() {
    let w = world();
    for (to, told) in [
        ("year 400", "year 400: Reign ends"),
        ("before 400", "before 400: Reign ends ~"),
        ("circa 400", "circa 400: Reign ends ~"),
    ] {
        let a = w.add("A");
        let reign = json!({"from": {"entered": "before 500"}, "to": {"entered": to}});
        w.dates(
            &a,
            json!({}),
            json!({"reign": reign, "died": {"from": at(450)}}),
        );
        let lines = w.tell("canon", &a);
        assert_eq!(
            lines,
            ["before 500: Reign begins ~", told, "year 450: Died"]
        );
    }
}

#[test]
fn one_day_told_twice_is_one_line_only_if_it_is_the_same_day() {
    let w = world();
    let a = w.add("A");
    let life = |born: Value, died: Value| {
        w.dates(
            &a,
            json!({"from": at(1), "to": at(9)}),
            json!({"born": {"from": born}, "died": {"from": died}}),
        );
        w.tell("canon", &a)
    };
    assert_eq!(
        life(at(1), at(9)),
        ["year 1: self + Born begins", "year 9: self + Died ends"]
    );
    assert_eq!(
        life(at(2), json!({"entered": "year 9 day 2"})),
        [
            "year 1: self begins",
            "year 2: Born",
            "year 9: self ends",
            "year 9 day 2: Died"
        ]
    );
    // The same day in other words: both ways of saying it stay.
    let first = json!({"entered": "year 1 day 1"});
    assert_eq!(life(first, at(9)).len(), 3);
    let maybe = json!({"entered": "between year 1 and year 2"});
    w.dates(&a, json!({"from": maybe}), json!({"born": {"from": maybe}}));
    assert_eq!(w.tell("canon", &a).len(), 2);
}

/// Bounds without words come only from an import.
#[test]
fn bounds_without_words_are_told_whatever_is_open() {
    let w = world();
    let [a, b] = ["A", "B"].map(|n| w.add(n));
    w.tie(&a, &w.holding, &b, "", "");
    let set = |table: &str, from: [&str; 2], to: [&str; 2]| {
        let (start, end) = match table {
            "relationship" => ("valid_from", "valid_to"),
            _ => ("exists_from", "exists_to"),
        };
        let sql = format!(
            "UPDATE {table} SET {start}_lo = {}, {start}_hi = {}, {end}_lo = {}, {end}_hi = {}",
            from[0], from[1], to[0], to[1]
        );
        Connection::open(w.dir.path().join("universe.sqlite"))
            .unwrap()
            .execute(&sql, [])
            .unwrap();
        w.tell("canon", &a)
    };
    let (min, max) = ("-9223372036854775808", "9223372036854775807");
    let (y3, y5) = ("94608000", "157766400");
    assert_eq!(
        set("relationship", [y3, y5], [max, max]),
        ["between year 3 day 1 and year 5 day 2: holds B begins ~"]
    );
    assert_eq!(
        set("relationship", [min, y3], [y5, max]),
        [
            "year 3 day 1 or earlier: held B begins ~",
            "year 5 day 2 or later: held B ends ~"
        ]
    );
    set("relationship", [min, min], [max, max]);
    assert_eq!(
        set("entity_version", [y3, y3], [y3, y5]),
        [
            "year 3 day 1: self begins",
            "between year 3 day 1 and year 5 day 2: self ends ~"
        ]
    );
    assert_eq!(
        set("entity_version", [min, y3], [min, max]),
        ["year 3 day 1 or earlier: self begins ~"]
    );
    // All of a year is that year, and not somewhere in it.
    assert_eq!(
        set("entity_version", [y3, "126143999"], [max, max]),
        ["year 3: self begins"]
    );
}

/// "year 412" is all of it, which is what the author wanted to say; "circa" and "between" leave open when.
#[test]
fn a_year_is_not_unsure_and_circa_is() {
    let w = world();
    let [a, b] = ["A", "B"].map(|n| w.add(n));
    let says = |text: &str| json!({"entered": text});
    w.dates(
        &a,
        json!({"from": says("year 412"), "to": says("year 480 day 9")}),
        json!({"born": {"from": says("year 412")}, "died": {"from": says("year 480")}, "reign": {"from": says("circa 430"), "to": says("412-480")}}),
    );
    w.tie(&a, &w.holding, &b, "year 412 day 7", "year 412");
    w.tie(&a, &w.marriage, &b, "before 412", "after 480");
    assert_eq!(
        w.tell("canon", &a),
        [
            "before 412: married to B begins ~",
            "year 412: self + Born begins",
            "year 412 day 7: held B begins",
            "year 412: held B ends",
            "circa 430: Reign begins ~",
            "412-480: Reign ends ~",
            "year 480: Died",
            "year 480 day 9: self ends",
            "after 480: married to B ends ~",
        ]
    );
    // From before version 14 one of the two can still be the first day of the same words.
    let db = Connection::open(w.dir.path().join("universe.sqlite")).unwrap();
    db.execute(
        "UPDATE entity_version SET exists_from_hi = exists_from_lo WHERE exists_from_lo > 0",
        [],
    )
    .unwrap();
    assert_eq!(w.tell("canon", &a)[1], "year 412: self + Born begins");
}

/// Version 13 placed them, though it said on the page that they couldn't be read, and they have no bounds.
#[test]
fn between_in_an_entry_from_before_is_placed_as_it_was() {
    let w = world();
    let a = w.add("A");
    let kept = |text: &str| json!({"calendar": "plain", "entered": text});
    let own = json!({"from": kept("between year 3 and year 4 day 2"), "to": kept("circa 9")});
    let fields = json!({"born": "Between year 3 and year 3", "reign": {"from": kept("between year 5 and year 6")}});
    Connection::open(w.dir.path().join("universe.sqlite"))
        .unwrap()
        .execute(
            "UPDATE entity_version SET dates_meta = ?1, attributes = ?2",
            [own.to_string(), fields.to_string()],
        )
        .unwrap();
    assert_eq!(
        w.tell("canon", &a),
        [
            "between year 3 and year 4 day 2: self begins ~",
            "Between year 3 and year 3: Born",
            "between year 5 and year 6: Reign ~",
            "circa 9: self ends ?",
        ]
    );
}
