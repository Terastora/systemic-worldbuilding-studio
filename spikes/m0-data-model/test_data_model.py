"""M0 feasibility spike (THROWAWAY): executes the provisional data model against real SQLite.

Run:  python -m unittest discover -s spikes/m0-data-model -v
Needs only the Python standard library (sqlite3 with JSON1 + FTS5).
Python is used here because it is stack-neutral; production code will not be Python (see ADR-0002).
"""
import json
import os
import random
import sqlite3
import time
import unittest
import uuid

HERE = os.path.dirname(os.path.abspath(__file__))
YEAR = 365 * 24 * 3600  # spike convenience: a "year" of ticks; real calendars are data (ADR-0006)


def uuid7() -> str:
    ms = time.time_ns() // 1_000_000
    rand = int.from_bytes(os.urandom(10), "big")
    value = (ms << 80) | (0x7 << 76) | ((rand >> 68) << 64) | (0b10 << 62) | (rand & ((1 << 62) - 1))
    return str(uuid.UUID(int=value))


def y(n):  # exact year -> tick
    return n * YEAR


# --- Queries under test (candidates for the production query layer) -----------------------------

# Records visible in a timeline: own records + ancestors' records that began before the divergence
# point, minus records overridden/tombstoned closer to the requested timeline.
VISIBLE_RELATIONSHIPS = """
WITH RECURSIVE chain(id, depth, cutoff) AS (
  SELECT id, 0, NULL FROM timeline WHERE id = :tl
  UNION ALL
  SELECT t.parent_id, c.depth + 1,
         CASE WHEN c.cutoff IS NULL THEN t.diverges_at ELSE min(c.cutoff, t.diverges_at) END
  FROM chain c JOIN timeline t ON t.id = c.id WHERE t.parent_id IS NOT NULL
)
SELECT r.* FROM relationship r JOIN chain c ON r.timeline_id = c.id
WHERE r.tombstone = 0
  AND (c.cutoff IS NULL OR r.valid_from_lo IS NULL OR r.valid_from_lo < c.cutoff)
  AND NOT EXISTS (SELECT 1 FROM relationship o JOIN chain c2 ON o.timeline_id = c2.id
                  WHERE o.overrides_id = r.id AND c2.depth < c.depth)
"""

# Interval semantics: 'definite' = true for every reading of the uncertain dates, 'possible' = for some.
AS_OF = {
    "definite": "(valid_from_hi IS NULL OR valid_from_hi <= :t) AND (valid_to_lo IS NULL OR valid_to_lo > :t)",
    "possible": "(valid_from_lo IS NULL OR valid_from_lo <= :t) AND (valid_to_hi IS NULL OR valid_to_hi > :t)",
}


def relationships_as_of(db, tl, t, mode="definite", type_key=None, objective_only=True):
    sql = f"SELECT v.id, v.source_id, v.target_id FROM ({VISIBLE_RELATIONSHIPS}) v WHERE {AS_OF[mode]}"
    params = {"tl": tl, "t": t}
    if objective_only:
        sql += " AND v.perspective_id IS NULL"
    if type_key:
        sql += " AND v.type_id = (SELECT id FROM relationship_type WHERE key = :k)"
        params["k"] = type_key
    return db.execute(sql, params).fetchall()


def attribute_as_of(db, entity_id, field, t):
    row = db.execute(
        f"""SELECT value FROM assertion WHERE entity_id = :e AND field_key = :f AND timeline_id = 'canon'
            AND perspective_id IS NULL AND {AS_OF['definite']} ORDER BY valid_from_lo DESC LIMIT 1""",
        {"e": entity_id, "f": field, "t": t},
    ).fetchone()
    if row:
        return json.loads(row[0])
    (attrs,) = db.execute("SELECT attributes FROM entity WHERE id = ?", (entity_id,)).fetchone()
    return json.loads(attrs).get(field)


REACHABLE = """
WITH RECURSIVE reach(id, depth, path) AS (
  SELECT :start, 0, '/' || :start || '/'
  UNION ALL
  SELECT r.target_id, reach.depth + 1, reach.path || r.target_id || '/'
  FROM reach JOIN relationship r ON r.source_id = reach.id
  WHERE r.type_id = (SELECT id FROM relationship_type WHERE key = :k)
    AND reach.depth < :max AND instr(reach.path, '/' || r.target_id || '/') = 0
)
SELECT id, min(depth) FROM reach WHERE depth > 0 GROUP BY id
"""

