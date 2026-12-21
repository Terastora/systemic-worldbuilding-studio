-- Schema version 2: the core worldbuilding model (issue #6). Generated once from the M0 spike design
-- (spikes/m0-data-model/schema.sql, revision 2) plus dates_meta; committed as static SQL. Never edit a
-- released migration: later changes are new migration files.
--
-- Conventions (docs/architecture/data-model.md):
--   * ids are UUIDv7 text; `entity` is the permanent identity, `entity_version` its state per timeline.
--   * relationships and assertions: lineage_id + one row per timeline version.
--   * every date bound is an interval [lo, hi] of int64 ticks, NOT NULL; MIN/MAX = unbounded.
--   * dates_meta keeps the author's entered form: {"from": {"calendar", "entered", "precision"}, "to": {...}}.
--   * every author-data table has insert/update/delete revision triggers recording the full row.

CREATE TABLE revision (
  seq         INTEGER PRIMARY KEY AUTOINCREMENT,
  record_kind TEXT NOT NULL,
  record_key  TEXT NOT NULL,
  op          TEXT NOT NULL CHECK (op IN ('insert', 'update', 'delete')),
  state       TEXT NOT NULL CHECK (json_valid(state)),
  changed_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX revision_record_idx ON revision(record_kind, record_key, seq);

CREATE TRIGGER universe_meta_rev_ins AFTER INSERT ON universe_meta
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('universe_meta', NEW.key, 'insert', json_object(
    'key', NEW.key, 'value', NEW.value));
END;
CREATE TRIGGER universe_meta_rev_upd AFTER UPDATE ON universe_meta
WHEN OLD.key IS NOT NEW.key
  OR OLD.value IS NOT NEW.value
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('universe_meta', NEW.key, 'update', json_object(
    'key', NEW.key, 'value', NEW.value));
END;
CREATE TRIGGER universe_meta_rev_del AFTER DELETE ON universe_meta
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('universe_meta', OLD.key, 'delete', json_object(
    'key', OLD.key, 'value', OLD.value));
END;

CREATE TABLE canon_status (
  key            TEXT PRIMARY KEY,
  label          TEXT NOT NULL,
  counts_as_fact INTEGER NOT NULL DEFAULT 0 CHECK (counts_as_fact IN (0, 1)),
  builtin        INTEGER NOT NULL DEFAULT 0 CHECK (builtin IN (0, 1))
);
CREATE TRIGGER canon_status_rev_ins AFTER INSERT ON canon_status
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('canon_status', NEW.key, 'insert', json_object(
    'key', NEW.key, 'label', NEW.label, 'counts_as_fact', NEW.counts_as_fact, 'builtin', NEW.builtin));
END;
CREATE TRIGGER canon_status_rev_upd AFTER UPDATE ON canon_status
WHEN OLD.key IS NOT NEW.key
  OR OLD.label IS NOT NEW.label
  OR OLD.counts_as_fact IS NOT NEW.counts_as_fact
  OR OLD.builtin IS NOT NEW.builtin
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('canon_status', NEW.key, 'update', json_object(
    'key', NEW.key, 'label', NEW.label, 'counts_as_fact', NEW.counts_as_fact, 'builtin', NEW.builtin));
END;
CREATE TRIGGER canon_status_rev_del AFTER DELETE ON canon_status
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('canon_status', OLD.key, 'delete', json_object(
    'key', OLD.key, 'label', OLD.label, 'counts_as_fact', OLD.counts_as_fact, 'builtin', OLD.builtin));
END;

CREATE TABLE timeline (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('canon', 'alternate')),
  parent_id   TEXT REFERENCES timeline(id) ON DELETE RESTRICT,
  diverges_at INTEGER,
  CHECK ((kind = 'canon') = (parent_id IS NULL)),
  CHECK (kind = 'canon' OR diverges_at IS NOT NULL),
  CHECK (parent_id IS NULL OR parent_id <> id)
);
-- Parents must exist (FK) and can never change, so timeline cycles cannot form.
CREATE TRIGGER timeline_parent_immutable BEFORE UPDATE OF parent_id, diverges_at ON timeline
WHEN OLD.parent_id IS NOT NEW.parent_id OR OLD.diverges_at IS NOT NEW.diverges_at
BEGIN SELECT RAISE(ABORT, 'timeline parent and divergence point are immutable'); END;
CREATE TRIGGER timeline_rev_ins AFTER INSERT ON timeline
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('timeline', NEW.id, 'insert', json_object(
    'id', NEW.id, 'name', NEW.name, 'kind', NEW.kind, 'parent_id', NEW.parent_id,
    'diverges_at', NEW.diverges_at));
END;
CREATE TRIGGER timeline_rev_upd AFTER UPDATE ON timeline
WHEN OLD.id IS NOT NEW.id
  OR OLD.name IS NOT NEW.name
  OR OLD.kind IS NOT NEW.kind
  OR OLD.parent_id IS NOT NEW.parent_id
  OR OLD.diverges_at IS NOT NEW.diverges_at
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('timeline', NEW.id, 'update', json_object(
    'id', NEW.id, 'name', NEW.name, 'kind', NEW.kind, 'parent_id', NEW.parent_id,
    'diverges_at', NEW.diverges_at));
END;
CREATE TRIGGER timeline_rev_del AFTER DELETE ON timeline
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('timeline', OLD.id, 'delete', json_object(
    'id', OLD.id, 'name', OLD.name, 'kind', OLD.kind, 'parent_id', OLD.parent_id,
    'diverges_at', OLD.diverges_at));
END;

CREATE TABLE entity_type (
  id             TEXT PRIMARY KEY,
  key            TEXT NOT NULL UNIQUE,
  name           TEXT NOT NULL,
  parent_type_id TEXT REFERENCES entity_type(id) ON DELETE RESTRICT,
  schema_json    TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(schema_json)),
  schema_version INTEGER NOT NULL DEFAULT 1,
  builtin        INTEGER NOT NULL DEFAULT 0 CHECK (builtin IN (0, 1))
);
CREATE TRIGGER entity_type_rev_ins AFTER INSERT ON entity_type
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_type', NEW.id, 'insert', json_object(
    'id', NEW.id, 'key', NEW.key, 'name', NEW.name, 'parent_type_id', NEW.parent_type_id,
    'schema_json', json(NEW.schema_json), 'schema_version', NEW.schema_version, 'builtin', NEW.builtin));
