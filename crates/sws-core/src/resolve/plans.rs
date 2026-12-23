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
WITH RECURSIVE k(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM k WHERE i < 9)
INSERT INTO entity_type(id, key, name) SELECT 'type' || i, 'type' || i, 'Type ' || i FROM k;
INSERT INTO relationship_type(id, key, forward_label, inverse_label) VALUES ('knows', 'knows', 'knows', 'known by');
INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('alt', 'Alt', 'alternate', 'canon', 5000);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {ENTITIES})
INSERT INTO entity(id, type_id) SELECT 'e' || i, 'type' || (i % 10) FROM n;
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
WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 499)
INSERT INTO folder(id, name, parent_id) SELECT 'f' || i, 'Folder ' || i, iif(i < 20, NULL, 'f' || (i / 20)) FROM n;
INSERT INTO entity_folder(entity_id, folder_id)
  SELECT id, 'f' || (CAST(substr(id, 2) AS INTEGER) % 500) FROM entity WHERE type_id <> 'type0';
INSERT INTO asset SELECT printf('%064d', substr(id, 2)), 'png', 'x.png', 1, 1, 1 FROM entity;
INSERT INTO attachment(entity_id, sha256, name, position)
  SELECT id, printf('%064d', substr(id, 2)), 'x.png', 0 FROM entity;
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
        (":type", "type3"),
        (":types", "[\"type3\", \"type4\"]"),
        (":ids", "[\"e5000\", \"e7\"]"),
        (":text", "Person"),
        (":tag", "coast"),
        (":status", "canon"),
        (":key", "title"),
        (":kind", "knows"),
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

/// Plan lines that would not scale.
/// Small by construction, and named with reserved aliases only `resolve` uses:
/// - the timeline chain (`chain_c`, `chain_c2`: one row per ancestor);
/// - the timeline table (`chain_t`, `timeline`).
///
/// Flagged:
/// - any other AUTOMATIC index or SCAN;
/// - sweeping a whole timeline through a `*_timeline_idx`.
///
/// `whole_table` exempts a query whose answer is its whole table (only on `x`).
fn violations(lines: &[String], whole_table: bool) -> Vec<String> {
    // Small tables, and subquery results (already narrowed by their own indexed lookups).
    let small = |alias: &str| {
        matches!(
            alias,
            "chain_c" | "chain_c2" | "chain_t" | "chain_f" | "timeline"
        ) || alias.starts_with("(subquery")
    };
    lines
        .iter()
        .filter(|line| {
            let alias = line.split_whitespace().nth(1).unwrap_or("");
            let exempt = small(alias) || (whole_table && alias == "x");
            let automatic = line.contains("AUTOMATIC") && !small(alias);
            let scan = line.starts_with("SCAN ") && !exempt && !line.contains("VIRTUAL TABLE");
            let sweep = line.contains("_timeline_idx") && !exempt;
            automatic || scan || sweep
        })
        .cloned()
        .collect()
}

#[test]
fn guard_flags_sweeps_and_unknown_aliases() {
    let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        violations(
            &lines(&["SEARCH x USING INDEX rel_timeline_idx (timeline_id=?)"]),
            false
        )
        .len(),
        1
    );
    assert_eq!(
        violations(
            &lines(&["SEARCH c USING AUTOMATIC COVERING INDEX (id=?)"]),
            false
        )
        .len(),
        1
    );
    assert_eq!(violations(&lines(&["SCAN t"]), false).len(), 1);
    assert!(
        violations(
            &lines(&[
                "SEARCH chain_c2 USING AUTOMATIC COVERING INDEX (id=?)",
                "SCAN chain_t"
            ]),
            false
        )
        .is_empty()
    );
}

