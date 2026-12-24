//! Stored dates (ADR-0006): what the author typed, and the earliest and latest second it stands for. Only the core
//! turns words into seconds. They then stay as they are until the words change, also if the words would mean
//! something else by now; such a date is a "kept" one. Design: docs/superpowers/specs/2026-12-23-calendars-design.md.

use std::collections::HashMap;
use std::sync::Arc;

use rusqlite::OptionalExtension;
use serde_json::{Map, Value, json};

use crate::calendar::{Calendar, Counted, Definition, Rules};
use crate::relationships::{entered, object};
use crate::{CoreError, Universe, check_year_days};

/// The earliest and the latest second. The ends of the numbers mean "open".
pub(crate) type Bounds = (i64, i64);
pub(crate) const OPEN_START: Bounds = (i64::MIN, i64::MIN);
pub(crate) const OPEN_END: Bounds = (i64::MAX, i64::MAX);
const ENDS: [(&str, Bounds); 2] = [("from", OPEN_START), ("to", OPEN_END)];

/// The id of the calendar every universe has at first: it counts years and days, nothing else.
pub(crate) const PLAIN: &str = "plain";

/// What an end stands for; `None` if its words weren't understood, or there are none.
pub(crate) fn bounds(dates: &Map<String, Value>, end: &str) -> Option<Bounds> {
    let end = dates.get(end)?;
    let at = |key| end.get(key)?.as_i64();
    Some((at("lo")?, at("hi")?)).filter(|(lo, hi)| lo <= hi)
}

/// `dates_meta` together with its columns, in the form a date field has.
pub(crate) fn whole(meta: &str, from: Bounds, to: Bounds) -> Map<String, Value> {
    let mut dates = object(meta);
    for ((end, open), column) in ENDS.into_iter().zip([from, to]) {
        if column == open {
            continue;
        }
        let end = dates.entry(end).or_insert_with(|| json!({}));
        if let Value::Object(end) = end
            && !end.contains_key("lo")
        {
            end.insert("lo".into(), column.0.into());
            end.insert("hi".into(), column.1.into());
        }
    }
    dates
}

/// The ends whose words weren't understood.
pub(crate) fn unread(dates: &Map<String, Value>) -> Vec<&'static str> {
    let ends = ENDS.into_iter().map(|(end, _)| end);
    ends.filter(|end| !entered(dates, end).trim().is_empty() && bounds(dates, end).is_none())
        .collect()
}

/// Whether the start is stored after the end. That may still be right, see `Calendars::backwards`.
pub(crate) fn crossed(dates: &Map<String, Value>) -> bool {
    matches!((bounds(dates, "from"), bounds(dates, "to")), (Some(from), Some(to)) if from.0 > to.1)
}

/// The value of a date field, by its shape.
fn date(value: &Value) -> Option<&Map<String, Value>> {
    let dates = value.as_object()?;
    let is_end = |end: &Value| end.get("entered").or(end.get("lo")).is_some();
    let mut ends = ENDS.iter().filter_map(|(end, _)| dates.get(*end));
    ends.any(is_end).then_some(dates)
}

/// The universe's calendars, ready for use.
pub(crate) struct Calendars {
    /// `None` for a damaged one: dates keep their words and bounds, and nothing new is read with it.
    all: HashMap<String, Option<Calendar>>,
    main_id: String,
    /// The main one. If it can't count, a plain count takes its place in calculations.
    pub main: Arc<Counted>,
}

impl Calendars {
    fn read(&self, calendar: &str, text: &str) -> Option<Bounds> {
        let read = self.all.get(calendar)?.as_ref()?.read(text).ok()?;
        Some((read.lo, read.hi))
    }

    /// How words are understood now, and whether they say one date ("year 412") and not a stretch in which it lies
    /// ("circa 412", "between 412 and 415"). Without a calendar the main one reads them.
    pub fn understood(&self, calendar: Option<&str>, text: &str) -> Option<(Bounds, bool)> {
        let read = match calendar {
            Some(id) => self.all.get(id)?.as_ref()?.read(text),
            None => self.main.read(text),
        };
        read.ok().map(|read| ((read.lo, read.hi), read.one))
    }

