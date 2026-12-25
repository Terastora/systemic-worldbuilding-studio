//! Dates as they are stored (#25): the step from days to seconds, and that only the core reads what is typed.
//! That nothing looks different after the step is in `unchanged.rs`.

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::{Value, json};
use sws_core::{EntryPatch, FieldDef, Related, RelationshipPatch, RelationshipType, Universe};

#[path = "common/before.rs"]
#[allow(dead_code)]
mod before;
#[path = "common/generator.rs"]
#[allow(dead_code)]
mod generator;

const DAY: i64 = 86_400;
const YEAR: i64 = 365 * DAY;

fn db(dir: &Path) -> Connection {
    Connection::open(dir.join("universe.sqlite")).unwrap()
}

fn one<T: rusqlite::types::FromSql>(conn: &Connection, sql: &str) -> T {
    conn.query_row(sql, [], |r| r.get(0))
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
}

fn world(name: &str) -> PathBuf {
    let all = before::recorded().into_iter();
    all.into_iter().find(|w| w.ends_with(name)).unwrap()
}

/// Every table with all its rows, and the schema.
fn everything(conn: &Connection) -> String {
    let sql = "SELECT name, sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY name";
    let mut schema = conn.prepare(sql).unwrap();
    let schema = schema.query_map([], |r| Ok((r.get(0)?, r.get(1)?)));
    let mut all = String::new();
    for entry in schema.unwrap() {
        let (name, sql): (String, String) = entry.unwrap();
        all += &format!("{sql}\n");
        if !sql.starts_with("CREATE TABLE") {
            continue;
        }
        let mut query = conn.prepare(&format!("SELECT * FROM {name}")).unwrap();
        let columns = query.column_count();
        let mut rows = query.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            for i in 0..columns {
                all += &format!("{:?} ", row.get_ref(i).unwrap());
            }
            all.push('\n');
        }
    }
    all
}

/// A version 12 with a date in every place there is one. Written with the triggers on, so the log has them too.
fn every_place(dir: &Path) -> Connection {
    let conn = before::make_v12(&world("dream-without-worlds"), dir);
    conn.execute_batch(
        r#"INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES
             ('t1', 'One', 'alternate', 'canon', 500), ('t2', 'Two', 'alternate', 'canon', -200000000000000);
           INSERT INTO entity_type(id, key, name, schema_json) VALUES ('ty', 'ty', 'Ty', '{"fields": []}');
           INSERT INTO entity(id, type_id) VALUES ('a', 'ty'), ('b', 'ty'), ('c', 'ty');
           INSERT INTO entity_version(vid, entity_id, timeline_id, name, attributes, dates_meta,
               exists_from_lo, exists_from_hi, exists_to_lo, exists_to_hi) VALUES
             (9001, 'a', 'canon', 'A', '{"n": 1.10, "gone": {"to": {"entered": "x", "ticks": 7}}, "big": 12345678901234567890123,
                "deep": [{"from": {"entered": "year 1", "ticks": 365, "note":  1.0}}], "from": "Vail", "sides": [{"of": ["r", "from"], "name": "from", "text": {"from": "{\"entered\":\"year 1\",\"ticks\":365}", "to":  "year 3"}}, {"to": ["r2"]}], "odd": {"from": {"ticks": null}}}',
                '{"from": {"entered": "year 1", "ticks": 365}}', 365, 365, 9223372036854775807, 9223372036854775807),
             (9002, 'b', 'canon', 'B', '{}', '{"from": {"entered": "year 9", "ticks": 3285}, "to": {"entered": "year 2", "ticks": 730}}',
                365, 365, 730, 730),
             (9003, 'c', 'canon', 'C', '{"far": {"from": {"entered": "year 300000000000", "ticks": 109500000000000}}}',
                '{"from": {"entered": "year 300000000000", "ticks": 109500000000000}}',
                109500000000000, 109500000000000, 9223372036854775807, 9223372036854775807);
           INSERT INTO relationship_type(id, key, name, forward_label, inverse_label) VALUES ('k', 'k', 'K', 'k', 'k');
           INSERT INTO relationship(vid, lineage_id, timeline_id, type_id, source_id, target_id, dates_meta, metadata,
               valid_from_lo, valid_from_hi, valid_to_lo, valid_to_hi) VALUES
             (9001, 'r', 'canon', 'k', 'a', 'b', '{"from": {"entered": "between year 1 and Year  5"}, "to": {"entered": "year 3"}}',
                '{"m": {"from": {"entered": "year 2", "ticks": 730}}}', 365, 1095, 1095, 1095);
           INSERT INTO assertion(vid, lineage_id, timeline_id, entity_id, field_key, value, dates_meta,
               valid_from_lo, valid_from_hi, valid_to_lo, valid_to_hi) VALUES
             (9001, 's', 'canon', 'a', 'f', '{"from": {"entered": "year -1", "ticks": -365}}',
                '{"to": {"entered": "soon"}}', -9223372036854775808, -9223372036854775808, 4, 5);
           INSERT INTO universe_meta(key, value) VALUES ('calendar_year_days', '365')
             ON CONFLICT(key) DO UPDATE SET value = '365';"#,
    )
    .unwrap();
    conn
}

