# Entries: create, edit in place, archive and protected deletion (#9)

Status: proposed. Layout chosen by the owner: **A, edit in place** (2026-12-22).

## Why

The encyclopedia can be browsed but not written. #9 makes entries editable in the app, with an identity that survives renames, retyping of text and reorganisation, so that links never break. It also completes the first M1 acceptance check together with #8: a category with eight field types, whose entries can be created, edited, searched and exported.

## Goals

- Create, edit, archive, restore and (when nothing refers to it) permanently delete entries.
- Entry ids are UUIDv7 and never change. Every link stores the id, so renaming touches nothing else.
- Field values are edited with controls that match their field type (#8), and checked by `validate_attributes`.
- Aliases and tags can be edited, and they are found by the sidebar filter and the full-text index (#11 builds the search UI on that index).
- Autosave with no Save button, and no lost data on a crash.

## Non-goals (later issues)

- The hybrid visual and Markdown editor, `[[links]]` with autocomplete, and body backlinks (#20). In #9 the body is a plain Markdown text area.
- Global search UI (#11), undo/redo (#10, #14), relationships (#21), images (#24).
- Adding or removing an entry in one timeline only (#28). Archive is universe-wide.

## Anti-goals

- A separate form that hides the article while you write (rejected options B and C).
- Losing typed text. An invalid or half-finished value is saved and flagged, never thrown away.
- Ids or links that depend on names.

## Approaches considered

- **A. Edit in place (chosen).** The article becomes editable where it stands; the infobox fields become controls in the right panel. Closest to Obsidian and World Anvil, and autosave fits it naturally.
- B. A separate edit form in its own tab: clear, but you lose sight of the article.
- C. Form beside a live preview, like the type editor: the clearest preview, but it halves the writing space and duplicates the article.

## What you see

- **New entry**: a button on each category page. It creates "Untitled entry" of that type in the selected timeline, opens it in a tab in edit mode, and selects the name.
- **Edit / Done**: a button in the article header switches edit mode. In edit mode:
  - the name, summary and body become text fields in place, keeping the article's serif styling. The body is plain Markdown;
  - the details panel becomes editable controls for every field of the type, inherited ones first:
    - text: an input; rich text: a text area;
    - number: a number input;
    - yes / no: a toggle;
    - date range: From and To inputs that take "year 412" or "year 412 day 30" and show what they understood;
    - choice: a select of its options;
    - link: a picker listing entries of the target type (and its child types), with a filter box;
    - links: chips with a remove button plus the same picker to add;
  - also in the panel: the canon status (select), the entry's own From / To dates, aliases and tags (chips; tags suggest existing ones).
- **Autosave**: a change is saved about half a second after you stop typing, and at once on leaving a field, pressing Done, switching tab or closing the universe. The header shows "Saving…", "Saved" or "Couldn't save, retrying". There is no Save button.
- **Problems**: a value that breaks a field's rules is still saved; the message from validation shows under the field (for example "Age must be at least 0" or "Title is required"). Persisted issues come with #30.
- **Timelines**: in Canon, edits change the canon version. In an alternate timeline a banner says "Changes here apply only to <timeline>". The first edit creates that timeline's own version, copied from what it showed, and later edits update it. Aliases, tags, the type and archiving are shared by all timelines, and their controls say so. An entry that isn't part of the selected timeline can't be edited there.
- **Archive**: "Archive" in the article header hides the entry from the sidebar, lists, counts, backlinks and search. The category page gets an "Archived (n)" fold listing them with Restore and Delete permanently. A tab already showing an archived entry shows a banner with Restore (this resolves that KI-018 item).
- **Delete permanently**: only for archived entries, after a confirmation that names the entry. If anything still links to it, deletion is refused and the dialog lists what does (for example "Oren the Elder, field House") so you can change those first. Deleting removes every version, alias and tag link of the entry; the revision log keeps the full rows (restoring from it is #10).

## Core (sws-core)

- `create_entry(type_id, timeline, name) -> Entry`: a UUIDv7 id, `home_timeline_id` = the timeline, one version in it with status draft.
- `update_entry(timeline, id, patch) -> SavedEntry`: the patch carries any of name, summary, body, the full attributes object, canon status and the entry's From / To (entered text plus ticks). One transaction:
  - writes the entry's version in that timeline, creating it from the resolved version if the timeline had none;
  - stamps the type's current schema version;
  - rewrites the version's `field` reference rows from its link and links values, so backlinks and protected deletion stay correct;
  - returns the saved entry with the field problems from `validate_attributes`.
- `set_aliases(id, names)` and `set_tags(id, names)` (tags are created by name when new; the FTS triggers already index aliases).
- `archive_entry(id)` and `restore_entry(id)`.
- `delete_entry(id) -> DeleteOutcome { deleted, referrers }`: refuses, without changing anything, while references, relationships or assertions point at the entry, and returns who refers to it (entry name, field or kind).
- Values stored under keys the type no longer has are kept untouched and not shown.
- The Tauri commands mirror these. Writes are serialised by the single session; the last write wins (one window).

## Tests that prove the acceptance criteria

- Ids: created ids are UUIDv7 and unchanged after rename, retype of fields and archive.
- Renaming keeps references intact: rename an entry that others link to (field references), then its backlinks, the linkers' values and the reference rows still resolve to the same id.
- Delete defaults to archive; permanently deleting a referenced entry is refused with the list of referrers, and nothing changes.
- Aliases and tags round-trip and are matched by the full-text index and the sidebar filter.
- Autosave with no data loss: a helper process writes updates in a loop and is killed mid-run; on reopening, `PRAGMA integrity_check` is ok and every write it reported as finished is there (WAL).
- Timelines: an edit in an alternate timeline creates its own version and leaves Canon unchanged.
- UI tests for edit mode, each field control, autosave timing, archive and restore, and the delete refusal; a manual run in the app.

## Left to the builder

The exact debounce, control styling, and the order of panel sections, within the layout above.
