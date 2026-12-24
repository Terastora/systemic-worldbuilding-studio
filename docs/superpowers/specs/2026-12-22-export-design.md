# Open export (#13)

**Status:** follows ADR-0013 (accepted). The owner asked for it on 2026-12-22.

## What the author can do
Export a universe from its overview, or by right-clicking its card, into a new folder:

```
Vael 20261222T101500Z/
├── universe.json           everything written, in one readable text file
├── universe.schema.json    describes that file (JSON Schema)
└── assets/ab/abcd….png     the pictures, as ordinary image files
```

It goes into the universe's own `exports/` folder, or any folder typed in. It only reads, and saving goes on meanwhile.
**Include the change history** is off by default: the history also holds what was deleted since. Without it, tags no entry has and pictures no page shows stay out as well.
A picture whose file is missing or damaged is left out, and the author is told.

## The format
Published in [docs/formats/universe-export.schema.json](../../formats/universe-export.schema.json).

- One list per kind of record, with the same names and values as the [data model](../../architecture/data-model.md). Flat, so nothing has to be interpreted to read or write it.
- Records are in id order, one per line, so two exports can be compared with ordinary tools. The time and the app's version are not in the file: the same contents always give the same file.
- Fields that hold JSON (an entry's own fields, for example) are written as JSON, character for character, so no number is rounded.
- Dates are whole seconds on the universe's timeline. The lowest and highest 64-bit numbers mean "no start" and "no end". Programs that read numbers as floating point round those two, and every whole number beyond 2^53.
- `format_version` goes up when the format changes in a way old readers can't handle.

## Reading it back
`import` in `sws-core` makes a new universe from an export. It refuses unknown record kinds, unknown or missing fields, broken references and pictures that don't match their checksum. A picture the export says it has but whose file isn't there is skipped. It exists for the round-trip guarantee and for the `sws` commands (#15). The app has no button for it: a backup is the way to bring a universe back, and importing with a preview is planned for M6.

## Not included
Markdown and CSV exports, a button to import.

This export moves a whole universe, so it has the author's notes (`author_notes`), and the page says so. An export made for readers must name the columns it takes and never take `author_notes`; the readable copies in `Entries/` already keep to that.
