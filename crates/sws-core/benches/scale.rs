//! How fast the core is with a large universe (#17): `cargo bench -p sws-core --bench scale`. See docs/process/performance.md.
//! After `--`: `--entries <N>` for another size (500 or more, without limits), `--keep <DIR>` to keep the universe,
//! `--out <FILE>` to write the results as JSON (full paths: cargo runs this in the crate's folder).

#[path = "../tests/common/generator.rs"]
mod generator;

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use generator::{DIVERGES, Size, TYPES, YEAR, entry_id, folder_id, generate, type_id};
use rusqlite::{Connection, OpenFlags, named_params};
use sws_core::{
    EntryPatch, Fact, FieldFilter, GraphQuery, SearchQuery, Universe, resolved,
};

const DEFAULT_ENTRIES: u32 = 10_000;
const RUNS: usize = 15;

struct Bench {
    limits: bool,
    /// What, median, slowest and limit, in milliseconds.
    results: Vec<(String, f64, f64, f64)>,
}

impl Bench {
    /// Times `f`, which says how much it found: a fast query that finds nothing proves nothing.
    fn time(&mut self, what: &str, limit: f64, runs: usize, mut f: impl FnMut() -> usize) {
        let mut found = 0;
        let mut times: Vec<f64> = (0..runs)
            .map(|_| {
                let start = Instant::now();
                found = f();
                start.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        assert!(found > 0, "{what}: found nothing");
        times.sort_by(f64::total_cmp);
        // At once, so that a run that is stopped for taking too long shows how far it came.
        println!("{what}: {:.2} ms", times[runs / 2]);
        self.results
            .push((what.into(), times[runs / 2], times[runs - 1], limit));
    }

    fn too_slow(&self) -> Vec<&str> {
        let slow = self.results.iter().filter(|r| self.limits && r.1 > r.3);
        slow.map(|r| r.0.as_str()).collect()
    }

    fn table(&self, size: Size) -> String {
        let mut out = format!(
            "### {} entries, {} relationships, {} assertions ({})\n\n| | Median | Slowest | Limit |\n|---|--:|--:|--:|\n",
            size.entries,
            size.relationships,
            size.assertions,
            std::env::consts::OS
        );
        for (what, median, slowest, limit) in &self.results {
            let limit = match self.limits {
                true => format!(
                    "{limit} ms{}",
                    if median > limit { " **too slow**" } else { "" }
                ),
                false => "-".into(),
            };
            out += &format!("| {what} | {median:.2} ms | {slowest:.2} ms | {limit} |\n");
        }
        out
    }
}

fn main() {
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| a != "--bench")
        .collect();
    let (mut entries, mut keep, mut out) = (DEFAULT_ENTRIES, None, None);
    for pair in args.chunks(2) {
        match pair {
            [o, n] if o == "--entries" => entries = n.parse().expect("--entries takes a number"),
            [o, dir] if o == "--keep" => keep = Some(PathBuf::from(dir)),
            [o, file] if o == "--out" => out = Some(PathBuf::from(file)),
            other => panic!("not understood: {other:?}"),
        }
    }
    assert!(
        entries >= 500,
        "--entries: at least 500, or some searches find nothing"
    );
    let size = Size::of(entries);
    let tmp = tempfile::tempdir().unwrap();
    let dir = keep.unwrap_or_else(|| tmp.path().join("universe"));
    let empty = std::fs::read_dir(&dir).map_or(true, |mut files| files.next().is_none());
    assert!(empty, "--keep: {} is not empty", dir.display());
    let start = Instant::now();
    drop(generate(&dir, size));
    // Otherwise the first saves also wait for what the disk still has to write of it.
    let file = std::fs::File::options()
        .write(true)
        .open(dir.join("universe.sqlite"));
    file.unwrap().sync_all().unwrap();
    println!("generated in {:.1} s\n", start.elapsed().as_secs_f64());

    let mut bench = Bench {
        limits: entries == DEFAULT_ENTRIES,
        results: vec![],
    };
    opening(&mut bench, &dir);
    filing(&mut bench, &dir);
    searching(&mut bench, &dir, size);
    looking_up(&mut bench, &dir, size);
    exporting(&mut bench, &dir, &tmp.path().join("exports"));
    copying(&mut bench, &dir);
    calculating(&mut bench, &dir);

    let table = bench.table(size);
    println!("{table}");
    if let Some(page) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        let mut page = std::fs::File::options().append(true).open(page).unwrap();
        writeln!(page, "{table}").unwrap();
    }
    if let Some(file) = out {
        let results = bench.results.iter().map(|(what, median, slowest, limit)| {
            serde_json::json!({"what": what, "median_ms": median, "slowest_ms": slowest, "limit_ms": limit})
        });
        let all = serde_json::json!({"os": std::env::consts::OS, "entries": size.entries,
            "relationships": size.relationships, "assertions": size.assertions, "results": results.collect::<Vec<_>>()});
        std::fs::write(file, serde_json::to_string_pretty(&all).unwrap()).unwrap();
    }
    drop(tmp); // `exit` would leave it on the disk
    let slow = bench.too_slow();
    if !slow.is_empty() {
        eprintln!("slower than the limit: {}", slow.join(", "));
        std::process::exit(1);
    }
}

