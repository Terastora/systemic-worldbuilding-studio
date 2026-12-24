//! The chronology of every entry in every timeline, in words, for comparing it before and after an upgrade.

use std::collections::BTreeMap;
use std::path::Path;

use rusqlite::Connection;
use serde_json::json;
use sws_core::{Moment, Universe};

/// By timeline and entry; without those that have nothing to tell.
pub fn told(dir: &Path) -> BTreeMap<String, Vec<String>> {
    let u = Universe::open(dir).unwrap();
    let db = Connection::open(dir.join("universe.sqlite")).unwrap();
    let mut pairs = db
        .prepare("SELECT t.id, e.id FROM timeline t, entity e ORDER BY 1, 2")
        .unwrap();
    let pairs = pairs.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    let mut all = BTreeMap::new();
    for (timeline, entry) in pairs.map(Result::<(String, String), _>::unwrap) {
        // Not every entry is in every timeline.
        let Ok(moments) = u.chronology(&timeline, &entry) else {
            continue;
        };
        if !moments.is_empty() {
            let lines = moments.iter().map(line).collect();
            all.insert(format!("{timeline}/{entry}"), lines);
        }
    }
    all
}

fn line(m: &Moment) -> String {
    let tie = (m.line.as_ref()).map(|r| format!("{} {} ({})", r.phrase, r.other.name, r.id));
    let also: Vec<&str> = m.also.iter().map(|(key, _)| key.as_str()).collect();
    let marks = [
        (m.unsure, "unsure"),
        (m.unread, "unread"),
        (m.backwards, "backwards"),
    ];
    let marks: Vec<&str> = marks.iter().filter(|(on, _)| *on).map(|m| m.1).collect();
    let end = json!(m.end);
    let what = tie.unwrap_or_else(|| m.field.clone());
    format!(
        "{} | {end} | {what} | {also:?} | {} | {marks:?}",
        m.when, m.side
    )
}
