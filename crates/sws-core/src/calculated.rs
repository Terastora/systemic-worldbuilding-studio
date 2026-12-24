//! Calculated fields (#23): what a type's calculations may use, the order they are worked out in, and what they
//! come to for an entry. Nothing here is stored but the calculation, with its type. The language is
//! `expression.rs`.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::{Duration, Instant};

use rusqlite::{named_params, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

use crate::browse::{BY_IDS, LIVE};
use crate::calendar::Counted;
use crate::dates::{Calendars, whole};
use crate::expression::{
    Datum, Expression, Outcome, Shape, Sort, TOO_MUCH, UNOPTIMISED, has_key, mentions,
};
use crate::relationships::object;
use crate::resolve::{Fact, resolved};
use crate::types::{Schema, bad};
use crate::{CoreError, EntryProblem, FieldDef, FieldKind, TypeInfo, Universe};

mod shown;
pub use shown::{Checked, Example, Explained, Input, Offer};

/// Calculated fields of a type, its parents' included.
const FIELDS: usize = 50;
/// For all calculations of one entry together.
const TIME: Duration = Duration::from_millis(200 * UNOPTIMISED);
/// Linked entries read for one entry, and in one query.
const LINKED: usize = 1_000;
/// How many entries `calculation_problems` reads at a time.
const AT_ONCE: usize = 500;

const NO_TIME: &str = "There was no time left to work this out.";
const ABOUT: &str = "A date here gives only the year, so this could be different.";

/// How a calculated field is worked out. Only `expression` counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Calculation {
    pub expression: String,
    /// The ready-made sentence it was made with, for the editor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub chosen: Option<Chosen>,
}

/// `blanks`: what was put in, each as it stands in the expression (`entry._from`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Chosen {
    pub recipe: String,
    pub blanks: Vec<String>,
}

/// What a calculated field comes to for one entry.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Calculated {
    pub key: String,
    /// In words; empty if there is no result.
    pub shown: String,
    /// The labels of what has to be filled in first.
    pub needs: Vec<String>,
    /// A date gives only the year, and with the day the result could be another one.
    pub about: bool,
    /// Something to say about the result or, without `shown` and `needs`, why there is none. Mostly empty.
    pub how: String,
}

impl Calculated {
    /// Only the computer's speed kept it from a result.
    pub(crate) fn out_of_time(&self) -> bool {
        self.how == NO_TIME || self.how == TOO_MUCH
    }
}

/// An entry, as far as calculations look at it.
#[derive(Clone, Copy)]
pub(crate) struct Source<'a> {
    pub type_id: &'a str,
    pub name: &'a str,
    pub values: &'a Map<String, Value>,
    /// With their bounds, see `dates::whole`.
    pub dates: &'a Map<String, Value>,
}

/// An entry that was read because another links to it.
struct Linked {
    type_id: String,
    name: String,
    values: Map<String, Value>,
    dates: Map<String, Value>,
}

impl Linked {
    fn source(&self) -> Source<'_> {
        Source {
            type_id: &self.type_id,
            name: &self.name,
            values: &self.values,
            dates: &self.dates,
        }
    }
}

/// A type's calculated fields, its parents' included.
#[derive(Default)]
pub(crate) struct Plan {
    type_id: String,
    fields: Vec<FieldDef>,
    targets: HashMap<String, Target>,
    /// In the order they are worked out.
    steps: Vec<Step>,
    shape: Shape,
    /// What the readable ones use: keys → keys of what is linked there.
    uses: BTreeMap<String, BTreeSet<String>>,
}

pub(crate) struct Step {
    pub field: FieldDef,
    /// The type that defines it.
    pub type_name: String,
    /// Or what is wrong with it.
    pub read: Result<Expression, String>,
}

/// What a link field leads to.
struct Target {
    /// `None`: any type.
    type_id: Option<String>,
    /// That type and its child types.
    family: HashSet<String>,
    fields: Vec<FieldDef>,
}

impl Target {
    /// Those of the linked entries that are there and of a type the field allows.
    fn live<'a, 'i>(
        &self,
        ids: impl Iterator<Item = &'i str>,
        linked: &dyn Fn(&str) -> Option<Source<'a>>,
    ) -> impl Iterator<Item = Source<'a>> {
        ids.filter_map(linked)
            .filter(|e| self.type_id.is_none() || self.family.contains(e.type_id))
    }
}

