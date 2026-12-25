# Provisional Data Model

**Status:** Provisional (M0, revision 2 after independent review). Executable form: [spikes/m0-data-model/schema.sql](../../spikes/m0-data-model/schema.sql), exercised by [the spike tests](../../spikes/m0-data-model/README.md). The production schema is written as versioned migrations in M1 and may differ in detail.

Decisions: [ADR-0004](../adr/0004-entity-model.md), [ADR-0005](../adr/0005-relationships.md), [ADR-0006](../adr/0006-temporal-model.md), [ADR-0007](../adr/0007-canon-timelines-perspectives.md).

## Storage layout

```
MyUniverse/                    one folder per universe (self-contained, movable)
├── universe.sqlite            canonical data (this model)
├── assets/ab/abcd…ef.png      attachments, content-addressed by SHA-256
├── backups/                   automatic backups, and those made by hand unless put elsewhere
├── Entries/                   canon entries as Markdown files: a copy for reading, never read back
└── scenarios/<id>.sqlite      Simulation Laboratory stores (M7+), never canon
```

Universes are isolated by construction: separate folders, separate databases. **Duplicating** a universe copies the folder and assigns a new universe id. Entity ids stay as they are, because they only need to be unique within one universe, and keeping them preserves every reference. A **cross-universe connection** (planned, unscheduled) is an explicit `external_link` record holding the other universe's id and entity id. It is never a shared table, and the link is shown as unresolved when the other universe is not available.

## Core concepts

### Identity vs version (alternate timelines)
- **`entity`** is the permanent identity: id, type, home timeline, lifecycle (`archived_at`, `superseded_by`). **Every reference in the system points to `entity.id`**, in every timeline.
- **`entity_version`** holds the entity's state (name, text, attributes, lifespan, canon status, perspective) **within one timeline**. Canon has one row. An alternate timeline that changes the entity adds its own row (copy-on-write). A tombstone row means "does not exist in this timeline".
- **Relationships and assertions** use the same pattern within one table: a `lineage_id` (logical id) plus one row per timeline version, unique on `(lineage_id, timeline_id)`.

**Resolution rule** (one function in the query layer, applied to all three):
1. Walk the timeline chain upward from the requested timeline.
2. Each logical record resolves to its row in the **nearest** timeline that has one.
3. A tombstone hides the record.
4. A row inherited from an ancestor is visible only if it **may have started before the divergence point** (`start_lo < cutoff`; the cutoff is the smallest divergence point on the way down). A row whose dates are damaged has no time to compare and is not visible.
5. Inherited facts keep their recorded end dates until the author overrides them in the branch. A validation rule (info severity) can list inherited facts that extend past the divergence point, for review.
6. If the nearest version starts after a child timeline's divergence, it has not happened yet when that child branches off. The record is then not visible in the child, and older ancestor versions do not reappear.

7. A relationship is visible only if **both participants exist** in the timeline. If a resolved relationship points at a participant that is tombstoned or not inherited (for example someone born after the divergence point), the relationship is hidden and validation reports a structural error for the author to resolve.

All seven behaviours are verified by spike tests, including nested timelines and the reviewers' edge cases.

