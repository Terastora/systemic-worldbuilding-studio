//! What the box for a date says while one is typed (#25): how it is understood, what it could mean instead, and
//! which dates still count as they did before.

use std::path::Path;

use rusqlite::Connection;
use serde_json::{Value, json};
use sws_core::{
    DateLook, DatePlace, EntryPatch, FieldDef, RelationshipPatch, RelationshipType, Universe,
};

const DAY: i64 = 86_400;
const YEAR: i64 = 365 * DAY;

struct World {
    tmp: tempfile::TempDir,
    u: Universe,
    ada: String,
    bo: String,
    tie: String,
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let mut u = Universe::create(&tmp.path().join("u"), "Vael").unwrap();
    let person = u.create_type("Person", None).unwrap().id;
    let date = |key: &str| -> Vec<FieldDef> {
        serde_json::from_value(json!([{"id": key, "key": key, "label": key, "kind": "date"}]))
            .unwrap()
    };
    u.apply_type_change(&person, &date("born"), 1).unwrap();
    let kind = RelationshipType {
        name: "Rule".into(),
        forward_label: "rules".into(),
        inverse_label: "ruled by".into(),
        fields: date("crowned"),
        ..Default::default()
    };
    let kind = u.save_relationship_type(&kind).unwrap().id;
    let ada = u.create_entry(&person, "canon", "Ada").unwrap().id;
    let bo = u.create_entry(&person, "canon", "Bo").unwrap().id;
    let tie = u.add_relationship("canon", &ada, &kind, false, &bo);
    let tie = tie.unwrap().id;
    World {
        tmp,
        u,
        ada,
        bo,
        tie,
    }
}

/// Months, a week and an era.
const THAW: &str = r#"{"kind": "counted", "months": [{"name": "Thaw", "days": 28}, {"name": "Frostfall", "days": 28}],
    "eras": [{"name": "After the Founding", "short": "AF", "begins": {"year": 0, "month": 0, "day": 1}, "first": 1}],
    "week": ["Moonday", "Airday"]}"#;

impl World {
    fn db(&self) -> Connection {
        Connection::open(self.tmp.path().join("u/universe.sqlite")).unwrap()
    }
    fn with_months(self) -> Self {
        let full: Value = serde_json::from_str(THAW).unwrap();
        let mut definition: Value = serde_json::from_str(
            &self
                .db()
                .query_row("SELECT definition FROM calendar", [], |r| {
                    r.get::<_, String>(0)
                })
                .unwrap(),
        )
        .unwrap();
        for (key, value) in full.as_object().unwrap() {
            definition[key] = value.clone();
        }
        for month in definition["months"].as_array_mut().unwrap() {
            month["short"] = "".into();
        }
        definition["writing"] =
            json!({"order": "day_month_year", "day": true, "short": false, "era": true});
        definition["place"]["on"] = json!({"year": 0, "month": 0, "day": 1});
        self.db()
            .execute(
                "UPDATE calendar SET definition = ?1",
                [definition.to_string()],
            )
            .unwrap();
        self
    }
    fn at(&self, end: &str) -> DatePlace {
        DatePlace {
            timeline: "canon".into(),
            id: self.ada.clone(),
            relationship: false,
            field: None,
            end: end.into(),
        }
    }
    fn look(&self, text: &str) -> DateLook {
        self.u.look_at_date(text, &self.at("from")).unwrap()
    }
    fn save(&self, patch: Value) {
        let patch: EntryPatch = serde_json::from_value(patch).unwrap();
        self.u.update_entry("canon", &self.ada, &patch).unwrap();
    }
}

fn offers(look: &DateLook) -> Vec<&str> {
    look.offers.iter().map(String::as_str).collect()
}

