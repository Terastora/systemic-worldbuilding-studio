//! What a review of stored dates found (#25): one end never moves the other, damage never closes a universe, and
//! an upgrade has the universe for itself.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rusqlite::Connection;
use serde_json::{Value, json};
use sws_core::{EntryPatch, RelationshipPatch, RelationshipType, Session, Universe, validate};

#[allow(dead_code)]
#[path = "common/before.rs"]
mod before;

const YEAR: i64 = 365 * 86_400;
const DAY: i64 = 86_400;

fn db(dir: &Path) -> Connection {
    Connection::open(dir.join("universe.sqlite")).unwrap()
}

fn one<T: rusqlite::types::FromSql>(conn: &Connection, sql: &str) -> T {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

/// An entry and a relationship with the same two dates, as version 13 left them.
struct Old {
    tmp: tempfile::TempDir,
    u: Universe,
    ada: String,
    tie: String,
}

impl Old {
    /// Each end: the words and the day that was stored.
    fn new(from: (&str, i64), to: (&str, i64)) -> Old {
        let tmp = tempfile::tempdir().unwrap();
        let u = Universe::create(&tmp.path().join("u"), "Vael").unwrap();
        let person = u.create_type("Person", None).unwrap().id;
        let kind = RelationshipType {
            name: "Rule".into(),
            forward_label: "rules".into(),
            inverse_label: "ruled by".into(),
            ..Default::default()
        };
        let kind = u.save_relationship_type(&kind).unwrap().id;
        let [ada, bo] = ["Ada", "Bo"].map(|n| u.create_entry(&person, "canon", n).unwrap().id);
        let tie = u.add_relationship("canon", &ada, &kind, false, &bo);
        let tie = tie.unwrap().id;
        let w = Old { tmp, u, ada, tie };
        let end = |words: &str| json!({"calendar": "plain", "entered": words});
        let meta = json!({"from": end(from.0), "to": end(to.0)}).to_string();
        for (table, start) in [("entity_version", "exists"), ("relationship", "valid")] {
            w.db()
                .execute(
                    &format!("UPDATE {table} SET dates_meta = ?1, {start}_from_lo = ?2, {start}_from_hi = ?2, {start}_to_lo = ?3, {start}_to_hi = ?3"),
                    (&meta, from.1 * DAY, to.1 * DAY),
                )
                .unwrap();
        }
        w
    }
    fn db(&self) -> Connection {
        db(&self.tmp.path().join("u"))
    }
    /// Types both dates as they are now on the page, and gives the hints of the entry and of the relationship.
    fn types(&self, from: &str, to: &str) -> [Vec<String>; 2] {
        let page = self.u.entry("canon", &self.ada).unwrap().unwrap();
        let mut dates: Value = serde_json::from_str(&page.dates_meta).unwrap();
        for (end, words) in [("from", from), ("to", to)] {
            if dates[end]["entered"] != words {
                dates[end] = json!({"entered": words});
            }
        }
        let patch = EntryPatch {
            dates_meta: Some(dates.to_string()),
            ..Default::default()
        };
        let saved = self.u.update_entry("canon", &self.ada, &patch).unwrap();
        let patch = RelationshipPatch {
            from: Some(from.into()),
            to: Some(to.into()),
            ..Default::default()
        };
        let tie = (self.u).update_relationship("canon", &self.ada, &self.tie, &patch);
        [saved.problems, tie.unwrap().problems].map(|p| p.into_iter().map(|p| p.message).collect())
    }
    /// What each end stands for, of the entry and of the relationship: in the columns, or beside the words.
    fn ends(&self) -> [[(i64, i64); 2]; 2] {
        [("entity_version", "exists"), ("relationship", "valid")].map(|(table, start)| {
            ["from", "to"].map(|end| {
                let sql = format!(
                    "SELECT json_array(coalesce(dates_meta -> '$.{end}.lo', {start}_{end}_lo), coalesce(dates_meta -> '$.{end}.hi', {start}_{end}_hi))
                     FROM {table} WHERE dates_meta <> '{{}}'"
                );
                serde_json::from_str(&one::<String>(&self.db(), &sql)).unwrap()
            })
        })
    }
}

/// However fast it is typed: a pause at "year 4" puts the end before the start for a moment.
#[test]
fn typing_in_one_end_never_changes_the_other() {
    // The day of the second doesn't say what its words say: an import, or a calendar that changed.
    for start in [400 * 365, 146_059] {
        for steps in [&["year 450"][..], &["year 4", "year 45", "year 450"]] {
            let w = Old::new(("year 400", start), ("year 412", 412 * 365));
            for to in steps {
                let late = *to != "year 450";
                for hints in w.types("year 400", to) {
                    assert_eq!(
                        hints.contains(&"The start is after the end".into()),
                        late,
                        "{to}"
                    );
                }
            }
            let kept = [(start * DAY, start * DAY), (450 * YEAR, 451 * YEAR - 1)];
            assert_eq!(w.ends(), [kept, kept], "{steps:?}");
        }
    }
}

/// An old "year 9" is stored as its first day, but never meant only that.
#[test]
fn a_start_within_an_old_year_is_accepted_and_the_year_stays_as_it_was() {
    for steps in [
        &["year 9 day 40"][..],
        &["year 9", "year 9 day 4", "year 9 day 40"],
    ] {
        let w = Old::new(("year 5", 5 * 365), ("year 9", 9 * 365));
        for from in steps {
            assert_eq!(
                w.types(from, "year 9"),
                [vec![], vec![] as Vec<String>],
                "{from}"
            );
        }
        let day = 9 * YEAR + 39 * DAY;
        let ends = [(day, day), (9 * YEAR, 9 * YEAR)];
        assert_eq!(w.ends(), [ends, ends], "{steps:?}");
        // The columns, which others read, say the same as the page: it began.
        let began: Vec<i64> = [
            "exists_from_lo FROM entity_version",
            "valid_from_lo FROM relationship",
        ]
        .map(|what| {
            one(
                &w.db(),
                &format!("SELECT {what} WHERE dates_meta <> '{{}}'"),
            )
        })
        .into();
        assert_eq!(began, [day, day]);
        // Told in order, and without a word about the wrong way round.
        let told = w.u.chronology("canon", &w.ada).unwrap();
        assert!(told.iter().all(|m| !m.backwards), "{told:?}");
        assert_eq!(told.first().unwrap().when, "year 9 day 40");
        // A day after that year is still wrong.
        for hints in w.types("year 10 day 1", "year 9") {
            assert_eq!(hints, ["The start is after the end"]);
        }
    }
}

#[test]
fn typing_in_one_end_makes_no_unread_other_end_count() {
    let w = Old::new(("circa 400", 0), ("year 412", 412 * 365));
    w.db()
        .execute_batch(&format!(
            "UPDATE entity_version SET exists_from_lo = {0}, exists_from_hi = {0} WHERE dates_meta <> '{{}}';
             UPDATE relationship SET valid_from_lo = {0}, valid_from_hi = {0}",
            i64::MIN
        ))
        .unwrap();
    // It is still said to be unread.
    let hints = w.types("circa 400", "year 413");
    assert!(
        hints
            .iter()
            .all(|h| h.len() == 1 && h[0].contains("couldn't be read")),
        "{hints:?}"
    );
    let ends = [(i64::MIN, i64::MIN), (413 * YEAR, 414 * YEAR - 1)];
    assert_eq!(w.ends(), [ends, ends]);
}

/// A date that isn't one, from an import: it stays as it is and nothing falls over it.
#[test]
fn a_damaged_end_stays_and_closes_nothing() {
    let w = Old::new(("year 5", 5 * 365), ("year 9", 9 * 365));
    w.db()
        .execute_batch(
            r#"UPDATE entity_version SET dates_meta = '{"from":5,"to":[1]}', attributes = '{"born":{"from":5,"to":{"entered":"year 3"}}}'"#,
        )
        .unwrap();
    let patch = |from: &str| EntryPatch {
        dates_meta: Some(json!({"from": {"entered": from}, "to": [1]}).to_string()),
        attributes: Some(
            json!({"born": {"from": {"entered": from}, "to": {"entered": "year 3"}}}).to_string(),
        ),
        ..Default::default()
    };
    let saved = w.u.update_entry("canon", &w.ada, &patch(" ")).unwrap();
    assert!(
        saved.entry.dates_meta.contains("\"to\":[1]"),
        "{}",
        saved.entry.dates_meta
    );
    let saved = w.u.update_entry("canon", &w.ada, &patch("year 4")).unwrap();
    assert!(saved.entry.dates_meta.contains("year 4"));
}

fn old(name: &str, dir: &Path) -> Connection {
    before::make_v12(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/before-calendars")
            .join(name),
        dir,
    )
}

fn backups(dir: &Path) -> Vec<PathBuf> {
    match std::fs::read_dir(dir.join("backups")) {
        Ok(found) => found.map(|f| f.unwrap().path()).collect(),
        Err(_) => vec![],
    }
}

const BUSY: &str =
    "This universe is open in another window or program. Close it there, then open it again.";

#[test]
fn an_upgrade_waits_until_nobody_else_has_the_universe_open() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("u");
    let other = old("odd-365", &dir);
    let version = "SELECT value FROM universe_meta WHERE key = 'schema_version'";
    assert_eq!(one::<String>(&other, version), "12");
    let mut session = Session::new(tmp.path().join("recent.json"));
    for _ in 0..2 {
        let refused = session.open(&dir, &sws_core::NoopSink).unwrap_err();
        assert_eq!(refused.to_string(), BUSY);
    }
    // Nothing happened: no backup, the same version and mode, and the other one goes on writing.
    assert!(backups(&dir).is_empty());
    assert_eq!(one::<String>(&other, version), "12");
    assert_eq!(one::<String>(&other, "PRAGMA journal_mode"), "wal");
    other
        .execute(
            "UPDATE universe_meta SET value = 'New' WHERE key = 'name'",
            [],
        )
        .unwrap();
    drop(other);
    assert_eq!(Universe::open(&dir).unwrap().info().name, "New");
    assert_eq!(one::<String>(&db(&dir), "PRAGMA journal_mode"), "wal");
    // Open and current: any number may look, as before.
    let (_a, _b) = (Universe::open(&dir).unwrap(), Universe::open(&dir).unwrap());
}