### End anchors ("ended when the person died")
Independent intervals cannot say that a reign ended *at* the ruler's death. As a result, a dead ruler with a blank reign end would appear to rule forever, and an uncertain death would raise warnings against an equally uncertain end. **Design (M3):** relationships get an `end_anchor` (`none` / `source` / `target`). For relationship types whose participants must exist, a blank end defaults to the participant. The effective end used by as-of queries and validation is `min(recorded end, anchored participant's end)`, and anchored ends are never compared against that participant's lifespan. **In the spike:** only the validation half is approximated (a blank end is not compared, test #13b); as-of queries still treat a blank end as unbounded (KI-010).

### Time
- Internal time: signed int64 **tick** = 1 second on the universe's own timeline.
- Every date bound is an **interval** `[lo, hi]` stored in two NOT NULL columns. `-2^63` = unbounded past, `2^63-1` = unbounded future. "Unknown" is a wide interval (for example birth `[-2^63, death]`). NULL never carries meaning, and `CHECK (lo <= hi)` holds everywhere.
- *Definite* at T: `from_hi ≤ T < to_lo`. *Possible* at T: `from_lo ≤ T < to_hi`. Definite always implies possible (randomised test).
- **The author's entered form is kept** (column `dates_meta`, JSON, on each fact table):
  - shape: `{"from": {"calendar": "<id>", "entered": "c. 1204 AE"}, "to": {...}}`. An end also has `lo` and `hi` where the columns can't hold what it says: a start after the end, whose columns keep the last dates that made sense, or a start that could be later than the end. How exact a date is follows from its words and bounds.
  - Only the core reads the words (`dates.rs`, `calendar.rs`), once, when they are typed. A bound that comes back from a page is ignored, since JavaScript rounds beyond 2^53. A date whose bounds differ from what its words mean now is a **kept date**; years typed before version 14 are ones: they stay their first day, while a new "year 412" is all of it.
  - Ticks are authoritative for queries. If a calendar definition is edited, the application lists every date whose entered form would now map to different ticks. The author chooses per batch: keep the ticks (the displayed date changes) or keep the entered form (the ticks are recomputed). Nothing is reinterpreted silently.
- **Calendars** are rows of the table `calendar`, each with its whole definition as JSON; `universe_meta.default_calendar` names the main one. Every universe starts with one, "Plain count" (id `plain`): years and days, no months, the year length set at creation. Others can't be made in the app yet (#25).
- **Known limitation:** one linear timeline per universe. Time travel, realms where time runs differently and cyclic time cannot be modelled as physics; they can be represented through alternate timelines, perspectives and calendars (decision D18).

### Canon, perspective, provenance, lifecycle
| Column | Meaning |
|---|---|
| `canon_status` | FK to the `canon_status` table. Built-in statuses: draft, proposed, canon, disputed, non_canon, superseded. Statuses are data: they can be relabelled and users can add new ones. `counts_as_fact` decides which statuses as-of views and validation treat as facts (default: canon only). |
| `timeline_id` | Which timeline the version row belongs to |
| `perspective_id` | NULL = objective fact; else the in-world source entity claiming it (rumours, propaganda, histories) |
| `source_ref` | Where it comes from, in the author's words: the source of a relationship; on an entry its sources, one to a line. Provenance written by the app (`import://<batch>`, `scenario://<id>/…`) needs a column of its own |
| `entity.archived_at` | Lifecycle "archived". Separate from canon status so that archiving keeps the prior status |
| `entity.superseded_by` | What replaces a superseded entity |

## Entity-relationship diagram

```mermaid
erDiagram
    ENTITY_TYPE ||--o{ ENTITY : "instantiates"
    ENTITY_TYPE |o--o{ ENTITY_TYPE : "inherits from"
    ENTITY ||--|{ ENTITY_VERSION : "state per timeline"
    TIMELINE ||--o{ ENTITY_VERSION : "contains"
    TIMELINE |o--o{ TIMELINE : "branches from"
    CANON_STATUS ||--o{ ENTITY_VERSION : "status"
    ENTITY ||--o{ ENTITY_ALIAS : "has"
    ENTITY ||--o{ ENTITY_TAG : "tagged"
    ENTITY ||--o| ENTITY_FOLDER : "filed in"
    FOLDER ||--o{ ENTITY_FOLDER : "holds"
    FOLDER |o--o{ FOLDER : "is in"
    ENTITY ||--o{ ATTACHMENT : "has"
    ASSET ||--o{ ATTACHMENT : "is shown as"
    ASSET ||--o{ PICTURE : "is shown as"
    TAG ||--o{ ENTITY_TAG : "applies"
    RELATIONSHIP_TYPE ||--o{ RELATIONSHIP : "types"
    ENTITY ||--o{ RELATIONSHIP : "source / target"
    ENTITY |o--o{ RELATIONSHIP : "perspective (claims)"
    TIMELINE ||--o{ RELATIONSHIP : "version rows"
    ENTITY ||--o{ ASSERTION : "time-varying values"
    TIMELINE ||--o{ ASSERTION : "version rows"
    ENTITY ||--o{ REFERENCE : "is referenced by"
    CALENDAR ||--o{ ERA : "defines"
    MAP ||--o{ MAP_LAYER : "has"
    MAP_LAYER ||--o{ MAP_FEATURE : "has"
    MAP_FEATURE }o--|| ENTITY : "depicts"
    MAP_FEATURE |o--o| MAP : "drills down to"
    DOCUMENT ||--o{ DOCUMENT_NODE : "chapters/scenes"
    RULE }o--o{ ENTITY_TYPE : "scoped to"
    VALIDATION_ISSUE }o--|| TIMELINE : "found in"
```

