//! Writing entries (#9): create, edit per timeline, aliases, tags, archive and protected deletion.
//! Design: docs/superpowers/specs/2026-12-22-entries-design.md.

use rusqlite::{Connection, OptionalExtension, named_params, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::browse::{LIVE, SUMMARY_COLUMNS};
use crate::dates::{Bounds, unread, whole};
use crate::relationships::object;
use crate::resolve::{Fact, resolved};
use crate::{CoreError, Entry, EntrySummary, FieldDef, FieldError, FieldKind, Universe, links};

/// The parts of an entry to change; `None` leaves a part as it is. `attributes` (the whole object) and
/// `dates_meta` (`{"from": {"entered"}, "to": {...}}`) are JSON text, as `Entry` carries them. Of a date only the
/// words count, and its `calendar` if it names one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EntryPatch {
    #[serde(default)]
    #[ts(optional)]
    pub name: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub summary: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub body_md: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub attributes: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub canon_status: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub dates_meta: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub box_caption: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub sources: Option<String>,
    #[serde(default)]
    #[ts(optional)]
    pub author_notes: Option<String>,
}

/// An entry as saved, with what breaks its type's rules (saved anyway: nothing typed is lost).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SavedEntry {
    pub entry: Entry,
    pub problems: Vec<FieldError>,
    /// Whether an undo put relationships back. They aren't part of `entry`, which may be the same as before.
    #[serde(default)]
    pub relationships_changed: bool,
    /// The names of files a restore had to leave out, because they were deleted since.
    #[serde(default)]
    pub files_gone: Vec<String>,
    /// The labels of fields a restore had a value for, but which are worked out now.
    #[serde(default)]
    pub worked_out_now: Vec<String>,
}

/// Something that still points at an entry, so it can't be deleted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Referrer {
    pub id: String,
    pub name: String,
    pub via: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CanonStatus {
    pub key: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DeleteOutcome {
    pub deleted: bool,
    pub referrers: Vec<Referrer>,
}

pub(crate) fn refused(msg: impl Into<String>) -> CoreError {
    CoreError::Refused(msg.into())
}

pub(crate) fn json_object(
    text: &str,
    what: &str,
) -> Result<serde_json::Map<String, Value>, CoreError> {
    match serde_json::from_str(text) {
        Ok(Value::Object(m)) => Ok(m),
        _ => Err(refused(format!("{what} must be a JSON object"))),
    }
}

/// Distinct, trimmed, non-empty names in their given order.
fn clean(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in names.iter().map(|n| n.trim()) {
        if !n.is_empty() && !out.iter().any(|o| o == n) {
            out.push(n.to_string());
        }
    }
    out
}

/// Entries a link field may point at; with `typed`, only types in the `:types` JSON array.
pub(crate) fn link_targets_sql(typed: bool) -> String {
    let filter = if typed {
        format!(
            "{LIVE} AND x.entity_id IN (SELECT e.id FROM json_each(:types) j CROSS JOIN entity e ON e.type_id = j.value)"
        )
    } else {
        LIVE.to_string()
    };
    format!(
        "SELECT {SUMMARY_COLUMNS} FROM ({}) q ORDER BY q.name COLLATE NOCASE",
        resolved(Fact::Entity, &filter)
    )
}

pub(crate) fn archived_sql() -> String {
    let filter =
        format!("NOT ({LIVE}) AND x.entity_id IN (SELECT id FROM entity WHERE type_id = :type)");
    format!(
        "SELECT {SUMMARY_COLUMNS} FROM ({}) q ORDER BY q.name COLLATE NOCASE",
        resolved(Fact::Entity, &filter)
    )
}

/// Everything that still refers to entity `:id`, other than the entity itself. `+r.source_kind` keeps the
/// planner on the target index; a reference whose source version is gone is listed rather than hidden.
pub(crate) fn referrers_sql() -> String {
    // An entity's name: its canon version's if it has one, else its first.
    const NAME: &str = "(SELECT n.name FROM entity_version n WHERE n.entity_id = other
                         ORDER BY n.timeline_id <> 'canon', n.vid LIMIT 1)";
    format!(
        "SELECT DISTINCT other, coalesce({NAME}, other), via FROM (
           SELECT coalesce(v.entity_id, 'entity_version ' || r.source_id) AS other,
                  CASE r.kind WHEN 'field' THEN iif(r.field_key = '', 'caption of the fact box', 'field ' || r.field_key)
                              WHEN 'body_link' THEN 'link in the text' ELSE r.kind END AS via
           FROM reference r LEFT JOIN entity_version v ON v.vid = CAST(r.source_id AS INTEGER)
           WHERE r.target_id = :id AND +r.source_kind = 'entity_version' AND v.entity_id IS NOT :id
           UNION ALL
           SELECT r.source_kind || ' ' || r.source_id, r.kind FROM reference r
           WHERE r.target_id = :id AND +r.source_kind <> 'entity_version'
           UNION ALL
           SELECT rel.target_id,
                  'relationship ' || (SELECT rt.inverse_label FROM relationship_type rt WHERE rt.id = rel.type_id)
           FROM relationship rel
           WHERE rel.source_id = :id AND rel.target_id <> :id
           UNION ALL
           SELECT rel.source_id, 'relationship ' || (SELECT rt.forward_label FROM relationship_type rt WHERE rt.id = rel.type_id)
           FROM relationship rel
           WHERE rel.target_id = :id AND rel.source_id <> :id
           UNION ALL
           SELECT entity_id, 'perspective' FROM entity_version WHERE perspective_id = :id AND entity_id <> :id
           UNION ALL
           SELECT entity_id, 'perspective' FROM assertion WHERE perspective_id = :id AND entity_id <> :id
           UNION ALL
           SELECT source_id, 'perspective' FROM relationship WHERE perspective_id = :id
           UNION ALL
           SELECT id, 'superseded by this entry' FROM entity WHERE superseded_by = :id AND id <> :id
         ) ORDER BY 2 COLLATE NOCASE"
    )
}

