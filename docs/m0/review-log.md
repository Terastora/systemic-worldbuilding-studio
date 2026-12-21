# M0 Independent Review Log

**Process:** [review process](../process/review-process.md). Codex is not installed (KI-001), so two independent Claude subagents filled the roles. Reviewer-1 (Codex-1 role) did technical verification and ran probe scripts. Reviewer-2 (Codex-2 role) did architectural review from a fresh context, with only the repository and the brief. Both reviewed revision 1 of the M0 documents and spike (commit `4aed383`). Neither edited files.

**Outcome:** both reviews found substantive problems. The spike was rewritten (revision 2) and the documents were corrected. Every reviewer-confirmed failure case is now a regression test.

## Reviewer-1: technical verification

| # | Finding (summary) | Evidence | Disposition |
|---|---|---|---|
| 1 | Docs claimed hard deletes were recoverable from the revision log; triggers covered only entity UPDATE, partial state, no-op updates logged | Executed probes | **Fixed.** Insert/update/delete triggers with full row state; no-op skip; cascaded deletes logged; reconstruction test. Restore *operation* stated as M1 design intent |
| 2 | NULL bounds: definite results not contained in possible results; inverted bounds accepted | Executed probes | **Fixed.** NULL-free bounds (int64 extremes for unbounded), `CHECK lo ≤ hi`, randomised definite ⊆ possible test |
| 3 | Overlay query wrong: (a) grandchild tombstone ignored, (b) duplicate rows, (c) NULL divergence leaked facts, (d) timeline cycles loop forever, (e) override moved past divergence disappears | Executed probes | **Fixed** (a)–(d): lineage-based resolution, divergence NOT NULL, immutable parents + no self-parent. (e) is now **documented intended semantics** and tested |
| 4 | Lifespan check missed definite errors (unknown birth, one-sided bounds, end after death, targets), ignored tombstones and timelines | Executed probes | **Fixed.** Rewritten on NULL-free bounds, per-relationship-type source/target requirement, per timeline, facts only; each case is a test |
| 5 | Alias update/delete left search stale; FTS updates did full scans | Executed probes | **Fixed.** Alias update/delete triggers; FTS rowid = version id |
| 6 | Query plans differ by SQLite version (Bloom filter on 3.39); plan guard too weak | Executed on SQLite 3.39.4 | **Fixed/redesigned.** Traversal moves into code (breadth-first indexed lookups, 0.2 ms on both versions); plan guard asserts the index is used; timings reported for both versions; KI-007 |
| 7 | Overstated claims: "Measured" for functional tests; unreproducible 800 ms / 30 s figures; shared-columns claim false; overlay coverage relationships-only; N-hop cost exponential; scale test lacked overrides; "CEL cannot loop" | Read + executed | **Fixed.** Evidence wording "Verified by test"; figures labelled "observed during development"; columns made consistent; entity and assertion overlays added; `(node, depth)` de-duplication; scale test with 2k overrides/tombstones; CEL wording corrected |
| 8 | Reference-integrity test also blocked by a relationship FK, so `reference` was not isolated | Read + executed | **Fixed.** Test uses `reference` alone, including a non-entity source kind |
| 9 | CI: docs job without setup-python; no `.gitignore` | Read | **Fixed** |

## Reviewer-2: architectural review

| # | Finding (summary) | Rating | Disposition |
|---|---|---|---|
| 1 | Alternate timelines asymmetric across tables; entity identity undefined under overrides | Must fix | **Fixed.** Identity/version split for entities; lineage ids for relationships and assertions; one resolution rule; decision D15 |
| 2 | "Measured" claims exceed tests (overlays relationships-only; delete recovery untested) | Must fix | **Fixed.** See Reviewer-1 #1, #7 |
| 3 | Schema evolution not scheduled; dependents (assertion keys, indexes, CEL, saved queries, child types) not listed | Must fix | **Fixed.** Schema evolution in M1 scope and acceptance; dependents listed in the data model |
| 4 | Dates as bare ticks lose the entered form; calendar edits silently reinterpret; no M1 calendar; linear-time assumption | Should fix | **Fixed.** Entered form + calendar stored; calendar-edit resolution workflow; placeholder M1 calendar; linear time documented as decision D18 / risk R17 |
| 5 | M4/M5 "Recommended" contradicts the brief's complete-tool-after-M6; M3/M1 estimates low | Should fix | **Fixed.** R1 = M1–M6 including maps and language tools; M1 6–8 wk, M3 8–12 wk (may split) |
| 6 | Archive overwrites status; superseded has no pointer; fixed status CHECK; as-of ignores status | Should fix | **Fixed.** Status table with `counts_as_fact`; `archived_at`; `superseded_by`; fact filtering in queries; decision D17 |
| 7 | `reference` source FK limited to entities | Should fix | **Fixed.** Polymorphic `source_kind`/`source_id` |
| 8 | Decision list incomplete; Electron + Rust core option missing; ADR-0001 marked Accepted contrary to its own rule | Should fix | **Fixed.** D15–D19 added; Electron + Rust core added as planned fallback; ADR-0001 Proposed |
| 9 | Thin coverage: units, calculated fields in as-of views, universe duplication/cross-universe links, UX basics, package key collisions, language tools, narrative model | Should fix | **Fixed in docs** (proposal §19, data model). Implementation remains milestone work |
| 10 | Milestone-number inconsistencies; SQLite version gap; unverified "verified status"; M0 exit criteria claims; author-defined population dimensions; owner setting names in mockup | Note | **Fixed.** Numbers aligned; verification log added; population dimensions as data; neutral placeholder names |

## Not addressed in M0 (deferred, with reason)

- **Relationship/assertion update triggers in the spike:** production generates all triggers; the spike demonstrates the pattern (KI-008).
- **Measurements on SQLite 3.55 and file-backed WAL databases:** need the production storage layer (M1 benchmark issue).
- **Graph traversal restricted to one timeline's resolved edges:** M2 relationship/graph work.
