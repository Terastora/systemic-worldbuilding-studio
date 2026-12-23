-- Saved views of the chart of ties (#22): what to follow, not where. A kind of relationship in `body` may be
-- gone; it then matches nothing.
CREATE TABLE saved_query (
  id    TEXT PRIMARY KEY,
  kind  TEXT NOT NULL, -- 'graph' so far; checked by the app, as a CHECK can't be widened without a new table
  name  TEXT NOT NULL CHECK (trim(name) <> ''),
  body  TEXT NOT NULL CHECK (json_valid(body))
);
CREATE TRIGGER saved_query_rev_ins AFTER INSERT ON saved_query
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('saved_query', NEW.id, 'insert', json_object(
    'id', NEW.id, 'kind', NEW.kind, 'name', NEW.name, 'body', json(NEW.body)));
END;
CREATE TRIGGER saved_query_rev_upd AFTER UPDATE ON saved_query
WHEN OLD.id IS NOT NEW.id
  OR OLD.kind IS NOT NEW.kind
  OR OLD.name IS NOT NEW.name
  OR OLD.body IS NOT NEW.body
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('saved_query', NEW.id, 'update', json_object(
    'id', NEW.id, 'kind', NEW.kind, 'name', NEW.name, 'body', json(NEW.body)));
END;
CREATE TRIGGER saved_query_rev_del AFTER DELETE ON saved_query
BEGIN
  INSERT INTO revision(record_kind, record_key, op, state) VALUES ('saved_query', OLD.id, 'delete', json_object(
    'id', OLD.id, 'kind', OLD.kind, 'name', OLD.name, 'body', json(OLD.body)));
END;
