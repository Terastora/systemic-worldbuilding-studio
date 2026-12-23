//! Read-only workspace queries for the app shell: categories, entries, one entry, timelines. Every query
//! resolves records in the chosen timeline through `resolve`, the one place that decides visibility.

use std::collections::{HashMap, HashSet};

use rusqlite::{OptionalExtension, named_params};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::calculated::Source;
use crate::relationships::object;
use crate::resolve::{Fact, resolved};
use crate::{Attachment, Calculated, CoreError, Universe, links};

/// An entity type with how many entries are visible in the timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Category {
    pub type_id: String,
    pub key: String,
    pub name: String,
    pub count: u32,
    /// The type it is a kind of.
    pub parent_type_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EntrySummary {
    pub id: String,
    pub name: String,
    pub summary: String,
    /// Other names the entry goes by; the sidebar filter matches them too.
    pub aliases: Vec<String>,
}

/// An entry a link points at, or could: what the link finder and hover text show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LinkTarget {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub type_name: String,
    pub aliases: Vec<String>,
}

/// One entry as it stands in a timeline. `attributes` and `dates_meta` are JSON text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Entry {
    pub id: String,
    pub type_id: String,
    pub type_name: String,
    pub name: String,
    pub summary: String,
    pub body_md: String,
    pub canon_status: String,
    pub canon_label: String,
    pub attributes: String,
    pub dates_meta: String,
    pub linked_from: Vec<EntrySummary>,
    /// The entries its text links to that are live in this timeline; any other link leads nowhere here.
    pub links: Vec<LinkTarget>,
    pub archived: bool,
    /// Whether the timeline holds its own version (false: it shows one inherited from a parent timeline).
    pub own_version: bool,
    pub aliases: Vec<String>,
    pub tags: Vec<String>,
    /// Pictures and files, in the author's order.
    pub attachments: Vec<Attachment>,
    /// The type's calculated fields, worked out now. Never stored.
    pub calculated: Vec<Calculated>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TimelineInfo {
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
}

/// Archived entries stay in the database but are left out of the workspace lists.
/// (A key lookup per row, not a scan of every entity: guarded by the plan tests.)
pub(crate) const LIVE: &str =
    "NOT EXISTS (SELECT 1 FROM entity a WHERE a.id = x.entity_id AND a.archived_at IS NOT NULL)";

/// The summary columns, aliases included; the resolved subquery must be aliased `q`.
pub(crate) const SUMMARY_COLUMNS: &str = "q.entity_id, q.name, q.summary,
    (SELECT group_concat(al.alias, char(31)) FROM entity_alias al WHERE al.entity_id = q.entity_id)";

const TYPE_NAME: &str =
    "(SELECT t.name FROM entity e JOIN entity_type t ON t.id = e.type_id WHERE e.id = q.entity_id)";

pub(crate) const BY_IDS: &str = "x.entity_id IN (SELECT value FROM json_each(:ids))";

/// The live entries among the `:ids` JSON array.
pub(crate) fn links_sql() -> String {
    let filter = format!("{LIVE} AND {BY_IDS}");
    format!(
        "SELECT {SUMMARY_COLUMNS}, {TYPE_NAME} FROM ({}) q",
        resolved(Fact::Entity, &filter)
    )
}

/// Entries matching the full-text query `:q`; names that start with `:text` come first. With `typed`, only
/// types in the `:types` JSON array.
pub(crate) fn find_sql(typed: bool) -> String {
    let of_type = match typed {
        true => {
            " AND EXISTS (SELECT 1 FROM entity e WHERE e.id = x.entity_id
                          AND e.type_id IN (SELECT value FROM json_each(:types)))"
        }
        false => "",
    };
    let filter = format!(
        "{LIVE} AND x.vid IN (SELECT rowid FROM entity_fts WHERE entity_fts MATCH :q){of_type}"
    );
    format!(
        "SELECT {SUMMARY_COLUMNS}, {TYPE_NAME} FROM ({}) q
         ORDER BY instr(lower(q.name), lower(:text)) <> 1, q.name COLLATE NOCASE LIMIT 8",
        resolved(Fact::Entity, &filter)
    )
}