END;
CREATE TRIGGER entity_type_rev_upd AFTER UPDATE ON entity_type
WHEN OLD.id IS NOT NEW.id
  OR OLD.key IS NOT NEW.key
  OR OLD.name IS NOT NEW.name
  OR OLD.parent_type_id IS NOT NEW.parent_type_id
  OR OLD.schema_json IS NOT NEW.schema_json
  OR OLD.schema_version IS NOT NEW.schema_version
  OR OLD.builtin IS NOT NEW.builtin
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_type', NEW.id, 'update', json_object(
    'id', NEW.id, 'key', NEW.key, 'name', NEW.name, 'parent_type_id', NEW.parent_type_id,
    'schema_json', json(NEW.schema_json), 'schema_version', NEW.schema_version, 'builtin', NEW.builtin));
END;
CREATE TRIGGER entity_type_rev_del AFTER DELETE ON entity_type
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_type', OLD.id, 'delete', json_object(
    'id', OLD.id, 'key', OLD.key, 'name', OLD.name, 'parent_type_id', OLD.parent_type_id,
    'schema_json', json(OLD.schema_json), 'schema_version', OLD.schema_version, 'builtin', OLD.builtin));
END;

CREATE TABLE entity (
  id               TEXT PRIMARY KEY,
  type_id          TEXT NOT NULL REFERENCES entity_type(id) ON DELETE RESTRICT,
  home_timeline_id TEXT NOT NULL DEFAULT 'canon' REFERENCES timeline(id) ON DELETE RESTRICT,
  archived_at      TEXT,
  superseded_by    TEXT REFERENCES entity(id) ON DELETE RESTRICT
);
CREATE TRIGGER entity_rev_ins AFTER INSERT ON entity
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity', NEW.id, 'insert', json_object(
    'id', NEW.id, 'type_id', NEW.type_id, 'home_timeline_id', NEW.home_timeline_id,
    'archived_at', NEW.archived_at, 'superseded_by', NEW.superseded_by));
END;
CREATE TRIGGER entity_rev_upd AFTER UPDATE ON entity
WHEN OLD.id IS NOT NEW.id
  OR OLD.type_id IS NOT NEW.type_id
  OR OLD.home_timeline_id IS NOT NEW.home_timeline_id
  OR OLD.archived_at IS NOT NEW.archived_at
  OR OLD.superseded_by IS NOT NEW.superseded_by
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity', NEW.id, 'update', json_object(
    'id', NEW.id, 'type_id', NEW.type_id, 'home_timeline_id', NEW.home_timeline_id,
    'archived_at', NEW.archived_at, 'superseded_by', NEW.superseded_by));
END;
CREATE TRIGGER entity_rev_del AFTER DELETE ON entity
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity', OLD.id, 'delete', json_object(
    'id', OLD.id, 'type_id', OLD.type_id, 'home_timeline_id', OLD.home_timeline_id,
    'archived_at', OLD.archived_at, 'superseded_by', OLD.superseded_by));
END;