/// Of several that open an old universe at once, one upgrades it; the others hear why not, in words.
#[test]
fn a_locked_universe_is_refused_in_words() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("u");
    let other = old("odd-365", &dir);
    other.pragma_update(None, "journal_mode", "DELETE").unwrap();
    other.execute_batch("BEGIN EXCLUSIVE").unwrap();
    assert_eq!(Universe::open(&dir).unwrap_err().to_string(), BUSY);
    let mut session = Session::new(tmp.path().join("recent.json"));
    let refused = session.open(&dir, &sws_core::NoopSink).unwrap_err();
    assert_eq!(refused.to_string(), BUSY);
}

/// Run by the test below in a process of its own: has the universe open until its input ends.
#[test]
fn holds_a_universe_open_for_another_process() {
    let Ok(dir) = std::env::var("SWS_HOLD") else {
        return;
    };
    let conn = db(Path::new(&dir));
    one::<i64>(&conn, "SELECT count(*) FROM entity");
    println!("\nholding");
    std::io::stdout().flush().unwrap();
    let _ = std::io::stdin().read_line(&mut String::new());
}

#[test]
fn an_upgrade_is_refused_while_another_process_has_the_universe_open() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("u");
    drop(old("odd-365", &dir));
    let mut other = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "holds_a_universe_open_for_another_process",
            "--nocapture",
        ])
        .env("SWS_HOLD", &dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(other.stdout.take().unwrap()).lines();
    assert!(lines.any(|l| l.unwrap() == "holding"));
    assert_eq!(Universe::open(&dir).unwrap_err().to_string(), BUSY);
    drop(other.stdin.take());
    assert!(other.wait().unwrap().success());
    drop(Universe::open(&dir).unwrap());
}