fn opening(bench: &mut Bench, dir: &Path) {
    bench.time("open, with the sidebar", 1000.0, RUNS, || {
        let u = Universe::open(dir).unwrap();
        u.categories("canon").unwrap().len()
    });
    let u = Universe::open(dir).unwrap();
    for (what, timeline) in [
        ("an entry's page", "canon"),
        ("an entry's page, alternate timeline", "alt"),
    ] {
        bench.time(what, 20.0, RUNS, || {
            u.entry(timeline, &entry_id(42))
                .unwrap()
                .into_iter()
                .count()
        });
    }
    for (what, limit, timeline, entry) in [
        ("an entry's relationships", 10.0, "canon", 42),
        (
            "an entry's relationships, alternate timeline",
            10.0,
            "alt",
            42,
        ),
        (
            "a thousand relationships of one entry, alternate timeline",
            150.0,
            "alt",
            0,
        ),
    ] {
        bench.time(what, limit, RUNS, || {
            u.relationships(timeline, &entry_id(entry)).unwrap().len()
        });
    }
    bench.time("examples of a kind", 50.0, RUNS, || {
        u.relationships_of_kind("alt", "knows", 3).unwrap().len()
    });
    let query = GraphQuery {
        centre: entry_id(0),
        depth: 3,
        kinds: None,
        archived: false,
        unsure: true,
    };
    bench.time(
        "a chart of ties, 500 entries around one with a thousand",
        200.0,
        RUNS,
        || {
            let nodes = u.neighbourhood("alt", &query).unwrap().nodes.len();
            assert_eq!(nodes, 500);
            nodes
        },
    );
    bench.time("the kinds of relationship", 100.0, RUNS, || {
        u.relationship_types().unwrap().len()
    });
    bench.time("the entries of a type", 40.0, RUNS, || {
        u.entries("canon", &type_id(3)).unwrap().len()
    });
}

fn filing(bench: &mut Bench, dir: &Path) {
    let u = Universe::open(dir).unwrap();
    bench.time("the folders, with counts", 80.0, RUNS, || {
        u.folders("alt").unwrap().folders.len()
    });
    bench.time("the entries of a folder", 10.0, RUNS, || {
        let entries = u.folder_entries("alt", Some(&folder_id(3))).unwrap();
        entries.len()
    });
    bench.time("the entries in no folder", 80.0, RUNS, || {
        u.folder_entries("alt", None).unwrap().len()
    });
    bench.time("filter: folders and entries", 150.0, RUNS, || {
        u.filter_filed("alt", "person").unwrap().entries.len()
    });
    let hundred: Vec<String> = (0..100).map(entry_id).collect();
    bench.time("move 100 entries and undo it", 300.0, RUNS, || {
        let to = Some(folder_id(3));
        let done = u.move_to_folder(&hundred, &[], to.as_deref()).unwrap();
        u.undo_filing(&done).unwrap().entries.len()
    });
}

