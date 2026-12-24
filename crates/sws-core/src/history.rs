//! Revision history (#10): what changed in an entry and when, putting back an earlier state, and how long
//! the log is kept. The log itself is written by triggers. Design:
//! docs/superpowers/specs/2026-12-22-history-design.md.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::{OptionalExtension, named_params, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

use crate::dates::{Bounds, OPEN_END, OPEN_START};
use crate::relationships::comparable;
use crate::resolve::{Fact, resolved};
use crate::{CoreError, EntryPatch, FieldDef, Framing, PastAttachment, SavedEntry, Universe};

/// Rows this close together (seconds) come from one save.
const ONE_SAVE: f64 = 0.5;

/// One save of an entry. `seq` names the state it left.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Revision {
    #[ts(type = "number")]
    pub seq: i64,
    pub changed_at: String,
    /// What it touched, in words.
    pub changes: Vec<String>,
}

/// An entry as it was, with its field values under the keys its type uses now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PastEntry {
    pub name: String,
    pub summary: String,
    pub body_md: String,
    pub canon_status: String,
    pub canon_label: String,
    pub attributes: String,
    pub dates_meta: String,
    pub box_caption: String,
    pub sources: String,
    pub author_notes: String,
    pub aliases: Vec<String>,
    pub tags: Vec<String>,
    /// Pictures and files, in their order then.
    pub attachments: Vec<PastAttachment>,
    pub archived: bool,
    /// The labels of fields that had a value then and are worked out now.
    pub worked_out_now: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct HistoryInfo {
    /// How many days are kept; `None` keeps everything.
    pub keep_days: Option<u32>,
    #[ts(type = "number")]
    pub changes: i64,
    #[ts(type = "number")]
    pub bytes: i64,
}

/// An entry's row of the log, without its state.
struct Logged {
    seq: i64,
    kind: String,
}

/// What a row of the log holds, and when it was written, as text and in seconds.
struct Written {
    op: String,
    state: Map<String, Value>,
    at: String,
    seconds: f64,
}

/// What the log says about an entry up to some row.
#[derive(Clone, Default)]
struct State {
    version: Option<Map<String, Value>>,
    /// Whether the first row seen is the version's creation (false: older ones were deleted).
    from_start: bool,
    aliases: BTreeSet<String>,
    tags: BTreeSet<String>,
    /// SHA-256 → position and the rest; whether its file is gone isn't looked up here.
    attachments: BTreeMap<String, (i64, PastAttachment)>,
    archived: bool,
    /// The relationship the last row was about, if it was about one, and how it left it.
    relationship: Option<(String, Option<Map<String, Value>>)>,
}

impl State {
    fn text(&self, key: &str) -> &str {
        let value = self.version.as_ref().and_then(|v| v.get(key));
        value.and_then(Value::as_str).unwrap_or_default()
    }

    fn object(&self, key: &str) -> Map<String, Value> {
        match self.version.as_ref().and_then(|v| v.get(key)) {
            Some(Value::Object(o)) => o.clone(),
            _ => Map::new(),
        }
    }

    fn bounds(&self, start: &str, open: Bounds) -> Bounds {
        let at = |end| {
            self.version
                .as_ref()?
                .get(&format!("{start}_{end}"))?
                .as_i64()
        };
        at("lo").zip(at("hi")).unwrap_or(open)
    }

    /// The attachments in their order.
    fn attached(&self) -> Vec<&PastAttachment> {
        let mut all: Vec<_> = self.attachments.values().collect();
        all.sort_by_key(|(position, a)| (*position, &a.sha256));
        all.into_iter().map(|(_, a)| a).collect()
    }

