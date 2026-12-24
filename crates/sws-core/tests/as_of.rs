//! The world as of a date (#26): what held then, what may have held, and that looking changes nothing.

use serde_json::{Value, json};
use sws_core::{
    CoreError, DatePlace, Entry, EntryPatch, FieldDef, Presence, RelationshipPatch,
    RelationshipType, Universe, ViewAt,
};

struct World {
    tmp: tempfile::TempDir,
    u: Universe,
    person: String,
    rule: String,
    parent: String,
}

fn at(words: &str) -> Option<ViewAt> {
    Some(ViewAt {
        calendar: None,
        entered: words.into(),
    })
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let u = Universe::create(&tmp.path().join("u"), "Orren").unwrap();
        let person = u.create_type("Person", None).unwrap().id;
        let kind = |name: &str, forward: &str, past: &str, must: bool| {
            let mut k = RelationshipType {
                name: name.into(),
                forward_label: forward.into(),
                inverse_label: format!("{forward} (inverse)"),
                directed: true,
                source_must_exist: must,
                ..Default::default()
            };
            k.wording.forward_past = past.into();
            u.save_relationship_type(&k).unwrap().id
        };
        let rule = kind("Rule", "rules", "ruled", true);
        let parent = kind("Parent", "is parent of", "", false);
        World {
            tmp,
            u,
            person,
            rule,
            parent,
        }
    }
    fn person(&self, name: &str, from: &str, to: &str) -> String {
        let id = self.u.create_entry(&self.person, "canon", name).unwrap().id;
        self.date(&id, from, to);
        id
    }
    fn date(&self, id: &str, from: &str, to: &str) {
        let patch = EntryPatch {
            dates_meta: Some(json!({"from": {"entered": from}, "to": {"entered": to}}).to_string()),
            ..Default::default()
        };
        self.u.update_entry("canon", id, &patch).unwrap();
    }
    fn tie(&self, a: &str, kind: &str, b: &str, from: &str, to: &str) {
        let r = self.u.add_relationship("canon", a, kind, false, b).unwrap();
        let patch = RelationshipPatch {
            from: Some(from.into()),
            to: Some(to.into()),
            ..Default::default()
        };
        (self.u)
            .update_relationship("canon", a, &r.id, &patch)
            .unwrap();
    }
    fn names(&self, when: &str) -> Vec<String> {
        let list = (self.u).as_of(at(when).as_ref(), |u| u.entries("canon", &self.person));
        let list = list.unwrap().into_iter();
        list.map(|e| e.name + if e.perhaps { "?" } else { "" })
            .collect()
    }
    /// Who is tied to `id` then: the words, the name, and the dates as far as they are known by then.
    fn ties(&self, id: &str, when: &str) -> Vec<String> {
        let list = (self.u).as_of(at(when).as_ref(), |u| u.relationships("canon", id));
        let words = list.unwrap().into_iter().map(|r| {
            let perhaps = if r.perhaps { "?" } else { "" };
            format!("{} {}{perhaps} {}-{}", r.phrase, r.other.name, r.from, r.to)
        });
        words.collect()
    }
    fn page(&self, id: &str, when: &str) -> Entry {
        let page = (self.u).as_of(at(when).as_ref(), |u| u.entry("canon", id));
        page.unwrap().unwrap()
    }
}

#[test]
fn lists_show_who_was_there_at_the_end_of_the_year() {
    let w = World::new();
    w.person("Aldric", "year 961", "year 1012");
    w.person("Maud", "circa 1010", "");
    w.person("Osric", "year 1012", "");
    w.person("Timeless", "", "");
    w.person("Unread", "when the river froze", "");
    w.person("Ysolde", "year 1020", "year 1060");
    assert_eq!(w.names("year 960"), ["Timeless", "Unread?"]);
    assert_eq!(w.names("1011"), ["Aldric", "Maud?", "Timeless", "Unread?"]);
    // From 1012 is there at its end, to 1012 is over.
    assert_eq!(
        w.names("year 1012"),
        ["Maud?", "Osric", "Timeless", "Unread?"]
    );
    // A day is its first moment.
    assert_eq!(
        w.names("year 1012 day 40"),
        ["Aldric?", "Maud?", "Osric?", "Timeless", "Unread?"]
    );
    assert_eq!(w.names("1030").last().unwrap(), "Ysolde");
    // The counts are of the same.
    let count = |when: Option<ViewAt>| {
        let counts = (w.u).as_of(when.as_ref(), |u| {
            let folders = u.folders("canon")?.unfiled;
            Ok((u.categories("canon")?[0].count, folders))
        });
        counts.unwrap()
    };
    assert_eq!(count(at("year 1012")), (4, 4));
    assert_eq!(count(None), (6, 6));
    let found = |text: &str| {
        let of = at("year 1012");
        let found = (w.u).as_of(of.as_ref(), |u| u.filter_filed("canon", text));
        found.unwrap().entries.len()
    };
    assert_eq!((found("maud"), found("aldric")), (1, 0));
}

