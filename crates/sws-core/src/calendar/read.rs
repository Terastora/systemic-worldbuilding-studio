//! What an author types, understood as the earliest and latest second it can mean, or refused with the reason.
//! Names are looked for first, the longest first, so that "Mid-Winter" is a name and not a range.

use std::collections::HashMap;
use std::ops::Range;

use super::*;

pub(super) const CHARACTERS: usize = 200;
/// How far "circa" goes either way, in whatever was given: years, months, days or minutes.
const CIRCA: i64 = 5;

/// What a text means. An open side has the end of the numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub lo: i64,
    pub hi: i64,
    /// In words, always with the era: "About 412 AF: some time from 407 to 417 AF".
    pub understood: String,
    /// The era that was taken because none was typed.
    pub era: Option<String>,
    /// How far "circa" goes, if that wasn't typed: "5 years".
    pub width: Option<String>,
    /// The same year in the era that had begun by then.
    pub also: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub message: String,
    /// The whole text as it was perhaps meant.
    pub instead: Option<String>,
}

fn refuse<T>(message: impl Into<String>) -> Result<T, Refusal> {
    refuse_for(message, None)
}

fn refuse_for<T>(message: impl Into<String>, instead: Option<String>) -> Result<T, Refusal> {
    let message = message.into();
    Err(Refusal { message, instead })
}

fn too_far() -> Refusal {
    Refusal {
        message: "That is too far away to be counted.".into(),
        instead: None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Meaning {
    Month(usize),
    /// `None`: the one that counts backwards.
    Era(Option<usize>),
}

/// The names of a calendar.
#[derive(Debug, Clone, Default)]
pub(super) struct Known {
    by_key: HashMap<String, Meaning>,
    /// As the calendar has them, for offers.
    names: Vec<String>,
    /// The most tokens a name has.
    longest: usize,
}

impl Known {
    pub fn add(&mut self, name: &str, meaning: Meaning) {
        self.longest = self.longest.max(tokens(name).len());
        self.by_key.insert(key(name), meaning);
        self.names.push(name.into());
    }
}

// Words and signs

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Number,
    Word,
    /// Any sort of dash or minus.
    Dash,
    PlusMinus,
    Sign,
}

#[derive(Debug, Clone)]
struct Token {
    kind: Kind,
    /// In small letters, with one sort of dash and apostrophe.
    text: String,
    at: Range<usize>,
}

fn is_dash(c: char) -> bool {
    matches!(c, '-' | '‐' | '‑' | '–' | '—' | '−')
}

/// Anything that isn't known to be something else, so that names can have any script.
fn is_letter(c: char) -> bool {
    let sign = c.is_ascii_punctuation() && c != '\'';
    !(sign || c.is_ascii_digit() || c.is_whitespace() || is_dash(c) || c == '±')
}

fn tokens(text: &str) -> Vec<Token> {
    let mut found: Vec<Token> = Vec::new();
    let mut start = 0;
    while let Some(c) = text[start..].chars().next() {
        let rest = &text[start..];
        let run = |more: &dyn Fn(char) -> bool| rest.find(|c| !more(c)).unwrap_or(rest.len());
        let (kind, length) = match c {
            '0'..='9' => (Kind::Number, run(&|c| c.is_ascii_digit())),
            '±' => (Kind::PlusMinus, c.len_utf8()),
            '+' if rest.starts_with("+/-") => (Kind::PlusMinus, 3),
            '+' if rest.starts_with("+-") => (Kind::PlusMinus, 2),
            c if is_dash(c) => (Kind::Dash, c.len_utf8()),
            c if is_letter(c) => (Kind::Word, run(&|c| is_letter(c) || c.is_ascii_digit())),
            c => (Kind::Sign, c.len_utf8()),
        };
        let at = start..start + length;
        start = at.end;
        let text = match kind {
            Kind::Dash => "-".into(),
            _ => text[at.clone()].to_lowercase().replace('’', "'"),
        };
        let number = found.last().filter(|t| t.kind == Kind::Number);
        let ordinal = ["st", "nd", "rd", "th"].contains(&text.as_str())
            && number.is_some_and(|t| t.at.end == at.start);
        if !(c.is_whitespace() || c == '.' || ordinal) {
            found.push(Token { kind, text, at });
        }
    }
    found
}

fn joined(tokens: &[Token]) -> String {
    let texts: Vec<&str> = tokens.iter().map(|t| t.text.as_str()).collect();
    texts.join(" ")
}

/// Two names with the same key are the same name.
pub(super) fn key(name: &str) -> String {
    joined(&tokens(name))
}

/// The same for a calendar of names, where "the" at the start doesn't matter.
pub(super) fn name_key(name: &str) -> String {
    let key = key(name);
    key.strip_prefix("the ").unwrap_or(&key).into()
}

/// Words that mean something in a date.
const OURS: [&str; 15] = [
    "year", "day", "of", "the", "at", "to", "and", "from", "between", "before", "after", "circa",
    "ca", "c", "about",
];
/// Words that mean something only after "± 5".
const UNITS: [&str; 8] = [
    "year", "years", "month", "months", "day", "days", "minute", "minutes",
];

pub(super) fn has_own_word(name: &str) -> bool {
    let own = |t: &Token| t.kind == Kind::Word && !OURS.contains(&t.text.as_str());
    tokens(name).iter().any(own)
}

/// The keys of what is left of a name without some of the numbers and signs at its ends, which could belong
/// to the date instead.
pub(super) fn within(name: &str) -> Vec<String> {
    let tokens = tokens(name);
    let loose = |t: &&Token| t.kind != Kind::Word || t.text == "to";
    let before = tokens.iter().take_while(loose).count();
    let after = tokens.iter().rev().take_while(loose).count();
    let mut keys = Vec::new();
    for from in 0..=before {
        for cut in 0..=after {
            if from + cut > 0 && from + cut < tokens.len() {
                keys.push(joined(&tokens[from..tokens.len() - cut]));
            }
        }
    }
    keys
}

// The parts of a date

#[derive(Debug, Clone, PartialEq)]
enum Item {
    Number(Number),
    /// Three numbers with dashes: year, month, day.
    Numbers(Number, Number, Number),
    Named(Meaning),
    /// One of `OURS` or `UNITS`.
    Ours(String),
    /// Between two dates; a minus is part of its number.
    Dash,
    PlusMinus,
    Tilde,
    Colon,
    Comma,
    Other,
}

/// `None`: more than can be counted.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Number {
    value: Option<i64>,
    minus: bool,
}

