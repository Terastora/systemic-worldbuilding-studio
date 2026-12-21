-- M0 feasibility spike: provisional per-universe schema (THROWAWAY).
-- Validates the provisional data model in docs/architecture/data-model.md.
-- Not the production schema: production migrations are written in M1.
--
-- Conventions
--   * ids are UUIDv7 strings (time-ordered, merge-safe); never reused, never derived from names.
--   * Fictional time is an int64 "tick" = 1 second on the universe's internal timeline.
--     Every date is an interval [lo, hi] expressing uncertainty; NULL bound = unbounded.
--   * timeline_id: which timeline a record belongs to ('canon' is the main timeline).
--   * perspective_id: NULL = objective world fact; otherwise the in-world source that claims it.

PRAGMA foreign_keys = ON;

CREATE TABLE universe_meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE timeline (
  id                 TEXT PRIMARY KEY,
  name               TEXT NOT NULL,
  kind               TEXT NOT NULL CHECK (kind IN ('canon', 'alternate')),
  parent_id          TEXT REFERENCES timeline(id) ON DELETE RESTRICT,
  diverges_at        INTEGER,               -- tick; records of the parent starting at/after this are not inherited
  CHECK ((kind = 'canon') = (parent_id IS NULL))
);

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

CREATE TABLE entity (
  id             TEXT PRIMARY KEY,
  type_id        TEXT NOT NULL REFERENCES entity_type(id) ON DELETE RESTRICT,
  name           TEXT NOT NULL,
  summary        TEXT NOT NULL DEFAULT '',
  body_md        TEXT NOT NULL DEFAULT '',   -- encyclopedia text; entity links are [label](swu://entity/<id>)
  attributes     TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(attributes)),  -- timeless/default values
  schema_version INTEGER NOT NULL DEFAULT 1,
  canon_status   TEXT NOT NULL DEFAULT 'draft' CHECK (canon_status IN
                 ('draft','proposed','canon','disputed','non_canon','archived','superseded')),
  timeline_id    TEXT NOT NULL DEFAULT 'canon' REFERENCES timeline(id) ON DELETE RESTRICT,
  overrides_id   TEXT REFERENCES entity(id) ON DELETE RESTRICT,  -- alternate-timeline replacement of a parent record
  -- existence interval (lifespan / founding-dissolution / event span)
  exists_from_lo INTEGER, exists_from_hi INTEGER,
  exists_to_lo   INTEGER, exists_to_hi   INTEGER,
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX entity_type_idx ON entity(timeline_id, type_id);
CREATE INDEX entity_overrides_idx ON entity(overrides_id) WHERE overrides_id IS NOT NULL;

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
  id            TEXT PRIMARY KEY,
  key           TEXT NOT NULL UNIQUE,
  forward_label TEXT NOT NULL,             -- "rules"
  inverse_label TEXT NOT NULL,             -- "ruled by"
  directed      INTEGER NOT NULL DEFAULT 1,
  acyclic       INTEGER NOT NULL DEFAULT 0,  -- e.g. descends_from, part_of
  metadata_schema_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(metadata_schema_json))
);

CREATE TABLE relationship (
  id             TEXT PRIMARY KEY,
  type_id        TEXT NOT NULL REFERENCES relationship_type(id) ON DELETE RESTRICT,
  source_id      TEXT NOT NULL REFERENCES entity(id) ON DELETE RESTRICT,
  target_id      TEXT NOT NULL REFERENCES entity(id) ON DELETE RESTRICT,
  valid_from_lo  INTEGER, valid_from_hi INTEGER,
  valid_to_lo    INTEGER, valid_to_hi   INTEGER,
  strength       REAL,
  canon_status   TEXT NOT NULL DEFAULT 'draft' CHECK (canon_status IN
                 ('draft','proposed','canon','disputed','non_canon','archived','superseded')),
  timeline_id    TEXT NOT NULL DEFAULT 'canon' REFERENCES timeline(id) ON DELETE RESTRICT,
  overrides_id   TEXT REFERENCES relationship(id) ON DELETE RESTRICT,
  tombstone      INTEGER NOT NULL DEFAULT 0,   -- alternate timeline: "this inherited record does not exist here"
  perspective_id TEXT REFERENCES entity(id) ON DELETE RESTRICT,
  source_ref     TEXT,                          -- provenance, e.g. scenario://<id>/event/<id>
  metadata       TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(metadata))
);
-- Covering indexes: without target/source in the index, SQLite 3.35 chose a per-query
-- AUTOMATIC index after ANALYZE and graph traversal went from 0.2 ms to ~800 ms (see feasibility report).
CREATE INDEX rel_source_idx ON relationship(source_id, type_id, target_id);
CREATE INDEX rel_target_idx ON relationship(target_id, type_id, source_id);
CREATE INDEX rel_time_idx   ON relationship(timeline_id, type_id, valid_from_lo);
CREATE INDEX rel_overrides_idx ON relationship(overrides_id) WHERE overrides_id IS NOT NULL;

