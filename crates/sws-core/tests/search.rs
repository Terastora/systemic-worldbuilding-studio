//! Issue #11: find anything by name, alias, text or field values, in the timeline that is shown.

use std::path::Path;
use std::time::Instant;

use rusqlite::Connection;
use sws_core::{EntryPatch, FieldFilter, SearchQuery, Universe};

struct World {
    _tmp: tempfile::TempDir,
    u: Universe,
    people: String,
    nobles: String,
}

fn db(dir: &Path) -> Connection {
    Connection::open(dir.join("universe.sqlite")).unwrap()
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let mut u = Universe::create(tmp.path(), "T").unwrap();
    let people = u.create_type("People", None).unwrap().id;
    let nobles = u.create_type("Nobles", Some(&people)).unwrap().id;
    let fields = [("rank", "enum"), ("age", "number"), ("motto", "text"), ("alive", "boolean"), ("born", "date"),
        ("allies", "reference_list")]
    .map(|(key, kind)| {
        serde_json::from_value(serde_json::json!({"id": key, "key": key, "label": key, "kind": kind,
            "indexed": true, "options": [{"key": "king", "label": "King"}, {"key": "kingsguard", "label": "Guard"}]}))
        .unwrap()
    });
    u.apply_type_change(&people, &fields, 1).unwrap();
    db(tmp.path())
        .execute(
            "INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 0)",
            [],
        )
        .unwrap();
    World {
        _tmp: tmp,
        u,
        people,
        nobles,
    }
}

fn text(text: &str) -> SearchQuery {
    SearchQuery {
        text: text.into(),
        ..Default::default()
    }
}

impl World {
    fn add(&self, type_id: &str, name: &str, summary: &str, body: &str) -> String {
        let id = self.u.create_entry(type_id, "canon", name).unwrap().id;
        self.edit("canon", &id, summary, body);
        id
    }
    fn edit(&self, timeline: &str, id: &str, summary: &str, body: &str) {
        let patch = EntryPatch {
            summary: Some(summary.into()),
            body_md: Some(body.into()),
            ..Default::default()
        };
        self.u.update_entry(timeline, id, &patch).unwrap();
    }
    fn names(&self, timeline: &str, query: &SearchQuery) -> Vec<String> {
        let found = self.u.search(timeline, query).unwrap();
        found
            .hits
            .iter()
            .map(|h| h.name.replace(['\u{FDD0}', '\u{FDD1}'], ""))
            .collect()
    }
}

#[test]
fn words_are_found_in_name_alias_summary_and_article_without_accents() {
    let w = world();
    let ilse = w.add(
        &w.people,
        "Ilse Vörn",
        "Harbour *warden*",
        "She keeps the **Çold** lamps.",
    );
    w.u.set_aliases(&ilse, &["Red Owl".into(), "Señor Grey".into()])
        .unwrap();
    w.add(&w.people, "Other", "", "nothing here");
    for q in [
        "vorn",
        "VÖRN ils",
        "harb",
        "cold LAMP",
        "senor",
        "ilse cold",
        "\"warden",
        "vorn-",
        "keeps* (the",
    ] {
        assert_eq!(w.names("canon", &text(q)), ["Ilse Vörn"], "{q}");
    }
    for q in ["", "  ", "!!", "arden", "ilse nothing"] {
        assert!(w.names("canon", &text(q)).is_empty(), "{q}");
    }
    let hit = |q: &str| w.u.search("canon", &text(q)).unwrap().hits.remove(0);
    assert_eq!(hit("vorn").name, "Ilse \u{FDD0}Vörn\u{FDD1}");
    assert_eq!(
        hit("cold").excerpt,
        "She keeps the \u{FDD0}Çold\u{FDD1} lamps."
    );
    assert_eq!(hit("vorn").excerpt, "Harbour warden");
    assert_eq!(hit("grey").alias.as_deref(), Some("Señor Grey"));
    assert_eq!(hit("ilse").alias, None);
    assert_eq!(
        (
            hit("ilse").type_name.as_str(),
            hit("ilse").canon_label.as_str()
        ),
        ("People", "Draft")
    );
}

