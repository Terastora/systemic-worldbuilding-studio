//! Query-plan guards (issue #6): at 10,000 entities and 100,000 relationships, the core queries must use
//! indexes. A full SCAN of a large table, or an AUTOMATIC (per-query) index, fails the test.
//! M0 history: a missing covering index made SQLite build an AUTOMATIC index and traversal went from
//! 0.2 ms to ~800 ms.

use rusqlite::Connection;

use super::{Fact, resolved};
use crate::Universe;

const ENTITIES: i64 = 10_000;
const RELATIONSHIPS: i64 = 100_000;

/// Canon world plus an alternate timeline with overrides and tombstones, then ANALYZE.
fn fixture(conn: &Connection) {
    conn.execute_batch(&format!(
        "BEGIN;
INSERT INTO entity_type(id, key, name) VALUES ('person', 'person', 'Person');
INSERT INTO relationship_type(id, key, forward_label, inverse_label) VALUES ('knows', 'knows', 'knows', 'known by');
INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 5000);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {ENTITIES})
INSERT INTO entity(id, type_id) SELECT 'e' || i, 'person' FROM n;
INSERT INTO entity_version(entity_id, timeline_id, name, exists_from_lo, exists_from_hi, canon_status)
  SELECT id, 'canon', 'Person ' || substr(id, 2), CAST(substr(id, 2) AS INTEGER), CAST(substr(id, 2) AS INTEGER), 'canon'
  FROM entity;
INSERT INTO entity_version(entity_id, timeline_id, name, tombstone)
  SELECT id, 'alt', 'Alt ' || substr(id, 2), CAST(substr(id, 2) AS INTEGER) % 20 = 0
  FROM entity WHERE CAST(substr(id, 2) AS INTEGER) % 10 = 0;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {RELATIONSHIPS})
INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, valid_from_lo, valid_from_hi,
                         canon_status)
  SELECT 'r' || i, 'canon', 'knows', 'e' || (1 + i % {ENTITIES}), 'e' || (1 + (i * 7919) % {ENTITIES}), i % 9000,
         i % 9000, 'canon' FROM n;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {ENTITIES})
INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value, valid_from_lo, valid_from_hi)
  SELECT 'a' || i, 'canon', 'e' || i, 'title', '\"Lord\"', i, i FROM n;
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {ENTITIES})
INSERT INTO reference(source_kind, source_id, target_id, kind)
  SELECT 'entity_version', i, 'e' || (1 + (i * 31) % {ENTITIES}), 'body_link' FROM n;
COMMIT;
ANALYZE;"
    ))
    .unwrap();
}

fn plan(conn: &Connection, sql: &str) -> Vec<String> {
    let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    // Realistic values, in case the planner's statistics take bound values into account.
    for (name, value) in [
        (":tl", "alt"),
        (":id", "e5000"),
        (":f", "title"),
        (":k", "42"),
        (":q", "Person"),
    ] {
        if let Some(i) = stmt.parameter_index(name).unwrap() {
            stmt.raw_bind_parameter(i, value).unwrap();
        }
    }
    let mut rows = stmt.raw_query();
    let mut out = Vec::new();
    while let Some(row) = rows.next().unwrap() {
        out.push(row.get::<_, String>(3).unwrap());
    }
    out
}

#[test]
#[ignore]
fn print_plans() {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create(tmp.path(), "Plans").unwrap();
    fixture(&u.conn);
    for (name, sql) in queries() {
        println!("== {name}");
        for line in plan(&u.conn, &sql) {
            println!("   {line}");
        }
    }
}

/// Plan lines that would not scale. Small by construction: the timeline chain (`c`, `c2`, one row per
/// ancestor) and the timeline table (`t`). `scan_ok` exempts a query whose answer is its whole table.
fn violations(lines: &[String], scan_ok: bool) -> Vec<String> {
    let small = |alias: &str| matches!(alias, "c" | "c2" | "t" | "timeline");
    lines
        .iter()
        .filter(|line| {
            let alias = line.split_whitespace().nth(1).unwrap_or("");
            let automatic = line.contains("AUTOMATIC") && !small(alias);
            let scan = line.starts_with("SCAN ")
                && !small(alias)
                && !line.contains("VIRTUAL TABLE")
                && !(scan_ok && alias == "x");
            automatic || scan
        })
        .cloned()
        .collect()
}

#[test]
fn core_queries_use_indexes_at_scale() {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create(tmp.path(), "Plans").unwrap();
    fixture(&u.conn);
    for (name, sql) in queries() {
        let lines = plan(&u.conn, &sql);
        let bad = violations(&lines, name == "whole timeline");
        assert!(bad.is_empty(), "{name}: {bad:?}\nfull plan: {lines:#?}");
    }
    // The guard itself: without the covering source index, the same query must be flagged.
    u.conn
        .execute_batch("DROP INDEX rel_source_idx; ANALYZE;")
        .unwrap();
    let sql = resolved(Fact::Relationship, "x.source_id = :id");
    assert!(!violations(&plan(&u.conn, &sql), false).is_empty());
}

/// The core queries later services build on.
fn queries() -> Vec<(&'static str, String)> {
    vec![
        ("entity by id", resolved(Fact::Entity, "x.entity_id = :id")),
        ("whole timeline", resolved(Fact::Entity, "1")),
        ("relationships by source", resolved(Fact::Relationship, "x.source_id = :id")),
        ("relationships by target", resolved(Fact::Relationship, "x.target_id = :id")),
        ("assertions by entity and field", resolved(Fact::Assertion, "x.entity_id = :id AND x.field_key = :f")),
        ("backlinks", "SELECT source_kind, source_id FROM reference WHERE target_id = :id".into()),
        (
            "history of a record",
            "SELECT op, state FROM revision WHERE record_kind = 'entity_version' AND record_key = :k ORDER BY seq"
                .into(),
        ),
        ("full-text search", "SELECT rowid FROM entity_fts WHERE entity_fts MATCH :q".into()),
    ]
}
