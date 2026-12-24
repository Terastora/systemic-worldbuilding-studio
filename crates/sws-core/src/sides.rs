//! What a fact box takes from relationships (#19): a row of them, and the sides of a war, a trial or a match.

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use ts_rs::TS;

use crate::relationships::{EveryRelationship, Related, RelationshipType, named};
use crate::types::bad;
use crate::{ChangeOp, CoreError, FieldDef, FieldKind, Universe};

/// Relationships of a kind, seen from the entry: `inverse` as in `Related`. It says nothing for a kind that is the
/// same from both sides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RelationshipsOf {
    pub kind: String,
    #[serde(default)]
    pub inverse: bool,
}

impl RelationshipsOf {
    fn takes(&self, r: &Related, kinds: &EveryRelationship) -> bool {
        self.names(&r.kind, r.inverse, kinds.is_directed(&r.kind))
    }

    fn names(&self, kind: &str, inverse: bool, directed: bool) -> bool {
        kind == self.kind && (inverse == self.inverse || !directed)
    }
}

/// One line of `Sides`: the same thing about each side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SidesPart {
    pub id: String,
    pub label: String,
    /// Without it the line is written by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub from: Option<RelationshipsOf>,
    /// Relationships with the same dates stand under them.
    #[serde(default)]
    pub by_dates: bool,
}

impl SidesPart {
    pub(crate) fn tidy(&self) -> Self {
        SidesPart {
            label: self.label.trim().into(),
            by_dates: self.by_dates && self.from.is_some(),
            ..self.clone()
        }
    }
}

/// One side in the value of a `Sides` field.
#[derive(Deserialize)]
struct Side {
    #[serde(default)]
    name: String,
    /// Ids of relationships. Those that aren't in the timeline are passed over, and keep their place.
    #[serde(default)]
    of: Vec<String>,
    /// By the id of the line it stands in.
    #[serde(default)]
    text: BTreeMap<String, String>,
}

impl Side {
    fn called(&self, i: usize) -> String {
        match self.name.trim() {
            "" => format!("Side {}", i + 1),
            name => name.into(),
        }
    }
}

/// Who stands on which side of an entry, read once for all its relationships.
#[derive(Default)]
pub(crate) struct Standing {
    lines: Vec<RelationshipsOf>,
    /// The name of the side, by relationship.
    sides: HashMap<String, String>,
}

impl Standing {
    pub fn new(fields: &[FieldDef], values: &Map<String, Value>) -> Self {
        let read = || {
            let f = fields.iter().find(|f| f.kind == FieldKind::Sides)?;
            let sides = Vec::<Side>::deserialize(values.get(&f.key)?).ok()?;
            Some((f, sides))
        };
        let Some((f, all)) = read() else {
            return Self::default();
        };
        let mut sides = HashMap::new();
        for (i, side) in all.into_iter().enumerate() {
            let name = side.called(i);
            for id in side.of {
                // Named twice, it stands where it is first.
                sides.entry(id).or_insert_with(|| name.clone());
            }
        }
        let lines = f.parts.iter().filter_map(|p| p.from.clone()).collect();
        Standing { lines, sides }
    }

    /// The side a relationship stands on, if a line of the field shows it. `inverse`: as seen from this entry.
    pub fn side(&self, id: &str, kind: &str, inverse: bool, directed: bool) -> Option<&String> {
        let shown = |l: &RelationshipsOf| l.names(kind, inverse, directed);
        (self.sides.get(id)).filter(|_| self.lines.iter().any(shown))
    }
}

/// What is wrong with the value of a field with sides.
pub(crate) fn problem(label: &str, value: &Value) -> Option<String> {
    let Ok(sides) = Vec::<Side>::deserialize(value) else {
        return Some(format!("{label} can't be read as sides"));
    };
    let mut seen = HashSet::new();
    let twice = !(sides.iter().flat_map(|s| &s.of)).all(|id| seen.insert(id));
    Some(match sides.len() {
        1 => format!("{label}: there is only one side; name at least two"),
        5.. => format!("{label}: at most four sides are possible"),
        _ if twice => {
            format!("{label}: the same relationship has more than one place; only the first counts")
        }
        _ => return None,
    })
}

/// The sides in words, for the files of the entries: names instead of ids. Someone on no side comes last.
pub(crate) fn in_words(
    f: &FieldDef,
    value: Option<&Value>,
    related: &[Related],
    kinds: &EveryRelationship,
) -> Value {
    let value = value.filter(|v| !v.is_null());
    let Ok(sides) = value.map_or(Ok(vec![]), Vec::<Side>::deserialize) else {
        return value.cloned().unwrap_or_default();
    };
    let mut placed = HashSet::new();
    let mut column = |has: &dyn Fn(&str) -> bool, text: &BTreeMap<String, String>| {
        let mut lines = Map::new();
        for part in &f.parts {
            let line = match &part.from {
                None => json!(text.get(&part.id).map_or("", |t| t.trim())),
                Some(from) => (related.iter())
                    .filter(|r| from.takes(r, kinds) && has(&r.id) && placed.insert(r.id.clone()))
                    .map(|r| named(&r.other.name))
                    .collect(),
            };
            if line != "" && line != json!([]) {
                lines.insert(part.label.clone(), line);
            }
        }
        lines
    };
    let mut out = vec![];
    for (i, side) in sides.iter().enumerate() {
        out.push(
            json!({side.called(i): column(&|id| side.of.iter().any(|o| o == id), &side.text)}),
        );
    }
    let left = column(&|_| true, &BTreeMap::new());
    if !left.is_empty() {
        out.push(json!({"Not on a side": left}));
    }
    out.into()
}