#[test]
fn it_says_how_a_date_is_understood() {
    let w = world();
    for (typed, line) in [
        ("412", "Some time in year 412"),
        ("year 412 day 30", "Year 412 day 30"),
        ("before 412", "Before year 412"),
        ("412-415", "Some time from year 412 to year 415"),
        (
            "circa 412",
            "About year 412: some time from year 407 to year 417",
        ),
    ] {
        let look = w.look(typed);
        assert_eq!((look.line.as_str(), look.read), (line, true), "{typed}");
        assert_eq!(look.anew, None);
    }
    let w = w.with_months();
    for (typed, line) in [
        ("412", "Some time in 412 AF"),
        ("Frostfall 412", "Some time in Frostfall 412 AF"),
        ("3 Thaw 412", "3 Thaw 412 AF, a Moonday"),
        ("4 Thaw 412", "4 Thaw 412 AF, an Airday"),
    ] {
        assert_eq!(w.look(typed).line, line);
    }
}

#[test]
fn it_says_what_it_does_not_understand_with_an_example_or_with_offers() {
    let w = world();
    let look = w.look("sometime");
    assert!(!look.read);
    assert!(
        look.line.ends_with("write it like “year 412 day 1”."),
        "{}",
        look.line
    );
    let look = w.look("year 412 day 400");
    assert!(
        !look.read && look.line.contains("Write it like “year 412 day 1”."),
        "{}",
        look.line
    );
    let look = w.look("412-15");
    assert_eq!((look.read, offers(&look)), (false, vec!["412 to 415"]));

    let w = w.with_months();
    let look = w.look("3 Frostfal 412");
    assert_eq!((look.read, offers(&look)), (false, vec!["3 Frostfall 412"]));
    // Two meanings, and each offer can be read.
    let look = w.look("Frostfall 3 to 412");
    assert!(!look.read && look.offers.len() > 1, "{look:?}");
    for offer in &look.offers {
        assert!(w.look(offer).read, "{offer}");
    }
    // Nothing typed is nothing to say, and no text is too much.
    assert_eq!(w.look("  ").line, "");
    assert!(!w.look(&"9".repeat(10_000)).read);
}

#[test]
fn circa_offers_other_widths_and_a_range_that_it_lasted() {
    let w = world();
    let look = w.look("circa 412");
    assert_eq!(
        offers(&look),
        ["year 412 ± 1 years", "year 412 ± 10 years"].map(|o| o.replace("1 years", "1 year"))
    );
    for offer in &look.offers {
        assert!(w.look(offer).read, "{offer}");
    }
    assert!(w.look("412 ± 10").offers.is_empty(), "that width was typed");
    let look = w.look("412-415");
    assert_eq!(look.lasted, Some(("412".into(), "415".into())));
    assert_eq!(w.look("between 412 and 415").lasted, None, "that says it");
    // What one side leaves out is taken from the other.
    let w = w.with_months();
    let look = w.look("3 to 5 Frostfall 412");
    assert_eq!(
        look.lasted,
        Some(("3 Frostfall 412 AF".into(), "5 Frostfall 412".into()))
    );
}

