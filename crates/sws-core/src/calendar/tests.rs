use proptest::prelude::*;

use super::*;
use crate::seconds::day_of;

const DAY: i64 = 86_400;
const MIN: i64 = i64::MIN;
const MAX: i64 = i64::MAX;

fn month(name: &str, days: u32) -> Month {
    Month {
        name: name.into(),
        days,
        ..Month::default()
    }
}

fn day(year: i64, month: usize, day: u32) -> DayOf {
    DayOf { year, month, day }
}

fn naming(name: &str, short: &str) -> Naming {
    Naming {
        name: name.into(),
        short: short.into(),
    }
}

fn era(short: &str, begins: DayOf) -> Era {
    Era {
        name: format!("Age of {short}"),
        short: short.into(),
        begins,
        first: 1,
    }
}

fn leap(every: u32, years: &[u32], month: usize, days: i32) -> Leap {
    Leap {
        every,
        years: years.to_vec(),
        month,
        days,
    }
}

fn gregorian() -> Rules {
    let names =
        "January February March April May June July August September October November December";
    let days = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    Rules {
        months: names
            .split(' ')
            .zip(days)
            .map(|(n, d)| Month {
                short: n[..3].into(),
                ..month(n, d)
            })
            .collect(),
        leap: vec![
            leap(4, &[4], 1, 1),
            leap(100, &[100], 1, -1),
            leap(400, &[400], 1, 1),
        ],
        eras: vec![era("AD", day(1, 0, 1))],
        before: Some(naming("Before Christ", "BC")),
        week: "Mon Tue Wed Thu Fri Sat Sun"
            .split(' ')
            .map(Into::into)
            .collect(),
        place: Place {
            on: day(1970, 0, 1),
            at: 0,
            weekday: 3,
        },
        ..Rules::default()
    }
}

/// 13 months of 28 days, a feast day outside them (two every fourth year), days of 30 hours.
fn vail() -> Rules {
    let names = "Thaw Sowing Greening Rainmonth Highsun Goldmonth Harvest Emberfall Leaffall Mistmonth Frostfall Longnight Deepwinter";
    let mut months: Vec<Month> = names.split(' ').map(|n| month(n, 28)).collect();
    months.push(Month {
        outside: true,
        ..month("Midwinter", 1)
    });
    Rules {
        day: Day {
            hours: 30,
            minutes: 60,
            seconds: 108_000,
        },
        months,
        leap: vec![leap(4, &[4], 13, 1)],
        eras: vec![era("AF", day(1, 0, 1))],
        before: Some(naming("Before the Founding", "BF")),
        ..Rules::default()
    }
}

/// The first era begins in the middle of a year, the second at the start of one.
fn two_eras() -> Rules {
    Rules {
        eras: vec![era("AE", day(412, 2, 3)), era("NE", day(900, 0, 1))],
        before: Some(naming("Before the Empire", "BE")),
        ..gregorian()
    }
}

fn leap_month() -> Rules {
    Rules {
        months: vec![
            month("Adar", 30),
            month("Second Adar", 0),
            month("Nisan", 29),
        ],
        leap: vec![leap(19, &[3, 6, 8, 11, 14, 17, 19], 1, 30)],
        ..Rules::default()
    }
}

fn one_day() -> Rules {
    Rules {
        days: 1,
        ..Rules::default()
    }
}

fn plain(days: u32) -> Counted {
    counted(Rules::plain_count(days))
}

fn counted(rules: Rules) -> Counted {
    Counted::new(rules).unwrap()
}

fn refused(rules: Rules) -> String {
    Counted::new(rules).unwrap_err().to_string()
}

fn at(c: &Counted, year: i64, month: usize, day: u32) -> i64 {
    c.tick(&Date::day(year, month, day)).unwrap()
}

/// What was understood, or what was refused and offered instead.
fn told(c: &Counted, text: &str) -> String {
    match c.read(text) {
        Ok(r) => r.understood,
        Err(r) => match offered(&r)[..] {
            [] => format!("✗ {}", r.message),
            ref offers => format!("✗ {} → {}", r.message, offers.join(" | ")),
        },
    }
}

fn offered(r: &Refusal) -> Vec<String> {
    r.offers.clone().into_iter().collect()
}

fn bounds(c: &Counted, text: &str) -> (i64, i64) {
    let r = c.read(text).unwrap_or_else(|r| panic!("{text}: {r:?}"));
    (r.lo, r.hi)
}

// The arithmetic

#[test]
fn known_dates_of_our_own_calendar() {
    let c = counted(gregorian());
    for (y, m, d, seconds) in [
        (1970, 1, 1, 0),
        (2000, 2, 29, 951_782_400),
        (2000, 3, 1, 951_868_800),
        (1900, 2, 28, -2_203_977_600),
        (1900, 3, 1, -2_203_891_200),
        (1, 1, 1, -62_135_596_800),
        (0, 12, 31, -62_135_683_200),
        (9999, 12, 31, 253_402_214_400),
    ] {
        assert_eq!(at(&c, y, m - 1, d), seconds, "{y}-{m}-{d}");
        let date = c.date_at(seconds).unwrap();
        assert_eq!((date.year, date.month, date.day), (y, m - 1, d));
    }
    assert_eq!(c.tick(&Date::day(1900, 1, 29)), None);
    let weekday = |y, m, d| c.weekday(&Date::day(y, m, d)).unwrap();
    assert_eq!(weekday(2000, 1, 29), "Tue");
    assert_eq!(weekday(1066, 9, 20), "Sat"); // 14 October 1066 of the old calendar
    assert_eq!(
        c.written(&Date::day(0, 11, 31)).unwrap(),
        "31 December 1 BC"
    );
    assert_eq!(told(&c, "29 Feb 2000"), "29 February 2000 AD");
}

/// Days counted one by one, as a check that doesn't share the arithmetic.
#[test]
fn the_calendar_goes_on_day_by_day() {
    for rules in [gregorian(), vail(), two_eras(), leap_month(), one_day()] {
        let c = counted(rules);
        let from = at(&c, -401, 0, 1);
        let (mut y, mut m, mut d) = (-401, 0, 1);
        for n in 0..40_000 {
            let t = from + n * c.day_seconds();
            let date = c.date_at(t).unwrap();
            assert_eq!((date.year, date.month, date.day, date.second), (y, m, d, 0));
            d += 1;
            while i64::from(d) > c.lengths(y)[m] {
                (m, d) = (m + 1, 1);
                if m == c.lengths(y).len() {
                    (y, m) = (y + 1, 0);
                }
            }
        }
    }
}

#[test]
fn both_ways_at_the_ends_of_time() {
    for rules in [gregorian(), vail(), two_eras(), leap_month(), one_day()] {
        let c = counted(rules);
        for t in [MIN + 1, MIN + 2, -1, 0, 1, MAX - 2, MAX - 1] {
            let date = c.date_at(t).unwrap();
            assert_eq!(c.tick(&date), Some(t));
            assert!(c.written(&date).is_some());
        }
        // The ends themselves mean open.
        for t in [MIN, MAX] {
            assert_eq!(c.date_at(t), None);
        }
        for y in [MIN, MAX] {
            assert_eq!(c.tick(&Date::day(y, 0, 1)), None);
            assert_eq!(c.extent(&Date::day(y, 0, 1)), None);
        }
        let last = c.date_at(MAX - 1).unwrap().to(Unit::Year);
        assert_eq!(c.extent(&last), None);
    }
}

#[test]
fn eras_begin_and_end() {
    let c = counted(two_eras());
    let said = |y, m, d| c.written(&Date::day(y, m, d)).unwrap();
    assert_eq!(said(412, 2, 2), "2 March 1 BE");
    assert_eq!(said(412, 2, 3), "3 March 1 AE");
    assert_eq!(said(413, 0, 1), "1 January 2 AE");
    assert_eq!(said(411, 11, 31), "31 December 2 BE");
    assert_eq!(said(899, 11, 31), "31 December 488 AE");
    assert_eq!(said(900, 0, 1), "1 January 1 NE");
    // A year that an era begins in is two: each has its part.
    let begin = at(&c, 412, 2, 3);
    assert_eq!(bounds(&c, "1 BE"), (at(&c, 412, 0, 1), begin - 1));
    assert_eq!(bounds(&c, "1 AE"), (begin, at(&c, 413, 0, 1) - 1));
    assert_eq!(bounds(&c, "March 1 BE"), (at(&c, 412, 2, 1), begin - 1));
    assert_eq!(bounds(&c, "March 1 AE"), (begin, at(&c, 412, 3, 1) - 1));
    assert_eq!(
        told(&c, "2 March 1 AE"),
        "✗ AE begins on 3 March 1 AE. → 2 March 1 BE"
    );
    assert_eq!(
        told(&c, "January 1 AE"),
        "✗ AE begins on 3 March 1 AE. → January 1 BE"
    );
    assert_eq!(
        told(&c, "4 March 1 BE"),
        "✗ AE begins on 3 March 1 AE. → 4 March 1 AE"
    );
    // Past its end.
    let r = c.read("10 May 490 AE").unwrap();
    assert_eq!(r.understood, "10 May 490 AE");
    assert_eq!(r.also.as_deref(), Some("2 NE"));
    assert_eq!(r.lo, at(&c, 901, 4, 10));
    assert_eq!(c.read("490").unwrap().also.as_deref(), Some("2 NE"));
    assert_eq!(c.read("488 AE").unwrap().also, None);

    let mut zero = vail();
    zero.eras[0].first = 0;
    let c = counted(zero);
    assert_eq!(bounds(&c, "0").0, at(&c, 1, 0, 1));
    assert_eq!(bounds(&c, "1 BF").0, at(&c, 0, 0, 1));
    assert_eq!(bounds(&c, "-1"), bounds(&c, "1 BF"));
    assert_eq!(
        told(&c, "0 BF"),
        "✗ There is no year 0 BF. The year before 0 AF is 1 BF."
    );
}

