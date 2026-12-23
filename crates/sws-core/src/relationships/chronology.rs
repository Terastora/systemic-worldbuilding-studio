//! What happened to an entry in its world (#19): its own dates, its date fields and the dates of its
//! relationships, in order. Worked out on every reading; nothing of it is stored.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

use super::{Life, Look, OPEN_END, OPEN_START, Related, Row, entered, object, span};
use crate::sides::side_of;
use crate::types::{year_of, year_start};
use crate::{CoreError, FieldDef, FieldKind, Universe};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MomentEnd {
    Begins,
    Ends,
    /// It has one date only, or begins and ends on the same day.
    At,
}

/// One dated end of the entry itself, of one of its date fields or of a relationship.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Moment {
    /// As typed.
    pub when: String,
    pub end: MomentEnd,
    /// Somewhere between two dates; it stands where the first is.
    pub unsure: bool,
    /// Can't be read as a date, so it stands last.
    pub unread: bool,
    /// Its start is after its end.
    pub backwards: bool,
    /// The key and label of a date field; empty for the entry itself and for a relationship.
    pub field: String,
    pub label: String,
    pub line: Option<Related>,
    /// The name of the side the relationship stands on, of the entry or of the one at the other end.
    pub side: String,
}

/// Where a date stands among others.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    first: i64,
    last: i64,
    unsure: bool,
}

/// Reads one end. Only this and `dated` know how dates are counted: `stored` is what was worked out when it was
/// saved, for words this app doesn't know, and older than the words where the dates are the wrong way round.
fn place(typed: &str, stored: Option<(i64, i64)>, days: u32) -> Option<Place> {
    let (first, last) = span(typed, days).or(stored)?;
    Some(Place {
        first,
        last,
        unsure: first != last,
    })
}

/// One end of a thing: the words, and where it stands if they can be read.
type Dated = (String, Option<Place>);

fn day_of(end: &Option<Dated>) -> Option<i64> {
    end.as_ref()?.1.map(|p| p.first)
}

fn dated(typed: &str, stored: Option<(i64, i64)>, days: u32) -> Option<Dated> {
    let at = place(typed, stored, days);
    let words = match (typed.trim(), at) {
        ("", None) => return None,
        // An import can have a date without its words.
        ("", Some(at)) => {
            let year = year_of(at.first, days);
            match at.first - year_start(year, days)? {
                0 => format!("year {year}"),
                day => format!("year {year} day {}", day + 1),
            }
        }
        (words, _) => words.into(),
    };
    Some((words, at))
}

/// On one day: the entry begins, its date fields, what ends, what begins, date fields that end, a
/// date field on the last day ("Died"), the entry ends.
const ENTRY: [u8; 2] = [0, 7];
const FIELD: [u8; 2] = [1, 5];
const LAST_DAY: [u8; 2] = [6, 6];
const TIE: [u8; 2] = [3, 2];
/// The end of something that may have begun on the same day.
const AFTER_ITS_START: u8 = 4;

type Order = (bool, i64, u8, i64, String);

/// Adds the ends of one thing. `blank` holds what is the same for both.
fn tell(
    out: &mut Vec<(Order, Moment)>,
    [from, to]: [Option<Dated>; 2],
    ranks: [u8; 2],
    alone: bool,
    blank: &Moment,
) {
    let at = |d: &Option<Dated>| d.as_ref().and_then(|d| d.1);
    let (start, stop) = (at(&from), at(&to));
    let both = start.zip(stop);
    let same = both.is_some_and(|(a, b)| a == b && !a.unsure);
    let backwards = both.is_some_and(|(a, b)| a.first > b.last);
    let single = same || (alone && to.is_none());
    let ends = [
        (from, MomentEnd::Begins, ranks[0]),
        (to.filter(|_| !same), MomentEnd::Ends, ranks[1]),
    ];
    for (dated, end, rank) in ends {
        let Some((when, at)) = dated else { continue };
        let rank = match both {
            Some((a, b)) if end == MomentEnd::Ends && a.first == b.first => {
                rank.max(AFTER_ITS_START)
            }
            _ => rank,
        };
        let name = blank.line.as_ref().map_or(&blank.label, |r| &r.other.name);
        let (first, last) = at.map_or((0, 0), |p| (p.first, p.last));
        let order = (at.is_none(), first, rank, last, name.to_lowercase());
        let moment = Moment {
            when,
            end: if single { MomentEnd::At } else { end },
            unsure: at.is_some_and(|p| p.unsure),
            unread: at.is_none(),
            backwards,
            ..blank.clone()
        };
        out.push((order, moment));
    }
}