#[test]
fn core_queries_use_indexes_at_scale() {
    let tmp = tempfile::tempdir().unwrap();
    let u = Universe::create(tmp.path(), "Plans").unwrap();
    fixture(&u.conn);
    for (name, sql) in queries() {
        let lines = plan(&u.conn, &sql);
        // Listing every link target is a whole-timeline read by design (see the shortcut in link_targets), and
        // here every relationship is of the one kind.
        let whole_table = [
            "whole timeline",
            "entry link targets",
            "relationships of a kind",
            "some relationships of a kind",
            "entries in no folder",
            "search in no folder",
            "entries with their folders",
        ];
        let bad = violations(&lines, whole_table.contains(&name));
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
        (
            "backlinks of an entry",
            resolved(
                Fact::Entity,
                "x.entity_id <> :id AND x.vid IN (
                   SELECT CAST(r.source_id AS INTEGER) FROM reference r WHERE r.source_kind = 'entity_version' AND r.target_id = :id)",
            ),
        ),
        (
            "entries of a type",
            resolved(
                Fact::Entity,
                "NOT EXISTS (SELECT 1 FROM entity a WHERE a.id = x.entity_id AND a.archived_at IS NOT NULL)
                 AND x.entity_id IN (SELECT id FROM entity WHERE type_id = :type)",
            ),
        ),
        ("relationships by source", resolved(Fact::Relationship, "x.source_id = :id")),
        ("relationships of a visible entry", super::resolved_from("source_id", "x.source_id = :id")),
        ("relationships by target", resolved(Fact::Relationship, "x.target_id = :id")),
        ("ties that start at an entry", crate::relationships::graph::ties_sql("source_id")),
        ("ties that end at an entry", crate::relationships::graph::ties_sql("target_id")),
        ("assertions by entity and field", resolved(Fact::Assertion, "x.entity_id = :id AND x.field_key = :f")),
        ("relationships of a kind at the ends of some", crate::relationships::of_kind_among_sql("target_id", true)),
        ("the same, whatever the other ends", crate::relationships::of_kind_among_sql("source_id", false)),
        ("some relationships of a kind", crate::relationships::some_of_kind_sql()),
        ("a step along a kind", crate::relationships::step_sql("source_id", "target_id")),
        ("a step back along a kind", crate::relationships::step_sql("target_id", "source_id")),
        ("one relationship", resolved(Fact::Relationship, "x.lineage_id = :id")),
        ("relationships of a kind", resolved(Fact::Relationship, "x.type_id = :kind")),
        ("relationships taken out here", crate::relationships::REMOVED_SQL.into()),
        ("history of an entry's relationships", crate::relationships::LOG_SQL.into()),
        ("backlinks", "SELECT source_kind, source_id FROM reference WHERE target_id = :id".into()),
        (
            "history of a record",
            "SELECT op, state FROM revision WHERE record_kind = 'entity_version' AND record_key = :k ORDER BY seq"
                .into(),
        ),
        ("history of an entry", crate::history::ROWS_SQL.into()),
        ("full-text search", "SELECT rowid FROM entity_fts WHERE entity_fts MATCH :q".into()),
        ("entry link targets of a type", crate::entries::link_targets_sql(true)),
        ("entry link targets", crate::entries::link_targets_sql(false)),
        ("archived entries of a type", crate::entries::archived_sql()),
        ("entries of a folder", crate::folders::folder_entries_sql()),
        ("entries in no folder", crate::folders::unfiled_sql()),
        ("entries with their folders", crate::folders::filed_sql(crate::browse::SUMMARY_COLUMNS)),
        ("attachments of an entry", crate::attachments::LIST_SQL.into()),
        ("live link targets", crate::browse::links_sql(false)),
        ("archived link targets", crate::browse::links_sql(true)),
        ("links of an entry's fields", crate::browse::FIELD_LINKS_SQL.into()),
        ("entries a calculation reads", crate::calculated::linked_sql()),
        ("find entries", crate::browse::find_sql(false)),
        ("find entries of some types", crate::browse::find_sql(true)),
        ("search by words", crate::search::candidates_sql(&[":q"])),
        (
            "search by all filters",
            crate::search::candidates_sql(&[":q", ":types", ":tag", ":status", ":key"]),
        ),
        ("search by type", crate::search::candidates_sql(&[":types"])),
        ("search by tag", crate::search::candidates_sql(&[":tag"])),
        ("search by folder", crate::search::candidates_sql(&[":folder"])),
        ("search in no folder", crate::search::candidates_sql(&[crate::search::UNFILED])),
        ("texts linking to an entry", crate::entries::linking_texts_sql()),
        ("referrers of an entry", crate::entries::referrers_sql()),
    ]
}
