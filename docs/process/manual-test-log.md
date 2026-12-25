# Manual test log

Runs in the real application, recorded with date, build and OS. Evidence level: **manual run** (see [review process](review-process.md)). Anything not listed here has not been run by hand.

## 2026-12-21: walking skeleton (issue #5), Windows 11 Pro 10.0.26300

The agent drove the window through Windows accessibility automation. Builds: **A** = dev build of `ee47f42` (Create wrote straight into the typed folder; superseded). **B** = release build of `658313d` (Create makes a named subfolder). **C** = release build of `b237c89` (nesting guard, clean-up on failed create). **D** = C plus WebView2 background-network flags. **E** = D plus light/dark themes. Test universes went in a scratch folder. Row 2 used the owner's existing `World` universe only to check that it is refused, and it was not modified.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | A | App starts; window shows the folder/name form | Pass |
| 2 | A | Create on a folder that already holds the owner's universe | Refused ("… already contains a universe"); the existing universe stays open and untouched. *Build A only; for the current behaviour see row 9.* |
| 3 | A | Create at a path with spaces and non-ASCII characters (`…\manual run\Wörld ☆`) | Pass: `universe.sqlite` + `assets/` created; status line updated by the core event |
| 4 | A | Open a folder with no universe | Error shown: "… is not a universe (no universe.sqlite)" |
| 5 | A | Open a relative path (`My World`) | Error shown: "choose a full folder path …" |
| 6 | A | Reopen the universe from row 3 | Pass; status line updated |
| 7 | B | Create "Vael: First Age?" inside a chosen folder | Pass: new subfolder `Vael First Age`; exact name kept |
| 8 | B | Create the same name again | Refused ("… already contains a universe") |
| 9 | C | Create with the folder set to a universe's own folder (`…\Vael First Age`) | Refused ("… is a universe's own folder; choose the folder that holds your universes"); no `Nested` folder created |
| 10 | B, C | Installers produced locally | `.msi` and NSIS `-setup.exe` |
| 11 | B | Network capture: every TCP/UDP endpoint of the app's process tree, sampled every 0.5 s for 80 s while creating and opening a universe | `sws-app.exe` opened **no** connections. Its WebView2 processes opened 5 HTTPS connections to 2 Microsoft address ranges (runtime background services) |
| 12 | D | Same capture with `--disable-background-networking`, `--disable-component-update`, `--no-pings` and related flags (app idle; the window was in front, so not driven) | `sws-app.exe`: none. WebView2 main process: **1** HTTPS connection to Microsoft (2603:1046::/32). Not removable by launch flags (KI-015) |
| 13 | — | Networking actually disabled | **Not run.** The owner declined to turn off networking. Offline operation is supported by row 11 (our code makes no network calls; the UI is served from the app bundle) but not proven by a run |
| 14 | E | App starts in dark mode with a "Light mode" button | Pass |
| 15 | E | Switching to light mode, and the choice surviving a restart | Not clicked by hand (window was in front). Automated test `toggle_switches_and_is_remembered` |

Rows 3–6 have not been repeated on build C. The paths they exercise (`Universe::open`, the path guard) did not change, and automated tests cover them.

Not tested by hand: installing either installer, Linux and macOS (CI builds only), screen readers.

## 2026-12-22: universe management (issue #7), Windows 11 Pro 10.0.26300

