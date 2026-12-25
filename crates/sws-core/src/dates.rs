//! Stored dates (ADR-0006): what the author typed, and the earliest and latest second it stands for. Only the core
//! turns words into seconds. They then stay as they are until the words change, also if the words would mean
//! something else by now; such a date is a "kept" one. Design: docs/superpowers/specs/2026-12-23-calendars-design.md.

use std::collections::HashMap;
use std::sync::Arc;

use rusqlite::{OptionalExtension, named_params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use ts_rs::TS;

use crate::calendar::{Calendar, Counted, Definition, Reading, Rules};
use crate::relationships::{entered, object};
use crate::resolve::{Fact, resolved};
use crate::{CoreError, Universe, ViewAt, check_year_days};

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

/// What a date field holds. Older versions kept plain text, which is a start nobody has read.
fn stored(value: &Value) -> Map<String, Value> {
    match value {
        Value::Object(dates) => dates.clone(),
        Value::String(text) => Map::from_iter([("from".into(), json!({"entered": text}))]),
        _ => Map::new(),
    }
}

/// A date whose words mean something else by now than what is stored.
fn kept(
    calendar: &Calendar,
    main: &Counted,
    stored: Option<Bounds>,
    read: Option<Reading>,
) -> DateLook {
    let count = match calendar {
        Calendar::Counted(c) => c,
        Calendar::Names(_) => main,
    };
    let line = match stored {
        Some((lo, hi)) => match count.written_span(lo, hi) {
            Some(span) => format!("Counts as {span}, as before"),
            None => "Counts as it did before".into(),
        },
        None => "Doesn't count yet: it couldn't be read before".into(),
    };
    let anew = read.map(|read| {
        let year = count.year_at(read.lo) == Some((read.lo, read.hi));
        match year && stored == Some((read.lo, read.lo)) {
            true => "Count the whole year".into(),
            false => {
                let told = told(calendar, &read);
                let what = match read.one && read.lo == read.hi {
                    true => read.understood,
                    false => {
                        let mut letters = told.chars();
                        let first = letters.next().into_iter().flat_map(char::to_lowercase);
                        first.chain(letters).collect()
                    }
                };
                format!("Count it: {what}")
            }
        }
    });
    DateLook {
        line,
        read: stored.is_some(),
        anew,
        ..Default::default()
    }
}

/// The universe's calendars, ready for use.
pub(crate) struct Calendars {
    /// `None` for a damaged one: dates keep their words and bounds, and nothing new is read with it.
    all: HashMap<String, Option<Calendar>>,
    main_id: String,
    /// The main one. If it can't count, a plain count takes its place in calculations.
    pub main: Arc<Counted>,
    /// The second the world is looked at, see `Universe::as_of`: a calculation knows no date that comes after it.
    pub until: Option<i64>,
}

/// Whether an end of `new` is the same date as in `old`: its words and its calendar, if it names one.
fn same(new: &Map<String, Value>, old: &Map<String, Value>, end: &str) -> bool {
    let id = calendar_of(new, end);
    entered(new, end).trim() == entered(old, end).trim()
        && (id.is_none() || id == calendar_of(old, end))
}

fn calendar_of(dates: &Map<String, Value>, end: &str) -> Option<String> {
    let id = dates.get(end)?.get("calendar")?.as_str();
    id.map(String::from)
}

impl Calendars {
    /// Which calendar the words at an end are read with: the one named, else that of the entry's other date.
    fn calendar_for(
        &self,
        new: &Map<String, Value>,
        old: &Map<String, Value>,
        end: &str,
    ) -> String {
        let other = if end == "from" { "to" } else { "from" };
        let own = calendar_of(new, end).or_else(|| calendar_of(old, end));
        own.or_else(|| {
            let of_other = calendar_of(new, other).or_else(|| calendar_of(old, other));
            of_other.filter(|id| self.all.contains_key(id))
        })
        .unwrap_or_else(|| self.main_id.clone())
    }

    /// The one with this id, or the main one, if it isn't damaged.
    pub fn usable(&self, id: Option<&str>) -> Option<&Calendar> {
        self.all.get(id.unwrap_or(&self.main_id))?.as_ref()
    }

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

    /// The same as a sentence.
    pub fn told(&self, calendar: Option<&str>, text: &str) -> Option<String> {
        let calendar = self.usable(calendar)?;
        Some(told(calendar, &calendar.read(text).ok()?))
    }

    /// `new` as it is to be stored. Of its ends only the words and the calendar count: with the same ones as in
    /// `old` an end stays as it was, also if its words couldn't be read and can be by now; any other is read, and
    /// so is one with `anew`, which isn't stored. A change to one end never touches the other.
    pub fn settle(&self, new: &Map<String, Value>, old: &Map<String, Value>) -> Map<String, Value> {
        let mut out = new.clone();
        for end in ["from", "to"] {
            let (words, kept) = (
                entered(new, end),
                old.get(end).filter(|_| same(new, old, end)),
            );
            let anew = new.get(end).is_some_and(|e| e.get("anew").is_some());
            if words.trim().is_empty() || (kept.is_some() && !anew) {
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
            let id = self.calendar_for(new, old, end);
            let read = self.read(&id, words);
            let mut stored = json!({"calendar": id, "entered": words});
            if let Some((lo, hi)) = read.or_else(|| kept.and_then(|_| bounds(old, end))) {
                (stored["lo"], stored["hi"]) = (lo.into(), hi.into());
            }
            out.insert(end.into(), stored);
        }
        out
    }

    /// The same for every date among the values of fields.
    pub fn settle_values(&self, new: &mut Map<String, Value>, old: &Map<String, Value>) {
        for (key, value) in new {
            if let Some(dates) = date(value) {
                let old = old.get(key).map(stored).unwrap_or_default();
                *value = Value::Object(self.settle(dates, &old));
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

/// Where a date is typed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DatePlace {
    pub timeline: String,
    /// Of the entry, or the relationship. Empty: a date to look at the world at, which belongs to nothing.
    pub id: String,
    pub relationship: bool,
    /// The key of a date field; without it the dates of the entry or relationship itself.
    pub field: Option<String>,
    /// "from" or "to".
    pub end: String,
}

/// What the box for a date says about the words in it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DateLook {
    /// How they are understood, or why not. Empty if there are none.
    pub line: String,
    /// Whether the date counts.
    pub read: bool,
    /// Whole texts that could be meant instead.
    pub offers: Vec<String>,
    /// For a date that still counts as it did before: what reading the same words again would do.
    pub anew: Option<String>,
    /// For "412-415": the two dates, if it lasted from one to the other.
    pub lasted: Option<(String, String)>,
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// A reading as a sentence.
fn told(calendar: &Calendar, read: &Reading) -> String {
    let mut line = match read.one && read.lo != read.hi && matches!(calendar, Calendar::Counted(_))
    {
        true => format!("Some time in {}", read.understood),
        false => capital(&read.understood),
    };
    if let Some(also) = &read.also {
        line += &format!(", also {also}");
    }
    if let Calendar::Counted(c) = calendar
        && read.one
        && read.lo == read.hi
        && let Some(day) = c.date_at(read.lo).as_ref().and_then(|d| c.weekday(d))
    {
        let an = day.to_lowercase().starts_with(['a', 'e', 'i', 'o', 'u']);
        line += &format!(", {} {day}", if an { "an" } else { "a" });
    }
    line
}

impl Universe {
    /// How words typed as a date are understood, before anything is saved.
    pub fn look_at_date(&self, text: &str, place: &DatePlace) -> Result<DateLook, CoreError> {
        let end = place.end.as_str();
        if !ENDS.iter().any(|(e, _)| *e == end) {
            return Err(CoreError::Refused(format!("a date has no end '{end}'")));
        }
        if text.trim().is_empty() {
            return Ok(DateLook::default());
        }
        let old = self.dates_at(place)?;
        let mut new = old.clone();
        new.insert(end.into(), json!({"entered": text}));
        let calendars = self.calendars()?;
        let id = calendars.calendar_for(&new, &old, end);
        let stored = bounds(&old, end);
        let same = same(&new, &old, end);
        let Some(Some(calendar)) = calendars.all.get(&id) else {
            let read = same && stored.is_some();
            let line = match read {
                true => "The calendar of this date is damaged. It still counts as it did before.",
                false => "The calendar of this date is damaged, so it can't be read.",
            };
            return Ok(DateLook {
                line: line.into(),
                read,
                ..Default::default()
            });
        };
        let read = calendar.read(text);
        if same && stored != read.as_ref().ok().map(|r| (r.lo, r.hi)) {
            return Ok(kept(calendar, &calendars.main, stored, read.ok()));
        }
        Ok(match read {
            Ok(_) if place.id.is_empty() => {
                let at = ViewAt {
                    calendar: None,
                    entered: text.into(),
                };
                let (line, read) = match self.view_date(&at) {
                    Ok(view) => (format!("The world {}", view.words), true),
                    Err(CoreError::Refused(why)) => (why, false),
                    Err(e) => return Err(e),
                };
                DateLook {
                    line,
                    read,
                    ..Default::default()
                }
            }
            Ok(read) => {
                let near = read
                    .about
                    .iter()
                    .zip(&read.width)
                    .flat_map(|(date, width)| {
                        let unit = width.trim_start_matches(|c: char| !c.is_alphabetic());
                        let one = unit.trim_end_matches('s');
                        [format!("{date} ± 1 {one}"), format!("{date} ± 10 {unit}")]
                    });
                DateLook {
                    line: told(calendar, &read),
                    read: true,
                    offers: near.filter(|o| calendar.read(o).is_ok()).collect(),
                    anew: None,
                    lasted: read.sides,
                }
            }
            Err(refusal) => DateLook {
                line: match calendar {
                    Calendar::Counted(c) if refusal.offers.is_empty() => {
                        c.with_example(refusal.message)
                    }
                    _ => refusal.message,
                },
                offers: refusal.offers,
                ..Default::default()
            },
        })
    }

    /// The dates stored at a place, with their bounds; none if nothing is there.
    pub(crate) fn dates_at(&self, place: &DatePlace) -> Result<Map<String, Value>, CoreError> {
        let [values, dates] = match place.relationship {
            true => self.relationship_dates(&place.timeline, &place.id)?,
            false => {
                let sql = format!(
                    "SELECT attributes, dates_meta, exists_from_lo, exists_from_hi, exists_to_lo, exists_to_hi FROM ({})",
                    resolved(Fact::Entity, "x.entity_id = :id")
                );
                let of = named_params! {":tl": place.timeline, ":id": place.id};
                let found = self.conn.query_row(&sql, of, |r| {
                    let (from, to) = ((r.get(2)?, r.get(3)?), (r.get(4)?, r.get(5)?));
                    let dates = whole(&r.get::<_, String>(1)?, from, to);
                    Ok([object(&r.get::<_, String>(0)?), dates])
                });
                found.optional()?.unwrap_or_default()
            }
        };
        Ok(match &place.field {
            None => dates,
            Some(key) => values.get(key).map(stored).unwrap_or_default(),
        })
    }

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
            until: self.at.get(),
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
