-- Search (#11). The index is made anew:
-- - `prefix`: the first letters of a word are found at once, instead of by going through every word that
--   starts with them;
-- - it leaves out the addresses of links between entries (swu://entity/<id>), which the author never sees.
--   With them, "entity" would find every article that has a link. The text is split at each `swu://` and the
--   rest of the address is trimmed from the start of the part that follows.
DROP TRIGGER entity_fts_ins;
DROP TRIGGER entity_fts_upd;
DROP TABLE entity_fts;
CREATE VIRTUAL TABLE entity_fts USING fts5(name, aliases, summary, body_md,
                                           tokenize = 'unicode61 remove_diacritics 2', prefix = '1 2 3');
CREATE TRIGGER entity_fts_ins AFTER INSERT ON entity_version BEGIN
  INSERT INTO entity_fts(rowid, name, aliases, summary, body_md) VALUES (NEW.vid, NEW.name,
    coalesce((SELECT group_concat(alias, ' ') FROM entity_alias WHERE entity_id = NEW.entity_id), ''),
    NEW.summary,
    CASE WHEN instr(NEW.body_md, 'swu://') THEN (
      SELECT group_concat(CASE WHEN p.key THEN ltrim(p.value,
          'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_/?=&%.') ELSE p.value END, '' ORDER BY p.key)
      FROM json_each('[' || replace(json_quote(NEW.body_md), 'swu://', '","') || ']') p) ELSE NEW.body_md END);
END;
CREATE TRIGGER entity_fts_upd AFTER UPDATE OF name, summary, body_md ON entity_version BEGIN
  UPDATE entity_fts SET name = NEW.name, summary = NEW.summary, body_md =
    CASE WHEN instr(NEW.body_md, 'swu://') THEN (
      SELECT group_concat(CASE WHEN p.key THEN ltrim(p.value,
          'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_/?=&%.') ELSE p.value END, '' ORDER BY p.key)
      FROM json_each('[' || replace(json_quote(NEW.body_md), 'swu://', '","') || ']') p) ELSE NEW.body_md END
  WHERE rowid = NEW.vid;
END;
INSERT INTO entity_fts(rowid, name, aliases, summary, body_md)
  SELECT v.vid, v.name, coalesce((SELECT group_concat(alias, ' ') FROM entity_alias WHERE entity_id = v.entity_id), ''),
    v.summary,
    CASE WHEN instr(v.body_md, 'swu://') THEN (
      SELECT group_concat(CASE WHEN p.key THEN ltrim(p.value,
          'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_/?=&%.') ELSE p.value END, '' ORDER BY p.key)
      FROM json_each('[' || replace(json_quote(v.body_md), 'swu://', '","') || ']') p) ELSE v.body_md END
  FROM entity_version v;
