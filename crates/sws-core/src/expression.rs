//! Calculations (#23): the text an author writes, checked against the fields it may use, then worked out
//! for one entry. The only file that names `cel`: that library reads and runs, while what may be written,
//! how a mistake is worded and how far a calculation may go is decided here (ADR-0011).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem::discriminant;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use cel::common::ast::{
    CallExpr, ComprehensionExpr, Expr, ListExpr, LiteralValue, SelectExpr, SourceInfo, operators,
};
use cel::common::traits::Indexer;
use cel::common::types::{CelBool, CelDouble, CelInt, CelList, CelString, DYN_TYPE, Type};
use cel::common::value::{CowVal, StaticVal, Val};
use cel::{Context, Deadline, Env, ExecutionError, IdedExpr, RuntimeOptions, Value};
use serde::Serialize;
use ts_rs::TS;

use crate::EnumOption;
use crate::calendar::Counted;

mod say;
pub use say::Phrase;

const CHARACTERS: usize = 500;
const BRACKETS: usize = 16;
const DEPTH: usize = 32;
const STEPS: u64 = 10_000;
const TIME: Duration = Duration::from_millis(50 * UNOPTIMISED);
/// More without optimisation: a slow and busy machine must not mix it up with the limit on steps.
pub(crate) const UNOPTIMISED: u64 = if cfg!(debug_assertions) { 40 } else { 1 };
const LINKED: usize = 1_000;
const TEXT: usize = 2_000;
const RESULT: usize = 10_000;

/// What a value is.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Sort {
    Number,
    Text,
    YesNo,
    Date,
    Choice(Vec<EnumOption>),
    /// A linked entry, or a date field: that one has the names `from` and `to`, and no `_name`.
    Entry(Shape),
    List(Box<Sort>),
}

/// What an entry offers: key → label and sort.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Shape {
    /// The type's name ("Person"), for messages.
    pub what: String,
    pub names: BTreeMap<String, (String, Sort)>,
    /// Keys it has but doesn't offer → what to say about them.
    pub refused: BTreeMap<String, String>,
}

/// A value. What an entry doesn't have is left out of its map.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Datum {
    Number(f64),
    /// Also a choice, by its key.
    Text(String),
    YesNo(bool),
    /// The first and the last second it can be. The time of day counts only between two exact dates.
    Date {
        lo: i64,
        hi: i64,
    },
    Entry(BTreeMap<String, Datum>),
    List(Vec<Datum>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Outcome {
    /// `about`: with the day that a date leaves out, the answer could be another one: a number a little off,
    /// a yes a no. It may be said too often (the uncertain part didn't matter in the end), never too rarely.
    Is {
        value: Datum,
        about: bool,
    },
    /// The labels of what isn't filled in.
    Needs(Vec<String>),
    Failed(String),
}

/// What is wrong with a calculation's text, and where: `start` and `end` count as JavaScript does (UTF-16).
/// `instead` is what to put there, if that is certain.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Mistake {
    pub start: u32,
    pub end: u32,
    pub message: String,
    pub instead: Option<String>,
}

/// A calculation that was read and found right.
#[derive(Debug)]
pub(crate) struct Expression {
    source: String,
    shape: Shape,
    /// What the library runs: numbers all decimal, and our own functions in place of the written ones.
    tree: IdedExpr,
    result: Sort,
    uses: Vec<Vec<String>>,
    places: Vec<Place>,
}

/// Where the text names a field.
#[derive(Debug)]
struct Place {
    path: Vec<String>,
    /// Byte positions of `.key`, or of `"key"` between square brackets.
    start: usize,
    end: usize,
}

impl Expression {
    pub(crate) fn check(source: &str, entry: &Shape) -> Result<Expression, Vec<Mistake>> {
        let mut c = Checker::new(source, entry);
        // A panic here would poison the session's lock, and the app would need a restart.
        let checked =
            catch_unwind(AssertUnwindSafe(|| c.check())).unwrap_or_else(|_| c.unreadable(0));
        c.mistakes.sort_by_key(|m| (m.start, m.end));
        match checked {
            Some(node) if c.mistakes.is_empty() => Ok(Expression {
                source: source.to_string(),
                shape: entry.clone(),
                tree: match node.sort {
                    Sort::Date => call(PLAIN, vec![node.tree]),
                    _ => node.tree,
                },
                result: node.sort,
                uses: c.uses,
                places: c.places,
            }),
            _ => Err(c.mistakes),
        }
    }

    /// Whether it is just the time between two dates that are filled in.
    pub(crate) fn is_span(&self) -> bool {
        let Expr::Call(c) = &self.tree.expr else {
            return false;
        };
        [YEARS, DAYS].contains(&c.func_name.as_str())
            && c.args[1..]
                .iter()
                .all(|a| matches!(a.expr, Expr::Select(_)))
    }

    pub(crate) fn result(&self) -> &Sort {
        &self.result
    }

    /// Every field it names, as the keys that lead to it: `["house", "words"]`.
    pub(crate) fn uses(&self) -> &[Vec<String>] {
        &self.uses
    }

    /// The text with other keys: `change` gets the keys that lead to a field, and gives its new key if it has one.
    /// Longer keys can make the text too long, which is the error. Whether the new keys exist, only `check` says.
    pub(crate) fn renamed(
        &self,
        change: &dyn Fn(&[String]) -> Option<String>,
    ) -> Result<String, String> {
        let mut text = self.source.clone();
        let mut places: Vec<&Place> = self.places.iter().collect();
        places.sort_by_key(|p| std::cmp::Reverse(p.start));
        for p in places {
            if let Some(key) = change(&p.path) {
                let new = match text[p.start..].starts_with('.') {
                    true => member(&key),
                    false => format!("\"{key}\""),
                };
                text.replace_range(p.start..p.end, &new);
            }
        }
        match longer(&text, CHARACTERS) {
            true => Err(too_long(&text)),
            false => Ok(text),
        }
    }

    /// Works it out for one entry. Touches no database, no clock but its own time limit, and no files.
    /// Each run may take that long, so whoever runs many needs a limit for all of them together.
    pub(crate) fn run(&self, entry: &Datum, calendar: &Arc<Counted>) -> Outcome {
        catch_unwind(AssertUnwindSafe(|| self.work_out(entry, calendar)))
            .unwrap_or_else(|_| Outcome::Failed(UNKNOWN.into()))
    }

    fn work_out(&self, entry: &Datum, calendar: &Arc<Counted>) -> Outcome {
        let Datum::Entry(data) = entry else {
            return Outcome::Failed(UNKNOWN.into());
        };
        let used: HashSet<&String> = self.uses.iter().map(|path| &path[0]).collect();
        let linked = used.iter().map(|key| match data.get(*key) {
            Some(Datum::List(items)) => items.len(),
            Some(Datum::Entry(_)) => 1,
            _ => 0,
        });
        if linked.sum::<usize>() > LINKED {
            return Outcome::Failed(format!(
                "This needs more than {} linked entries.",
                thousands(LINKED)
            ));
        }
        let about = Arc::new(AtomicBool::new(false));
        let deadline = Deadline::after(TIME);
        let mut context = Context::with_env(ENV.clone());
        context.set_interrupt(&deadline);
        context.add_variable_as_val(
            ENTRY,
            Box::new(Row {
                shape: &self.shape,
                data,
                label: "".into(),
            }),
        );
        let run = Run {
            calendar: calendar.clone(),
            about: about.clone(),
        };
        context.add_variable_as_val(RUN, Box::new(run));
        let value = match context.resolve(&self.tree) {
            Ok(Value::Float(n)) => Datum::Number(n + 0.0), // never "-0"
            Ok(Value::Bool(b)) => Datum::YesNo(b),
            Ok(Value::String(s)) if longer(&s, RESULT) => {
                return Outcome::Failed(format!(
                    "The result is longer than {} characters.",
                    thousands(RESULT)
                ));
            }
            Ok(Value::String(s)) => Datum::Text(s.to_string()),
            Ok(Value::List(parts)) => match parts.as_slice() {
                [Value::Int(lo), Value::Int(hi)] => Datum::Date { lo: *lo, hi: *hi },
                _ => return Outcome::Failed(UNKNOWN.into()),
            },
            Err(ExecutionError::FunctionError { function, message }) => {
                if function != MISSING {
                    return Outcome::Failed(message);
                }
                let mut labels = Vec::new();
                needs(&self.tree, &context, &mut labels);
                // The time limit can end the search for more.
                if labels.is_empty() {
                    labels.push(message);
                }
                return Outcome::Needs(labels);
            }
            Err(ExecutionError::Interrupted | ExecutionError::IterationBudgetExceeded { .. }) => {
                return Outcome::Failed(TOO_MUCH.into());
            }
            _ => return Outcome::Failed(UNKNOWN.into()),
        };
        Outcome::Is {
            about: about.load(Ordering::Relaxed),
            value,
        }
    }
}

/// Whether a text has this key anywhere, also in one that can't be read.
pub(crate) fn has_key(source: &str, key: &str) -> bool {
    let nothing = Shape::default();
    let mut c = Checker::new(source, &nothing);
    if longer(source, CHARACTERS) {
        return false;
    }
    c.scan();
    let text = |t: &Token| source[t.start..t.end].trim_matches(['"', '\'']) == key;
    c.tokens.iter().any(text)
}

