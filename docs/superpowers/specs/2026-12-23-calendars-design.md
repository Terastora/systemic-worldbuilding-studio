# Calendars and uncertain dates (#25)

**Status:** approved with every recommendation (see the end). Steps 1 to 3 of 5 are built: the arithmetic and the reading (`crates/sws-core/src/calendar.rs`), and storing it (`dates.rs`, `seconds.rs`; what was settled on the way is under "Settled while storing it"), and the date box (`DateBox.tsx`, `look_at_date`; see "Settled while building the date box"). Written 2026-12-23 against `b292f22`, whose line numbers it gives. The storing step has migration **0014** and export format **10**; 0013 and 9 belong to the sides of a war, 0012 and 8 to the fact box. The screens (`mockup.html`) are not in the repository yet.

**Goal:** the author describes the calendars of their world, types dates the way they think of them, and sees how each was understood. Nothing they typed is ever changed for them.

## What exists
| Today | Proof |
|---|---|
| One placeholder calendar: "year N", "year N day D". Its only setting is the days per year (1 to 100,000), kept in `universe_meta.calendar_year_days` | `types.rs:158, 205, 608` |
| Stored numbers are **days**. The accepted ADR-0006, the data model and the published export schema say **seconds** (KI-033) | `types.rs:169`; `universe-export.schema.json:300` |
| The rule is written twice, in Rust and in the page. For entries and date fields the **page** works out the number and the core believes it | `EntryEditor.tsx:42, 479`; `entries.rs:86, 331` |
| Relationships do it better: the page sends words, the core reads them, also "between A and B" | `relationships.rs:268, 1408` |
| Relationships read the words again on every showing (`unread`, `backwards`, `certain`) instead of using the stored bounds | `relationships.rs:225-255` |
| Every date is already stored as earliest and latest (`_lo`, `_hi`); the int64 ends mean open | `migrations/0002_core_schema.sql:180, 372, 442` |
| "year N" counts as its first day, which gives false hints (KI-037). An end is the first moment after | `KNOWN_ISSUES.md:40`; test worlds' README |
| Old states in the change log hold dates too, and a restore writes them back | `history.rs:311`; `relationships.rs:1566` |
| No calendar code in the spike; it only uses 365 × 24 × 3600 | `spikes/m0-data-model/test_data_model.py:19` |

## Decision 1: seconds (closes KI-033)
| | For | Against |
|---|---|---|
| **Seconds (recommended)** | The 30-hour day in the acceptance criteria can't be counted in whole 24-hour days. Two worlds with different days can share one time, exactly. ADR-0006 and the published format already promise it | One migration. Numbers pass what JavaScript holds exactly (2^53) after 285 million years |
| Days | No migration | Hours, and exact conversion between days of different length, become impossible; the ADR, the format and later the timeline change instead |

- **Range:** ±292 billion years of 365 days. The largest date in the test worlds, 4.48 × 10^12 days, becomes 3.9 × 10^17 seconds. It fits, but **JavaScript would round it**. So this rule comes with seconds:
- **Only the core turns words into numbers.** The page sends the words and the calendar. For drawing it gets rounded positions and finished labels, never bounds it might send back. A bound that arrives in a date field from the page is ignored: same words and calendar keep the stored bounds, anything else is read again. An import is the exception: its bounds are kept.

### The migration
In one transaction, after the usual backup. The number is multiplied by 86,400 and nothing else changes: same words, same day, same order.
- **Everywhere a date is stored:** four columns each in `entity_version`, `relationship`, `assertion`; `timeline.diverges_at` (its "can't change" trigger comes off and goes back on); date values inside `attributes`, `metadata` and `assertion.value`; `dates_meta`; and the same in the old states in `revision`, or a restore would write days into seconds.
- **Date values are found by their shape** (an object whose `from` or `to` has `ticks`), so values under a removed field are converted too. New shape: `{"from": {"calendar", "entered", "lo", "hi"}}`. The new names make an unconverted value recognisable. In `dates_meta` only `calendar` and `entered` remain, since the columns hold the bounds. The planned `precision` isn't needed: the words and the bounds say it.
- **Open ends** (the int64 extremes) stay as they are. A date beyond the range (more than 106,751,991,167,300 days, possible today by typing) becomes an open end with its words kept, and is pointed out.
- **Triggers** come off during the conversion, as in migration 0006, so the history doesn't show changes nobody made.
- `migrate.rs` runs SQL only; this step gets one Rust function that converts a row. **Import of formats up to 8 uses the same function**, so old exports and old backups arrive alike. The published format always said seconds while files held days, so a file made by another program after that text would be read wrongly; the changelog says so.

