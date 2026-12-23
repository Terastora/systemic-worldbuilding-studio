//! A large made-up universe, the same every time for the same size, apart from the times in its history (#17).

use std::path::Path;

use rusqlite::{Connection, params};
use sws_core::Universe;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub entries: u32,
    pub relationships: u32,
    pub assertions: u32,
}

impl Size {
    pub fn of(entries: u32) -> Self {
        Self {
            entries,
            relationships: entries * 10,
            assertions: entries * 5,
        }
    }
}

pub const TYPES: u32 = 10;
/// In seconds.
pub const YEAR: i64 = 365 * 86_400;
/// The alternate timeline "alt" leaves canon in this year. Facts start in the years 0 to 999.
pub const DIVERGES: i64 = 500;

/// Shaped like the ids the app makes, so that indexes are as large as they really are.
fn id(kind: u16, n: u32) -> String {
    format!("01900000-{kind:04x}-7000-8000-{n:012x}")
}
pub fn type_id(n: u32) -> String {
    id(1, n)
}
pub fn entry_id(n: u32) -> String {
    id(2, n)
}
pub fn folder_id(n: u32) -> String {
    id(5, n)
}

struct Random(u64);

impl Random {
    /// From 0 up to, not including, 1.
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1_u64 << 53) as f64
    }
    fn below(&mut self, n: u32) -> u32 {
        (self.next() * f64::from(n)) as u32
    }
}

pub fn generate(dir: &Path, size: Size) -> Universe {
    let mut universe = Universe::create(dir, "Benchmark").unwrap();
    let mut conn = Connection::open(dir.join("universe.sqlite")).unwrap();
    // A crash may ruin it: it is made again anyway. Waiting for the disk takes most of the time otherwise.
    conn.pragma_update(None, "synchronous", "OFF").unwrap();
    conn.pragma_update(None, "cache_size", -524_288).unwrap();
    let r = &mut Random(7);
    let tx = conn.transaction().unwrap();
    tx.execute_batch(
        "UPDATE universe_meta SET value = '01900000-0000-7000-8000-000000000000' WHERE key = 'id';
         UPDATE universe_meta SET value = '2026-01-01T00:00:00Z' WHERE key = 'created_at';
         INSERT INTO relationship_type(id, key, forward_label, inverse_label, max_sources, max_targets)
           VALUES ('knows', 'knows', 'knows', 'known by', 3, 3);
         INSERT INTO tag(id, name) VALUES ('t', 'coast');",
    )
    .unwrap();
    tx.execute(
        "INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', ?1)",
        [DIVERGES * YEAR],
    )
    .unwrap();
    for n in 0..TYPES {
        tx.execute(
            "INSERT INTO entity_type(id, key, name) VALUES (?1, 'type_' || ?2, 'Type ' || ?2)",
            params![type_id(n), n],
        )
        .unwrap();
    }
    tx.commit().unwrap();
    let age = serde_json::json!([{"id": "age", "key": "age", "label": "Age", "kind": "number", "indexed": true}]);
    universe
        .apply_type_change(
            &type_id(0),
            &serde_json::from_value::<Vec<_>>(age).unwrap(),
            1,
        )
        .unwrap();

    let tx = conn.transaction().unwrap();
    entries(&tx, size, r);
    folders(&tx, size);
    relationships(&tx, size, r);
    assertions(&tx, size, r);
    tx.commit().unwrap();
    // No ANALYZE: the app never runs it, and with it SQLite answers some of the questions in another way.
    universe
}

