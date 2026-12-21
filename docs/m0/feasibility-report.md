# M0 Feasibility Report

**Date:** 2026-12-21 · **Status:** Submitted for approval

## Verdict

**Feasible, with conditions.** A professional offline-first worldbuilding application (M1–M6, "Worldbuilding 1.0") is achievable with the proposed architecture. The riskiest *core* element, a flexible schema combined with time-varying, uncertain, multi-timeline facts, has been prototyped against real SQLite and performs well at the target scale. The systemic simulation (M7–M9) is feasible as an *experimental, bounded* subsystem. It is the largest source of schedule risk and must not be promised as Crusader-Kings- or Dwarf-Fortress-level depth.

Conditions:
1. Owner approval of the decisions in [decisions-for-approval.md](decisions-for-approval.md).
2. Simulation work starts only after the R1 (Worldbuilding 1.0) release gate.
3. Each milestone ends with measurable acceptance checks and a documented-limitations section. Nothing is reported as done on static inspection alone.

## What was actually verified in M0

| Item | Evidence |
|---|---|
| Custom entity categories with no DDL; JSON fields indexable | Measured (spike test 1) |
| Persistent ids: rename-safe references, restricted deletes | Measured (test 2) |
| Revision log via triggers | Measured (test 3) |
| FTS5 search incl. aliases with diacritic folding | Measured (test 4) |
| Uncertain-date as-of queries (definite/possible) | Measured (test 5) |
| Alternate timelines as copy-on-write overlays, nested, with tombstones; canon untouched | Measured (test 6) |
| Perspectives excluded from objective facts | Measured (test 7) |
| Cycle-safe bounded graph traversal | Measured (test 8) |
| Severity-aware continuity check (error vs warning) | Measured (test 9) |
| Target scale: ≤0.3 ms point queries, 13 ms whole-world timeline snapshot | Measured (scale test, in-memory DB, Windows 11, SQLite 3.35.5) |
| Library maintenance status and versions | Verified on GitHub/npm/crates.io on 2026-12-21 |
| Everything about UI, Tauri, maps, editors, packaging, simulation | **Assessment only.** Nothing has been run. |

## Findings from the spike

1. **SQLite planner regression after `ANALYZE`.** A non-covering index on `(source_id, type_id)` led SQLite 3.35 to build an *automatic* index per traversal query once statistics existed: about 4,000× slower (0.2 ms → ~800 ms). Covering indexes fixed it.
2. **Unindexed overlay lookups.** Timeline-overlay resolution took 30 s at target scale until `overrides_id` was indexed (13 ms after).

**Implication:** performance depends on indexing discipline more than on database choice. The production storage layer keeps `EXPLAIN QUERY PLAN` assertions in its tests, as the spike already does for traversal.

## Risk register

| # | Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|---|
| R1 | Scope: the brief describes several products (wiki, graph DB, GIS-lite, conlang tool, writing app, simulator) | High | High | Strict milestone gates; priority classes; R1 gate before simulation; "documented limitation" instead of placeholders |
| R2 | Linux WebKitGTK rendering/performance problems for maps and graphs (Tauri) | Medium | Medium | Prototype maps/graph on all OS in M1/M2; Electron fallback remains possible because the core is UI-independent |
| R3 | Tauri 3 (alpha) forces a migration mid-project | Medium | Medium | Stay on Tauri 2 stable; thin command layer; migrate at a milestone boundary |
| R4 | Schema evolution of user-defined types corrupts or misreads data | Medium | High | Versioned type schemas; declarative migrations with preview; property tests; archive backup before every migration |
| R5 | Temporal model complexity leaks into every feature, slowing development | Medium | Medium | Single query layer for as-of/timeline resolution; UI defaults to "present, canon" and hides time until used |
| R6 | Calendar conversions for exotic calendars | Medium | Low | Data-defined cycle calendars + label-only fallback; conversion is exact only where rules are defined (documented limitation) |
| R7 | Lossy Markdown round-trip if a WYSIWYG editor is chosen | Medium | Medium | Markdown storage; CodeMirror 6 for encyclopedia; golden-file round-trip tests if WYSIWYG adopted |
| R8 | Simulation produces shallow or incoherent results that disappoint | High | Medium | Experimental classification; causal transparency over "realism"; small validated module set first (M8); never authoritative |
| R9 | Simulation non-determinism across OS (floating point, iteration order) | Medium | Medium | Counter-based RNG keyed by ids; fixed order; pure-Rust libm; cross-OS state-hash CI test |
| R10 | Supply-chain compromise via npm/crates dependencies | Low–Medium | High | Minimal dependencies; lockfiles; `cargo-deny`, `npm audit`, Dependabot; review per new dependency |
| R11 | Malicious imported archives/packages (zip-slip, bombs, XSS in Markdown) | Low | High | Path validation, size/ratio caps, sanitisation, strict CSP, CEL-only rules (no scripting) |
| R12 | Third-party library abandonment (Kuzu archived 2025; CodeMirror left GitHub 2026; Leaflet 2 long beta) | Medium | Medium | Thin internal interfaces around editor, map and expression engine; prefer projects with long release histories |
| R13 | Code-signing costs and macOS notarisation block distribution | Medium | Low | Decision D11; unsigned builds remain usable with warnings |
| R14 | Single-owner + AI-assisted development: knowledge concentration, review gaps | High | Medium | ADRs, docs-as-deliverables, independent review roles, high test coverage on the core |
| R15 | Codex unavailable for the specified review roles | Certain (now) | Low | Documented; subagent fallback ([review process](../process/review-process.md)) |

## Disproportionately expensive or impractical items (with alternatives)

| Requested capability | Assessment | Proposed alternative |
|---|---|---|
| Calendar conversion between *any* fictional calendars | Impractical in general (irregular/political calendars have no rules) | Exact conversion for data-defined cycle calendars; label-only calendars with manual tick mapping |
| Historical map *morphing* (animated border changes) | Expensive, low value | Discrete historical states per feature validity + time slider |
| Fully autonomous characters with knowledge/beliefs for large casts | Very expensive computationally and to author | Notable-character agents only; aggregates elsewhere; knowledge modelled as simple fact sets in M9 |
| Detecting "violations of user-defined physical/magical rules" in prose | Requires NLP/AI, which is excluded | Rules apply to structured data; prose continuity limited to linked entities and dates |
| Military conflict resolution with logistics realism | Large modelling effort | Abstract strength/logistics model in M9; experimental |
| Procedural reports with literary quality | Not achievable without generative AI (as the brief acknowledges) | Template grammar with seeded variation; factual, grounded tone |
| macOS end-to-end UI tests | WKWebView has no WebDriver support in Tauri | E2E on Windows/Linux; macOS manual checklist |

## Effort and schedule

- **M1–M6 (to Worldbuilding 1.0): ~30–45 focused engineering weeks.** At part-time pace this is more than a year of calendar time.
- **M7–M12: a further ~35–55 weeks**, with the widest uncertainty in M8/M9.
- Estimates assume AI-assisted implementation with owner review at each PR, and will be re-estimated at the end of M1 using actual velocity.

## Recommendation

Approve the architecture and the revised roadmap, and start M1 as a **walking skeleton**: a thin vertical slice (universe → custom type → entity → search → backup/restore → installer on three OS). It retires the packaging, WebView and IPC risks before features pile up on them.
