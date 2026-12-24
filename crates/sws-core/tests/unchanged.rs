//! Dates became seconds and got calendars (#25): nothing the app shows may differ from before. What it showed was
//! recorded with the last version that stored days, for the seven test worlds and for four made up of every odd
//! kind of date, with years of 1, 360, 365 and 100,000 days (tests/fixtures/before-calendars). It can't be recorded
//! again with this code: if something is meant to look different from now on, change what is compared here.

use std::collections::BTreeMap;
use std::path::Path;

use rusqlite::{Connection, types::Value as Sql};
use serde_json::{Value, json};
use sws_core::{Universe, import};

#[path = "common/before.rs"]
mod before;
#[path = "common/shown.rs"]
mod shown;
#[path = "common/told.rs"]
mod told;
use before::{make_v12, recorded};
use shown::{Seams, shown};

fn unread(_: &Universe, entry: &Value) -> Vec<&'static str> {
    let ends = entry["dates_unread"].as_array().unwrap();
    let ends = ends.iter().map(|end| end.as_str().unwrap());
    ends.map(|end| if end == "from" { "from" } else { "to" })
        .collect()
}

fn place(u: &Universe, at: &Value) -> Value {
    let days = f64::from(u.calendar_year_days().unwrap());
    let (at, label) = (at["at"].as_f64().unwrap(), at["year"].as_str().unwrap());
    let year: i64 = label.parse().unwrap();
    assert_eq!(at.floor(), year as f64);
    json!([year, ((at - at.floor()) * days).round() as i64])
}

fn compare(dir: &Path, world: &Path) {
    let was = std::fs::read_to_string(world.join("shown.json")).unwrap();
    let mut was: BTreeMap<String, Value> = serde_json::from_str(&was).unwrap();
    // P06 was born on the last day of year 5 and until "year 5": that is no contradiction any more.
    let problems = was.get_mut("problems").unwrap().as_array_mut().unwrap();
    problems.retain(|p| p["name"] != "P06" || p["problem"] != "BORN: the start is after the end");
    let mut now = shown(dir, &Seams { unread, place });
    for (place, page) in &mut now {
        // Sources and notes are younger than the recordings.
        for new in ["sources", "author_notes"] {
            if page[new] == "" {
                page.as_object_mut().unwrap().remove(new);
            }
        }
        if place.ends_with("/page") {
            // How the page now learns of the hints that are compared above.
            page.as_object_mut()
                .unwrap()
                .remove("dates_unread")
                .unwrap();
        }
    }
    let places = |all: &BTreeMap<String, Value>| all.keys().cloned().collect::<Vec<_>>();
    assert_eq!(places(&now), places(&was));
    let differ = was.iter().filter(|(place, was)| now[*place] != **was);
    let differ: Vec<String> = differ
        .map(|(place, was)| format!("{place}\n  was {was}\n  now {}", now[place]))
        .collect();
    assert!(
        differ.is_empty(),
        "{}: {} of {} differ\n{}",
        world.display(),
        differ.len(),
        was.len(),
        differ[..differ.len().min(6)].join("\n")
    );
}

#[test]
fn an_upgraded_universe_shows_the_same_as_before() {
    let tmp = tempfile::tempdir().unwrap();
    for world in recorded() {
        let dir = tmp.path().join(world.file_name().unwrap());
        drop(make_v12(&world, &dir));
        compare(&dir, &world);
    }
}

