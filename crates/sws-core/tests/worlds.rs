//! Issue #18: seven worlds of different kinds, read in as exports, so that nothing assumes one genre.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sws_core::{EntryPatch, SearchQuery, Universe, export, import, validate};

const WORLDS: [&str; 7] = [
    "alternate-history",
    "contradictory-drafts",
    "corporate-state",
    "dream-without-worlds",
    "interstellar-polity",
    "medieval-realm",
    "nomadic-peoples",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn folder(world: &str) -> PathBuf {
    root()
        .join("crates/sws-core/tests/fixtures/worlds")
        .join(world)
}
fn text(world: &str) -> String {
    std::fs::read_to_string(folder(world).join("universe.json")).unwrap()
}
fn data(world: &str) -> Value {
    serde_json::from_str(&text(world)).unwrap()
}
fn load(world: &str) -> (tempfile::TempDir, Universe) {
    let tmp = tempfile::tempdir().unwrap();
    let info = import(&folder(world), tmp.path()).unwrap_or_else(|e| panic!("{world}: {e}"));
    let universe = Universe::open(Path::new(&info.path)).unwrap();
    (tmp, universe)
}
/// (timeline, id, name) of every entry each timeline lists.
fn listed(u: &Universe) -> Vec<(String, String, String)> {
    let mut all = vec![];
    for timeline in u.timelines().unwrap() {
        for category in u.categories(&timeline.id).unwrap() {
            let entries = u.entries(&timeline.id, &category.type_id).unwrap();
            assert_eq!(entries.len(), category.count as usize);
            all.extend(
                entries
                    .into_iter()
                    .map(|e| (timeline.id.clone(), e.id, e.name)),
            );
        }
    }
    all
}

#[test]
fn every_folder_is_a_known_world_and_the_other_way_round() {
    let found: BTreeSet<String> = std::fs::read_dir(folder(""))
        .unwrap()
        .map(|f| f.unwrap())
        .filter(|f| f.path().is_dir())
        .map(|f| f.file_name().into_string().unwrap())
        .collect();
    assert_eq!(found, WORLDS.map(String::from).into());
}

#[test]
fn every_world_loads_without_damage_and_exports_to_the_same_bytes() {
    let schema = root().join("docs/formats/universe-export.schema.json");
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(schema).unwrap()).unwrap();
    let format = jsonschema::validator_for(&schema).unwrap();
    for world in WORLDS {
        let wrong: Vec<String> = format
            .iter_errors(&data(world))
            .map(|e| e.to_string())
            .collect();
        assert!(wrong.is_empty(), "{world}: {wrong:#?}");
        let (_tmp, u) = load(world);
        let dir = PathBuf::from(u.info().path);
        assert_eq!(
            validate(&dir).unwrap().damage,
            Vec::<String>::new(),
            "{world}"
        );
        let made = export(&dir, None, false).unwrap();
        let again = std::fs::read_to_string(Path::new(&made.path).join("universe.json")).unwrap();
        for (line, (a, b)) in text(world).lines().zip(again.lines()).enumerate() {
            assert_eq!(a, b, "{world}, line {}", line + 1);
        }
        assert!(text(world) == again, "{world} has another length");
    }
}