#[derive(Debug, Clone)]
struct Piece {
    item: Item,
    at: Range<usize>,
}

/// What was typed of one date.
#[derive(Debug, Clone, Copy, Default)]
struct Parts {
    year: Option<Number>,
    era: Option<Option<usize>>,
    month: Option<usize>,
    /// Typed as a number: "412-11-03".
    month_number: Option<Number>,
    day: Option<Number>,
    time: Option<(Number, Number)>,
    /// Just a number, which can be the day of a month that follows.
    bare: bool,
}

/// One date, and how it was typed.
struct Said {
    date: Date,
    lo: i64,
    hi: i64,
    text: String,
    /// No era was typed.
    assumed: bool,
    also: Option<String>,
}

impl Said {
    /// A day is its first moment, a year some time in it.
    fn latest(&self) -> i64 {
        match self.date.unit {
            Unit::Year | Unit::Month => self.hi,
            Unit::Day | Unit::Minute => self.lo,
        }
    }
}

impl Counted {
    pub fn read(&self, text: &str) -> Result<Reading, Refusal> {
        check_length(text)?;
        let pieces = self.pieces(text)?;
        let Some(first) = pieces.first() else {
            return refuse(format!("This isn't a date yet. {}", self.like()));
        };
        let first = match &first.item {
            Item::Ours(word) => word.as_str(),
            Item::Tilde => "circa",
            _ => "",
        };
        let rest = &pieces[1..];
        match first {
            "before" | "after" => {
                let said = self.said(&self.parts(rest)?)?;
                let (word, lo, hi) = match first {
                    "before" => ("Before", i64::MIN, said.lo - 1),
                    _ => ("After", said.hi + 1, i64::MAX),
                };
                Ok(self.reading((lo, hi), format!("{word} {}", said.text), &[&said]))
            }
            "circa" | "ca" | "c" | "about" => self.around(rest),
            _ if pieces.iter().any(|p| p.item == Item::PlusMinus) => self.around(&pieces),
            "between" | "from" => self.range(text, rest, first == "between"),
            _ if pieces.iter().any(|p| is_to(&p.item)) => self.range(text, &pieces, false),
            _ => {
                let said = self.said(&self.parts(&pieces)?)?;
                Ok(self.reading((said.lo, said.latest()), said.text.clone(), &[&said]))
            }
        }
    }