fn linked_row(r: &rusqlite::Row) -> rusqlite::Result<Linked> {
    Ok(Linked {
        type_id: r.get(1)?,
        name: r.get(2)?,
        values: object(&r.get::<_, String>(3)?),
        dates: whole(
            &r.get::<_, String>(4)?,
            (r.get(5)?, r.get(6)?),
            (r.get(7)?, r.get(8)?),
        ),
    })
}

fn own_names() -> BTreeMap<String, (String, Sort)> {
    let names = [
        ("_name", "Name", Sort::Text),
        ("_from", "From", Sort::Date),
        ("_to", "To", Sort::Date),
    ];
    let names = names.map(|(key, label, sort)| (key.into(), (label.into(), sort)));
    names.into_iter().collect()
}

/// The sort of a field that is neither a link nor calculated.
fn plain_sort(f: &FieldDef) -> Option<Sort> {
    Some(match f.kind {
        FieldKind::Text | FieldKind::RichText => Sort::Text,
        FieldKind::Number => Sort::Number,
        FieldKind::Boolean => Sort::YesNo,
        FieldKind::Enum => Sort::Choice(f.options.clone()),
        FieldKind::Date => {
            let ends = [("from", "From"), ("to", "To")];
            Sort::Entry(Shape {
                what: f.label.clone(),
                names: ends
                    .map(|(key, label)| (key.into(), (label.into(), Sort::Date)))
                    .into(),
                ..Shape::default()
            })
        }
        FieldKind::Reference
        | FieldKind::ReferenceList
        | FieldKind::Calculated
        | FieldKind::Relationships
        | FieldKind::Sides => return None,
    })
}

const NO_RELATIONSHIPS: &str = "is made of relationships. A calculation can't use those.";

/// What can be taken from an entry a link leads to: one step, and nothing that is worked out there.
fn linked_shape(what: &str, fields: &[FieldDef]) -> Shape {
    let mut shape = Shape {
        what: what.into(),
        names: own_names(),
        ..Shape::default()
    };
    for f in fields {
        match plain_sort(f) {
            Some(sort) => _ = shape.names.insert(f.key.clone(), (f.label.clone(), sort)),
            None => {
                let why = match f.kind {
                    FieldKind::Calculated => {
                        "is worked out there. A calculation can't use what is worked out for another entry."
                    }
                    FieldKind::Relationships | FieldKind::Sides => NO_RELATIONSHIPS,
                    _ => "is a link of its own. A calculation can only go one link far.",
                };
                shape
                    .refused
                    .insert(f.key.clone(), format!("{} {why}", f.label));
            }
        }
    }
    shape
}

fn text_of(value: &str) -> Option<Datum> {
    (!value.is_empty()).then(|| Datum::Text(value.into()))
}

/// One end of a date, if it was given and could be read.
fn date(dates: &Map<String, Value>, end: &str, calendars: &Calendars) -> Option<Datum> {
    let (lo, hi) = calendars.meant(dates, end)?;
    if calendars.until.is_some_and(|until| lo > until) {
        return None;
    }
    Some(Datum::Date { lo, hi })
}

fn datum(f: &FieldDef, value: &Value, calendars: &Calendars) -> Option<Datum> {
    match (f.kind, value) {
        (FieldKind::Text | FieldKind::RichText | FieldKind::Enum, Value::String(s)) => text_of(s),
        (FieldKind::Number, Value::Number(n)) => n.as_f64().map(Datum::Number),
        (FieldKind::Boolean, Value::Bool(b)) => Some(Datum::YesNo(*b)),
        (FieldKind::Date, Value::Object(dates)) => {
            let ends =
                ["from", "to"].map(|end| Some((end.to_string(), date(dates, end, calendars)?)));
            Some(Datum::Entry(ends.into_iter().flatten().collect()))
        }
        _ => None,
    }
}

/// The entry's name, dates and plain values, as far as `wanted` names them.
fn data(
    of: Source,
    fields: &[FieldDef],
    calendars: &Calendars,
    wanted: impl Fn(&str) -> bool,
) -> BTreeMap<String, Datum> {
    let own = [
        ("_name", text_of(of.name)),
        ("_from", date(of.dates, "from", calendars)),
        ("_to", date(of.dates, "to", calendars)),
    ];
    let own = own.into_iter().filter_map(|(k, d)| Some((k.into(), d?)));
    let fields = fields.iter().filter(|f| wanted(&f.key));
    let values =
        fields.filter_map(|f| Some((f.key.clone(), datum(f, of.values.get(&f.key)?, calendars)?)));
    own.chain(values).collect()
}