    /// Adds one row of entity `id`.
    fn add(&mut self, row: &Logged, written: Written, id: &str) {
        let (op, mut logged) = (written.op, written.state);
        let number = |key| logged.get(key).and_then(Value::as_i64).unwrap_or_default();
        let (position, in_box) = (number("position"), number("in_box") == 1);
        let mut take = |key: &str| match logged.remove(key) {
            Some(Value::String(s)) => Some(s),
            _ => None,
        };
        match row.kind.as_str() {
            "entity" => self.archived = take("archived_at").is_some(),
            "entity_alias" | "entity_tag" => {
                let (set, key) = match row.kind.as_str() {
                    "entity_alias" => (&mut self.aliases, "alias"),
                    _ => (&mut self.tags, "tag_id"),
                };
                if let Some(value) = take(key) {
                    match op.as_str() {
                        "delete" => set.remove(&value),
                        _ => set.insert(value),
                    };
                }
            }
            "attachment" => {
                let sha = take("sha256").unwrap_or_default();
                match op.as_str() {
                    "delete" => _ = self.attachments.remove(&sha),
                    _ => {
                        let mut text = |key| take(key).unwrap_or_default();
                        let now = PastAttachment {
                            sha256: sha.clone(),
                            name: text("name"),
                            caption: text("caption"),
                            in_box,
                            framing: Framing::read(&text("framing")),
                            gone: false,
                        };
                        self.attachments.insert(sha, (position, now));
                    }
                }
            }
            "relationship" => {
                let id = take("lineage_id").unwrap_or_default();
                self.relationship = Some((id, (op != "delete").then(|| comparable(logged))));
            }
            // The number of a deleted version may have been given to another entry's since.
            _ if take("entity_id").as_deref() != Some(id) => {}
            _ => {
                if self.version.is_none() {
                    self.from_start = op == "insert";
                }
                self.version = (op != "delete").then_some(logged);
            }
        }
    }
}

/// The log rows of entity `:id` and its version `:vid`, from the index alone. Names, tags and attachments are
/// keyed `["<entity>","<name, tag or file>"]`: those from `:from` to `:to`. Of its relationships, those of timeline `:tl`
/// itself: what a branch only inherits can't be undone there.
pub(crate) const ROWS_SQL: &str = "
    SELECT seq, record_kind FROM revision WHERE record_kind = 'entity_version' AND record_key = :vid
    UNION ALL
    SELECT seq, record_kind FROM revision WHERE record_kind = 'entity' AND record_key = :id
    UNION ALL
    SELECT seq, record_kind FROM revision
      WHERE record_kind = 'entity_alias' AND record_key >= :from AND record_key < :to
    UNION ALL
    SELECT seq, record_kind FROM revision
      WHERE record_kind = 'entity_tag' AND record_key >= :from AND record_key < :to
    UNION ALL
    SELECT seq, record_kind FROM revision
      WHERE record_kind = 'attachment' AND record_key >= :from AND record_key < :to
    UNION ALL
    SELECT seq, record_kind FROM revision
      WHERE record_kind = 'relationship' AND state ->> 'source_id' = :id AND state ->> 'timeline_id' = :tl
    UNION ALL
    SELECT seq, record_kind FROM revision
      WHERE record_kind = 'relationship' AND state ->> 'target_id' = :id AND state ->> 'source_id' <> :id
        AND state ->> 'timeline_id' = :tl
    ORDER BY 1";

/// Rows before number `:first` that a later one, also before it, replaces. Old field keys are read with the
/// types' rows, so those stay.
const OLD: &str = "record_kind <> 'entity_type' AND seq < :first
    AND EXISTS (SELECT 1 FROM revision n
                WHERE n.record_kind = revision.record_kind AND n.record_key = revision.record_key
                  AND n.seq > revision.seq AND n.seq < :first)";