    fn reading(&self, (lo, hi): (i64, i64), understood: String, said: &[&Said]) -> Reading {
        let assumed = said.iter().any(|s| s.assumed);
        Reading {
            lo,
            hi,
            understood,
            era: assumed.then(|| self.rules.eras[0].short.clone()),
            width: None,
            also: said.iter().rev().find_map(|s| s.also.clone()),
        }
    }

    /// An example in the calendar's own writing.
    fn like(&self) -> String {
        let begins = self.rules.eras.first().map(|e| e.begins);
        let DayOf { year, month, day } = begins.unwrap_or(self.rules.place.on);
        let date = self.written(&Date::day(year, month, day));
        format!("Write it like “{}”.", date.unwrap_or_default())
    }

    fn unclear<T>(&self) -> Result<T, Refusal> {
        refuse(format!("This isn't understood as a date. {}", self.like()))
    }

    fn pieces(&self, text: &str) -> Result<Vec<Piece>, Refusal> {
        let tokens = tokens(text);
        let mut pieces: Vec<Piece> = Vec::new();
        let mut i = 0;
        while i < tokens.len() {
            let (mut item, length) = self.item(&tokens, i);
            let at = tokens[i].at.start..tokens[i + length - 1].at.end;
            if item == Item::Other && tokens[i].kind == Kind::Word {
                return self.stumble(text, &tokens, i);
            }
            if let Item::Number(n) | Item::Numbers(n, ..) = &mut item
                && is_minus(&pieces, at.start)
            {
                n.minus = n.value != Some(0);
                pieces.pop();
            }
            if !["of", "the", "at"].iter().any(|w| is_ours(&item, w)) {
                pieces.push(Piece { item, at });
            }
            i += length;
        }
        Ok(pieces)
    }

    /// What begins at a token, and how many tokens it has.
    fn item(&self, tokens: &[Token], i: usize) -> (Item, usize) {
        let longest = self.known.longest.min(tokens.len() - i);
        for n in (1..=longest).rev() {
            if let Some(meaning) = self.known.by_key.get(&joined(&tokens[i..i + n])) {
                return (Item::Named(*meaning), n);
            }
        }
        let number = |t: &Token| Number {
            value: t.text.parse().ok(),
            minus: false,
        };
        let one = &tokens[i];
        let item = match one.kind {
            Kind::Number => {
                if let Some([y, a, m, b, d]) = tokens.get(i..i + 5)
                    && [y, m, d].iter().all(|t| t.kind == Kind::Number)
                    && [a, b].iter().all(|t| t.kind == Kind::Dash)
                    && tokens[i..i + 5]
                        .windows(2)
                        .all(|two| two[0].at.end == two[1].at.start)
                {
                    return (Item::Numbers(number(y), number(m), number(d)), 5);
                }
                Item::Number(number(one))
            }
            Kind::Dash => Item::Dash,
            Kind::PlusMinus => Item::PlusMinus,
            Kind::Word => {
                let word = one.text.as_str();
                let width = i > 1 && tokens[i - 2].kind == Kind::PlusMinus;
                match OURS.contains(&word) || width && UNITS.contains(&word) {
                    true => Item::Ours(word.into()),
                    false => Item::Other,
                }
            }
            Kind::Sign => match one.text.as_str() {
                "," => Item::Comma,
                ":" => Item::Colon,
                "~" => Item::Tilde,
                _ => Item::Other,
            },
        };
        (item, 1)
    }