#[test]
fn a_date_is_converted_wherever_it_is_also_in_the_history() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("u");
    let conn = every_place(&dir);
    let log: i64 = one(&conn, "SELECT max(seq) FROM revision");
    let when: String = one(&conn, "SELECT group_concat(changed_at) FROM revision");
    drop(conn);
    drop(Universe::open(&dir).unwrap());
    let conn = db(&dir);

    let min = i64::MIN;
    let max = i64::MAX;
    let columns = |table: &str, start: &str, vid: i64| -> Vec<i64> {
        let sql = format!(
            "SELECT json_array({start}_from_lo, {start}_from_hi, {start}_to_lo, {start}_to_hi) FROM {table} WHERE vid = {vid}"
        );
        serde_json::from_str(&one::<String>(&conn, &sql)).unwrap()
    };
    // Table, its date columns, the column with values, row; then the four dates, `dates_meta` and the values.
    type Row<'a> = (&'a str, &'a str, &'a str, i64, [i64; 4], &'a str, &'a str);
    let expected: [Row; 5] = [
        (
            "entity_version",
            "exists",
            "attributes",
            9001,
            [YEAR, YEAR, max, max],
            r#"{"from":{"calendar":"plain","entered":"year 1"}}"#,
            // Numbers this app can't hold stay as they were written, and so do the sides of a war, which hold no dates.
            r#"{"n":1.10,"gone":{"to":{"calendar":"plain","entered":"x","hi":604800,"lo":604800}},"big":12345678901234567890123,"deep":[{"from":{"calendar":"plain","entered":"year 1","note":1.0,"hi":31536000,"lo":31536000}}],"from":"Vail","sides":[{"of":["r", "from"], "name":"from", "text":{"from":"{\"entered\":\"year 1\",\"ticks\":365}", "to":"year 3"}}, {"to":["r2"]}],"odd":{"from":{"calendar":"plain"}}}"#,
        ),
        // The start is after the end: the columns keep the last good dates, the words what they say.
        (
            "entity_version",
            "exists",
            "attributes",
            9002,
            [YEAR, YEAR, 2 * YEAR, 2 * YEAR],
            r#"{"from":{"calendar":"plain","entered":"year 9","hi":283824000,"lo":283824000},"to":{"calendar":"plain","entered":"year 2"}}"#,
            "{}",
        ),
        // Too far for seconds: the words stay, the end is open.
        (
            "entity_version",
            "exists",
            "attributes",
            9003,
            [min, min, max, max],
            r#"{"from":{"calendar":"plain","entered":"year 300000000000"}}"#,
            r#"{"far":{"from":{"calendar":"plain","entered":"year 300000000000"}}}"#,
        ),
        // A start that can't be later than the end keeps what its words say.
        (
            "relationship",
            "valid",
            "metadata",
            9001,
            [YEAR, 3 * YEAR, 3 * YEAR, 3 * YEAR],
            r#"{"from":{"calendar":"plain","entered":"between year 1 and Year  5","hi":157680000,"lo":31536000},"to":{"calendar":"plain","entered":"year 3"}}"#,
            r#"{"m":{"from":{"calendar":"plain","entered":"year 2","hi":63072000,"lo":63072000}}}"#,
        ),
        (
            "assertion",
            "valid",
            "value",
            9001,
            [min, min, 4 * DAY, 5 * DAY],
            r#"{"to":{"calendar":"plain","entered":"soon"}}"#,
            r#"{"from":{"calendar":"plain","entered":"year -1","hi":-31536000,"lo":-31536000}}"#,
        ),
    ];
    for (table, start, column, vid, dates, meta, value) in expected {
        assert_eq!(columns(table, start, vid), dates, "{table} {vid}");
        let texts = "SELECT dates_meta || ' ' || replace(replace(";
        let stored: String = one(
            &conn,
            &format!("{texts}{column}, ':  ', ':'), ': ', ':') FROM {table} WHERE vid = {vid}"),
        );
        assert_eq!(stored, format!("{meta} {value}"), "{table} {vid}");
        // The logged row says the same.
        let logged: String = one(
            &conn,
            &format!(
                "SELECT state FROM revision WHERE record_kind = '{table}' AND state ->> 'vid' = {vid}"
            ),
        );
        let logged: Value = serde_json::from_str(&logged).unwrap();
        let ends =
            ["from_lo", "from_hi", "to_lo", "to_hi"].map(|e| &logged[format!("{start}_{e}")]);
        assert_eq!(ends.map(|v| v.as_i64().unwrap()), dates);
        assert_eq!(
            logged["dates_meta"],
            serde_json::from_str::<Value>(meta).unwrap()
        );
        assert_eq!(
            logged[column],
            serde_json::from_str::<Value>(value).unwrap()
        );
    }
    let branches = "SELECT group_concat(diverges_at) FROM (SELECT diverges_at FROM timeline WHERE id LIKE 't_' ORDER BY id)";
    let far = format!("{},{}", 500 * DAY, min + 1);
    assert_eq!(one::<String>(&conn, branches), far);
    let logged = "SELECT group_concat(state ->> 'diverges_at') FROM revision WHERE record_kind = 'timeline' AND record_key LIKE 't_'";
    assert_eq!(one::<String>(&conn, logged), far);

    // Nobody changed anything: only the version number is in the log.
    let new = format!(
        "SELECT count(*) FROM revision WHERE seq > {log} AND record_key <> 'schema_version'"
    );
    assert_eq!(one::<i64>(&conn, &new), 0);
    let old = format!("SELECT group_concat(changed_at) FROM revision WHERE seq <= {log}");
    assert_eq!(one::<String>(&conn, &old), when);
    // And from now on every change is again.
    conn.execute_batch(
        "UPDATE entity_version SET name = 'A2' WHERE vid = 9001; UPDATE timeline SET name = 'x' WHERE id = 't1';
         UPDATE relationship SET notes = 'n' WHERE vid = 9001; UPDATE assertion SET field_key = 'g' WHERE vid = 9001;
         UPDATE calendar SET name = 'Days'; UPDATE universe_meta SET value = 'N' WHERE key = 'name';",
    )
    .unwrap();
    assert_eq!(one::<i64>(&conn, &new), 6);
    let moved = "UPDATE timeline SET parent_id = 't2' WHERE id = 't1'";
    assert!(
        conn.execute(moved, []).is_err(),
        "a branch stays where it is"
    );

    // Opening it again changes nothing.
    let after = everything(&conn);
    drop(Universe::open(&dir).unwrap());
    assert!(everything(&conn) == after);
}

