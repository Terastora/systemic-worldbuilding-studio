//! A date in the calendar's own writing. What is written here, `read` understands as the same date.

use super::*;

/// The number of a year and the short name of its era, which is empty where it isn't written.
pub(super) struct Label {
    pub number: String,
    pub era: String,
}

impl Label {
    pub fn text(&self) -> String {
        match self.era.is_empty() {
            true => self.number.clone(),
            false => format!("{} {}", self.number, self.era),
        }
    }

    /// For the middle of a sentence, where a number alone doesn't say that it is a year.
    pub fn as_year(&self) -> String {
        match self.era.is_empty() {
            true => format!("year {}", self.number),
            false => self.text(),
        }
    }
}

impl Counted {
    /// `None` if there is no such date, or it is too far away.
    pub fn written(&self, date: &Date) -> Option<String> {
        let date = &self.shown(date);
        Some(self.text(date, &self.label(date, self.rules.writing.era)?))
    }

    /// The whole date, whatever the calendar's writing leaves out: for what was understood and what is offered.
    pub(super) fn full(&self, date: &Date) -> Option<String> {
        Some(self.text(date, &self.label(date, true)?))
    }

    /// As much of it as the calendar's writing has.
    fn shown(&self, date: &Date) -> Date {
        match self.rules.writing.day {
            true => *date,
            false => date.to(date.unit.min(Unit::Month)),
        }
    }

    /// From one date to another: "8 to 9 Thaw 412 AF". One date, if both are written alike.
    pub fn written_range(&self, a: &Date, b: &Date) -> Option<String> {
        self.range_text(&self.shown(a), &self.shown(b), self.rules.writing.era)
    }

    pub(super) fn range_text(&self, a: &Date, b: &Date, era: bool) -> Option<String> {
        let (of_a, of_b) = (self.numbered(a)?.1, self.numbered(b)?.1);
        // "5 to 2 NE" would be read as two years of the later era.
        let era = era || of_a != of_b;
        let label = |date: &Date| {
            let mut label = self.label(date, era)?;
            // Beside a day, "Frostfall 12" would be read as the 12th.
            let beside_day = a.unit != b.unit || date.unit >= Unit::Day;
            let number_alone = !self.day_shown(date) && label.era.is_empty();
            let small = label.number.parse().is_ok_and(|n| self.could_be_day(n));
            if beside_day && number_alone && small && !self.rules.months.is_empty() {
                label.number = label.as_year();
            }
            Some(label)
        };
        let (label, last) = (label(a)?, label(b)?);
        let (first, last) = (self.text(a, &label), self.text(b, &last));
        if first == last {
            return Some(last);
        }
        let mut short = None;
        if of_a == of_b && a.unit == b.unit && !self.rules.months.is_empty() {
            let days = a.unit == Unit::Day && a.month == b.month && self.day_shown(a);
            short = match (a.unit, self.rules.writing.order) {
                (Unit::Year, _) => Some(label.number),
                (Unit::Day, Order::DayMonthYear) if a.year == b.year && days => {
                    Some(a.day.to_string())
                }
                (Unit::Day | Unit::Month, Order::DayMonthYear) if a.year == b.year => {
                    Some(self.day_and_month(a))
                }
                _ => None,
            };
        }
        Some(format!("{} to {last}", short.unwrap_or(first)))
    }

    /// The number of its year and the era: `None` before the first one, or without eras.
    pub(super) fn numbered(&self, date: &Date) -> Option<(i128, Option<usize>)> {
        let tick = self.tick(date)?;
        let year = i128::from(date.year);
        let Some(first) = self.rules.eras.first() else {
            return Some((year, None));
        };
        let begun = self.eras_begun(tick);
        Some(match begun.checked_sub(1) {
            Some(i) => {
                let era = &self.rules.eras[i];
                let since = year - i128::from(era.begins.year);
                (since + i128::from(era.first), Some(i))
            }
            None => {
                let until = i128::from(first.begins.year) - year;
                (until + i128::from(self.begins_within_year()), None)
            }
        })
    }

    /// Whether the first era begins in the middle of a year: the part before it is the year 1 before the era.
    pub(super) fn begins_within_year(&self) -> bool {
        let begins = &self.rules.eras[0].begins;
        self.day_number(begins) != Some(self.year_start(begins.year))
    }

    pub(super) fn label(&self, date: &Date, era: bool) -> Option<Label> {
        let (number, of) = self.numbered(date)?;
        Some(self.label_of(number, of, era))
    }

    pub(super) fn label_of(&self, number: i128, of: Option<usize>, era: bool) -> Label {
        let (number, name) = match (of, &self.rules.before) {
            _ if self.rules.eras.is_empty() => (number, ""),
            (Some(0), _) if !era => (number, ""),
            (Some(i), _) => (number, self.rules.eras[i].short.as_str()),
            (None, Some(before)) => (number, before.short.as_str()),
            (None, None) => (-number, ""),
        };
        Label {
            number: number.to_string(),
            era: name.into(),
        }
    }

    pub(super) fn text(&self, date: &Date, year: &Label) -> String {
        let (writing, unit) = (&self.rules.writing, date.unit);
        if self.rules.months.is_empty() {
            let mut text = format!("year {}", year.text());
            if unit >= Unit::Day {
                text += &format!(" day {}", date.day);
            }
            return text + &self.time(date, unit);
        }
        if unit == Unit::Year {
            return year.text();
        }
        let (month, day_and_month) = (self.month_name(date.month), self.day_and_month(date));
        let year_text = year.text();
        let text = match (writing.order, self.day_shown(date)) {
            (Order::YearMonthDay, true) => format!("{year_text}, {month} {}", date.day),
            (Order::YearMonthDay, false) => format!("{year_text}, {month}"),
            (Order::MonthDayYear, true) => format!("{month} {}, {year_text}", date.day),
            (Order::Numbers, true) if !self.rules.months[date.month].outside => {
                let earlier = self.rules.months[..date.month].iter();
                let number = earlier.filter(|m| !m.outside).count() + 1;
                let numbers = format!("{}-{number:02}-{:02}", year.number, date.day);
                format!("{numbers} {}", year.era).trim_end().into()
            }
            _ => format!("{day_and_month} {year_text}"),
        };
        text + &self.time(date, unit)
    }

    fn time(&self, date: &Date, unit: Unit) -> String {
        if unit != Unit::Minute {
            return String::new();
        }
        let minutes = i64::from(date.second) / self.minute_seconds();
        let hour = i64::from(self.rules.day.minutes);
        format!(" {}:{:02}", minutes / hour, minutes % hour)
    }

    pub(super) fn month_name(&self, month: usize) -> &str {
        let m = &self.rules.months[month];
        match self.rules.writing.short && !m.short.is_empty() {
            true => &m.short,
            false => &m.name,
        }
    }

    fn day_shown(&self, date: &Date) -> bool {
        date.unit >= Unit::Day && !self.is_feast(date.year, date.month)
    }

    /// One day outside the months: its name says everything.
    pub(super) fn is_feast(&self, year: i64, month: usize) -> bool {
        self.rules.months.get(month).is_some_and(|m| m.outside) && self.lengths(year)[month] == 1
    }

    fn day_and_month(&self, date: &Date) -> String {
        let month = self.month_name(date.month);
        match self.day_shown(date) {
            true => format!("{} {month}", date.day),
            false => month.into(),
        }
    }
}