CREATE TABLE entity_version (
  vid            INTEGER PRIMARY KEY,
  entity_id      TEXT NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
  timeline_id    TEXT NOT NULL REFERENCES timeline(id) ON DELETE RESTRICT,
  name           TEXT NOT NULL,
  summary        TEXT NOT NULL DEFAULT '',
  body_md        TEXT NOT NULL DEFAULT '',
  attributes     TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(attributes)),
  schema_version INTEGER NOT NULL DEFAULT 1,
  canon_status   TEXT NOT NULL DEFAULT 'draft' REFERENCES canon_status(key) ON DELETE RESTRICT,
  exists_from_lo INTEGER NOT NULL DEFAULT -9223372036854775808,
  exists_from_hi INTEGER NOT NULL DEFAULT -9223372036854775808,
  exists_to_lo   INTEGER NOT NULL DEFAULT 9223372036854775807,
  exists_to_hi   INTEGER NOT NULL DEFAULT 9223372036854775807,
  dates_meta TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(dates_meta)),
  perspective_id TEXT REFERENCES entity(id) ON DELETE RESTRICT,
  source_ref     TEXT,
  tombstone      INTEGER NOT NULL DEFAULT 0 CHECK (tombstone IN (0, 1)),
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  UNIQUE (entity_id, timeline_id),
  CHECK (exists_from_lo <= exists_from_hi AND exists_to_lo <= exists_to_hi AND exists_from_lo <= exists_to_hi
         AND exists_from_hi <= exists_to_hi)
);
CREATE TRIGGER entity_version_rev_ins AFTER INSERT ON entity_version
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_version', NEW.vid, 'insert', json_object(
    'vid', NEW.vid, 'entity_id', NEW.entity_id, 'timeline_id', NEW.timeline_id, 'name', NEW.name,
    'summary', NEW.summary, 'body_md', NEW.body_md, 'attributes', json(NEW.attributes),
    'schema_version', NEW.schema_version, 'canon_status', NEW.canon_status,
    'exists_from_lo', NEW.exists_from_lo, 'exists_from_hi', NEW.exists_from_hi,
    'exists_to_lo', NEW.exists_to_lo, 'exists_to_hi', NEW.exists_to_hi, 'dates_meta', json(NEW.dates_meta),
    'perspective_id', NEW.perspective_id, 'source_ref', NEW.source_ref, 'tombstone', NEW.tombstone,
    'updated_at', NEW.updated_at));
END;
CREATE TRIGGER entity_version_rev_upd AFTER UPDATE ON entity_version
WHEN OLD.vid IS NOT NEW.vid
  OR OLD.entity_id IS NOT NEW.entity_id
  OR OLD.timeline_id IS NOT NEW.timeline_id
  OR OLD.name IS NOT NEW.name
  OR OLD.summary IS NOT NEW.summary
  OR OLD.body_md IS NOT NEW.body_md
  OR OLD.attributes IS NOT NEW.attributes
  OR OLD.schema_version IS NOT NEW.schema_version
  OR OLD.canon_status IS NOT NEW.canon_status
  OR OLD.exists_from_lo IS NOT NEW.exists_from_lo
  OR OLD.exists_from_hi IS NOT NEW.exists_from_hi
  OR OLD.exists_to_lo IS NOT NEW.exists_to_lo
  OR OLD.exists_to_hi IS NOT NEW.exists_to_hi
  OR OLD.dates_meta IS NOT NEW.dates_meta
  OR OLD.perspective_id IS NOT NEW.perspective_id
  OR OLD.source_ref IS NOT NEW.source_ref
  OR OLD.tombstone IS NOT NEW.tombstone
  OR OLD.updated_at IS NOT NEW.updated_at
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_version', NEW.vid, 'update', json_object(
    'vid', NEW.vid, 'entity_id', NEW.entity_id, 'timeline_id', NEW.timeline_id, 'name', NEW.name,
    'summary', NEW.summary, 'body_md', NEW.body_md, 'attributes', json(NEW.attributes),
    'schema_version', NEW.schema_version, 'canon_status', NEW.canon_status,
    'exists_from_lo', NEW.exists_from_lo, 'exists_from_hi', NEW.exists_from_hi,
    'exists_to_lo', NEW.exists_to_lo, 'exists_to_hi', NEW.exists_to_hi, 'dates_meta', json(NEW.dates_meta),
    'perspective_id', NEW.perspective_id, 'source_ref', NEW.source_ref, 'tombstone', NEW.tombstone,
    'updated_at', NEW.updated_at));