/// Format 9 came with the sides of a war, and still had days.
#[test]
fn an_export_in_format_9_has_its_sides_and_its_dates() {
    let tmp = tempfile::tempdir().unwrap();
    let text = std::fs::read_to_string(world("medieval-realm").join("universe.json")).unwrap();
    let mut file: Value = serde_json::from_str(&text).unwrap();
    let part = |id: &str| json!({"id": id, "label": id, "by_dates": false});
    let field = json!({"id": "sides", "key": "sides", "label": "Sides", "kind": "sides", "required": false, "indexed": false,
        "options": [], "parts": [part("from"), part("to")]});
    let sides = json!([{"name": "Crown", "of": ["01900000-0001-7000-8000-000000000025"], "text": {"from": "year 3"}},
        {"name": "League", "of": [], "text": {"to": "year 4"}}]);
    file["format_version"] = 9.into();
    let types = file["types"].as_array_mut().unwrap();
    let person = types.iter_mut().find(|t| t["key"] == "person").unwrap();
    person["schema_json"]["fields"]
        .as_array_mut()
        .unwrap()
        .push(field);
    let versions = file["entity_versions"].as_array_mut().unwrap();
    let aldric = versions.iter_mut().find(|v| v["name"] == "Aldric I");
    let aldric = aldric.unwrap();
    assert_eq!(aldric["attributes"]["born"]["from"]["ticks"], 350_765);
    aldric["attributes"]["sides"] = sides.clone();
    let id = aldric["entity_id"].as_str().unwrap().to_string();
    let from = tmp.path().join("nine");
    std::fs::create_dir(&from).unwrap();
    std::fs::write(from.join("universe.json"), file.to_string()).unwrap();

    let info = sws_core::import(&from, tmp.path()).unwrap();
    let u = Universe::open(Path::new(&info.path)).unwrap();
    let entry = u.entry("canon", &id).unwrap().unwrap();
    let values: Value = serde_json::from_str(&entry.attributes).unwrap();
    assert_eq!(values["sides"], sides);
    let born = json!({"calendar": "plain", "entered": "year 961", "lo": 350_765 * DAY, "hi": 350_765 * DAY});
    assert_eq!(values["born"]["from"], born);
}

