//! What the author is told about one calculation: while it is being made, and on the page of an entry.

use std::collections::hash_map::Entry;

use serde_json::json;

use super::*;
use crate::dates::Bounds;
use crate::expression::{Phrase, member};
use crate::types::{check_key, key_used, tidy};
use crate::{EnumOption, Mistake};

/// Entries looked at to find some that show what a calculation does, how many are shown, and the time for it.
const LOOKED_AT: usize = 100;
const EXAMPLES: usize = 5;
const TRYING: Duration = Duration::from_millis(300 * UNOPTIMISED);
/// So many dates without a day are tried at both ends of their year.
const UNSURE: usize = 3;

/// A calculation that may not be saved yet. With mistakes it has no words and no examples.
#[derive(Debug, Clone, Default, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Checked {
    pub mistakes: Vec<Mistake>,
    /// It in plain words.
    pub reads: Vec<Phrase>,
    /// What it comes to for some entries, one that lacks something among them if there is any.
    pub examples: Vec<Example>,
    /// What it could use, in the order of the fields.
    pub offers: Vec<Offer>,
}

/// Something a calculation can use.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Offer {
    /// How it is written: `entry._from`, and within a link only `.words`.
    pub text: String,
    pub label: String,
    /// `number`, `text`, `yes_no`, `date`, `choice`, `entry` or `list`.
    pub sort: &'static str,
    /// Of a choice.
    pub options: Vec<EnumOption>,
    /// What a linked entry, or each of a list, has.
    pub within: Vec<Offer>,
}

