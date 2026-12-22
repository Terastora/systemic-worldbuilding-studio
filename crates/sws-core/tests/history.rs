//! Revision history (#10): listing, restoring, and keeping less of it.

use rusqlite::Connection;
use sws_core::{CoreError, EntryPatch, FieldDef, FieldKind, NoopSink, Session, Universe};

struct World {
    u: Universe,
    people: String,
    /// Last, because Windows deletes no folder with an open database in it.
    tmp: tempfile::TempDir,
}

fn field(id: &str, key: &str) -> FieldDef {
    serde_json::from_value(
        serde_json::json!({"id": id, "key": key, "label": key.to_uppercase(), "kind": "text"}),
    )
    .unwrap()
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let mut u = Universe::create(tmp.path(), "T").unwrap();
    let people = u.create_type("People", None).unwrap().id;
    u.apply_type_change(&people, &[field("f1", "rank"), field("f2", "motto")], 1)
        .unwrap();
    let w = World { tmp, u, people };
    w.db()
        .execute_batch(
            "INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 0)",
        )
        .unwrap();
    w
}

impl World {
    fn db(&self) -> Connection {
        Connection::open(self.tmp.path().join("universe.sqlite")).unwrap()
    }
    /// Everything so far happened this much earlier.
    fn pass(&self, time: &str) {
        self.db()
            .execute("UPDATE revision SET changed_at = strftime('%Y-%m-%dT%H:%M:%fZ', changed_at, '-' || ?1)", [time])
            .unwrap();
    }
    fn save(&self, timeline: &str, id: &str, patch: serde_json::Value) {
        self.u
            .update_entry(
                timeline,
                id,
                &serde_json::from_value::<EntryPatch>(patch).unwrap(),
            )
            .unwrap();
        self.pass("1 minutes");
    }
    fn list(&self, timeline: &str, id: &str) -> Vec<String> {
        let all = self.u.entry_history(timeline, id).unwrap();
        all.iter().map(|r| r.changes.join(", ")).collect()
    }
    fn seq(&self, timeline: &str, id: &str, nth: usize) -> i64 {
        self.u.entry_history(timeline, id).unwrap()[nth].seq
    }
    fn count(&self) -> i64 {
        self.db()
            .query_row("SELECT count(*) FROM revision", [], |r| r.get(0))
            .unwrap()
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// Ilse as first written, then changed in every part.
fn changed(w: &World) -> String {
    let id = w.u.create_entry(&w.people, "canon", "Ilse").unwrap().id;
    w.pass("1 minutes");
    let dates = r#"{"from":{"entered":"year 3","ticks":1095}}"#;
    w.save("canon", &id, serde_json::json!({
        "summary": "Keeper", "body_md": "Old text.", "attributes": r#"{"rank":"captain","motto":"Hold"}"#, "dates_meta": dates,
    }));
    w.u.set_aliases(&id, &names(&["Owl", "Lamp"])).unwrap();
    w.u.set_tags(&id, &names(&["coast"])).unwrap();
    w.pass("1 minutes");
    w.save("canon", &id, serde_json::json!({
        "name": "Ilse Varn", "summary": "Gone", "body_md": "", "attributes": "{}", "dates_meta": "{}", "canon_status": "canon",
    }));
    w.u.set_aliases(&id, &names(&["Lamp"])).unwrap();
    w.u.set_tags(&id, &[]).unwrap();
    w.pass("1 minutes");
    id
}

#[test]
fn every_kind_of_change_is_logged_and_listed_in_words() {
    let w = world();
    let id = changed(&w);
    w.u.set_aliases(&id, &names(&["Lamp"])).unwrap(); // the same again
    w.pass("1 minutes");
    let mut before = w.count();
    let mut logged = |what: &str| {
        let now = w.count();
        assert!(now > before, "{what} is not logged");
        before = now;
    };
    w.u.archive_entry(&id).unwrap();
    logged("archiving");
    w.pass("1 minutes");
    w.u.restore_entry(&id).unwrap();
    logged("bringing back");
    assert_eq!(
        w.list("canon", &id),
        [
            "Out of the archive",
            "Archived",
            "Other names, Tags",
            "Name, Summary, Article, Canon status, Dates, MOTTO, RANK",
            "Other names, Tags",
            "Summary, Article, Dates, MOTTO, RANK",
            "Created",
        ]
    );
    let all = w.u.entry_history("canon", &id).unwrap();
    assert!(
        all.windows(2)
            .all(|p| p[0].seq > p[1].seq && p[0].changed_at > p[1].changed_at)
    );
    w.u.archive_entry(&id).unwrap();
    logged("archiving again");
    assert!(w.u.delete_entry(&id).unwrap().deleted);
    logged("deleting");
    assert!(matches!(
        w.u.entry_history("canon", &id),
        Err(CoreError::NotFound(_))
    ));
}

#[test]
fn restoring_puts_every_part_back_as_a_new_change() {
    let w = world();
    let id = changed(&w);
    let full = w.seq("canon", &id, 2);
    let past = w.u.past_entry("canon", &id, full).unwrap();
    assert_eq!(
        (past.name.as_str(), past.canon_label.as_str()),
        ("Ilse", "Draft")
    );
    let (older, rows) = (w.list("canon", &id), w.count());
    let now =
        w.u.restore_revision("canon", &id, full, false)
            .unwrap()
            .entry;
    assert_eq!(
        (
            now.name.as_str(),
            now.summary.as_str(),
            now.body_md.as_str(),
            now.canon_status.as_str()
        ),
        ("Ilse", "Keeper", "Old text.", "draft")
    );
    assert_eq!(now.attributes, r#"{"motto":"Hold","rank":"captain"}"#);
    assert!(now.dates_meta.contains("year 3"));
    let from: i64 = w
        .db()
        .query_row(
            "SELECT exists_from_lo FROM entity_version WHERE entity_id = ?1",
            [&id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(from, 1095);
    assert_eq!(
        (now.aliases, now.tags),
        (names(&["Lamp", "Owl"]), names(&["coast"]))
    );
    assert!(w.count() > rows, "history is only added to");
    let list = w.list("canon", &id);
    assert_eq!(list[1..], older);
    // And back again.
    let undone = w.seq("canon", &id, 1);
    let now =
        w.u.restore_revision("canon", &id, undone, false)
            .unwrap()
            .entry;
    assert_eq!((now.name.as_str(), now.body_md.as_str()), ("Ilse Varn", ""));
    // The names of links to it follow, as with any rename; a wrong number is refused.
    assert!(matches!(
        w.u.restore_revision("canon", &id, 1, false),
        Err(CoreError::NotFound(_))
    ));
}

#[test]
fn undo_takes_archiving_back_and_a_restore_leaves_it() {
    let w = world();
    let id = changed(&w);
    w.u.archive_entry(&id).unwrap();
    w.pass("1 minutes");
    let before = w.seq("canon", &id, 1);
    assert!(
        w.u.restore_revision("canon", &id, before, false)
            .unwrap()
            .entry
            .archived
    );
    w.pass("1 minutes");
    let undone =
        w.u.restore_revision("canon", &id, before, true)
            .unwrap()
            .entry;
    assert_eq!(
        (undone.archived, undone.name.as_str()),
        (false, "Ilse Varn")
    );
    w.pass("1 minutes");
    let archived = w.seq("canon", &id, 1);
    assert!(
        w.u.restore_revision("canon", &id, archived, true)
            .unwrap()
            .entry
            .archived
    );
}

#[test]
fn what_an_undo_takes_back_stays_listed_and_undo_works_in_an_alternate_timeline() {
    let w = world();
    let id = changed(&w);
    w.pass("1 minutes");
    w.save("alt", &id, serde_json::json!({"summary": "Elsewhere"}));
    w.pass("1 minutes");
    w.save("alt", &id, serde_json::json!({"summary": "Typed just now"}));
    let typed = w.seq("alt", &id, 0);
    // The pause the interface keeps before an undo (undo.ts).
    std::thread::sleep(std::time::Duration::from_millis(550));
    let before = w.seq("alt", &id, 1);
    let undone = w.u.restore_revision("alt", &id, before, true).unwrap();
    assert_eq!(undone.entry.summary, "Elsewhere");
    assert_eq!(w.seq("alt", &id, 1), typed);
    assert_ne!(
        w.u.entry("canon", &id).unwrap().unwrap().summary,
        "Elsewhere"
    );
}

#[test]
fn links_and_backlinks_follow_a_restore() {
    let w = world();
    let marsh = w.u.create_entry(&w.people, "canon", "Marsh").unwrap().id;
    let id = w.u.create_entry(&w.people, "canon", "Ilse").unwrap().id;
    w.pass("1 minutes");
    w.save(
        "canon",
        &id,
        serde_json::json!({"body_md": format!("Lives by [Marsh](swu://entity/{marsh}).")}),
    );
    w.save("canon", &id, serde_json::json!({"body_md": "Moved."}));
    assert!(
        w.u.entry("canon", &marsh)
            .unwrap()
            .unwrap()
            .linked_from
            .is_empty()
    );
    let back = w.seq("canon", &id, 1);
    assert_eq!(
        w.u.restore_revision("canon", &id, back, false)
            .unwrap()
            .entry
            .links[0]
            .id,
        marsh
    );
    assert_eq!(
        w.u.entry("canon", &marsh).unwrap().unwrap().linked_from[0].id,
        id
    );
}

#[test]
fn an_alternate_timeline_restores_into_its_own_version() {
    let w = world();
    let id = w.u.create_entry(&w.people, "canon", "Ilse").unwrap().id;
    w.pass("1 minutes");
    w.save("canon", &id, serde_json::json!({"body_md": "First."}));
    w.save("canon", &id, serde_json::json!({"body_md": "Second."}));
    assert_eq!(
        w.list("alt", &id),
        ["Article", "Article", "Created"],
        "it shows canon's version"
    );
    let first = w.seq("alt", &id, 1);
    let own =
        w.u.restore_revision("alt", &id, first, false)
            .unwrap()
            .entry;
    assert_eq!((own.body_md.as_str(), own.own_version), ("First.", true));
    assert_eq!(w.u.entry("canon", &id).unwrap().unwrap().body_md, "Second.");
    assert_eq!(w.list("alt", &id), ["This timeline's own version"]);
    assert_eq!(w.list("canon", &id).len(), 3);
}

#[test]
fn values_return_under_the_keys_their_fields_have_now() {
    let mut w = world();
    let id = w.u.create_entry(&w.people, "canon", "Ilse").unwrap().id;
    w.save(
        "canon",
        &id,
        serde_json::json!({"attributes": r#"{"rank":"captain","motto":"Hold","imported":"kept"}"#}),
    );
    w.save(
        "canon",
        &id,
        serde_json::json!({"attributes": "{}", "summary": "x"}),
    );
    let full = w.seq("canon", &id, 1);
    let version = w.u.type_info(&w.people).unwrap().schema_version;
    // motto goes, and rank takes its key.
    w.u.apply_type_change(&w.people, &[field("f1", "motto")], version)
        .unwrap();
    let now =
        w.u.restore_revision("canon", &id, full, false)
            .unwrap()
            .entry;
    let values: serde_json::Value = serde_json::from_str(&now.attributes).unwrap();
    assert_eq!(
        values,
        serde_json::json!({"motto": "captain", "imported": "kept"})
    );
    // The state right after a type change is read with the new keys.
    w.pass("1 minutes");
    w.u.apply_type_change(&w.people, &[field("f1", "title")], version + 1)
        .unwrap();
    let past =
        w.u.past_entry("canon", &id, w.seq("canon", &id, 0))
            .unwrap();
    assert_eq!(past.attributes, r#"{"imported":"kept","title":"captain"}"#);
    assert_eq!(
        w.u.type_info(&w.people).unwrap().fields[0].kind,
        FieldKind::Text
    );
}

#[test]
fn a_removed_fields_value_never_lands_in_a_field_that_took_its_key() {
    let mut w = world();
    let id = w.u.create_entry(&w.people, "canon", "Ilse").unwrap().id;
    w.save(
        "canon",
        &id,
        serde_json::json!({"attributes": r#"{"rank":"captain","motto":"Hold"}"#}),
    );
    let full = w.seq("canon", &id, 0);
    let last = "SELECT max(seq) FROM revision";
    let before: i64 = w.db().query_row(last, [], |r| r.get(0)).unwrap();
    // rank goes and motto takes its key.
    let version = w.u.type_info(&w.people).unwrap().schema_version;
    w.u.apply_type_change(&w.people, &[field("f2", "rank")], version)
        .unwrap();
    let past = w.u.past_entry("canon", &id, full).unwrap();
    assert_eq!(past.attributes, r#"{"rank":"Hold"}"#);
    // In a large universe the steps of such a change lie far apart; the history knows them by their mark.
    let conn = w.db();
    let mut stmt = conn
        .prepare("SELECT state FROM revision WHERE record_kind = 'entity_version' AND seq > ?1 ORDER BY seq")
        .unwrap();
    let steps: Vec<String> = stmt
        .query_map([before], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let (end, halfway) = steps.split_last().unwrap();
    assert!(
        halfway.len() == 2 && halfway.iter().all(|s| s.contains("__sws_rename")),
        "{halfway:?}"
    );
    assert!(end.contains(r#"{"rank":"Hold"}"#), "{end}");
}

#[test]
fn a_reused_version_number_does_not_mix_two_entries() {
    let w = world();
    let a = w.u.create_entry(&w.people, "canon", "Gone").unwrap().id;
    w.pass("1 minutes");
    w.u.archive_entry(&a).unwrap();
    w.u.delete_entry(&a).unwrap();
    w.pass("1 minutes");
    let b = w.u.create_entry(&w.people, "canon", "New").unwrap().id;
    let keys: i64 = w
        .db()
        .query_row(
            "SELECT count(DISTINCT record_key) FROM revision WHERE record_kind = 'entity_version'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(keys, 1, "both had the same number");
    assert_eq!(w.list("canon", &b), ["Created"]);
}

#[test]
fn keeping_less_history_deletes_only_what_is_old_and_replaced() {
    let w = world();
    let id = changed(&w);
    let quiet = w.u.create_entry(&w.people, "canon", "Quiet").unwrap().id;
    let everything = w.u.history_info().unwrap();
    assert_eq!(
        (everything.keep_days, everything.changes),
        (None, w.count())
    );
    w.pass("100 days");
    w.save("canon", &id, serde_json::json!({"summary": "New"}));

    let old = w.u.history_older_than(90).unwrap();
    assert!(old.changes > 5 && old.bytes > 0);
    assert_eq!(w.count(), everything.changes + 1, "asking deletes nothing");
    assert_eq!(w.u.history_older_than(365).unwrap().changes, 0);
    assert!(w.u.set_history_days(Some(0)).is_err());

    let kept = w.u.set_history_days(Some(90)).unwrap();
    assert_eq!(kept.keep_days, Some(90));
    // The state from before the limit is whole, and nothing current changed.
    assert_eq!(w.list("canon", &id), ["Summary", "Oldest version kept"]);
    let oldest =
        w.u.past_entry("canon", &id, w.seq("canon", &id, 1))
            .unwrap();
    assert_eq!(
        (oldest.name.as_str(), oldest.summary.as_str()),
        ("Ilse Varn", "Gone")
    );
    assert_eq!(oldest.aliases, names(&["Lamp"]));
    assert_eq!(w.list("canon", &quiet), ["Created"]);
    // Cutting again, with nothing old, leaves the log alone; new changes are listed as before.
    let count = w.count();
    w.u.prune_history().unwrap();
    assert_eq!(w.count(), count);
    let numbers = "SELECT max(seq) FROM revision";
    let last: i64 = w.db().query_row(numbers, [], |r| r.get(0)).unwrap();
    w.pass("1 minutes");
    w.save("canon", &quiet, serde_json::json!({"summary": "Hush"}));
    assert_eq!(w.list("canon", &quiet), ["Summary", "Created"]);
    assert!(
        w.db()
            .query_row(numbers, [], |r| r.get::<_, i64>(0))
            .unwrap()
            > last
    );
    assert_eq!(w.u.entry("canon", &id).unwrap().unwrap().summary, "New");
    let types: i64 = w
        .db()
        .query_row(
            "SELECT count(*) FROM revision WHERE record_kind = 'entity_type'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(types, 2, "old field keys are still known");
    assert_eq!(w.u.set_history_days(None).unwrap().keep_days, None);
}

#[test]
fn opening_a_universe_deletes_what_has_become_too_old() {
    let w = world();
    let id = changed(&w);
    w.u.set_history_days(Some(30)).unwrap();
    let count = w.count();
    w.pass("40 days");
    let open = |w: &World| {
        let mut s = Session::new(w.tmp.path().join("recent.json"));
        s.open(w.tmp.path(), &NoopSink).unwrap();
        s
    };
    open(&w);
    assert_eq!(w.count(), count, "nothing newer: the clock may be wrong");
    w.save("canon", &id, serde_json::json!({"summary": "Today"}));
    let World { tmp, u, .. } = w;
    u.close(&NoopSink);
    let mut s = Session::new(tmp.path().join("recent.json"));
    s.open(tmp.path(), &NoopSink).unwrap();
    s.with_current(|u| {
        assert!(u.history_info().unwrap().changes < count);
        assert_eq!(u.entry_history("canon", &id).unwrap().len(), 2);
        Ok(())
    })
    .unwrap();
}

#[test]
#[ignore = "a benchmark: only meaningful in a release build"]
fn a_long_history_opens_quickly() {
    let w = world();
    let id = w.u.create_entry(&w.people, "canon", "Ilse").unwrap().id;
    let mut conn = w.db();
    let tx = conn.transaction().unwrap();
    // 3,000 saves of an article of 20 KB.
    let text = "The lamps along the harbour burn all night. ".repeat(450);
    for i in 0..3000 {
        tx.execute("UPDATE entity_version SET body_md = ?1 || ?2", (&text, i))
            .unwrap();
        tx.execute("UPDATE revision SET changed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?1) WHERE seq = (SELECT max(seq) FROM revision)", [format!("{} seconds", i - 4000)]).unwrap();
    }
    tx.commit().unwrap();
    let time = |what: &str, f: &dyn Fn()| {
        let start = std::time::Instant::now();
        f();
        println!("{what}: {:?}", start.elapsed());
    };
    time("list", &|| {
        assert!(w.u.entry_history("canon", &id).unwrap().len() >= 3000)
    });
    let seq = w.seq("canon", &id, 1500);
    time("one version", &|| {
        drop(w.u.past_entry("canon", &id, seq).unwrap())
    });
    time("size", &|| println!("{:?}", w.u.history_info().unwrap()));
    time("what is old", &|| {
        assert!(w.u.history_older_than(1).is_ok())
    });
    w.pass("30 days");
    time("delete", &|| assert!(w.u.set_history_days(Some(1)).is_ok()));
}
