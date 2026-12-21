# Manual test log

Runs in the real application, recorded with date, build and OS. Evidence level: **manual run** (see [review process](review-process.md)). Anything not listed here has not been run by hand.

## 2026-12-21: walking skeleton (issue #5), Windows 11 Pro 10.0.26300

The agent drove the window through Windows accessibility automation. Test universes were created in a scratch folder, not in the owner's data.

| # | Build | Step | Result |
|---|---|---|---|
| 1 | dev (`tauri dev`) | App starts; window shows the folder/name form | Pass |
| 2 | dev | Create on a folder that already holds the owner's universe | Refused with "… already contains a universe"; the existing universe stays open and untouched |
| 3 | dev | Create at a path with spaces and non-ASCII characters (`…\manual run\Wörld ☆`) | Pass: `universe.sqlite` + `assets/` created; status line updated by the core event |
| 4 | dev | Open a folder with no universe | Error shown: "… is not a universe (no universe.sqlite)" |
| 5 | dev | Open a relative path (`My World`) | Error shown: "choose a full folder path …" |
| 6 | dev | Reopen the universe from step 3 | Pass; status line updated |
| 7 | release (`tauri build`, run unpacked) | Create "Vael: First Age?" inside a chosen folder | Pass: a new subfolder `Vael First Age` was created; the exact name is kept |
| 8 | release | Create the same name again | Refused with "… already contains a universe" |
| 9 | release | Installers produced | `.msi` (3.9 MB) and NSIS `-setup.exe` (2.7 MB) |
| 10 | release | **Networking disabled** (airplane mode, switched by the owner) | **Not yet run.** Pending the owner |

Not tested by hand: installing either installer, Linux and macOS (CI builds only), screen readers.