END;
CREATE TRIGGER entity_version_rev_del AFTER DELETE ON entity_version
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_version', OLD.vid, 'delete', json_object(
    'vid', OLD.vid, 'entity_id', OLD.entity_id, 'timeline_id', OLD.timeline_id, 'name', OLD.name,
    'summary', OLD.summary, 'body_md', OLD.body_md, 'attributes', json(OLD.attributes),
    'schema_version', OLD.schema_version, 'canon_status', OLD.canon_status,
    'exists_from_lo', OLD.exists_from_lo, 'exists_from_hi', OLD.exists_from_hi,
    'exists_to_lo', OLD.exists_to_lo, 'exists_to_hi', OLD.exists_to_hi, 'dates_meta', json(OLD.dates_meta),
    'perspective_id', OLD.perspective_id, 'source_ref', OLD.source_ref, 'tombstone', OLD.tombstone,
    'updated_at', OLD.updated_at));
END;

CREATE TABLE entity_alias (
  entity_id TEXT NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
  alias     TEXT NOT NULL,
  PRIMARY KEY (entity_id, alias)
);
CREATE TRIGGER entity_alias_rev_ins AFTER INSERT ON entity_alias
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_alias', json_array(NEW.entity_id, NEW.alias), 'insert', json_object(
    'entity_id', NEW.entity_id, 'alias', NEW.alias));
END;
CREATE TRIGGER entity_alias_rev_upd AFTER UPDATE ON entity_alias
WHEN OLD.entity_id IS NOT NEW.entity_id
  OR OLD.alias IS NOT NEW.alias
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_alias', json_array(NEW.entity_id, NEW.alias), 'update', json_object(
    'entity_id', NEW.entity_id, 'alias', NEW.alias));
END;
CREATE TRIGGER entity_alias_rev_del AFTER DELETE ON entity_alias
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_alias', json_array(OLD.entity_id, OLD.alias), 'delete', json_object(
    'entity_id', OLD.entity_id, 'alias', OLD.alias));
END;

CREATE TABLE tag (
  id   TEXT PRIMARY KEY,
  name TEXT NOT NULL UNIQUE
);
CREATE TRIGGER tag_rev_ins AFTER INSERT ON tag
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('tag', NEW.id, 'insert', json_object(
    'id', NEW.id, 'name', NEW.name));
END;
CREATE TRIGGER tag_rev_upd AFTER UPDATE ON tag
WHEN OLD.id IS NOT NEW.id
  OR OLD.name IS NOT NEW.name
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('tag', NEW.id, 'update', json_object(
    'id', NEW.id, 'name', NEW.name));
END;
CREATE TRIGGER tag_rev_del AFTER DELETE ON tag
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('tag', OLD.id, 'delete', json_object(
    'id', OLD.id, 'name', OLD.name));
END;

CREATE TABLE entity_tag (
  entity_id TEXT NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
  tag_id    TEXT NOT NULL REFERENCES tag(id) ON DELETE CASCADE,
  PRIMARY KEY (entity_id, tag_id)
);
CREATE TRIGGER entity_tag_rev_ins AFTER INSERT ON entity_tag
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_tag', json_array(NEW.entity_id, NEW.tag_id), 'insert', json_object(
    'entity_id', NEW.entity_id, 'tag_id', NEW.tag_id));
END;
CREATE TRIGGER entity_tag_rev_upd AFTER UPDATE ON entity_tag
WHEN OLD.entity_id IS NOT NEW.entity_id
  OR OLD.tag_id IS NOT NEW.tag_id
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_tag', json_array(NEW.entity_id, NEW.tag_id), 'update', json_object(
    'entity_id', NEW.entity_id, 'tag_id', NEW.tag_id));
END;
CREATE TRIGGER entity_tag_rev_del AFTER DELETE ON entity_tag
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_tag', json_array(OLD.entity_id, OLD.tag_id), 'delete', json_object(
    'entity_id', OLD.entity_id, 'tag_id', OLD.tag_id));
END;

CREATE TABLE relationship_type (
  id                   TEXT PRIMARY KEY,
  key                  TEXT NOT NULL UNIQUE,
  forward_label        TEXT NOT NULL,
  inverse_label        TEXT NOT NULL,
  directed             INTEGER NOT NULL DEFAULT 1 CHECK (directed IN (0, 1)),
  acyclic              INTEGER NOT NULL DEFAULT 0 CHECK (acyclic IN (0, 1)),
  source_must_exist    INTEGER NOT NULL DEFAULT 0 CHECK (source_must_exist IN (0, 1)),
  target_must_exist    INTEGER NOT NULL DEFAULT 0 CHECK (target_must_exist IN (0, 1)),
  allowed_source_types TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(allowed_source_types)),
  allowed_target_types TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(allowed_target_types)),
  metadata_schema_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(metadata_schema_json))
);
CREATE TRIGGER relationship_type_rev_ins AFTER INSERT ON relationship_type
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship_type', NEW.id, 'insert', json_object(
    'id', NEW.id, 'key', NEW.key, 'forward_label', NEW.forward_label, 'inverse_label', NEW.inverse_label,
    'directed', NEW.directed, 'acyclic', NEW.acyclic, 'source_must_exist', NEW.source_must_exist,
    'target_must_exist', NEW.target_must_exist, 'allowed_source_types', json(NEW.allowed_source_types),
    'allowed_target_types', json(NEW.allowed_target_types),
    'metadata_schema_json', json(NEW.metadata_schema_json)));
