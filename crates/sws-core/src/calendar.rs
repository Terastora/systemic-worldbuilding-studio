//! Calendars (#25, ADR-0006). A calendar is data: this file checks it and turns its dates into seconds and
//! back, in whole numbers only. `read` understands what an author types, `write` words a date.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::CoreError;

mod read;
mod write;
use read::{Known, Meaning};
pub use read::{Reading, Refusal};
use write::Label;

const MONTHS: usize = 100;
const YEAR_DAYS: i64 = 100_000;
const DAY_SECONDS: u64 = 10_000_000;
const ERAS: usize = 200;
/// Years until all leap rules repeat: the table of year starts has one line for each.
const CYCLE: u32 = 10_000;
const LEAPS: usize = 100;
const NAMES: usize = 1_000;
/// Two dates with the longest names and a "to" between them must fit into what is read (`read::CHARACTERS`).
const NAME: usize = 40;
const SHORT: usize = 20;
/// Names a month had before.
const FORMER: usize = 20;

/// A calendar as it is stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Definition {
    Counted(Box<Rules>),
    /// Only names ("the reign of Aldric I"), nothing to count.
    Names {
        names: Vec<Named>,
    },
}

/// A calendar that counts. The years here are its own plain count, with a year 0; eras number them for the author.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Rules {
    pub day: Day,
    /// None at all: a plain count of years and days.
    #[serde(default)]
    pub months: Vec<Month>,
    /// The days of a year, if there are no months.
    #[serde(default)]
    pub days: u32,
    #[serde(default)]
    pub leap: Vec<Leap>,
    /// In the order in which they begin. A year without an era is one of the first.
    #[serde(default)]
    pub eras: Vec<Era>,
    /// The era that counts backwards before the first.
    #[serde(default)]
    pub before: Option<Naming>,
    #[serde(default)]
    pub week: Vec<String>,
    #[serde(default)]
    pub place: Place,
    #[serde(default)]
    pub writing: Writing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Day {
    pub hours: u32,
    /// In an hour.
    pub minutes: u32,
    /// In the day. Usually hours × minutes × 60.
    pub seconds: u32,
}

