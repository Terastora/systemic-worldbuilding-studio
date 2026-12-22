-- Pictures the author adds (#24). Files live in assets/<first two hex digits>/<sha256>.<ext>; the same
-- file is stored once. `picture` says which one a page and its card show.
CREATE TABLE asset (
  sha256    TEXT PRIMARY KEY CHECK (length(sha256) = 64),
  ext       TEXT NOT NULL,
  filename  TEXT NOT NULL,
  bytes     INTEGER NOT NULL,
  width     INTEGER NOT NULL,
  height    INTEGER NOT NULL
);
CREATE TRIGGER asset_rev_ins AFTER INSERT ON asset
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('asset', NEW.sha256, 'insert', json_object(
    'sha256', NEW.sha256, 'ext', NEW.ext, 'filename', NEW.filename, 'bytes', NEW.bytes,
    'width', NEW.width, 'height', NEW.height));
END;
CREATE TRIGGER asset_rev_upd AFTER UPDATE ON asset
WHEN OLD.sha256 IS NOT NEW.sha256
  OR OLD.ext IS NOT NEW.ext
  OR OLD.filename IS NOT NEW.filename
  OR OLD.bytes IS NOT NEW.bytes
  OR OLD.width IS NOT NEW.width
  OR OLD.height IS NOT NEW.height
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('asset', NEW.sha256, 'update', json_object(
    'sha256', NEW.sha256, 'ext', NEW.ext, 'filename', NEW.filename, 'bytes', NEW.bytes,
    'width', NEW.width, 'height', NEW.height));
END;
CREATE TRIGGER asset_rev_del AFTER DELETE ON asset
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('asset', OLD.sha256, 'delete', json_object(
    'sha256', OLD.sha256, 'ext', OLD.ext, 'filename', OLD.filename, 'bytes', OLD.bytes,
    'width', OLD.width, 'height', OLD.height));
END;

-- owner: 'universe', 'type:<entity_type id>' or 'entry:<entity id>'.
CREATE TABLE picture (
  owner   TEXT PRIMARY KEY,
  sha256  TEXT NOT NULL REFERENCES asset(sha256) ON DELETE RESTRICT
);
CREATE TRIGGER picture_rev_ins AFTER INSERT ON picture
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('picture', NEW.owner, 'insert',
    json_object('owner', NEW.owner, 'sha256', NEW.sha256));
END;
CREATE TRIGGER picture_rev_upd AFTER UPDATE ON picture
WHEN OLD.owner IS NOT NEW.owner
  OR OLD.sha256 IS NOT NEW.sha256
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('picture', NEW.owner, 'update',
    json_object('owner', NEW.owner, 'sha256', NEW.sha256));
END;
CREATE TRIGGER picture_rev_del AFTER DELETE ON picture
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('picture', OLD.owner, 'delete',
    json_object('owner', OLD.owner, 'sha256', OLD.sha256));
END;
-- A deleted type or entry takes its picture row with it; the file stays and is reported as unused.
CREATE TRIGGER picture_type_gone AFTER DELETE ON entity_type
BEGIN
  DELETE FROM picture WHERE owner = 'type:' || OLD.id;
END;
CREATE TRIGGER picture_entry_gone AFTER DELETE ON entity
BEGIN
  DELETE FROM picture WHERE owner = 'entry:' || OLD.id;
END;