/// The keys that stand after `entry` in a text, whether it is right or not: what must be known before it is checked.
pub(crate) fn mentions(source: &str) -> Vec<String> {
    let nothing = Shape::default();
    let mut c = Checker::new(source, &nothing);
    if longer(source, CHARACTERS) {
        return Vec::new();
    }
    c.scan();
    let text = |t: &Token| &source[t.start..t.end];
    let mut keys = Vec::new();
    for three in c.tokens.windows(3) {
        let key = match (text(&three[0]), text(&three[1])) {
            ("entry", ".") => text(&three[2]),
            ("entry", "[") => text(&three[2]).trim_matches(['"', '\'']),
            _ => continue,
        };
        if !keys.iter().any(|k| k == key) {
            keys.push(key.to_string());
        }
    }
    keys
}

/// Perhaps not on a faster computer.
pub(crate) const TOO_MUCH: &str = "This has too much to go through.";
const UNKNOWN: &str = "This couldn't be worked out.";
const TOO_LARGE: &str = "The number is too large.";

/// The library stops at the first thing that isn't filled in; the author wants to know them all.
fn needs(tree: &IdedExpr, context: &Context, labels: &mut Vec<String>) {
    let message = match context.resolve(tree) {
        Err(ExecutionError::FunctionError { function, message }) if function == MISSING => message,
        _ => return,
    };
    let before = labels.len();
    match &tree.expr {
        Expr::Call(c) if c.func_name == operators::CONDITIONAL => {
            needs(&c.args[0], context, labels);
            match context.resolve(&c.args[0]) {
                Ok(Value::Bool(true)) => needs(&c.args[1], context, labels),
                Ok(Value::Bool(false)) => needs(&c.args[2], context, labels),
                _ => {}
            }
        }
        Expr::Call(c) => c.args.iter().for_each(|a| needs(a, context, labels)),
        Expr::Comprehension(c) => needs(&c.iter_range, context, labels),
        _ => {}
    }
    if labels.len() == before && !labels.contains(&message) {
        labels.push(message);
    }
}

// ---- What may be written ----

/// The library's names for the signs an author may use. Everything else is refused, whatever the library learns.
const SIGNS: [&str; 16] = [
    operators::CONDITIONAL,
    operators::LOGICAL_AND,
    operators::LOGICAL_OR,
    operators::LOGICAL_NOT,
    operators::ADD,
    operators::SUBSTRACT,
    operators::MULTIPLY,
    operators::DIVIDE,
    operators::NEGATE,
    operators::EQUALS,
    operators::NOT_EQUALS,
    operators::LESS,
    operators::LESS_EQUALS,
    operators::GREATER,
    operators::GREATER_EQUALS,
    operators::INDEX,
];

/// The functions, and how each is written.
const FUNCTIONS: [(&str, &str); 11] = [
    ("has", "has(entry.field)"),
    ("count", "count(list)"),
    ("sum", "sum(list of numbers)"),
    ("years", "years(first date, second date)"),
    ("days", "days(first date, second date)"),
    ("year", "year(date)"),
    ("inYear", "inYear(1100)"),
    ("filter", "list.filter(x, condition)"),
    ("exists", "list.exists(x, condition)"),
    ("all", "list.all(x, condition)"),
    ("map", "list.map(x, x.field)"),
];

const LOOPS: [&str; 4] = ["filter", "exists", "all", "map"];

/// Words of the language: a field with such a key is written `entry["in"]`.
const RESERVED: [&str; 4] = ["in", "true", "false", "null"];

/// What people write, and what is meant.
const MEANT: [(&str, &str); 19] = [
    ("=", "=="),
    ("===", "=="),
    ("!==", "!="),
    ("<>", "!="),
    ("=>", ">="),
    ("=<", "<="),
    ("&", "&&"),
    ("|", "||"),
    ("×", "*"),
    ("·", "*"),
    ("÷", "/"),
    ("−", "-"),
    ("–", "-"),
    ("≤", "<="),
    ("≥", ">="),
    ("≠", "!="),
    ("and", "&&"),
    ("or", "||"),
    ("not", "!"),
];

/// Signs of more than one character, the longest first.
const LONG_SIGNS: [&str; 12] = [
    "===", "!==", "==", "!=", "<=", ">=", "=>", "=<", "<>", "&&", "||", "//",
];

/// Quotation marks of a word processor, and what closes each.
const QUOTES: [(char, &[char]); 10] = [
    ('“', &['”']),
    ('”', &['”']),
    ('„', &['“', '”']),
    ('‘', &['’']),
    ('’', &['’']),
    ('‚', &['‘', '’']),
    ('«', &['»']),
    ('»', &['«']),
    ('‹', &['›']),
    ('›', &['‹']),
];

/// Names the library doesn't take, besides the reserved words.
const NOT_FOR_LOOPS: [&str; 17] = [
    "as",
    "break",
    "const",
    "continue",
    "else",
    "for",
    "function",
    "if",
    "import",
    "let",
    "loop",
    "namespace",
    "package",
    "return",
    "var",
    "void",
    "while",
];

fn too_long(text: &str) -> String {
    let length = text.chars().count();
    format!("A calculation can have at most {CHARACTERS} characters, and this has {length}.")
}

/// As text in a calculation.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