#[test]
fn an_upgrade_that_stops_anywhere_can_be_tried_again() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("u");
    let conn = every_place(&dir);
    // The step before is only a new number.
    conn.execute(
        "UPDATE universe_meta SET value = '13' WHERE key = 'schema_version'",
        [],
    )
    .unwrap();
    let before = everything(&conn);
    let stops = [
        "CREATE TABLE calendar (x)".to_string(),
        "CREATE TRIGGER calendar_rev_del AFTER DELETE ON entity BEGIN SELECT 1; END".into(),
        // At the first and at the last line of the history.
        "CREATE TRIGGER stop BEFORE UPDATE ON revision BEGIN SELECT RAISE(ABORT, 'stop'); END".into(),
        "CREATE TRIGGER stop BEFORE UPDATE ON revision WHEN OLD.record_kind = 'assertion' BEGIN SELECT RAISE(ABORT, 'stop'); END".into(),
    ];
    for stop in &stops {
        let untouched = dir.with_extension("copy");
        std::fs::create_dir_all(&untouched).unwrap();
        conn.execute(
            "VACUUM INTO ?1",
            [untouched.join("universe.sqlite").to_str().unwrap()],
        )
        .unwrap();
        let copy = db(&untouched);
        copy.execute_batch(stop).unwrap();
        let with_it = everything(&copy);
        drop(copy);
        assert!(Universe::open(&untouched).is_err(), "{stop}");
        let copy = db(&untouched);
        assert!(everything(&copy) == with_it, "{stop}");
        drop(copy);
        std::fs::remove_dir_all(&untouched).unwrap();
    }
    assert!(everything(&conn) == before);
    drop(conn);
    drop(Universe::open(&dir).unwrap());
    let conn = db(&dir);
    assert_eq!(
        one::<String>(
            &conn,
            "SELECT value FROM universe_meta WHERE key = 'schema_version'"
        ),
        sws_core::SCHEMA_VERSION.to_string()
    );
    // The backup is from before, and opens the same way.
    let backup = std::fs::read_dir(dir.join("backups"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(
        backup
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("pre-migration-v13-")
    );
    let old = tmp.path().join("old");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::copy(backup, old.join("universe.sqlite")).unwrap();
    assert!(everything(&db(&old)) == before);
    drop(Universe::open(&old).unwrap());
    // But for when the new version number was logged.
    let timeless = |conn: Connection| {
        conn.execute("UPDATE revision SET changed_at = ''", [])
            .unwrap();
        everything(&conn)
    };
    assert!(timeless(db(&old)) == timeless(conn));
}

#[test]
fn a_state_from_before_the_upgrade_can_be_put_back() {
    let tmp = tempfile::tempdir().unwrap();
    let mut put_back = 0;
    for name in ["odd-365", "interstellar-polity"] {
        let dir = tmp.path().join(name);
        drop(before::make_v12(&world(name), &dir));
        let u = Universe::open(&dir).unwrap();
        let conn = db(&dir);
        for kind in u.categories("canon").unwrap() {
            for e in u.entries("canon", &kind.type_id).unwrap() {
                let of = format!(
                    "FROM entity_version WHERE entity_id = '{}' AND timeline_id = 'canon'",
                    e.id
                );
                let now = format!(
                    "SELECT json_array(exists_from_lo, exists_from_hi, exists_to_lo, exists_to_hi, json(dates_meta), json(attributes)) {of}"
                );
                for save in u.entry_history("canon", &e.id).unwrap().into_iter().skip(1) {
                    let logged = format!(
                        "SELECT json_array(state -> 'exists_from_lo', state -> 'exists_from_hi', state -> 'exists_to_lo', state -> 'exists_to_hi',
                                state -> 'dates_meta', state -> 'attributes')
                         FROM revision WHERE record_kind = 'entity_version' AND state ->> 'entity_id' = '{}'
                           AND state ->> 'timeline_id' = 'canon' AND seq <= {} ORDER BY seq DESC LIMIT 1",
                        e.id, save.seq
                    );
                    let logged: Value =
                        serde_json::from_str(&one::<String>(&conn, &logged)).unwrap();
                    // An entry that wasn't there yet has nothing to put back.
                    if u.restore_revision("canon", &e.id, save.seq, true).is_ok() {
                        let now: Value = serde_json::from_str(&one::<String>(&conn, &now)).unwrap();
                        assert_eq!(now, logged, "{name} {} {}", e.name, save.seq);
                        put_back += 1;
                    }
                }
            }
        }
    }
    assert!(put_back > 20, "{put_back}");
}

