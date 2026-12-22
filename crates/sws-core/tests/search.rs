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
            .map(|h| h.name.replace(['\u{2}', '\u{3}'], ""))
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
    assert_eq!(hit("vorn").name, "Ilse \u{2}Vörn\u{3}");
    assert_eq!(hit("cold").excerpt, "She keeps the \u{2}Çold\u{3} lamps.");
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
        "Lives \u{2}near\u{3} the marsh, salt and salt."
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
    db(w._tmp.path())
        .execute_batch(&format!(
            "BEGIN;
             INSERT INTO tag(id, name) VALUES ('t', 'coast');
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10000)
             INSERT INTO entity(id, type_id) SELECT 'e' || i, '{}' FROM n;
             INSERT INTO entity_version(entity_id, timeline_id, name, summary, body_md, attributes)
               SELECT id, 'canon', 'Person ' || substr(id, 2), 'Keeper of lamp ' || substr(id, 2),
                 replace(hex(zeroblob(40)), '00', 'The harbour of [Saltmarch](swu://entity/01-ab) sleeps under grey rain. ')
                 || 'Word' || (CAST(substr(id, 2) AS INTEGER) % 97), json_object('age', CAST(substr(id, 2) AS INTEGER) % 90)
               FROM entity;
             INSERT INTO entity_version(entity_id, timeline_id, name, body_md)
               SELECT id, 'alt', 'Alt ' || id, 'harbour' FROM entity WHERE rowid % 10 = 0;
             INSERT INTO entity_tag SELECT id, 't' FROM entity WHERE rowid % 3 = 0;
             COMMIT; ANALYZE;",
            w.people
        ))
        .unwrap();
    let field = Some(FieldFilter {
        key: "age".into(),
        value: "40".into(),
        exact: true,
    });
    let mut slowest = 0.0_f64;
    for (what, timeline, query) in [
        ("rare word", "canon", text("word42")),
        ("one letter", "canon", text("p")),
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
