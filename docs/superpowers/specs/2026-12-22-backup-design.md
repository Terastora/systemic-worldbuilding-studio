# Backup and restore (#12)

**Status:** follows ADR-0013 (accepted). The owner asked to continue with the next M1 piece on 2026-12-22.

## What the author can do
- **Back up now**, from a universe's overview: into the universe's own `backups/` folder, or any folder typed in (another drive is the safer place). Works while the universe is open.
- **Automatic backups:** when a universe or the app is closed, and once a day while it stays open, but only if something changed since the last one. The newest 3 are kept; the number is a setting for all universes, and 0 turns them off. Backups made by hand, and automatic ones that were renamed, are never removed.
- **Restore**, from the overview's list or, for a universe that no longer opens, from the start page by path. It always makes a new folder ("Vael (restored)" if "Vael" is taken). Nothing existing is changed.

## The file
`.swsarchive` is a ZIP: `universe.sqlite` (from `VACUUM INTO`), `assets/<2 hex>/<sha256>.<ext>`, and `manifest.json` with the format version (1), app version, universe id, name, schema version, time, last revision number, and every file's size and SHA-256.

- Written under a `.partial` name, read back in full against its manifest, then renamed. A file with the final name is a backup that was checked.
- It is made through a second, read-only database connection, so saving goes on meanwhile.
- Restoring checks the format version, that the ZIP holds exactly the files listed, that every path is one of the two shapes above, and each size and SHA-256. It unpacks into a temporary folder next to the target, checks the database, upgrades it if it is older, and only then gives the folder its name.
- A restored universe keeps its id and contents. Only its archived mark is taken off, so that it shows in the list.
- SHA-256 finds damage. It does not prove who made the file; there is no signature.

## Costs and limits
- Each backup holds all pictures again, so a universe with 200 MB of pictures uses up to 600 MB for its 3 automatic backups. The overview shows each one's size.
- Automatic backups sit inside the universe's folder. They help against mistakes and damage, not against losing the drive.

## Not included
A folder picker, choosing another folder for automatic backups, restoring over an existing universe, and the `sws backup` / `sws restore` commands (#15).