/// Whatever the mode was before, and however often it is tried.
#[test]
fn an_upgrade_that_fails_leaves_the_mode_and_one_backup_at_most() {
    for mode in ["wal", "delete"] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("u");
        let conn = old("odd-365", &dir);
        conn.pragma_update(None, "journal_mode", mode).unwrap();
        conn.execute_batch("CREATE TABLE calendar (x)").unwrap();
        drop(conn);
        for _ in 0..3 {
            let failed = Universe::open(&dir).unwrap_err().to_string();
            assert_ne!(failed, BUSY);
            let conn = db(&dir);
            assert_eq!(one::<String>(&conn, "PRAGMA journal_mode"), mode);
            // It isn't held any more.
            conn.execute(
                "UPDATE universe_meta SET value = 'x' WHERE key = 'name'",
                [],
            )
            .unwrap();
        }
        // Version 13 was reached the first time, so what was before it is worth keeping.
        let kept = backups(&dir);
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert!(kept[0].to_str().unwrap().contains("pre-migration-v12-"));
        db(&dir).execute_batch("DROP TABLE calendar").unwrap();
        drop(Universe::open(&dir).unwrap());
        assert_eq!(one::<String>(&db(&dir), "PRAGMA journal_mode"), "wal");
    }
}

/// The version before opened such a universe, and told of the record when it was looked at.
#[test]
fn damaged_records_stay_as_they_are_and_are_found_by_a_check() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("u");
    let conn = old("odd-365", &dir);
    conn.execute_batch("PRAGMA ignore_check_constraints = ON")
        .unwrap();
    let triggers: Vec<(String, String)> = conn
        .prepare("SELECT name, sql FROM sqlite_master WHERE type = 'trigger' AND tbl_name IN ('entity_version', 'relationship', 'revision')")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for (name, _) in &triggers {
        conn.execute_batch(&format!("DROP TRIGGER \"{name}\""))
            .unwrap();
    }
    let vids: Vec<i64> = conn
        .prepare("SELECT vid FROM entity_version ORDER BY vid LIMIT 5")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let bad = [
        "exists_from_lo = 1.5",
        "exists_to_hi = 'zz'",
        "exists_from_hi = x'00'",
        "dates_meta = CAST(x'7b22ff227d' AS TEXT)",
        "attributes = x'7b7d'",
    ];
    for (vid, bad) in vids.iter().zip(bad) {
        conn.execute(
            &format!("UPDATE entity_version SET {bad} WHERE vid = {vid}"),
            [],
        )
        .unwrap();
    }
    let seq: i64 = one(
        &conn,
        "SELECT min(seq) FROM revision WHERE record_kind = 'entity_version'",
    );
    conn.execute(
        "UPDATE revision SET state = CAST(x'22ff22' AS TEXT) WHERE seq = ?1",
        [seq],
    )
    .unwrap();
    for (_, sql) in &triggers {
        conn.execute_batch(sql).unwrap();
    }
    let rows = |conn: &Connection| -> Vec<Vec<rusqlite::types::Value>> {
        let sql = "SELECT quote(exists_from_lo), quote(exists_from_hi), quote(exists_to_lo), quote(exists_to_hi), hex(dates_meta), hex(attributes) FROM entity_version WHERE vid <= ?1 ORDER BY vid";
        let mut q = conn.prepare(sql).unwrap();
        let rows = q
            .query_map([vids[4]], |r| (0..6).map(|i| r.get(i)).collect())
            .unwrap();
        rows.map(Result::unwrap).collect()
    };
    let before = rows(&conn);
    drop(conn);
    drop(Universe::open(&dir).unwrap());
    let after = rows(&db(&dir));
    // The bad value, and where it is one of the dates, all four: half of them in seconds would be a wrong date.
    for (i, cells) in [&[0, 1, 2, 3][..], &[0, 1, 2, 3], &[0, 1, 2, 3], &[4], &[5]]
        .into_iter()
        .enumerate()
    {
        for cell in cells {
            assert_eq!(after[i][*cell], before[i][*cell], "{}", bad[i]);
        }
    }
    let state: Vec<u8> = one(
        &db(&dir),
        &format!("SELECT CAST(state AS BLOB) FROM revision WHERE seq = {seq}"),
    );
    assert_eq!(state, b"\"\xff\"");
    let damage = validate(&dir).unwrap().damage;
    for vid in &vids {
        assert!(
            damage
                .iter()
                .any(|d| d.contains(&format!("entity_version {vid}:"))),
            "{vid}: {damage:?}"
        );
    }
    assert!(
        damage
            .iter()
            .any(|d| d.contains(&format!("the history's line {seq} "))),
        "{damage:?}"
    );
    // The others have become seconds.
    assert!(one::<i64>(&db(&dir), "SELECT max(valid_from_lo) FROM relationship") > 100 * DAY);
}

