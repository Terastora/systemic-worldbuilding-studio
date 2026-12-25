//! What happened to an entry in its world (#19): its own dates, its date fields and the dates of its
//! relationships, in order. Worked out on every reading; nothing of it is stored.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

use super::{Look, Related, entered, object};
use crate::calendar::{Counted, Unit};
use crate::dates::{Bounds, Calendars, OPEN_END, OPEN_START, bounds, crossed, whole};
use crate::seconds::read_before;
use crate::sides::Standing;
use crate::{CoreError, FieldDef, FieldKind, Universe};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum MomentEnd {
    Begins,
    Ends,
    /// It has one date only, or the same for its beginning and its end.
    At,
}

/// One dated end of the entry itself, of one of its date fields or of a relationship.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Moment {
    /// As typed.
    pub when: String,
    pub end: MomentEnd,
    /// The words give a stretch in which the date lies: "circa", "between". It stands where that begins. A plain
    /// "year 412" isn't unsure: it says all the author wanted to say.
    pub unsure: bool,
    /// Can't be read as a date, so it stands last.
    pub unread: bool,
    /// Its start is after its end.
    pub backwards: bool,
    /// It comes after the moment that is looked at (see `Universe::as_of`), or (`perhaps`) only may have happened by then:
    /// how its words are understood.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub later: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub perhaps: Option<String>,
    /// The key and label of a date field; empty for the entry itself and for a relationship.
    pub field: String,
    pub label: String,
    /// Date fields (key and label) with the same date as this end of the entry itself, such as Born.
    pub also: Vec<(String, String)>,
    pub line: Option<Related>,
    /// The name of the side the relationship stands on, of the entry or of the one at the other end.
    pub side: String,
}

/// Where a date stands among others, in seconds.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    /// `i64::MIN`: any time before `last`.
    first: i64,
    /// `i64::MAX`: any time after `first`.
    last: i64,
    unsure: bool,
}

impl Place {
    /// The second it stands at: the first it can be, if that is known.
    fn at(self) -> i64 {
        match self.first {
            i64::MIN => self.last,
            first => first,
        }
    }
}

/// For a date without its words, which only an import can have.
fn words(main: &Counted, (first, last): Bounds) -> Option<String> {
    let day = |at| main.written(&main.date_at(at)?.to(Unit::Day));
    match (first, last) {
        (i64::MIN, last) => Some(format!("{} or earlier", day(last)?)),
        (first, i64::MAX) => Some(format!("{} or later", day(first)?)),
        _ => (main.written_span(first, last))
            .filter(|text| main.read(text).is_ok_and(|read| read.one))
            .or_else(|| Some(format!("between {} and {}", day(first)?, day(last)?))),
    }
}

const ANY_TIME: Bounds = (i64::MIN, i64::MAX);

/// One end of a thing: the words, where it stands if they can be read, and how they are understood.
type Dated = (String, Option<Place>, Option<String>);

/// One end as it is stored. Other words that couldn't be read when they were saved stay unread, as on the page.
fn dated(calendars: &Calendars, days: u32, dates: &Map<String, Value>, end: &str) -> Option<Dated> {
    // A year from before that the start lies in ends with its last day.
    let stored = match end == "to" && crossed(dates) && !calendars.backwards(dates) {
        true => calendars.meant(dates, end),
        false => bounds(dates, end),
    };
    let stored = stored.filter(|b| ![OPEN_START, OPEN_END, ANY_TIME].contains(b));
    let calendar = dates.get(end).and_then(|d| d.get("calendar")?.as_str());
    match entered(dates, end).trim() {
        "" => {
            let words = words(&calendars.main, stored?)?;
            place(calendars, days, None, words, stored)
        }
        typed => place(calendars, days, calendar, typed.into(), stored),
    }
}

fn place(
    calendars: &Calendars,
    days: u32,
    calendar: Option<&str>,
    words: String,
    stored: Option<Bounds>,
) -> Option<Dated> {
    let read = calendars.understood(calendar, &words);
    let told = calendars.told(calendar, &words);
    let at = stored.or_else(|| read_before(&words, days));
    let at = at.map(|(first, last)| Place {
        first,
        last,
        unsure: first != last && !read.is_some_and(|(_, one)| one),
    });
    Some((words, at, told))
}

