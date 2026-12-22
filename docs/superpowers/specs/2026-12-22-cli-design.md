# The command-line tool (#15)

**Goal:** the core operations without the app: for scripts, for tests, and for getting at a universe when the app won't start.

## Commands

| Command | Does | Core function |
|---|---|---|
| `sws init <DIR> --name <NAME>` | Creates a universe (since #5) | `Universe::create` |
| `sws info <DIR>` | Says what the universe is. Now only reads: it used to upgrade an older one | `Universe::peek` |
| `sws validate <DIR>` | Looks for damage and for values that don't fit their fields | `validate` (new) |
| `sws backup <DIR> [--to <FOLDER>]` | The same `.swsarchive` as Back up now | `backup` |
| `sws restore <FILE> [--to <FOLDER>]` | Restores into a new folder, beside the universe unless told where | `restore` |
| `sws export <DIR> [--to <FOLDER>] [--history]` | The open export; without the history by default, as in the app | `export` |
| `sws migrate <DIR> [--dry-run]` | Upgrades an older universe after a backup, as opening it does. `--dry-run` tries it on a copy | `Universe::open`, `try_migration` (new) |

- The result is JSON on standard output; errors go to standard error.
- Exit code 0: done. 1: it failed, or damage was found. 2: the command was not understood.

## Validate

Reads only, and one moment of the data (SQLite may leave its empty `-wal` and `-shm` files beside the database). One bad record doesn't stop the rest from being checked. Two lists:

- **`damage`** (exit code 1): what the app never does itself. SQLite's own integrity check, records that refer to missing ones, entries without content or with unreadable values, types whose fields can't be read, and pictures in use whose file is gone or doesn't match its checksum.
- **`entry_problems`** (exit code 0): required fields left empty and values outside their field's limits. The app saves such entries and says so, so they are the author's to decide.

An older universe is refused with the advice to migrate; `migrate --dry-run` checks it after the upgrade.

## Dry run

Copies the database to the system's temporary folder, upgrades and validates the copy (with the universe's own pictures), and removes it. The universe's folder gets no backup and no upgrade.

## Alternatives

- An argument library (clap): seven commands and four options don't need one.
- Everything through opening a `Universe`: opening may upgrade, and a command that looks must not.

## Not included

Reading an export back in (`import` stays a function of the core until the app offers it), and putting `sws` in the installers.