pub(crate) fn member(key: &str) -> String {
    match RESERVED.contains(&key) {
        true => format!("[\"{key}\"]"),
        false => format!(".{key}"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Word,
    Number,
    Text,
    Sign,
}

#[derive(Debug, Clone, Copy)]
struct Token {
    kind: Kind,
    start: usize,
    end: usize,
}

/// A part of the calculation that was found right.
struct Node {
    sort: Sort,
    /// What the library is to run for it.
    tree: IdedExpr,
    /// The keys that lead to it, if it is a field (or things out of a list field).
    path: Vec<String>,
    /// What messages call it.
    label: String,
    start: usize,
    end: usize,
}

/// `x` in `list.filter(x, …)`.
struct Loop {
    name: String,
    sort: Sort,
    path: Vec<String>,
    label: String,
}

struct Checker<'a> {
    source: &'a str,
    entry: &'a Shape,
    tokens: Vec<Token>,
    /// Token of an opening bracket → token of its closing one.
    closing: HashMap<usize, usize>,
    info: SourceInfo,
    loops: Vec<Loop>,
    uses: Vec<Vec<String>>,
    places: Vec<Place>,
    mistakes: Vec<Mistake>,
}

impl<'a> Checker<'a> {
    fn new(source: &'a str, entry: &'a Shape) -> Self {
        Checker {
            source,
            entry,
            tokens: Vec::new(),
            closing: HashMap::new(),
            info: SourceInfo::default(),
            loops: Vec::new(),
            uses: Vec::new(),
            places: Vec::new(),
            mistakes: Vec::new(),
        }
    }

    fn check(&mut self) -> Option<Node> {
        let all = self.source.len();
        if self.source.trim().is_empty() {
            return self.mistake(0, all, "There is nothing here yet.");
        }
        if longer(self.source, CHARACTERS) {
            return self.mistake(0, all, too_long(self.source));
        }
        self.scan();
        self.words();
        if !self.mistakes.is_empty() {
            return None;
        }
        let tree = self.parse()?;
        if depth(&tree) > DEPTH {
            return self.too_deep();
        }
        let node = self.walk(&tree)?;
        self.single(node)
    }

    /// Splits the text into words, numbers, texts and signs, before the library sees it.
    fn scan(&mut self) {
        let source = self.source;
        let mut open: Vec<usize> = Vec::new();
        // How many of the same sign stand before a value, one right after the other.
        let mut alike = 0;
        let mut at = 0;
        while let Some(c) = source[at..].chars().next() {
            let rest = &source[at..];
            let until = |stop: &dyn Fn(char) -> bool| rest.find(stop).unwrap_or(rest.len());
            let (kind, length) = match c {
                ' ' | '\t' | '\r' | '\n' => {
                    at += 1;
                    continue;
                }
                '0'..='9' => {
                    let digit_after = |i| rest[i..].starts_with(|c: char| c.is_ascii_digit());
                    let part = |(i, c)| in_word(c) || c == '.' || c == ',' && digit_after(i + 1);
                    let end = rest.char_indices().find(|at| !part(*at));
                    (Kind::Number, end.map_or(rest.len(), |at| at.0))
                }
                c if in_word(c) => (Kind::Word, until(&|c| !in_word(c))),
                '"' | '\'' => match closing_quote(rest) {
                    Some(length) => (Kind::Text, length),
                    None => {
                        self.mistake::<()>(at, source.len(), "The closing quote is missing.");
                        return;
                    }
                },
                c if let Some((_, closing)) = QUOTES.iter().find(|q| q.0 == c) => {
                    let after = &rest[c.len_utf8()..];
                    // The apostrophe in “don’t” closes nothing.
                    let text = after.match_indices(*closing).find_map(|(i, sign)| {
                        let end = !after[i + sign.len()..].starts_with(in_word);
                        end.then_some((&after[..i], i + sign.len()))
                    });
                    let whole = c.len_utf8() + text.map_or(0, |t| t.1);
                    // French puts spaces inside the marks.
                    let instead = text.map(|(text, _)| match c {
                        '«' => quoted(text.trim()),
                        _ => quoted(text),
                    });
                    self.mistake_instead::<()>(
                        at,
                        at + whole,
                        "Text stands in straight quotes: \"…\".",
                        instead.filter(|text| !text.contains(['\n', '\r'])),
                    );
                    at += whole;
                    continue;
                }
                _ => {
                    let long = LONG_SIGNS.iter().find(|sign| rest.starts_with(**sign));
                    (Kind::Sign, long.map_or(c.len_utf8(), |sign| sign.len()))
                }
            };
            let token = Token {
                kind,
                start: at,
                end: at + length,
            };
            let text = &source[token.start..token.end];
            let before = self.tokens.last().copied();
            let number = self.tokens.len();
            self.tokens.push(token);
            at = token.end;
            let sign_before = before.map(|b| &source[b.start..b.end]);
            let begins = before.is_none_or(|b| b.kind == Kind::Sign)
                && !matches!(sign_before, Some(")" | "]"));
            alike = match text {
                "!" | "-" if begins && alike > 0 && sign_before == Some(text) => alike + 1,
                "!" | "-" if begins => 1,
                _ => 0,
            };
            match (kind, text) {
                (Kind::Number, _) if !is_number(text) => {
                    let message = "Numbers are written like 12 or 1.5, with at most 15 digits.";
                    let (message, instead) = match without_comma(text) {
                        Some((number, how)) => (format!("Write {number}, {how}."), Some(number)),
                        None => (message.to_string(), None),
                    };
                    self.mistake_instead::<()>(token.start, token.end, message, instead);
                }
                // The library would take r"…", b"…" and """…""" for other sorts of text.
                (Kind::Text, _)
                    if before.is_some_and(|b| matches!(b.kind, Kind::Text | Kind::Word)) =>
                {
                    self.unreadable::<()>(token.start);
                }
                // Other escapes surprise: C:\temp would hold a tab.
                (Kind::Text, _) if let Some(instead) = plain_backslashes(text) => {
                    self.mistake_instead::<()>(
                        token.start,
                        token.end,
                        "In a text, write \\\\ for one \\.",
                        Some(instead),
                    );
                }
                // The library leaves out such pairs, and with them the check of what they stand before.
                (Kind::Sign, "!" | "-") if alike == 2 => {
                    let start = before.map_or(token.start, |b| b.start);
                    self.mistake::<()>(
                        start,
                        token.end,
                        format!("Two {text} in a row cancel each other out. Leave both out."),
                    );
                }
                (Kind::Sign, "(" | "[") => {
                    open.push(number);
                    if open.len() == BRACKETS + 1 {
                        self.mistake::<()>(
                            token.start,
                            token.end,
                            format!("There are more than {BRACKETS} brackets inside one another."),
                        );
                    }
                }
                (Kind::Sign, ")" | "]") => {
                    let fits = open.last().is_some_and(|o| {
                        (&source[self.tokens[*o].start..][..1] == "(") == (text == ")")
                    });
                    if !fits {
                        self.mistake::<()>(
                            token.start,
                            token.end,
                            format!("There is no opening bracket for this {text}."),
                        );
                        return;
                    }
                    self.closing.extend(open.pop().map(|o| (o, number)));
                }
                (Kind::Sign, ".") => {
                    let after_name = before.is_some_and(|b| {
                        b.kind == Kind::Word || matches!(&source[b.start..b.end], ")" | "]")
                    });
                    let name = source[at..].trim_start().starts_with(in_word);
                    if !after_name || !name {
                        self.unreadable::<()>(token.start);
                    }
                }
                (
                    Kind::Sign,
                    "+" | "-" | "*" | "/" | "<" | ">" | "!" | "?" | ":" | "," | "==" | "!=" | "<="
                    | ">=" | "&&" | "||",
                )
                | (Kind::Number | Kind::Text | Kind::Word, _) => {}
                (Kind::Sign, _) => {
                    self.meant(token);
                }
            }
        }
        if let Some(o) = open.last() {
            let bracket = match &source[self.tokens[*o].start..][..1] {
                "(" => ")",
                _ => "]",
            };
            self.mistake::<()>(
                source.len(),
                source.len(),
                format!("A closing bracket {bracket} is missing at the end."),
            );
        }
    }

    fn meant(&mut self, token: Token) {
        let text = &self.source[token.start..token.end];
        match MEANT.iter().find(|m| m.0 == text) {
            Some((_, instead)) => self.mistake_instead::<()>(
                token.start,
                token.end,
                format!("Write {instead} instead of {text}."),
                Some(instead.to_string()),
            ),
            None => self.mistake(
                token.start,
                token.end,
                format!("“{text}” can't be used in a calculation."),
            ),
        };
    }

    /// Words that can't be right: labels typed for keys ("Age at death"), and those of other languages.
    fn words(&mut self) {
        let source = self.source;
        let texts: Vec<&str> = self
            .tokens
            .iter()
            .map(|t| &source[t.start..t.end])
            .collect();
        let before = |i: usize, n: usize| i.checked_sub(n).map_or("", |i| texts[i]);
        let loop_names: HashSet<&str> = (0..texts.len())
            .filter(|i| {
                before(*i, 1) == "(" && LOOPS.contains(&before(*i, 2)) && before(*i, 3) == "."
            })
            .map(|i| texts[i])
            .collect();
        let mut done = 0;
        for (i, token) in self.tokens.clone().into_iter().enumerate() {
            let word = texts[i];
            // "2nd title" begins with what looks like a number.
            let digit = token.kind == Kind::Number;
            if !(token.kind == Kind::Word || digit) || token.start < done {
                continue;
            }
            let of_entry = before(i, 1) == "." && before(i, 2) == "entry" && before(i, 3) != ".";
            if before(i, 1) == "." {
                if RESERVED.contains(&word) {
                    self.mistake_instead::<()>(
                        self.tokens[i - 1].start,
                        token.end,
                        format!(
                            "“{word}” is a word of the language, so this field is written {}.",
                            member(word)
                        ),
                        Some(member(word)),
                    );
                    continue;
                }
                if !of_entry && !word.is_ascii() {
                    let message = format!("There is no field called “{word}” here.");
                    self.mistake::<()>(token.start, token.end, message);
                }
                if !of_entry || self.entry.names.contains_key(word) {
                    continue;
                }
            } else if before(i, 1) == "(" && loop_names.contains(word) {
                // Other places of the same name need no message of their own.
                let taken = RESERVED.contains(&word) || NOT_FOR_LOOPS.contains(&word);
                if taken {
                    let message =
                        format!("“{word}” is a word of the language. Take another name here.");
                    self.mistake::<()>(token.start, token.end, message);
                } else if !word.is_ascii() {
                    let message =
                        format!("A name like “{word}” can only have the letters a to z here.");
                    self.mistake::<()>(token.start, token.end, message);
                }
                continue;
            } else if word == "entry"
                || word == "true"
                || word == "false"
                || loop_names.contains(word)
            {
                continue;
            }
            // "in" typed for the language's own, though a field may be called so.
            let names = self
                .entry
                .names
                .iter()
                .filter(|_| !RESERVED.contains(&word));
            let labels = names.filter_map(|(key, (label, _))| {
                let end = match before_label(&source[token.start..], label) {
                    Some(length) => token.start + length,
                    None if word == key => token.end,
                    None => return None,
                };
                // Alone, a number is one, and a name before a bracket is a function's.
                let alone = is_number(word) || !of_entry && texts.get(i + 1) == Some(&"(");
                (end > token.end || !alone).then_some((end, key))
            });
            if let Some((end, key)) = labels.max_by_key(|l| l.0) {
                let whole = format!("entry{}", member(key));
                let (start, instead) = match of_entry {
                    true => self.other_key(i - 1, key),
                    false => (token.start, whole.clone()),
                };
                // A label's own signs ("Bishop's seat") aren't mistakes of their own.
                let (from, to) = (self.utf16(start), self.utf16(end));
                self.mistakes.retain(|m| m.start < from || m.start >= to);
                self.mistake_instead::<()>(
                    start,
                    end,
                    format!("Did you mean {whole}?"),
                    Some(instead),
                );
                done = end;
                continue;
            }
            match word {
                _ if digit => {}
                _ if of_entry && !word.is_ascii() => {
                    let message = format!("{} has no field called “{word}”.", self.entry.what);
                    self.mistake::<()>(token.start, token.end, message);
                }
                _ if of_entry || texts.get(i + 1) == Some(&"(") && word.is_ascii() => {}
                "and" | "or" | "not" => self.meant(token),
                "if" | "then" | "else" => {
                    self.mistake::<()>(
                        token.start,
                        token.end,
                        format!("“{word}” isn't used here. For one thing or another write: condition ? one : other."),
                    );
                }
                "in" => {
                    self.mistake::<()>(
                        token.start,
                        token.end,
                        "“in” isn't used here. Compare with == and put || between the comparisons.",
                    );
                }
                "null" => {
                    self.mistake::<()>(
                        token.start,
                        token.end,
                        "“null” isn't used here. has(…) asks whether something is filled in.",
                    );
                }
                _ if !word.is_ascii() => {
                    self.nothing_called::<()>(token.start, token.end);
                }
                _ => {}
            }
        }
    }

    fn parse(&mut self) -> Option<IdedExpr> {
        let source = self.source;
        // Without the library's macros: `filter` and its like stay the calls they are written as.
        let parser = Env::default()
            .with_optional_support(false)
            .parser()
            .max_recursion_depth(DEPTH as u16);
        let errors = match parser.parse_with_source_info(source) {
            Ok((tree, info)) => {
                self.info = info;
                return Some(tree);
            }
            Err(e) => e.errors,
        };
        if errors.iter().any(|e| e.msg.starts_with("Recursion limit")) {
            return self.too_deep();
        }
        let (line, column) = errors.first().map_or((1, 1), |e| e.pos);
        let line_start: usize = source
            .split_inclusive('\n')
            .take((line - 1).max(0) as usize)
            .map(str::len)
            .sum();
        let at = source[line_start..]
            .char_indices()
            .nth((column - 1).max(0) as usize)
            .map_or(source.len(), |(i, _)| line_start + i);
        match source[at..].trim().is_empty() {
            true => self.mistake(
                source.len(),
                source.len(),
                "Something is missing at the end.",
            ),
            false => self.unreadable(at),
        }
    }

    // ---- Mistakes ----

    fn utf16(&self, byte: usize) -> u32 {
        self.source[..byte].encode_utf16().count() as u32
    }

    fn mistake<T>(&mut self, start: usize, end: usize, message: impl Into<String>) -> Option<T> {
        self.mistake_instead(start, end, message, None)
    }

    fn mistake_instead<T>(
        &mut self,
        start: usize,
        end: usize,
        message: impl Into<String>,
        instead: Option<String>,
    ) -> Option<T> {
        self.mistakes.push(Mistake {
            start: self.utf16(start),
            end: self.utf16(end),
            message: message.into(),
            instead,
        });
        None
    }

    fn unreadable<T>(&mut self, start: usize) -> Option<T> {
        let rest = short(self.source[start..].trim());
        self.mistake(
            start,
            self.source.len(),
            format!("This can't be read from here on: {rest}"),
        )
    }

    fn too_deep<T>(&mut self) -> Option<T> {
        self.mistake(
            0,
            self.source.len(),
            "This has too many steps inside one another. Make it shorter, or split it into two fields.",
        )
    }

    fn nothing_called<T>(&mut self, start: usize, end: usize) -> Option<T> {
        let name = &self.source[start..end];
        let message = match name {
            "today" | "now" => format!(
                "There is nothing called “{name}”. Your world has no present day yet; name a year instead."
            ),
            _ => format!(
                "There is nothing called “{name}”. A field is written entry.field, and text stands in quotes."
            ),
        };
        self.mistake(start, end, message)
    }

    /// Refuses what is more than one value, wherever one is needed.
    fn single(&mut self, node: Node) -> Option<Node> {
        let label = &node.label;
        let message = match &node.sort {
            Sort::List(_) => {
                format!(
                    "{label} is a list. count(…) says how many it has, and sum(…) adds numbers up."
                )
            }
            Sort::Entry(shape) if is_date_field(shape) => {
                format!("{label} has a start and an end. Write .from or .to after it.")
            }
            Sort::Entry(_) if node.path.is_empty() => {
                format!(
                    "{label} is the whole entry. Say what to take from it, for example {label}._name."
                )
            }
            Sort::Entry(_) => {
                format!(
                    "{label} is a whole entry. Say what to take from it, for example its name: ._name."
                )
            }
            _ => return Some(node),
        };
        self.mistake(node.start, node.end, message)
    }

    /// `who` needs a value of this sort.
    fn expect(&mut self, node: Node, sort: &Sort, who: &str) -> Option<Node> {
        if discriminant(&node.sort) == discriminant(sort) {
            return Some(node);
        }
        let node = match sort {
            Sort::List(_) => node,
            _ => self.single(node)?,
        };
        let message = format!(
            "{who} needs {}, but {} is {}.",
            named(sort),
            node.label,
            named(&node.sort)
        );
        self.mistake(node.start, node.end, message)
    }

    // ---- The walk over the tree ----

    /// The token the library gives as this part's place: a sign, a name, or the bracket after a function.
    fn token(&self, e: &IdedExpr) -> usize {
        let byte = self.info.offset_for(e.id).map_or(0, |o| o.0 as usize);
        self.tokens.partition_point(|t| t.start < byte)
    }

    /// The end of the bracket this token opens.
    fn closed(&self, token: usize) -> usize {
        let last = self.closing.get(&token).copied().unwrap_or(token);
        self.tokens[last].end
    }

    /// Where to put another key after the point or square bracket `token`, and what to write there.
    fn other_key(&self, token: usize, key: &str) -> (usize, String) {
        let (sign, name) = (self.tokens[token], self.tokens[token + 1]);
        match name.kind {
            Kind::Text => (name.start, format!("\"{key}\"")),
            _ if RESERVED.contains(&key) => (sign.start, member(key)),
            _ => (name.start, key.to_string()),
        }
    }

    fn node(&self, sort: Sort, tree: IdedExpr, start: usize, end: usize) -> Node {
        Node {
            sort,
            tree,
            path: Vec::new(),
            label: short(&self.source[start..end]),
            start,
            end,
        }
    }

    /// With the brackets around it, which the tree doesn't have; those of a function aren't its own.
    fn in_brackets(&self, mut node: Node) -> Node {
        let mut first = self.tokens.partition_point(|t| t.start < node.start);
        while let Some(open) = first.checked_sub(1) {
            let of_function = open > 0 && self.tokens[open - 1].kind == Kind::Word;
            let around = self.closing.get(&open).is_some_and(|close| {
                let inside = self.tokens[*close - 1].end == node.end;
                inside && self.source[self.tokens[open].start..].starts_with('(')
            });
            if of_function || !around {
                break;
            }
            (node.start, node.end) = (self.tokens[open].start, self.closed(open));
            first = open;
        }
        if node.path.is_empty() {
            node.label = short(&self.source[node.start..node.end]);
        }
        node
    }

    fn walk(&mut self, e: &IdedExpr) -> Option<Node> {
        let node = self.walk_inside(e)?;
        Some(self.in_brackets(node))
    }

    fn walk_inside(&mut self, e: &IdedExpr) -> Option<Node> {
        let token = self.tokens[self.token(e)];
        let c = match &e.expr {
            Expr::Literal(literal) => {
                let (sort, value) = match literal {
                    LiteralValue::Double(n) => (Sort::Number, number(*n.inner())),
                    LiteralValue::Int(n) => (Sort::Number, number(*n.inner() as f64)),
                    LiteralValue::String(s) => (Sort::Text, text(s.inner())),
                    LiteralValue::Boolean(b) => (Sort::YesNo, yes_no(*b.inner())),
                    _ => return self.unreadable(token.start),
                };
                // The library has the minus of -5 in the number.
                let negative = match literal {
                    LiteralValue::Double(n) => n.inner().is_sign_negative(),
                    LiteralValue::Int(n) => *n.inner() < 0,
                    _ => false,
                };
                let start = match negative {
                    true => self.tokens[self.token(e) - 1].start,
                    false => token.start,
                };
                return Some(self.node(sort, value, start, token.end));
            }
            Expr::Ident(name) if name == "entry" => {
                let sort = Sort::Entry(self.entry.clone());
                return Some(self.node(sort, ident(ENTRY), token.start, token.end));
            }
            Expr::Ident(name) => {
                let Some(l) = self.loops.iter().find(|l| l.name == *name) else {
                    return self.nothing_called(token.start, token.end);
                };
                return Some(Node {
                    sort: l.sort.clone(),
                    tree: ident(&loop_name(name)),
                    path: l.path.clone(),
                    label: l.label.clone(),
                    start: token.start,
                    end: token.end,
                });
            }
            Expr::Select(_) => return self.field(e),
            Expr::Call(c) => c,
            _ => return self.unreadable(token.start),
        };
        let args = c.args.as_slice();
        if c.target.is_none() && SIGNS.contains(&c.func_name.as_str()) {
            return match (c.func_name.as_str(), args) {
                (operators::INDEX, _) => self.field(e),
                (operators::CONDITIONAL, [condition, one, other]) => {
                    self.choice(condition, one, other)
                }
                (sign @ (operators::LOGICAL_NOT | operators::NEGATE), [a]) => {
                    let (sort, who) = match sign {
                        operators::NEGATE => (Sort::Number, "-"),
                        _ => (Sort::YesNo, "!"),
                    };
                    let a = self.walk(a)?;
                    let a = self.expect(a, &sort, who)?;
                    let tree = call(sign, vec![a.tree]);
                    Some(self.node(sort, tree, token.start, a.end))
                }
                (sign, [a, b]) => self.pair(sign, a, b),
                _ => self.unreadable(token.start),
            };
        }
        self.function(e, c)
    }

    fn choice(&mut self, condition: &IdedExpr, one: &IdedExpr, other: &IdedExpr) -> Option<Node> {
        let condition = self
            .walk(condition)
            .and_then(|n| self.expect(n, &Sort::YesNo, "What stands before ?"));
        let one = self.walk(one).and_then(|n| self.single(n));
        let other = self.walk(other).and_then(|n| self.single(n));
        let (condition, one, other) = (condition?, one?, other?);
        if !alike(&one.sort, &other.sort) {
            let message = match (&one.sort, &other.sort) {
                (Sort::Choice(_), Sort::Choice(_)) => format!(
                    "{} and {} have different options, so they can't stand on both sides of the :.",
                    one.label, other.label
                ),
                _ => format!(
                    "{} is {} and {} is {}. Both sides of the : have to be of the same sort.",
                    one.label,
                    named(&one.sort),
                    other.label,
                    named(&other.sort)
                ),
            };
            return self.mistake(one.start, other.end, message);
        }
        let (start, end) = (condition.start, other.end);
        let tree = call(
            operators::CONDITIONAL,
            vec![condition.tree, one.tree, other.tree],
        );
        Some(self.node(one.sort, tree, start, end))
    }

    fn pair(&mut self, sign: &str, left: &IdedExpr, right: &IdedExpr) -> Option<Node> {
        let a = self.walk(left).and_then(|n| self.single(n));
        let b = self.walk(right).and_then(|n| self.single(n));
        let (a, b) = (a?, b?);
        let equality = matches!(sign, operators::EQUALS | operators::NOT_EQUALS);
        if equality {
            // An option is written as text; this is where a wrong one shows.
            let options = match (&a.sort, &b.sort, literal(left), literal(right)) {
                (Sort::Choice(o), Sort::Text, _, text) => Some((o, &a, &b, text)),
                (Sort::Text, Sort::Choice(o), text, _) => Some((o, &b, &a, text)),
                _ => None,
            };
            if let Some((options, choice, other, text)) = options {
                let Some(text) = text else {
                    let message = format!(
                        "{} is a choice, so compare it with one of its options in quotes. {}",
                        choice.label,
                        listed(options)
                    );
                    return self.mistake(other.start, other.end, message);
                };
                if !options.iter().any(|o| o.key == text) {
                    let by_label = options.iter().find(|o| same_words(&o.label, text));
                    let instead = by_label.map(|o| quoted(&o.key));
                    let message = format!(
                        "{} has no option “{text}”. {}",
                        choice.label,
                        listed(options)
                    );
                    return self.mistake_instead(other.start, other.end, message, instead);
                }
                let (start, end) = (a.start, b.end);
                let tree = call(sign, vec![a.tree, b.tree]);
                return Some(self.node(Sort::YesNo, tree, start, end));
            }
        }
        let (allowed, sort, not): (&[Sort], _, _) = match sign {
            operators::ADD => (&[Sort::Number, Sort::Text], a.sort.clone(), "added"),
            operators::SUBSTRACT => (&[Sort::Number], Sort::Number, "subtracted"),
            operators::MULTIPLY => (&[Sort::Number], Sort::Number, "multiplied"),
            operators::DIVIDE => (&[Sort::Number], Sort::Number, "divided"),
            operators::LOGICAL_AND => (&[Sort::YesNo], Sort::YesNo, "joined with &&"),
            operators::LOGICAL_OR => (&[Sort::YesNo], Sort::YesNo, "joined with ||"),
            _ if equality => (&[], Sort::YesNo, "compared"),
            _ => (&[Sort::Number, Sort::Date], Sort::YesNo, "put in order"),
        };
        if !alike(&a.sort, &b.sort) || !(equality || allowed.contains(&a.sort)) {
            let mut message = match (named(&a.sort), named(&b.sort)) {
                (_, y) if equality && y == named(&a.sort) => {
                    format!("{} and {} have different options", a.label, b.label)
                }
                (x, y) if x == y => {
                    format!("{} and {} are both {}", a.label, b.label, plural(&a.sort))
                }
                (x, y) => format!("{} is {x} and {} is {y}", a.label, b.label),
            };
            message += &format!(", so they can't be {not}.");
            if a.sort == Sort::Date && b.sort == Sort::Date {
                message += " years(…) and days(…) give the time between two dates.";
            }
            return self.mistake(a.start, b.end, message);
        }
        let (start, end) = (a.start, b.end);
        // Ours where the library's answer isn't good enough: "about", 0.1 + 0.2, and dividing by zero.
        let own = matches!(a.sort, Sort::Number | Sort::Date);
        let tree = match own {
            true if sort == Sort::YesNo => {
                call(COMPARE, vec![ident(RUN), text(sign), a.tree, b.tree])
            }
            true => call(RECKON, vec![text(sign), a.tree, b.tree]),
            false => call(sign, vec![a.tree, b.tree]),
        };
        Some(self.node(sort, tree, start, end))
    }

    /// `entry.house.words`, and its like.
    fn field(&mut self, e: &IdedExpr) -> Option<Node> {
        let node = self.select(e)?;
        if !self.uses.contains(&node.path) {
            self.uses.push(node.path.clone());
        }
        Some(node)
    }

    fn select(&mut self, e: &IdedExpr) -> Option<Node> {
        let token = self.token(e);
        let (of, key) = match &e.expr {
            Expr::Select(s) => (&*s.operand, s.field.as_str()),
            Expr::Call(c) if c.func_name == operators::INDEX => match c.args.as_slice() {
                [of, key] if literal(key).is_some() => (of, literal(key)?),
                _ => {
                    return self.mistake(
                        self.tokens[token].start,
                        self.closed(token),
                        "Between square brackets stands a field's key in quotes: entry[\"in\"].",
                    );
                }
            },
            _ => return self.walk(e),
        };
        let of = self.select(of)?;
        let of = self.in_brackets(of);
        // `.key` begins at the point, `"key"` inside the brackets.
        let dotted = matches!(&e.expr, Expr::Select(_));
        let name = self.tokens[token + 1];
        let (start, end) = match dotted {
            true => (self.tokens[token].start, name.end),
            false => (name.start, name.end),
        };
        let Sort::Entry(shape) = &of.sort else {
            let message = match &of.sort {
                Sort::List(_) => format!(
                    "{} is a list, so say which: for example with .filter(x, …) or .map(x, x.{key}).",
                    of.label
                ),
                sort => format!(
                    "{} is {}, so nothing can be taken from it.",
                    of.label,
                    named(sort)
                ),
            };
            return self.mistake(start, end, message);
        };
        let Some((label, sort)) = shape.names.get(key) else {
            let by_label = shape.names.iter().find(|(_, (l, _))| same_words(l, key));
            if let Some((right, _)) = by_label {
                let message = format!("Did you mean {right}?");
                let (start, instead) = self.other_key(token, right);
                return self.mistake_instead(start, end, message, Some(instead));
            }
            if let Some(why) = shape.refused.get(key) {
                return self.mistake(name.start, end, why.clone());
            }
            if is_date_field(shape) {
                let message = format!("{} has only .from and .to.", of.label);
                return self.mistake(start, end, message);
            }
            let mut message = format!("{} has no field called “{key}”.", shape.what);
            let own = match key {
                "died" | "death" | "ended" | "end" | "until" => {
                    Some(("_to", "The day an entry ends is its own date"))
                }
                "born" | "birth" | "began" | "start" | "founded" => {
                    Some(("_from", "The day an entry begins is its own date"))
                }
                "called" | "title" => Some(("_name", "What an entry is called has its own field")),
                _ => None,
            };
            let own = own.and_then(|(key, why)| Some((key, why, &shape.names.get(key)?.0)));
            let instead = own.map(|(right, why, label)| {
                message += &format!(" {why}, {label}.");
                self.other_key(token, right).1
            });
            return self.mistake_instead(name.start, end, message, instead);
        };
        let mut path = of.path;
        path.push(key.to_string());
        self.places.push(Place {
            path: path.clone(),
            start,
            end,
        });
        Some(Node {
            label: match path.len() {
                1 => label.clone(),
                _ => inside(&of.label, label),
            },
            sort: sort.clone(),
            tree: node(Expr::Select(SelectExpr {
                operand: Box::new(of.tree),
                field: key.to_string(),
                test: false,
            })),
            path,
            start: of.start,
            end: if dotted { end } else { self.closed(token) },
        })
    }

    fn function(&mut self, e: &IdedExpr, c: &CallExpr) -> Option<Node> {
        let bracket = self.token(e);
        let name = self.tokens[bracket.saturating_sub(1)];
        let end = self.closed(bracket);
        let word = c.func_name.as_str();
        let Some((word, usage)) = FUNCTIONS.iter().find(|f| f.0 == word) else {
            let near = FUNCTIONS.iter().find(|f| f.0.eq_ignore_ascii_case(word));
            let near = match word {
                "size" | "length" | "len" if c.target.is_none() => Some("count"),
                _ => near.map(|f| f.0),
            };
            return match near {
                Some(near) => self.mistake_instead(
                    name.start,
                    name.end,
                    format!("Did you mean {near}?"),
                    Some(near.to_string()),
                ),
                None => self.nothing_called(name.start, name.end),
            };
        };
        let usage = format!("{word} is written like this: {usage}.");
        if let (true, Some(list), [x, body]) = (LOOPS.contains(word), &c.target, c.args.as_slice())
        {
            return self.each(word, list, x, body, end, usage);
        }
        if LOOPS.contains(word) || c.target.is_some() {
            return self.mistake(name.start, end, usage);
        }
        let (sort, tree) = match (*word, c.args.as_slice()) {
            ("has", [a]) if is_field(a) => {
                let a = self.field(a)?;
                if a.sort == Sort::YesNo {
                    let message =
                        format!("{} is always yes or no, so it needs no has(…).", a.label);
                    return self.mistake(a.start, a.end, message);
                }
                (Sort::YesNo, filled_in(&a.tree))
            }
            ("count" | "sum", [a]) => {
                let numbers = Sort::List(Box::new(Sort::Number));
                let a = self.walk(a)?;
                let a = self.expect(a, &numbers, word)?;
                if *word == "sum" && a.sort != numbers {
                    let message = format!(
                        "sum adds numbers up, and {} isn't a list of numbers. Pick one with .map(x, x.field).",
                        a.label
                    );
                    return self.mistake(a.start, a.end, message);
                }
                let tree = match self.entry.names.get(&a.path[0]) {
                    // The field too: with nothing in it there is no sum, but if a filter leaves nothing it is 0.
                    Some((label, _)) if *word == "sum" => {
                        let list = node(Expr::Select(SelectExpr {
                            operand: Box::new(ident(ENTRY)),
                            field: a.path[0].clone(),
                            test: false,
                        }));
                        call(SUM, vec![a.tree, list, text(label)])
                    }
                    _ => call(COUNT, vec![a.tree]),
                };
                (Sort::Number, tree)
            }
            ("years" | "days", [a, b]) => {
                let a = self.walk(a).and_then(|a| self.expect(a, &Sort::Date, word));
                let b = self.walk(b).and_then(|b| self.expect(b, &Sort::Date, word));
                let own = if *word == "years" { YEARS } else { DAYS };
                (Sort::Number, call(own, vec![ident(RUN), a?.tree, b?.tree]))
            }
            ("year", [a]) => {
                let a = self.walk(a)?;
                let a = self.expect(a, &Sort::Date, word)?;
                (Sort::Number, call(YEAR, vec![ident(RUN), a.tree]))
            }
            ("inYear", [a]) => {
                let a = self.walk(a)?;
                let a = self.expect(a, &Sort::Number, word)?;
                (Sort::Date, call(IN_YEAR, vec![ident(RUN), a.tree]))
            }
            _ => return self.mistake(name.start, end, usage),
        };
        Some(self.node(sort, tree, name.start, end))
    }

    /// `list.filter(x, body)` and its like, as the loop the library runs.
    fn each(
        &mut self,
        word: &str,
        list: &IdedExpr,
        x: &IdedExpr,
        body: &IdedExpr,
        end: usize,
        usage: String,
    ) -> Option<Node> {
        let list = self.walk(list)?;
        let list = self.expect(list, &Sort::List(Box::new(Sort::Number)), word)?;
        let Sort::List(of) = &list.sort else {
            return None;
        };
        let x_token = self.tokens[self.token(x)];
        let Expr::Ident(name) = &x.expr else {
            return self.mistake(x_token.start, x_token.end, usage);
        };
        if name == "entry" || self.loops.iter().any(|l| l.name == *name) {
            let message =
                format!("“{name}” already stands for something else. Take another name here.");
            return self.mistake(x_token.start, x_token.end, message);
        }
        self.loops.push(Loop {
            name: name.clone(),
            sort: (**of).clone(),
            path: list.path.clone(),
            label: list.label.clone(),
        });
        let inner = self.walk(body).and_then(|b| self.single(b));
        self.loops.pop();
        let inner = inner?;
        let result = || ident(ACCUMULATED);
        let several = |item| node(Expr::List(ListExpr::new(vec![item])));
        let var = loop_name(name);
        let (start, loop_cond, step, sort, path, label) = if word == "map" {
            // Only a field: so nothing can grow inside a loop.
            let field = inner.path.starts_with(&list.path) && inner.path.len() > list.path.len();
            if !(is_field(body) && field) {
                let message =
                    format!("map only picks a field, for example .map({name}, {name}._name).");
                return self.mistake(inner.start, inner.end, message);
            }
            let step = call(operators::ADD, vec![result(), several(inner.tree)]);
            let sort = Sort::List(Box::new(inner.sort));
            let none = node(Expr::List(ListExpr::default()));
            (none, yes_no(true), step, sort, inner.path, inner.label)
        } else {
            let inner = self.expect(inner, &Sort::YesNo, word)?;
            match word {
                "filter" => {
                    let more = call(operators::ADD, vec![result(), several(ident(&var))]);
                    let step = call(operators::CONDITIONAL, vec![inner.tree, more, result()]);
                    let none = node(Expr::List(ListExpr::default()));
                    (none, yes_no(true), step, list.sort, list.path, list.label)
                }
                "all" => {
                    let step = call(operators::LOGICAL_AND, vec![result(), inner.tree]);
                    let label = short(&self.source[list.start..end]);
                    (yes_no(true), result(), step, Sort::YesNo, Vec::new(), label)
                }
                _ => {
                    let step = call(operators::LOGICAL_OR, vec![result(), inner.tree]);
                    let go_on = call(operators::LOGICAL_NOT, vec![result()]);
                    let label = short(&self.source[list.start..end]);
                    (yes_no(false), go_on, step, Sort::YesNo, Vec::new(), label)
                }
            }
        };
        let tree = node(Expr::Comprehension(Box::new(ComprehensionExpr {
            iter_range: list.tree,
            iter_var: var,
            iter_var2: None,
            accu_var: ACCUMULATED.into(),
            accu_init: start,
            loop_cond,
            loop_step: step,
            result: result(),
        })));
        Some(Node {
            sort,
            tree,
            path,
            label,
            start: list.start,
            end,
        })
    }
}

fn in_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_number(text: &str) -> bool {
    let (whole, part) = text.split_once('.').unwrap_or((text, "0"));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    digits(whole) && digits(part) && text.bytes().filter(u8::is_ascii_digit).count() <= 15
}

/// "1,5" and "1,000" as numbers, and what was done to them.
fn without_comma(text: &str) -> Option<(String, &'static str)> {
    let parts: Vec<&str> = text.split(',').collect();
    let thousand = |part: &&str| part.split('.').next().is_some_and(|whole| whole.len() == 3);
    let (number, how) = match parts.as_slice() {
        [first, rest @ ..]
            if matches!(first.len(), 1..=3)
                && !first.starts_with('0')
                && !rest.is_empty()
                && rest.iter().all(thousand) =>
        {
            (parts.concat(), "without a comma")
        }
        [whole, part] if !part.contains('.') => (format!("{whole}.{part}"), "with a point"),
        _ => return None,
    };
    is_number(&number).then_some((number, how))
}

/// The text in quotes with \\ for each \ that stands before no quote, \ or n; `None` if there is no such one.
fn plain_backslashes(text: &str) -> Option<String> {
    let mut all = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        all.push(c);
        if c == '\\' {
            let next = chars.next()?;
            if !matches!(next, '\\' | '"' | '\'' | 'n') {
                all.push('\\');
            }
            all.push(next);
        }
    }
    (all != text).then_some(all)
}

