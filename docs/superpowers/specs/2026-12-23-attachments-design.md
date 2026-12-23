# Pictures and files on entries (#24, the rest)

**Status:** approved with every recommendation; built: the core (step 1, as schema version 8 and export format 4, not the numbers below) and the screens (steps 2 and 3). Written 2026-12-22. Screens: `mockup.html` in this folder. Written against `ac4051d`.

**Goal:** an entry can hold as many pictures and files as the author likes: a town's street plan, the arms of its harbourmasters, the PDF of its ledger.

## What exists
| Criterion of #24 | Today | Proof |
|---|---|---|
| Stored by SHA-256, each file once | **Met for pictures** (`pictures.rs:117-143, 174-207`) | `tests/pictures.rs:48` |
| Decoded in Rust, with limits | **Met**: 40 MB, 16,000 pixels a side, 512 MB decoded (`pictures.rs:19-21, 50-79`) | `tests/pictures.rs:108, 121`. The 40 MB limit is tested only in the page (`pictures.test.tsx:114`), not in Rust |
| Unused files reported, not deleted | **Partly**: a count and a size in the overview's last line (`pictures.rs:240`, `Workspace.tsx:746`), not which files | `tests/pictures.rs:65, 205` |
| In backups | **Met for pictures**: a backup takes every file in `assets/` (`archive.rs:339-347`) | `tests/archive.rs:101` compares every row and file; `:137` damage; `:358` an unreadable folder |
| **The goal: attach to entries** | **Missing**: one picture per page or card, and nothing but pictures | |

Duplicate (`tests/pictures.rs:225`), export and import (`tests/export.rs:95`) and `validate` (`tests/validate.rs:62`) also carry pictures already.
Files reach the app through an ordinary file input, sent as raw bytes over Tauri's own channel (`pictures.tsx:141`, `api.ts:97`, `main.rs:326`). That needs no permission beyond `core:default`, and neither does anything below.

## What the author can do
- **Read:** below the article, *Pictures* (a gallery with captions) and *Files* (a list with captions, kind and size). The details panel says how many there are and jumps to them. Clicking a picture shows it large, with the arrow keys for the next one.
- **Add, while editing:** choose files, drop them anywhere on the page, or paste a picture. Several at once are stored one after another; one that is refused is named with the reason, and the others are kept.
- **Caption and remove, while editing.** Removing asks nothing, because undo brings it back.
- **Right-click** a picture: View large, Save a copy, Edit caption, Use as page picture, Move earlier, Move later, Remove from this entry. A file has the same list without View large and Use as page picture. The keyboard's menu key opens it too.
- **See what is unused:** the overview lists each file, where it was last used and until when.

## Three ways to do it
1. **A list that belongs to the entry (recommended).** One new table, handled like other names and tags. History, undo, export and backup follow existing paths. Cost: the list is the same in every timeline, as other names and tags are.
2. **Pictures inside the article text.** They sit where they are talked about and differ per timeline. But both editors must learn pictures, "is it used?" means reading every text and its history, and a PDF still needs a list. It can come later on top of 1, using the same stored files.
3. **A field kind "picture" or "file" on types.** Differs per timeline, but the author must design a field before keeping a single scan, and it feels like a form.

## Data
Next free schema version (6 today), with the usual backup before upgrading:
```sql
CREATE TABLE attachment (
  entity_id TEXT NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
  sha256    TEXT NOT NULL REFERENCES asset(sha256) ON DELETE RESTRICT,
  name      TEXT NOT NULL,             -- the file's name as added
  caption   TEXT NOT NULL DEFAULT '',
  position  INTEGER NOT NULL,
  PRIMARY KEY (entity_id, sha256)      -- the same file twice on one entry is one attachment
);                                     -- and the three revision triggers, keyed json_array(entity_id, sha256)
```
- **Pictures** go through `Picture::read` unchanged. PNG, JPEG, WebP and GIF are recognised by content, not by name; a damaged one is refused.
- **Everything else** is stored byte for byte as `<sha256>.bin`, so nothing in `assets/` can be started by a double-click. `is_asset` already allows that name. The `asset` row has width and height 0, which avoids rebuilding the table; the export's schema file must say so.
- `Entry` gets `attachments`, so undo's "did anything change?" comparison (`undo.ts`) sees them.

## Commands
| Command | Does |
|---|---|
| `attach` | Raw bytes after a line `[entry id, file name]`, like `set_picture`. Reads and hashes before taking the lock |
| `set_attachments` | The entry's whole list, like `set_tags`: captions, order, removal. Writes only rows that differ; refuses a file that isn't stored |
| `asset_data` | A stored picture's bytes by SHA-256. Refuses anything that isn't one of the four picture kinds |
| `save_copy` | Writes a file under its own name into the Downloads folder (Rust asks Tauri where that is), never over an existing one, and says where. The page can't choose the folder |
| `unused_files` | Now a list: name, kind, size, last used where and until when (from the history). The overview's count comes from it |
| `use_as_picture` | Points the entry's page picture at a stored picture; no second copy |