/// The ids a link field holds.
fn links(value: Option<&Value>) -> impl Iterator<Item = &str> {
    let (one, many) = match value {
        Some(Value::Array(ids)) => (None, ids.as_slice()),
        one => (one, &[][..]),
    };
    one.into_iter().chain(many).filter_map(Value::as_str)
}

fn number(n: f64) -> String {
    if n.abs() >= 1e15 {
        return format!("{n:e}");
    }
    let text = format!("{n:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "-0" => "0".into(),
        text => text.into(),
    }
}

/// A result as the page shows it.
fn words(value: &Datum, sort: &Sort, about: bool, calendar: &Counted) -> String {
    match (value, sort) {
        (Datum::Number(n), _) if about => format!("about {}", number(*n)),
        (Datum::Number(n), _) => number(*n),
        (Datum::YesNo(yes), _) => match (about, yes) {
            (true, true) => "probably yes",
            (true, false) => "probably no",
            (false, true) => "Yes",
            (false, false) => "No",
        }
        .into(),
        (Datum::Text(key), Sort::Choice(options)) => {
            let option = options.iter().find(|o| o.key == *key);
            option.map_or(key, |o| &o.label).clone()
        }
        (Datum::Text(text), _) => text.clone(),
        (Datum::Date { lo, hi }, _) => calendar.written_span(*lo, *hi).unwrap_or_default(),
        // No calculation can come to these.
        (Datum::Entry(_) | Datum::List(_), _) => String::new(),
    }
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The linked entries its calculations look at, and which of its steps would make them too many.
    fn linked_ids<'v>(&self, values: &'v Map<String, Value>) -> (HashSet<&'v str>, Vec<usize>) {
        let (mut all, mut too_many) = (HashSet::new(), vec![]);
        for (i, step) in self.steps.iter().enumerate() {
            let Ok(read) = &step.read else { continue };
            let keys = read.uses().iter().map(|path| &path[0]);
            let of_step = keys.filter(|key| self.targets.contains_key(*key));
            let with: HashSet<&str> = of_step
                .flat_map(|key| links(values.get(key)))
                .chain(all.iter().copied())
                .collect();
            match with.len() > LINKED {
                true => too_many.push(i),
                false => all = with,
            }
        }
        (all, too_many)
    }

    /// Every calculated field of an entry of this type, in the order of the fields. `linked` finds an entry that
    /// is live in the timeline; a link to any other counts as if it weren't there.
    pub fn work_out<'a>(
        &self,
        of: Source,
        linked: &dyn Fn(&str) -> Option<Source<'a>>,
        calendars: &Calendars,
        until: Option<Instant>,
    ) -> Vec<Calculated> {
        let own = Instant::now() + TIME;
        let until = until.map_or(own, |until| until.min(own));
        let mut entry = data(of, &self.fields, calendars, |key| {
            self.uses.contains_key(key)
        });
        let too_many = self.linked_ids(of.values).1;
        for (key, inner) in &self.uses {
            let Some(target) = self.targets.get(key) else {
                continue;
            };
            let mut there = target.live(links(of.values.get(key)), linked).map(|e| {
                Datum::Entry(data(e, &target.fields, calendars, |key| {
                    inner.contains(key)
                }))
            });
            let value = match self.shape.names.get(key) {
                Some((_, Sort::List(_))) => Some(Datum::List(there.take(LINKED + 1).collect())),
                _ => there.next(),
            };
            entry.extend(value.map(|value| (key.clone(), value)));
        }
        let mut entry = Datum::Entry(entry);
        let mut done: HashMap<&str, Calculated> = HashMap::new();
        for (i, step) in self.steps.iter().enumerate() {
            let mut out = Calculated {
                key: step.field.key.clone(),
                ..Calculated::default()
            };
            let read = match &step.read {
                Ok(_) if too_many.contains(&i) => Err(format!(
                    "The calculations of this entry need more than {LINKED} linked entries."
                )),
                Ok(_) if Instant::now() > until => Err(NO_TIME.into()),
                Ok(read) => Ok(read),
                Err(why) => Err(format!("This calculation can't be read: {why}")),
            };
            match read.map(|read| (read, read.run(&entry, &calendars.main))) {
                Ok((read, Outcome::Is { value, about })) => {
                    let of = |path: &Vec<String>| done.get(path[0].as_str());
                    out.about = about || read.uses().iter().filter_map(of).any(|c| c.about);
                    out.shown = words(&value, read.result(), out.about, &calendars.main);
                    // An empty text has nothing to say about.
                    if out.about && !out.shown.is_empty() {
                        out.how = ABOUT.into();
                    }
                    if let Datum::Entry(entry) = &mut entry {
                        entry.insert(step.field.key.clone(), value);
                    }
                }
                Ok((read, Outcome::Needs(labels))) => {
                    for label in labels {
                        // Another calculation without a result: what that one needs, or that it failed.
                        let other = self.steps[..i].iter().find(|s| {
                            s.field.label == label
                                && read.uses().iter().any(|path| path[0] == s.field.key)
                        });
                        match other.and_then(|s| done.get(s.field.key.as_str())) {
                            Some(c) if c.out_of_time() => out.how.clone_from(&c.how),
                            Some(c) if c.needs.is_empty() && c.shown.is_empty() => {
                                out.how = format!("{label} couldn't be worked out.");
                            }
                            Some(c) if !c.needs.is_empty() => {
                                out.needs.extend(c.needs.iter().cloned());
                            }
                            _ => out.needs.push(label),
                        }
                    }
                    if !out.how.is_empty() {
                        out.needs.clear();
                    }
                    let mut seen = HashSet::new();
                    out.needs.retain(|label| seen.insert(label.clone()));
                }
                Ok((_, Outcome::Failed(why))) | Err(why) => out.how = why,
            }
            done.insert(&step.field.key, out);
        }
        let fields = self.fields.iter();
        fields.filter_map(|f| done.remove(f.key.as_str())).collect()
    }

    /// The key at the end of a path, if it is that of a field `family` (a type and its child types) can have.
    fn key_of<'p>(&self, path: &'p [String], family: &HashSet<String>) -> Option<&'p str> {
        match path {
            [key] if family.contains(&self.type_id) => Some(key),
            [link, key] => {
                let target = self.targets.get(link)?.type_id.as_ref()?;
                family.contains(target).then_some(key)
            }
            _ => None,
        }
    }

    fn step(&self, field_id: &str) -> Option<&Step> {
        self.steps.iter().find(|s| s.field.id == field_id)
    }
}