/// The length of the text in quotes that `rest` begins with.
fn closing_quote(rest: &str) -> Option<usize> {
    let mut chars = rest.char_indices();
    let quote = chars.next()?.1;
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => _ = chars.next(),
            '\n' | '\r' => return None,
            _ if c == quote => return Some(i + 1),
            _ => {}
        }
    }
    None
}

/// The length of `label` if `rest` begins with it, as whole words and whatever its capitals.
fn before_label(rest: &str, label: &str) -> Option<usize> {
    let count = label.chars().count();
    let length = rest.char_indices().nth(count).map_or(rest.len(), |c| c.0);
    let whole = !label.ends_with(in_word) || !rest[length..].starts_with(in_word);
    (count > 0 && whole && same_words(&rest[..length], label)).then_some(length)
}

fn same_words(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn short(text: &str) -> String {
    match text.char_indices().nth(40) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text.to_string(),
    }
}

/// "Words" of "House", in messages.
fn inside(outer: &str, label: &str) -> String {
    format!("{outer}: {label}")
}

fn thousands(n: usize) -> String {
    format!("{},{:03}", n / 1000, n % 1000)
}

fn longer(text: &str, limit: usize) -> bool {
    text.chars().nth(limit).is_some()
}

/// "Epithet is …".
fn named(sort: &Sort) -> &'static str {
    match sort {
        Sort::Number => "a number",
        Sort::Text => "text",
        Sort::YesNo => "yes or no",
        Sort::Date => "a date",
        Sort::Choice(_) => "a choice",
        Sort::Entry(shape) if is_date_field(shape) => "a start and an end",
        Sort::Entry(_) => "an entry",
        Sort::List(_) => "a list",
    }
}

