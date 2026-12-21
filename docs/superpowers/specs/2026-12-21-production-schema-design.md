# Production schema v2 (issue #6): design

**Status:** approved by the owner 2026-12-21.

## Intent
Turn the M0 provisional data model ([data-model.md](../../architecture/data-model.md), [spike](../../../spikes/m0-data-model/README.md)) into the real per-universe schema. Later issues build their services on it: entity types #8, entities #9, history #10, search #11.

## Decisions
- **Migrations:** numbered SQL files embedded in `sws-core` (`migrations/NNNN_*.sql`), forward-only. `universe_meta.schema_version` records the applied version.
  - On open, an older universe is copied to `backups/pre-migration-v<from>-<UTC time>.sqlite` with `VACUUM INTO`, then upgraded. Each migration step runs in one transaction.
  - A newer version is refused (as today).
  - Create applies every migration; no backup is needed for a new universe.
- **Schema v2** is the spike's core tables, kept as designed:
  - canon_status, timeline, entity_type, entity, entity_version, entity_alias, tag, entity_tag
  - relationship_type, relationship, assertion, reference, revision, entity_fts, validation_issue
  - plus `dates_meta` (JSON, default `{}`) on entity_version, relationship and assertion, for the author's entered date form.
- **Not in v2:** calendars, maps, documents, rules, assets. They arrive in their milestones as new migrations.
- **Revision history:** insert, update (only when something changed) and delete triggers on every author-data table, recording the full row.
  - The trigger SQL is generated once by a script and committed as static SQL, so a migration never changes after release.
  - A test fails if any table lacks its three triggers. Excluded: `revision` itself and the FTS tables.
- **Timeline resolution:** one function in `sws-core` (`resolve`) builds the resolution query for entity versions, relationships and assertions. It follows the seven rules in data-model.md.
  - Relationships also require both participants to resolve.
  - Tested with every reviewer case from the M0 review log, plus a property-based test that compares it with a direct in-memory model on random timeline trees.
- **Query-plan guards:** a generated universe (10,000 entities, 100,000 relationships, overrides and tombstones in an alternate timeline). Tests assert that the plans of the core queries contain no `AUTOMATIC` index on a stored table, no full `SCAN` and no sweep through a timeline index of the large tables. Exempt: the in-query timeline chain (a few rows, reserved `chain_*` aliases) and the whole-timeline listing, whose answer is the whole table.

## Non-goals
- A user interface.
- Downgrades: restore the backup instead.
- Lifespan or continuity validation, which is M3.

## Left to the builder
- Exact module layout.
- Fixture generator details.
- Which "core queries" beyond the obvious ones (point lookup, whole timeline, relationships by source and by target, assertions by entity and field, backlinks, history of a record, full-text search).