    /// Names the unknown words from here on, with the small ones between them: "reign of Edda".
    fn stumble<T>(&self, text: &str, tokens: &[Token], from: usize) -> Result<T, Refusal> {
        let mut end = tokens[from].at.end;
        for i in from + 1..tokens.len() {
            match self.item(tokens, i).0 {
                Item::Other if tokens[i].kind == Kind::Word => end = tokens[i].at.end,
                item if is_ours(&item, "of") || is_ours(&item, "the") => {}
                _ => break,
            }
        }
        let start = tokens[from].at.start;
        let word = &text[start..end];
        if self.known.names.is_empty() {
            let like = self.like().replacen('W', "w", 1);
            return refuse(format!(
                "“{word}” isn't understood. This calendar has no months; {like}"
            ));
        }
        let instead = nearest(word, self.known.names.iter())
            .map(|name| format!("{}{name}{}", &text[..start], &text[end..]));
        refuse_for(format!("No month or era here is called “{word}”."), instead)
    }

    fn range(&self, text: &str, pieces: &[Piece], between: bool) -> Result<Reading, Refusal> {
        let splits = |p: &Piece| is_to(&p.item) || between && is_ours(&p.item, "and");
        let sides: Vec<&[Piece]> = pieces.split(splits).collect();
        let [left, right] = sides[..] else {
            return self.unclear();
        };
        if left.is_empty() || right.is_empty() {
            return self.unclear();
        }
        let (mut a, mut b) = (self.parts(left)?, self.parts(right)?);
        if let (true, Some(y), Some(_), Some(d)) = (a.bare, a.year, b.month, b.day)
            && !y.minus
            && y.value <= d.value
        {
            // "3 to 5 Frostfall 412"
            (a.day, a.month, a.year) = (a.year, b.month, None);
        }
        // What one side leaves out is that of the other.
        let typed = (a, b);
        for (one, other) in [(&mut a, typed.1), (&mut b, typed.0)] {
            if one.year.is_none() {
                one.year = other.year;
                one.era = one.era.or(other.era);
            }
        }
        let last = self.said(&b)?;
        let fits = |first: &Said| first.lo <= last.latest();
        let mut first = self.said(&a);
        if a.era.is_none() && b.era.is_some() && a.year.is_some_and(|y| !y.minus) {
            // "107 to 117 NE", but in "412 to 2 NE" the first is in the main era.
            let same = self.said(&Parts { era: b.era, ..a });
            if same.as_ref().is_ok_and(fits) || !first.as_ref().is_ok_and(fits) {
                first = same;
            }
        }
        let first = first?;
        let end = self.date_at(last.latest()).ok_or_else(too_far)?;
        let (from, to) = (first.date, end.to(last.date.unit));
        if fits(&first) {
            let range = self.range_text(&from, &to, true).ok_or_else(too_far)?;
            let bounds = (first.lo, last.latest());
            return Ok(self.reading(bounds, format!("Some time from {range}"), &[&first, &last]));
        }
        let source = |side: &[Piece]| &text[side[0].at.start..side[side.len() - 1].at.end];
        let (left, right) = (source(left), source(right));
        let instead = match shortened(left, right) {
            Some(meant) => Some(format!("{left} to {meant}")),
            None => self.range_text(&to, &from, true),
        };
        refuse_for(format!("{right} is before {left}."), instead)
    }

