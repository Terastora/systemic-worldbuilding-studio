# Speed limits

`cargo bench -p sws-core --bench scale` builds a made-up universe (the same every time: 10,000 entries in 500 folders, 100,000 relationships, 50,000 assertions), measures the core with it and fails when a median passes its limit. It takes about three minutes, one of them for the first copy to files. CI runs it on Windows and Linux; the table is on the run's page and in its `speed-…` files.

After `--`: `--entries <N>` for another size (500 or more, without limits), `--keep <DIR>` to keep the universe in a new or empty folder, `--out <FILE>` for the results as JSON. Use full paths. A universe to open in the app for the chart of ties: `--entries 2000 --keep <DIR>`; in it "Person 0" has 500 entries around it at 2 steps, the most the chart shows.

| What | Target (M0 proposal, section 13) | Limit in CI | Windows 11, 2026-12-22 |
|---|--:|--:|--:|
| Open, with the sidebar | 2 s | 1 s | 80 to 115 ms |
| An entry's page | 50 ms | 20 ms | 1 to 3 ms |
| An entry's page with ten calculations, seven of them over 100 linked entries | 50 ms | 20 ms | 4 to 5 ms (2026-12-23) |
| An entry's relationships | 50 ms | 10 ms | 1 to 3 ms (2026-12-23) |
| A thousand relationships of one entry, with limits on both sides | 50 ms | 150 ms | 30 to 39 ms, the first time 70 to 90 ms (2026-12-23) |
| Examples of a kind | none | 50 ms | 11 to 14 ms (2026-12-23) |
| A chart of ties: 500 entries around one with a thousand | none | 200 ms | 76 to 104 ms (2026-12-23) |
| The kinds of relationship, with how often each is used | none | 100 ms | 27 to 44 ms (2026-12-23) |
| The entries of a type | 50 ms | 40 ms | 3 to 4 ms |
| The folders, with counts (500 folders) | none | 80 ms | 22 ms (2026-12-23) |
| The entries of a folder | 50 ms | 10 ms | 0.2 ms (2026-12-23) |
| The entries in no folder | 50 ms | 80 ms | 13 ms (2026-12-23) |
| Filter: folders and entries | 100 ms | 150 ms | 32 ms (2026-12-23) |
| Move 100 entries and undo it | none | 300 ms | 15 ms, once 1 s (2026-12-23) |
| Search: one entry | 100 ms | 50 ms | 2 to 4 ms |
| Search: a type only | 100 ms | 30 ms | 3 to 5 ms |
| Search: one word or the start of one, filters | 100 ms | 250 ms | 15 to 80 ms |
| Search: three single letters | 100 ms | 250 ms | 70 to 105 ms |
| Search: a folder with folders inside (111 folders) | 100 ms | 80 ms | 9 ms (2026-12-23) |
| Search: a folder with folders inside and a common word | 100 ms | 250 ms | 32 ms (2026-12-23) |
| Relationships of 20 entries in a year | 50 ms | 30 ms | 2 to 4 ms |
| A value of 20 entries in a year | 50 ms | 5 ms | 0.3 ms |
| Every relationship in a year | none | 300 ms | 27 to 44 ms |
| Neighbourhood, one step | 50 ms | 3 ms | 0.3 ms |
| Neighbourhood, two steps | 50 ms | 20 ms | 3 ms |
| Neighbourhood, one step from an entry with a thousand | 50 ms | 30 ms | 3 to 6 ms |
| Export | none | 10 s | 1 s |
| Export with the history | none | 20 s | 1.8 s |
| Copy the entries to files, the first time (10,001 files) | none | 180 s | 27 to 49 s (2026-12-23) |
| Copy the entries again, nothing changed | none | 15 s | 2.8 to 3.2 s (2026-12-23) |
| `sws validate`: a calculation of every entry | none | 300 ms | 70 to 85 ms, once 150 ms (2026-12-23) |

The limits themselves are in `crates/sws-core/benches/scale.rs`. A **target** is what the author should get on their own computer. A **limit** only finds regressions: it is well above what was measured, because CI machines differ and the same code varies by half from run to run. That is why the limit for search is above its target. The slowest search is at its target already (KI-032).

Copying to files runs in the background and holds nothing up. Most of the first time is waiting until each file is really on the disk: without that, a power cut leaves files that look as if the author had changed them. The time with nothing changed is a third reading the files, a quarter reading the relationships, and a third writing the texts in memory.

The chart of ties itself, with 500 entries and 1,199 lines: the layout is tested to take under 50 ms, and drawing it again after a turn of the wheel took 5 to 11 ms, once 45 ms (2026-12-23, in a browser with made-up ties, not in the built app).

**When the check fails:** run it again. If it fails again, compare with the last run on `main` and find what got slower. Raise a limit only for a reason that is written here.

Raised so far: "Move 100 entries and undo it" from 100 to 300 ms (2026-12-23). It is the only one that saves, twice, and each save waits for the disk: 8 ms on CI's Linux machine, 155 ms on its Windows one, 14 ms here. The generated universe is now also written out fully before anything is measured.

**Shown to work:** with the indexes `rel_target_idx` and `assertion_entity_idx` taken out, the values in a year took 67 ms and the neighbourhoods 10 and 117 ms, and the run failed.