END;
CREATE TRIGGER relationship_type_rev_upd AFTER UPDATE ON relationship_type
WHEN OLD.id IS NOT NEW.id
  OR OLD.key IS NOT NEW.key
  OR OLD.forward_label IS NOT NEW.forward_label
  OR OLD.inverse_label IS NOT NEW.inverse_label
  OR OLD.directed IS NOT NEW.directed
  OR OLD.acyclic IS NOT NEW.acyclic
  OR OLD.source_must_exist IS NOT NEW.source_must_exist
  OR OLD.target_must_exist IS NOT NEW.target_must_exist
  OR OLD.allowed_source_types IS NOT NEW.allowed_source_types
  OR OLD.allowed_target_types IS NOT NEW.allowed_target_types
  OR OLD.metadata_schema_json IS NOT NEW.metadata_schema_json
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship_type', NEW.id, 'update', json_object(
    'id', NEW.id, 'key', NEW.key, 'forward_label', NEW.forward_label, 'inverse_label', NEW.inverse_label,
    'directed', NEW.directed, 'acyclic', NEW.acyclic, 'source_must_exist', NEW.source_must_exist,
    'target_must_exist', NEW.target_must_exist, 'allowed_source_types', json(NEW.allowed_source_types),
    'allowed_target_types', json(NEW.allowed_target_types),
    'metadata_schema_json', json(NEW.metadata_schema_json)));
END;
CREATE TRIGGER relationship_type_rev_del AFTER DELETE ON relationship_type
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship_type', OLD.id, 'delete', json_object(
    'id', OLD.id, 'key', OLD.key, 'forward_label', OLD.forward_label, 'inverse_label', OLD.inverse_label,
    'directed', OLD.directed, 'acyclic', OLD.acyclic, 'source_must_exist', OLD.source_must_exist,
    'target_must_exist', OLD.target_must_exist, 'allowed_source_types', json(OLD.allowed_source_types),
    'allowed_target_types', json(OLD.allowed_target_types),
    'metadata_schema_json', json(OLD.metadata_schema_json)));
END;

CREATE TABLE relationship (
  vid            INTEGER PRIMARY KEY,
  lineage_id     TEXT NOT NULL,
  timeline_id    TEXT NOT NULL REFERENCES timeline(id) ON DELETE RESTRICT,
  type_id        TEXT NOT NULL REFERENCES relationship_type(id) ON DELETE RESTRICT,
  source_id      TEXT NOT NULL REFERENCES entity(id) ON DELETE RESTRICT,
  target_id      TEXT NOT NULL REFERENCES entity(id) ON DELETE RESTRICT,
  valid_from_lo INTEGER NOT NULL DEFAULT -9223372036854775808,
  valid_from_hi INTEGER NOT NULL DEFAULT -9223372036854775808,
  valid_to_lo   INTEGER NOT NULL DEFAULT 9223372036854775807,
  valid_to_hi   INTEGER NOT NULL DEFAULT 9223372036854775807,
  dates_meta TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(dates_meta)),
  strength       REAL,
  canon_status   TEXT NOT NULL DEFAULT 'draft' REFERENCES canon_status(key) ON DELETE RESTRICT,
  perspective_id TEXT REFERENCES entity(id) ON DELETE RESTRICT,
  source_ref     TEXT,
  metadata       TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(metadata)),
  tombstone      INTEGER NOT NULL DEFAULT 0 CHECK (tombstone IN (0, 1)),
  UNIQUE (lineage_id, timeline_id),
  CHECK (valid_from_lo <= valid_from_hi AND valid_to_lo <= valid_to_hi AND valid_from_lo <= valid_to_hi
         AND valid_from_hi <= valid_to_hi)
);
CREATE TRIGGER relationship_rev_ins AFTER INSERT ON relationship
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship', NEW.vid, 'insert', json_object(
    'vid', NEW.vid, 'lineage_id', NEW.lineage_id, 'timeline_id', NEW.timeline_id, 'type_id', NEW.type_id,
    'source_id', NEW.source_id, 'target_id', NEW.target_id, 'valid_from_lo', NEW.valid_from_lo,
    'valid_from_hi', NEW.valid_from_hi, 'valid_to_lo', NEW.valid_to_lo, 'valid_to_hi', NEW.valid_to_hi,
    'dates_meta', json(NEW.dates_meta), 'strength', NEW.strength, 'canon_status', NEW.canon_status,
    'perspective_id', NEW.perspective_id, 'source_ref', NEW.source_ref, 'metadata', json(NEW.metadata),
    'tombstone', NEW.tombstone));