#[test]
fn a_damaged_calendar_is_found_and_not_written_over() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("u");
    let u = Universe::create(&dir, "Vael").unwrap();
    assert!(validate(&dir).unwrap().damage.is_empty());
    let definition = "SELECT definition FROM calendar";
    let names = r#"{"kind":"names","names":[{"name":"Dawn"}]}"#;
    for (other, damaged) in [(r#"{"kind":"counted","days":0}"#, true), (names, false)] {
        db(&dir)
            .execute("UPDATE calendar SET definition = ?1", [other])
            .unwrap();
        u.set_calendar_year_days(300).unwrap();
        assert_eq!(one::<String>(&db(&dir), definition), other);
        let found = validate(&dir).unwrap().damage;
        assert_eq!(
            found
                .iter()
                .any(|d| d.contains("the calendar Plain count (plain)")),
            damaged,
            "{found:?}"
        );
    }
    db(&dir).execute_batch("DELETE FROM universe_meta WHERE key = 'default_calendar'; UPDATE calendar SET id = 'other'").unwrap();
    let found = validate(&dir).unwrap().damage;
    assert!(
        found.iter().any(|d| d.contains("main calendar")),
        "{found:?}"
    );
}

/// Old and new dates can have the same words: what tells them apart is where they stand.
#[test]
fn a_state_that_differs_only_in_where_its_dates_stand_can_be_put_back() {
    let w = Old::new(("year 5", 5 * 365), ("year 9", 9 * 365));
    let was = w.ends()[0];
    let last = || -> i64 { one(&w.db(), "SELECT max(seq) FROM revision") };
    let saves = w.u.entry_history("canon", &w.ada).unwrap();
    let seq = saves.iter().map(|save| save.seq).max().unwrap();
    w.types("year 6", "year 9");
    w.types("year 5", "year 9");
    assert_eq!(w.ends()[0][0], (5 * YEAR, 6 * YEAR - 1));
    w.u.restore_revision("canon", &w.ada, seq, false).unwrap();
    assert_eq!(w.ends()[0], was);
    // Once more there is nothing to put back.
    let before = last();
    w.u.restore_revision("canon", &w.ada, seq, false).unwrap();
    assert_eq!(last(), before);
}