#[test]
fn one_date_in_two_calendars() {
    let (ours, theirs) = (counted(gregorian()), counted(vail()));
    let there = |c: &Counted, date: Date, o: &Counted| {
        let (a, b) = c.convert(&date, o).unwrap();
        o.written_range(&a, &b).unwrap()
    };
    // Vail's year 0 begins with 1970. Its days are a quarter longer.
    assert_eq!(there(&ours, Date::day(1970, 0, 1), &theirs), "1 Thaw 1 BF");
    assert_eq!(
        there(&ours, Date::day(1970, 0, 2), &theirs),
        "1 to 2 Thaw 1 BF"
    );
    assert_eq!(
        there(&theirs, Date::day(0, 0, 25), &ours),
        "31 January to 1 February 1970 AD"
    );
    assert_eq!(
        there(&theirs, Date::day(0, 0, 1).to(Unit::Month), &ours),
        "1 January to 4 February 1970 AD"
    );
}

// Definitions

const INVISIBLE: &str = "A name can't have line breaks or invisible signs.";

#[test]
fn definitions_that_are_refused_say_why() {
    let change = |f: &dyn Fn(&mut Rules)| {
        let mut rules = vail();
        f(&mut rules);
        refused(rules)
    };
    let named = |a: &str, b: &str| {
        change(&|r| {
            r.months[0].name = a.into();
            r.months[1].name = b.into();
        })
    };
    let cases = [
        (
            named("Thaw", "thaw"),
            "Two things in this calendar are called “thaw”. Every month and era needs a name of its own.",
        ),
        (
            named("AF", "Sowing"),
            "Two things in this calendar are called “AF”. Every month and era needs a name of its own.",
        ),
        (
            named("412", "Sowing"),
            "“412” can't be a name here: in a date it would be read as something else.",
        ),
        (
            named("circa", "Sowing"),
            "“circa” can't be a name here: in a date it would be read as something else.",
        ),
        (
            named("Year 5", "Sowing"),
            "“Year 5” can't be a name here: in a date it would be read as something else.",
        ),
        (
            named("Moon", "Moon 3"),
            "“Moon 3” can't be told from “Moon” in a date. Change one of them, also if it is a former name.",
        ),
        (
            named("Dawn", "Before Dawn"),
            "“Before Dawn” can't be told from “Dawn” in a date. Change one of them, also if it is a former name.",
        ),
        (
            named("TH", "Sowing"),
            "“TH” can't be a name here: in a date it would be read as something else.",
        ),
        (
            named(" Thaw", "Sowing"),
            "“ Thaw” can't begin or end with a space.",
        ),
        (named("Th\naw", "Sowing"), INVISIBLE),
        (named("Th\u{202e}aw", "Sowing"), INVISIBLE),
        (named("Th\u{200b}aw", "Sowing"), INVISIBLE),
        (named("Th\u{2060}aw", "Sowing"), INVISIBLE),
        (named("Th\u{feff}aw", "Sowing"), INVISIBLE),
        (named("Thaw\u{200c}", "Sowing"), INVISIBLE),
        (named("\u{200d}Thaw", "Sowing"), INVISIBLE),
        (named("Th \u{200d}aw", "Sowing"), INVISIBLE),
        (
            change(&|r| r.months[0].short = "x".repeat(21)),
            "A short name can have up to 20 characters.",
        ),
        (
            change(&|r| r.eras[0].short = "x".repeat(21)),
            "A short name can have up to 20 characters.",
        ),
        (
            change(&|r| {
                r.eras = (0..201)
                    .map(|n| era(&format!("e{n}"), day(n, 0, 1)))
                    .collect()
            }),
            "A calendar can have up to 200 eras.",
        ),
        (
            change(&|r| r.leap = vec![leap(4, &[4], 0, 1); 101]),
            "A calendar can have up to 100 leap rules.",
        ),
        (
            change(&|r| r.leap[0].every = 0),
            "A leap rule must repeat every year or every few years, not every 0.",
        ),
        (
            change(&|r| r.week = vec!["d".into(); 101]),
            "A week can have up to 100 days.",
        ),
        (
            change(&|r| r.week = vec!["d".repeat(41)]),
            "A name can have up to 40 characters.",
        ),
        (
            change(&|r| r.place.weekday = 1),
            "The day of the week that places the week in time isn't in it.",
        ),
        (
            change(&|r| r.months[0].former = vec!["old".into(); 21]),
            "A month can have up to 20 former names.",
        ),
        (
            change(&|r| r.months[0].former = vec!["1 ".repeat(2_400) + "x"]),
            "A name can have up to 40 characters.",
        ),
        (
            change(&|r| r.months[0].former = vec!["Sowing 3".into()]),
            "“Sowing 3” can't be told from “Sowing” in a date. Change one of them, also if it is a former name.",
        ),
        (
            change(&|r| {
                r.months[0].former = vec!["Moon".into()];
                r.months[1].name = "Moon 3".into();
            }),
            "“Moon 3” can't be told from “Moon” in a date. Change one of them, also if it is a former name.",
        ),
        (named(" ", "Sowing"), "Every month and era needs a name."),
        (
            named(&"x".repeat(41), "Sowing"),
            "A name can have up to 40 characters.",
        ),
        (
            change(&|r| r.day.seconds = 100_000),
            "A day of 30 × 60 minutes can't have 100000 seconds: every minute needs the same whole number of them. The nearest is 100800.",
        ),
        (
            change(&|r| r.day.hours = 0),
            "A day needs at least one hour, and an hour at least one minute.",
        ),
        (
            change(&|r| r.day.seconds = 10_800_000),
            "A day can have up to 10000000 seconds.",
        ),
        (
            change(&|r| r.leap[0].days = -2),
            "“Midwinter” would have fewer than no days in year 4.",
        ),
        (
            change(&|r| r.leap[0].years = vec![5]),
            "A leap rule that repeats every 4 years can only name the years 1 to 4 of them.",
        ),
        (
            change(&|r| r.leap[0].month = 14),
            "A leap rule names a month that isn't there.",
        ),
        (
            change(&|r| {
                r.leap = vec![
                    leap(97, &[1], 0, 1),
                    leap(101, &[1], 0, 1),
                    leap(2, &[1], 0, 1),
                ]
            }),
            "The leap rules together must repeat within 10000 years.",
        ),
        (
            change(&|r| r.months[3].days = 100_000),
            "A year can have up to 100000 days.",
        ),
        (
            change(&|r| r.months = (0..101).map(|n| month(&format!("m{n}"), 1)).collect()),
            "A calendar can have up to 100 months.",
        ),
        (
            change(&|r| r.eras[0].begins.day = 29),
            "“AF” begins on a day that isn't in this calendar.",
        ),
        (
            change(&|r| r.eras[0].begins.year = MAX),
            "“AF” begins on a day that isn't in this calendar.",
        ),
        (
            change(&|r| r.eras.push(era("NE", day(1, 0, 1)))),
            "“NE” must begin after “AF”.",
        ),
        (
            change(&|r| r.eras[0].first = 2),
            "The first year of “AF” can be 1 or 0.",
        ),
        (
            change(&|r| r.eras.clear()),
            "Years can only count backwards before an era. Add the era first.",
        ),
        (
            change(&|r| r.place.on.month = 20),
            "The day that places this calendar in time isn't in it.",
        ),
        (
            refused(Rules {
                days: 0,
                ..Rules::default()
            }),
            "Year 1 would have no days.",
        ),
    ];
    for (got, expected) in cases {
        assert_eq!(got, expected);
    }
    // February can lose all its days in some years, but no year may.
    let mut empty = leap_month();
    empty.leap = vec![leap(3, &[2], 0, -30), leap(3, &[2], 2, -29)];
    assert_eq!(refused(empty), "Year 2 would have no days.");
}