fn day_of(end: &Option<Dated>) -> Option<i64> {
    end.as_ref()?.1.map(Place::at)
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
    until: Option<i64>,
) {
    let at = |d: &Option<Dated>| d.as_ref().and_then(|d| d.1);
    let (start, stop) = (at(&from), at(&to));
    let both = start.zip(stop);
    let same = both.is_some_and(|(a, b)| a == b && !a.unsure);
    let backwards = both.is_some_and(|(a, b)| a.first > b.last);
    // Known only as before a date, it was before the end too.
    let begun = start.map(|start| match (start.first, stop.filter(|_| !backwards)) {
        (i64::MIN, Some(stop)) => start.last.min(stop.last),
        _ => start.at(),
    });
    let single = same || (alone && to.is_none());
    let ends = [
        (from, MomentEnd::Begins, ranks[0]),
        (to.filter(|_| !same), MomentEnd::Ends, ranks[1]),
    ];
    for (dated, end, rank) in ends {
        let Some((when, at, told)) = dated else {
            continue;
        };
        let (mut day, last) = at.map_or((0, 0), |p| (p.at(), p.last));
        let mut rank = rank;
        // An end that may lie before its start stands after it all the same.
        match (end, begun) {
            (MomentEnd::Begins, Some(begun)) => day = begun,
            (MomentEnd::Ends, Some(begun)) if at.is_some() && !backwards && day <= begun => {
                (day, rank) = (begun, rank.max(AFTER_ITS_START));
            }
            _ => {}
        }
        let name = blank.line.as_ref().map_or(&blank.label, |r| &r.other.name);
        let order = (at.is_none(), day, rank, last, name.to_lowercase());
        let then = at.zip(until);
        let later = then.is_some_and(|(p, until)| p.first > until);
        let moment = Moment {
            when,
            later,
            perhaps: (!later && then.is_some_and(|(p, until)| p.last > until)).then(|| {
                // "About year 1010: some time from …": the words themselves stand beside it.
                let told = told.unwrap_or_default();
                told.rsplit(": ").next().unwrap_or_default().into()
            }),
            end: if single { MomentEnd::At } else { end },
            unsure: at.is_some_and(|p| p.unsure),
            unread: at.is_none(),
            backwards,
            ..blank.clone()
        };
        out.push((order, moment));
    }
}

/// Both ends of a date. Older versions kept that of a field as plain text, which is only a start.
fn ends_of(calendars: &Calendars, days: u32, value: &Value) -> [Option<Dated>; 2] {
    match value {
        Value::String(text) if text.trim().is_empty() => [None, None],
        Value::String(text) => [place(calendars, days, None, text.trim().into(), None), None],
        Value::Object(dates) => ["from", "to"].map(|end| dated(calendars, days, dates, end)),
        _ => [None, None],
    }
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
        let calendars = self.calendars()?;
        let days = self.calendar_year_days()?;
        let until = self.at.get();
        let mut out = vec![];
        let blank = Moment {
            when: String::new(),
            end: MomentEnd::At,
            unsure: false,
            unread: false,
            backwards: false,
            later: false,
            perhaps: None,
            field: String::new(),
            label: String::new(),
            also: vec![],
            line: None,
            side: String::new(),
        };

        let life = &look.lives[entry];
        let own = Value::Object(whole(&life.dates, life.from, life.to));
        let own = ends_of(&calendars, days, &own);
        // Fields that only say again when the entry begins or ends.
        let mut also = [vec![], vec![]];
        let [first_day, last_day] = own.each_ref().map(day_of);
        for f in fields.iter().filter(|f| f.kind == FieldKind::Date) {
            let Some(value) = page.attributes.get(&f.key) else {
                continue;
            };
            let ends = ends_of(&calendars, days, value);
            // One of the two may still count as it did before version 14: the words and the start are the same.
            let again = |own: &Option<Dated>| {
                let (Some((words, Some(at), _)), Some((same, Some(field), _))) = (own, &ends[0])
                else {
                    return false;
                };
                !at.unsure && ends[1].is_none() && words == same && at.first == field.first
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
            tell(&mut out, ends, ranks, true, &blank, until);
        }
        let from = out.len();
        tell(&mut out, own, ENTRY, false, &blank, until);
        for (_, m) in &mut out[from..] {
            m.also = std::mem::take(&mut also[usize::from(m.end == MomentEnd::Ends)]);
        }

        let mut types: HashMap<String, Vec<FieldDef>> = HashMap::new();
        let mut standing: HashMap<String, Standing> = HashMap::new();
        for row in rows {
            let ends = ends_of(&calendars, days, &Value::Object(row.whole_dates()));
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
            tell(&mut out, ends, TIE, false, &blank, until);
        }
        out.sort_by(|(a, _), (b, _)| a.cmp(b));
        Ok(out.into_iter().map(|(_, moment)| moment).collect())
    }
}
