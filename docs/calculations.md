# Writing a calculation

A calculated field is worked out for each entry when its page is shown. In the type editor, add a field and choose the kind **Calculated**. Most calculations can be chosen there; this page is for writing one yourself (**Write it yourself**).

While you write, mistakes are underlined where they are, **Reads as** says what the calculation means, and the results for some of your entries appear underneath. **Put in** writes a field for you.

## What you can use

| Write | It stands for |
|---|---|
| `entry._name` | The entry's name |
| `entry._from`, `entry._to` | The start and end of its dates |
| `entry.sons` | The field with the key `sons` (the key, not the label) |
| `entry.reign.from`, `entry.reign.to` | The start and end of a date field |
| `entry.house._name`, `entry.house.words` | The name or a field of a linked entry, one link far |
| `12`, `2.5`, `"some words"`, `true`, `false` | A number, a text, yes, no |
| `"king"` | An option of a choice field, by its key |

## Functions

| Write | You get |
|---|---|
| `years(entry._from, entry._to)` | Whole years between two dates |
| `days(entry._from, entry._to)` | Days between two dates |
| `year(entry._to)` | The year of a date |
| `inYear(1100)` | A date in that year |
| `has(entry.epithet)` | Whether the field is filled in |
| `count(entry.fiefs)` | How many entries are linked |
| `sum(entry.fiefs.map(f, f.income))` | The sum of a number field of all linked entries |

A list of links can be narrowed or asked about. The letter before the comma stands for one linked entry:

| Write | It means |
|---|---|
| `count(entry.fiefs.filter(f, f.taxed))` | Only the fiefs where Taxed is yes |
| `entry.fiefs.exists(f, f.income > 100)` | Is there at least one? |
| `entry.fiefs.all(f, f.taxed)` | Is it so for all of them? |

## Signs

- Reckoning: `+ - * /` and brackets. `+` also joins texts: `entry._name + " the Great"`.
- Comparing: `==` (is), `!=` (is not), `<`, `<=`, `>`, `>=`. Texts can only be the same or not.
- Joining conditions: `&&` (and), `||` (or), `!` (not).
- One thing or another: `entry.sons > 2 ? "Secure" : "At risk"`.

## Good to know

- If a field that is needed is empty, the result is empty and says what it waits for. Ask with `has(…)` first to give another result instead: `has(entry._to) ? years(entry._from, entry._to) : years(entry._from, inYear(1100))`.
- "About" means that a date gives only the year or is uncertain, such as "circa 412", so the result can be a little off.
- Results are never stored. In another timeline they are worked out from what that timeline has.
- A field that a calculation uses can't be removed until the calculation is changed. If its key changes, the calculation changes with it.
- A calculation can have 500 characters. What else is limited is in [KNOWN_ISSUES.md](../KNOWN_ISSUES.md), KI-044.