/// The calculations in the order they can be worked out: each after those it mentions. Also what runs in a circle.
fn in_order(calculations: &[&FieldDef]) -> (Vec<usize>, HashMap<usize, String>) {
    struct Walk<'a> {
        fields: &'a [&'a FieldDef],
        needs: Vec<Vec<usize>>,
        way: Vec<usize>,
        order: Vec<usize>,
        circles: HashMap<usize, String>,
    }
    fn visit(w: &mut Walk, i: usize) {
        if w.order.contains(&i) {
            return;
        }
        if let Some(start) = w.way.iter().position(|j| *j == i) {
            let label = |j: usize| &w.fields[j].label;
            let ring = &w.way[start..];
            let mut parts: Vec<String> = (0..ring.len())
                .map(|n| {
                    let next = ring[(n + 1) % ring.len()];
                    format!("{} needs {}", label(ring[n]), label(next))
                })
                .collect();
            let last = parts.pop().unwrap_or_default();
            let all = match parts.is_empty() {
                true => last,
                false => format!("{}, and {last}", parts.join(", ")),
            };
            let why = format!("This goes round in a circle: {all}. Take one of them out.");
            for j in ring.iter().copied() {
                w.circles.insert(j, why.clone());
            }
            return;
        }
        w.way.push(i);
        for j in w.needs[i].clone() {
            visit(w, j);
        }
        w.way.pop();
        w.order.push(i);
    }
    let needs = |f: &&FieldDef| {
        let source = f.calculation.as_ref().map_or("", |c| &c.expression);
        let keys = mentions(source).into_iter();
        keys.filter_map(|key| calculations.iter().position(|o| o.key == key))
            .collect()
    };
    let mut walk = Walk {
        fields: calculations,
        needs: calculations.iter().map(needs).collect(),
        way: vec![],
        order: vec![],
        circles: HashMap::new(),
    };
    for i in 0..calculations.len() {
        visit(&mut walk, i);
    }
    (walk.order, walk.circles)
}

