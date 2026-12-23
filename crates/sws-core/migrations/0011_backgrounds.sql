-- Backgrounds and the position of pictures (#24). A page's background is a picture of its own: the owners
-- 'background:universe', 'background:type:<entity_type id>' and 'background:entry:<entity id>' in `picture`.
-- One without a file (sha256 NULL) is the drawn map, chosen on purpose: nothing else is shown in its place.
-- framing: JSON, where a picture stands in its frames: {"all": [x, y, size], "card": ..., "round": ..., "box": ...,
-- "header": ...}; '{}' is the usual look. See `Framing` in pictures.rs.
-- in_box: 1 if the attached picture is shown in the entry's fact box.
-- `picture` is made anew: SQLite can't take NOT NULL from a column. The triggers that name it go first and come back below.
DROP TRIGGER picture_type_gone;
DROP TRIGGER picture_entry_gone;
CREATE TABLE picture_new (
  owner   TEXT PRIMARY KEY,
  sha256  TEXT REFERENCES asset(sha256) ON DELETE RESTRICT,
  framing TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(framing)),
  CHECK (sha256 IS NOT NULL OR owner GLOB 'background:*')
);
INSERT INTO picture_new(owner, sha256) SELECT owner, sha256 FROM picture;
DROP TABLE picture;
ALTER TABLE picture_new RENAME TO picture;
ALTER TABLE attachment ADD COLUMN framing TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(framing));
ALTER TABLE attachment ADD COLUMN in_box INTEGER NOT NULL DEFAULT 0 CHECK (in_box IN (0, 1));

CREATE TRIGGER picture_rev_ins AFTER INSERT ON picture
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('picture', NEW.owner, 'insert', json_object(
    'owner', NEW.owner, 'sha256', NEW.sha256, 'framing', NEW.framing));
END;
CREATE TRIGGER picture_rev_upd AFTER UPDATE ON picture
WHEN OLD.owner IS NOT NEW.owner
  OR OLD.sha256 IS NOT NEW.sha256
  OR OLD.framing IS NOT NEW.framing
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('picture', NEW.owner, 'update', json_object(
    'owner', NEW.owner, 'sha256', NEW.sha256, 'framing', NEW.framing));
END;
CREATE TRIGGER picture_rev_del AFTER DELETE ON picture
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('picture', OLD.owner, 'delete', json_object(
    'owner', OLD.owner, 'sha256', OLD.sha256, 'framing', OLD.framing));
END;
DROP TRIGGER attachment_rev_ins;
CREATE TRIGGER attachment_rev_ins AFTER INSERT ON attachment
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('attachment', json_array(NEW.entity_id, NEW.sha256), 'insert', json_object(
    'entity_id', NEW.entity_id, 'sha256', NEW.sha256, 'name', NEW.name, 'caption', NEW.caption, 'position', NEW.position, 'framing', NEW.framing, 'in_box', NEW.in_box));
END;
DROP TRIGGER attachment_rev_upd;
CREATE TRIGGER attachment_rev_upd AFTER UPDATE ON attachment
WHEN OLD.entity_id IS NOT NEW.entity_id
  OR OLD.sha256 IS NOT NEW.sha256
  OR OLD.name IS NOT NEW.name
  OR OLD.caption IS NOT NEW.caption
  OR OLD.position IS NOT NEW.position
  OR OLD.framing IS NOT NEW.framing
  OR OLD.in_box IS NOT NEW.in_box
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('attachment', json_array(NEW.entity_id, NEW.sha256), 'update', json_object(
    'entity_id', NEW.entity_id, 'sha256', NEW.sha256, 'name', NEW.name, 'caption', NEW.caption, 'position', NEW.position, 'framing', NEW.framing, 'in_box', NEW.in_box));
END;
DROP TRIGGER attachment_rev_del;
CREATE TRIGGER attachment_rev_del AFTER DELETE ON attachment
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('attachment', json_array(OLD.entity_id, OLD.sha256), 'delete', json_object(
    'entity_id', OLD.entity_id, 'sha256', OLD.sha256, 'name', OLD.name, 'caption', OLD.caption, 'position', OLD.position, 'framing', OLD.framing, 'in_box', OLD.in_box));
END;

-- A deleted type or entry takes its background with it too.
CREATE TRIGGER picture_type_gone AFTER DELETE ON entity_type
BEGIN
  DELETE FROM picture WHERE owner IN ('type:' || OLD.id, 'background:type:' || OLD.id);
END;
CREATE TRIGGER picture_entry_gone AFTER DELETE ON entity
BEGIN
  DELETE FROM picture WHERE owner IN ('entry:' || OLD.id, 'background:entry:' || OLD.id);
END;
