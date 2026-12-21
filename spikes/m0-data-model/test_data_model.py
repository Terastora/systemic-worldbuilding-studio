"""M0 feasibility spike (THROWAWAY): executes the provisional data model against real SQLite.

Run:  python -m unittest discover -s spikes/m0-data-model -v
Needs only the Python standard library (sqlite3 with JSON1 + FTS5).
Python is used here because it is stack-neutral; production code will not be Python (see ADR-0002).
Revision 2: rewritten after the independent M0 reviews (docs/m0/review-log.md); reviewer-found failure
cases are kept as regression tests.
"""
import json
import os
import random
import sqlite3
import time
import unittest
import uuid

HERE = os.path.dirname(os.path.abspath(__file__))
MIN, MAX = -(2 ** 63), 2 ** 63 - 1          # unbounded past / future
YEAR = 365 * 24 * 3600                       # spike convenience only; real calendars are data (ADR-0006)
TIMELESS = (MIN, MIN, MAX, MAX)


def uuid7() -> str:
    ms = time.time_ns() // 1_000_000
    rand = int.from_bytes(os.urandom(10), "big")
    value = (ms << 80) | (0x7 << 76) | ((rand >> 68) << 64) | (0b10 << 62) | (rand & ((1 << 62) - 1))
    return str(uuid.UUID(int=value))


def y(n):
    return n * YEAR


def fact(alias):
    return f"{alias}.canon_status IN (SELECT key FROM canon_status WHERE counts_as_fact = 1)"


# --- The temporal query layer under test -------------------------------------------------------------

def visible(table, key, start_col, extra="1"):
    """Rows of `table` visible in timeline :tl.

    Resolution rule (ADR-0007): walk the timeline chain upwards; each logical record (`key`) resolves to its
    row in the nearest timeline that has one. A tombstone hides it. A row inherited from an ancestor is
    visible only if it may have started before the divergence cutoff on the way down (start_lo < cutoff).
    Inherited facts keep their recorded end dates until the author overrides them in the branch.
    """
    return f"""
WITH RECURSIVE chain(id, depth, cutoff) AS (
  SELECT id, 0, NULL FROM timeline WHERE id = :tl
  UNION ALL
  SELECT t.parent_id, c.depth + 1, min(coalesce(c.cutoff, t.diverges_at), t.diverges_at)
  FROM chain c JOIN timeline t ON t.id = c.id
  WHERE t.parent_id IS NOT NULL AND c.depth < 64
)
SELECT x.* FROM {table} x JOIN chain c ON x.timeline_id = c.id
WHERE ({extra})
  AND NOT EXISTS (SELECT 1 FROM {table} o JOIN chain c2 ON o.timeline_id = c2.id
                  WHERE o.{key} = x.{key} AND c2.depth < c.depth)
  AND x.tombstone = 0
  AND (c.cutoff IS NULL OR x.{start_col} < c.cutoff)
"""


def visible_relationships(extra="1"):
    """Relationships visible in :tl whose participants both exist in :tl (re-verification finding 1)."""
    return f"""SELECT r.* FROM ({visible("relationship", "lineage_id", "valid_from_lo", extra)}) r
WHERE EXISTS ({visible_entities("x.entity_id = r.source_id")})
  AND EXISTS ({visible_entities("x.entity_id = r.target_id")})"""  # correlated: cost per row, not per world



def visible_entities(extra="1"):
    return visible("entity_version", "entity_id", "exists_from_lo", extra)


def visible_assertions(extra="1"):
    return visible("assertion", "lineage_id", "valid_from_lo", extra)


# Structural error: a relationship resolves in :tl but a participant does not exist there (e.g. tombstoned, or
# born after the divergence point while the relationship was inherited).
PARTICIPANT_CHECK = f"""SELECT r.lineage_id, 'error' FROM ({visible("relationship", "lineage_id", "valid_from_lo")}) r
WHERE r.source_id NOT IN (SELECT entity_id FROM ({visible_entities()}))
   OR r.target_id NOT IN (SELECT entity_id FROM ({visible_entities()}))"""


# 'definite' = true under every reading of the uncertain dates; 'possible' = under some reading.
# Bounds are never NULL (unbounded = MIN/MAX), and lo <= hi is a CHECK, so definite implies possible.
AS_OF = {
    "definite": "v.valid_from_hi <= :t AND :t < v.valid_to_lo",
    "possible": "v.valid_from_lo <= :t AND :t < v.valid_to_hi",
}


def relationships_as_of(db, tl, t, mode="definite", type_key=None, objective_only=True, facts_only=True,
                        source=None):
    extra = "x.source_id = :src" if source else "1"
    sql = f"SELECT v.lineage_id, v.source_id, v.target_id FROM ({visible_relationships(extra)}) v WHERE {AS_OF[mode]}"
    params = {"tl": tl, "t": t, "src": source}
    if objective_only:
        sql += " AND v.perspective_id IS NULL"
    if facts_only:
        sql += " AND " + fact("v")
    if type_key:
        sql += " AND v.type_id = (SELECT id FROM relationship_type WHERE key = :k)"
        params["k"] = type_key
    return db.execute(sql, params).fetchall()


def entity_state(db, tl, eid):
    return db.execute(f"SELECT * FROM ({visible_entities('x.entity_id = :e')})", {"tl": tl, "e": eid}).fetchone()