**Build F** = release build of `209c3f3`, driven in the background through accessibility automation. Test universes went in a scratch folder. The type and entity used to check the duplicate were added directly with SQLite, because entity types have no UI yet (#8).

| # | Build | Step | Result |
|---|---|---|---|
| 1 | F | First start with no recent list | Pass: "No recent universes yet…" |
| 2 | F | Create "Vael" (blank) | Pass: opens; status and header show Vael; "Close universe" offered |
| 3 | F | Close universe | Pass: back to the list; status "No universe open"; Vael listed with Open, Duplicate, Archive, Remove from list |
| 4 | F | Duplicate Vael | Pass: "Vael (copy)" listed. On disk: new universe id, entity `e-ilse` and the entity type kept. Found: the original's "last opened" time was also bumped; fixed in the next commit (no longer re-touched), not re-run by hand |
| 5 | F | Create from template (the "Start from" dropdown) | **Not run.** Background automation cannot operate the dropdown. Covered by `template_copies_structure_not_entries` and `create_blank_or_from_a_template` |
| 6 | F | Archive, Show archived, Unarchive, Remove from list | **Not run.** The owner brought the window to the front, which pauses background automation. Covered by `archive_is_a_flag_in_the_universe_and_deletes_nothing`, `summaries_flag_archived_and_unavailable_universes`, `forget_removes_only_the_list_entry` and the UI tests `row_actions_call_the_backend` and `archived_rows_offer_unarchive` |

**Build G** = release build of `a29253f` (review fixes: core `Session`, async commands, named row buttons).

| # | Build | Step | Result |
|---|---|---|---|
| 7 | G | Restart: the recent list persists | Pass: Vael and Vael (copy) listed. The accessibility tree names the row buttons per universe ("Open Vael", "Archive Vael (copy)", …) |
| 8 | G | Open Vael from the list, then Close | Pass: opens, status shows Vael; close returns to the list; Vael's "last opened" updated, the copy's unchanged |
| 9 | G | Archive Vael (copy) | Pass: hidden from the list; "Show archived" shows it marked *Archived* with an Unarchive button |
| 10 | G | Unarchive Vael (copy) | Pass: shown as normal again; on disk `archived_at` removed |
| 11 | G | Remove from list | **Not run** (the owner brought the window to the front). Covered by `forget_removes_only_the_list_entry` and `row_actions_call_the_backend` |

Switching (open B while A is open) has no UI path yet besides close then open. The core switch is covered by `switching_opens_the_next_then_closes_and_releases_the_previous`.

## 2026-12-22: app shell, direction C

**Build H** = release build of `d9b2197`. Demo data: a scratch universe "Vael Demo" made with `sws init` in the session scratch folder, seeded by script with four types, seven entries, backlinks and an alternate timeline "Ilse never rules" that tombstones Ilse Varn. The owner's universe was not used.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | H | Start screen | Pass: universe cards with Open, Duplicate, Archive and Remove icon buttons (named per universe in the accessibility tree); New universe and Open folder panels beside them; dark theme |
| 2 | H | Open "Vael Demo" by folder | Pass: workspace shows the top bar (name, filter, Canon, theme, Close universe), the sidebar (Characters 3, Events 1, Factions 1, Places 2; Tools marked "later"), the Overview (7 entries across 4 types, a count card per type) and the universe details |
| 3 | H | Open Ilse Varn in a tab | Pass: serif title, "Characters · Canon", summary, two body paragraphs; details show From 389 AF, To 438 AF, Title, House, and Linked from Oren the Elder, Saltmarch, The Drowned Year. (The owner had expanded Characters and opened two tabs by hand; my click switched tabs) |
| 4 | H | Switch timeline to "Ilse never rules" | Pass: Characters count drops to 2; the Ilse tab says "Ilse Varn isn't part of this timeline." |
| 5 | H | Light mode, then dark again | Pass: light palette applied across the whole workspace, then dark restored |
| 6 | H | Switch back to Canon | **Not run**: the owner was using the mouse. Covered by `switching_timeline_reloads_the_sidebar` |

Found: the tab strip showed a stray vertical scrollbar (the active tab's -1px overlap). Fixed in CSS after this run; **not re-checked in the app**. Expanding a category and the filter box were not driven by hand (background clicks cannot reach the sidebar rows); covered by `expanding_a_category_lists_its_entries` and `filter_narrows_the_sidebar_entries`.

**Build I** = release build of `976d0f1` (category pages, review fixes, back/forward, clickable universe cards, hideable details panel).

| # | Build | Step | Result |
|---|---|---|---|
| 7 | I | Open "Vael Demo" | Pass: Overview fills the width without a details panel; created date, format and folder shown as a small line on the page; Back and Forward greyed out |
| 8 | I | Click the "3 Characters" card | Pass: a Characters tab opens; the sidebar expands Characters; the details panel shows "3 entries in this timeline" with a "Hide details panel" button; Back becomes available |
| 9 | I | Back | Pass: returns to the Overview; Forward becomes available |
| 10 | I | Clicking a universe card (not its Open button), hiding the panel, Alt+arrows and mouse side buttons | **Not run** (background automation cannot click the card body or send those inputs). Covered by `clicking_a_universe_card_opens_it_but_its_other_buttons_do_not`, `the_details_panel_can_be_hidden_and_the_choice_is_remembered`, `alt_arrows_and_mouse_side_buttons_navigate` |

## 2026-12-22: custom entity types (issue #8), Windows 11 Pro 10.0.26300

**Build J** = release build of `9a1c9a4`; **build K** = release build of `2f0477e` (fixes found in J). Same scratch "Vael Demo" universe; the owner's universe was not used. Database checks were read-only queries on the demo's `universe.sqlite`.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | J | Start screen | Pass: New universe shows "Days per year" (365) with the plain-count note |
| 2 | J | Characters card, then Edit type | Pass: an "Edit Characters" tab opens without the details panel; name, Inherits from, 3 entries, Delete type; Own fields "No fields yet", Add field, an empty preview |
| 3 | J | Add field, label "Title" | Pass: key follows the label (`title`); Text settings (min/max length, pattern, Required, Searchable); the preview shows Ilse's stored title "Queen of Saltmarch" |
| 4 | J | Searchable, Review and apply, Apply | Pass: review lists "Add field 'Title' (title)"; after Apply the database holds the field and an `attr_title` index, and no backup was made (no stored values changed) |
| 5 | J | Change key to `rank`, review, apply | Pass: review says "Rename key 'title' to 'rank' · 2 stored versions change"; afterwards both versions hold `rank`, none hold `title`, the index is `attr_rank`, schema_version is 3, and `backups/pre-type-change-20261221T234838Z.sqlite` exists |
| 6 | J | (found) | The review opened below the visible area; the preview showed "—" for the renamed field, before and after applying. Fixed in `2f0477e` with tests |
| 7 | K | New type "Nobles" from the sidebar | Pass: the sidebar lists Nobles with 0 entries and its editor opens |
| 8 | K | Delete type on Nobles | Pass: its tab closes, the sidebar drops it, Overview shows, Back is disabled |
| 9 | K | Edit Characters | Pass: the preview shows the migrated `rank` value "Queen of Saltmarch" |
| 10 | K | Delete type on Characters | Pass: refused with "Characters still has entries" |
| 11 | K | Choosing a parent type (New type form or Inherits from); review scrolling into view | **Not run**: background automation cannot open selects, and the scroll was not re-checked by hand. Covered by `new_type_creates_it_reloads_the_sidebar_and_opens_its_editor`, `types_get_a_key_from_their_name_and_inherit_parent_fields`, `the_review_scrolls_into_view` |

## 2026-12-22: entries (issue #9), Windows 11 Pro 10.0.26300

**Build L** = release build of `2aa3399`. Same scratch "Vael Demo" universe; the owner's universe was not used. Database checks were read-only queries on the demo's `universe.sqlite`.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | L | Characters page, New entry | Pass: "Untitled entry" opens in a new tab in edit mode with its name selected; the sidebar count goes from 3 to 4; the details panel shows Canon status, From, To, the type's Title field, Add alias and Add tag |
| 2 | L | Name "Serah Veil", Title "Tidewarden", From "year 401", To "sometime" | Pass: the tab and sidebar take the new name; "Saving…" then "Saved"; To shows the "year N or year N day D (1–365)" hint and is not saved. The database holds a UUIDv7 id, `{"rank":"Tidewarden"}` (the field's key from the #8 run), `dates_meta` with ticks 146365, `exists_from_lo` 146365 and schema_version 3 |
| 3 | L | Done | Pass: back to reading; the infobox shows From "year 401" and Title "Tidewarden" |
| 4 | L | Archive | Pass: the entry leaves the sidebar (count 3); the page shows the archived banner with Restore and Delete permanently; the Characters page shows "Archived (1)" |
| 5 | L | Archive Saltmarch (linked from Ilse Varn's text), Delete permanently, Delete | Pass: refused, the dialog lists "Ilse Varn (link in the text)"; nothing was deleted |
| 6 | L | Close, Restore | Pass: Saltmarch is back in the sidebar and opens normally |
| 7 | L | Serah Veil: Delete permanently, Delete | Pass: deleted; its tab closes and the Overview shows 7 entries |
| 8 | L | (found) | The archived banner's buttons wrapped ("Delete / permanently"). Fixed in CSS after this run; **not re-checked in the app** |
| 9 | L | Adding an alias or tag (Enter), alternate-timeline editing, link fields | **Not run**: background automation cannot press Enter in the page or open the timeline select, and the demo's types have no link fields. Covered by `aliases_and_tags_are_added_as_chips`, `an_alternate_timeline_says_edits_apply_only_there`, `field_controls_save_typed_values_and_show_problems` and the core tests |

**Build M** = release build of `81ded01` (review fixes). Same scratch universe.

| # | Build | Step | Result |
|---|---|---|---|
| 10 | M | Open "Vael Demo" | Pass: upgraded to format version 3; `backups/pre-migration-v2-20261222T002914Z.sqlite` exists and the four new indexes are present |
| 11 | M | Oren the Elder: Edit, type a body, click Close universe at once (inside the save delay) | Pass: the database holds the new body |
| 12 | M | Reopen, Edit, type a body, close the window at once | Pass: the database holds the new body and the app exits within a second (before the five-second fallback) |
| 13 | M | The archived banner after the wrap fix | **Not re-checked** |

## 2026-12-22: hybrid editor (issue #20), Windows 11 Pro 10.0.26300

**Build N** = release build of `58b44a6`; **build O** = release build of `ac67341` (fix found in N). Same scratch "Vael Demo" universe; the owner's universe was not used. The release app ran with WebView2's local debugging port open (`--remote-debugging-port`, set only for this process), and a script sent it real mouse and key events. The timeline was changed by setting the select's value from the script. Database checks were read-only queries.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | N | Tide Council, Edit, type "The council sat at [[salt" | Pass: the finder lists Saltmarch (Places) under the text |
| 2 | N | Enter, then type "until \*\*the flood\*\*.", "## Members", "- Led by @ils", Tab, Enter, "Nine houses" | Pass: a blue link, bold, a heading and a two-item list; "Saved". The database holds `[Saltmarch](swu://entity/salt)`, `[Ilse Varn](swu://entity/ilse)` and two `body_link` rows |
| 3 | N | Markdown, Visual, Done | Pass: Markdown shows the stored text; reading looks the same as editing |
| 4 | N | Click Saltmarch in the text, then Back | Pass: Saltmarch opens and lists Tide Council under Linked from; Back returns |
| 5 | N | Rename Saltmarch to "Saltmere", wait, then Tab | Pass: nothing is saved while the cursor is in the box; leaving it saves, and the text of Tide Council now reads "Saltmere" |
| 6 | N | Select "Ilse Varn" in the text, Ctrl+K, Enter | Pass: the finder opens with the words filled in; they become a link |
| 7 | N | Table, type and Tab through the cells, `[[tide` in a cell, Tab past the last cell | Pass: the link lands in the cell, a `\|` is kept, a new row is added |
| 8 | N | Type, then Ctrl+Z; click a link, Unlink, Ctrl+Z | Pass: undone; the panel shows the entry's name with Open and Unlink |
| 9 | N | Timeline "Ilse never rules": edit Tide Council, Ctrl+click Saltmere | Pass: that timeline gets its own version with its own links, Canon is unchanged, and Saltmere lists Tide Council. The link to Ilse, who doesn't exist there, is grey and dashed |
| 10 | N | Light theme | Pass |
| 11 | N | (found) | Text after a table row's last column was not shown, and editing the table would have dropped it. Fixed in `ac67341` with tests |
| 12 | N | Type a new name and close the window with the cursor still in the box | Pass: the database holds the new name, and links to it follow |
| 13 | O | Open that entry | Pass: the table from step 11 now shows as "Kept exactly as written" |
| 14 | O | In Markdown: `<details>raw</details>`, a web link and `[[ils`, Enter; Visual; Done | Pass: the finder works in Markdown; the HTML is shown as text, not run |
| 15 | O | Click the web link, then the entry link | Pass: the web link does nothing; the entry opens and lists this article under Linked from |

**Build P** = release build of `33c1c13` (review fixes); **build Q** = the table controls before their last fix (uncommitted); **build R** = release build of `2dc7679`. Same setup. The spreadsheet paste was a paste event made by the script, not a copy from Excel.

| # | Build | Step | Result |
|---|---|---|---|
| 16 | P | A two-column table with a row of three cells | Pass: shown as a table with a third column; the stored Markdown is unchanged |
| 17 | P | In a bullet list, type "[ ] todo and more text" (stopped saving before the fix) | Pass: "Saved", and the database holds the text |
| 18 | P | Clear the name and Tab | Pass: the last name returns with a note |
| 19 | Q | Table, pick 3 columns and 2 rows, fill it with Tab and Enter, `@ils` in a cell | Pass: the size grid opens under the button; Enter goes down and adds a row; the link works |
| 20 | Q | Add column, add row, Remove row, Remove column | Fail: removing the last row put the cursor in the last column, so the wrong column was removed. Fixed in `2dc7679` with a test |
| 21 | R | Step 20 again | Pass: the column the cursor was in is removed |
| 22 | R | Paste a spreadsheet table | Pass: a plain table with its top row as header |

**Build S** = release build of `6415512` (follow-up review fixes). The paste was again an event made by the script.

| # | Build | Step | Result |
|---|---|---|---|
| 23 | R | Select a line of text, then Table; paste two lines into a filled cell | Fail, as the review reported: the line was deleted, and the lines replaced both cells |
| 24 | S | Step 23 again | Pass: the table goes after the line; both pasted lines join the cell and its neighbour is untouched |

## 2026-12-22: Chart redesign, Windows 11 Pro 10.0.26300

**Build T** = release build of `942a1bf`; **build U** = the same with the review fixes, before they were committed. Scratch universe "Vael Demo", driven over WebView2's debugging port with real mouse and key events, except where a script clicked the element directly.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | T | Start page, overview, type page, reading, editing, type editor | Pass: each has its own map. The type editor was seen in the development build only |
| 2 | T | Light mode and back | Pass: the maps change with it, and come back identical |
| 3 | T | New entry, rename it, Done | Pass: the map does not change with the name |
| 4 | T | Archive, Delete permanently, Delete | Pass: the dialog is centred over the whole window |
| 5 | T | Scroll a page, then switch tab | Pass: the map scrolls with the page; the next page starts at its top |
| 6 | T | Choose light, close the app, start it again | Pass: still light |
| 7 | dev | Text contrast against the drawn pixels, 11 screens in each theme | Pass after a stronger fade behind the sidebar: 4.5:1 (3:1 for large text) over at least 90% of each text's area. The reviewer's wider sample then found two more places, fixed in U with solid backgrounds and not measured again |
| 8 | dev | Time to draw a map | 23 ms for a page at 1100 px, 67 ms at 2880 px, 3 ms for a card |
| 9 | U | Open a folder that is not a universe | Pass: the error shows (in T it was hidden behind the map, found by the review) |
| 10 | U | Table button; type `@il` near the details panel; click a link | Pass: the size grid opens under its button, and the popups lie over the panel (both wrong in T, found by the review) |
| 11 | U | Widen the window | Pass: the map is redrawn once the size settles |

## 2026-12-22: pictures (issue #24, first part), Windows 11 Pro 10.0.26300

**Build V** = release build just before the title fix; **build W** = release build of `31f4a53`'s content. Both were built with a different app identifier, so the test had its own settings and the real app's were untouched. A new scratch universe with 4 types and 5 entries. Driven over WebView2's debugging port with real right-clicks; the files were handed to the page's file box by the script, not picked in the Windows dialog.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | V | Right-click the start page's background; its universe card | Pass: the menu names what it is for; a 4200 × 2600 JPEG and a PNG show at once |
| 2 | V | Open the universe | Pass: its picture is at the top of the overview |
| 3 | V | Right-click two type cards, an entry card, and an entry page's background | Pass: about half a second each; every card and page shows its own |
| 4 | V | Choose a text file named `fake.png` | Pass: refused with the reason; nothing changes |
| 5 | V | Look in `assets/` after seven choices from three files | Pass: three files; the large one is stored shrunk |
| 6 | V | A pure white picture, dark and light theme | Pass by eye: title, tabs and sidebar stay readable |
| 7 | V | Page picture button, "Go back to the drawn map" | Pass |
| 8 | V | (found) | "Characters" broke in the middle of the word next to two buttons. From the redesign; fixed in W |
| 9 | W | Start the app again | Pass: both start page pictures are there |
| 10 | W | Remove the only use of a picture, open the overview | Pass: "1 unused file" |
| 11 | W | Duplicate the universe | Pass: the copy shows its picture |

**Build X** = release build with the review fixes, before they were committed; same setup.

| # | Build | Step | Result |
|---|---|---|---|
| 12 | X | Steps 1 to 4 and 7 again, in a new universe | Pass |

**Build Y** = release build with the full right-click menu, before it was committed; own app identifier, two new scratch universes, real right-clicks and clicks over the debugging port.

| # | Build | Step | Result |
|---|---|---|---|
| 13 | Y | Right-click the start page, a universe card, a type card, an entry card, a sidebar line, an entry's page | Pass: each lists its own actions, then the picture |
| 14 | Y | Choose New universe; Open; Edit (from an entry card); Done editing; Archive (from the sidebar) | Pass: each does what it says |
| 15 | Y | Right-click in the article text while editing | Pass: the app's menu stays away |
| 16 | Y | Right-click in the window's bottom right corner; click elsewhere | Pass: the menu stays inside the window; it closes |

## 2026-12-22: backup and restore (issue #12), Windows 11 Pro 10.0.26300

**Build Z** = release build before the first commit of the screens, with its own app identifier. New scratch universe with a type, an entry and a picture. Driven over WebView2's debugging port; the window was closed with the ordinary close message.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | Z | Back up now while the universe is open; again into another folder | Pass: one file in each place, and the path is told |
| 2 | Z | Restore from the overview's list | Pass: "Backup World (restored)" appears beside it and on the start page |
| 3 | Z | Keep 2; close the universe | Pass: one `auto-` file; the backup made by hand stays |
| 4 | Z | Open and close it again without a change | Pass: no new backup |
| 5 | Z | Start page: restore a file cut short, its path pasted with quotes | Pass: refused as damaged; nothing restored |
| 6 | Z | Start page: restore the automatic backup into a new folder, open it | Pass: the entry and its picture are there |
| 7 | Z | Change something, close the window | Pass: the app ended after 0.5 s and the backup was written |

Not run: the daily backup (covered by an automated test with a file dated yesterday), a large universe, macOS, Linux.

**Build AA** = release build with the review fixes, before they were committed; same setup, new scratch universe.

| # | Build | Step | Result |
|---|---|---|---|
| 8 | AA | Steps 1 to 6 again | Pass |
| 9 | AA | Add a 300 MB file to the pictures, close the universe, and close the window while its backup is running | Pass: the window went, the app ended when the 300 MB backup was complete, and no unfinished file stayed |

## 2026-12-22: open export (issue #13), Windows 11 Pro 10.0.26300

**Build AB** = release build before the first commit, with its own app identifier. New scratch universe with a type, an entry whose text was changed once, and a picture. Driven over WebView2's debugging port.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | AB | Start page: right-click the card, Export | Pass: `universe.json`, its schema and the picture are in `exports/`; the replaced text is not in the file |
| 2 | AB | Overview: export to a folder that isn't a full path | Pass: refused, with an example |
| 3 | AB | Overview: export to another folder, path pasted with quotes, history included | Pass: the replaced text is in the history; the path is told |
| 4 | AB | Export with the picture's file gone | Pass: the rest is exported and one missing picture is told |
| 5 | AB | Look for unfinished folders afterwards | Pass: none |

Not run: a large universe, macOS, Linux.

**Build AC** = release build with the review fixes, before they were committed; same setup, new scratch universe.

| # | Build | Step | Result |
|---|---|---|---|
| 6 | AC | Take a picture and a tag away again; export without the history, then with it | Pass: neither is in the first export; both are in the second |
| 7 | AC | Type in an article, go to the overview at once and export | Pass: the last words are in the file |
| 8 | AC | Damage the picture's file, export | Pass: the picture is left out and the author is told |

## 2026-12-22: search (issue #11), Windows 11 Pro 10.0.26300

**Build AD** = release build before the first commit, with its own app identifier. New scratch universe with 64 entries in two types. Driven over WebView2's debugging port.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | AD | Ctrl+Shift+F, type "lamp" | Pass: the name comes first, then the alias, then the summary; the words are marked |
| 2 | AD | "vorn harbour" for Ilse Vörn, whose article mentions the harbour | Pass |
| 3 | AD | "entity", with an article that links to another | Pass: nothing found |
| 4 | AD | A word in 60 articles | Pass: the first 50, and it says so |
| 5 | AD | No words; type, status and a link field | Pass: the one entry that fits |
| 6 | AD | Enter; type in the article, search for that word at once; Esc | Pass: opens; found; closes |

**Build AE** = release build with the review fixes; same setup.

| # | Build | Step | Result |
|---|---|---|---|
| 7 | AE | Steps 1 to 6 again | Pass |
| 8 | AE | Open a copy of an older scratch universe and search it | Pass: upgraded to version 5; found; no link addresses |
| 9 | AE | Type a name fast and press Enter at once | Pass: opens that entry |
| 10 | AE | Click the dialog's footer, then Tab, then Esc | Pass: focus stays inside; closes |

Not run: macOS, Linux, a screen reader.

## 2026-12-22: revision history (issue #10), Windows 11 Pro 10.0.26300

**Build AF** = release build before the first commit, with its own app identifier. New scratch universe; the log's times were moved back to make older days. Driven over WebView2's debugging port.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | AF | Rename an entry, delete its whole article, type a word, open History | Pass: three days listed; the word typed just before is included; the old article with its table shows as coming back |
| 2 | AF | Restore yesterday's version | Pass: name, article, table, tab and sidebar follow; its link opens and is listed on the other page |
| 3 | AF | Open History again, open the single saves, Esc | Pass: the restore is on top; the focus returns to the button |
| 4 | AF | Edit after the restore | Pass: saved on top of the restored text |
| 5 | AF | Keep 90 days, with changes 100 days old | Pass: asks with the number, then deletes; the entry is unchanged and one older version stays |

**Build AG** = release build with the review fixes; fresh profile and universe.

| # | Build | Step | Result |
|---|---|---|---|
| 6 | AG | Steps 1 to 5 again | Pass |
| 7 | AG | The dialog in the light theme | Pass |

Not run: macOS, Linux, a screen reader, an alternate timeline in the app (automated tests only).

## 2026-12-22: commands, shortcuts and undo (issue #14, first part), Windows 11 Pro 10.0.26300

**Build AH** = release build of commit 86b1f52 with its own app identifier. New scratch universe. Driven over WebView2's debugging port with real key events.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | AH | Ctrl+Shift+P, type "edit ilse", Enter | Pass: the list shows shortcuts; editing starts |
| 2 | AH | Rename the entry, Ctrl+Shift+E from inside the name box, Ctrl+Z | Pass: the name, tab and sidebar go back; "Undone: Name" shows |
| 3 | AH | Ctrl+Z again, then Ctrl+Y, Ctrl+Shift+Z, and Ctrl+Y once more | Pass: both changes come back, then "Nothing to redo" |
| 4 | AH | Archive the entry, Ctrl+Z | Pass: it is out of the archive |
| 5 | AH | Type in the article, Ctrl+Z there | Pass: only the typing goes |
| 6 | AH | Give Search Ctrl+C, then Ctrl+G; reload | Pass: the first is refused with the reason; the second works, the old keys don't, and it is kept |
| 7 | AH | Ctrl+W on the overview; the command list in the light theme | Pass: the window stays open |

**Build AI** = release build of commit 4f42590 (review fixes); fresh profile and universe.

| # | Build | Step | Result |
|---|---|---|---|
| 8 | AI | Steps 1 to 7 again | Pass |
| 9 | AI | Type in the article, Ctrl+Shift+E, Ctrl+Z at once | Pass: the text goes and is listed in the history as its own save |
| 10 | AI | Change a date, leave the box, Ctrl+Z | Pass: the date box follows |
| 11 | AI | Alt+Left while writing Markdown | Pass: goes back |
| 12 | AI | Hold Ctrl+Shift+N | Pass: one new entry |

A first run of step 9 failed because the script sent a lowercase "e" with Shift, as Caps Lock does: the article then takes Ctrl+Shift+E as its own Ctrl+E (KI-028).

Not run: macOS, Linux, a screen reader, a keyboard layout that isn't Latin (automated test only).

## 2026-12-22: keyboard, screen readers, contrast and texts (issue #14, second part), Windows 11 Pro 10.0.26300

**Build AJ** = release build of commit 7b0dea6, **AK** = c8b2eef, **AL** = 6a0bc9c (review fixes), each with its own app identifier; AK and AL started with a new scratch universe. Driven over WebView2's debugging port. Focus stops were reached with real Tab and Enter presses; in steps 1 and 2 a script opened the screens.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | AL | axe-core on 18 views in each theme: start page, overview, new type form, type page, type editor and review, entry, right-click menu, editing, a table, table size, Markdown, history, search, commands, shortcuts, archived entry, the question before deleting | Pass: nothing found. AJ and AK had article links marked by colour only, and buttons read out with other words than they show |
| 2 | AL | The same views: each line of text against the pixels drawn behind it (1,296 lines) | Pass: 4.5:1 (3:1 for large text) over at least 90% of each |
| 3 | AL | Tab through the start page, overview, an entry, and the entry while editing (47 stops) | Pass: every stop is in view and marked, and none holds the focus |
| 4 | AL | Without a mouse: open the universe, a type, an entry; edit; end editing; follow a link in the text; close the page | Pass: the focus is on the page or in the name box each time |
| 5 | AL | Entry to entry through Linked from; remove an alias; archive | Pass: the focus isn't lost (found by the review) |
| 6 | AL | Click a web link and type; open its popup, go to the name box, scroll | Pass: typing goes on in the text; the cursor stays in the name box, and the name is unchanged (both found by the review) |
| 7 | AK | Forced colours, emulated | Seen: usable, the current page and entry outlined; the map was still behind small icons. Hidden in AL and not looked at again |

Not run: macOS, Linux, a real screen reader, Windows' own high-contrast setting, contrast over the author's own pictures.

## 2026-12-22: command-line tool (issue #15), Windows 11 Pro 10.0.26300

**Build AM** = debug build of `sws` with the review fixes (before the last wording change to picture messages; step 7 has it). Scratch universes only: a copy of a version 3 test universe, a generated one with 10,000 entries, and a new one.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | AM | `info`, `validate`, `migrate --dry-run`, `info` on the version 3 universe | Pass: validate refuses it and names `sws migrate`; the trial finds no damage; it is still version 3 |
| 2 | AM | `migrate`, then `validate` | Pass: version 5, no damage. A first run also showed the backup beside the older ones |
| 3 | AM | `export --to`, `backup --to` | Pass: both written where asked |
| 4 | AM | `restore` of that backup without and with `--to` | Pass: refused with the reason, then restored |
| 5 | AM | `export --to --history` | Pass: the usage text; no folder with that name |
| 6 | AM | `validate` with broken text in a name and an entry of no known type | Pass: both named, the rest still checked, exit code 1 |
| 7 | final | `init`; `validate` with one changed and one missing picture | Pass: both named, exit code 1 |
| 8 | before the review fixes | `validate` and `migrate --dry-run` on 10,000 entries (116 MB) | 9 s and 13 s, unoptimised build |

Not run: Linux (CI runs the automated tests there), an optimised build, the app open on the same universe (the reviewer ran `validate` and `--dry-run` against another program writing to the database: no failures).

## 2026-12-22: checks of the libraries (issue #16), Windows 11 Pro 10.0.26300

cargo-deny 0.22.3 and npm, run by hand with the rules CI uses.

| # | Step | Result |
|---|---|---|
| 1 | `cargo-deny --all-features check` and `npm audit --audit-level=high` on the app | Pass: nothing found, also with `--locked` and withdrawn versions refused, added after the review |
| 2 | `node tools/check_npm_licences.mjs` on the app | Pass: 81 shipped libraries, none refused |
| 3 | `npm audit` on a project with lodash 4.17.15 | Fails, as it should |
| 4 | The licence check on a lock file with one GPL-3.0 library and one without a licence | Fails and names both. After the review: also fails on a library from a Git address |
| 5 | cargo-deny on projects with smallvec 1.6.0 (RUSTSEC-2021-0003), term_size 0.3 (unmaintained), gmp-mpfr-sys (LGPL), and a library from GitHub | Each fails, for that reason |

## 2026-12-22: speed measurements (issue #17), Windows 11 Pro 10.0.26300

`cargo bench -p sws-core --bench scale`, optimised build, 10,000 entries, 100,000 relationships, 50,000 assertions. Numbers: `docs/process/performance.md`.

| # | Step | Result |
|---|---|---|
| 1 | Unchanged | Pass: every median within its limit |
| 2 | Without `rel_target_idx`, first limits (10 and 50 ms) | Not noticed: 5.7 and 48.6 ms. The limits were lowered to 5 and 30 ms |
| 3 | After the review (no `ANALYZE`, new limits): unchanged | Pass |
| 4 | The same without `rel_target_idx` and `assertion_entity_idx` | Fails, naming the four measurements that use them |
| 5 | 500 entries; 400 entries; a folder that is not empty | Runs; refused; refused, and the folder is unchanged |
| 6 | The temporary folder after a pass and a failure | Empty. Before the review a failure left 324 MB |

Not run here: Linux (CI does), and the app itself with a universe of this size.

## 2026-12-22: seven test worlds (issue #18), Windows 11 Pro 10.0.26300

The worlds were loaded into folders with `sws_core::import` by a throwaway test, because nothing in the app or the tool imports yet. App: a release build with its own identifier (`app.sws.studio.searchtest`) and profile, with the entry page of pull request 63, driven with real mouse and key events.

| # | Step | Result |
|---|---|---|
| 1 | `sws validate` on each world | Pass: no damage in any; 11 problems in the contradictory one, none in the others |
| 2 | Open each world in the app, and every entry in every timeline | Pass: 91 pages, each with its own title, no error on any |
| 3 | Edit the entry with the most contradictions | Opens; the unreadable date and the wrong values are pointed out |
| 4 | Look for the worlds' names in the built app | None; a text that is in the app was found the same way |
| 5 | Fill in a date field ("Born: year 1040") | **Fails: refused, and stored dates show as raw data (KI-034).** Not caused by this change |

Not run: Linux by hand (CI runs the tests there); relationships and dated facts have no screens to try.

## 2026-12-23: date fields and entries without a name (KI-034, KI-035), Windows 11 Pro 10.0.26300

A release build with its own identifier and profile, with two of the test worlds loaded into scratch folders, driven with real mouse and key events. Two small changes made after the review (an empty date in damaged data; a name of only spaces in the link list) came after this build and are covered by the interface tests only.

| # | Step | Result |
|---|---|---|
| 1 | Read an entry with a stored date | Pass: "year 961", no raw data |
| 2 | Type a start, then an end, into "Born" | Pass: both accepted |
| 3 | An end before the start; "soon" as the end | Pass: each is pointed out beside the box |
| 4 | Close the universe and open it again | Pass: "year 1040 – year 1041 day 5" |
| 5 | Open an entry without a name and edit it | Pass: shown as "(no name)", its name box is empty, and its stored name stays empty |

## 2026-12-23: relationships on the page, the editor for kinds, and window sizes (#21, part 2), Windows 11 Pro 10.0.26300

A release build with its own identifier and profile, with the seven test worlds in scratch folders, driven with real mouse and key events. The window itself was resized, nothing was emulated except high contrast. Steps 1 and 2 were run on a build from before the list with bars; the worlds and the core's answers are the same.

| # | Step | Result |
|---|---|---|
| 1 | Every entry of the other six worlds (75 pages): are all its relationships there | Pass, no broken text |
| 2 | Edda and Orrenmark read as in the drawings | Pass |
| 3 | Start page, overview, a long name, Orrenmark, the kind editor, editing, history and search, each at 480, 640, 820, 1100, 1280 and 1900 pixels: anything cut off, sideways scrolling, a word broken in the middle | Pass, 48 of 48. An earlier build also at 700 and 900. The first build **failed** here: names one letter per line at the default size, buttons outside the window below 820 |
| 4 | The sidebar as a drawer at 700 pixels; Esc closes it | Pass |
| 5 | Right-click on a bar, and elsewhere on a line | Pass: the line's full menu |
| 6 | Dark, light, and high contrast (emulated) | Pass, by eye |

Not run: Linux by hand; a screen reader; undo of a relationship (part 3 has the first screens that change one); a damaged kind in the app.

## 2026-12-23: adding, changing and removing relationships (#21, part 3), Windows 11 Pro 10.0.26300

A release build with its own identifier and profile, on scratch copies of The Crown of Orrenmark and The Unbuilt Canal, driven with real mouse and key events. Steps 1 to 6 were run before the fixes of the review, 7 to 10 after them.

| # | Step | Result |
|---|---|---|
| 1 | Add "holds Vailford" to Maud with the keyboard; dates, notes, then Done at once | Pass: saved, and Vailford's page shows it |
| 2 | "sometime" as an end | Pass: pointed out, the words stay in the box |
| 3 | Right-click on the line: change, remove | Pass: full menu; the cursor is in "From" |
| 4 | Undo by the button and by Ctrl+Z | Pass, but the third Ctrl+Z **failed**: it removed the relationship again. Fixed, see 8 |
| 5 | In the timeline "The vote fails": change, back to the parent's version, remove, bring back | Pass; Canon is unchanged after each |
| 6 | The open sentence at 480, 760, 1100 and 1900 pixels, and adding at 480 and 760 | Pass, nothing cut off |
| 7 | Strength typed key by key: 0.05, 1.05, 100.01, -0.5 | Pass, kept and saved |
| 8 | Remove, undo, remove, undo, undo, redo | Pass: the third undo goes one step further back |
| 9 | "Edda parent of Aldric I" | Pass: refused, naming the circle |
| 10 | Remove, and open another page before the answer | Pass: no Undo offered there |

Also run for part 2, after its merge request was written: a half-typed tag stays when the window crosses 1000 pixels; a new kind made in the editor is saved and listed; one without words is refused (the reason was out of sight; part 3 scrolls to it, covered by a test only).

Not run: Linux by hand; a screen reader; a slow or failing disk (the lost-text fixes are covered by tests only).

## 2026-12-23: folders in the sidebar, Windows 11 Pro 10.0.26300

A release build with its own identifier and profile, on a scratch copy of The Crown of Orrenmark, driven with real mouse and key events. Steps 1 to 6 were run on the first build, 7 to 14 on the last one.

| # | Step | Result |
|---|---|---|
| 1 | Open a universe without folders; switch to Folders | Pass: opens with Types, and with Folders the next time |
| 2 | Make folders, one inside another; a taken name; Esc | Pass: the refusal stands beside the box, Esc leaves nothing |
| 3 | Move by "Move to folder…", by mouse and with Shift+F10 only; Ctrl+Z, Ctrl+Y | Pass |
| 4 | Rename with F2, filter, a new entry in a folder | Pass |
| 5 | Delete a folder with a folder inside, then Undo | Pass: what was inside moves up, and comes back |
| 6 | At 480 pixels, dark and light | The menu opened behind the drawer: **failed**, fixed, and seen on top afterwards |
| 7 | Drag one entry, three at once, and a folder, onto a closed folder and to "Top level" | Pass, each with one Undo |
| 8 | Esc in a drag; a folder onto its own child; a click that shakes by 2 pixels | Pass: nothing moves, and the click opens the entry |
| 9 | Drop on an entry inside an open folder | Pass: goes into that folder |
| 10 | Pick, unpick, pick another with Ctrl+click | Pass: only the last is picked |
| 11 | Type a taken name, then click an entry | Pass: the entry opens, the name and the reason stay |
| 12 | Alt+Left with a row focused | Pass: goes back |
| 13 | Drop a file and a web link on the page, the sidebar and both editors (drops sent through the browser's own test interface) | Pass: the app never leaves its page; in the visual editor the link's text is inserted |
| 14 | "New folder" twice | **Failed**: the cursor wasn't in the second box. Fixed, covered by a test only |

Not run: Linux by hand; touch; a screen reader; a real drag from Explorer or a browser window; Alt+Tab while a name is typed (tests only); scrolling at the edge of a long list.

## 2026-12-23: entries as files, Windows 11 Pro 10.0.26300

A release build with its own identifier and profile, dark, on a scratch copy of The Crown of Orrenmark (17 entries), driven with real mouse and key events, reading the files on the disk after each step.

| # | Step | Result |
|---|---|---|
| 1 | Open a universe that has no `Entries` folder yet | Pass: "The files are written in a moment.", then 18 files in the sidebar's folders and "Up to date since …" |
| 2 | Read a file: fields, table, links to entries in other folders, relationships | Pass |
| 3 | Write in Vailford.md outside the app, put a file of one's own beside it, then edit Vailford in the app | Pass after 37 s: "Vailford (2).md" has the new text, both other files are untouched, and the overview names Vailford.md |
| 4 | Switch it off and delete a file; switch it on | Pass: nothing is written while off; the file is back after 9 s |
| 5 | Edit, then close the universe at once | Pass: the start page comes at once, and the file is current |
| 6 | Edit, then close the window at once | Pass: the program ends, and the file is current |
| 7 | The overview's section at 480 pixels, with a long path | Pass |
| 8 | The speed check's universe of 10,000 entries: close it about a second after its first run began | Pass: the start page after half a second, and nothing is left behind |
| 9 | The same universe: close the window while the files are being put in place | Pass: the program ends 12 s later, with all 10,000 files in place |
| 10 | The page while the files are written (the longest of 120 frames, twice) | Pass: 8 and 9 ms |
| 11 | On the build with the review's fixes: hold a file open in another program, edit its entry; then steps 5 and 6 again | Pass: the overview says "another program is using it", the file stays where it is; 5 and 6 as before |

Drives without hard links (USB, some network drives) are covered by tests that make hard links fail. Not run: Linux by hand; a screen reader; OneDrive; a full disk; duplicating or restoring during a run.

## 2026-12-23: search by folder, Windows 11 Pro 10.0.26300

A release build with its own identifier and profile, dark, on the scratch copy of The Crown of Orrenmark.

| # | Step | Result |
|---|---|---|
| 1 | Search everything: the choices under Folder | Pass: folders in the sidebar's order, an inner one as "The Crown / Kings and queens", then "In no folder" |
| 2 | Choose The Crown without a word | Pass: finds Aldric I, who is in a folder inside it |
| 3 | Add "osric"; then choose "In no folder" | Pass: only entries that match both |
| 4 | At 480 pixels | Pass: nothing runs out of the window |

Not run: an alternate timeline by hand (tests only); a screen reader; Linux by hand.

## 2026-12-23: closing tabs in one place, renaming a universe, Windows 11 Pro 10.0.26300

A release build with its own identifier and profile, dark, on the scratch copy of The Crown of Orrenmark, driven with real mouse and key events.

| # | Step | Result |
|---|---|---|
| 1 | Open seven entries, put the pointer on the × of the second and click seven times without moving it | Pass: every click closes one; an eighth click does nothing |
| 2 | Close three, then move the pointer away | Pass: the tabs go back to their own widths |
| 3 | At 620 pixels, with the row scrolled to its end: four clicks in one place | Pass |
| 4 | Middle click on a tab; right-click on a tab | Pass: closed; the four ways to close, then what the entry can do |
| 5 | Open a type to edit and close it unchanged | Pass: closes at once |
| 6 | Add a field to it, then click its × five times quickly | Pass: asked once, the tab stays, "Keep editing" has the focus; Esc keeps it |
| 7 | Two changed types: Close all; then Close universe | Pass: one question naming both each time; "Discard changes" leaves the universe |
| 8 | F2 on the overview, a new name, Enter | Pass: title and top bar show it, the open tabs stay |
| 9 | Rename… on the start page, type, Esc | Pass: the name stays |

Not run: Linux by hand, where the tabs may snap back instead of sliding; a screen reader; reduced motion.

## 2026-12-23: pictures and files on entries, closing with something unsaved, Windows 11 Pro 10.0.26300

A release build with its own identifier and profile, dark, on the scratch copy of The Crown of Orrenmark, driven with real mouse and key events. Files were dropped through the web view's own drag events, not from Explorer; pictures were pasted by an event, not from the clipboard.

| # | Step | Result |
|---|---|---|
| 1 | Drop a picture on the page while reading, and on the sidebar | Pass: nothing happens |
| 2 | While editing: drop on the text, on the title, on the Markdown | Pass: added below the article, nothing in the text |
| 3 | Eight at once: 24 megapixels, 64 × 64, very wide, very tall, text, 36 MB zip, a program, 45 MB | Pass in 1.6 s: six are in, the last two are refused by name with the reason |
| 4 | A phone photo taken sideways | Pass: upright in the gallery |
| 5 | Move, undo, redo; Ctrl+→; remove and Undo; caption | Pass; the focus stays on the picture |
| 6 | The large view: arrow keys, its menu, Save a copy, Esc | Pass: says where the copy went |
| 7 | Use as page picture | Pass |
| 8 | 40 pictures of 2400 × 1600 in one entry, scrolled through | Pass: stored in 1.8 s, longest frame 14 ms, 10 of 40 drawn at a time, 96 MB more memory |
| 9 | Restore the version before them; undo; redo | Pass: 0, 40, 0 pictures |
| 10 | Delete three of the 39 unused files for good, then undo the restore | Pass: 37 come back, the three are named as gone |
| 11 | X on the window with a changed type; X again; wait 6 s; Keep editing; the same while minimised | Pass: asks, stays, and comes back up |
| 12 | The same with "Discard changes" | Pass: closed after half a second |
| 13 | Drop eight files of 38 MB, X at once, go on typing | Pass: "Going on once the files are stored…", closed after 8 s; on reopening all eight and the words are there |
| 14 | Paste a picture into the article; into the title | Pass: added; ignored |
| 15 | At 480 pixels | Pass: nothing runs out of the window |
| 16 | Change the screen's scaling with the page open | Pictures keep the resolution they were drawn with until the page is opened again (KI-040) |

Not run: dragging from Explorer and pasting from the clipboard by hand; Linux by hand; a screen reader; high contrast; leaving the question open for more than ten minutes.

## 2026-12-23: chart of ties, Windows 11 Pro 10.0.26300

A release build with its own identifier and profile, dark, on the scratch copy of The Crown of Orrenmark, driven with real mouse and key events.

| # | Step | Result |
|---|---|---|
| 1 | "Show as a chart" on Maud of Vail | Pass: her five within two steps |
| 2 | Double click each of the three around her; Alt+Left | Pass: each becomes the centre; back again |
| 3 | Arrow keys along and out; the card; Enter on a tie of the card | Pass: how the two are tied, and the tie's own menu |
| 4 | Right-click an entry, a tie, the empty chart, the tab | Pass: each its full list |
| 5 | Four steps | Pass: nine entries, unsettled ties broken and marked "?" |
| 6 | The same as a list | Pass: "Disputed" and "claimed by House Vail" are named |
| 7 | "Edit this relationship…" and History from the chart, then back | Pass |
| 8 | Drop a file on the chart; close the window from it | Pass: nothing happens; closed after half a second |
| 9 | Make the window 480 × 900 and 700 × 420 with the chart open | The key stayed open and covered the centre. Corrected: it now folds and opens with the window's size (automated test; not yet tried in a build) |

Not run: 500 entries in the built app; Linux by hand; a screen reader; high contrast; light.

## 2026-12-23: sharper pictures, Windows 11 Pro 10.0.26300

A release build with its own identifier and profile, dark, on a scratch copy of The Crown of Orrenmark, started at a scale of 1 and again at 1.5 (the web view's own setting; Windows' display settings were not touched).

| # | Step | Result |
|---|---|---|
| 1 | Page, gallery, cards and large view at 1.5: pixels of each drawn canvas against what it covers | Pass: exact. The build before it had 1400 pixels for 1400 × 1.5 (simulated scale) |
| 2 | Page pictures of 4000 × 2667, 1000 × 900, 480 × 360, 2400 × 300 and 2000 × 120 at 1 | Pass: the first covers; the small ones stand at the right and melt into the map, sharp. With the details open they are partly behind them (KI-023) |
| 3 | Scroll through 37 pictures twice at 1.5 | Pass: longest frame 21 ms; at four places every picture in view is drawn, at most 10 kept; memory of the app and its web view 461 MB before, 690 MB after |

The review's corrections (a size that changes while a picture is decoded; the chart's own background) came after this run and have automated tests only. Not run: Windows' scaling changed, or the window moved to another monitor, with the app open; Linux by hand; light.

## 2026-12-23: saved views and 500 entries on a chart, Windows 11 Pro 10.0.26300

A release build with its own identifier and profile, dark, at 1400 × 900.

| # | Step | Result |
|---|---|---|
| 1 | Open a universe of schema 8 | Pass: upgraded, with a copy from before in `backups` |
| 2 | On a chart: one kind, three steps, right-click, "Save this view…" | Pass: the dialog says what it keeps; the view is in the sidebar and in the menu |
| 3 | From the sidebar on another entry's chart, "Use" | Pass: the same kind and steps for that entry |
| 4 | One step instead of three | Pass: "Bloodlines, changed"; "Save changes" saves them |
| 5 | Delete, then Undo | Pass |
| 6 | "Five hundred" (`docs/process/performance.md`), chart of Person 0 at two steps: 499 entries, 1,720 lines | Pass: shown after 0.3 s; it says there are more |
| 7 | Zoom with the wheel, move, point at entries | Pass: median 7 ms a frame, longest 14 ms |
| 8 | The same as a list | Pass: 0.5 s |
| 9 | After the review's corrections: save changes, rename, Undo | Pass: the new name stays, the old steps are back |
| 10 | Delete a view, save another under its name, Undo | Pass: it is back as "Kin 2" |

Not run: the same on Linux by hand; light; a screen reader.

## 2026-12-23 — Pictures on the chart of ties, Windows 11, release build of the branch, dark, 1400×900

| # | Step | Result |
|---|---|---|
| 1 | "Chart of ties" at the top of Maud of Vail's page | Pass: her chart opens |
| 2 | Choose a tied entry, "Choose a picture…" on the card | Pass: the picture is on the chart, and the button says "Change picture…" |
| 3 | The same for two more; two steps, then four | Pass: pictures get smaller with the chart, the type's mark stays at their edge |
| 4 | Right-click an entry | Pass: all actions, with "Change picture…" and "Go back to the mark" at the end |
| 5 | "Go back to the mark" | Pass: the square is back |

## 2026-12-23 — Contents and facts, Windows 11, release build of the branch, dark, 1400×900 and 480×800

| # | Step | Result |
|---|---|---|
| 1 | Open an article with eight headings, one of them quoted | Pass: the list stands beside the text, without the quoted one; the way up is over the name |
| 2 | Click "The weir dispute", then "Relationships" | Pass: each is at the top of the page and marked |
| 3 | Edit, click "Death and legacy", type | Pass: the letters are at that heading, the list follows, "Saved" |
| 4 | Facts while editing, back to Article | Pass: the fields are in the middle; the typed text is there |
| 5 | 480 pixels wide, **Contents**, "Reign" | Pass: the list opens under its button and closes after the jump |
| 6 | An article of 97,000 words and 300 headings, scrolled through 60,000 pixels | Pass: median 7 ms a frame, longest 15 ms; only the chapter being read is open |

## 2026-12-23: easier relationships (issue #21), Windows 11 Pro 10.0.26300

A release build of `c9a9aad` with its own identifier and a scratch universe, dark mode, driven with real key presses through the web view's debugging port.

| # | Step | Result |
|---|---|---|
| 1 | Edit an entry, type a wording that doesn't exist ("owes a favour to"), Enter, a name, Enter | Pass: only the other way round is asked, with "is owed a favour by" as a suggestion |
| 2 | Tab, Enter | Pass: kind and relationship are saved, "Added: Edda owes a favour to Robin Vail"; the line is ready for the next |
| 3 | Start with who instead of how | Pass: then the phrases that fit are offered, the last used first |
| 4 | Choose a name and press Done at once | Pass: the relationship is there afterwards |
| 5 | Tab through "Once it has ended" of an existing kind | Pass: both past forms stay empty |
| 6 | Strength "Strong" | Pass: shown beside the relationship |
| 7 | New kind of relationship; a kind's page; the line in a window 480 px wide | Pass (looked at) |

Not run by hand: dragging an entry from the folders onto the relationships (tried only in a separate browser with made-up data), changing a kind that is in use, the light theme, Linux, a screen reader.

## 2026-12-23: pictures in the text, Windows 11 Pro 10.0.26300

A release build of `f79d8fc` with its own identifier and a scratch universe, dark mode, 1400×900 unless said otherwise, with real mouse and key events through the web view's debugging port.

| # | Step | Result |
|---|---|---|
| 1 | While editing, drop a file between two paragraphs | Pass: it stands there, and is under Pictures too |
| 2 | Pull its edge | Pass: 60 % becomes 29 %, stored as such |
| 3 | Drag it to the left side of the next paragraph | Pass: the text flows around it |
| 4 | Right-click it | Pass: all actions |
| 5 | Alt+→, Shift and +, Ctrl+Z twice, Ctrl+Y | Pass |
| 6 | Done | Pass: it stays, without the bar; the contents list lists Pictures below |
| 7 | 480 px wide | Pass: it takes the full width |

The file was dropped by the debugging port, not dragged from Explorer. Not run by hand: that, pasting, removing a placed picture under Pictures, touch, the light theme, Linux, a screen reader.

## 2026-12-23: calculated fields (issue #23), Windows 11 Pro 10.0.26300

A release build with its own identifier and a scratch universe, dark mode, 1400×900 unless said otherwise, driven with real key presses through the web view's debugging port. The build also held the branch with adjustable pictures; the code of the calculated fields is the same.

| # | Step | Result |
|---|---|---|
| 1 | Edit type, add a field, kind "Calculated" | Pass: "Whole years from From to To" is filled in, with results for five entries at once ("about 58", "empty: To isn't filled in") |
| 2 | Name it, review, apply, open an entry | Pass: 52 beside the dates; the button beside it says how it was worked out |
| 3 | Write it by hand with a mistake (`entry._toe`) | Pass: "Noble has no field called “_toe”." |
| 4 | Correct it (`years(entry._from, entry._to) + 1`) | Pass: "Whole years from From to To plus 1.", results follow |
| 5 | A second field that uses the first (`entry.age / 2`) | Pass: 26.5 on the entry's page |
| 6 | Type `age (o` as a key, leave the box | Pass: refused in words, the old key is back (it blanked the app before the review) |
| 7 | Type another key and click "Review and apply" straight from the box | Pass: the second field's calculation follows by itself |
| 8 | 480 px wide | Pass (looked at) |

Found and fixed: the list of changes named only the new key when the calculation had changed too (covered by `a_new_key_does_not_hide_what_else_changed`; not repeated by hand). Not run by hand: the light theme, Linux, a screen reader, a universe with hundreds of linked entries.

## 2026-12-23: position and size of pictures, backgrounds (issue #24), Windows 11 Pro 10.0.26300

A release build with its own identifier and a scratch universe, dark mode, 1400×900 unless said otherwise, with real mouse and wheel events through the web view's debugging port. Rows 1 to 4 were run before the review's corrections, rows 5 to 9 after them.

| # | Step | Result |
|---|---|---|
| 1 | Picture button, "Adjust position and size at the top of the page…" | Pass: the page fades, the picture stays, the panel stands under it |
| 2 | Turn the wheel, drag | Pass: the size goes from 34 % to 25 %, the picture follows the pointer |
| 3 | Save, open the universe again | Pass: it stands where it was put |
| 4 | Change it, Escape | Pass: nothing is saved |
| 5 | "Start again", Save | Pass: a small picture stands beside the details panel, no longer under it |
| 6 | Click empty space, arrow key, Escape | Pass: the keys still work |
| 7 | 480×480 | Pass: Save and Cancel are inside the window |
| 8 | "Adjust position and size on cards and in lists…", In rounds, wheel, Save, the chart of ties | Pass: the round on the chart is the enlarged part |
| 9 | "Stop keeping the drawn map for all entries of Noble" | Pass: the entry's own picture is at the top again |

Not run by hand: choosing a picture file as a background through the file window, pinching and two fingers on a touchpad, high contrast, the light theme, Linux, a screen reader.

## 2026-12-24: fact box, Windows 11 Pro 10.0.26300

A release build of `ab22608` with its own identifier and a scratch universe of schema version 11, dark mode, 1400×900 unless said otherwise, with real mouse and key events through the web view's debugging port.

| # | Step | Result |
|---|---|---|
| 1 | Open the older universe, open an entry | Pass: upgraded, the box stands beside the article with the dates and fields |
| 2 | Add three pictures, right-click each, "Show in the fact box" | Pass: one wide, two below it |
| 3 | Write a caption, type `[[Edda`, Enter | Pass: the finder stands under the caption, the link is stored and counted |
| 4 | Right-click a picture in the box, "Take out of the fact box", Ctrl+Z | Pass: two, then three again |
| 5 | Facts | Pass: the same box and rows |
| 6 | 480 px wide | Pass: the box stands above the text |
| 7 | Edit the type, "Add heading", type a name | Pass: it says that a heading needs a field under it |

Found and fixed: the button on a picture said "In the fact box" also when it was not. Not run by hand: export and import, adjusting a picture in the box, renaming a linked entry, a heading kept in a type and shown on an entry, the light theme, Linux, a screen reader.

After the review, a release build of `9fad1fc` and a universe of schema version 11 whose "Rich text" fields held line breaks, a link typed by hand, `5 * 3` and `<unknown>`; what was stored was read from the database and its change log:

| # | Step | Result |
|---|---|---|
| 8 | Open it, read the entry | Pass: a backup was made; the breaks and the link show, `<unknown>` stands as typed |
| 9 | Edit, go through the fields, leave them | Pass: nothing was written |
| 10 | Add "!" at the end of each | Pass: only the "!" was added |
| 11 | Rename the linked entry, never saved since the upgrade | Pass: its name in the field followed |

## 2026-12-24: sides, Windows 11 Pro 10.0.26300

A release build of `3e25965` and a universe of schema version 12, dark mode, 1400×900, with real mouse and key events through the web view's debugging port.

| # | Step | Result |
|---|---|---|
| 1 | Open the older universe | Pass: upgraded to schema version 13 |
| 2 | Edit a type, make a field "Sides, next to each other" with two lines | Pass |
| 3 | On an entry, name two sides | Pass |
| 4 | Add someone to a side by keyboard | Pass |
| 5 | Ctrl+Z twice, then redo | Pass: the first takes back the relationship and its place together, the second the names; redo brings them back |
| 6 | Right-click someone on a side | Pass: the menu opens |
| 7 | Remove the relationship, undo | Pass: back on the same side |
| 8 | Open the other entry | Pass: its page shows the relationship |

Found and fixed after the run, not run again by hand: kinds without a verb read "Who married to it" in the type editor, and in the narrow panel the line for someone new opened under the last side instead of its own. The corrections from the review came after this run too.

After the review, a release build of `ac56e0f`:

| # | Step | Result |
|---|---|---|
| 9 | Add someone to a side by "who?" | Pass: the line opens under its side |
| 10 | Look for someone who is on it | Pass: "already on this side" stands at Maud of Vail |
| 11 | Type a new name | Pass: only "New Noble" is offered |
| 12 | Switch to Facts while someone is being added | Pass: the person waits under "Not on a side yet" and shows under Relationships |

## 2026-12-24: chronology, Windows 11 Pro 10.0.26300

A release build of `f857f7c` and a scratch universe, dark mode, 1400×900, with real mouse and key events through the web view's debugging port.

| # | Step | Result |
|---|---|---|
| 1 | Open the facts of a noble with four dates and a relationship | Pass: in the right order |
| 2 | Open a holding with five holders, one with an uncertain start and one disputed | Pass: the uncertain one has a hollow dot and stands first; the disputed one is marked, "Claimed by House Vail" |
| 3 | Right-click an own date, "Edit this date" | Pass: editing opens with the focus in the From box |
| 4 | Change it, then Ctrl+Z | Pass: the line moves at once, one undo puts it back |
| 5 | Right-click own dates and relationship lines, on the date and on the name | Pass: the full menu each time |

Changed after this run, not run again by hand: "Begins:" and "Ends:" stand first, the kind is named only where the sentence doesn't say it, and From and "Born" on one day are one line. Not tried: more than 12 lines, unreadable dates, another timeline, keyboard only, a narrow window, the light theme, Linux, a screen reader.

## 2026-12-24: sources and author's notes, Windows 11 Pro 10.0.26300

A release build of `c151029`, otherwise as for the chronology.

| # | Step | Result |
|---|---|---|
| 1 | Right-click the page, "Add sources…" | Pass: the full menu; editing opens with the focus in the box |
| 2 | Write two sources, one to a line; write notes and go to the overview at once | Pass: both are there on coming back |
| 3 | Right-click a source, and the notes | Pass: editing and copying first, then the page's menu |
| 4 | Ctrl+Z, then Ctrl+Y | Pass: takes back the notes ("Undone: Author's notes") and brings them back |
| 5 | Look into `Entries/` | Pass: `Osric.md` has the sources; the notes are in no file |

Not tried: export, another timeline, an archived entry, a narrow window, the light theme, Linux, a screen reader.

## 2026-12-24: saving while the disk is busy, Windows 11 Pro 10.0.26300

A release build of `cbb4ef3` and a scratch universe, dark mode, 1400×900. The universe's database was locked from outside for 16 seconds.

| # | Step | Result |
|---|---|---|
| 1 | During the lock, type sources and notes, then more in both, then leave the page for another entry | Done as described |
| 2 | After the lock, read the database | Pass: the newest words of both are stored |
| 3 | Come back to the page | Pass: the newest words of both are shown |

Not made to happen by hand: a save refused for its content.

## 2026-12-24: restoring a version and what was typed, Windows 11 Pro 10.0.26300

A release build of `feb9431` and a scratch universe, dark mode, 1400×900.

| # | Step | Result |
|---|---|---|
| 1 | Add words to the notes and to a field, restore the version before from History, leave the page and open it again | Pass: the restored notes and sources stayed, in the fact box too |

Not tried by hand: the same with refused words; changing a type's fields.

## 2026-12-24: dates in seconds and the date box, Windows 11 Pro 10.0.26300

A release build of `9c4814d` and scratch universes, dark mode, 1400×900.

| # | Step | Result |
|---|---|---|
| 1 | Open universes of versions 9, 12 and 13, and compare every stored date with the copy from before (columns of entries and relationships) | Pass: upgraded, with a backup first; all dates exact, blanks unchanged; names, summaries, articles, notes and sources equal |
| 2 | Upgrade while another program has the universe open without doing anything | Pass: refused at once with "This universe is open in another window or program. Close it there, then open it again." at the top of the start page; no backup left behind; opens normally after the other program closed |
| 3 | The same with a backup copied by hand, which isn't in WAL mode | It was upgraded although held open: the known limit (KI-053) |
| 4 | Type in From: "year 991", "circa 991", "between 988 and 991", "sometime", "year 9 day 400" | Pass: each says how it is understood or why not; To never changed; the chronology follows; Ctrl+Z goes back step by step |

Not tried: the buttons of the offers, date fields and relationships in the box, export and import, undoing a change from before the upgrade, the light theme, a narrow window, Linux, a screen reader.

## 2026-12-25: the date box again, Windows 11 Pro 10.0.26300

A release build of `686ae61` and a scratch universe of version 14, dark mode, 1400×900.

| # | Step | Result |
|---|---|---|
| 1 | An old "circa 412" without stored bounds: save the other end | Pass: it stays exactly as stored, and says "Doesn't count yet" with the offer |
| 2 | Escape in the box | Pass: only the line goes away; the focus and the editing stay |
| 3 | Type "circa 961", then Ctrl+Z | Pass: the stored date and the line are the old ones again |
| 4 | The box at the lower edge of a window 420 pixels high | Pass: the page scrolls just enough for its line and offers (412 of 420) |
| 5 | Leave the box from row 1 | Its short remark said "Not understood" although the date merely doesn't count yet; changed since, not looked at again by hand |
