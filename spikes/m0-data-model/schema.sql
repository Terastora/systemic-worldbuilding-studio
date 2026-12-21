-- M0 feasibility spike: provisional per-universe schema (THROWAWAY), revision 2 (after independent review).
-- Validates the provisional data model in docs/architecture/data-model.md.
-- Not the production schema: production migrations are written in M1.
--
-- Conventions
--   * Logical ids are UUIDv7 strings (time-ordered, merge-safe); never reused, never derived from names.
--   * Identity vs version: `entity` is the permanent identity every reference points to; its state lives in
--     `entity_version`, one row per timeline that has its own version (copy-on-write).
--     Relationships and assertions use `lineage_id` (logical id) + one row per timeline version.
--   * Fictional time is an int64 tick (1 second on the universe timeline). Every date bound is an interval
--     [lo, hi]. Bounds are NOT NULL: -9223372036854775808 = unbounded past, 9223372036854775807 = unbounded
--     future. "Unknown" is written as a wide interval, so NULL never carries meaning.
--   * timeline_id: which timeline a version row belongs to ('canon' is the main timeline).
--   * perspective_id: NULL = objective world fact; otherwise the in-world source entity claiming it.

PRAGMA foreign_keys = ON;

CREATE TABLE universe_meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

-- Canon statuses are data: built-ins can be relabelled, users can add their own.
-- counts_as_fact decides which statuses as-of views and continuity validation treat as facts.
CREATE TABLE canon_status (
  key            TEXT PRIMARY KEY,
  label          TEXT NOT NULL,
  counts_as_fact INTEGER NOT NULL DEFAULT 0,
  builtin        INTEGER NOT NULL DEFAULT 0
);
INSERT INTO canon_status(key, label, counts_as_fact, builtin) VALUES
  ('draft', 'Draft', 0, 1), ('proposed', 'Proposed', 0, 1), ('canon', 'Canon', 1, 1),
  ('disputed', 'Disputed', 0, 1), ('non_canon', 'Non-canon', 0, 1), ('superseded', 'Superseded', 0, 1);
-- "Archived" is a lifecycle flag (entity.archived_at), not a status, so archiving keeps the prior status.
-- "Alternate timeline" is expressed by timeline membership (see ADR-0007).

CREATE TABLE timeline (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('canon', 'alternate')),
  parent_id   TEXT REFERENCES timeline(id) ON DELETE RESTRICT,
  diverges_at INTEGER,  -- tick; parent records that may have started before this are inherited
  CHECK ((kind = 'canon') = (parent_id IS NULL)),
  CHECK (kind = 'canon' OR diverges_at IS NOT NULL),
  CHECK (parent_id IS NULL OR parent_id <> id)
);
-- Parents must exist at insert (FK) and can never change, so timeline cycles cannot form.
CREATE TRIGGER timeline_parent_immutable BEFORE UPDATE OF parent_id, diverges_at ON timeline
WHEN OLD.parent_id IS NOT NEW.parent_id OR OLD.diverges_at IS NOT NEW.diverges_at
BEGIN SELECT RAISE(ABORT, 'timeline parent and divergence point are immutable'); END;
INSERT INTO timeline(id, name, kind) VALUES ('canon', 'Canon', 'canon');

-- User-definable entity categories. Fields live in schema_json (data, not DDL).
CREATE TABLE entity_type (
  id             TEXT PRIMARY KEY,
  key            TEXT NOT NULL UNIQUE,
  name           TEXT NOT NULL,
  parent_type_id TEXT REFERENCES entity_type(id) ON DELETE RESTRICT,  -- schema inheritance
  schema_json    TEXT NOT NULL CHECK (json_valid(schema_json)),
  schema_version INTEGER NOT NULL DEFAULT 1,
  builtin        INTEGER NOT NULL DEFAULT 0
);

-- Permanent identity. Every foreign key to an entity points here, in every timeline.
CREATE TABLE entity (
  id               TEXT PRIMARY KEY,
  type_id          TEXT NOT NULL REFERENCES entity_type(id) ON DELETE RESTRICT,
  home_timeline_id TEXT NOT NULL DEFAULT 'canon' REFERENCES timeline(id) ON DELETE RESTRICT,
  archived_at      TEXT,                                            -- lifecycle, independent of canon status
  superseded_by    TEXT REFERENCES entity(id) ON DELETE RESTRICT
);

