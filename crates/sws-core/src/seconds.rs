//! Once, for schema 14 and exports up to format 9: dates were stored as days, now they are seconds. The words, and
//! what they stand for, stay; so do the order and every open end.

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::json;
use serde_json::value::RawValue;

use crate::calendar::{Definition, Rules};
use crate::dates::{Bounds, OPEN_END, OPEN_START, PLAIN};
use crate::{CoreError, check_year_days};

/// Of the days that were stored.
const DAY: i64 = 86_400;
const AT_ONCE: usize = 1_000;
/// How deep a date is looked for. One in a field is on the first level.
const DEEP: usize = 8;

/// Table, start of its date columns, and the column that can hold more dates.
const TABLES: [(&str, &str, &str); 3] = [
    ("entity_version", "exists", "attributes"),
    ("relationship", "valid", "metadata"),
    ("assertion", "valid", "value"),
];

/// An object's parts in their order, each as it was written: a number this app can't hold must not change.
struct Parts<'a>(Vec<(String, &'a RawValue)>);

impl<'de: 'a, 'a> Deserialize<'de> for Parts<'a> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct All;
        impl<'de> Visitor<'de> for All {
            type Value = Vec<(String, &'de RawValue)>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut all = vec![];
                while let Some(part) = map.next_entry()? {
                    all.push(part);
                }
                Ok(all)
            }
        }
        d.deserialize_map(All).map(Parts)
    }
}

impl<'a> Parts<'a> {
    fn of(text: &'a str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    fn get(&self, key: &str) -> Option<&'a str> {
        let found = self.0.iter().find(|(k, _)| k == key);
        found.map(|(_, raw)| raw.get())
    }

    fn number(&self, key: &str) -> Option<i64> {
        self.get(key)?.parse().ok()
    }
}

fn written<'a>(parts: impl Iterator<Item = (&'a str, String)>) -> String {
    let parts: Vec<String> = parts.map(|(k, v)| format!("{}:{v}", json!(k))).collect();
    format!("{{{}}}", parts.join(","))
}

/// `None` beyond the range of seconds.
fn seconds(day: i64) -> Option<i64> {
    match day {
        i64::MIN | i64::MAX => Some(day),
        _ => day.checked_mul(DAY),
    }
}

fn both((lo, hi): Bounds) -> Option<Bounds> {
    Some((seconds(lo)?, seconds(hi)?))
}

/// The one calendar there was: "year N" or "year N day D", D from 1 to `days`. In days.
pub(crate) fn day_of(text: &str, days: u32) -> Option<i64> {
    let words: Vec<&str> = text.split(' ').collect();
    let (year, day) = match words.as_slice() {
        ["year", y] => (y.parse::<i64>().ok()?, 1),
        ["year", y, "day", d] => (y.parse().ok()?, d.parse().ok()?),
        _ => return None,
    };
    let start = year.checked_mul(days.into())?;
    (1..=i64::from(days))
        .contains(&day)
        .then(|| start.checked_add(day - 1))?
}

/// As the dates of relationships were read, which could also be "between A and B".
fn days_of(text: &str, days: u32) -> Option<Bounds> {
    let words = text.to_lowercase();
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some(both) = words.strip_prefix("between ") else {
        return day_of(&words, days).map(|day| (day, day));
    };
    let (a, b) = both.split_once(" and ")?;
    let (a, b) = (day_of(a, days)?, day_of(b, days)?);
    (a <= b).then_some((a, b))
}

/// What the chronology made of words before version 14, in seconds. It also placed an entry's "between A and B" and
/// a date kept as plain text, which nothing else could read, so that no bounds were stored for them.
pub(crate) fn read_before(text: &str, year_days: u32) -> Option<Bounds> {
    days_of(text, year_days).and_then(both)
}

/// One end of a date, as it was: its parts, and the day its words were read as.
struct End<'a> {
    parts: Parts<'a>,
    day: Option<i64>,
}

impl<'a> End<'a> {
    fn read(raw: &'a str) -> Option<Self> {
        let parts = Parts::of(raw)?;
        let has_words = parts.get("entered").is_some_and(|w| w.starts_with('"'));
        (has_words || parts.get("ticks").is_some()).then(|| End {
            day: parts.number("ticks"),
            parts,
        })
    }

    fn words(&self) -> String {
        let words = self.parts.get("entered");
        words
            .and_then(|w| serde_json::from_str(w).ok())
            .unwrap_or_default()
    }