#[test]
fn definitions_are_plain_data() {
    for definition in [
        Definition::Counted(Box::new(vail())),
        Definition::Counted(Box::new(Rules::plain_count(365))),
        Definition::Names {
            names: vec![Named {
                name: "Age of Ash".into(),
                ..Named::default()
            }],
        },
    ] {
        let json = serde_json::to_string(&definition).unwrap();
        assert_eq!(
            serde_json::from_str::<Definition>(&json).unwrap(),
            definition
        );
    }
    let least = r#"{"kind":"counted","day":{"hours":24,"minutes":60,"seconds":86400},"days":360}"#;
    let Definition::Counted(rules) = serde_json::from_str(least).unwrap() else {
        panic!()
    };
    assert_eq!(*rules, Rules::plain_count(360));
}

#[test]
fn a_calendar_of_names() {
    let end = |lo, hi| {
        Some(NamedEnd {
            calendar: "c".into(),
            entered: "year 5".into(),
            lo,
            hi,
        })
    };
    let named = |name: &str, from, to| Named {
        name: name.into(),
        from,
        to,
    };
    let open = |names| Calendar::new(Definition::Names { names });
    let c = open(vec![
        named("the reign of Aldric I", end(10, 20), end(30, 40)),
        named("Age of Ash", None, None),
        named("Mid-Winter War", end(50, 60), None),
    ])
    .unwrap();
    let read = |text: &str| c.read(text).map(|r| (r.lo, r.hi, r.understood));
    let aldric = Ok((10, 40, "the reign of Aldric I".to_string()));
    assert_eq!(read("Reign of  ALDRIC I"), aldric);
    assert_eq!(read("the reign of Aldric I"), aldric);
    assert_eq!(read("age of ash").unwrap(), (MIN, MAX, "Age of Ash".into()));
    assert_eq!(read("mid-winter war").unwrap().1, MAX);
    let refusal = read("the reign of Aldrik I").unwrap_err();
    assert_eq!(
        refusal.message,
        "Nothing here is called “the reign of Aldrik I”."
    );
    assert_eq!(offered(&refusal), ["the reign of Aldric I"]);
    assert!(offered(&read("112").unwrap_err()).is_empty());

    let why = |names| open(names).err().unwrap().to_string();
    assert_eq!(
        why(vec![named("Ash", None, None), named("the ash", None, None)]),
        "Two names here are “the ash”. Each needs its own."
    );
    assert_eq!(
        why(vec![named("Ash", end(10, 20), end(1, 5))]),
        "“Ash” would end before it begins."
    );
    assert_eq!(
        why(vec![named("", None, None)]),
        "Every name needs some text."
    );
}

/// The largest calendar there can be is still made and read at once, and its longest dates fit.
#[test]
fn the_largest_calendar() {
    let letter = |n: usize| char::from(b'a' + n as u8);
    let names = (0..100).map(|i| format!("{}{}{}", letter(i / 10), letter(i % 10), "x".repeat(38)));
    let rules = Rules {
        months: names.map(|n| month(&n, 900)).collect(),
        leap: (0..100)
            .map(|m| leap(10_000, &(1..=10_000).collect::<Vec<_>>(), m, 100))
            .collect(),
        eras: vec![era("abcdefghijklmnopqrst", day(1, 0, 1))],
        ..Rules::default()
    };
    let started = std::time::Instant::now();
    let c = counted(rules);
    let (a, b) = (
        Date::day(99_999_999, 98, 998),
        Date::day(100_000_001, 99, 999),
    );
    let words = c.written_range(&a, &b).unwrap();
    assert!(words.chars().count() > 150, "{words}");
    assert_eq!(
        bounds(&c, &words),
        (c.tick(&a).unwrap(), c.extent(&b).unwrap().1)
    );
    // Generous: it takes a second or two without optimisation.
    assert!(started.elapsed().as_secs() < 30);
}

// Reading

#[test]
fn what_is_typed_is_understood() {
    let c = counted(vail());
    let d = |y, m, d| at(&c, y, m, d);
    let last = |y, m, day| d(y, m, day) + c.day_seconds() - 1;
    let (frost, mid) = (10, 13);
    let the_day = (d(412, frost, 3), d(412, frost, 3));
    let year = (d(412, 0, 1), d(413, 0, 1) - 1);
    let around = (d(407, 0, 1), d(418, 0, 1) - 1);
    let to_415 = (d(412, 0, 1), d(416, 0, 1) - 1);
    let half_past = the_day.0 + (14 * 60 + 30) * 60;
    for (text, (lo, hi), understood) in [
        ("3 Frostfall 412", the_day, "3 Frostfall 412 AF"),
        ("Frostfall 3, 412 AF", the_day, "3 Frostfall 412 AF"),
        ("412-11-03", the_day, "3 Frostfall 412 AF"),
        ("412-11-3 af", the_day, "3 Frostfall 412 AF"),
        ("the 3rd of FROSTFALL, 412", the_day, "3 Frostfall 412 AF"),
        ("3 Frostfall AF 412", the_day, "3 Frostfall 412 AF"),
        ("3 Frostfall 412 Age of AF", the_day, "3 Frostfall 412 AF"),
        (
            "3 Frostfall 412, 14:30",
            (half_past, half_past),
            "3 Frostfall 412 AF 14:30",
        ),
        (
            "412-11-03 at 14:30",
            (half_past, half_past),
            "3 Frostfall 412 AF 14:30",
        ),
        (
            "Frostfall 412",
            (d(412, frost, 1), last(412, frost, 28)),
            "Frostfall 412 AF",
        ),
        ("412", year, "412 AF"),
        ("year 412", year, "412 AF"),
        ("Year 412 AF", year, "412 AF"),
        (
            "year 412 day 30",
            (d(412, 1, 2), d(412, 1, 2)),
            "2 Sowing 412 AF",
        ),
        (
            "Midwinter 413",
            (d(413, mid, 1), d(413, mid, 1)),
            "Midwinter 413 AF",
        ),
        // Two days in a leap year.
        (
            "Midwinter 412",
            (d(412, mid, 1), last(412, mid, 2)),
            "Midwinter 412 AF",
        ),
        (
            "circa 412",
            around,
            "About 412 AF: some time from 407 to 417 AF",
        ),
        (
            "c. 412",
            around,
            "About 412 AF: some time from 407 to 417 AF",
        ),
        (
            "c.412",
            around,
            "About 412 AF: some time from 407 to 417 AF",
        ),
        (
            "ca 412",
            around,
            "About 412 AF: some time from 407 to 417 AF",
        ),
        (
            "about 412",
            around,
            "About 412 AF: some time from 407 to 417 AF",
        ),
        ("~412", around, "About 412 AF: some time from 407 to 417 AF"),
        (
            "412 ± 10",
            (d(402, 0, 1), d(423, 0, 1) - 1),
            "About 412 AF: some time from 402 to 422 AF",
        ),
        (
            "circa 412 +/- 1 year",
            (d(411, 0, 1), d(414, 0, 1) - 1),
            "About 412 AF: some time from 411 to 413 AF",
        ),
        (
            "circa Sowing 412",
            (d(411, 9, 1), last(412, 6, 28)),
            "About Sowing 412 AF: some time from Mistmonth 411 AF to Harvest 412 AF",
        ),
        (
            "circa 3 Thaw 413",
            (d(412, 12, 28), last(413, 0, 8)),
            "About 3 Thaw 413 AF: some time from 28 Deepwinter 412 AF to 8 Thaw 413 AF",
        ),
        (
            "between 412 and 415",
            to_415,
            "Some time from 412 to 415 AF",
        ),
        ("412-415", to_415, "Some time from 412 to 415 AF"),
        ("412 – 415 AF", to_415, "Some time from 412 to 415 AF"),
        ("412 to 415", to_415, "Some time from 412 to 415 AF"),
        ("from 412 to 415", to_415, "Some time from 412 to 415 AF"),
        (
            "3 to 5 Frostfall 412",
            (d(412, frost, 3), last(412, frost, 5)),
            "Some time from 3 to 5 Frostfall 412 AF",
        ),
        (
            "Thaw-5 Sowing 412",
            (d(412, 0, 1), last(412, 1, 5)),
            "Some time from Thaw 412 AF to 5 Sowing 412 AF",
        ),
        (
            "Thaw - 5 Sowing 412",
            (d(412, 0, 1), last(412, 1, 5)),
            "Some time from Thaw 412 AF to 5 Sowing 412 AF",
        ),
        (
            "28 Thaw - Sowing 412",
            (d(412, 0, 28), last(412, 1, 28)),
            "Some time from 28 Thaw 412 AF to Sowing 412 AF",
        ),
        (
            "3 Frostfall 412 to 5 Longnight",
            (d(412, frost, 3), last(412, 11, 5)),
            "Some time from 3 Frostfall to 5 Longnight 412 AF",
        ),
        (
            "5 BF to 3 AF",
            (d(-4, 0, 1), d(4, 0, 1) - 1),
            "Some time from 5 BF to 3 AF",
        ),
        (
            "-5--3",
            (d(-4, 0, 1), d(-1, 0, 1) - 1),
            "Some time from 5 to 3 BF",
        ),
        ("before 412", (MIN, year.0 - 1), "Before 412 AF"),
        ("after 412", (year.1 + 1, MAX), "After 412 AF"),
        (
            "after 3 Frostfall 412",
            (d(412, frost, 4), MAX),
            "After 3 Frostfall 412 AF",
        ),
        ("5 BF", (d(-4, 0, 1), d(-3, 0, 1) - 1), "5 BF"),
        ("-5", (d(-4, 0, 1), d(-3, 0, 1) - 1), "5 BF"),
        ("−5 AF", (d(-4, 0, 1), d(-3, 0, 1) - 1), "5 BF"),
        (
            "3 Frostfall -5",
            (d(-4, frost, 3), d(-4, frost, 3)),
            "3 Frostfall 5 BF",
        ),
    ] {
        assert_eq!(
            (bounds(&c, text), told(&c, text)),
            ((lo, hi), understood.into()),
            "{text}"
        );
    }
}