-- State of an entity within one timeline. Alternate timelines add rows; they never edit canon rows.
CREATE TABLE entity_version (
  vid            INTEGER PRIMARY KEY,
  entity_id      TEXT NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
  timeline_id    TEXT NOT NULL REFERENCES timeline(id) ON DELETE RESTRICT,
  name           TEXT NOT NULL,
  summary        TEXT NOT NULL DEFAULT '',
  body_md        TEXT NOT NULL DEFAULT '',   -- entity links are [label](swu://entity/<id>)
  attributes     TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(attributes)),  -- timeless/default values
  schema_version INTEGER NOT NULL DEFAULT 1,
  canon_status   TEXT NOT NULL DEFAULT 'draft' REFERENCES canon_status(key) ON DELETE RESTRICT,
  exists_from_lo INTEGER NOT NULL DEFAULT -9223372036854775808,
  exists_from_hi INTEGER NOT NULL DEFAULT -9223372036854775808,
  exists_to_lo   INTEGER NOT NULL DEFAULT 9223372036854775807,
  exists_to_hi   INTEGER NOT NULL DEFAULT 9223372036854775807,
  perspective_id TEXT REFERENCES entity(id) ON DELETE RESTRICT,  -- e.g. a person only a rumour claims exists
  source_ref     TEXT,
  tombstone      INTEGER NOT NULL DEFAULT 0,  -- "does not exist in this timeline"
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  UNIQUE (entity_id, timeline_id),
  CHECK (exists_from_lo <= exists_from_hi AND exists_to_lo <= exists_to_hi AND exists_from_lo <= exists_to_hi
         AND exists_from_hi <= exists_to_hi)
);
CREATE INDEX entity_version_timeline_idx ON entity_version(timeline_id);

CREATE TABLE entity_alias (
  entity_id TEXT NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
  alias     TEXT NOT NULL,
  PRIMARY KEY (entity_id, alias)
);

CREATE TABLE tag (id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE);
CREATE TABLE entity_tag (
  entity_id TEXT NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
  tag_id    TEXT NOT NULL REFERENCES tag(id) ON DELETE CASCADE,
  PRIMARY KEY (entity_id, tag_id)
);

CREATE TABLE relationship_type (
  id                TEXT PRIMARY KEY,
  key               TEXT NOT NULL UNIQUE,
  forward_label     TEXT NOT NULL,             -- "rules"
  inverse_label     TEXT NOT NULL,             -- "ruled by"
  directed          INTEGER NOT NULL DEFAULT 1,
  acyclic           INTEGER NOT NULL DEFAULT 0,  -- e.g. descends_from, part_of
  source_must_exist INTEGER NOT NULL DEFAULT 0,  -- continuity: source must be alive/extant while it holds
  target_must_exist INTEGER NOT NULL DEFAULT 0,
  allowed_source_types TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(allowed_source_types)),
  allowed_target_types TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(allowed_target_types)),
  metadata_schema_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(metadata_schema_json))
);

CREATE TABLE relationship (
  vid            INTEGER PRIMARY KEY,
  lineage_id     TEXT NOT NULL,               -- logical id, shared by this relationship's timeline versions
  timeline_id    TEXT NOT NULL REFERENCES timeline(id) ON DELETE RESTRICT,
  type_id        TEXT NOT NULL REFERENCES relationship_type(id) ON DELETE RESTRICT,
  source_id      TEXT NOT NULL REFERENCES entity(id) ON DELETE RESTRICT,
  target_id      TEXT NOT NULL REFERENCES entity(id) ON DELETE RESTRICT,
  valid_from_lo  INTEGER NOT NULL DEFAULT -9223372036854775808,
  valid_from_hi  INTEGER NOT NULL DEFAULT -9223372036854775808,
  valid_to_lo    INTEGER NOT NULL DEFAULT 9223372036854775807,
  valid_to_hi    INTEGER NOT NULL DEFAULT 9223372036854775807,
  strength       REAL,
  canon_status   TEXT NOT NULL DEFAULT 'draft' REFERENCES canon_status(key) ON DELETE RESTRICT,
  perspective_id TEXT REFERENCES entity(id) ON DELETE RESTRICT,
  source_ref     TEXT,                          -- provenance, e.g. scenario://<id>/event/<id>
  metadata       TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(metadata)),
  tombstone      INTEGER NOT NULL DEFAULT 0,
  UNIQUE (lineage_id, timeline_id),
  CHECK (valid_from_lo <= valid_from_hi AND valid_to_lo <= valid_to_hi AND valid_from_lo <= valid_to_hi
         AND valid_from_hi <= valid_to_hi)
);
-- Covering indexes: without target/source in the index, SQLite 3.35 chose a per-query AUTOMATIC index
-- after ANALYZE and graph traversal went from 0.2 ms to ~800 ms (observed in M0, see feasibility report).
CREATE INDEX rel_source_idx ON relationship(source_id, type_id, target_id);
CREATE INDEX rel_target_idx ON relationship(target_id, type_id, source_id);
CREATE INDEX rel_timeline_idx ON relationship(timeline_id);