/// The stored texts that link to entity `:id`, with their timelines and where they are: `body_md`, `box_caption` or
/// `$.<field key>`.
pub(crate) fn linking_texts_sql() -> String {
    "SELECT v.vid, v.timeline_id, CASE WHEN r.kind = 'body_link' THEN 'body_md' WHEN r.field_key = '' THEN 'box_caption'
                 ELSE '$.' || r.field_key END,
            CASE WHEN r.kind = 'body_link' THEN v.body_md WHEN r.field_key = '' THEN v.box_caption
                 ELSE coalesce(v.attributes ->> r.field_key, '') END
     FROM reference r JOIN entity_version v ON v.vid = CAST(r.source_id AS INTEGER)
     WHERE r.target_id = :id AND +r.source_kind = 'entity_version' AND r.kind IN ('body_link', 'field')"
        .into()
}

/// Puts the links in fields of several lines into the index: until schema 12 and export format 8 only those in
/// articles were there.
pub(crate) fn index_text_fields(conn: &Connection) -> Result<(), CoreError> {
    let mut texts = conn.prepare(
        "WITH RECURSIVE above(type_id, id) AS (
           SELECT id, id FROM entity_type
           UNION SELECT a.type_id, t.parent_type_id FROM above a JOIN entity_type t ON t.id = a.id
             WHERE t.parent_type_id IS NOT NULL)
         SELECT v.vid, a.key, a.value
         FROM entity_version v JOIN entity e ON e.id = v.entity_id JOIN above u ON u.type_id = e.type_id
           JOIN entity_type t ON t.id = u.id, json_each(t.schema_json, '$.fields') f, json_each(v.attributes) a
         WHERE instr(v.attributes, 'swu://entity/') AND f.value ->> 'kind' = 'rich_text'
           AND a.key = f.value ->> 'key' AND a.type = 'text'",
    )?;
    let texts: Vec<(i64, String, String)> = texts
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (vid, key, text) in texts {
        for target in links::targets(&text) {
            add_field_link(conn, vid, &target, &key)?;
        }
    }
    Ok(())
}

/// Nothing if there is no such entry.
fn add_field_link(conn: &Connection, vid: i64, target: &str, key: &str) -> Result<(), CoreError> {
    conn.execute(
        "INSERT OR IGNORE INTO reference(source_kind, source_id, target_id, kind, field_key)
         SELECT 'entity_version', ?1, id, 'field', ?3 FROM entity WHERE id = ?2",
        params![vid.to_string(), target, key],
    )?;
    Ok(())
}

