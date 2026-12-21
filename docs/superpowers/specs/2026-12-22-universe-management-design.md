# Universe management (issue #7): design

**Status:** approved by the owner 2026-12-22 (templates: option A).

## Intent
Let the author keep several isolated universes and move between them: create (blank or from a template), open, close, switch, duplicate and archive. Data is never shared between universes (ADR-0003).

## Decisions
- **Template (option A).** Any universe can serve as a template.
  - Creating "from" it copies its structure into a new universe with a new id: entity types, relationship types and canon statuses. Calendars follow when they exist.
  - No entries are copied, and nothing is built into the app.
  - Starter packs, if ever wanted, are optional content (M11).
- **Universe list (start screen).**
  - Lists recent universes: name, folder and last opened.
  - Row actions: Open, Duplicate, Archive or Unarchive, Remove from list.
  - "Show archived" toggle.
  - A folder that cannot be read shows as unavailable, with the reason, instead of failing.
- **Recent list storage.** A JSON file in the app's own config folder (`recent.json`). It holds folder paths and times only, never universe data. The format and logic live in `sws-core` (`recent`), and the Tauri layer only chooses the file location.
- **Reading the list.** Each universe's name and archive state are read with a read-only look (`Universe::peek`): no migration, no write.
- **Archive.** An `archived_at` entry in the universe's own `universe_meta`, so the flag travels with the folder. Archiving never deletes or moves anything. An archived universe can still be opened from "Show archived".
- **Duplicate.**
  - Makes a sibling folder `<name> (copy)`, then `(copy 2)` and so on.
  - The database is a consistent snapshot (`VACUUM INTO`), and `assets/` is copied.
  - The copy gets a new universe id; entity ids are preserved. `backups/` is not copied.
- **Close and switch.** Close drops the connection and emits `UniverseClosed`. Opening another universe closes the current one.
- **Isolation.** Automated tests: writes to one universe, or to its duplicate or template child, never appear in another.

## Non-goals
- A folder picker (KI-012, issue #14).
- Deleting universes from disk.
- Built-in genre templates.

## Left to the builder
Exact command names and the layout of the list.