-- Time-varying attribute values ("population was X between A and B").
CREATE TABLE assertion (
  vid            INTEGER PRIMARY KEY,
  lineage_id     TEXT NOT NULL,
  timeline_id    TEXT NOT NULL REFERENCES timeline(id) ON DELETE RESTRICT,
  entity_id      TEXT NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
  field_key      TEXT NOT NULL,
  value          TEXT NOT NULL CHECK (json_valid(value)),
  valid_from_lo  INTEGER NOT NULL DEFAULT -9223372036854775808,
  valid_from_hi  INTEGER NOT NULL DEFAULT -9223372036854775808,
  valid_to_lo    INTEGER NOT NULL DEFAULT 9223372036854775807,
  valid_to_hi    INTEGER NOT NULL DEFAULT 9223372036854775807,
  canon_status   TEXT NOT NULL DEFAULT 'draft' REFERENCES canon_status(key) ON DELETE RESTRICT,
  perspective_id TEXT REFERENCES entity(id) ON DELETE RESTRICT,
  source_ref     TEXT,
  tombstone      INTEGER NOT NULL DEFAULT 0,
  UNIQUE (lineage_id, timeline_id),
  CHECK (valid_from_lo <= valid_from_hi AND valid_to_lo <= valid_to_hi AND valid_from_lo <= valid_to_hi
         AND valid_from_hi <= valid_to_hi)
);
CREATE INDEX assertion_entity_idx ON assertion(entity_id, field_key);

-- Every id-based reference that is not a relationship: body links, reference-typed fields, map features,
-- document mentions. The source is polymorphic (no FK; cleaned up by the owning service); the target is a
-- real FK, so a referenced entity cannot be hard-deleted.
CREATE TABLE reference (
  source_kind TEXT NOT NULL,   -- 'entity_version', 'assertion', 'map_feature', 'document', ...
  source_id   TEXT NOT NULL,
  target_id   TEXT NOT NULL REFERENCES entity(id) ON DELETE RESTRICT,
  kind        TEXT NOT NULL CHECK (kind IN ('body_link','field','geometry','mention')),
  field_key   TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (source_kind, source_id, target_id, kind, field_key)
);
CREATE INDEX reference_target_idx ON reference(target_id);

-- Transaction time: append-only real-world revision log. `state` is the full row after an insert/update,
-- or before a delete, so every version (including hard-deleted ones) can be reconstructed.
CREATE TABLE revision (
  seq         INTEGER PRIMARY KEY AUTOINCREMENT,
  record_kind TEXT NOT NULL,
  record_key  TEXT NOT NULL,     -- vid of the version row
  op          TEXT NOT NULL CHECK (op IN ('insert','update','delete')),
  state       TEXT NOT NULL CHECK (json_valid(state)),
  changed_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX revision_record_idx ON revision(record_kind, record_key, seq);

-- Revision triggers. Production code would generate these from table metadata.
CREATE TRIGGER entity_version_rev_ins AFTER INSERT ON entity_version BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_version', NEW.vid, 'insert', json_object(
    'vid', NEW.vid, 'entity_id', NEW.entity_id, 'timeline_id', NEW.timeline_id, 'name', NEW.name,
    'summary', NEW.summary, 'body_md', NEW.body_md, 'attributes', json(NEW.attributes),
    'schema_version', NEW.schema_version, 'canon_status', NEW.canon_status,
    'exists_from_lo', NEW.exists_from_lo, 'exists_from_hi', NEW.exists_from_hi,
    'exists_to_lo', NEW.exists_to_lo, 'exists_to_hi', NEW.exists_to_hi,
    'perspective_id', NEW.perspective_id, 'source_ref', NEW.source_ref, 'tombstone', NEW.tombstone));