/// The names of a shape: its own three, then in the order of the fields.
fn offers(
    shape: &Shape,
    fields: &[FieldDef],
    targets: &HashMap<String, Target>,
    start: &str,
) -> Vec<Offer> {
    let own = ["_name", "_from", "_to"].into_iter();
    let keys = own.chain(fields.iter().map(|f| f.key.as_str()));
    let mut all = vec![];
    for key in keys {
        let Some((label, sort)) = shape.names.get(key) else {
            continue;
        };
        let text = format!("{start}{}", member(key));
        let mut offer = Offer {
            text,
            label: label.clone(),
            sort: match sort {
                Sort::Number => "number",
                Sort::Text => "text",
                Sort::YesNo => "yes_no",
                Sort::Date => "date",
                Sort::Choice(_) => "choice",
                Sort::Entry(_) => "entry",
                Sort::List(_) => "list",
            },
            options: vec![],
            within: vec![],
        };
        let inner = match sort {
            Sort::List(of) => of,
            sort => sort,
        };
        match (inner, targets.get(key)) {
            (Sort::Choice(options), _) => offer.options.clone_from(options),
            (Sort::Entry(shape), Some(target)) => {
                offer.within = offers(shape, &target.fields, &HashMap::new(), "");
            }
            // Each end of a date field is a thing of its own.
            (Sort::Entry(shape), None) => {
                for (end, (name, _)) in &shape.names {
                    all.push(Offer {
                        text: format!("{}.{end}", offer.text),
                        label: format!("{label}: {name}"),
                        sort: "date",
                        ..offer.clone()
                    });
                }
                continue;
            }
            _ => {}
        }
        all.push(offer);
    }
    all
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Example {
    pub id: String,
    pub name: String,
    /// All that is worked out for the entry.
    pub calculated: Vec<Calculated>,
}

/// How a result on an entry's page came about.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Explained {
    /// The type that has the field, which can be a parent of the entry's.
    pub type_id: String,
    pub type_name: String,
    pub field_id: String,
    /// Empty if the calculation can't be read.
    pub reads: Vec<Phrase>,
    pub inputs: Vec<Input>,
    /// What else there is to say. Mostly empty.
    pub note: String,
    /// The time between the two inputs, and nothing else.
    pub span: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Input {
    pub label: String,
    /// In words; empty if it isn't filled in.
    pub shown: String,
}

impl Universe {
    /// Checks the calculation of the field `field_id` as if `fields` were already the type's. Writes nothing.
    pub fn check_calculation(
        &self,
        timeline: &str,
        type_id: &str,
        fields: &[FieldDef],
        field_id: &str,
    ) -> Result<Checked, CoreError> {
        let _taken_back = self.conn.unchecked_transaction()?;
        let info = self.type_info(type_id)?;
        let plan = self.plan_with(&info, fields)?;
        let not_found = || CoreError::NotFound(format!("field {field_id}"));
        let step = plan.step(field_id).ok_or_else(not_found)?;
        // Not itself, nor what needs it: that would go round in a circle.
        let mut shape = plan.shape.clone();
        let mut circle = HashSet::from([step.field.key.as_str()]);
        for other in &plan.steps {
            let source = other.field.calculation.as_ref();
            let needs = mentions(source.map_or("", |c| &c.expression));
            if needs.iter().any(|key| circle.contains(key.as_str())) {
                circle.insert(&other.field.key);
            }
        }
        shape.names.retain(|key, _| !circle.contains(key.as_str()));
        let offers = offers(&shape, &plan.fields, &plan.targets, "entry");
        match &step.read {
            Ok(read) => Ok(Checked {
                offers,
                reads: read.in_words(),
                examples: self.examples(timeline, &plan, &step.field.key, &info)?,
                ..Checked::default()
            }),
            Err(why) => {
                let source = step.field.calculation.as_ref();
                let source = source.map_or("", |c| &c.expression);
                let found = Expression::check(source, &plan.shape).err();
                let mut mistakes = found.unwrap_or_default();
                match mistakes.first_mut() {
                    Some(first) => first.message.clone_from(why),
                    None => mistakes.push(Mistake {
                        start: 0,
                        end: source.encode_utf16().count() as u32,
                        message: why.clone(),
                        instead: None,
                    }),
                }
                Ok(Checked {
                    offers,
                    mistakes,
                    ..Checked::default()
                })
            }
        }
    }

    /// How the type would be worked out with `fields`. The caller takes the writing back.
    fn plan_with(&self, info: &TypeInfo, fields: &[FieldDef]) -> Result<Plan, CoreError> {
        // What it refuses about other fields is for the review.
        let refused = self.write_schema(info, &tidy(fields)).err();
        if let Some(why) = refused
            && self.type_info(&info.id)?.schema_version == info.schema_version
        {
            return Err(why);
        }
        self.plan(&info.id)
    }

    /// `fields`, which may all be unsaved, with another key for one of them, also in every calculation among them that
    /// can be read. Refuses a key that isn't valid or free. Writes nothing.
    pub fn with_new_key(
        &self,
        type_id: &str,
        fields: &[FieldDef],
        field_id: &str,
        key: &str,
    ) -> Result<Vec<FieldDef>, CoreError> {
        check_key(key)?;
        let _taken_back = self.conn.unchecked_transaction()?;
        let info = self.type_info(type_id)?;
        let mut others = fields.iter().filter(|f| f.id != field_id);
        if self.keys_around(&info)?.contains(key) || others.any(|f| f.key == key) {
            return Err(key_used(key));
        }
        let mut fields = fields.to_vec();
        let plan = self.plan_with(&info, &fields)?;
        let not_found = || CoreError::NotFound(format!("field {field_id}"));
        let field = fields.iter_mut().find(|f| f.id == field_id);
        let old = std::mem::replace(&mut field.ok_or_else(not_found)?.key, key.into());
        let family = self.subtree(type_id)?;
        let change =
            |path: &[String]| (plan.key_of(path, &family)? == old).then(|| key.to_string());
        for f in &mut fields {
            let Some(step) = plan.step(&f.id) else {
                continue;
            };
            let Some(calculation) = &f.calculation else {
                continue;
            };
            let read = step.read.as_ref().ok();
            // One with an empty blank has no text yet, but its other blanks have keys.
            if read.is_none() && !calculation.expression.is_empty() {
                continue;
            }
            let new = renamed(calculation, read, &plan.shape, &change)
                .map_err(|why| too_long(f, &step.type_name, &why))?;
            f.calculation = Some(new);
        }
        Ok(fields)
    }

    fn examples(
        &self,
        timeline: &str,
        of: &Plan,
        key: &str,
        before: &TypeInfo,
    ) -> Result<Vec<Example>, CoreError> {
        let until = Instant::now() + TRYING;
        let family = self.subtree(&before.id)?;
        // The values still stand under the keys the fields had before.
        let old_key = |f: &FieldDef| {
            let old = before.fields.iter().find(|o| o.id == f.id)?;
            (old.key != f.key).then(|| (old.key.clone(), f.key.clone()))
        };
        let new_keys: HashMap<String, String> = of.fields.iter().filter_map(old_key).collect();
        let moved = |mut entry: Linked| {
            if family.contains(&entry.type_id) {
                let values = std::mem::take(&mut entry.values).into_iter();
                let values = values.map(|(k, v)| (new_keys.get(&k).cloned().unwrap_or(k), v));
                entry.values = values.collect();
            }
            entry
        };
        let types = Value::from_iter(family.iter().map(String::as_str)).to_string();
        let of_family = "x.entity_id IN
            (SELECT id FROM entity WHERE type_id IN (SELECT value FROM json_each(:types)))";
        let mut stmt = self.conn.prepare(&format!(
            "SELECT q.entity_id, (SELECT type_id FROM entity WHERE id = q.entity_id), q.name, q.attributes, q.dates_meta,
               q.exists_from_lo, q.exists_from_hi, q.exists_to_lo, q.exists_to_hi
             FROM ({}) q ORDER BY q.name COLLATE NOCASE LIMIT {LOOKED_AT}",
            resolved(Fact::Entity, &format!("{LIVE} AND {of_family}"))
        ))?;
        let rows = stmt.query_map(named_params! {":tl": timeline, ":types": types}, |r| {
            Ok((r.get::<_, String>(0)?, linked_row(r)?))
        })?;
        let calendars = self.calendars()?;
        let mut plans: HashMap<String, Plan> = HashMap::new();
        let (mut with, mut without) = (vec![], vec![]);
        for (i, row) in rows.enumerate() {
            if Instant::now() > until || (with.len() >= EXAMPLES && !without.is_empty()) {
                break;
            }
            let (id, entry) = row?;
            let entry = moved(entry);
            let plan = match plans.entry(entry.type_id.clone()) {
                Entry::Occupied(plan) => plan.into_mut(),
                Entry::Vacant(place) => place.insert(self.plan(&entry.type_id).unwrap_or_default()),
            };
            let linked = self.linked(timeline, plan.linked_ids(&entry.values).0)?;
            let linked = linked.into_iter().map(|(id, e)| (id, moved(e)));
            let linked: HashMap<String, Linked> = linked.collect();
            let find = |id: &str| linked.get(id).map(Linked::source);
            let calculated = plan.work_out(entry.source(), &find, &calendars, Some(until));
            let Some(own) = calculated.iter().find(|c| c.key == key) else {
                continue; // a damaged child type
            };
            let list = match own.shown.is_empty() {
                true => &mut without,
                false => &mut with,
            };
            let name = entry.name;
            list.push((
                i,
                Example {
                    id,
                    name,
                    calculated,
                },
            ));
        }
        without.truncate(EXAMPLES - with.len().min(EXAMPLES - 1));
        with.truncate(EXAMPLES - without.len());
        with.extend(without);
        with.sort_by_key(|(i, _)| *i);
        Ok(with.into_iter().map(|(_, example)| example).collect())
    }

    /// How the calculated field `key` of an entry came to what the page shows.
    pub fn explain_calculation(
        &self,
        timeline: &str,
        id: &str,
        key: &str,
    ) -> Result<Explained, CoreError> {
        let not_found = || CoreError::NotFound(format!("entry {id} in this timeline"));
        let entry = self.entry(timeline, id)?.ok_or_else(not_found)?;
        let info = self.type_info(&entry.type_id)?;
        let plan = self.plan(&entry.type_id)?;
        let step = plan.steps.iter().find(|s| s.field.key == key);
        let step = step.ok_or_else(|| CoreError::NotFound(format!("field {key}")))?;
        let inherited = info.inherited.iter().find(|i| i.field.id == step.field.id);
        let result = entry.calculated.iter().find(|c| c.key == key);
        let result = result.cloned().unwrap_or_default();
        let mut out = Explained {
            type_id: inherited.map_or(&info.id, |i| &i.from_type_id).clone(),
            type_name: step.type_name.clone(),
            field_id: step.field.id.clone(),
            reads: vec![],
            inputs: vec![],
            note: result.how,
            span: false,
        };
        let Ok(read) = &step.read else {
            return Ok(out);
        };
        out.reads = read.in_words();
        out.span = read.is_span() && read.uses().len() == 2;

        let (values, dates) = (object(&entry.attributes), self.dates_of(timeline, id)?);
        let of = Source {
            type_id: &entry.type_id,
            name: &entry.name,
            values: &values,
            dates: &dates,
        };
        let calendars = self.calendars()?;
        let calendar = &*calendars.main;
        let linked = self.linked(timeline, plan.linked_ids(&values).0)?;
        let find = |id: &str| linked.get(id).map(Linked::source);
        let own = data(of, &plan.fields, &calendars, |_| true);
        let mut unsure: Vec<(&[String], String, Bounds)> = vec![];
        for path in read.uses() {
            let (label, sort) = &plan.shape.names[&path[0]];
            let mut input = Input {
                label: label.clone(),
                shown: String::new(),
            };
            if let Some(target) = plan.targets.get(&path[0]) {
                let there = target.live(links(values.get(&path[0])), &find);
                let shape = match sort {
                    Sort::Entry(shape) => shape,
                    Sort::List(of) => match &**of {
                        Sort::Entry(shape) => shape,
                        _ => continue,
                    },
                    _ => continue,
                };
                // The link itself, by the names of what it leads to.
                let key = path.get(1).map_or("_name", String::as_str);
                let mut path = &path[1.min(path.len())..];
                let own_name = ["_name".to_string()];
                if path.is_empty() {
                    path = &own_name;
                } else {
                    input.label += &format!(": {}", shape.names[key].0);
                }
                let all = there.map(|e| {
                    let data = Datum::Entry(data(e, &target.fields, &calendars, |k| k == key));
                    in_words(&data, &Sort::Entry(shape.clone()), path, calendar)
                });
                let mut all: Vec<String> = all.filter(|s| !s.is_empty()).take(6).collect();
                if all.len() > 5 {
                    all[5] = "…".into();
                }
                input.shown = all.join(", ");
            } else if let Some(c) = entry.calculated.iter().find(|c| c.key == path[0]) {
                input.shown.clone_from(&c.shown);
            } else if let Some(value) = own.get(&path[0]) {
                input.shown = in_words(value, sort, &path[1..], calendar);
                if let (Some(end), Sort::Entry(shape)) = (path.get(1), sort) {
                    input.label += &format!(": {}", shape.names[end].0);
                }
                if let Some(Datum::Date { lo, hi }) = at(value, &path[1..])
                    && lo != hi
                {
                    unsure.push((path, input.label.clone(), (*lo, *hi)));
                }
            }
            out.inputs.push(input);
        }
        if !result.about || unsure.is_empty() || unsure.len() > UNSURE {
            return Ok(out);
        }

        // The first and the last day each of them can be.
        let mut results: Vec<String> = vec![];
        for ends in 0..1 << unsure.len() {
            let (mut values, mut dates) = (values.clone(), dates.clone());
            for (i, (path, _, (lo, hi))) in unsure.iter().enumerate() {
                let day = calendar.day_start(if ends >> i & 1 == 0 { *lo } else { *hi });
                let date = json!({"calendar": "", "lo": day, "hi": day});
                match path {
                    [own] => _ = dates.insert(own.trim_start_matches('_').into(), date),
                    [field, end] => values[field][end] = date,
                    _ => {}
                }
            }
            let of = Source {
                values: &values,
                dates: &dates,
                ..of
            };
            let all = plan.work_out(of, &find, &calendars, None);
            match all.into_iter().find(|c| c.key == key) {
                Some(c) if !c.about && !c.shown.is_empty() => results.push(c.shown),
                _ => return Ok(out), // something else is unsure too
            }
        }
        results.sort_by(|a, b| match (a.parse::<f64>(), b.parse::<f64>()) {
            (Ok(a), Ok(b)) => a.total_cmp(&b),
            _ => a.cmp(b),
        });
        results.dedup();
        let labels: Vec<&str> = unsure.iter().map(|(_, label, _)| label.as_str()).collect();
        let one_year = |(lo, hi): Bounds| calendar.year_at(lo).is_some_and(|year| hi <= year.1);
        let says = match (unsure.iter().all(|(.., at)| one_year(*at)), labels.len()) {
            (true, 1) => "gives only the year",
            (true, _) => "give only the year",
            (false, 1) => "isn't exact",
            (false, _) => "aren't exact",
        };
        out.note = format!("{} {says}.", labels.join(" and "));
        if let [first, .., last] = &results[..] {
            let numbers: Option<Vec<f64>> = results.iter().map(|r| r.parse().ok()).collect();
            // Between two whole numbers next to each other there is no other, if it gives only whole ones.
            let no_other = numbers
                .is_none_or(|n| n.iter().all(|n| n.fract() == 0.0) && n[n.len() - 1] - n[0] <= 1.0);
            out.note += &match no_other {
                false => format!(" Depending on the day, it is between {first} and {last}."),
                true => format!(" Depending on the day, it is {}.", results.join(" or ")),
            };
        }
        Ok(out)
    }
}

impl Universe {
    fn dates_of(&self, timeline: &str, id: &str) -> Result<Map<String, Value>, CoreError> {
        let sql = format!(
            "SELECT x.dates_meta, x.exists_from_lo, x.exists_from_hi, x.exists_to_lo, x.exists_to_hi FROM ({}) x",
            resolved(Fact::Entity, "x.entity_id = :id")
        );
        let of = named_params! {":tl": timeline, ":id": id};
        Ok(self.conn.query_row(&sql, of, |r| {
            let (from, to) = ((r.get(1)?, r.get(2)?), (r.get(3)?, r.get(4)?));
            Ok(whole(&r.get::<_, String>(0)?, from, to))
        })?)
    }
}

/// What lies at the end of the path.
fn at<'d>(value: &'d Datum, path: &[String]) -> Option<&'d Datum> {
    match (path, value) {
        ([], value) => Some(value),
        ([key, rest @ ..], Datum::Entry(inner)) => at(inner.get(key)?, rest),
        _ => None,
    }
}

fn in_words(value: &Datum, sort: &Sort, path: &[String], calendar: &Counted) -> String {
    let found = path.iter().try_fold(sort, |sort, key| match sort {
        Sort::Entry(shape) => shape.names.get(key).map(|(_, sort)| sort),
        _ => None,
    });
    match (at(value, path), found) {
        (Some(value), Some(sort)) => words(value, sort, false, calendar),
        _ => String::new(),
    }
}
