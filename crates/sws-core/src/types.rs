//! Custom entity types (#8): fields stored as data in `entity_type.schema_json`, inheritance along
//! `parent_type_id`, validation of attributes, and previewed migrations that rename or remove field keys
//! everywhere they are used. Design: docs/superpowers/specs/2026-12-22-entity-types-design.md.

use std::collections::{HashMap, HashSet};

use regex::Regex;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::sides::{RelationshipsOf, SidesPart};
use crate::{Calculation, CoreError, Universe};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum FieldKind {
    Text,
    RichText,
    Number,
    Boolean,
    Date,
    Enum,
    Reference,
    ReferenceList,
    /// Worked out from `calculation`; an entry holds no value for it.
    Calculated,
    /// The entry's relationships of the kind in `from`; an entry holds no value for it.
    Relationships,
    /// Who and what stands on each side of the entry, line by line as in `parts`. At most one in a type and its parents.
    Sides,
}

impl FieldKind {
    /// Whether an entry holds a value for it.
    pub(crate) fn is_stored(self) -> bool {
        !matches!(self, FieldKind::Calculated | FieldKind::Relationships)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EnumOption {
    pub key: String,
    pub label: String,
}

/// One field of a type. `id` is permanent (it is how a key rename is told apart from remove + add);
/// `key` names the value in `attributes`; `label` is display only. `min`/`max` mean length for text,
/// value for numbers and item count for reference lists.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FieldDef {
    pub id: String,
    pub key: String,
    pub label: String,
    pub kind: FieldKind,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub indexed: bool,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub pattern: Option<String>,
    #[serde(default)]
    pub options: Vec<EnumOption>,
    /// A reference's allowed type (that type or its descendants); `None` allows any entry.
    #[serde(default)]
    pub target_type: Option<String>,
    /// The heading of the fact box it stands under; empty for none. Fields with the same one stand together.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[ts(optional, as = "Option<String>")]
    pub group: String,
    /// Of a calculated field only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub calculation: Option<Calculation>,
    /// Of `Relationships` only: which ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<RelationshipsOf>,
    /// Of `Sides` only: its lines, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<SidesPart>>")]
    pub parts: Vec<SidesPart>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InheritedField {
    pub from_type_id: String,
    pub from_type_name: String,
    pub field: FieldDef,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TypeInfo {
    pub id: String,
    pub key: String,
    pub name: String,
    pub parent_type_id: Option<String>,
    #[ts(type = "number")] // small counter; JSON carries it as a plain number
    pub schema_version: i64,
    /// The type's own fields, in order.
    pub fields: Vec<FieldDef>,
    /// Ancestors' fields, root first.
    pub inherited: Vec<InheritedField>,
    /// Entries of this type (not counting child types), archived ones included.
    pub entry_count: u32,
    pub child_count: u32,
}

/// One line of a change preview.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ChangeOp {
    pub description: String,
    /// Entry versions (all timelines, this type and its child types) whose stored values change.
    pub entries_affected: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FieldError {
    pub key: String,
    pub message: String,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Schema {
    #[serde(default)]
    pub(crate) fields: Vec<FieldDef>,
}

impl Schema {
    /// `what` has this schema, for the message.
    pub(crate) fn read(json: &str, what: &str) -> Result<Self, CoreError> {
        let schema: Schema = serde_json::from_str(json)
            .map_err(|e| CoreError::Db(format!("{what} has a damaged schema: {e}")))?;
        // Stored keys reach SQL in migrations, so a hand-edited or imported schema is checked here.
        if let Some(f) = schema.fields.iter().find(|f| !key_ok(&f.key)) {
            return Err(CoreError::Db(format!(
                "{what} has a damaged schema: the key '{}' isn't valid",
                f.key
            )));
        }
        Ok(schema)
    }
}

/// Keys reach SQL (JSON paths, index names), so they are held to this shape before any use.
fn key_ok(key: &str) -> bool {
    let mut c = key.chars();
    c.next().is_some_and(|f| f.is_ascii_lowercase())
        && key.len() <= 63
        && c.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

pub(crate) fn check_key(key: &str) -> Result<(), CoreError> {
    match key_ok(key) {
        true => Ok(()),
        false => Err(bad(format!(
            "'{key}' isn't a valid key: use lowercase letters, digits and _, starting with a letter"
        ))),
    }
}
pub(crate) fn key_used(key: &str) -> CoreError {
    bad(format!(
        "the field key '{key}' is already used in this type's family"
    ))
}

fn sides_twice() -> CoreError {
    bad("a type can have only one field of Sides, counting its parent and child types")
}

/// Without what is left over from another sort of field, which the editor keeps while the author tries sorts.
pub(crate) fn tidy(fields: &[FieldDef]) -> Vec<FieldDef> {
    let trimmed = fields.iter().map(|f| FieldDef {
        group: f.group.trim().into(),
        ..f.clone()
    });
    let fields = trimmed.map(|f| {
        let (calculation, from) = (f.calculation.clone(), f.from.clone());
        let parts = f.parts.iter().map(SidesPart::tidy).collect();
        let plain = FieldDef {
            calculation: None,
            from: None,
            parts: vec![],
            ..f
        };
        let bare = |f| FieldDef {
            required: false,
            indexed: false,
            min: None,
            max: None,
            pattern: None,
            options: vec![],
            target_type: None,
            ..f
        };
        match plain.kind {
            FieldKind::Calculated => FieldDef {
                calculation,
                ..bare(plain)
            },
            FieldKind::Relationships => FieldDef {
                from,
                ..bare(plain)
            },
            FieldKind::Sides => FieldDef {
                parts,
                ..bare(plain)
            },
            _ => plain,
        }
    });
    fields.collect()
}

fn slug(name: &str) -> String {
    let mut s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    s = s
        .split('_')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("_");
    if !s.starts_with(|c: char| c.is_ascii_lowercase()) {
        s = format!("type_{s}");
    }
    s.truncate(50);
    s.trim_end_matches('_').to_string()
}

pub(crate) fn bad(msg: impl Into<String>) -> CoreError {
    CoreError::InvalidType(msg.into())
}

/// The placeholder calendar (until M3): "year N" or "year N day D", D from 1 to `year_days`.
pub fn plain_count_ticks(text: &str, year_days: u32) -> Option<i64> {
    let lower = text.trim().to_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    let (year, day) = match words.as_slice() {
        ["year", y] => (y.parse::<i64>().ok()?, 1),
        ["year", y, "day", d] => (y.parse::<i64>().ok()?, d.parse::<i64>().ok()?),
        _ => return None,
    };
    if day < 1 || day > i64::from(year_days) {
        return None;
    }
    year_start(year, year_days)?.checked_add(day - 1)
}

/// The day a year begins on.
pub(crate) fn year_start(year: i64, year_days: u32) -> Option<i64> {
    year.checked_mul(i64::from(year_days))
}

/// The year a day lies in.
pub(crate) fn year_of(day: i64, year_days: u32) -> i64 {
    day.div_euclid(i64::from(year_days))
}

/// Whole years from one day to another: negative if `to` is the earlier one.
pub(crate) fn whole_years(from: i64, to: i64, year_days: u32) -> i64 {
    (to - from) / i64::from(year_days)
}

/// Creates an index for every key some type marks searchable and drops the rest.
pub(crate) fn sync_indexes(conn: &rusqlite::Connection) -> Result<(), CoreError> {
    let mut wanted = HashSet::new();
    let mut stmt = conn.prepare("SELECT schema_json FROM entity_type")?;
    for json in stmt.query_map([], |r| r.get::<_, String>(0))? {
        let schema: Schema = serde_json::from_str(&json?).unwrap_or_default();
        wanted.extend(
            schema
                .fields
                .into_iter()
                .filter(|f| {
                    f.indexed && f.kind.is_stored() && f.kind != FieldKind::Sides && key_ok(&f.key)
                })
                .map(|f| f.key),
        );
    }
    let existing: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'index' AND name LIKE 'attr\\_%' ESCAPE '\\'")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for name in &existing {
        if !wanted.contains(&name["attr_".len()..]) {
            conn.execute(&format!("DROP INDEX \"{name}\""), [])?;
        }
    }
    for key in wanted {
        conn.execute(
            &format!("CREATE INDEX IF NOT EXISTS \"attr_{key}\" ON entity_version(json_extract(attributes, '$.{key}'))"),
            [],
        )?;
    }
    Ok(())
}

/// Days per year for the placeholder calendar: checked before a universe is created with it.
pub fn check_year_days(days: u32) -> Result<(), CoreError> {
    if days == 0 || days > 100_000 {
        return Err(bad("days per year must be between 1 and 100000"));
    }
    Ok(())
}

pub(crate) fn read_year_days(stored: &str) -> Result<u32, CoreError> {
    let days = stored.parse().unwrap_or(0);
    check_year_days(days).map(|_| days)
}

const SUBTREE: &str = "WITH RECURSIVE sub(id) AS (SELECT ?1 UNION SELECT t.id FROM entity_type t JOIN sub ON t.parent_type_id = sub.id)";

impl Universe {
    pub fn create_type(&self, name: &str, parent: Option<&str>) -> Result<TypeInfo, CoreError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(bad("a type needs a name"));
        }
        if let Some(p) = parent {
            self.type_row(p)?;
        }
        let key = self.free_key("entity_type", name)?;
        let id = uuid::Uuid::now_v7().to_string();
        self.conn.execute(
            "INSERT INTO entity_type(id, key, name, parent_type_id) VALUES (?1, ?2, ?3, ?4)",
            params![id, key, name, parent],
        )?;
        self.type_info(&id)
    }

    /// A key made from `name` that no row of `table` has yet.
    pub(crate) fn free_key(&self, table: &str, name: &str) -> Result<String, CoreError> {
        let base = slug(name);
        let mut key = base.clone();
        for n in 2.. {
            let taken: bool = self.conn.query_row(
                &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE key = ?1)"),
                [&key],
                |r| r.get(0),
            )?;
            if !taken {
                break;
            }
            key = format!("{base}_{n}");
        }
        Ok(key)
    }

    pub fn type_info(&self, id: &str) -> Result<TypeInfo, CoreError> {
        let (key, name, parent, version, schema) = self.type_row(id)?;
        let mut inherited = Vec::new();
        let mut next = parent.clone();
        let mut seen = HashSet::from([id.to_string()]);
        while let Some(pid) = next {
            if !seen.insert(pid.clone()) {
                break; // a cycle cannot be created through this API; stop rather than loop
            }
            let (_, pname, pparent, _, pschema) = self.type_row(&pid)?;
            let mut own: Vec<InheritedField> = pschema
                .fields
                .into_iter()
                .map(|field| InheritedField {
                    from_type_id: pid.clone(),
                    from_type_name: pname.clone(),
                    field,
                })
                .collect();
            own.extend(inherited);
            inherited = own;
            next = pparent;
        }
        let count = |sql: &str| -> Result<u32, CoreError> {
            Ok(self.conn.query_row(sql, [id], |r| r.get(0))?)
        };
        Ok(TypeInfo {
            id: id.to_string(),
            key,
            name,
            parent_type_id: parent,
            schema_version: version,
            fields: schema.fields,
            inherited,
            entry_count: count("SELECT count(*) FROM entity WHERE type_id = ?1")?,
            child_count: count("SELECT count(*) FROM entity_type WHERE parent_type_id = ?1")?,
        })
    }

    pub fn rename_type(&self, id: &str, name: &str) -> Result<(), CoreError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(bad("a type needs a name"));
        }
        self.type_row(id)?;
        self.conn.execute(
            "UPDATE entity_type SET name = ?2 WHERE id = ?1",
            params![id, name],
        )?;
        Ok(())
    }

    /// Only while the type has no entries: their stored values were checked against the old chain.
    pub fn set_type_parent(&self, id: &str, parent: Option<&str>) -> Result<(), CoreError> {
        self.type_info(id)?;
        if let Some(p) = parent {
            if self.subtree(id)?.contains(p) {
                return Err(bad(
                    "a type can't inherit from itself or its own child types",
                ));
            }
            let parent_info = self.type_info(p)?;
            let mut above: HashSet<String> = parent_info
                .inherited
                .iter()
                .map(|f| f.field.key.clone())
                .collect();
            above.extend(parent_info.fields.iter().map(|f| f.key.clone()));
            let has_sides = |fields: &[FieldDef]| fields.iter().any(|f| f.kind == FieldKind::Sides);
            if has_sides(&self.effective_fields(p)?) {
                for t in self.subtree(id)? {
                    if has_sides(&self.type_row(&t)?.4.fields) {
                        return Err(sides_twice());
                    }
                }
            }
            if let Some(k) = self
                .subtree_keys(id)?
                .into_iter()
                .find(|k| above.contains(k))
            {
                return Err(bad(format!(
                    "the field key '{k}' already exists in {}",
                    parent_info.name
                )));
            }
        }
        let subtree_entries: u32 = self.conn.query_row(
            &format!("{SUBTREE} SELECT count(*) FROM entity WHERE type_id IN sub"),
            [id],
            |r| r.get(0),
        )?;
        if subtree_entries > 0 {
            return Err(bad(
                "the parent can only change while the type and its child types have no entries",
            ));
        }
        let before = self.plans()?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE entity_type SET parent_type_id = ?2 WHERE id = ?1",
            params![id, parent],
        )?;
        self.check_calculations(&before)?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_type(&self, id: &str) -> Result<(), CoreError> {
        let info = self.type_info(id)?;
        if info.child_count > 0 {
            return Err(bad(format!(
                "{} has child types; delete or move them first",
                info.name
            )));
        }
        if info.entry_count > 0 {
            return Err(bad(format!("{} still has entries", info.name)));
        }
        // Without it, a list with only this type would allow every type.
        let named_by: Option<String> = self
            .conn
            .query_row(
                "SELECT coalesce(nullif(name, ''), forward_label) FROM relationship_type
                 WHERE EXISTS (SELECT 1 FROM json_each(allowed_source_types) WHERE value = ?1)
                    OR EXISTS (SELECT 1 FROM json_each(allowed_target_types) WHERE value = ?1) LIMIT 1",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(kind) = named_by {
            return Err(bad(format!(
                "the kind of relationship {kind} names {}; take it out there first",
                info.name
            )));
        }
        let before = self.plans()?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM entity_type WHERE id = ?1", [id])?;
        self.check_calculations(&before)?;
        sync_indexes(&tx)?;
        tx.commit()?;
        Ok(())
    }

    /// What applying `fields` as the type's own fields would do. Changes nothing. The calculations in `fields` have
    /// the keys that `fields` have: `with_new_key` puts them in.
    pub fn preview_type_change(
        &self,
        id: &str,
        fields: &[FieldDef],
        base_version: i64,
    ) -> Result<Vec<ChangeOp>, CoreError> {
        let fields = &tidy(fields);
        let info = self.check_change(id, fields, base_version)?;
        let told = self.try_schema(&info, fields)?;
        // Headings have one line for all fields.
        let plain = |fields: &[FieldDef]| -> Vec<FieldDef> {
            let without = |f: &FieldDef| FieldDef {
                group: String::new(),
                ..f.clone()
            };
            fields.iter().map(without).collect()
        };
        let headings: HashMap<&str, &str> =
            (info.fields.iter().map(|f| (&*f.id, &*f.group))).collect();
        let heading_changed = (fields.iter()).any(|f| {
            headings
                .get(&*f.id)
                .is_some_and(|heading| *heading != f.group)
        });
        let (was, fields) = (plain(&info.fields), &plain(fields));
        let old: HashMap<&str, &FieldDef> = was.iter().map(|f| (f.id.as_str(), f)).collect();
        let new_ids: HashSet<&str> = fields.iter().map(|f| f.id.as_str()).collect();
        let mut ops = Vec::new();
        for f in fields {
            match old.get(f.id.as_str()) {
                None => ops.push(ChangeOp {
                    description: format!("Add field '{}' ({})", f.label, f.key),
                    entries_affected: 0,
                }),
                Some(o) if o.key != f.key => {
                    ops.push(ChangeOp {
                        description: format!("Rename key '{}' to '{}'", o.key, f.key),
                        entries_affected: self.holding(id, &o.key)?,
                    });
                    let only_the_key = FieldDef {
                        key: o.key.clone(),
                        ..f.clone()
                    };
                    if **o != only_the_key {
                        ops.push(ChangeOp {
                            description: format!("Change settings of '{}'", f.label),
                            entries_affected: 0,
                        });
                    }
                }
                // One that only got a new key has its own line.
                Some(o)
                    if told.contains(&crate::calculated::updated(&format!("'{}'", f.label)))
                        && **o
                            == (FieldDef {
                                calculation: o.calculation.clone(),
                                ..f.clone()
                            }) => {}
                Some(o) if *o != f => ops.push(ChangeOp {
                    description: format!("Change settings of '{}'", f.label),
                    entries_affected: 0,
                }),
                _ => {}
            }
        }
        for o in &info.fields {
            if let Some(f) = fields.iter().find(|f| f.id == o.id) {
                ops.extend(self.parts_lost(id, o, f)?);
            } else {
                ops.push(ChangeOp {
                    description: format!(
                        "Remove field '{}' ({}) and delete its values",
                        o.label, o.key
                    ),
                    entries_affected: self.holding(id, &o.key)?,
                });
            }
        }
        ops.extend(told.into_iter().map(|description| ChangeOp {
            description,
            entries_affected: 0,
        }));
        let order_changed = {
            let kept_old: Vec<&str> = info
                .fields
                .iter()
                .map(|f| f.id.as_str())
                .filter(|i| new_ids.contains(i))
                .collect();
            let kept_new: Vec<&str> = fields
                .iter()
                .map(|f| f.id.as_str())
                .filter(|i| old.contains_key(i))
                .collect();
            kept_old != kept_new
        };
        if heading_changed {
            ops.push(ChangeOp {
                description: "Change the headings".into(),
                entries_affected: 0,
            });
        }
        if order_changed {
            ops.push(ChangeOp {
                description: "Reorder fields".into(),
                entries_affected: 0,
            });
        }
        Ok(ops)
    }

    /// `write_schema`, taken back at once: refuses what that would refuse.
    fn try_schema(&self, info: &TypeInfo, fields: &[FieldDef]) -> Result<Vec<String>, CoreError> {
        let _taken_back = self.conn.unchecked_transaction()?;
        self.write_schema(info, fields)
    }

    /// Applies `fields` as the type's own fields in one transaction, after a backup. Key renames and
    /// removals reach every version of this type and its child types in every timeline, their assertions,
    /// their field references and the searchable indexes.
    pub fn apply_type_change(
        &mut self,
        id: &str,
        fields: &[FieldDef],
        base_version: i64,
    ) -> Result<TypeInfo, CoreError> {
        let fields = &tidy(fields);
        let info = self.check_change(id, fields, base_version)?;
        // Before the backup: a change that is refused needs none.
        self.try_schema(&info, fields)?;
        let new_ids: HashSet<&str> = fields.iter().map(|f| f.id.as_str()).collect();
        let renames: Vec<(String, String)> = info
            .fields
            .iter()
            .filter_map(|o| {
                fields
                    .iter()
                    .find(|f| f.id == o.id && f.key != o.key)
                    .map(|f| (o.key.clone(), f.key.clone()))
            })
            .collect();
        let removals: Vec<String> = info
            .fields
            .iter()
            .filter(|o| !new_ids.contains(o.id.as_str()))
            .map(|o| o.key.clone())
            .collect();
        if !renames.is_empty() || !removals.is_empty() {
            let version: u32 = self
                .conn
                .query_row(
                    "SELECT value FROM universe_meta WHERE key = 'schema_version'",
                    [],
                    |r| r.get::<_, String>(0),
                )?
                .parse()
                .map_err(|_| CoreError::Db("unreadable schema version".into()))?;
            crate::migrate::backup_named(
                std::path::Path::new(&self.info().path),
                &self.conn,
                "pre-type-change",
                version,
            )?;
        }
        let tx = self.conn.unchecked_transaction()?;
        // First, so the history has the new keys before the first value under them (see history.rs).
        self.write_schema(&info, fields)?;
        let versions = format!(
            "{SUBTREE} SELECT vid FROM entity_version WHERE entity_id IN (SELECT id FROM entity WHERE type_id IN sub)"
        );
        let entities = format!("{SUBTREE} SELECT id FROM entity WHERE type_id IN sub");
        // Two steps through a temporary key so a swap (a→b, b→a) cannot clobber values, with the removals in
        // between: a rename may take a key they free, and the temporary keys mark what the history skips.
        let staged: Vec<(String, String, String)> = renames
            .iter()
            .enumerate()
            .map(|(i, (o, n))| (o.clone(), format!("__sws_rename_{i}"), n.clone()))
            .collect();
        let rename = |step: usize| -> Result<(), CoreError> {
            for (old, tmp, new) in &staged {
                let (from, to) = if step == 0 { (old, tmp) } else { (tmp, new) };
                tx.execute(
                    &format!(
                        "UPDATE entity_version SET attributes = json_remove(json_set(attributes, '$.{to}', json_extract(attributes, '$.{from}')), '$.{from}')
                         WHERE json_type(attributes, '$.{from}') IS NOT NULL AND vid IN ({versions})"
                    ),
                    [id],
                )?;
                tx.execute(&format!("UPDATE assertion SET field_key = ?2 WHERE field_key = ?3 AND entity_id IN ({entities})"), params![id, to, from])?;
                tx.execute(
                    &format!(
                        "UPDATE reference SET field_key = ?2 WHERE kind = 'field' AND field_key = ?3 AND source_kind = 'entity_version'
                         AND CAST(source_id AS INTEGER) IN ({versions})"
                    ),
                    params![id, to, from],
                )?;
            }
            Ok(())
        };
        rename(0)?;
        for key in &removals {
            tx.execute(
                &format!(
                    "UPDATE entity_version SET attributes = json_remove(attributes, '$.{key}')
                     WHERE json_type(attributes, '$.{key}') IS NOT NULL AND vid IN ({versions})"
                ),
                [id],
            )?;
            tx.execute(
                &format!(
                    "DELETE FROM assertion WHERE field_key = ?2 AND entity_id IN ({entities})"
                ),
                params![id, key],
            )?;
            tx.execute(
                &format!(
                    "DELETE FROM reference WHERE kind = 'field' AND field_key = ?2 AND source_kind = 'entity_version'
                     AND CAST(source_id AS INTEGER) IN ({versions})"
                ),
                params![id, key],
            )?;
        }
        rename(1)?;
        sync_indexes(&tx)?;
        tx.commit()?;
        self.type_info(id)
    }

    /// Checks attributes against the type's effective fields (ancestors' and its own). Unknown keys are
    /// ignored. Used when entries are written (#9).
    pub fn validate_attributes(
        &self,
        type_id: &str,
        attrs: &Value,
    ) -> Result<Vec<FieldError>, CoreError> {
        self.field_errors(&self.effective_fields(type_id)?, attrs)
    }

    /// The type's fields, its ancestors' first.
    pub(crate) fn effective_fields(&self, type_id: &str) -> Result<Vec<FieldDef>, CoreError> {
        let info = self.type_info(type_id)?;
        let inherited = info.inherited.into_iter().map(|f| f.field);
        Ok(inherited.chain(info.fields).collect())
    }

    pub(crate) fn field_errors(
        &self,
        fields: &[FieldDef],
        attrs: &Value,
    ) -> Result<Vec<FieldError>, CoreError> {
        let mut errors = Vec::new();
        for f in fields.iter().filter(|f| f.kind.is_stored()) {
            let v = attrs.get(&f.key).filter(|v| !v.is_null());
            let empty = match v {
                None => true,
                Some(Value::String(s)) => s.is_empty(),
                Some(Value::Array(a)) => a.is_empty(),
                _ => false,
            };
            let mut err = |m: String| {
                errors.push(FieldError {
                    key: f.key.clone(),
                    message: m,
                })
            };
            if empty {
                if f.required {
                    err(format!("{} is required", f.label));
                }
                continue;
            }
            if let Some(m) = self.value_problem(f, v.unwrap())? {
                err(m);
            }
        }
        Ok(errors)
    }

    pub fn calendar_year_days(&self) -> Result<u32, CoreError> {
        let v: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM universe_meta WHERE key = 'calendar_year_days'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(v.and_then(|s| read_year_days(&s).ok()).unwrap_or(365))
    }

    pub fn set_calendar_year_days(&self, days: u32) -> Result<(), CoreError> {
        check_year_days(days)?;
        self.conn.execute(
            "INSERT INTO universe_meta(key, value) VALUES ('calendar_year_days', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [days.to_string()],
        )?;
        Ok(())
    }

    fn type_row(
        &self,
        id: &str,
    ) -> Result<(String, String, Option<String>, i64, Schema), CoreError> {
        let row: Option<(String, String, Option<String>, i64, String)> = self
            .conn
            .query_row(
                "SELECT key, name, parent_type_id, schema_version, schema_json FROM entity_type WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let (key, name, parent, version, json) =
            row.ok_or_else(|| CoreError::NotFound(format!("type {id}")))?;
        let schema = Schema::read(&json, &format!("type {name}"))?;
        Ok((key, name, parent, version, schema))
    }

    pub(crate) fn subtree(&self, id: &str) -> Result<HashSet<String>, CoreError> {
        let mut stmt = self
            .conn
            .prepare(&format!("{SUBTREE} SELECT id FROM sub"))?;
        let ids = stmt
            .query_map([id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    /// Own field keys of every type in the subtree (the type itself included).
    fn subtree_keys(&self, id: &str) -> Result<Vec<String>, CoreError> {
        let mut keys = Vec::new();
        for t in self.subtree(id)? {
            keys.extend(self.type_row(&t)?.4.fields.into_iter().map(|f| f.key));
        }
        Ok(keys)
    }

    /// Entry versions of the type's subtree that hold a value for `key`.
    fn holding(&self, id: &str, key: &str) -> Result<u32, CoreError> {
        Ok(self.conn.query_row(
            &format!(
                "{SUBTREE} SELECT count(*) FROM entity_version WHERE json_type(attributes, '$.{key}') IS NOT NULL
                 AND entity_id IN (SELECT id FROM entity WHERE type_id IN sub)"
            ),
            [id],
            |r| r.get(0),
        )?)
    }

    /// The keys its parents and its child types have.
    pub(crate) fn keys_around(&self, info: &TypeInfo) -> Result<HashSet<String>, CoreError> {
        let mut keys: HashSet<String> =
            info.inherited.iter().map(|f| f.field.key.clone()).collect();
        for t in self.subtree(&info.id)?.iter().filter(|t| **t != info.id) {
            keys.extend(self.subtree_keys(t)?);
        }
        Ok(keys)
    }

    fn check_change(
        &self,
        id: &str,
        fields: &[FieldDef],
        base_version: i64,
    ) -> Result<TypeInfo, CoreError> {
        let info = self.type_info(id)?;
        if info.schema_version != base_version {
            return Err(CoreError::Stale(format!(
                "{} changed since you opened it; reload it and redo your edits",
                info.name
            )));
        }
        let mut sides = (fields.iter())
            .filter(|f| f.kind == FieldKind::Sides)
            .count();
        if sides > 0 {
            sides += (info.inherited.iter())
                .filter(|f| f.field.kind == FieldKind::Sides)
                .count();
            for t in self.subtree(id)?.iter().filter(|t| *t != id) {
                let below = self.type_row(t)?.4.fields;
                sides += below.iter().filter(|f| f.kind == FieldKind::Sides).count();
            }
        }
        if sides > 1 {
            return Err(sides_twice());
        }
        let mut keys = self.keys_around(&info)?;
        let mut ids = HashSet::new();
        for f in fields {
            self.check_field(f)?;
            if !keys.insert(f.key.clone()) {
                return Err(key_used(&f.key));
            }
            if f.id.is_empty() || !ids.insert(f.id.as_str()) {
                return Err(bad("every field needs its own id"));
            }
            let old = info.fields.iter().find(|o| o.id == f.id);
            self.check_clashes(old, f)?;
            if let Some(old) = old
                && old.kind != f.kind
                // A value under one that holds none isn't seen: this way it is again.
                && old.kind.is_stored()
                && self.holding(id, &old.key)? > 0
            {
                return Err(bad(format!(
                    "{}: the field type can't change while entries have values; add a new field instead",
                    f.label
                )));
            }
            // Values no field has, from an import: under one that holds none they would be there and never seen.
            if !f.kind.is_stored()
                && info.fields.iter().all(|o| o.key != f.key)
                && self.holding(id, &f.key)? > 0
            {
                return Err(bad(format!(
                    "{}: entries already have values under the key '{}'; give this field another key",
                    f.label, f.key
                )));
            }
        }
        Ok(info)
    }

    /// What must hold for a field by itself, whatever has it.
    pub(crate) fn check_field(&self, f: &FieldDef) -> Result<(), CoreError> {
        check_key(&f.key)?;
        if f.label.trim().is_empty() {
            return Err(bad(format!("the field '{}' needs a label", f.key)));
        }
        if let (Some(lo), Some(hi)) = (f.min, f.max)
            && lo > hi
        {
            return Err(bad(format!("{}: min is greater than max", f.label)));
        }
        if let Some(p) = &f.pattern {
            Regex::new(p)
                .map_err(|e| bad(format!("{}: the pattern doesn't work: {e}", f.label)))?;
        }
        if f.kind == FieldKind::Enum {
            let mut seen = HashSet::new();
            if f.options.is_empty()
                || f.options
                    .iter()
                    .any(|o| o.key.trim().is_empty() || !seen.insert(o.key.trim()))
            {
                return Err(bad(format!(
                    "{}: a choice field needs at least one option, each with its own key",
                    f.label
                )));
            }
        }
        let calculation = f.calculation.as_ref().map_or("", |c| c.expression.trim());
        if f.kind == FieldKind::Calculated && calculation.is_empty() {
            return Err(bad(format!("{}: there is no calculation yet", f.label)));
        }
        if f.kind == FieldKind::Relationships && f.from.is_none() {
            return Err(bad(format!("{}: choose a kind of relationship", f.label)));
        }
        if f.kind == FieldKind::Sides {
            self.check_parts(f)?;
        }
        if let Some(t) = &f.target_type
            && self.type_row(t).is_err()
        {
            return Err(bad(format!("{}: the target type doesn't exist", f.label)));
        }
        Ok(())
    }

    fn value_problem(&self, f: &FieldDef, v: &Value) -> Result<Option<String>, CoreError> {
        let range = |n: f64, what: &str| -> Option<String> {
            match (f.min, f.max) {
                (Some(lo), _) if n < lo => {
                    Some(format!("{}: {what} must be at least {lo}", f.label))
                }
                (_, Some(hi)) if n > hi => {
                    Some(format!("{}: {what} must be at most {hi}", f.label))
                }
                _ => None,
            }
        };
        Ok(match (f.kind, v) {
            (FieldKind::Text | FieldKind::RichText, Value::String(s)) => {
                range(s.chars().count() as f64, "length").or_else(|| {
                    let p = f.pattern.as_deref().filter(|_| f.kind == FieldKind::Text)?;
                    let re = Regex::new(&format!("^(?:{p})$")).ok()?;
                    (!re.is_match(s)).then(|| format!("{} doesn't match its pattern", f.label))
                })
            }
            (FieldKind::Number, Value::Number(n)) => {
                range(n.as_f64().unwrap_or(f64::NAN), "the value")
            }
            (FieldKind::Boolean, Value::Bool(_)) => None,
            (FieldKind::Enum, Value::String(s)) => (!f.options.iter().any(|o| &o.key == s))
                .then(|| format!("{}: '{s}' isn't one of its options", f.label)),
            (FieldKind::Date, Value::Object(o)) => {
                let tick = |end: &str| o.get(end).map(|e| e.get("ticks").and_then(Value::as_i64));
                match (tick("from"), tick("to")) {
                    (Some(None), _) | (_, Some(None)) => {
                        Some(format!("{}: a date needs a readable year", f.label))
                    }
                    (Some(Some(a)), Some(Some(b))) if a > b => {
                        Some(format!("{}: the start is after the end", f.label))
                    }
                    (None, None) => Some(format!("{}: enter a start or an end", f.label)),
                    _ => None,
                }
            }
            (FieldKind::Reference, Value::String(id)) => self.reference_problem(f, id)?,
            (FieldKind::ReferenceList, Value::Array(items)) => {
                let mut problem = range(items.len() as f64, "the number of entries");
                for item in items {
                    if problem.is_some() {
                        break;
                    }
                    problem = match item.as_str() {
                        Some(id) => self.reference_problem(f, id)?,
                        None => Some(format!("{}: each item must be an entry", f.label)),
                    };
                }
                problem
            }
            (FieldKind::Sides, v) => crate::sides::problem(&f.label, v),
            _ => Some(format!("{} has the wrong kind of value", f.label)),
        })
    }

    fn reference_problem(&self, f: &FieldDef, id: &str) -> Result<Option<String>, CoreError> {
        let ty: Option<String> = self
            .conn
            .query_row("SELECT type_id FROM entity WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(match (ty, &f.target_type) {
            (None, _) => Some(format!("{}: the linked entry doesn't exist", f.label)),
            (Some(t), Some(target)) if !self.subtree(target)?.contains(&t) => Some(format!(
                "{}: the linked entry isn't of the allowed type",
                f.label
            )),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_slugs() {
        assert!(
            key_ok("title")
                && key_ok("a1_b")
                && !key_ok("1a")
                && !key_ok("Title")
                && !key_ok("a-b")
                && !key_ok("")
        );
        assert_eq!(slug("Living being"), "living_being");
        assert_eq!(slug("  Ætherial  Places!! "), "therial_places");
        assert_eq!(slug("42"), "type_42");
    }
}