# Continuity: relationship start vs participant lifespan, using interval bounds.
LIFESPAN_CHECK = """
SELECT r.id, e.id,
  CASE WHEN r.valid_from_hi < e.exists_from_lo OR r.valid_from_lo >= e.exists_to_hi THEN 'error'
       WHEN r.valid_from_lo < e.exists_from_hi OR r.valid_from_hi > e.exists_to_lo THEN 'warning'
  END AS severity
FROM relationship r JOIN entity e ON e.id = r.source_id
WHERE r.perspective_id IS NULL AND r.valid_from_lo IS NOT NULL AND e.exists_from_lo IS NOT NULL
  AND severity IS NOT NULL
"""


class Universe:
    """Minimal test helper; not a model of the production service layer."""

    def __init__(self):
        self.db = sqlite3.connect(":memory:")
        self.db.execute("PRAGMA foreign_keys = ON")
        with open(os.path.join(HERE, "schema.sql"), encoding="utf-8") as f:
            self.db.executescript(f.read())
        self.types, self.rtypes = {}, {}

    def entity_type(self, key, fields, parent=None):
        tid = uuid7()
        self.db.execute(
            "INSERT INTO entity_type(id, key, name, parent_type_id, schema_json) VALUES (?,?,?,?,?)",
            (tid, key, key.title(), self.types.get(parent), json.dumps({"fields": fields})),
        )
        self.types[key] = tid
        return tid

    def rel_type(self, key, fwd, inv, acyclic=0):
        rid = uuid7()
        self.db.execute(
            "INSERT INTO relationship_type(id, key, forward_label, inverse_label, acyclic) VALUES (?,?,?,?,?)",
            (rid, key, fwd, inv, acyclic),
        )
        self.rtypes[key] = rid
        return rid

    def entity(self, type_key, name, attrs=None, exists=None, body="", status="canon", timeline="canon"):
        eid = uuid7()
        f_lo, f_hi, t_lo, t_hi = exists or (None, None, None, None)
        self.db.execute(
            """INSERT INTO entity(id, type_id, name, body_md, attributes, canon_status, timeline_id,
               exists_from_lo, exists_from_hi, exists_to_lo, exists_to_hi) VALUES (?,?,?,?,?,?,?,?,?,?,?)""",
            (eid, self.types[type_key], name, body, json.dumps(attrs or {}), status, timeline, f_lo, f_hi, t_lo, t_hi),
        )
        return eid

    def rel(self, key, src, dst, frm=(None, None), to=(None, None), timeline="canon", overrides=None,
            tombstone=0, perspective=None):
        rid = uuid7()
        self.db.execute(
            """INSERT INTO relationship(id, type_id, source_id, target_id, valid_from_lo, valid_from_hi,
               valid_to_lo, valid_to_hi, canon_status, timeline_id, overrides_id, tombstone, perspective_id)
               VALUES (?,?,?,?,?,?,?,?,'canon',?,?,?,?)""",
            (rid, self.rtypes[key], src, dst, frm[0], frm[1], to[0], to[1], timeline, overrides, tombstone, perspective),
        )
        return rid