    fn now(&self, bounds: Option<Bounds>) -> String {
        let ours = ["calendar", "ticks", "lo", "hi"];
        let rest = self.parts.0.iter().filter(|(k, _)| !ours.contains(&&**k));
        let rest = rest.map(|(k, v)| (k.as_str(), v.get().to_string()));
        // In the order of the letters, as the app writes them itself.
        let bounds = bounds.map(|(lo, hi)| [("hi", hi.to_string()), ("lo", lo.to_string())]);
        let calendar = ("calendar", json!(PLAIN).to_string());
        written(
            [calendar]
                .into_iter()
                .chain(rest)
                .chain(bounds.into_iter().flatten()),
        )
    }
}

/// A value with the dates in it converted, wherever they are: a field that was taken away keeps its values. `None`
/// if there are none.
fn value(raw: &str, deep: usize) -> Option<String> {
    if deep == 0 || !(raw.contains("\"from\"") || raw.contains("\"to\"")) {
        return None;
    }
    let mut changed = false;
    if raw.starts_with('[') {
        let items: Vec<&RawValue> = serde_json::from_str(raw).ok()?;
        let items = items.into_iter().map(|item| {
            let new = value(item.get(), deep - 1);
            changed |= new.is_some();
            new.unwrap_or_else(|| item.get().into())
        });
        let items: Vec<String> = items.collect();
        return changed.then(|| format!("[{}]", items.join(",")));
    }
    let parts = Parts::of(raw)?;
    let parts = parts.0.iter().map(|(key, part)| {
        let end = ["from", "to"]
            .contains(&&**key)
            .then(|| End::read(part.get()));
        let new = match end.flatten() {
            Some(end) => Some(end.now(end.day.and_then(|day| both((day, day))))),
            None => value(part.get(), deep - 1),
        };
        changed |= new.is_some();
        (key.as_str(), new.unwrap_or_else(|| part.get().into()))
    });
    let all = written(parts);
    changed.then_some(all)
}

/// The date columns of a row (`[from_lo, from_hi, to_lo, to_hi]`) and its `dates_meta`. That keeps the bounds of an
/// end only if they are others than the columns have, see `dates::part`.
fn dates(table: &str, columns: [i64; 4], meta: &str, days: u32) -> ([i64; 4], Option<String>) {
    let [a, b, c, d] = columns;
    let from = both((a, b)).unwrap_or(OPEN_START);
    let to = both((c, d)).unwrap_or(OPEN_END);
    let columns = [from.0, from.1, to.0, to.1];
    let Some(parts) = Parts::of(meta) else {
        return (columns, None);
    };
    let mut changed = false;
    let parts = parts.0.iter().map(|(key, part)| {
        let column = match key.as_str() {
            "from" => Some(from),
            "to" => Some(to),
            _ => None,
        };
        let Some((column, end)) = column.zip(End::read(part.get())) else {
            return (key.as_str(), part.get().to_string());
        };
        changed = true;
        let read = match table {
            "entity_version" => end.day.map(|day| (day, day)),
            _ => days_of(&end.words(), days),
        };
        let own = read.and_then(both).filter(|bounds| *bounds != column);
        (key.as_str(), end.now(own))
    });
    let meta = written(parts);
    (columns, changed.then_some(meta))
}

/// No date can be this far away, so it is before or after all there are.
fn divergence(day: i64) -> i64 {
    seconds(day).unwrap_or(if day < 0 { i64::MIN + 1 } else { i64::MAX })
}

/// A logged row. `None` if nothing in it changes.
fn state(kind: &str, text: &str, days: u32) -> Option<String> {
    let parts = Parts::of(text)?;
    let mut new: Vec<(String, String)> = vec![];
    if kind == "timeline" {
        let day = parts.number("diverges_at")?;
        new.push(("diverges_at".into(), divergence(day).to_string()));
    } else {
        let (_, start, column) = TABLES.iter().find(|(table, ..)| *table == kind)?;
        let names = ["from_lo", "from_hi", "to_lo", "to_hi"].map(|c| format!("{start}_{c}"));
        let columns = names.each_ref().map(|name| parts.number(name));
        if let [Some(a), Some(b), Some(c), Some(d)] = columns {
            let meta = parts.get("dates_meta").unwrap_or("{}");
            let (columns, meta) = dates(kind, [a, b, c, d], meta, days);
            new.extend(names.into_iter().zip(columns.map(|at| at.to_string())));
            new.extend(meta.map(|meta| ("dates_meta".into(), meta)));
        }
        let value = parts.get(column).and_then(|v| value(v, DEEP));
        new.extend(value.map(|v| (column.to_string(), v)));
    }
    let parts = parts.0.iter().map(|(key, part)| {
        let new = new.iter().find(|(k, _)| k == key);
        (
            key.as_str(),
            new.map_or_else(|| part.get().into(), |(_, v)| v.clone()),
        )
    });
    let all = written(parts);
    (all != text).then_some(all)
}