#[test]
fn the_same_words_in_another_calendar_are_another_date() {
    let w = Old::new(("year 5", 5 * 365), ("year 9", 9 * 365));
    w.db()
        .execute(
            "INSERT INTO calendar(id, name, definition) VALUES ('short', 'Short', ?1)",
            [json!({"kind": "counted", "day": {"hours": 24, "minutes": 60, "seconds": 86400}, "days": 100}).to_string()],
        )
        .unwrap();
    let to = w.ends()[0][1];
    let patch = EntryPatch {
        dates_meta: Some(
            json!({"from": {"calendar": "short", "entered": "year 5"}, "to": {"calendar": "plain", "entered": "year 9"}})
                .to_string(),
        ),
        ..Default::default()
    };
    w.u.update_entry("canon", &w.ada, &patch).unwrap();
    assert_eq!(w.ends()[0], [(500 * DAY, 600 * DAY - 1), to]);
}

/// Its dates stayed in days, which mean another time in a branch, where the parent's rows end at a second.
#[test]
fn a_record_with_damaged_dates_is_not_in_a_branch_and_harms_nothing_there() {
    let w = Old::new(("year 5", 5 * 365), ("year 9", 9 * 365));
    w.db()
        .execute_batch(
            "PRAGMA ignore_check_constraints = ON;
             INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 172800000);
             UPDATE relationship SET valid_from_lo = 1825, valid_from_hi = 1825, valid_to_lo = 3285, valid_to_hi = 'zz';",
        )
        .unwrap();
    let ties = |w: &Old| w.u.relationships("alt", &w.ada).map(|all| all.len());
    assert_eq!(ties(&w).unwrap(), 0);
    w.db()
        .execute_batch("PRAGMA ignore_check_constraints = ON; UPDATE entity_version SET exists_from_hi = 'zz' WHERE dates_meta <> '{}'")
        .unwrap();
    assert!(w.u.entry("alt", &w.ada).unwrap().is_none());
    // A branch point that is no number is named by the check.
    let dir = w.tmp.path().join("u");
    let named = || {
        validate(&dir)
            .unwrap()
            .damage
            .iter()
            .any(|d| d.contains("timeline Soon"))
    };
    assert!(!named());
    w.db().execute_batch("INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('soon', 'Soon', 'alternate', 'canon', 'soon')").unwrap();
    assert!(named());
}

