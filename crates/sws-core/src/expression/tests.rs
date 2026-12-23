use std::time::Instant;

use proptest::prelude::*;

use super::*;
use crate::calendar::Rules;

const YEAR: u32 = 360;

fn plain(days: u32) -> Arc<Counted> {
    Arc::new(Counted::new(Rules::plain_count(days)).unwrap())
}

/// That day, or some day of its year. The days are counted from the year 0 on.
fn on(calendar: &Counted, day: i64, only_year: bool) -> Datum {
    let at = day * 86_400;
    let (lo, hi) = match only_year {
        true => calendar.year_at(at).unwrap(),
        false => (at, at),
    };
    Datum::Date { lo, hi }
}

fn shape(what: &str, names: &[(&str, &str, Sort)]) -> Shape {
    let names = names.iter();
    Shape {
        what: what.into(),
        names: names
            .map(|(key, label, sort)| (key.to_string(), (label.to_string(), sort.clone())))
            .collect(),
        ..Shape::default()
    }
}

fn choice(options: &[(&str, &str)]) -> Sort {
    let options = options.iter();
    Sort::Choice(
        options
            .map(|(key, label)| EnumOption {
                key: key.to_string(),
                label: label.to_string(),
            })
            .collect(),
    )
}

fn span() -> Sort {
    let names = [("from", "From", Sort::Date), ("to", "To", Sort::Date)];
    Sort::Entry(shape("Date", &names))
}

fn person() -> Shape {
    let house = shape(
        "House",
        &[
            ("_name", "Name", Sort::Text),
            ("words", "Words", Sort::Text),
            ("founded", "Founded", span()),
        ],
    );
    let holding = shape(
        "Holding",
        &[
            ("_name", "Name", Sort::Text),
            ("_from", "From", Sort::Date),
            ("_to", "To", Sort::Date),
            ("income", "Income", Sort::Number),
            ("taxed", "Taxed", Sort::YesNo),
        ],
    );
    shape(
        "Person",
        &[
            ("_name", "Name", Sort::Text),
            ("_from", "From", Sort::Date),
            ("_to", "To", Sort::Date),
            ("reign", "Reign", span()),
            ("sex", "Sex", choice(&[("f", "Female"), ("m", "Male")])),
            ("rank", "Rank", choice(&[("king", "King")])),
            ("epithet", "Epithet", Sort::Text),
            ("motto", "Motto", Sort::Text),
            ("sons", "Sons", Sort::Number),
            ("girls", "Number of daughters", Sort::Number),
            ("in", "Inches", Sort::Number),
            ("alive", "Alive", Sort::YesNo),
            ("house", "House", Sort::Entry(house)),
            ("fiefs", "Fiefs", Sort::List(Box::new(Sort::Entry(holding)))),
        ],
    )
}

fn entry(data: &[(&str, Datum)]) -> Datum {
    let data = data.iter();
    Datum::Entry(data.map(|(k, v)| (k.to_string(), v.clone())).collect())
}

fn word(s: &str) -> Datum {
    Datum::Text(s.into())
}

fn day(year: i64, day: i64) -> Datum {
    on(&plain(YEAR), year * i64::from(YEAR) + day - 1, false)
}

fn in_a_year(year: i64) -> Datum {
    on(&plain(YEAR), year * i64::from(YEAR), true)
}

fn holding(name: &str, income: Option<f64>, taxed: bool) -> Datum {
    let mut data = vec![("_name", word(name)), ("taxed", Datum::YesNo(taxed))];
    data.extend(income.map(|n| ("income", Datum::Number(n))));
    entry(&data)
}

/// Edda, from "year 1055" to "year 1101 day 3". She has no epithet, no rank and no daughters filled in.
fn edda() -> Datum {
    entry(&[
        ("_name", word("Edda")),
        ("_from", in_a_year(1055)),
        ("_to", day(1101, 3)),
        ("reign", entry(&[("from", day(1080, 10))])),
        ("sex", word("f")),
        ("motto", word("Hold \"fast\"")),
        ("sons", Datum::Number(3.0)),
        ("in", Datum::Number(64.0)),
        ("house", entry(&[("_name", word("House Orren"))])),
        (
            "fiefs",
            Datum::List(vec![
                holding("Vail", Some(120.0), true),
                holding("Orren", Some(30.5), false),
                holding("Marsh", Some(9.5), true),
            ]),
        ),
    ])
}

/// The outcome in few words, to compare in a table.
fn told(source: &str, data: &Datum) -> String {
    let expression = match Expression::check(source, &person()) {
        Ok(e) => e,
        Err(mistakes) => {
            let all = mistakes.iter().map(|m| {
                let at = &source[m.start as usize..m.end as usize]; // only for sources in ASCII
                let instead = m.instead.as_ref().map(|i| format!(" => {i}"));
                format!("[{at}] {}{}", m.message, instead.unwrap_or_default())
            });
            return all.collect::<Vec<_>>().join("\n");
        }
    };
    match expression.run(data, &plain(YEAR)) {
        Outcome::Is { value, about } => {
            let about = if about { "about " } else { "" };
            match value {
                Datum::Number(n) => format!("{about}{n}"),
                Datum::Text(s) => format!("\"{s}\""),
                Datum::YesNo(b) => format!("{b}"),
                Datum::Date { lo, hi } => plain(YEAR).written_span(lo, hi).unwrap(),
                other => panic!("{source} gives {other:?}"),
            }
        }
        Outcome::Needs(labels) => format!("needs {}", labels.join(", ")),
        Outcome::Failed(why) => format!("failed: {why}"),
    }
}