def entity_name(db, tl, eid):
    row = db.execute(f"SELECT name FROM ({visible_entities('x.entity_id = :e')})", {"tl": tl, "e": eid}).fetchone()
    return row[0] if row else None


def attribute_as_of(db, tl, eid, field, t):
    row = db.execute(
        f"""SELECT v.value FROM ({visible_assertions('x.entity_id = :e AND x.field_key = :f')}) v
            WHERE v.perspective_id IS NULL AND {fact('v')} AND {AS_OF['definite']}
            ORDER BY v.valid_from_lo DESC LIMIT 1""",
        {"tl": tl, "e": eid, "f": field, "t": t},
    ).fetchone()
    if row:
        return json.loads(row[0])
    attrs = db.execute(f"SELECT attributes FROM ({visible_entities('x.entity_id = :e')})",
                       {"tl": tl, "e": eid}).fetchone()
    return json.loads(attrs[0]).get(field) if attrs else None


# Bounded traversal. UNION de-duplicates (id, depth) pairs, so work grows with nodes x depth, not with paths.
REACHABLE = """
WITH RECURSIVE reach(id, depth) AS (
  SELECT :start, 0
  UNION
  SELECT r.target_id, reach.depth + 1
  FROM reach JOIN relationship r ON r.source_id = reach.id AND r.type_id = :type
  WHERE reach.depth < :max
)
SELECT id, min(depth) FROM reach WHERE id <> :start GROUP BY id
"""


def neighbourhood(db, start, type_id, max_depth):
    """Breadth-first traversal driven from application code: one indexed point lookup per frontier node.
    Unlike the recursive CTE, its cost does not depend on the SQLite planner version (see README finding 3)."""
    seen, frontier = {start: 0}, [start]
    for depth in range(1, max_depth + 1):
        nxt = []
        for node in frontier:
            for (target,) in db.execute("SELECT target_id FROM relationship WHERE source_id = ? AND type_id = ?",
                                        (node, type_id)):
                if target not in seen:
                    seen[target] = depth
                    nxt.append(target)
        frontier = nxt
    del seen[start]
    return seen


