//! Relationships between entries (#21): their kinds, which are data, and the rules they are held to. Circles
//! and types that aren't allowed are refused; anything else that doesn't fit is saved and pointed out, worked
//! out anew on every reading. Design: docs/superpowers/specs/2026-12-23-relationships-design.md.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use rusqlite::{ErrorCode, OptionalExtension, Params, named_params, params};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value, json};
use ts_rs::TS;

use crate::as_of::{Presence, known, presence};
use crate::browse::BY_IDS;
use crate::dates::{Bounds, Calendars, OPEN_END, OPEN_START, bounds, crossed, unread, whole};
use crate::entries::{json_object, refused};
use crate::resolve::{Fact, resolved, resolved_from, versions};
use crate::types::{Schema, bad};
use crate::{ChangeOp, CoreError, FieldDef, FieldError, FieldKind, Universe};

pub(crate) mod chronology;
pub(crate) mod graph;
pub(crate) mod presets;

/// How a kind reads for one choice of a field, from each side.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Words {
    pub forward: String,
    pub inverse: String,
}

/// Words that depend on a choice field of the entry whose page it is, by the choice's key.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct WordsByField {
    /// The field's permanent id.
    pub field: String,
    pub words: BTreeMap<String, Words>,
}

/// Other ways a kind reads. Whatever is empty falls back to the plain labels.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Wording {
    /// Once it has ended.
    pub forward_past: String,
    pub inverse_past: String,
    pub by_field: Option<WordsByField>,
}

/// A kind of relationship. If it isn't `directed`, the forward and source values count for both sides.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RelationshipType {
    /// Empty for a new kind.
    pub id: String,
    /// Made from the first name; it never changes.
    pub key: String,
    pub name: String,
    pub forward_label: String,
    pub inverse_label: String,
    pub wording: Wording,
    pub directed: bool,
    /// It never runs in a circle.
    pub acyclic: bool,
    pub source_must_exist: bool,
    pub target_must_exist: bool,
    /// Type ids, child types included; an empty list allows every type.
    pub allowed_source_types: Vec<String>,
    pub allowed_target_types: Vec<String>,
    /// How many sources one target may have at one moment; `None` is any number.
    pub max_sources: Option<u32>,
    pub max_targets: Option<u32>,
    pub fields: Vec<FieldDef>,
    /// Relationships of this kind in all timelines together. Ignored when saving.
    #[serde(default)]
    pub used: u32,
    /// What can't be read of it, which an import can bring. Such a kind can only be deleted. Ignored when saving.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub damaged: Option<String>,
}

/// A real relationship of a kind, as it reads from each side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RelatedPair {
    pub source: RelatedEntry,
    pub target: RelatedEntry,
    /// On the source's page.
    pub forward: String,
    /// On the target's page.
    pub inverse: String,
}

/// The entry at the other end, or the one that claims it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RelatedEntry {
    pub id: String,
    pub name: String,
    pub type_name: String,
    pub archived: bool,
}

/// Where a date stands in the main calendar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Position {
    /// The year, and how much of it has gone by. Only for drawing: it is rounded.
    pub at: f64,
    /// The year as it is written, without the word "year".
    pub year: String,
    /// For sorting, as text: the earlier one comes first. A page would round the number.
    pub exact: String,
}

/// A relationship as it reads from one entry's page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Related {
    /// The same in every timeline.
    pub id: String,
    /// The kind's id.
    pub kind: String,
    /// The page's entry is the target.
    pub inverse: bool,
    pub phrase: String,
    pub other: RelatedEntry,
    /// As typed; empty if nothing was.
    pub from: String,
    pub to: String,
    /// The earliest and latest each end can be; `None` is open. A whole year counts as its beginning here.
    pub from_lo: Option<Position>,
    pub from_hi: Option<Position>,
    pub to_lo: Option<Position>,
    pub to_hi: Option<Position>,
    /// Whether it was there at the moment that is looked at (see `Universe::as_of`) isn't sure.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub perhaps: bool,
    pub strength: Option<f64>,
    pub status: String,
    pub canon_status: String,
    pub source: String,
    pub notes: String,
    /// The kind's own fields, by key, as JSON text.
    pub metadata: String,
    pub claimed_by: Option<RelatedEntry>,
    /// Whether the timeline holds its own version of it.
    pub own_version: bool,
    /// Taken out of this timeline, though the parent timeline has it.
    pub removed: bool,
    /// What doesn't fit. `key`: `type`, `limit`, `from`, `to`, `dates` or `metadata.<field key>`; or only `kind`, if
    /// the kind itself is damaged.
    pub problems: Vec<FieldError>,
}

/// The parts of a relationship to change; `None` leaves a part as it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct RelationshipPatch {
    /// "year N", "year N day D" or "between A and B"; empty for an open end.
    #[ts(optional)]
    pub from: Option<String>,
    #[ts(optional)]
    pub to: Option<String>,
    /// The ends whose words are to be read again although they stay the same; see `DateLook::anew`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub anew: Vec<String>,
    /// `null` clears it.
    #[serde(deserialize_with = "given")]
    #[ts(optional, type = "number | null")]
    pub strength: Option<Option<f64>>,
    #[ts(optional)]
    pub status: Option<String>,
    #[ts(optional)]
    pub canon_status: Option<String>,
    #[ts(optional)]
    pub source: Option<String>,
    #[ts(optional)]
    pub notes: Option<String>,
    /// The whole object, as JSON text.
    #[ts(optional)]
    pub metadata: Option<String>,
}

/// Tells `null` from a value that isn't there.
fn given<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<f64>>, D::Error> {
    Option::deserialize(d).map(Some)
}

/// A row of `relationship`.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    lineage: String,
    timeline: String,
    kind: String,
    source: String,
    target: String,
    from: Bounds,
    to: Bounds,
    dates: String,
    strength: Option<f64>,
    canon_status: String,
    perspective: Option<String>,
    source_ref: Option<String>,
    metadata: String,
    tombstone: bool,
    status: String,
    notes: String,
}

impl Row {
    /// From `SELECT *`. By position: finding every column by its name takes longer than the query.
    fn read(r: &rusqlite::Row) -> rusqlite::Result<Self> {
        Ok(Row {
            lineage: r.get(1)?,
            timeline: r.get(2)?,
            kind: r.get(3)?,
            source: r.get(4)?,
            target: r.get(5)?,
            from: (r.get(6)?, r.get(7)?),
            to: (r.get(8)?, r.get(9)?),
            dates: r.get(10)?,
            strength: r.get(11)?,
            canon_status: r.get(12)?,
            perspective: r.get(13)?,
            source_ref: r.get(14)?,
            metadata: r.get(15)?,
            tombstone: r.get(16)?,
            status: r.get(17)?,
            notes: r.get(18)?,
        })
    }

    fn whole_dates(&self) -> Map<String, Value> {
        whole(&self.dates, self.from, self.to)
    }

    /// The time it certainly lasted: `None` for a claim, no time at all, or dates that can't be read or make no
    /// sense.
    fn certain(&self) -> Option<Bounds> {
        let (from, to) = (self.from.1, self.to.0);
        if self.perspective.is_some() || from >= to {
            return None;
        }
        let dates = self.whole_dates();
        (unread(&dates).is_empty() && !crossed(&dates)).then_some((from, to))
    }
}

pub(crate) fn object(text: &str) -> Map<String, Value> {
    serde_json::from_str(text).unwrap_or_default()
}

/// What the author typed for one end.
pub(crate) fn entered<'a>(dates: &'a Map<String, Value>, end: &str) -> &'a str {
    let text = dates.get(end).and_then(|d| d.get("entered"));
    text.and_then(Value::as_str).unwrap_or_default()
}

/// The stretches in which more than `limit` of `spans` hold at once. An end is the first moment after.
fn crowded(spans: &[Bounds], limit: u32) -> Vec<Bounds> {
    let mut steps: Vec<Bounds> = spans
        .iter()
        .flat_map(|(from, to)| [(*from, 1), (*to, -1)])
        .collect();
    steps.sort(); // at one moment, ends come before starts
    let (mut out, mut depth, mut since) = (vec![], 0, None);
    for (at, step) in steps {
        depth += step;
        match since {
            None if depth > i64::from(limit) => since = Some(at),
            Some(from) if depth <= i64::from(limit) => {
                out.push((from, at));
                since = None;
            }
            _ => {}
        }
    }
    out
}

/// The word for the entry's own field value, else the past form if it has ended, else the plain label.
fn phrase(kind: &RelationshipType, inverse: bool, choice: Option<&str>, ended: bool) -> String {
    let inverse = inverse && kind.directed;
    let side = |forward: &str, inverted: &str| {
        let words = if inverse { inverted } else { forward };
        (!words.is_empty()).then(|| words.to_string())
    };
    let w = &kind.wording;
    let words = w.by_field.as_ref().zip(choice);
    words
        .and_then(|(by, choice)| by.words.get(choice))
        .and_then(|words| side(&words.forward, &words.inverse))
        .or_else(|| side(&w.forward_past, &w.inverse_past).filter(|_| ended))
        .or_else(|| side(&kind.forward_label, &kind.inverse_label))
        .unwrap_or_default()
}

