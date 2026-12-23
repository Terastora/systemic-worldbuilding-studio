# Pictures for pages and cards (#24, first part)

**Status:** asked for by the owner on 2026-12-22: right-click a card or a background and upload your own image for it.

## What the author can do
- Right-click a universe, type or entry card, or the background of any page (the start page included), and choose a PNG, JPEG, WebP or GIF. The Page picture button in the top bar does the same for the page, so it works from the keyboard; the keyboard's menu key works on cards.
- One picture per owner, shown at the top of its page and on its card, in every timeline. "Go back to the drawn map" takes it away. Right-clicking text keeps the usual copy and spelling menu.
- Text over a picture stays readable: the picture is shaded behind it.

## The right-click menu
Asked for by the owner after trying the first version: a right-click opens a list of actions, as in Windows, and the picture is one of them.

| Where | What it lists, before the picture |
|---|---|
| Universe card | Open, Duplicate, Archive or Unarchive, Remove from list |
| Start page | New universe, Open a universe folder, Show archived universes, Light or Dark mode |
| Type card or sidebar line | Open, New entry, Edit type |
| Entry card or sidebar line | Open, Edit, Archive (or Restore) |
| A page inside a universe | What fits the page (the lines above), Back, Forward, New type, Light or Dark mode, Close universe |

Everything in it can also be done without it. Permanent deletion is not in it on purpose.

## How it is stored
- Schema v4: `asset` (one row per file) and `picture` (`universe`, `type:<id>` or `entry:<id>` → asset). Older universes are backed up and upgraded on open, as before.
- The file goes to `assets/<first two hex digits>/<sha256>.<ext>`, once however often it is used, written under a temporary name first.
- Rust decodes the whole file before keeping it: at most 40 MB, 16,000 pixels a side and 512 MB decoded (shrinking a very large one briefly takes more). A picture longer than 3840 pixels (2560 until 23 December 2026) is stored shrunk to that (JPEG, or PNG if it has transparency, with its colour profile), to spare the author's disk; the original file is never touched. A smaller one is kept byte for byte.
- Replaced and removed pictures stay in `assets/`; the overview says how many files are unused and how large they are. Nothing deletes them yet.
- The start page's picture belongs to the app, so it is kept in the app's own settings folder.
- The page gets picture data through Tauri's own channel (`ipc:`), now allowed in the CSP. No new permission, no file access for the page, no network.

## Not included
Choosing which part of a picture shows, dragging files in, pictures inside article text, other attachments, deleting unused files, and pictures in backup archives (#12 builds those; Duplicate already copies them). #24 stays open for these.
