//! What happened to an entry in its world (#19): its own dates, its date fields and the dates of its
//! relationships, in order. Worked out on every reading; nothing of it is stored.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

use super::{Look, OPEN_END, OPEN_START, Related, Row, entered, object, span};
use crate::sides::Standing;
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
    /// Date fields (key and label) with the same date as this end of the entry itself, such as Born.
    pub also: Vec<(String, String)>,
    pub line: Option<Related>,
    /// The name of the side the relationship stands on, of the entry or of the one at the other end.
    pub side: String,
}

/// Where a date stands among others.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    /// `i64::MIN`: any time before `last`.
    first: i64,
    /// `i64::MAX`: any time after `first`.
    last: i64,
    unsure: bool,
}

impl Place {
    /// The day it stands at: the first it can be, if that is known.
    fn day(self) -> i64 {
        match self.first {
            i64::MIN => self.last,
            first => first,
        }
    }

    /// For a date without its words, which only an import can have.
    fn words(self, days: u32) -> String {
        let day = |at: i64| {
            let year = year_of(at, days);
            match year_start(year, days).map_or(0, |start| at - start) {
                0 => format!("year {year}"),
                day => format!("year {year} day {}", day + 1),
            }
        };
        match (self.first, self.last) {
            (first, last) if first == last => day(first),
            (i64::MIN, last) => format!("{} or earlier", day(last)),
            (first, i64::MAX) => format!("{} or later", day(first)),
            (first, last) => format!("between {} and {}", day(first), day(last)),
        }
    }
}

const ANY_TIME: (i64, i64) = (i64::MIN, i64::MAX);

/// Reads one end. Only this and `Place` know how dates are counted: `stored` is what was worked out when it was
/// saved, for words this app doesn't know, and older than the words where the dates are the wrong way round.
fn place(typed: &str, stored: Option<(i64, i64)>, days: u32) -> Option<Place> {
    let known = stored.filter(|s| ![OPEN_START, OPEN_END, ANY_TIME].contains(s));
    let (first, last) = span(typed, days).or(known)?;
    Some(Place {
        first,
        last,
        unsure: first != last,
    })
}

/// One end of a thing: the words, and where it stands if they can be read.
type Dated = (String, Option<Place>);

fn day_of(end: &Option<Dated>) -> Option<i64> {
    end.as_ref()?.1.map(Place::day)
}

fn dated(typed: &str, stored: Option<(i64, i64)>, days: u32) -> Option<Dated> {
    let at = place(typed, stored, days);
    let words = match (typed.trim(), at) {
        ("", None) => return None,
        ("", Some(at)) => at.words(days),
        (words, _) => words.into(),
    };
    Some((words, at))
}

/// On one day: the entry begins, its date fields, what ends, what begins, date fields that end, a
/// date field on the last day ("Died"), the entry ends.
const ENTRY: [u8; 2] = [0, 8];
const FIELD: [u8; 2] = [1, 5];
const LAST_DAY: [u8; 2] = [6, 7];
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
        let (mut day, last) = at.map_or((0, 0), |p| (p.day(), p.last));
        let mut rank = rank;
        // An end that may lie before its start stands after it all the same.
        if let Some((start, _)) = both.filter(|_| end == MomentEnd::Ends && !backwards)
            && day <= start.day()
        {
            (day, rank) = (start.day(), rank.max(AFTER_ITS_START));
        }
        let name = blank.line.as_ref().map_or(&blank.label, |r| &r.other.name);
        let order = (at.is_none(), day, rank, last, name.to_lowercase());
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

/// The ends of dates stored as `{from: {entered, ticks}, to: …}`; older versions kept plain text. `bounds`: what
/// is stored beside them, for an end without `ticks`.
fn ends_of(value: &Value, bounds: [(i64, i64); 2], days: u32) -> [Option<Dated>; 2] {
    if let Value::String(text) = value {
        return [dated(text, None, days), None];
    }
    let empty = Map::new();
    let dates = value.as_object().unwrap_or(&empty);
    [("from", bounds[0]), ("to", bounds[1])].map(|(end, bounds)| {
        let day = dates.get(end).and_then(|d| d.get("ticks")?.as_i64());
        dated(
            entered(dates, end),
            Some(day.map_or(bounds, |d| (d, d))),
            days,
        )
    })
}

fn ends_of_row(row: &Row, days: u32) -> [Option<Dated>; 2] {
    let dates = object(&row.dates);
    [("from", row.from), ("to", row.to)]
        .map(|(end, stored)| dated(entered(&dates, end), Some(stored), days))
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
            also: vec![],
            line: None,
            side: String::new(),
        };

        let life = &look.lives[entry];
        let dates = Value::Object(object(&life.dates));
        let own = ends_of(&dates, [life.from, life.to], days);
        // Fields that only say again when the entry begins or ends.
        let mut also = [vec![], vec![]];
        let [first_day, last_day] = own.each_ref().map(day_of);
        for f in fields.iter().filter(|f| f.kind == FieldKind::Date) {
            let Some(value) = page.attributes.get(&f.key) else {
                continue;
            };
            let ends = ends_of(value, [OPEN_START, OPEN_END], days);
            let again = |own: &Option<Dated>| {
                let sure = own.as_ref().is_some_and(|d| d.1.is_some_and(|p| !p.unsure));
                sure && ends[1].is_none() && ends[0] == *own
            };
            if let Some(i) = own.iter().position(again) {
                also[i].push((f.key.clone(), f.label.clone()));
                continue;
            }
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
        let from = out.len();
        tell(&mut out, own, ENTRY, false, &blank);
        for (_, m) in &mut out[from..] {
            m.also = std::mem::take(&mut also[usize::from(m.end == MomentEnd::Ends)]);
        }

        let mut types: HashMap<String, Vec<FieldDef>> = HashMap::new();
        let mut standing: HashMap<String, Standing> = HashMap::new();
        for row in rows {
            let ends = ends_of_row(&row, days);
            if ends.iter().all(Option::is_none) {
                continue;
            }
            let line = look.line(entry, &fields, &page.attributes, row)?;
            let directed = look.rules[&line.kind].kind.directed;
            let mut side = None;
            for (id, inverse) in [(entry, line.inverse), (&line.other.id, !line.inverse)] {
                let Some(life) = look.lives.get(id).filter(|_| side.is_none()) else {
                    continue;
                };
                if !standing.contains_key(id) {
                    if !types.contains_key(&life.type_id) {
                        types.insert(life.type_id.clone(), self.effective_fields(&life.type_id)?);
                    }
                    let of = Standing::new(&types[&life.type_id], &object(&life.attributes));
                    standing.insert(id.into(), of);
                }
                side = standing[id]
                    .side(&line.id, &line.kind, inverse, directed)
                    .cloned();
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