fn table(rows: &[(&str, &str)]) {
    let edda = edda();
    let wrong: Vec<String> = rows
        .iter()
        .map(|(source, expected)| (source, expected, told(source, &edda)))
        .filter(|(_, expected, told)| *expected != told)
        .map(|(source, expected, told)| {
            format!("{source}\n  expected {expected}\n  got      {told}")
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn in_plain_words() {
    let rows = [
        (
            "years(entry._from, entry._to)",
            "Whole years from *From* to *To*.",
        ),
        (
            "days(entry.reign.from, entry._to)",
            "Days from the start of *Reign* to *To*.",
        ),
        (
            "years(entry._from, inYear(1100))",
            "Whole years from *From* to year 1100.",
        ),
        ("year(entry._from)", "The year of *From*."),
        ("entry.sons * 2", "*Sons* times 2."),
        (
            "(entry.sons + 1.5) * -entry.sons",
            "(*Sons* plus 1.5) times minus *Sons*.",
        ),
        ("entry.sons - (1 - 2)", "*Sons* minus (1 minus 2)."),
        ("entry.house.words", "The *Words* of *House*."),
        (
            "entry.house.founded.from",
            "The start of the *Founded* of *House*.",
        ),
        (
            "has(entry.epithet) ? entry._name + ' ' + entry.epithet : entry._name",
            "If *Epithet* is filled in, then *Name*, a space and *Epithet*; otherwise *Name*.",
        ),
        (
            "entry._name + ', ' + (entry.alive ? 'x' : '')",
            "*Name*, “, ” and (if *Alive* is yes, then “x”; otherwise nothing).",
        ),
        (
            "entry.sex == 'f' && !(entry.sons < 16 || entry.alive) ? 'a' : 'b'",
            "If *Sex* is Female and it isn't true that (*Sons* is less than 16 or *Alive* is yes), then “a”; otherwise “b”.",
        ),
        (
            "!has(entry.rank) || 'king' != entry.rank",
            "Whether *Rank* isn't filled in or King is not *Rank*.",
        ),
        (
            "(entry.sons > 1 || entry.alive) && !entry.alive",
            "Whether (*Sons* is more than 1 or *Alive* is yes) and *Alive* is no.",
        ),
        (
            "entry._from <= entry._to",
            "Whether *From* is not after *To*.",
        ),
        ("entry.alive", "*Alive*."),
        (
            "entry.alive ? true : false",
            "If *Alive* is yes, then yes; otherwise no.",
        ),
        ("count(entry.fiefs)", "The number of *Fiefs*."),
        (
            "count(entry.fiefs.filter(x, x.taxed && x.income >= 10))",
            "The number of *Fiefs* where *Taxed* is yes and *Income* is at least 10.",
        ),
        (
            "sum(entry.fiefs.filter(x, has(x.income)).map(x, x.income))",
            "The sum of *Income* of all *Fiefs* where *Income* is filled in.",
        ),
        (
            "entry.fiefs.exists(x, x._name == 'Vail')",
            "Whether for at least one of *Fiefs*, *Name* is “Vail”.",
        ),
        (
            "entry.fiefs.all(x, !x.taxed)",
            "Whether for all *Fiefs*, *Taxed* is no.",
        ),
        ("entry['in'] / 2", "*Inches* divided by 2."),
    ];
    for (source, expected) in rows {
        let read = Expression::check(source, &person());
        let read = read.unwrap_or_else(|m| panic!("{source}: {m:?}"));
        let words = read.in_words().into_iter().map(|p| match p.name {
            true => format!("*{}*", p.text),
            false => p.text,
        });
        assert_eq!(words.collect::<String>(), expected, "{source}");
    }
}

#[test]
fn results() {
    table(&[
        // Numbers are all decimal.
        ("7 / 2", "3.5"),
        ("1 + 1.5", "2.5"),
        ("2 + 3 * 4", "14"),
        ("(2 + 3) * 4", "20"),
        ("10 - 4 - 3", "3"),
        ("-5 + 2", "-3"),
        ("-entry.sons", "-3"),
        ("0 * -1", "0"),
        ("0.1 + 0.2 < 0.4", "true"),
        ("entry.sons * 2 - 1", "5"),
        ("entry[\"in\"] * 2.54", "162.56"),
        ("entry[\"sons\"] + 1", "4"),
        ("999999999999999", "999999999999999"),
        ("1 / 0", "failed: This divides by zero."),
        ("1 / (entry.sons - 3)", "failed: This divides by zero."),
        // Text.
        (
            "entry._name + \" of \" + entry.house._name",
            "\"Edda of House Orren\"",
        ),
        ("'single' + \"double\"", "\"singledouble\""),
        ("\"a \\\"quoted\\\" word\"", "\"a \"quoted\" word\""),
        ("entry.motto", "\"Hold \"fast\"\""),
        ("entry.motto == entry._name", "false"),
        // Comparing, and one thing or another.
        ("entry.sons == 3", "true"),
        ("entry.sons != 3.0", "false"),
        ("entry.sons >= 3 && entry.sons <= 3", "true"),
        ("entry.sex == \"f\"", "true"),
        ("\"m\" == entry.sex", "false"),
        ("entry.sex != \"m\"", "true"),
        ("entry.sex", "\"f\""),
        ("entry.sons > 5 ? \"many\" : \"few\"", "\"few\""),
        ("entry.sons > 5 ? 1 : entry.sons > 2 ? 2 : 3", "2"),
        ("true || false", "true"),
        ("!(entry.sons > 1)", "false"),
        ("!(!true)", "true"),
        ("1 - -entry.sons", "4"),
        ("0.1 + 0.2 == 0.3", "true"),
        ("0.1 + 0.2 <= 0.3 && !(0.1 + 0.2 > 0.3)", "true"),
        ("999999999999999 == 999999999999998", "false"),
        ("1.00001 == 1.00002", "false"),
        // A box never ticked is a no.
        ("entry.alive", "false"),
        ("!entry.alive", "true"),
        ("entry.alive == false", "true"),
        // Dates.
        ("years(entry._from, entry._to)", "about 46"),
        ("years(entry._from, entry._to) + 1", "about 47"),
        ("years(entry.reign.from, entry._to)", "20"),
        ("years(entry._to, entry.reign.from)", "-20"),
        ("days(entry.reign.from, entry._to)", "7553"),
        ("days(entry._from, entry._to)", "about 16562"),
        ("year(entry._to)", "1101"),
        ("year(entry._from)", "1055"),
        ("years(entry._from, inYear(1100))", "about 45"),
        ("years(inYear(1000), inYear(1100)) > 50", "true"),
        ("inYear(1100)", "year 1100"),
        ("inYear(entry.sons)", "year 3"),
        ("inYear(1100.5)", "failed: inYear needs a whole year."),
        (
            "inYear(999999999999999)",
            "failed: The number is too large.",
        ),
        ("entry.reign.from", "year 1080 day 10"),
        ("entry._from", "year 1055"),
        ("entry._from < entry._to", "true"),
        ("entry._to == entry._to", "true"),
        ("entry._to <= inYear(1101)", "true"),
        (
            "entry.sons > 5 ? entry._from : entry._to",
            "year 1101 day 3",
        ),
        // Links and lists.
        ("entry.house._name", "\"House Orren\""),
        ("count(entry.fiefs)", "3"),
        ("count(entry.fiefs.filter(f, f.income > 20))", "2"),
        (
            "count(entry.fiefs.filter(f, f.taxed).filter(g, g.income > 20))",
            "1",
        ),
        ("sum(entry.fiefs.map(f, f.income))", "160"),
        (
            "sum(entry.fiefs.filter(f, f.taxed).map(f, f.income))",
            "129.5",
        ),
        ("sum(entry.fiefs.filter(f, false).map(f, f.income))", "0"),
        ("entry.fiefs.exists(f, f._name == \"Vail\")", "true"),
        ("entry.fiefs.all(f, f.income > 9)", "true"),
        ("entry.fiefs.all(f, f.income > 10)", "false"),
        ("entry.fiefs.map(f, f.income).exists(n, n == 30.5)", "true"),
        (
            "entry.fiefs.exists(f, entry.fiefs.all(g, f.income >= g.income))",
            "true",
        ),
        (
            "sum(entry.fiefs.map(f, f[\"income\"])) / count(entry.fiefs) > 50",
            "true",
        ),
        ("entry.fiefs.exists(int, int.taxed)", "true"),
        // Not filled in.
        ("entry.epithet", "needs Epithet"),
        ("entry._name + entry.epithet", "needs Epithet"),
        ("entry.girls + entry.sons", "needs Number of daughters"),
        (
            "entry.epithet + entry.house.words",
            "needs Epithet, House: Words",
        ),
        ("years(entry.reign.from, entry.reign.to)", "needs Reign: To"),
        (
            "years(entry.house.founded.from, entry._to)",
            "needs House: Founded",
        ),
        ("entry.rank == \"king\"", "needs Rank"),
        (
            "count(entry.fiefs.filter(f, f._to > entry._to))",
            "needs Fiefs: To",
        ),
        (
            "entry.sons > 1 ? entry.epithet : entry.motto",
            "needs Epithet",
        ),
        (
            "entry.girls > 1 ? entry.epithet : entry.motto",
            "needs Number of daughters",
        ),
        ("entry.sons > 1 || entry.girls > 1", "true"),
        (
            "entry.sons > 9 || entry.girls > 1",
            "needs Number of daughters",
        ),
        (
            "has(entry.epithet) ? entry._name + \" \" + entry.epithet : entry._name",
            "\"Edda\"",
        ),
        ("has(entry.sons)", "true"),
        ("has(entry[\"in\"])", "true"),
        ("has(entry.house)", "true"),
        ("has(entry.house.words)", "false"),
        ("has(entry.house.founded.from)", "false"),
        ("has(entry.reign.from) && !has(entry.reign.to)", "true"),
        ("count(entry.fiefs.filter(f, has(f._from)))", "0"),
    ]);
}

#[test]
fn mistakes() {
    table(&[
        // Names.
        (
            "years(entry._from, entry.died)",
            "[died] Person has no field called “died”. The day an entry ends is its own date, To. => _to",
        ),
        (
            "entry.height",
            "[height] Person has no field called “height”.",
        ),
        (
            "entry.house.height",
            "[height] House has no field called “height”.",
        ),
        (
            "entry.reign.start",
            "[.start] Reign has only .from and .to.",
        ),
        (
            "entry.Epithet",
            "[Epithet] Did you mean entry.epithet? => epithet",
        ),
        (
            "epithet",
            "[epithet] Did you mean entry.epithet? => entry.epithet",
        ),
        (
            "Name + \"!\"",
            "[Name] Did you mean entry._name? => entry._name",
        ),
        (
            "number of Daughters * 2",
            "[number of Daughters] Did you mean entry.girls? => entry.girls",
        ),
        (
            "entry.Number of daughters * 2",
            "[Number of daughters] Did you mean entry.girls? => girls",
        ),
        (
            "entry.Inches",
            "[.Inches] Did you mean entry[\"in\"]? => [\"in\"]",
        ),
        ("entry.house.Words", "[Words] Did you mean words? => words"),
        (
            "entry[\"Epithet\"]",
            "[\"Epithet\"] Did you mean epithet? => \"epithet\"",
        ),
        (
            "entry.in",
            "[.in] “in” is a word of the language, so this field is written [\"in\"]. => [\"in\"]",
        ),
        (
            "height",
            "[height] There is nothing called “height”. A field is written entry.field, and text stands in quotes.",
        ),
        (
            "today()",
            "[today] There is nothing called “today”. Your world has no present day yet; name a year instead.",
        ),
        (
            "Years(entry._from, entry._to)",
            "[Years] Did you mean years? => years",
        ),
        ("size(entry.fiefs)", "[size] Did you mean count? => count"),
        // Sorts.
        (
            "entry.epithet + 1",
            "[entry.epithet + 1] Epithet is text and 1 is a number, so they can't be added.",
        ),
        (
            "entry._name - \"a\"",
            "[entry._name - \"a\"] Name and \"a\" are both text, so they can't be subtracted.",
        ),
        (
            "entry._to - entry._from",
            "[entry._to - entry._from] To and From are both dates, so they can't be subtracted. years(…) and days(…) give the time between two dates.",
        ),
        (
            "entry.sex + entry._name",
            "[entry.sex + entry._name] Sex is a choice and Name is text, so they can't be added.",
        ),
        (
            "entry.sex == \"x\"",
            "[\"x\"] Sex has no option “x”. It has Female (\"f\") and Male (\"m\").",
        ),
        (
            "entry.sex == \"female\"",
            "[\"female\"] Sex has no option “female”. It has Female (\"f\") and Male (\"m\"). => \"f\"",
        ),
        (
            "entry.rank == \"x\"",
            "[\"x\"] Rank has no option “x”. It has only King (\"king\").",
        ),
        (
            "entry.sex == entry._name",
            "[entry._name] Sex is a choice, so compare it with one of its options in quotes. It has Female (\"f\") and Male (\"m\").",
        ),
        (
            "entry.sex == entry.rank",
            "[entry.sex == entry.rank] Sex and Rank have different options, so they can't be compared.",
        ),
        (
            "entry.sons == \"3\"",
            "[entry.sons == \"3\"] Sons is a number and \"3\" is text, so they can't be compared.",
        ),
        (
            "entry._name < \"b\"",
            "[entry._name < \"b\"] Name and \"b\" are both text, so they can't be put in order.",
        ),
        (
            "1 < 2 < 3",
            "[1 < 2 < 3] 1 < 2 is yes or no and 3 is a number, so they can't be put in order.",
        ),
        (
            "entry.sons && true",
            "[entry.sons && true] Sons is a number and true is yes or no, so they can't be joined with &&.",
        ),
        (
            "!entry.sons",
            "[entry.sons] ! needs yes or no, but Sons is a number.",
        ),
        (
            "-entry._name",
            "[entry._name] - needs a number, but Name is text.",
        ),
        (
            "entry.sons ? 1 : 2",
            "[entry.sons] What stands before ? needs yes or no, but Sons is a number.",
        ),
        (
            "true ? 1 : \"a\"",
            "[1 : \"a\"] 1 is a number and \"a\" is text. Both sides of the : have to be of the same sort.",
        ),
        (
            "years(entry._from, entry.sons)",
            "[entry.sons] years needs a date, but Sons is a number.",
        ),
        (
            "years(entry.reign, entry._to)",
            "[entry.reign] Reign has a start and an end. Write .from or .to after it.",
        ),
        (
            "sum(entry.fiefs)",
            "[entry.fiefs] sum adds numbers up, and Fiefs isn't a list of numbers. Pick one with .map(x, x.field).",
        ),
        (
            "count(entry.house)",
            "[entry.house] count needs a list, but House is an entry.",
        ),
        (
            "entry.sons.big",
            "[.big] Sons is a number, so nothing can be taken from it.",
        ),
        (
            "entry.fiefs.income",
            "[.income] Fiefs is a list, so say which: for example with .filter(x, …) or .map(x, x.income).",
        ),
        (
            "entry",
            "[entry] entry is the whole entry. Say what to take from it, for example entry._name.",
        ),
        (
            "entry.house",
            "[entry.house] House is a whole entry. Say what to take from it, for example its name: ._name.",
        ),
        (
            "entry.fiefs",
            "[entry.fiefs] Fiefs is a list. count(…) says how many it has, and sum(…) adds numbers up.",
        ),
        (
            "has(entry.alive)",
            "[entry.alive] Alive is always yes or no, so it needs no has(…).",
        ),
        // How things are written.
        (
            "years(entry._from)",
            "[years(entry._from)] years is written like this: years(first date, second date).",
        ),
        (
            "has(1)",
            "[has(1)] has is written like this: has(entry.field).",
        ),
        (
            "filter(entry.fiefs, 1)",
            "[filter(entry.fiefs, 1)] filter is written like this: list.filter(x, condition).",
        ),
        (
            "entry.fiefs.count()",
            "[count()] count is written like this: count(list).",
        ),
        (
            "entry.fiefs.filter(1, true)",
            "[1] filter is written like this: list.filter(x, condition).",
        ),
        (
            "entry.fiefs.all(entry, true)",
            "[entry] “entry” already stands for something else. Take another name here.",
        ),
        (
            "entry.fiefs.all(f, entry.fiefs.all(f, true))",
            "[f] “f” already stands for something else. Take another name here.",
        ),
        (
            "entry.fiefs.filter(f, f.income)",
            "[f.income] filter needs yes or no, but Fiefs: Income is a number.",
        ),
        (
            "count(entry.fiefs.map(f, f.income + 1))",
            "[f.income + 1] map only picks a field, for example .map(f, f._name).",
        ),
        (
            "count(entry.fiefs.map(f, entry._name))",
            "[entry._name] map only picks a field, for example .map(f, f._name).",
        ),
        ("entry.sons = 3", "[=] Write == instead of =. => =="),
        ("true and false", "[and] Write && instead of and. => &&"),
        ("not true", "[not] Write ! instead of not. => !"),
        ("true & false", "[&] Write && instead of &. => &&"),
        (
            "if true then 1",
            "[if] “if” isn't used here. For one thing or another write: condition ? one : other.\n[then] “then” isn't used here. For one thing or another write: condition ? one : other.",
        ),
        (
            "entry.sex in [\"f\"]",
            "[in] “in” isn't used here. Compare with == and put || between the comparisons.",
        ),
        (
            "entry.sons == null",
            "[null] “null” isn't used here. has(…) asks whether something is filled in.",
        ),
        ("7 % 2", "[%] “%” can't be used in a calculation."),
        ("1 // two", "[//] “//” can't be used in a calculation."),
        (
            "1.5.2 + 0x10 + 5u",
            "[1.5.2] Numbers are written like 12 or 1.5, with at most 15 digits.\n[0x10] Numbers are written like 12 or 1.5, with at most 15 digits.\n[5u] Numbers are written like 12 or 1.5, with at most 15 digits.",
        ),
        (
            "1000000000000000",
            "[1000000000000000] Numbers are written like 12 or 1.5, with at most 15 digits.",
        ),
        (
            "years(entry._from",
            "[] A closing bracket ) is missing at the end.",
        ),
        ("entry.sons)", "[)] There is no opening bracket for this )."),
        ("\"abc", "[\"abc] The closing quote is missing."),
        ("1 +", "[] Something is missing at the end."),
        ("  ", "[  ] There is nothing here yet."),
        ("1 2 + 3", "[2 + 3] This can't be read from here on: 2 + 3"),
        ("[1, 2]", "[[1, 2]] This can't be read from here on: [1, 2]"),
        ("r\"a\"", "[\"a\"] This can't be read from here on: \"a\""),
        // More than one at once.
        (
            "entry.height + entry.weight",
            "[height] Person has no field called “height”.\n[weight] Person has no field called “weight”.",
        ),
    ]);
}

/// Places count as JavaScript does, and signs from a word processor are understood.
#[test]
fn places_in_other_scripts() {
    let check = |source: &str| Expression::check(source, &person()).unwrap_err();
    let m = check("\"é😀\" + entry.height");
    assert_eq!((m[0].start, m[0].end), (14, 20));
    let m = check("\"é😀\" +\n \"ß\" + 1 1");
    assert_eq!((m[0].start, m[0].end), (17, 18));
    let m = check("“ä” == 'b'");
    assert_eq!((m[0].start, m[0].end), (0, 3));
    assert_eq!(m[0].instead.as_deref(), Some("\"ä\""));
    let m = check("3 × 4 ≥ 2");
    let instead: Vec<_> = m.iter().map(|m| m.instead.clone().unwrap()).collect();
    assert_eq!(instead, ["*", ">="]);
    assert!(
        check("größe * 2")[0]
            .message
            .contains("nothing called “größe”")
    );

    let mut seat = person();
    let label = ("Bischof’s \"Sitz\"".to_string(), Sort::Text);
    seat.names.insert("seat".into(), label);
    let m = Expression::check("Bischof’s \"Sitz\" + '!'", &seat).unwrap_err();
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!((m[0].start, m[0].end), (0, 16));
    assert_eq!(m[0].instead.as_deref(), Some("entry.seat"));
}

/// Whoever presses the button gets rid of the mistake.
#[test]
fn what_is_offered_instead_is_right() {
    for source in [
        "years(entry._from, entry.died)",
        "entry[\"died\"] == entry._to",
        "Number of daughters * 2",
        "entry.Inches + entry.in",
        "entry.sex == 'Female'",
        "Years(entry._from, entry._to) ÷ 2",
        "not entry.alive or entry.sons = 2",
        "“a” + ‘b’",
    ] {
        let mut now = source.to_string();
        for _ in 0..5 {
            let Err(mistakes) = Expression::check(&now, &person()) else {
                break;
            };
            let m = &mistakes[0];
            let units: Vec<u16> = now.encode_utf16().collect();
            let part = |r: &[u16]| String::from_utf16(r).unwrap();
            let instead = m.instead.as_ref().expect(&m.message);
            now = part(&units[..m.start as usize]) + instead + &part(&units[m.end as usize..]);
        }
        assert!(
            Expression::check(&now, &person()).is_ok(),
            "{source} became {now}"
        );
    }
}

/// An addition to what may be written has to be made here too, on purpose.
#[test]
fn only_what_is_listed_is_allowed() {
    let signs = [
        "_?_:_", "_&&_", "_||_", "!_", "_+_", "_-_", "_*_", "_/_", "-_", "_==_", "_!=_", "_<_",
        "_<=_", "_>_", "_>=_", "_[_]",
    ];
    assert_eq!(SIGNS, signs);
    let functions = [
        "has", "count", "sum", "years", "days", "year", "inYear", "filter", "exists", "all", "map",
    ];
    assert_eq!(FUNCTIONS.map(|f| f.0), functions);

    let library = "size contains startsWith endsWith matches string int uint double bool bytes type dyn max min \
         duration timestamp getFullYear getMonth getDate getHours exists_one existsOne optMap orValue value \
         charAt indexOf join split replace format reverse sort slice flatten range distinct lowerAscii";
    for name in library.split_whitespace() {
        for source in [
            format!("{name}()"),
            format!("{name}(1)"),
            format!("{name}(entry._name)"),
            format!("{name}(entry._name, \"a\")"),
            format!("entry._name.{name}()"),
            format!("entry._name.{name}(\"a\")"),
            format!("entry.fiefs.{name}(x, true)"),
            format!("entry.fiefs.{name}(x, true, true)"),
        ] {
            assert!(Expression::check(&source, &person()).is_err(), "{source}");
        }
    }
    for source in [
        "[1]",
        "[1][0]",
        "{1: 2}",
        "{}",
        "Person{}",
        "Person{a: 1}",
        "null",
        "b\"a\"",
        "r\"a\"",
        "1u",
        "1e3",
        "0x1",
        ".entry._name",
        "entry.?sons",
        "entry[?\"sons\"]",
        "entry[0]",
        "entry[entry._name]",
        "`a`",
        "entry.`sons`",
        "1 in [1]",
        "5 % 2",
        "@run",
        "@sum(1)",
        "optional.none()",
        "math.greatest(1, 2)",
        "cel.bind(x, 1, x)",
        "entry.fiefs[0].income",
        "true ? entry.house : entry.house",
        "int",
        "type(1)",
        "\"\"\"a\"\"\"",
        "// a",
        "entry.fiefs.map(f, f.taxed, f.income)",
        "entry.house == entry.house",
    ] {
        assert!(Expression::check(source, &person()).is_err(), "{source}");
    }
}

#[test]
fn only_this_file_names_the_library() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut folders = vec![
        src.join("src"),
        src.join("../sws-cli/src"),
        src.join("../../app/src-tauri/src"),
    ];
    let mut seen = 0;
    while let Some(folder) = folders.pop() {
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                seen += 1;
                let own =
                    path.ends_with("src/expression.rs") || path.ends_with("expression/tests.rs");
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(
                    own || !text.contains("cel::"),
                    "{} names cel",
                    path.display()
                );
            }
        }
    }
    assert!(seen > 20);
}