END;
CREATE TRIGGER relationship_rev_upd AFTER UPDATE ON relationship
WHEN OLD.vid IS NOT NEW.vid
  OR OLD.lineage_id IS NOT NEW.lineage_id
  OR OLD.timeline_id IS NOT NEW.timeline_id
  OR OLD.type_id IS NOT NEW.type_id
  OR OLD.source_id IS NOT NEW.source_id
  OR OLD.target_id IS NOT NEW.target_id
  OR OLD.valid_from_lo IS NOT NEW.valid_from_lo
  OR OLD.valid_from_hi IS NOT NEW.valid_from_hi
  OR OLD.valid_to_lo IS NOT NEW.valid_to_lo
  OR OLD.valid_to_hi IS NOT NEW.valid_to_hi
  OR OLD.dates_meta IS NOT NEW.dates_meta
  OR OLD.strength IS NOT NEW.strength
  OR OLD.canon_status IS NOT NEW.canon_status
  OR OLD.perspective_id IS NOT NEW.perspective_id
  OR OLD.source_ref IS NOT NEW.source_ref
  OR OLD.metadata IS NOT NEW.metadata
  OR OLD.tombstone IS NOT NEW.tombstone
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship', NEW.vid, 'update', json_object(
    'vid', NEW.vid, 'lineage_id', NEW.lineage_id, 'timeline_id', NEW.timeline_id, 'type_id', NEW.type_id,
    'source_id', NEW.source_id, 'target_id', NEW.target_id, 'valid_from_lo', NEW.valid_from_lo,
    'valid_from_hi', NEW.valid_from_hi, 'valid_to_lo', NEW.valid_to_lo, 'valid_to_hi', NEW.valid_to_hi,
    'dates_meta', json(NEW.dates_meta), 'strength', NEW.strength, 'canon_status', NEW.canon_status,
    'perspective_id', NEW.perspective_id, 'source_ref', NEW.source_ref, 'metadata', json(NEW.metadata),
    'tombstone', NEW.tombstone));
END;
CREATE TRIGGER relationship_rev_del AFTER DELETE ON relationship
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship', OLD.vid, 'delete', json_object(
    'vid', OLD.vid, 'lineage_id', OLD.lineage_id, 'timeline_id', OLD.timeline_id, 'type_id', OLD.type_id,
    'source_id', OLD.source_id, 'target_id', OLD.target_id, 'valid_from_lo', OLD.valid_from_lo,
    'valid_from_hi', OLD.valid_from_hi, 'valid_to_lo', OLD.valid_to_lo, 'valid_to_hi', OLD.valid_to_hi,
    'dates_meta', json(OLD.dates_meta), 'strength', OLD.strength, 'canon_status', OLD.canon_status,
    'perspective_id', OLD.perspective_id, 'source_ref', OLD.source_ref, 'metadata', json(OLD.metadata),
    'tombstone', OLD.tombstone));
END;

CREATE TABLE assertion (
  vid            INTEGER PRIMARY KEY,
  lineage_id     TEXT NOT NULL,
  timeline_id    TEXT NOT NULL REFERENCES timeline(id) ON DELETE RESTRICT,
  entity_id      TEXT NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
  field_key      TEXT NOT NULL,
  value          TEXT NOT NULL CHECK (json_valid(value)),
  valid_from_lo INTEGER NOT NULL DEFAULT -9223372036854775808,
  valid_from_hi INTEGER NOT NULL DEFAULT -9223372036854775808,
  valid_to_lo   INTEGER NOT NULL DEFAULT 9223372036854775807,
  valid_to_hi   INTEGER NOT NULL DEFAULT 9223372036854775807,
  dates_meta TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(dates_meta)),
  canon_status   TEXT NOT NULL DEFAULT 'draft' REFERENCES canon_status(key) ON DELETE RESTRICT,
  perspective_id TEXT REFERENCES entity(id) ON DELETE RESTRICT,
  source_ref     TEXT,
  tombstone      INTEGER NOT NULL DEFAULT 0 CHECK (tombstone IN (0, 1)),
  UNIQUE (lineage_id, timeline_id),
  CHECK (valid_from_lo <= valid_from_hi AND valid_to_lo <= valid_to_hi AND valid_from_lo <= valid_to_hi
         AND valid_from_hi <= valid_to_hi)
);
CREATE TRIGGER assertion_rev_ins AFTER INSERT ON assertion
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('assertion', NEW.vid, 'insert', json_object(
    'vid', NEW.vid, 'lineage_id', NEW.lineage_id, 'timeline_id', NEW.timeline_id, 'entity_id', NEW.entity_id,
    'field_key', NEW.field_key, 'value', json(NEW.value), 'valid_from_lo', NEW.valid_from_lo,
    'valid_from_hi', NEW.valid_from_hi, 'valid_to_lo', NEW.valid_to_lo, 'valid_to_hi', NEW.valid_to_hi,
    'dates_meta', json(NEW.dates_meta), 'canon_status', NEW.canon_status, 'perspective_id', NEW.perspective_id,
    'source_ref', NEW.source_ref, 'tombstone', NEW.tombstone));