    /// "circa 412", "412 ± 10"
    fn around(&self, pieces: &[Piece]) -> Result<Reading, Refusal> {
        let sides: Vec<&[Piece]> = pieces.split(|p| p.item == Item::PlusMinus).collect();
        let (date, width) = match sides[..] {
            [date] => (date, None),
            [date, width] => (date, Some(width)),
            _ => return self.unclear(),
        };
        let said = self.said(&self.parts(date)?)?;
        let unit = match said.date.unit {
            Unit::Month if self.rules.months[said.date.month].outside => Unit::Day,
            unit => unit,
        };
        let word = match unit {
            Unit::Year => "year",
            Unit::Month => "month",
            Unit::Day => "day",
            Unit::Minute => "minute",
        };
        let (typed, n) = match width {
            None => (false, Some(CIRCA)),
            Some(
                [
                    Piece {
                        item: Item::Number(n),
                        ..
                    },
                ],
            ) => (true, n.value),
            Some(
                [
                    Piece {
                        item: Item::Number(n),
                        ..
                    },
                    Piece {
                        item: Item::Ours(typed),
                        ..
                    },
                ],
            ) => {
                if typed.trim_end_matches('s') != word {
                    return refuse(format!(
                        "The width counts in {word}s here, as the date does."
                    ));
                }
                (true, n.value)
            }
            Some(_) => return self.unclear(),
        };
        let bounds = n.and_then(|n| self.widened(&said, unit, n));
        let (lo, hi) = bounds.ok_or_else(too_far)?;
        let ends = self.date_at(lo).zip(self.date_at(hi));
        let range = ends.and_then(|(a, b)| self.range_text(&a.to(unit), &b.to(unit), true));
        let range = range.ok_or_else(too_far)?;
        let understood = format!("About {}: some time from {range}", said.text);
        Ok(Reading {
            width: (!typed).then(|| format!("{CIRCA} {word}s")),
            ..self.reading((lo, hi), understood, &[&said])
        })
    }

    fn widened(&self, said: &Said, unit: Unit, n: i64) -> Option<(i64, i64)> {
        let Date { year, month, .. } = said.date;
        let last_before = |day: i128| Some(self.second_of(day)? - 1);
        let seconds = match unit {
            Unit::Year => {
                let after = year.checked_add(n)?.checked_add(1)?;
                let first = self.second_of(self.year_start(year.checked_sub(n)?))?;
                return Some((first, last_before(self.year_start(after))?));
            }
            Unit::Month => {
                // Days outside the months are no step from one month to the next.
                let all = &self.rules.months;
                let months: Vec<usize> = (0..all.len()).filter(|m| !all[*m].outside).collect();
                let count = months.len() as i128;
                let place = months.iter().position(|m| *m == month)? as i128;
                let step = |by: i64| {
                    let place = i128::from(year) * count + place + i128::from(by);
                    let year = i64::try_from(place.div_euclid(count)).ok()?;
                    Some((year, months[place.rem_euclid(count) as usize]))
                };
                let ((y, m), (last_year, last)) = (step(-n)?, step(n)?);
                let end =
                    self.month_start(last_year, last) + i128::from(self.lengths(last_year)[last]);
                return Some((self.second_of(self.month_start(y, m))?, last_before(end)?));
            }
            Unit::Day => self.day_seconds(),
            Unit::Minute => self.minute_seconds(),
        };
        let by = i128::from(n) * i128::from(seconds);
        let (lo, hi) = (i128::from(said.lo) - by, i128::from(said.latest()) + by);
        Some((storable(lo)?, storable(hi)?))
    }

