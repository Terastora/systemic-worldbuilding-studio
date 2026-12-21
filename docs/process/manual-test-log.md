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