#[test]
fn years_from_before_count_as_the_whole_year() {
    let w = World::new();
    let id = w.person("Aldric", "year 961", "year 1012");
    // As version 13 left them: the first day.
    let conn = rusqlite::Connection::open(w.tmp.path().join("u/universe.sqlite")).unwrap();
    let day = |year: i64| year * 365 * 86_400;
    conn.execute(
        "UPDATE entity_version SET exists_from_lo = ?1, exists_from_hi = ?1, exists_to_lo = ?2, exists_to_hi = ?2
         WHERE entity_id = ?3",
        (day(961), day(1012), &id),
    )
    .unwrap();
    assert_eq!(w.names("year 1011"), ["Aldric"]);
    assert_eq!(w.names("year 1012 day 40"), ["Aldric?"]);
    assert_eq!(w.names("year 1012").len(), 0);
}

#[test]
fn a_reign_ends_with_the_ruler_and_the_words_are_those_of_that_time() {
    let w = World::new();
    let aldric = w.person("Aldric", "year 961", "year 1020");
    let realm = w.person("Orrenmark", "", "");
    let son = w.person("Osric", "year 988", "");
    let later = w.person("Ysolde", "year 1015", "");
    w.tie(&aldric, &w.rule, &realm, "year 990", "");
    w.tie(&aldric, &w.parent, &son, "year 988", "");
    w.tie(&aldric, &w.parent, &later, "year 1015", "");
    assert_eq!(w.ties(&aldric, "year 980"), [] as [&str; 0]);
    assert_eq!(
        w.ties(&aldric, "year 1012"),
        ["is parent of Osric year 988-", "rules Orrenmark year 990-"]
    );
    // Dead: no reign any more, but still a father.
    assert_eq!(
        w.ties(&aldric, "year 1020"),
        [
            "is parent of Osric year 988-",
            "is parent of Ysolde year 1015-"
        ]
    );
    // An end that is still to come isn't told, nor that it will be past.
    let maud = w.person("Maud", "", "");
    w.tie(&maud, &w.rule, &realm, "year 1000", "between 1010 and 1014");
    w.tie(&maud, &w.rule, &son, "year 1000", "year 1018");
    assert_eq!(
        w.ties(&maud, "year 1012"),
        [
            "rules Orrenmark? year 1000-between 1010 and 1014",
            "rules Osric year 1000-"
        ]
    );
    assert_eq!(
        w.u.relationships("canon", &maud).unwrap()[0].phrase,
        "ruled"
    );
}

#[test]
fn a_page_says_whether_it_is_there_and_nothing_of_what_comes() {
    let w = World::new();
    let id = w.person("Aldric", "year 961", "year 1020");
    let page = w.page(&id, "year 1012");
    let then = page.then.unwrap();
    assert_eq!((then.presence, then.words.as_str()), (Presence::There, ""));
    let dates: Value = serde_json::from_str(&page.dates_meta).unwrap();
    assert_eq!(dates["from"]["entered"], "year 961");
    assert_eq!(dates.get("to"), None);
    let then = w.page(&id, "year 900").then.unwrap();
    assert_eq!(
        (then.presence, then.words.as_str()),
        (Presence::NotYet, "year 961")
    );
    let then = w.page(&id, "year 1020").then.unwrap();
    assert_eq!(
        (then.presence, then.words.as_str()),
        (Presence::Over, "year 1020")
    );
    assert_eq!(w.u.entry("canon", &id).unwrap().unwrap().then, None);
}

#[test]
fn the_chronology_marks_what_comes_later_and_what_may_have_happened() {
    let w = World::new();
    let aldric = w.person("Aldric", "year 961", "year 1020");
    let realm = w.person("Orrenmark", "", "");
    w.tie(&aldric, &w.rule, &realm, "circa 1010", "year 1015");
    let told = (w.u).as_of(at("year 1012").as_ref(), |u| u.chronology("canon", &aldric));
    let told: Vec<_> = (told.unwrap().into_iter())
        .map(|m| (m.when, m.later, m.perhaps.unwrap_or_default()))
        .collect();
    let line = |when: &str, later, perhaps: &str| (when.to_string(), later, perhaps.to_string());
    assert_eq!(
        told,
        [
            line("year 961", false, ""),
            line("circa 1010", false, "some time from year 1005 to year 1015"),
            line("year 1015", true, ""),
            line("year 1020", true, ""),
        ]
    );
    let all = w.u.chronology("canon", &aldric).unwrap();
    assert!(all.iter().all(|m| !m.later && m.perhaps.is_none()));
}

#[test]
fn looking_at_a_date_changes_nothing_and_can_write_nothing() {
    let w = World::new();
    let id = w.person("Aldric", "year 961", "");
    let refused = (w.u).as_of(at("year 1012").as_ref(), |u| {
        u.create_entry(&w.person, "canon", "Nobody")
    });
    assert!(refused.is_err());
    // Nor does a failure leave the universe closed for writing, or at that date.
    let none = (w.u).as_of(at("year 1012").as_ref(), |_| {
        Err::<(), _>(CoreError::Refused("no".into()))
    });
    assert!(none.is_err());
    assert_eq!(w.u.entry("canon", &id).unwrap().unwrap().then, None);
    w.person("Maud", "", "");
}

