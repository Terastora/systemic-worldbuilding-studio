# Test worlds

Seven small universes with as little in common as possible, so that nothing in the app or its tests quietly assumes one genre (#18). They are test data: none is in the app. Each folder is an ordinary export; `../../worlds.rs` loads them.

| Folder | What it is | What it is good for |
|---|---|---|
| `medieval-realm` | Five generations of a dynasty, their houses, castles and a rival claim | A family tree, reigns that follow each other to the day, uncertain dates, a disputed fact told by one side, a table in an article |
| `interstellar-polity` | Star systems, stations, two states and two species | Dates billions of years back, very large and fractional numbers, patterns, types under types, a year of 400 days, a world that changes hands twice |
| `alternate-history` | A canal that was or wasn't built, about 1900 | A timeline that branches off another branch; entries that change there, are removed there, come too late for it or only exist in it |
| `nomadic-peoples` | Camp groups without a ruler, borders or fixed places | The same relationship every year, a circle of relationships, names in Cyrillic and Arabic script, a year of 364 days, two origins told by two groups |
| `corporate-state` | A company that is the state | Shares that add up, a status of the author's own, contracts with an end, a replaced and archived entry, code in an article |
| `dream-without-worlds` | A dream: no planet, no place, no time | No dates at all, entries that link to themselves, an empty text, emoji, a relationship from an entry to itself |
| `contradictory-drafts` | Notes that are unfinished and disagree with each other | Everything that is wrong but must not break anything, see below |

`contradictory-drafts` holds, on purpose: an entry without a name and two with the same one; values that are missing, too large, too small, too long, of the wrong kind, not among the choices, or kept under a key that no longer exists; links to entries that never existed; a birth date that ends before it starts; a start written as "year 300 or so"; a circle of parents; two rulers at once; a reign after the ruler's death; two people who kill each other; two eye colours at the same time. The app points out the missing name and most of the wrong values today, and `sws validate` the circle of parents; `worlds.rs` lists them. The rest, such as a link in a text to an entry that isn't there, isn't checked yet; much of it waits for the validation of relationships and dates (M3).

It also has two rows in `validation_issues`, a list the app doesn't write yet; their keys are made up.

Ends are the first day after, as in `docs/architecture/data-model.md`: a season that ends on day 92 is followed by one that starts on day 92.

To change one, load it, change it in the app, export it without the history and replace the file. Relationships and dated facts have no screens yet: change those in the file, one record per line.