class DataModelTests(unittest.TestCase):
    def setUp(self):
        self.u = Universe()
        u = self.u
        u.entity_type("character", [{"key": "title", "type": "text"}])
        u.entity_type("polity", [{"key": "population", "type": "number", "indexed": True}])
        u.entity_type("corporate_state", [{"key": "shareholders", "type": "number"}], parent="polity")
        u.entity_type("technology", [])
        u.entity_type("chronicle", [])
        u.rel_type("rules", "rules", "ruled by")
        u.rel_type("requires", "requires", "required by", acyclic=1)

    # 1. Custom schemas are data: a new category needs no DDL, and JSON fields are queryable + indexable.
    def test_custom_type_without_ddl_and_indexed_json_field(self):
        u = self.u
        tables_before = u.db.execute("SELECT count(*) FROM sqlite_master WHERE type='table'").fetchone()
        u.entity_type("dream_realm", [{"key": "lucidity", "type": "enum", "values": ["dim", "vivid"]}])
        u.entity("dream_realm", "The Shallows", {"lucidity": "vivid"})
        self.assertEqual(tables_before, u.db.execute("SELECT count(*) FROM sqlite_master WHERE type='table'").fetchone())

        for i in range(200):
            u.entity("polity", f"Polity {i}", {"population": i * 1000})
        # Application creates an expression index when a field is marked "indexed".
        u.db.execute("CREATE INDEX ix_polity_population ON entity(json_extract(attributes, '$.population'))")
        q = "SELECT count(*) FROM entity WHERE json_extract(attributes, '$.population') > 150000"
        self.assertEqual(u.db.execute(q).fetchone()[0], 49)
        plan = " ".join(r[-1] for r in u.db.execute("EXPLAIN QUERY PLAN " + q))
        self.assertIn("ix_polity_population", plan)

    # 2. Persistent ids: renaming never breaks references; referenced entities cannot be silently deleted.
    def test_rename_keeps_references_and_delete_is_restricted(self):
        u = self.u
        emperor = u.entity("character", "Aurel")
        empire = u.entity("polity", "Avallia", body=f"Founded by [the first emperor](swu://entity/{emperor}).")
        u.db.execute("INSERT INTO reference(source_id, target_id, kind) VALUES (?,?, 'body_link')", (empire, emperor))
        u.rel("rules", emperor, empire)
        u.db.execute("UPDATE entity SET name = 'Aurel the Elder' WHERE id = ?", (emperor,))
        backlinks = u.db.execute(
            "SELECT e.name FROM reference r JOIN entity e ON e.id = r.source_id WHERE r.target_id = ?", (emperor,)
        ).fetchall()
        self.assertEqual(backlinks, [("Avallia",)])
        with self.assertRaises(sqlite3.IntegrityError):
            u.db.execute("DELETE FROM entity WHERE id = ?", (emperor,))

    # 3. Revision history (transaction time) is captured for every update.
    def test_revision_log(self):
        u = self.u
        e = u.entity("character", "Mira", {"title": "Scribe"})
        u.db.execute("UPDATE entity SET attributes = json_set(attributes, '$.title', 'Archivist') WHERE id = ?", (e,))
        u.db.execute("UPDATE entity SET name = 'Mira of Tal' WHERE id = ?", (e,))
        states = [json.loads(s) for (s,) in u.db.execute(
            "SELECT prior_state FROM revision WHERE record_id = ? ORDER BY seq", (e,))]
        self.assertEqual([s["attributes"]["title"] for s in states], ["Scribe", "Archivist"])
        self.assertEqual(states[1]["name"], "Mira")

    # 4. Full-text search covers names, aliases and body text, including diacritics folding.
    def test_full_text_search(self):
        u = self.u
        e = u.entity("polity", "Kesh Dominion", body="A river empire known for its glass archives.")
        u.db.execute("INSERT INTO entity_alias VALUES (?, 'Kêshar')", (e,))
        hit = lambda q: [r[0] for r in u.db.execute("SELECT entity_id FROM entity_fts WHERE entity_fts MATCH ?", (q,))]
        self.assertEqual(hit("archives"), [e])
        self.assertEqual(hit("keshar"), [e])
        u.db.execute("UPDATE entity SET body_md = 'Now remembered for salt.' WHERE id = ?", (e,))
        self.assertEqual(hit("archives"), [])

    # 5. Historical state with uncertain dates: definite vs possible answers.
    def test_as_of_queries_with_uncertain_dates(self):
        u = self.u
        a = u.entity("character", "Queen Ilse")
        b = u.entity("character", "King Oren")
        realm = u.entity("polity", "Vael", {"population": 1000})
        u.rel("rules", a, realm, frm=(y(100), y(100)), to=(y(130), y(135)))  # reign ended sometime 130-135
        u.rel("rules", b, realm, frm=(y(130), y(135)))
        rulers = lambda t, m: {r[1] for r in relationships_as_of(u.db, "canon", t, m, "rules")}
        self.assertEqual(rulers(y(120), "definite"), {a})
        self.assertEqual(rulers(y(132), "definite"), set())        # nobody is certainly ruling
        self.assertEqual(rulers(y(132), "possible"), {a, b})       # either may be
        self.assertEqual(rulers(y(140), "definite"), {b})

        u.db.execute("INSERT INTO assertion(id, entity_id, field_key, value, valid_from_lo, valid_from_hi) "
                     "VALUES (?,?, 'population', '5000', ?, ?)", (uuid7(), realm, y(200), y(200)))
        self.assertEqual(attribute_as_of(u.db, realm, "population", y(150)), 1000)  # timeless default
        self.assertEqual(attribute_as_of(u.db, realm, "population", y(250)), 5000)

    # 6. Alternate timelines are copy-on-write overlays: canon is never modified.
    def test_alternate_timeline_overlay(self):
        u = self.u
        a = u.entity("character", "Queen Ilse")
        b = u.entity("character", "King Oren")
        c = u.entity("character", "Regent Sal")
        realm = u.entity("polity", "Vael")
        ilse = u.rel("rules", a, realm, frm=(y(100), y(100)), to=(y(130), y(130)))
        u.rel("rules", b, realm, frm=(y(130), y(130)))  # starts after divergence -> not inherited
        u.db.execute("INSERT INTO timeline VALUES ('alt-1', 'Ilse survives', 'alternate', 'canon', ?)", (y(125),))
        # In the alternate, Ilse rules until 150, then the Regent.
        u.rel("rules", a, realm, frm=(y(100), y(100)), to=(y(150), y(150)), timeline="alt-1", overrides=ilse)
        u.rel("rules", c, realm, frm=(y(150), y(150)), timeline="alt-1")
        canon_before = u.db.execute("SELECT * FROM relationship WHERE timeline_id = 'canon' ORDER BY id").fetchall()

        rulers = lambda tl, t: {r[1] for r in relationships_as_of(u.db, tl, t, "definite", "rules")}
        self.assertEqual(rulers("canon", y(140)), {b})
        self.assertEqual(rulers("alt-1", y(140)), {a})
        self.assertEqual(rulers("alt-1", y(160)), {c})
        self.assertEqual(rulers("alt-1", y(110)), {a})  # inherited pre-divergence history resolves to the override

        # Nested alternate: a tombstone removes an inherited record.
        u.db.execute("INSERT INTO timeline VALUES ('alt-2', 'No regent', 'alternate', 'alt-1', ?)", (y(155),))
        regent = u.db.execute("SELECT id FROM relationship WHERE source_id = ?", (c,)).fetchone()[0]
        u.rel("rules", c, realm, frm=(y(150), y(150)), timeline="alt-2", overrides=regent, tombstone=1)
        self.assertEqual(rulers("alt-2", y(160)), set())
        self.assertEqual(rulers("alt-1", y(160)), {c})
        self.assertEqual(canon_before, u.db.execute(
            "SELECT * FROM relationship WHERE timeline_id = 'canon' ORDER BY id").fetchall())

    # 7. In-world perspectives (propaganda, rumour) never count as objective facts.
    def test_perspective_claims_are_not_objective(self):
        u = self.u
        usurper = u.entity("character", "Dren")
        realm = u.entity("polity", "Vael")
        chronicle = u.entity("chronicle", "Imperial Annals")
        u.rel("rules", usurper, realm, frm=(y(10), y(10)), perspective=chronicle)
        self.assertEqual(relationships_as_of(u.db, "canon", y(20), type_key="rules"), [])
        claims = relationships_as_of(u.db, "canon", y(20), type_key="rules", objective_only=False)
        self.assertEqual(len(claims), 1)

    # 8. Indirect relationships: bounded, cycle-safe traversal.
    def test_transitive_prerequisites(self):
        u = self.u
        t = {n: u.entity("technology", n) for n in ["warp", "fusion", "plasma", "metallurgy", "fire"]}
        for s, d in [("warp", "fusion"), ("fusion", "plasma"), ("plasma", "metallurgy"),
                     ("metallurgy", "fire"), ("fire", "warp")]:  # deliberate cycle
            u.rel("requires", t[s], t[d])
        rows = dict(u.db.execute(REACHABLE, {"start": t["warp"], "k": "requires", "max": 2}).fetchall())
        self.assertEqual(rows, {t["fusion"]: 1, t["plasma"]: 2})
        rows = dict(u.db.execute(REACHABLE, {"start": t["warp"], "k": "requires", "max": 50}).fetchall())
        self.assertEqual(len(rows), 4)  # terminates despite the cycle; warp itself excluded at depth 0

    # 9. Continuity: definite errors vs potential inconsistencies from uncertain dates.
    def test_lifespan_continuity_severity(self):
        u = self.u
        realm = u.entity("polity", "Vael")
        born_late = u.entity("character", "Too Late", exists=(y(200), y(200), y(260), y(260)))
        fuzzy = u.entity("character", "Fuzzy", exists=(y(90), y(110), y(150), y(160)))
        fine = u.entity("character", "Fine", exists=(y(50), y(50), y(120), y(120)))
        r_err = u.rel("rules", born_late, realm, frm=(y(150), y(150)))   # rules before birth: certain
        r_warn = u.rel("rules", fuzzy, realm, frm=(y(100), y(100)))      # may predate birth
        u.rel("rules", fine, realm, frm=(y(80), y(80)))
        found = {r[0]: r[2] for r in u.db.execute(LIFESPAN_CHECK)}
        self.assertEqual(found, {r_err: "error", r_warn: "warning"})