/// "Both are …".
fn plural(sort: &Sort) -> &'static str {
    match sort {
        Sort::Number => "numbers",
        Sort::Date => "dates",
        Sort::Choice(_) => "choices",
        sort => named(sort),
    }
}

fn is_date_field(shape: &Shape) -> bool {
    !shape.names.contains_key("_name")
}

fn alike(a: &Sort, b: &Sort) -> bool {
    match (a, b) {
        (Sort::Choice(x), Sort::Choice(y)) => x == y,
        _ => discriminant(a) == discriminant(b),
    }
}

/// `It has Female ("f") and Male ("m").`
fn listed(options: &[EnumOption]) -> String {
    let all: Vec<String> = options
        .iter()
        .map(|o| format!("{} ({})", o.label, quoted(&o.key)))
        .collect();
    match all.as_slice() {
        [] => "It has no options yet.".into(),
        [one] => format!("It has only {one}."),
        [first @ .., last] => format!("It has {} and {last}.", first.join(", ")),
    }
}

fn literal(e: &IdedExpr) -> Option<&str> {
    match &e.expr {
        Expr::Literal(LiteralValue::String(s)) => Some(s.inner()),
        _ => None,
    }
}

/// `x.key` or `x["key"]`.
fn is_field(e: &IdedExpr) -> bool {
    match &e.expr {
        Expr::Select(_) => true,
        Expr::Call(c) => c.func_name == operators::INDEX,
        _ => false,
    }
}