    /// Which number is what.
    fn parts(&self, pieces: &[Piece]) -> Result<Parts, Refusal> {
        let mut parts = Parts {
            bare: matches!(
                pieces,
                [Piece {
                    item: Item::Number(_),
                    ..
                }]
            ),
            ..Parts::default()
        };
        // Numbers with nothing that says what they are; whether they stand before the month, and before a comma.
        let mut loose: Vec<(Number, bool, bool)> = Vec::new();
        let items: Vec<&Item> = pieces.iter().map(|p| &p.item).collect();
        let mut i = 0;
        while i < items.len() {
            let next = items.get(i + 1).copied();
            let mut length = 1;
            match (items[i], next) {
                (Item::Comma, _) => {}
                (Item::Number(hour), Some(Item::Colon)) if parts.time.is_none() => {
                    let Some(Item::Number(minute)) = items.get(i + 2) else {
                        return self.unclear();
                    };
                    parts.time = Some((*hour, *minute));
                    length = 3;
                }
                (Item::Ours(word), Some(Item::Number(n)))
                    if word == "year" && parts.year.is_none() =>
                {
                    parts.year = Some(*n);
                    length = 2;
                }
                (Item::Ours(word), Some(Item::Number(n)))
                    if word == "day" && parts.day.is_none() =>
                {
                    parts.day = Some(*n);
                    length = 2;
                }
                (Item::Number(n), next) => {
                    let era =
                        |item: Option<&Item>| matches!(item, Some(Item::Named(Meaning::Era(_))));
                    let beside = era(next) || i > 0 && era(Some(items[i - 1])) || n.minus;
                    match beside && parts.year.is_none() {
                        true => parts.year = Some(*n),
                        false => {
                            let comma = next == Some(&Item::Comma);
                            loose.push((*n, parts.month.is_none(), comma));
                        }
                    }
                }
                (Item::Numbers(y, m, d), _) if parts.year.is_none() && parts.day.is_none() => {
                    (parts.year, parts.month_number, parts.day) = (Some(*y), Some(*m), Some(*d));
                }
                (Item::Named(Meaning::Month(m)), _) if parts.month.is_none() => {
                    parts.month = Some(*m);
                }
                (Item::Named(Meaning::Era(e)), _) if parts.era.is_none() => parts.era = Some(*e),
                _ => return self.unclear(),
            }
            i += length;
        }
        if parts.month.is_some() && parts.month_number.is_some() {
            return self.unclear();
        }
        let year_first = self.rules.writing.order == Order::YearMonthDay;
        let can_be_day = |n: Number| {
            let most = parts.month.map_or(0, |m| self.longest(m));
            n.value.is_some_and(|n| (1..=most).contains(&n))
        };
        match (&loose[..], parts.month, parts.year, parts.day) {
            ([], ..) => {}
            ([(n, ..)], None, None, _) | ([(n, ..)], Some(_), None, Some(_)) => {
                parts.year = Some(*n);
            }
            ([(n, ..)], Some(_), Some(_), None) => parts.day = Some(*n),
            ([(n, before, comma)], Some(_), None, None) => {
                match *before && !(year_first && (*comma || !can_be_day(*n))) {
                    true => parts.day = Some(*n),
                    false => parts.year = Some(*n),
                }
            }
            ([(a, before, _), (b, ..)], Some(_), None, None) => {
                let turned = year_first && *before && can_be_day(*b);
                let (day, year) = if turned { (b, a) } else { (a, b) };
                (parts.day, parts.year) = (Some(*day), Some(*year));
            }
            _ => return self.unclear(),
        }
        Ok(parts)
    }

    /// The most days a month can have.
    fn longest(&self, month: usize) -> i64 {
        let leaps = self.rules.leap.iter().filter(|l| l.month == month);
        let more: i64 = leaps.map(|l| i64::from(l.days.max(0))).sum();
        i64::from(self.rules.months[month].days) + more
    }

    /// The year in the calendar's own count, its number, and the era that number is in.
    fn year(&self, parts: &Parts) -> Result<(i64, i64, Option<usize>), Refusal> {
        let Some(Number { value, minus }) = parts.year else {
            return refuse("The year is missing.");
        };
        let n = value.ok_or_else(too_far)?;
        let eras = &self.rules.eras;
        if eras.is_empty() {
            let year = if minus { -n } else { n };
            return Ok((year, year, None));
        }
        let era = match parts.era {
            None | Some(Some(0)) if minus => None,
            Some(era) if minus => {
                let short = self.label_of(1, era, true).era;
                return refuse(format!("A year of {short} can't have a minus."));
            }
            era => era.unwrap_or(Some(0)),
        };
        let of = &eras[era.unwrap_or(0)];
        let first = era.map_or(1, |_| i64::from(of.first));
        if n < first {
            let zero = match of.first {
                0 => format!("0 {}", self.label_of(0, era, true).era),
                _ => "0".into(),
            };
            let begin = self.begins[era.unwrap_or(0)];
            let label = |tick| Some(self.label(&self.date_at(tick)?, true)?.text());
            let hint = match label(begin).zip(label(begin - 1)) {
                Some((first, before)) => format!(" The year before {first} is {before}."),
                None => String::new(),
            };
            return refuse(format!("There is no year {zero}.{hint}"));
        }
        let year = match era {
            Some(_) => of.begins.year.checked_add(n - first),
            None => (of.begins.year.checked_sub(n))
                .and_then(|y| y.checked_add(self.begins_within_year().into())),
        };
        Ok((year.ok_or_else(too_far)?, n, era))
    }

