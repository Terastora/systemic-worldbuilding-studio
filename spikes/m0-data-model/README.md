# M0 spike: provisional data model (throwaway)

**Purpose:** run the provisional data model ([docs/architecture/data-model.md](../../docs/architecture/data-model.md)) against real SQLite instead of only describing it. This is feasibility evidence, not application code. It will be deleted or archived once the M1 Rust storage layer replaces it.

**Revision 2** (with a follow-up after re-verification) replaces the first version after the independent reviews ([review log](../../docs/m0/review-log.md)). The reviewers found wrong results in the first version's timeline-overlay, as-of and lifespan queries, an undefined identity model for entities in alternate timelines, and incomplete revision/search triggers. Their failing cases are now regression tests.

**Run:**

```
python -m unittest discover -s spikes/m0-data-model -v
```

Python 3.9+ standard library only (`sqlite3` with JSON1 and FTS5). CI runs it on Ubuntu and Windows with Python 3.12.

## What it verifies (by automated test)

| # | Claim | Test |
|---|-------|------|
| 1 | New entity categories need no DDL; JSON fields are queryable and can be indexed with expression indexes | `test_custom_type_without_ddl_and_indexed_json_field` |
| 2 | Renames never break references; a `reference` row alone (from any source kind, e.g. a map feature) blocks a hard delete | `test_rename_keeps_references_and_reference_alone_restricts_delete` |
| 3 | Inserts, real updates and deletes are logged with full row state; no-op updates are not; a hard-deleted entity's versions, identity row, aliases and assertions are in the log (tags are not); cascaded deletes are logged | `test_revision_log_and_reconstruction_after_hard_delete` |
| 4 | Full-text search stays in sync with names, bodies and alias insert/update/delete, with diacritics folding | `test_full_text_search_sync` |
| 5 | As-of queries with uncertain dates give *definite* and *possible* answers; inverted bounds are rejected | `test_as_of_queries_with_uncertain_dates` |
| 6 | *Definite* is always a subset of *possible* (randomised, includes unbounded bounds) | `test_definite_is_subset_of_possible_randomised` |
| 7 | Relationship overlays in alternate timelines resolve by lineage, including nested timelines, tombstones and the reviewers' failure cases (a), (b), (e); canon rows are never modified | `test_alternate_timeline_overlay` |
| 8 | Timelines cannot lack a divergence point, parent themselves, or be re-parented (so no cycles) | `test_timeline_integrity` |
| 9 | Entities keep one identity across timelines; per-timeline renames, lifespans, tombstones and timeline-only entities resolve correctly; relationships resolve to each timeline's entity version | `test_entity_overlays_keep_identity` |
| 10 | Time-varying attribute values overlay per timeline, with fallback to the timeless default | `test_assertion_overlays` |
| 11 | In-world claims (perspectives) on relationships and entities are never treated as objective fact | `test_perspective_claims_are_not_objective` |
| 12 | Indirect relationships: bounded, cycle-safe traversal, both as recursive SQL and as breadth-first lookups from code | `test_transitive_prerequisites` |
| 13 | Lifespan continuity: start before birth, start after death, continuing after death, unknown/one-sided bounds, source and target, per timeline, skipping tombstones and non-fact statuses; errors vs warnings | `test_lifespan_continuity_severity` |
| 13a | A relationship is visible in a timeline only if both participants exist there; otherwise a structural error is reported (tombstoned participant, participant born after the divergence) | `test_relationships_need_visible_participants` |
| 13b | A blank end on a must-exist relationship type means "ends with the participant" and is not a false error (interim rule; full end anchors are M3) | `test_blank_end_is_not_a_false_lifespan_error` |
| 14 | Canon statuses are data (users can add statuses that count as facts); drafts are excluded from fact queries; archiving does not overwrite status | `test_canon_status_is_data_and_archive_is_separate` |
| 15 | Target scale (10k entities, 100k relationships, 2k alternate-timeline overrides incl. tombstones, 50k time-varying values) stays interactive | `ScaleSmokeTest` |

## Timings (2026-12-21, Windows 11, in-memory database)

| Query at target scale | SQLite 3.35.5 (Py 3.9) | SQLite 3.39.4 (Py 3.10) |
|---|---|---|
| One entity's relationships as of a date, canon | 0.6 ms | 0.6 ms |
| Same, alternate timeline (with overrides) | 0.1 ms | 0.1 ms |
| 2-hop neighbourhood, recursive CTE | 0.3 ms | **11.8 ms** |
| 2-hop neighbourhood, breadth-first from code | 0.1 ms | 0.2 ms |
| 5-hop neighbourhood (≈ the whole graph), CTE / breadth-first | 78 / 44 ms | 100 / 41 ms |
| Full-text search | 0.1 ms | 0.1 ms |
| Attribute value as of a date, alternate timeline | 0.3 ms | 0.3 ms |
| Whole-world relationship snapshot, alternate timeline (incl. participant visibility) | 37 ms | 35 ms |

Not measured: file-backed WAL databases, SQLite 3.55 (the version production would bundle), other operating systems, concurrent access. CI prints the SQLite version it uses with every run.

## Findings that changed the design

1. **Planner regression after `ANALYZE` (SQLite 3.35).** With a non-covering index, traversal switched to a per-query *automatic* index: ~800 ms instead of 0.2 ms. Fixed with covering indexes. This was observed during development; the committed code no longer reproduces it.
2. **Unindexed override lookups.** The first overlay query took 30 s at target scale until override lookups were indexed. Also observed during development, not reproducible from committed code. In revision 2, overlay resolution looks up `(lineage_id, timeline_id)` through a UNIQUE index.
3. **Recursive-CTE traversal cost depends on the SQLite version.** SQLite 3.39 builds a Bloom filter over the whole relationship table on every traversal (6–12 ms at 100k rows, growing with table size), whatever the query shape (three forms tried). Breadth-first traversal from code, with one indexed lookup per frontier node, stays at 0.1–0.2 ms on both versions. **Consequence:** the production core does graph traversal in Rust over indexed point lookups. Recursive SQL is kept for small bounded queries only.
4. **Path-based cycle detection grows exponentially** (5 hops took 73 ms and kept growing in the first version). Revision 2 de-duplicates `(node, depth)` pairs, so cost is bounded by nodes × depth.
5. **NULL date bounds were ambiguous** (unbounded vs unknown) and produced definite results missing from the possible results. Revision 2 forbids NULL bounds: unbounded uses the int64 extremes, unknown is a wide interval.
6. **Entity identity across timelines** needed an explicit model. Revision 2 separates the permanent identity (`entity`) from per-timeline state (`entity_version`); relationships and assertions carry a `lineage_id`.

## Not covered

Calendars and date conversion, storage of the author's entered date form, end anchors ("ends with participant") in as-of queries, timeline filtering of search results, schema evolution and migration, map geometry, scenario stores, file-backed/WAL behaviour, concurrent access, relationship/assertion update triggers (insert and delete only), graph traversal restricted to one timeline's resolved edges, and anything UI. These are M1–M3 work items with their own acceptance criteria.