END;
CREATE TRIGGER assertion_rev_upd AFTER UPDATE ON assertion
WHEN OLD.vid IS NOT NEW.vid
  OR OLD.lineage_id IS NOT NEW.lineage_id
  OR OLD.timeline_id IS NOT NEW.timeline_id
  OR OLD.entity_id IS NOT NEW.entity_id
  OR OLD.field_key IS NOT NEW.field_key
  OR OLD.value IS NOT NEW.value
  OR OLD.valid_from_lo IS NOT NEW.valid_from_lo
  OR OLD.valid_from_hi IS NOT NEW.valid_from_hi
  OR OLD.valid_to_lo IS NOT NEW.valid_to_lo
  OR OLD.valid_to_hi IS NOT NEW.valid_to_hi
  OR OLD.dates_meta IS NOT NEW.dates_meta
  OR OLD.canon_status IS NOT NEW.canon_status
  OR OLD.perspective_id IS NOT NEW.perspective_id
  OR OLD.source_ref IS NOT NEW.source_ref
  OR OLD.tombstone IS NOT NEW.tombstone
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('assertion', NEW.vid, 'update', json_object(
    'vid', NEW.vid, 'lineage_id', NEW.lineage_id, 'timeline_id', NEW.timeline_id, 'entity_id', NEW.entity_id,
    'field_key', NEW.field_key, 'value', json(NEW.value), 'valid_from_lo', NEW.valid_from_lo,
    'valid_from_hi', NEW.valid_from_hi, 'valid_to_lo', NEW.valid_to_lo, 'valid_to_hi', NEW.valid_to_hi,
    'dates_meta', json(NEW.dates_meta), 'canon_status', NEW.canon_status, 'perspective_id', NEW.perspective_id,
    'source_ref', NEW.source_ref, 'tombstone', NEW.tombstone));
END;
CREATE TRIGGER assertion_rev_del AFTER DELETE ON assertion
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('assertion', OLD.vid, 'delete', json_object(
    'vid', OLD.vid, 'lineage_id', OLD.lineage_id, 'timeline_id', OLD.timeline_id, 'entity_id', OLD.entity_id,
    'field_key', OLD.field_key, 'value', json(OLD.value), 'valid_from_lo', OLD.valid_from_lo,
    'valid_from_hi', OLD.valid_from_hi, 'valid_to_lo', OLD.valid_to_lo, 'valid_to_hi', OLD.valid_to_hi,
    'dates_meta', json(OLD.dates_meta), 'canon_status', OLD.canon_status, 'perspective_id', OLD.perspective_id,
    'source_ref', OLD.source_ref, 'tombstone', OLD.tombstone));
END;

CREATE TABLE reference (
  source_kind TEXT NOT NULL,
  source_id   TEXT NOT NULL,
  target_id   TEXT NOT NULL REFERENCES entity(id) ON DELETE RESTRICT,
  kind        TEXT NOT NULL CHECK (kind IN ('body_link', 'field', 'geometry', 'mention')),
  field_key   TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (source_kind, source_id, target_id, kind, field_key)
);
CREATE TRIGGER reference_rev_ins AFTER INSERT ON reference
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('reference', json_array(NEW.source_kind, NEW.source_id, NEW.target_id, NEW.kind, NEW.field_key), 'insert', json_object(
    'source_kind', NEW.source_kind, 'source_id', NEW.source_id, 'target_id', NEW.target_id, 'kind', NEW.kind,
    'field_key', NEW.field_key));
END;
CREATE TRIGGER reference_rev_upd AFTER UPDATE ON reference
WHEN OLD.source_kind IS NOT NEW.source_kind
  OR OLD.source_id IS NOT NEW.source_id
  OR OLD.target_id IS NOT NEW.target_id
  OR OLD.kind IS NOT NEW.kind
  OR OLD.field_key IS NOT NEW.field_key
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('reference', json_array(NEW.source_kind, NEW.source_id, NEW.target_id, NEW.kind, NEW.field_key), 'update', json_object(
    'source_kind', NEW.source_kind, 'source_id', NEW.source_id, 'target_id', NEW.target_id, 'kind', NEW.kind,
    'field_key', NEW.field_key));