impl Universe {
    /// The saves of the version the timeline shows, newest first. The first is the present state.
    pub fn entry_history(&self, timeline: &str, id: &str) -> Result<Vec<Revision>, CoreError> {
        let (rows, type_id, home) = self.log_of(timeline, id)?;
        // Rows were deleted before this one, so only the state they add up to is whole.
        let whole_from: i64 = self.conn.query_row(
            "SELECT coalesce(max(state ->> 'before'), 0) FROM revision WHERE record_kind = 'revision'",
            [],
            |r| r.get(0),
        )?;
        let info = self.type_info(&type_id)?;
        let inherited = info.inherited.iter().map(|i| &i.field);
        let fields: Vec<&FieldDef> = inherited.chain(&info.fields).collect();
        let (mut saved, mut now) = (State::default(), State::default());
        // Every relationship as it is now, and those touched since the last save as they were at it.
        let (mut related, mut touched) = (HashMap::new(), HashMap::new());
        let differs = |related: &HashMap<_, _>, touched: &HashMap<String, Option<_>>| {
            touched
                .iter()
                .any(|(id, was)| related.get(id) != was.as_ref())
        };
        let mut out: Vec<Revision> = Vec::new();
        // The row being looked at waits for the next one: only a pause ends a save.
        let mut waiting: Option<(i64, String, f64)> = None;
        for row in &rows {
            let written = self.written(row.seq)?;
            let (at, seconds) = (written.at.clone(), written.seconds);
            if let Some((seq, changed_at, last)) = waiting.take()
                && (seconds - last).abs() >= ONE_SAVE
                && row.seq >= whole_from
            {
                // Halfway through a type change that renames keys: not a state the author ever saw.
                let halfway = now
                    .object("attributes")
                    .keys()
                    .any(|k| k.starts_with("__sws_rename"));
                if !halfway {
                    let linked = differs(&related, &touched);
                    let changes = changes(&saved, &now, &fields, &home, linked);
                    if !changes.is_empty() {
                        out.push(Revision {
                            seq,
                            changed_at,
                            changes,
                        });
                    }
                    saved = now.clone();
                    touched.clear();
                }
            }
            now.add(row, written, id);
            if let Some((id, state)) = now.relationship.take() {
                let was = match state {
                    Some(state) => related.insert(id.clone(), state),
                    None => related.remove(&id),
                };
                touched.entry(id).or_insert(was);
            }
            waiting = Some((row.seq, at, seconds));
        }
        if let Some((seq, changed_at, _)) = waiting {
            let linked = differs(&related, &touched);
            let changes = changes(&saved, &now, &fields, &home, linked);
            if !changes.is_empty() {
                out.push(Revision {
                    seq,
                    changed_at,
                    changes,
                });
            }
        }
        out.reverse();
        Ok(out)
    }

    /// The entry as the save `seq` left it.
    pub fn past_entry(&self, timeline: &str, id: &str, seq: i64) -> Result<PastEntry, CoreError> {
        Ok(self.past_state(timeline, id, seq)?.0)
    }

