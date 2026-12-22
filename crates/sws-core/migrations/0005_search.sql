-- Search (#11): the index leaves out the addresses of links between entries (swu://entity/<id>), which the
-- author never sees. With them, "entity" would find every article that has a link.
DROP TRIGGER entity_fts_ins;
DROP TRIGGER entity_fts_upd;
CREATE TRIGGER entity_fts_ins AFTER INSERT ON entity_version BEGIN
  INSERT INTO entity_fts(rowid, name, aliases, summary, body_md) VALUES (NEW.vid, NEW.name,
    coalesce((SELECT group_concat(alias, ' ') FROM entity_alias WHERE entity_id = NEW.entity_id), ''),
    NEW.summary,
    (WITH RECURSIVE s(done, rest) AS (
      SELECT '', NEW.body_md
      UNION ALL
      SELECT done || substr(rest, 1, instr(rest, 'swu://') - 1),
             ltrim(substr(rest, instr(rest, 'swu://') + 6),
                   'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_/?=&%.')
      FROM s WHERE instr(rest, 'swu://'))
    SELECT done || rest FROM s WHERE NOT instr(rest, 'swu://')));
END;
CREATE TRIGGER entity_fts_upd AFTER UPDATE OF name, summary, body_md ON entity_version BEGIN
  UPDATE entity_fts SET name = NEW.name, summary = NEW.summary, body_md =
    (WITH RECURSIVE s(done, rest) AS (
      SELECT '', NEW.body_md
      UNION ALL
      SELECT done || substr(rest, 1, instr(rest, 'swu://') - 1),
             ltrim(substr(rest, instr(rest, 'swu://') + 6),
                   'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_/?=&%.')
      FROM s WHERE instr(rest, 'swu://'))
    SELECT done || rest FROM s WHERE NOT instr(rest, 'swu://'))
  WHERE rowid = NEW.vid;
END;
-- Runs the new trigger for every article that has such a link; the history is left alone, as nothing changes.
UPDATE entity_version SET body_md = body_md WHERE instr(body_md, 'swu://');