#[test]
fn uses_and_new_keys() {
    let source = "has(entry.epithet) ? entry.sons + entry[\"in\"] : sum(entry.fiefs.filter(sons, sons.taxed).map(f, f . income)) + entry.sons";
    let e = Expression::check(source, &person()).unwrap();
    assert_eq!(*e.result(), Sort::Number);
    let uses: Vec<String> = e.uses().iter().map(|path| path.join(".")).collect();
    assert_eq!(
        uses,
        [
            "epithet",
            "sons",
            "in",
            "fiefs",
            "fiefs.taxed",
            "fiefs.income"
        ]
    );

    // Two keys change places, a word of the language becomes a key and the other way round.
    let renamed = e.renamed(&|path| {
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        let new = match path[..] {
            ["sons"] => "epithet",
            ["epithet"] => "sons",
            ["in"] => "inches",
            ["fiefs"] => "lands",
            ["fiefs", "income"] => "true",
            _ => return None,
        };
        Some(new.into())
    });
    assert_eq!(
        renamed.unwrap(),
        "has(entry.sons) ? entry.epithet + entry[\"inches\"] : sum(entry.lands.filter(sons, sons.taxed).map(f, f [\"true\"])) + entry.epithet"
    );
    assert_eq!(e.renamed(&|_| None).unwrap(), source);

    // The text of a value and a linked entry's key of the same name stay.
    let source = "\"entry.words 😀\" + entry.house.words + entry.epithet";
    let e = Expression::check(source, &person()).unwrap();
    let renamed = e.renamed(&|path| (path == ["house"]).then(|| "words".into()));
    assert_eq!(
        renamed.unwrap(),
        "\"entry.words 😀\" + entry.words.words + entry.epithet"
    );
}