#[test]
fn names_come_first_and_link_addresses_never_match() {
    let w = world();
    let salt = w.add(&w.people, "Saltmarch", "", "");
    let id = &salt[..8];
    w.add(
        &w.people,
        "Aaron",
        "",
        &format!("Lives near [the marsh](swu://entity/{salt}), salt and salt."),
    );
    w.add(&w.people, "Old Salt", "", "");
    w.add(&w.people, "Beast", "an entity of the deep", "");
    assert_eq!(
        w.names("canon", &text("salt")),
        ["Saltmarch", "Old Salt", "Aaron"]
    );
    assert_eq!(w.names("canon", &text("entity")), ["Beast"]);
    assert!(w.names("canon", &text("salt entity")).is_empty());
    assert!(w.names("canon", &text("swu")).is_empty());
    assert!(w.names("canon", &text(id)).is_empty());
    assert_eq!(w.names("canon", &text("marsh")), ["Aaron"]);
    let found = w.u.search("canon", &text("near")).unwrap();
    assert_eq!(
        found.hits[0].excerpt,
        "Lives \u{FDD0}near\u{FDD1} the marsh, salt and salt."
    );
}

#[test]
fn only_what_the_timeline_shows_is_found() {
    let w = world();
    let ilse = w.add(&w.people, "Ilse", "", "a warden");
    let bram = w.add(&w.people, "Bram", "", "a warden");
    let gone = w.add(&w.people, "Gone", "", "a warden");
    w.edit("alt", &ilse, "", "a smuggler");
    db(w._tmp.path())
        .execute(
            "INSERT INTO entity_version(entity_id, timeline_id, name, body_md, tombstone) VALUES (?1, 'alt', 'Bram', 'a warden', 1)",
            [&bram],
        )
        .unwrap();
    w.u.archive_entry(&gone).unwrap();
    assert_eq!(w.names("canon", &text("warden")), ["Bram", "Ilse"]);
    assert!(w.names("canon", &text("smuggler")).is_empty());
    assert!(w.names("alt", &text("warden")).is_empty());
    assert_eq!(w.names("alt", &text("smuggler")), ["Ilse"]);
}

