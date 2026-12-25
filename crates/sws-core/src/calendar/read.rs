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
    /// What it says is one date, or one name.
    pub(crate) one: bool,
    /// The date "circa" stands before, if no width was typed.
    pub(crate) about: Option<String>,
    /// Of a range that could also say how long something lasted: its two dates, each readable alone.
    pub(crate) sides: Option<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub message: String,
    /// The whole text as it was perhaps meant. Each can be read; often there is none.
    pub offers: Vec<String>,
}

impl Refusal {
    /// For a date that is only a part of the text: its offers with what stands around it.
    fn around(mut self, before: &str, after: &str) -> Refusal {
        for offer in &mut self.offers {
            *offer = format!("{before}{offer}{after}");
        }
        self
    }
}

fn refuse<T>(message: impl Into<String>) -> Result<T, Refusal> {
    refuse_for(message, vec![])
}

fn refuse_for<T>(message: impl Into<String>, offers: Vec<String>) -> Result<T, Refusal> {
    let message = message.into();
    Err(Refusal { message, offers })
}

fn too_far() -> Refusal {
    Refusal {
        message: "That is too far away to be counted.".into(),
        offers: vec![],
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
    /// "3rd"
    ordinal: bool,
    at: Range<usize>,
}

const ORDINALS: [&str; 4] = ["st", "nd", "rd", "th"];

fn is_dash(c: char) -> bool {
    matches!(c, '-' | '‐' | '‑' | '–' | '—' | '−')
}

/// Anything that isn't known to be something else, so that names can have any script.
fn is_letter(c: char) -> bool {
    let sign = c.is_ascii_punctuation() && c != '\'';
    !(sign || c.is_ascii_digit() || c.is_whitespace() || is_dash(c) || c == '±')
}

pub(super) fn is_visible_letter(c: char) -> bool {
    is_letter(c) && !matches!(c, '\u{200c}' | '\u{200d}')
}

fn tokens(text: &str) -> Vec<Token> {
    let mut found: Vec<Token> = Vec::new();
    let mut start = 0;
    while let Some(c) = text[start..].chars().next() {
        let (before, rest) = text.split_at(start);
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
            // The joiners can't be seen, so that nobody knows whether they typed them.
            _ => (text[at.clone()].to_lowercase())
                .replace('’', "'")
                .replace(['\u{200c}', '\u{200d}'], ""),
        };
        if let Some(last) = found.last_mut()
            && last.kind == Kind::Number
            && last.at.end == at.start
            && ORDINALS.contains(&text.as_str())
        {
            (last.ordinal, last.at.end) = (true, at.end);
            continue;
        }
        let plus = c == '+' && rest[1..].starts_with(|c: char| c.is_ascii_digit());
        let plus = plus && !before.ends_with(|c: char| !c.is_whitespace());
        if !(c.is_whitespace() || c == '.' || plus) {
            found.push(Token {
                kind,
                text,
                ordinal: false,
                at,
            });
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
const OURS: [&str; 16] = [
    "year", "day", "of", "the", "at", "in", "to", "and", "from", "between", "before", "after",
    "circa", "ca", "c", "about",
];
/// Those of them that change nothing.
const SMALL: [&str; 4] = ["of", "the", "at", "in"];
/// Words an author may expect to work.
const NOT_YET: [&str; 9] = [
    "since", "early", "late", "or", "until", "till", "by", "during", "around",
];
/// Words that mean something only after "± 5".
const UNITS: [&str; 8] = [
    "year", "years", "month", "months", "day", "days", "minute", "minutes",
];

pub(super) fn has_own_word(name: &str) -> bool {
    let ours = |t: &Token| [&OURS[..], &ORDINALS].concat().contains(&t.text.as_str());
    let own = |t: &Token| t.kind == Kind::Word && !ours(t);
    tokens(name).iter().any(own)
}

/// Whether a name means the same without this word at its start.
pub(super) fn is_small(word: &str) -> bool {
    SMALL.contains(&word) || ["day", "year"].contains(&word)
}

/// The keys of what is left of a name without some of the numbers, signs and words of ours at its ends, which
/// could belong to the date instead: "Moon 3", "Before Dawn". With each, what was taken away.
pub(super) fn within(name: &str) -> Vec<(String, Vec<String>)> {
    let tokens = tokens(name);
    let loose =
        |t: &Token, words: &[&str]| t.kind != Kind::Word || words.contains(&t.text.as_str());
    let before = tokens.iter().take_while(|t| loose(t, &OURS)).count();
    // Not all of them: "Midsummer Day" may stand beside "Midsummer".
    let after = tokens.iter().rev();
    let after = after.take_while(|t| loose(t, &["to", "and"])).count();
    let mut keys = Vec::new();
    for from in 0..=before {
        for cut in 0..=after {
            if from + cut > 0 && from + cut < tokens.len() {
                let (start, rest) = tokens.split_at(from);
                let (name, end) = rest.split_at(rest.len() - cut);
                let without = start.iter().chain(end).map(|t| t.text.clone());
                keys.push((joined(name), without.collect()));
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
    /// "3rd", which is a day.
    ordinal: bool,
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
    /// Just a number: a year, or a day of what stands on the other side.
    bare: bool,
    /// The year is the only number beside a month, and nothing says that it isn't a day.
    guessed: bool,
}

impl Parts {
    fn has_month(&self) -> bool {
        self.month.is_some() || self.month_number.is_some()
    }

    /// Its number as a day, in the year of the other side and, if it has none, in the month.
    fn as_day(&self, other: &Parts) -> Parts {
        let month = match self.bare {
            true => other,
            false => self,
        };
        Parts {
            year: other.year,
            era: other.era,
            month: month.month,
            month_number: month.month_number,
            day: self.year,
            ..Parts::default()
        }
    }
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

    /// The end of a range, which has all of its last day.
    fn end(&self) -> i64 {
        match self.date.unit {
            Unit::Minute => self.lo,
            _ => self.hi,
        }
    }
}

impl Counted {
    pub fn read(&self, text: &str) -> Result<Reading, Refusal> {
        self.read_text(text, true)
    }

    /// `offer`: whether to look for what was meant; not again for an offer.
    fn read_text(&self, text: &str, offer: bool) -> Result<Reading, Refusal> {
        check_length(text)?;
        let pieces = self.pieces(text, offer)?;
        let meant = self.understand(text, &pieces);
        let Some(before) = self.before_the_era(text, &pieces) else {
            return meant;
        };
        match (meant, self.understand(text, &before)) {
            (Ok(era), Ok(before)) => refuse_for(
                format!("“{}” can mean two things.", text.trim()),
                self.readable([era.understood, before.understood]),
            ),
            (Err(_), Ok(before)) => Ok(before),
            (meant, _) => meant,
        }
    }

    /// "Before the Founding 412", where that is the name of the backwards era, as "before" and a year of the era
    /// "The Founding".
    fn before_the_era(&self, text: &str, pieces: &[Piece]) -> Option<Vec<Piece>> {
        let [first, rest @ ..] = pieces else {
            return None;
        };
        if first.item != Item::Named(Meaning::Era(None)) {
            return None;
        }
        let key = key(&text[first.at.clone()]);
        let name = key.strip_prefix("before ")?;
        let name = name.strip_prefix("the ").unwrap_or(name);
        let main = Meaning::Era(Some(0));
        let known = |name: &str| self.known.by_key.get(name) == Some(&main);
        if !known(name) && !known(&format!("the {name}")) {
            return None;
        }
        let piece = |item| Piece {
            item,
            at: first.at.clone(),
        };
        let mut before = vec![piece(Item::Ours("before".into())), piece(Item::Named(main))];
        before.extend_from_slice(rest);
        Some(before)
    }

    fn understand(&self, text: &str, pieces: &[Piece]) -> Result<Reading, Refusal> {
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
                let said = self.parts(rest).and_then(|p| self.said(&p));
                let said = said.map_err(|r| r.around(&format!("{first} "), ""))?;
                let (word, lo, hi) = match first {
                    "before" => ("Before", i64::MIN, said.lo - 1),
                    _ => ("After", said.hi + 1, i64::MAX),
                };
                Ok(self.reading((lo, hi), format!("{word} {}", said.text), &[&said]))
            }
            "circa" | "ca" | "c" | "about" => self.around(text, rest),
            _ if pieces.iter().any(|p| p.item == Item::PlusMinus) => self.around(text, pieces),
            "between" | "from" => self.range(text, rest, first == "between"),
            _ if pieces.iter().any(|p| is_to(&p.item)) => self.range(text, pieces, false),
            _ => {
                let said = self.said(&self.parts(pieces)?)?;
                Ok(Reading {
                    one: true,
                    ..self.reading((said.lo, said.latest()), said.text.clone(), &[&said])
                })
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
            one: false,
            about: None,
            sides: None,
        }
    }

    /// An example in the calendar's own writing.
    fn like(&self) -> String {
        let begins = self.rules.eras.first().map(|e| e.begins);
        // Without eras "year 0" would be a strange first example.
        let on = self.rules.place.on;
        let some = DayOf {
            year: on.year.saturating_add(412),
            ..on
        };
        let DayOf { year, month, day } = begins.unwrap_or(some);
        let date = self.full(&Date::day(year, month, day));
        format!("Write it like “{}”.", date.unwrap_or_default())
    }

    /// The same, unless the message has it already.
    pub(crate) fn with_example(&self, message: String) -> String {
        let like = self.like();
        let example = like.trim_start_matches("Write it ").trim_end_matches('.');
        match message.contains(example) {
            true => message,
            false => format!("{message} {like}"),
        }
    }

    fn unclear<T>(&self) -> Result<T, Refusal> {
        refuse(format!("This isn't understood as a date. {}", self.like()))
    }

    /// Those of the offers that can be read.
    fn readable(&self, offers: impl IntoIterator<Item = String>) -> Vec<String> {
        let offers = offers.into_iter();
        offers
            .filter(|o| self.read_text(o, false).is_ok())
            .collect()
    }

    fn pieces(&self, text: &str, offer: bool) -> Result<Vec<Piece>, Refusal> {
        let tokens = tokens(text);
        let thousands = thousands(text, &tokens);
        let mut pieces: Vec<Piece> = Vec::new();
        let mut i = 0;
        while i < tokens.len() {
            let (mut item, length) = self.item(&tokens, i);
            let at = tokens[i].at.start..tokens[i + length - 1].at.end;
            if item == Item::Other && tokens[i].kind == Kind::Word {
                return self.stumble(text, &tokens, i, offer);
            }
            if let Item::Number(n) | Item::Numbers(n, ..) = &mut item {
                if thousands.contains(&at.end) {
                    let mut offers = vec![];
                    if offer {
                        let (mut one, mut two) = (text.to_string(), text.to_string());
                        for sign in thousands.iter().rev() {
                            one.remove(*sign);
                            two.insert(*sign + 1, ' ');
                        }
                        offers = self.readable(match text[at.end..].starts_with(',') {
                            true => vec![one, two],
                            false => vec![one],
                        });
                    }
                    let number = &text[at.start..at.end + 4];
                    let message =
                        format!("It isn't clear whether “{number}” is one number or two.");
                    return refuse_for(message, offers);
                }
                if is_minus(&pieces, at.start) {
                    n.minus = n.value != Some(0);
                    pieces.pop();
                }
            }
            if !SMALL.iter().any(|w| is_ours(&item, w)) {
                pieces.push(Piece { item, at });
            }
            i += length;
        }
        // "3-Frostfall 412": beside its only month, a dash only joins.
        let dates = pieces.split(|p| is_ours(&p.item, "to") || is_ours(&p.item, "and"));
        let mut joining = Vec::new();
        for date in dates {
            let month = |p: &Piece| matches!(p.item, Item::Named(Meaning::Month(_)));
            let number = |p: &Piece| matches!(p.item, Item::Number(_));
            if date.iter().filter(|p| month(p)).count() != 1 {
                continue;
            }
            for (i, w) in date.windows(3).enumerate() {
                // What is said to be a year is a date of its own: "5 AF - Frostfall 12".
                let said = i > 0
                    && match &date[i - 1].item {
                        Item::Named(Meaning::Era(_)) => true,
                        item => is_ours(item, "year") || is_ours(item, "day"),
                    };
                let beside =
                    month(&w[0]) && number(&w[2]) || number(&w[0]) && month(&w[2]) && !said;
                if w[1].item == Item::Dash && beside {
                    joining.push(w[1].at.start);
                }
            }
            for w in date.windows(5) {
                // "Frostfall-3-412"
                let touching = w.windows(2).all(|two| two[0].at.end == two[1].at.start);
                let dashes = w[1].item == Item::Dash && w[3].item == Item::Dash;
                if touching && dashes && month(&w[0]) && number(&w[2]) && number(&w[4]) {
                    joining.push(w[3].at.start);
                }
            }
        }
        pieces.retain(|p| !joining.contains(&p.at.start));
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
            ordinal: t.ordinal,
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
    fn stumble<T>(
        &self,
        text: &str,
        tokens: &[Token],
        from: usize,
        offer: bool,
    ) -> Result<T, Refusal> {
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
        let names = || self.known.names.iter();
        let mut offers = vec![];
        let first = &tokens[from];
        let not_yet = NOT_YET.contains(&first.text.as_str());
        if offer && !(not_yet && first.at.end == end) {
            let digits =
                |text: &str| -> String { text.chars().filter(char::is_ascii_digit).collect() };
            let whole = nearest(word, names()).cloned();
            // "Frostfall3 412"
            let split = word.find(|c: char| c.is_ascii_digit()).and_then(|at| {
                let name = nearest(word[..at].trim(), names())?;
                Some(format!("{name} {}", &word[at..]))
            });
            let meant = [whole, split].into_iter().flatten();
            let meant = meant.filter(|m| digits(m) == digits(word));
            offers = self.readable(meant.map(|m| format!("{}{m}{}", &text[..start], &text[end..])));
        }
        if not_yet && offers.is_empty() {
            let word = &text[first.at.clone()];
            return refuse(format!(
                "“{word}” isn't understood in a date. {}",
                self.like()
            ));
        }
        if self.rules.months.is_empty() {
            let like = self.like().replacen('W', "w", 1);
            return refuse_for(
                format!("“{word}” isn't understood. This calendar has no months; {like}"),
                offers,
            );
        }
        refuse_for(format!("No month or era here is called “{word}”."), offers)
    }

    /// The most a day can be in any month, and in the calendars authors know best: a slip like "30 Frostfall" in
    /// a month of 28 days isn't a year.
    pub(super) fn could_be_day(&self, n: i64) -> bool {
        let months = 0..self.rules.months.len();
        let most = months.map(|m| self.longest(m)).max().unwrap_or(0);
        (1..=most.max(31)).contains(&n)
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
        let source = |side: &[Piece]| &text[side[0].at.start..side[side.len() - 1].at.end];
        let is_month = |p: &&Piece| matches!(p.item, Item::Named(Meaning::Month(_)));
        // "Frostfall 3 to 5, 412" is "Frostfall 3 to Frostfall 5, 412".
        let whole = match left.iter().find(is_month) {
            Some(month) if day_and_year(right) => [std::slice::from_ref(month), right].concat(),
            _ => right.to_vec(),
        };
        // An offer for one side would lose the other.
        let side = |side| {
            self.parts(side).map_err(|r| Refusal {
                offers: vec![],
                ..r
            })
        };
        let (mut a, b) = (side(left)?, side(&whole)?);
        let open = (self.day_or_year(&a, &b), self.day_or_year(&b, &a));
        let shape = (shape(left), shape(&whole));
        let last_number = whole.iter().rev().find_map(|p| match p.item {
            Item::Number(n) => Some(n),
            _ => None,
        });
        // One year for both sides stands at the end, and the days stand alike: "3 to 5 Frostfall 412",
        // "Frostfall 3 to Longnight 5, 412".
        let shared = b.year.is_some()
            && last_number == b.year
            && match (shape.0.as_str(), shape.1.as_str()) {
                ("n", "nmn") => a.year.and_then(|n| n.value) <= b.day.and_then(|n| n.value),
                ("mn", "mnn") => true,
                _ => false,
            };
        if open.0 && shared {
            a = a.as_day(&b);
        } else if open.0 || open.1 {
            return self.refuse_open(a, b, open);
        }
        let (first, last) = self.pair(a, b)?;
        let (left, right) = (source(left), source(right));
        let years = |p: &Parts| p.day.is_none() && !p.has_month();
        // "412" at the end of "Frostfall 412".
        let digits = left.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let number = &left[digits..];
        if let Some(range) = self.offer(&first, &last) {
            let dash = !pieces
                .iter()
                .any(|p| is_ours(&p.item, "to") || is_ours(&p.item, "and"));
            let ends_in_year = a.year.is_some_and(|n| number.parse().ok() == n.value);
            if dash
                && b.era == Some(None)
                && years(&b)
                && ends_in_year
                && let Some(meant) = shortened(number, right, true)
            {
                return refuse_for(
                    format!("“{left}-{right}” can mean two things."),
                    self.readable([format!("{left} to {meant}"), format!("{left} to {right}")]),
                );
            }
            let understood = match range.contains(" to ") {
                true => format!("Some time from {range}"),
                false => format!("Some time within {range}"),
            };
            // As typed, if that says it all: "3" of "3 to 5 Frostfall 412" doesn't.
            let alone = |typed: &str, said: &Said| match self.read_text(typed, false) {
                Ok(read) if (read.lo, read.hi) == (said.lo, said.latest()) => Some(typed.into()),
                _ => self.full(&said.date),
            };
            let sides = alone(left, &first).zip(alone(right, &last));
            return Ok(Reading {
                sides: sides.filter(|_| !between),
                ..self.reading((first.lo, last.end()), understood, &[&first, &last])
            });
        }
        let meant = shortened(left, right, false).filter(|_| years(&a) && years(&b));
        let offers = match meant {
            Some(meant) => self.readable([format!("{left} to {meant}")]),
            None => self.offer(&last, &first).into_iter().collect(),
        };
        refuse_for(format!("{right} is before {left}."), offers)
    }

    /// One date to another in words, if they are in that order.
    fn offer(&self, first: &Said, last: &Said) -> Option<String> {
        let end = self.date_at(last.end())?.to(last.date.unit);
        let range = self.range_text(&first.date, &end, true)?;
        (first.lo <= last.end()).then_some(range)
    }

    /// Whether nothing says if a side's number is a day or a year, and it can be either. A number alone can only be
    /// a day beside something that has days.
    fn day_or_year(&self, side: &Parts, other: &Parts) -> bool {
        let Some(n) = side.year.filter(|n| !n.minus).and_then(|n| n.value) else {
            return false;
        };
        let months = 0..self.rules.months.len().max(1);
        let year: i64 = months.map(|m| self.longest(m)).sum();
        match side.bare {
            true if other.has_month() => self.could_be_day(n),
            true => other.day.is_some() && (1..=year).contains(&n),
            false => side.guessed && self.could_be_day(n),
        }
    }

    /// Refuses a range with such a number, and offers what it can mean. `open`: on which sides it stands.
    fn refuse_open<T>(&self, a: Parts, b: Parts, open: (bool, bool)) -> Result<T, Refusal> {
        let (side, other) = if open.1 { (b, a) } else { (a, b) };
        if other.day.is_some() && other.year.is_none() {
            return refuse("The year is missing.");
        }
        let mut offers = vec![];
        let one = open != (true, true);
        if one && other.year.is_some() && (side.guessed || other.day.is_some()) {
            let day = self.said(&side.as_day(&other));
            if !other.has_month() && other.day.is_none() {
                // "Frostfall 3-412"
                offers.extend(day.ok().and_then(|day| self.full(&day.date)));
            } else if let (Ok(day), Ok(date)) = (day, self.said(&other)) {
                let (first, last) = match day.lo < date.lo {
                    true => (&day, &date),
                    false => (&date, &day),
                };
                offers.extend(self.offer(first, last));
            }
        }
        if let Ok((first, last)) = self.pair(a, b) {
            offers.extend(self.offer(&first, &last));
        }
        let number = side.year.and_then(|n| n.value).unwrap_or_default();
        refuse_for(
            format!("It isn't clear whether “{number}” is a day or a year."),
            offers,
        )
    }

    /// Both sides of a range. What one leaves out is that of the other.
    fn pair(&self, mut a: Parts, mut b: Parts) -> Result<(Said, Said), Refusal> {
        let typed = (a, b);
        for (one, other) in [(&mut a, typed.1), (&mut b, typed.0)] {
            // Of a year alone nothing says that it is also that of the other side.
            if one.year.is_none() && (other.has_month() || other.day.is_some()) {
                if one.day.is_some() && !one.has_month() {
                    (one.month, one.month_number) = (other.month, other.month_number);
                }
                one.year = other.year;
                one.era = one.era.or(other.era);
            }
        }
        let open = |p: &Parts| p.era.is_none() && p.year.is_some_and(|y| !y.minus);
        let within = |p: Parts, era| self.said(&Parts { era, ..p });
        if open(&a) && b.era.is_some() {
            // "107 to 117 NE", but in "412 to 2 NE" the first is in the main era.
            let Ok(last) = self.said(&b) else {
                a.era = b.era;
                return self.both(&a, &b);
            };
            let fits = |s: &Result<Said, Refusal>| s.as_ref().is_ok_and(|s| s.lo <= last.end());
            let (same, main) = (within(a, b.era), self.said(&a));
            if fits(&same) || !fits(&main) {
                a.era = b.era;
            }
            return self.both(&a, &b);
        }
        if open(&b) && a.era.is_some() {
            // "107 NE to 117", but in "5 BF to 412" the second is in the main era.
            let Ok(first) = self.said(&a) else {
                b.era = a.era;
                return self.both(&a, &b);
            };
            let fits = |s: &Result<Said, Refusal>| s.as_ref().is_ok_and(|s| first.lo <= s.end());
            let (same, main) = (within(b, a.era), self.said(&b));
            // Not past the end of its era.
            let well =
                |s: &Result<Said, Refusal>| fits(s) && s.as_ref().is_ok_and(|s| s.also.is_none());
            if a.era != Some(Some(0)) && well(&same) && well(&main) {
                let offers = [&same, &main].into_iter().flatten();
                return refuse_for(
                    "It isn't clear which era the second year is in.",
                    offers.filter_map(|s| self.offer(&first, s)).collect(),
                );
            }
            if well(&same) || !well(&main) && (fits(&same) || !fits(&main)) {
                b.era = a.era;
            }
        }
        self.both(&a, &b)
    }

    /// Both dates; if one is refused, with offers for both.
    fn both(&self, a: &Parts, b: &Parts) -> Result<(Said, Said), Refusal> {
        let sides = (self.said(a), self.said(b));
        let text = |side: &Result<Said, Refusal>| match side {
            Ok(said) => Some(said.text.clone()),
            Err(refusal) => refusal.offers.first().cloned(),
        };
        let texts = text(&sides.0).zip(text(&sides.1));
        match sides {
            (Ok(first), Ok(last)) => Ok((first, last)),
            (Err(refusal), _) | (_, Err(refusal)) => {
                let offer = texts.map(|(a, b)| format!("{a} to {b}"));
                refuse_for(refusal.message, self.readable(offer))
            }
        }
    }

    /// "circa 412", "412 ± 10"
    fn around(&self, text: &str, pieces: &[Piece]) -> Result<Reading, Refusal> {
        let sides: Vec<&[Piece]> = pieces.split(|p| p.item == Item::PlusMinus).collect();
        let (date, width) = match sides[..] {
            [date] => (date, None),
            [date, width] => (date, Some(width)),
            _ => return self.unclear(),
        };
        let said = self.parts(date).and_then(|p| self.said(&p));
        let said = said.map_err(|r| {
            let sign = pieces.iter().find(|p| p.item == Item::PlusMinus);
            let width = sign.map_or(String::new(), |p| format!(" {}", &text[p.at.start..]));
            r.around("circa ", &width)
        })?;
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
            about: (!typed).then(|| said.text.clone()),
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
        let (lo, hi) = (i128::from(said.lo) - by, i128::from(said.end()) + by);
        Some((storable(lo)?, storable(hi)?))
    }

    /// Which number is what.
    fn parts(&self, pieces: &[Piece]) -> Result<Parts, Refusal> {
        let mut parts = Parts {
            bare: matches!(
                pieces,
                [Piece {
                    item: Item::Number(Number {
                        minus: false,
                        ordinal: false,
                        ..
                    }),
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
                (Item::Number(n), _) if n.ordinal && parts.day.is_none() => parts.day = Some(*n),
                (Item::Number(n), next) if !n.ordinal => {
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
                // "412-Frostfall"
                let large = n.value.is_none_or(|n| !self.could_be_day(n));
                match *before && !large && !(year_first && (*comma || !can_be_day(*n))) {
                    true => parts.day = Some(*n),
                    false => {
                        parts.year = Some(*n);
                        parts.guessed = parts.era.is_none();
                    }
                }
            }
            ([(a, before, comma), (b, before_b, _)], Some(_), None, None) => {
                let turned = year_first && *before && can_be_day(*b);
                if turned && !before_b && !comma && a != b && can_be_day(*a) {
                    // This calendar writes "3, Frostfall 12".
                    let mut offers = vec![];
                    for (day, year) in [(a, b), (b, a)] {
                        (parts.day, parts.year) = (Some(*day), Some(*year));
                        offers.extend(self.said(&parts).ok().and_then(|s| self.full(&s.date)));
                    }
                    let number = a.value.unwrap_or_default();
                    return refuse_for(
                        format!("It isn't clear whether “{number}” is a day or a year."),
                        offers,
                    );
                }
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
        let days = self.rules.months.get(month).map(|m| m.days);
        i64::from(days.unwrap_or(self.rules.days)) + more
    }

    /// The year in the calendar's own count, its number, and the era that number is in.
    fn year(&self, parts: &Parts) -> Result<(i64, i64, Option<usize>), Refusal> {
        let Some(Number { value, minus, .. }) = parts.year else {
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
        let (_, now) = self.numbered(&date).ok_or_else(too_far)?;
        let ((lo, hi), also) = match now == era {
            true => (self.extent(&date).ok_or_else(too_far)?, None),
            // Past the end of its era nothing divides a year; the era that ends it is named.
            false => {
                let (lo, hi) = self.whole(&date).ok_or_else(too_far)?;
                let last = self.date_at(hi).ok_or_else(too_far)?;
                ((lo, hi), self.label(&last, true).map(|l| l.text()))
            }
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
                if numbered.is_empty() {
                    return refuse(format!("This calendar has no months. {}", self.like()));
                }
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
            let on = self.full(&begin).unwrap_or_default();
            return refuse_for(
                format!("{short} begins on {on}."),
                self.full(&date).into_iter().collect(),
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

/// The signs in numbers like "1,200" and "1.200", which could also part two numbers.
fn thousands(text: &str, tokens: &[Token]) -> Vec<usize> {
    let numbers: Vec<&Token> = tokens.iter().filter(|t| t.kind == Kind::Number).collect();
    let pairs = numbers.windows(2).filter(|two| {
        let (sign, next) = (two[0].at.end, two[1]);
        let parted = text[sign..].starts_with([',', '.']) && next.at.start == sign + 1;
        parted && next.text.len() == 3 && !next.ordinal
    });
    pairs.map(|two| two[0].at.end).collect()
}

/// Whether it is like "5, 412", to stand after a month.
fn day_and_year(pieces: &[Piece]) -> bool {
    let items: Vec<&Item> = pieces.iter().map(|p| &p.item).collect();
    let rest = match items[..] {
        [Item::Number(_), Item::Comma, ref rest @ ..] | [Item::Number(_), ref rest @ ..] => rest,
        _ => return false,
    };
    let named = |item: &&Item| matches!(item, Item::Named(Meaning::Month(_)));
    matches!(rest, [Item::Number(_), ..])
        && rest.get(1) != Some(&&Item::Colon)
        && !items.iter().any(named)
}

/// How the numbers and the month of a date stand, if there is nothing else but its era: "nmn".
fn shape(pieces: &[Piece]) -> String {
    let sign = |p: &Piece| match p.item {
        Item::Number(_) => "n",
        Item::Named(Meaning::Month(_)) => "m",
        Item::Named(Meaning::Era(_)) | Item::Comma => "",
        _ => "?",
    };
    pieces.iter().map(sign).collect()
}

/// "412-15" for 412 to 415: the second with the digits it left out. `down`: "412-10 BF" for 412 to 410.
fn shortened(left: &str, right: &str, down: bool) -> Option<String> {
    let end = right.find(|c: char| !c.is_ascii_digit());
    let number = &right[..end.unwrap_or(right.len())];
    let kept = left.len().checked_sub(number.len()).filter(|n| *n > 0)?;
    let all = left.bytes().all(|b| b.is_ascii_digit()) && !number.is_empty();
    // Of the same length, so the order of the letters is that of the numbers.
    let ordered = all
        && if down {
            &left[kept..] > number
        } else {
            &left[kept..] < number
        };
    ordered.then(|| format!("{}{right}", &left[..kept]))
}

/// The name that differs least from a word, if it could be a slip of the hand.
fn nearest<'a>(word: &str, names: impl Iterator<Item = &'a String>) -> Option<&'a String> {
    let word: Vec<char> = word.to_lowercase().chars().collect();
    let most = match word.len() {
        0..3 => 0,
        length => (length / 4 + 1).min(5),
    };
    let near = names.filter_map(|name| {
        let letters: Vec<char> = name.to_lowercase().chars().collect();
        Some((distance(&word, &letters, most)?, name))
    });
    near.min_by_key(|(d, _)| *d).map(|(_, name)| name)
}

/// How many letters have to be changed, put in or left out, if it is at most `most`. Only looks as far to the
/// side as that, so that a thousand long names are done at once.
fn distance(a: &[char], b: &[char], most: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > most {
        return None;
    }
    let far = most + 1;
    let mut row: Vec<usize> = (0..=a.len()).map(|i| i.min(far)).collect();
    let mut next = vec![far; a.len() + 1];
    for (j, c) in (1..).zip(b) {
        let (from, to) = (j.max(most) - most, (j + most).min(a.len()));
        if from > 0 {
            next[from - 1] = far;
        }
        for i in from..=to {
            next[i] = match i {
                0 => j.min(far),
                _ => (row[i - 1] + usize::from(a[i - 1] != *c))
                    .min(row[i] + 1)
                    .min(next[i - 1] + 1)
                    .min(far),
            };
        }
        if to < a.len() {
            next[to + 1] = far;
        }
        std::mem::swap(&mut row, &mut next);
    }
    row.last().copied().filter(|d| *d <= most)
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
            one: true,
            about: None,
            sides: None,
        });
    }
    let text = text.trim();
    refuse_for(
        format!("Nothing here is called “{text}”."),
        nearest(text, names.iter().map(|n| &n.name))
            .cloned()
            .into_iter()
            .collect(),
    )
}