/// How many steps lie inside one another. Only for what the library read within its own, similar limit.
fn depth(e: &IdedExpr) -> usize {
    1 + match &e.expr {
        Expr::Select(s) => depth(&s.operand),
        Expr::Call(c) => c
            .args
            .iter()
            .chain(c.target.as_deref())
            .map(depth)
            .max()
            .unwrap_or(0),
        // Refused whatever is inside.
        _ => 0,
    }
}

// ---- What the library runs ----

fn node(expr: Expr) -> IdedExpr {
    IdedExpr { id: 0, expr }
}

fn ident(name: &str) -> IdedExpr {
    node(Expr::Ident(name.into()))
}

fn call(function: &str, args: Vec<IdedExpr>) -> IdedExpr {
    node(Expr::Call(CallExpr {
        func_name: function.into(),
        target: None,
        args,
    }))
}

fn number(n: f64) -> IdedExpr {
    node(Expr::Literal(LiteralValue::Double(n.into())))
}

fn text(s: &str) -> IdedExpr {
    node(Expr::Literal(LiteralValue::String(s.to_string().into())))
}

fn yes_no(b: bool) -> IdedExpr {
    node(Expr::Literal(LiteralValue::Boolean(b.into())))
}

/// Whether a field is filled in, and everything on the way to it.
fn filled_in(field: &IdedExpr) -> IdedExpr {
    let Expr::Select(s) = &field.expr else {
        return yes_no(true);
    };
    let here = call(HAS, vec![(*s.operand).clone(), text(&s.field)]);
    match &s.operand.expr {
        Expr::Select(_) => call(operators::LOGICAL_AND, vec![filled_in(&s.operand), here]),
        _ => here,
    }
}