    /// Also what its dates stood for.
    fn past_state(
        &self,
        timeline: &str,
        id: &str,
        seq: i64,
    ) -> Result<(PastEntry, (Bounds, Bounds)), CoreError> {
        let gone = || CoreError::NotFound("this version is no longer in the history".into());
        let (mut rows, type_id, _) = self.log_of(timeline, id)?;
        if !rows.iter().any(|r| r.seq == seq) {
            return Err(gone());
        }
        rows.retain(|r| r.seq <= seq);
        // Only the last text counts.
        let last = rows
            .iter()
            .filter(|r| r.kind == "entity_version")
            .map(|r| r.seq)
            .max();
        rows.retain(|r| r.kind != "entity_version" || Some(r.seq) == last);
        rows.retain(|r| r.kind != "relationship");
        let mut state = State::default();
        for row in &rows {
            state.add(row, self.written(row.seq)?, id);
        }
        if state.version.is_none() {
            return Err(gone());
        }
        let status = state.text("canon_status").to_string();
        let label: Option<String> = self
            .conn
            .query_row(
                "SELECT label FROM canon_status WHERE key = ?1",
                [&status],
                |r| r.get(0),
            )
            .optional()?;
        let ids = serde_json::to_string(&state.tags).unwrap_or_default();
        let mut stmt = self.conn.prepare(
            "SELECT name FROM tag WHERE id IN (SELECT value FROM json_each(?1)) ORDER BY name COLLATE NOCASE",
        )?;
        let tags = stmt
            .query_map([ids], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut attachments = vec![];
        for a in state.attached() {
            attachments.push(PastAttachment {
                gone: self.stored(&a.sha256)?.is_none(),
                ..a.clone()
            });
        }
        let bounds = (
            state.bounds("exists_from", OPEN_START),
            state.bounds("exists_to", OPEN_END),
        );
        let (attributes, worked_out_now) =
            self.under_present_keys(&type_id, seq, state.object("attributes"))?;
        let past = PastEntry {
            name: state.text("name").into(),
            summary: state.text("summary").into(),
            body_md: state.text("body_md").into(),
            canon_label: label.unwrap_or_else(|| status.clone()),
            canon_status: status,
            attributes: Value::Object(attributes).to_string(),
            dates_meta: Value::Object(state.object("dates_meta")).to_string(),
            box_caption: state.text("box_caption").into(),
            sources: state.text("source_ref").into(),
            author_notes: state.text("author_notes").into(),
            archived: state.archived,
            aliases: state.aliases.into_iter().collect(),
            tags,
            attachments,
            worked_out_now,
        };
        Ok((past, bounds))
    }

    /// Puts back the state the save `seq` left, as a new change in this timeline. With `archiving` (undo), the
    /// entry also goes into or out of the archive as it was then, and this timeline's relationships of it are
    /// put back: both belong to more than this page. Only what differs is written, so that a timeline that
    /// inherits the entry gets no version of its own when just a relationship changed.
    pub fn restore_revision(
        &self,
        timeline: &str,
        id: &str,
        seq: i64,
        archiving: bool,
    ) -> Result<SavedEntry, CoreError> {
        let tx = self.writing()?;
        let (mut past, bounds) = self.past_state(timeline, id, seq)?;
        let last = self.log_of(timeline, id)?.0.last().map_or(seq, |r| r.seq);
        let (now, bounds_now) = self.past_state(timeline, id, last)?;
        let known = self
            .canon_statuses()?
            .iter()
            .any(|s| s.key == past.canon_status);
        if !known {
            past.canon_status.clone_from(&now.canon_status);
        }
        let mut relationships_changed = false;
        if archiving {
            match past.archived {
                true => self.archive_entry(id)?,
                false => self.restore_entry(id)?,
            }
            let logged = || -> Result<i64, CoreError> {
                let sql = "SELECT max(seq) FROM revision";
                Ok(self.conn.query_row(sql, [], |r| r.get(0))?)
            };
            let before = logged()?;
            self.restore_relationships(timeline, id, seq)?;
            relationships_changed = logged()? > before;
        }
        if past.aliases != now.aliases {
            self.write_aliases(id, &past.aliases)?;
        }
        if past.tags != now.tags {
            self.write_tags(id, &past.tags)?;
        }
        // What was deleted since stays out, unless the entry has it anyway: then only its file is lost.
        let has: HashSet<&String> = now.attachments.iter().map(|a| &a.sha256).collect();
        let back = |a: &&PastAttachment| !a.gone || has.contains(&a.sha256);
        let (wanted, gone): (Vec<_>, Vec<_>) = past.attachments.iter().partition(back);
        let files_gone: Vec<String> = gone.into_iter().map(|a| a.name.clone()).collect();
        if wanted != now.attachments.iter().collect::<Vec<_>>() {
            let list: Vec<_> = wanted.into_iter().cloned().collect();
            self.write_attachments(id, &list)?;
        }
        let text = |e: &PastEntry| {
            let parts = [
                &e.name,
                &e.summary,
                &e.body_md,
                &e.canon_status,
                &e.box_caption,
                &e.sources,
                &e.author_notes,
            ];
            let json = [&e.attributes, &e.dates_meta];
            (parts.map(String::clone), json.map(String::clone))
        };
        if text(&past) == text(&now) && bounds == bounds_now {
            let saved = self.saved_entry(timeline, id, vec![])?;
            tx.commit()?;
            return Ok(SavedEntry {
                relationships_changed,
                files_gone,
                worked_out_now: past.worked_out_now,
                ..saved
            });
        }
        let saved = self.write_entry(
            timeline,
            id,
            &EntryPatch {
                name: Some(past.name),
                summary: Some(past.summary),
                body_md: Some(past.body_md),
                attributes: Some(past.attributes),
                canon_status: Some(past.canon_status),
                dates_meta: Some(past.dates_meta),
                box_caption: Some(past.box_caption),
                sources: Some(past.sources),
                author_notes: Some(past.author_notes),
            },
            Some(bounds),
        )?;
        tx.commit()?;
        Ok(SavedEntry {
            relationships_changed,
            files_gone,
            worked_out_now: past.worked_out_now,
            ..saved
        })
    }

    /// The log rows of the version the timeline shows, the entry's type and the timeline it was made in.
    fn log_of(&self, timeline: &str, id: &str) -> Result<(Vec<Logged>, String, String), CoreError> {
        let sql = format!(
            "SELECT x.vid, e.type_id, e.home_timeline_id FROM ({}) x JOIN entity e ON e.id = x.entity_id",
            resolved(Fact::Entity, "x.entity_id = :id")
        );
        let (vid, type_id, home): (i64, String, String) = self
            .conn
            .query_row(&sql, named_params! {":tl": timeline, ":id": id}, |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?
            .ok_or_else(|| CoreError::NotFound(format!("entry {id} in this timeline")))?;
        let key = Value::from(id).to_string();
        let mut stmt = self.conn.prepare(ROWS_SQL)?;
        let rows = stmt.query_map(
            named_params! {
                ":vid": vid.to_string(), ":id": id, ":tl": timeline, ":from": format!("[{key},"), ":to": format!("[{key}-"),
            },
            |r| Ok(Logged { seq: r.get(0)?, kind: r.get(1)? }),
        )?;
        let mut rows: Vec<Logged> = rows.collect::<Result<_, _>>()?;
        self.add_inherited(&mut rows, vid, id)?;
        Ok((rows, type_id, home))
    }

    /// A relationship may have changed here before the entry got this version of its own. The page showed the
    /// version from above then, so its rows of that time stand in: the last one before, and those in between.
    fn add_inherited(&self, rows: &mut Vec<Logged>, vid: i64, id: &str) -> Result<(), CoreError> {
        let first = rows.iter().find(|r| r.kind == "relationship");
        let Some(first) = first.map(|r| r.seq) else {
            return Ok(());
        };
        let made: Option<i64> = self.conn.query_row(
            "SELECT max(seq) FROM revision WHERE record_kind = 'entity_version' AND record_key = ?1
               AND op = 'insert' AND state ->> 'entity_id' = ?2",
            params![vid.to_string(), id],
            |r| r.get(0),
        )?;
        let Some(made) = made.filter(|made| first < *made) else {
            return Ok(());
        };
        let mut stmt = self.conn.prepare(
            "WITH RECURSIVE up(id, depth) AS (
               SELECT t.parent_id, 1 FROM timeline t JOIN entity_version v ON v.timeline_id = t.id WHERE v.vid = ?1
               UNION ALL
               SELECT t.parent_id, up.depth + 1 FROM timeline t JOIN up ON t.id = up.id WHERE up.depth < 64)
             SELECT seq, record_kind FROM revision
             WHERE record_kind = 'entity_version' AND state ->> 'entity_id' = ?2 AND seq < ?3
               AND record_key = (SELECT CAST(v.vid AS TEXT) FROM entity_version v JOIN up ON v.timeline_id = up.id
                                 WHERE v.entity_id = ?2 ORDER BY up.depth LIMIT 1)
             ORDER BY seq",
        )?;
        let above: Vec<Logged> = stmt
            .query_map(params![vid, id, made], |r| {
                Ok(Logged {
                    seq: r.get(0)?,
                    kind: r.get(1)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let last = above.iter().map(|r| r.seq).filter(|seq| *seq < first).max();
        // The number of this version may have been another's before.
        rows.retain(|r| r.kind != "entity_version" || r.seq >= made);
        rows.extend(above.into_iter().filter(|r| Some(r.seq) >= last));
        rows.sort_by_key(|r| r.seq);
        Ok(())
    }

    fn written(&self, seq: i64) -> Result<Written, CoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT op, state, changed_at, unixepoch(changed_at, 'subsec') FROM revision WHERE seq = ?1",
        )?;
        let (op, text, at, seconds): (String, String, String, Option<f64>) =
            stmt.query_row([seq], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        Ok(Written {
            op,
            state: serde_json::from_str(&text)
                .map_err(|e| CoreError::Db(format!("damaged history row {seq}: {e}")))?,
            at,
            seconds: seconds.unwrap_or_default(),
        })
    }

    /// Field values as logged at `seq`, under the keys their fields have now. Values of fields removed since
    /// are left out; values that never belonged to a field are kept. Also the labels of those worked out now.
    fn under_present_keys(
        &self,
        type_id: &str,
        seq: i64,
        values: Map<String, Value>,
    ) -> Result<(Map<String, Value>, Vec<String>), CoreError> {
        let info = self.type_info(type_id)?;
        let inherited = info.inherited.iter().map(|i| &i.field);
        let now: Vec<&FieldDef> = inherited.chain(&info.fields).collect();
        let mut stmt = self.conn.prepare(
            "WITH RECURSIVE up(id) AS (
               SELECT ?1 UNION SELECT t.parent_type_id FROM entity_type t JOIN up ON t.id = up.id
                         WHERE t.parent_type_id IS NOT NULL)
             SELECT f.value ->> 'key', f.value ->> 'id' FROM up, json_each(
               (SELECT r.state FROM revision r WHERE r.record_kind = 'entity_type' AND r.record_key = up.id
                  AND r.seq <= ?2 ORDER BY r.seq DESC LIMIT 1), '$.schema_json.fields') f",
        )?;
        let then: HashMap<String, String> = stmt
            .query_map(params![type_id, seq], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let (mut out, mut worked_out) = (Map::new(), vec![]);
        for (key, value) in values {
            let key = match then.get(&key) {
                None => key,
                Some(id) => {
                    let same = now.iter().find(|f| f.id == *id);
                    // Or the field that replaced it, but not one that had its own value then.
                    let replaced = || {
                        now.iter()
                            .find(|f| f.key == key && !then.values().any(|v| *v == f.id))
                    };
                    match same.or_else(replaced) {
                        Some(f) if !f.kind.is_stored() => {
                            if !value.is_null() && value != "" {
                                worked_out.push(f.label.clone());
                            }
                            continue;
                        }
                        Some(f) => f.key.clone(),
                        None => continue,
                    }
                }
            };
            out.insert(key, value);
        }
        Ok((out, worked_out))
    }

    pub fn history_info(&self) -> Result<HistoryInfo, CoreError> {
        let keep_days = self.keep_days()?;
        let (changes, bytes) = self.conn.query_row(
            "SELECT count(*), coalesce(sum(octet_length(state)), 0) FROM revision",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(HistoryInfo {
            keep_days,
            changes,
            bytes,
        })
    }

    /// What keeping only `days` would delete now.
    pub fn history_older_than(&self, days: u32) -> Result<HistoryInfo, CoreError> {
        let (changes, bytes) = self.conn.query_row(
            &format!(
                "SELECT count(*), coalesce(sum(octet_length(state)), 0) FROM revision WHERE {OLD}"
            ),
            named_params! {":first": self.first_within(days)?},
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(HistoryInfo {
            keep_days: Some(days),
            changes,
            bytes,
        })
    }

    /// Sets how many days of history are kept (`None`: everything), deletes what is older and gives its disk
    /// space back.
    pub fn set_history_days(&self, days: Option<u32>) -> Result<HistoryInfo, CoreError> {
        match days {
            Some(0) => {
                return Err(CoreError::Refused(
                    "keep at least one day of history".into(),
                ));
            }
            Some(d) => self.conn.execute(
                "INSERT INTO universe_meta(key, value) VALUES ('history_days', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                [d.to_string()],
            )?,
            None => self
                .conn
                .execute("DELETE FROM universe_meta WHERE key = 'history_days'", [])?,
        };
        if self.prune_history()? > 0 {
            // The rows are gone either way; without room for this the file only stays as large as it was.
            let _ = self
                .conn
                .execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);");
        }
        self.history_info()
    }

    /// On opening. If nothing at all is within the limit, the clock may be wrong, so nothing is deleted.
    pub(crate) fn prune_on_open(&self) -> Result<(), CoreError> {
        if let Some(days) = self.keep_days()? {
            let last: Option<i64> =
                self.conn
                    .query_row("SELECT max(seq) FROM revision", [], |r| r.get(0))?;
            if last.is_some_and(|last| self.first_within(days).is_ok_and(|first| first <= last)) {
                self.prune_history()?;
            }
        }
        Ok(())
    }

    /// Deletes what is older than the setting allows; returns how many rows.
    pub fn prune_history(&self) -> Result<usize, CoreError> {
        let Some(days) = self.keep_days()? else {
            return Ok(0);
        };
        let first = self.first_within(days)?;
        let tx = self.conn.unchecked_transaction()?;
        let free: Option<i64> = tx.query_row(
            &format!("SELECT min(seq) FROM revision WHERE {OLD}"),
            named_params! {":first": first},
            |r| r.get(0),
        )?;
        let Some(free) = free else {
            return Ok(0);
        };
        let deleted = tx.execute(
            &format!("DELETE FROM revision WHERE {OLD}"),
            named_params! {":first": first},
        )?;
        // The log says where it was cut, in the place of a deleted row: the last number stays the last.
        tx.execute(
            "INSERT INTO revision(seq, record_kind, record_key, op, state)
             VALUES (?1, 'revision', 'older', 'delete', json_object('before', ?2))",
            [free, first],
        )?;
        tx.commit()?;
        Ok(deleted)
    }

    fn keep_days(&self) -> Result<Option<u32>, CoreError> {
        let days: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM universe_meta WHERE key = 'history_days'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(days.and_then(|d| d.parse().ok()).filter(|d| *d > 0))
    }

    /// The first row of the last `days` days, or the number after the last row. Order counts, not only time:
    /// what was logged after that row is kept even if a wrong clock dated it earlier.
    fn first_within(&self, days: u32) -> Result<i64, CoreError> {
        // Further back than SQLite's calendar goes is NULL, and nothing is that old.
        Ok(self.conn.query_row(
            "SELECT coalesce(
               (SELECT seq FROM revision
                WHERE record_kind <> 'revision'
                  AND changed_at >= coalesce(strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?1), '') ORDER BY seq LIMIT 1),
               (SELECT max(seq) + 1 FROM revision), 1)",
            [format!("-{days} days")],
            |r| r.get(0),
        )?)
    }
}

/// What differs between two states, in words; empty if nothing the author sees does.
fn changes(
    old: &State,
    new: &State,
    fields: &[&FieldDef],
    home: &str,
    relationships: bool,
) -> Vec<String> {
    if new.version.is_none() {
        return vec![];
    }
    if old.version.is_none() {
        let first = match (new.from_start, new.text("timeline_id") == home) {
            (false, _) => "Oldest version kept",
            (true, true) => "Created",
            (true, false) => "This timeline's own version",
        };
        return vec![first.into()];
    }
    let mut out: Vec<String> = Vec::new();
    for (key, label) in [
        ("name", "Name"),
        ("summary", "Summary"),
        ("body_md", "Article"),
        ("canon_status", "Canon status"),
        ("box_caption", "Caption of the fact box"),
        ("source_ref", "Sources"),
        ("author_notes", "Author's notes"),
    ] {
        if old.text(key) != new.text(key) {
            out.push(label.into());
        }
    }
    if old.object("dates_meta") != new.object("dates_meta") {
        out.push("Dates".into());
    }
    let (was, is) = (old.object("attributes"), new.object("attributes"));
    let keys: BTreeSet<&String> = was.keys().chain(is.keys()).collect();
    for key in keys.into_iter().filter(|k| was.get(*k) != is.get(*k)) {
        let field = fields.iter().find(|f| f.key == *key);
        out.push(field.map_or_else(|| key.clone(), |f| f.label.clone()));
    }
    if old.aliases != new.aliases {
        out.push("Other names".into());
    }
    if old.tags != new.tags {
        out.push("Tags".into());
    }
    if old.attached() != new.attached() {
        out.push("Pictures and files".into());
    }
    if relationships {
        out.push("Relationships".into());
    }
    match (old.archived, new.archived) {
        (false, true) => out.push("Archived".into()),
        (true, false) => out.push("Out of the archive".into()),
        _ => {}
    }
    out
}
