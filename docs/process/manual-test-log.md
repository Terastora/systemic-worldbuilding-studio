# Manual test log

Runs in the real application, recorded with date, build and OS. Evidence level: **manual run** (see [review process](review-process.md)). Anything not listed here has not been run by hand.

## 2026-12-21: walking skeleton (issue #5), Windows 11 Pro 10.0.26300

The agent drove the window through Windows accessibility automation. Builds: **A** = dev build of `ee47f42` (Create wrote straight into the typed folder; superseded). **B** = release build of `658313d` (Create makes a named subfolder). **C** = release build of the fix commit that follows `658313d` (nesting guard, clean-up on failed create). Test universes went in a scratch folder. Row 2 used the owner's existing `World` universe only to check that it is refused, and it was not modified.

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
| 11 | — | **Networking disabled** (airplane mode, switched by the owner) | **Not yet run.** Pending the owner |

Rows 3–6 have not been repeated on build C. The paths they exercise (`Universe::open`, the path guard) did not change, and automated tests cover them.

Not tested by hand: installing either installer, Linux and macOS (CI builds only), screen readers.
