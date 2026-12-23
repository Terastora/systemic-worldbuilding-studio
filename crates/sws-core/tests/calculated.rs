//! Calculated fields (#23): worked out on every page, stored nowhere, and checked wherever types change.

use std::path::Path;

use rusqlite::Connection;
use serde_json::{Value, json};
use sws_core::{Calculated, CoreError, EntryPatch, FieldDef, RelationshipType, Universe};
use sws_core::{copy_entries, export, import, validate};

struct World {
    u: Universe,
    dir: std::path::PathBuf,
    fief: String,
    person: String,
    /// Last, because Windows deletes no folder with an open database in it.
    _tmp: tempfile::TempDir,
}

fn f(key: &str, label: &str, kind: &str, more: Value) -> FieldDef {
    let mut field = json!({"id": format!("f-{key}"), "key": key, "label": label, "kind": kind});
    let more = more.as_object().cloned().unwrap_or_default();
    field.as_object_mut().unwrap().extend(more);
    serde_json::from_value(field).unwrap()
}
fn calc(key: &str, label: &str, expression: &str) -> FieldDef {
    let more = json!({"calculation": {"expression": expression}});
    f(key, label, "calculated", more)
}

/// Fiefs, and people with links to them and a dozen calculations.
fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("w");
    let u = Universe::create(&dir, "Vael").unwrap();
    let fief = u.create_type("Fief", None).unwrap().id;
    let person = u.create_type("Person", None).unwrap().id;
    let mut w = World {
        u,
        dir,
        fief,
        person,
        _tmp: tmp,
    };
    let fields = [
        f("income", "Income", "number", json!({})),
        f(
            "lord",
            "Lord",
            "reference",
            json!({"target_type": w.person}),
        ),
    ];
    w.apply(&w.fief.clone(), &fields).unwrap();
    let to_fief = json!({"target_type": w.fief});
    let options = json!({"options": [{"key": "low", "label": "Low born"}, {"key": "high", "label": "High born"}]});
    let mut fields = vec![
        f("sons", "Sons", "number", json!({})),
        f("rank", "Rank", "enum", options),
        f("home", "Home", "reference", to_fief.clone()),
        f("fiefs", "Fiefs", "reference_list", to_fief),
    ];
    fields.extend([
        calc("age", "Age", "years(entry._from, entry._to)"),
        calc("old", "Old", "entry.age >= 40.0"),
        calc(
            "known",
            "Known as",
            r#"entry._name + " of " + entry.home._name"#,
        ),
        calc("total", "Total", "sum(entry.fiefs.map(x, x.income))"),
        calc("share", "Share", "entry.total / entry.sons"),
        calc("many", "How many", "count(entry.fiefs)"),
        calc("birth", "Born", "entry._from"),
        calc("standing", "Standing", "entry.rank"),
        calc("noble", "Noble", r#"entry.rank == "high""#),
    ]);
    w.apply(&w.person.clone(), &fields).unwrap();
    w.sql(
        "INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 999999 * 86400)",
    );
    w
}