-- Time-varying attribute values ("population was X between A and B").
CREATE TABLE assertion (
  id             TEXT PRIMARY KEY,
  entity_id      TEXT NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
  field_key      TEXT NOT NULL,
  value          TEXT NOT NULL CHECK (json_valid(value)),
  valid_from_lo  INTEGER, valid_from_hi INTEGER,
  valid_to_lo    INTEGER, valid_to_hi   INTEGER,
  canon_status   TEXT NOT NULL DEFAULT 'draft',
  timeline_id    TEXT NOT NULL DEFAULT 'canon' REFERENCES timeline(id) ON DELETE RESTRICT,
  perspective_id TEXT REFERENCES entity(id) ON DELETE RESTRICT,
  source_ref     TEXT
);
CREATE INDEX assertion_idx ON assertion(entity_id, field_key, timeline_id);

-- Every id-based reference that is not a relationship: body links and reference-typed attribute fields.
-- Maintained by the application on save; gives backlinks and referential integrity for JSON fields.
CREATE TABLE reference (
  source_id TEXT NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
  target_id TEXT NOT NULL REFERENCES entity(id) ON DELETE RESTRICT,
  kind      TEXT NOT NULL CHECK (kind IN ('body_link','field')),
  field_key TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (source_id, target_id, kind, field_key)
);
CREATE INDEX reference_target_idx ON reference(target_id);

-- Transaction time: append-only real-world revision log.
CREATE TABLE revision (
  seq         INTEGER PRIMARY KEY AUTOINCREMENT,
  record_kind TEXT NOT NULL,
  record_id   TEXT NOT NULL,
  prior_state TEXT CHECK (prior_state IS NULL OR json_valid(prior_state)),  -- NULL = record created
  changed_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);
CREATE INDEX revision_record_idx ON revision(record_kind, record_id, seq);

CREATE TRIGGER entity_revision AFTER UPDATE ON entity BEGIN
  INSERT INTO revision(record_kind, record_id, prior_state)
  VALUES ('entity', OLD.id, json_object(
    'type_id', OLD.type_id, 'name', OLD.name, 'summary', OLD.summary, 'body_md', OLD.body_md,
    'attributes', json(OLD.attributes), 'canon_status', OLD.canon_status, 'updated_at', OLD.updated_at));
END;

-- Full-text search over names, aliases and text.
CREATE VIRTUAL TABLE entity_fts USING fts5(entity_id UNINDEXED, name, aliases, summary, body_md,
                                           tokenize = 'unicode61 remove_diacritics 2');

CREATE TRIGGER entity_fts_ins AFTER INSERT ON entity BEGIN
  INSERT INTO entity_fts(entity_id, name, aliases, summary, body_md)
  VALUES (NEW.id, NEW.name, '', NEW.summary, NEW.body_md);
END;
CREATE TRIGGER entity_fts_upd AFTER UPDATE OF name, summary, body_md ON entity BEGIN
  UPDATE entity_fts SET name = NEW.name, summary = NEW.summary, body_md = NEW.body_md
  WHERE entity_id = NEW.id;
END;
CREATE TRIGGER entity_fts_del AFTER DELETE ON entity BEGIN
  DELETE FROM entity_fts WHERE entity_id = OLD.id;
END;
CREATE TRIGGER alias_fts_ins AFTER INSERT ON entity_alias BEGIN
  UPDATE entity_fts SET aliases = (SELECT group_concat(alias, ' ') FROM entity_alias WHERE entity_id = NEW.entity_id)
  WHERE entity_id = NEW.entity_id;
END;

-- Continuity findings persist so that acknowledgements/overrides survive re-validation.
CREATE TABLE validation_issue (
  fingerprint TEXT PRIMARY KEY,            -- rule key + subject ids, stable across runs
  rule_key    TEXT NOT NULL,
  severity    TEXT NOT NULL CHECK (severity IN ('error','warning','info')),
  subject_ids TEXT NOT NULL CHECK (json_valid(subject_ids)),
  status      TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open','acknowledged','overridden','resolved')),
  note        TEXT NOT NULL DEFAULT ''
);

INSERT INTO timeline(id, name, kind) VALUES ('canon', 'Canon', 'canon');
