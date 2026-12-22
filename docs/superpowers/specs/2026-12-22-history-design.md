# Revision history (#10)

**Status:** the owner asked for it on 2026-12-22.

## What the author can do
- **History** on an entry's page, or in its right-click menu, lists every saved change with what it touched ("Article, Summary, Age"). Saves less than ten minutes apart are shown as one line that opens into the single saves, because typing saves about every second.
- Choosing one shows what restoring it would do: values that change back, paragraphs that come back and paragraphs that go away. Unchanged text is folded.
- **Restore this version** writes that state as a new change. Nothing in the history is lost, so a restore can be undone the same way. (Except in a timeline that inherits the entry: its own list starts with the restored version, and the dialog says so.)
- The universe's overview says how large the history is and sets how long it is kept: everything (the default), a year, 90 days or 30 days.

## How it works
- The log (`revision`) has recorded every insert, update and delete of every table since #6, by triggers. This adds no schema change.
- `Universe::entry_history` replays an entry's rows: its version in the chosen timeline, its other names, its tags and its archiving. Rows less than half a second apart are one save. Saves that changed nothing visible are left out.
- `Universe::restore_revision` goes through the same code as an ordinary edit, in one transaction, so links, backlinks, dates and link names stay right.
- **Timelines:** the history is that of the version the timeline shows. Restoring in a timeline that inherits the entry gives it its own version, as any edit there does. Other names and tags belong to all timelines, so they change everywhere; the dialog says so.
- **Changed types:** a field renamed since is restored under its new key (fields have permanent ids). A field removed since is not brought back.
- Archiving is listed but not restored: that has its own button.

## Keeping less
The setting belongs to the universe (`universe_meta.history_days`). Rows older than that are deleted when it is set, after a question that says how many, and each time the universe is opened (unless every change looks too old, which a wrong clock can cause). Each record's last state from before the limit stays, so the history starts from a whole entry. The type definitions' history always stays, because old field keys are read with it. Setting it also gives the disk space back.

## Not included
Bringing back a permanently deleted entry (backups do), undo and redo while writing (#14), marking single words within a changed paragraph, history of types, comparing two old versions.