END;
CREATE TRIGGER reference_rev_del AFTER DELETE ON reference
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('reference', json_array(OLD.source_kind, OLD.source_id, OLD.target_id, OLD.kind, OLD.field_key), 'delete', json_object(
    'source_kind', OLD.source_kind, 'source_id', OLD.source_id, 'target_id', OLD.target_id, 'kind', OLD.kind,
    'field_key', OLD.field_key));
END;

CREATE TABLE validation_issue (
  fingerprint TEXT PRIMARY KEY,
  rule_key    TEXT NOT NULL,
  timeline_id TEXT NOT NULL REFERENCES timeline(id) ON DELETE CASCADE,
  severity    TEXT NOT NULL CHECK (severity IN ('error', 'warning', 'info')),
  subject_ids TEXT NOT NULL CHECK (json_valid(subject_ids)),
  status      TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'acknowledged', 'overridden', 'resolved')),
  note        TEXT NOT NULL DEFAULT ''
);
CREATE TRIGGER validation_issue_rev_ins AFTER INSERT ON validation_issue
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('validation_issue', NEW.fingerprint, 'insert', json_object(
    'fingerprint', NEW.fingerprint, 'rule_key', NEW.rule_key, 'timeline_id', NEW.timeline_id,
    'severity', NEW.severity, 'subject_ids', json(NEW.subject_ids), 'status', NEW.status, 'note', NEW.note));
END;
CREATE TRIGGER validation_issue_rev_upd AFTER UPDATE ON validation_issue
WHEN OLD.fingerprint IS NOT NEW.fingerprint
  OR OLD.rule_key IS NOT NEW.rule_key
  OR OLD.timeline_id IS NOT NEW.timeline_id
  OR OLD.severity IS NOT NEW.severity
  OR OLD.subject_ids IS NOT NEW.subject_ids
  OR OLD.status IS NOT NEW.status
  OR OLD.note IS NOT NEW.note
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('validation_issue', NEW.fingerprint, 'update', json_object(
    'fingerprint', NEW.fingerprint, 'rule_key', NEW.rule_key, 'timeline_id', NEW.timeline_id,
    'severity', NEW.severity, 'subject_ids', json(NEW.subject_ids), 'status', NEW.status, 'note', NEW.note));
END;
CREATE TRIGGER validation_issue_rev_del AFTER DELETE ON validation_issue
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('validation_issue', OLD.fingerprint, 'delete', json_object(
    'fingerprint', OLD.fingerprint, 'rule_key', OLD.rule_key, 'timeline_id', OLD.timeline_id,
    'severity', OLD.severity, 'subject_ids', json(OLD.subject_ids), 'status', OLD.status, 'note', OLD.note));
END;

-- Indexes. Covering relationship indexes: without them SQLite 3.35 chose an AUTOMATIC index after ANALYZE
-- and graph traversal went from 0.2 ms to ~800 ms (M0 feasibility report).
CREATE INDEX entity_type_parent_idx ON entity_type(parent_type_id);
CREATE INDEX entity_type_id_idx ON entity(type_id);
CREATE INDEX entity_version_timeline_idx ON entity_version(timeline_id);
CREATE INDEX entity_tag_tag_idx ON entity_tag(tag_id);
CREATE INDEX rel_source_idx ON relationship(source_id, type_id, target_id);
CREATE INDEX rel_target_idx ON relationship(target_id, type_id, source_id);
CREATE INDEX rel_timeline_idx ON relationship(timeline_id);
CREATE INDEX assertion_entity_idx ON assertion(entity_id, field_key);
CREATE INDEX assertion_timeline_idx ON assertion(timeline_id);
CREATE INDEX reference_target_idx ON reference(target_id);
CREATE INDEX validation_issue_timeline_idx ON validation_issue(timeline_id);

-- Full-text search. rowid = entity_version.vid, so every sync trigger touches the index by rowid.
CREATE VIRTUAL TABLE entity_fts USING fts5(name, aliases, summary, body_md,
                                           tokenize = 'unicode61 remove_diacritics 2');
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

-- Built-in data. Canon statuses are data: they can be relabelled and authors can add their own.
INSERT INTO canon_status(key, label, counts_as_fact, builtin) VALUES
  ('draft', 'Draft', 0, 1), ('proposed', 'Proposed', 0, 1), ('canon', 'Canon', 1, 1),
  ('disputed', 'Disputed', 0, 1), ('non_canon', 'Non-canon', 0, 1), ('superseded', 'Superseded', 0, 1);
INSERT INTO timeline(id, name, kind) VALUES ('canon', 'Canon', 'canon');