#[test]
fn what_was_assumed_is_said() {
    let c = counted(vail());
    let assumed = |text: &str| {
        let r = c.read(text).unwrap();
        (r.era, r.width)
    };
    let (af, five) = (Some("AF".to_string()), Some("5 years".to_string()));
    assert_eq!(assumed("412"), (af.clone(), None));
    assert_eq!(assumed("412 AF"), (None, None));
    assert_eq!(assumed("5 BF"), (None, None));
    assert_eq!(assumed("c. 412"), (af.clone(), five.clone()));
    assert_eq!(assumed("c. 412 AF"), (None, five));
    assert_eq!(assumed("c. 412 AF ± 5"), (None, None));
    assert_eq!(assumed("c. Thaw 412 AF").1.unwrap(), "5 months");
    assert_eq!(assumed("c. 3 Thaw 412 AF").1.unwrap(), "5 days");
    assert_eq!(assumed("c. 3 Thaw 412 AF 14:30").1.unwrap(), "5 minutes");
    assert_eq!(assumed("5 BF to 412"), (af, None));
    assert_eq!(assumed("412 to 415 AF"), (None, None));
    assert_eq!(plain(365).read("412").unwrap().era, None);
}

#[test]
fn what_is_refused_says_why() {
    let c = counted(vail());
    for (text, expected) in [
        ("30 Frostfall 412", "✗ Frostfall has 28 days."),
        ("30 Frostfall 12", "✗ Frostfall has 28 days."),
        ("0 Frostfall 412", "✗ Frostfall has 28 days."),
        ("2 Midwinter 413", "✗ Midwinter has 1 day in 413 AF."),
        ("year 413 day 366", "✗ 413 AF has 365 days."),
        ("412-15", "✗ 15 is before 412. → 412 to 415"),
        ("412 to 15 AF", "✗ 15 AF is before 412. → 412 to 415 AF"),
        ("412-411", "✗ 411 is before 412. → 411 to 412 AF"),
        (
            "5 Frostfall 412 to 3 Frostfall 412",
            "✗ 3 Frostfall 412 is before 5 Frostfall 412. → 3 to 5 Frostfall 412 AF",
        ),
        ("0", "✗ There is no year 0. The year before 1 AF is 1 BF."),
        (
            "0 BF",
            "✗ There is no year 0. The year before 1 AF is 1 BF.",
        ),
        (
            "3 Frostfal 412",
            "✗ No month or era here is called “Frostfal”. → 3 Frostfall 412",
        ),
        (
            "the reign of Edda",
            "✗ No month or era here is called “reign of Edda”.",
        ),
        ("412-14-01", "✗ There is no month 14. This calendar has 13."),
        ("3 Frostfall", "✗ The year is missing."),
        ("AF", "✗ The year is missing."),
        ("412 14:30", "✗ A time needs a day before it."),
        (
            "3 Frostfall 412 30:00",
            "✗ A day here has 30 hours of 60 minutes.",
        ),
        ("-5 BF", "✗ A year of BF can't have a minus."),
        ("", "✗ This isn't a date yet. Write it like “1 Thaw 1 AF”."),
        (
            "412 413",
            "✗ This isn't understood as a date. Write it like “1 Thaw 1 AF”.",
        ),
        ("circa", "✗ The year is missing."),
        (
            "circa 412 to 415",
            "✗ This isn't understood as a date. Write it like “1 Thaw 1 AF”.",
        ),
        (
            "412 ± 3 days",
            "✗ The width counts in years here, as the date does.",
        ),
        (
            "year 9223372036854775807",
            "✗ That is too far away to be counted.",
        ),
        (
            "year 92233720368547758070",
            "✗ That is too far away to be counted.",
        ),
        (
            "412 ± 9223372036854775807",
            "✗ That is too far away to be counted.",
        ),
        (
            "c. Thaw 412 ± 9223372036854775807",
            "✗ That is too far away to be counted.",
        ),
        (
            "3 Thaw 412 ± 9223372036854775807",
            "✗ That is too far away to be counted.",
        ),
    ] {
        assert_eq!(told(&c, text), expected, "{text}");
    }
    let long = "4".repeat(10_000);
    assert_eq!(told(&c, &long), "✗ A date can have up to 200 characters.");
    let ours = counted(gregorian());
    assert_eq!(
        told(&ours, "29 February 1900"),
        "✗ February has 28 days in 1900 AD."
    );
    assert_eq!(told(&ours, "29 February 2000"), "29 February 2000 AD");
    let leap = counted(leap_month());
    assert_eq!(
        told(&leap, "Second Adar 4"),
        "✗ There is no Second Adar in year 4."
    );
    assert_eq!(told(&leap, "Second Adar 3"), "Second Adar 3");
    let p = plain(365);
    assert_eq!(told(&p, "year 3 day 366"), "✗ Year 3 has 365 days.");
    assert_eq!(
        told(&p, "3 Frostfall 412"),
        "✗ “Frostfall” isn't understood. This calendar has no months; write it like “year 412 day 1”."
    );
}

#[test]
fn years_before_the_first_without_an_era_for_them() {
    let c = counted(Rules {
        before: None,
        ..vail()
    });
    assert_eq!(told(&c, "-5"), "-5");
    assert_eq!(told(&c, "3 Thaw -5"), "3 Thaw -5");
    assert_eq!(
        told(&c, "0"),
        "✗ There is no year 0. The year before 1 AF is -1."
    );
    assert_eq!(bounds(&c, "-1").0, at(&c, 0, 0, 1));
    let p = plain(360);
    assert_eq!(told(&p, "0"), "year 0");
    assert_eq!(told(&p, "-5"), "year -5");
    assert_eq!(bounds(&p, "year -5 day 3").0, (-5 * 360 + 2) * DAY);
}

#[test]
fn awkward_names() {
    let mut rules = Rules {
        months: [
            "Mid-Winter",
            "May",
            "Mayday",
            "Льдень",
            "Day of Ash",
            "Month 1",
            "Month 11",
            "O’Hare's",
            "3rd Moon",
            "St. John",
        ]
        .map(|n| month(n, 20))
        .into(),
        eras: vec![era("После", day(1, 0, 1))],
        ..Rules::default()
    };
    rules.months[1].former = vec!["Old May".into(), "Mayday".into()];
    let c = counted(rules);
    for (text, understood) in [
        ("3 mid-winter 412", "3 Mid-Winter 412 После"),
        (
            "Mid-Winter - May 412",
            "Some time from Mid-Winter to May 412 После",
        ),
        ("3 May 412", "3 May 412 После"),
        ("3 Mayday 412", "3 Mayday 412 После"),
        ("3 ЛЬДЕНЬ 412 ПОСЛЕ", "3 Льдень 412 После"),
        ("3 day of ash 412", "3 Day of Ash 412 После"),
        ("3 Month 1 412", "3 Month 1 412 После"),
        ("Month 11 3, 412", "3 Month 11 412 После"),
        ("3 O'Hare’s 412", "3 O’Hare's 412 После"),
        ("3 3rd Moon 412", "3 3rd Moon 412 После"),
        ("3 St John 412", "3 St. John 412 После"),
        ("3 old may 412", "3 May 412 После"),
        (
            "3 Льдннь 412",
            "✗ No month or era here is called “Льдннь”. → 3 Льдень 412",
        ),
    ] {
        assert_eq!(told(&c, text), understood, "{text}");
    }
}