/// Inside the caller's transaction. The history gets no line of it: nobody changed anything.
pub(crate) fn convert(conn: &Connection) -> Result<(), CoreError> {
    let days: Option<String> = conn
        .query_row(
            "SELECT value FROM universe_meta WHERE key = 'calendar_year_days'",
            [],
            |r| Ok(text(r, 0)),
        )
        .optional()?
        .flatten();
    let days = days.and_then(|d| d.parse().ok());
    let days = days.filter(|d| check_year_days(*d).is_ok()).unwrap_or(365);

    let triggers: Vec<(String, String)> = conn
        .prepare(
            "SELECT name, sql FROM sqlite_master WHERE type = 'trigger' AND tbl_name IN
               ('entity_version', 'relationship', 'assertion', 'timeline', 'universe_meta', 'calendar')",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (name, _) in &triggers {
        conn.execute_batch(&format!("DROP TRIGGER \"{name}\""))?;
    }

    let definition = Definition::Counted(Box::new(Rules::plain_count(days)));
    let definition =
        serde_json::to_string(&definition).map_err(|e| CoreError::Db(e.to_string()))?;
    conn.execute(
        "INSERT INTO calendar(id, name, definition) VALUES (?1, 'Plain count', ?2)",
        [PLAIN, &definition],
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO universe_meta(key, value) VALUES ('default_calendar', ?1)",
        [PLAIN],
    )?;
    conn.execute(
        "DELETE FROM universe_meta WHERE key = 'calendar_year_days'",
        [],
    )?;

    for (table, start, column) in TABLES {
        rows(conn, table, start, column, days)?;
    }
    let divergences: Vec<(String, i64)> = conn
        .prepare("SELECT id, diverges_at FROM timeline WHERE typeof(diverges_at) = 'integer'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (id, day) in divergences {
        conn.execute(
            "UPDATE timeline SET diverges_at = ?2 WHERE id = ?1",
            params![id, divergence(day)],
        )?;
    }
    history(conn, days)?;

    for (_, sql) in triggers {
        conn.execute_batch(&sql)?;
    }
    Ok(())
}

/// Its number, its dates in days, `dates_meta` and its values; what is damaged is missing.
type OldRow = (i64, Option<[i64; 4]>, Option<String>, Option<String>);

/// Text that can be read. What can't stays as it is, and `damaged` names it.
fn text(row: &Row, i: usize) -> Option<String> {
    match row.get_ref(i) {
        Ok(ValueRef::Text(text)) => String::from_utf8(text.into()).ok(),
        _ => None,
    }
}

/// The four dates after the row's number.
fn columns(row: &Row) -> Option<[i64; 4]> {
    let at = |i| row.get::<_, i64>(i).ok();
    Some([at(1)?, at(2)?, at(3)?, at(4)?])
}

/// The records whose dates can't be read, and the lines of the history that would put such a record back.
pub(crate) fn damaged(conn: &Connection) -> Result<Vec<String>, CoreError> {
    let mut found = vec![];
    for (table, start, column) in TABLES {
        let mut read = conn.prepare(&format!(
            "SELECT vid, {start}_from_lo, {start}_from_hi, {start}_to_lo, {start}_to_hi, dates_meta, {column}
             FROM {table} ORDER BY vid"
        ))?;
        let mut rows = read.query([])?;
        while let Some(row) = rows.next()? {
            let parts = [
                (columns(row).is_some(), "dates"),
                (text(row, 5).is_some(), "dates_meta"),
                (text(row, 6).is_some(), column),
            ];
            for (_, part) in parts.iter().filter(|(fine, _)| !fine) {
                found.push(format!(
                    "{table} {}: its {part} can't be read",
                    row.get::<_, i64>(0)?
                ));
            }
        }
    }
    let mut read = conn.prepare(
        "SELECT name FROM timeline WHERE typeof(diverges_at) NOT IN ('integer', 'null') ORDER BY name, id",
    )?;
    for name in read.query_map([], |r| r.get::<_, String>(0))? {
        found.push(format!(
            "the timeline {}: the date it branches off at can't be read",
            name?
        ));
    }
    let mut read = conn.prepare("SELECT seq, state FROM revision ORDER BY seq")?;
    let mut rows = read.query([])?;
    while let Some(row) = rows.next()? {
        if text(row, 1).is_none() {
            let seq: i64 = row.get(0)?;
            found.push(format!("the history's line {seq} can't be read"));
        }
    }
    Ok(found)
}

