# Folders: the author's own order in the sidebar, and on disk

**Status:** built from the recommendations; the owner asked for the feature on 2026-12-23 and said to go on without asking. Of "Order of work", 1 to 5 are built, except search by folder (in 3). Screens: [2026-12-23-folders-screens.html](2026-12-23-folders-screens.html) (open it in a browser). Line numbers are those of commit `4704deb` with part 1 added.

**Goal:** the author sorts entries of any type into folders inside folders, and finds the same folders with readable files in the universe's folder on disk.

## What exists
| Today | Proof |
|---|---|
| The sidebar groups by type only, one flat level, by name. Lists load when a type is opened, and all of them when filtering | `Workspace.tsx:158, 351, 688`; `browse.rs:126, 147` |
| The right-click menu lists every action, for anything marked `data-picture`. The menu key opens it too | `Workspace.tsx` (`menu`), `pictures.tsx` (`PageMenu`) |
| Narrow windows show the sidebar as a drawer | `theme.css:2752` |
| Other names and tags are the same in every timeline: they belong to the entry | `migrations/0002_core_schema.sql` (`entity_alias`, `entity_tag`) |
| A backup holds the database and `assets/`, nothing else. The automatic one is skipped if the change log has nothing new | `archive.rs:93, 343` |
| A long read uses its own read-only connection, so saving goes on | `export.rs:122` |
| An export with a list missing or unknown is refused | `export.rs:209, 213` |
| `folder_name` makes a name safe for Windows, but refuses an empty or reserved one | `universe.rs:27` |

## Part 1: folders in the sidebar
- **A switch at the top: Folders | Types.** Types is exactly today's list. The app opens with Types until the universe has its first folder, then with the view used last. *Not chosen:* folders above types in one list (every entry twice), or types inside each folder (two kinds of level, and deep indents).
- **One folder per entry.** A file on disk is in one place, and "where is it?" has one answer. Tags already do the "several" job.
- **The same in every timeline**, like tags. Each timeline shows and counts only the entries it has. Folders per timeline would make every move a question of which timeline.
- **"Not in a folder"** stands last, for all the others. New entries start there, except those made with "New entry in this folder…".
- **Order:** folders first, then entries, each by name, with numbers counted as numbers (2 before 10). Explorer does the same, so both look alike. An order by hand can't be shown on disk; a number in front of the name can.
- **Counts** include what is in the folders inside.
- **Archived entries** leave the list, as today, but keep their folder and return to it.
- **Large worlds:** folders start closed, and each loads its entries when opened. A list shows 200 lines, then "Show 200 more". The filter asks the core, which answers with at most 200 entries and their folders, instead of loading everything.
- **Filter:** finds names, other names and folder names, and shows them inside their folders. **Search everything** gets one more choice, "Folder", which includes the folders inside.

### Moving, naming, deleting
- **Drag** one entry, several, or a folder onto a folder or onto "Not in a folder". A closed folder opens after a moment. A folder can't go into itself.
- **Several at once:** Ctrl+click and Shift+click; on the keyboard Ctrl+Space and Shift+arrows. The right-click menu then acts on all of them.
- **Without a mouse:** the menu key opens the same list. "Move to folder…" is the existing command window (`Commands.tsx`, `Palette`) filled with folders: type, Enter. F2 renames.
- **Right-click on an entry:** all of today's actions, plus Move to folder…, Take out of its folder, Show in the list by type. **On a folder:** New entry in this folder…, New folder inside, Rename, Move to folder…, Open everything inside, Close all folders, Delete folder. **On empty space in the sidebar:** today's page list plus New folder.
- **Deleting a folder never deletes an entry.** Its entries, archived ones included, and its folders move up one level. If a name is then taken there, the folder moving up becomes "Name (2)".
- **Undo:** a line "Moved Robin Vail to The river country. Undo" for ten seconds. Ctrl+Z does the same while a folder change was the last thing done. The core returns what it changed, and undo puts exactly that back. Entry history doesn't list moves: they don't change the page.
- **Refused, with a reason:** an empty name, more than 100 characters, two folders with the same name in one place (big and small letters count as the same), a folder inside itself, more than 20 levels.
- **Phone and touch:** the same drawer. Rows are 44 pixels high and end in "⋯", which opens the full list, as holding a finger does. Moving goes through "Move to folder…"; dragging is for the mouse.
- **Dragging needs `dragDropEnabled: false`** in `tauri.conf.json`. Otherwise Tauri takes over drops on Windows. It is a window setting, not a permission, and the pictures and files design needs it too.