/// A year from before version 14 is its first day. It says so, in each place that holds dates, and counts as the
/// whole year once the author wants that, without a change to the words.
#[test]
fn a_kept_date_says_so_and_can_be_read_anew() {
    let w = world();
    let dates = json!({"from": {"entered": "year 961"}, "to": {"entered": "year 990"}});
    let born = json!({"born": dates});
    w.save(json!({"dates_meta": dates.to_string(), "attributes": born.to_string()}));
    let patch = RelationshipPatch {
        from: Some("year 961".into()),
        metadata: Some(json!({"crowned": dates}).to_string()),
        ..Default::default()
    };
    w.u.update_relationship("canon", &w.ada, &w.tie, &patch)
        .unwrap();
    // As the upgrade leaves them.
    w.db()
        .execute_batch(
            "UPDATE entity_version SET exists_from_hi = exists_from_lo,
               attributes = json_set(attributes, '$.born.from.hi', attributes ->> '$.born.from.lo') WHERE exists_from_lo > 0;
             UPDATE relationship SET valid_from_hi = valid_from_lo,
               metadata = json_set(metadata, '$.crowned.from.hi', metadata ->> '$.crowned.from.lo');",
        )
        .unwrap();
    let place = |relationship: bool, field: Option<&str>| DatePlace {
        id: if relationship { &w.tie } else { &w.ada }.clone(),
        relationship,
        field: field.map(String::from),
        ..w.at("from")
    };
    let places = [
        place(false, None),
        place(false, Some("born")),
        place(true, None),
        place(true, Some("crowned")),
    ];
    for at in &places {
        let look = w.u.look_at_date("year 961", at).unwrap();
        assert!(look.read);
        assert_eq!(look.line, "Counts as year 961 day 1, as before");
        assert_eq!(look.anew.as_deref(), Some("Count the whole year"));
        // Other words are a new date, and the other end isn't an old one.
        assert_eq!(w.u.look_at_date("961", at).unwrap().anew, None);
        let to = DatePlace {
            end: "to".into(),
            ..at.clone()
        };
        assert_eq!(w.u.look_at_date("year 990", &to).unwrap().anew, None);
    }

    let mut anew = dates.clone();
    anew["from"]["anew"] = true.into();
    w.save(
        json!({"dates_meta": anew.to_string(), "attributes": json!({"born": anew}).to_string()}),
    );
    let patch = RelationshipPatch {
        anew: vec!["from".into()],
        metadata: Some(json!({"crowned": anew}).to_string()),
        ..Default::default()
    };
    let r =
        w.u.update_relationship("canon", &w.ada, &w.tie, &patch)
            .unwrap();
    assert_eq!(r.from, "year 961");
    for at in &places {
        let look = w.u.look_at_date("year 961", at).unwrap();
        assert_eq!(
            (look.line.as_str(), look.anew),
            ("Some time in year 961", None)
        );
    }
    let e = w.u.entry("canon", &w.ada).unwrap().unwrap();
    for text in [&e.dates_meta, &e.attributes, &r.metadata] {
        assert!(!text.contains("anew"), "it isn't stored: {text}");
        assert!(text.contains("year 961"));
    }
    let hi = "SELECT json_array(exists_from_lo, exists_from_hi) FROM entity_version WHERE exists_from_lo > 0";
    let hi: String = w.db().query_row(hi, [], |r| r.get(0)).unwrap();
    assert_eq!(hi, json!([961 * YEAR, 962 * YEAR - 1]).to_string());
}

/// Words from before that couldn't be read then stay an open end until the author says otherwise.
#[test]
fn words_that_can_be_read_by_now_are_offered() {
    let w = world();
    w.save(json!({"dates_meta": json!({"from": {"entered": "circa 412"}}).to_string()}));
    w.db()
        .execute_batch(&format!(
            "UPDATE entity_version SET exists_from_lo = {0}, exists_from_hi = {0} WHERE exists_from_lo > 0",
            i64::MIN
        ))
        .unwrap();
    let look = w.look("circa 412");
    assert_eq!(look.line, "Doesn't count yet: it couldn't be read before");
    assert_eq!(
        look.anew.as_deref(),
        Some("Count it: about year 412: some time from year 407 to year 417")
    );
    // And the other way round: bounds from an import, with words this app can't read.
    w.save(json!({"dates_meta": json!({"from": {"entered": "the long night"}}).to_string()}));
    w.db()
        .execute_batch("UPDATE entity_version SET exists_from_lo = 0, exists_from_hi = 0 WHERE entity_id IN (SELECT entity_id FROM entity_version WHERE dates_meta LIKE '%night%')")
        .unwrap();
    let look = w.look("the long night");
    assert_eq!(
        (look.line.as_str(), look.read, look.anew),
        ("Counts as year 0 day 1, as before", true, None)
    );
}