struct New {
    tmp: tempfile::TempDir,
    u: Universe,
    person: String,
}

fn new() -> New {
    let tmp = tempfile::tempdir().unwrap();
    let mut u = Universe::create(&tmp.path().join("u"), "Vael").unwrap();
    let person = u.create_type("Person", None).unwrap().id;
    let born: Vec<FieldDef> = serde_json::from_value(
        json!([{"id": "b", "key": "born", "label": "Born", "kind": "date"}]),
    )
    .unwrap();
    u.apply_type_change(&person, &born, 1).unwrap();
    New { tmp, u, person }
}

impl New {
    fn db(&self) -> Connection {
        db(&self.tmp.path().join("u"))
    }
    fn add(&self, name: &str) -> String {
        self.u.create_entry(&self.person, "canon", name).unwrap().id
    }
    fn save(&self, id: &str, dates: Value, attributes: Value) -> sws_core::SavedEntry {
        let patch = EntryPatch {
            dates_meta: Some(dates.to_string()),
            attributes: Some(attributes.to_string()),
            ..Default::default()
        };
        self.u.update_entry("canon", id, &patch).unwrap()
    }
    fn stored(&self, id: &str) -> (Vec<i64>, Value, Value) {
        let sql = "SELECT json_array(exists_from_lo, exists_from_hi, exists_to_lo, exists_to_hi), dates_meta, attributes
                   FROM entity_version WHERE entity_id = ?1";
        let read = |text: String| serde_json::from_str::<Value>(&text).unwrap();
        self.db()
            .query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map(|(a, b, c)| (serde_json::from_value(read(a)).unwrap(), read(b), read(c)))
            .unwrap()
    }
}