#[test]
fn type_tag_status_and_fields_narrow_with_and_without_words() {
    let w = world();
    let a = w.add(&w.people, "Ada", "grey", "");
    let b = w.add(&w.nobles, "Bea", "grey", "");
    let c = w.add(&w.nobles, "Cy", "", "");
    w.u.set_tags(&a, &["coast".into()]).unwrap();
    w.u.set_tags(&b, &["coast".into(), "north".into()]).unwrap();
    let set = |id: &str, attributes: String| {
        let patch = EntryPatch {
            attributes: Some(attributes),
            canon_status: Some("canon".into()),
            ..Default::default()
        };
        w.u.update_entry("canon", id, &patch).unwrap();
    };
    set(
        &b,
        format!(
            r#"{{"rank": "king", "age": 40, "motto": "Über Alles", "alive": false, "allies": ["{a}", "{c}"]}}"#
        ),
    );
    set(&c, r#"{"rank": "kingsguard", "age": 41.5, "alive": true, "born": {"entered": "year 12 day 3", "ticks": 4000}}"#.into());

    let q = |t: &str| text(t);
    let typed = |id: &str| SearchQuery {
        type_id: Some(id.into()),
        ..q("")
    };
    assert_eq!(w.names("canon", &typed(&w.people)), ["Ada", "Bea", "Cy"]);
    assert_eq!(w.names("canon", &typed(&w.nobles)), ["Bea", "Cy"]);
    let tagged = SearchQuery {
        tag: Some("coast".into()),
        ..q("grey")
    };
    assert_eq!(w.names("canon", &tagged), ["Ada", "Bea"]);
    let all = SearchQuery {
        type_id: Some(w.nobles.clone()),
        canon_status: Some("canon".into()),
        ..tagged
    };
    assert_eq!(w.names("canon", &all), ["Bea"]);
    assert!(
        w.names(
            "canon",
            &SearchQuery {
                tag: Some("none".into()),
                ..q("")
            }
        )
        .is_empty()
    );
    assert_eq!(
        w.names(
            "canon",
            &SearchQuery {
                canon_status: Some("draft".into()),
                ..q("")
            }
        ),
        ["Ada"]
    );

    let field = |key: &str, value: &str, exact| {
        let field = Some(FieldFilter {
            key: key.into(),
            value: value.into(),
            exact,
        });
        w.names("canon", &SearchQuery { field, ..q("") })
    };
    assert_eq!(field("rank", "king", true), ["Bea"]);
    assert_eq!(field("age", "40", true), ["Bea"]);
    assert_eq!(field("age", "41.50", true), ["Cy"]);
    assert_eq!(field("motto", "über", false), ["Bea"]);
    assert_eq!(field("alive", "false", true), ["Bea"]);
    assert_eq!(field("allies", &c, true), ["Bea"]);
    assert_eq!(field("born", "year 12", false), ["Cy"]);
    assert!(field("age", "forty", true).is_empty());
    assert!(field("a\"b", "1", true).is_empty());
    assert_eq!(w.u.tags().unwrap(), ["coast", "north"]);
}

#[test]
fn the_right_alias_is_shown_and_accents_do_not_change_the_order() {
    let w = world();
    let a = w.add(&w.people, "Ada", "", "");
    let names = ["fred", "red owl", "Grey Wolf", "Wolf of Dusk"].map(String::from);
    w.u.set_aliases(&a, &names).unwrap();
    let alias = |q: &str| {
        w.u.search("canon", &text(q))
            .unwrap()
            .hits
            .remove(0)
            .alias
            .unwrap()
    };
    assert_eq!(alias("red"), "red owl");
    assert_eq!(alias("wolf dusk"), "Wolf of Dusk");
    w.add(&w.people, "A zorn", "", "");
    w.add(&w.people, "Zörn of the long and winding road", "", "");
    assert_eq!(
        w.names("canon", &text("zorn")),
        ["Zörn of the long and winding road", "A zorn"]
    );
    assert_eq!(
        w.names("canon", &text("zorn of")),
        ["Zörn of the long and winding road"]
    );
}

#[test]
fn odd_characters_neither_break_nor_disappear() {
    let w = world();
    w.add(
        &w.people,
        "Runes",
        "",
        "carved \u{E001}\u{E002} here, \u{2}pasted\u{3} text",
    );
    w.add(&w.people, "Plain", "", "carved here");
    assert_eq!(w.names("canon", &text("carved \u{E001}")), ["Runes"]);
    assert_eq!(w.names("canon", &text("\u{E001}\u{E002}")), ["Runes"]);
    let hit = w.u.search("canon", &text("text")).unwrap().hits.remove(0);
    assert!(
        hit.excerpt.ends_with("\u{FDD0}text\u{FDD1}"),
        "{:?}",
        hit.excerpt
    );
    for q in [
        "\"",
        "NEAR(a b)",
        "name:x",
        "^a -b",
        "AND OR NOT",
        "\0",
        "🜁",
        "a\0b",
        "*",
        "' OR 1=1",
    ] {
        w.u.search("canon", &text(q)).unwrap();
    }
}

#[test]
fn a_long_list_is_cut_and_says_so() {
    let w = world();
    for i in 0..51 {
        w.add(&w.people, &format!("Guard {i:02}"), "", "");
    }
    let found = w.u.search("canon", &text("guard")).unwrap();
    assert!(found.more && found.hits.len() == 50);
    assert!(found.hits[0].name.ends_with("00"));
    let found = w.u.search("canon", &text("guard 07")).unwrap();
    assert!(!found.more && found.hits.len() == 1);
}

/// Run with `cargo test --release -p sws-core --test search -- --ignored --nocapture`.
#[test]
#[ignore = "a benchmark: only meaningful in a release build"]
fn searches_ten_thousand_entries_in_under_100_ms() {
    let w = world();
    // Articles of 500 words out of 40,000 made of syllables, a few of them common and most of them rare, as
    // in real texts. With one text repeated, a search for the first letters looks far faster than it is.
    let mut seed = 7_u64;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1_u64 << 53) as f64
    };
    let syllables =
        "ma ri sa to len dor ka vi es an th or mar sel un gra bel os ti ne st pe fa lo".split(' ');
    let syllables: Vec<&str> = syllables.collect();
    let words: Vec<String> = (0..40_000)
        .map(|i| {
            (0..2 + i % 3)
                .map(|_| syllables[(random() * 24.0) as usize])
                .collect()
        })
        .collect();
    let mut conn = db(w._tmp.path());
    let tx = conn.transaction().unwrap();
    for i in 1..=10_000 {
        let mut body: Vec<&str> = (0..500)
            .map(|_| words[40_000_f64.powf(random()) as usize - 1].as_str())
            .collect();
        body.push("harbour [Saltmarch](swu://entity/01-ab) grey");
        tx.execute(
            "INSERT INTO entity(id, type_id) VALUES ('e' || ?1, ?2)",
            (i, &w.people),
        )
        .unwrap();
        tx.execute(
            "INSERT INTO entity_version(entity_id, timeline_id, name, summary, body_md, attributes)
             VALUES ('e' || ?1, 'canon', 'Person ' || ?1, 'Keeper of lamp ' || ?1, ?2, json_object('age', ?1 % 90))",
            (i, body.join(" ")),
        )
        .unwrap();
    }
    tx.execute_batch(
        "INSERT INTO entity_version(entity_id, timeline_id, name, body_md)
           SELECT id, 'alt', 'Alt ' || id, 'harbour' FROM entity WHERE rowid % 10 = 0;
         INSERT INTO tag(id, name) VALUES ('t', 'coast');
         INSERT INTO entity_tag SELECT id, 't' FROM entity WHERE rowid % 3 = 0;",
    )
    .unwrap();
    tx.commit().unwrap();
    conn.execute_batch("ANALYZE").unwrap();
    let field = Some(FieldFilter {
        key: "age".into(),
        value: "40".into(),
        exact: true,
    });
    let mut slowest = 0.0_f64;
    for (what, timeline, query) in [
        ("one entry", "canon", text("person 4242")),
        ("one letter", "canon", text("s")),
        ("two letters", "canon", text("st")),
        ("three letters", "canon", text("mar")),
        ("four letters", "canon", text("mari")),
        ("three single letters", "canon", text("s t m")),
        ("in every article", "canon", text("harbour")),
        ("two common words", "alt", text("harbour grey")),
        ("only in addresses", "canon", text("entity")),
        (
            "type only",
            "canon",
            SearchQuery {
                type_id: Some(w.people.clone()),
                ..text("")
            },
        ),
        (
            "all filters",
            "alt",
            SearchQuery {
                type_id: Some(w.people.clone()),
                tag: Some("coast".into()),
                canon_status: Some("draft".into()),
                field,
                ..text("harbour")
            },
        ),
    ] {
        let mut times: Vec<f64> = (0..15)
            .map(|_| {
                let start = Instant::now();
                w.u.search(timeline, &query).unwrap();
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!(
            "{what}: median {:.1} ms, slowest {:.1} ms",
            times[7], times[14]
        );
        slowest = slowest.max(times[7]);
    }
    assert!(slowest < 100.0, "{slowest} ms");
}