/// What the box says stays true until it is pressed: saving something else, or a space, makes no date count.
#[test]
fn unread_words_count_only_when_the_author_says_so() {
    let w = world();
    let circa = json!({"from": {"entered": "circa 412"}});
    w.save(
        json!({"dates_meta": circa.to_string(), "attributes": json!({"born": circa}).to_string()}),
    );
    let tie = |patch: Value| {
        let patch: RelationshipPatch = serde_json::from_value(patch).unwrap();
        (w.u.update_relationship("canon", &w.ada, &w.tie, &patch)).unwrap()
    };
    tie(json!({"from": "circa 412", "metadata": json!({"crowned": circa}).to_string()}));
    w.db()
        .execute_batch(&format!(
            "UPDATE entity_version SET exists_from_lo = {0}, exists_from_hi = {0},
               attributes = json_remove(attributes, '$.born.from.lo', '$.born.from.hi') WHERE exists_from_lo > 0;
             UPDATE relationship SET valid_from_lo = {0}, valid_from_hi = {0},
               metadata = json_remove(metadata, '$.crowned.from.lo', '$.crowned.from.hi');",
            i64::MIN
        ))
        .unwrap();
    let places = [
        (false, None),
        (false, Some("born")),
        (true, None),
        (true, Some("crowned")),
    ];
    let lines = |words: &str| {
        places.map(|(relationship, field)| {
            let at = DatePlace {
                id: if relationship { &w.tie } else { &w.ada }.clone(),
                relationship,
                field: field.map(String::from),
                ..w.at("from")
            };
            w.u.look_at_date(words, &at).unwrap().read
        })
    };
    assert_eq!(lines("circa 412"), [false; 4]);
    // Something else is saved.
    w.save(json!({"summary": "Queen"}));
    tie(json!({"status": "sworn"}));
    assert_eq!(lines("circa 412"), [false; 4]);
    // The other end, a space, and the same words again without what the core had added.
    for from in ["circa 412", "circa 412 "] {
        let both = json!({"from": {"entered": from}, "to": {"entered": "year 430"}});
        w.save(json!({"dates_meta": both.to_string(), "attributes": json!({"born": both}).to_string()}));
        tie(
            json!({"from": from, "to": "year 430", "metadata": json!({"crowned": both}).to_string()}),
        );
        assert_eq!(lines(from), [false; 4], "{from:?}");
    }
    // Pressed.
    let anew = json!({"from": {"entered": "circa 412", "anew": true}});
    w.save(
        json!({"dates_meta": anew.to_string(), "attributes": json!({"born": anew}).to_string()}),
    );
    tie(
        json!({"from": "circa 412", "anew": ["from"], "metadata": json!({"crowned": anew}).to_string()}),
    );
    assert_eq!(lines("circa 412"), [true; 4]);
}

/// Older versions kept a date field as plain text, which is no date: nothing reckons with it.
#[test]
fn a_plain_text_in_a_date_field_does_not_count_until_the_author_says_so() {
    let w = world();
    w.db()
        .execute_batch("UPDATE entity_version SET attributes = '{\"born\":\"412\"}'")
        .unwrap();
    let at = DatePlace {
        field: Some("born".into()),
        ..w.at("from")
    };
    let look = w.u.look_at_date("412", &at).unwrap();
    assert!(
        !look.read && look.line.starts_with("Doesn't count yet"),
        "{look:?}"
    );
    assert_eq!(
        look.anew.as_deref(),
        Some("Count it: some time in year 412")
    );
    // The other end is typed: the page then sends both.
    let both = json!({"from": {"entered": "412"}, "to": {"entered": "year 430"}});
    w.save(json!({"attributes": json!({"born": both}).to_string()}));
    assert!(!w.u.look_at_date("412", &at).unwrap().read);
    let anew = json!({"from": {"entered": "412", "anew": true}});
    w.save(json!({"attributes": json!({"born": anew}).to_string()}));
    let look = w.u.look_at_date("412", &at).unwrap();
    assert_eq!(
        (look.line.as_str(), look.anew),
        ("Some time in year 412", None)
    );
}