#[test]
fn dates_are_written_as_the_calendar_says() {
    let date = Date::day(412, 1, 3);
    let past = Date::day(-4, 1, 3);
    let feast = Date::day(413, 13, 1);
    for (order, short, era, written) in [
        (
            Order::DayMonthYear,
            false,
            true,
            ["3 Sowing 412 AF", "3 Sowing 5 BF", "Midwinter 413 AF"],
        ),
        (
            Order::DayMonthYear,
            true,
            false,
            ["3 So 412", "3 So 5 BF", "Midwinter 413"],
        ),
        (
            Order::MonthDayYear,
            false,
            true,
            ["Sowing 3, 412 AF", "Sowing 3, 5 BF", "Midwinter 413 AF"],
        ),
        (
            Order::YearMonthDay,
            false,
            false,
            ["412, Sowing 3", "5 BF, Sowing 3", "413, Midwinter"],
        ),
        (
            Order::Numbers,
            false,
            true,
            ["412-02-03 AF", "5-02-03 BF", "Midwinter 413 AF"],
        ),
    ] {
        let mut rules = vail();
        rules.months[1].short = "So".into();
        rules.writing = Writing {
            order,
            short,
            era,
            day: true,
        };
        let c = counted(rules);
        assert_eq!([date, past, feast].map(|d| c.written(&d).unwrap()), written);
    }
    let mut rules = vail();
    rules.writing.day = false;
    assert_eq!(counted(rules).written(&date).unwrap(), "Sowing 412 AF");
    // Where the year stands first, the first number is the year if the second can be a day.
    let mut rules = vail();
    rules.writing.order = Order::YearMonthDay;
    let c = counted(rules);
    assert_eq!(told(&c, "412 Sowing 3"), "412 AF, Sowing 3");
    // With a comma a number before a month is the year, also a small one.
    assert_eq!(told(&c, "3, Sowing"), "3 AF, Sowing");
    assert_eq!(told(&c, "3 Sowing 412"), "412 AF, Sowing 3");
}

/// A plain count means what the app has meant until now, in seconds; only a year is now the whole of it.
#[test]
fn the_plain_count_is_todays() {
    for days in [1, 360, 364, 365, 400, 100_000] {
        let c = plain(days);
        let old =
            |text: &str| day_of(&text.to_lowercase().replace("  ", " "), days).map(|d| d * DAY);
        for y in [-9_000_000, -412, -1, 0, 1, 961, 4_480_000] {
            let year = format!("year {y}");
            let next = old(&format!("year {}", y + 1)).unwrap();
            assert_eq!(bounds(&c, &year), (old(&year).unwrap(), next - 1));
            assert_eq!(told(&c, &year), year);
            for d in [1, 2, days, days + 1, 0] {
                let text = format!("Year {y}  day {d}");
                let new = c.read(&text).ok().map(|r| (r.lo, r.hi));
                assert_eq!(new, old(&text).map(|t| (t, t)), "{text}");
            }
            let both = format!("between year {y} day 1 and year {} day {days}", y + 3);
            // Today's end is the first moment of the last day, which is now all in it.
            let last = old(&format!("year {} day {days}", y + 3)).unwrap();
            assert_eq!(bounds(&c, &both), (old(&year).unwrap(), last + DAY - 1));
        }
    }
    // The farthest date in the test worlds.
    let c = plain(400);
    assert_eq!(
        bounds(&c, "year 11200000000 day 1").0,
        4_480_000_000_000 * DAY
    );
}

// Anything at all

const NAMES: [&str; 14] = [
    "Mid-Winter",
    "May",
    "Mayday",
    "Льдень",
    "Day of Ash",
    "Month 1",
    "Month 2",
    "O’Hare's",
    "3rd Moon",
    "St. John",
    "Before Dawn",
    "The Long Night",
    "Ash, the Cold",
    "A 1 B",
];

fn any_leap() -> impl Strategy<Value = Leap> {
    (
        2u32..20,
        prop::collection::vec(1u32..20, 1..4),
        0usize..6,
        -2i32..4,
    )
        .prop_map(|(every, years, month, days)| {
            let years = years.into_iter().map(|y| y % every + 1).collect();
            Leap {
                every,
                years,
                month,
                days,
            }
        })
}

fn any_calendar() -> impl Strategy<Value = Counted> {
    let months = prop::collection::vec((0u32..40, any::<bool>()), 0..7);
    let day = (1u32..40, 1u32..70, 1u32..70);
    let eras = prop::collection::vec((-10i64.pow(11)..10i64.pow(11), 0u32..2), 0..4);
    let writing = (0usize..4, any::<bool>(), any::<bool>());
    let leap = prop::collection::vec(any_leap(), 0..3);
    let place = (-10i64.pow(8)..10i64.pow(8), 1u32..400);
    (
        months,
        day,
        eras,
        writing,
        leap,
        place,
        any::<bool>(),
        0..NAMES.len(),
    )
        .prop_filter_map(
            "every year needs a day",
            |(
                months,
                (hours, minutes, length),
                eras,
                (order, short, era_shown),
                mut leap,
                place,
                before,
                turn,
            )| {
                for l in &mut leap {
                    l.month %= months.len().max(1);
                }
                let mut rules = Rules {
                    day: Day {
                        hours,
                        minutes,
                        seconds: hours * minutes * length,
                    },
                    months: months
                        .iter()
                        .zip(NAMES.into_iter().cycle().skip(turn))
                        .map(|(&(days, outside), name)| Month {
                            outside,
                            ..month(name, days)
                        })
                        .collect(),
                    days: place.1,
                    leap,
                    writing: Writing {
                        order: [
                            Order::DayMonthYear,
                            Order::MonthDayYear,
                            Order::YearMonthDay,
                            Order::Numbers,
                        ][order],
                        day: true,
                        short,
                        era: era_shown,
                    },
                    ..Rules::default()
                };
                rules.place.on = DayOf {
                    month: months.iter().position(|m| m.0 > 9).unwrap_or(0),
                    ..rules.place.on
                };
                rules.place.at = place.0;
                let bare = Counted::new(rules.clone()).ok()?;
                let mut begins: Vec<_> = eras
                    .iter()
                    .map(|&(t, first)| (bare.date_at(t).unwrap(), first))
                    .collect();
                begins.sort_by_key(|(d, _)| (d.year, d.month, d.day));
                begins.dedup_by_key(|(d, _)| (d.year, d.month, d.day));
                rules.eras = begins
                    .iter()
                    .zip(["AE", "После", "Age 3"])
                    .map(|((d, first), short)| Era {
                        first: *first,
                        ..era(short, self::day(d.year, d.month, d.day))
                    })
                    .collect();
                rules.before =
                    (before && !rules.eras.is_empty()).then(|| naming("Dark Years", "DY"));
                Some(Counted::new(rules).unwrap())
            },
        )
}

fn some_calendar() -> impl Strategy<Value = Counted> {
    prop_oneof![
        Just(counted(gregorian())),
        Just(counted(vail())),
        Just(counted(two_eras())),
        any_calendar(),
        any_calendar(),
        any_calendar(),
    ]
}