impl Default for Day {
    fn default() -> Self {
        Self {
            hours: 24,
            minutes: 60,
            seconds: 86_400,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Month {
    pub name: String,
    #[serde(default)]
    pub short: String,
    pub days: u32,
    /// Feast days that belong to no month. It has no number, and is written without a day if it has only one.
    #[serde(default)]
    pub outside: bool,
    /// Names it had before, which are still read.
    #[serde(default)]
    pub former: Vec<String>,
}

/// "This month gets so many days more (or fewer) in these years of every so many." All that match add up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Leap {
    pub every: u32,
    /// From 1 to `every`: "every 4 years" is year 4 of 4.
    pub years: Vec<u32>,
    /// Its place in the list; 0 if there are no months.
    pub month: usize,
    pub days: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Naming {
    pub name: String,
    pub short: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Era {
    pub name: String,
    pub short: String,
    /// In the middle of a year, the first year is the rest of it.
    pub begins: DayOf,
    /// The number of its first year: 1 or 0.
    pub first: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DayOf {
    pub year: i64,
    /// Its place in the list; 0 if there are no months.
    pub month: usize,
    pub day: u32,
}

/// Which second a day begins at. That is what puts two calendars beside each other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub on: DayOf,
    pub at: i64,
    /// Which day of the week it is, by its place in the list.
    #[serde(default)]
    pub weekday: usize,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            on: DayOf {
                year: 0,
                month: 0,
                day: 1,
            },
            at: 0,
            weekday: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Writing {
    pub order: Order,
    pub day: bool,
    /// The months' short names, where they have one.
    pub short: bool,
    /// The era of a year. One that isn't the first is always written: without it the year would be another.
    pub era: bool,
}

impl Default for Writing {
    fn default() -> Self {
        Self {
            order: Order::DayMonthYear,
            day: true,
            short: false,
            era: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    DayMonthYear,
    MonthDayYear,
    YearMonthDay,
    /// "412-11-03"
    Numbers,
}

/// One name of a calendar that has only names.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    #[serde(default)]
    pub from: Option<NamedEnd>,
    #[serde(default)]
    pub to: Option<NamedEnd>,
}

/// A date of another calendar, as dates are stored everywhere.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NamedEnd {
    pub calendar: String,
    pub entered: String,
    pub lo: i64,
    pub hi: i64,
}

impl Rules {
    /// Years and days only; year 0 begins at second 0.
    pub fn plain_count(year_days: u32) -> Rules {
        Rules {
            days: year_days,
            ..Rules::default()
        }
    }
}

/// How much of a date is meant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unit {
    Year,
    Month,
    Day,
    Minute,
}

/// A second, and the unit around it that is meant. For a whole year, month and day are any that lie in it
/// and in the era that is meant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Date {
    pub year: i64,
    pub month: usize,
    pub day: u32,
    /// Of the day.
    pub second: u32,
    pub unit: Unit,
}

impl Date {
    pub fn day(year: i64, month: usize, day: u32) -> Date {
        Date {
            year,
            month,
            day,
            second: 0,
            unit: Unit::Day,
        }
    }

    pub fn to(self, unit: Unit) -> Date {
        Date { unit, ..self }
    }
}

/// A calendar that was checked and can be used.
#[derive(Debug, Clone)]
pub enum Calendar {
    Counted(Box<Counted>),
    Names(Vec<Named>),
}

impl Calendar {
    pub fn new(definition: Definition) -> Result<Calendar, CoreError> {
        match definition {
            Definition::Counted(rules) => Ok(Self::Counted(Box::new(Counted::new(*rules)?))),
            Definition::Names { names } => {
                check_names(&names)?;
                Ok(Self::Names(names))
            }
        }
    }

    pub fn read(&self, text: &str) -> Result<Reading, Refusal> {
        match self {
            Self::Counted(c) => c.read(text),
            Self::Names(names) => read::read_name(names, text),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Counted {
    rules: Rules,
    /// Days from the start of a cycle of leap years to each of its years, and to its end.
    starts: Vec<i64>,
    /// The second at which year 0 begins, which can lie beyond what is stored.
    zero: i128,
    /// The second at which each era begins.
    begins: Vec<i64>,
    known: Known,
}

impl Counted {
    pub fn new(mut rules: Rules) -> Result<Counted, CoreError> {
        check_day(&rules.day)?;
        if rules.months.len() > MONTHS {
            return no(format!("A calendar can have up to {MONTHS} months."));
        }
        if rules.eras.len() > ERAS {
            return no(format!("A calendar can have up to {ERAS} eras."));
        }
        if rules.week.len() > MONTHS {
            return no(format!("A week can have up to {MONTHS} days."));
        }
        for name in &rules.week {
            check_name(name, NAME, "Every day of the week needs a name.")?;
        }
        if rules.place.weekday >= rules.week.len().max(1) {
            return no("The day of the week that places the week in time isn't in it.");
        }
        let known = known(&rules)?;
        let cycle = check_leaps(&mut rules)?;
        let mut c = Counted {
            starts: vec![0],
            zero: 0,
            begins: vec![],
            known,
            rules,
        };
        for year in 1..=i64::from(cycle) {
            let lengths = c.lengths(year);
            if let Some(m) = lengths.iter().position(|days| *days < 0) {
                let month = c.rules.months.get(m).map(|m| format!("“{}”", m.name));
                let what = month.unwrap_or("The year".into());
                return no(format!(
                    "{what} would have fewer than no days in year {year}."
                ));
            }
            match lengths.iter().sum::<i64>() {
                0 => return no(format!("Year {year} would have no days.")),
                days if days > YEAR_DAYS => {
                    return no(format!("A year can have up to {YEAR_DAYS} days."));
                }
                _ => {}
            }
        }
        for year in 0..i64::from(cycle) {
            let days: i64 = c.lengths(year).iter().sum();
            c.starts.push(c.starts[year as usize] + days);
        }
        let place = &c.rules.place;
        let Some(day) = c.day_number(&place.on) else {
            return no("The day that places this calendar in time isn't in it.");
        };
        c.zero = i128::from(place.at) - day * i128::from(c.day_seconds());
        for era in &c.rules.eras {
            let DayOf { year, month, day } = era.begins;
            let Some(at) = c.tick(&Date::day(year, month, day)) else {
                return no(format!(
                    "“{}” begins on a day that isn't in this calendar.",
                    era.short
                ));
            };
            if c.begins.last().is_some_and(|last| *last >= at) {
                let last = &c.rules.eras[c.begins.len() - 1].short;
                return no(format!("“{}” must begin after “{last}”.", era.short));
            }
            c.begins.push(at);
        }
        Ok(c)
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    pub fn day_seconds(&self) -> i64 {
        self.rules.day.seconds.into()
    }

    fn minute_seconds(&self) -> i64 {
        self.day_seconds() / i64::from(self.rules.day.hours * self.rules.day.minutes)
    }

    /// The days of each month in a year; of the year itself, if there are no months.
    pub fn lengths(&self, year: i64) -> Vec<i64> {
        let months = self.rules.months.iter();
        let mut lengths: Vec<i64> = months.map(|m| m.days.into()).collect();
        if lengths.is_empty() {
            lengths.push(self.rules.days.into());
        }
        for l in &self.rules.leap {
            let of_cycle = match year.rem_euclid(l.every.into()) as u32 {
                0 => l.every,
                year => year,
            };
            if l.years.binary_search(&of_cycle).is_ok() {
                lengths[l.month] += i64::from(l.days);
            }
        }
        lengths
    }

    /// Days from the start of year 0 to the start of another.
    fn year_start(&self, year: i64) -> i128 {
        let cycle = self.starts.len() as i64 - 1;
        i128::from(year.div_euclid(cycle)) * i128::from(self.starts[cycle as usize])
            + i128::from(self.starts[year.rem_euclid(cycle) as usize])
    }

    /// The same for the start of a month, also of one that has no days in that year.
    fn month_start(&self, year: i64, month: usize) -> i128 {
        self.year_start(year) + i128::from(self.lengths(year)[..month].iter().sum::<i64>())
    }

    /// The same for a day, if there is such a day.
    fn day_number(&self, d: &DayOf) -> Option<i128> {
        let length = *self.lengths(d.year).get(d.month)?;
        (1..=length)
            .contains(&d.day.into())
            .then(|| self.month_start(d.year, d.month) + i128::from(d.day) - 1)
    }

    /// The first second of a day, if it can be stored: the ends of the numbers mean "open".
    fn second_of(&self, day_number: i128) -> Option<i64> {
        storable(self.zero + day_number * i128::from(self.day_seconds()))
    }

    /// The second a date stands for; `None` if there is no such date or it is too far away.
    pub fn tick(&self, date: &Date) -> Option<i64> {
        let day = self.day_number(&DayOf {
            year: date.year,
            month: date.month,
            day: date.day,
        })?;
        let fits = i64::from(date.second) < self.day_seconds();
        let start = self.zero + day * i128::from(self.day_seconds());
        fits.then(|| storable(start + i128::from(date.second)))?
    }

    /// The day a second lies in; `None` for the two that mean "open".
    pub fn date_at(&self, tick: i64) -> Option<Date> {
        let since = i128::from(storable(tick.into())?) - self.zero;
        let length = i128::from(self.day_seconds());
        let cycle = self.starts.len() - 1;
        let days = since.div_euclid(length);
        let all = i128::from(self.starts[cycle]);
        let mut rest = days.rem_euclid(all) as i64;
        let of_cycle = self.starts.partition_point(|start| *start <= rest) - 1;
        rest -= self.starts[of_cycle];
        let year = days.div_euclid(all) * cycle as i128 + of_cycle as i128;
        let year = i64::try_from(year).ok()?;
        for (month, days) in self.lengths(year).into_iter().enumerate() {
            if rest < days {
                return Some(Date {
                    second: since.rem_euclid(length) as u32,
                    ..Date::day(year, month, rest as u32 + 1)
                });
            }
            rest -= days;
        }
        None
    }

    /// The first and the last second of the whole unit, whatever era they are in.
    fn whole(&self, date: &Date) -> Option<(i64, i64)> {
        let days = |from: i128, to: i128| Some((self.second_of(from)?, self.second_of(to)? - 1));
        let tick = self.tick(date)?;
        let second = i64::from(date.second);
        let year = days(
            self.year_start(date.year),
            self.year_start(date.year.checked_add(1)?),
        );
        match date.unit {
            Unit::Year => year,
            Unit::Month => {
                let start = self.month_start(date.year, date.month);
                let length = self.lengths(date.year)[date.month];
                days(start, start + i128::from(length))
            }
            Unit::Day | Unit::Minute => {
                let length = match date.unit {
                    Unit::Day => self.day_seconds(),
                    _ => self.minute_seconds(),
                };
                let start = storable(i128::from(tick) - i128::from(second % length))?;
                Some((start, storable(i128::from(start) + i128::from(length) - 1)?))
            }
        }
    }

    /// The earliest and the latest second of a date. A year or month in which an era begins ends there, or
    /// starts there, by the era its day lies in.
    pub fn extent(&self, date: &Date) -> Option<(i64, i64)> {
        let (lo, hi) = self.whole(date)?;
        let next = self.eras_begun(self.tick(date)?);
        let from = next.checked_sub(1).map_or(lo, |era| self.begins[era]);
        let to = self.begins.get(next).map_or(hi, |begin| begin - 1);
        Some((lo.max(from), hi.min(to)))
    }

    /// How many eras have begun by then.
    fn eras_begun(&self, tick: i64) -> usize {
        self.begins.partition_point(|begin| *begin <= tick)
    }

    /// The first and the last day of another calendar that a date touches.
    pub fn convert(&self, date: &Date, to: &Counted) -> Option<(Date, Date)> {
        let (lo, hi) = self.extent(date)?;
        Some((to.date_at(lo)?, to.date_at(hi)?))
    }

    // For calculations and drawing, which go by days: the time of day doesn't count.

    fn day_at(&self, tick: i64) -> i128 {
        (i128::from(tick) - self.zero).div_euclid(self.day_seconds().into())
    }

    /// Days from one second to another, negative if `to` is the earlier one.
    pub(crate) fn days_between(&self, from: i64, to: i64) -> i128 {
        self.day_at(to) - self.day_at(from)
    }

    /// The same in whole years.
    pub(crate) fn years_between(&self, from: i64, to: i64) -> Option<i64> {
        if self.days_between(from, to) < 0 {
            return Some(-self.years_between(to, from)?);
        }
        let (from, to) = (self.date_at(from)?, self.date_at(to)?);
        let not_yet = (to.month, to.day) < (from.month, from.day);
        Some(to.year - from.year - i64::from(not_yet))
    }

    pub(crate) fn day_start(&self, tick: i64) -> i64 {
        self.second_of(self.day_at(tick)).unwrap_or(tick)
    }

    /// The first and the last second of a year.
    pub(crate) fn year_range(&self, year: i64) -> Option<(i64, i64)> {
        let end = self.second_of(self.year_start(year.checked_add(1)?))?;
        Some((self.second_of(self.year_start(year))?, end - 1))
    }

    /// The same of the year a second lies in.
    pub(crate) fn year_at(&self, tick: i64) -> Option<(i64, i64)> {
        self.year_range(self.date_at(tick)?.year)
    }

    /// The year and how much of it has gone by on that day, and the year as it is written. Rounded: for drawing only.
    pub(crate) fn place(&self, tick: i64) -> Option<(f64, String)> {
        let date = self.date_at(tick)?;
        let start = self.year_start(date.year);
        let gone = (self.day_at(tick) - start) as f64;
        let days = (self.year_start(date.year + 1) - start) as f64;
        let label = self.label(&date, self.rules.writing.era)?;
        Some((date.year as f64 + gone / days, label.text()))
    }

    /// From one second to another: "year 412" if that is all of it, "year 412 day 3" for one day.
    pub(crate) fn written_span(&self, lo: i64, hi: i64) -> Option<String> {
        let (a, b) = (self.date_at(lo)?, self.date_at(hi)?);
        if lo == hi {
            let day = self.day_start(lo) == lo;
            return self.written(&a.to(if day { Unit::Day } else { Unit::Minute }));
        }
        let mut whole = [Unit::Year, Unit::Month].into_iter().map(|unit| a.to(unit));
        match whole.find(|unit| self.extent(unit) == Some((lo, hi))) {
            Some(unit) => self.written(&unit),
            None => self.written_range(&a, &b),
        }
    }

    /// The name of its day of the week, if the calendar has weeks.
    pub fn weekday(&self, date: &Date) -> Option<&str> {
        let place = &self.rules.place;
        let day = |year, month, day| self.day_number(&DayOf { year, month, day });
        let since = day(date.year, date.month, date.day)? - self.day_number(&place.on)?;
        let week = self.rules.week.len() as i128;
        let index = (since + place.weekday as i128).checked_rem_euclid(week)?;
        Some(&self.rules.week[index as usize])
    }
}

fn storable(tick: i128) -> Option<i64> {
    let tick = i64::try_from(tick).ok()?;
    (tick != i64::MIN && tick != i64::MAX).then_some(tick)
}

fn no<T>(why: impl Into<String>) -> Result<T, CoreError> {
    Err(CoreError::Refused(why.into()))
}

fn check_day(day: &Day) -> Result<(), CoreError> {
    let minutes = u64::from(day.hours) * u64::from(day.minutes);
    let seconds = u64::from(day.seconds);
    if minutes == 0 {
        return no("A day needs at least one hour, and an hour at least one minute.");
    }
    if seconds.max(minutes) > DAY_SECONDS {
        return no(format!("A day can have up to {DAY_SECONDS} seconds."));
    }
    if seconds == 0 || seconds % minutes != 0 {
        let most = DAY_SECONDS / minutes;
        let nearest = ((seconds + minutes / 2) / minutes).clamp(1, most) * minutes;
        return no(format!(
            "A day of {} × {} minutes can't have {seconds} seconds: every minute needs the same whole number of them. The nearest is {nearest}.",
            day.hours, day.minutes
        ));
    }
    Ok(())
}

/// Sorts the rules' years, and gives the years until all rules repeat.
fn check_leaps(rules: &mut Rules) -> Result<u32, CoreError> {
    if rules.leap.len() > LEAPS {
        return no(format!("A calendar can have up to {LEAPS} leap rules."));
    }
    let days = rules.months.iter().map(|m| m.days).chain([rules.days]);
    let changes = rules.leap.iter().map(|l| l.days.unsigned_abs());
    if days.chain(changes).any(|d| i64::from(d) > YEAR_DAYS) {
        return no(format!("A year can have up to {YEAR_DAYS} days."));
    }
    let mut cycle = 1;
    for l in &mut rules.leap {
        if l.every == 0 {
            return no("A leap rule must repeat every year or every few years, not every 0.");
        }
        if l.month >= rules.months.len().max(1) {
            return no("A leap rule names a month that isn't there.");
        }
        if l.years.iter().any(|y| !(1..=l.every).contains(y)) {
            return no(format!(
                "A leap rule that repeats every {0} years can only name the years 1 to {0} of them.",
                l.every
            ));
        }
        l.years.sort_unstable();
        l.years.dedup();
        let (mut a, mut b) = (cycle, l.every);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        cycle = match (cycle / a).checked_mul(l.every) {
            Some(all @ 1..=CYCLE) => all,
            _ => {
                return no(format!(
                    "The leap rules together must repeat within {CYCLE} years."
                ));
            }
        };
    }
    Ok(cycle)
}

/// Every name that dates can have. No two may look alike, or what the app writes would be read as another date.
fn known(rules: &Rules) -> Result<Known, CoreError> {
    let mut names = Vec::new();
    for (i, m) in rules.months.iter().enumerate() {
        names.push((m.name.as_str(), Meaning::Month(i), NAME));
        if !m.short.is_empty() {
            names.push((&m.short, Meaning::Month(i), SHORT));
        }
    }
    for (i, e) in rules.eras.iter().enumerate() {
        if e.first > 1 {
            return no(format!("The first year of “{}” can be 1 or 0.", e.short));
        }
        names.push((&e.name, Meaning::Era(Some(i)), NAME));
        names.push((&e.short, Meaning::Era(Some(i)), SHORT));
    }
    if let Some(b) = &rules.before {
        if rules.eras.is_empty() {
            return no("Years can only count backwards before an era. Add the era first.");
        }
        names.push((&b.name, Meaning::Era(None), NAME));
        names.push((&b.short, Meaning::Era(None), SHORT));
    }
    let mut by_key: HashMap<String, (Meaning, &str)> = HashMap::new();
    for (name, meaning, limit) in &names {
        check_name(name, *limit, "Every month and era needs a name.")?;
        if !read::has_own_word(name) {
            return no(format!(
                "“{name}” can't be a name here: in a date it would be read as something else."
            ));
        }
        let before = by_key.insert(read::key(name), (*meaning, name));
        if before.is_some_and(|(other, _)| other != *meaning) {
            return no(format!(
                "Two things in this calendar are called “{name}”. Every month and era needs a name of its own."
            ));
        }
    }
    let mut formers: BTreeMap<String, (&str, Vec<usize>)> = BTreeMap::new();
    for (i, m) in rules.months.iter().enumerate() {
        if m.former.len() > FORMER {
            return no(format!("A month can have up to {FORMER} former names."));
        }
        for former in &m.former {
            check_name(former, NAME, "A former name can't be empty.")?;
            // What means something else by now no longer means this month.
            let key = read::key(former);
            if read::has_own_word(former) && !by_key.contains_key(&key) {
                formers.entry(key).or_insert((former, vec![])).1.push(i);
            }
        }
    }
    fn former<'a>((name, months): &(&'a str, Vec<usize>)) -> (Meaning, &'a str) {
        (Meaning::Month(months[0]), name)
    }
    let now = names.iter().map(|n| (n.1, n.0));
    for (meaning, name) in now.chain(formers.values().map(former)) {
        for (key, without) in read::within(name) {
            let other = by_key.get(&key).copied();
            let Some((of, other)) = other.or_else(|| formers.get(&key).map(former)) else {
                continue;
            };
            let same = of == meaning && without.iter().all(|w| read::is_small(w));
            // What is typed as "before the Founding 412" is asked about where it is read.
            let backwards = (meaning, of) == (Meaning::Era(None), Meaning::Era(Some(0)))
                && matches!(&without[..], [w, rest @ ..] if w == "before" && rest.iter().all(|w| read::is_small(w)));
            if !(same || backwards) {
                return no(look_alike(name, other));
            }
        }
    }
    let mut known = Known::default();
    for (name, months) in formers.values() {
        // One that several months had means none of them.
        if let [first, rest @ ..] = &months[..]
            && rest.iter().all(|m| m == first)
        {
            known.add(name, Meaning::Month(*first));
        }
    }
    for (name, meaning, _) in names {
        known.add(name, meaning);
    }
    Ok(known)
}

fn look_alike(name: &str, other: &str) -> String {
    format!(
        "“{name}” can't be told from “{other}” in a date. Change one of them, also if it is a former name."
    )
}

fn check_name(name: &str, limit: usize, missing: &str) -> Result<(), CoreError> {
    if name.trim().is_empty() {
        return no(missing);
    }
    if name.chars().count() > limit {
        let sort = if limit == SHORT { "short name" } else { "name" };
        return no(format!("A {sort} can have up to {limit} characters."));
    }
    if name.trim() != name {
        return no(format!("“{name}” can't begin or end with a space."));
    }
    let letters: Vec<char> = name.chars().collect();
    let invisible = |i: usize| match letters[i] {
        // Some scripts need them between two letters.
        '\u{200c}' | '\u{200d}' => {
            let letter = |i: usize| letters.get(i).is_some_and(|c| read::is_visible_letter(*c));
            i == 0 || !letter(i - 1) || !letter(i + 1)
        }
        '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' => true,
        '\u{2060}' | '\u{2066}'..='\u{2069}' | '\u{feff}' => true,
        c => c.is_control(),
    };
    if (0..letters.len()).any(invisible) {
        return no("A name can't have line breaks or invisible signs.");
    }
    Ok(())
}

fn check_names(names: &[Named]) -> Result<(), CoreError> {
    if names.len() > NAMES {
        return no(format!("A calendar can have up to {NAMES} names."));
    }
    let mut seen = HashMap::new();
    for n in names {
        let name = &n.name;
        check_name(name, read::CHARACTERS, "Every name needs some text.")?;
        if read::name_key(name).is_empty() {
            return no("Every name needs some text.");
        }
        if seen.insert(read::name_key(name), ()).is_some() {
            return no(format!("Two names here are “{name}”. Each needs its own."));
        }
        let (lo, hi) = n.bounds();
        if lo > hi || [&n.from, &n.to].into_iter().flatten().any(|e| e.lo > e.hi) {
            return no(format!("“{name}” would end before it begins."));
        }
    }
    Ok(())
}

impl Named {
    /// From the earliest it can begin to the latest it can end.
    fn bounds(&self) -> (i64, i64) {
        (
            self.from.as_ref().map_or(i64::MIN, |e| e.lo),
            self.to.as_ref().map_or(i64::MAX, |e| e.hi),
        )
    }
}

#[cfg(test)]
mod tests;