/// JavaScript rounds numbers beyond 2^53, so what comes back from the page isn't what was sent there.
#[test]
fn a_date_the_author_did_not_touch_survives_a_save_from_the_page() {
    let w = new();
    let id = w.add("Star");
    let words = json!({"from": {"entered": "year -12273972602"}});
    w.save(&id, words.clone(), json!({"born": words}));
    let (columns, meta, values) = w.stored(&id);
    let (at, last) = (-12_273_972_602 * YEAR, -12_273_972_601 * YEAR - 1);
    assert_eq!(columns[0], at);
    assert_eq!(values["born"]["from"]["hi"], last);
    assert_ne!(last as f64 as i64, last, "this one is rounded");

    let rounded = |mut dates: Value| {
        for bound in ["lo", "hi"] {
            dates["from"][bound] = (last as f64 as i64).into();
        }
        dates
    };
    let page = w.u.entry("canon", &id).unwrap().unwrap();
    let sent: Value = serde_json::from_str(&page.dates_meta).unwrap();
    assert_eq!(sent, meta);
    w.save(
        &id,
        rounded(sent),
        json!({"born": rounded(values["born"].clone()), "lost": 1}),
    );
    let (after, meta_after, values_after) = w.stored(&id);
    assert_eq!((&after, &meta_after), (&columns, &meta));
    assert_eq!(values_after["born"], values["born"]);
    // Another end that changes leaves this one alone, and a made-up bound is never believed.
    let mut two = rounded(meta.clone());
    two["to"] = json!({"entered": "year 5", "lo": 1, "hi": 2});
    let mut born = rounded(values["born"].clone());
    born["to"] = two["to"].clone();
    w.save(&id, two, json!({"born": born}));
    let (after, _, values_after) = w.stored(&id);
    assert_eq!(after, [at, last, 5 * YEAR, 6 * YEAR - 1]);
    assert_eq!(values_after["born"]["from"], values["born"]["from"]);
    assert_eq!(
        values_after["born"]["to"],
        json!({"calendar": "plain", "entered": "year 5", "lo": 5 * YEAR, "hi": 6 * YEAR - 1})
    );
}

/// "year 412" was stored as its first day. It stays that until its words change.
#[test]
fn a_year_from_before_keeps_its_first_day_until_it_is_typed_anew() {
    let w = new();
    let id = w.add("Ada");
    w.save(&id, json!({"from": {"entered": "year 5"}}), json!({}));
    assert_eq!(w.stored(&id).0[..2], [5 * YEAR, 6 * YEAR - 1]);
    w.db()
        .execute(
            "UPDATE entity_version SET exists_from_hi = exists_from_lo",
            [],
        )
        .unwrap();
    for sent in [
        json!({"from": {"entered": "year 5"}}),
        json!({"from": {"entered": " year 5 ", "calendar": "plain"}, "to": {"entered": "year 7"}}),
    ] {
        w.save(&id, sent, json!({}));
        assert_eq!(w.stored(&id).0[..2], [5 * YEAR, 5 * YEAR]);
    }
    w.save(
        &id,
        json!({"from": {"entered": "Year 5"}, "to": {"entered": "year 7"}}),
        json!({}),
    );
    assert_eq!(w.stored(&id).0[..2], [5 * YEAR, 6 * YEAR - 1]);

    // One end waits for the other: both are read again as soon as one of them changes.
    let saved = w.save(
        &id,
        json!({"from": {"entered": "year 9"}, "to": {"entered": "year 7"}}),
        json!({}),
    );
    assert_eq!(saved.problems[0].message, "The start is after the end");
    assert_eq!(
        w.stored(&id).0,
        [5 * YEAR, 6 * YEAR - 1, 7 * YEAR, 8 * YEAR - 1]
    );
    let saved = w.save(
        &id,
        json!({"from": {"entered": "year 9"}, "to": {"entered": "year 12"}}),
        json!({}),
    );
    assert!(saved.problems.is_empty());
    assert_eq!(
        w.stored(&id).0,
        [9 * YEAR, 10 * YEAR - 1, 12 * YEAR, 13 * YEAR - 1]
    );
    let saved = w.save(&id, json!({"from": {"entered": "soon"}}), json!({}));
    assert_eq!(saved.entry.dates_unread, ["from"]);
    assert_eq!(w.stored(&id).0, [i64::MIN, i64::MIN, i64::MAX, i64::MAX]);
}