fn searching(bench: &mut Bench, dir: &Path, size: Size) {
    let u = Universe::open(dir).unwrap();
    let text = |text: &str| SearchQuery {
        text: text.into(),
        ..Default::default()
    };
    let by_type = SearchQuery {
        type_id: Some(type_id(0)),
        ..text("")
    };
    let filtered = SearchQuery {
        type_id: Some(type_id(0)),
        tag: Some("coast".into()),
        canon_status: Some("draft".into()),
        field: Some(FieldFilter {
            key: "age".into(),
            value: "40".into(),
            exact: true,
        }),
        ..text("harbour")
    };
    let in_folder = |words: &str| SearchQuery {
        folder: Some(folder_id(1)),
        ..text(words)
    };
    for (what, limit, timeline, query) in [
        (
            "one entry",
            50.0,
            "canon",
            text(&format!("person {}", size.entries - 1)),
        ),
        ("one letter", 250.0, "canon", text("s")),
        ("two letters", 250.0, "canon", text("st")),
        ("three letters", 250.0, "canon", text("mar")),
        ("four letters", 250.0, "canon", text("mari")),
        ("three single letters", 250.0, "canon", text("s t m")),
        ("in every article", 250.0, "canon", text("harbour")),
        (
            "two common words, alternate timeline",
            250.0,
            "alt",
            text("harbour grey"),
        ),
        ("a type only", 30.0, "canon", by_type),
        ("all filters, alternate timeline", 250.0, "alt", filtered),
        ("a folder with folders inside", 80.0, "canon", in_folder("")),
        (
            "a folder with folders inside and a common word",
            250.0,
            "canon",
            in_folder("harbour"),
        ),
    ] {
        bench.time(&format!("search: {what}"), limit, RUNS, || {
            u.search(timeline, &query).unwrap().hits.len()
        });
    }
}

/// True under every reading of the uncertain dates.
const AS_OF: &str = "v.valid_from_hi <= :t AND :t < v.valid_to_lo AND v.perspective_id IS NULL
    AND v.canon_status IN (SELECT key FROM canon_status WHERE counts_as_fact)";

fn looking_up(bench: &mut Bench, dir: &Path, size: Size) {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
    let conn = Connection::open_with_flags(dir.join("universe.sqlite"), flags).unwrap();
    // As the core sets it for an open universe.
    conn.pragma_update(None, "cache_size", -65536).unwrap();
    // Twenty entries at a time: a single one may have nothing at that date.
    let some: Vec<String> = (0..20).map(|n| entry_id(n * size.entries / 20)).collect();
    let year = (DIVERGES - 100) * YEAR;

    let related = resolved(Fact::Relationship, "x.source_id = :id");
    let mut related_then = conn
        .prepare(&format!(
            "SELECT v.lineage_id FROM ({related}) v WHERE {AS_OF}"
        ))
        .unwrap();
    let ranks = resolved(
        Fact::Assertion,
        "x.entity_id = :id AND x.field_key = 'rank'",
    );
    let mut rank_then = conn
        .prepare(&format!(
            "SELECT v.value FROM ({ranks}) v WHERE {AS_OF} ORDER BY v.valid_from_lo DESC LIMIT 1"
        ))
        .unwrap();
    for (what, timeline) in [("", "canon"), (", alternate timeline", "alt")] {
        for (query, limit, name) in [
            (
                &mut related_then,
                30.0,
                "relationships of 20 entries in a year",
            ),
            (&mut rank_then, 5.0, "a value of 20 entries in a year"),
        ] {
            bench.time(&format!("as of: {name}{what}"), limit, RUNS, || {
                some.iter()
                    .map(|id| {
                        count(
                            query,
                            named_params! {":tl": timeline, ":id": id, ":t": year},
                        )
                    })
                    .sum()
            });
        }
    }
    let all = resolved(Fact::Relationship, "1");
    let mut world_then = conn
        .prepare(&format!("SELECT v.lineage_id FROM ({all}) v WHERE {AS_OF}"))
        .unwrap();
    bench.time(
        "as of: every relationship in a year, alternate timeline",
        300.0,
        5,
        || count(&mut world_then, named_params! {":tl": "alt", ":t": year}),
    );

    let incoming = resolved(Fact::Relationship, "x.target_id = :id");
    let mut to = conn
        .prepare(&format!("SELECT target_id FROM ({related})"))
        .unwrap();
    let mut from = conn
        .prepare(&format!("SELECT source_id FROM ({incoming})"))
        .unwrap();
    for (name, steps, centre, limit) in [
        ("1 step", 1, 42, 3.0),
        ("2 steps", 2, 42, 20.0),
        ("1 step from an entry with a thousand", 1, 0, 30.0),
    ] {
        let what = format!("neighbourhood: {name}, alternate timeline");
        bench.time(&what, limit, RUNS, || {
            let mut seen = HashSet::from([entry_id(centre)]);
            let mut edge: Vec<String> = seen.iter().cloned().collect();
            for _ in 0..steps {
                let mut next = vec![];
                for id in &edge {
                    for query in [&mut to, &mut from] {
                        let rows = query
                            .query_map(named_params! {":tl": "alt", ":id": id}, |r| r.get(0))
                            .unwrap();
                        for found in rows.map(Result::<String, _>::unwrap) {
                            if seen.insert(found.clone()) {
                                next.push(found);
                            }
                        }
                    }
                }
                edge = next;
            }
            seen.len() - 1
        });
    }
}