impl World {
    fn apply(&mut self, ty: &str, fields: &[FieldDef]) -> Result<(), CoreError> {
        let version = self.u.type_info(ty)?.schema_version;
        let fields = self.rekeyed(ty, fields)?;
        self.u.apply_type_change(ty, &fields, version).map(drop)
    }
    /// As the editor does it: each new key goes into the calculations by `with_new_key`, except those edited since.
    fn rekeyed(&self, ty: &str, fields: &[FieldDef]) -> Result<Vec<FieldDef>, CoreError> {
        let stored = self.u.type_info(ty)?.fields;
        let of = |id: &str| stored.iter().find(|o| o.id == id);
        let new = fields
            .iter()
            .filter(|f| of(&f.id).is_some_and(|o| o.key != f.key));
        let mut now = stored.clone();
        for (i, f) in new.clone().enumerate() {
            now = self.u.with_new_key(ty, &now, &f.id, &format!("tmp_{i}"))?;
        }
        now.retain(|n| fields.iter().any(|f| f.id == n.id));
        for f in new {
            now = self.u.with_new_key(ty, &now, &f.id, &f.key)?;
        }
        let one = |f: &FieldDef| {
            let mut f = f.clone();
            if of(&f.id).is_some_and(|o| o.calculation == f.calculation) {
                let now = now.iter().find(|n| n.id == f.id).unwrap();
                f.calculation.clone_from(&now.calculation);
            }
            f
        };
        Ok(fields.iter().map(one).collect())
    }
    /// Applies the type's fields as `edit` leaves them.
    fn change(&mut self, ty: &str, edit: impl Fn(&mut Vec<FieldDef>)) -> Result<(), CoreError> {
        let mut fields = self.u.type_info(ty)?.fields;
        edit(&mut fields);
        self.apply(ty, &fields)
    }
    fn db(&self) -> Connection {
        Connection::open(self.dir.join("universe.sqlite")).unwrap()
    }
    fn sql(&self, sql: &str) {
        self.db().execute_batch(sql).unwrap();
    }
    /// Every type as it is stored.
    fn types(&self) -> Vec<String> {
        let db = self.db();
        let mut all = db
            .prepare(
                "SELECT id || coalesce(parent_type_id, '-') || schema_version || schema_json
                 FROM entity_type ORDER BY id",
            )
            .unwrap();
        let rows = all.query_map([], |r| r.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }
    fn backups(&self) -> usize {
        std::fs::read_dir(self.dir.join("backups")).map_or(0, |d| d.count())
    }
    fn add(&self, ty: &str, name: &str, attributes: Value) -> String {
        let id = self.u.create_entry(ty, "canon", name).unwrap().id;
        self.set("canon", &id, attributes);
        id
    }
    fn set(&self, timeline: &str, id: &str, attributes: Value) {
        let patch = EntryPatch {
            attributes: Some(attributes.to_string()),
            ..Default::default()
        };
        self.u.update_entry(timeline, id, &patch).unwrap();
    }
    fn dates(&self, timeline: &str, id: &str, from: &str, to: &str) {
        let ends = [("from", from), ("to", to)].into_iter();
        let ends = ends
            .filter(|(_, text)| !text.is_empty())
            .map(|(end, text)| (end.to_string(), json!({"entered": text})));
        let patch = EntryPatch {
            dates_meta: Some(Value::Object(ends.collect()).to_string()),
            ..Default::default()
        };
        self.u.update_entry(timeline, id, &patch).unwrap();
    }
    fn page(&self, timeline: &str, id: &str) -> Vec<Calculated> {
        self.u.entry(timeline, id).unwrap().unwrap().calculated
    }
    fn told(&self, id: &str, key: &str) -> String {
        self.told_in("canon", id, key)
    }
    /// The result, what is needed, or why there is none.
    fn told_in(&self, timeline: &str, id: &str, key: &str) -> String {
        let all = self.page(timeline, id);
        let c = all.iter().find(|c| c.key == key).unwrap();
        match (&c.shown, &c.needs[..]) {
            (shown, []) if !shown.is_empty() => shown.clone(),
            (_, []) => format!("failed: {}", c.how),
            (_, needs) => format!("needs {}", needs.join(", ")),
        }
    }
    /// Refused with these words, and nothing at all is written.
    fn refuses(&mut self, why: &str, change: impl FnOnce(&mut Self) -> Result<(), CoreError>) {
        let before = (self.types(), self.backups());
        let error = change(self).unwrap_err();
        assert!(matches!(error, CoreError::InvalidType(_)), "{error:?}");
        assert!(error.to_string().contains(why), "{error}\nlacks: {why}");
        assert_eq!((self.types(), self.backups()), before);
    }
    fn calculation(&self, ty: &str, key: &str) -> String {
        let fields = self.u.type_info(ty).unwrap().fields;
        let field = fields.into_iter().find(|f| f.key == key).unwrap();
        field.calculation.unwrap().expression
    }
}

fn expression(fields: &mut [FieldDef], key: &str, text: &str) {
    let field = fields.iter_mut().find(|f| f.key == key).unwrap();
    field.calculation.as_mut().unwrap().expression = text.into();
}
fn rename(fields: &mut [FieldDef], from: &str, to: &str) {
    fields.iter_mut().find(|f| f.key == from).unwrap().key = to.into();
}

/// A person with two fiefs.
fn edda(w: &World) -> (String, String, String) {
    let salt = w.add(&w.fief, "Saltmarch", json!({"income": 100}));
    let fen = w.add(&w.fief, "Fen", json!({"income": 25.5}));
    let edda = w.add(
        &w.person,
        "Edda",
        json!({"sons": 2, "rank": "high", "home": salt, "fiefs": [salt, fen]}),
    );
    w.dates("canon", &edda, "year 100 day 5", "year 150 day 4");
    (edda, salt, fen)
}

#[test]
fn a_page_shows_what_the_calculations_come_to_now() {
    let w = world();
    let (edda, salt, fen) = edda(&w);
    let keys: Vec<String> = w.page("canon", &edda).into_iter().map(|c| c.key).collect();
    let all = [
        "age", "old", "known", "total", "share", "many", "birth", "standing", "noble",
    ];
    assert_eq!(keys, all, "in the order of the fields");
    let told = all.map(|key| w.told(&edda, key));
    assert_eq!(
        told,
        [
            "49",
            "Yes",
            "Edda of Saltmarch",
            "125.5",
            "62.75",
            "2",
            "year 100 day 5",
            "High born",
            "Yes"
        ]
    );

    // Nothing has to be saved for a change elsewhere to show.
    w.dates("canon", &edda, "year 100 day 5", "year 130");
    let age = w.page("canon", &edda).remove(0);
    assert_eq!((age.shown.as_str(), age.about), ("about 29", true));
    assert!(age.how.contains("only the year"), "{}", age.how);
    assert_eq!(
        w.told(&edda, "old"),
        "probably no",
        "what uses it is no surer"
    );
    w.set("canon", &fen, json!({"income": 26.759}));
    assert_eq!(w.told(&edda, "total"), "126.76");
    let name = Some("Saltmere".to_string());
    let patch = EntryPatch {
        name,
        ..Default::default()
    };
    w.u.update_entry("canon", &salt, &patch).unwrap();
    assert_eq!(w.told(&edda, "known"), "Edda of Saltmere");
}

#[test]
fn what_is_missing_is_named_even_behind_another_calculation() {
    let w = world();
    let edda = w.add(&w.person, "Edda", json!({"rank": ""}));
    let told = ["age", "old", "known", "total", "share", "many", "standing"];
    assert_eq!(
        told.map(|key| w.told(&edda, key)),
        [
            "needs From, To",
            "needs From, To",
            "needs Home",
            "needs Fiefs",
            "needs Fiefs, Sons",
            "0",
            "needs Rank"
        ]
    );
    let fen = w.add(&w.fief, "Fen", json!({}));
    w.set("canon", &edda, json!({"fiefs": [fen], "sons": 0}));
    assert_eq!(w.told(&edda, "total"), "needs Fiefs: Income");
    w.set("canon", &fen, json!({"income": 3}));
    assert!(
        w.told(&edda, "share").starts_with("failed: "),
        "{}",
        w.told(&edda, "share")
    );
}

#[test]
fn a_calculation_behind_one_that_failed_says_so() {
    let mut w = world();
    let person = w.person.clone();
    w.change(&person, |fields| {
        fields.push(calc("half", "Half", "entry.share / 2.0"))
    })
    .unwrap();
    let (edda, ..) = edda(&w);
    w.set("canon", &edda, json!({"fiefs": [], "sons": 0}));
    assert_eq!(w.told(&edda, "half"), "needs Fiefs");
    let fen = w.add(&w.fief, "Fen", json!({"income": 3}));
    w.set("canon", &edda, json!({"fiefs": [fen], "sons": 0}));
    assert_eq!(
        w.told(&edda, "half"),
        "failed: Share couldn't be worked out."
    );
}

/// Not in the entry, the history or the export, and one that is slipped in is dropped.
#[test]
fn results_are_stored_nowhere() {
    let w = world();
    let (edda, ..) = edda(&w);
    w.set("canon", &edda, json!({"sons": 1, "age": 7, "total": 98765}));
    let entry = w.u.entry("canon", &edda).unwrap().unwrap();
    assert_eq!(entry.attributes, r#"{"sons":1}"#);
    let history = w.u.entry_history("canon", &edda).unwrap();
    let past = w.u.past_entry("canon", &edda, history[0].seq).unwrap();
    assert_eq!(past.attributes, r#"{"sons":1}"#);
    let made = export(&w.dir, None, true).unwrap();
    let text = std::fs::read_to_string(Path::new(&made.path).join("universe.json")).unwrap();
    assert!(
        !text.contains("98765") && text.contains("years(entry._from"),
        "{text}"
    );
}

#[test]
fn every_timeline_works_with_its_own_versions() {
    let w = world();
    let (edda, salt, fen) = edda(&w);
    w.set("alt", &salt, json!({"income": 1}));
    w.dates("alt", &edda, "year 100", "year 101");
    assert_eq!(w.told_in("alt", &edda, "total"), "26.5");
    assert_eq!(w.told_in("alt", &edda, "age"), "about 1");
    assert_eq!(w.told(&edda, "total"), "125.5");
    assert_eq!(w.told(&edda, "age"), "49");
    // Taken away in the branch only.
    w.sql(&format!(
        "INSERT INTO entity_version(entity_id, timeline_id, name, tombstone) VALUES ('{fen}', 'alt', 'Fen', 1)"
    ));
    assert_eq!(w.told_in("alt", &edda, "total"), "1");
    assert_eq!(w.told_in("alt", &edda, "many"), "1");
    assert_eq!(w.told(&edda, "many"), "2");
}

#[test]
fn links_to_archived_entries_and_those_of_another_type_do_not_count() {
    let w = world();
    let (edda, salt, fen) = edda(&w);
    w.u.archive_entry(&fen).unwrap();
    assert_eq!(
        (w.told(&edda, "total"), w.told(&edda, "many")),
        ("100".into(), "1".into())
    );
    w.u.restore_entry(&fen).unwrap();
    assert_eq!(w.told(&edda, "many"), "2");
    w.u.archive_entry(&salt).unwrap();
    assert_eq!(w.told(&edda, "known"), "needs Home");
    // An import could hold this.
    w.sql(&format!(
        "UPDATE entity_version SET attributes = '{{\"home\": \"{edda}\", \"fiefs\": [\"{edda}\", \"gone\", 4]}}'
         WHERE entity_id = '{edda}'"
    ));
    assert_eq!(
        (w.told(&edda, "known"), w.told(&edda, "many")),
        ("needs Home".into(), "0".into())
    );
}

#[test]
fn a_child_type_has_its_parents_calculations_and_links_reach_it() {
    let mut w = world();
    let noble = w.u.create_type("Noble", Some(&w.person)).unwrap().id;
    let port = w.u.create_type("Port", Some(&w.fief)).unwrap().id;
    let fields = [
        f("debts", "Debts", "number", json!({})),
        calc("left", "Left over", "entry.total - entry.debts"),
    ];
    w.apply(&noble, &fields).unwrap();
    let fief = w.fief.clone();
    w.refuses("Left over (Noble) would no longer work", |w| {
        w.u.set_type_parent(&noble, None)
    });
    w.refuses("Left over (Noble) would no longer work", |w| {
        w.u.set_type_parent(&noble, Some(&fief))
    });

    let quay = w.add(&port, "Quay", json!({"income": 9}));
    let ida = w.add(&noble, "Ida", json!({"fiefs": [quay], "debts": 4}));
    assert_eq!(
        (w.told(&ida, "total"), w.told(&ida, "left")),
        ("9".into(), "5".into())
    );

    // The parent must keep what the child's calculation uses.
    let person = w.person.clone();
    w.refuses(
        "Total can't be removed: Left over (Noble) is worked out from it",
        |w| {
            w.change(&person, |fields| {
                fields.retain(|f| f.key != "total" && f.key != "share")
            })
        },
    );
    w.change(&person, |fields| rename(fields, "total", "sum_of_all"))
        .unwrap();
    assert_eq!(
        w.calculation(&noble, "left"),
        "entry.sum_of_all - entry.debts"
    );
    assert_eq!(w.told(&ida, "left"), "5");
}

#[test]
fn a_change_that_breaks_a_calculation_is_refused_and_writes_nothing() {
    let mut w = world();
    let (person, fief) = (w.person.clone(), w.fief.clone());
    w.refuses(
        "Income can't be removed: Total (Person) is worked out from it. Change that calculation first, or remove both",
        |w| w.change(&fief, |fields| fields.retain(|f| f.key != "income")),
    );
    w.refuses("Sons can't be removed: Share (Person)", |w| {
        w.change(&person, |fields| fields.retain(|f| f.key != "sons"))
    });
    w.refuses("Home can't be removed: Known as (Person)", |w| {
        w.change(&person, |fields| fields.retain(|f| f.key != "home"))
    });
    // Another sort of field, another target, options that are gone.
    w.refuses("would no longer work", |w| {
        w.change(&fief, |fields| {
            fields[0] = f("income", "Income", "text", json!({}))
        })
    });
    w.refuses("would no longer work", |w| {
        w.change(&person, |fields| {
            let fiefs = fields.iter_mut().find(|f| f.key == "fiefs").unwrap();
            fiefs.target_type = Some(person.clone());
        })
    });
    w.refuses("Noble (Person) would no longer work", |w| {
        w.change(&person, |fields| {
            let rank = fields.iter_mut().find(|f| f.key == "rank").unwrap();
            rank.options.remove(1);
        })
    });
    // New or edited ones that are wrong, and without a calculation.
    let more = |field: FieldDef| move |fields: &mut Vec<FieldDef>| fields.push(field.clone());
    w.refuses("Wrong: ", |w| {
        w.change(&person, more(calc("wrong", "Wrong", "entry.nothing")))
    });
    w.refuses("Wrong: ", |w| {
        w.change(&person, more(calc("wrong", "Wrong", "entry.fiefs")))
    });
    w.refuses("Wrong: there is no calculation yet", |w| {
        w.change(&person, more(f("wrong", "Wrong", "calculated", json!({}))))
    });
    w.refuses("Old: ", |w| {
        w.change(&person, |fields| expression(fields, "old", "entry.age >="))
    });
    // The preview refuses the same.
    w.refuses("Income can't be removed", |w| {
        let info = w.u.type_info(&fief)?;
        w.u.preview_type_change(&fief, &info.fields[1..], info.schema_version)
            .map(drop)
    });
    // Both together may go.
    w.change(&person, |fields| {
        fields.retain(|f| f.key != "sons" && f.key != "share")
    })
    .unwrap();
}

#[test]
fn a_type_that_calculations_need_is_not_deleted() {
    let mut w = world();
    let fief = w.fief.clone();
    let before = w.types();
    assert!(w.u.delete_type(&fief).is_err());
    assert_eq!(w.types(), before);
    let lone = w.u.create_type("Lone", None).unwrap().id;
    w.apply(&lone, &[calc("n", "N", "1.0 + 1.0")]).unwrap();
    w.u.delete_type(&lone).unwrap();
}

#[test]
fn circles_are_refused_with_the_way_round() {
    let mut w = world();
    let person = w.person.clone();
    w.refuses("This goes round in a circle: ", |w| {
        w.change(&person, |fields| {
            expression(fields, "total", "entry.share * 2.0")
        })
    });
    w.refuses(
        "goes round in a circle: Old needs Old. Take one of them out",
        |w| w.change(&person, |fields| expression(fields, "old", "!entry.old")),
    );
    // The order of the fields is the author's own.
    let edda = edda(&w).0;
    w.change(&person, |fields| fields.reverse()).unwrap();
    assert_eq!(w.told(&edda, "share"), "62.75");
}

#[test]
fn a_new_key_goes_into_every_calculation_that_uses_it() {
    let mut w = world();
    let (person, fief) = (w.person.clone(), w.fief.clone());
    let chosen = json!({"calculation": {
        "expression": "sum(entry.fiefs.map(x, x.income))",
        "chosen": {"recipe": "sum", "blanks": ["entry.fiefs", "entry.sons", "income", "entry.fiefs.filter(x, x.income > 1)"]}
    }});
    w.change(&person, |fields| {
        fields.push(f("again", "Again", "calculated", chosen.clone()));
    })
    .unwrap();
    let (edda, ..) = edda(&w);
    let shown = |w: &World| -> Vec<String> {
        w.page("canon", &edda)
            .into_iter()
            .map(|c| c.shown)
            .collect()
    };
    let before = shown(&w);

    let info = w.u.type_info(&fief).unwrap();
    let mut fields = info.fields.clone();
    rename(&mut fields, "income", "yearly");
    let stored = w.types();
    let plan =
        w.u.preview_type_change(&fief, &fields, info.schema_version)
            .unwrap();
    let plan = format!("{plan:?}");
    assert!(
        plan.contains("Update the calculation 'Total' (Person), which uses it"),
        "{plan}"
    );
    assert_eq!(w.types(), stored, "a preview writes nothing");
    w.apply(&fief, &fields).unwrap();
    assert_eq!(
        w.calculation(&person, "total"),
        "sum(entry.fiefs.map(x, x.yearly))"
    );
    assert_eq!(shown(&w), before);

    // Two keys that change places, and one of a list.
    w.change(&person, |fields| {
        rename(fields, "fiefs", "tmp");
        rename(fields, "sons", "fiefs");
        rename(fields, "tmp", "sons");
    })
    .unwrap();
    assert_eq!(
        w.calculation(&person, "total"),
        "sum(entry.sons.map(x, x.yearly))"
    );
    assert_eq!(w.calculation(&person, "share"), "entry.total / entry.fiefs");
    assert_eq!(shown(&w), before);
    let fields = w.u.type_info(&person).unwrap().fields;
    let again = fields.iter().find(|f| f.key == "again").unwrap();
    let chosen = again.calculation.as_ref().unwrap().chosen.as_ref().unwrap();
    assert_eq!(
        chosen.blanks,
        [
            "entry.sons",
            "entry.fiefs",
            "income",
            "entry.sons.filter(x, x.yearly > 1)"
        ]
    );
}

/// While nothing is saved: by position, so not in quotes, and through links to the same type.
#[test]
fn a_new_key_goes_into_calculations_that_are_not_saved() {
    let mut w = world();
    let person = w.person.clone();
    let link = |kind: &str, key: &str| f(key, key, kind, json!({"target_type": person}));
    let (father, kin) = (link("reference", "father"), link("reference_list", "kin"));
    w.change(&person, |fields| {
        fields.extend([father.clone(), kin.clone()])
    })
    .unwrap();
    let stored = w.types();
    let mut fields = w.u.type_info(&person).unwrap().fields;
    fields.push(f("sons_2", "Others", "number", json!({})));
    let text = r#"entry.sons + entry.sons_2 + entry.father.sons + sum(entry.kin.map(x, x.sons)) > 1 ? "entry.sons" : "x.sons""#;
    fields.push(calc("new", "New", text));
    let mut unfinished = calc("open", "", "");
    let blanks = ["entry.sons", "+", ""].map(String::from).to_vec();
    unfinished.calculation.as_mut().unwrap().chosen = Some(sws_core::Chosen {
        recipe: "reckon".into(),
        blanks,
    });
    fields.push(unfinished);
    fields.push(calc("wrong", "Wrong", "entry.sons +"));
    let of = |fields: &[FieldDef], key: &str| {
        let field = fields.iter().find(|f| f.key == key).unwrap();
        field.calculation.clone().unwrap()
    };
    let new =
        w.u.with_new_key(&person, &fields, "f-sons", "heirs")
            .unwrap();
    assert_eq!(
        of(&new, "new").expression,
        r#"entry.heirs + entry.sons_2 + entry.father.heirs + sum(entry.kin.map(x, x.heirs)) > 1 ? "entry.sons" : "x.sons""#
    );
    assert_eq!(
        of(&new, "share").expression,
        "entry.total / entry.heirs",
        "a saved one too"
    );
    let open = of(&new, "open");
    assert_eq!(
        (open.expression.as_str(), &open.chosen.unwrap().blanks[0]),
        ("", &"entry.heirs".to_string())
    );
    assert_eq!(
        of(&new, "wrong").expression,
        "entry.sons +",
        "the mistake stays to be seen"
    );
    // Back again, and nothing is left of it.
    assert_eq!(
        w.u.with_new_key(&person, &new, "f-sons", "sons").unwrap(),
        fields
    );

    for (key, why) in [
        ("sons (o", "isn't a valid key"),
        ("", "isn't a valid key"),
        ("sons_2", "already used"),
        ("rank", "already used"),
    ] {
        let error =
            w.u.with_new_key(&person, &fields, "f-sons", key)
                .unwrap_err();
        assert!(error.to_string().contains(why), "{error}");
    }
    assert_eq!(w.types(), stored);
}

/// `b` becomes `c`, `a` becomes `b`, and then the author writes `entry.b`: the same text as before, another field.
#[test]
fn the_text_is_taken_as_written_even_if_it_is_the_old_one() {
    let mut w = world();
    let lone = w.u.create_type("Lone", None).unwrap().id;
    let number = |key: &str| f(key, key, "number", json!({}));
    w.apply(
        &lone,
        &[number("a"), number("b"), calc("n", "N", "entry.b + 1")],
    )
    .unwrap();
    let id = w.add(&lone, "One", json!({"a": 1, "b": 2}));
    let info = w.u.type_info(&lone).unwrap();
    let fields = w.u.with_new_key(&lone, &info.fields, "f-b", "c").unwrap();
    let mut fields = w.u.with_new_key(&lone, &fields, "f-a", "b").unwrap();
    let told = |w: &World, fields: &[FieldDef]| -> Vec<String> {
        let ops = w.u.preview_type_change(&lone, fields, info.schema_version);
        ops.unwrap().into_iter().map(|op| op.description).collect()
    };
    assert_eq!(
        told(&w, &fields),
        [
            "Rename key 'a' to 'b'",
            "Rename key 'b' to 'c'",
            "Update the calculation 'N', which uses it"
        ]
    );
    expression(&mut fields, "n", "entry.b + 1");
    assert_eq!(told(&w, &fields).len(), 2);
    w.u.apply_type_change(&lone, &fields, info.schema_version)
        .unwrap();
    assert_eq!(w.told(&id, "n"), "2");
}

/// The author edits a calculation and a key in one go: the text already has the new key.
#[test]
fn an_edited_calculation_is_taken_with_the_new_keys() {
    let mut w = world();
    let person = w.person.clone();
    w.change(&person, |fields| {
        rename(fields, "sons", "heirs");
        expression(fields, "share", "entry.total / entry.heirs / 2.0");
    })
    .unwrap();
    assert_eq!(
        w.calculation(&person, "share"),
        "entry.total / entry.heirs / 2.0"
    );
}

#[test]
fn a_new_key_does_not_hide_what_else_changed() {
    let w = world();
    let info = w.u.type_info(&w.person).unwrap();
    let ops = |fields: &[FieldDef]| -> Vec<String> {
        let ops =
            w.u.preview_type_change(&w.person, fields, info.schema_version);
        ops.unwrap().into_iter().map(|o| o.description).collect()
    };
    let mut fields = info.fields.clone();
    let at = fields.iter().position(|f| f.key == "share").unwrap();
    fields[at].key = "part".into();
    let renamed = "Rename key 'share' to 'part'";
    assert_eq!(ops(&fields), [renamed]);
    let more = format!("Change settings of '{}'", fields[at].label);
    expression(&mut fields, "part", "1.0");
    assert_eq!(ops(&fields), [renamed.to_string(), more]);
}

#[test]
fn a_field_keeps_only_what_its_kind_has() {
    let mut w = world();
    let person = w.person.clone();
    let more = json!({"required": true, "indexed": true, "min": 1.0, "calculation": {"expression": "1.0"}});
    w.change(&person, |fields| {
        fields.push(f("one", "One", "calculated", more.clone()))
    })
    .unwrap();
    let stray = json!({"calculation": {"expression": "nonsense("}});
    w.change(&person, |fields| {
        fields.push(f("word", "Word", "text", stray.clone()))
    })
    .unwrap();
    let fields = w.u.type_info(&person).unwrap().fields;
    let one = fields.iter().find(|f| f.key == "one").unwrap();
    assert_eq!((one.required, one.indexed, one.min), (false, false, None));
    let word = fields.iter().find(|f| f.key == "word").unwrap();
    assert_eq!(word.calculation, None);
    // Values that no field has any more would be hidden under it.
    let id = w.add(&person, "Ida", json!({}));
    w.sql(&format!(
        "UPDATE entity_version SET attributes = '{{\"left\": 3}}' WHERE entity_id = '{id}'"
    ));
    w.refuses("already have values under the key 'left'", |w| {
        w.change(&person, |fields| fields.push(calc("left", "Left", "1.0")))
    });
}

#[test]
fn a_type_has_at_most_fifty() {
    let mut w = world();
    let many = |n: usize| -> Vec<FieldDef> {
        let one = |i| calc(&format!("c{i}"), &format!("C{i}"), "1.0");
        (0..n).map(one).collect()
    };
    let lone = w.u.create_type("Lone", None).unwrap().id;
    w.apply(&lone, &many(50)).unwrap();
    w.refuses("C50: A type can have at most 50 calculated fields", |w| {
        w.apply(&lone, &many(51))
    });
}

#[test]
fn a_relationship_kind_has_none() {
    let w = world();
    let mut kind = RelationshipType {
        name: "Parentage".into(),
        forward_label: "parent of".into(),
        inverse_label: "child of".into(),
        directed: true,
        ..Default::default()
    };
    kind.fields.push(calc("n", "N", "1.0"));
    let error = w.u.save_relationship_type(&kind).unwrap_err();
    assert!(
        error.to_string().contains("can't have calculated fields"),
        "{error}"
    );
}

/// An import can hold a calculation this version can't read. Its page opens, `validate` names it once, and it
/// stands in the way of nothing else.
#[test]
fn a_broken_calculation_from_an_import_blocks_nothing_else() {
    let w = world();
    let noble = w.u.create_type("Noble", Some(&w.person)).unwrap().id;
    let (edda, ..) = edda(&w);
    let ida = w.add(&noble, "Ida", json!({"sons": 1}));
    w.sql(
        "UPDATE entity_type SET schema_json = replace(schema_json, 'entry.total / entry.sons', 'entry.gone(')",
    );
    let made = export(&w.dir, None, true).unwrap();
    let into = w.dir.parent().unwrap().join("into");
    let info = import(Path::new(&made.path), &into).unwrap();
    let found = validate(Path::new(&info.path)).unwrap();
    let [damage] = &found.damage[..] else {
        panic!("{:?}", found.damage)
    };
    assert!(
        damage.starts_with("type Person: the calculation Share can't be read: "),
        "{damage}"
    );
    assert_eq!(found.entry_problems, []);

    let mut w = World {
        u: Universe::open(Path::new(&info.path)).unwrap(),
        dir: info.path.into(),
        ..w
    };
    for id in [&edda, &ida] {
        let share = w.told(id, "share");
        assert!(
            share.starts_with("failed: This calculation can't be read: "),
            "{share}"
        );
    }
    assert_eq!(w.told(&edda, "total"), "125.5");
    let person = w.person.clone();
    w.change(&person, |fields| {
        fields.push(f("note", "Note", "text", json!({})))
    })
    .unwrap();
    w.change(&person, |fields| rename(fields, "rank", "status"))
        .unwrap();
    assert_eq!(w.told(&edda, "standing"), "High born");
    w.change(&person, |fields| expression(fields, "share", "entry.total"))
        .unwrap();
    assert_eq!(w.told(&edda, "share"), "125.5");
}

#[test]
fn a_page_with_a_damaged_type_still_opens() {
    let w = world();
    let (edda, salt, _) = edda(&w);
    w.sql(&format!(
        "UPDATE entity_type SET schema_json = '{{\"fields\": 3}}' WHERE id = '{}'",
        w.fief
    ));
    assert_eq!(w.page("canon", &salt), []);
    assert_eq!(w.told(&edda, "many"), "2");
    w.sql("UPDATE entity_type SET schema_json = '{\"fields\": 3}'");
    assert_eq!(w.page("canon", &edda), []);
}

#[test]
fn years_of_any_length_and_before_year_0() {
    for days in [1, 360, 400] {
        let w = world();
        w.u.set_calendar_year_days(days).unwrap();
        let ida = w.add(&w.person, "Ida", json!({}));
        w.dates("canon", &ida, "year -3 day 1", "year 2 day 1");
        assert_eq!(w.told(&ida, "age"), "5", "{days}");
        assert_eq!(w.told(&ida, "birth"), "year -3 day 1", "{days}");
        w.dates("canon", &ida, "year -3", "");
        assert_eq!(w.told(&ida, "birth"), "year -3", "{days}");
    }
}

#[test]
fn more_linked_entries_than_can_be_read_are_refused_alone() {
    let w = world();
    let (edda, salt, _) = edda(&w);
    let many: Vec<String> = (0..1001).map(|i| format!("no{i}")).collect();
    w.set("canon", &edda, json!({"home": salt, "fiefs": many}));
    assert!(
        w.told(&edda, "total")
            .contains("more than 1000 linked entries"),
        "{}",
        w.told(&edda, "total")
    );
    assert_eq!(w.told(&edda, "known"), "Edda of Saltmarch");
}

#[test]
fn the_files_have_them_under_a_heading_of_their_own() {
    let w = world();
    edda(&w);
    copy_entries(&w.dir).unwrap();
    let text = std::fs::read_to_string(w.dir.join("Entries/Edda.md")).unwrap();
    let head = text.split("---").nth(1).unwrap();
    let (fields, worked_out) = head.split_once("worked_out:\n").unwrap();
    assert!(
        fields.contains("fields:\n") && !fields.contains("Age"),
        "{head}"
    );
    for line in [
        r#""Age": "49""#,
        r#""Known as": "Edda of Saltmarch""#,
        r#""Standing": "High born""#,
    ] {
        assert!(worked_out.contains(line), "{head}");
    }
    // What has no result is left out, like an empty field.
    w.add(&w.person, "Ida", json!({}));
    copy_entries(&w.dir).unwrap();
    let text = std::fs::read_to_string(w.dir.join("Entries/Ida.md")).unwrap();
    assert!(!text.contains("Age") && text.contains("How many"), "{text}");
}

#[test]
fn validate_finds_entries_a_calculation_fails_for() {
    let w = world();
    let (edda, ..) = edda(&w);
    assert_eq!(validate(&w.dir).unwrap().entry_problems, []);
    // Only the branch divides by nothing.
    w.set("alt", &edda, json!({"sons": 0, "fiefs": []}));
    assert_eq!(
        validate(&w.dir).unwrap().entry_problems,
        [],
        "not filled in is no problem"
    );
    let fen = w.add(&w.fief, "Fell", json!({"income": 1}));
    w.set("alt", &edda, json!({"sons": 0, "fiefs": [fen]}));
    let found = validate(&w.dir).unwrap();
    let [p] = &found.entry_problems[..] else {
        panic!("{:?}", found.entry_problems)
    };
    assert_eq!((p.name.as_str(), p.timeline.as_str()), ("Edda", "alt"));
    assert!(p.problem.starts_with("Share: "), "{}", p.problem);
    assert!(found.damage.is_empty());
    assert_eq!(found.calculations_not_checked, 0);
    let (_, all, left) = w.u.calculation_problems(std::time::Instant::now()).unwrap();
    assert_eq!(
        (all, left),
        (2, 2),
        "without time it says how many are left"
    );
}

#[test]
fn the_calculations_are_in_a_template_and_an_export() {
    let w = world();
    let (edda, ..) = edda(&w);
    let made = export(&w.dir, None, false).unwrap();
    let into = w.dir.parent().unwrap().join("into");
    let info = import(Path::new(&made.path), &into).unwrap();
    let back = Universe::open(Path::new(&info.path)).unwrap();
    assert_eq!(
        back.entry("canon", &edda).unwrap().unwrap().calculated,
        w.page("canon", &edda)
    );
    assert_eq!(
        back.type_info(&w.person).unwrap(),
        w.u.type_info(&w.person).unwrap()
    );
    let new = Universe::create_in_from(&into, "New", &w.dir).unwrap();
    let ida = new.create_entry(&w.person, "canon", "Ida").unwrap();
    assert_eq!(ida.calculated[5].shown, "0", "{:?}", ida.calculated);
}

/// Another field under the same key is not the one the calculation was made for.
#[test]
fn a_removed_field_isnt_silently_replaced_under_its_key() {
    let mut w = world();
    let (person, fief) = (w.person.clone(), w.fief.clone());
    w.change(&person, |fields| {
        fields.push(f("wives", "Wives", "number", json!({})))
    })
    .unwrap();
    let mut other = f("sons", "Sons", "number", json!({}));
    other.id = "another".into();
    w.refuses("Sons can't be removed: Share (Person)", |w| {
        w.change(&person, |fields| {
            fields.retain(|f| f.key != "sons");
            rename(fields, "wives", "sons");
        })
    });
    w.refuses("Sons can't be removed: Share (Person)", |w| {
        w.change(&person, |fields| {
            fields.retain(|f| f.key != "sons");
            fields.push(other.clone());
        })
    });
    let mut other = f("income", "Rent", "number", json!({}));
    other.id = "another".into();
    w.refuses("Income can't be removed: Total (Person)", |w| {
        w.change(&fief, |fields| fields[0] = other.clone())
    });
    // A calculation written in the same go is meant as it stands.
    w.change(&person, |fields| {
        fields.retain(|f| f.key != "sons");
        rename(fields, "wives", "sons");
        expression(fields, "share", "entry.total * entry.sons");
    })
    .unwrap();
}

/// From an import or a changed database: the page can't show it, but it is neither lost nor in the way.
#[test]
fn a_value_under_a_calculated_field_is_named_and_kept() {
    let mut w = world();
    let (edda, ..) = edda(&w);
    let person = w.person.clone();
    w.sql("UPDATE entity_version SET attributes = json_set(attributes, '$.many', 7, '$.noble', NULL) WHERE name = 'Edda'");
    let problems = |w: &World| -> Vec<String> {
        let found = validate(&w.dir).unwrap().entry_problems;
        found.into_iter().map(|p| p.problem).collect()
    };
    let named = "How many is worked out, but a value is stored under it too, which isn't shown: 7";
    assert_eq!(problems(&w), [named]);
    w.set("canon", &edda, json!({"sons": 3}));
    assert_eq!(problems(&w), [named], "saving loses nothing");
    w.change(&person, |fields| {
        fields.iter_mut().find(|f| f.key == "many").unwrap().kind = sws_core::FieldKind::Number;
    })
    .unwrap();
    assert_eq!(problems(&w), [] as [String; 0]);
    let entry = w.u.entry("canon", &edda).unwrap().unwrap();
    let values: Value = serde_json::from_str(&entry.attributes).unwrap();
    assert_eq!(values["many"], 7);
}

/// Dates keep their words and bounds, new words aren't understood, and calculations count years of 365 days.
#[test]
fn a_damaged_calendar_stops_nothing() {
    let w = world();
    let (edda, ..) = edda(&w);
    let page = w.u.entry("canon", &edda).unwrap();
    for definition in ["{}", "3", r#"{"count": {"days": 0}}"#] {
        w.sql(&format!("UPDATE calendar SET definition = '{definition}'"));
        assert_eq!(w.u.calendar_year_days().unwrap(), 365);
        assert_eq!(w.u.entry("canon", &edda).unwrap(), page);
        validate(&w.dir).unwrap();
        copy_entries(&w.dir).unwrap();
        let made = export(&w.dir, None, false).unwrap();
        let into = w.dir.parent().unwrap().join("into");
        let made = import(Path::new(&made.path), &into).unwrap();
        let copy = Universe::open(Path::new(&made.path)).unwrap();
        assert_eq!(
            copy.entry("canon", &edda).unwrap().unwrap().calculated,
            page.as_ref().unwrap().calculated
        );
    }
    w.dates("canon", &edda, "year 9", "");
    let now = w.u.entry("canon", &edda).unwrap().unwrap();
    assert_eq!(now.dates_unread, ["from"]);
    assert!(now.dates_meta.contains("year 9"));
}

#[test]
fn a_new_key_names_the_calculations_it_cant_be_put_into() {
    let w = world();
    let (person, fief) = (w.person.clone(), w.fief.clone());
    w.sql(
        "UPDATE entity_type SET schema_json = replace(replace(schema_json, 'entry.total / entry.sons', 'entry.gone + entry.sons'),
           'sum(entry.fiefs.map(x, x.income))', 'sum(entry.fiefs.map(x, x.income)')",
    );
    let told = |ty: &str, from: &str| {
        let info = w.u.type_info(ty).unwrap();
        let mut fields = info.fields.clone();
        rename(&mut fields, from, "other");
        let fields = w.rekeyed(ty, &fields).unwrap();
        let ops = w.u.preview_type_change(ty, &fields, info.schema_version);
        let ops = ops.unwrap().into_iter().map(|op| op.description);
        ops.filter(|d| d.contains("can't be read"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        told(&person, "sons"),
        ["The calculation 'Share' can't be read, so it keeps the old key 'sons'"]
    );
    assert_eq!(
        told(&fief, "income"),
        ["The calculation 'Total' (Person) can't be read, so it keeps the old key 'income'"]
    );
    assert_eq!(told(&person, "rank"), [] as [String; 0]);
}

#[test]
fn an_empty_text_is_a_result_even_if_a_date_is_unsure() {
    let mut w = world();
    let (edda, ..) = edda(&w);
    let person = w.person.clone();
    w.dates("canon", &edda, "year 100", "year 150 day 4");
    w.change(&person, |fields| {
        expression(fields, "known", r#"entry.age > 200.0 ? "old" : """#)
    })
    .unwrap();
    let page = w.page("canon", &edda);
    let known = page.iter().find(|c| c.key == "known").unwrap();
    assert_eq!((known.shown.as_str(), known.how.as_str()), ("", ""));
    assert_eq!(validate(&w.dir).unwrap().entry_problems, []);
}

#[test]
fn a_key_that_makes_a_calculation_too_long_names_its_type() {
    let mut w = world();
    let (person, fief) = (w.person.clone(), w.fief.clone());
    let long = ["count(entry.fiefs.filter(x, x.income > 1.0))"; 10].join(" + ");
    w.change(&person, |fields| expression(fields, "total", &long))
        .unwrap();
    w.refuses("Total (Person) with the new key: ", |w| {
        w.change(&fief, |fields| {
            rename(fields, "income", "what_the_place_brings_in_every_year")
        })
    });
}

/// With no time left, a file keeps the line it has: otherwise it would come and go with the speed of the computer.
#[test]
fn files_keep_their_line_when_there_is_no_time() {
    let w = world();
    let (edda, salt, _) = edda(&w);
    copy_entries(&w.dir).unwrap();
    let file = w.dir.join("Entries/Edda.md");
    let first = std::fs::read_to_string(&file).unwrap();
    let no_time = || sws_core::copy_entries_within(&w.dir, std::time::Duration::ZERO).unwrap();
    no_time();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), first);
    // Everything else in the file is still brought up to date.
    w.set("canon", &salt, json!({"income": 1000}));
    w.set("canon", &edda, json!({"rank": "low"}));
    no_time();
    let second = std::fs::read_to_string(&file).unwrap();
    assert!(second.contains(r#""Rank": "Low born""#), "{second}");
    assert!(second.contains(r#""Total": "125.5""#), "{second}");
    copy_entries(&w.dir).unwrap();
    let third = std::fs::read_to_string(&file).unwrap();
    assert!(!third.contains("125.5"), "{third}");
}

#[test]
fn a_restore_says_which_text_is_worked_out_now() {
    let mut w = world();
    let person = w.person.clone();
    w.change(&person, |fields| {
        fields.push(f("nick", "Nickname", "text", json!({})))
    })
    .unwrap();
    let id = w.add(&person, "Ida", json!({"nick": "Bear"}));
    let seq = w.db();
    let seq: i64 = seq
        .query_row("SELECT max(seq) FROM revision", [], |r| r.get(0))
        .unwrap();
    w.set("canon", &id, json!({}));
    w.change(&person, |fields| {
        let nick = fields.last_mut().unwrap();
        *nick = FieldDef {
            id: nick.id.clone(),
            ..calc("nick", "Nickname", "entry._name")
        };
    })
    .unwrap();
    let past = w.u.past_entry("canon", &id, seq).unwrap();
    assert_eq!(past.worked_out_now, ["Nickname"]);
    let saved = w.u.restore_revision("canon", &id, seq, false).unwrap();
    assert_eq!(saved.worked_out_now, ["Nickname"]);
    let now = w.u.restore_revision("canon", &id, seq, false).unwrap();
    assert_eq!(now.worked_out_now, ["Nickname"], "however often");
}

fn sentence(reads: &[sws_core::Phrase]) -> String {
    reads.iter().map(|p| p.text.as_str()).collect()
}

/// While a calculation is being made: nothing is saved yet, and nothing is written.
#[test]
fn a_calculation_is_tried_before_it_is_saved() {
    let mut w = world();
    let noble = w.u.create_type("Noble", Some(&w.person)).unwrap().id;
    let (edda, ..) = edda(&w);
    for n in 1..=6 {
        let id = w.add(&noble, &format!("N{n}"), json!({"sons": n}));
        w.dates("canon", &id, "year 1", &format!("year {n}0"));
    }
    w.add(&w.person, "Zoe", json!({"sons": 1}));
    let mut of_fief = w.u.type_info(&w.fief).unwrap().fields;
    let elder = json!({"options": [{"key": "elder", "label": "Elder"}]});
    of_fief.push(f("taxed", "Taxed", "boolean", json!({})));
    of_fief.push(f("rank", "Rank", "enum", elder));
    w.apply(&w.fief.clone(), &of_fief).unwrap();
    let stored = w.types();
    let mut fields = w.u.type_info(&w.person).unwrap().fields;
    rename(&mut fields, "sons", "heirs");
    fields.push(calc("new", "New", "entry.age + entry.heirs"));
    let check = |fields: &[FieldDef], id: &str| {
        w.u.check_calculation("canon", &w.person, fields, id)
            .unwrap()
    };
    let found = check(&fields, "f-new");
    assert_eq!(found.mistakes, []);
    assert_eq!(sentence(&found.reads), "Age plus Sons.");
    let told: Vec<(&str, &str)> = found
        .examples
        .iter()
        .map(|e| {
            let c = e.calculated.iter().find(|c| c.key == "new").unwrap();
            let shown = match c.shown.is_empty() {
                true => c.needs[0].as_str(),
                false => c.shown.as_str(),
            };
            (e.name.as_str(), shown)
        })
        .collect();
    assert_eq!(
        told,
        [
            ("Edda", "51"),
            ("N1", "about 10"),
            ("N2", "about 21"),
            ("N3", "about 32"),
            ("Zoe", "From")
        ],
        "one that lacks something is among them"
    );
    assert_eq!(found.examples[0].id, edda);

    let offers: Vec<(&str, &str, &str)> = found
        .offers
        .iter()
        .map(|o| (o.text.as_str(), o.label.as_str(), o.sort))
        .collect();
    assert_eq!(
        offers[..8],
        [
            ("entry._name", "Name", "text"),
            ("entry._from", "From", "date"),
            ("entry._to", "To", "date"),
            ("entry.heirs", "Sons", "number"),
            ("entry.rank", "Rank", "choice"),
            ("entry.home", "Home", "entry"),
            ("entry.fiefs", "Fiefs", "list"),
            ("entry.age", "Age", "number"),
        ]
    );
    let within = |i: usize| -> Vec<&str> {
        let within = found.offers[i].within.iter();
        within.map(|o| o.text.as_str()).collect()
    };
    assert_eq!(
        within(6),
        ["._name", "._from", "._to", ".income", ".taxed", ".rank"]
    );
    assert_eq!(found.offers[4].options[1].label, "High born");
    let offered = |id: &str, key: &str| {
        let text = format!("entry.{key}");
        check(&fields, id).offers.iter().any(|o| o.text == text)
    };
    assert!(offered("f-share", "age") && !offered("f-share", "share"));
    assert!(
        !offered("f-age", "old") && !offered("f-age", "new"),
        "they need it"
    );

    // The ready-made ones, as recipes.ts writes them.
    for text in [
        "years(entry._from, entry._to)",
        "days(entry._from, entry._to)",
        "years(entry._from, inYear(1100))",
        "entry.heirs / 2.5",
        "entry.heirs * entry.age",
        "count(entry.fiefs)",
        "count(entry.fiefs.filter(x, x.taxed))",
        r#"count(entry.fiefs.filter(x, x.rank == "elder"))"#,
        "entry.home._name",
        r#"entry.heirs < 10 ? "Yes" : "a \"No\" \\""#,
        r#"entry.rank == "high" ? "Yes" : "No""#,
        r#"!has(entry.rank) ? "Yes" : "No""#,
    ] {
        expression(&mut fields, "new", text);
        assert_eq!(check(&fields, "f-new").mistakes, [], "{text}");
    }

    // Mistakes have their place, and other fields may be unfinished meanwhile.
    fields.push(f("empty", "", "calculated", json!({})));
    expression(&mut fields, "new", "entry.age + entry.died");
    let found = check(&fields, "f-new");
    assert_eq!((found.examples.len(), found.reads.len()), (0, 0));
    let [m] = &found.mistakes[..] else {
        panic!("{:?}", found.mistakes)
    };
    assert_eq!(
        (m.start, m.end, m.instead.as_deref()),
        (18, 22, Some("_to"))
    );
    expression(&mut fields, "new", "1 + entry.share");
    expression(&mut fields, "share", "entry.new");
    let [m] = &check(&fields, "f-new").mistakes[..] else {
        panic!()
    };
    assert!(
        m.message.starts_with("This goes round in a circle: "),
        "{m:?}"
    );
    assert_eq!(m.start, 10, "at the field that leads back");
    assert_eq!(check(&fields, "f-empty").mistakes.len(), 1);
    assert_eq!(w.types(), stored);
}

#[test]
fn a_page_explains_its_results() {
    let mut w = world();
    let mut fields = w.u.type_info(&w.person).unwrap().fields;
    for (key, text) in [
        ("parts", "days(entry._from, entry._to) / 365"),
        ("later", "years(entry._from, inYear(year(entry._to) + 10))"),
        (
            "word",
            r#"years(entry._from, entry._to) > 45 ? "Old" : "Young""#,
        ),
    ] {
        fields.push(calc(key, key, text));
    }
    w.apply(&w.person.clone(), &fields).unwrap();
    let noble = w.u.create_type("Noble", Some(&w.person)).unwrap().id;
    let (_, salt, fen) = edda(&w);
    let ida = w.add(
        &noble,
        "Ida",
        json!({"rank": "low", "sons": 2, "fiefs": [salt, fen]}),
    );
    w.dates("canon", &ida, "year 1055", "year 1101 day 3");
    let explain = |key: &str| w.u.explain_calculation("canon", &ida, key).unwrap();
    let inputs = |key: &str| -> Vec<(String, String)> {
        let inputs = explain(key).inputs.into_iter();
        inputs.map(|i| (i.label, i.shown)).collect()
    };
    let pairs = |all: &[(&str, &str)]| -> Vec<(String, String)> {
        all.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    };
    let age = explain("age");
    assert_eq!(
        (&age.type_id, age.type_name.as_str()),
        (&w.person, "Person")
    );
    assert_eq!((age.field_id.as_str(), age.span), ("f-age", true));
    assert!(!explain("total").span);
    assert_eq!(sentence(&age.reads), "Whole years from From to To.");
    assert_eq!(
        inputs("age"),
        pairs(&[("From", "year 1055"), ("To", "year 1101 day 3")])
    );
    assert_eq!(
        age.note,
        "From gives only the year. Depending on the day, it is 45 or 46."
    );
    let note = explain("parts").note;
    assert!(
        note.contains("it is between 45.") && note.ends_with(" and 46.01."),
        "{note}"
    );
    let later = explain("later");
    assert_eq!((later.inputs.len(), later.span), (2, false));
    assert!(explain("word").note.ends_with("it is Old or Young."));
    assert_eq!(inputs("old"), pairs(&[("Age", "about 46")]));
    assert!(explain("old").note.contains("only the year"));
    assert_eq!(
        inputs("known"),
        pairs(&[("Name", "Ida"), ("Home: Name", "")])
    );
    assert_eq!(
        inputs("total"),
        pairs(&[("Fiefs", "Saltmarch, Fen"), ("Fiefs: Income", "100, 25.5")])
    );
    assert_eq!(explain("total").note, "");
    assert_eq!(inputs("standing"), pairs(&[("Rank", "Low born")]));

    // One that can't be read still says whose it is and why.
    w.sql("UPDATE entity_type SET schema_json = replace(schema_json, 'years(entry._from, entry._to)', 'years(')");
    let broken = explain("age");
    assert!(
        broken.reads.is_empty() && broken.note.contains("can't be read"),
        "{broken:?}"
    );
}