/// Whom a row of relationships names.
pub(crate) fn row_in_words(f: &FieldDef, related: &[Related], kinds: &EveryRelationship) -> Value {
    let from = f.from.as_ref();
    (related.iter())
        .filter(|r| from.is_some_and(|from| from.takes(r, kinds)))
        .map(|r| named(&r.other.name))
        .collect()
}

impl Universe {
    /// A kind that is gone is no reason to refuse: the line stays empty, and the type's page says so.
    pub(crate) fn check_parts(&self, f: &FieldDef) -> Result<(), CoreError> {
        if f.parts.is_empty() {
            return Err(bad(format!("{}: add at least one line", f.label)));
        }
        let (mut ids, mut labels) = (HashSet::new(), HashSet::new());
        for part in &f.parts {
            let label = part.label.trim();
            if label.is_empty() {
                return Err(bad(format!("{}: every line needs a name", f.label)));
            }
            if part.id.is_empty() || !ids.insert(&part.id) || !labels.insert(label) {
                return Err(bad(format!("{}: every line needs its own name", f.label)));
            }
        }
        Ok(())
    }

    /// How many lines take the same relationships as one above them, by kind.
    fn clashes<'a>(&self, f: &'a FieldDef) -> BTreeMap<&'a str, usize> {
        let (mut taken, mut clashes) = (HashSet::new(), BTreeMap::new());
        for from in f.parts.iter().filter_map(|p| p.from.as_ref()) {
            let directed = self.kind(&from.kind).map_or(true, |k| k.directed);
            if !taken.insert((&from.kind, from.inverse && directed)) {
                *clashes.entry(&*from.kind).or_default() += 1;
            }
        }
        clashes
    }

    /// Refuses lines that take the same relationships, but not for what the field has already: a kind that lost
    /// its direction would otherwise block every change to the type.
    pub(crate) fn check_clashes(
        &self,
        old: Option<&FieldDef>,
        f: &FieldDef,
    ) -> Result<(), CoreError> {
        let before = old.map(|o| self.clashes(o)).unwrap_or_default();
        if (self.clashes(f).iter()).any(|(kind, n)| *n > before.get(kind).copied().unwrap_or(0)) {
            return Err(bad(format!(
                "{}: two lines take the same relationships",
                f.label
            )));
        }
        Ok(())
    }

    /// The types with a line for each end of a kind that is about to lose its direction.
    pub(crate) fn sides_merged(&self, k: &RelationshipType) -> Result<Vec<ChangeOp>, CoreError> {
        let mut ops = vec![];
        if k.directed || !self.kind(&k.id)?.directed {
            return Ok(ops);
        }
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM entity_type ORDER BY name, id")?;
        let types = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<String>, _>>()?;
        for id in types {
            let info = self.type_info(&id)?;
            for f in info.fields.iter().filter(|f| f.kind == FieldKind::Sides) {
                let lines: Vec<_> = (f.parts.iter())
                    .filter(|p| p.from.as_ref().is_some_and(|from| from.kind == k.id))
                    .map(|p| format!("'{}'", p.label))
                    .collect();
                if lines.len() < 2 {
                    continue;
                }
                let entries_affected = self.conn.query_row(
                    "SELECT count(DISTINCT lineage_id) FROM relationship r WHERE type_id = ?1 AND EXISTS (
                       SELECT 1 FROM entity e WHERE e.id IN (r.source_id, r.target_id)
                       AND e.type_id IN (SELECT value FROM json_each(?2)))",
                    params![k.id, json!(self.subtree(&id)?).to_string()],
                    |r| r.get(0),
                )?;
                ops.push(ChangeOp {
                    description: format!(
                        "{}: {} of '{}' would take the same relationships; all of them stand under {}",
                        info.name,
                        lines.join(" and "),
                        f.label,
                        lines[0]
                    ),
                    entries_affected,
                });
            }
        }
        Ok(ops)
    }

    /// Lines written by hand that `new` no longer has.
    pub(crate) fn parts_lost(
        &self,
        type_id: &str,
        old: &FieldDef,
        new: &FieldDef,
    ) -> Result<Vec<ChangeOp>, CoreError> {
        let mut lost = vec![];
        if new.kind != FieldKind::Sides {
            return Ok(lost);
        }
        let by_hand =
            |f: &FieldDef, id: &str| f.parts.iter().any(|p| p.id == id && p.from.is_none());
        for part in old
            .parts
            .iter()
            .filter(|p| by_hand(old, &p.id) && !by_hand(new, &p.id))
        {
            let entries_affected = self.conn.query_row(
                &format!(
                    "SELECT count(*) FROM entity_version v JOIN entity e ON e.id = v.entity_id
                     WHERE e.type_id IN (SELECT value FROM json_each(?1)) AND EXISTS (
                       SELECT 1 FROM json_tree(v.attributes, '$.{}') t
                       WHERE t.key = ?2 AND t.type = 'text' AND trim(t.value) <> '')",
                    old.key
                ),
                params![json!(self.subtree(type_id)?).to_string(), part.id],
                |r| r.get(0),
            )?;
            if entries_affected > 0 {
                lost.push(ChangeOp {
                    description: format!(
                        "What was written under '{}' of '{}' is kept but no longer shown",
                        part.label, new.label
                    ),
                    entries_affected,
                });
            }
        }
        Ok(lost)
    }
}