class ScaleSmokeTest(unittest.TestCase):
    """Timing smoke test at the documented target scale. Bounds are generous (CI machines vary);
    measured numbers are printed and recorded in the feasibility report."""

    N_ENTITIES, N_RELS, N_ASSERTIONS = 10_000, 100_000, 50_000

    def test_target_scale(self):
        rnd = random.Random(42)
        u = Universe()
        u.entity_type("thing", [])
        u.rel_type("linked", "linked to", "linked from")
        ids = [uuid7() for _ in range(self.N_ENTITIES)]
        tid, rid = u.types["thing"], u.rtypes["linked"]
        u.db.executemany("INSERT INTO entity(id, type_id, name, body_md, attributes) VALUES (?,?,?,?,?)",
                         [(e, tid, f"Thing {i}", f"lorem {i % 97} ipsum", json.dumps({"rank": i % 500}))
                          for i, e in enumerate(ids)])
        rels = []
        for _ in range(self.N_RELS):
            start = rnd.randrange(0, 1000) * YEAR
            rels.append((uuid7(), rid, rnd.choice(ids), rnd.choice(ids), start, start + rnd.randrange(0, 5) * YEAR,
                         start + rnd.randrange(1, 100) * YEAR))
        u.db.executemany("""INSERT INTO relationship(id, type_id, source_id, target_id, valid_from_lo,
                            valid_from_hi, valid_to_lo, valid_to_hi) VALUES (?,?,?,?,?,?,?,?+0)""",
                         [r + (r[-1],) for r in rels])
        u.db.executemany("INSERT INTO assertion(id, entity_id, field_key, value, valid_from_lo, valid_from_hi) "
                         "VALUES (?,?, 'rank', ?, ?, ?)",
                         [(uuid7(), rnd.choice(ids), str(i), i * YEAR, i * YEAR) for i in range(self.N_ASSERTIONS)])
        u.db.execute("INSERT INTO timeline VALUES ('alt', 'Alt', 'alternate', 'canon', ?)", (500 * YEAR,))
        u.db.execute("ANALYZE")

        def timed(label, fn, bound_ms):
            t0 = time.perf_counter()
            result = fn()
            ms = (time.perf_counter() - t0) * 1000
            print(f"\n  [scale] {label}: {ms:.1f} ms")
            self.assertLess(ms, bound_ms, label)
            return result

        probe = ids[123]
        timed("one entity's relationships as of a date (canon)", lambda: u.db.execute(
            f"SELECT * FROM relationship WHERE source_id = :e AND {AS_OF['definite']}",
            {"e": probe, "t": 500 * YEAR}).fetchall(), 50)
        params = {"start": probe, "k": "linked", "max": 2}
        plan = " ".join(r[-1] for r in u.db.execute("EXPLAIN QUERY PLAN " + REACHABLE, params))
        self.assertNotIn("AUTOMATIC", plan)  # query-plan regression guard (see schema.sql comment)
        timed("2-hop neighbourhood of one entity", lambda: u.db.execute(REACHABLE, params).fetchall(), 200)
        timed("full-text search", lambda: u.db.execute(
            "SELECT entity_id FROM entity_fts WHERE entity_fts MATCH 'lorem AND 42' LIMIT 50").fetchall(), 100)
        timed("attribute value as of a date", lambda: attribute_as_of(u.db, probe, "rank", 700 * YEAR), 50)
        snapshot = timed("whole-world relationship snapshot in an alternate timeline",
                         lambda: relationships_as_of(u.db, "alt", 400 * YEAR), 500)
        self.assertGreater(len(snapshot), 0)


if __name__ == "__main__":
    unittest.main()