/// The calculation's blanks and text with other keys. `read`: its text, if there is one.
fn renamed(
    calculation: &Calculation,
    read: Option<&Expression>,
    shape: &Shape,
    change: &dyn Fn(&[String]) -> Option<String>,
) -> Result<Calculation, String> {
    // A list or a whole entry is no calculation by itself, but these take one.
    let blank = |text: &String| {
        let new = |before: &str, after: &str| {
            let source = format!("{before}{text}{after}");
            let text = Expression::check(&source, shape)
                .ok()?
                .renamed(change)
                .ok()?;
            Some(text.strip_prefix(before)?.strip_suffix(after)?.to_string())
        };
        new("", "")
            .or_else(|| new("has(", ")"))
            .or_else(|| new("count(", ")"))
            .unwrap_or_else(|| text.clone())
    };
    Ok(Calculation {
        expression: read.map_or(Ok(String::new()), |read| read.renamed(change))?,
        chosen: calculation.chosen.as_ref().map(|c| Chosen {
            recipe: c.recipe.clone(),
            blanks: c.blanks.iter().map(blank).collect(),
        }),
    })
}

pub(crate) fn updated(name: &str) -> String {
    format!("Update the calculation {name}, which uses it")
}

fn too_long(f: &FieldDef, type_name: &str, why: &str) -> CoreError {
    bad(format!("{} ({type_name}) with the new key: {why}", f.label))
}

/// By the type's id.
pub(crate) type Plans = BTreeMap<String, Plan>;

/// What a change to a type did, to say why a calculation doesn't work any more.
#[derive(Default)]
struct Change<'a> {
    /// The type and its child types.
    family: HashSet<String>,
    /// Keys and labels of the fields it lost.
    removed: HashMap<&'a str, &'a str>,
    /// Ids of the calculated fields that got new keys.
    updated: HashSet<String>,
}

impl Universe {
    /// How the calculated fields of a type are worked out.
    pub(crate) fn plan(&self, type_id: &str) -> Result<Plan, CoreError> {
        let info = self.type_info(type_id)?;
        let own = info.fields.iter().map(|f| (&info.name, f));
        let inherited = info.inherited.iter().map(|i| (&i.from_type_name, &i.field));
        let all: Vec<(&String, &FieldDef)> = inherited.chain(own).collect();
        let calculated = all.iter().filter(|(_, f)| f.kind == FieldKind::Calculated);
        let calculated: Vec<&(&String, &FieldDef)> = calculated.collect();
        if calculated.is_empty() {
            return Ok(Plan::default());
        }
        let mut plan = Plan {
            type_id: type_id.into(),
            fields: all.iter().map(|(_, f)| (*f).clone()).collect(),
            shape: Shape {
                what: info.name.clone(),
                names: own_names(),
                ..Shape::default()
            },
            ..Plan::default()
        };
        for f in &plan.fields {
            let sort = match f.kind {
                FieldKind::Reference | FieldKind::ReferenceList => {
                    let (target, shape) = self.target(f)?;
                    plan.targets.insert(f.key.clone(), target);
                    match f.kind {
                        FieldKind::Reference => Sort::Entry(shape),
                        _ => Sort::List(Box::new(Sort::Entry(shape))),
                    }
                }
                _ => match plain_sort(f) {
                    Some(sort) => sort,
                    None => {
                        if f.kind != FieldKind::Calculated {
                            let why = format!("{} {NO_RELATIONSHIPS}", f.label);
                            plan.shape.refused.insert(f.key.clone(), why);
                        }
                        continue;
                    }
                },
            };
            let name = (f.label.clone(), sort);
            plan.shape.names.insert(f.key.clone(), name);
        }

        let first: Vec<&FieldDef> = calculated.iter().take(FIELDS).map(|(_, f)| *f).collect();
        let (order, mut circles) = in_order(&first);
        for i in order.into_iter().chain(first.len()..calculated.len()) {
            let (type_name, field) = calculated[i];
            let read = match (circles.remove(&i), &field.calculation) {
                _ if i >= FIELDS => Err(format!(
                    "A type can have at most {FIELDS} calculated fields, those of its parents included."
                )),
                (Some(circle), _) => Err(circle),
                (None, None) => Err("There is nothing here yet.".into()),
                (None, Some(c)) => Expression::check(&c.expression, &plan.shape)
                    .map_err(|m| m.into_iter().next().map_or(String::new(), |m| m.message)),
            };
            match &read {
                Ok(read) => {
                    let name = (field.label.clone(), read.result().clone());
                    plan.shape.names.insert(field.key.clone(), name);
                    for path in read.uses() {
                        let inner = plan.uses.entry(path[0].clone()).or_default();
                        inner.extend(path.get(1).cloned());
                    }
                }
                Err(_) => {
                    let why = format!(
                        "{} can't be used here, because it isn't right itself.",
                        field.label
                    );
                    plan.shape.refused.insert(field.key.clone(), why);
                }
            }
            plan.steps.push(Step {
                field: (*field).clone(),
                type_name: (*type_name).clone(),
                read,
            });
        }
        Ok(plan)
    }