/// Old years are their first day and new ones all of it: side by side they must not contradict each other.
#[test]
fn old_and_new_years_beside_each_other_give_no_hints() {
    let w = new();
    let kind = RelationshipType {
        name: "Rule".into(),
        forward_label: "rules".into(),
        inverse_label: "ruled by".into(),
        directed: true,
        source_must_exist: true,
        target_must_exist: true,
        max_sources: Some(1),
        ..Default::default()
    };
    let kind = w.u.save_relationship_type(&kind).unwrap().id;
    let realm = w.add("Realm");
    let (names, spans) = (
        ["A", "B", "C"],
        [
            ("year 5", "year 7"),
            ("year 7", "year 9"),
            ("year 9", "year 9"),
        ],
    );
    let mut lines = vec![];
    for (name, (from, to)) in names.iter().zip(spans) {
        let id = w.add(name);
        w.save(
            &id,
            json!({"from": {"entered": from}, "to": {"entered": to}}),
            json!({}),
        );
        let r =
            w.u.add_relationship("canon", &id, &kind, false, &realm)
                .unwrap()
                .id;
        let patch = RelationshipPatch {
            from: Some(from.into()),
            to: Some(to.into()),
            ..Default::default()
        };
        w.u.update_relationship("canon", &id, &r, &patch).unwrap();
        lines.push((id, r));
    }
    let conn = w.db();
    conn.execute_batch(
        "CREATE TABLE new_e AS SELECT vid, exists_from_hi a, exists_to_hi b FROM entity_version;
         CREATE TABLE new_r AS SELECT vid, valid_from_hi a, valid_to_hi b FROM relationship",
    )
    .unwrap();
    // Each of the twelve ends is an old or a new one. A start is never stored later than the end.
    for old in 0..1 << 12 {
        for (i, (id, r)) in lines.iter().enumerate() {
            let is_old = |n: usize| old >> (i * 4 + n) & 1;
            conn.execute(
                "UPDATE entity_version SET exists_from_hi = iif(?2, exists_from_lo, min(n.a, iif(?3, exists_to_lo, n.b))), exists_to_hi = iif(?3, exists_to_lo, n.b)
                 FROM new_e n WHERE n.vid = entity_version.vid AND entity_id = ?1",
                (id, is_old(0), is_old(1)),
            )
            .unwrap();
            conn.execute(
                "UPDATE relationship SET valid_from_hi = iif(?2, valid_from_lo, min(n.a, iif(?3, valid_to_lo, n.b))), valid_to_hi = iif(?3, valid_to_lo, n.b)
                 FROM new_r n WHERE n.vid = relationship.vid AND lineage_id = ?1",
                (r, is_old(2), is_old(3)),
            )
            .unwrap();
        }
        let shown: Vec<Related> = w.u.relationships("canon", &realm).unwrap();
        assert_eq!(shown.len(), 3);
        let problems: Vec<_> = shown.iter().flat_map(|r| &r.problems).collect();
        assert!(problems.is_empty(), "{old:012b}: {problems:?}");
        // They look alike too.
        let years = |r: &Related| {
            [&r.from_lo, &r.from_hi, &r.to_lo, &r.to_hi].map(|m| m.as_ref().unwrap().at)
        };
        assert_eq!(years(&shown[0]), [5.0, 5.0, 7.0, 7.0]);
    }
}