#[test]
fn every_entry_is_listed_opens_and_is_found_by_its_name() {
    for world in WORLDS {
        let (_tmp, u) = load(world);
        let live = data(world)["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["archived_at"].is_null())
            .count();
        let listed = listed(&u);
        let distinct: BTreeSet<&String> = listed.iter().map(|(_, id, _)| id).collect();
        assert_eq!(
            distinct.len(),
            live,
            "{world}: some entries are never listed"
        );
        for (timeline, id, name) in &listed {
            let entry = u.entry(timeline, id).unwrap().unwrap();
            assert_eq!(&entry.name, name, "{world}");
            // A name without letters or digits can't be searched for.
            if !name.chars().any(char::is_alphanumeric) {
                continue;
            }
            let query = SearchQuery {
                text: name.clone(),
                ..Default::default()
            };
            let hits = u.search(timeline, &query).unwrap().hits;
            assert!(
                hits.iter().any(|h| &h.id == id),
                "{world}: {name} in {timeline}"
            );
        }
    }
}

#[test]
fn every_world_can_be_worked_on() {
    for world in WORLDS {
        let (_tmp, u) = load(world);
        for timeline in u.timelines().unwrap() {
            for category in u.categories(&timeline.id).unwrap() {
                let new = u
                    .create_entry(&category.type_id, &timeline.id, "New")
                    .unwrap();
                for old in u.entries(&timeline.id, &category.type_id).unwrap() {
                    if old.id == new.id {
                        continue; // renaming it would, rightly, change the links to it
                    }
                    let before = u.entry(&timeline.id, &old.id).unwrap().unwrap();
                    let patch = EntryPatch {
                        name: Some(format!("{} II", old.name)),
                        body_md: Some(format!("See [New](swu://entity/{}).", new.id)),
                        // Written again as they are: these are where the worlds differ.
                        attributes: Some(before.attributes.clone()),
                        dates_meta: Some(before.dates_meta.clone()),
                        ..Default::default()
                    };
                    u.update_entry(&timeline.id, &old.id, &patch).unwrap();
                    let after = u.entry(&timeline.id, &old.id).unwrap().unwrap();
                    assert_eq!(Some(&after.body_md), patch.body_md.as_ref());
                    let json = |text: &str| serde_json::from_str::<Value>(text).unwrap();
                    assert_eq!(json(&after.attributes), json(&before.attributes));
                    assert_eq!(json(&after.dates_meta), json(&before.dates_meta));
                    assert_eq!(after.name, format!("{} II", old.name).trim());
                }
            }
        }
        let dir = PathBuf::from(u.info().path);
        assert_eq!(
            validate(&dir).unwrap().damage,
            Vec::<String>::new(),
            "{world}"
        );
    }
}

#[test]
fn only_the_contradictory_world_has_problems_and_all_of_them_are_found() {
    for world in WORLDS {
        let (_tmp, u) = load(world);
        let found = validate(Path::new(&u.info().path)).unwrap().entry_problems;
        let found: Vec<String> = found
            .iter()
            .map(|p| format!("{}: {}", p.name, p.problem))
            .collect();
        let expected: &[&str] = match world {
            "contradictory-drafts" => &[
                "Anna: Age: the value must be at most 150",
                "Anna: Born: the start is after the end",
                "Anna: Motto: length must be at most 20",
                "Anna: Mood: 'furious' isn't one of its options",
                "Anna: Alive has the wrong kind of value",
                "Anna: Friends: the number of entries must be at most 1",
                "Bert: Age: the value must be at least 0",
                "Bert: Home: the linked entry doesn't exist",
                ": Name is required",
                "Bert: Motto is required",
                "The North: Code doesn't match its pattern",
                "Anna: parent of runs in a circle: Anna parent of Bert, Bert parent of (no name), (no name) parent of Anna",
            ],
            _ => &[],
        };
        assert_eq!(found, expected, "{world}");
    }
}

#[test]
fn each_branch_of_the_alternate_history_shows_its_own_entries() {
    let (_tmp, u) = load("alternate-history");
    let listed = listed(&u);
    let shown = |timeline: &str| -> BTreeSet<&str> {
        let here = listed.iter().filter(|(t, ..)| t == timeline);
        here.map(|(_, _, name)| name.as_str()).collect()
    };
    let both = [
        "The canal vote",
        "Puerto Almirante",
        "Santa Rita del Monte",
        "Inés Ferrer",
        "J. W. Cole",
        "El Faro",
    ];
    let mut canon = BTreeSet::from(both);
    canon.extend([
        "The route survey",
        "The canal opens",
        "Dockers' strike",
        "The Canal Gazette",
    ]);
    assert_eq!(shown("canon"), canon);
    // The survey is from before the branch: only its removal there hides it.
    assert_eq!(shown("no-canal"), both.into());
    let mut war = BTreeSet::from(both);
    war.extend(["The long strike", "General Ortuño"]);
    assert_eq!(shown("no-canal-war"), war);
}

/// What makes each world different, so that a later change can't make them alike.
#[test]
fn each_world_keeps_what_makes_it_different() {
    let rows = |world: &str, list: &str| data(world)[list].as_array().unwrap().clone();
    let years = |world: &str| data(world)["calendars"][0]["definition"]["days"].clone();
    // Of a relationship type: (source, target, from, to), a row for each record in the main timeline.
    let related = |world: &str, key: &str| -> Vec<(String, String, i64, i64)> {
        let kind = rows(world, "relationship_types");
        let kind = kind.iter().find(|t| t["key"] == key).unwrap()["id"].clone();
        let of_kind = rows(world, "relationships").into_iter();
        of_kind
            .filter(|r| r["type_id"] == kind && r["timeline_id"] == "canon")
            .map(|r| {
                let text = |k: &str| r[k].as_str().unwrap().to_string();
                let date = |k: &str| r[k].as_i64().unwrap();
                (
                    text("source_id"),
                    text("target_id"),
                    date("valid_from_hi"),
                    date("valid_to_lo"),
                )
            })
            .collect()
    };
    // The longest chain; `None` when it goes round in a circle.
    fn longest(edges: &[(String, String, i64, i64)]) -> Option<usize> {
        let mut depth: BTreeMap<&str, usize> = BTreeMap::new();
        for _ in 0..=edges.len() {
            let mut changed = false;
            for (from, to, ..) in edges {
                let next = depth.get(from.as_str()).unwrap_or(&0) + 1;
                if depth.get(to.as_str()).unwrap_or(&0) < &next {
                    depth.insert(to, next);
                    changed = true;
                }
            }
            if !changed {
                return depth.values().max().copied();
            }
        }
        None
    }

    // Five generations, and undisputed reigns that follow each other to the day.
    assert!(longest(&related("medieval-realm", "parent")).unwrap() >= 4);
    let mut reigns: Vec<(i64, i64)> = rows("medieval-realm", "relationships")
        .iter()
        .filter(|r| r["valid_from_lo"] != i64::MIN && r["canon_status"] == "canon")
        .filter(|r| {
            related("medieval-realm", "holds")
                .iter()
                .any(|h| r["source_id"] == h.0 && r["target_id"] == h.1)
        })
        .map(|r| {
            (
                r["valid_from_hi"].as_i64().unwrap(),
                r["valid_to_lo"].as_i64().unwrap(),
            )
        })
        .collect();
    reigns.sort();
    assert_eq!(reigns.len(), 4);
    assert!(
        reigns.windows(2).all(|two| two[0].1 == two[1].0),
        "{reigns:?}"
    );
    // Billions of years back, and years of another length.
    let oldest = rows("interstellar-polity", "entity_versions");
    let oldest = oldest.iter().map(|v| v["exists_from_lo"].as_i64().unwrap());
    assert!(oldest.filter(|t| *t != i64::MIN).min().unwrap() < -4_000_000_000_000 * 86_400);
    assert_eq!(years("interstellar-polity"), 400);
    // A branch of a branch.
    let branches = rows("alternate-history", "timelines");
    let parent =
        |id: &Value| branches.iter().find(|t| &t["id"] == id).unwrap()["parent_id"].clone();
    assert!(
        branches
            .iter()
            .any(|t| !t["parent_id"].is_null() && parent(&t["parent_id"]) == "canon")
    );
    // The same pasture year after year, in a circle of seasons.
    let grazed = related("nomadic-peoples", "grazes");
    let again = |g: &(String, String, i64, i64)| {
        grazed
            .iter()
            .filter(|o| (&o.0, &o.1) == (&g.0, &g.1))
            .count()
    };
    assert!(grazed.iter().any(|g| again(g) >= 4));
    assert_eq!(longest(&related("nomadic-peoples", "follows")), None);
    assert_eq!(years("nomadic-peoples"), 364);
    // Shares that add up, and a status of the author's own that counts as fact.
    let shares = rows("corporate-state", "relationships");
    let total: f64 = shares
        .iter()
        .filter(|r| {
            r["strength"]
                .as_f64()
                .is_some_and(|s| s == 0.51 || s == 0.49)
        })
        .map(|r| r["strength"].as_f64().unwrap())
        .sum();
    assert_eq!(total, 1.0);
    let own = rows("corporate-state", "canon_statuses");
    assert!(
        own.iter()
            .any(|s| s["builtin"] == false && s["counts_as_fact"] == true)
    );
    // No time at all.
    for (list, from, to) in [
        ("entity_versions", "exists_from_lo", "exists_to_hi"),
        ("relationships", "valid_from_lo", "valid_to_hi"),
        ("assertions", "valid_from_lo", "valid_to_hi"),
    ] {
        let dream = rows("dream-without-worlds", list);
        assert!(
            !dream.is_empty()
                && dream
                    .iter()
                    .all(|r| r[from] == i64::MIN && r[to] == i64::MAX)
        );
    }
    assert!(!text("dream-without-worlds").contains("\"date\""));
    // A circle of parents, and two rulers of one place at once.
    assert_eq!(longest(&related("contradictory-drafts", "parent")), None);
    let rules = related("contradictory-drafts", "rules");
    assert!(rules[0].1 == rules[1].1 && rules[0].2 < rules[1].3 && rules[1].2 < rules[0].3);

    // No two of them share a type of entry.
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for world in WORLDS {
        for kind in rows(world, "types") {
            *kinds
                .entry(kind["key"].as_str().unwrap().into())
                .or_default() += 1;
        }
    }
    assert!(kinds.values().all(|n| *n == 1), "{kinds:?}");
}

/// Nothing the app or the tool is built from mentions a test world, and a new universe is empty.
#[test]
fn no_world_is_part_of_the_app() {
    let mut marks: Vec<String> = WORLDS.map(String::from).into();
    marks.extend(WORLDS.map(|w| data(w)["universe"]["name"].as_str().unwrap().to_string()));
    marks.push("fixtures/worlds".into());
    // What the build reads: the crates, the app and the published format.
    let mut parts: Vec<PathBuf> = ["app", "app/ui", "app/src-tauri", "docs/formats"]
        .map(|p| root().join(p))
        .into();
    parts.extend(
        std::fs::read_dir(root().join("crates"))
            .unwrap()
            .map(|c| c.unwrap().path()),
    );
    let mut left = vec![];
    for part in parts {
        left.extend(std::fs::read_dir(part).unwrap().map(|f| f.unwrap().path()));
    }
    let mut read = 0;
    while let Some(path) = left.pop() {
        let name = path.file_name().unwrap().to_str().unwrap();
        // Not part of a build, or made by one. `ui` and `src-tauri` are in the list themselves.
        if [
            "tests",
            "node_modules",
            "target",
            "dist",
            "gen",
            "ui",
            "src-tauri",
        ]
        .contains(&name)
        {
            continue;
        }
        if path.is_dir() {
            left.extend(std::fs::read_dir(&path).unwrap().map(|f| f.unwrap().path()));
            continue;
        }
        read += 1;
        let packed = ["sqlite", "db", "zip", "swsarchive"];
        let ending = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        assert!(
            !packed.contains(&ending),
            "{} may hold a universe",
            path.display()
        );
        let content = std::fs::read(&path).unwrap();
        for mark in &marks {
            let found = content
                .windows(mark.len())
                .any(|part| part == mark.as_bytes());
            assert!(!found, "{} mentions {mark}", path.display());
        }
    }
    assert!(read > 80, "only {read} files were looked at");

    let tmp = tempfile::tempdir().unwrap();
    let new = Universe::create(&tmp.path().join("new"), "New").unwrap();
    assert!(new.categories("canon").unwrap().is_empty());
    assert_eq!(new.timelines().unwrap().len(), 1);
}

/// Every type with a name, dates and a count of each of its lists, in every timeline of every world.
#[test]
fn calculations_work_in_every_world() {
    for world in WORLDS {
        let (tmp, mut u) = load(world);
        let types = u.categories("canon").unwrap();
        for ty in &types {
            let info = u.type_info(&ty.type_id).unwrap();
            let inherited = info.inherited.iter().map(|i| &i.field);
            let all: Vec<_> = inherited.chain(&info.fields).collect();
            let mut texts = vec![
                ("size".to_string(), r#"entry._name + ".""#.to_string()),
                ("lasted".into(), "years(entry._from, entry._to)".into()),
            ];
            for f in &all {
                let text = match serde_json::to_value(f.kind).unwrap().as_str().unwrap() {
                    "reference_list" => format!("count(entry.{})", f.key),
                    "reference" => format!("entry.{}._name", f.key),
                    "date" => format!("entry.{}.from", f.key),
                    _ => format!("entry.{}", f.key),
                };
                texts.push((format!("of_{}", f.key), text));
            }
            let mut fields = info.fields.clone();
            fields.extend(texts.into_iter().map(|(key, text)| {
                // Of its own, because the types of a family have some of the same fields.
                let key = format!("{key}_{}", info.key);
                let f = json!({"id": key, "key": key, "label": key, "kind": "calculated",
                               "calculation": {"expression": text}});
                serde_json::from_value(f).unwrap()
            }));
            u.apply_type_change(&ty.type_id, &fields, info.schema_version)
                .unwrap_or_else(|e| panic!("{world} {}: {e}", ty.name));
        }
        let (mut shown, mut pages) = (0, vec![]);
        for (timeline, id, name) in listed(&u) {
            let entry = u.entry(&timeline, &id).unwrap().unwrap();
            for c in &entry.calculated {
                if c.key.starts_with("size_") {
                    match name.is_empty() {
                        true => assert_eq!(c.needs, ["Name"], "{world}"),
                        false => assert_eq!(c.shown, format!("{name}."), "{world}"),
                    }
                }
                // Not one fails: there is a result, or something isn't filled in.
                let result = !c.shown.is_empty() && c.needs.is_empty();
                assert!(result || !c.needs.is_empty(), "{world} {name}: {c:?}");
                shown += usize::from(result);
            }
            pages.push((timeline, id, entry.calculated));
        }
        assert!(shown > pages.len(), "{world}: {shown}");

        let dir = PathBuf::from(u.info().path);
        let found = validate(&dir).unwrap();
        assert_eq!(found.damage, Vec::<String>::new(), "{world}");
        let made = export(&dir, None, false).unwrap();
        let info = import(Path::new(&made.path), &tmp.path().join("again")).unwrap();
        let again = Universe::open(Path::new(&info.path)).unwrap();
        for (timeline, id, calculated) in pages {
            let entry = again.entry(&timeline, &id).unwrap().unwrap();
            assert_eq!(entry.calculated, calculated, "{world}");
        }
    }
}