/// Every row, but for the version number and the lines about it in the log.
fn rows(dir: &Path) -> Vec<String> {
    let conn = Connection::open(dir.join("universe.sqlite")).unwrap();
    let named = "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'
                 AND name NOT LIKE 'entity_fts_%' ORDER BY name";
    let mut tables = conn.prepare(named).unwrap();
    let tables = tables.query_map([], |r| r.get::<_, String>(0)).unwrap();
    let mut all = vec![];
    for table in tables.map(Result::unwrap) {
        let but = match table.as_str() {
            "universe_meta" => "WHERE key <> 'schema_version'",
            "revision" => "WHERE record_key <> 'schema_version'",
            _ => "",
        };
        let mut query = conn
            .prepare(&format!("SELECT * FROM {table} {but} ORDER BY 1, 2, 3"))
            .or_else(|_| conn.prepare(&format!("SELECT * FROM {table} {but} ORDER BY 1, 2")))
            .unwrap();
        let columns = query.column_count();
        let mut found = query.query([]).unwrap();
        while let Some(row) = found.next().unwrap() {
            let row = (0..columns).map(|i| row.get::<_, Sql>(i).unwrap());
            all.push(format!("{table} {:?}", row.collect::<Vec<_>>()));
        }
    }
    all
}

#[test]
fn an_old_export_holds_the_same_as_the_upgraded_universe() {
    let tmp = tempfile::tempdir().unwrap();
    for world in recorded() {
        let dir = tmp.path().join(world.file_name().unwrap());
        drop(make_v12(&world, &dir));
        drop(Universe::open(&dir).unwrap());
        let imported = import(&world, &tmp.path().join("imported")).unwrap().path;
        let (upgraded, imported) = (rows(&dir), rows(Path::new(&imported)));
        assert!(upgraded.len() > 100);
        for (a, b) in upgraded.iter().zip(&imported) {
            assert_eq!(a, b, "{}", world.display());
        }
        assert_eq!(upgraded.len(), imported.len());
    }
}

#[test]
fn an_old_export_shows_the_same_as_before() {
    let tmp = tempfile::tempdir().unwrap();
    for world in recorded() {
        compare(Path::new(&import(&world, tmp.path()).unwrap().path), &world);
    }
}

/// What starts on the last day of year 5 and ends in an old "year 5" was told as the wrong way round, the end first.
fn same_but_for_year_5(was: &[String], now: &[String]) -> bool {
    let what = |line: &str| line.split(" | ").nth(2).unwrap().to_string();
    let fine: Vec<String> = (was.iter())
        .filter(|l| {
            l.starts_with("year 5 day ") && l.contains("| \"begins\" |") && l.contains("backwards")
        })
        .map(|l| what(l))
        .filter(|x| {
            was.iter()
                .any(|l| l.starts_with("year 5 | \"ends\"") && what(l) == *x)
        })
        .collect();
    let (others, these) = (
        |all: &[String]| {
            all.iter()
                .filter(|l| !fine.contains(&what(l)))
                .cloned()
                .collect::<Vec<_>>()
        },
        |x: &String| {
            now.iter()
                .filter(|l| what(l) == *x)
                .cloned()
                .collect::<Vec<_>>()
        },
    );
    others(was) == others(now)
        && was.len() == now.len()
        && fine.iter().all(|x| {
            let told = these(x);
            told.len() == 2 && told[0].contains("begins") && !told.concat().contains("backwards")
        })
}

/// Recorded by the version before this one too, with its migrations up to 0013.
#[test]
fn the_chronology_tells_the_same_as_before() {
    let tmp = tempfile::tempdir().unwrap();
    let mut differ = vec![];
    for world in recorded() {
        let was = std::fs::read_to_string(world.join("told.json")).unwrap();
        let was: BTreeMap<String, Vec<String>> = serde_json::from_str(&was).unwrap();
        let dir = tmp.path().join(world.file_name().unwrap());
        drop(make_v12(&world, &dir));
        let imported = import(&world, &tmp.path().join("imported")).unwrap().path;
        for dir in [&dir, Path::new(&imported)] {
            let now = told::told(dir);
            assert!(was.keys().eq(now.keys()));
            for (place, was) in &was {
                if !same_but_for_year_5(was, &now[place]) {
                    let (was, now) = (was.join("\n    "), now[place].join("\n    "));
                    differ.push(format!(
                        "{} {place}\n  was\n    {was}\n  now\n    {now}",
                        dir.display()
                    ));
                }
            }
        }
    }
    assert!(
        differ.is_empty(),
        "{} differ\n{}",
        differ.len(),
        differ.join("\n")
    );
}