/// Articles of 500 words out of 40,000 made of syllables, a few of them common and most of them rare, as in
/// real texts. With one text repeated, a search for the first letters looks far faster than it is.
fn entries(tx: &Connection, size: Size, r: &mut Random) {
    let syllables: Vec<&str> =
        "ma ri sa to len dor ka vi es an th or mar sel un gra bel os ti ne st pe fa lo"
            .split(' ')
            .collect();
    let words: Vec<String> = (0..40_000)
        .map(|i| {
            (0..2 + i % 3)
                .map(|_| syllables[r.below(24) as usize])
                .collect()
        })
        .collect();
    let mut entity = tx
        .prepare("INSERT INTO entity(id, type_id) VALUES (?1, ?2)")
        .unwrap();
    let mut version = tx
        .prepare(
            "INSERT INTO entity_version(entity_id, timeline_id, name, summary, body_md, attributes, tombstone, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, '2026-01-01T00:00:00.000Z')",
        )
        .unwrap();
    let mut link = tx
        .prepare(
            "INSERT INTO reference(source_kind, source_id, target_id, kind) VALUES ('entity_version', ?1, ?2, 'body_link')",
        )
        .unwrap();
    // First every entry, because articles link to later ones too.
    for n in 0..size.entries {
        entity
            .execute(params![entry_id(n), type_id(n % TYPES)])
            .unwrap();
    }
    for n in 0..size.entries {
        let mut body: Vec<&str> = (0..500)
            .map(|_| words[40_000_f64.powf(r.next()) as usize - 1].as_str())
            .collect();
        let target = entry_id(r.below(size.entries));
        let linked = format!("harbour [Saltmarch](swu://entity/{target}) grey");
        body.push(&linked);
        let (name, summary) = (format!("Person {n}"), format!("Keeper of lamp {n}"));
        let age = format!("{{\"age\": {}}}", n / TYPES % 90);
        version
            .execute(params![
                entry_id(n),
                "canon",
                name,
                summary,
                body.join(" "),
                age,
                false
            ])
            .unwrap();
        link.execute(params![tx.last_insert_rowid().to_string(), target])
            .unwrap();
        if n % 10 == 5 {
            let gone = n % 200 == 5;
            version
                .execute(params![
                    entry_id(n),
                    "alt",
                    format!("Alt {n}"),
                    summary,
                    "harbour",
                    age,
                    gone
                ])
                .unwrap();
        }
    }
    tx.execute(
        "INSERT INTO entity_tag SELECT id, 't' FROM entity WHERE rowid % 3 = 2",
        [],
    )
    .unwrap();
}

/// A folder for every 20 entries, up to three levels deep. Every entry is in one, but for one in a hundred.
fn folders(tx: &Connection, size: Size) {
    let folders = size.entries / 20;
    let mut folder = tx
        .prepare("INSERT INTO folder(id, name, parent_id) VALUES (?1, 'Folder ' || ?2, ?3)")
        .unwrap();
    for n in 0..folders {
        let parent = (n >= 10).then(|| folder_id(n / 10));
        folder.execute(params![folder_id(n), n, parent]).unwrap();
    }
    let mut filed = tx
        .prepare("INSERT INTO entity_folder(entity_id, folder_id) VALUES (?1, ?2)")
        .unwrap();
    for n in (0..size.entries).filter(|n| n % 100 != 99) {
        filed
            .execute([entry_id(n), folder_id(n % folders)])
            .unwrap();
    }
}

/// A start, sometimes uncertain, and an end up to a hundred years later.
fn dates(r: &mut Random) -> [i64; 4] {
    let from = i64::from(r.below(1000)) * YEAR;
    let to = from + i64::from(1 + r.below(100)) * YEAR;
    [from, to.min(from + i64::from(r.below(5)) * YEAR), to, to]
}

fn relationships(tx: &Connection, size: Size, r: &mut Random) {
    let mut insert = tx
        .prepare(
            "INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, valid_from_lo,
               valid_from_hi, valid_to_lo, valid_to_hi, canon_status, tombstone)
             VALUES (?1, ?2, 'knows', ?3, ?4, ?5, ?6, ?7, ?8, 'canon', ?9)",
        )
        .unwrap();
    for n in 0..size.relationships {
        // One in a hundred starts at entry 0, as with the capital of an empire.
        let hub = n % 100 == 1;
        let source = entry_id(if hub { 0 } else { r.below(size.entries) });
        let target = entry_id(r.below(size.entries));
        let [a, b, c, d] = dates(r);
        insert
            .execute(params![
                id(3, n),
                "canon",
                source,
                target,
                a,
                b,
                c,
                d,
                false
            ])
            .unwrap();
        // One in fifty ends a year later in the alternate timeline, or never happens there.
        if n % 50 == 0 {
            let gone = n % 200 == 0;
            insert
                .execute(params![
                    id(3, n),
                    "alt",
                    source,
                    target,
                    a,
                    b,
                    c + YEAR,
                    d + YEAR,
                    gone
                ])
                .unwrap();
        }
    }
}

fn assertions(tx: &Connection, size: Size, r: &mut Random) {
    let mut insert = tx
        .prepare(
            "INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value, valid_from_lo,
               valid_from_hi, valid_to_lo, valid_to_hi, canon_status)
             VALUES (?1, 'canon', ?2, 'rank', ?3, ?4, ?5, ?6, ?7, 'canon')",
        )
        .unwrap();
    for n in 0..size.assertions {
        let [a, b, c, d] = dates(r);
        let entry = entry_id(r.below(size.entries));
        insert
            .execute(params![id(4, n), entry, n.to_string(), a, b, c, d])
            .unwrap();
    }
}
