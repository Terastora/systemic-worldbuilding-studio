# Search (#11)

**Status:** the owner asked for it on 2026-12-22.

## What the author can do
The box in the top bar, or Ctrl+Shift+F anywhere in a universe, opens the search. (Ctrl+K inserts a link while writing.)

- Type: entries whose name, other names, summary or article hold **every** word, each also as the start of a longer word. Accents and capitals don't matter.
- Each result shows its type, its status and the place that matched, with the words marked. Names that start with the text come first, then the best matches.
- Narrow by type (subtypes included), tag and status. With a type chosen, also by any of its fields marked Searchable. Filters work without words too.
- Arrow keys and Enter open a result; Esc closes.

The old "Filter by name" box moves to the sidebar, which is what it filters.

## How it works
- `Universe::search` in `sws-core`. The full-text index (`entity_fts`, since #6) finds the rows; `resolve` keeps only the versions the chosen timeline shows (KI-011). Archived entries stay out, as in the other lists.
- The index leaves out link addresses (`swu://…`), otherwise "entity" would find every article with a link. Schema version 5 changes the triggers that fill the index and refills it for articles with links; universes are backed up first, as with every upgrade.
- Nothing typed is read as search syntax.
- At most 50 results are shown, and the dialog says when there are more.
- Field values are compared after the other filters: text and dates by what they contain, the rest exactly.

## Speed
Benchmark in `crates/sws-core/tests/search.rs` (run by hand in a release build): 10,000 entries with 3 KB articles, medians of 15 searches on Windows 11, 2026-12-22.

| Search | Time |
|---|---|
| a rare word | 6 ms |
| one letter, in every name | 35 ms |
| a word in every article | 45 ms |
| two such words, in an alternate timeline | 67 ms |
| only a type | 21 ms |
| everything at once | 27 ms |

SQLite gets up to 64 MB of memory for this instead of 2 MB; with 2 MB the times double.

## Not included
Searching archived entries, field text without choosing a field, exact phrases, saved searches.