#[test]
fn years_of_any_length() {
    let run = |source: &str, year_days: u32, from: (i64, bool), to: (i64, bool)| {
        let calendar = plain(year_days);
        let date = |(day, only_year)| on(&calendar, day, only_year);
        let data = entry(&[("_from", date(from)), ("_to", date(to))]);
        let e = Expression::check(source, &person()).unwrap();
        match e.run(&data, &calendar) {
            Outcome::Is {
                value: Datum::Number(n),
                about,
            } => (n, about),
            other => panic!("{source}: {other:?}"),
        }
    };
    let years = "years(entry._from, entry._to)";
    // In a year of one day, "year 5" is that day: nothing is unknown.
    assert_eq!(run(years, 1, (5, true), (9, true)), (4.0, false));
    for days in [360, 400] {
        let d = i64::from(days);
        // A day short of the birthday, and on it.
        assert_eq!(
            run(years, days, (10 * d + 5, false), (30 * d + 4, false)),
            (19.0, false)
        );
        assert_eq!(
            run(years, days, (10 * d + 5, false), (30 * d + 5, false)),
            (20.0, false)
        );
        // Before the year 0, and across it.
        assert_eq!(
            run(years, days, (-20 * d, false), (-5 * d - 1, false)),
            (14.0, false)
        );
        assert_eq!(
            run(years, days, (-3 * d + 1, false), (2 * d, false)),
            (4.0, false)
        );
        assert_eq!(
            run("year(entry._from)", days, (-1, false), (0, false)),
            (-1.0, false)
        );
        assert_eq!(
            run("year(entry._from)", days, (-d, false), (0, false)),
            (-1.0, false)
        );
        assert_eq!(
            run("year(entry._from)", days, (-d - 1, false), (0, false)),
            (-2.0, false)
        );
        assert_eq!(
            run("days(inYear(-2), inYear(1))", days, (0, false), (0, false)).0,
            3.0 * d as f64
        );
        // The last day of a year settles it, whenever in its year the other one was.
        assert_eq!(
            run(years, days, (10 * d, true), (31 * d - 1, false)),
            (20.0, false)
        );
        assert_eq!(
            run(years, days, (10 * d, true), (31 * d - 2, false)),
            (20.0, true)
        );
        // It says "about" only where years are counted.
        assert_eq!(
            run(
                "year(entry._to) - year(entry._from)",
                days,
                (10 * d, true),
                (31 * d, true)
            ),
            (21.0, false)
        );
    }
}