    /// `new` as it is to be stored. Of its ends only the words and the calendar count: with the same ones as in
    /// `old` an end stays as it was, any other is read, and so is one whose words couldn't be read until now. A change
    /// to one end never touches the other.
    pub fn settle(&self, new: &Map<String, Value>, old: &Map<String, Value>) -> Map<String, Value> {
        let calendar = |dates: &Map<String, Value>, end: &str| {
            let id = dates.get(end)?.get("calendar")?.as_str();
            id.map(String::from)
        };
        let same = |end: &str| {
            let id = calendar(new, end);
            entered(new, end).trim() == entered(old, end).trim()
                && (id.is_none() || id == calendar(old, end))
        };
        // Words that couldn't be read when they were saved, and can be now.
        let readable = |end: &str| {
            let id = calendar(old, end).unwrap_or_else(|| self.main_id.clone());
            bounds(old, end).is_none() && self.read(&id, entered(old, end)).is_some()
        };
        let mut out = new.clone();
        for (end, other) in [("from", "to"), ("to", "from")] {
            let (words, kept) = (
                entered(new, end),
                old.get(end).filter(|_| same(end) && !readable(end)),
            );
            if words.trim().is_empty() || kept.is_some() {
                match kept {
                    Some(kept) => {
                        let mut kept = kept.clone();
                        // A space at the end may be the start of the next word: it isn't taken away while typing.
                        if words != entered(old, end)
                            && let Value::Object(kept) = &mut kept
                        {
                            kept.insert("entered".into(), words.into());
                        }
                        out.insert(end.into(), kept);
                    }
                    None => _ = out.remove(end),
                }
                continue;
            }
            let id = calendar(new, end)
                .or_else(|| calendar(old, end))
                .or_else(|| {
                    let of_other = calendar(new, other).or_else(|| calendar(old, other));
                    of_other.filter(|id| self.all.contains_key(id))
                })
                .unwrap_or_else(|| self.main_id.clone());
            let read = self.read(&id, words);
            let mut stored = json!({"calendar": id, "entered": words});
            if let Some((lo, hi)) = read {
                (stored["lo"], stored["hi"]) = (lo.into(), hi.into());
            }
            out.insert(end.into(), stored);
        }
        out
    }

    /// The same for every date among the values of fields.
    pub fn settle_values(&self, new: &mut Map<String, Value>, old: &Map<String, Value>) {
        let none = Map::new();
        for (key, value) in new {
            if let Some(dates) = date(value) {
                let old = old.get(key).and_then(Value::as_object).unwrap_or(&none);
                *value = Value::Object(self.settle(dates, old));
            }
        }
    }

    /// Whether the start is certainly after the end. A year from before that is stored as its first day ends with
    /// its last one.
    pub fn backwards(&self, dates: &Map<String, Value>) -> bool {
        let from = bounds(dates, "from").map_or(i64::MIN, |from| from.0);
        crossed(dates) && self.meant(dates, "to").is_none_or(|to| from > to.1)
    }

    /// The other way round: the columns, and `dates_meta`. A start after the end leaves the columns as they `were`, and
    /// it can't lie later than the latest end. `dates_meta` keeps the bounds of an end that the columns can't hold.
    pub fn part(
        &self,
        mut dates: Map<String, Value>,
        were: (Bounds, Bounds),
    ) -> (Bounds, Bounds, Map<String, Value>) {
        let [from, to] = ENDS.map(|(end, open)| bounds(&dates, end).unwrap_or(open));
        // A year from before that the start lies in has to be all of that year here.
        let to = match from.0 > to.1 {
            true => self.meant(&dates, "to").unwrap_or(to),
            false => to,
        };
        let (from, to) = match from.0 <= to.1 {
            true => ((from.0, from.1.min(to.1)), to),
            false => were,
        };
        for ((end, _), column) in ENDS.into_iter().zip([from, to]) {
            if bounds(&dates, end) == Some(column)
                && let Some(Value::Object(of_end)) = dates.get_mut(end)
            {
                of_end.remove("lo");
                of_end.remove("hi");
                if of_end.is_empty() {
                    dates.remove(end);
                }
            }
        }
        (from, to, dates)
    }