    fn said(&self, parts: &Parts) -> Result<Said, Refusal> {
        let (year, number, era) = self.year(parts)?;
        let label = self.label_of(number.into(), era, true);
        let mut date = self.day_of(parts, year, &label)?;
        if let Some((hour, minute)) = parts.time {
            let Day { hours, minutes, .. } = self.rules.day;
            let within = |n: Number, all: u32| n.value.filter(|v| !n.minus && *v < all.into());
            let Some((hour, minute)) = within(hour, hours).zip(within(minute, minutes)) else {
                return refuse(format!(
                    "A day here has {hours} hours of {minutes} minutes."
                ));
            };
            if date.unit != Unit::Day {
                return refuse("A time needs a day before it.");
            }
            let minute = hour * i64::from(minutes) + minute;
            date.second = (minute * self.minute_seconds()) as u32;
            date.unit = Unit::Minute;
        }
        if !self.begins.is_empty() {
            date = self.within_era(date, era)?;
        }
        let (lo, hi) = self.extent(&date).ok_or_else(too_far)?;
        let (_, now) = self.numbered(&date).ok_or_else(too_far)?;
        let also = match now == era {
            true => None,
            false => self.label(&date, true).map(|l| l.text()),
        };
        Ok(Said {
            lo,
            hi,
            text: self.text(&date, &label),
            assumed: parts.era.is_none() && era.is_some(),
            also,
            date,
        })
    }

    /// The month and day, which must be there in that year.
    fn day_of(&self, parts: &Parts, year: i64, label: &Label) -> Result<Date, Refusal> {
        let months = &self.rules.months;
        let month = match (parts.month, parts.month_number) {
            (_, Some(n)) => {
                let numbered: Vec<usize> =
                    (0..months.len()).filter(|m| !months[*m].outside).collect();
                let n = n.value.ok_or_else(too_far)?;
                let place = usize::try_from(n - 1).ok();
                let Some(month) = place.and_then(|place| numbered.get(place)) else {
                    return refuse(format!(
                        "There is no month {n}. This calendar has {}.",
                        numbered.len()
                    ));
                };
                Some(*month)
            }
            (month, None) => month,
        };
        let lengths = self.lengths(year);
        // Never a day: a minus, or more than can be counted.
        let day = |n: Number| n.value.filter(|_| !n.minus).unwrap_or(0);
        let day = parts.day.map(day);
        let Some(month) = month else {
            let Some(day) = day else {
                // The first month can have no days in that year.
                let first = lengths.iter().position(|days| *days > 0);
                return Ok(Date::day(year, first.unwrap_or(0), 1).to(Unit::Year));
            };
            let all: i64 = lengths.iter().sum();
            if !(1..=all).contains(&day) {
                let year = label.as_year().replacen("year", "Year", 1);
                return refuse(format!("{year} has {}.", days(all)));
            }
            let mut rest = day;
            for (month, length) in lengths.iter().enumerate() {
                if rest <= *length {
                    return Ok(Date::day(year, month, rest as u32));
                }
                rest -= length;
            }
            return self.unclear();
        };
        let (name, length) = (&months[month].name, lengths[month]);
        if length == 0 {
            return refuse(format!("There is no {name} in {}.", label.as_year()));
        }
        let Some(day) = day else {
            let unit = match self.is_feast(year, month) {
                true => Unit::Day,
                false => Unit::Month,
            };
            return Ok(Date::day(year, month, 1).to(unit));
        };
        if !(1..=length).contains(&day) {
            let changes = self.rules.leap.iter().any(|l| l.month == month);
            let year = match changes {
                true => format!(" in {}", label.as_year()),
                false => String::new(),
            };
            return refuse(format!("{name} has {}{year}.", days(length)));
        }
        Ok(Date::day(year, month, day as u32))
    }