/// Side by side with an exact day an old "year 9" is all of that year, as an end too.
#[test]
fn an_old_end_year_closes_with_its_last_day_for_what_belongs_to_it() {
    let w = Old::new(("year 5", 5 * 365), ("year 9", 9 * 365));
    let must = "UPDATE relationship_type SET source_must_exist = 1";
    w.db().execute_batch(must).unwrap();
    let hints = |from: &str, to: &str| {
        let patch = RelationshipPatch {
            from: Some(from.into()),
            to: Some(to.into()),
            ..Default::default()
        };
        let tie =
            w.u.update_relationship("canon", &w.ada, &w.tie, &patch)
                .unwrap();
        tie.problems
            .into_iter()
            .map(|p| p.message)
            .collect::<Vec<_>>()
    };
    assert_eq!(hints("year 9 day 40", ""), [""; 0]);
    assert_eq!(hints("year 7", "year 9 day 40"), [""; 0]);
    assert_eq!(hints("year 10", ""), ["This starts after Ada (to year 9)"]);
    assert_eq!(
        hints("year 7", "year 10"),
        ["This lasts longer than Ada (to year 9)"]
    );
    // An end before its start is not in force: nothing is outside it.
    let dates = json!({"from": {"entered": "year 5"}, "to": {"entered": "year 2"}});
    let patch = EntryPatch {
        dates_meta: Some(dates.to_string()),
        ..Default::default()
    };
    w.db().execute_batch("UPDATE entity_version SET dates_meta = '{}', exists_from_lo = -9223372036854775807 - 1, exists_from_hi = -9223372036854775807 - 1, exists_to_lo = 9223372036854775807, exists_to_hi = 9223372036854775807").unwrap();
    w.u.update_entry("canon", &w.ada, &patch).unwrap();
    assert_eq!(hints("year 6", "year 7"), [""; 0]);
}

/// The other way round: the relationship's own old end year reaches into the year its entry begins in.
#[test]
fn an_old_end_year_of_a_relationship_is_all_of_that_year() {
    let w = Old::new(("year 5", 5 * 365), ("year 9", 9 * 365));
    w.db()
        .execute_batch("UPDATE relationship_type SET source_must_exist = 1; UPDATE relationship SET dates_meta = json_remove(dates_meta, '$.from'), valid_from_lo = -9223372036854775807 - 1, valid_from_hi = -9223372036854775807 - 1")
        .unwrap();
    let begins = |text: &str| {
        let patch = EntryPatch {
            dates_meta: Some(json!({"from": {"entered": text}}).to_string()),
            ..Default::default()
        };
        w.u.update_entry("canon", &w.ada, &patch).unwrap();
        let all = w.u.relationships("canon", &w.ada).unwrap();
        all[0]
            .problems
            .iter()
            .map(|p| p.message.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(begins("year 9 day 40"), [""; 0]);
    assert_eq!(begins("year 10"), ["This ends before Ada (from year 10)"]);
}