# Continuity: participation vs lifespan, per timeline, on resolved rows, for relationship types that require
# their participants to exist. Interval comparisons give 'error' (certain) or 'warning' (possible).
# A blank end (unbounded, valid_to_lo = MAX) on such a type means "ends with the participant" and is not
# compared. shortcut: the full design stores an explicit end anchor and uses the participant's end as the
# effective end in as-of queries too (data-model.md, "End anchors"); that is M3 work.
LIFESPAN_CHECK = f"""
SELECT * FROM (
  SELECT r.lineage_id, e.entity_id,
    CASE WHEN r.valid_from_hi < e.exists_from_lo OR r.valid_from_lo >= e.exists_to_hi
              OR (r.valid_to_lo < {MAX} AND r.valid_to_lo > e.exists_to_hi) THEN 'error'
         WHEN r.valid_from_lo < e.exists_from_hi OR r.valid_from_hi > e.exists_to_lo
              OR (r.valid_to_lo < {MAX} AND r.valid_to_hi > e.exists_to_lo) THEN 'warning'
    END AS severity
  FROM ({visible_relationships()}) r
  JOIN relationship_type rt ON rt.id = r.type_id
  JOIN ({visible_entities()}) e
    ON (e.entity_id = r.source_id AND rt.source_must_exist = 1)
    OR (e.entity_id = r.target_id AND rt.target_must_exist = 1)
  WHERE r.perspective_id IS NULL AND {fact('r')} AND e.perspective_id IS NULL AND {fact('e')}
) WHERE severity IS NOT NULL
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
        self.db.execute("INSERT INTO entity_type(id, key, name, parent_type_id, schema_json) VALUES (?,?,?,?,?)",
                        (tid, key, key.title(), self.types.get(parent), json.dumps({"fields": fields})))
        self.types[key] = tid
        return tid

    def rel_type(self, key, fwd, inv, acyclic=0, source_must_exist=0, target_must_exist=0):
        rid = uuid7()
        self.db.execute("""INSERT INTO relationship_type(id, key, forward_label, inverse_label, acyclic,
                           source_must_exist, target_must_exist) VALUES (?,?,?,?,?,?,?)""",
                        (rid, key, fwd, inv, acyclic, source_must_exist, target_must_exist))
        self.rtypes[key] = rid
        return rid

    def timeline(self, tid, parent, diverges_at):
        self.db.execute("INSERT INTO timeline VALUES (?, ?, 'alternate', ?, ?)", (tid, tid, parent, diverges_at))

    def entity(self, type_key, name, attrs=None, exists=TIMELESS, body="", status="canon", timeline="canon",
               perspective=None):
        eid = uuid7()
        self.db.execute("INSERT INTO entity(id, type_id, home_timeline_id) VALUES (?,?,?)",
                        (eid, self.types[type_key], timeline))
        self.db.execute(
            """INSERT INTO entity_version(entity_id, timeline_id, name, body_md, attributes, canon_status,
               exists_from_lo, exists_from_hi, exists_to_lo, exists_to_hi, perspective_id)
               VALUES (?,?,?,?,?,?,?,?,?,?,?)""",
            (eid, timeline, name, body, json.dumps(attrs or {}), status, *exists, perspective))
        return eid

    def version(self, eid, timeline, base="canon", **changes):
        """Copy-on-write: give an entity its own version in `timeline`."""
        self.db.execute("""INSERT INTO entity_version(entity_id, timeline_id, name, summary, body_md, attributes,
                           schema_version, canon_status, exists_from_lo, exists_from_hi, exists_to_lo, exists_to_hi,
                           perspective_id, source_ref)
                           SELECT entity_id, ?, name, summary, body_md, attributes, schema_version, canon_status,
                           exists_from_lo, exists_from_hi, exists_to_lo, exists_to_hi, perspective_id, source_ref
                           FROM entity_version WHERE entity_id = ? AND timeline_id = ?""", (timeline, eid, base))
        if changes:  # one statement, so CHECK constraints see the final state
            sets = ", ".join(f"{col} = ?" for col in changes)
            self.db.execute(f"UPDATE entity_version SET {sets} WHERE entity_id = ? AND timeline_id = ?",
                            (*changes.values(), eid, timeline))

    def rel(self, key, src, dst, frm=(MIN, MIN), to=(MAX, MAX), timeline="canon", lineage=None, tombstone=0,
            perspective=None, status="canon"):
        lineage = lineage or uuid7()
        self.db.execute(
            """INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id, valid_from_lo,
               valid_from_hi, valid_to_lo, valid_to_hi, canon_status, tombstone, perspective_id)
               VALUES (?,?,?,?,?,?,?,?,?,?,?,?)""",
            (lineage, timeline, self.rtypes[key], src, dst, *frm, *to, status, tombstone, perspective))
        return lineage

    def assertion(self, eid, field, value, frm=(MIN, MIN), to=(MAX, MAX), timeline="canon", lineage=None,
                  tombstone=0):
        lineage = lineage or uuid7()
        self.db.execute(
            """INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value, valid_from_lo,
               valid_from_hi, valid_to_lo, valid_to_hi, canon_status, tombstone)
               VALUES (?,?,?,?,?,?,?,?,?,'canon',?)""",
            (lineage, timeline, eid, field, json.dumps(value), *frm, *to, tombstone))
        return lineage


def exact(a, b=None):
    """Exact existence interval from year a to year b (None = still extant)."""
    return (y(a), y(a), y(b) if b is not None else MAX, y(b) if b is not None else MAX)


class DataModelTests(unittest.TestCase):
    def setUp(self):
        self.u = u = Universe()
        u.entity_type("character", [{"key": "title", "type": "text"}])
        u.entity_type("polity", [{"key": "population", "type": "number", "indexed": True, "temporal": True}])
        u.entity_type("corporate_state", [{"key": "shareholders", "type": "number"}], parent="polity")
        u.entity_type("technology", [])
        u.entity_type("chronicle", [])
        u.entity_type("formation", [])
        u.rel_type("rules", "rules", "ruled by", source_must_exist=1)
        u.rel_type("commands", "commands", "commanded by", source_must_exist=1, target_must_exist=1)
        u.rel_type("requires", "requires", "required by", acyclic=1)

    def rulers(self, tl, t, mode="definite"):
        return {r[1] for r in relationships_as_of(self.u.db, tl, t, mode, "rules")}

    # 1. Custom schemas are data: a new category needs no DDL; JSON fields are queryable and indexable.
    def test_custom_type_without_ddl_and_indexed_json_field(self):
        u = self.u
        count_tables = "SELECT count(*) FROM sqlite_master WHERE type='table'"
        before = u.db.execute(count_tables).fetchone()
        u.entity_type("dream_realm", [{"key": "lucidity", "type": "enum", "values": ["dim", "vivid"]}])
        u.entity("dream_realm", "The Shallows", {"lucidity": "vivid"})
        self.assertEqual(before, u.db.execute(count_tables).fetchone())

        for i in range(200):
            u.entity("polity", f"Polity {i}", {"population": i * 1000})
        u.db.execute("CREATE INDEX ix_population ON entity_version(json_extract(attributes, '$.population'))")
        q = "SELECT count(*) FROM entity_version WHERE json_extract(attributes, '$.population') > 150000"
        self.assertEqual(u.db.execute(q).fetchone()[0], 49)
        self.assertIn("ix_population", " ".join(r[-1] for r in u.db.execute("EXPLAIN QUERY PLAN " + q)))

    # 2. Persistent ids: renames never break references; a `reference` row alone blocks a hard delete,
    #    whatever kind of record the reference comes from.
    def test_rename_keeps_references_and_reference_alone_restricts_delete(self):
        u = self.u
        founder = u.entity("character", "Ilse")
        realm = u.entity("polity", "Vael", body=f"Founded by [the first queen](swu://entity/{founder}).")
        vid = u.db.execute("SELECT vid FROM entity_version WHERE entity_id = ?", (realm,)).fetchone()[0]
        u.db.execute("INSERT INTO reference VALUES ('entity_version', ?, ?, 'body_link', '')", (str(vid), founder))
        u.db.execute("UPDATE entity_version SET name = 'Ilse the Elder' WHERE entity_id = ?", (founder,))
        backlinks = u.db.execute(
            """SELECT ev.name FROM reference r JOIN entity_version ev ON ev.vid = CAST(r.source_id AS INTEGER)
               WHERE r.source_kind = 'entity_version' AND r.target_id = ?""", (founder,)).fetchall()
        self.assertEqual(backlinks, [("Vael",)])
        self.assertEqual(entity_name(u.db, "canon", founder), "Ilse the Elder")
        with self.assertRaises(sqlite3.IntegrityError):   # no relationship exists: the reference alone blocks it
            u.db.execute("DELETE FROM entity WHERE id = ?", (founder,))

        city = u.entity("polity", "Tal")
        u.db.execute("INSERT INTO reference VALUES ('map_feature', 'feature-1', ?, 'geometry', '')", (city,))
        with self.assertRaises(sqlite3.IntegrityError):
            u.db.execute("DELETE FROM entity WHERE id = ?", (city,))
        u.db.execute("DELETE FROM reference WHERE target_id = ?", (city,))
        u.db.execute("DELETE FROM entity WHERE id = ?", (city,))  # allowed once nothing references it

    # 3. Revision log: inserts, real updates and deletes are recorded with full row state (no-op updates are
    #    not); a hard-deleted entity, including cascaded assertions, can be reconstructed from the log.
    def test_revision_log_and_reconstruction_after_hard_delete(self):
        u = self.u
        e = u.entity("character", "Mira", {"title": "Scribe"}, exists=exact(10, 70))
        u.assertion(e, "title", "Archivist", frm=(y(40), y(40)))
        u.db.execute("INSERT INTO entity_alias VALUES (?, 'The Scribe')", (e,))
        u.db.execute("UPDATE entity_version SET attributes = json_set(attributes, '$.title', 'Archivist') "
                     "WHERE entity_id = ?", (e,))
        u.db.execute("UPDATE entity_version SET name = name WHERE entity_id = ?", (e,))  # no-op
        u.db.execute("UPDATE entity_version SET name = 'Mira of Tal', exists_to_lo = ?, exists_to_hi = ? "
                     "WHERE entity_id = ?", (y(72), y(72), e))
        before_delete = entity_state(u.db, "canon", e)
        u.db.execute("DELETE FROM entity WHERE id = ?", (e,))

        revs = u.db.execute("SELECT record_kind, op, state FROM revision WHERE record_kind = 'entity_version' "
                            "ORDER BY seq").fetchall()
        self.assertEqual([op for _, op, _ in revs], ["insert", "update", "update", "delete"])
        last = json.loads(revs[-1][2])
        cols = [d[0] for d in u.db.execute("SELECT * FROM entity_version LIMIT 0").description]
        reconstructed = tuple(json.dumps(last[c], separators=(",", ":")) if c == "attributes" else last.get(c)
                              for c in cols if c != "updated_at")
        self.assertEqual(reconstructed, tuple(v for c, v in zip(cols, before_delete) if c != "updated_at"))
        ops = u.db.execute("SELECT op FROM revision WHERE record_kind = 'assertion' ORDER BY seq").fetchall()
        self.assertEqual(ops, [("insert",), ("delete",)])  # cascaded delete fired the trigger
        identity = json.loads(u.db.execute("SELECT state FROM revision WHERE record_kind = 'entity'").fetchone()[0])
        self.assertEqual(identity["type_id"], u.types["character"])
        alias = u.db.execute("SELECT state FROM revision WHERE record_kind = 'entity_alias'").fetchone()
        self.assertEqual(json.loads(alias[0])["alias"], "The Scribe")

    # 4. Full-text search stays in sync with names, bodies and alias insert/update/delete.
    def test_full_text_search_sync(self):
        u = self.u
        e = u.entity("polity", "Kesh Dominion", body="A river empire known for its glass archives.")
        hit = lambda q: [r[0] for r in u.db.execute(
            "SELECT ev.entity_id FROM entity_fts f JOIN entity_version ev ON ev.vid = f.rowid "
            "WHERE entity_fts MATCH ?", (q,))]
        u.db.execute("INSERT INTO entity_alias VALUES (?, 'Kêshar')", (e,))
        self.assertEqual(hit("archives"), [e])
        self.assertEqual(hit("keshar"), [e])                      # diacritics folded
        u.db.execute("UPDATE entity_alias SET alias = 'Qeshar' WHERE entity_id = ?", (e,))
        self.assertEqual(hit("keshar"), [])
        self.assertEqual(hit("qeshar"), [e])
        u.db.execute("DELETE FROM entity_alias WHERE entity_id = ?", (e,))
        self.assertEqual(hit("qeshar"), [])
        u.db.execute("UPDATE entity_version SET body_md = 'Now remembered for salt.' WHERE entity_id = ?", (e,))
        self.assertEqual(hit("archives"), [])

    # 5. Historical state with uncertain dates: definite vs possible; definite is always within possible.
    def test_as_of_queries_with_uncertain_dates(self):
        u = self.u
        a, b = u.entity("character", "Queen Ilse"), u.entity("character", "King Oren")
        realm = u.entity("polity", "Vael", {"population": 1000})
        u.rel("rules", a, realm, frm=(y(100), y(100)), to=(y(130), y(135)))  # reign ended sometime 130-135
        u.rel("rules", b, realm, frm=(y(130), y(135)))
        self.assertEqual(self.rulers("canon", y(120)), {a})
        self.assertEqual(self.rulers("canon", y(132)), set())
        self.assertEqual(self.rulers("canon", y(132), "possible"), {a, b})
        self.assertEqual(self.rulers("canon", y(140)), {b})

        u.assertion(realm, "population", 5000, frm=(y(200), y(200)))
        self.assertEqual(attribute_as_of(u.db, "canon", realm, "population", y(150)), 1000)  # timeless default
        self.assertEqual(attribute_as_of(u.db, "canon", realm, "population", y(250)), 5000)

        with self.assertRaises(sqlite3.IntegrityError):  # inverted bounds are rejected
            u.rel("rules", a, realm, frm=(y(10), y(5)))

    def test_definite_is_subset_of_possible_randomised(self):
        u, rnd = self.u, random.Random(7)
        src, dst = u.entity("character", "A"), u.entity("polity", "B")
        bound = lambda: rnd.choice([MIN, MAX] + [y(rnd.randrange(0, 50)) for _ in range(6)])
        for _ in range(400):
            f = sorted([bound(), bound()])
            t_ = sorted([bound(), bound()])
            if f[1] <= t_[1]:
                u.rel("rules", src, dst, frm=tuple(f), to=tuple(t_))
        for t in [MIN + 1, y(0), y(12), y(25), y(49), MAX - 1]:
            d = set(relationships_as_of(u.db, "canon", t, "definite"))
            p = set(relationships_as_of(u.db, "canon", t, "possible"))
            self.assertTrue(d <= p, t)

    # 6. Alternate timelines are copy-on-write overlays resolved by lineage; canon rows are never modified.
    def test_alternate_timeline_overlay(self):
        u = self.u
        a, b, c = (u.entity("character", n) for n in ("Queen Ilse", "King Oren", "Regent Sal"))
        realm = u.entity("polity", "Vael")
        ilse = u.rel("rules", a, realm, frm=(y(100), y(100)), to=(y(130), y(130)))
        u.rel("rules", b, realm, frm=(y(130), y(130)))  # starts after divergence: not inherited
        canon_before = u.db.execute("SELECT * FROM relationship WHERE timeline_id = 'canon' ORDER BY vid").fetchall()

        u.timeline("alt-1", "canon", y(125))
        u.rel("rules", a, realm, frm=(y(100), y(100)), to=(y(150), y(150)), timeline="alt-1", lineage=ilse)
        regent = u.rel("rules", c, realm, frm=(y(150), y(150)), timeline="alt-1")
        self.assertEqual(self.rulers("canon", y(140)), {b})
        self.assertEqual(self.rulers("alt-1", y(140)), {a})
        self.assertEqual(self.rulers("alt-1", y(160)), {c})
        self.assertEqual(self.rulers("alt-1", y(110)), {a})
        self.assertEqual(len(relationships_as_of(u.db, "alt-1", y(110), type_key="rules")), 1)

        u.timeline("alt-2", "alt-1", y(155))
        u.rel("rules", c, realm, timeline="alt-2", lineage=regent, tombstone=1, frm=(y(150), y(150)))
        self.assertEqual(self.rulers("alt-2", y(160)), set())
        self.assertEqual(self.rulers("alt-1", y(160)), {c})

        # Reviewer case (a): a grandchild tombstone of the canon lineage hides the child's override too.
        u.rel("rules", a, realm, timeline="alt-2", lineage=ilse, tombstone=1, frm=(y(100), y(100)))
        self.assertEqual(self.rulers("alt-2", y(140)), set())
        self.assertEqual(self.rulers("alt-1", y(140)), {a})
        # Reviewer case (b): grandchild overriding the same lineage yields exactly one row.
        u.timeline("alt-3", "alt-1", y(140))
        u.rel("rules", a, realm, frm=(y(100), y(100)), to=(y(145), y(145)), timeline="alt-3", lineage=ilse)
        self.assertEqual(len(relationships_as_of(u.db, "alt-3", y(141), type_key="rules")), 1)
        self.assertEqual(self.rulers("alt-3", y(146)), set())
        # Reviewer case (e), intended semantics: if the parent's version starts after the child's divergence,
        # it has not happened yet when the child branches off, and the grandparent's version does not return.
        late = u.rel("rules", b, realm, frm=(y(10), y(10)), to=(y(20), y(20)))
        u.rel("rules", b, realm, frm=(y(150), y(150)), timeline="alt-1", lineage=late)
        u.timeline("alt-4", "alt-1", y(140))
        self.assertNotIn(late, {r[0] for r in relationships_as_of(u.db, "alt-4", y(15), type_key="rules")})
        # Inherited facts keep their recorded end until overridden (documented in ADR-0007).
        u.timeline("alt-5", "canon", y(125))
        self.assertEqual(self.rulers("alt-5", y(128)), {a})
        self.assertEqual(self.rulers("alt-5", y(131)), set())

        self.assertEqual(canon_before, u.db.execute(
            "SELECT * FROM relationship WHERE timeline_id = 'canon' AND lineage_id IN (?, ?) ORDER BY vid",
            (ilse, canon_before[1][1])).fetchall())

    def test_timeline_integrity(self):
        u = self.u
        with self.assertRaises(sqlite3.IntegrityError):            # reviewer case (c): divergence required
            u.db.execute("INSERT INTO timeline VALUES ('x', 'x', 'alternate', 'canon', NULL)")
        with self.assertRaises(sqlite3.IntegrityError):            # reviewer case (d): no self-parent
            u.db.execute("INSERT INTO timeline VALUES ('y', 'y', 'alternate', 'y', 5)")
        u.timeline("p", "canon", 5)
        u.timeline("q", "p", 6)
        with self.assertRaises(sqlite3.DatabaseError):             # parents are immutable: no cycles
            u.db.execute("UPDATE timeline SET parent_id = 'q' WHERE id = 'p'")

    # 7. Entities keep one identity across timelines; per-timeline state is a version row.
    def test_entity_overlays_keep_identity(self):
        u = self.u
        queen = u.entity("character", "Queen Ilse", exists=exact(80, 130))
        realm = u.entity("polity", "Vael")
        u.rel("rules", queen, realm, frm=(y(100), y(100)), to=(y(130), y(130)))
        u.timeline("alt-1", "canon", y(125))
        u.version(realm, "alt-1", name="Free Vael")
        u.version(queen, "alt-1", exists_to_lo=y(160), exists_to_hi=y(160))
        rebel = u.entity("character", "Rebel Ana", timeline="alt-1")   # exists only in the alternate
        ghost = u.entity("character", "Ghost")
        u.version(ghost, "alt-1", tombstone=1)

        self.assertEqual(entity_name(u.db, "canon", realm), "Vael")
        self.assertEqual(entity_name(u.db, "alt-1", realm), "Free Vael")
        self.assertIsNone(entity_name(u.db, "canon", rebel))
        self.assertEqual(entity_name(u.db, "alt-1", rebel), "Rebel Ana")
        self.assertIsNone(entity_name(u.db, "alt-1", ghost))
        self.assertEqual(entity_name(u.db, "canon", ghost), "Ghost")
        # The same relationship row (by logical ids) resolves to the alternate's version of each entity.
        names = u.db.execute(f"""SELECT s.name, t.name FROM ({visible_relationships()}) r
                                 JOIN ({visible_entities()}) s ON s.entity_id = r.source_id
                                 JOIN ({visible_entities()}) t ON t.entity_id = r.target_id""",
                             {"tl": "alt-1"}).fetchall()
        self.assertEqual(names, [("Queen Ilse", "Free Vael")])
        self.assertEqual(entity_state(u.db, "canon", queen)[12], y(130))  # canon version untouched

    # 8. Time-varying attribute values overlay per timeline too.
    def test_assertion_overlays(self):
        u = self.u
        realm = u.entity("polity", "Vael", {"population": 1000})
        pop = u.assertion(realm, "population", 5000, frm=(y(200), y(200)))
        u.timeline("alt-1", "canon", y(250))
        u.assertion(realm, "population", 9000, frm=(y(200), y(200)), timeline="alt-1", lineage=pop)
        u.timeline("alt-2", "alt-1", y(260))
        u.assertion(realm, "population", 0, timeline="alt-2", lineage=pop, tombstone=1, frm=(y(200), y(200)))
        self.assertEqual(attribute_as_of(u.db, "canon", realm, "population", y(300)), 5000)
        self.assertEqual(attribute_as_of(u.db, "alt-1", realm, "population", y(300)), 9000)
        self.assertEqual(attribute_as_of(u.db, "alt-2", realm, "population", y(300)), 1000)  # timeless default

    # 9. In-world perspectives (propaganda, rumour) never count as objective facts.
    def test_perspective_claims_are_not_objective(self):
        u = self.u
        usurper, realm = u.entity("character", "Dren"), u.entity("polity", "Vael")
        chronicle = u.entity("chronicle", "Annals of the Court")
        u.rel("rules", usurper, realm, frm=(y(10), y(10)), perspective=chronicle)
        self.assertEqual(relationships_as_of(u.db, "canon", y(20), type_key="rules"), [])
        self.assertEqual(len(relationships_as_of(u.db, "canon", y(20), type_key="rules", objective_only=False)), 1)
        rumoured = u.entity("character", "The Hidden Heir", perspective=chronicle)
        objective = {r[0] for r in u.db.execute(
            f"SELECT entity_id FROM ({visible_entities()}) WHERE perspective_id IS NULL", {"tl": "canon"})}
        self.assertNotIn(rumoured, objective)

    # 10. Indirect relationships: bounded, cycle-safe traversal.
    def test_transitive_prerequisites(self):
        u = self.u
        t = {n: u.entity("technology", n) for n in ["warp", "fusion", "plasma", "metallurgy", "fire"]}
        for s, d in [("warp", "fusion"), ("fusion", "plasma"), ("plasma", "metallurgy"),
                     ("metallurgy", "fire"), ("fire", "warp")]:  # deliberate cycle
            u.rel("requires", t[s], t[d])
        p = {"start": t["warp"], "type": u.rtypes["requires"]}
        self.assertEqual(dict(u.db.execute(REACHABLE, {**p, "max": 2}).fetchall()), {t["fusion"]: 1, t["plasma"]: 2})
        self.assertEqual(len(u.db.execute(REACHABLE, {**p, "max": 50}).fetchall()), 4)
        self.assertEqual(neighbourhood(u.db, t["warp"], u.rtypes["requires"], 2), {t["fusion"]: 1, t["plasma"]: 2})
        self.assertEqual(len(neighbourhood(u.db, t["warp"], u.rtypes["requires"], 50)), 4)

    # 11. Continuity: lifespan checks with uncertain/unknown bounds, start and end, source and target,
    #     per timeline, ignoring tombstoned and non-fact records.
    def test_lifespan_continuity_severity(self):
        u = self.u
        realm = u.entity("polity", "Vael")
        cases = {}

        def case(expected, exists, frm, to=(MAX, MAX), key="rules", target=None):
            ch = u.entity("character", f"c{len(cases)}", exists=exists)
            lin = u.rel(key, ch, target or realm, frm=frm, to=to)
            if expected:
                cases[(lin, target if expected.startswith("t:") else ch)] = expected.split(":")[-1]
            return lin

        case("error", exact(200, 260), (y(150), y(150)), (y(155), y(155)))      # starts before birth
        case("warning", (y(90), y(110), y(150), y(160)), (y(100), y(100)), (y(120), y(120)))  # may predate birth
        case(None, exact(50, 120), (y(80), y(80)), (y(110), y(110)))             # fine
        case("error", (MIN, y(100), y(100), y(100)), (y(150), y(150)))          # birth unknown, died 100
        case("error", exact(200, 260), (MIN, y(100)), (y(201), y(201)))          # started some time before 100
        case("warning", (y(50), MAX, MAX, MAX), (y(80), y(80)))                  # born some time after 50
        case("error", exact(0, 100), (y(50), y(50)), (y(150), y(150)))           # continues after death
        formation = u.entity("formation", "Third Legion", exists=exact(0, 100))
        case("t:error", exact(0), (y(150), y(150)), key="commands", target=formation)  # target disbanded
        found = {(r[0], r[1]): r[2] for r in u.db.execute(LIFESPAN_CHECK, {"tl": "canon"})}
        self.assertEqual(found, cases)

        # Per timeline: tombstoning the first error in an alternate removes it there only.
        (lin, ent), = [k for k in cases if cases[k] == "error"][:1]
        u.timeline("alt-1", "canon", y(300))  # late enough that canon rows are inherited
        u.rel("rules", ent, realm, frm=(y(150), y(150)), to=(y(155), y(155)), timeline="alt-1", lineage=lin,
              tombstone=1)
        alt = {(r[0], r[1]) for r in u.db.execute(LIFESPAN_CHECK, {"tl": "alt-1"})}
        self.assertNotIn((lin, ent), alt)
        # Draft records are not facts and are not checked.
        u.rel("rules", ent, realm, frm=(y(150), y(150)), status="draft")
        self.assertEqual(len(list(u.db.execute(LIFESPAN_CHECK, {"tl": "canon"}))), len(cases))

    # Re-verification findings: participants must exist in the timeline; blank ends are not false errors.
    def test_relationships_need_visible_participants(self):
        u = self.u
        queen, realm = u.entity("character", "Ilse"), u.entity("polity", "Vael")
        child = u.entity("character", "Heir", exists=exact(130))
        u.rel_type("parent_of", "parent of", "child of")
        reign = u.rel("rules", queen, realm, frm=(y(100), y(100)))
        parenthood = u.rel("parent_of", queen, child)               # undated, so inherited everywhere
        u.timeline("alt-1", "canon", y(125))                        # heir born after the divergence: absent
        u.timeline("alt-2", "canon", y(140))
        u.version(queen, "alt-2", tombstone=1)                      # queen does not exist in alt-2
        lineages = lambda tl: {r[0] for r in u.db.execute(f"SELECT lineage_id FROM ({visible_relationships()})",
                                                         {"tl": tl})}
        self.assertEqual(lineages("canon"), {reign, parenthood})
        self.assertEqual(lineages("alt-1"), {reign})
        self.assertEqual(lineages("alt-2"), set())
        check = lambda tl: dict(u.db.execute(PARTICIPANT_CHECK, {"tl": tl}).fetchall())
        self.assertEqual(check("canon"), {})
        self.assertEqual(check("alt-1"), {parenthood: "error"})
        self.assertEqual(check("alt-2"), {reign: "error", parenthood: "error"})  # the heir exists; the queen not

    def test_blank_end_is_not_a_false_lifespan_error(self):
        u = self.u
        realm = u.entity("polity", "Vael")
        mortal = u.entity("character", "Ilse", exists=exact(50, 120))
        u.rel("rules", mortal, realm, frm=(y(80), y(80)))           # end left blank
        self.assertEqual(list(u.db.execute(LIFESPAN_CHECK, {"tl": "canon"})), [])

    # 12. Canon statuses are data; only statuses marked as facts feed as-of views; archiving keeps status.
    def test_canon_status_is_data_and_archive_is_separate(self):
        u = self.u
        a, realm = u.entity("character", "Ilse"), u.entity("polity", "Vael")
        u.rel("rules", a, realm, status="draft")
        self.assertEqual(self.rulers("canon", y(1)), set())
        u.db.execute("INSERT INTO canon_status VALUES ('house_canon', 'House canon', 1, 0)")
        u.rel("rules", a, realm, status="house_canon")
        self.assertEqual(self.rulers("canon", y(1)), {a})
        u.db.execute("UPDATE entity SET archived_at = '2026-12-21' WHERE id = ?", (realm,))
        self.assertEqual(entity_state(u.db, "canon", realm)[8], "canon")


class ScaleSmokeTest(unittest.TestCase):
    """Timing smoke test at the documented target scale. Bounds are generous (CI machines vary); measured
    numbers are printed together with the SQLite version and recorded in the spike README."""

    N_ENTITIES, N_RELS, N_ASSERTIONS, N_OVERRIDES = 10_000, 100_000, 50_000, 2_000

    def test_target_scale(self):
        rnd = random.Random(42)
        u = Universe()
        u.entity_type("thing", [])
        u.rel_type("linked", "linked to", "linked from")
        tid, rid = u.types["thing"], u.rtypes["linked"]
        ids = [uuid7() for _ in range(self.N_ENTITIES)]
        u.db.executemany("INSERT INTO entity(id, type_id) VALUES (?,?)", [(e, tid) for e in ids])
        u.db.executemany("INSERT INTO entity_version(entity_id, timeline_id, name, body_md, attributes, canon_status) "
                         "VALUES (?, 'canon', ?, ?, ?, 'canon')",
                         [(e, f"Thing {i}", f"lorem {i % 97} ipsum", json.dumps({"rank": i % 500}))
                          for i, e in enumerate(ids)])
        rels = []
        for _ in range(self.N_RELS):
            start = rnd.randrange(0, 1000) * YEAR
            end = start + rnd.randrange(1, 100) * YEAR
            rels.append((uuid7(), rid, rnd.choice(ids), rnd.choice(ids), start,
                         min(start + rnd.randrange(0, 5) * YEAR, end), end, end))
        u.db.executemany("""INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id,
                            valid_from_lo, valid_from_hi, valid_to_lo, valid_to_hi, canon_status)
                            VALUES (?, 'canon', ?,?,?,?,?,?,?, 'canon')""", rels)
        u.timeline("alt", "canon", 500 * YEAR)
        overrides = rnd.sample(rels, self.N_OVERRIDES)
        u.db.executemany("""INSERT INTO relationship(lineage_id, timeline_id, type_id, source_id, target_id,
                            valid_from_lo, valid_from_hi, valid_to_lo, valid_to_hi, canon_status, tombstone)
                            VALUES (?, 'alt', ?,?,?,?,?,?,?, 'canon', ?)""",
                         [r[:6] + (r[6] + YEAR, r[7] + YEAR, i % 4 == 0) for i, r in enumerate(overrides)])
        u.db.executemany("INSERT INTO assertion(lineage_id, timeline_id, entity_id, field_key, value, valid_from_lo, "
                         "valid_from_hi, canon_status) VALUES (?, 'canon', ?, 'rank', ?, ?, ?, 'canon')",
                         [(uuid7(), rnd.choice(ids), str(i), i * YEAR, i * YEAR) for i in range(self.N_ASSERTIONS)])
        u.db.execute("ANALYZE")
        print(f"\n  [scale] SQLite {sqlite3.sqlite_version}")

        def timed(label, fn, bound_ms):
            t0 = time.perf_counter()
            result = fn()
            ms = (time.perf_counter() - t0) * 1000
            print(f"  [scale] {label}: {ms:.1f} ms ({len(result) if hasattr(result, '__len__') else result})")
            self.assertLess(ms, bound_ms, label)
            return result

        # Probe: an entity with an overridden (not tombstoned) relationship that is definite at time `at`.
        i, r = next((i, r) for i, r in enumerate(overrides) if i % 4 and r[5] < r[6] and r[4] < 500 * YEAR)
        probe, at = r[2], r[5]
        canon_rows = timed("one entity's relationships as of a date (canon)",
                           lambda: relationships_as_of(u.db, "canon", at, source=probe), 50)
        alt_rows = timed("one entity's relationships as of a date (alternate timeline)",
                         lambda: relationships_as_of(u.db, "alt", at, source=probe), 50)
        self.assertIn(r[0], {x[0] for x in canon_rows})
        self.assertIn(r[0], {x[0] for x in alt_rows})
        params = {"start": probe, "type": rid}
        plan = " ".join(r[-1] for r in u.db.execute("EXPLAIN QUERY PLAN " + REACHABLE, {**params, "max": 2}))
        # Query-plan regression guard (see schema.sql): the index must be used, never an AUTOMATIC one.
        self.assertIn("rel_source_idx", plan)
        self.assertNotIn("AUTOMATIC", plan)
        print(f"  [scale] recursive-CTE traversal plan: {plan}")
        timed("2-hop neighbourhood, recursive CTE", lambda: u.db.execute(REACHABLE, {**params, "max": 2}).fetchall(), 50)
        timed("2-hop neighbourhood, breadth-first from code", lambda: neighbourhood(u.db, probe, rid, 2), 10)
        timed("5-hop neighbourhood, recursive CTE (reaches most of the graph)",
              lambda: u.db.execute(REACHABLE, {**params, "max": 5}).fetchall(), 1000)
        timed("5-hop neighbourhood, breadth-first from code", lambda: neighbourhood(u.db, probe, rid, 5), 1000)
        timed("full-text search", lambda: u.db.execute(
            "SELECT rowid FROM entity_fts WHERE entity_fts MATCH 'lorem AND 42' LIMIT 50").fetchall(), 100)
        timed("attribute value as of a date (alternate timeline)",
              lambda: [attribute_as_of(u.db, "alt", probe, "rank", 700 * YEAR)], 50)
        snapshot = timed("whole-world relationship snapshot (alternate timeline)",
                         lambda: relationships_as_of(u.db, "alt", 400 * YEAR), 1500)
        self.assertGreater(len(snapshot), 0)


if __name__ == "__main__":
    unittest.main()
