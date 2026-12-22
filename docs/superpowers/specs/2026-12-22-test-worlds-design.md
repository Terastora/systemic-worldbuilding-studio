# Test worlds (#18)

**Goal:** the app must not assume one genre, so its tests run on seven small worlds that have little in common.

- **Form:** each world is an ordinary export folder, `crates/sws-core/tests/fixtures/worlds/<name>/universe.json`, exactly as the app writes it. Tests load it with `sws_core::import`, never with SQL.
- **What each one stresses:** see `crates/sws-core/tests/fixtures/worlds/README.md`.
- **Tests** (`crates/sws-core/tests/worlds.rs`), for every world: it matches the published format; it loads without damage and exports to the same bytes; every entry is listed, opens and is found by its name in every timeline that shows it; an entry can be added and changed. Only the contradictory world has problems, and exactly the ones listed. Each world is also held to what makes it different, so that they can't drift into one another.
- **Not shipped:** a test looks through everything the app and the core are built from for the worlds' names and folder, and a new universe is empty.
- **Changing one:** load it, change it in the app, export it, replace the file. Relationships and dated facts have no screens yet, so they are changed in the file.

## Alternatives

- Building the worlds in test code: shorter, but it doesn't show that a file made elsewhere can be read, and nobody could open them.
- One large mixed world: a wrong assumption about one genre hides behind the others.

## Not included

A world with pictures (the export tests have one). A calendar with months and hours, as the M0 proposal lists: calendars come in M3; the nomads' year of 364 days stands in for it.