### Settled while storing it
- **An end keeps `lo` and `hi` in `dates_meta` where the columns don't hold them:** when the start is after the end (the columns keep the last good dates) and when a start could be later than the end (the column stops there). Otherwise the words would have to be read again on every showing.
- **A year from before counts as the whole year in calculations**, as it always did ("about 46"): `Calendars::meant`. So does an old date whose words can't be read and don't name a day.
- **Calculations count in whole days**; the time of day decides only between two exact dates. `year()` and `inYear()` use the calendar's own count, not its eras; step 4 has to settle that.
- **A date without an earliest or a latest moment** ("before 412") counts as not filled in for a calculation, like an open one.
- **For drawing, a new year stands where an old one does**, at its beginning, so the bars of old and new dates are alike.
- **The page sorts by text, not by numbers:** where a date stands comes with `exact`, a text that sorts as the date does. The sides of a war order people by it (#19).
- **Old and new years beside each other give no hints:** tested with every mixture for three reigns that follow each other.
- **In the chronology (#19) a plain year isn't "unsure":** "year 412" says all the author wanted to say, so it has a full dot and stands where the year begins. "circa", "between", "412-415", "before" and "after" have the hollow one. The words decide; without words (from an import) a whole year or month counts as one date.
- **An upgraded universe tells the same chronology as before**, recorded with the last version that stored days (`told.json` in `tests/fixtures/before-calendars`). Two differences are wanted: a date without words says its day ("year 3 day 1", not "year 3"), since "year 3" now means all of it; and what starts later in the very year it ends in ("year 5 day 40" until an old "year 5") is no longer told as the wrong way round.
- **Typing in one end never touches the other.** An old year at the end closes with its last day when the start is compared with it, so a start within that year is accepted.
- **An upgrade has the universe for itself.** An older app that has it open would go on writing days where seconds belong, so the upgrade is refused until it is closed there. The database leaves WAL mode for that, which only the last connection can do, and returns to it afterwards. This holds for every migration. Not noticed: a connection to a universe that isn't in WAL mode, as long as that connection does nothing.
- **A damaged record doesn't stop an upgrade.** What can't be read stays as it was, days included, and `sws validate` names it. A failed upgrade that changed nothing takes its backup away again.
- **Days per year at creation** changes the main calendar only while it is a plain count.
- **A damaged calendar in an export doesn't stop the import**; a main calendar that isn't there does.

## Decision 2: existing universes get a calendar without noticing
The migration makes one calendar, "Plain count", with the universe's own days per year, a 24-hour day, no months, and year 0 day 1 at second 0. It is the main calendar and every stored date gets its id. `calendar_year_days` disappears. "year 961" is still shown, read and typed the same way.

**One difference to settle.** From now on a year without a day means **some time in that year** (first to last day). That is what authors mean, and it ends the false hints of KI-037. Dates stored before keep their first day, because that is what the app told the author it was. 116 of the 196 dates in the test worlds are such years. They look unchanged on the page. The date box says "Counts as the first day of 961" with "Count the whole year", and the calendar's page offers it once for all of them.

**The idea behind this, used three times:** a date whose stored bounds differ from what its words mean now is a **kept date**. It is found by comparing, no mark is stored. Old years, dates kept after a calendar change, and imported dates are all the same case. Consequence for `set_dates`: an end is read again only if its words or calendar changed, or if the author says so at its box, also if its words couldn't be read before and can be now ("circa 412"). Until then such dates stay an open end and join the offer above.

## Calendars as data
```sql
CREATE TABLE calendar (id TEXT PRIMARY KEY, name TEXT NOT NULL CHECK (trim(name) <> ''),
  definition TEXT NOT NULL CHECK (json_valid(definition)));   -- and three revision triggers
```
`universe_meta.default_calendar` names the main one. Eras stay inside the definition, not in a table: a calendar is saved, checked and undone as a whole. Templates copy calendars (`universe.rs:304`).

| Part | How |
|---|---|
| **Day** | Hours, minutes per hour, and its length in seconds (usually hours × minutes × 60). The length must divide evenly into the minutes, or the nearest that does is offered |
| **Months** | Name, short name, days. A month may "stand outside the months" (a feast day: "Midwinter 412"). None at all is a plain count. A renamed month keeps its old name as one that is still read |
| **Leap rules** | "This month gets n days more (or fewer) in these years of every cycle of c years." All matching rules add up: every 4 years +1, every 100 −1, every 400 +1. That also covers 30-year cycles and leap months (a month with 0 days that gets 30) |
| **Eras** | Name, short name, the date it begins, its first year number (1 or 0). One era may count backwards before the first. An era may begin mid-year: year 1 is the rest of that year |
| **Week** | Names of the days, optional, only for showing |
| **Place in time** | "1 Thaw 1 AF is year 961 day 1 in Plain count" |
| **Writing** | Order, and whether day, short or long month name, and era are shown; chosen from examples |
| **Only names** | The label-only calendar: a list ("the reign of Aldric I", "Age of Ash"), each with or without a beginning and an end taken from another calendar |

**Limits:** 100 months, 100,000 days a year, 10^7 seconds a day, 200 eras, 10,000 years until all leap rules repeat, 200 characters per date. Every year must keep at least one day. A calendar that breaks a rule is refused with the reason; a damaged stored one behaves like a damaged kind: dates keep their words and bounds.

**Arithmetic:** whole numbers only, floor division (right for years before 0), i128 in between, `None` instead of overflow. Year starts within one leap cycle are in a small table made once, so a year is found by binary search. No new dependency: `chrono` and `time` know only our own calendar.

**Conversion** goes through the seconds, so it is exact between any two rule-made calendars. Where days differ in length, one day covers parts of two, and the app says both ("8 to 9 Thaw").

*Tried in a throwaway script before building:* the leap rules give Python's own dates for the years 1 to 9999; second → date → second holds for six calendars (Gregorian, 13 months of 30-hour days, two eras, leap month, 30-year cycle, one-day year) at 60,000 random moments each and at the int64 ends; and for 1,000 random calendars. All 196 readable dates in the test worlds keep their day.

## Reading what is typed
Month and era names are looked for first, longest first, as whole words. "Mid-Winter" is therefore not a range. Capitals, commas, "of" and "3rd" don't matter.

| Typed | Understood as |
|---|---|
| `3 Frostfall 412`, `Frostfall 3, 412 AF`, `412-11-03`, with `14:30` | That day (its first moment, as today), or that minute |
| `Frostfall 412` · `412` · `year 412` · `year 412 day 30` · `Midwinter 412` | The month, the year, the day. The old forms work in every calendar with days |
| `circa 412`, `c.`, `ca`, `about`, `~` · `412 ± 10` | Five of whatever was given (years, months or days) either way, said in the box · the width typed |
| `between 412 and 415`, `412-415`, `412 to 415` | Some time from the first day of 412 to the last of 415. `412-15` is refused, with "412 to 415?" |
| `before 412`, `after 412` | Open on one side |
| `5 BF`, `-5` | Five before the first year. With a backwards era `-5` is `5 BF`; otherwise the year −5 |
| `0` | A year in a calendar without eras, or whose era starts at 0. Otherwise: "There is no year 0. The year before 1 AF is 1 BF" |
| `412` without an era | The main era, and the box shows which |
| A year past the end of its era | Accepted, with "also 2 NE" beside it |
| `30 Frostfall 412` in a month of 28 | Not read: "Frostfall has 28 days" |
| `the reign of Edda` | A name, if a calendar of names has it; else not read, unless "It is only words" is chosen, which ends the hint |
| Anything else | Kept as typed, that end stays open, as today. The box says what it stumbled on and offers the nearest name |

**Which calendar:** each date remembers its own. A new date uses that of the entry's other dates, otherwise the main one. The app never switches by itself; if the words only make sense in another calendar, it offers that one.

### Settled while building step 1
- **A year or month reaches to its last second**, so that a time on its last day lies in it. A single day stands for its first moment.
- **The last day of a range is all in it**, also with "circa": "3 to 5 Frostfall 412" ends where "after 5 Frostfall 412" begins. Until now "between year 3 day 1 and year 5 day 4" ended with the first moment of that day, so step 2 makes the stored ones **kept dates**: their bounds stay until the author says otherwise. A time at the end ("to 5 Frostfall 412 14:30") stays that moment.
- **The main era is the first one**, and only it may take a minus.
- **Before the first era** years count 1, 2, 3 backwards, also if that era starts at 0. Without a backwards era they are written -1, -2.
- **A year in which an era begins has two parts:** "1 AE" is the rest of it, "1 BE" what lies before. A day on the wrong side is refused, with the right one offered.
- **Leap rules** name years from 1 to the length of their cycle, in the calendar's own count: "every 4 years" is year 4 of 4.
- **Days outside the months** have no number in "412-11-03". A single one is written without a day; "circa" around them counts in days.
- **A range** takes what one side leaves out from the other: "3 to 5 Frostfall 412", "107 to 117 NE". "circa", "±", "before" and "after" take one date, not a range.
- **What could mean two things is refused**, with each meaning offered as a whole text. In a range, a number that could be a day or a year is understood only where the way of writing settles it: "Frostfall 3 to Longnight 5, 412" and "3 to 5 Frostfall 412" are days, 412 in months of 28 days is a year. Refused: "Frostfall 3 to 412", "Frostfall 3 to Longnight 5", "year 5 day 3 to 7", "28 to 3 Frostfall 412"; also "Frostfall 1,200", "412-10 BF" (410 or 10, also after a month or a day), "5 BF to 3" (which era), and "5 Frostfall 3" in a calendar that writes the year first. If no side has a year, it is missing.
- **Dashes:** one beside a date's only month is no range ("3-Frostfall 412", "Frostfall-3-412"), unless what stands before it is already said to be a year ("5 AF - Frostfall 12"). "3rd" is always a day.
- **Small years in a range of months** are written "Frostfall year 3 to Longnight year 5" where the calendar has no eras, as they are already beside days.
- **What was understood and what is offered always show the whole date**, also if the calendar writes no days.
- **A year typed past the end of its era** is the whole year; the era named beside it is the one at its end.
- **An era that isn't the main one is always written**, even if eras are switched off, and "412, Frostfall 3" has a comma: else it would be read as another date.
- **Names** of months and eras are one set: up to 40 characters (short ones 20), none twice, none made only of numbers and words like "circa", none that is another name with a number or a word like "before" beside it ("Moon 3", "Before Dawn"), former names included. Two names of the same thing may differ by "the", "of" or "day" ("The Long Night", "Long Night"), and the backwards era may be "Before the Founding" beside "The Founding": "before the Founding 412" is then refused with both meanings. No invisible characters, except the two joiners between letters, which some scripts need; they make no difference to a name. A former name that another month has now, or that two months had, is no longer read. Every era needs a short name.
- **Further limits:** 100 leap rules, 100 names of weekdays, 20 former names for a month, 1,000 names in a calendar of names.
- The day that places the calendar in time also says its day of the week.

## Changing a calendar that dates already use
Names, writing and new eras after the last date move nothing and save at once. For anything else, "Review and apply" lists every date that would move, with its place now and after, and asks once for all:
1. **My words stay (recommended, chosen beforehand).** "3 Frostfall 112 AF" remains that; it falls elsewhere beside other calendars.
2. **The moment stays.** The bounds stay, and so do the words; it becomes a kept date. The box shows what that day is called now and offers it.

Dates that could no longer be read ("28 Frostfall" when it loses a day) always keep their moment and are listed first. A copy of the database goes into the backups before (`backup_named`, `migrate.rs:50`). All in one transaction; the history of each entry says "Moved with the calendar". A calendar in use can't be deleted, only one without dates. Restoring an old version brings back its bounds with its words, so later calendar changes don't move the past.

## Screens
- **Sidebar:** "Calendars" under the kinds of relationship, with how many dates use each.
- **The calendar's page** is a wheel of the year on the world's own map: every month as long as its days, the feast day in the accent colour, the author's dates as dots. Beside it the months, then "Your world in it": real dates of this universe as typed, and here. Below, the eras as one band, and the remaining rules as sentences with the values in them. Everything follows while typing; nothing is saved before "Review and apply".
- **Date box:** below the words, how they were understood and the same date in the other calendars. It is a normal text box; Tab reaches the calendar and the offers, Alt+↓ opens the list, a screen reader hears the line after a short pause. "112-115" with an empty To offers "No, it lasted from 112 to 115".
- **New calendar and new universe:** plain count, twelve months like ours, thirteen months, a copy, only names. The first is chosen beforehand; it asks for the days per year, as today.
- **Right-click** gives the full list on a calendar and on a month; moving months works with Alt+↑/↓.
- **Narrow:** wheel, months, dates, eras and rules in one column; lines are 44 pixels high. The wheel is never the only way: the list beside it holds the same months.
- A date stored without words is shown in the main calendar's writing (first half of KI-036).

### Settled while building the date box
- **Nothing moves:** the line has its room under every box from the start. What needs more (a long line, the offers) lies over what follows, only while the box is used. Left, the box says at most one short line, and nothing if the words say it already.
- **The core is asked with the place** (entry or relationship, field, end), not with bounds: it compares the words with what is stored there, so it alone knows a kept date.
- **"Count the whole year" sends the same words with `anew`**, which is never stored. For other kept dates it says "Count it: ...", with what they would mean.
- **A range offers "It lasted from 412 to 415"** only while the other end is empty, and not for "between".
- **A year is "Some time in 412 AF"**; a day also says its day of the week.
- **Left for step 4**, when there can be a second calendar: the calendar of a date in its box, with Alt+↓, the same date in the other calendars, and "It is only words".
- **Timelines have no dates in the app yet**; the box takes them when branches come (#28).

## Order of work
| Pull request | Tests, including the nasty ones |
|---|---|
| **1. The arithmetic and the reading**, `calendar.rs`, not yet used | Property tests second → date → second and date → second → date on **Gregorian, 13 months × 30 hours, two eras**, plus random calendars and the int64 ends; order holds; 29 February 1900 and 2000; last day before an era; year 0 and −1; one-day year. Every line of the table above; names like "Mid-Winter", "May" and "Mayday", Cyrillic; two months with one name, or named "412", refused; `year 9223372036854775807`; 10,000 characters; random text never panics; what the app writes it reads back |
| **2. Storing it:** migration, the core as the only reader, export, templates | Each table and the change log converted; a restore from before the upgrade; removed field; open ends; out of range; old backup and formats 1 to 8 equal a migrated universe; second run changes nothing; no history lines; a branch still inherits the same facts; the 4.48 × 10^12-day date survives a save from the page; years of 1, 360, 364, 400 days; all worlds |
| **3. The date box**, with circa and ranges | Exact, circa and range each typed, saved, reopened, for entries, fields and relationships; a late answer never replaces a newer one; saving doesn't wait for the hint; an untouched "year 961" keeps its first day; offers by keyboard; `access.test.tsx` |
| **4. Calendars:** page, starting points, list in the box, names only | Two calendars, one date, both ways; names with and without dates; damaged definition; full menu by mouse and key; 480 px. By hand in the built app |
| **5. Changing one in use** (until then page 4 refuses what would move dates) | Both answers; month swapped, renamed, shortened, removed; circa and between; branches; stop in the middle leaves everything; back from the backup; 100,000 dates within a limit set in the benchmark |

1 and 2 change nothing visible. Closing #25 needs all five: conversion and labels come with 4.

## For what comes after
- **#26 as-of:** a view date is one moment read by the same box. A blank end stays distinguishable (open and no words), as end anchors need (KI-010). Whole years make more answers "possible" rather than "definite", which is honest.
- **#27 timeline:** eras come from the definition, uncertain edges from the bounds; positions rounded by the core.
- **#28 branches:** `diverges_at` holds seconds; its words need a column of their own then.
- **Calculated fields:** `years(a, b)` and `year(a)` must ask the calendar, not `year_days`. "About" follows from earliest ≠ latest. They are in the app by now, so step 2 includes them.
- **Order between dates without a calendar** ("after the siege") stays separate, as ADR-0006 says.

**Not included:** "early 412", "410s", "4th century" (kept as words); moons, seasons and tides; irregular leap years listed one by one; weeks that skip days; typing in other languages than English; one switch to show the whole world in another calendar.

## Questions for the owner (answered: build the recommendations)
1. **Does "year 412" mean some time in that year?** *Recommended: yes for new dates; those you already have keep the first day until you say otherwise.*
2. **How wide is "circa"?** *Recommended: five years either way for a year, always shown, and "± 10" for another.*
3. **When a calendar changes, what stays first?** *Recommended: your words.* You are asked each time dates would move.
4. **New dates in an entry follow its other dates' calendar?** *Recommended: yes*, so a foreign ruler stays in the foreign calendar.
5. **A new universe starts with the plain count?** *Recommended: yes*; the others are one click away and can be added any time.
