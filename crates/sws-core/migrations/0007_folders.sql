-- Folders the author sorts entries into. They belong to the entries in every timeline, like tags.
CREATE TABLE folder (
  id         TEXT PRIMARY KEY,
  name       TEXT NOT NULL CHECK (trim(name) <> ''),
  parent_id  TEXT REFERENCES folder(id) ON DELETE RESTRICT
);
CREATE TRIGGER folder_rev_ins AFTER INSERT ON folder
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('folder', NEW.id, 'insert', json_object(
    'id', NEW.id, 'name', NEW.name, 'parent_id', NEW.parent_id));
END;
CREATE TRIGGER folder_rev_upd AFTER UPDATE ON folder
WHEN OLD.id IS NOT NEW.id
  OR OLD.name IS NOT NEW.name
  OR OLD.parent_id IS NOT NEW.parent_id
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('folder', NEW.id, 'update', json_object(
    'id', NEW.id, 'name', NEW.name, 'parent_id', NEW.parent_id));
END;
CREATE TRIGGER folder_rev_del AFTER DELETE ON folder
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('folder', OLD.id, 'delete', json_object(
    'id', OLD.id, 'name', OLD.name, 'parent_id', OLD.parent_id));
END;

-- An entry without a row is in no folder.
CREATE TABLE entity_folder (
  entity_id  TEXT PRIMARY KEY REFERENCES entity(id) ON DELETE CASCADE,
  folder_id  TEXT NOT NULL REFERENCES folder(id) ON DELETE RESTRICT
);
CREATE TRIGGER entity_folder_rev_ins AFTER INSERT ON entity_folder
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_folder', NEW.entity_id, 'insert', json_object(
    'entity_id', NEW.entity_id, 'folder_id', NEW.folder_id));
END;
CREATE TRIGGER entity_folder_rev_upd AFTER UPDATE ON entity_folder
WHEN OLD.entity_id IS NOT NEW.entity_id
  OR OLD.folder_id IS NOT NEW.folder_id
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_folder', NEW.entity_id, 'update', json_object(
    'entity_id', NEW.entity_id, 'folder_id', NEW.folder_id));
END;
CREATE TRIGGER entity_folder_rev_del AFTER DELETE ON entity_folder
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('entity_folder', OLD.entity_id, 'delete', json_object(
    'entity_id', OLD.entity_id, 'folder_id', OLD.folder_id));
END;

CREATE INDEX folder_parent_idx ON folder(parent_id);
CREATE INDEX entity_folder_idx ON entity_folder(folder_id);