/// After version `vid` of entity `id` took a new name: link text that was the old name follows it, in every
/// timeline that shows this version. Text the author worded differently stays.
fn rename_links(
    tx: &Connection,
    id: &str,
    vid: i64,
    old: &str,
    new: &str,
) -> Result<(), CoreError> {
    let texts: Vec<(i64, String, String, String)> = tx
        .prepare(&linking_texts_sql())?
        .query_map(named_params! {":id": id}, |r| {
            let text = r.get_ref(3)?.as_str().unwrap_or_default().into(); // a number has no links
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, text))
        })?
        .collect::<Result<_, _>>()?;
    let mut shows = tx.prepare(&resolved(
        Fact::Entity,
        "x.entity_id = :id AND x.vid = :vid",
    ))?;
    for (source, timeline, place, text) in texts {
        let renamed = links::relabel(&text, |target, label| {
            (target == id && label == old).then(|| new.to_string())
        });
        if let Some(text) = renamed
            && shows.exists(named_params! {":tl": timeline, ":id": id, ":vid": vid})?
        {
            tx.execute(
                "UPDATE entity_version SET body_md = iif(?2 = 'body_md', ?3, body_md),
                   box_caption = iif(?2 = 'box_caption', ?3, box_caption),
                   attributes = iif(?2 LIKE '$.%', json_set(attributes, ?2, ?3), attributes),
                   updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                 WHERE vid = ?1",
                params![source, place, text],
            )?;
        }
    }
    Ok(())
}