/// Which end of a kind an entry stands at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum End {
    Source,
    Target,
    /// For a kind without a direction.
    Either,
}

/// A kind, and where in it an entry stands.
type Place = (String, End, String);

struct Rules {
    kind: RelationshipType,
    /// Child types included; `None` allows every type.
    sources: Option<HashSet<String>>,
    targets: Option<HashSet<String>>,
}

impl Rules {
    fn kind_allows(&self, end: End, type_id: &str) -> bool {
        let allowed = match end {
            End::Target => &self.targets,
            _ => &self.sources,
        };
        allowed.as_ref().is_none_or(|types| types.contains(type_id))
    }

    /// The entries of a row whose number is limited, where they stand, and the limit.
    fn limits<'a>(&self, row: &'a Row) -> Vec<(End, &'a str, u32)> {
        let k = &self.kind;
        let ends = match k.directed {
            true => [
                (End::Target, &row.target, k.max_sources),
                (End::Source, &row.source, k.max_targets),
            ],
            false => {
                let max = k.max_targets.or(k.max_sources);
                let other = max.filter(|_| row.source != row.target);
                [
                    (End::Either, &row.source, max),
                    (End::Either, &row.target, other),
                ]
            }
        };
        let limited = ends
            .into_iter()
            .filter_map(|(end, id, max)| Some((end, id.as_str(), max?)));
        limited.collect()
    }
}

/// What the rules need to know of an entry, as the timeline shows it.
struct Life {
    name: String,
    type_id: String,
    type_name: String,
    archived: bool,
    from: Bounds,
    to: Bounds,
    dates: String,
    canon_status: String,
    attributes: String,
}

/// Works out what doesn't fit in one timeline, and remembers what it asked.
struct Look<'a> {
    u: &'a Universe,
    timeline: &'a str,
    calendars: Calendars,
    rules: HashMap<String, Rules>,
    lives: HashMap<String, Life>,
    crowds: HashMap<Place, Vec<Bounds>>,
}

impl<'a> Look<'a> {
    fn new(u: &'a Universe, timeline: &'a str) -> Result<Self, CoreError> {
        Ok(Look {
            u,
            timeline,
            calendars: u.calendars()?,
            rules: HashMap::new(),
            lives: HashMap::new(),
            crowds: HashMap::new(),
        })
    }

    /// Reads the kinds and entries of `rows`.
    fn prepare<'r>(
        &mut self,
        rows: impl IntoIterator<Item = &'r Row> + Clone,
    ) -> Result<(), CoreError> {
        for row in rows.clone() {
            if !self.rules.contains_key(&row.kind) {
                let rules = self.u.rules(self.u.kind(&row.kind)?)?;
                self.rules.insert(row.kind.clone(), rules);
            }
        }
        let ids = rows
            .into_iter()
            .flat_map(|r| [Some(&r.source), Some(&r.target), r.perspective.as_ref()])
            .flatten()
            .filter(|id| !self.lives.contains_key(*id))
            .collect();
        self.read_lives(ids)
    }

    fn read_lives(&mut self, ids: BTreeSet<&String>) -> Result<(), CoreError> {
        let mut stmt = self.u.conn.prepare_cached(&format!(
            "SELECT x.entity_id, x.name, x.exists_from_lo, x.exists_from_hi, x.exists_to_lo, x.exists_to_hi,
                    x.dates_meta, x.canon_status, x.attributes, e.type_id, t.name AS type_name, e.archived_at IS NOT NULL AS archived
             FROM ({}) x JOIN entity e ON e.id = x.entity_id JOIN entity_type t ON t.id = e.type_id",
            resolved(Fact::Entity, BY_IDS)
        ))?;
        let ids = json!(ids).to_string();
        let found = stmt.query_map(named_params! {":tl": self.timeline, ":ids": ids}, |r| {
            let life = Life {
                name: r.get("name")?,
                type_id: r.get("type_id")?,
                type_name: r.get("type_name")?,
                archived: r.get("archived")?,
                from: (r.get("exists_from_lo")?, r.get("exists_from_hi")?),
                to: (r.get("exists_to_lo")?, r.get("exists_to_hi")?),
                dates: r.get("dates_meta")?,
                canon_status: r.get("canon_status")?,
                attributes: r.get("attributes")?,
            };
            Ok((r.get("entity_id")?, life))
        })?;
        for life in found {
            let (id, life) = life?;
            self.lives.insert(id, life);
        }
        Ok(())
    }

    /// Finds where the entries of `rows` have more than allowed, with a few questions for each kind.
    fn read_limits(&mut self, rows: &[Row]) -> Result<(), CoreError> {
        let mut wanted: HashMap<&str, HashSet<(End, String)>> = HashMap::new();
        for row in rows.iter().filter(|r| !r.tombstone) {
            let limits = self.rules[&row.kind].limits(row).into_iter();
            let of = wanted.entry(&row.kind).or_default();
            of.extend(limits.map(|(end, id, _)| (end, id.to_string())));
        }
        for (kind, mut places) in wanted {
            // Whether the other entries are in this timeline takes most of the time, and leaving some out never
            // makes it more than allowed: so that is asked only where it could be.
            for visible in [false, true] {
                let mut all: HashMap<String, Row> = HashMap::new();
                for (column, side) in [("source_id", End::Source), ("target_id", End::Target)] {
                    let here = places
                        .iter()
                        .filter(|(end, _)| *end == side || *end == End::Either);
                    let ids: HashSet<&String> = here.map(|(_, id)| id).collect();
                    if ids.is_empty() {
                        continue;
                    }
                    let found = self.u.rows(
                        &of_kind_among_sql(column, visible),
                        named_params! {":tl": self.timeline, ":ids": json!(ids).to_string(), ":kind": kind},
                    )?;
                    all.extend(found.into_iter().map(|r| (r.lineage.clone(), r)));
                }
                self.crowds.retain(|(k, ..), _| k != kind);
                let all: Vec<Row> = all.into_values().collect();
                self.prepare_limits(&all);
                // Of the entries at the other ends of those, not everything was read.
                self.crowds.retain(|(k, end, id), crowds| {
                    k != kind || (!crowds.is_empty() && places.contains(&(*end, id.clone())))
                });
                places.retain(|(end, id)| {
                    self.crowds
                        .contains_key(&(kind.to_string(), *end, id.clone()))
                });
            }
        }
        Ok(())
    }

    /// The same, if `rows` are all there are of their kind here.
    fn prepare_limits(&mut self, rows: &[Row]) {
        let mut spans: HashMap<Place, (u32, Vec<Bounds>)> = HashMap::new();
        for row in rows {
            for (end, id, limit) in self.rules[&row.kind].limits(row) {
                let of = spans.entry((row.kind.clone(), end, id.into()));
                let of = of.or_insert((limit, vec![]));
                of.1.extend(row.certain());
            }
        }
        let crowds = spans
            .into_iter()
            .map(|(key, (limit, spans))| (key, crowded(&spans, limit)));
        self.crowds.extend(crowds);
    }

    /// Whether `row` holds at a moment when its entry `id` has more than allowed.
    fn is_crowded(&self, row: &Row, end: End, id: &str) -> bool {
        let crowds = self.crowds.get(&(row.kind.clone(), end, id.to_string()));
        let Some((from, to)) = row.certain() else {
            return false;
        };
        crowds.is_some_and(|c| c.iter().any(|c| c.0 < to && from < c.1))
    }

    fn problems(&self, row: &Row) -> Result<Vec<FieldError>, CoreError> {
        let mut out = vec![];
        let mut add = |key: &str, message: String| {
            out.push(FieldError {
                key: key.into(),
                message,
            })
        };
        let rules = &self.rules[&row.kind];
        if let Some(damaged) = &rules.kind.damaged {
            add("kind", damaged.clone());
            return Ok(out);
        }
        for (end, id) in [(End::Source, &row.source), (End::Target, &row.target)] {
            if let Some(life) = self.lives.get(id)
                && !rules.kind_allows(end, &life.type_id)
            {
                add(
                    "type",
                    not_allowed(&rules.kind, &life.name, &life.type_name),
                );
            }
        }
        let dates = row.whole_dates();
        for end in unread(&dates) {
            add(
                end,
                "This date couldn't be read; use \"year N\", \"year N day D\" or \"between A and B\"".into(),
            );
        }
        let backwards = self.calendars.backwards(&dates);
        if backwards {
            add("dates", "The start is after the end".into());
        }
        let must = [
            (rules.kind.source_must_exist, &row.source),
            (rules.kind.target_must_exist, &row.target),
        ];
        for (_, id) in must.into_iter().filter(|(must, _)| *must && !backwards) {
            if let Some(life) = self.lives.get(id) {
                for message in outside(row, life, &self.calendars) {
                    add("dates", message);
                }
            }
        }
        if !rules.kind.fields.is_empty() {
            let values = Value::Object(object(&row.metadata));
            for e in self.u.field_errors(&rules.kind.fields, &values)? {
                add(&format!("metadata.{}", e.key), e.message);
            }
        }
        for (end, id, limit) in rules.limits(row) {
            if self.is_crowded(row, end, id) {
                let kind = &self.rules[&row.kind].kind;
                let label = phrase(kind, end == End::Target, None, false);
                let name = self.lives.get(id).map_or("", |l| named(&l.name));
                out.push(FieldError {
                    key: "limit".into(),
                    message: format!("{name}: {label} more than {limit} at the same time"),
                });
            }
        }
        Ok(out)
    }

    /// `row` as it reads from the page of `entry`, without what doesn't fit. `fields` and `values` are the entry's.
    fn line(
        &self,
        entry: &str,
        fields: &[FieldDef],
        values: &Map<String, Value>,
        row: Row,
    ) -> Result<Related, CoreError> {
        let inverse = row.source != entry;
        let other = if inverse { &row.source } else { &row.target };
        let kind = &self.rules[&row.kind].kind;
        let by_field = kind.wording.by_field.as_ref();
        let choice = by_field
            .and_then(|by| fields.iter().find(|f| f.id == by.field))
            .and_then(|f| values.get(&f.key)?.as_str());
        let then = self.then(&row);
        let ended = then.map_or(row.to != OPEN_END, |then| then == Presence::Over);
        let mut dates = row.whole_dates();
        let (mut from, mut to) = (row.from, row.to);
        if let Some(at) = self.calendars.until {
            dates = known(&self.calendars, &dates, at);
            from = if dates.contains_key("from") {
                from
            } else {
                OPEN_START
            };
            to = if dates.contains_key("to") {
                to
            } else {
                OPEN_END
            };
        }
        let calendar = &self.calendars.main;
        let moments = |(lo, hi): Bounds| {
            let whole_year = calendar.year_at(lo) == Some((lo, hi));
            [lo, if whole_year { lo } else { hi }].map(|at| {
                let exact = format!("{:016x}", at.abs_diff(i64::MIN));
                let (at, year) = calendar.place(at)?;
                Some(Position { at, year, exact })
            })
        };
        let ([from_lo, from_hi], [to_lo, to_hi]) = (moments(from), moments(to));
        Ok(Related {
            kind: row.kind.clone(),
            inverse,
            phrase: phrase(kind, inverse, choice, ended),
            other: self.entry(other)?,
            from: entered(&dates, "from").into(),
            to: entered(&dates, "to").into(),
            from_lo,
            from_hi,
            to_lo,
            to_hi,
            perhaps: then == Some(Presence::Perhaps),
            claimed_by: row
                .perspective
                .as_ref()
                .map(|id| self.entry(id))
                .transpose()?,
            own_version: row.timeline == self.timeline,
            removed: row.tombstone,
            problems: vec![],
            id: row.lineage,
            strength: row.strength,
            status: row.status,
            canon_status: row.canon_status,
            source: row.source_ref.unwrap_or_default(),
            notes: row.notes,
            metadata: row.metadata,
        })
    }

    /// Whether a relationship is there at the moment that is looked at: it ends with whoever must exist for it.
    /// `None` if all of time is shown.
    fn then(&self, row: &Row) -> Option<Presence> {
        let at = self.calendars.until?;
        let kind = &self.rules[&row.kind].kind;
        let must = [
            (kind.source_must_exist, &row.source),
            (kind.target_must_exist, &row.target),
        ];
        let lives = must.into_iter().filter(|(must, _)| *must);
        let lives = lives.filter_map(|(_, id)| self.lives.get(id));
        let mut all = vec![row.whole_dates()];
        all.extend(lives.map(|life| whole(&life.dates, life.from, life.to)));
        let all = all.iter().map(|d| presence(&self.calendars, d, at));
        all.min_by_key(|p| *p as u8)
    }

    /// The order on a page: by the kind's name, the side, the words, the start and the other entry.
    fn in_order(&self, mut lines: Vec<(i64, Related)>) -> Vec<Related> {
        lines.sort_by_cached_key(|(start, r)| {
            (
                self.rules[&r.kind].kind.name.to_lowercase(),
                r.kind.clone(),
                r.inverse,
                r.phrase.clone(),
                (*start, r.other.name.to_lowercase(), r.id.clone()),
            )
        });
        lines.into_iter().map(|(_, r)| r).collect()
    }

    /// An entry a page names. One that isn't in this timeline goes by the name it has elsewhere.
    fn entry(&self, id: &str) -> Result<RelatedEntry, CoreError> {
        if let Some(life) = self.lives.get(id) {
            return Ok(RelatedEntry {
                id: id.into(),
                name: life.name.clone(),
                type_name: life.type_name.clone(),
                archived: life.archived,
            });
        }
        Ok(self.u.conn.query_row(
            "SELECT e.id, coalesce((SELECT n.name FROM entity_version n WHERE n.entity_id = e.id
                                    ORDER BY n.timeline_id <> 'canon', n.vid LIMIT 1), ''),
                    t.name, e.archived_at IS NOT NULL
             FROM entity e JOIN entity_type t ON t.id = e.type_id WHERE e.id = ?1",
            [id],
            |r| {
                Ok(RelatedEntry {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    type_name: r.get(2)?,
                    archived: r.get(3)?,
                })
            },
        )?)
    }
}