/// What an import can hold: it counts as not filled in.
#[test]
fn values_of_another_sort() {
    let data = entry(&[
        ("_name", Datum::Number(1.0)),
        (
            "_from",
            Datum::Date {
                lo: i64::MIN,
                hi: i64::MIN,
            },
        ),
        (
            "_to",
            Datum::Date {
                lo: i64::MAX,
                hi: i64::MAX,
            },
        ),
        ("sex", word("x")),
        ("sons", word("3")),
        ("girls", Datum::Number(f64::NAN)),
        ("alive", word("yes")),
        ("house", word("House Orren")),
        ("fiefs", Datum::List(vec![word("Vail")])),
    ]);
    for (source, expected) in [
        ("entry._name", "needs Name"),
        ("years(entry._from, entry._to)", "needs From, To"),
        ("entry.sex", "needs Sex"),
        (
            "entry.sons + entry.girls",
            "needs Sons, Number of daughters",
        ),
        ("entry.alive", "false"),
        ("entry.house._name", "needs House"),
        ("has(entry.house._name)", "false"),
        ("count(entry.fiefs)", "0"),
    ] {
        assert_eq!(told(source, &data), expected, "{source}");
    }
    let e = Expression::check("1", &person()).unwrap();
    assert_eq!(
        e.run(&word("no entry"), &plain(YEAR)),
        Outcome::Failed(UNKNOWN.into())
    );
}

/// On the smallest stack the app has: 1 MiB for the main thread on Windows.
fn on_a_small_stack(f: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new().stack_size(1 << 20);
    thread.spawn(f).unwrap().join().unwrap();
}

#[test]
fn limits_of_the_text() {
    on_a_small_stack(|| {
        let check = |source: &str| match Expression::check(source, &person()) {
            Ok(_) => String::new(),
            Err(m) => m[0].message.clone(),
        };
        let deep = "This has too many steps inside one another. Make it shorter, or split it into two fields.";

        let quoted = |n: usize| format!("\"{}\"", "ä".repeat(n - 2));
        assert_eq!(check(&quoted(500)), "");
        assert_eq!(
            check(&quoted(501)),
            "A calculation can have at most 500 characters, and this has 501."
        );

        let brackets = |n: usize| format!("{}1{}", "(".repeat(n), ")".repeat(n));
        assert_eq!(check(&brackets(16)), "");
        assert_eq!(
            check(&brackets(17)),
            "There are more than 16 brackets inside one another."
        );

        assert_eq!(check("!(!true)"), "");
        let twice = "Two ! in a row cancel each other out. Leave both out.";
        for source in ["!!true", "!!!true", "! !true", "!!entry.sons"] {
            assert_eq!(check(source), twice, "{source}");
        }
        for source in ["--1", "- -entry._name", "1 - - -1", "(--entry.sons)"] {
            assert_eq!(check(source), twice.replace('!', "-"), "{source}");
        }
        assert_eq!(
            check("!(!entry.sons)"),
            "! needs yes or no, but Sons is a number."
        );
        assert_eq!(
            check("-(-entry._name)"),
            "- needs a number, but Name is text."
        );

        assert_eq!(check(&["1"; 32].join("+")), "");
        assert_eq!(check(&["1"; 33].join("+")), deep);
        assert_eq!(check(&["1"; 250].join("+")), deep);
        let or_else = |n: usize| format!("{}1", "true?1:".repeat(n));
        assert_eq!(check(&or_else(31)), "");
        assert_eq!(check(&or_else(32)), deep);
        assert_eq!(check(&or_else(70)), deep);
        // These become a balanced tree, so the length is their limit.
        assert_eq!(check(&["true"; 83].join("||")), "");
        // All at once.
        let all = format!("{}1{}", "(1+".repeat(16), ")".repeat(16));
        assert_eq!(check(&all), "");
        let calls = format!("{}1{}", "year(inYear(".repeat(8), "))".repeat(8));
        assert_eq!(check(&calls), "");
    });
}

#[test]
fn limits_of_a_run() {
    on_a_small_stack(|| {
        let person = person();
        let run = |source: &str, data: &Datum| {
            let e =
                Expression::check(source, &person).unwrap_or_else(|m| panic!("{source}: {m:?}"));
            match e.run(data, &plain(YEAR)) {
                Outcome::Is {
                    value: Datum::Number(n),
                    ..
                } => format!("{n}"),
                Outcome::Is {
                    value: Datum::YesNo(b),
                    ..
                } => format!("{b}"),
                Outcome::Is {
                    value: Datum::Text(s),
                    ..
                } => format!("{} characters", s.chars().count()),
                Outcome::Needs(n) => n.join(", "),
                Outcome::Failed(why) => why,
                other => panic!("{other:?}"),
            }
        };
        let fiefs = |n: usize| {
            let fiefs = vec![holding("Vail", Some(1.0), true); n];
            entry(&[("fiefs", Datum::List(fiefs)), ("house", entry(&[]))])
        };
        assert_eq!(run("count(entry.fiefs)", &fiefs(1_000)), "1000");
        assert_eq!(
            run("count(entry.fiefs)", &fiefs(1_001)),
            "This needs more than 1,000 linked entries."
        );
        assert_eq!(
            run("has(entry.house) ? count(entry.fiefs) : 0", &fiefs(1_000)),
            "This needs more than 1,000 linked entries."
        );
        // Not read, not counted.
        assert_eq!(run("1", &fiefs(1_001)), "1");

        // 99 + 99 × 100 steps, and 100 + 100 × 100.
        let pairs = "entry.fiefs.all(f, entry.fiefs.all(g, f.income == g.income))";
        assert_eq!(run(pairs, &fiefs(99)), "true");
        assert_eq!(run(pairs, &fiefs(100)), "This has too much to go through.");

        let long = |n: usize| entry(&[("motto", word(&"ä".repeat(n)))]);
        assert_eq!(run("entry.motto", &long(2_000)), "2000 characters");
        let too_long = "Motto is longer than 2,000 characters, too long for a calculation.";
        assert_eq!(run("entry.motto", &long(2_001)), too_long);
        assert_eq!(run("has(entry.motto)", &long(2_001)), "true");
        let five = ["entry.motto"; 5].join("+");
        assert_eq!(run(&five, &long(2_000)), "10000 characters");
        assert_eq!(
            run(&(five + "+\"!\""), &long(2_000)),
            "The result is longer than 10,000 characters."
        );

        // The deepest there is.
        assert_eq!(run(&["1"; 32].join("+"), &fiefs(0)), "32");
        assert_eq!(run(&format!("{}1", "false?1:".repeat(31)), &fiefs(0)), "1");
        let largest = ["999999999999999"; 22].join("*");
        assert_eq!(run(&largest, &fiefs(0)), "The number is too large.");
        let many = format!(
            "{}true{}",
            "entry.fiefs.all(x,".replace('x', "XX").repeat(8),
            ")".repeat(8)
        );
        let many = (0..8).fold(many, |s, i| s.replacen("XX", &format!("x{i}"), 1));
        assert_eq!(run(&many, &fiefs(2)), "true");
        assert_eq!(run(&many, &fiefs(9)), "This has too much to go through.");
    });
}