    fn target(&self, link: &FieldDef) -> Result<(Target, Shape), CoreError> {
        // A type that is gone or damaged offers no more than any type does.
        let info = link
            .target_type
            .as_ref()
            .and_then(|t| self.type_info(t).ok());
        let Some(info) = info else {
            let shape = linked_shape("An entry of any type", &[]);
            let target = Target {
                type_id: link.target_type.clone(),
                family: link.target_type.iter().cloned().collect(),
                fields: vec![],
            };
            return Ok((target, shape));
        };
        let family = self.subtree(&info.id)?;
        let inherited = info.inherited.into_iter().map(|i| i.field);
        let fields: Vec<FieldDef> = inherited.chain(info.fields).collect();
        let shape = linked_shape(&info.name, &fields);
        let target = Target {
            type_id: Some(info.id),
            family,
            fields,
        };
        Ok((target, shape))
    }

    /// The plans of all types that can be read.
    pub(crate) fn plans(&self) -> Result<Plans, CoreError> {
        let mut stmt = self.conn.prepare("SELECT id FROM entity_type")?;
        let ids: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let plans = ids.into_iter().map(|id| (self.plan(&id), id));
        Ok(plans
            .filter_map(|(plan, id)| Some((id, plan.ok()?)))
            .collect())
    }

    /// The one check after any change to types: refuses if a calculation that worked `before` doesn't any more, or
    /// a new one doesn't at all. One that was wrong already (an import) is no reason.
    pub(crate) fn check_calculations(&self, before: &Plans) -> Result<(), CoreError> {
        self.check_after(before, &Change::default())
    }

    fn check_after(&self, before: &Plans, change: &Change) -> Result<(), CoreError> {
        for (type_id, plan) in self.plans()? {
            let Some(old_plan) = before.get(&type_id) else {
                continue;
            };
            for step in &plan.steps {
                let label = &step.field.label;
                let old = old_plan.step(&step.field.id);
                let same = old.filter(|o| {
                    o.field.calculation == step.field.calculation
                        || change.updated.contains(&step.field.id)
                });
                let Some(old) = same else {
                    match &step.read {
                        Ok(_) => continue,
                        Err(why) => return Err(bad(format!("{label}: {why}"))),
                    }
                };
                let Ok(read) = &old.read else { continue };
                // `entry.home._name` needs the field `home` as well.
                let keys = read.uses().iter().flat_map(|path| [&path[..1], path]);
                let gone = keys
                    .filter_map(|path| old_plan.key_of(path, &change.family))
                    .find_map(|key| change.removed.get(key));
                return Err(bad(match (gone, &step.read) {
                    // Even if it can still be read: then another field has taken the key.
                    (Some(field), _) => format!(
                        "{field} can't be removed: {label} ({}) is worked out from it. Change that calculation first, or remove both",
                        step.type_name
                    ),
                    (None, Err(why)) => {
                        format!("{label} ({}) would no longer work: {why}", step.type_name)
                    }
                    (None, Ok(_)) => continue,
                }));
            }
        }
        Ok(())
    }