// None of these can be typed: a name can't begin with @.
const ENTRY: &str = "@entry";
const RUN: &str = "@run";
const ACCUMULATED: &str = "@result";
const PLAIN: &str = "@plain";
const HAS: &str = "@has";
const COUNT: &str = "@count";
const SUM: &str = "@sum";
const RECKON: &str = "@reckon";
const COMPARE: &str = "@compare";
const YEARS: &str = "@years";
const DAYS: &str = "@days";
const YEAR: &str = "@year";
const IN_YEAR: &str = "@in_year";

fn loop_name(name: &str) -> String {
    format!("@each_{name}")
}

// How the reasons of `Outcome::Needs` and `Outcome::Failed` pass through the library: as a "function" that failed.
const MISSING: &str = "@missing";
const FAILED: &str = "@failed";

fn failed(message: &str) -> ExecutionError {
    ExecutionError::function_error(FAILED, message)
}

type Args<'b, 'v> = Vec<CowVal<'b, 'v>>;
type Worked<'b, 'v> = Result<CowVal<'b, 'v>, ExecutionError>;
type Function = for<'b, 'v> fn(Args<'b, 'v>) -> Worked<'b, 'v>;

static ENV: LazyLock<Arc<Env>> = LazyLock::new(|| {
    let mut env = Env::stdlib();
    env.set_options(RuntimeOptions::default().with_max_iterations(STEPS));
    let functions: [(&str, usize, Function); 10] = [
        (PLAIN, 1, plain),
        (HAS, 2, has),
        (COUNT, 1, count),
        (SUM, 3, sum),
        (RECKON, 3, reckon),
        (COMPARE, 4, compare),
        (YEARS, 3, |args| {
            between(args, |c, from, to| {
                c.years_between(from, to).unwrap_or(0) as f64
            })
        }),
        (DAYS, 3, |args| {
            between(args, |c, from, to| c.days_between(from, to) as f64)
        }),
        (YEAR, 2, year),
        (IN_YEAR, 2, in_year),
    ];
    for (name, args, run) in functions {
        let args: Vec<Type> = (0..args).map(|_| DYN_TYPE).collect();
        env.add_overload(name, name, args, run)
            .expect("names of our own can't be taken");
    }
    Arc::new(env)
});

fn arg<'a, 'b, 'v, T: StaticVal>(
    args: &'a Args<'b, 'v>,
    i: usize,
) -> Result<&'a T, ExecutionError> {
    args[i].downcast_ref::<T>().ok_or_else(|| failed(UNKNOWN))
}

/// Never infinite: that would go on through the calculation as if it were a number.
fn decimal<'b, 'v>(n: f64) -> Worked<'b, 'v> {
    match n.is_finite() {
        true => Ok(CowVal::owned(CelDouble::from(n))),
        false => Err(failed(TOO_LARGE)),
    }
}

/// A date as a value of the library's own, the only ones it hands back.
fn plain<'b, 'v>(args: Args<'b, 'v>) -> Worked<'b, 'v> {
    let day: &Day = arg(&args, 0)?;
    let parts: Vec<Box<dyn Val + 'v>> = vec![
        Box::new(CelInt::from(day.lo)),
        Box::new(CelInt::from(day.hi)),
    ];
    Ok(CowVal::owned(CelList::from(parts)))
}

fn has<'b, 'v>(args: Args<'b, 'v>) -> Worked<'b, 'v> {
    let of = args[0].as_indexer().ok_or_else(|| failed(UNKNOWN))?;
    let missing = match of.get(args[1].as_ref()) {
        Err(ExecutionError::FunctionError { function, .. }) => function == MISSING,
        Ok(value) => value
            .downcast_ref::<CelList>()
            .is_some_and(|list| list.inner().is_empty()),
        Err(_) => false,
    };
    Ok(CowVal::owned(CelBool::from(!missing)))
}

fn items<'a, 'v>(
    args: &'a Args<'_, 'v>,
    i: usize,
) -> Result<&'a [Box<dyn Val + 'v>], ExecutionError> {
    let list = args[i].downcast_ref::<CelList>();
    Ok(list.ok_or_else(|| failed(UNKNOWN))?.inner())
}

fn count<'b, 'v>(args: Args<'b, 'v>) -> Worked<'b, 'v> {
    decimal(items(&args, 0)?.len() as f64)
}

fn sum<'b, 'v>(args: Args<'b, 'v>) -> Worked<'b, 'v> {
    if items(&args, 1)?.is_empty() {
        return Err(ExecutionError::function_error(MISSING, sign(&args, 2)?));
    }
    let numbers = items(&args, 0)?
        .iter()
        .filter_map(|n| n.downcast_ref::<CelDouble>());
    decimal(numbers.map(|n| *n.inner()).sum())
}

fn reckon<'b, 'v>(args: Args<'b, 'v>) -> Worked<'b, 'v> {
    let (a, b): (&CelDouble, &CelDouble) = (arg(&args, 1)?, arg(&args, 2)?);
    let (a, b) = (*a.inner(), *b.inner());
    match sign(&args, 0)? {
        operators::ADD => decimal(a + b),
        operators::SUBSTRACT => decimal(a - b),
        operators::MULTIPLY => decimal(a * b),
        _ if b == 0.0 => Err(failed("This divides by zero.")),
        _ => decimal(a / b),
    }
}

fn sign<'a>(args: &'a Args, i: usize) -> Result<&'a str, ExecutionError> {
    let sign = args[i].downcast_ref::<CelString>();
    Ok(sign.ok_or_else(|| failed(UNKNOWN))?.inner())
}