/// Time runs out in loops only, so each is measured where it does the most.
#[test]
fn a_run_ends_soon() {
    let mut wide = person();
    let inner = wide.names["fiefs"].1.clone();
    let Sort::List(of) = &mut wide.names.get_mut("fiefs").unwrap().1 else {
        unreachable!()
    };
    let Sort::Entry(holding_shape) = &mut **of else {
        unreachable!()
    };
    holding_shape
        .names
        .insert("parts".into(), ("Parts".into(), inner));
    let parts = Datum::List(vec![holding("Vail", None, true); 1_000]);
    let fief = entry(&[("parts", parts)]);
    let data = entry(&[("fiefs", Datum::List(vec![fief; 1_000]))]);
    let part = "count(f.parts.filter(p, p.income > 1)) + ";
    let source = format!("entry.fiefs.all(f, {}1 > 0)", part.repeat(9));
    let e = Expression::check(&source, &wide).unwrap();
    let start = Instant::now();
    let outcome = e.run(&data, &plain(YEAR));
    assert!(
        matches!(outcome, Outcome::Needs(_) | Outcome::Failed(_)),
        "{outcome:?}"
    );
    // Two seconds in tests, with room for a slow and busy machine.
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
}

/// The expressions of the library's own security notices, and others of their kind.
#[test]
fn known_attacks() {
    on_a_small_stack(|| {
        let attacks = [
            ["1"; 870].join("+"),
            ["1"; 250].join("+"),
            ["1"; 100_000].join("+"),
            "(".repeat(100_000),
            "[".repeat(250),
            "((((((((".repeat(30) + "1",
            "!".repeat(499) + "a",
            "-".repeat(499) + "1",
            "!-".repeat(249) + "1",
            "{".repeat(400),
            "[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[1]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]]"
                .into(),
            "a.b".repeat(160),
            "a[1]".repeat(120),
            "a?".repeat(249),
            "a?b:".repeat(120) + "c",
            "f(".repeat(200) + &")".repeat(200),
            "x.map(x,".repeat(16) + "x" + &")".repeat(16),
            "\"\\".repeat(200),
            "\"\\u\"".into(),
            "\"\\x\" \"\\777\" b'\\u0000' '''".into(),
            "\"\\ud800\"".into(),
            "\u{0}".into(),
            "\u{feff}1".into(),
            "1\u{a0}+ 1".into(),
            "\u{202e}1".into(),
            "x{".into(),
            "``".into(),
            "a.`".into(),
            "--9223372036854775808".into(),
            "-9223372036854775808 / -1".into(),
            " ".repeat(70_000) + "(",
            "\n".repeat(400) + "1 1",
            "1 ".repeat(250),
            ") ".repeat(250),
            "?:".repeat(250),
            ",".repeat(500),
        ];
        for attack in attacks {
            let start = Instant::now();
            let _ = Expression::check(&attack, &person());
            let begin: String = attack.chars().take(30).collect();
            assert!(
                start.elapsed().as_secs() < 5,
                "{begin:?} takes {:?}",
                start.elapsed()
            );
        }
    });
}

/// Pieces that fit together often enough to get past the reader.
fn pieces() -> impl Strategy<Value = String> {
    let all = "entry entry. entry._name entry.sons entry.fiefs entry[\"in\"] f f.income .filter(f, .map(f, .all(f, \
         .exists(f, has( count( sum( years( days( year( inYear( ( ) ) ) ] [ , ? : + - * / == != < <= > >= && || ! . \
         1 2.5 \"a\" 'b' true false null in and = “ ” „ ‚ ‘ « » === <> 1,5 -1 größe var é 😀 \\ \" ' ` { } @ # % // \n";
    let all: Vec<&str> = all.split(' ').filter(|p| !p.is_empty()).collect();
    prop::collection::vec(prop::sample::select(all), 0..40).prop_map(|p| p.join(" "))
}

/// Calculations without a mistake: a number, a text and a yes or no, made of one another.
fn right_ones() -> impl Strategy<Value = [String; 3]> {
    let numbers = "0|2.5|entry.sons|entry.girls|entry[\"in\"]|count(entry.fiefs)|sum(entry.fiefs.map(f, f.income))\
                   |years(entry._from, entry._to)|days(inYear(entry.sons), entry.reign.to)|year(entry._to)";
    let texts = "\"a\"|entry._name|entry.epithet|entry.motto|entry.house._name|entry.house.words";
    let yes_no = "true|entry.alive|has(entry.epithet)|entry.sex == \"f\"|entry.rank == \"king\"|entry._from < entry._to\
                  |entry.fiefs.exists(f, f.taxed)|entry.fiefs.all(f, f._from < entry._to)";
    let one_of =
        |all: &str| prop::sample::select(all.split('|').map(String::from).collect::<Vec<_>>());
    let leaf = [one_of(numbers), one_of(texts), one_of(yes_no)];
    leaf.prop_recursive(5, 40, 3, |inner| {
        (inner.clone(), inner.clone(), inner, 0..7usize).prop_map(|(x, y, z, how)| {
            let ([n, t, b], [n2, t2, b2], [n3, t3, _]) = (&x, &y, &z);
            let number = match how {
                0..4 => format!("({n} {} {n2})", ["+", "-", "*", "/"][how]),
                4 => format!("({b} ? {n2} : {n3})"),
                5 => format!("-({n})"),
                // The length makes the name differ from those inside.
                _ => format!(
                    "count(entry.fiefs.filter(g{0}, {b} || g{0}.income > {n}))",
                    b.len() + n.len()
                ),
            };
            let text = match how {
                0..4 => format!("({t} + {t2})"),
                _ => format!("({b} ? {t2} : {t3})"),
            };
            let yes_no = match how {
                0..2 => format!("({b} {} {b2})", ["&&", "||"][how]),
                2..6 => format!("({n} {} {n2})", ["<", "==", ">=", "!="][how - 2]),
                _ => format!("!({t} == {t2})"),
            };
            [number, text, yes_no]
        })
    })
}