END;
CREATE TRIGGER entity_version_rev_upd AFTER UPDATE ON entity_version
WHEN OLD.name IS NOT NEW.name OR OLD.summary IS NOT NEW.summary OR OLD.body_md IS NOT NEW.body_md
  OR OLD.attributes IS NOT NEW.attributes OR OLD.schema_version IS NOT NEW.schema_version
  OR OLD.canon_status IS NOT NEW.canon_status OR OLD.exists_from_lo IS NOT NEW.exists_from_lo
  OR OLD.exists_from_hi IS NOT NEW.exists_from_hi OR OLD.exists_to_lo IS NOT NEW.exists_to_lo
  OR OLD.exists_to_hi IS NOT NEW.exists_to_hi OR OLD.perspective_id IS NOT NEW.perspective_id
  OR OLD.source_ref IS NOT NEW.source_ref OR OLD.tombstone IS NOT NEW.tombstone
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_version', NEW.vid, 'update', json_object(
    'vid', NEW.vid, 'entity_id', NEW.entity_id, 'timeline_id', NEW.timeline_id, 'name', NEW.name,
    'summary', NEW.summary, 'body_md', NEW.body_md, 'attributes', json(NEW.attributes),
    'schema_version', NEW.schema_version, 'canon_status', NEW.canon_status,
    'exists_from_lo', NEW.exists_from_lo, 'exists_from_hi', NEW.exists_from_hi,
    'exists_to_lo', NEW.exists_to_lo, 'exists_to_hi', NEW.exists_to_hi,
    'perspective_id', NEW.perspective_id, 'source_ref', NEW.source_ref, 'tombstone', NEW.tombstone));
END;
CREATE TRIGGER entity_version_rev_del AFTER DELETE ON entity_version BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_version', OLD.vid, 'delete', json_object(
    'vid', OLD.vid, 'entity_id', OLD.entity_id, 'timeline_id', OLD.timeline_id, 'name', OLD.name,
    'summary', OLD.summary, 'body_md', OLD.body_md, 'attributes', json(OLD.attributes),
    'schema_version', OLD.schema_version, 'canon_status', OLD.canon_status,
    'exists_from_lo', OLD.exists_from_lo, 'exists_from_hi', OLD.exists_from_hi,
    'exists_to_lo', OLD.exists_to_lo, 'exists_to_hi', OLD.exists_to_hi,
    'perspective_id', OLD.perspective_id, 'source_ref', OLD.source_ref, 'tombstone', OLD.tombstone));
END;
-- Identity rows and aliases are logged on delete, so a hard-deleted entity can be rebuilt (tags: not in spike).
CREATE TRIGGER entity_rev_del AFTER DELETE ON entity BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity', OLD.id, 'delete', json_object(
    'id', OLD.id, 'type_id', OLD.type_id, 'home_timeline_id', OLD.home_timeline_id,
    'archived_at', OLD.archived_at, 'superseded_by', OLD.superseded_by));
END;
CREATE TRIGGER entity_alias_rev_del AFTER DELETE ON entity_alias BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_alias', OLD.entity_id, 'delete',
    json_object('entity_id', OLD.entity_id, 'alias', OLD.alias));
END;
-- Relationship and assertion revisions: same pattern. Insert/delete written out here; the spike does not
-- exercise relationship/assertion updates (production generates all three triggers per table).
CREATE TRIGGER relationship_rev_ins AFTER INSERT ON relationship BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship', NEW.vid, 'insert', json_object(
    'vid', NEW.vid, 'lineage_id', NEW.lineage_id, 'timeline_id', NEW.timeline_id, 'type_id', NEW.type_id,
    'source_id', NEW.source_id, 'target_id', NEW.target_id, 'valid_from_lo', NEW.valid_from_lo,
    'valid_from_hi', NEW.valid_from_hi, 'valid_to_lo', NEW.valid_to_lo, 'valid_to_hi', NEW.valid_to_hi,
    'strength', NEW.strength, 'canon_status', NEW.canon_status, 'perspective_id', NEW.perspective_id,
    'source_ref', NEW.source_ref, 'metadata', json(NEW.metadata), 'tombstone', NEW.tombstone));
END;
CREATE TRIGGER relationship_rev_del AFTER DELETE ON relationship BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship', OLD.vid, 'delete', json_object(
    'vid', OLD.vid, 'lineage_id', OLD.lineage_id, 'timeline_id', OLD.timeline_id, 'type_id', OLD.type_id,
    'source_id', OLD.source_id, 'target_id', OLD.target_id, 'valid_from_lo', OLD.valid_from_lo,
    'valid_from_hi', OLD.valid_from_hi, 'valid_to_lo', OLD.valid_to_lo, 'valid_to_hi', OLD.valid_to_hi,
    'strength', OLD.strength, 'canon_status', OLD.canon_status, 'perspective_id', OLD.perspective_id,
    'source_ref', OLD.source_ref, 'metadata', json(OLD.metadata), 'tombstone', OLD.tombstone));
