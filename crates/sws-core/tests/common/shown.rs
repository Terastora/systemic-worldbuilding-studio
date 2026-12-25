//! Everything the app shows of a universe, for comparing it before and after an upgrade.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value, json};
use sws_core::{GraphQuery, SearchQuery, Universe, copy_entries, validate};

/// What differs between the versions of the app being compared: how the page learned where a date stands.
pub struct Seams {
    /// The ends of an entry's own dates that have a hint in the editor.
    pub unread: fn(&Universe, &Value) -> Vec<&'static str>,
    /// Year and day of one of a relationship's bounds, as the page draws it.
    pub place: fn(&Universe, &Value) -> Value,
}

/// Without the numbers a date is stored as: only its words are shown. (An end without words says so.)
fn words(value: &mut Value) {
    match value {
        Value::Object(o) => {
            for end in ["from", "to"] {
                if let Some(Value::Object(end)) = o.get_mut(end)
                    && end
                        .keys()
                        .any(|k| ["ticks", "entered", "calendar"].contains(&&**k))
                {
                    end.retain(|k, _| k == "entered");
                }
            }
            o.values_mut().for_each(words);
        }
        Value::Array(a) => a.iter_mut().for_each(words),
        _ => {}
    }
}

fn parsed(mut value: Value, keys: &[&str]) -> Value {
    for key in keys {
        if let Some(Value::String(text)) = value.get(key) {
            value[*key] = serde_json::from_str(text).unwrap();
        }
        words(&mut value[*key]);
    }
    value
}

fn related(u: &Universe, all: Vec<sws_core::Related>, seams: &Seams) -> Vec<Value> {
    let line = |r| {
        let mut r = parsed(json!(r), &["metadata"]);
        for bound in ["from_lo", "from_hi", "to_lo", "to_hi"] {
            let place = match &r[bound] {
                Value::Null => Value::Null,
                at => (seams.place)(u, at),
            };
            r[bound] = place;
        }
        r
    };
    all.into_iter().map(line).collect()
}

fn files(dir: &Path, all: &mut Map<String, Value>, start: &Path) {
    let mut found: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    found.sort();
    for path in found {
        if path.is_dir() {
            files(&path, all, start);
        } else if path.extension().is_some_and(|e| e == "md") {
            let name = path.strip_prefix(start).unwrap().display().to_string();
            all.insert(
                name.replace('\\', "/"),
                std::fs::read_to_string(&path).unwrap().into(),
            );
        }
    }
}

/// By place in the app, so that a difference says where it is.
pub fn shown(dir: &Path, seams: &Seams) -> BTreeMap<String, Value> {
    let u = Universe::open(dir).unwrap();
    let mut all = BTreeMap::new();
    let mut add = |place: String, value: Value| {
        assert!(all.insert(place.clone(), value).is_none(), "{place} twice");
    };
    let found = validate(dir).unwrap();
    assert_eq!(found.calculations_not_checked, 0);
    add("problems".into(), json!(found.entry_problems));
    add("damage".into(), json!(found.damage));
    let types = |timeline: &str| u.categories(timeline).unwrap();
    for t in u.timelines().unwrap() {
        let tl = t.id.as_str();
        for ty in types(tl) {
            let of = format!("{tl}/{}", ty.name);
            let entries = u.entries(tl, &ty.type_id).unwrap();
            let archived = u.archived_entries(tl, &ty.type_id).unwrap();
            add(format!("{of}/list"), json!([entries, archived]));
            let info = u.type_info(&ty.type_id).unwrap();
            for f in info.fields.iter().filter(|f| f.calculation.is_some()) {
                let c = u
                    .check_calculation(tl, &info.id, &info.fields, &f.id)
                    .unwrap();
                let own = |e: sws_core::Example| {
                    let own = e.calculated.into_iter().find(|c| c.key == f.key);
                    json!([e.name, own])
                };
                let examples: Vec<Value> = c.examples.into_iter().map(own).collect();
                let c = json!({"mistakes": c.mistakes, "reads": c.reads, "examples": examples});
                add(format!("{of}/calculation/{}", f.key), c);
            }
            for e in entries.iter().chain(&archived) {
                let at = format!("{of}/{} {}", e.name, &e.id[e.id.len() - 4..]);
                let entry = u.entry(tl, &e.id).unwrap().unwrap();
                for c in &entry.calculated {
                    let why = u.explain_calculation(tl, &e.id, &c.key).unwrap();
                    add(format!("{at}/why/{}", c.key), json!(why));
                }
                let raw = json!(entry);
                add(format!("{at}/hints"), json!((seams.unread)(&u, &raw)));
                add(
                    format!("{at}/page"),
                    parsed(raw, &["attributes", "dates_meta"]),
                );
                let ties = u.relationships(tl, &e.id).unwrap();
                add(format!("{at}/ties"), json!(related(&u, ties, seams)));
                let query = GraphQuery {
                    centre: e.id.clone(),
                    depth: 1,
                    kinds: None,
                    archived: true,
                    unsure: true,
                };
                add(
                    format!("{at}/graph"),
                    json!(u.neighbourhood(tl, &query).unwrap()),
                );
                let history = u.entry_history(tl, &e.id).unwrap();
                for r in &history {
                    let past = json!(u.past_entry(tl, &e.id, r.seq).unwrap());
                    add(
                        format!("{at}/then/{}", r.seq),
                        parsed(past, &["attributes", "dates_meta"]),
                    );
                }
                add(format!("{at}/history"), json!(history));
                let query = SearchQuery {
                    text: e.name.clone(),
                    ..Default::default()
                };
                add(format!("{at}/search"), json!(u.search(tl, &query).unwrap()));
            }
        }
        for k in u.relationship_types().unwrap() {
            let pairs = u.relationships_of_kind(tl, &k.id, 5).unwrap();
            add(format!("{tl}/kind/{}", k.name), json!(pairs));
        }
    }
    add("kinds".into(), json!(u.relationship_types().unwrap()));
    let copied = copy_entries(dir).unwrap();
    assert!(copied.skipped.is_empty(), "{copied:?}");
    let mut texts = Map::new();
    files(Path::new(&copied.path), &mut texts, Path::new(&copied.path));
    add("files".into(), texts.into());
    all
}