    /// Writes `fields` as the own fields of a type, and the new keys into every calculation of another type that
    /// uses a renamed one, then checks all calculations. In the caller's transaction. Returns which calculations
    /// have new keys, in words. Those in `fields` are taken as written: they have the new keys (`with_new_key`).
    pub(crate) fn write_schema(
        &self,
        info: &TypeInfo,
        fields: &[FieldDef],
    ) -> Result<Vec<String>, CoreError> {
        let before = self.plans()?;
        let mut done = Change {
            family: self.subtree(&info.id)?,
            ..Change::default()
        };
        let mut new_keys: HashMap<&str, &str> = HashMap::new();
        for old in &info.fields {
            match fields.iter().find(|f| f.id == old.id) {
                Some(f) if f.key != old.key => _ = new_keys.insert(&old.key, &f.key),
                Some(_) => {}
                None => _ = done.removed.insert(&old.key, &old.label),
            }
        }
        let mut told = vec![];
        for (type_id, plan) in &before {
            let this = *type_id == info.id;
            if !this && (new_keys.is_empty() || plan.is_empty()) {
                continue;
            }
            let mut own = match this {
                true => fields.to_vec(),
                false => self.type_info(type_id)?.fields,
            };
            let mut changed = HashSet::new();
            let change = |path: &[String]| {
                let key = plan.key_of(path, &done.family)?;
                new_keys.get(key).map(|k| k.to_string())
            };
            for f in &mut own {
                let Some(old) = plan.step(&f.id) else {
                    continue;
                };
                let Some(calculation) = &mut f.calculation else {
                    continue;
                };
                let stored = old.field.calculation.as_ref();
                let name = match this {
                    true => format!("'{}'", f.label),
                    false => format!("'{}' ({})", f.label, old.type_name),
                };
                let Ok(read) = &old.read else {
                    if stored != Some(calculation) {
                        continue;
                    }
                    let reaches = done.family.contains(type_id)
                        || plan.targets.values().any(|t| {
                            let target = t.type_id.as_ref();
                            target.is_some_and(|t| done.family.contains(t))
                        });
                    let key = new_keys.keys();
                    let mut key = key.filter(|key| has_key(&calculation.expression, key));
                    if let Some(key) = key.next().filter(|_| reaches) {
                        told.push(format!(
                            "The calculation {name} can't be read, so it keeps the old key '{key}'"
                        ));
                    }
                    continue;
                };
                let Some(stored) = stored else { continue };
                let new = match renamed(stored, Some(read), &plan.shape, &change) {
                    Ok(new) => new,
                    Err(_) if this => continue,
                    Err(why) => return Err(too_long(f, &old.type_name, &why)),
                };
                if new != *stored && (!this || new == *calculation) {
                    *calculation = new;
                    changed.insert(f.id.clone());
                    told.push(updated(&name));
                }
            }
            if this || !changed.is_empty() {
                let schema = serde_json::to_string(&Schema { fields: own })
                    .map_err(|e| CoreError::Db(e.to_string()))?;
                self.conn.execute(
                    "UPDATE entity_type SET schema_json = ?2, schema_version = schema_version + 1 WHERE id = ?1",
                    params![type_id, schema],
                )?;
            }
            done.updated.extend(changed);
        }
        self.check_after(&before, &done)?;
        Ok(told)
    }

    /// The entry's calculated fields, as the timeline has it and what it links to.
    pub(crate) fn calculated(
        &self,
        timeline: &str,
        of: Source,
    ) -> Result<Vec<Calculated>, CoreError> {
        // The page of an entry with a damaged type still opens.
        let plan = match self.plan(of.type_id) {
            Err(CoreError::Db(_)) => return Ok(vec![]),
            plan => plan?,
        };
        if plan.is_empty() {
            return Ok(vec![]);
        }
        let linked = self.linked(timeline, plan.linked_ids(of.values).0)?;
        let find = |id: &str| linked.get(id).map(Linked::source);
        let mut done = plan.work_out(of, &find, &self.calendars()?, None);
        if self.at.get().is_some() {
            // What isn't known yet needn't be filled in.
            done.iter_mut().for_each(|c| c.needs.clear());
        }
        Ok(done)
    }

    /// Those of the entries that are live in the timeline.
    fn linked(
        &self,
        timeline: &str,
        ids: HashSet<&str>,
    ) -> Result<HashMap<String, Linked>, CoreError> {
        let mut all = HashMap::new();
        if ids.is_empty() {
            return Ok(all);
        }
        let mut stmt = self.conn.prepare_cached(&linked_sql())?;
        let ids: Vec<&str> = ids.into_iter().collect();
        for some in ids.chunks(LINKED) {
            let some = Value::from(some).to_string();
            let rows = stmt.query_map(named_params! {":tl": timeline, ":ids": some}, |r| {
                Ok((r.get(0)?, linked_row(r)?))
            })?;
            for row in rows {
                all.extend([row?]);
            }
        }
        Ok(all)
    }