END;
CREATE TRIGGER assertion_rev_ins AFTER INSERT ON assertion BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('assertion', NEW.vid, 'insert', json_object(
    'vid', NEW.vid, 'lineage_id', NEW.lineage_id, 'timeline_id', NEW.timeline_id, 'entity_id', NEW.entity_id,
    'field_key', NEW.field_key, 'value', json(NEW.value), 'valid_from_lo', NEW.valid_from_lo,
    'valid_from_hi', NEW.valid_from_hi, 'valid_to_lo', NEW.valid_to_lo, 'valid_to_hi', NEW.valid_to_hi,
    'canon_status', NEW.canon_status, 'perspective_id', NEW.perspective_id, 'source_ref', NEW.source_ref,
    'tombstone', NEW.tombstone));
END;
CREATE TRIGGER assertion_rev_del AFTER DELETE ON assertion BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('assertion', OLD.vid, 'delete', json_object(
    'vid', OLD.vid, 'lineage_id', OLD.lineage_id, 'timeline_id', OLD.timeline_id, 'entity_id', OLD.entity_id,
    'field_key', OLD.field_key, 'value', json(OLD.value), 'valid_from_lo', OLD.valid_from_lo,
    'valid_from_hi', OLD.valid_from_hi, 'valid_to_lo', OLD.valid_to_lo, 'valid_to_hi', OLD.valid_to_hi,
    'canon_status', OLD.canon_status, 'perspective_id', OLD.perspective_id, 'source_ref', OLD.source_ref,
    'tombstone', OLD.tombstone));
END;

-- Full-text search. rowid = entity_version.vid, so every trigger touches the index by rowid (no scans).
CREATE VIRTUAL TABLE entity_fts USING fts5(name, aliases, summary, body_md,
                                           tokenize = 'unicode61 remove_diacritics 2');
CREATE INDEX entity_version_entity_idx ON entity_version(entity_id);
CREATE TRIGGER entity_fts_ins AFTER INSERT ON entity_version BEGIN
  INSERT INTO entity_fts(rowid, name, aliases, summary, body_md) VALUES (NEW.vid, NEW.name,
    coalesce((SELECT group_concat(alias, ' ') FROM entity_alias WHERE entity_id = NEW.entity_id), ''),
    NEW.summary, NEW.body_md);
END;
CREATE TRIGGER entity_fts_upd AFTER UPDATE OF name, summary, body_md ON entity_version BEGIN
  UPDATE entity_fts SET name = NEW.name, summary = NEW.summary, body_md = NEW.body_md WHERE rowid = NEW.vid;
END;
CREATE TRIGGER entity_fts_del AFTER DELETE ON entity_version BEGIN
  DELETE FROM entity_fts WHERE rowid = OLD.vid;
END;
CREATE TRIGGER alias_fts_ins AFTER INSERT ON entity_alias BEGIN
  UPDATE entity_fts SET aliases = coalesce((SELECT group_concat(alias, ' ') FROM entity_alias
                                            WHERE entity_id = NEW.entity_id), '')
  WHERE rowid IN (SELECT vid FROM entity_version WHERE entity_id = NEW.entity_id);
END;
CREATE TRIGGER alias_fts_del AFTER DELETE ON entity_alias BEGIN
  UPDATE entity_fts SET aliases = coalesce((SELECT group_concat(alias, ' ') FROM entity_alias
                                            WHERE entity_id = OLD.entity_id), '')
  WHERE rowid IN (SELECT vid FROM entity_version WHERE entity_id = OLD.entity_id);
END;
CREATE TRIGGER alias_fts_upd AFTER UPDATE ON entity_alias BEGIN
  UPDATE entity_fts SET aliases = coalesce((SELECT group_concat(alias, ' ') FROM entity_alias
                                            WHERE entity_id = OLD.entity_id), '')
  WHERE rowid IN (SELECT vid FROM entity_version WHERE entity_id = OLD.entity_id);
  UPDATE entity_fts SET aliases = coalesce((SELECT group_concat(alias, ' ') FROM entity_alias
                                            WHERE entity_id = NEW.entity_id), '')
  WHERE rowid IN (SELECT vid FROM entity_version WHERE entity_id = NEW.entity_id);
END;

-- Continuity findings persist so that acknowledgements/overrides survive re-validation.
CREATE TABLE validation_issue (
  fingerprint TEXT PRIMARY KEY,            -- rule key + subject ids + timeline, stable across runs
  rule_key    TEXT NOT NULL,
  timeline_id TEXT NOT NULL REFERENCES timeline(id) ON DELETE CASCADE,
  severity    TEXT NOT NULL CHECK (severity IN ('error','warning','info')),
  subject_ids TEXT NOT NULL CHECK (json_valid(subject_ids)),
  status      TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','acknowledged','overridden','resolved')),
  note        TEXT NOT NULL DEFAULT ''
);