#[test]
fn a_date_in_a_kind_of_relationship_is_read_by_the_core_too() {
    let w = new();
    let crowned: Vec<FieldDef> = serde_json::from_value(
        json!([{"id": "c", "key": "crowned", "label": "Crowned", "kind": "date"}]),
    )
    .unwrap();
    let kind = RelationshipType {
        name: "Rule".into(),
        forward_label: "rules".into(),
        inverse_label: "ruled by".into(),
        fields: crowned,
        ..Default::default()
    };
    let kind = w.u.save_relationship_type(&kind).unwrap().id;
    let (a, b) = (w.add("A"), w.add("B"));
    let r =
        w.u.add_relationship("canon", &a, &kind, false, &b)
            .unwrap()
            .id;
    let save = |metadata: Value| {
        let patch = RelationshipPatch {
            metadata: Some(metadata.to_string()),
            ..Default::default()
        };
        w.u.update_relationship("canon", &a, &r, &patch).unwrap()
    };
    let r1 = save(json!({"crowned": {"from": {"entered": "year 3"}}}));
    assert!(r1.problems.is_empty(), "{:?}", r1.problems);
    let metadata: Value = serde_json::from_str(&r1.metadata).unwrap();
    assert_eq!(
        metadata["crowned"]["from"],
        json!({"calendar": "plain", "entered": "year 3", "lo": 3 * YEAR, "hi": 4 * YEAR - 1})
    );
    // A space is left where it was typed: the next word may follow.
    let typed = |text: &str| RelationshipPatch {
        from: Some(text.into()),
        ..Default::default()
    };
    for text in ["year 5", "year 5 ", "year 5 day 3"] {
        let now = w.u.update_relationship("canon", &a, &r, &typed(text));
        assert_eq!(now.unwrap().from, text);
    }
    let r2 = save(json!({"crowned": {"from": {"entered": "soon", "lo": 1, "hi": 1}}}));
    assert_eq!(r2.problems[0].key, "metadata.crowned");
    let metadata: Value = serde_json::from_str(&r2.metadata).unwrap();
    assert_eq!(
        metadata["crowned"]["from"],
        json!({"calendar": "plain", "entered": "soon"})
    );
}

#[test]
fn a_universe_from_a_template_has_its_calendars() {
    let w = new();
    w.u.set_calendar_year_days(400).unwrap();

    let copy =
        Universe::create_in_from(&w.tmp.path().join("made"), "Copy", &w.tmp.path().join("u"))
            .unwrap();
    assert_eq!(copy.calendar_year_days().unwrap(), 400);
    let rows = "SELECT group_concat(id || name || definition) FROM calendar";
    assert_eq!(
        one::<String>(&db(Path::new(&copy.info().path)), rows),
        one::<String>(&w.db(), rows)
    );
}

/// `cargo test --release -p sws-core --test dates -- --ignored --nocapture`
#[test]
#[ignore = "measures, on a universe of 300 MB"]
fn how_long_a_large_universe_takes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("u");
    drop(generator::generate(&dir, generator::Size::of(10_000)));
    let conn = db(&dir);
    // Back to days, with words, and a history as large.
    conn.execute_batch(
        "DROP TABLE calendar; DELETE FROM universe_meta WHERE key = 'default_calendar';
         UPDATE universe_meta SET value = '13' WHERE key = 'schema_version';
         UPDATE relationship SET valid_from_lo = valid_from_lo / 86400, valid_from_hi = valid_from_hi / 86400,
           valid_to_lo = valid_to_lo / 86400, valid_to_hi = valid_to_hi / 86400,
           dates_meta = json_object('from', json_object('entered', 'year ' || (valid_from_lo / 31536000)),
                                    'to', json_object('entered', 'year ' || (valid_to_lo / 31536000)));
         UPDATE assertion SET valid_from_lo = valid_from_lo / 86400, valid_from_hi = valid_from_hi / 86400,
           valid_to_lo = valid_to_lo / 86400, valid_to_hi = valid_to_hi / 86400;
         UPDATE entity_version SET exists_from_lo = vid, exists_from_hi = vid, attributes = json_object('born',
           json_object('from', json_object('entered', 'year 0 day 5', 'ticks', 4))),
           dates_meta = json_object('from', json_object('entered', 'x', 'ticks', vid));",
    )
    .unwrap();
    println!(
        "{} relationships, {} entries, {} lines of history, {} MB",
        one::<i64>(&conn, "SELECT count(*) FROM relationship"),
        one::<i64>(&conn, "SELECT count(*) FROM entity_version"),
        one::<i64>(&conn, "SELECT count(*) FROM revision"),
        std::fs::metadata(dir.join("universe.sqlite"))
            .unwrap()
            .len()
            / 1_000_000
    );
    drop(conn);
    let start = std::time::Instant::now();
    drop(Universe::open(&dir).unwrap());
    println!("backup and upgrade: {:?}", start.elapsed());
}