/// See `Universe::every_relationship`.
pub(crate) struct EveryRelationship<'a> {
    look: Look<'a>,
    rows: Vec<Row>,
    /// Which of `rows` each entry is in.
    of: HashMap<String, Vec<usize>>,
}

impl EveryRelationship<'_> {
    pub(crate) fn is_directed(&self, kind: &str) -> bool {
        self.look.rules.get(kind).is_none_or(|r| r.kind.directed)
    }

    /// Those of one entry, as they read from its page, without what doesn't fit.
    pub(crate) fn of(
        &self,
        entry: &str,
        fields: &[FieldDef],
        values: &Map<String, Value>,
    ) -> Result<Vec<Related>, CoreError> {
        let rows = self.of.get(entry).into_iter().flatten();
        let lines = rows.map(|i| {
            let row = self.rows[*i].clone();
            Ok((row.from.0, self.look.line(entry, fields, values, row)?))
        });
        Ok(self.look.in_order(lines.collect::<Result<_, CoreError>>()?))
    }
}

pub(crate) fn named(name: &str) -> &str {
    if name.is_empty() { "(no name)" } else { name }
}

fn not_allowed(kind: &RelationshipType, name: &str, type_name: &str) -> String {
    format!(
        "{}: {} is of the type {type_name}, which isn't allowed here",
        kind.name,
        named(name)
    )
}

/// How a relationship certainly goes beyond the life of an entry. An open end isn't compared (KI-010).
fn outside(row: &Row, life: &Life, calendars: &Calendars) -> Vec<String> {
    let dates = whole(&life.dates, life.from, life.to);
    // A year from before that is stored as its first day ends with its last one. An end that lies before its start
    // isn't in force: `to` is another one then.
    let closes = |dates: &Map<String, Value>, to: Bounds| {
        let own = bounds(dates, "to") == Some(to);
        let meant = own.then(|| calendars.meant(dates, "to")).flatten();
        meant.unwrap_or(to).1
    };
    let (row_ends, life_ends) = (closes(&row.whole_dates(), row.to), closes(&dates, life.to));
    let who = |end: &str| match entered(&dates, end) {
        "" => named(&life.name).to_string(),
        date => format!("{} ({end} {date})", named(&life.name)),
    };
    let (starts, ends) = (row.from != OPEN_START, row.to != OPEN_END);
    let mut out = vec![];
    if starts && row.from.1 < life.from.0 {
        out.push(format!("This starts before {}", who("from")));
    } else if ends && row_ends < life.from.0 {
        out.push(format!("This ends before {}", who("from")));
    }
    if starts && row.from.0 > life_ends {
        out.push(format!("This starts after {}", who("to")));
    } else if ends && row.to.0 > life_ends {
        out.push(format!("This lasts longer than {}", who("to")));
    }
    out
}

/// So that one from an entry to itself comes up once.
const OTHERS: &str = " AND x.source_id <> :id";

/// The relationships of kind `:kind` with one of the entries `:ids`, themselves visible, at one end; with
/// `visible`, only if the other end is too.
pub(crate) fn of_kind_among_sql(column: &str, visible: bool) -> String {
    // The `+` keeps SQLite, which has no statistics here, from reading the whole kind instead.
    let filter =
        format!("x.{column} IN (SELECT value FROM json_each(:ids)) AND +x.type_id = :kind");
    match visible {
        true => resolved_from(column, &filter),
        false => versions(&filter),
    }
}

/// Some visible relationships of kind `:kind` between two entries.
pub(crate) fn some_of_kind_sql() -> String {
    let filter = "x.type_id = :kind AND x.source_id <> x.target_id";
    format!("{} LIMIT :limit", resolved(Fact::Relationship, filter))
}

/// The facts of kind `:kind` one step from entry `:id`.
pub(crate) fn step_sql(from: &str, to: &str) -> String {
    format!(
        "SELECT DISTINCT v.{to} FROM ({}) v WHERE v.perspective_id IS NULL",
        resolved(
            Fact::Relationship,
            &format!("x.{from} = :id AND x.type_id = :kind")
        )
    )
}