fn count(query: &mut rusqlite::Statement, params: impl rusqlite::Params) -> usize {
    let mut rows = query.query(params).unwrap();
    let mut n = 0;
    while rows.next().unwrap().is_some() {
        n += 1;
    }
    n
}

fn exporting(bench: &mut Bench, dir: &Path, to: &Path) {
    for (what, limit, history) in [
        ("export", 10_000.0, false),
        ("export with the history", 20_000.0, true),
    ] {
        bench.time(what, limit, 3, || {
            let made = sws_core::export(dir, Some(to), history).unwrap();
            std::fs::remove_dir_all(made.path).unwrap(); // this run made it
            made.entries as usize
        });
    }
}

fn copying(bench: &mut Bench, dir: &Path) {
    // Once: every file is new, and is waited for until it is on the disk.
    bench.time(
        "copy the entries to files, the first time",
        180_000.0,
        1,
        || sws_core::copy_entries(dir).unwrap().written as usize,
    );
    bench.time(
        "copy the entries again, nothing changed",
        15_000.0,
        3,
        || {
            let again = sws_core::copy_entries(dir).unwrap();
            assert_eq!((again.written, again.removed), (0, 0));
            again.entries as usize
        },
    );
    std::fs::remove_dir_all(dir.join("Entries")).unwrap(); // these runs made it
}

/// Last, because it adds fields to the types.
fn calculating(bench: &mut Bench, dir: &Path) {
    let mut u = Universe::open(dir).unwrap();
    let field = |key: &str, kind: &str| serde_json::json!({"id": key, "key": key, "label": key, "kind": kind});
    let calculation = |key: &str, expression: &str| {
        let mut f = field(key, "calculated");
        f["calculation"] = serde_json::json!({"expression": expression});
        f
    };
    let mut apply = |n: u32, fields: Vec<serde_json::Value>| {
        let version = u.type_info(&type_id(n)).unwrap().schema_version;
        let fields: Vec<_> = serde_json::from_value(fields.into()).unwrap();
        u.apply_type_change(&type_id(n), &fields, version).unwrap();
    };
    for n in 0..TYPES {
        apply(
            n,
            vec![
                field("age", "number"),
                calculation("next", "entry.age + 1.0"),
            ],
        );
    }
    let whole = Universe::open(dir).unwrap();
    bench.time("validate: a calculation of every entry", 300.0, 5, || {
        let until = Instant::now() + Duration::from_secs(60);
        let (problems, entries, left) = whole.calculation_problems(until).unwrap();
        assert_eq!((problems.len(), left), (0, 0));
        entries as usize
    });
    // Three texts, dates and numbers, and seven that go through 100 linked entries.
    let mut fields = vec![field("age", "number"), field("friends", "reference_list")];
    fields[1]["target_type"] = type_id(2).into();
    let friends = [
        "count(entry.friends)",
        "sum(entry.friends.map(f, f.age))",
        "count(entry.friends.filter(f, f.age > 40.0))",
        "entry.friends.exists(f, f.age > entry.age)",
        "entry.friends.all(f, has(f.age))",
        "sum(entry.friends.filter(f, f.age > 9.0).map(f, f.age))",
        "entry.c4 / entry.c3",
    ];
    let own = ["entry._name + \"!\"", "entry.age > 40.0", "entry.age / 7.0"];
    let ten = own.iter().chain(&friends).enumerate();
    fields.extend(ten.map(|(i, text)| calculation(&format!("c{i}"), text)));
    apply(1, fields);
    let id = entry_id(1);
    let linked: Vec<String> = (0..100).map(|n| entry_id(n * TYPES + 2)).collect();
    let patch = EntryPatch {
        attributes: Some(serde_json::json!({"age": 7, "friends": linked}).to_string()),
        ..Default::default()
    };
    u.update_entry("canon", &id, &patch).unwrap();
    bench.time("an entry's page with ten calculations", 20.0, RUNS, || {
        let entry = u.entry("canon", &id).unwrap().unwrap();
        entry
            .calculated
            .iter()
            .filter(|c| !c.shown.is_empty())
            .count()
            / 10
    });
}
