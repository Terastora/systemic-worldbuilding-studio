# Search (#11)

**Status:** the owner asked for it on 2026-12-22.

## What the author can do
The box in the top bar, or Ctrl+Shift+F anywhere in a universe, opens the search. (Ctrl+K inserts a link while writing.)

- Type: entries whose name, other names, summary or article hold **every** word, each also as the start of a longer word. Accents and capitals don't matter. The first 20 words count.
- Each result shows its type, its status and the place that matched, with the words marked. Names that start with the text come first, then the best matches.
- Narrow by type (subtypes included), tag and status. With a type chosen, also by any of its fields marked Searchable. Filters work without words too.
- Arrow keys and Enter open a result; Esc closes.

The old "Filter by name" box moves to the sidebar, which is what it filters.

## How it works
- `Universe::search` in `sws-core`. The full-text index (`entity_fts`, since #6) finds the rows; `resolve` keeps only the versions the chosen timeline shows (KI-011). Archived entries stay out, as in the other lists.
- The index leaves out link addresses (`swu://…`), otherwise "entity" would find every article with a link. Schema version 5 makes the index anew; universes are backed up first, as with every upgrade.
- Nothing typed is read as search syntax.
- At most 50 results are shown, and the dialog says when there are more.
- Field values are compared after the other filters: text and dates by what they contain, the rest exactly. Capitals don't matter there, accents do.

## Speed
Measured for #11, before the benchmark moved to `crates/sws-core/benches/scale.rs` (#17, which CI runs): 10,000 entries with articles of 500 words out of a made-up vocabulary of 40,000, medians of 15 searches on Windows 11, 2026-12-22.

| Search | Time |
|---|---|
| one entry by name | 3 ms |
| one letter | 33 ms |
| two or three letters | 27 ms |
| four letters | 14 ms |
| three single letters | 66 ms |
| a word in every article | 24 ms |
| only a type | 20 ms |
| everything at once, in an alternate timeline | 24 ms |

SQLite gets up to 64 MB of memory for this instead of 2 MB. The index also keeps the first one to three letters of every word (`prefix`), and the marked texts of all results come from one query. The first version did neither, and its benchmark hid it by repeating one sentence: with varied words, a first letter took seconds.

## Not included
Searching archived entries, field text without choosing a field, exact phrases, saved searches.