/// With a damaged calendar new words can't be read; the time that is stored counts all the same.
#[test]
fn a_date_of_a_damaged_calendar_says_that_it_still_counts() {
    let w = world();
    w.save(json!({"dates_meta": json!({"from": {"entered": "year 412"}}).to_string()}));
    w.db()
        .execute("UPDATE calendar SET definition = '{}'", [])
        .unwrap();
    let look = w.look("year 412");
    assert!(look.read && look.line.contains("still counts"), "{look:?}");
    let look = w.look("year 413");
    assert!(
        !look.read && look.line.ends_with("can't be read."),
        "{look:?}"
    );
}

#[test]
fn a_place_that_is_not_there_holds_no_old_date() {
    let w = world();
    let look = |id: &str, relationship, timeline: &str, end: &str| {
        let place = DatePlace {
            timeline: timeline.into(),
            id: id.into(),
            relationship,
            field: None,
            end: end.into(),
        };
        w.u.look_at_date("412", &place)
    };
    for (id, relationship) in [("gone", false), ("gone", true), (w.bo.as_str(), true)] {
        assert!(look(id, relationship, "canon", "to").unwrap().read);
    }
    assert!(look(&w.ada, false, "canon", "middle").is_err());
    // Looking changes nothing.
    let count = |c: &Connection| {
        c.query_row("SELECT count(*) FROM revision", [], |r| r.get::<_, i64>(0))
            .unwrap()
    };
    let before = count(&w.db());
    w.look("412");
    assert_eq!(count(&w.db()), before);
    assert!(Path::new(&w.u.info().path).exists());
}

/// An exact day, "circa" and a range, in every place a date is typed: the same words and the same time come back.
#[test]
fn every_kind_of_date_is_there_again_after_reopening() {
    // A single day stands for its first moment.
    for (text, lo, hi) in [
        ("year 412 day 3", 412 * YEAR + 2 * DAY, 412 * YEAR + 2 * DAY),
        ("circa 412", 407 * YEAR, 418 * YEAR - 1),
        ("412-415", 412 * YEAR, 416 * YEAR - 1),
    ] {
        let w = world();
        let dates = json!({"from": {"entered": text}});
        w.save(json!({"dates_meta": dates.to_string(), "attributes": json!({"born": dates}).to_string()}));
        let patch = RelationshipPatch {
            from: Some(text.into()),
            metadata: Some(json!({"crowned": dates}).to_string()),
            ..Default::default()
        };
        w.u.update_relationship("canon", &w.ada, &w.tie, &patch)
            .unwrap();
        let World {
            tmp, u, ada, tie, ..
        } = w;
        drop(u);

        let u = Universe::open(&tmp.path().join("u")).unwrap();
        let e = u.entry("canon", &ada).unwrap().unwrap();
        let ties = u.relationships("canon", &ada).unwrap();
        let r = ties.iter().find(|r| r.id == tie).unwrap();
        let json = |s: &str| -> Value { serde_json::from_str(s).unwrap() };
        assert_eq!(json(&e.dates_meta)["from"]["entered"], text);
        assert_eq!(r.from, text);
        for end in [
            &json(&e.attributes)["born"]["from"],
            &json(&r.metadata)["crowned"]["from"],
        ] {
            assert_eq!(
                [&end["entered"], &end["lo"], &end["hi"]],
                [&json!(text), &json!(lo), &json!(hi)]
            );
        }
        let db = Connection::open(tmp.path().join("u/universe.sqlite")).unwrap();
        for sql in [
            "SELECT exists_from_lo, exists_from_hi FROM entity_version WHERE entity_id = ?1",
            "SELECT valid_from_lo, valid_from_hi FROM relationship WHERE lineage_id = ?1",
        ] {
            let id = if sql.contains("entity") { &ada } else { &tie };
            let bounds: (i64, i64) = db
                .query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap();
            assert_eq!(bounds, (lo, hi), "{text}: {sql}");
        }
    }
}
