-- Pictures and files attached to entries (#24). They belong to the entry in every timeline, like tags. The
-- files are `asset` rows; one that is no picture has the extension 'bin' and no width or height.
CREATE TABLE attachment (
  entity_id  TEXT NOT NULL REFERENCES entity(id) ON DELETE CASCADE,
  sha256     TEXT NOT NULL REFERENCES asset(sha256) ON DELETE RESTRICT,
  name       TEXT NOT NULL CHECK (trim(name) <> ''),
  caption    TEXT NOT NULL DEFAULT '',
  position   INTEGER NOT NULL CHECK (typeof(position) = 'integer'),
  PRIMARY KEY (entity_id, sha256)
);
CREATE TRIGGER attachment_rev_ins AFTER INSERT ON attachment
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('attachment', json_array(NEW.entity_id, NEW.sha256), 'insert', json_object(
    'entity_id', NEW.entity_id, 'sha256', NEW.sha256, 'name', NEW.name, 'caption', NEW.caption, 'position', NEW.position));
END;
CREATE TRIGGER attachment_rev_upd AFTER UPDATE ON attachment
WHEN OLD.entity_id IS NOT NEW.entity_id
  OR OLD.sha256 IS NOT NEW.sha256
  OR OLD.name IS NOT NEW.name
  OR OLD.caption IS NOT NEW.caption
  OR OLD.position IS NOT NEW.position
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('attachment', json_array(NEW.entity_id, NEW.sha256), 'update', json_object(
    'entity_id', NEW.entity_id, 'sha256', NEW.sha256, 'name', NEW.name, 'caption', NEW.caption, 'position', NEW.position));
END;
CREATE TRIGGER attachment_rev_del AFTER DELETE ON attachment
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('attachment', json_array(OLD.entity_id, OLD.sha256), 'delete', json_object(
    'entity_id', OLD.entity_id, 'sha256', OLD.sha256, 'name', OLD.name, 'caption', OLD.caption, 'position', OLD.position));
END;

CREATE INDEX attachment_asset_idx ON attachment(sha256);