fn rows(
    conn: &Connection,
    table: &str,
    start: &str,
    column: &str,
    days: u32,
) -> Result<(), CoreError> {
    let mut read = conn.prepare(&format!(
        "SELECT vid, {start}_from_lo, {start}_from_hi, {start}_to_lo, {start}_to_hi, dates_meta, {column}
         FROM {table} WHERE vid > ?1 ORDER BY vid LIMIT {AT_ONCE}"
    ))?;
    let mut write = conn.prepare(&format!(
        "UPDATE {table} SET {start}_from_lo = coalesce(?2, {start}_from_lo), {start}_from_hi = coalesce(?3, {start}_from_hi),
           {start}_to_lo = coalesce(?4, {start}_to_lo), {start}_to_hi = coalesce(?5, {start}_to_hi),
           dates_meta = coalesce(?6, dates_meta), {column} = coalesce(?7, {column}) WHERE vid = ?1"
    ))?;
    let mut last = i64::MIN;
    loop {
        let some: Vec<OldRow> = read
            .query_map([last], |r| {
                Ok((r.get(0)?, columns(r), text(r, 5), text(r, 6)))
            })?
            .collect::<Result<_, _>>()?;
        let Some((vid, ..)) = some.last() else {
            return Ok(());
        };
        last = *vid;
        for (vid, old, meta, held) in &some {
            // With a damaged column all four stay: half of them in seconds would be another date.
            let read = old.unwrap_or([OPEN_START.0, OPEN_START.1, OPEN_END.0, OPEN_END.1]);
            let whole = old.as_ref().and(meta.as_ref()).and(held.as_ref());
            let meta = meta.as_deref().unwrap_or_default();
            let (new, meta) = dates(table, read, meta, days);
            let new = old.map(|_| new);
            let held = held.as_deref().and_then(|held| value(held, DEEP));
            if new != *old || meta.is_some() || held.is_some() {
                let [a, b, c, d] = [0, 1, 2, 3].map(|i| new.map(|new| new[i]));
                let new = params![vid, a, b, c, d, meta, held];
                let mut written = write.execute(new);
                if whole.is_none() && written.is_err() {
                    // What is damaged breaks a rule of the table, which would keep the rest of the row in days.
                    conn.pragma_update(None, "ignore_check_constraints", "ON")?;
                    written = write.execute(new);
                    conn.pragma_update(None, "ignore_check_constraints", "OFF")?;
                }
                written.map_err(|e| CoreError::Db(format!("{table} {vid}: {e}")))?;
            }
        }
    }
}

/// The old states too, or putting one back would write days as seconds.
fn history(conn: &Connection, days: u32) -> Result<(), CoreError> {
    // The + keeps it to the order of `seq`: by the index on the kinds it would sort all of them for every step.
    let mut read = conn.prepare(&format!(
        "SELECT seq, record_kind, state FROM revision
         WHERE seq > ?1 AND +record_kind IN ('entity_version', 'relationship', 'assertion', 'timeline')
         ORDER BY seq LIMIT {AT_ONCE}"
    ))?;
    let mut write = conn.prepare("UPDATE revision SET state = ?2 WHERE seq = ?1")?;
    let mut last = i64::MIN;
    loop {
        let some: Vec<(i64, String, Option<String>)> = read
            .query_map([last], |r| Ok((r.get(0)?, r.get(1)?, text(r, 2))))?
            .collect::<Result<_, _>>()?;
        let Some((seq, ..)) = some.last() else {
            return Ok(());
        };
        last = *seq;
        for (seq, kind, text) in &some {
            if let Some(new) = text.as_ref().and_then(|text| state(kind, text, days)) {
                let written = write.execute(params![seq, new]);
                written.map_err(|e| CoreError::Db(format!("the history's line {seq}: {e}")))?;
            }
        }
    }
}