`REFERENCE` sources are polymorphic (`source_kind` + `source_id`: entity versions, assertions, map features, documents), so they are not drawn as FK edges.

## Tables

### Core (in the spike; production: migration `0002_core_schema.sql`, issue #6)
- **`universe_meta`**: format version, universe id, name, default calendar, app versions.
- **`canon_status`**: key, label, `counts_as_fact`, `builtin`.
- **`timeline`**: `kind` (canon/alternate), `parent_id`, `diverges_at`. Alternates must have a divergence point; parent and divergence are immutable, so cycles cannot form.
- **`entity_type`**: `schema_json` (field definitions), `schema_version`, `parent_type_id` (inheritance), `builtin` (shipped template, still editable). A field of the kind `relationships` has `from` (`kind`, `inverse`: which relationships it shows) and stores nothing on an entry. One of the kind `sides` (at most one in a type and its parents) has `parts`, the lines of the columns: `id`, `label`, and `from` with `by_dates`, or no `from` for a line written by hand.
- **`entity`**: permanent identity (see above).
- **`entity_version`**: per-timeline state: name, summary, `body_md`, `attributes` (JSON, timeless/default values), `schema_version`, `canon_status`, existence interval, `perspective_id`, `source_ref`, `tombstone`, `box_caption` (Markdown: the line under the pictures of the fact box, per timeline like the summary), `author_notes` (plain text for the author alone; anything made for readers lists the columns it takes and never takes this one, as `Entries/` does, while backups and the whole-universe export have it). On an entry `source_ref` holds its sources as the author typed them, one to a line, so an importer that wants to keep where a record came from needs a column of its own.
  The chronology of an entry (`chronology.rs`) is not stored: the core reads the dates of the entry, its date fields and its relationships in one timeline and gives them as an ordered list of words. It stands on the stored bounds, not on the words.
  The value of a `sides` field is a list of two to four `{"name", "of": [relationship ids], "text": {part id: words}}`: who takes part is always a relationship, and the entry only says on which side. An id that leads nowhere here (removed, or only in another timeline) is kept and not shown, so that undo restores the side too; a value of any other shape is shown as it is and never changed by opening.