    /// What an end stands for in a calculation. One that says only "year 961" and was stored as its first day is
    /// some day of that year, and so is one whose words can't be read.
    pub fn meant(&self, dates: &Map<String, Value>, end: &str) -> Option<Bounds> {
        // Without a calendar it has no words the author could see.
        let calendar = dates.get(end)?.get("calendar")?.as_str()?;
        let stored = bounds(dates, end)?;
        let words = entered(dates, end);
        if stored.0 != stored.1 || words.is_empty() {
            return Some(stored);
        }
        match self.read(calendar, words) {
            Some(read) if read.0 == stored.0 => Some(read),
            Some(_) => Some(stored),
            None if words.to_lowercase().contains("day") => Some(stored),
            None => self.main.year_at(stored.0).or(Some(stored)),
        }
    }
}

impl Universe {
    pub(crate) fn calendars(&self) -> Result<Calendars, CoreError> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT id, definition FROM calendar")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut all = HashMap::new();
        for row in rows {
            let (id, definition) = row?;
            let definition = serde_json::from_str::<Definition>(&definition).ok();
            all.insert(id, definition.and_then(|d| Calendar::new(d).ok()));
        }
        let main_id = self.main_calendar()?;
        let main = match all.get(&main_id) {
            Some(Some(Calendar::Counted(main))) => (**main).clone(),
            _ => Counted::new(Rules::plain_count(365))?,
        };
        Ok(Calendars {
            all,
            main_id,
            main: Arc::new(main),
        })
    }

    /// Why a calendar can't be used, for each one that can't.
    pub(crate) fn damaged_calendars(&self) -> Result<Vec<String>, CoreError> {
        let mut found = vec![];
        let mut read = self
            .conn
            .prepare("SELECT id, name, definition FROM calendar ORDER BY id")?;
        let mut rows = read.query([])?;
        while let Some(row) = rows.next()? {
            let text = |i| row.get::<_, String>(i);
            let (id, name) = (text(0)?, text(1)?);
            let read = text(2).map_err(|e| e.to_string()).and_then(|definition| {
                let read = serde_json::from_str(&definition).map_err(|e| e.to_string())?;
                Calendar::new(read).map_err(|e| e.to_string())
            });
            if let Err(why) = read {
                found.push(format!("the calendar {name} ({id}) can't be used: {why}"));
            }
        }
        let main = self.main_calendar()?;
        let known = "SELECT count(*) FROM calendar WHERE id = ?1";
        if self
            .conn
            .query_row(known, [&main], |r| r.get::<_, i64>(0))?
            == 0
        {
            found.push(format!("the main calendar ({main}) isn't there"));
        }
        Ok(found)
    }

    fn main_calendar(&self) -> Result<String, CoreError> {
        let sql = "SELECT value FROM universe_meta WHERE key = 'default_calendar'";
        let id = self.conn.query_row(sql, [], |r| r.get(0)).optional()?;
        Ok(id.unwrap_or_else(|| PLAIN.into()))
    }

    /// Of the main calendar, in a year without leap days.
    pub fn calendar_year_days(&self) -> Result<u32, CoreError> {
        let rules = self.calendars()?.main.rules().clone();
        Ok(match rules.months.is_empty() {
            true => rules.days,
            false => rules.months.iter().map(|m| m.days).sum(),
        })
    }

    /// For a new universe. Changes only a main calendar that is a plain count; dates that are stored keep their place.
    pub fn set_calendar_year_days(&self, days: u32) -> Result<(), CoreError> {
        check_year_days(days)?;
        // Not `main`, which stands in for one that can't count.
        let Calendars { all, main_id, .. } = self.calendars()?;
        if let Some(Some(Calendar::Counted(main))) = all.get(&main_id)
            && main.rules().months.is_empty()
        {
            let mut rules = main.rules().clone();
            rules.days = days;
            let definition = Definition::Counted(Box::new(rules));
            let definition =
                serde_json::to_string(&definition).map_err(|e| CoreError::Db(e.to_string()))?;
            self.conn.execute(
                "UPDATE calendar SET definition = ?2 WHERE id = ?1",
                [&main_id, &definition],
            )?;
        }
        Ok(())
    }
}
