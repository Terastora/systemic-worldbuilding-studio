//! The ties around an entry (#22): who and what is within a few steps, and the ties among them. Breadth first,
//! with two indexed questions for each entry. Design: docs/superpowers/specs/2026-12-23-relationship-graph-design.md.

use super::*;

/// More than this can't be read on a screen; what is left out is counted and said.
const NODES: usize = 500;
const EDGES: usize = 2000;
/// How many new entries the centre brings in, and any other entry.
const OF_CENTRE: usize = 200;
const OF_OTHERS: usize = 40;
/// The status of what is new.
const DRAFT: &str = "draft";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct GraphQuery {
    pub centre: String,
    /// Steps from the centre, 1 to 4.
    pub depth: u8,
    /// The kinds to follow; `None` is all of them, an empty list none.
    pub kinds: Option<Vec<String>>,
    /// Whether archived entries are shown, and gone through.
    pub archived: bool,
    /// Whether ties that aren't certain are followed.
    pub unsure: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct GraphNode {
    pub id: String,
    pub name: String,
    pub type_id: String,
    pub type_name: String,
    pub step: u8,
    /// The tie to the entry that found it; `None` for the centre.
    pub via: Option<String>,
    pub archived: bool,
    pub canon_status: String,
    /// The entry's own dates, as typed.
    pub from: String,
    pub to: String,
    /// Its ties that match the question and aren't in `edges`.
    pub more: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct GraphEdge {
    /// The relationship's id, the same in every timeline.
    pub id: String,
    pub kind: String,
    pub source: String,
    pub target: String,
    /// How it reads on the source's page, and on the target's.
    pub phrase: String,
    pub inverse_phrase: String,
    /// As typed; empty if nothing was.
    pub from: String,
    pub to: String,
    pub canon_status: String,
    /// Whether that status counts as fact.
    pub fact: bool,
    /// Somebody's claim, or of a status that isn't fact, except a draft that ties a draft.
    pub unsure: bool,
    /// The claimant's name.
    pub claimed_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Graph {
    /// The centre first, then step by step.
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    /// Entries within `depth` were left out because there are too many.
    pub cut: bool,
    /// Ties among those shown were left out because there are too many.
    pub cut_ties: bool,
    /// The centre's ties to archived entries, left out because `archived` is off.
    pub hidden: u32,
}

/// An entry's ties at one end. Whether the other entry is in the timeline is asked for all of a step at once.
pub(crate) fn ties_sql(end: &str) -> String {
    let once = if end == "target_id" { OTHERS } else { "" };
    versions(&format!("x.{end} = :id{once}"))
}

struct Found {
    id: String,
    step: u8,
    via: Option<String>,
    ties: usize,
}

impl Universe {
    /// The entries within `query.depth` steps of the centre and the ties among them, the same every time.
    pub fn neighbourhood(&self, timeline: &str, query: &GraphQuery) -> Result<Graph, CoreError> {
        if !(1..=4).contains(&query.depth) {
            return Err(refused("The ties of an entry are shown for 1 to 4 steps"));
        }
        self.shown_entry(timeline, &query.centre)?;
        let facts: HashSet<String> = self
            .conn
            .prepare("SELECT key FROM canon_status WHERE counts_as_fact")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut look = Look::new(self, timeline)?;
        look.read_lives([&query.centre].into())?;
        let sql = ["source_id", "target_id"].map(ties_sql);

        let mut found = vec![Found {
            id: query.centre.clone(),
            step: 0,
            via: None,
            ties: 0,
        }];
        let mut index = HashMap::from([(query.centre.clone(), 0)]);
        let (mut ties, mut cut, mut hidden, mut ring) = (vec![], false, 0, 0..1);
        // The outermost entries are asked too, for the ties among them and the count of those that lead on.
        for step in 0..=query.depth {
            // shortcut: all ties of an entry are read before cutting, add a LIMIT if ten thousand turn out slow.
            let mut of_ring = vec![];
            for at in ring.clone() {
                let of = named_params! {":tl": timeline, ":id": found[at].id};
                let mut rows = self.rows(&sql[0], of)?;
                rows.extend(self.rows(&sql[1], of)?);
                rows.retain(|r| query.kinds.as_ref().is_none_or(|k| k.contains(&r.kind)));
                of_ring.push(rows);
            }
            look.prepare(of_ring.iter().flatten())?;
            for (at, mut rows) in ring.clone().zip(of_ring) {
                let id = found[at].id.clone();
                let other = |r: &Row| if r.source == id { &r.target } else { &r.source }.clone();
                rows.retain(|r| {
                    let other = other(r);
                    let Some(life) = look.lives.get(&other) else {
                        return false;
                    };
                    if !query.unsure && look.unsure(r, &facts) {
                        return false;
                    }
                    let shown = query.archived || !life.archived || other == query.centre;
                    hidden += u32::from(step == 0 && !shown);
                    shown
                });
                rows.sort_by_cached_key(|r| {
                    let kind = look.rules[&r.kind].kind.name.to_lowercase();
                    let name = look.lives[&other(r)].name.to_lowercase();
                    (kind, name, r.lineage.clone())
                });
                found[at].ties = rows.len();
                let mut room = if step == 0 { OF_CENTRE } else { OF_OTHERS };
                for row in rows.iter().filter(|_| step < query.depth) {
                    let other = other(row);
                    if index.contains_key(&other) {
                        continue;
                    }
                    if room == 0 || found.len() == NODES {
                        cut = true;
                        break;
                    }
                    room -= 1;
                    index.insert(other.clone(), found.len());
                    found.push(Found {
                        id: other,
                        step: step + 1,
                        via: Some(row.lineage.clone()),
                        ties: 0,
                    });
                }
                ties.extend(rows);
            }
            ring = ring.end..found.len();
        }

        let mut seen = HashSet::new();
        ties.retain(|r| {
            let drawn = index.contains_key(&r.source) && index.contains_key(&r.target);
            drawn && seen.insert(r.lineage.clone())
        });
        // First those that found an entry: without them it would hang in the air.
        let via: HashSet<&String> = found.iter().filter_map(|f| f.via.as_ref()).collect();
        ties.sort_by_key(|r| !via.contains(&r.lineage));
        let cut_ties = ties.len() > EDGES;
        ties.truncate(EDGES);
        for row in &ties {
            for end in BTreeSet::from([&row.source, &row.target]) {
                found[index[end]].ties -= 1;
            }
        }

        let mut fields = HashMap::new();
        let mut values = HashMap::new();
        for f in &found {
            let life = &look.lives[&f.id];
            if !fields.contains_key(&life.type_id) {
                fields.insert(life.type_id.clone(), self.effective_fields(&life.type_id)?);
            }
            values.insert(&f.id, object(&life.attributes));
        }
        let edge = |row: Row| {
            let unsure = look.unsure(&row, &facts);
            let from = |id: &String| {
                let fields = &fields[&look.lives[id].type_id];
                look.line(id, fields, &values[id], row.clone())
            };
            let (line, inverse) = (from(&row.source)?, from(&row.target)?);
            Ok(GraphEdge {
                phrase: line.phrase,
                inverse_phrase: inverse.phrase,
                from: line.from,
                to: line.to,
                claimed_by: line.claimed_by.map(|c| c.name),
                fact: facts.contains(&row.canon_status),
                unsure,
                id: row.lineage,
                kind: row.kind,
                source: row.source,
                target: row.target,
                canon_status: row.canon_status,
            })
        };
        let edges = ties
            .into_iter()
            .map(edge)
            .collect::<Result<_, CoreError>>()?;
        let node = |f: Found| {
            let life = &look.lives[&f.id];
            let dates = object(&life.dates);
            GraphNode {
                name: life.name.clone(),
                type_id: life.type_id.clone(),
                type_name: life.type_name.clone(),
                archived: life.archived,
                canon_status: life.canon_status.clone(),
                from: entered(&dates, "from").into(),
                to: entered(&dates, "to").into(),
                id: f.id,
                step: f.step,
                via: f.via,
                more: f.ties as u32,
            }
        };
        let nodes = found.into_iter().map(node).collect();
        Ok(Graph {
            nodes,
            edges,
            cut,
            cut_ties,
            hidden,
        })
    }
}

impl Look<'_> {
    /// New entries are drafts and so are their ties: a mark on each of those would say nothing.
    fn unsure(&self, row: &Row, facts: &HashSet<String>) -> bool {
        let draft = |id: &String| self.lives.get(id).is_some_and(|l| l.canon_status == DRAFT);
        let excused = row.canon_status == DRAFT && (draft(&row.source) || draft(&row.target));
        row.perspective.is_some() || !facts.contains(&row.canon_status) && !excused
    }
}
