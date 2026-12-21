# M0 spike: provisional data model (throwaway)

**Purpose:** execute the provisional data model ([docs/architecture/data-model.md](../../docs/architecture/data-model.md)) against real SQLite, instead of only describing it. This is feasibility evidence, not application code. It will be deleted or archived once the M1 Rust storage layer replaces it.

**Run:**

```
python -m unittest discover -s spikes/m0-data-model -v
```

Python 3.9+ standard library only (needs `sqlite3` built with JSON1 and FTS5, which is the default on current Windows, macOS and Linux builds). CI runs it on Ubuntu and Windows.

## What it demonstrates

| # | Claim | Test |
|---|-------|------|
| 1 | New entity categories need no DDL; JSON fields are queryable and can be indexed with expression indexes | `test_custom_type_without_ddl_and_indexed_json_field` |
| 2 | Renames never break references; a referenced entity cannot be silently deleted | `test_rename_keeps_references_and_delete_is_restricted` |
| 3 | Every update leaves a revision record (transaction time) | `test_revision_log` |
| 4 | Full-text search covers names, aliases (diacritics-folded) and body text, and stays in sync | `test_full_text_search` |
| 5 | Historical "as of" queries with uncertain dates give *definite* and *possible* answers | `test_as_of_queries_with_uncertain_dates` |
| 6 | Alternate timelines are copy-on-write overlays (incl. nested + tombstones); canon rows are untouched | `test_alternate_timeline_overlay` |
| 7 | In-world claims (perspectives) are never treated as objective fact | `test_perspective_claims_are_not_objective` |
| 8 | Indirect relationships: bounded, cycle-safe traversal | `test_transitive_prerequisites` |
| 9 | Continuity checks distinguish definite errors from potential inconsistencies | `test_lifespan_continuity_severity` |
| 10 | Target scale (10k entities, 100k relationships, 50k time-varying values) stays interactive | `ScaleSmokeTest` |

## Measured (2026-12-21, Windows 11, Python 3.9.5, SQLite 3.35.5, in-memory DB)

| Query at target scale | Time |
|---|---|
| One entity's relationships as of a date | 0.1 ms |
| 2-hop neighbourhood of one entity | 0.3 ms |
| Full-text search | 0.2 ms |
| Attribute value as of a date | 0.1 ms |
| Whole-world relationship snapshot in an alternate timeline | 13 ms |

In-memory timings understate disk I/O; WAL-mode file databases are expected to be within a small factor for warm caches. This was **not measured** in M0.

## Findings that changed the design

1. **Planner regression after `ANALYZE`.** With a non-covering `(source_id, type_id)` index, SQLite 3.35 switched to building an *automatic* index on every traversal query once statistics existed: 0.2 ms became ~800 ms. Covering indexes fixed it. Consequence: the production storage layer keeps query-plan assertions (`EXPLAIN QUERY PLAN` must not contain `AUTOMATIC` or full scans of large tables) in its test suite.
2. **Unindexed override lookups.** The timeline-overlay query took 30 s at target scale until `overrides_id` got a partial index (13 ms after). Consequence: every self-reference column used in overlay resolution must be indexed; covered by the same plan assertions.

## Not covered

Calendars and date conversion, schema evolution/migration, map geometry, scenario stores, file-backed/WAL behaviour, concurrent access, and anything UI. These are M1–M3 work items with their own acceptance criteria.