## Part 2: data
Migration `0007_folders.sql`:
```sql
CREATE TABLE folder (
  id TEXT PRIMARY KEY, name TEXT NOT NULL CHECK (trim(name) <> ''),
  parent_id TEXT REFERENCES folder(id) ON DELETE RESTRICT);
CREATE TABLE entity_folder (             -- no row: not in a folder
  entity_id TEXT PRIMARY KEY REFERENCES entity(id) ON DELETE CASCADE,
  folder_id TEXT NOT NULL REFERENCES folder(id) ON DELETE RESTRICT);
CREATE INDEX folder_parent_idx ON folder(parent_id);
CREATE INDEX entity_folder_idx ON entity_folder(folder_id);   -- and three revision triggers for each table
```
- A table of its own, not a column on `entity`: nothing existing is rebuilt, and an entry's history stays free of moves. The triggers matter: without them the automatic backup would think nothing had changed.
- **Core**, `folders.rs`: `folders(timeline)` with counts, `folder_entries(timeline, folder)`, `filter_filed(timeline, text)`, `create_folder`, `rename_folder`, `move_to_folder(entries, folders, to)`, `delete_folder`, `undo_filing`. One Tauri command each. Every change returns what it did, and `undo_filing` takes that and returns the opposite, so an undo can be undone too.
- **An undo is all or nothing:** if something it would put back has changed since (another place, a folder that is gone, a name that is taken), it is refused with the reason and nothing changes. Only entries deleted for good since are left out.
- **Moving a folder together with something inside it** moves the folder; what is inside stays inside.
- **Damage:** a folder that is inside itself, or in one that is gone, is shown at the top, and an entry in a folder that is gone is shown under "Not in a folder". Nothing is hidden. The next change to the folders stores them as shown.
- **Export:** format 3, with `folders` and `entity_folders`. An older file without them is read as "no folders"; a circle of folders, a folder without a name and two of the same name in one place are refused. More than 20 levels are read; such folders can only be moved up. The published schema and the seven test worlds follow.
- **Backup and duplicate** copy the database, so folders come along. **A new universe from a template takes no folders:** they are content, like entries. `sws validate` reports circles.

## Part 3: folders on disk
| | For | Against |
|---|---|---|
| **a. A readable copy the app keeps up to date, one way (recommended)** | The database stays the truth (ADR-0003). Nothing done to the files can harm the world. Every program can read them | Changes to the files don't come back |
| b. Both ways | Write in any editor | Which side wins? A file that is moved, half synced by OneDrive or deleted by mistake becomes a change to the world. Timelines, history and uncertain dates have no place in a file |
| c. Files as the real storage | One truth | Rejected in ADR-0003: no single save across files, slow search, everything rebuilt |

The planned Markdown import, with a preview (roadmap, M6), is the safe way back in for changed files.

### What is written
`<universe>/Entries/<folder>/<folder>/<name>.md`; entries without a folder stand directly in `Entries`. One UTF-8 text file per live Canon entry:
- **Head** (YAML, every text quoted): title, type, other names, tags, status, dates as typed, the type's fields under their labels.
- **Text:** the title, the summary, and the article as Markdown. Links to entries become relative links (`[Osric](<Kings and queens/Osric.md>)`); a link to something that isn't in the copy stays as it is. Then the relationships as sentences, with links.
- **Last line:** a comment with the entry's id and a **check value**: SHA-256 over the universe's id, the file's own place and everything above.
- **Left out:** archived entries, private notes (once they exist), page pictures, other timelines, history.
- `Entries/About these files.txt` explains this and says which change of the world the copy shows. It is written last, so an interrupted run is noticed and finished next time.

### Never harming a file
**A file is the app's only if its check value is right.** That needs no list that could be lost or out of date.

| What happens | What the app does |
|---|---|
| The author **changes** a file, or puts their own there | Never overwrites or deletes it. The app's copy goes beside it as "Name (2).md". The overview names the changed file |
| **Moves, renames or copies** one of the app's files | The place is part of the check, so the file now belongs to the author and stays. The app writes its own again |
| **Deletes** one | The entry is untouched. The file comes back with the next full comparison |
| The entry is renamed, moved, archived or deleted | The app's old file goes, after the check. A disk folder goes only if it is empty |
| **Changed in the very moment of replacing** | The old file is first moved to `entries.partial/`, checked there, and moved back if it was changed. A new file is put in place by a way that fails if the name is taken (a hard link; on drives without those, "create only if new") |
| **Crash halfway** | Files are finished in `entries.partial/` before they get their name. The next run removes what passes the check and puts anything else back into `Entries` under a free name |
| **Links and junctions**, `Entries` itself or anything in it | Never followed, read or changed. If `Entries` is one, the copy stops and the overview says why |
| **OneDrive, Dropbox** | A conflict copy has another name, so it stays. Files only in the cloud aren't fetched just to compare. The database in such a folder is a risk of its own that exists today; the known issues should say so |
| **Locked file** | Skipped, tried again next time, named in the overview |
| **Read-only or full disk** | The run stops and the overview says so. Saving in the app is never affected |

