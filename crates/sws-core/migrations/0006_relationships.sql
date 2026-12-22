-- Relationships (#21): a name, wording and limits for each kind; a short status and notes for each relationship.
-- Columns are added, no table is made anew. The triggers come off first, so that filling in the names isn't logged
-- as the author's change.
DROP TRIGGER relationship_type_rev_ins;
DROP TRIGGER relationship_type_rev_upd;
DROP TRIGGER relationship_type_rev_del;
DROP TRIGGER relationship_rev_ins;
DROP TRIGGER relationship_rev_upd;
DROP TRIGGER relationship_rev_del;

-- wording: {"forward_past": "ruled", "inverse_past": "was ruled by", "by_field": {"field": "<field id>",
--   "words": {"<choice key>": {"forward": "mother of", "inverse": "daughter of"}}}}; every part may be missing.
ALTER TABLE relationship_type ADD COLUMN name TEXT NOT NULL DEFAULT '';
ALTER TABLE relationship_type ADD COLUMN wording TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(wording));
-- How many sources one target may have at one moment, and the other way round. NULL is any number.
ALTER TABLE relationship_type ADD COLUMN max_sources INTEGER CHECK (max_sources > 0);
ALTER TABLE relationship_type ADD COLUMN max_targets INTEGER CHECK (max_targets > 0);
UPDATE relationship_type SET name = forward_label;
ALTER TABLE relationship ADD COLUMN status TEXT NOT NULL DEFAULT '';
ALTER TABLE relationship ADD COLUMN notes TEXT NOT NULL DEFAULT '';

CREATE TRIGGER relationship_type_rev_ins AFTER INSERT ON relationship_type
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship_type', NEW.id, 'insert', json_object(
    'id', NEW.id, 'key', NEW.key, 'forward_label', NEW.forward_label, 'inverse_label', NEW.inverse_label,
    'directed', NEW.directed, 'acyclic', NEW.acyclic, 'source_must_exist', NEW.source_must_exist,
    'target_must_exist', NEW.target_must_exist, 'allowed_source_types', json(NEW.allowed_source_types),
    'allowed_target_types', json(NEW.allowed_target_types),
    'metadata_schema_json', json(NEW.metadata_schema_json),
    'name', NEW.name, 'wording', json(NEW.wording), 'max_sources', NEW.max_sources, 'max_targets', NEW.max_targets));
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
  OR OLD.name IS NOT NEW.name
  OR OLD.wording IS NOT NEW.wording
  OR OLD.max_sources IS NOT NEW.max_sources
  OR OLD.max_targets IS NOT NEW.max_targets
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship_type', NEW.id, 'update', json_object(
    'id', NEW.id, 'key', NEW.key, 'forward_label', NEW.forward_label, 'inverse_label', NEW.inverse_label,
    'directed', NEW.directed, 'acyclic', NEW.acyclic, 'source_must_exist', NEW.source_must_exist,
    'target_must_exist', NEW.target_must_exist, 'allowed_source_types', json(NEW.allowed_source_types),
    'allowed_target_types', json(NEW.allowed_target_types),
    'metadata_schema_json', json(NEW.metadata_schema_json),
    'name', NEW.name, 'wording', json(NEW.wording), 'max_sources', NEW.max_sources, 'max_targets', NEW.max_targets));
END;
CREATE TRIGGER relationship_type_rev_del AFTER DELETE ON relationship_type
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship_type', OLD.id, 'delete', json_object(
    'id', OLD.id, 'key', OLD.key, 'forward_label', OLD.forward_label, 'inverse_label', OLD.inverse_label,
    'directed', OLD.directed, 'acyclic', OLD.acyclic, 'source_must_exist', OLD.source_must_exist,
    'target_must_exist', OLD.target_must_exist, 'allowed_source_types', json(OLD.allowed_source_types),
    'allowed_target_types', json(OLD.allowed_target_types),
    'metadata_schema_json', json(OLD.metadata_schema_json),
    'name', OLD.name, 'wording', json(OLD.wording), 'max_sources', OLD.max_sources, 'max_targets', OLD.max_targets));
END;

CREATE TRIGGER relationship_rev_ins AFTER INSERT ON relationship
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship', NEW.vid, 'insert', json_object(
    'vid', NEW.vid, 'lineage_id', NEW.lineage_id, 'timeline_id', NEW.timeline_id, 'type_id', NEW.type_id,
    'source_id', NEW.source_id, 'target_id', NEW.target_id, 'valid_from_lo', NEW.valid_from_lo,
    'valid_from_hi', NEW.valid_from_hi, 'valid_to_lo', NEW.valid_to_lo, 'valid_to_hi', NEW.valid_to_hi,
    'dates_meta', json(NEW.dates_meta), 'strength', NEW.strength, 'canon_status', NEW.canon_status,
    'perspective_id', NEW.perspective_id, 'source_ref', NEW.source_ref, 'metadata', json(NEW.metadata),
    'tombstone', NEW.tombstone,
    'status', NEW.status, 'notes', NEW.notes));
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
  OR OLD.status IS NOT NEW.status
  OR OLD.notes IS NOT NEW.notes
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship', NEW.vid, 'update', json_object(
    'vid', NEW.vid, 'lineage_id', NEW.lineage_id, 'timeline_id', NEW.timeline_id, 'type_id', NEW.type_id,
    'source_id', NEW.source_id, 'target_id', NEW.target_id, 'valid_from_lo', NEW.valid_from_lo,
    'valid_from_hi', NEW.valid_from_hi, 'valid_to_lo', NEW.valid_to_lo, 'valid_to_hi', NEW.valid_to_hi,
    'dates_meta', json(NEW.dates_meta), 'strength', NEW.strength, 'canon_status', NEW.canon_status,
    'perspective_id', NEW.perspective_id, 'source_ref', NEW.source_ref, 'metadata', json(NEW.metadata),
    'tombstone', NEW.tombstone,
    'status', NEW.status, 'notes', NEW.notes));
END;
CREATE TRIGGER relationship_rev_del AFTER DELETE ON relationship
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('relationship', OLD.vid, 'delete', json_object(
    'vid', OLD.vid, 'lineage_id', OLD.lineage_id, 'timeline_id', OLD.timeline_id, 'type_id', OLD.type_id,
    'source_id', OLD.source_id, 'target_id', OLD.target_id, 'valid_from_lo', OLD.valid_from_lo,
    'valid_from_hi', OLD.valid_from_hi, 'valid_to_lo', OLD.valid_to_lo, 'valid_to_hi', OLD.valid_to_hi,
    'dates_meta', json(OLD.dates_meta), 'strength', OLD.strength, 'canon_status', OLD.canon_status,
    'perspective_id', OLD.perspective_id, 'source_ref', OLD.source_ref, 'metadata', json(OLD.metadata),
    'tombstone', OLD.tombstone,
    'status', OLD.status, 'notes', OLD.notes));
END;

-- The history of an entry's page finds its relationships by either end, removed ones too.
CREATE INDEX revision_rel_source_idx ON revision(state ->> 'source_id') WHERE record_kind = 'relationship';
CREATE INDEX revision_rel_target_idx ON revision(state ->> 'target_id') WHERE record_kind = 'relationship';
-- How often each kind is used, and whether it still is when it is deleted.
CREATE INDEX rel_type_idx ON relationship(type_id, lineage_id);