/// The ends of dates stored as `{from: {entered, ticks}, to: …}`; older versions kept plain text.
fn ends_of(value: &Value, days: u32) -> [Option<Dated>; 2] {
    if let Value::String(text) = value {
        return [dated(text, None, days), None];
    }
    let empty = Map::new();
    let dates = value.as_object().unwrap_or(&empty);
    ["from", "to"].map(|end| {
        let day = dates.get(end).and_then(|d| d.get("ticks")?.as_i64());
        dated(entered(dates, end), day.map(|d| (d, d)), days)
    })
}

fn ends_of_row(row: &Row, days: u32) -> [Option<Dated>; 2] {
    let dates = object(&row.dates);
    [("from", row.from, OPEN_START), ("to", row.to, OPEN_END)].map(|(end, stored, open)| {
        dated(
            entered(&dates, end),
            Some(stored).filter(|s| *s != open),
            days,
        )
    })
}

impl Universe {
    /// What happened to an entry, earliest first; what has no date isn't in it.
    pub fn chronology(&self, timeline: &str, entry: &str) -> Result<Vec<Moment>, CoreError> {
        let page = self.shown_entry(timeline, entry)?;
        let fields = self.effective_fields(&page.type_id)?;
        let rows = self.shown_rows(timeline, entry)?;
        let mut look = Look::new(self, timeline)?;
        look.prepare(&rows)?;
        look.read_lives([&entry.to_string()].into())?;
        let days = look.days;
        let mut out = vec![];
        let blank = Moment {
            when: String::new(),
            end: MomentEnd::At,
            unsure: false,
            unread: false,
            backwards: false,
            field: String::new(),
            label: String::new(),
            line: None,
            side: String::new(),
        };

        let life = Value::Object(object(&look.lives[entry].dates));
        let own = ends_of(&life, days);
        let [first_day, last_day] = own.each_ref().map(day_of);
        for f in fields.iter().filter(|f| f.kind == FieldKind::Date) {
            let Some(value) = page.attributes.get(&f.key) else {
                continue;
            };
            let ends = ends_of(value, days);
            let day = day_of(&ends[0]);
            let ranks = match day.is_some() && day == last_day && day != first_day {
                true => LAST_DAY,
                false => FIELD,
            };
            let blank = Moment {
                field: f.key.clone(),
                label: f.label.clone(),
                ..blank.clone()
            };
            tell(&mut out, ends, ranks, true, &blank);
        }
        tell(&mut out, own, ENTRY, false, &blank);

        let mut types: HashMap<&str, Vec<FieldDef>> = HashMap::new();
        for row in rows {
            let ends = ends_of_row(&row, days);
            if ends.iter().all(Option::is_none) {
                continue;
            }
            let line = look.line(entry, &fields, &page.attributes, row)?;
            let other: Option<&Life> = look.lives.get(&line.other.id);
            let mut side = side_of(&line.id, &fields, &page.attributes);
            if let (None, Some(life)) = (&side, other) {
                if !types.contains_key(&*life.type_id) {
                    types.insert(&life.type_id, self.effective_fields(&life.type_id)?);
                }
                side = side_of(&line.id, &types[&*life.type_id], &object(&life.attributes));
            }
            let blank = Moment {
                side: side.unwrap_or_default(),
                line: Some(line),
                ..blank.clone()
            };
            tell(&mut out, ends, TIE, false, &blank);
        }
        out.sort_by(|(a, _), (b, _)| a.cmp(b));
        Ok(out.into_iter().map(|(_, moment)| moment).collect())
    }
}