- **`entity_alias`**, **`tag`**, **`entity_tag`**: per identity.
- **`folder`**, **`entity_folder`**: the author's folders (`parent_id` is the folder one is in) and the one folder an entry is in, per identity like tags; no row means none. That a folder isn't inside itself is a service rule in `folders.rs`.
- **`asset`**: a stored file: SHA-256, extension (`png`, `jpg`, `webp`, `gif`, or `bin` for anything that is no picture), the name it was first stored with, size, width and height (0 for `bin`, at most 3840 a side: larger pictures are stored shrunk). The file is `assets/<first two digits>/<sha256>.<ext>`, once however often it is used.
- **`picture`**: the picture of the universe, a type or an entry (`owner`: `universe`, `type:<id>`, `entry:<id>`), and the background of its page (the same with `background:` before it). A background without a file (`sha256` NULL) is the drawn map, chosen on purpose. An entry's page shows its own background, else that of its type or the nearest parent type that has one, else the entry's picture, else the drawn map; the page of a type or the universe shows its background, else its picture. `framing` (JSON): how the author placed it, `[x, y, size]` for `card`, `round`, `box` (the fact box) and `header` (the top of a page); `all` stands for the first three where they are missing, never for `header`. The point at the share `x`, `y` (0 to 1) of the picture stands at the same share of the frame, so 0 is flush left or top and 1 right or bottom, for a picture larger or smaller than its frame; `size` (0.05 to 4) is in times the one that just fills the frame. `{}`: the usual look. A damaged value counts as `{}`. Cleared when another picture is chosen.
- **`attachment`**: the pictures and files of an entry, per identity like tags: `name` as added, `caption`, `position` (order; gaps are allowed), `framing` as for `picture`, `in_box` (shown in the fact box, at most six per entry; with none, the box shows the entry's `picture`). The same file is on an entry once. A file that no `picture` or `attachment` row points at is unused: it is listed, and deleted only when the author chooses it.
- **`saved_query`**: saved views, by `kind`; only `graph` so far (the chart of ties), which the app checks and not the table: `name` and `body` (JSON: `depth`, `kinds` or null for all, `archived`, `unsure`). A kind of relationship named there may be gone and then matches nothing. Smart lists and map layer filters are planned as further kinds.
- **`relationship_type`**: `name`, labels, `wording` (JSON: other words for the past and by a field of the entry), `max_sources`/`max_targets` (how many at one moment; NULL is any number), `directed`, `acyclic`, `source_must_exist`/`target_must_exist` (used by continuity), `allowed_source_types`/`allowed_target_types` (JSON lists of type ids; enforcement is a service rule in `relationships.rs`), `metadata_schema_json`.
- **`relationship`**: `lineage_id`, `timeline_id`, type, source, target, valid interval, strength, canon status, `status` (a short remark), `notes`, perspective, provenance, metadata, tombstone.
- **`assertion`**: time-varying attribute value: `lineage_id`, `timeline_id`, `entity_id`, `field_key`, `value` (JSON), valid interval, status, perspective, provenance, tombstone.
- **`reference`**: `source_kind`, `source_id`, `target_id` (real FK, RESTRICT), `kind` (body_link/field/geometry/mention), `field_key` (empty for a link in the caption of the fact box). Gives backlinks and blocks hard deletion of referenced entities, whatever the source kind.
- **`revision`**: append-only; `op` (insert/update/delete) and the full row `state` (after insert/update, before delete). No-op updates are not logged. The spike writes the triggers by hand for entity versions (all three operations) and for relationships/assertions (insert and delete). Production generates them for every table. Older rows can be deleted by the universe's `history_days` setting; each record's last row from before the limit stays, and a row of kind `revision` says where the log was cut (`before`).
- **`entity_fts`**: FTS5; rowid = `entity_version.vid`, kept in sync for versions and aliases. Link addresses (`swu://…`) are left out.
- **`validation_issue`**: fingerprint (rule + subjects + timeline), severity, status (open/acknowledged/overridden/resolved), note.

### Planned (designed, not in the spike)
- **`calendar`**, **`era`**: data-defined calendars (units, months, cycle-based leap rules, epochs, display formats); label-only calendars allowed.
- **`unit_kind`**, **`unit`**: universe-defined measurement units with conversion factors to a base unit per kind (length, mass, area, currency, or custom kinds). Measurement fields store `{"value": 12.5, "unit": "<unit key>"}`.
- **`document`**, **`document_node`**: Narrative Studio. Documents (manuscript, journal, report, historical account, biography…) contain an ordered tree of nodes (part/chapter/scene/section) with Markdown bodies. Optional in-world `perspective_id`, optional in-world date. Mentions go to `reference` (`source_kind = 'document'`). Documents get revision history and drafts as named snapshots.
- **`map`**, **`map_layer`**, **`map_feature`**: base image/tiles and a pixel coordinate space. Features hold GeoJSON geometry, a **mandatory entity id**, a valid interval, a timeline (lineage pattern) and an optional `child_map_id`.
- **`rule`**: scope, CEL condition, constraint severity or effects, enabled flag, version.
- **Language/naming**: phoneme inventories, syllable patterns, affix rules and naming conventions. M4 decides between tables and JSON documents on language entities.
- **`import_session`**, **`import_item`**: staged imports awaiting approval.
- **`package`**: installed content packages (id, version, origin). Keys from packages are namespaced (`<package>/<key>`), so collisions with local types are resolved explicitly at import (map to existing, rename, or skip).
- **`external_link`**: cross-universe references (see above).

## Type schema (JSON stored in `entity_type.schema_json`)

```json
{
  "fields": [
    {"key": "population", "label": "Population", "type": "number", "min": 0, "indexed": true,
     "temporal": true},
    {"key": "government", "type": "reference", "target_types": ["<type id>"]},
    {"key": "languages", "type": "reference_list", "target_types": ["<type id>"]},
    {"key": "area", "type": "measurement", "unit_kind": "area"},
    {"key": "founded", "type": "date", "group": "History"},
    {"key": "polity_form", "type": "enum",
     "values": ["empire", "federation", "city_state", "tribal", "nomadic", "corporate", "stateless"],
     "allow_custom": true},
    {"key": "age", "kind": "calculated", "calculation": {"expression": "years(entry._from, entry._to)"}}
  ],
  "validation": [
    {"expression": "!has(entity.population) || entity.population >= 0", "severity": "error"}
  ]
}
```

- `temporal: true` allows dated `assertion` rows for the field.
- `date` fields store the same interval-plus-entered-form structure as fact columns: `{"from": {"calendar": "…", "entered": "…", "lo": …, "hi": …}, "to": {…}}`, without `lo` and `hi` if the words weren't understood.
- **Calculated fields** (implemented, #23: `calculated.rs`, the language in `expression.rs`) are evaluated against the *resolved* state, so in an alternate timeline (and later in an as-of view) they use that view's values. Results are never stored: only `calculation` is, with `expression` and, for the editor, `chosen` (`recipe` and `blanks`, the ready-made sentence it was made with; it counts only while it still gives exactly the text of `expression`). An expression sees the entry's own name, dates and fields, other calculated fields of the type and its parents, and one link further the name, dates and plain fields of linked entries. After every change to types all calculations are checked in the same transaction, and one that breaks undoes the change; one that was already broken (an import) doesn't stand in the way. Aggregates over relationships (count, sum over a relationship type) are planned as built-in functions implemented by the core, not by CEL graph access (M3).

## Schema evolution

**Database format (implemented, #6).** The per-universe database carries `universe_meta.schema_version`. Migrations are numbered SQL files embedded in `sws-core`, forward-only, one transaction per step. Opening an older universe first copies it to `backups/pre-migration-v<old>-<UTC time>.sqlite` (`VACUUM INTO`); a newer version is refused untouched. Version 2 adds the core tables above plus `dates_meta` (the author's entered date form) on `entity_version`, `relationship` and `assertion`. Version 6 (#21) adds the name, wording and limits of kinds of relationship, `status` and `notes` of relationships, and indexes for their history. Version 7 adds the folders. Version 8 adds the attachments (#24). Version 9 adds the saved views (#22). Version 10 changes no table: types can have calculated fields (#23), and an older app has to say that it needs an update instead of calling such a type damaged. Version 13 is only a number too. Version 14 adds the calendars and turns every stored date from days into seconds, in the history as well (#25, `seconds.rs`; an import of a format before 10 goes through the same step). Timeline resolution lives in one function (`sws-core` `resolve`), and query-plan tests at 10k entities / 100k relationships fail on any full scan, any sweep through a timeline index, or any AUTOMATIC index on a stored table; the in-query timeline chain (a few rows) may use one, and the whole-timeline listing may scan its own table because its answer is that table, and so may listing a kind that every relationship has.

**Type schemas.** Type schemas are versioned. Each `entity_version` records the `schema_version` it satisfies. A schema change is a **declarative migration** (add, rename or remove a field; change its type with a conversion; split or merge enum values; move a field to a parent or child type). It is previewed with counts and samples, applied in one transaction after an automatic backup, and recorded in the revision log.

A field rename or removal must update **everything keyed by field key**:
- `entity_version.attributes` of the type and of every child type that inherits the field
- `assertion.field_key` rows
- expression indexes on the field
- CEL expressions in calculated fields (implemented, `write_schema`), validation rules and simulation rules
- saved queries and map layer filters
- reference rows with that `field_key`
- type schemas of child types

Expressions that cannot be rewritten automatically are listed for the author before the migration is applied. With inheritance, a parent schema change bumps the parent's version, and child types record the parent version they were last reconciled with.

## Deletion semantics

- Default "delete" in the UI = archive (`entity.archived_at`), which is reversible and keeps the canon status.
- Hard delete is refused while any `reference` or relationship points at the entity (verified by test). The UI lists the referrers and offers to remove them first. Versions, aliases, tags and assertions cascade.
- Every deleted version row, the identity row, aliases and cascaded assertions leave their full state in the revision log (verified by test). Tags are not logged in the spike; production logs every table. A hard delete can therefore be reconstructed until the log is pruned. Restoring an entry's earlier state is built (#10); bringing back a permanently deleted entry is still a design intent.