    /// The calculations that come to no result for an entry (a division by zero), in every timeline's own versions.
    /// Also how many entries have a calculation, and how many of them there was no time for before `until`.
    #[doc(hidden)] // public for benches/scale.rs
    pub fn calculation_problems(
        &self,
        until: Instant,
    ) -> Result<(Vec<EntryProblem>, u32, u32), CoreError> {
        let mut plans = self.plans()?;
        plans.retain(|_, plan| !plan.is_empty());
        let (mut problems, mut all, mut left) = (vec![], 0, 0);
        if plans.is_empty() {
            return Ok((problems, all, left));
        }
        let calendars = self.calendars()?;
        let types = Value::from_iter(plans.keys().map(String::as_str)).to_string();
        let mut stmt = self.conn.prepare(
            "SELECT v.entity_id, e.type_id, v.name, v.attributes, v.dates_meta,
               v.exists_from_lo, v.exists_from_hi, v.exists_to_lo, v.exists_to_hi
             FROM entity_version v JOIN entity e ON e.id = v.entity_id
             WHERE v.timeline_id = ?1 AND v.tombstone = 0
               AND e.type_id IN (SELECT value FROM json_each(?2)) ORDER BY v.vid",
        )?;
        for timeline in self.timelines()? {
            let mut rows = stmt.query([&timeline.id, &types])?;
            loop {
                let mut some = vec![];
                while some.len() < AT_ONCE
                    && let Some(r) = rows.next()?
                {
                    // A record that can't be read is reported by itself.
                    if let (Ok(id), Ok(linked)) = (r.get::<_, String>(0), linked_row(r)) {
                        some.push((id, linked));
                    }
                }
                if some.is_empty() {
                    break;
                }
                all += some.len() as u32;
                if Instant::now() > until {
                    left += some.len() as u32;
                    continue;
                }
                let ids = some
                    .iter()
                    .flat_map(|(_, e)| plans[&e.type_id].linked_ids(&e.values).0);
                let linked = self.linked(&timeline.id, ids.collect())?;
                let find = |id: &str| linked.get(id).map(Linked::source);
                for (id, entry) in &some {
                    if Instant::now() > until {
                        left += 1;
                        continue;
                    }
                    let plan = &plans[&entry.type_id];
                    for c in plan.work_out(entry.source(), &find, &calendars, None) {
                        let step = plan.steps.iter().find(|s| s.field.key == c.key);
                        // One that can't be read is a fault of the type.
                        let Some(step) = step.filter(|s| s.read.is_ok()) else {
                            continue;
                        };
                        if c.shown.is_empty() && c.needs.is_empty() && !c.how.is_empty() {
                            problems.push(EntryProblem {
                                id: id.clone(),
                                name: entry.name.clone(),
                                timeline: timeline.id.clone(),
                                problem: format!("{}: {}", step.field.label, c.how),
                            });
                        }
                    }
                }
            }
        }
        Ok((problems, all, left))
    }

    /// The calculations that can't be read, each once, with the type that has it.
    pub(crate) fn unreadable_calculations(&self) -> Result<Vec<String>, CoreError> {
        let mut seen = HashSet::new();
        let mut all = vec![];
        for (id, plan) in self.plans()? {
            let own: HashSet<String> = match self.type_info(&id) {
                Ok(info) => info.fields.into_iter().map(|f| f.id).collect(),
                Err(_) => continue,
            };
            for step in &plan.steps {
                // Too many only together with the parents' is a fault of the child type.
                let inherited = !own.contains(&step.field.id) && plan.steps.len() <= FIELDS;
                if let Err(why) = &step.read
                    && !inherited
                    && seen.insert(step.field.id.clone())
                {
                    let (name, label) = (&step.type_name, &step.field.label);
                    all.push(format!(
                        "type {name}: the calculation {label} can't be read: {why}"
                    ));
                }
            }
        }
        Ok(all)
    }
}

pub(crate) fn linked_sql() -> String {
    format!(
        "SELECT q.entity_id, (SELECT type_id FROM entity WHERE id = q.entity_id), q.name, q.attributes, q.dates_meta,
           q.exists_from_lo, q.exists_from_hi, q.exists_to_lo, q.exists_to_hi
         FROM ({}) q",
        resolved(Fact::Entity, &format!("{LIVE} AND {BY_IDS}"))
    )
}