/// Near and far alike.
fn moment() -> impl Strategy<Value = i64> {
    prop_oneof![
        -10i64.pow(8)..10i64.pow(8),
        -10i64.pow(11)..10i64.pow(11),
        any::<i64>(),
        (0u32..63, any::<i64>()).prop_map(|(shift, t)| t >> shift),
        Just(MIN + 1),
        Just(MAX - 1),
    ]
    .prop_filter("the ends are open", |t| ![MIN, MAX].contains(t))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 5_000, ..ProptestConfig::default() })]

    #[test]
    fn seconds_to_date_and_back(c in some_calendar(), t in moment(), step in 1i64..200_000) {
        let date = c.date_at(t).unwrap();
        prop_assert_eq!(c.tick(&date), Some(t));
        if let Some(later) = t.checked_add(step).and_then(|t| c.date_at(t)) {
            let order = |d: &Date| (d.year, d.month, d.day, d.second);
            prop_assert!(order(&later) > order(&date));
        }
    }

    #[test]
    fn date_to_seconds_and_back(c in some_calendar(), y in any::<i64>(), near in -5_000i64..5_000, far in any::<bool>(), m in 0usize..14, d in 1u32..45) {
        let y = if far { y } else { near };
        let date = Date::day(y, m, d);
        let real = c.lengths(y).get(m).is_some_and(|l| i64::from(d) <= *l);
        match c.tick(&date) {
            Some(t) => {
                prop_assert!(real);
                prop_assert_eq!(c.date_at(t).unwrap(), date);
            }
            None => prop_assert!(!real || far),
        }
    }

    /// Every unit a moment lies in: it holds the moment, and its words give the same bounds again.
    #[test]
    fn what_is_written_is_read_back(c in some_calendar(), t in moment(), other in moment()) {
        for unit in [Unit::Year, Unit::Month, Unit::Day, Unit::Minute] {
            let date = c.date_at(t).unwrap().to(unit);
            let words = c.written(&date).unwrap();
            let Some((lo, hi)) = c.extent(&date) else {
                prop_assert_eq!(c.read(&words).unwrap_err().message, "That is too far away to be counted.");
                continue;
            };
            prop_assert!(lo <= t && t <= hi);
            let read = c.read(&words);
            prop_assert!(read.is_ok(), "{} {:?}", words, read);
            let read = read.unwrap();
            // A day is its first moment; so is a month that is one day outside the months.
            let whole = |d: &Date| unit == Unit::Year || unit == Unit::Month && !c.is_feast(d.year, d.month);
            prop_assert_eq!((read.lo, read.hi), (lo, if whole(&date) { hi } else { lo }), "{}", &words);
            prop_assert_eq!(read.also, None, "{}", &words);

            let second = c.date_at(other).unwrap().to(unit);
            let (a, b) = if t <= other { (date, second) } else { (second, date) };
            let (Some(first), Some(last)) = (c.extent(&a), c.extent(&b)) else { continue };
            let words = c.written_range(&a, &b).unwrap();
            let read = c.read(&words);
            prop_assert!(read.is_ok(), "{} {:?}", words, read);
            let read = read.unwrap();
            prop_assert_eq!(read.lo, first.0, "{}", &words);
            let one = c.written(&b).unwrap() == words;
            let moment = unit == Unit::Minute || one && !whole(&b);
            prop_assert_eq!(read.hi, if moment { last.0 } else { last.1 }, "{}", &words);

            // What stands in other units on both sides is told apart too.
            for (x, y) in [(a.to(Unit::Year), b), (a.to(Unit::Month), b), (a, b.to(Unit::Year)), (a, b.to(Unit::Month))] {
                let (Some(first), Some(last)) = (c.extent(&x), c.extent(&y)) else { continue };
                if x.unit != y.unit && first.0 <= last.1 && unit != Unit::Minute && c.written(&x) != c.written(&y) {
                    let words = c.written_range(&x, &y).unwrap();
                    let read = c.read(&words).map(|r| (r.lo, r.hi));
                    prop_assert_eq!(read, Ok((first.0, last.1)), "{}", &words);
                }
            }
        }
    }

    #[test]
    fn random_text_never_panics(c in some_calendar(), text in "\\PC{0,60}", parts in prop::collection::vec(prop::sample::select(vec![
        "3", "412", "0", "-", "–", " ", " ", ",", ":", "±", "~", "to", "and", "between", "before", "after", "circa", "c.", "year", "day",
        "of", "May", "Mid-Winter", "Mid", "AE", "DY", "Midwinter", "9223372036854775807", "14:30", "412-11-03", "ß", "İ", "\u{301}", "\n",
    ]), 0..12)) {
        for text in [text, parts.concat(), parts.join(" ")] {
            match c.read(&text) {
                Ok(r) => prop_assert!(r.lo <= r.hi && !r.understood.is_empty()),
                Err(r) => prop_assert!(!r.message.is_empty()),
            }
        }
    }
}

/// Never understood silently as what was probably not meant.
#[test]
fn what_could_mean_two_things() {
    let (c, p, two) = (counted(vail()), plain(365), counted(two_eras()));
    let days = "Some time from 3 to 5 Frostfall 412 AF";
    let (day, month) = ("3 Frostfall 412 AF", "Frostfall 412 AF");
    for (c, text, expected) in [
        // A dash beside the only month is no range.
        (&c, "3-Frostfall 412", day),
        (&c, "3 Frostfall-412", day),
        (&c, "3 Frostfall - 412", day),
        (&c, "Frostfall-412", month),
        (&c, "412-Frostfall", month),
        // Days and not years.
        (
            &c,
            "Frostfall 3 to Longnight 5, 412",
            "Some time from 3 Frostfall to 5 Longnight 412 AF",
        ),
        (
            &c,
            "Frostfall 3 - Longnight 5, 412 AF",
            "Some time from 3 Frostfall to 5 Longnight 412 AF",
        ),
        (
            &two,
            "May 5 to June 3, 412",
            "Some time from 5 May to 3 June 412 AE",
        ),
        (&c, "Frostfall 3 to 5, 412", days),
        (&c, "Frostfall 3-5, 412", days),
        (&c, "Frostfall 3 to 5, 412 AF", days),
        (&c, "3rd to 5th Frostfall 412", days),
        (&c, "3 Frostfall 412 to 5th", days),
        (&c, "Frostfall 3rd 412", day),
        (&c, "Frostfall 3rd", "✗ The year is missing."),
        (
            &c,
            "Frostfall 30 to Longnight 5, 412",
            "✗ Frostfall has 28 days.",
        ),
        (&c, "30-Frostfall", "✗ The year is missing."),
        // Only a year.
        (
            &c,
            "3 Frostfall 412 to 415",
            "Some time from 3 Frostfall 412 AF to 415 AF",
        ),
        (
            &c,
            "412 to 3 Frostfall 415",
            "Some time from 412 AF to 3 Frostfall 415 AF",
        ),
        (
            &c,
            "Frostfall 412-415",
            "Some time from Frostfall 412 AF to 415 AF",
        ),
        // It stays open.
        (
            &c,
            "5-3 Frostfall 412",
            "✗ It isn't clear whether “5” is a day or a year. → 3 to 5 Frostfall 412 AF | 5 AF to 3 Frostfall 412 AF",
        ),
        (
            &c,
            "28 to 3 Frostfall 412",
            "✗ It isn't clear whether “28” is a day or a year. → 3 to 28 Frostfall 412 AF | 28 AF to 3 Frostfall 412 AF",
        ),
        (
            &c,
            "30 to 3 Frostfall 412",
            "✗ It isn't clear whether “30” is a day or a year. → 30 AF to 3 Frostfall 412 AF",
        ),
        (
            &c,
            "3 Frostfall 412 to 8",
            "✗ It isn't clear whether “8” is a day or a year. → 3 to 8 Frostfall 412 AF",
        ),
        (
            &c,
            "3 Frostfall 5 to 8",
            "✗ It isn't clear whether “8” is a day or a year. → 3 to 8 Frostfall 5 AF | 3 Frostfall 5 AF to 8 AF",
        ),
        (
            &c,
            "Frostfall 3 to 5",
            "✗ It isn't clear whether “5” is a day or a year. → Frostfall 3 AF to 5 AF",
        ),
        (
            &c,
            "Frostfall 1,200",
            "✗ It isn't clear whether “1,200” is one number or two. → Frostfall 1200 | Frostfall 1, 200",
        ),
        (
            &c,
            "Frostfall 1.200",
            "✗ It isn't clear whether “1.200” is one number or two. → Frostfall 1200",
        ),
        (
            &c,
            "Frostfall 1,200 AF",
            "✗ It isn't clear whether “1,200” is one number or two. → Frostfall 1200 AF | Frostfall 1, 200 AF",
        ),
        (
            &c,
            "1,200,000",
            "✗ It isn't clear whether “1,200” is one number or two. → 1200000",
        ),
        // Eras.
        (
            &c,
            "412-10 BF",
            "✗ “412-10 BF” can mean two things. → 412 to 410 BF | 412 to 10 BF",
        ),
        (&c, "412 to 10 BF", "Some time from 412 to 10 BF"),
        (
            &c,
            "5 BF to 3",
            "✗ It isn't clear which era the second year is in. → 5 to 3 BF | 5 BF to 3 AF",
        ),
        (&two, "5 NE to 600", "Some time from 5 to 600 NE"),
        (&two, "107 NE to 117", "Some time from 107 to 117 NE"),
        (&two, "107 to 117 NE", "Some time from 107 to 117 NE"),
        (&two, "412 to 2 NE", "Some time from 412 AE to 2 NE"),
        // Nothing typed is lost.
        (
            &c,
            "Frostfall3 412",
            "✗ No month or era here is called “Frostfall3”. → Frostfall 3 412",
        ),
        (
            &c,
            "3 Frostfall412",
            "✗ No month or era here is called “Frostfall412”. → 3 Frostfall 412",
        ),
        (
            &c,
            "Thaw14:30",
            "✗ No month or era here is called “Thaw14”.",
        ),
        // Small things.
        (&c, "year +5", "5 AF"),
        (&c, "year 5 day +3", "3 Thaw 5 AF"),
        (&c, "in 412", "412 AF"),
        (
            &c,
            "since 412",
            "✗ “since” isn't understood in a date. Write it like “1 Thaw 1 AF”.",
        ),
        (
            &c,
            "early Frostfall 412",
            "✗ “early” isn't understood in a date. Write it like “1 Thaw 1 AF”.",
        ),
        (
            &c,
            "412 or 413",
            "✗ “or” isn't understood in a date. Write it like “1 Thaw 1 AF”.",
        ),
        (
            &p,
            "5-3-1",
            "✗ This calendar has no months. Write it like “year 412 day 1”.",
        ),
        (
            &c,
            "3 Frostfall 412 to 3 Frostfall 412",
            "Some time within 3 Frostfall 412 AF",
        ),
    ] {
        assert_eq!(told(c, text), expected, "{text}");
    }
    // The day after the range is the first one after its last day.
    let after = bounds(&c, "after 5 Frostfall 412").0;
    assert_eq!(bounds(&c, "3 to 5 Frostfall 412").1 + 1, after);
    // In a calendar that writes the month first.
    let mut rules = vail();
    rules.writing.order = Order::MonthDayYear;
    assert_eq!(
        told(&counted(rules), "Frostfall 3 to Longnight 5, 412"),
        "Some time from Frostfall 3, 412 AF to Longnight 5, 412 AF"
    );
}