pub(crate) fn split_aliases(joined: Option<String>) -> Vec<String> {
    joined
        .map(|s| s.split('\u{1f}').map(String::from).collect())
        .unwrap_or_default()
}

impl Universe {
    pub fn categories(&self, timeline: &str) -> Result<Vec<Category>, CoreError> {
        let sql = format!(
            "SELECT t.id, t.key, t.name, count(v.entity_id), t.parent_type_id
             FROM entity_type t
             LEFT JOIN (SELECT x.entity_id, e.type_id FROM ({}) x JOIN entity e ON e.id = x.entity_id) v
               ON v.type_id = t.id
             GROUP BY t.id ORDER BY t.name COLLATE NOCASE",
            resolved(Fact::Entity, LIVE)
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(named_params! {":tl": timeline}, |r| {
            Ok(Category {
                type_id: r.get(0)?,
                key: r.get(1)?,
                name: r.get(2)?,
                count: r.get(3)?,
                parent_type_id: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn entries(&self, timeline: &str, type_id: &str) -> Result<Vec<EntrySummary>, CoreError> {
        let filter =
            format!("{LIVE} AND x.entity_id IN (SELECT id FROM entity WHERE type_id = :type)");
        let sql = format!(
            "SELECT {SUMMARY_COLUMNS} FROM ({}) q ORDER BY q.name COLLATE NOCASE",
            resolved(Fact::Entity, &filter)
        );
        self.summaries(&sql, named_params! {":tl": timeline, ":type": type_id})
    }

    pub fn entry(&self, timeline: &str, id: &str) -> Result<Option<Entry>, CoreError> {
        let sql = format!(
            "SELECT x.entity_id, e.type_id, t.name, x.name, x.summary, x.body_md, x.canon_status, s.label,
                    x.attributes, x.dates_meta, e.archived_at IS NOT NULL, x.timeline_id = :tl, x.timeline_id
             FROM ({}) x JOIN entity e ON e.id = x.entity_id JOIN entity_type t ON t.id = e.type_id
             JOIN canon_status s ON s.key = x.canon_status",
            resolved(Fact::Entity, "x.entity_id = :id")
        );
        let entry = self
            .conn
            .query_row(&sql, named_params! {":tl": timeline, ":id": id}, |r| {
                let entry = Entry {
                    id: r.get(0)?,
                    type_id: r.get(1)?,
                    type_name: r.get(2)?,
                    name: r.get(3)?,
                    summary: r.get(4)?,
                    body_md: r.get(5)?,
                    canon_status: r.get(6)?,
                    canon_label: r.get(7)?,
                    attributes: r.get(8)?,
                    dates_meta: r.get(9)?,
                    linked_from: Vec::new(),
                    links: Vec::new(),
                    archived: r.get(10)?,
                    own_version: r.get(11)?,
                    aliases: Vec::new(),
                    tags: Vec::new(),
                    attachments: Vec::new(),
                    calculated: Vec::new(),
                };
                Ok((entry, r.get::<_, String>(12)?))
            })
            .optional()?;
        let Some((mut entry, stored_in)) = entry else {
            return Ok(None);
        };
        let targets = links::targets(&entry.body_md);
        if !targets.is_empty() {
            let ids = serde_json::to_string(&targets).unwrap_or_default();
            entry.links =
                self.link_list(&links_sql(), named_params! {":tl": timeline, ":ids": ids})?;
            if stored_in != timeline {
                // Text inherited from a parent timeline names its links as this timeline does.
                let (there, here) = (self.names(&stored_in, &ids)?, self.names(timeline, &ids)?);
                let renamed = links::relabel(&entry.body_md, |id, label| {
                    let new = here.get(id).filter(|n| !n.is_empty() && *n != label)?;
                    (there.get(id)? == label).then(|| new.clone())
                });
                entry.body_md = renamed.unwrap_or(entry.body_md);
            }
        }
        // Only the linker's version resolved in this timeline counts: reference.source_id holds that version's vid.
        let linking = format!(
            "{LIVE} AND x.entity_id <> :id AND x.vid IN (
               SELECT CAST(r.source_id AS INTEGER) FROM reference r WHERE r.source_kind = 'entity_version' AND r.target_id = :id)"
        );
        let sql = format!(
            "SELECT {SUMMARY_COLUMNS} FROM ({}) q ORDER BY q.name COLLATE NOCASE",
            resolved(Fact::Entity, &linking)
        );
        entry.linked_from = self.summaries(&sql, named_params! {":tl": timeline, ":id": id})?;
        let list = |sql: &str| -> Result<Vec<String>, CoreError> {
            let mut stmt = self.conn.prepare(sql)?;
            let rows = stmt.query_map([id], |r| r.get(0))?;
            Ok(rows.collect::<Result<_, _>>()?)
        };
        entry.aliases = list(
            "SELECT alias FROM entity_alias WHERE entity_id = ?1 ORDER BY alias COLLATE NOCASE",
        )?;
        entry.tags = list(
            "SELECT t.name FROM entity_tag et JOIN tag t ON t.id = et.tag_id WHERE et.entity_id = ?1 ORDER BY t.name COLLATE NOCASE",
        )?;
        entry.attachments = self.attachments(id)?;
        let of = Source {
            type_id: &entry.type_id,
            name: &entry.name,
            values: &object(&entry.attributes),
            dates: &object(&entry.dates_meta),
        };
        entry.calculated = self.calculated(timeline, of)?;
        Ok(Some(entry))
    }

    /// Up to eight live entries whose name or an alias has words starting with `text`'s, best first. With
    /// `types`, only entries of those types and their child types; an empty list allows every type.
    pub fn find_entries(
        &self,
        timeline: &str,
        text: &str,
        types: &[String],
    ) -> Result<Vec<LinkTarget>, CoreError> {
        let words = crate::search::quoted_words(text);
        if words.is_empty() {
            return Ok(vec![]);
        }
        let q = format!("{{name aliases}} : ({}*)", words.join(" "));
        let text = text.trim();
        if types.is_empty() {
            let of = named_params! {":tl": timeline, ":q": q, ":text": text};
            return self.link_list(&find_sql(false), of);
        }
        let mut family = HashSet::new();
        for t in types {
            family.extend(self.subtree(t)?);
        }
        let family = serde_json::json!(family).to_string();
        let of = named_params! {":tl": timeline, ":q": q, ":text": text, ":types": family};
        self.link_list(&find_sql(true), of)
    }

    /// The names of the entries in the `:ids` JSON array, as the timeline shows them.
    pub(crate) fn names(
        &self,
        timeline: &str,
        ids: &str,
    ) -> Result<HashMap<String, String>, CoreError> {
        let mut stmt = self.conn.prepare(&resolved(Fact::Entity, BY_IDS))?;
        let rows = stmt.query_map(named_params! {":tl": timeline, ":ids": ids}, |r| {
            Ok((r.get("entity_id")?, r.get("name")?))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn link_list(
        &self,
        sql: &str,
        params: &[(&str, &dyn rusqlite::ToSql)],
    ) -> Result<Vec<LinkTarget>, CoreError> {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params, |r| {
            Ok(LinkTarget {
                id: r.get(0)?,
                name: r.get(1)?,
                summary: r.get(2)?,
                aliases: split_aliases(r.get(3)?),
                type_name: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Canon first, then alternates in the order they were made.
    pub fn timelines(&self) -> Result<Vec<TimelineInfo>, CoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, parent_id FROM timeline ORDER BY kind <> 'canon', rowid")?;
        let rows = stmt.query_map([], |r| {
            Ok(TimelineInfo {
                id: r.get(0)?,
                name: r.get(1)?,
                parent_id: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub(crate) fn summaries(
        &self,
        sql: &str,
        params: &[(&str, &dyn rusqlite::ToSql)],
    ) -> Result<Vec<EntrySummary>, CoreError> {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params, |r| {
            Ok(EntrySummary {
                id: r.get(0)?,
                name: r.get(1)?,
                summary: r.get(2)?,
                aliases: split_aliases(r.get(3)?),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}
