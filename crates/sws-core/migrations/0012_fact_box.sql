-- The fact box of an entry (#19).
-- box_caption: the text under its pictures, in Markdown with links to entries; '' shows the pictures' own captions.
-- author_notes: what the author notes for themselves (#19). Nothing reads or writes it yet; it comes now so that the
-- triggers below are made anew only once.
-- The headings of the box are `group` of the fields in entity_type.schema_json.
ALTER TABLE entity_version ADD COLUMN box_caption TEXT NOT NULL DEFAULT '';
ALTER TABLE entity_version ADD COLUMN author_notes TEXT NOT NULL DEFAULT '';

DROP TRIGGER entity_version_rev_ins;
CREATE TRIGGER entity_version_rev_ins AFTER INSERT ON entity_version
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_version', NEW.vid, 'insert', json_object(
    'vid', NEW.vid, 'entity_id', NEW.entity_id, 'timeline_id', NEW.timeline_id, 'name', NEW.name,
    'summary', NEW.summary, 'body_md', NEW.body_md, 'attributes', json(NEW.attributes),
    'schema_version', NEW.schema_version, 'canon_status', NEW.canon_status,
    'exists_from_lo', NEW.exists_from_lo, 'exists_from_hi', NEW.exists_from_hi,
    'exists_to_lo', NEW.exists_to_lo, 'exists_to_hi', NEW.exists_to_hi, 'dates_meta', json(NEW.dates_meta),
    'perspective_id', NEW.perspective_id, 'source_ref', NEW.source_ref, 'tombstone', NEW.tombstone,
    'updated_at', NEW.updated_at,
    'box_caption', NEW.box_caption, 'author_notes', NEW.author_notes));
END;

DROP TRIGGER entity_version_rev_upd;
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
  OR OLD.box_caption IS NOT NEW.box_caption
  OR OLD.author_notes IS NOT NEW.author_notes
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_version', NEW.vid, 'update', json_object(
    'vid', NEW.vid, 'entity_id', NEW.entity_id, 'timeline_id', NEW.timeline_id, 'name', NEW.name,
    'summary', NEW.summary, 'body_md', NEW.body_md, 'attributes', json(NEW.attributes),
    'schema_version', NEW.schema_version, 'canon_status', NEW.canon_status,
    'exists_from_lo', NEW.exists_from_lo, 'exists_from_hi', NEW.exists_from_hi,
    'exists_to_lo', NEW.exists_to_lo, 'exists_to_hi', NEW.exists_to_hi, 'dates_meta', json(NEW.dates_meta),
    'perspective_id', NEW.perspective_id, 'source_ref', NEW.source_ref, 'tombstone', NEW.tombstone,
    'updated_at', NEW.updated_at,
    'box_caption', NEW.box_caption, 'author_notes', NEW.author_notes));
END;

DROP TRIGGER entity_version_rev_del;
CREATE TRIGGER entity_version_rev_del AFTER DELETE ON entity_version
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_version', OLD.vid, 'delete', json_object(
    'vid', OLD.vid, 'entity_id', OLD.entity_id, 'timeline_id', OLD.timeline_id, 'name', OLD.name,
    'summary', OLD.summary, 'body_md', OLD.body_md, 'attributes', json(OLD.attributes),
    'schema_version', OLD.schema_version, 'canon_status', OLD.canon_status,
    'exists_from_lo', OLD.exists_from_lo, 'exists_from_hi', OLD.exists_from_hi,
    'exists_to_lo', OLD.exists_to_lo, 'exists_to_hi', OLD.exists_to_hi, 'dates_meta', json(OLD.dates_meta),
    'perspective_id', OLD.perspective_id, 'source_ref', OLD.source_ref, 'tombstone', OLD.tombstone,
    'updated_at', OLD.updated_at,
    'box_caption', OLD.box_caption, 'author_notes', OLD.author_notes));
END;