/// The writing decides how dates look, not what is said about them.
#[test]
fn days_that_are_not_written_are_still_said() {
    let mut rules = vail();
    rules.writing.day = false;
    let c = counted(rules);
    for (text, expected) in [
        ("3 Frostfall 412", "3 Frostfall 412 AF"),
        ("3 Frostfall 412 14:30", "3 Frostfall 412 AF 14:30"),
        ("after 3 Frostfall 412", "After 3 Frostfall 412 AF"),
        (
            "5 Frostfall 412 to 3 Frostfall 412",
            "✗ 3 Frostfall 412 is before 5 Frostfall 412. → 3 to 5 Frostfall 412 AF",
        ),
        ("", "✗ This isn't a date yet. Write it like “1 Thaw 1 AF”."),
    ] {
        assert_eq!(told(&c, text), expected, "{text}");
    }
    let (a, b) = (Date::day(412, 0, 3), Date::day(412, 1, 5));
    assert_eq!(c.written_range(&a, &b).unwrap(), "Thaw to Sowing 412 AF");
}

/// Past the end of its era a year is whole, also if another era begins in it.
#[test]
fn a_year_past_its_era() {
    let mut rules = two_eras();
    rules.eras.push(era("LE", day(950, 5, 1)));
    let c = counted(rules);
    let r = c.read("539 AE").unwrap();
    assert_eq!((r.lo, r.hi), (at(&c, 950, 0, 1), at(&c, 951, 0, 1) - 1));
    assert_eq!(r.also.as_deref(), Some("1 LE"));
    // In its own era it still ends where the next begins.
    assert_eq!(bounds(&c, "51 NE").1, at(&c, 950, 5, 1) - 1);
}

#[test]
fn former_names_never_mean_another_month() {
    let mut rules = vail();
    rules.months[0].former = vec!["Icemelt".into(), "Shared".into(), "Sowing".into()];
    rules.months[1].former = vec!["Shared".into()];
    let c = counted(rules);
    assert_eq!(told(&c, "3 Icemelt 412"), "3 Thaw 412 AF");
    assert_eq!(told(&c, "3 Sowing 412"), "3 Sowing 412 AF");
    let shared = "✗ No month or era here is called “Shared”.";
    assert_eq!(told(&c, "3 Shared 412"), shared);
}

/// A thousand names as long as a text can be, all nearly the one that is typed.
#[test]
fn a_slip_is_found_at_once_among_many_names() {
    let names = (0..1_000).map(|n| Named {
        name: format!("{}{n:04}", "x".repeat(196)),
        ..Named::default()
    });
    let c = Calendar::new(Definition::Names {
        names: names.collect(),
    })
    .unwrap();
    let started = std::time::Instant::now();
    let slip = format!("{}y0007", "x".repeat(195));
    assert!(offered(&c.read(&slip).unwrap_err())[0].ends_with("x0007"));
    // Generous: it takes a few hundredths of a second.
    assert!(started.elapsed().as_secs() < 5);
}

/// Every offer must be a text that is then read.
#[test]
fn what_is_offered_can_be_read() {
    let c = counted(two_eras());
    for text in [
        "412-15",
        "412 to 15 AE",
        "9 to 3 May 412",
        "3 May 412 to 8",
        "5 May 412 to 3 May 412",
        "3 Mayy 412",
        "May3 412",
        "May 1,200",
        "January 1 AE",
        "4 March 1 BE",
        "5 BE to 3",
        "412-10 BE",
    ] {
        let offers = offered(&c.read(text).unwrap_err());
        assert!(!offers.is_empty(), "{text}");
        for offer in offers {
            assert!(c.read(&offer).is_ok(), "{text} → {offer}");
        }
    }
    // Not what can't.
    assert_eq!(told(&c, "Mayy"), "✗ No month or era here is called “Mayy”.");
}

/// A number that could be a day or a year is only understood if one of the two is impossible.
#[test]
fn a_day_or_a_year() {
    let (c, p) = (counted(vail()), plain(365));
    let day = "3 Frostfall 412 AF";
    let both = "✗ It isn't clear whether “3” is a day or a year. → 3 Frostfall 412 AF | Frostfall 3 AF to 412 AF";
    let years =
        "✗ It isn't clear whether “5” is a day or a year. → Frostfall 3 AF to Longnight 5 AF";
    let missing = "✗ The year is missing.";
    let two = "✗ “412-10 BF” can mean two things.";
    for (c, text, expected) in [
        (&c, "Frostfall-3-412", day),
        (&c, "Frostfall 3-412", both),
        (&c, "Frostfall 3 - 412", both),
        (&c, "Frostfall 3 to 412", both),
        (&c, "Frostfall 3 to 5 Longnight", missing),
        (&c, "3 Frostfall to Longnight 5", missing),
        (&c, "3 Frostfall to 5 Longnight", missing),
        (&c, "Frostfall 3 to Longnight 5", years),
        (&c, "Frostfall 3 - Longnight 5", years),
        (
            &p,
            "year 312 day 3 to 315",
            "✗ It isn't clear whether “315” is a day or a year. → year 312 day 3 to year 312 day 315 | year 312 day 3 to year 315",
        ),
        (
            &p,
            "year 100 day 3 to 200",
            "✗ It isn't clear whether “200” is a day or a year. → year 100 day 3 to year 100 day 200 | year 100 day 3 to year 200",
        ),
        (
            &p,
            "100 to year 500 day 120",
            "✗ It isn't clear whether “100” is a day or a year. → year 500 day 100 to year 500 day 120 | year 100 to year 500 day 120",
        ),
        (
            &p,
            "year 5 day 3 to 7",
            "✗ It isn't clear whether “7” is a day or a year. → year 5 day 3 to year 5 day 7 | year 5 day 3 to year 7",
        ),
        (
            &p,
            "year 312 day 3 to 415",
            "Some time from year 312 day 3 to year 415",
        ),
        (
            &c,
            "5 Thaw 3 AF to Frostfall 12",
            "✗ It isn't clear whether “12” is a day or a year. → 5 Thaw to 12 Frostfall 3 AF | 5 Thaw 3 AF to Frostfall 12 AF",
        ),
    ] {
        assert_eq!(told(c, text), expected, "{text}");
    }
    // Many write the day first, also where the calendar writes the year first.
    let mut rules = vail();
    rules.writing.order = Order::YearMonthDay;
    let ymd = counted(rules);
    let open = "✗ It isn't clear whether “5” is a day or a year.";
    let offers = "3 AF, Frostfall 5 | 5 AF, Frostfall 3";
    for (text, expected) in [
        ("5, Frostfall 3", "5 AF, Frostfall 3".into()),
        ("412 Frostfall 3", "412 AF, Frostfall 3".into()),
        ("5 Frostfall 3", format!("{open} → {offers}")),
        // An offer without "to 12" would lose it.
        ("5 Frostfall 3 to 12", open.into()),
        ("12 to 5 Frostfall 3", open.into()),
    ] {
        assert_eq!(told(&ymd, text), expected, "{text}");
    }
    for text in [
        "year 412-10 BF",
        "Frostfall 412-10 BF",
        "3 Frostfall 412-10 BF",
    ] {
        let said = told(&c, text);
        assert!(said.starts_with(&two.replace("412-10 BF", text)), "{said}");
        assert!(
            said.contains("410 BF | ") && said.ends_with("to 10 BF"),
            "{said}"
        );
        for offer in offered(&c.read(text).unwrap_err()) {
            assert!(c.read(&offer).is_ok(), "{offer}");
        }
    }
    // Two dates, and never one day.
    assert_eq!(
        told(&c, "5 AF - Frostfall 12"),
        "✗ It isn't clear whether “12” is a day or a year. → 12 Frostfall 5 AF | 5 AF to Frostfall 12 AF"
    );
    assert!(told(&counted(two_eras()), "5 NE - May 12").starts_with("✗"));
}

