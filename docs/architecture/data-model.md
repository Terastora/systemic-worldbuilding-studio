# Provisional Data Model

**Status:** Provisional (M0). Executable form: [spikes/m0-data-model/schema.sql](../../spikes/m0-data-model/schema.sql), exercised by [the spike tests](../../spikes/m0-data-model/README.md). The production schema is written as versioned migrations in M1 and may differ in detail.

Decisions: [ADR-0004](../adr/0004-entity-model.md), [ADR-0005](../adr/0005-relationships.md), [ADR-0006](../adr/0006-temporal-model.md), [ADR-0007](../adr/0007-canon-timelines-perspectives.md).

## Storage layout

```
MyUniverse/                    one folder per universe (self-contained, movable)
├── universe.sqlite            canonical data (this model)
├── assets/ab/abcd…ef.png      attachments, content-addressed by SHA-256
└── scenarios/<id>.sqlite      Simulation Laboratory stores (M7+), never canon
```

Universes are isolated by construction: separate folders, separate databases. A cross-universe connection, if the author creates one, is an explicit link record holding the other universe's id. It is never a shared table.

## Conventions shared by all fact tables

| Column(s) | Meaning |
|---|---|
| `id` | UUIDv7 string. Permanent, never reused, never derived from a name. |
| `canon_status` | `draft` · `proposed` · `canon` · `disputed` · `non_canon` · `archived` · `superseded` |
| `timeline_id` | `canon` or an alternate timeline (copy-on-write overlay) |
| `overrides_id`, `tombstone` | In an alternate timeline: replace, or hide, an inherited parent record |
| `perspective_id` | `NULL` = objective fact; else the in-world source entity that claims it |
| `*_lo`, `*_hi` | Uncertain date bounds in ticks (int64 seconds on the universe timeline). `NULL` = unbounded |
| `source_ref` | Provenance: manual, `import://<batch>`, `scenario://<id>/…`, citation |

## Entity-relationship diagram

```mermaid
erDiagram
    ENTITY_TYPE ||--o{ ENTITY : "instantiates"
    ENTITY_TYPE |o--o{ ENTITY_TYPE : "inherits from"
    ENTITY ||--o{ ENTITY_ALIAS : "has"
    ENTITY ||--o{ ENTITY_TAG : "tagged"
    TAG ||--o{ ENTITY_TAG : ""
    RELATIONSHIP_TYPE ||--o{ RELATIONSHIP : "types"
    ENTITY ||--o{ RELATIONSHIP : "source"
    ENTITY ||--o{ RELATIONSHIP : "target"
    ENTITY |o--o{ RELATIONSHIP : "perspective (claims)"
    ENTITY ||--o{ ASSERTION : "time-varying values"
    ENTITY ||--o{ REFERENCE : "links / reference fields"
    TIMELINE ||--o{ ENTITY : ""
    TIMELINE ||--o{ RELATIONSHIP : ""
    TIMELINE ||--o{ ASSERTION : ""
    TIMELINE |o--o{ TIMELINE : "branches from"
    CALENDAR ||--o{ ERA : "defines"
    MAP ||--o{ MAP_LAYER : ""
    MAP_LAYER ||--o{ MAP_FEATURE : ""
    MAP_FEATURE }o--|| ENTITY : "depicts"
    MAP_FEATURE |o--o| MAP : "drills down to"
    DOCUMENT ||--o{ REFERENCE : "mentions"
    ASSET ||--o{ ENTITY : "attached via fields"
    RULE }o--o{ ENTITY_TYPE : "scoped to"
    VALIDATION_ISSUE }o--o{ ENTITY : "concerns"
```

## Tables

### Core (validated in the spike)

