//! The world as of a date (#26): a way of reading. While `Universe::as_of` runs, every reading answers with what held
//! at that moment, and nothing can be written. A year stands for its last second, so that what began in it is there
//! and what ended in it is over; a day stands for its first, as everywhere.

use std::collections::HashMap;

use rusqlite::named_params;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use ts_rs::TS;

use crate::browse::{BY_IDS, LIVE};
use crate::calendar::{Calendar, Counted, Reading};
use crate::dates::{Calendars, OPEN_END, OPEN_START, bounds, unread, whole};
use crate::relationships::{entered, object};
use crate::resolve::{Fact, resolved};
use crate::{CoreError, DatePlace, Entry, EntrySummary, FieldKind, Universe};

/// The date to look at the world at, as typed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ViewAt {
    /// The main calendar if there is none.
    pub calendar: Option<String>,
    pub entered: String,
}

/// A year next to the one that is looked at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ViewStep {
    pub at: ViewAt,
    /// Without the word "year".
    pub short: String,
}

/// How a view of the world at a date is named, and where it goes from there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ViewDate {
    pub at: ViewAt,
    /// "at the end of year 1012", "on year 1012 day 40".
    pub words: String,
    pub short: String,
    pub before: Option<ViewStep>,
    pub after: Option<ViewStep>,
}

/// Whether something is there at the moment that is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Presence {
    // The first of several that count together decides.
    NotYet,
    Over,
    /// Its dates leave it open, or can't be read.
    Perhaps,
    There,
}

impl Presence {
    pub(crate) fn is_shown(self) -> bool {
        matches!(self, Self::Perhaps | Self::There)
    }
}

/// An entry at the moment that is looked at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Then {
    pub presence: Presence,
    /// The date as typed: from when, if it isn't there yet; until when, if it is over. Empty if it is there.
    pub words: String,
}

/// Whether something with these dates (see `dates::whole`) is there at the second `at`.
pub(crate) fn presence(calendars: &Calendars, dates: &Map<String, Value>, at: i64) -> Presence {
    // Without a calendar, from an import, it has bounds only.
    let of = |end| calendars.meant(dates, end).or_else(|| bounds(dates, end));
    let (from, to) = (
        of("from").unwrap_or(OPEN_START),
        of("to").unwrap_or(OPEN_END),
    );
    let backwards = from.0 > to.1;
    // What lasts only a moment is there at that moment.
    let over = to.1 <= at && from.0 != at;
    let sure = from.1 <= at && (to.0 > at || from.0 == at);
    match () {
        () if backwards => Presence::Perhaps,
        () if from.0 > at => Presence::NotYet,
        () if over => Presence::Over,
        () if sure && unread(dates).is_empty() => Presence::There,
        () => Presence::Perhaps,
    }
}

/// `dates` without the ends that lie after `at`.
pub(crate) fn known(
    calendars: &Calendars,
    dates: &Map<String, Value>,
    at: i64,
) -> Map<String, Value> {
    let mut dates = dates.clone();
    for end in ["from", "to"] {
        let of = calendars.meant(&dates, end).or_else(|| bounds(&dates, end));
        if of.is_some_and(|(lo, _)| lo > at) {
            dates.remove(end);
        }
    }
    dates
}

fn short(words: &str) -> String {
    words.strip_prefix("year ").unwrap_or(words).into()
}

/// Puts everything back, whatever happened meanwhile.
struct Looking<'a>(&'a Universe, Option<i64>);

impl Drop for Looking<'_> {
    fn drop(&mut self) {
        self.0.at.set(self.1);
        if self.1.is_none() {
            let _ = self.0.conn.pragma_update(None, "query_only", "OFF");
        }
    }
}

impl Universe {
    /// Runs `read` as of a date; without one, as things are for all of time. Nothing can be written meanwhile.
    pub fn as_of<T>(
        &self,
        at: Option<&ViewAt>,
        read: impl FnOnce(&Universe) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        let Some(at) = at else { return read(self) };
        let (_, moment) = self.moment(at)?;
        self.conn.pragma_update(None, "query_only", "ON")?;
        let _looking = Looking(self, self.at.replace(Some(moment.hi)));
        read(self)
    }

    /// The words for a view at a date, and the years around it. Refuses what isn't one date.
    pub fn view_date(&self, at: &ViewAt) -> Result<ViewDate, CoreError> {
        let (calendar, moment) = self.moment(at)?;
        let step = |year: Option<(i64, i64)>| {
            let (lo, hi) = year?;
            let entered = calendar.written_span(lo, hi)?;
            let at = ViewAt {
                calendar: at.calendar.clone(),
                entered,
            };
            // Only where it leads back to itself: the words are read again.
            let read = self.moment(&at).ok()?.1;
            ((read.lo, read.hi) == (lo, hi)).then(|| ViewStep {
                short: short(&at.entered),
                at,
            })
        };
        let year = calendar.year_at(moment.hi);
        let on = if moment.lo == moment.hi {
            "on"
        } else {
            "at the end of"
        };
        Ok(ViewDate {
            at: at.clone(),
            words: format!("{on} {}", moment.understood),
            short: short(&moment.understood),
            before: step(year.and_then(|(lo, _)| calendar.year_at(lo.checked_sub(1)?))),
            after: step(year.and_then(|(_, hi)| calendar.year_at(hi.checked_add(1)?))),
        })
    }