/// What the app writes without eras is read back as what it was.
#[test]
fn small_years_without_eras() {
    let mut rules = vail();
    (rules.eras, rules.before) = (vec![], None);
    let c = counted(rules);
    let (a, b) = (Date::day(3, 10, 1), Date::day(5, 11, 1));
    let text = c
        .written_range(&a.to(Unit::Month), &b.to(Unit::Month))
        .unwrap();
    assert_eq!(text, "Frostfall year 3 to Longnight year 5");
    assert_eq!(told(&c, &text), format!("Some time from {text}"));
}

#[test]
fn names_that_differ_only_by_our_words() {
    let with = |f: &dyn Fn(&mut Rules)| {
        let mut rules = vail();
        f(&mut rules);
        Counted::new(rules)
    };
    let month = |name: &str, short: &str| {
        with(&|r| (r.months[0].name, r.months[0].short) = (name.into(), short.into()))
    };
    let founding = |name: &str, before: &str| {
        with(&|r| {
            r.eras[0].name = name.into();
            r.before = Some(naming(before, "BF"));
        })
    };
    assert!(month("The Long Night", "Long Night").is_ok());
    assert!(month("Day of Ash", "Ash").is_ok());
    assert!(
        with(&|r| (r.eras[0].name, r.eras[0].short) = ("The Third Age".into(), "Third Age".into()))
            .is_ok()
    );
    assert!(
        with(&|r| {
            r.months[0].former = vec!["The Thaw".into()];
        })
        .is_ok()
    );
    assert!(month("Moon 3", "Moon").is_err());
    assert!(founding("The Fall", "Before the Fall").is_ok());
    assert!(founding("The Fall", "Before Fall").is_ok());
    // Another era than the one it stands beside, or a month.
    assert!(founding("The Fall", "Before the Thaw").is_err());
    for name in ["The Founding", "Founding"] {
        let c = founding(name, "Before the Founding").unwrap();
        assert_eq!(
            told(&c, "before the Founding 412"),
            "✗ “before the Founding 412” can mean two things. → 412 BF | Before 412 AF",
        );
        assert_eq!(told(&c, "412 BF"), "412 BF");
    }
}

/// An offer keeps everything that was typed, or isn't made.
#[test]
fn offers_at_the_edge_of_an_era() {
    let c = counted(two_eras());
    for (text, offer) in [
        ("2 March 1 AE", "2 March 1 BE"),
        ("before 2 March 1 AE", "before 2 March 1 BE"),
        ("circa 2 March 1 AE", "circa 2 March 1 BE"),
        ("2 March 1 AE ± 3 days", "circa 2 March 1 BE ± 3 days"),
        ("1 March to 4 March 1 AE", "1 March 1 BE to 4 March 1 AE"),
    ] {
        let refusal = c.read(text).unwrap_err();
        for made in offered(&refusal) {
            assert!(c.read(&made).is_ok(), "{text} → {made}");
        }
        assert_eq!(offered(&refusal), [offer], "{text}");
    }
}

/// Texts with a known meaning, in many ways of writing: read as meant or refused, never as something else.
#[test]
fn never_read_as_something_else() {
    let mut wrong = vec![];
    let (mut read, mut refused) = (0, 0);
    let orders = [
        Order::DayMonthYear,
        Order::MonthDayYear,
        Order::YearMonthDay,
    ];
    for order in orders {
        let mut rules = vail();
        rules.writing.order = order;
        let c = counted(rules);
        let first = |y: i64, m, d| at(&c, y, m, d);
        // A day alone is kept as its first second.
        let whole = |r: &Reading| match r.lo == r.hi {
            true => (r.lo, r.lo + 108_000 - 1),
            false => (r.lo, r.hi),
        };
        let mut check = |text: String, meant: &[(i64, i64)]| match c.read(&text) {
            Ok(r) if meant.contains(&whole(&r)) => read += 1,
            Ok(r) => wrong.push(format!("{order:?}: {text} → {}", r.understood)),
            Err(_) => refused += 1,
        };
        let day = |y, m, d| (first(y, m, d), first(y, m, d) + 108_000 - 1);
        let month = |y, m| (first(y, m, 1), day(y, m, 28).1);
        let year = |y| (first(y, 0, 1), first(y + 1, 0, 1) - 1);
        let span = |a: (i64, i64), b: (i64, i64)| (a.0, b.1);
        let numbers = [3, 5, 12, 28, 30, 45, 300, 412];
        for y in numbers {
            check(format!("{y}"), &[year(y)]);
            for sep in [" ", "-", " - "] {
                check(format!("Frostfall{sep}{y}"), &[month(y, 10)]);
                check(format!("{y}{sep}Frostfall"), &[month(y, 10)]);
                for d in [3, 5, 12, 28] {
                    // With both small, only the order of the calendar says which is which.
                    let one = [day(y, 10, d)];
                    let turned = [day(y, 10, d), day(i64::from(d), 10, y.min(28) as u32)];
                    let meant = match y > 28 {
                        true => &one[..],
                        false => &turned[..],
                    };
                    let d = i64::from(d);
                    check(format!("{d}{sep}Frostfall{sep}{y}"), meant);
                    check(format!("{y}{sep}Frostfall{sep}{d}"), meant);
                    if sep != " - " {
                        check(format!("Frostfall{sep}{d}{sep}{y}"), meant);
                    }
                }
            }
            for d in [3_u32, 5, 12, 28] {
                check(format!("{d} Frostfall year {y}"), &[day(y, 10, d)]);
                check(format!("Frostfall {d}, {y} AF"), &[day(y, 10, d)]);
                check(format!("year {y} Frostfall {d}"), &[day(y, 10, d)]);
                for to in [" to ", "-", " - ", " – "] {
                    for e in [3_u32, 5, 12, 28] {
                        let days = [span(day(y, 10, d), day(y, 10, e))];
                        let months = [span(day(y, 10, d), day(y, 11, e))];
                        check(format!("{d}{to}{e} Frostfall {y} AF"), &days);
                        check(format!("Frostfall {d}{to}{e}, {y} AF"), &days);
                        check(format!("{d} Frostfall{to}{e} Longnight {y}"), &months);
                        check(format!("Frostfall {d}{to}Longnight {e}, {y}"), &months);
                        // Without a year nothing may be read but two years, if at all.
                        check(format!("{d} Frostfall{to}{e} Longnight"), &[]);
                        check(format!("Frostfall {d}{to}{e} Longnight"), &[]);
                        check(format!("{d} Frostfall{to}Longnight {e}"), &[]);
                        check(format!("Frostfall {d}{to}Longnight {e}"), &[]);
                    }
                }
            }
            for z in numbers.into_iter().filter(|z| *z > y) {
                let days = y <= 28;
                for to in [" to ", " - ", "-"] {
                    check(format!("{y}{to}{z}"), &[span(year(y), year(z))]);
                    check(format!("{y} AF{to}{z} AF"), &[span(year(y), year(z))]);
                    if !days {
                        check(
                            format!("Frostfall {y}{to}{z}"),
                            &[span(month(y, 10), year(z))],
                        );
                    } else {
                        check(format!("Frostfall {y}{to}{z}"), &[]);
                    }
                    let known = [span(day(y, 10, 3), year(z))];
                    check(format!("3 Frostfall {y} AF{to}{z}"), &known);
                    let to_month = [span(year(y), month(z, 10))];
                    check(format!("{y} AF{to}Frostfall {z} AF"), &to_month);
                    check(format!("{y} AF{to}Frostfall {z}"), &to_month);
                    check(format!("year {y}{to}Frostfall {z}"), &to_month);
                    let months = [span(month(y, 10), month(z, 11))];
                    check(format!("Frostfall {y} AF{to}Longnight {z} AF"), &months);
                    let years = [span(day(y, 10, 3), day(z, 11, 5))];
                    check(format!("3 Frostfall {y}{to}5 Longnight {z}"), &years);
                    check(format!("Frostfall 3, {y}{to}Longnight 5, {z}"), &years);
                }
            }
        }
    }
    println!("{read} read, {refused} refused");
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert!(read > 6_000, "too much is refused");
}