**Names:** `folder_name` gets a sibling that never fails. It drops characters Windows forbids, and dots and spaces at the ends. Nothing left becomes "Untitled"; `CON`, `COM¹`, `NUL.x` get a "_". Other scripts stay as they are. A name is cut at 80 characters and 200 bytes. If the whole path would pass 240 characters, the file goes into the nearest folder above that fits, and "About these files" lists it. Two names that are the same on disk, or differ only in big and small letters: the older entry keeps the name, the other becomes "Edda (2)". A change from "edda" to "Edda" renames the file.

### What building it settled
- **The last line holds the file's place as well**, so that a file in `entries.partial/` can be checked too.
- **Relationships** show the words, the other entry, the dates, the status and who claims it, but no notes, sources, strength or own fields: those are closer to private notes.
- **A file that is only in the cloud, locked or marked as read-only** keeps its name and is left as it is; the overview names it if it is out of date. For one in the cloud the same length counts as the same text.
- **A folder** goes only if this run took its last file out of it, so an empty one of the author's stays. One that holds something of the author's keeps its big and small letters. After a crash in the middle of such a change ("edda" to "Edda"), the folder can keep the old letters until the run after the next.
- **Folders without entries** aren't made on the disk.
- **A name that is taken by the author's file** gets the next number, in every letter case and on Linux too.
- **An entry has no file** if even directly in `Entries` its path would pass 240 characters; the overview names it.

### When, and how fast
- **Never as part of saving.** A thread like the one for daily backups (`main.rs:676`) looks every ten seconds at the number of the last change. When nothing new came for 30 seconds, it writes. It also writes when a universe is opened, and on closing if the last run took under two seconds; otherwise, and after a run cut short, the next opening does it. Closing ends a run that goes on, at a point where no file is on its way.
- **What could not be written** (a locked file, a full disk) is tried again after one minute, then two, four and so on up to about an hour, or after the next change.
- It reads through its own read-only connection in one moment of the database, works out every file in memory and writes only those that differ. That is simple and can't miss a renamed link. *Measured* with 10,000 entries and 100,000 relationships: 3 seconds per run, and 27 to 49 seconds for the first (`docs/process/performance.md`). Both get a limit in the benchmark; if a run is too slow, the change log can say which entries to look at.
- **Disk use:** about 40 to 80 MB for 10,000 entries of 500 words, next to nothing for a normal world.
- **Backups don't grow:** they take only the database and `assets/`. A duplicated or restored universe gets its files anew when it is opened. An export doesn't contain them.
- **On by default**, because it was asked for, also for existing universes when they are next opened. A checkbox in the overview, kept in the universe (`universe_meta`, `entry_files`), stops it. The files then stay where they are. The choice goes along into duplicates, backups and exports.
- No new permission and no new library: `std::fs`, `sha2` and `pulldown-cmark` are enough. Later, on a phone, the copy is off; synchronising must use the database, never these files.

## Order of work
| Pull request | Tests, including the risky ones |
|---|---|
| **1. Folders in the core:** migration, `folders.rs`, log, export, validate | Upgrade from 0006 with a backup; old export read; export and import give the same; delete a folder with archived entries and folders inside: entry count unchanged; circles, same names, depth; undo after each action; a move triggers a backup; query plans |
| **2. The sidebar:** switch, tree, menus, naming, "Move to folder…", undo, filter, drawer | The Types view passes its present tests unchanged; full menu by mouse and keyboard; focus after a deletion; a timeline without the entry; 10,000 entries without a folder; `access.test.tsx` |
| **3. Dragging, several at once, search by folder** | A drop on itself or its own child; Esc while dragging; a file dropped from Explorer does nothing. By hand in the built app: dragging on Windows |
| **4. Writing the copy, in the core only** (nothing calls it yet) | One test per row of the two tables above: changed, moved, copied, deleted, locked, read-only, junction out of `Entries`, stop after every single step, `..\..\x` and `CON` as names, 300-character names, Cyrillic and Arabic, "edda"/"Edda", swapped names. A random test: whatever files stand there, none that the app didn't write changes. All seven test worlds; every relative link leads to a file |
| **5. Switching it on:** thread, closing, overview | Saving isn't held up during a run; closing during a first run; switched off means nothing is written; the database is the same before and after; benchmark |

1 and 2 are useful alone. 4 and 5 need only 1.

## Not included
Order by hand; colours or pictures for folders; a page for each folder; making folders from types by itself; a button that opens Explorer (the app starts no other program so far, the overview shows the path); reading changed files back.

## Questions for the owner
1. **Are the files only for reading?** Changing one would not change your world. *Recommended: yes.* It is the only way in which a mishap in Explorer or OneDrive can never damage your work.
2. **One folder per entry?** *Recommended: yes*, as in Explorer. Tags are there for everything that belongs in several places.
3. **On from the start, also for the worlds you have?** *Recommended: yes.* One click in the overview stops it.
4. **Only Canon as files?** *Recommended: yes, for now.* Every other timeline would double the files. They could later get a folder each with only what differs.
5. **Leave your private notes out of the files?** *Recommended: yes*, because such a folder is easily shared by mistake.
