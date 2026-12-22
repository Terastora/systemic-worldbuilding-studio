use std::collections::BTreeSet;

use proptest::prelude::*;
use rusqlite::{Connection, named_params};

use super::{Fact, resolved};
use crate::Universe;

const MIN: i64 = i64::MIN;
const MAX: i64 = i64::MAX;

struct World {
    universe: Universe,
    n: u32,
    /// Last, because Windows deletes no folder with an open database in it.
    _tmp: tempfile::TempDir,
}

impl World {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let universe = Universe::create(tmp.path(), "Test Universe").unwrap();
        let w = World {
            _tmp: tmp,
            universe,
            n: 0,
        };
        w.db()
            .execute(
                "INSERT INTO entity_type(id, key, name) VALUES ('person', 'person', 'Person')",
                [],
            )
            .unwrap();
        w.db()
            .execute(
                "INSERT INTO relationship_type(id, key, forward_label, inverse_label) VALUES ('rules', 'rules', 'rules', 'ruled by')",
                [],
            )
            .unwrap();
        w
    }
    fn db(&self) -> &Connection {
        &self.universe.conn
    }
    fn id(&mut self, prefix: &str) -> String {
        self.n += 1;
        format!("{prefix}{}", self.n)
    }
    fn timeline(&self, id: &str, parent: &str, diverges_at: i64) {
        self.db()
            .execute(
                "INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES (?1, ?1, 'alternate', ?2, ?3)",
                (id, parent, diverges_at),
            )
            .unwrap();
    }
    /// A new entity with a canon version existing from `from` onwards.
    fn entity(&mut self, name: &str, from: i64) -> String {
        let id = self.id("e");
        self.db()
            .execute(
                "INSERT INTO entity(id, type_id) VALUES (?1, 'person')",
                [&id],
            )
            .unwrap();
        self.version(&id, "canon", name, from, false);
        id
    }
    fn version(&self, entity: &str, timeline: &str, name: &str, from: i64, tombstone: bool) {
        self.db()
            .execute(
                "INSERT INTO entity_version(entity_id, timeline_id, name, exists_from_lo, exists_from_hi, tombstone)
                 VALUES (?1, ?2, ?3, ?4, ?4, ?5)",
                (entity, timeline, name, from, tombstone),
            )
            .unwrap();
    }
    fn rel(
        &self,
        lineage: &str,
        timeline: &str,
        source: &str,
        target: &str,
        from: i64,
        tombstone: bool,
    ) {
        self.db()
            .execute(
                "INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, valid_from_lo,
                   valid_from_hi, tombstone) VALUES (?1, ?2, 'rules', ?3, ?4, ?5, ?5, ?6)",
                (lineage, timeline, source, target, from, tombstone),
            )
            .unwrap();
    }
    fn assertion(
        &self,
        lineage: &str,
        timeline: &str,
        entity: &str,
        value: &str,
        from: i64,
        tombstone: bool,
    ) {
        self.db()
            .execute(
                "INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value, valid_from_lo,
                   valid_from_hi, tombstone) VALUES (?1, ?2, ?3, 'title', json_quote(?4), ?5, ?5, ?6)",
                (lineage, timeline, entity, value, from, tombstone),
            )
            .unwrap();
    }
    /// Visible names of entity `id` in timeline `tl` (zero or one).
    fn names(&self, tl: &str, id: &str) -> Vec<String> {
        let sql = format!(
            "SELECT name FROM ({})",
            resolved(Fact::Entity, "x.entity_id = :id")
        );
        let mut stmt = self.db().prepare(&sql).unwrap();
        stmt.query_map(named_params! {":tl": tl, ":id": id}, |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }
    /// Visible (lineage, timeline) of relationships in `tl`.
    fn rels(&self, tl: &str) -> BTreeSet<(String, String)> {
        let sql = format!(
            "SELECT lineage_id, timeline_id FROM ({})",
            resolved(Fact::Relationship, "1")
        );
        let mut stmt = self.db().prepare(&sql).unwrap();
        stmt.query_map(named_params! {":tl": tl}, |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }
    /// Visible assertion values for `entity` in `tl`.
    fn values(&self, tl: &str, entity: &str) -> BTreeSet<String> {
        let sql = format!(
            "SELECT value ->> '$' FROM ({})",
            resolved(Fact::Assertion, "x.entity_id = :e")
        );
        let mut stmt = self.db().prepare(&sql).unwrap();
        stmt.query_map(named_params! {":tl": tl, ":e": entity}, |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }
}

fn set(items: &[(&str, &str)]) -> BTreeSet<(String, String)> {
    items
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

#[test]
fn canon_rows_are_visible_in_canon() {
    let mut w = World::new();
    let ilse = w.entity("Ilse", 0);
    assert_eq!(w.names("canon", &ilse), ["Ilse"]);
}

#[test]
fn child_inherits_only_what_may_have_started_before_divergence() {
    let mut w = World::new();
    let early = w.entity("Early", 10);
    let late = w.entity("Late", 150);
    let edge = w.entity("Edge", 100);
    w.timeline("alt", "canon", 100);
    assert_eq!(w.names("alt", &early), ["Early"]);
    assert!(
        w.names("alt", &late).is_empty(),
        "started after the divergence"
    );
    assert!(
        w.names("alt", &edge).is_empty(),
        "start_lo == cutoff is not before it"
    );
    assert_eq!(w.names("canon", &late), ["Late"], "canon is unaffected");
}

#[test]
fn override_in_child_wins_and_canon_is_untouched() {
    let mut w = World::new();
    let ilse = w.entity("Ilse", 0);
    w.timeline("alt", "canon", 100);
    w.version(&ilse, "alt", "Ilse the Exile", 0, false);
    assert_eq!(w.names("alt", &ilse), ["Ilse the Exile"]);
    assert_eq!(w.names("canon", &ilse), ["Ilse"]);
}

#[test]
fn own_rows_are_visible_whatever_their_start() {
    let mut w = World::new();
    let ilse = w.entity("Ilse", 0);
    w.timeline("alt", "canon", 100);
    w.version(&ilse, "alt", "Ilse Reborn", 500, false);
    assert_eq!(w.names("alt", &ilse), ["Ilse Reborn"]);
}

// Extra case: a tombstone in the child also hides the record in the grandchild.
#[test]
fn tombstone_hides_in_child_and_grandchild() {
    let mut w = World::new();
    let ilse = w.entity("Ilse", 0);
    w.timeline("alt", "canon", 100);
    w.timeline("alt2", "alt", 120);
    w.version(&ilse, "alt", "Ilse", 0, true);
    assert!(w.names("alt", &ilse).is_empty());
    assert!(w.names("alt2", &ilse).is_empty());
}

// Extra case: a grandchild override brings back a record the child tombstoned.
#[test]
fn grandchild_override_is_visible() {
    let mut w = World::new();
    let ilse = w.entity("Ilse", 0);
    w.timeline("alt", "canon", 100);
    w.timeline("alt2", "alt", 120);
    w.version(&ilse, "alt", "Ilse", 0, true);
    w.version(&ilse, "alt2", "Ilse Returned", 0, false);
    assert_eq!(w.names("alt2", &ilse), ["Ilse Returned"]);
}

#[test]
fn cutoff_is_the_smallest_divergence_on_the_way_down() {
    let mut w = World::new();
    let mid = w.entity("Mid", 110);
    w.timeline("alt", "canon", 100);
    w.timeline("alt2", "alt", 200);
    // In alt2, the canon row is two levels up; the cutoff is min(200, 100) = 100, so it is not inherited.
    assert!(w.names("alt2", &mid).is_empty());
}

// Reviewer case (e): if the nearest version starts after the cutoff, older ancestor versions do not reappear.
#[test]
fn nearest_version_after_cutoff_hides_without_falling_back() {
    let mut w = World::new();
    let ilse = w.entity("Ilse", 10);
    w.timeline("alt", "canon", 100);
    w.version(&ilse, "alt", "Ilse Later", 150, false);
    w.timeline("alt2", "alt", 120);
    assert_eq!(w.names("alt", &ilse), ["Ilse Later"]);
    assert!(
        w.names("alt2", &ilse).is_empty(),
        "the canon row must not reappear"
    );
}

// Reviewer cases (c), (d): timeline integrity.
#[test]
fn timelines_need_divergence_and_cannot_be_rewired() {
    let w = World::new();
    let no_divergence = w.db().execute(
        "INSERT INTO timeline(id, name, kind, parent_id) VALUES ('x', 'x', 'alternate', 'canon')",
        [],
    );
    assert!(
        no_divergence.is_err(),
        "alternate without a divergence point"
    );
    let self_parent =
        w.db().execute("INSERT INTO timeline(id, name, kind, parent_id, diverges_at) VALUES ('y', 'y', 'alternate', 'y', 1)", []);
    assert!(self_parent.is_err(), "own parent");
    w.timeline("alt", "canon", 100);
    assert!(
        w.db()
            .execute("UPDATE timeline SET diverges_at = 5 WHERE id = 'alt'", [])
            .is_err()
    );
    assert!(
        w.db()
            .execute("UPDATE timeline SET parent_id = 'alt' WHERE id = 'alt'", [])
            .is_err()
    );
}

// Reviewer cases 2 and R6: NULL bounds and inconsistent intervals are rejected.
#[test]
fn interval_bounds_are_never_null_or_inverted() {
    let mut w = World::new();
    let ilse = w.entity("Ilse", 0);
    let db = w.db();
    let null_bound = db.execute(
        "INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value, valid_from_lo)
         VALUES ('a', 'canon', ?1, 'f', '1', NULL)",
        [&ilse],
    );
    assert!(null_bound.is_err());
    let inverted = db.execute(
        "INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value, valid_from_lo, valid_from_hi)
         VALUES ('b', 'canon', ?1, 'f', '1', 10, 5)",
        [&ilse],
    );
    assert!(inverted.is_err());
    let latest_start_after_latest_end = db.execute(
        "INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value,
           valid_from_lo, valid_from_hi, valid_to_lo, valid_to_hi) VALUES ('c', 'canon', ?1, 'f', '1', 0, 200, 0, 50)",
        [&ilse],
    );
    assert!(latest_start_after_latest_end.is_err());
    let unbounded = db.execute(
        "INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value, valid_from_lo, valid_from_hi,
           valid_to_lo, valid_to_hi) VALUES ('d', 'canon', ?1, 'f', '1', ?2, ?2, ?3, ?3)",
        (&ilse, MIN, MAX),
    );
    assert!(unbounded.is_ok());
}

// Rule 7 / re-verification finding R1.
#[test]
fn relationships_need_both_participants_in_the_timeline() {
    let mut w = World::new();
    let queen = w.entity("Ilse", 0);
    let realm = w.entity("Vael", 0);
    let heir = w.entity("Heir", 130);
    w.rel("reign", "canon", &queen, &realm, 50, false);
    w.rel("heir-of", "canon", &heir, &queen, MIN, false); // undated, so inherited everywhere
    w.timeline("alt", "canon", 125); // the heir is born after this divergence
    w.timeline("alt2", "canon", 140);
    w.version(&queen, "alt2", "Ilse", 0, true); // the queen does not exist in alt2
    assert_eq!(
        w.rels("canon"),
        set(&[("heir-of", "canon"), ("reign", "canon")])
    );
    assert_eq!(w.rels("alt"), set(&[("reign", "canon")]));
    assert_eq!(w.rels("alt2"), set(&[]));
}

#[test]
fn relationship_and_assertion_overrides_and_tombstones() {
    let mut w = World::new();
    let queen = w.entity("Ilse", 0);
    let realm = w.entity("Vael", 0);
    w.rel("reign", "canon", &queen, &realm, 50, false);
    w.assertion("title", "canon", &queen, "Queen", 50, false);
    w.timeline("alt", "canon", 100);
    w.rel("reign", "alt", &queen, &realm, 50, true);
    w.assertion("title", "alt", &queen, "Regent", 50, false);
    assert_eq!(w.rels("alt"), set(&[]));
    assert_eq!(
        w.values("alt", &queen),
        BTreeSet::from(["Regent".to_string()])
    );
    assert_eq!(
        w.values("canon", &queen),
        BTreeSet::from(["Queen".to_string()])
    );
}

// Reviewer case 3a (M0 review log): child override + grandchild tombstone.
#[test]
fn review_3a_grandchild_tombstone_of_a_child_override() {
    let mut w = World::new();
    let ilse = w.entity("Ilse", 0);
    w.timeline("alt", "canon", 100);
    w.timeline("alt2", "alt", 120);
    w.version(&ilse, "alt", "Ilse the Exile", 0, false);
    w.version(&ilse, "alt2", "Ilse the Exile", 0, true);
    assert!(w.names("alt2", &ilse).is_empty());
    assert_eq!(w.names("alt", &ilse), ["Ilse the Exile"]);
    assert_eq!(w.names("canon", &ilse), ["Ilse"]);
}

// Reviewer case 3b: child and grandchild both override; exactly one row, the grandchild's.
#[test]
fn review_3b_one_row_per_record_when_two_levels_override() {
    let mut w = World::new();
    let ilse = w.entity("Ilse", 0);
    w.timeline("alt", "canon", 100);
    w.timeline("alt2", "alt", 120);
    w.version(&ilse, "alt", "Ilse the Exile", 0, false);
    w.version(&ilse, "alt2", "Ilse the Returned", 0, false);
    assert_eq!(w.names("alt2", &ilse), ["Ilse the Returned"]);
    w.rel("reign", "canon", &ilse, &ilse, 0, false);
    w.rel("reign", "alt", &ilse, &ilse, 10, false);
    w.rel("reign", "alt2", &ilse, &ilse, 20, false);
    assert_eq!(w.rels("alt2"), set(&[("reign", "alt2")]));
}

// Spike test_entity_overlays_keep_identity: an entity that exists only in an alternate timeline.
#[test]
fn entity_only_in_an_alternate_timeline() {
    let mut w = World::new();
    let queen = w.entity("Ilse", 0);
    w.timeline("alt", "canon", 100);
    let pretender = w.id("e");
    w.db()
        .execute(
            "INSERT INTO entity(id, type_id, home_timeline_id) VALUES (?1, 'person', 'alt')",
            [&pretender],
        )
        .unwrap();
    w.version(&pretender, "alt", "Pretender", 150, false);
    w.rel("claim", "alt", &pretender, &queen, 150, false);
    assert_eq!(w.names("alt", &pretender), ["Pretender"]);
    assert!(w.names("canon", &pretender).is_empty());
    assert_eq!(w.rels("alt"), set(&[("claim", "alt")]));
    assert_eq!(w.rels("canon"), set(&[]));
}

// Rule 5: an inherited row keeps its recorded end dates.
#[test]
fn inherited_rows_keep_their_end_dates() {
    let mut w = World::new();
    let ilse = w.entity("Ilse", 0);
    w.db()
        .execute(
            "UPDATE entity_version SET exists_to_lo = 300, exists_to_hi = 310 WHERE entity_id = ?1",
            [&ilse],
        )
        .unwrap();
    w.timeline("alt", "canon", 100);
    let sql = format!(
        "SELECT exists_to_lo, exists_to_hi FROM ({})",
        resolved(Fact::Entity, "x.entity_id = :id")
    );
    let ends: (i64, i64) = w
        .db()
        .query_row(&sql, named_params! {":tl": "alt", ":id": ilse}, |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(ends, (300, 310));
}

// Review I3: the nearer-version check must not be narrowed by the caller's filter. A child re-points a
// relationship from A to B, or moves an assertion to another field: the canon row must not leak back.
#[test]
fn filters_apply_after_resolution() {
    let mut w = World::new();
    let a = w.entity("A", 0);
    let b = w.entity("B", 0);
    let realm = w.entity("Vael", 0);
    w.rel("reign", "canon", &a, &realm, 0, false);
    w.assertion("t1", "canon", &a, "Queen", 0, false);
    w.timeline("alt", "canon", 100);
    w.rel("reign", "alt", &b, &realm, 0, false);
    w.db()
        .execute(
            "INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value) VALUES ('t1', 'alt', ?1, 'epithet', '\"Queen\"')",
            [&a],
        )
        .unwrap();
    let by_source = format!(
        "SELECT lineage_id FROM ({})",
        resolved(Fact::Relationship, "x.source_id = :id")
    );
    let n = |id: &str| {
        w.db()
            .prepare(&by_source)
            .unwrap()
            .query_map(named_params! {":tl": "alt", ":id": id}, |r| {
                r.get::<_, String>(0)
            })
            .unwrap()
            .count()
    };
    assert_eq!(n(&a), 0, "the canon row re-pointed in alt must not leak");
    assert_eq!(n(&b), 1);
    let by_field = format!(
        "SELECT lineage_id FROM ({})",
        resolved(
            Fact::Assertion,
            "x.entity_id = :id AND x.field_key = 'title'"
        )
    );
    let titles = w
        .db()
        .prepare(&by_field)
        .unwrap()
        .query_map(named_params! {":tl": "alt", ":id": a}, |r| {
            r.get::<_, String>(0)
        })
        .unwrap()
        .count();
    assert_eq!(titles, 0, "the assertion moved to another field in alt");
}

// Property test: the SQL agrees with a direct model of the rules on random timeline trees.
#[derive(Debug, Clone)]
struct Case {
    /// parent index (into earlier timelines; 0 = canon) and divergence point, per alternate timeline
    timelines: Vec<(usize, i64)>,
    /// (lineage, timeline index, start, tombstone)
    rows: Vec<(u8, usize, i64, bool)>,
}

fn case() -> impl Strategy<Value = Case> {
    (1usize..6)
        .prop_flat_map(|n| {
            let timelines = (0..n.saturating_sub(1))
                .map(|i| (0..=i, 0i64..100))
                .collect::<Vec<_>>();
            let rows = prop::collection::vec(
                (0u8..6, 0..n, -20i64..140, prop::bool::weighted(0.2)),
                0..30,
            );
            (timelines, rows)
        })
        .prop_map(|(timelines, rows)| Case { timelines, rows })
}

fn tl_name(i: usize) -> String {
    if i == 0 {
        "canon".into()
    } else {
        format!("t{i}")
    }
}

/// Direct model of rules 1-6 for one requested timeline.
fn model(case: &Case, requested: usize) -> BTreeSet<(String, String)> {
    // chain of (timeline index, cutoff) from the requested timeline upward
    let mut chain = vec![(requested, None::<i64>)];
    let (mut at, mut cutoff) = (requested, None::<i64>);
    while at != 0 {
        let (parent, diverges) = case.timelines[at - 1];
        cutoff = Some(cutoff.map_or(diverges, |c| c.min(diverges)));
        chain.push((parent, cutoff));
        at = parent;
    }
    let mut rows: std::collections::BTreeMap<(u8, usize), (i64, bool)> = Default::default();
    for &(lineage, tl, start, tomb) in &case.rows {
        rows.entry((lineage, tl)).or_insert((start, tomb)); // first wins, as the unique insert below
    }
    let mut out = BTreeSet::new();
    for lineage in 0u8..6 {
        if let Some(&(tl, cut)) = chain
            .iter()
            .find(|(tl, _)| rows.contains_key(&(lineage, *tl)))
        {
            let (start, tomb) = rows[&(lineage, tl)];
            if !tomb && cut.is_none_or(|c| start < c) {
                out.insert((format!("L{lineage}"), tl_name(tl)));
            }
        }
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]
    #[test]
    fn resolution_matches_the_model(case in case()) {
        let mut w = World::new();
        let e = w.entity("Subject", MIN);
        for (i, &(parent, diverges)) in case.timelines.iter().enumerate() {
            w.timeline(&tl_name(i + 1), &tl_name(parent), diverges);
        }
        let mut seen = BTreeSet::new();
        for &(lineage, tl, start, tomb) in &case.rows {
            if seen.insert((lineage, tl)) {
                w.assertion(&format!("L{lineage}"), &tl_name(tl), &e, "v", start, tomb);
            }
        }
        let sql = format!("SELECT lineage_id, timeline_id FROM ({})", resolved(Fact::Assertion, "1"));
        for requested in 0..=case.timelines.len() {
            let mut stmt = w.db().prepare(&sql).unwrap();
            let got: BTreeSet<(String, String)> = stmt
                .query_map(named_params! {":tl": tl_name(requested)}, |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            prop_assert_eq!(got, model(&case, requested), "timeline {}", tl_name(requested));
        }
    }
}
