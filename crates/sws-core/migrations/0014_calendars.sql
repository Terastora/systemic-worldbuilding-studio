-- Calendars (#25). A calendar is saved, checked and undone as a whole, so all of it is in `definition`.
-- `universe_meta.default_calendar` names the main one.
-- The rest of this step is in src/seconds.rs: every stored date goes from days to seconds and gets the calendar its
-- words were read with.
CREATE TABLE calendar (
  id         TEXT PRIMARY KEY,
  name       TEXT NOT NULL CHECK (trim(name) <> ''),
  definition TEXT NOT NULL CHECK (json_valid(definition))
);
CREATE TRIGGER calendar_rev_ins AFTER INSERT ON calendar
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('calendar', NEW.id, 'insert', json_object(
    'id', NEW.id, 'name', NEW.name, 'definition', json(NEW.definition)));
END;
CREATE TRIGGER calendar_rev_upd AFTER UPDATE ON calendar
WHEN OLD.id IS NOT NEW.id
  OR OLD.name IS NOT NEW.name
  OR OLD.definition IS NOT NEW.definition
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('calendar', NEW.id, 'update', json_object(
    'id', NEW.id, 'name', NEW.name, 'definition', json(NEW.definition)));
END;
CREATE TRIGGER calendar_rev_del AFTER DELETE ON calendar
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('calendar', OLD.id, 'delete', json_object(
    'id', OLD.id, 'name', OLD.name, 'definition', json(OLD.definition)));
END;