/// Whatever is written: no crash, places inside the text, and a result of the sort that was promised.
fn holds(source: &str) {
    let length = source.encode_utf16().count() as u32;
    match Expression::check(source, &person()) {
        Err(mistakes) => {
            assert!(!mistakes.is_empty(), "{source}");
            for m in mistakes {
                assert!(m.start <= m.end && m.end <= length, "{source}: {m:?}");
                for theirs in [
                    "Syntax",
                    "ERROR",
                    "expecting",
                    "overload",
                    "token",
                    "Recursion",
                ] {
                    assert!(
                        !m.message.contains(theirs) || source.contains(theirs),
                        "{m:?}"
                    );
                }
            }
        }
        Ok(e) => {
            assert_eq!(e.renamed(&|path| path.last().cloned()).unwrap(), source);
            match (e.run(&edda(), &plain(YEAR)), e.result()) {
                (
                    Outcome::Is {
                        value: Datum::Number(_),
                        ..
                    },
                    Sort::Number,
                )
                | (
                    Outcome::Is {
                        value: Datum::Text(_),
                        ..
                    },
                    Sort::Text | Sort::Choice(_),
                )
                | (
                    Outcome::Is {
                        value: Datum::YesNo(_),
                        ..
                    },
                    Sort::YesNo,
                )
                | (
                    Outcome::Is {
                        value: Datum::Date { .. },
                        ..
                    },
                    Sort::Date,
                ) => {}
                (Outcome::Needs(labels), _) => assert!(!labels.is_empty(), "{source}"),
                // What was checked fails for a reason the author can read, never for one of the library's.
                (Outcome::Failed(why), _) => assert_ne!(why, UNKNOWN, "{source}"),
                (outcome, sort) => panic!("{source}: {outcome:?} for {sort:?}"),
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    #[test]
    fn any_text_is_answered(any in ".{0,60}", pieces in pieces(), right in right_ones()) {
        on_a_small_stack(move || {
            holds(&any);
            holds(&pieces);
            for source in right {
                holds(&source);
                if let Err(m) = Expression::check(&source, &person()) {
                    let limits = ["at most 500", "more than 16", "too many steps"];
                    assert!(limits.iter().any(|l| m[0].message.contains(l)), "{source}: {m:?}");
                }
            }
        });
    }
}

/// `cargo test --release -p sws-core speed_of_calculations -- --ignored --nocapture`
#[test]
#[ignore = "prints timings"]
fn speed_of_calculations() {
    let (person, edda) = (person(), edda());
    for source in [
        "years(entry._from, entry._to)",
        "has(entry.epithet) ? entry._name + \" \" + entry.epithet : entry._name",
        "entry._name + entry.epithet",
        "sum(entry.fiefs.filter(f, f.taxed).map(f, f.income))",
        &["1"; 32].join("+"),
    ] {
        const RUNS: u32 = 2_000;
        let start = Instant::now();
        for _ in 0..RUNS {
            Expression::check(source, &person).unwrap();
        }
        let check = start.elapsed() / RUNS;
        let e = Expression::check(source, &person).unwrap();
        let start = Instant::now();
        for _ in 0..RUNS {
            e.run(&edda, &plain(YEAR));
        }
        println!(
            "check {check:?}, run {:?}: {source}",
            start.elapsed() / RUNS
        );
    }
}

#[test]
fn comparing_dates() {
    let run = |source: &str, from: Datum, to: Datum| {
        let e = Expression::check(source, &person()).unwrap();
        match e.run(&entry(&[("_from", from), ("_to", to)]), &plain(YEAR)) {
            Outcome::Is { value, about } => (value, about),
            other => panic!("{source}: {other:?}"),
        }
    };
    let yes = |b, about| (Datum::YesNo(b), about);

    // Only the year is known, and the other date lies in it: any day would do.
    for (sign, first_day) in [
        ("<", true),
        ("<=", true),
        (">", false),
        (">=", false),
        ("==", false),
        ("!=", true),
    ] {
        let source = format!("entry._from {sign} entry._to");
        let told = run(&source, in_a_year(1055), day(1055, 3));
        assert_eq!(told, yes(first_day, true), "{source}");
        let told = run(&source, in_a_year(1055), day(1056, 1));
        assert_eq!(told, yes(first_day, false), "{source}");
    }
    // Certain at the edges of the year: nothing in it lies before its first day.
    assert_eq!(
        run("entry._from >= entry._to", in_a_year(1055), day(1055, 1)),
        yes(true, false)
    );
    assert_eq!(
        run("entry._from <= entry._to", in_a_year(1055), day(1055, 360)),
        yes(true, false)
    );
    assert_eq!(
        run("entry._from == entry._to", in_a_year(1055), in_a_year(1055)),
        yes(true, true)
    );
    // What hangs on it is uncertain too.
    let source = "entry._from < entry._to ? 5 : 6";
    assert_eq!(
        run(source, in_a_year(1055), day(1055, 3)),
        (Datum::Number(5.0), true)
    );
    let source = "entry._from < entry._to ? \"a\" : \"b\"";
    assert_eq!(
        run(source, in_a_year(1055), day(1055, 3)),
        (word("a"), true)
    );

    // inYear is the whole year, so the answer is certain.
    for (n, d, holds) in [
        (1100, day(1101, 1), "> >= !="),
        (1101, day(1101, 1), "== <= >="),
        (1101, day(1101, 360), "== <= >="),
        (1101, in_a_year(1101), "== <= >="),
        (1102, day(1101, 360), "< <= !="),
        (-1, day(-1, 5), "== <= >="),
    ] {
        for sign in ["<", "<=", ">", ">=", "==", "!="] {
            let expected = yes(holds.split(' ').any(|s| s == sign), false);
            let source = format!("entry._to {sign} inYear({n})");
            assert_eq!(
                run(&source, day(1, 1), d.clone()),
                expected,
                "{source} {d:?}"
            );
        }
    }
    let told = run(
        "inYear(1101) >= entry._to && inYear(3) == inYear(3)",
        day(1, 1),
        day(1101, 9),
    );
    assert_eq!(told, yes(true, false));

    // Between two years, and at a time of a day.
    let c = plain(YEAR);
    let read = |text: &str| {
        let read = c.read(text).unwrap();
        Datum::Date {
            lo: read.lo,
            hi: read.hi,
        }
    };
    let either = read("between year 1055 and year 1057");
    for (source, expected) in [
        ("year(entry._from)", (Datum::Number(1055.0), true)),
        ("entry._from < inYear(1056)", yes(true, true)),
        ("entry._from <= inYear(1057)", yes(true, false)),
        ("entry._from == entry._to", yes(false, true)),
        ("years(entry._from, entry._to)", (Datum::Number(1.0), true)),
    ] {
        let told = run(source, either.clone(), in_a_year(1056));
        assert_eq!(told, expected, "{source}");
    }
    let (noon, dusk) = (read("year 5 day 2, 12:00"), read("year 5 day 2, 18:00"));
    let told = |source: &str| run(source, noon.clone(), dusk.clone());
    assert_eq!(told("entry._from < entry._to"), yes(true, false));
    assert_eq!(
        told("days(entry._from, entry._to)"),
        (Datum::Number(0.0), false)
    );

    let e = Expression::check(
        "count(entry.fiefs.filter(f, f._from < entry._to))",
        &person(),
    )
    .unwrap();
    let fief = entry(&[("_from", in_a_year(1055))]);
    let data = entry(&[("fiefs", Datum::List(vec![fief])), ("_to", day(1055, 3))]);
    let expected = Outcome::Is {
        value: Datum::Number(1.0),
        about: true,
    };
    assert_eq!(e.run(&data, &plain(YEAR)), expected);
}

/// A number that got too large is no number to go on with.
#[test]
fn too_large_inside() {
    let huge = ["999999999999999"; 22].join("*");
    for source in [
        format!("{huge} > 5"),
        format!("{huge} == 1 ? 1 : 2"),
        format!("1 / ({huge})"),
        format!("0 - {huge}"),
    ] {
        assert_eq!(
            told(&source, &edda()),
            "failed: The number is too large.",
            "{source}"
        );
    }
    let data = entry(&[(
        "fiefs",
        Datum::List(vec![holding("Vail", Some(f64::MAX), true); 2]),
    )]);
    let source = "sum(entry.fiefs.map(f, f.income)) > 1";
    assert_eq!(told(source, &data), "failed: The number is too large.");
}

#[test]
fn dates_with_neither_end() {
    for reign in [
        entry(&[]),
        entry(&[("from", word("x"))]),
        entry(&[(
            "to",
            Datum::Date {
                lo: i64::MAX,
                hi: i64::MAX,
            },
        )]),
    ] {
        let data = entry(&[("reign", reign)]);
        assert_eq!(told("has(entry.reign)", &data), "false");
        assert_eq!(told("entry.reign.from", &data), "needs Reign");
    }
    let data = entry(&[("reign", entry(&[("to", day(5, 1))]))]);
    assert_eq!(told("has(entry.reign)", &data), "true");
}

#[test]
fn a_renamed_text_can_be_too_long() {
    let source = ["entry.sons"; 30].join("+");
    let e = Expression::check(&source, &person()).unwrap();
    let new = |n: usize| e.renamed(&|_| Some("x".repeat(n)));
    assert_eq!(new(9).unwrap().len(), 30 * 15 + 29);
    assert_eq!(
        new(10),
        Err("A calculation can have at most 500 characters, and this has 509.".into())
    );
}

/// More of what people write, with what is offered for it.
#[test]
fn more_mistakes() {
    let mut other = person();
    for (key, label) in [
        ("height", "Height (m)"),
        ("title2", "2nd title"),
        ("second", "2nd"),
        ("year", "1100"),
    ] {
        other.names.insert(key.into(), (label.into(), Sort::Number));
    }
    let odd = choice(&[("a\"b\\", "Odd")]);
    other.names.insert("odd".into(), ("Odd one".into(), odd));
    let point = "Text stands in straight quotes: \"…\".";
    let mut wrong = Vec::new();
    for (source, marked, message, instead) in [
        ("1 === 1", "===", "Write == instead of ===.", Some("==")),
        ("1 !== 1", "!==", "Write != instead of !==.", Some("!=")),
        ("1 => 1", "=>", "Write >= instead of =>.", Some(">=")),
        ("1 =< 1", "=<", "Write <= instead of =<.", Some("<=")),
        ("1 <> 1", "<>", "Write != instead of <>.", Some("!=")),
        ("“a”", "“a”", point, Some("\"a\"")),
        ("„a“", "„a“", point, Some("\"a\"")),
        ("„a”", "„a”", point, Some("\"a\"")),
        ("‚a‘", "‚a‘", point, Some("\"a\"")),
        ("‘don’t’", "‘don’t’", point, Some("\"don’t\"")),
        ("«\u{a0}a\u{a0}»", "«\u{a0}a\u{a0}»", point, Some("\"a\"")),
        ("»a«", "»a«", point, Some("\"a\"")),
        ("„say «a»“", "„say «a»“", point, Some("\"say «a»\"")),
        (
            "“a \"b\" \\”",
            "“a \"b\" \\”",
            point,
            Some("\"a \\\"b\\\" \\\\\""),
        ),
        ("“1", "“", point, None),
        ("“1»", "“", point, None),
        // Brackets and signs belong to what is marked and named.
        (
            "(1 + 2) * \"a\"",
            "(1 + 2) * \"a\"",
            "(1 + 2) is a number and \"a\" is text, so they can't be multiplied.",
            None,
        ),
        (
            "-5 + \"a\"",
            "-5 + \"a\"",
            "-5 is a number and \"a\" is text, so they can't be added.",
            None,
        ),
        (
            "!((1 + 2))",
            "((1 + 2))",
            "! needs yes or no, but ((1 + 2)) is a number.",
            None,
        ),
        (
            "year((1))",
            "(1)",
            "year needs a date, but (1) is a number.",
            None,
        ),
        (
            "(entry.sons) + \"a\"",
            "(entry.sons) + \"a\"",
            "Sons is a number and \"a\" is text, so they can't be added.",
            None,
        ),
        // Labels with brackets, or that begin with a digit.
        (
            "Height (m) * 2",
            "Height (m)",
            "Did you mean entry.height?",
            Some("entry.height"),
        ),
        (
            "entry.Height (m)",
            "Height (m)",
            "Did you mean entry.height?",
            Some("height"),
        ),
        (
            "1 + 2nd title",
            "2nd title",
            "Did you mean entry.title2?",
            Some("entry.title2"),
        ),
        (
            "2nd * 2",
            "2nd",
            "Did you mean entry.second?",
            Some("entry.second"),
        ),
        (
            "entry.2nd title",
            "2nd title",
            "Did you mean entry.title2?",
            Some("title2"),
        ),
        // Better words.
        (
            "entry.größe",
            "größe",
            "Person has no field called “größe”.",
            None,
        ),
        (
            "entry.house.größe",
            "größe",
            "There is no field called “größe” here.",
            None,
        ),
        ("1,5 * 2", "1,5", "Write 1.5, with a point.", Some("1.5")),
        (
            "0,125 * 2",
            "0,125",
            "Write 0.125, with a point.",
            Some("0.125"),
        ),
        (
            "1234,567",
            "1234,567",
            "Write 1234.567, with a point.",
            Some("1234.567"),
        ),
        (
            "1,000 * 2",
            "1,000",
            "Write 1000, without a comma.",
            Some("1000"),
        ),
        (
            "1,000,000.5",
            "1,000,000.5",
            "Write 1000000.5, without a comma.",
            Some("1000000.5"),
        ),
        (
            "1,2,3",
            "1,2,3",
            "Numbers are written like 12 or 1.5, with at most 15 digits.",
            None,
        ),
        (
            "\"C:\\temp\"",
            "\"C:\\temp\"",
            "In a text, write \\\\ for one \\.",
            Some("\"C:\\\\temp\""),
        ),
        (
            "entry.odd == \"odd\"",
            "\"odd\"",
            "Odd one has no option “odd”. It has only Odd (\"a\\\"b\\\\\").",
            Some("\"a\\\"b\\\\\""),
        ),
        (
            "entry.fiefs.all(var, true)",
            "var",
            "“var” is a word of the language. Take another name here.",
            None,
        ),
        (
            "entry.fiefs.all(in, true)",
            "in",
            "“in” is a word of the language. Take another name here.",
            None,
        ),
        (
            "entry.fiefs.all(größe, true)",
            "größe",
            "A name like “größe” can only have the letters a to z here.",
            None,
        ),
    ] {
        let mistakes = Expression::check(source, &other).unwrap_err();
        let units: Vec<u16> = source.encode_utf16().collect();
        let m = &mistakes[0];
        let at = String::from_utf16(&units[m.start as usize..m.end as usize]).unwrap();
        let got = (at.as_str(), m.message.as_str(), m.instead.as_deref());
        if got != (marked, message, instead) {
            wrong.push(format!("{source}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    // A label that is a number doesn't take the numbers away.
    assert!(Expression::check("inYear(1100) == entry._to", &other).is_ok());
    let e = Expression::check("entry.odd == \"a\\\"b\\\\\"", &other).unwrap();
    let data = entry(&[("odd", word("a\"b\\"))]);
    let expected = Outcome::Is {
        value: Datum::YesNo(true),
        about: false,
    };
    assert_eq!(e.run(&data, &plain(YEAR)), expected);
}

/// Nothing linked is 0 of them, but no sum: that one waits for the list.
#[test]
fn lists_with_nothing_in_them() {
    let empty = [entry(&[]), entry(&[("fiefs", Datum::List(vec![]))])];
    for data in empty {
        for (source, expected) in [
            ("count(entry.fiefs)", "0"),
            ("count(entry.fiefs.filter(f, f.income > 1))", "0"),
            ("has(entry.fiefs)", "false"),
            ("entry.fiefs.exists(f, f.taxed)", "false"),
            ("sum(entry.fiefs.map(f, f.income))", "needs Fiefs"),
            (
                "sum(entry.fiefs.filter(f, f.taxed).map(f, f.income)) + entry.sons",
                "needs Fiefs, Sons",
            ),
        ] {
            assert_eq!(told(source, &data), expected, "{source}");
        }
    }
    assert_eq!(told("has(entry.fiefs)", &edda()), "true");
}

#[test]
fn names_that_are_refused_say_why() {
    let mut person = person();
    let why = "Heir is a link.".to_string();
    person.refused.insert("heir".into(), why.clone());
    let mistakes = Expression::check("entry.heir == 1", &person).unwrap_err();
    assert_eq!((mistakes[0].start, &mistakes[0].message), (6, &why));
}

#[test]
fn the_fields_a_text_mentions() {
    let source = r#"entry.a + entry["in"] + f.b + "entry.c" + entry . d + entry.a.e + entry["#;
    assert_eq!(mentions(source), ["a", "in", "d"]);
}