    /// The same for a date as it is stored somewhere, in its own calendar.
    pub fn view_date_of(&self, place: &DatePlace) -> Result<ViewDate, CoreError> {
        let dates = self.dates_at(place)?;
        let calendar = dates.get(&place.end).and_then(|d| d.get("calendar"));
        self.view_date(&ViewAt {
            calendar: calendar.and_then(Value::as_str).map(String::from),
            entered: entered(&dates, &place.end).into(),
        })
    }

    /// The date read, and the calendar that counts its years.
    fn moment(&self, at: &ViewAt) -> Result<(Counted, Reading), CoreError> {
        let calendars = self.calendars()?;
        let refused = |why: String| Err(CoreError::Refused(why));
        let Some(calendar) = calendars.usable(at.calendar.as_deref()) else {
            return refused("The calendar of this date can't be used.".into());
        };
        let read = match calendar.read(&at.entered) {
            Ok(read) => read,
            Err(refusal) => return refused(refusal.message),
        };
        if !read.one || read.hi == i64::MAX || read.hi == i64::MIN {
            return refused("Choose one date, such as a year.".into());
        }
        let counted = match calendar {
            Calendar::Counted(counted) => (**counted).clone(),
            Calendar::Names(_) => (*calendars.main).clone(),
        };
        Ok((counted, read))
    }

    /// The ids (a JSON array) of the live entries that are there at the moment that is looked at, at least perhaps.
    /// `None` if all of time is shown.
    pub(crate) fn ids_then(&self, timeline: &str) -> Result<Option<String>, CoreError> {
        let Some(at) = self.at.get() else {
            return Ok(None);
        };
        let there = self.there(timeline, LIVE, "", at)?;
        Ok(Some(json!(there.keys().collect::<Vec<_>>()).to_string()))
    }

    /// Of a list, what is there at the moment that is looked at. All of it if all of time is shown.
    pub(crate) fn keep_then<T>(
        &self,
        timeline: &str,
        list: &mut Vec<T>,
        summary: impl Fn(&mut T) -> &mut EntrySummary,
    ) -> Result<(), CoreError> {
        let Some(at) = self.at.get() else {
            return Ok(());
        };
        let ids: Vec<_> = list.iter_mut().map(|e| summary(e).id.clone()).collect();
        let there = self.there(timeline, BY_IDS, &json!(ids).to_string(), at)?;
        list.retain_mut(|e| {
            let entry = summary(e);
            let then = there.get(&entry.id);
            entry.perhaps = then == Some(&Presence::Perhaps);
            then.is_some()
        });
        Ok(())
    }

    /// The entries `filter` finds (see `resolved`) that are there, or perhaps are.
    fn there(
        &self,
        timeline: &str,
        filter: &str,
        ids: &str,
        at: i64,
    ) -> Result<HashMap<String, Presence>, CoreError> {
        let calendars = self.calendars()?;
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT x.entity_id, x.dates_meta, x.exists_from_lo, x.exists_from_hi, x.exists_to_lo, x.exists_to_hi
             FROM ({}) x WHERE :ids = :ids",
            resolved(Fact::Entity, filter)
        ))?;
        let mut rows = stmt.query(named_params! {":tl": timeline, ":ids": ids})?;
        let mut found = HashMap::new();
        while let Some(r) = rows.next()? {
            let (from, to) = ((r.get(2)?, r.get(3)?), (r.get(4)?, r.get(5)?));
            let dates = whole(&r.get::<_, String>(1)?, from, to);
            let there = presence(&calendars, &dates, at);
            if there.is_shown() {
                found.insert(r.get(0)?, there);
            }
        }
        Ok(found)
    }

    /// Makes the page of an entry that of the second `at`: whether it is there, and no date that comes later.
    pub(crate) fn leave_out_later(
        &self,
        entry: &mut Entry,
        dates: &mut Map<String, Value>,
        at: i64,
    ) -> Result<(), CoreError> {
        let calendars = self.calendars()?;
        let there = presence(&calendars, dates, at);
        let words = match there {
            Presence::NotYet => entered(dates, "from"),
            Presence::Over => entered(dates, "to"),
            _ => "",
        };
        entry.then = Some(Then {
            presence: there,
            words: words.into(),
        });
        *dates = known(&calendars, dates, at);
        let mut meta = object(&entry.dates_meta);
        meta.retain(|end, _| !["from", "to"].contains(&end.as_str()) || dates.contains_key(end));
        entry.dates_meta = Value::Object(meta).to_string();
        let mut values = object(&entry.attributes);
        for f in self.effective_fields(&entry.type_id)? {
            if f.kind != FieldKind::Date {
                continue;
            }
            let later = match values.get_mut(&f.key) {
                Some(Value::Object(dates)) => {
                    *dates = known(&calendars, dates, at);
                    !["from", "to"].iter().any(|end| dates.contains_key(*end))
                }
                // As older versions kept it.
                Some(Value::String(text)) => {
                    let read = calendars.understood(None, text);
                    read.is_some_and(|((lo, _), _)| lo > at)
                }
                _ => false,
            };
            if later {
                values.remove(&f.key);
            }
        }
        entry.attributes = Value::Object(values).to_string();
        Ok(())
    }
}