impl Universe {
    pub fn create_entry(
        &self,
        type_id: &str,
        timeline: &str,
        name: &str,
    ) -> Result<Entry, CoreError> {
        let ty = self.type_info(type_id)?;
        let timeline_ok: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM timeline WHERE id = ?1)",
            [timeline],
            |r| r.get(0),
        )?;
        if !timeline_ok {
            return Err(CoreError::NotFound(format!("timeline {timeline}")));
        }
        let id = uuid::Uuid::now_v7().to_string();
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO entity(id, type_id, home_timeline_id) VALUES (?1, ?2, ?3)",
            params![id, type_id, timeline],
        )?;
        tx.execute(
            "INSERT INTO entity_version(entity_id, timeline_id, name, schema_version) VALUES (?1, ?2, ?3, ?4)",
            params![id, timeline, name.trim(), ty.schema_version],
        )?;
        tx.commit()?;
        self.entry(timeline, &id)?
            .ok_or_else(|| CoreError::NotFound(format!("entry {id}")))
    }

    /// Saves a change in one timeline. The first change in a timeline that only inherits the entry
    /// creates its own version, copied from what it showed.
    pub fn update_entry(
        &self,
        timeline: &str,
        id: &str,
        patch: &EntryPatch,
    ) -> Result<SavedEntry, CoreError> {
        let tx = self.conn.unchecked_transaction()?;
        let saved = self.write_entry(timeline, id, patch, None)?;
        tx.commit()?;
        Ok(saved)
    }

    /// `update_entry` inside the caller's transaction. With `put_back`, the date columns of an earlier state, the
    /// dates in `patch` are that state's own and are stored as they are.
    pub(crate) fn write_entry(
        &self,
        timeline: &str,
        id: &str,
        patch: &EntryPatch,
        put_back: Option<(Bounds, Bounds)>,
    ) -> Result<SavedEntry, CoreError> {
        let tx = &self.conn;
        let sql = format!(
            "SELECT x.vid, x.timeline_id, x.name FROM ({}) x",
            resolved(Fact::Entity, "x.entity_id = :id")
        );
        let (vid, shown_in, old_name): (i64, String, String) = self
            .conn
            .query_row(&sql, named_params! {":tl": timeline, ":id": id}, |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?
            .ok_or_else(|| CoreError::NotFound(format!("entry {id} in this timeline")))?;
        let type_id: String =
            self.conn
                .query_row("SELECT type_id FROM entity WHERE id = ?1", [id], |r| {
                    r.get(0)
                })?;
        let ty = self.type_info(&type_id)?;
        let mut attributes = patch
            .attributes
            .as_deref()
            .map(|a| json_object(a, "attributes"))
            .transpose()?;
        let dates = patch
            .dates_meta
            .as_deref()
            .map(|d| json_object(d, "dates"))
            .transpose()?;
        let inherited = ty.inherited.iter().map(|i| &i.field);
        let fields: Vec<&FieldDef> = inherited.chain(&ty.fields).collect();
        if let Some(values) = &mut attributes {
            // What is stored under one (from an import) stays, so that it isn't lost unseen.
            let stored = tx.query_row(
                "SELECT attributes FROM entity_version WHERE vid = ?1",
                [vid],
                |r| r.get::<_, String>(0),
            )?;
            let stored = object(&stored);
            for f in fields.iter().filter(|f| !f.kind.is_stored()) {
                match stored.get(&f.key) {
                    Some(value) => _ = values.insert(f.key.clone(), value.clone()),
                    None => _ = values.remove(&f.key),
                }
            }
            if put_back.is_none() {
                self.calendars()?.settle_values(values, &stored);
            }
        }
        let mut problems = Vec::new();
        // What this timeline showed, link names included, is what its own version starts from.
        let shown = match shown_in == timeline {
            true => None,
            false => self.entry(timeline, id)?,
        };

        let vid = if shown_in == timeline {
            vid
        } else {
            tx.execute(
                "INSERT INTO entity_version(entity_id, timeline_id, name, summary, body_md, attributes, schema_version,
                   canon_status, exists_from_lo, exists_from_hi, exists_to_lo, exists_to_hi, dates_meta, perspective_id, source_ref,
                   author_notes)
                 SELECT entity_id, ?2, name, summary, body_md, attributes, schema_version, canon_status, exists_from_lo,
                   exists_from_hi, exists_to_lo, exists_to_hi, dates_meta, perspective_id, source_ref, author_notes
                 FROM entity_version WHERE vid = ?1",
                params![vid, timeline],
            )?;
            let own = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO reference(source_kind, source_id, target_id, kind, field_key)
                 SELECT source_kind, ?2, target_id, kind, field_key FROM reference
                 WHERE source_kind = 'entity_version' AND source_id = ?1 AND kind <> 'field'",
                params![vid.to_string(), own.to_string()],
            )?;
            own
        };
        tx.execute(
            "UPDATE entity_version SET name = coalesce(?2, name), summary = coalesce(?3, summary),
               body_md = coalesce(?4, body_md), attributes = coalesce(?5, attributes),
               canon_status = coalesce(?6, canon_status), schema_version = ?7,
               box_caption = coalesce(?8, box_caption),
               source_ref = nullif(coalesce(?9, source_ref), ''), author_notes = coalesce(?10, author_notes),
               updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE vid = ?1",
            params![
                vid,
                patch.name.as_deref().map(str::trim),
                patch.summary,
                patch
                    .body_md
                    .as_ref()
                    .or(shown.as_ref().map(|e| &e.body_md)),
                attributes
                    .as_ref()
                    .map(|a| Value::Object(a.clone()).to_string())
                    .or(shown.as_ref().map(|e| e.attributes.clone())),
                patch.canon_status,
                ty.schema_version,
                (patch.box_caption.as_ref()).or(shown.as_ref().map(|e| &e.box_caption)),
                patch.sources,
                patch.author_notes,
            ],
        )?;
        if let Some(new) = &dates {
            let (from, to, meta): (Bounds, Bounds, String) = tx.query_row(
                "SELECT exists_from_lo, exists_from_hi, exists_to_lo, exists_to_hi, dates_meta
                 FROM entity_version WHERE vid = ?1",
                [vid],
                |r| Ok(((r.get(0)?, r.get(1)?), (r.get(2)?, r.get(3)?), r.get(4)?)),
            )?;
            let calendars = self.calendars()?;
            let dates = match put_back {
                Some((from, to)) => whole(&Value::Object(new.clone()).to_string(), from, to),
                None => calendars.settle(new, &whole(&meta, from, to)),
            };
            // What couldn't be read is kept as typed; that end stays open.
            let hints = [
                (
                    !unread(&dates).is_empty(),
                    "A date couldn't be read; use \"year N\" or \"year N day D\"",
                ),
                // The interval waits until the dates make sense.
                (calendars.backwards(&dates), "The start is after the end"),
            ];
            problems.extend(
                hints
                    .iter()
                    .filter(|(wrong, _)| *wrong)
                    .map(|(_, message)| FieldError {
                        key: "dates".into(),
                        message: (*message).into(),
                    }),
            );
            let (from, to, meta) = calendars.part(dates, put_back.unwrap_or((from, to)));
            tx.execute(
                "UPDATE entity_version SET dates_meta = ?2, exists_from_lo = ?3, exists_from_hi = ?4,
                   exists_to_lo = ?5, exists_to_hi = ?6 WHERE vid = ?1",
                params![vid, Value::Object(meta).to_string(), from.0, from.1, to.0, to.1],
            )?;
        }
        // Links in the text are found again whenever the text changes.
        if let Some(body) = &patch.body_md {
            tx.execute(
                "DELETE FROM reference WHERE source_kind = 'entity_version' AND source_id = ?1 AND kind = 'body_link'",
                [vid.to_string()],
            )?;
            for target in links::targets(body) {
                tx.execute(
                    "INSERT INTO reference(source_kind, source_id, target_id, kind)
                     SELECT 'entity_version', ?1, id, 'body_link' FROM entity WHERE id = ?2",
                    params![vid.to_string(), target],
                )?;
            }
        }
        if let Some(new) = patch.name.as_deref().map(str::trim)
            && !new.is_empty()
            && !old_name.is_empty()
            && new != old_name
        {
            rename_links(tx, id, vid, &old_name, new)?;
        }
        // Field references mirror the links in fields and the caption, so backlinks and protected deletion stay right.
        let (stored, caption): (String, String) = tx.query_row(
            "SELECT attributes, box_caption FROM entity_version WHERE vid = ?1",
            [vid],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let stored = json_object(&stored, "attributes")?;
        tx.execute(
            "DELETE FROM reference WHERE source_kind = 'entity_version' AND source_id = ?1 AND kind = 'field'",
            [vid.to_string()],
        )?;
        let mut found = vec![("", links::targets(&caption))];
        for f in &fields {
            let targets = match (f.kind, stored.get(&f.key)) {
                (FieldKind::RichText, Some(Value::String(text))) => links::targets(text),
                (FieldKind::Reference, Some(Value::String(id))) => vec![id.clone()],
                (FieldKind::ReferenceList, Some(Value::Array(ids))) => {
                    let ids = ids.iter().filter_map(Value::as_str);
                    ids.map(String::from).collect()
                }
                _ => continue,
            };
            found.push((&f.key, targets));
        }
        for (key, targets) in found {
            for t in targets {
                add_field_link(tx, vid, &t, key)?;
            }
        }

        self.saved_entry(timeline, id, problems)
    }

    /// The entry with what breaks its type's rules, after what saving it found.
    pub(crate) fn saved_entry(
        &self,
        timeline: &str,
        id: &str,
        mut problems: Vec<FieldError>,
    ) -> Result<SavedEntry, CoreError> {
        let entry = self
            .entry(timeline, id)?
            .ok_or_else(|| CoreError::NotFound(format!("entry {id}")))?;
        if entry.name.is_empty() {
            problems.insert(
                0,
                FieldError {
                    key: "name".into(),
                    message: "Name is required".into(),
                },
            );
        }
        let stored = json_object(&entry.attributes, "attributes")?;
        problems.extend(self.validate_attributes(&entry.type_id, &Value::Object(stored))?);
        Ok(SavedEntry {
            entry,
            problems,
            relationships_changed: false,
            files_gone: vec![],
            worked_out_now: vec![],
        })
    }

    /// Aliases belong to the entry in every timeline.
    pub fn set_aliases(&self, id: &str, aliases: &[String]) -> Result<(), CoreError> {
        self.require_entity(id)?;
        let tx = self.conn.unchecked_transaction()?;
        self.write_aliases(id, aliases)?;
        tx.commit()?;
        Ok(())
    }

    /// `set_aliases` inside the caller's transaction.
    pub(crate) fn write_aliases(&self, id: &str, aliases: &[String]) -> Result<(), CoreError> {
        let tx = &self.conn;
        tx.execute("DELETE FROM entity_alias WHERE entity_id = ?1", [id])?;
        for a in clean(aliases) {
            tx.execute(
                "INSERT INTO entity_alias(entity_id, alias) VALUES (?1, ?2)",
                params![id, a],
            )?;
        }
        Ok(())
    }

    /// Tags belong to the entry in every timeline; a new tag name creates the tag.
    pub fn set_tags(&self, id: &str, tags: &[String]) -> Result<(), CoreError> {
        self.require_entity(id)?;
        let tx = self.conn.unchecked_transaction()?;
        self.write_tags(id, tags)?;
        tx.commit()?;
        Ok(())
    }

    /// `set_tags` inside the caller's transaction.
    pub(crate) fn write_tags(&self, id: &str, tags: &[String]) -> Result<(), CoreError> {
        let tx = &self.conn;
        tx.execute("DELETE FROM entity_tag WHERE entity_id = ?1", [id])?;
        for t in clean(tags) {
            tx.execute(
                "INSERT OR IGNORE INTO tag(id, name) VALUES (?1, ?2)",
                params![uuid::Uuid::now_v7().to_string(), t],
            )?;
            tx.execute(
                "INSERT INTO entity_tag(entity_id, tag_id) SELECT ?1, id FROM tag WHERE name = ?2",
                params![id, t],
            )?;
        }
        Ok(())
    }

    pub fn archive_entry(&self, id: &str) -> Result<(), CoreError> {
        self.require_entity(id)?;
        self.conn.execute(
            "UPDATE entity SET archived_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?1 AND archived_at IS NULL",
            [id],
        )?;
        Ok(())
    }

    pub fn restore_entry(&self, id: &str) -> Result<(), CoreError> {
        self.require_entity(id)?;
        self.conn
            .execute("UPDATE entity SET archived_at = NULL WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Entries a link field may point at: the target type and its child types, or every entry when the
    /// field allows any. Archived entries are left out.
    pub fn link_targets(
        &self,
        timeline: &str,
        type_id: Option<&str>,
    ) -> Result<Vec<EntrySummary>, CoreError> {
        // shortcut: lists every candidate; switch to a filtered, paged search when worlds outgrow a list (#11).
        let sql = link_targets_sql(type_id.is_some());
        match type_id {
            Some(t) => {
                let types =
                    serde_json::to_string(&self.subtree(t)?.into_iter().collect::<Vec<_>>())
                        .unwrap_or_default();
                self.summaries(
                    timeline,
                    &sql,
                    named_params! {":tl": timeline, ":types": types},
                )
            }
            None => self.summaries(timeline, &sql, named_params! {":tl": timeline}),
        }
    }

    /// Archived entries of a type, as they stand in the timeline.
    pub fn archived_entries(
        &self,
        timeline: &str,
        type_id: &str,
    ) -> Result<Vec<EntrySummary>, CoreError> {
        let sql = archived_sql();
        self.summaries(
            timeline,
            &sql,
            named_params! {":tl": timeline, ":type": type_id},
        )
    }

    /// Permanently deletes an archived entry, unless something still refers to it: then nothing changes
    /// and the referrers are returned. The revision log keeps the deleted rows.
    pub fn delete_entry(&self, id: &str) -> Result<DeleteOutcome, CoreError> {
        let archived: bool = self
            .conn
            .query_row(
                "SELECT archived_at IS NOT NULL FROM entity WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| CoreError::NotFound(format!("entry {id}")))?;
        if !archived {
            return Err(refused("archive the entry before deleting it permanently"));
        }
        let referrers = self.referrers(id)?;
        if !referrers.is_empty() {
            return Ok(DeleteOutcome {
                deleted: false,
                referrers,
            });
        }
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "DELETE FROM reference WHERE source_kind = 'entity_version'
               AND source_id IN (SELECT CAST(vid AS TEXT) FROM entity_version WHERE entity_id = ?1)",
            [id],
        )?;
        // Rows that only point at the entry itself don't block its deletion; they go with it.
        tx.execute(
            "DELETE FROM relationship WHERE source_id = ?1 AND target_id = ?1",
            [id],
        )?;
        tx.execute(
            "UPDATE entity SET superseded_by = NULL WHERE id = ?1 AND superseded_by = ?1",
            [id],
        )?;
        tx.execute("DELETE FROM entity WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(DeleteOutcome {
            deleted: true,
            referrers: vec![],
        })
    }

    fn referrers(&self, id: &str) -> Result<Vec<Referrer>, CoreError> {
        let mut stmt = self.conn.prepare(&referrers_sql())?;
        let rows = stmt.query_map(named_params! {":id": id}, |r| {
            Ok(Referrer {
                id: r.get(0)?,
                name: r.get(1)?,
                via: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The universe's canon statuses, built-in ones first, in the order they were added.
    pub fn canon_statuses(&self) -> Result<Vec<CanonStatus>, CoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT key, label FROM canon_status ORDER BY builtin DESC, rowid")?;
        let rows = stmt.query_map([], |r| {
            Ok(CanonStatus {
                key: r.get(0)?,
                label: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub(crate) fn require_entity(&self, id: &str) -> Result<(), CoreError> {
        let exists: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM entity WHERE id = ?1)",
            [id],
            |r| r.get(0),
        )?;
        if exists {
            Ok(())
        } else {
            Err(CoreError::NotFound(format!("entry {id}")))
        }
    }
}