- **`universe_meta`**: key/value: format version, universe id, name, default calendar, created/app versions.
- **`entity_type`**: user-definable category. `schema_json` holds field definitions (see below), `schema_version`, optional `parent_type_id` (inheritance), `builtin` (shipped template, still editable).
- **`entity`**: `type_id`, `name`, `summary`, `body_md` (encyclopedia Markdown), `attributes` (JSON, timeless/default values), `schema_version`, existence interval (`exists_from_lo/hi`, `exists_to_lo/hi`), plus the shared columns.
- **`entity_alias`**: alternative names (other languages, epithets) used by search and link autocomplete.
- **`tag`**, **`entity_tag`**: free tagging.
- **`relationship_type`**: `key`, `forward_label`, `inverse_label`, `directed`, `acyclic`, allowed source/target types, `metadata_schema_json`.
- **`relationship`**: `type_id`, `source_id`, `target_id`, valid interval, `strength`, status, `metadata` (JSON), plus the shared columns.
- **`assertion`**: time-varying attribute value: `entity_id`, `field_key`, `value` (JSON), valid interval, plus the shared columns.
- **`reference`**: every id-based reference that is not a relationship (`body_link` from Markdown, `field` from reference-typed attributes). It has a real foreign key, so the database enforces integrity and backlinks are one indexed lookup.
- **`timeline`**: `kind` (`canon`/`alternate`), `parent_id`, `diverges_at` tick.
- **`revision`**: append-only log of prior states (real-world time), written by triggers/services.
- **`entity_fts`**: FTS5 index over name, aliases, summary, body.
- **`validation_issue`**: persisted findings keyed by a stable fingerprint; `status` `open`/`acknowledged`/`overridden`/`resolved` and an author note.

### Planned (designed, not in the spike)

- **`calendar`**, **`era`**: data-defined calendars (units, months, cycle-based leap rules, epochs, display formats); label-only calendars allowed.
- **`document`**, **`document_node`**: Narrative Studio manuscripts → chapters → scenes, journals, reports. Markdown bodies, links into `reference`, revision history, `perspective_id` for in-world documents.
- **`map`**, **`map_layer`**, **`map_feature`**: base image/tiles + pixel coordinate space; features hold GeoJSON geometry, **mandatory `entity_id`**, valid interval, timeline, optional `child_map_id`.
- **`asset`**: SHA-256, original filename, MIME type, size, dimensions.
- **`rule`**: scope, CEL condition, constraint severity or effects, enabled flag, version.
- **`saved_query`**: graph presets, smart lists, map layer filters.
- **`naming_profile`**, **`language`**-related tables: phoneme inventories, syllable patterns, affix rules, naming conventions per category (M4). These may live in JSON documents on language entities instead of tables; decided in M4.
- **`import_session`**, **`import_item`**: staged imports awaiting approval.

## Type schema (JSON stored in `entity_type.schema_json`)

```json
{
  "fields": [
    {"key": "population", "label": "Population", "type": "number", "min": 0, "indexed": true,
     "temporal": true},
    {"key": "government", "type": "reference", "target_types": ["government"]},
    {"key": "languages", "type": "reference_list", "target_types": ["language"]},
    {"key": "area", "type": "measurement", "unit_kind": "area", "default_unit": "km2"},
    {"key": "founded", "type": "date"},
    {"key": "polity_form", "type": "enum",
     "values": ["empire", "federation", "city_state", "tribal", "nomadic", "corporate", "stateless"],
     "allow_custom": true},
    {"key": "density", "type": "calculated", "expression": "entity.population / entity.area"}
  ],
  "validation": [
    {"expression": "!has(entity.population) || entity.population >= 0", "severity": "error"}
  ]
}
```

`temporal: true` means the field may have dated `assertion` rows, so the UI offers "values over time". Units are data (a universe can define its own units and conversions).

## Key queries (implemented in the spike)

- **Timeline visibility:** recursive walk up the timeline chain with a divergence cutoff, minus overridden/tombstoned records ([`VISIBLE_RELATIONSHIPS`](../../spikes/m0-data-model/test_data_model.py)).
- **As of T:** *definite* `from_hi ≤ T < to_lo`; *possible* `from_lo ≤ T < to_hi` (NULL bounds unbounded).
- **Attribute as of T:** latest definite assertion, else the timeless default.
- **Indirect relationships:** bounded, cycle-safe recursive CTE.
- **Lifespan continuity:** interval comparison giving `error` (certain) vs `warning` (possible).

## Deletion semantics

- Default "delete" in the UI = set `canon_status = archived` (reversible).
- Hard delete is refused by foreign keys while anything references the entity (measured). The UI lists the references and offers to remove them first. Aliases, tags and assertions cascade.
- Revisions of deleted records are kept, so a hard delete is recoverable from the revision log until it is pruned.