/// The rows with entry `:id` at one end that say it isn't in timeline `:tl`.
pub(crate) const REMOVED_SQL: &str =
    "SELECT * FROM relationship WHERE source_id = :id AND +timeline_id = :tl AND tombstone = 1
     UNION ALL
     SELECT * FROM relationship WHERE target_id = :id AND source_id <> :id AND +timeline_id = :tl AND tombstone = 1";

/// The row a timeline would show if it had none of its own, whatever the dates.
const ABOVE_SQL: &str = "WITH RECURSIVE up(id, depth) AS (
       SELECT parent_id, 1 FROM timeline WHERE id = ?2
       UNION ALL
       SELECT t.parent_id, up.depth + 1 FROM timeline t JOIN up ON t.id = up.id WHERE up.depth < 64)
     SELECT r.* FROM relationship r JOIN up ON r.timeline_id = up.id
     WHERE r.lineage_id = ?1 ORDER BY up.depth LIMIT 1";

pub(crate) const USED_SQL: &str = "SELECT k.id, count(DISTINCT r.lineage_id)
     FROM relationship_type k LEFT JOIN relationship r ON r.type_id = k.id
     GROUP BY k.id";

/// Every log row about a relationship of entry `:id`, in all timelines.
pub(crate) const LOG_SQL: &str = "
    SELECT seq, op, state FROM revision WHERE record_kind = 'relationship' AND state ->> 'source_id' = :id
    UNION ALL
    SELECT seq, op, state FROM revision
      WHERE record_kind = 'relationship' AND state ->> 'target_id' = :id AND state ->> 'source_id' <> :id
    ORDER BY 1";

/// A logged state without what says nothing about the relationship: its row number, and columns that rows
/// logged before schema version 6 don't have.
pub(crate) fn comparable(mut state: Map<String, Value>) -> Map<String, Value> {
    state.remove("vid");
    for column in ["status", "notes"] {
        state.entry(column).or_insert_with(|| "".into());
    }
    state
}

impl RelationshipType {
    fn read_rules(
        &mut self,
        [sources, targets, schema]: [String; 3],
        limits: [rusqlite::types::Value; 2],
    ) -> Result<(), String> {
        use rusqlite::types::Value::{Integer, Null};
        let types = |json: &str| {
            serde_json::from_str(json).map_err(|e| format!("its allowed types can't be read ({e})"))
        };
        self.allowed_source_types = types(&sources)?;
        self.allowed_target_types = types(&targets)?;
        for (limit, stored) in [&mut self.max_sources, &mut self.max_targets]
            .into_iter()
            .zip(limits)
        {
            *limit = match stored {
                Null => None,
                Integer(n) if u32::try_from(n).is_ok() => u32::try_from(n).ok(),
                _ => return Err("a limit isn't a number this app can count to".into()),
            };
        }
        self.fields = Schema::read(&schema, "it")
            .map_err(|e| match e {
                CoreError::Db(why) => why,
                e => e.to_string(),
            })?
            .fields;
        Ok(())
    }
}

/// Which facts a set of timelines shows: (timeline, kind, source, target).
type Facts = BTreeSet<(String, String, String, String)>;

impl Universe {
    // Kinds.

    /// Every kind by name, with how often each is used.
    pub fn relationship_types(&self) -> Result<Vec<RelationshipType>, CoreError> {
        let used: Vec<(String, u32)> = self
            .conn
            .prepare(USED_SQL)?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut kinds = vec![];
        for (id, used) in used {
            let kind = self.kind(&id)?;
            kinds.push(RelationshipType { used, ..kind });
        }
        kinds.sort_by_cached_key(|k| (k.name.to_lowercase(), k.id.clone()));
        Ok(kinds)
    }