    /// The date as a part of the era it was typed in: a year that an era begins in has two parts. A date after
    /// the end of its era is left as it is.
    fn within_era(&self, date: Date, era: Option<usize>) -> Result<Date, Refusal> {
        let (start, end) = self.whole(&date).ok_or_else(too_far)?;
        let begins = self.begins[era.unwrap_or(0)];
        let begin = self.date_at(begins).ok_or_else(too_far)?;
        let outside = match era {
            Some(_) => end < begins,
            None => start >= begins,
        };
        if outside {
            let short = &self.rules.eras[era.unwrap_or(0)].short;
            let on = self.label(&begin, true).map(|l| self.text(&begin, &l));
            return refuse_for(
                format!("{short} begins on {}.", on.unwrap_or_default()),
                self.label(&date, true).map(|l| self.text(&date, &l)),
            );
        }
        match era.is_some() && start < begins {
            true => Ok(begin.to(date.unit)),
            false => Ok(date),
        }
    }
}

/// Whether the dash before a number is its minus and not a "to".
fn is_minus(pieces: &[Piece], number: usize) -> bool {
    let [
        before @ ..,
        Piece {
            item: Item::Dash,
            at,
        },
    ] = pieces
    else {
        return false;
    };
    match before.last() {
        None => true,
        Some(p) => match p.item {
            Item::Comma | Item::Ours(_) | Item::Dash | Item::Tilde => true,
            // "Frostfall -5", but not "Frostfall - 5 Harvest" or "Frostfall-5 Harvest".
            Item::Named(Meaning::Month(_)) => p.at.end < at.start && at.end == number,
            _ => false,
        },
    }
}

fn check_length(text: &str) -> Result<(), Refusal> {
    match text.chars().count() > CHARACTERS {
        true => refuse(format!("A date can have up to {CHARACTERS} characters.")),
        false => Ok(()),
    }
}

fn is_ours(item: &Item, word: &str) -> bool {
    matches!(item, Item::Ours(w) if w == word)
}

fn is_to(item: &Item) -> bool {
    *item == Item::Dash || is_ours(item, "to")
}

fn days(n: i64) -> String {
    match n {
        1 => "1 day".into(),
        n => format!("{n} days"),
    }
}

/// "412-15" for 412 to 415: the second with the digits it left out.
fn shortened(left: &str, right: &str) -> Option<String> {
    let end = right.find(|c: char| !c.is_ascii_digit());
    let number = &right[..end.unwrap_or(right.len())];
    let kept = left.len().checked_sub(number.len()).filter(|n| *n > 0)?;
    let all = left.bytes().all(|b| b.is_ascii_digit()) && !number.is_empty();
    // Of the same length, so the order of the letters is that of the numbers.
    (all && left[kept..] < *number).then(|| format!("{}{right}", &left[..kept]))
}

/// The name that differs least from a word, if it could be a slip of the hand.
fn nearest<'a>(word: &str, names: impl Iterator<Item = &'a String>) -> Option<&'a String> {
    let word: Vec<char> = word.to_lowercase().chars().collect();
    let far = names.map(|name| (distance(&word, &name.to_lowercase()), name));
    let near = far.filter(|(d, _)| *d <= word.len() / 4 + usize::from(word.len() > 2));
    near.min_by_key(|(d, _)| *d).map(|(_, name)| name)
}

/// How many letters have to be changed, put in or left out.
fn distance(a: &[char], b: &str) -> usize {
    let mut row: Vec<usize> = (0..=a.len()).collect();
    for c in b.chars() {
        let mut corner = row[0];
        row[0] += 1;
        for (i, other) in a.iter().enumerate() {
            let changed = corner + usize::from(c != *other);
            corner = row[i + 1];
            row[i + 1] = changed.min(corner + 1).min(row[i] + 1);
        }
    }
    row[a.len()]
}

/// A calendar of names knows its names and nothing else.
pub(super) fn read_name(names: &[Named], text: &str) -> Result<Reading, Refusal> {
    check_length(text)?;
    let typed = name_key(text);
    if let Some(named) = names.iter().find(|n| name_key(&n.name) == typed) {
        let (lo, hi) = named.bounds();
        return Ok(Reading {
            lo,
            hi,
            understood: named.name.clone(),
            era: None,
            width: None,
            also: None,
        });
    }
    let text = text.trim();
    refuse_for(
        format!("Nothing here is called “{text}”."),
        nearest(text, names.iter().map(|n| &n.name)).cloned(),
    )
}