## Limits and dangerous files
- 40 MB per file, as for pictures, checked in the page and in Rust. Every backup holds every file again (KI-024), so larger ones would hurt most there.
- Any kind of file is accepted except programs, scripts and shortcuts (`exe`, `msi`, `bat`, `cmd`, `ps1`, `vbs`, `js`, `lnk`, `url`, `scr`, `jar`, `reg`, `sh`, `desktop`, `appimage` and the like). The list is checked when adding and again in `save_copy`, because a universe can come from someone else. It stops accidents, not a determined attacker: a Word file can still hold macros.
- The app never opens, runs or draws an attached file. SVG and HTML are only listed. Pictures are drawn on a canvas from decoded pixels, as `Terrain.tsx` does, so the CSP stays as it is.
- File names are shown as plain text and cleaned with `folder_name` before they are written to disk.
- `dragDropEnabled: false` in `tauri.conf.json`: Tauri's own handler otherwise swallows drops on Windows. It is a window setting, not a permission. A file dropped where nothing takes it must be ignored, or the window would open it in place of the app.
- Pasting takes over only if the clipboard holds a file and no text, so pasting from Word stays text.

## What the rest of the app does with them
| | Behaviour |
|---|---|
| History | "Pictures and files" is listed as a change; restoring puts the list back. `history.rs` needs the new kind in `ROWS_SQL`, `apply`, `State`, `PastEntry`, `changes` and `restore_revision` |
| Undo, redo | Follow from history. The stored file is still there, so it comes back. If the owner wants Delete (question 3), a restore leaves out files deleted since, and says so. A page picture stays outside history, as today |
| Backup, duplicate, `validate` | No change to backup and duplicate. `validate` follows `asset_paths` |
| Export | A new list `attachments`, and `asset` counted as in use by it (`IN_USE`). **`FORMAT_VERSION` becomes 2 and version 1 may lack the list:** today a missing or unknown list is refused (`export.rs:205, 209`), so without this the seven test worlds could no longer be read |
| `unused_files` | **Must count attachments as used** (`pictures.rs:241` looks only at page pictures), or every attachment would be reported |
| Archive, delete | Archiving keeps them. Deleting an entry for good removes its list; files used nowhere else are reported |
| New universe from another's structure | Takes no attachments, like entries |

## Tests
| Criterion | Test |
|---|---|
| Stored once | The same bytes on two entries, under two names, and as a page picture: one file, both names kept |
| Limits | One byte over 40 MB is refused in Rust, for a picture and a file. A damaged picture is refused, not kept as a file. `setup.exe`, `SETUP.EXE.` and `a.pdf.lnk` are refused. `asset_data` refuses SVG and HTML |
| Unused | Attached: not listed. Removed: listed with its last place, still on disk. Undone: gone from the list. Used by a second entry: not listed |
| Backups | The universe in `tests/archive.rs` gets an attached picture and a PDF; the existing comparison of every row and file then covers them |
| Also | History and undo; a version 1 export is still read; export and import give the same again; a tampered record or name never leads outside the folder |
| Page | Choose, drop and paste; pasted text stays text; menu by keyboard; `access.test.tsx` covers the new parts |

By hand on Windows: a drop from Explorer, a pasted screenshot, a saved copy. Tests can't show those.

## Order of work
1. Core: table, commands, history, export. 2. The entry page. 3. The list of unused files. Each its own pull request, with the data model, export schema and known issues brought up to date; #24 closes with the third.

## Not included
Pictures inside article text; pictures on types or universes beyond the page picture; previews of PDFs; playing sound; searching names, captions or contents; choosing which part of a page picture shows; reading a photo's hidden details out (KI-023).

## Questions for the owner
1. **Opening a PDF or Word file:** should a click save a copy to Downloads for you to open yourself, or should the app start your PDF or Word program? *Recommended: save a copy.* The app then never starts another program, and you can't by mistake edit the stored file.
2. **Large pictures:** may the app shrink attached pictures to 2560 pixels, as it does for page pictures? It saves much space in every backup, but small lettering on a big map becomes hard to read. *Recommended: yes, shrink.* (Since then the size is 3840 pixels.) Your original is never touched, and full-size maps come with the Maps part.
3. **Unused files:** do you want a Delete button in the list, for files you pick yourself? *Recommended: yes, after a question.* It can't be undone and the history could no longer bring that file back; only an older backup could. Nothing is ever deleted by itself.