    /// One kind, without counting its relationships.
    pub(crate) fn kind(&self, id: &str) -> Result<RelationshipType, CoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT *, coalesce(nullif(name, ''), forward_label) AS shown FROM relationship_type WHERE id = ?1",
        )?;
        let found = stmt
            .query_row([id], |r| {
                let text = |column: &str| r.get::<_, String>(column);
                let json = [
                    text("allowed_source_types")?,
                    text("allowed_target_types")?,
                    text("metadata_schema_json")?,
                ];
                let kind = RelationshipType {
                    id: r.get("id")?,
                    key: r.get("key")?,
                    name: r.get("shown")?,
                    forward_label: r.get("forward_label")?,
                    inverse_label: r.get("inverse_label")?,
                    // Words are never an error: what can't be read falls back to the labels.
                    wording: serde_json::from_str(&text("wording")?).unwrap_or_default(),
                    directed: r.get("directed")?,
                    acyclic: r.get("acyclic")?,
                    source_must_exist: r.get("source_must_exist")?,
                    target_must_exist: r.get("target_must_exist")?,
                    ..Default::default()
                };
                let limits: [rusqlite::types::Value; 2] =
                    [r.get("max_sources")?, r.get("max_targets")?];
                Ok((kind, json, limits))
            })
            .optional()?;
        let (mut kind, json, limits) =
            found.ok_or_else(|| CoreError::NotFound(format!("kind of relationship {id}")))?;
        // One that an import damaged must not hide the others, nor the relationships of this kind.
        if let Err(e) = kind.read_rules(json, limits) {
            kind.damaged = Some(format!(
                "The kind of relationship {} is damaged: {e}",
                kind.name
            ));
        }
        Ok(kind)
    }

    fn rules(&self, kind: RelationshipType) -> Result<Rules, CoreError> {
        let family = |types: &[String]| -> Result<Option<HashSet<String>>, CoreError> {
            let mut all = HashSet::new();
            for t in types {
                all.extend(self.subtree(t)?);
            }
            Ok((!types.is_empty()).then_some(all))
        };
        Ok(Rules {
            sources: family(&kind.allowed_source_types)?,
            targets: family(&kind.allowed_target_types)?,
            kind,
        })
    }

    /// The kind as it would be saved. Refuses what can't be, a circle in it included.
    fn checked_kind(&self, kind: &RelationshipType) -> Result<RelationshipType, CoreError> {
        let mut k = kind.clone();
        let old = match k.id.as_str() {
            "" => None,
            id => Some(self.kind(id)?),
        };
        // Saving would throw away what can't be read.
        if let Some(damaged) = old.as_ref().and_then(|o| o.damaged.as_ref()) {
            return Err(refused(format!("{damaged}. It can't be changed")));
        }
        k.damaged = None;
        let w = &mut k.wording;
        for text in [
            &mut k.name,
            &mut k.forward_label,
            &mut k.inverse_label,
            &mut w.forward_past,
            &mut w.inverse_past,
        ] {
            *text = text.trim().into();
        }
        if !k.directed {
            if k.acyclic {
                return Err(bad(
                    "a kind that is the same from both sides can't forbid circles",
                ));
            }
            // One wording and one list of types.
            k.inverse_label = k.forward_label.clone();
            w.inverse_past = w.forward_past.clone();
            for words in w.by_field.iter_mut().flat_map(|by| by.words.values_mut()) {
                words.inverse = words.forward.clone();
            }
            k.allowed_target_types = k.allowed_source_types.clone();
            k.target_must_exist = k.source_must_exist;
            k.max_targets = k.max_sources;
        }
        if k.name.is_empty() {
            return Err(bad("a kind of relationship needs a name"));
        }
        if k.forward_label.is_empty() || k.inverse_label.is_empty() {
            return Err(bad(format!("{}: say how it reads from each side", k.name)));
        }
        if k.max_sources == Some(0) || k.max_targets == Some(0) {
            return Err(bad(format!("{}: a limit must be at least 1", k.name)));
        }
        for t in k.allowed_source_types.iter().chain(&k.allowed_target_types) {
            self.type_info(t)?;
        }
        let (mut ids, mut keys) = (HashSet::new(), HashSet::new());
        for f in &k.fields {
            self.check_field(f)?;
            if f.id.is_empty() || !ids.insert(&f.id) {
                return Err(bad("every field needs its own id"));
            }
            if f.kind == FieldKind::Calculated {
                return Err(bad(format!(
                    "{}: a relationship can't have calculated fields",
                    f.label
                )));
            }
            if matches!(f.kind, FieldKind::Relationships | FieldKind::Sides) {
                return Err(bad(format!(
                    "{}: a relationship can't have rows of relationships or sides",
                    f.label
                )));
            }
            if !keys.insert(&f.key) {
                return Err(bad(format!("the field key '{}' is used twice", f.key)));
            }
            let was = old.iter().flat_map(|o| &o.fields).find(|o| o.id == f.id);
            if matches!(f.kind, FieldKind::Reference | FieldKind::ReferenceList)
                && was.is_none_or(|o| o.kind != f.kind)
            {
                return Err(bad(format!(
                    "{}: a relationship can't have links of its own",
                    f.label
                )));
            }
            if let Some(was) = was
                && (was.kind != f.kind || was.key != f.key)
                && self.with_value(&k.id, &was.key)? > 0
            {
                return Err(bad(format!(
                    "{}: the key and the sort of a field can't change while relationships have values; add a new field with another key instead",
                    f.label
                )));
            }
            // Those values were meant for a field that was taken away, or came with an import.
            if was.is_none_or(|w| w.key != f.key) && self.with_value(&k.id, &f.key)? > 0 {
                return Err(bad(format!(
                    "{}: relationships already have values under the key '{}'; give this field another key",
                    f.label, f.key
                )));
            }
        }
        if k.acyclic && old.is_some_and(|o| !o.acyclic) {
            for t in self.timelines()? {
                if let Some(way) = self.circle(&t.id, &k.id)? {
                    let way = self.way_in_words(&t.id, &k, &way)?;
                    return Err(refused(format!(
                        "{} already runs in a circle in the timeline {}: {way}",
                        k.name, t.name
                    )));
                }
            }
        }
        Ok(k)
    }

    /// Relationships of a kind with a value for `key`, over all timelines.
    fn with_value(&self, kind: &str, key: &str) -> Result<u32, CoreError> {
        Ok(self.conn.query_row(
            "SELECT count(DISTINCT lineage_id) FROM relationship
             WHERE type_id = ?1 AND json_type(metadata, '$.' || ?2) IS NOT NULL",
            [kind, key],
            |r| r.get(0),
        )?)
    }

    /// Saves a kind; an empty id makes a new one. What no longer fits stays and is pointed out.
    pub fn save_relationship_type(
        &self,
        kind: &RelationshipType,
    ) -> Result<RelationshipType, CoreError> {
        let tx = self.conn.unchecked_transaction()?;
        let mut k = self.checked_kind(kind)?;
        if k.id.is_empty() {
            k.id = uuid::Uuid::now_v7().to_string();
            k.key = self.free_key("relationship_type", &k.name)?;
        }
        let or_empty = |is_empty: bool, json: Value| match is_empty {
            true => "{}".to_string(),
            false => json.to_string(),
        };
        // The key of a kind that exists isn't touched.
        tx.execute(
            "INSERT INTO relationship_type(id, key, name, forward_label, inverse_label, wording, directed, acyclic,
               source_must_exist, target_must_exist, allowed_source_types, allowed_target_types, max_sources,
               max_targets, metadata_schema_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, forward_label = excluded.forward_label,
               inverse_label = excluded.inverse_label, wording = excluded.wording, directed = excluded.directed,
               acyclic = excluded.acyclic, source_must_exist = excluded.source_must_exist,
               target_must_exist = excluded.target_must_exist, allowed_source_types = excluded.allowed_source_types,
               allowed_target_types = excluded.allowed_target_types, max_sources = excluded.max_sources,
               max_targets = excluded.max_targets, metadata_schema_json = excluded.metadata_schema_json",
            params![
                k.id,
                k.key,
                k.name,
                k.forward_label,
                k.inverse_label,
                or_empty(k.wording == Wording::default(), json!(k.wording)),
                k.directed,
                k.acyclic,
                k.source_must_exist,
                k.target_must_exist,
                json!(k.allowed_source_types).to_string(),
                json!(k.allowed_target_types).to_string(),
                k.max_sources,
                k.max_targets,
                or_empty(k.fields.is_empty(), json!({"fields": k.fields})),
            ],
        )?;
        let used = self.used(&k.id)?;
        let saved = self.kind(&k.id)?;
        tx.commit()?;
        Ok(RelationshipType { used, ..saved })
    }

    fn used(&self, kind: &str) -> Result<u32, CoreError> {
        Ok(self.conn.query_row(
            "SELECT count(DISTINCT lineage_id) FROM relationship WHERE type_id = ?1",
            [kind],
            |r| r.get(0),
        )?)
    }

    /// What would be pointed out if `kind` were saved, over all timelines: `entries_affected` counts
    /// relationships. Refuses what saving would refuse. Changes nothing.
    pub fn preview_relationship_type(
        &self,
        kind: &RelationshipType,
    ) -> Result<Vec<ChangeOp>, CoreError> {
        let k = self.checked_kind(kind)?;
        if k.id.is_empty() {
            return Ok(vec![]);
        }
        let mut ops = vec![];
        for old in self.kind(&k.id)?.fields {
            let kept = k.fields.iter().any(|f| f.id == old.id);
            let with_value = if kept {
                0
            } else {
                self.with_value(&k.id, &old.key)?
            };
            if with_value > 0 {
                ops.push(ChangeOp {
                    description: format!(
                        "Values of '{}' are kept but no longer shown, and no new field can have the key '{}'",
                        old.label, old.key
                    ),
                    entries_affected: with_value,
                });
            }
        }
        ops.extend(self.sides_merged(&k)?);
        let mut found: BTreeMap<&str, HashSet<String>> = BTreeMap::new();
        for t in self.timelines()? {
            let mut look = Look::new(self, &t.id)?;
            look.rules.insert(k.id.clone(), self.rules(k.clone())?);
            let rows = self.rows(
                &resolved(Fact::Relationship, "x.type_id = :kind"),
                named_params! {":tl": t.id, ":kind": k.id},
            )?;
            look.prepare(&rows)?;
            look.prepare_limits(&rows);
            for row in &rows {
                for problem in look.problems(row)? {
                    let what = match problem.key.as_str() {
                        "type" => "Types that aren't allowed",
                        "limit" => "More than allowed at the same time",
                        "from" | "to" | "dates" => "Dates that don't fit",
                        _ => "Values that don't fit their field",
                    };
                    found.entry(what).or_default().insert(row.lineage.clone());
                }
            }
        }
        ops.extend(found.into_iter().map(|(what, which)| ChangeOp {
            description: what.into(),
            entries_affected: which.len() as u32,
        }));
        Ok(ops)
    }

    /// Refused while a relationship of this kind is left in any timeline.
    pub fn delete_relationship_type(&self, id: &str) -> Result<(), CoreError> {
        let kind = self.kind(id)?;
        match self.used(id)? {
            0 => {}
            n => {
                return Err(refused(format!(
                    "{} is still used by {n} relationship(s), counting every timeline",
                    kind.name
                )));
            }
        }
        self.conn
            .execute("DELETE FROM relationship_type WHERE id = ?1", [id])?;
        Ok(())
    }

    // Relationships.

    fn rows(&self, sql: &str, params: impl Params) -> Result<Vec<Row>, CoreError> {
        let mut stmt = self.conn.prepare_cached(sql)?;
        let rows = stmt.query_map(params, Row::read)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn own_row(&self, timeline: &str, id: &str) -> Result<Option<Row>, CoreError> {
        let own = self.rows(
            "SELECT * FROM relationship WHERE lineage_id = ?1 AND timeline_id = ?2",
            [id, timeline],
        )?;
        Ok(own.into_iter().next())
    }

    /// The version of a relationship the timeline shows.
    fn shown_row(&self, timeline: &str, id: &str) -> Result<Option<Row>, CoreError> {
        let shown = self.rows(
            &resolved(Fact::Relationship, "x.lineage_id = :id"),
            named_params! {":tl": timeline, ":id": id},
        )?;
        Ok(shown.into_iter().next())
    }

    /// The kind's own values and the dates of a relationship as the timeline shows it; nothing if it doesn't.
    pub(crate) fn relationship_dates(
        &self,
        timeline: &str,
        id: &str,
    ) -> Result<[Map<String, Value>; 2], CoreError> {
        let row = self.shown_row(timeline, id)?;
        let dates = row.map(|r| [object(&r.metadata), r.whole_dates()]);
        Ok(dates.unwrap_or_default())
    }

    /// Whether the timelines above have it, so that this one must say if it doesn't.
    fn is_inherited(&self, timeline: &str, id: &str) -> Result<bool, CoreError> {
        let above = self.rows(ABOVE_SQL, [id, timeline])?;
        Ok(above.first().is_some_and(|r| !r.tombstone))
    }

    /// Writes a row as its timeline's version of the relationship.
    fn write_row(&self, row: &Row) -> Result<(), CoreError> {
        self.conn.execute(
            "INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, valid_from_lo,
               valid_from_hi, valid_to_lo, valid_to_hi, dates_meta, strength, canon_status, perspective_id,
               source_ref, metadata, tombstone, status, notes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
             ON CONFLICT(lineage_id, timeline_id) DO UPDATE SET valid_from_lo = excluded.valid_from_lo,
               valid_from_hi = excluded.valid_from_hi, valid_to_lo = excluded.valid_to_lo,
               valid_to_hi = excluded.valid_to_hi, dates_meta = excluded.dates_meta, strength = excluded.strength,
               canon_status = excluded.canon_status, source_ref = excluded.source_ref, metadata = excluded.metadata,
               tombstone = excluded.tombstone, status = excluded.status, notes = excluded.notes",
            params![
                row.lineage,
                row.timeline,
                row.kind,
                row.source,
                row.target,
                row.from.0,
                row.from.1,
                row.to.0,
                row.to.1,
                row.dates,
                row.strength,
                row.canon_status,
                row.perspective,
                row.source_ref,
                row.metadata,
                row.tombstone,
                row.status,
                row.notes,
            ],
        )?;
        Ok(())
    }

    /// Drops "not in this timeline" rows with nothing left above them to take out. They would keep both
    /// entries from being deleted, with no page to remove them on.
    fn drop_leftovers(&self, id: &str) -> Result<(), CoreError> {
        let gone: Vec<Row> = self.rows(
            "SELECT * FROM relationship WHERE lineage_id = ?1 AND tombstone = 1",
            [id],
        )?;
        for row in gone {
            let live_above: bool = self.conn.query_row(
                "WITH RECURSIVE up(id) AS (
                   SELECT parent_id FROM timeline WHERE id = ?2
                   UNION SELECT t.parent_id FROM timeline t JOIN up ON t.id = up.id)
                 SELECT EXISTS (SELECT 1 FROM relationship
                                WHERE lineage_id = ?1 AND tombstone = 0 AND timeline_id IN (SELECT id FROM up))",
                [id, &row.timeline],
                |r| r.get(0),
            )?;
            if !live_above {
                self.delete_row(&row.timeline, id)?;
            }
        }
        Ok(())
    }

    fn delete_row(&self, timeline: &str, id: &str) -> Result<(), CoreError> {
        self.conn.execute(
            "DELETE FROM relationship WHERE lineage_id = ?1 AND timeline_id = ?2",
            [id, timeline],
        )?;
        Ok(())
    }

    /// An entry's relationships in a timeline; one from an entry to itself comes up once.
    fn shown_rows(&self, timeline: &str, entry: &str) -> Result<Vec<Row>, CoreError> {
        let of = named_params! {":tl": timeline, ":id": entry};
        let mut rows = self.rows(&resolved_from("source_id", "x.source_id = :id"), of)?;
        let filter = format!("x.target_id = :id{OTHERS}");
        rows.extend(self.rows(&resolved_from("target_id", &filter), of)?);
        Ok(rows)
    }

    /// An entry's relationships as they read from its page, those taken out of this timeline included.
    pub fn relationships(&self, timeline: &str, entry: &str) -> Result<Vec<Related>, CoreError> {
        self.shown_entry(timeline, entry)?;
        let of = named_params! {":tl": timeline, ":id": entry};
        let mut rows = self.shown_rows(timeline, entry)?;
        if self.at.get().is_some() {
            return self.seen_from(timeline, entry, rows);
        }
        for row in self.rows(REMOVED_SQL, of)? {
            if self.is_inherited(timeline, &row.lineage)? {
                rows.push(row);
            }
        }
        self.seen_from(timeline, entry, rows)
    }

    /// Up to `limit` relationships of a kind, as examples of how it reads.
    pub fn relationships_of_kind(
        &self,
        timeline: &str,
        kind: &str,
        limit: u32,
    ) -> Result<Vec<RelatedPair>, CoreError> {
        let rows = self.rows(
            &some_of_kind_sql(),
            named_params! {":tl": timeline, ":kind": kind, ":limit": limit},
        )?;
        let mut pairs = vec![];
        for row in rows {
            let from_source = self.one_seen_from(timeline, &row.source.clone(), row.clone())?;
            let from_target = self.one_seen_from(timeline, &row.target.clone(), row)?;
            pairs.push(RelatedPair {
                source: from_target.other,
                target: from_source.other,
                forward: from_source.phrase,
                inverse: from_target.phrase,
            });
        }
        Ok(pairs)
    }

    /// Every relationship the timeline shows, read at once: for one page after another.
    pub(crate) fn every_relationship<'a>(
        &'a self,
        timeline: &'a str,
    ) -> Result<EveryRelationship<'a>, CoreError> {
        let rows = self.rows(
            &resolved(Fact::Relationship, "1"),
            named_params! {":tl": timeline},
        )?;
        let mut look = Look::new(self, timeline)?;
        look.prepare(&rows)?;
        let mut of: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, row) in rows.iter().enumerate() {
            for end in BTreeSet::from([&row.source, &row.target]) {
                of.entry(end.clone()).or_default().push(i);
            }
        }
        Ok(EveryRelationship { look, rows, of })
    }

    /// `rows` as they read from the page of `entry`.
    fn seen_from(
        &self,
        timeline: &str,
        entry: &str,
        rows: Vec<Row>,
    ) -> Result<Vec<Related>, CoreError> {
        let page = self.shown_entry(timeline, entry)?;
        let fields = self.effective_fields(&page.type_id)?;
        let mut look = Look::new(self, timeline)?;
        look.prepare(&rows)?;
        // Only what is there at a moment is no ground for saying what doesn't fit.
        let then = self.at.get().is_some();
        if !then {
            look.read_limits(&rows)?;
        }
        let mut out = vec![];
        for row in rows {
            let other = match row.source == entry {
                true => &row.target,
                false => &row.source,
            };
            if !look.lives.contains_key(other) {
                continue; // taken out here, and the entry at the other end is gone as well
            }
            if look.then(&row).is_some_and(|then| !then.is_shown()) {
                continue;
            }
            let problems = match row.tombstone || then {
                true => vec![],
                false => look.problems(&row)?,
            };
            let start = row.from.0;
            let mut related = look.line(entry, &fields, &page.attributes, row)?;
            related.problems = problems;
            out.push((start, related));
        }
        Ok(look.in_order(out))
    }

    fn shown_entry(&self, timeline: &str, id: &str) -> Result<Page, CoreError> {
        let sql = format!(
            "SELECT e.type_id, t.name, x.name, x.canon_status, x.attributes FROM ({}) x
             JOIN entity e ON e.id = x.entity_id JOIN entity_type t ON t.id = e.type_id",
            resolved(Fact::Entity, "x.entity_id = :id")
        );
        let mut stmt = self.conn.prepare_cached(&sql)?;
        stmt.query_row(named_params! {":tl": timeline, ":id": id}, |r| {
            Ok(Page {
                type_id: r.get(0)?,
                type_name: r.get(1)?,
                name: r.get(2)?,
                canon_status: r.get(3)?,
                attributes: object(&r.get::<_, String>(4)?),
            })
        })
        .optional()?
        .ok_or_else(|| CoreError::NotFound(format!("entry {id} in this timeline")))
    }

    /// Links the open entry `entry` to `other`; with `inverse`, `other` is the source.
    pub fn add_relationship(
        &self,
        timeline: &str,
        entry: &str,
        kind: &str,
        inverse: bool,
        other: &str,
    ) -> Result<Related, CoreError> {
        let tx = self.conn.unchecked_transaction()?;
        let rules = self.rules(self.kind(kind)?)?;
        if let Some(damaged) = &rules.kind.damaged {
            return Err(refused(damaged));
        }
        let (page, with) = (
            self.shown_entry(timeline, entry)?,
            self.shown_entry(timeline, other)?,
        );
        let inverse = inverse && rules.kind.directed;
        let ends = match inverse {
            false => [(End::Source, &page), (End::Target, &with)],
            true => [(End::Source, &with), (End::Target, &page)],
        };
        for (end, e) in ends {
            if !rules.kind_allows(end, &e.type_id) {
                return Err(refused(not_allowed(&rules.kind, &e.name, &e.type_name)));
            }
        }
        let (source, target) = if inverse {
            (other, entry)
        } else {
            (entry, other)
        };
        let row = Row {
            lineage: uuid::Uuid::now_v7().to_string(),
            timeline: timeline.into(),
            kind: kind.into(),
            source: source.into(),
            target: target.into(),
            from: OPEN_START,
            to: OPEN_END,
            dates: "{}".into(),
            strength: None,
            canon_status: page.canon_status,
            perspective: None,
            source_ref: None,
            metadata: "{}".into(),
            tombstone: false,
            status: String::new(),
            notes: String::new(),
        };
        self.write_row(&row)?;
        self.refuse_circles(timeline, &[&row.lineage], &Facts::new())?;
        let added = self.one_seen_from(timeline, entry, row)?;
        tx.commit()?;
        Ok(added)
    }

    fn one_seen_from(&self, timeline: &str, entry: &str, row: Row) -> Result<Related, CoreError> {
        let id = row.lineage.clone();
        let seen = self.seen_from(timeline, entry, vec![row])?.pop();
        seen.ok_or_else(|| gone(&id))
    }

    /// Changes one timeline's version. The first change in a timeline that only inherits it makes a version
    /// of its own, under the same id.
    pub fn update_relationship(
        &self,
        timeline: &str,
        entry: &str,
        id: &str,
        patch: &RelationshipPatch,
    ) -> Result<Related, CoreError> {
        let tx = self.conn.unchecked_transaction()?;
        let shown = self.shown_row(timeline, id)?;
        let shown = shown
            .filter(|r| r.source == entry || r.target == entry)
            .ok_or_else(|| gone(id))?;
        let mut row = shown.clone();
        if let Some(strength) = patch.strength {
            if strength.is_some_and(|s| !s.is_finite()) {
                return Err(refused("the strength must be a number"));
            }
            row.strength = strength;
        }
        if let Some(metadata) = &patch.metadata {
            let mut values = json_object(metadata, "the kind's own values")?;
            let calendars = self.calendars()?;
            let sent = values.clone();
            calendars.settle_values(&mut values, &object(&row.metadata));
            // Without a new date it stays as it was sent, to the letter.
            row.metadata = match values == sent {
                true => metadata.clone(),
                false => Value::Object(values).to_string(),
            };
        }
        if let Some(source) = &patch.source {
            row.source_ref = Some(source.clone()).filter(|s| !s.is_empty());
        }
        for (part, new) in [
            (&mut row.status, &patch.status),
            (&mut row.canon_status, &patch.canon_status),
            (&mut row.notes, &patch.notes),
        ] {
            if let Some(new) = new {
                part.clone_from(new);
            }
        }
        if let Some(status) = &patch.canon_status
            && !self.canon_statuses()?.iter().any(|s| s.key == *status)
        {
            return Err(refused(format!("there is no canon status '{status}'")));
        }
        self.set_dates(&mut row, patch)?;
        // Nothing new: a branch gets no version of its own for that.
        if row == shown {
            return self.one_seen_from(timeline, entry, row);
        }
        row.timeline = timeline.into();
        let timelines = self.with_branches(timeline)?;
        let before = self.facts(&timelines, &[id])?;
        self.write_row(&row)?;
        self.refuse_circles(timeline, &[id], &before)?;
        let saved = self.one_seen_from(timeline, entry, row)?;
        tx.commit()?;
        Ok(saved)
    }

    /// The typed text is always kept. An end that can't be read is open; a start after the end leaves the
    /// last dates that made sense.
    fn set_dates(&self, row: &mut Row, patch: &RelationshipPatch) -> Result<(), CoreError> {
        let old = row.whole_dates();
        let mut new = old.clone();
        for (end, text) in [("from", &patch.from), ("to", &patch.to)] {
            if let Some(text) = text.as_ref().filter(|t| *t != entered(&old, end)) {
                new.insert(end.into(), json!({"entered": text}));
            }
            if let Some(Value::Object(of_end)) = new.get_mut(end)
                && patch.anew.iter().any(|e| e == end)
            {
                of_end.insert("anew".into(), true.into());
            }
        }
        if new != old {
            let calendars = self.calendars()?;
            let dates = calendars.settle(&new, &old);
            let meta;
            (row.from, row.to, meta) = calendars.part(dates, (row.from, row.to));
            row.dates = Value::Object(meta).to_string();
        }
        Ok(())
    }

    /// Takes a relationship out of a timeline. If the timelines above have it, a row says it isn't here.
    pub fn remove_relationship(&self, timeline: &str, id: &str) -> Result<(), CoreError> {
        let tx = self.conn.unchecked_transaction()?;
        // Its own row even if an entry at one end isn't in this timeline: it still blocks their deletion.
        let own = self.own_row(timeline, id)?.filter(|r| !r.tombstone);
        let row = match own {
            Some(own) => Some(own),
            None => self.shown_row(timeline, id)?,
        };
        let row = row.ok_or_else(|| gone(id))?;
        if self.is_inherited(timeline, id)? {
            self.write_row(&Row {
                timeline: timeline.into(),
                tombstone: true,
                ..row
            })?;
        } else {
            self.delete_row(timeline, id)?;
            self.drop_leftovers(id)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Drops this timeline's own version, or its word that there is none, so that the parent timeline's shows.
    pub fn inherit_relationship(&self, timeline: &str, id: &str) -> Result<(), CoreError> {
        let tx = self.conn.unchecked_transaction()?;
        self.own_row(timeline, id)?.ok_or_else(|| {
            CoreError::NotFound("this timeline's own version of the relationship".into())
        })?;
        let timelines = self.with_branches(timeline)?;
        let before = self.facts(&timelines, &[id])?;
        self.delete_row(timeline, id)?;
        if self.shown_row(timeline, id)?.is_none() {
            return Err(refused(match self.is_inherited(timeline, id)? {
                true => {
                    "the parent timeline's version isn't part of this timeline: it starts after this one branches off, or one of its entries isn't here"
                }
                false => "the parent timeline has no version of this relationship to go back to",
            }));
        }
        self.drop_leftovers(id)?;
        self.refuse_circles(timeline, &[id], &before)?;
        tx.commit()?;
        Ok(())
    }

    /// Undo: this timeline's relationships of an entry as they were at log row `seq`. Inside the caller's
    /// transaction. They are found by their own id, because row numbers are given out again.
    pub(crate) fn restore_relationships(
        &self,
        timeline: &str,
        entry: &str,
        seq: i64,
    ) -> Result<(), CoreError> {
        #[derive(Default)]
        struct Past {
            /// The history shows that there was none at `seq`.
            none_then: bool,
            then: Option<(i64, Map<String, Value>)>,
            now: Option<Map<String, Value>>,
            /// If it was deleted last: where, and what it was.
            gone: Option<(i64, Map<String, Value>)>,
        }
        let mut all: BTreeMap<String, BTreeMap<String, Past>> = BTreeMap::new();
        let mut stmt = self.conn.prepare(LOG_SQL)?;
        let mut rows = stmt.query(named_params! {":id": entry})?;
        while let Some(r) = rows.next()? {
            let (at, op): (i64, String) = (r.get(0)?, r.get(1)?);
            let state = comparable(object(&r.get::<_, String>(2)?));
            let text = |key: &str| state.get(key).and_then(Value::as_str).unwrap_or_default();
            let of = all.entry(text("lineage_id").into()).or_default();
            let past = of.entry(text("timeline_id").into()).or_insert(Past {
                none_then: at > seq && op == "insert",
                ..Default::default()
            });
            (past.now, past.gone) = match op == "delete" {
                true => (None, Some((at, state))),
                false => (Some(state), None),
            };
            if at <= seq {
                past.none_then = past.now.is_none();
                past.then = past.now.clone().map(|state| (at, state));
            }
        }
        all.retain(|_, of| {
            of.get(timeline)
                .is_some_and(|p| p.then.as_ref().map(|(_, state)| state) != p.now.as_ref())
        });
        if all.is_empty() {
            return Ok(());
        }
        let ids: Vec<&str> = all.keys().map(String::as_str).collect();
        let timelines = self.with_branches(timeline)?;
        let before = self.facts(&timelines, &ids)?;
        for (id, of) in &all {
            let own = &of[timeline];
            match &own.then {
                Some((at, _)) => {
                    self.write_logged(*at)?;
                    if let Some((went, _)) = own.gone {
                        // It took the branches' "not in this timeline" with it when it went.
                        for (t, past) in of {
                            if let Some((at, state)) = &past.gone
                                && *at > went
                                && state.get("tombstone") == Some(&json!(1))
                                && timelines.iter().any(|(id, _)| id == t)
                            {
                                self.write_logged(*at)?;
                            }
                        }
                    }
                }
                None if own.none_then => self.delete_row(timeline, id)?,
                // Its beginning is no longer in the history, so nothing says it wasn't there.
                None => {}
            }
            self.drop_leftovers(id)?;
        }
        self.refuse_circles(timeline, &ids, &before)
    }

    /// Writes a relationship as log row `seq` has it.
    fn write_logged(&self, seq: i64) -> Result<(), CoreError> {
        let written = self.conn.execute(
            "INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, valid_from_lo,
               valid_from_hi, valid_to_lo, valid_to_hi, dates_meta, strength, canon_status, perspective_id,
               source_ref, metadata, tombstone, status, notes)
             SELECT state ->> 'lineage_id', state ->> 'timeline_id', state ->> 'type_id', state ->> 'source_id',
               state ->> 'target_id', state ->> 'valid_from_lo', state ->> 'valid_from_hi', state ->> 'valid_to_lo',
               state ->> 'valid_to_hi', state -> 'dates_meta', state ->> 'strength', state ->> 'canon_status',
               state ->> 'perspective_id', state ->> 'source_ref', state -> 'metadata', state ->> 'tombstone',
               coalesce(state ->> 'status', ''), coalesce(state ->> 'notes', '')
             FROM revision WHERE seq = ?1
             ON CONFLICT(lineage_id, timeline_id) DO UPDATE SET type_id = excluded.type_id,
               source_id = excluded.source_id, target_id = excluded.target_id, valid_from_lo = excluded.valid_from_lo,
               valid_from_hi = excluded.valid_from_hi, valid_to_lo = excluded.valid_to_lo,
               valid_to_hi = excluded.valid_to_hi, dates_meta = excluded.dates_meta, strength = excluded.strength,
               canon_status = excluded.canon_status, perspective_id = excluded.perspective_id,
               source_ref = excluded.source_ref, metadata = excluded.metadata, tombstone = excluded.tombstone,
               status = excluded.status, notes = excluded.notes",
            [seq],
        );
        match written {
            Err(e) if e.sqlite_error_code() == Some(ErrorCode::ConstraintViolation) => {
                Err(refused(
                    "a relationship can't be put back: its kind or an entry it needs has been deleted since",
                ))
            }
            other => Ok(other.map(|_| ())?),
        }
    }

    // Circles.

    /// The timeline and every one below it, with their names.
    fn with_branches(&self, timeline: &str) -> Result<Vec<(String, String)>, CoreError> {
        let mut stmt = self.conn.prepare_cached(
            "WITH RECURSIVE sub(id, name) AS (
               SELECT id, name FROM timeline WHERE id = ?1
               UNION SELECT t.id, t.name FROM timeline t JOIN sub ON t.parent_id = sub.id)
             SELECT id, name FROM sub",
        )?;
        let rows = stmt.query_map([timeline], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// What `timelines` show of some relationships, claims left out.
    fn facts(&self, timelines: &[(String, String)], ids: &[&str]) -> Result<Facts, CoreError> {
        let mut out = Facts::new();
        for (timeline, _) in timelines {
            for id in ids {
                let row = self.shown_row(timeline, id)?;
                if let Some(r) = row.filter(|r| r.perspective.is_none()) {
                    out.insert((timeline.clone(), r.kind, r.source, r.target));
                }
            }
        }
        Ok(out)
    }

    /// After a write, before the commit: refuses a circle closed by what `timeline` or one below it shows now
    /// and didn't `before`. What was already there stays editable, a circle from an import included.
    fn refuse_circles(
        &self,
        timeline: &str,
        ids: &[&str],
        before: &Facts,
    ) -> Result<(), CoreError> {
        let timelines = self.with_branches(timeline)?;
        let now = self.facts(&timelines, ids)?;
        let mut new: Vec<_> = now.difference(before).collect();
        // The nearest timeline first, so that the message names another one only if it must.
        new.sort_by_key(|fact| timelines.iter().position(|(id, _)| *id == fact.0));
        for (t, kind, source, target) in new {
            let kind = self.kind(kind)?;
            if !kind.acyclic {
                continue;
            }
            if let Some(way) = self.way(t, &kind.id, target, source)? {
                let there = match timelines.iter().find(|(id, _)| id == t && t != timeline) {
                    Some((_, name)) => format!(" in the timeline {name}"),
                    None => String::new(),
                };
                return Err(refused(format!(
                    "This would run in a circle{there}: {}",
                    self.way_in_words(t, &kind, &way)?
                )));
            }
        }
        Ok(())
    }

    /// The way from one entry to another along a kind, both included. It walks from both ends by turns, so a
    /// new ancestor of thousands is found harmless at once.
    fn way(
        &self,
        timeline: &str,
        kind: &str,
        from: &str,
        to: &str,
    ) -> Result<Option<Vec<String>>, CoreError> {
        if from == to {
            return Ok(Some(vec![from.into(), to.into()]));
        }
        let mut onward = self
            .conn
            .prepare_cached(&step_sql("source_id", "target_id"))?;
        let mut back = self
            .conn
            .prepare_cached(&step_sql("target_id", "source_id"))?;
        let start = |id: &str| (VecDeque::from([id.to_string()]), HashMap::new());
        let (mut ahead, mut behind) = (start(from), start(to));
        loop {
            for (step, (queue, came), begin, goal) in [
                (&mut onward, &mut ahead, from, to),
                (&mut back, &mut behind, to, from),
            ] {
                let Some(at) = queue.pop_front() else {
                    return Ok(None);
                };
                let rows = step.query_map(
                    named_params! {":tl": timeline, ":id": at, ":kind": kind},
                    |r| r.get::<_, String>(0),
                )?;
                for next in rows {
                    let next = next?;
                    if next == goal {
                        let mut way = vec![next];
                        let mut last = Some(&at);
                        while let Some(id) = last {
                            way.push(id.clone());
                            last = came.get(id);
                        }
                        if goal == to {
                            way.reverse();
                        }
                        return Ok(Some(way));
                    }
                    if next != begin && !came.contains_key(&next) {
                        came.insert(next.clone(), at.clone());
                        queue.push_back(next);
                    }
                }
            }
        }
    }

    /// A circle in what the timeline shows of a kind, claims left out: the entries in order, the first again
    /// at the end.
    pub(crate) fn circle(
        &self,
        timeline: &str,
        kind: &str,
    ) -> Result<Option<Vec<String>>, CoreError> {
        let sql = format!(
            "SELECT v.source_id, v.target_id FROM ({}) v WHERE v.perspective_id IS NULL",
            resolved(Fact::Relationship, "x.type_id = :kind")
        );
        let mut to: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows = stmt.query(named_params! {":tl": timeline, ":kind": kind})?;
        while let Some(r) = rows.next()? {
            to.entry(r.get(0)?).or_default().push(r.get(1)?);
        }
        let none = vec![];
        let next = |id: &str| to.get(id).unwrap_or(&none).iter();
        let mut done: HashSet<&str> = HashSet::new();
        for start in to.keys().map(String::as_str) {
            // The entries on the way here, each with where it can still go. `on` holds the same ones.
            let mut way = vec![(start, next(start))];
            let mut on = HashSet::from([start]);
            while let Some((at, left)) = way.last_mut() {
                match left.next().map(String::as_str) {
                    None => {
                        on.remove(at);
                        done.insert(at);
                        way.pop();
                    }
                    Some(id) if on.contains(id) => {
                        let round = way.iter().map(|(id, _)| *id).skip_while(|at| *at != id);
                        let mut round: Vec<String> = round.map(String::from).collect();
                        // From the same entry wherever it was found, so that two can be compared.
                        let first = round.iter().enumerate().min_by_key(|(_, id)| *id);
                        let first = first.map_or(0, |(i, _)| i);
                        round.rotate_left(first);
                        round.push(round[0].clone());
                        return Ok(Some(round));
                    }
                    Some(id) if !done.contains(id) => {
                        on.insert(id);
                        way.push((id, next(id)));
                    }
                    Some(_) => {}
                }
            }
        }
        Ok(None)
    }

    /// "Ysolde parent of Aldric, Aldric parent of Edda"; the middle of a long way is left out.
    pub(crate) fn way_in_words(
        &self,
        timeline: &str,
        kind: &RelationshipType,
        way: &[String],
    ) -> Result<String, CoreError> {
        let names = self.names(timeline, &json!(way).to_string())?;
        let name = |id: &String| named(names.get(id).map_or("", String::as_str));
        let mut steps: Vec<String> = way
            .windows(2)
            .map(|two| format!("{} {} {}", name(&two[0]), kind.forward_label, name(&two[1])))
            .collect();
        if steps.len() > 10 {
            let left_out = steps.len() - 8;
            steps.splice(4..4 + left_out, [format!("({left_out} more)")]);
        }
        Ok(steps.join(", "))
    }

    // For `validate`.

    /// Circles in kinds that forbid them (the first in each kind and timeline) and types that aren't allowed:
    /// (entry, its name, timeline, what is wrong). A kind that can't be read goes to `damage`.
    pub(crate) fn relationship_problems(
        &self,
        damage: &mut Vec<String>,
    ) -> Result<Vec<[String; 4]>, CoreError> {
        let mut out = vec![];
        let ids: Vec<String> = self
            .conn
            .prepare("SELECT id FROM relationship_type ORDER BY name, id")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let timelines = self.timelines()?;
        for id in ids {
            let rules = self.rules(self.kind(&id)?)?;
            if let Some(damaged) = rules.kind.damaged {
                damage.push(damaged);
                continue;
            }
            let mut circles = HashSet::new();
            for t in timelines.iter().filter(|_| rules.kind.acyclic) {
                // One that a branch only inherits is the same circle.
                if let Some(way) = self.circle(&t.id, &id)?
                    && circles.insert(way.clone())
                {
                    let words = self.way_in_words(&t.id, &rules.kind, &way)?;
                    let name = self.names(&t.id, &json!([way[0]]).to_string())?;
                    out.push([
                        way[0].clone(),
                        name.into_values().next().unwrap_or_default(),
                        t.id.clone(),
                        format!("{} runs in a circle: {words}", rules.kind.name),
                    ]);
                }
            }
            if rules.sources.is_none() && rules.targets.is_none() {
                continue;
            }
            let mut stmt = self.conn.prepare(
                "SELECT r.timeline_id, r.source_id, s.type_id, r.target_id, t.type_id FROM relationship r
                 JOIN entity s ON s.id = r.source_id JOIN entity t ON t.id = r.target_id
                 WHERE r.type_id = ?1 AND r.tombstone = 0 ORDER BY r.vid",
            )?;
            let mut rows = stmt.query([&id])?;
            while let Some(r) = rows.next()? {
                let timeline: String = r.get(0)?;
                for (end, at) in [(End::Source, 1), (End::Target, 3)] {
                    let (entry, type_id): (String, String) = (r.get(at)?, r.get(at + 1)?);
                    if !rules.kind_allows(end, &type_id) {
                        let e = Look::new(self, &timeline)?.entry(&entry)?;
                        let problem = not_allowed(&rules.kind, &e.name, &e.type_name);
                        out.push([entry, e.name, timeline.clone(), problem]);
                    }
                }
            }
        }
        Ok(out)
    }
}

/// An entry as its page shows it.
struct Page {
    type_id: String,
    type_name: String,
    name: String,
    canon_status: String,
    attributes: Map<String, Value>,
}

fn gone(id: &str) -> CoreError {
    CoreError::NotFound(format!("relationship {id} in this timeline"))
}