/// Numbers and dates. `inYear(1101)` stands for the whole year here: a day of 1101 is `==` and `<=` to it, not
/// `<`; so only the years are compared. A date without its day is one unknown day: that is noted when it matters.
fn compare<'b, 'v>(args: Args<'b, 'v>) -> Worked<'b, 'v> {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let run: &Run = arg(&args, 0)?;
    let sign = sign(&args, 1)?;
    let holds = |order| match sign {
        operators::EQUALS => order == Equal,
        operators::NOT_EQUALS => order != Equal,
        operators::LESS => order == Less,
        operators::LESS_EQUALS => order != Greater,
        operators::GREATER => order == Greater,
        _ => order != Less,
    };
    let order = if let Some(a) = args[2].downcast_ref::<Day>() {
        let b: &Day = arg(&args, 3)?;
        let years = a.whole_year || b.whole_year;
        let exact = a.lo == a.hi && b.lo == b.hi;
        let place = |at| match (years, exact) {
            (true, _) => year_of(at, run).map(i128::from),
            (_, true) => Ok(i128::from(at)),
            // The last second of a day is still that day.
            _ => Ok(run.calendar.days_between(0, at)),
        };
        let ((a_first, a_last), (b_first, b_last)) =
            ((place(a.lo)?, place(a.hi)?), (place(b.lo)?, place(b.hi)?));
        let possible = [
            (a_first < b_last, Less),
            (a_first <= b_last && b_first <= a_last, Equal),
            (a_last > b_first, Greater),
        ];
        let mut answers = possible.iter().filter(|p| p.0).map(|p| holds(p.1));
        let one = answers.next();
        if answers.any(|other| Some(other) != one) {
            run.about.store(true, Ordering::Relaxed);
        }
        a_first.cmp(&b_first)
    } else {
        let (a, b): (&CelDouble, &CelDouble) = (arg(&args, 2)?, arg(&args, 3)?);
        let (a, b) = (*a.inner(), *b.inner());
        // For < and its like too, so that always exactly one of <, == and > holds.
        match a == b || rounded(a) == rounded(b) {
            true => Equal,
            false => a.total_cmp(&b),
        }
    };
    Ok(CowVal::owned(CelBool::from(holds(order))))
}

/// To 12 digits, so that 0.1 + 0.2 is 0.3. Not from where that would change whole numbers.
fn rounded(n: f64) -> f64 {
    match n.abs() >= 1e11 {
        true => n,
        false => format!("{n:.11e}").parse().unwrap_or(n),
    }
}

/// Counts from one date to another, and notes when a missing day could change the answer.
fn between<'b, 'v>(args: Args<'b, 'v>, counted: fn(&Counted, i64, i64) -> f64) -> Worked<'b, 'v> {
    let run: &Run = arg(&args, 0)?;
    let (from, to): (&Day, &Day) = (arg(&args, 1)?, arg(&args, 2)?);
    let c = &run.calendar;
    if counted(c, from.hi, to.lo) != counted(c, from.lo, to.hi) {
        run.about.store(true, Ordering::Relaxed);
    }
    decimal(counted(c, from.lo, to.lo))
}

fn year<'b, 'v>(args: Args<'b, 'v>) -> Worked<'b, 'v> {
    let (run, day): (&Run, &Day) = (arg(&args, 0)?, arg(&args, 1)?);
    let year = year_of(day.lo, run)?;
    if year != year_of(day.hi, run)? {
        run.about.store(true, Ordering::Relaxed);
    }
    decimal(year as f64)
}

// shortcut: in the calendar's own count of years, not that of its eras; no calendar with eras can be made yet (#25).
fn year_of(tick: i64, run: &Run) -> Result<i64, ExecutionError> {
    let date = run.calendar.date_at(tick);
    Ok(date.ok_or_else(|| failed(UNKNOWN))?.year)
}

fn in_year<'b, 'v>(args: Args<'b, 'v>) -> Worked<'b, 'v> {
    let (run, n): (&Run, &CelDouble) = (arg(&args, 0)?, arg(&args, 1)?);
    let n = *n.inner();
    if n.fract() != 0.0 {
        return Err(failed("inYear needs a whole year."));
    }
    let year = run.calendar.year_range(n as i64);
    let (lo, hi) = year.ok_or_else(|| failed(TOO_LARGE))?;
    Ok(CowVal::owned(Day {
        lo,
        hi,
        whole_year: true,
    }))
}

static OWN_TYPE: LazyLock<Type> = LazyLock::new(|| Type::new_opaque_type("sws"));

/// What our functions know of the run they belong to.
#[derive(Debug, Clone)]
struct Run {
    calendar: Arc<Counted>,
    about: Arc<AtomicBool>,
}

#[derive(Debug, Clone)]
struct Day {
    lo: i64,
    hi: i64,
    /// From `inYear`.
    whole_year: bool,
}

macro_rules! own_value {
    ($name:ident) => {
        impl Val for $name {
            fn get_type(&self) -> &Type {
                &OWN_TYPE
            }
            fn cel_type() -> &'static Type {
                &OWN_TYPE
            }
            fn clone_as_boxed<'v>(&self) -> Box<dyn Val + 'v> {
                Box::new(self.clone())
            }
            fn as_any(&self) -> Option<&dyn std::any::Any> {
                Some(self)
            }
        }
        impl StaticVal for $name {}
    };
}

own_value!(Run);
own_value!(Day);

/// An entry as the library sees it: read only where a calculation looks.
#[derive(Debug, Clone)]
struct Row<'a> {
    shape: &'a Shape,
    data: &'a BTreeMap<String, Datum>,
    /// What messages call it; empty for the entry itself.
    label: Arc<str>,
}

impl<'a> Row<'a> {
    fn value(&self, key: &str) -> Result<Box<dyn Val + 'a>, ExecutionError> {
        let Some((label, sort)) = self.shape.names.get(key) else {
            return Err(failed(UNKNOWN));
        };
        let label = || match self.label.is_empty() {
            true => label.clone(),
            false => inside(&self.label, label),
        };
        let datum = self.data.get(key);
        // Never ticked and "no" look the same on the page.
        if *sort == Sort::YesNo {
            let yes = datum == Some(&Datum::YesNo(true));
            return Ok(Box::new(CelBool::from(yes)));
        }
        match datum.and_then(|d| value(d, sort, &label)) {
            Some(value) => value,
            None if matches!(sort, Sort::List(_)) => Ok(Box::new(CelList::from(Vec::new()))),
            None => Err(ExecutionError::function_error(MISSING, label())),
        }
    }
}

/// `None` for a value of another sort than the field's (an import): it counts as not filled in.
fn value<'a>(
    datum: &'a Datum,
    sort: &'a Sort,
    label: &dyn Fn() -> String,
) -> Option<Result<Box<dyn Val + 'a>, ExecutionError>> {
    let value: Box<dyn Val + 'a> = match (datum, sort) {
        (Datum::Number(n), Sort::Number) if n.is_finite() => Box::new(CelDouble::from(*n)),
        (Datum::YesNo(b), Sort::YesNo) => Box::new(CelBool::from(*b)),
        (Datum::Text(s), Sort::Text) if longer(s, TEXT) => {
            return Some(Err(failed(&format!(
                "{} is longer than {} characters, too long for a calculation.",
                label(),
                thousands(TEXT)
            ))));
        }
        (Datum::Text(s), Sort::Text) => Box::new(CelString::from(s.as_str())),
        (Datum::Text(s), Sort::Choice(options)) if options.iter().any(|o| o.key == *s) => {
            Box::new(CelString::from(s.as_str()))
        }
        // One without an earliest or a latest moment counts as not filled in.
        (Datum::Date { lo, hi }, Sort::Date) if *lo != i64::MIN && *hi != i64::MAX => {
            Box::new(Day {
                lo: *lo,
                hi: *hi,
                whole_year: false,
            })
        }
        // A date field with neither end is one that isn't filled in.
        (Datum::Entry(data), Sort::Entry(shape))
            if is_date_field(shape)
                && !shape.names.iter().any(|(key, (_, sort))| {
                    data.get(key)
                        .is_some_and(|d| value(d, sort, label).is_some())
                }) =>
        {
            return None;
        }
        (Datum::Entry(data), Sort::Entry(shape)) => Box::new(Row {
            shape,
            data,
            label: label().into(),
        }),
        (Datum::List(all), Sort::List(of)) => {
            let name: Arc<str> = label().into();
            let mut values: Vec<Box<dyn Val + 'a>> = Vec::with_capacity(all.len());
            for item in all {
                values.push(match (item, &**of) {
                    (Datum::Entry(data), Sort::Entry(shape)) => Box::new(Row {
                        shape,
                        data,
                        label: name.clone(),
                    }),
                    (item, of) => match value(item, of, label)? {
                        Ok(value) => value,
                        Err(e) => return Some(Err(e)),
                    },
                });
            }
            Box::new(CelList::from(values))
        }
        _ => return None,
    };
    Some(Ok(value))
}

impl Val for Row<'_> {
    fn get_type(&self) -> &Type {
        &OWN_TYPE
    }
    fn cel_type() -> &'static Type {
        &OWN_TYPE
    }
    fn as_indexer<'b, 'v>(&'b self) -> Option<&'b (dyn Indexer + 'v)>
    where
        Self: 'v,
    {
        Some(self)
    }
    fn clone_as_boxed<'v>(&self) -> Box<dyn Val + 'v>
    where
        Self: 'v,
    {
        Box::new(self.clone())
    }
}

impl Indexer for Row<'_> {
    fn get<'b, 'v>(&'b self, key: &dyn Val) -> Worked<'b, 'v>
    where
        Self: 'v,
    {
        let key: &CelString = key.downcast_ref().ok_or_else(|| failed(UNKNOWN))?;
        Ok(CowVal::Owned(self.value(key.inner())?))
    }

    fn steal<'v>(self: Box<Self>, key: &dyn Val) -> Result<Box<dyn Val + 'v>, ExecutionError>
    where
        Self: 'v,
    {
        Ok(self.get(key)?.into_owned())
    }
}

#[cfg(test)]
mod tests;