#[test]
fn a_date_says_in_words_what_is_shown_and_leads_a_year_back_and_on() {
    let w = World::new();
    let view = w.u.view_date(&at("1012").unwrap()).unwrap();
    assert_eq!(view.words, "at the end of year 1012");
    assert_eq!(view.short, "1012");
    let steps = [view.before.unwrap(), view.after.unwrap()];
    assert_eq!(steps.each_ref().map(|s| s.short.as_str()), ["1011", "1013"]);
    assert_eq!(steps[0].at.entered, "year 1011");
    let id = w.person("Aldric", "year 961", "circa 1012");
    let of = |end: &str| {
        let place = DatePlace {
            timeline: "canon".into(),
            id: id.clone(),
            relationship: false,
            field: None,
            end: end.into(),
        };
        w.u.view_date_of(&place)
    };
    let view = of("from").unwrap();
    assert_eq!(
        (view.short.as_str(), view.at.calendar.is_some()),
        ("961", true)
    );
    assert!(of("to").is_err());
    let view = w.u.view_date(&at("year 1012 day 40").unwrap()).unwrap();
    assert_eq!(view.words, "on year 1012 day 40");
    for wrong in ["", "circa 1012", "1012-1015", "before 1012", "soon"] {
        assert!(w.u.view_date(&at(wrong).unwrap()).is_err(), "{wrong}");
        assert!((w.u).as_of(at(wrong).as_ref(), |_| Ok(())).is_err());
    }
}

#[test]
fn the_box_for_the_date_says_which_moment_it_means() {
    let w = World::new();
    let look = |text: &str| {
        let place = DatePlace {
            timeline: "canon".into(),
            id: String::new(),
            relationship: false,
            field: None,
            end: "from".into(),
        };
        let look = w.u.look_at_date(text, &place).unwrap();
        (look.line, look.read)
    };
    assert_eq!(
        look("1012"),
        ("The world at the end of year 1012".into(), true)
    );
    let (why, read) = look("circa 1012");
    assert!(why.contains("Choose one date") && !read);
}

#[test]
fn a_calculation_knows_no_date_that_comes_later() {
    let mut w = World::new();
    let field = |v: Value| serde_json::from_value::<FieldDef>(v).unwrap();
    let of = |key: &str, expression: &str| {
        field(
            json!({"id": key, "key": key, "label": key, "kind": "calculated",
                     "calculation": {"expression": expression}}),
        )
    };
    let fields = [
        field(json!({"id": "crowned", "key": "crowned", "label": "Crowned", "kind": "date"})),
        field(json!({"id": "heir", "key": "heir", "label": "Heir", "kind": "reference"})),
        of("age", "years(entry._from, entry._to)"),
        of("waited", "years(entry._from, entry.crowned.from)"),
        of("begun", "entry._from"),
        of("next", "entry.heir._from"),
    ];
    let version = w.u.type_info(&w.person).unwrap().schema_version;
    w.u.apply_type_change(&w.person, &fields, version).unwrap();
    let heir = w.person("Ysolde", "year 1015", "");
    let id = w.person("Aldric", "year 961", "year 1020");
    let values = json!({"crowned": {"from": {"entered": "year 990"}}, "heir": heir}).to_string();
    let patch = EntryPatch {
        attributes: Some(values),
        ..Default::default()
    };
    w.u.update_entry("canon", &id, &patch).unwrap();
    let shown = |page: &Entry| {
        let shown = page
            .calculated
            .iter()
            .map(|c| (c.shown.clone(), c.needs.len()));
        shown.collect::<Vec<_>>()
    };
    let now = w.u.entry("canon", &id).unwrap().unwrap();
    assert!(
        shown(&now)
            .iter()
            .all(|(words, needs)| !words.is_empty() && *needs == 0)
    );
    let page = w.page(&id, "year 1012");
    let empty = |i: usize| shown(&page)[i] == (String::new(), 0);
    assert_eq!([0, 1, 2, 3].map(empty), [true, false, false, true]);
    // A date field that comes later isn't there either.
    assert!(page.attributes.contains("year 990"));
    assert!(!w.page(&id, "year 980").attributes.contains("990"));
}

#[test]
fn reading_leaves_the_files_as_they_are() {
    let w = World::new();
    let aldric = w.person("Aldric", "year 961", "year 1020");
    let realm = w.person("Orrenmark", "", "");
    w.tie(&aldric, &w.rule, &realm, "year 990", "");
    let files = || {
        ["universe.sqlite", "universe.sqlite-wal"]
            .map(|name| std::fs::read(w.tmp.path().join("u").join(name)).ok())
    };
    let before = files();
    (w.u)
        .as_of(at("year 1012").as_ref(), |u| {
            u.categories("canon")?;
            u.entries("canon", &w.person)?;
            u.archived_entries("canon", &w.person)?;
            u.folders("canon")?;
            u.folder_entries("canon", None)?;
            u.filter_filed("canon", "a")?;
            u.entry("canon", &aldric)?;
            u.relationships("canon", &aldric)?;
            u.chronology("canon", &aldric)
        })
        .unwrap();
    assert!(before == files());
}
